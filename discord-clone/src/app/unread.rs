//! The unread state the sidebar and its menus share: which channels still
//! carry unread messages or mentions, and the one place that clears them.
//!
//! The counts live in `ShellState` (`live_unread`: channel id to
//! `(unread count, mention count)`, and the `live_mentioned` buffer behind
//! the sidebar's red pill). `mark_channel_read` is the single clear path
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

/// Clear one channel's unread state: zero its unread-map entry and its
/// mention count, bump both revision signals so the sidebar repaints, and
/// tell the backend the channel is read up to its newest message (message
/// id 0). The RPC is fire-and-forget — a rejection is a backend auth
/// issue, not a UI state to surface here — and detached so it finishes
/// even after the row that asked for it rebuilds.
pub(super) fn mark_channel_read(
    unread: &Rc<RefCell<HashMap<i64, (i64, i64)>>>,
    unread_rev: Signal<u32>,
    mentions: &Rc<RefCell<HashMap<i64, i64>>>,
    mention_rev: Signal<u32>,
    cid: i64,
) {
    if *unread.borrow().get(&cid).unwrap_or(&(0, 0)) != (0, 0) {
        unread.borrow_mut().insert(cid, (0, 0));
        unread_rev.set(unread_rev.get() + 1);
    }
    if *mentions.borrow().get(&cid).unwrap_or(&0) > 0 {
        mentions.borrow_mut().insert(cid, 0);
        mention_rev.set(mention_rev.get() + 1);
    }
    runtime_core::driver::spawn_detached(async move {
        let _ = crate::backend::mark_read(cid, 0).await;
    });
}

#[cfg(test)]
mod tests {
    use super::channels_to_mark;
    use std::collections::HashMap;

    fn map(entries: &[(i64, (i64, i64))]) -> HashMap<i64, (i64, i64)> {
        entries.iter().copied().collect()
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