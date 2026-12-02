//! Which screen shares the viewer shows.
//!
//! The viewer (`share_viewer.rs`) lists every active share as a chip; the person
//! picks one or several. This file holds only the decisions, as plain functions
//! over user ids, so they are unit tested without any UI.

/// Flip one sharer in the picked list: picked -> not picked, and back.
pub(crate) fn toggle(picked: &[i64], user_id: i64) -> Vec<i64> {
    if picked.contains(&user_id) {
        picked.iter().copied().filter(|u| *u != user_id).collect()
    } else {
        let mut next = picked.to_vec();
        next.push(user_id);
        next
    }
}

/// The shares to draw: the picked ones that are still sharing, in the order of
/// `active`. When nothing picked is left (nothing picked yet, or the sharer
/// stopped) fall back to the first active share so the viewer is never empty
/// while anyone is sharing.
pub(crate) fn effective(picked: &[i64], active: &[i64]) -> Vec<i64> {
    let kept: Vec<i64> = active.iter().copied().filter(|u| picked.contains(u)).collect();
    if kept.is_empty() {
        active.iter().copied().take(1).collect()
    } else {
        kept
    }
}

/// Columns of the grid for `n` shown shares: one fills the width, two sit
/// side by side, three or four make a 2x2, more make three columns.
pub(crate) fn columns(n: usize) -> usize {
    match n {
        0 | 1 => 1,
        2 | 3 | 4 => 2,
        _ => 3,
    }
}

/// Rows needed for `n` shares in `columns(n)` columns.
pub(crate) fn rows(n: usize) -> usize {
    let c = columns(n);
    n.max(1).div_ceil(c)
}

/// Columns on the voice stage: one or two people stack in a single column (Discord's layout), then the grid widens.
pub(crate) fn stage_columns(n: usize) -> usize {
    match n {
        0..=2 => 1,
        3 | 4 => 2,
        _ => 3,
    }
}

/// Rows for `n` tiles in `cols` columns (at least one).
pub(crate) fn rows_for(n: usize, cols: usize) -> usize {
    n.max(1).div_ceil(cols.max(1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toggle_adds_then_removes() {
        let a = toggle(&[], 7);
        assert_eq!(a, vec![7]);
        let b = toggle(&a, 9);
        assert_eq!(b, vec![7, 9]);
        assert_eq!(toggle(&b, 7), vec![9]);
    }

    #[test]
    fn the_first_share_is_shown_when_nothing_is_picked() {
        assert_eq!(effective(&[], &[4, 5, 6]), vec![4]);
        assert_eq!(effective(&[], &[]), Vec::<i64>::new());
    }

    #[test]
    fn picked_shares_keep_the_active_order_and_drop_the_ones_that_stopped() {
        assert_eq!(effective(&[6, 4], &[4, 5, 6]), vec![4, 6]);
        // 6 stopped sharing: only 4 is left of the picks.
        assert_eq!(effective(&[6, 4], &[4, 5]), vec![4]);
    }

    #[test]
    fn when_every_picked_share_stopped_another_active_one_is_shown() {
        assert_eq!(effective(&[6], &[4, 5]), vec![4]);
    }

    #[test]
    fn grid_shape_follows_the_count() {
        assert_eq!((columns(1), rows(1)), (1, 1));
        assert_eq!((columns(2), rows(2)), (2, 1));
        assert_eq!((columns(3), rows(3)), (2, 2));
        assert_eq!((columns(4), rows(4)), (2, 2));
        assert_eq!((columns(5), rows(5)), (3, 2));
        assert_eq!((columns(7), rows(7)), (3, 3));
        assert_eq!((columns(0), rows(0)), (1, 1));
    }

    #[test]
    fn the_voice_stage_stacks_two_people_and_widens_after_that() {
        assert_eq!((stage_columns(1), rows_for(1, stage_columns(1))), (1, 1));
        assert_eq!((stage_columns(2), rows_for(2, stage_columns(2))), (1, 2));
        assert_eq!((stage_columns(3), rows_for(3, stage_columns(3))), (2, 2));
        assert_eq!((stage_columns(5), rows_for(5, stage_columns(5))), (3, 2));
        assert_eq!(rows_for(0, 1), 1);
    }
}
