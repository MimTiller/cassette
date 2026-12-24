//! `TextButton`: a labelled button in one of the theme's button colours.
//!
//! Every text button answers the same way: the hand and a change of its fill
//! under the pointer (a link gets a line under it), one step more while it is
//! pressed, and a focus ring, Enter and Space from the keyboard.

use runtime_core::{component, rx, signal, ui, Element};

use crate::icon_button::Press;
use crate::styles::{ButtonBox, ButtonBoxReach, ButtonLabel, ButtonLabelKind, ButtonLabelLine, ButtonLabelSize};

pub use crate::styles::{ButtonBoxKind as ButtonKind, ButtonBoxSize as ButtonSize};

/// The label's colour on a kind of button (the framework's `text` nodes do not
/// inherit their parent's).
fn label_kind(kind: ButtonKind) -> ButtonLabelKind {
    match kind {
        ButtonKind::Primary => ButtonLabelKind::Primary,
        ButtonKind::Secondary => ButtonLabelKind::Secondary,
        ButtonKind::Success => ButtonLabelKind::Success,
        ButtonKind::Destructive => ButtonLabelKind::Destructive,
        ButtonKind::DestructiveConfirm => ButtonLabelKind::DestructiveConfirm,
        ButtonKind::Link => ButtonLabelKind::Link,
    }
}

fn label_size(size: ButtonSize) -> ButtonLabelSize {
    match size {
        ButtonSize::Regular => ButtonLabelSize::Regular,
        ButtonSize::Small => ButtonLabelSize::Small,
    }
}

/// A button saying `label`; `on_press` runs on release. A `wide` one takes the
/// room that is left in its row, and a `disabled` one is dimmed and still.
#[component]
pub fn TextButton(
    #[prop(static)] test_id: &'static str,
    label: String,
    #[prop(static, default = ButtonKind::Primary)] kind: ButtonKind,
    #[prop(static, default = ButtonSize::Regular)] size: ButtonSize,
    #[prop(static)] wide: bool,
    disabled: bool,
    #[prop(static)] on_press: Press,
) -> Element {
    let hovered = signal(false);
    let line = rx!(if hovered.get() && matches!(kind, ButtonKind::Link) {
        ButtonLabelLine::Under
    } else {
        ButtonLabelLine::None
    });
    let reach = if wide { ButtonBoxReach::Wide } else { ButtonBoxReach::Own };
    ui! {
        pressable(
            on_click = move || on_press.run(),
            on_hover = move |over| hovered.set(over),
            disabled = move || disabled.get(),
            style = ButtonBox().kind(kind).size(size).reach(reach),
            test_id = test_id,
        ) {
            text(style = ButtonLabel().kind(label_kind(kind)).size(label_size(size)).line(line)) { label }
        }
    }
}
