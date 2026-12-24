//! `Tooltip`: the small name bubble beside a control while the pointer rests
//! on it.
//!
//! It wraps its trigger: the wrapper reports the hover and is what the bubble
//! is anchored to. The bubble is drawn in the overlay layer, so a parent that
//! scrolls or clips (the server rail) cannot cut it off, and it goes away with
//! its trigger. A finger does not hover, so a tap never opens one.

use runtime_core::primitives::overlay::BackdropMode;
use runtime_core::primitives::portal::{AnchorTarget, ElementAlign, ElementSide};
use runtime_core::{component, fragment, signal, ui, view, Element, IntoElement, Ref, ViewHandle};

use crate::styles::{TooltipArrow, TooltipArrowEdge, TooltipBubble, TooltipLabel};

/// The space between the trigger and the bubble unless the caller sets one;
/// the arrow sits in it.
const GAP_PX: f32 = 8.0;

/// `children` with a bubble saying `label` on `side` of them, `gap` pixels
/// away, while the pointer is over them. There is no bubble while `label` is
/// empty.
#[component]
pub fn Tooltip(
    label: String,
    #[prop(static, default = ElementSide::Above)] side: ElementSide,
    #[prop(static, default = GAP_PX)] gap: f32,
    children: Vec<Element>,
) -> Element {
    let hovered = signal(false);
    let trigger: Ref<ViewHandle> = Ref::new();
    let anchor = view(children).bind(trigger).on_hover(move |over| hovered.set(over)).into_element();
    let named = label.clone();
    let shown = move || hovered.get() && !named.get().is_empty();
    let bubble = ui! {
        if shown() {
            anchored_overlay(
                target = AnchorTarget::from(trigger),
                side = side,
                align = ElementAlign::Center,
                offset = gap,
                backdrop = BackdropMode::None,
            ) {
                view(style = TooltipBubble()) {
                    view(style = TooltipArrow().edge(arrow_edge(side))) {}
                    text(style = TooltipLabel()) { label.clone() }
                }
                .a11y_hidden(true)
            }
        }
    };
    fragment(vec![anchor, bubble])
}

/// The bubble's edge that faces a trigger it stands on `side` of.
fn arrow_edge(side: ElementSide) -> TooltipArrowEdge {
    match side {
        ElementSide::Above => TooltipArrowEdge::Bottom,
        ElementSide::Below => TooltipArrowEdge::Top,
        ElementSide::Start => TooltipArrowEdge::Right,
        ElementSide::End => TooltipArrowEdge::Left,
    }
}
