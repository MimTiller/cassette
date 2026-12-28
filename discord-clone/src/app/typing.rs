//! Who is typing in which conversation, and telling the others that you are.
//! Channels and direct conversations work the same way.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;

use runtime_core::{signal, Signal};

use crate::backend::Gateway;

/// How long a sign of typing counts. It is repeated while the typing goes on.
const SHOWN_MS: i32 = 5_000;

/// The least time between two signs of your own in one conversation. The server
/// drops the ones that come sooner.
const ANNOUNCE_EVERY_MS: i64 = 3_000;

struct Typist {
    conversation: i64,
    user: i64,
    /// Their latest sign, counted over everyone.
    sign: u32,
}

#[derive(Default)]
struct Typing {
    /// In the order they started.
    typists: Vec<Typist>,
    signs: u32,
}

impl Typing {
    /// `user` is typing. Answers the number of this sign.
    fn heard(&mut self, conversation: i64, user: i64) -> u32 {
        self.signs = self.signs.wrapping_add(1);
        let sign = self.signs;
        match self.typists.iter_mut().find(|t| t.conversation == conversation && t.user == user) {
            Some(typist) => typist.sign = sign,
            None => self.typists.push(Typist { conversation, user, sign }),
        }
        sign
    }

    /// The time of a sign is up. Someone who gave another one since goes on
    /// typing.
    fn ran_out(&mut self, sign: u32) {
        self.typists.retain(|t| t.sign != sign);
    }

    fn stopped(&mut self, conversation: i64, user: i64) {
        self.typists.retain(|t| (t.conversation, t.user) != (conversation, user));
    }

    fn who(&self, conversation: i64) -> Vec<i64> {
        self.typists.iter().filter(|t| t.conversation == conversation).map(|t| t.user).collect()
    }
}

thread_local! {
    static TYPING: RefCell<Typing> = RefCell::default();
    /// Moves with every change of who is typing.
    static REVISION: Cell<Option<Signal<u32>>> = const { Cell::new(None) };
    static GATEWAY: Cell<Option<Gateway>> = const { Cell::new(None) };
    /// When you last said so, by conversation, in milliseconds.
    static ANNOUNCED: RefCell<HashMap<i64, i64>> = RefCell::default();
}

/// Start with nobody typing (once, from `app_shell`).
pub(super) fn install(gateway: Gateway) {
    TYPING.with(|t| *t.borrow_mut() = Typing::default());
    ANNOUNCED.with(|a| a.borrow_mut().clear());
    REVISION.with(|r| r.set(Some(signal(0))));
    GATEWAY.with(|g| g.set(Some(gateway)));
}

fn change<R>(how: impl FnOnce(&mut Typing) -> R) -> R {
    let result = TYPING.with(|t| how(&mut t.borrow_mut()));
    if let Some(revision) = REVISION.with(|r| r.get()).filter(|r| r.is_alive()) {
        revision.update(|n| n.wrapping_add(1));
    }
    result
}

/// Someone gave a sign of typing. The server sends you your own as well.
pub(super) fn heard(conversation: i64, user: i64) {
    if user == crate::auth::CURRENT_USER_ID.load(std::sync::atomic::Ordering::SeqCst) {
        return;
    }
    let sign = change(|typing| typing.heard(conversation, user));
    runtime_core::after_ms_detached(SHOWN_MS, move || change(|typing| typing.ran_out(sign)));
}

/// A message of theirs arrived, so they are done.
pub(super) fn stopped(conversation: i64, user: i64) {
    change(|typing| typing.stopped(conversation, user));
}

/// The names of the people who are typing in a conversation, in the order they
/// started.
pub(crate) fn who(conversation: i64) -> Vec<String> {
    if let Some(revision) = REVISION.with(|r| r.get()) {
        revision.get();
    }
    TYPING
        .with(|t| t.borrow().who(conversation))
        .into_iter()
        .map(|user| crate::mentions::username_of(user).map_or_else(|| "Someone".to_string(), |u| crate::auth::shown_name(&u)))
        .collect()
}

/// Your text in the message box of `conversation` changed to `text`.
pub(crate) fn announce(conversation: Option<i64>, text: &str) {
    let (Some(conversation), Some(gateway)) = (conversation, GATEWAY.with(|g| g.get())) else { return };
    if text.trim().is_empty() {
        return;
    }
    let now = runtime_shared::time::epoch_millis();
    let due = ANNOUNCED.with(|a| {
        let mut announced = a.borrow_mut();
        let due = announced.get(&conversation).map_or(true, |last| now - last >= ANNOUNCE_EVERY_MS);
        if due {
            announced.insert(conversation, now);
        }
        due
    });
    if due {
        gateway.announce_typing(conversation);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn people_are_listed_by_conversation_in_the_order_they_started() {
        let mut typing = Typing::default();
        typing.heard(1, 20);
        typing.heard(1, 10);
        typing.heard(2, 30);
        typing.heard(1, 20);
        assert_eq!(typing.who(1), [20, 10]);
        assert_eq!(typing.who(2), [30]);
    }

    #[test]
    fn a_sign_ends_after_its_time_unless_another_came() {
        let mut typing = Typing::default();
        let first = typing.heard(1, 10);
        let second = typing.heard(1, 10);
        typing.ran_out(first);
        assert_eq!(typing.who(1), [10]);
        typing.ran_out(second);
        assert!(typing.who(1).is_empty());
    }

    #[test]
    fn a_message_ends_the_typing_of_its_author_there() {
        let mut typing = Typing::default();
        typing.heard(1, 10);
        typing.heard(1, 20);
        typing.heard(2, 10);
        typing.stopped(1, 10);
        assert_eq!(typing.who(1), [20]);
        assert_eq!(typing.who(2), [10]);
    }
}
