//! `PickRow`: one line of a list to pick from, such as the people a search
//! finds or what can complete a word. A press leaves the caret where it is, so
//! that typing goes on.

use runtime_core::{component, rx, signal, ui, Element};

use crate::app::mobile;
use crate::icon_button::Press;
use crate::styles::{PickLine, PickLineFill, PickLineTall};

/// `marked` is on the line that Enter takes.
#[component]
pub fn PickRow(
    #[prop(static)] test_id: &'static str,
    marked: bool,
    #[prop(static)] on_press: Press,
    children: Vec<Element>,
) -> Element {
    let hovered = signal(false);
    let fill = rx!(match (marked.get(), hovered.get()) {
        (true, _) => PickLineFill::Marked,
        (false, true) => PickLineFill::Lit,
        (false, false) => PickLineFill::Rest,
    });
    ui! {
        pressable(
            on_click = move || on_press.run(),
            preserves_focus = true,
            on_hover = move |over| hovered.set(over),
            style = PickLine().fill(fill).tall(rx!(if mobile::is_phone() { PickLineTall::Yes } else { PickLineTall::No })),
            test_id = test_id,
        ) {
            children
        }
    }
}
