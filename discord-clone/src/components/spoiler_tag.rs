//! `SpoilerTag`: the part of a message between `||` and `||`. It is covered
//! until a press uncovers it; another press covers it again.

use runtime_core::{component, pressable, rx, signal, ui, Element, IntoElement};

use crate::styles::{Spoiler, SpoilerCovered, SpoilerText, SpoilerTextCovered};

#[component]
pub fn SpoilerTag(#[prop(static)] text: String) -> Element {
    let shown = signal(false);
    let ink = rx!(if shown.get() { SpoilerTextCovered::No } else { SpoilerTextCovered::Yes });
    let plate = rx!(if shown.get() { SpoilerCovered::No } else { SpoilerCovered::Yes });
    pressable(
        vec![ui! { text(style = SpoilerText().covered(ink)) { text } }],
        move || shown.update(|shown| !shown),
    )
    .with_style(Spoiler().covered(plate))
    .test_id("spoiler")
    .into_element()
}
