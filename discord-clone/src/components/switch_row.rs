//! `SwitchRow`: a setting that is on or off. All of the row is the control, as
//! the switch at its end is a small thing to hit.

use runtime_core::accessibility::{AccessibilityTraits, Role};
use runtime_core::{component, memo, pressable, rx, ui, Element, IntoElement};

use crate::icon_button::Press;
use crate::styles::{
    ChoiceAbout, ChoiceName, ChoiceText, SwitchKnob, SwitchKnobOn, SwitchLine, SwitchTrack, SwitchTrackDim,
    SwitchTrackOn, SwitchWarning,
};

/// The setting `label`, with what it does (`about`) and a `warning` under it.
/// One that is `disabled` shows its state and takes no press.
#[component]
pub fn SwitchRow(
    #[prop(static)] test_id: &'static str,
    #[prop(static)] label: &'static str,
    #[prop(static)] about: &'static str,
    #[prop(reactive)] warning: Option<&'static str>,
    on: bool,
    disabled: bool,
    #[prop(static)] on_press: Press,
) -> Element {
    let on = memo(move || on.get());
    let disabled = memo(move || disabled.get());
    let track = rx!(if on.get() { SwitchTrackOn::Yes } else { SwitchTrackOn::No });
    let dim = rx!(if disabled.get() { SwitchTrackDim::Yes } else { SwitchTrackDim::No });
    let knob = rx!(if on.get() { SwitchKnobOn::Yes } else { SwitchKnobOn::No });
    let content = vec![
        ui! {
            view(style = ChoiceText()) {
                text(style = ChoiceName()) { label }
                text(style = ChoiceAbout()) { about }
                if let Some(warning) = warning.get() {
                    text(style = SwitchWarning()) { warning }
                }
            }
        },
        ui! {
            view(style = SwitchTrack().on(track).dim(dim)) {
                view(style = SwitchKnob().on(knob)) {}
            }
        },
    ];
    pressable(content, move || on_press.run())
        .disabled(move || disabled.get())
        .with_style(SwitchLine())
        .test_id(test_id)
        .a11y_label(label)
        .a11y_role(Role::Switch)
        .a11y_state(move || if on.get() { AccessibilityTraits::CHECKED } else { AccessibilityTraits::empty() })
        .into_element()
}
