//! The line between the messages of two days.

use runtime_core::{component, ui, Element};

use crate::styles::{DateDivider, DateDividerLabel, DateDividerRule};

/// A thin line across the messages, with the `day` that begins under it in its
/// middle ("October 20, 2026").
#[component]
pub fn DayLine(#[prop(static)] day: String) -> Element {
    ui! {
        view(style = DateDivider()) {
            view(style = DateDividerRule()) {}
            text(style = DateDividerLabel()) { day }
            view(style = DateDividerRule()) {}
        }
    }
}
