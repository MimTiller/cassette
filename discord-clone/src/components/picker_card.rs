//! `PickerCard`: the card that the pickers over a message box have in common:
//! a search field over what there is to pick.

use runtime_core::{component, ui, Element, Overflow, Signal, StyleRules};

use crate::app::mobile;
use crate::icon_button::Press;
use crate::search_field::SearchField;
use crate::style_helpers::{col, popover_panel, px};
use crate::styles::{PickerSearch, PickerTitleBox, PickerTitleText};
use crate::theme;

pub const CARD_W: f32 = 420.0;
pub const CARD_H: f32 = 440.0;

/// The line around the card, and the scrollbar of a list in it.
const EDGE_PX: f32 = 1.0;
const SCROLLBAR_PX: f32 = 10.0;

/// The card's width: a phone's window is narrower than the card.
pub fn card_width() -> f32 {
    mobile::fit_width(CARD_W)
}

/// What a list that is as wide as the card has for its content.
pub fn list_width() -> f32 {
    card_width() - 2.0 * EDGE_PX - SCROLLBAR_PX
}

/// `children` under a field for `query`. Enter in the field runs `on_enter`.
#[component]
pub fn PickerCard(
    #[prop(static)] test_id: &'static str,
    #[prop(static)] search_id: &'static str,
    /// What the empty field says.
    #[prop(static)] placeholder: &'static str,
    #[prop(required)] query: Signal<String>,
    #[prop(static)] on_enter: Press,
    children: Vec<Element>,
) -> Element {
    ui! {
        view(style = StyleRules {
            width: Some(px(card_width())),
            height: Some(px(CARD_H)),
            background: Some(col(theme::BG_SECONDARY)),
            overflow: Some(Overflow::Hidden),
            ..popover_panel()
        }, test_id = test_id) {
            view(style = PickerSearch()) {
                SearchField(
                    test_id = search_id,
                    query = query,
                    placeholder = placeholder,
                    label = placeholder,
                    takes_caret = mobile::takes_caret(),
                    on_enter = on_enter,
                )
            }
            children
        }
    }
}

/// The title of a section of what there is to pick.
#[component]
pub fn PickerTitle(#[prop(static)] name: String) -> Element {
    ui! {
        view(style = PickerTitleBox()) {
            text(style = PickerTitleText()) { name }
        }
    }
}
