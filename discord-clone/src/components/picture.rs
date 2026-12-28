//! A picture that something else stands in for: while it has no address, and
//! from the moment that it does not load.

use std::rc::Rc;

use runtime_core::{
    component, signal, ui, AlignItems, Element, FontWeight, JustifyContent, Overflow, StyleRules, TextAlign,
};

use crate::avatar_chip::grow;
use crate::style_helpers::{col, px, rounded};
use crate::theme;

/// What is drawn in the place of a picture.
#[derive(Clone)]
pub struct StandIn(Rc<dyn Fn() -> Element>);

impl Default for StandIn {
    fn default() -> Self {
        Self(Rc::new(|| ui! { view() }))
    }
}

impl<F: Fn() -> Element + 'static> From<F> for StandIn {
    fn from(draw: F) -> Self {
        Self(Rc::new(draw))
    }
}

#[component]
pub fn Picture(
    #[prop(static)] test_id: &'static str,
    #[prop(static)] src: String,
    #[prop(static)] alt: String,
    #[prop(required)] style: StyleRules,
    #[prop(static)] instead: StandIn,
) -> Element {
    let lost = signal(src.is_empty());
    let src = crate::auth::media_url(src);
    ui! {
        if lost.get() {
            { (instead.0)() }
        } else {
            image(src = src.clone(), alt = alt.clone(), test_id = test_id, style = style.clone())
                .on_error(move || lost.set(true))
        }
    }
}

/// A name tile from this size on has room for the whole name.
const WHOLE_NAME_PX: f32 = 60.0;
const WHOLE_NAME_FONT_PX: f32 = 12.0;
const TILE_PAD_PX: f32 = 4.0;

/// The stand-in for a server's own emoji or sticker: a tile with its name, or
/// with the first two letters where there is no room for more.
#[component]
pub fn NameTile(#[prop(static)] name: String, #[prop(static)] size: f32) -> Element {
    let whole = size >= WHOLE_NAME_PX;
    let word = if whole { name } else { name.chars().take(2).collect() };
    ui! {
        view(style = StyleRules {
            width: Some(px(size)),
            height: Some(px(size)),
            flex_shrink: Some(grow(0.0)),
            align_items: Some(AlignItems::Center),
            justify_content: Some(JustifyContent::Center),
            padding_left: Some(px(if whole { TILE_PAD_PX } else { 0.0 })),
            padding_right: Some(px(if whole { TILE_PAD_PX } else { 0.0 })),
            overflow: Some(Overflow::Hidden),
            background: Some(theme::well()),
            ..rounded(if whole { 8.0 } else { 4.0 })
        }) {
            text(style = StyleRules {
                font_size: Some(px(if whole { WHOLE_NAME_FONT_PX } else { size * 0.4 })),
                font_weight: Some(FontWeight::SemiBold),
                text_align: Some(TextAlign::Center),
                max_lines: Some(if whole { 3 } else { 1 }),
                color: Some(col(theme::TEXT_MUTED)),
                ..Default::default()
            }) { word }
        }
    }
}
