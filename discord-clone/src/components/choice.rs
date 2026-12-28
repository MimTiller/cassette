//! Picking from a few options: a chip ([`ChoiceChip`]), a card that also says
//! what the option is for ([`ChoiceCard`]), a line with a ring in front of it
//! ([`ChoiceLine`]), a picture in a frame ([`ChoicePicture`]) or a colour
//! ([`ChoiceColor`]). A picked one stays lit.

use std::rc::Rc;

use runtime_core::accessibility::{AccessibilityTraits, Role};
use runtime_core::{
    component, memo, rx, signal, ui, Color, Element, IconData, Memo, Signal, StyleRules,
    Tokenized,
};

use crate::avatar_chip::grow;
use crate::icon_button::Press;
use crate::style_helpers::rounded;
use crate::styles::{
    ChipBox, ChipBoxFill, ChipLabel, ChipLabelTone, ChoiceAbout, ChoiceBox, ChoiceBoxFill, ChoiceDot, ChoiceFrame,
    ChoiceFrameEdge, ChoiceLineBox, ChoiceLineBoxFill, ChoiceLineName, ChoiceLineNameTone, ChoiceLines, ChoiceName,
    ChoiceNameTone, ChoicePictureBox, ChoicePictureName, ChoicePictureNameTone, ChoiceRing, ChoiceRingPicked,
    ChoiceText, ColorFrame, ColorFrameEdge,
};
use crate::theme;
use crate::tooltip::Tooltip;

const GLYPH_PX: f32 = 22.0;
/// The corners of a colour inside its frame.
const COLOR_RADIUS: f32 = 6.0;

fn checked(chosen: bool) -> AccessibilityTraits {
    if chosen { AccessibilityTraits::CHECKED } else { AccessibilityTraits::empty() }
}

/// The look of an option while it is picked, under the pointer, or at rest.
pub(crate) fn look<T>(chosen: Memo<bool>, hovered: Signal<bool>, picked: T, lit: T, rest: T) -> T {
    match (chosen.get(), hovered.get()) {
        (true, _) => picked,
        (false, true) => lit,
        (false, false) => rest,
    }
}

/// An option called `label`. Its `role` is `Checkbox` where several can be
/// picked at once.
#[component]
pub fn ChoiceChip(
    #[prop(static)] test_id: &'static str,
    label: String,
    #[prop(static, default = Role::RadioButton)] role: Role,
    chosen: bool,
    #[prop(static)] on_press: Press,
) -> Element {
    let chosen = memo(move || chosen.get());
    let hovered = signal(false);
    let fill = rx!(look(chosen, hovered, ChipBoxFill::Chosen, ChipBoxFill::Lit, ChipBoxFill::Rest));
    let tone = rx!(if chosen.get() { ChipLabelTone::Chosen } else { ChipLabelTone::Rest });
    ui! {
        pressable(
            on_click = move || on_press.run(),
            on_hover = move |over| hovered.set(over),
            style = ChipBox().fill(fill),
            test_id = test_id,
            a11y_role = role,
            a11y_state = move || checked(chosen.get()),
        ) {
            text(style = ChipLabel().tone(tone)) { label }
        }
    }
}

/// An option called `label`, with `about` under it.
#[component]
pub fn ChoiceCard(
    #[prop(static)] test_id: &'static str,
    #[prop(static, default = icons_lucide::CIRCLE)] glyph: IconData,
    #[prop(static)] label: &'static str,
    #[prop(static)] about: &'static str,
    chosen: bool,
    #[prop(static)] on_press: Press,
) -> Element {
    let chosen = memo(move || chosen.get());
    let hovered = signal(false);
    let fill = rx!(look(chosen, hovered, ChoiceBoxFill::Chosen, ChoiceBoxFill::Lit, ChoiceBoxFill::Rest));
    let tone = rx!(if chosen.get() { ChoiceNameTone::Chosen } else { ChoiceNameTone::Rest });
    let tint = move || theme::live(if chosen.get() { theme::TEXT_STRONG } else { theme::TEXT_MUTED });
    ui! {
        pressable(
            on_click = move || on_press.run(),
            on_hover = move |over| hovered.set(over),
            style = ChoiceBox().fill(fill),
            test_id = test_id,
            a11y_role = Role::RadioButton,
            a11y_state = move || checked(chosen.get()),
        ) {
            icon(data = glyph, color = tint, size = GLYPH_PX)
            view(style = ChoiceText()) {
                text(style = ChoiceName().tone(tone)) { label }
                text(style = ChoiceAbout()) { about }
            }
        }
    }
}

