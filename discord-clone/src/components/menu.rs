//! `MenuItem`: one choice in a popup menu.
//!
//! Every menu (a message's, a channel's, the server's, a person's, the status
//! and video menus) is a `menu_panel` of these, so they look alike and answer
//! the pointer the same way: the row under it fills, in red for one that takes
//! something away.

use runtime_core::accessibility::Role;
use runtime_core::{component, icon, memo, pressable, rx, signal, ui, Element, IconData, IntoElement};

use crate::icon_button::Press;
use crate::styles::{MenuHint, MenuHintTone, MenuLabel, MenuLabelTone, MenuRow, MenuRowFill};
use crate::theme;

const GLYPH_PX: f32 = 16.0;

/// A menu row saying `label`, with `hint` in small print under it. `children`
/// (a status dot) go before the label and `glyph` at the row's end.
/// `selected` marks the choice in force; a `disabled` row is dimmed and still.
#[component]
pub fn MenuItem(
    #[prop(static, default = "menu-row")] test_id: &'static str,
    #[prop(static)] label: String,
    #[prop(static)] hint: Option<&'static str>,
    #[prop(static)] glyph: Option<IconData>,
    #[prop(static)] danger: bool,
    #[prop(static)] selected: bool,
    disabled: bool,
    #[prop(static)] on_press: Press,
    children: Vec<Element>,
) -> Element {
    let over = signal(false);
    let off = memo(move || disabled.get());
    let hovered = memo(move || over.get() && !off.get());
    let fill = rx!(match (hovered.get(), danger) {
        (true, true) => MenuRowFill::Danger,
        (true, false) => MenuRowFill::Lit,
        (false, _) if selected => MenuRowFill::Selected,
        (false, _) => MenuRowFill::Rest,
    });
    let tone = rx!(if hovered.get() {
        MenuLabelTone::Lit
    } else if danger {
        MenuLabelTone::Danger
    } else {
        MenuLabelTone::Rest
    });
    let hint_tone = rx!(if hovered.get() { MenuHintTone::Lit } else { MenuHintTone::Rest });

    let mut content = children;
    content.push(ui! {
        view(style = crate::styles::MenuText()) {
            text(style = MenuLabel().tone(tone)) { label }
            if let Some(hint) = hint {
                text(style = MenuHint().tone(hint_tone)) { hint }
            }
        }
    });
    if let Some(glyph) = glyph {
        let color = move || {
            theme::live(if hovered.get() {
                theme::TEXT_ON_ACCENT
            } else if danger {
                theme::DANGER
            } else {
                theme::INTERACTIVE
            })
        };
        content.push(icon(glyph).color(color).size(GLYPH_PX).into_element());
    }
    pressable(content, move || on_press.run())
        .on_hover(move |on| over.set(on))
        .disabled(move || off.get())
        .with_style(MenuRow().fill(fill))
        .test_id(test_id)
        .a11y_role(Role::MenuItem)
        .into_element()
}
