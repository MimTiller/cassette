//! The unread state the sidebar and its menus share: which channels still
//! carry unread messages or mentions, and the one place that clears them.
//!
//! The counts live in `ShellState` (`live_unread`: channel id to
//! `(unread count, mention count)` — the sidebar's red pill reads its mention
//! half, `u_mentions` — and `live_mentioned`, the gateway-incrementing local
//! indicator). `mark_channel_read` is the single clear path
//! the channel and server "Mark As Read" menu items take: it zeroes both
//! entries, bumps the revision signals so the sidebar repaints, and
//! fire-and-forgets the backend read mark (message id 0 means "up to the
//! channel's newest message", which the seam resolves server-side, so it
//! also works for a channel whose messages were never loaded).

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use runtime_core::Signal;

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

/// Whether a channel carries any unread state to clear: an unread-map entry
/// other than `(0, 0)`, or a nonzero mention count. Pure, so the clear path
/// and its skip rule read one definition.
pub(super) fn has_unread_state(entry: (i64, i64), mentions: i64) -> bool {
    entry != (0, 0) || mentions != 0
}

/// Clear one channel's unread state: zero its unread-map entry and its
/// mention count, bump both revision signals so the sidebar repaints, and
/// tell the backend the channel is read up to its newest message (message
/// id 0). The RPC is fire-and-forget — a rejection is a backend auth
/// issue, not a UI state to surface here — and detached so it finishes
/// even after the row that asked for it rebuilds.
///
/// A channel with no unread state at all (a `(0, 0)` entry and a zero
/// mention count) is left entirely alone: no map writes, no revision bump,
/// and no backend mark.
pub(super) fn mark_channel_read(
    unread: &Rc<RefCell<HashMap<i64, (i64, i64)>>>,
    unread_rev: Signal<u32>,
    mentions: &Rc<RefCell<HashMap<i64, i64>>>,
    mention_rev: Signal<u32>,
    cid: i64,
) {
    let entry = *unread.borrow().get(&cid).unwrap_or(&(0, 0));
    let ment = *mentions.borrow().get(&cid).unwrap_or(&0);
    if !has_unread_state(entry, ment) {
        return;
    }
    if entry != (0, 0) {
        unread.borrow_mut().insert(cid, (0, 0));
        unread_rev.set(unread_rev.get() + 1);
    }
    if ment != 0 {
        mentions.borrow_mut().insert(cid, 0);
        mention_rev.set(mention_rev.get() + 1);
    }
    runtime_core::driver::spawn_detached(async move {
        let _ = crate::backend::mark_read(cid, 0).await;
    });
}

/// Clear every channel in `cids` in one pass — what "Mark Server As Read"
/// takes, so N channels cost one repaint per map, not N. Each channel's
/// unread-map entry and mention count are zeroed, each revision signal is
/// bumped AT MOST ONCE at the end (only when that map actually changed),
/// and the backend mark is fired once per channel that actually carried
/// unread state (the same fire-and-forget mark [`mark_channel_read`] uses).
/// Channels with no unread state are skipped entirely.
pub(super) fn mark_channels_read(
    unread: &Rc<RefCell<HashMap<i64, (i64, i64)>>>,
    unread_rev: Signal<u32>,
    mentions: &Rc<RefCell<HashMap<i64, i64>>>,
    mention_rev: Signal<u32>,
    cids: &[i64],
) {
    let mut unread_dirty = false;
    let mut mentions_dirty = false;
    let mut to_mark: Vec<i64> = Vec::new();
    {
        let mut u = unread.borrow_mut();
        let mut m = mentions.borrow_mut();
        for &cid in cids {
            let entry = *u.get(&cid).unwrap_or(&(0, 0));
            let ment = *m.get(&cid).unwrap_or(&0);
            if !has_unread_state(entry, ment) {
                continue;
            }
            to_mark.push(cid);
            if entry != (0, 0) {
                u.insert(cid, (0, 0));
                unread_dirty = true;
            }
            if ment != 0 {
                m.insert(cid, 0);
                mentions_dirty = true;
            }
        }
    }
    if unread_dirty {
        unread_rev.set(unread_rev.get() + 1);
    }
    if mentions_dirty {
        mention_rev.set(mention_rev.get() + 1);
    }
    for cid in to_mark {
        runtime_core::driver::spawn_detached(async move {
            let _ = crate::backend::mark_read(cid, 0).await;
        });
    }
}

#[cfg(test)]
mod tests {
    use super::{channels_to_mark, has_unread_state};
    use std::collections::HashMap;

    fn map(entries: &[(i64, (i64, i64))]) -> HashMap<i64, (i64, i64)> {
        entries.iter().copied().collect()
    }

    #[test]
    fn a_clean_channel_has_no_unread_state() {
        assert!(!has_unread_state((0, 0), 0));
    }

    #[test]
    fn an_unread_entry_is_unread_state() {
        assert!(has_unread_state((1, 0), 0));
        assert!(has_unread_state((0, 3), 0));
        assert!(has_unread_state((4, 1), 0));
    }

    #[test]
    fn a_lone_mention_count_is_unread_state() {
        // The unread map says read, but the mention buffer still counts one.
        assert!(has_unread_state((0, 0), 2));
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