/// An option called `label` on a line of its own.
#[component]
pub fn ChoiceLine(
    #[prop(static)] test_id: &'static str,
    #[prop(static)] label: String,
    chosen: bool,
    #[prop(static)] on_press: Press,
) -> Element {
    let chosen = memo(move || chosen.get());
    let hovered = signal(false);
    let fill = rx!(look(chosen, hovered, ChoiceLineBoxFill::Chosen, ChoiceLineBoxFill::Lit, ChoiceLineBoxFill::Rest));
    let ring = rx!(if chosen.get() { ChoiceRingPicked::Yes } else { ChoiceRingPicked::No });
    let tone = rx!(if chosen.get() { ChoiceLineNameTone::Chosen } else { ChoiceLineNameTone::Rest });
    ui! {
        pressable(
            on_click = move || on_press.run(),
            on_hover = move |over| hovered.set(over),
            style = ChoiceLineBox().fill(fill),
            test_id = test_id,
            a11y_role = Role::RadioButton,
            a11y_state = move || checked(chosen.get()),
        ) {
            view(style = ChoiceRing().picked(ring)) {
                if chosen.get() {
                    view(style = ChoiceDot(), test_id = "choice-dot") {}
                }
            }
            text(style = ChoiceLineName().tone(tone)) { label }
        }
    }
}

/// One of `options` (what it is called, and its value), as lines under each
/// other. `on_pick` gets the value of the one that was pressed.
#[component]
pub fn ChoiceList(
    #[prop(static)] options: Vec<(&'static str, u32)>,
    #[prop(required)] picked: Signal<u32>,
    #[prop(required)] on_pick: Rc<dyn Fn(u32)>,
) -> Element {
    ui! {
        view(style = ChoiceLines()) {
            for option in options.iter(), key = option.1 {{
                let (label, value) = *option;
                let on_pick = on_pick.clone();
                ui! {
                    ChoiceLine(label = label, chosen = rx!(picked.get() == value), on_press = move || on_pick(value))
                }
            }}
        }
        .a11y_role(Role::RadioGroup)
    }
}

/// An option shown by a picture (`children`) in a frame, with its name under
/// it.
#[component]
pub fn ChoicePicture(
    #[prop(static)] test_id: &'static str,
    #[prop(static)] label: String,
    chosen: bool,
    #[prop(static)] on_press: Press,
    children: Vec<Element>,
) -> Element {
    let chosen = memo(move || chosen.get());
    let hovered = signal(false);
    let edge = rx!(look(chosen, hovered, ChoiceFrameEdge::Chosen, ChoiceFrameEdge::Lit, ChoiceFrameEdge::Rest));
    let tone = rx!(if chosen.get() || hovered.get() {
        ChoicePictureNameTone::Lit
    } else {
        ChoicePictureNameTone::Rest
    });
    ui! {
        pressable(
            on_click = move || on_press.run(),
            on_hover = move |over| hovered.set(over),
            style = ChoicePictureBox(),
            test_id = test_id,
            a11y_role = Role::RadioButton,
            a11y_state = move || checked(chosen.get()),
        ) {
            view(style = ChoiceFrame().edge(edge)) { children }
            text(style = ChoicePictureName().tone(tone)) { label }
        }
    }
}

/// A colour to pick; the pointer brings up what it is called.
#[component]
pub fn ChoiceColor(
    #[prop(static)] test_id: &'static str,
    #[prop(static)] label: &'static str,
    #[prop(required)] color: Tokenized<Color>,
    chosen: bool,
    #[prop(static)] on_press: Press,
) -> Element {
    let chosen = memo(move || chosen.get());
    let hovered = signal(false);
    let edge = rx!(look(chosen, hovered, ColorFrameEdge::Chosen, ColorFrameEdge::Lit, ColorFrameEdge::Rest));
    ui! {
        Tooltip(label = label) {
            pressable(
                on_click = move || on_press.run(),
                on_hover = move |over| hovered.set(over),
                style = ColorFrame().edge(edge),
                test_id = test_id,
                a11y_label = label,
                a11y_role = Role::RadioButton,
                a11y_state = move || checked(chosen.get()),
            ) {
                view(style = StyleRules { flex_grow: Some(grow(1.0)), background: Some(color), ..rounded(COLOR_RADIUS) }) {}
            }
        }
    }
}
