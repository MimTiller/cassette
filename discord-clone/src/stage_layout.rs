//! Where the tiles of the voice stage stand, as arithmetic on its size.
//!
//! Every tile is placed by itself, in one layer, so that going from a grid to
//! one large tile and back moves the tiles that are there: a video that was
//! built again would start with an empty picture.

/// The space between two tiles.
pub(crate) const GAP: f32 = 8.0;
/// A tile's width for its height.
const SHAPE: f32 = 16.0 / 9.0;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Place {
    pub(crate) left: f32,
    pub(crate) top: f32,
    pub(crate) width: f32,
    pub(crate) height: f32,
}

/// `n` tiles, all of one size and as large as they fit in `w` by `h`; and how
/// high they stand together. Tiles narrower than `least` are not made: there
/// are more rows than fit instead, to scroll through.
pub(crate) fn grid(n: usize, w: f32, h: f32, least: f32) -> (Vec<Place>, f32) {
    if n == 0 || w <= 0.0 || h <= 0.0 {
        return (Vec::new(), h.max(0.0));
    }
    let width_for = |cols: usize| {
        let rows = n.div_ceil(cols) as f32;
        let across = (w - GAP * (cols as f32 - 1.0)) / cols as f32;
        let down = (h - GAP * (rows - 1.0)) / rows * SHAPE;
        across.min(down)
    };
    let (mut cols, mut width) = (1, width_for(1));
    for more in 2..=n {
        let wider = width_for(more);
        if wider > width {
            (cols, width) = (more, wider);
        }
    }
    if width < least.min(w) {
        cols = (((w + GAP) / (least + GAP)).floor() as usize).clamp(1, n);
        width = (w - GAP * (cols as f32 - 1.0)) / cols as f32;
    }
    let height = width / SHAPE;
    let rows = n.div_ceil(cols);
    let tall = height * rows as f32 + GAP * (rows as f32 - 1.0);
    let top = ((h - tall) / 2.0).max(0.0);
    let places = (0..n)
        .map(|i| {
            let row = i / cols;
            // The last row may hold fewer; it stands in the middle too.
            let in_row = cols.min(n - row * cols);
            let left = (w - row_width(in_row, width)) / 2.0;
            Place {
                left: left + (i % cols) as f32 * (width + GAP),
                top: top + row as f32 * (height + GAP),
                width,
                height,
            }
        })
        .collect();
    // A hair too high is rounding, and nothing to scroll for.
    (places, if tall > h + 0.5 { tall } else { h })
}

fn row_width(n: usize, width: f32) -> f32 {
    n as f32 * width + GAP * (n as f32 - 1.0).max(0.0)
}

/// How many tiles of a strip `high` stand side by side in `w`.
pub(crate) fn strip_holds(w: f32, high: f32) -> usize {
    (((w + GAP) / (high * SHAPE + GAP)).floor() as usize).max(1)
}

/// `n` tiles with the one at `big` large, and the others in a strip `high`
/// under it, from the `skip`th of them on. Without a strip (`high` is 0) the
/// large one has all the room. A screen takes the whole room (`whole`), as it
/// can have any shape; a face keeps its tile's. `None` for a tile not shown.
pub(crate) fn focused(n: usize, big: usize, whole: bool, w: f32, h: f32, high: f32, skip: usize) -> Vec<Option<Place>> {
    let others = n.saturating_sub(1);
    let strip = if others > 0 && high > 0.0 { high } else { 0.0 };
    let room = if strip > 0.0 { (h - strip - GAP).max(0.0) } else { h };
    let holds = strip_holds(w, high);
    let skip = skip.min(others.saturating_sub(holds));
    let shown = others.saturating_sub(skip).min(holds);
    let width = high * SHAPE;
    let start = (w - row_width(shown, width)) / 2.0;
    let large = if whole {
        Place { left: 0.0, top: 0.0, width: w, height: room }
    } else {
        let width = w.min(room * SHAPE);
        let height = width / SHAPE;
        Place { left: (w - width) / 2.0, top: (room - height) / 2.0, width, height }
    };
    let mut nth = 0;
    (0..n)
        .map(|i| {
            if i == big {
                return Some(large);
            }
            let at = nth;
            nth += 1;
            if strip == 0.0 || at < skip || at >= skip + shown {
                return None;
            }
            Some(Place { left: start + (at - skip) as f32 * (width + GAP), top: room + GAP, width, height: strip })
        })
        .collect()
}

