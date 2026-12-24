//! `JumpToBottomButton`: leads back to the newest message. It floats over the
//! messages' lower right corner while the reader is away from their end.

use runtime_core::{component, ui, Element, Signal};

use crate::icon_button::Press;
use crate::styles::{JumpButton, JumpLabel};
use crate::theme;

#[component]
pub fn JumpToBottomButton(
    /// Whether the reader is away from the newest message.
    #[prop(required)] visible: Signal<bool>,
    #[prop(static)] on_jump: Press,
) -> Element {
    ui! {
        if visible.get() {
            { button(on_jump.clone()) }
        }
    }
}

fn button(on_jump: Press) -> Element {
    ui! {
        pressable(on_click = move || on_jump.run(), style = JumpButton(), test_id = "jump-to-bottom") {
            icon(data = icons_lucide::ARROW_DOWN, color = || theme::live(theme::TEXT_ON_ACCENT), size = 16.0)
            text(style = JumpLabel()) { "Jump to bottom" }
        }
    }
}
