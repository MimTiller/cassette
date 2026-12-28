//! A role as its colour and its name: `RoleChip` where somebody holds it, and
//! `RoleSwitch` where it can be given to them and taken from them.

use icons_lucide::{CHECK, PLUS};
use runtime_core::accessibility::{AccessibilityTraits, Role};
use runtime_core::{component, memo, rx, ui, Color, Element, StyleRules, Tokenized};

use crate::avatar_chip::grow;
use crate::icon_button::Press;
use crate::style_helpers::{col, px, rounded};
use crate::styles::{
    RoleChipBox, RoleChipName, RoleChipNameTone, RoleSwitchBox, RoleSwitchBoxHeld, RoleSwitchBoxTall,
};
use crate::theme;

const DOT_PX: f32 = 10.0;
const MARK_PX: f32 = 12.0;

/// A role's `color`, a hex colour, or `plain` for a role without one.
pub(crate) fn tint(color: &str, plain: &'static str) -> Tokenized<Color> {
    if color.is_empty() { col(plain) } else { theme::fixed(color) }
}

/// The dot in a role's `color`.
fn dot(color: &str) -> StyleRules {
    StyleRules {
        width: Some(px(DOT_PX)),
        height: Some(px(DOT_PX)),
        flex_shrink: Some(grow(0.0)),
        background: Some(tint(color, theme::TEXT_MUTED)),
        ..rounded(DOT_PX / 2.0)
    }
}

/// The chip of the role `name`.
#[component]
pub fn RoleChip(#[prop(static)] name: String, #[prop(static)] color: String) -> Element {
    ui! {
        view(style = RoleChipBox(), test_id = "role-chip") {
            view(style = dot(&color)) {}
            text(style = RoleChipName()) { name }
        }
    }
}

/// The role `name` as a switch, with a tick while it is `held`.
#[component]
pub fn RoleSwitch(
    #[prop(static)] name: String,
    #[prop(static)] color: String,
    held: bool,
    #[prop(static)] on_press: Press,
) -> Element {
    let held = memo(move || held.get());
    let tone = rx!(if held.get() { RoleChipNameTone::Rest } else { RoleChipNameTone::Faint });
    let fill = rx!(if held.get() { RoleSwitchBoxHeld::Yes } else { RoleSwitchBoxHeld::No });
    let tall = rx!(if crate::app::mobile::is_phone() { RoleSwitchBoxTall::Yes } else { RoleSwitchBoxTall::No });
    ui! {
        pressable(
            on_click = move || on_press.run(),
            style = RoleSwitchBox().held(fill).tall(tall),
            test_id = "role-switch",
            a11y_role = Role::Checkbox,
            a11y_state = move || if held.get() { AccessibilityTraits::CHECKED } else { AccessibilityTraits::empty() },
        ) {
            view(style = dot(&color)) {}
            text(style = RoleChipName().tone(tone)) { name }
            icon(
                data = PLUS,
                color = move || theme::live(if held.get() { theme::TEXT_STRONG } else { theme::TEXT_MUTED }),
                size = MARK_PX,
            )
            .data(move || if held.get() { CHECK } else { PLUS })
        }
    }
}
