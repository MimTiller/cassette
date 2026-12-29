//! `CallButton`: a button that changes what this tab sends into its call, or
//! that leaves it. The bar under the voice stage and the strip above the user
//! panel are made of these.

use runtime_core::accessibility::AccessibilityTraits;
use runtime_core::{component, pressable, rx, signal, ui, Element, IconData};

use crate::icon_button::Press;
use crate::styles::{CallButtonBox, CallButtonBoxBody, CallButtonBoxFill};
use crate::theme;
use crate::tooltip::Tooltip;

/// What a press does, which decides how the button looks while it is on.
#[derive(Clone, Copy, Default, PartialEq)]
pub enum Control {
    /// Mutes: its icon is red while on.
    #[default]
    Mute,
    /// Sends a camera or a screen: it is light while on.
    Send,
    /// Hangs up.
    Leave,
}

fn fill(control: Control, on: bool, hovered: bool) -> CallButtonBoxFill {
    match (control, on, hovered) {
        (Control::Leave, _, false) => CallButtonBoxFill::Leave,
        (Control::Leave, _, true) => CallButtonBoxFill::LeaveLit,
        (Control::Send, true, false) => CallButtonBoxFill::On,
        (Control::Send, true, true) => CallButtonBoxFill::OnLit,
        (_, _, true) => CallButtonBoxFill::Lit,
        (_, _, false) => CallButtonBoxFill::Rest,
    }
}

fn tint(control: Control, on: bool) -> &'static str {
    match (control, on) {
        (Control::Mute, true) => theme::DANGER,
        (Control::Send, true) => theme::BG_FLOATING,
        (Control::Leave, _) => theme::TEXT_ON_ACCENT,
        _ => theme::TEXT_STRONG,
    }
}

/// The icon's size on the round buttons of the stage, and on a flat one.
const ROUND_PX: f32 = 22.0;
const FLAT_PX: f32 = 18.0;

/// `label` and `glyph` are for `on` being false, `on_label` and `on_glyph` for
/// true. A `flat` one is as wide as the place it is in.
#[component]
pub fn CallButton(
    #[prop(static)] test_id: &'static str,
    #[prop(static)] control: Control,
    #[prop(static)] label: &'static str,
    #[prop(static)] on_label: &'static str,
    #[prop(static, default = icons_lucide::MIC)] glyph: IconData,
    #[prop(static, default = icons_lucide::MIC)] on_glyph: IconData,
    #[prop(static)] flat: bool,
    /// Stands with others in a `StageGroup`, which is the box they share.
    #[prop(static)] grouped: bool,
    on: bool,
    #[prop(static)] on_press: Press,
) -> Element {
    let hovered = signal(false);
    let says = {
        let on = on.clone();
        rx!(if on.get() { on_label } else { label }.to_string())
    };
    let drawing = {
        let (on, lit) = (on.clone(), on.clone());
        ui! {
            icon(
                data = glyph,
                color = move || theme::live(tint(control, lit.get())),
                size = if flat { FLAT_PX } else { ROUND_PX },
            )
            .data(move || if on.get() { on_glyph } else { glyph })
        }
    };
    let body = match (flat, control) {
        _ if grouped => CallButtonBoxBody::Grouped,
        (true, _) => CallButtonBoxBody::Flat,
        (false, Control::Leave) => CallButtonBoxBody::Long,
        (false, _) => CallButtonBoxBody::Round,
    };
    let filled = {
        let on = on.clone();
        rx!(fill(control, on.get(), hovered.get()))
    };
    let mut button = pressable(vec![drawing], move || on_press.run())
        .on_hover(move |over| hovered.set(over))
        .with_style(CallButtonBox().body(body).fill(filled))
        .test_id(test_id)
        .a11y_label(label);
    if control != Control::Leave {
        button = button.a11y_state(move || if on.get() { AccessibilityTraits::PRESSED } else { AccessibilityTraits::UNPRESSED });
    }
    ui! {
        Tooltip(label = says) { button }
    }
}
