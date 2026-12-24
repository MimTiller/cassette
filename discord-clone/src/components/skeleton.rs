//! Grey shapes in the place of what is on its way. They are as big as what will
//! stand there, so that nothing moves when it comes, and they stay away for a
//! moment: most things are here by then.

use std::time::Duration;

use runtime_core::accessibility::Role;
use runtime_core::animation::{AnimProp, AnimatedValue, LoopFactory, Repeat, SequenceFactory, TweenTo, Wait};
use runtime_core::{component, reduce_motion, ui, untrack, Element, Ref, StyleRules, ViewHandle};

use crate::app::mobile;
use crate::style_helpers::{col, pct, px, rounded};
use crate::styles::{
    FriendRule, GifColumn, GifColumns, SkeletonBars, SkeletonGroup, SkeletonGroupFit, SkeletonHeading, SkeletonHeadingOver, SkeletonInset,
    SkeletonRow, SkeletonRowOf, SkeletonServer,
};
use crate::theme;

/// They stay away this long, come in, and then fade half away and back.
const WAIT_MS: u64 = 150;
const SHOW_MS: u64 = 250;
const BREATH_MS: u64 = 1000;
const DIM: f32 = 0.5;

/// How thick a line of text is drawn, a small one, and a heading.
const TEXT_PX: f32 = 14.0;
const SMALL_PX: f32 = 11.0;
const HEADING_PX: f32 = 10.0;

/// Names are not all of one length.
const NAMES: [f32; 5] = [116.0, 84.0, 140.0, 72.0, 104.0];
/// Nor are messages: the name over each, and its lines.
const TALK: [(f32, &[f32]); 5] = [
    (96.0, &[420.0]),
    (128.0, &[560.0, 320.0]),
    (80.0, &[240.0]),
    (112.0, &[480.0, 540.0, 180.0]),
    (96.0, &[360.0]),
];

/// What is on its way.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SkeletonKind {
    /// The servers on the rail.
    Servers,
    /// A server's name, and its channels under it.
    Channels,
    /// The name of a channel, in the bar over its messages.
    Title,
    /// A conversation. It fills a box that has a place of its own (`position`)
    /// from the bottom up.
    #[default]
    Messages,
    /// The list of direct conversations.
    Directs,
    Friends,
    Members,
    /// A channel's pinned messages.
    Pins,
    /// The two columns of the GIF picker.
    Gifs,
}

impl SkeletonKind {
    fn says(self) -> &'static str {
        match self {
            SkeletonKind::Servers => "Loading servers",
            SkeletonKind::Channels => "Loading channels",
            SkeletonKind::Title => "Loading the channel",
            SkeletonKind::Messages => "Loading messages",
            SkeletonKind::Directs => "Loading direct messages",
            SkeletonKind::Friends => "Loading friends",
            SkeletonKind::Members => "Loading members",
            SkeletonKind::Pins => "Loading pinned messages",
            SkeletonKind::Gifs => "Loading GIFs",
        }
    }

    fn fit(self) -> SkeletonGroupFit {
        match self {
            SkeletonKind::Servers => SkeletonGroupFit::Rail,
            SkeletonKind::Messages => SkeletonGroupFit::Pane,
            SkeletonKind::Gifs => SkeletonGroupFit::Card,
            _ => SkeletonGroupFit::List,
        }
    }

    fn shapes(self) -> Vec<Element> {
        match self {
            // idealyst-lint-disable-next-line prefer-keyed-list -- shapes never change places
            SkeletonKind::Servers => (0..4).map(|_| ui! { Bar(width = 48.0, height = 48.0) }).collect(),
            SkeletonKind::Title => vec![ui! { Bar(width = 128.0, height = TEXT_PX) }],
            SkeletonKind::Channels => {
                let row = if mobile::is_phone() { SkeletonRowOf::TouchChannel } else { SkeletonRowOf::Channel };
                let name = ui! { view(style = SkeletonServer()) { Bar(width = 120.0, height = TEXT_PX) } };
                std::iter::once(name)
                    .chain(names(2, row, 18.0))
                    .chain([ui! { Heading(over = SkeletonHeadingOver::Channels, width = 88.0) }])
                    .chain(names(5, row, 18.0))
                    .collect()
            }
            SkeletonKind::Messages => (0..20)
                // idealyst-lint-disable-next-line prefer-keyed-list -- shapes never change places
                .map(|nth| {
                    let (name, lines) = TALK[nth % TALK.len()];
                    let lines: Vec<_> =
                        std::iter::once(name).chain(lines.iter().copied()).map(|width| (width, TEXT_PX)).collect();
                    ui! { Row(of = SkeletonRowOf::Message, picture = 40.0, lines = lines) }
                })
                .collect(),
            SkeletonKind::Directs => {
                names(7, if mobile::is_phone() { SkeletonRowOf::TouchDirect } else { SkeletonRowOf::Direct }, 32.0)
            }
            SkeletonKind::Friends => {
                let rows: Vec<Element> = NAMES
                    .iter()
                    .flat_map(|name| {
                        let lines = vec![(*name, TEXT_PX), (56.0, SMALL_PX)];
                        [ui! { view(style = FriendRule()) {} }, ui! { Row(of = SkeletonRowOf::Friend, picture = 32.0, lines = lines) }]
                    })
                    .collect();
                vec![
                    ui! { Heading(over = SkeletonHeadingOver::Friends, width = 96.0) },
                    ui! { view(style = SkeletonInset()) { rows } },
                ]
            }
            SkeletonKind::Pins => TALK[..2]
                .iter()
                .map(|(name, lines)| {
                    let lines = vec![(*name, TEXT_PX), (lines[0], TEXT_PX)];
                    ui! { Row(of = SkeletonRowOf::Pin, picture = 32.0, lines = lines) }
                })
                .collect(),
            SkeletonKind::Gifs => vec![ui! {
                view(style = GifColumns()) {
                    Tiles(heights = [128.0, 176.0, 112.0])
                    Tiles(heights = [168.0, 104.0, 144.0])
                }
            }],
            SkeletonKind::Members => std::iter::once(ui! { Heading(over = SkeletonHeadingOver::Members, width = 72.0) })
                .chain(names(9, SkeletonRowOf::Member, 32.0))
                .collect(),
        }
    }
}

