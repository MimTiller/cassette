//! `Hint`: what a pane says while it has nothing to show.

use runtime_core::{component, icon, ui, Element, IconData};

use crate::styles::{HintActions, HintBox, HintText};
use crate::theme;

pub use crate::styles::HintBoxPlace as HintPlace;

const GLYPH_PX: f32 = 40.0;

/// `text` in the middle of its pane, under a `glyph` if there is one, with
/// buttons for what can be done about it as children.
#[component]
pub fn Hint(
    text: String,
    #[prop(static)] glyph: Option<IconData>,
    #[prop(static)] place: HintPlace,
    children: Vec<Element>,
) -> Element {
    let has_actions = !children.is_empty();
    ui! {
        view(style = HintBox().place(place)) {
            if let Some(glyph) = glyph {
                icon(glyph).color(|| theme::live(theme::TEXT_MUTED)).size(GLYPH_PX)
            }
            text(style = HintText()) { text }
            if has_actions {
                view(style = HintActions()) { children }
            }
        }
    }
}
