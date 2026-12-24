//! The row in the place of messages that are not here: a conversation's older
//! ones, or all of them when they could not be loaded.

use runtime_core::{component, memo, rx, ui, Element};

use crate::app::pages;
use crate::icon_button::Press;
use crate::styles::{MissingRow, MissingText};
use crate::text_button::{ButtonKind, ButtonSize, TextButton};

/// `on_press` asks for them; the button says how that goes.
#[component]
pub fn MissingMessages(#[prop(static)] conversation: i64, #[prop(static)] on_press: Press) -> Element {
    let page = memo(move || pages::of(conversation));
    ui! {
        view(style = MissingRow(), test_id = "missing-messages") {
            if page.get().lost {
                text(style = MissingText()) { "Messages could not be loaded." }
            }
            TextButton(
                test_id = "load-earlier",
                label = rx!(match page.get() {
                    p if p.coming => "Loading…",
                    p if p.lost => "Try Again",
                    _ => "Load earlier messages",
                }.to_string()),
                kind = ButtonKind::Secondary,
                size = ButtonSize::Small,
                disabled = rx!(page.get().coming),
                on_press = on_press,
            )
        }
    }
}