/// `count` rows with a name in each.
fn names(count: usize, of: SkeletonRowOf, picture: f32) -> Vec<Element> {
    (0..count)
        // idealyst-lint-disable-next-line prefer-keyed-list -- shapes never change places
        .map(|nth| ui! { Row(of = of, picture = picture, lines = vec![(NAMES[nth % NAMES.len()], TEXT_PX)]) })
        .collect()
}

#[component]
pub fn Skeleton(#[prop(static)] kind: SkeletonKind) -> Element {
    let group: Ref<ViewHandle> = Ref::new();
    let light = AnimatedValue::new(0.0);
    light.bind(group, AnimProp::Opacity);
    let to = |opacity, ms| TweenTo::new(opacity, Duration::from_millis(ms)).ease_in_out();
    let show = SequenceFactory::new().then(Wait::new(Duration::from_millis(WAIT_MS))).then(to(1.0, SHOW_MS));
    if untrack(|| reduce_motion().get()) {
        light.animate(show);
    } else {
        let breath = SequenceFactory::new().then(to(DIM, BREATH_MS)).then(to(1.0, BREATH_MS));
        light.animate(show.then(LoopFactory::new(breath, Repeat::Forever)));
    }
    let shapes = kind.shapes();
    ui! {
        view(style = SkeletonGroup().fit(kind.fit())) { shapes }
            .bind(group)
            .a11y_role(Role::ProgressBar)
            .a11y_label(kind.says())
    }
}

/// A line of text, with round ends: a circle when it is as high as wide. It
/// ends where its box does.
#[component]
fn Bar(#[prop(static)] width: f32, #[prop(static)] height: f32) -> Element {
    ui! {
        view(style = StyleRules {
            width: Some(px(width)),
            max_width: Some(pct(100.0)),
            height: Some(px(height)),
            flex_shrink: Some(crate::avatar_chip::grow(0.0)),
            background: Some(col(theme::BG_SELECTED)),
            ..rounded(height / 2.0)
        }) {}
    }
}

/// A column of pictures, as wide as the room there is.
#[component]
fn Tiles(#[prop(static)] heights: [f32; 3]) -> Element {
    let tiles: Vec<Element> = heights
        // idealyst-lint-disable-next-line prefer-keyed-list -- shapes never change places
        .map(|height| ui! {
            view(style = StyleRules { height: Some(px(height)), background: Some(col(theme::BG_SELECTED)), ..rounded(6.0) }) {}
        })
        .into();
    ui! { view(style = GifColumn()) { tiles } }
}

/// The line over a part of a list.
#[component]
fn Heading(#[prop(static)] over: SkeletonHeadingOver, #[prop(static)] width: f32) -> Element {
    ui! { view(style = SkeletonHeading().over(over)) { Bar(width = width, height = HEADING_PX) } }
}

/// One row of a list: a round picture, and `lines` (width, height) beside it.
#[component]
fn Row(
    #[prop(static)] of: SkeletonRowOf,
    #[prop(static)] picture: f32,
    #[prop(static)] lines: Vec<(f32, f32)>,
) -> Element {
    let bars: Vec<Element> =
        // idealyst-lint-disable-next-line prefer-keyed-list -- shapes never change places
        lines.into_iter().map(|(width, height)| ui! { Bar(width = width, height = height) }).collect();
    ui! {
        view(style = SkeletonRow().of(of)) {
            Bar(width = picture, height = picture)
            view(style = SkeletonBars()) { bars }
        }
    }
}
