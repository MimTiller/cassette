//! `RailTile`: one round button of the server rail.
//!
//! It answers the pointer by going from a circle to a rounded square, filling
//! with its own colour, dipping under a press, and showing its name beside the
//! rail. The white pill at the rail's edge says the rest: short for unread
//! messages, longer under the pointer, full height for the open one.

use runtime_core::primitives::portal::ElementSide;
use runtime_core::{component, memo, rx, ui, Element, Signal};

use crate::icon_button::Press;
use crate::styles::{
    BadgeText, RailBadge, RailPill, RailPillReach, RailSlot, RailTileBox, RailTileBoxFill, RailTileBoxLit,
};
use crate::tooltip::Tooltip;

pub use crate::styles::RailTileBoxFill as RailFill;

/// From a tile's edge to its tooltip: the rest of the rail and a little more,
/// so the bubble stands clear of the rail.
pub const RAIL_TIP_GAP: f32 = 20.0;

/// A rail tile named `label`, with the pill for its state and `badge` (a count,
/// nothing while empty) over its lower right corner.
///
/// `fill` is what it fills with while the pointer is on it or it is `active`.
/// The caller owns `hovered`, so that `children` can take a colour that reads
/// on that fill.
#[component]
pub fn RailTile(
    #[prop(static)] test_id: &'static str,
    #[prop(static)] label: String,
    #[prop(static)] on_press: Press,
    #[prop(static, default = RailFill::Raised)] fill: RailFill,
    #[prop(required)] hovered: Signal<bool>,
    active: bool,
    unread: bool,
    badge: String,
    children: Vec<Element>,
) -> Element {
    let lit = {
        let active = active.clone();
        memo(move || hovered.get() || active.get())
    };
    let reach = rx!(if active.get() {
        RailPillReach::Open
    } else if hovered.get() {
        RailPillReach::Pointed
    } else {
        RailPillReach::Hidden
    });
    let tile = ui! {
        pressable(
            on_click = move || on_press.run(),
            on_hover = move |over| hovered.set(over),
            style = RailTileBox()
                .lit(rx!(if lit.get() { RailTileBoxLit::On } else { RailTileBoxLit::Off }))
                .fill(rx!(if lit.get() { fill } else { RailTileBoxFill::Rest })),
            test_id = test_id,
            a11y_label = label.clone(),
        ) {
            children
        }
    };
    let count = badge.clone();
    ui! {
        view(style = RailSlot()) {
            view(style = RailPill().reach(reach)) {}
            if unread.get() {
                view(style = RailPill().reach(RailPillReach::Unread), test_id = "rail-unread-dot") {}
            }
            Tooltip(label = label, side = ElementSide::End, gap = RAIL_TIP_GAP) { tile }
            if !badge.get().is_empty() {
                view(style = RailBadge(), test_id = "rail-mention-badge") {
                    text(style = BadgeText()) { count.clone() }
                }
            }
        }
    }
}