/// Who is watched once `to` is, too. Going to them from the large screen of
/// `from` leaves that one; from everybody, or to somebody watched already, the
/// others stay.
pub(crate) fn watched_with(watching: &[i64], from: Option<i64>, to: i64) -> Vec<i64> {
    if watching.contains(&to) {
        return watching.to_vec();
    }
    watching.iter().copied().filter(|u| Some(*u) != from).chain([to]).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inside(places: &[Place], w: f32, h: f32) {
        for p in places {
            assert!(p.left >= -0.5 && p.top >= -0.5 && p.left + p.width <= w + 0.5 && p.top + p.height <= h + 0.5, "{p:?} in {w}x{h}");
            assert!((p.width / p.height - SHAPE).abs() < 0.01, "{p:?} lost its shape");
        }
    }

    fn apart(places: &[Place]) {
        for (i, a) in places.iter().enumerate() {
            for b in &places[i + 1..] {
                let over = a.left < b.left + b.width - 0.5
                    && b.left < a.left + a.width - 0.5
                    && a.top < b.top + b.height - 0.5
                    && b.top < a.top + a.height - 0.5;
                assert!(!over, "{a:?} over {b:?}");
            }
        }
    }

    #[test]
    fn switching_streams_leaves_the_one_before_and_adding_does_not() {
        assert_eq!(watched_with(&[], None, 1), [1]);
        assert_eq!(watched_with(&[1], Some(1), 2), [2], "from one large to another");
        assert_eq!(watched_with(&[1], None, 2), [1, 2], "from everybody");
        assert_eq!(watched_with(&[1, 2], Some(1), 2), [1, 2], "both were on");
    }

    #[test]
    fn a_grid_fits_its_room_whatever_the_count() {
        for n in 1..=16 {
            for (w, h) in [(960.0, 640.0), (1600.0, 900.0), (366.0, 560.0)] {
                let (places, tall) = grid(n, w, h, 60.0);
                assert_eq!(places.len(), n);
                assert_eq!(tall, h, "{n} in {w}x{h} should not scroll");
                inside(&places, w, h);
                apart(&places);
            }
        }
    }

    #[test]
    fn two_stack_in_a_tall_room_and_stand_side_by_side_in_a_wide_one() {
        let (tall, _) = grid(2, 900.0, 900.0, 200.0);
        assert_eq!(tall[0].left, tall[1].left);
        let (wide, _) = grid(2, 1800.0, 600.0, 200.0);
        assert_eq!(wide[0].top, wide[1].top);
    }

    #[test]
    fn many_people_scroll_rather_than_shrink() {
        let (places, tall) = grid(40, 960.0, 640.0, 220.0);
        assert!(tall > 640.0);
        assert!(places.iter().all(|p| p.width >= 220.0));
        inside(&places, 960.0, tall);
        apart(&places);
    }

    #[test]
    fn a_last_row_with_fewer_stands_in_the_middle() {
        let (p, _) = grid(3, 900.0, 600.0, 100.0);
        assert!((p[2].left + p[2].width / 2.0 - 450.0).abs() < 0.5, "{:?}", p[2]);
    }

    #[test]
    fn one_large_tile_has_the_others_under_it() {
        let p: Vec<Place> = focused(4, 1, true, 960.0, 640.0, 112.0, 0).into_iter().flatten().collect();
        assert_eq!(p.len(), 4);
        assert_eq!(p[1], Place { left: 0.0, top: 0.0, width: 960.0, height: 520.0 });
        assert!(p.iter().enumerate().all(|(i, q)| i == 1 || (q.top == 528.0 && q.height == 112.0)));
        apart(&p);
    }

    #[test]
    fn a_strip_shows_what_fits_and_pages_through_the_rest() {
        let shown = |skip| {
            focused(12, 0, true, 960.0, 640.0, 112.0, skip).iter().enumerate().skip(1).filter(|(_, p)| p.is_some()).map(|(i, _)| i).collect::<Vec<_>>()
        };
        assert_eq!(strip_holds(960.0, 112.0), 4);
        assert_eq!(shown(0), [1, 2, 3, 4]);
        assert_eq!(shown(4), [5, 6, 7, 8]);
        assert_eq!(shown(99), [8, 9, 10, 11], "never past the last");
    }

    #[test]
    fn alone_or_with_the_strip_hidden_it_has_all_the_room() {
        assert_eq!(focused(1, 0, true, 800.0, 600.0, 112.0, 0), [Some(Place { left: 0.0, top: 0.0, width: 800.0, height: 600.0 })]);
        let hidden = focused(3, 2, true, 800.0, 600.0, 0.0, 0);
        assert_eq!(hidden[2].map(|p| p.height), Some(600.0));
        assert!(hidden[0].is_none() && hidden[1].is_none());
        // A face keeps its shape.
        let face = focused(1, 0, false, 800.0, 600.0, 0.0, 0)[0].unwrap();
        assert!((face.width / face.height - SHAPE).abs() < 0.01);
    }
}
