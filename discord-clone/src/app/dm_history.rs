//! The messages of the direct conversations that were opened. One that is
//! opened again shows what it had while its newest messages are on their way.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use discord_server::dms::{Dm, DmMessage};
use runtime_core::{signal, Signal};

use super::{outbox, pages};
use crate::live_dm_view::LiveDmMsg;

#[derive(Clone)]
pub(crate) struct DmHistory {
    rows: Rc<RefCell<HashMap<i64, Vec<LiveDmMsg>>>>,
    /// Moves with every change of `rows`.
    revision: Signal<u32>,
}

impl DmHistory {
    pub(super) fn new() -> Self {
        Self { rows: Rc::default(), revision: signal(0) }
    }

    /// The messages of `conversation` that are here, the oldest first. Read
    /// live.
    pub(crate) fn of(&self, conversation: i64) -> Vec<LiveDmMsg> {
        self.revision.get();
        self.rows.borrow().get(&conversation).cloned().unwrap_or_default()
    }

    /// Ask for the newest messages of `conversation`.
    pub(crate) fn load(&self, conversation: i64) {
        self.ask(conversation, None);
    }

    /// Ask for what `conversation` lacks: the messages before its oldest one,
    /// or its newest if they could not be loaded.
    pub(crate) fn load_missing(&self, conversation: i64) {
        let oldest = self.rows.borrow().get(&conversation).and_then(|rows| rows.first()).map(|m| m.4);
        self.ask(conversation, oldest.filter(|_| pages::of(conversation).here));
    }

    /// Ask for the newest page, or for the one before the message `before`.
    fn ask(&self, conversation: i64, before: Option<i64>) {
        let history = self.clone();
        pages::asked(conversation, before.is_some());
        // The shell keeps the messages; what asks for them may be gone when
        // they come.
        runtime_core::spawn_then_in(
            &super::shell_alive(),
            crate::backend::list_dm_messages(conversation, before),
            move |result| match result {
                Ok((page, more)) => history.landed(conversation, page, more),
                Err(e) => {
                    pages::lost(conversation, before.is_some());
                    crate::toast::failed(e);
                }
            },
        );
    }

    fn landed(&self, conversation: i64, page: Vec<DmMessage>, more: bool) {
        let me = crate::auth::CURRENT_USER_ID.load(std::sync::atomic::Ordering::SeqCst);
        for m in page.iter().filter(|m| m.author_id == me) {
            outbox::came_back(outbox::Echo {
                conversation,
                id: m.message_id,
                text: m.content.clone(),
                sticker: m.sticker.as_ref().map(|s| s.id),
                files: 0,
                at: m.created_at / 1000,
            });
        }
        let page: Vec<LiveDmMsg> = page
            .into_iter()
            .map(|m| {
                let body = crate::sticker_msgs::dm_body(m.message_id, m.sticker.as_ref(), &m.content);
                (m.author_username, body, m.created_at, m.edited_at, m.message_id)
            })
            .collect();
        let more = {
            let mut all = self.rows.borrow_mut();
            pages::put(all.entry(conversation).or_default(), pages::of(conversation), page, more, at)
        };
        pages::came(conversation, more);
        self.changed();
    }

    /// `message` came in.
    pub(crate) fn add(&self, conversation: i64, message: LiveDmMsg) {
        if push_new(self.rows.borrow_mut().entry(conversation).or_default(), message) {
            self.changed();
        }
    }

    /// `message` was edited and reads `text` now.
    pub(super) fn edited(&self, conversation: i64, message: i64, text: &str, at: i64) {
        self.change(conversation, |rows| {
            let row = rows.iter_mut().find(|m| m.4 == message)?;
            (row.1, row.3) = (text.to_string(), Some(at));
            Some(())
        });
    }

    /// `message` was deleted.
    pub(super) fn deleted(&self, conversation: i64, message: i64) {
        self.change(conversation, |rows| {
            let at = rows.iter().position(|m| m.4 == message)?;
            rows.remove(at);
            Some(())
        });
    }

    /// Change the messages of `conversation`, if it is here. `how` answers
    /// whether it did.
    fn change(&self, conversation: i64, how: impl FnOnce(&mut Vec<LiveDmMsg>) -> Option<()>) {
        if self.rows.borrow_mut().get_mut(&conversation).and_then(how).is_some() {
            self.changed();
        }
    }

    /// Only the conversations in `list` go on. The messages of one that is gone
    /// go with it: should it come back, more may have been said in between.
    pub(super) fn keep(&self, list: &[Dm]) {
        let gone = |id: &i64| !list.iter().any(|dm| dm.channel_id == *id);
        let gone: Vec<i64> = self.rows.borrow().keys().copied().filter(gone).collect();
        for conversation in &gone {
            self.rows.borrow_mut().remove(conversation);
            pages::forget(*conversation);
        }
        if !gone.is_empty() {
            self.changed();
        }
    }

    fn changed(&self) {
        self.revision.update(|r| r + 1);
    }
}

/// A message's place in time.
fn at(message: &LiveDmMsg) -> (i64, i64) {
    (message.2, message.4)
}

/// Add `message` at the end, unless it is there: the server can tell of one
/// more than once.
fn push_new(rows: &mut Vec<LiveDmMsg>, message: LiveDmMsg) -> bool {
    let is_new = rows.iter().all(|m| m.4 != message.4);
    if is_new {
        rows.push(message);
    }
    is_new
}

#[cfg(test)]
mod tests {
    use super::{push_new, LiveDmMsg};

    fn msg(id: i64) -> LiveDmMsg {
        ("alice".to_string(), format!("m{id}"), 1_700_000_000_000 + id, None, id)
    }

    fn ids(rows: &[LiveDmMsg]) -> Vec<i64> {
        rows.iter().map(|m| m.4).collect()
    }

    #[test]
    fn a_message_told_twice_shows_once() {
        let mut rows = vec![msg(1)];
        assert!(push_new(&mut rows, msg(2)));
        assert!(!push_new(&mut rows, msg(2)));
        assert_eq!(ids(&rows), [1, 2]);
    }
}
