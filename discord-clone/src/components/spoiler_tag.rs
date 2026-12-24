//! `SpoilerTag`: the part of a message between `||` and `||`. It is covered
//! until a press uncovers it; another press covers it again.

use runtime_core::{component, rx, signal, ui, Element};

use crate::styles::{Spoiler, SpoilerCovered, SpoilerText, SpoilerTextCovered};

#[component]
pub fn SpoilerTag(#[prop(static)] text: String) -> Element {
    let shown = signal(false);
    let ink = rx!(if shown.get() { SpoilerTextCovered::No } else { SpoilerTextCovered::Yes });
    let plate = rx!(if shown.get() { SpoilerCovered::No } else { SpoilerCovered::Yes });
    ui! {
        pressable(on_click = move || shown.update(|shown| !shown), style = Spoiler().covered(plate), test_id = "spoiler") {
            text(style = SpoilerText().covered(ink)) { text }
        }
    }
}
