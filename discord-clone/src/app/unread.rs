//! The unread state the rail, the sidebar and its menus and the list of direct
//! conversations share: which channels still carry unread messages or mentions,
//! and the one place that clears them.
//! Read is what has been on the screen (`ShellState::on_screen`): a channel
//! that is open behind another page, or in a hidden tab, goes on collecting.
//!
//! The counts live in `ShellState::live_unread`: a channel's id to its
//! `(unread count, mention count)`. A direct conversation has its entry there
//! too, and each of its messages counts as a mention. [`clear`] is the
//! single way they are cleared.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use runtime_core::Signal;

use super::ShellState;
use crate::servers::UnreadCount;

/// How long to wait for more messages before telling the server what was read.
const TELL_AFTER_MS: i32 = 1_000;

thread_local! {
    /// The conversation in front of you and its newest message, until the
    /// server hears that you saw it.
    static SEEN: Cell<Option<(i64, i64)>> = const { Cell::new(None) };
}

/// Somebody's message arrived in the conversation on the screen, so you saw it
/// (id 0: whatever is the newest there).
pub(super) fn seen(conversation: i64, message: i64) {
    let on_its_way = SEEN.with(|s| s.replace(Some((conversation, message)))).is_some();
    if !on_its_way {
        runtime_core::after_ms_detached(TELL_AFTER_MS, tell);
    }
}

/// Tell the server what you saw. Detached: nothing on the screen waits for it.
fn tell() {
    if let Some((conversation, message)) = SEEN.with(|s| s.take()) {
        runtime_core::driver::spawn_detached(async move {
            let _ = crate::backend::mark_read(conversation, message).await;
        });
    }
}

/// Keep the read state in step with the screen (once, from `app_shell`): what
/// comes up is read, and what goes away is told to the server at once.
pub(super) fn follow_screen(s: &ShellState) {
    let ShellState { active_live_channel, live_unread, live_unread_rev, on_screen, .. } = s.clone();
    let last_channel: Cell<Option<i64>> = Cell::new(None);
    runtime_core::effect!({
        let shown = on_screen.get();
        runtime_core::untrack(|| {
            tell();
            let Some(shown) = shown else { return };
            if active_live_channel.get() == Some(shown) {
                // Many unread messages: offer the jump-to-first-unread bar. It
                // stays while the channel is only covered for a moment.
                let unread = live_unread.borrow().get(&shown).is_some_and(|u| u.0 > 0);
                if last_channel.replace(Some(shown)) != Some(shown) || unread {
                    let span = crate::backend::unread_span(shown).filter(|_| unread);
                    super::messages::note_unread_on_open(shown, span);
                }
            }
            clear(&live_unread, live_unread_rev, &[shown]);
        });
    });
}

/// How many messages wait for you in a direct conversation, by its id, as far
/// as your notification settings show it. Read live.
pub(super) fn in_direct(s: &ShellState) -> Rc<dyn Fn(i64) -> i64> {
    let (unread, rev, level) = (s.live_unread.clone(), s.live_unread_rev, s.notif_level);
    Rc::new(move |conversation| {
        rev.get();
        let (_, shown) = crate::notif_prefs::shows(0, conversation, level.get());
        unread.borrow().get(&conversation).filter(|_| shown).map_or(0, |(count, mentions)| *count.max(mentions))
    })
}

/// What stands for a channel after the server told how much is unread there, over
/// what was counted here. The server knows whether there is anything; how many
/// messages it is, only this side counts.
fn over_counted(here: (i64, i64), told: (i64, i64)) -> (i64, i64) {
    match told {
        (0, 0) => (0, 0),
        (count, mentions) => (here.0.max(count), mentions),
    }
}

/// Take in what the server says is unread in some channels. The one that is
/// `shown` is being read, so there it is the server that has to learn.
pub(super) fn told(
    unread: &Rc<RefCell<HashMap<i64, (i64, i64)>>>,
    unread_rev: Signal<u32>,
    shown: Option<i64>,
    counts: Vec<UnreadCount>,
) {
    let mut changed = false;
    {
        let mut map = unread.borrow_mut();
        for c in counts {
            if shown == Some(c.channel_id) {
                if c.count > 0 {
                    seen(c.channel_id, 0);
                }
                continue;
            }
            let entry = map.entry(c.channel_id).or_insert((0, 0));
            let now = over_counted(*entry, (c.count, c.unread_mentions));
            changed |= *entry != now;
            *entry = now;
        }
    }
    if changed {
        unread_rev.set(unread_rev.get() + 1);
    }
}

