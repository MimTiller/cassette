//! Jumping to a message (from search results, or to the first unread one):
//! open its channel, page older history until the message is loaded, then
//! scroll to it and highlight it for a moment. The row of the target message
//! binds [`row_ref`] and draws the highlight while [`target`] names it.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use runtime_core::{after_ms_detached, on_scope_drop, Ref, Signal, ViewHandle};

use super::message_view::LiveMsg;
use super::pages;
use crate::backend::UnreadSpan;
use crate::message_scroller::Follow;

/// What a jump goes to.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Goal {
    Message(i64),
    /// The first of the unread messages, whichever that is.
    FirstUnread(UnreadSpan),
}

impl Goal {
    /// The message it is, once it is known to be among the `messages` that are
    /// here, oldest first. There may be `more` before them.
    fn among(self, messages: &[LiveMsg], more: bool) -> Option<i64> {
        match self {
            Goal::Message(id) => messages.iter().any(|m| m.0 == id).then_some(id),
            Goal::FirstUnread(span) => {
                let first = messages.iter().position(|m| span.has(m.0))?;
                (first > 0 || !more).then(|| messages[first].0)
            }
        }
    }
}

thread_local! {
    /// The channel of the jump under way, and what it goes to there.
    static TARGET: Cell<Option<(i64, Goal)>> = const { Cell::new(None) };
    static ROW: Cell<Option<Ref<ViewHandle>>> = const { Cell::new(None) };
    static LIST: RefCell<Option<Follow>> = const { RefCell::new(None) };
}

/// Register the channel's message list (once, from `app_shell`). A jump ends
/// with the shell, whose list and signals it uses.
pub(super) fn install(list: Follow) {
    LIST.with(|l| *l.borrow_mut() = Some(list));
    ROW.with(|r| r.set(Some(Ref::new())));
    on_scope_drop(|| {
        TARGET.with(|t| t.set(None));
        ROW.with(|r| r.set(None));
        LIST.with(|l| *l.borrow_mut() = None);
    });
}

/// Show the newest message, wherever the reader has scrolled to.
pub(super) fn to_newest() {
    LIST.with(|l| {
        if let Some(list) = &*l.borrow() {
            list.to_newest();
        }
    });
}

/// The message being jumped to, if any, as soon as it is known.
pub(super) fn target() -> Option<i64> {
    match TARGET.with(Cell::get) {
        Some((_, Goal::Message(id))) => Some(id),
        _ => None,
    }
}

/// Another channel was opened. Whether a jump goes to it, and so finds the
/// place in it. A jump to anywhere else is over.
pub(super) fn goes_to(channel: Option<i64>) -> bool {
    let going = TARGET.with(Cell::get).is_some_and(|(to, _)| Some(to) == channel);
    if !going {
        TARGET.with(|t| t.set(None));
    }
    going
}

/// The ref the target message's row binds.
pub(super) fn row_ref() -> Ref<ViewHandle> {
    ROW.with(Cell::get).unwrap_or_default()
}

/// Scroll so the target row sits near the top. `false` while the row isn't
/// laid out yet.
fn scroll_to_target() -> bool {
    let row = row_ref().with(|h| h.absolute_frame()).flatten();
    LIST.with(|l| {
        let list = l.borrow();
        match (row, list.as_ref().and_then(|list| Some((list, list.top()?)))) {
            (Some(row), Some((list, top))) => {
                list.go_to((row.y - top - 80.0).max(0.0));
                true
            }
            _ => false,
        }
    })
}

/// What a jump needs from the app shell.
pub(super) struct Jump {
    pub(super) channel_id: i64,
    pub(super) live_messages: Rc<RefCell<HashMap<i64, Vec<LiveMsg>>>>,
    pub(super) live_revision: Signal<u32>,
    /// Asks for the newest page of history, or for the one before a message.
    pub(super) load: Rc<dyn Fn(Option<i64>)>,
}

impl Jump {
    /// Draw the target's row again, with the highlight and the ref or without.
    fn redraw(&self) {
        self.live_revision.set(self.live_revision.get() + 1);
    }

    fn end(&self) {
        TARGET.with(|t| t.set(None));
        self.redraw();
    }
}

/// Start jumping; the caller has already opened the channel.
pub(super) fn start(jump: Jump, goal: Goal) {
    let to = Some((jump.channel_id, goal));
    // The first unread message is on its way already.
    if TARGET.with(|t| t.replace(to)) == to && target().is_none() {
        return;
    }
    step(Rc::new(jump), goal, 0);
}

/// One poll: done when the message is loaded, else ask for what is missing
/// (one page at a time) and look again shortly. Gives up after ~15 s, or when
/// a page does not come: then the oldest unread message that is here has to do
/// for the first one.
fn step(jump: Rc<Jump>, goal: Goal, attempt: u32) {
    if TARGET.with(Cell::get) != Some((jump.channel_id, goal)) {
        return;
    }
    let page = pages::of(jump.channel_id);
    // A page that did not come before the jump is asked for once more.
    let over = attempt >= 75 || (page.lost && attempt > 0);
    let (found, oldest) = {
        let map = jump.live_messages.borrow();
        let messages = map.get(&jump.channel_id).map_or(&[][..], Vec::as_slice);
        (goal.among(messages, page.more && !over), messages.first().map(|m| m.0))
    };
    // Without the newest page no row shows.
    if let Some(message) = found.filter(|_| page.here) {
        TARGET.with(|t| t.set(Some((jump.channel_id, Goal::Message(message)))));
        if goal != Goal::Message(message) {
            super::messages::drop_unread_bar();
        }
        jump.redraw();
        scroll_when_drawn(jump, message, 0);
        return;
    }
    if over {
        jump.end();
        return;
    }
    // The first look leaves time for the channel's latest page to arrive.
    if (page.lost || attempt > 0) && !page.coming && (page.more || !page.here) {
        (jump.load)(oldest.filter(|_| page.here));
    }
    after_ms_detached(200, move || step(jump, goal, attempt + 1));
}

fn scroll_when_drawn(jump: Rc<Jump>, message: i64, attempt: u32) {
    if target() != Some(message) {
        return;
    }
    if scroll_to_target() {
        // Fade the highlight after a moment.
        after_ms_detached(2_500, move || {
            if target() == Some(message) {
                jump.end();
            }
        });
    } else if attempt < 20 {
        after_ms_detached(100, move || scroll_when_drawn(jump, message, attempt + 1));
    } else {
        jump.end();
    }
}
