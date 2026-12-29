//! The people of a voice channel, for everything that draws them.
//!
//! What is known about them comes from two places. The server's roster says
//! who is there and what they switched on or off; the call itself says who is
//! talking and whose video has arrived. Neither is a signal: one revision
//! moves when either changed, which is several times a second while people
//! talk. So nothing is built again on it. [`people_in`] tells only of a
//! different roster, and a [`CallPerson`] answers one question at a time, so
//! that a view redraws just the part that shows the answer.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use discord_server::voice::VoiceUser;
use runtime_core::{memo, Memo, Signal};

/// Who is in which voice channel, as the server last told.
pub(crate) type Roster = Rc<RefCell<HashMap<i64, Vec<VoiceUser>>>>;

/// The people in `channel`, in the roster's order.
pub(crate) fn people_in(channel: i64, roster: &Roster, rev: Signal<u32>) -> Memo<Vec<VoiceUser>> {
    let roster = roster.clone();
    memo(move || {
        rev.get();
        roster.borrow().get(&channel).cloned().unwrap_or_default()
    })
}

/// Whether somebody wears the ring of a person who is heard: they are talking,
/// and muted neither by themselves nor on this device.
fn is_heard(talking: bool, muted: bool, silenced: bool) -> bool {
    talking && !muted && !silenced
}

/// One person in a voice channel. Each question reads the signals behind its
/// answer.
#[derive(Clone, Copy)]
pub(crate) struct CallPerson {
    pub(crate) channel: i64,
    pub(crate) user: i64,
    people: Memo<Vec<VoiceUser>>,
    rev: Signal<u32>,
}

impl CallPerson {
    /// `user` among the `people` of `channel` (see [`people_in`]).
    pub(crate) fn new(channel: i64, user: i64, people: Memo<Vec<VoiceUser>>, rev: Signal<u32>) -> Self {
        Self { channel, user, people, rev }
    }

    fn has(&self, flag: impl Fn(&VoiceUser) -> bool) -> bool {
        self.people.with(|all| all.iter().any(|p| p.user_id == self.user && flag(p)))
    }

    pub(crate) fn muted(&self) -> bool {
        self.has(|p| p.muted)
    }

    pub(crate) fn deafened(&self) -> bool {
        self.has(|p| p.deafened)
    }

    pub(crate) fn on_camera(&self) -> bool {
        self.has(|p| p.camera)
    }

    pub(crate) fn sharing(&self) -> bool {
        self.has(|p| p.screen_share)
    }

    /// Muted on this device only, by its own user.
    pub(crate) fn silenced(&self) -> bool {
        self.rev.get();
        crate::backend::get_user_muted(self.channel, self.user)
    }

    pub(crate) fn heard(&self) -> bool {
        self.rev.get();
        is_heard(crate::backend::is_speaking(self.user), self.muted(), self.silenced())
    }

    /// Mute them on this device, or stop to. Tells whatever shows
    /// [`silenced`](Self::silenced).
    pub(crate) fn silence(&self, on: bool) {
        crate::backend::set_user_mute(self.channel, self.user, on).ok();
        self.rev.update(|r| r.wrapping_add(1));
    }

    /// The video of their `screen` or of themselves, once the call has it.
    pub(crate) fn video(&self, screen: bool) -> Memo<Option<String>> {
        let Self { channel, user, rev, .. } = *self;
        memo(move || {
            rev.get();
            crate::backend::video_track(channel, user, screen)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::is_heard;

    #[test]
    fn only_a_talking_person_nobody_muted_is_heard() {
        assert!(is_heard(true, false, false));
        assert!(!is_heard(true, true, false), "muted by themselves");
        assert!(!is_heard(true, false, true), "muted on this device");
        assert!(!is_heard(false, false, false), "silent");
    }
}