/// `channels` are the ones of `server` now. Notes it in `owners` (channel id to
/// server id), by which a server's tile adds up what waits in it, and answers
/// whether one of them is gone.
pub(super) fn told_owned(owners: &mut HashMap<i64, i64>, server: i64, channels: &[i64]) -> bool {
    let before = owners.len();
    owners.retain(|channel, owner| *owner != server || channels.contains(channel));
    let gone = owners.len() < before;
    owners.extend(channels.iter().map(|channel| (*channel, server)));
    gone
}

/// The ids among `channel_ids` that still have unread messages or mentions
/// (a nonzero entry in the unread map). An id missing from the map counts
/// as read. The order given is preserved.
pub(super) fn channels_to_mark(
    unread: &HashMap<i64, (i64, i64)>,
    channel_ids: &[i64],
) -> Vec<i64> {
    channel_ids
        .iter()
        .copied()
        .filter(|cid| match unread.get(cid) {
            Some((count, mentions)) => *count != 0 || *mentions != 0,
            None => false,
        })
        .collect()
}

/// Clear what is unread in those of the `channels` that hold something: the
/// marks are drawn again once, and the server hears that each is read up to its
/// newest message (message id 0, so it also works for a channel whose messages
/// were never loaded). Detached, so that it gets there even if what asked for it
/// is gone by then. A refusal is no matter for the screen.
pub(super) fn clear(unread: &Rc<RefCell<HashMap<i64, (i64, i64)>>>, unread_rev: Signal<u32>, channels: &[i64]) {
    let channels = channels_to_mark(&unread.borrow(), channels);
    if channels.is_empty() {
        return;
    }
    unread.borrow_mut().extend(channels.iter().map(|channel| (*channel, (0, 0))));
    unread_rev.set(unread_rev.get() + 1);
    for channel in channels {
        runtime_core::driver::spawn_detached(async move {
            let _ = crate::backend::mark_read(channel, 0).await;
        });
    }
}

#[cfg(test)]
mod tests {
    use super::{channels_to_mark, over_counted, told_owned};
    use std::collections::HashMap;

    fn map(entries: &[(i64, (i64, i64))]) -> HashMap<i64, (i64, i64)> {
        entries.iter().copied().collect()
    }

    #[test]
    fn the_server_says_whether_and_this_side_how_many() {
        assert_eq!(over_counted((0, 0), (1, 0)), (1, 0));
        assert_eq!(over_counted((12, 1), (1, 2)), (12, 2));
        assert_eq!(over_counted((12, 1), (0, 0)), (0, 0), "read on another device");
    }

    #[test]
    fn a_channel_that_is_gone_leaves_its_server() {
        let mut owners = HashMap::from([(1, 7), (2, 7), (3, 8)]);
        assert!(told_owned(&mut owners, 7, &[2, 4]));
        assert_eq!(owners, HashMap::from([(2, 7), (4, 7), (3, 8)]));
        assert!(!told_owned(&mut owners, 7, &[2, 4, 5]), "a new one is none that is gone");
    }

    #[test]
    fn an_empty_map_marks_nothing() {
        let m = map(&[]);
        assert!(channels_to_mark(&m, &[1, 2, 3]).is_empty());
    }

    #[test]
    fn all_zero_entries_are_read() {
        let m = map(&[(1, (0, 0)), (2, (0, 0))]);
        assert!(channels_to_mark(&m, &[1, 2]).is_empty());
    }

    #[test]
    fn an_unread_only_channel_is_marked() {
        let m = map(&[(7, (3, 0))]);
        assert_eq!(channels_to_mark(&m, &[7]), vec![7]);
    }

    #[test]
    fn a_mention_only_channel_is_marked() {
        let m = map(&[(8, (0, 2))]);
        assert_eq!(channels_to_mark(&m, &[8]), vec![8]);
    }

    #[test]
    fn a_mixed_channel_is_marked_once() {
        let m = map(&[(9, (4, 1))]);
        assert_eq!(channels_to_mark(&m, &[9]), vec![9]);
    }

    #[test]
    fn ids_missing_from_the_map_are_skipped() {
        let m = map(&[(1, (2, 0)), (2, (0, 0))]);
        assert_eq!(channels_to_mark(&m, &[1, 2, 42]), vec![1]);
    }

    #[test]
    fn the_order_given_is_preserved() {
        let m = map(&[(3, (1, 0)), (1, (0, 1)), (2, (5, 5))]);
        assert_eq!(channels_to_mark(&m, &[3, 1, 2]), vec![3, 1, 2]);
    }
}