//! `theme_editor` — the "Customise" dialog of the Appearance tab. Every theme
//! card (built-in or custom) opens it from a copy of that theme's palette: a
//! name box, and one row per role showing the role's token name, a small
//! swatch and a hex text input, in `theme::ROLES` order. A valid `#rrggbb`
//! applies live through `theme::set_custom` as the person types, so the whole
//! app previews the palette; an invalid hex shows a red border on its row and
//! is not applied. Save validates with the server's validators and goes
//! through `crate::backend::save_custom_theme`, then keeps the theme active and
//! refreshes the cards. Cancel restores the theme that was active when the
//! editor opened, so a live preview never survives a cancelled edit.

use crate::style_helpers::{col, px, rounded, section_label};
use crate::theme;
use discord_server::custom_themes::{color_ok, name_ok, palette_ok};
use runtime_core::{signal, switch, ui, AlignItems, Element, FlexDirection, Signal, StyleRules};
use std::rc::Rc;

/// The ROLES ranges the groups cover, in storage order: BG, TEXT, other. The
/// role order itself is unchanged; the groups only add headings.
const GROUPS: [(&'static str, usize, usize); 3] = [("BG", 0, 9), ("Text", 9, 16), ("Other", 16, 30)];

/// The editor's state (its signals) and its shared handlers, built once in
/// `appearance_tab` and read by the cards' Customise chips. `Signal` is `Copy`,
/// so the render closures capture copies and stay `Fn` across edits.
pub(crate) struct EditorCx {
    pub(crate) open: Signal<bool>,
    pub(crate) draft: Signal<String>,
    pub(crate) colors: Signal<Vec<String>>,
    pub(crate) err: Signal<String>,
    pub(crate) busy: Signal<bool>,
    pub(crate) open_editor: Rc<dyn Fn(String, String, Vec<String>, bool)>,
    pub(crate) apply_row: Rc<dyn Fn(usize, String)>,
    pub(crate) save: Rc<dyn Fn()>,
    pub(crate) cancel: Rc<dyn Fn()>,
}

/// Wire the editor against the tab's existing signals and handlers. Opening
/// seeds its state from a copy of the card's palette — the name defaults to
/// "<theme> copy" for a built-in and keeps its own name for a custom theme, so
/// Save replaces it — and remembers what was active at open time for Cancel.
pub(crate) fn build_editor_cx(
    active: Signal<theme::ThemeName>,
    custom_active: Signal<Option<String>>,
    customs: Signal<Vec<crate::backend::CustomTheme>>,
    alive: runtime_core::ScopeAlive,
    on_custom: Rc<dyn Fn(crate::backend::CustomTheme)>,
    on_theme: Rc<dyn Fn(theme::ThemeName)>,
) -> EditorCx {
    let open: Signal<bool> = signal(false);
    let draft: Signal<String> = signal(String::new());
    let base: Signal<String> = signal(String::new());
    let colors: Signal<Vec<String>> = signal(Vec::new());
    let err: Signal<String> = signal(String::new());
    let busy: Signal<bool> = signal(false);
    // What was active when the editor opened, for Cancel: the custom theme
    // (None when a built-in was active, whose name is the `active` signal).
    let restore_custom: Signal<Option<crate::backend::CustomTheme>> = signal(None);
    let restore_builtin: Signal<theme::ThemeName> = signal(active.get());

    let open_editor: Rc<dyn Fn(String, String, Vec<String>, bool)> = Rc::new(
        move |name: String, from_base: String, palette: Vec<String>, custom: bool| {
            restore_custom.set(
                custom_active
                    .get()
                    .and_then(|pick| customs.get().into_iter().find(|t| t.name == pick)),
            );
            restore_builtin.set(active.get());
            draft.set(if custom { name } else { format!("{} copy", name) });
            base.set(from_base);
            colors.set(palette);
            err.set(String::new());
            open.set(true);
        },
    );

    // A row edit writes the palette and previews it live; `set_custom` refuses
    // an invalid hex, so an invalid row shows a red border but is never applied.
    let apply_row: Rc<dyn Fn(usize, String)> = {
        let b = base;
        Rc::new(move |i: usize, v: String| {
            let mut palette = colors.get();
            palette[i] = v;
            colors.set(palette.clone());
            theme::set_custom(&b.get(), &palette);
        })
    };

    // Save: validate with the server's validators, then the RPC in the future
    // and every signal write in the callback; a success refreshes the cards and
    // keeps the saved palette active through the same handler the cards use.
    let save: Rc<dyn Fn()> = {
        let al = alive.clone();
        let apply = on_custom.clone();
        Rc::new(move || {
            if busy.get() {
                return;
            }
            let name = draft.get();
            if !name_ok(&name) {
                err.set("a theme name is 2-32 letters, digits, underscores, dashes or spaces".to_string());
                return;
            }
            let palette = colors.get();
            if let Err(e) = palette_ok(&palette) {
                err.set(e);
                return;
            }
            busy.set(true);
            let al = al.clone();
            let apply_ref = apply.clone();
            let bs = base.get();
            runtime_core::spawn_then_in(&al, async move {
                let done = crate::backend::save_custom_theme(name, bs, palette).await;
                let list = if done.is_ok() { crate::backend::list_custom_themes().await.ok() } else { None };
                (done, list)
            }, move |(done, list)| {
                match done {
                    Ok(saved) => {
                        if let Some(list) = list {
                            customs.set(list);
                        }
                        err.set(String::new());
                        open.set(false);
                        apply_ref(saved);
                    }
                    Err(msg) => err.set(msg),
                }
                busy.set(false);
            });
        })
    };

    // Cancel restores the theme active when the editor opened: the built-in
    // through the tab's theme handler, the custom one through its pick handler.
    let cancel: Rc<dyn Fn()> = {
        let apply = on_custom.clone();
        let th = on_theme.clone();
        Rc::new(move || {
            if let Some(t) = restore_custom.get() {
                apply(t);
            } else {
                th(restore_builtin.get());
            }
            err.set(String::new());
            open.set(false);
        })
    };

    EditorCx {
        open,
        draft,
        colors,
        err,
        busy,
        open_editor,
        apply_row,
        save,
        cancel,
    }
}

/// One role row: the token name, the live swatch, and the hex field with a red
/// border while its value is not a valid `#rrggbb` hex.
// idealyst-lint-disable-next-line prefer-component -- matches the theme_card/icon_card idiom in this file
fn editor_row(i: usize, colors: Signal<Vec<String>>, apply: &Rc<dyn Fn(usize, String)>) -> Element {
    let a = apply.clone();
    let token = theme::ROLES[i].1.to_string();
    ui! {
        view(style = StyleRules {
            flex_direction: Some(FlexDirection::Row),
            align_items: Some(AlignItems::Center),
            gap: Some(px(6.0)),
            ..Default::default()
        }, test_id = "theme-editor-row") {
            text(style = StyleRules { font_size: Some(px(12.0)), color: Some(col(theme::TEXT_MUTED)), width: Some(px(150.0)), ..Default::default() }) {
                token
            }
            view(style = move || StyleRules {
                width: Some(px(14.0)),
                height: Some(px(14.0)),
                background: Some(theme::fixed(&colors.get()[i])),
                ..rounded(3.0)
            }) {}
            ui! {
                text_input(
                    value = move || colors.get()[i].clone(),
                    on_change = move |v: String| a(i, v),
                    style = move || {
                        let on = color_ok(&colors.get()[i]);
                        let b = col(if on { theme::DIVIDER } else { theme::DANGER });
                        StyleRules {
                            border_top_color: Some(b.clone()),
                            border_right_color: Some(b.clone()),
                            border_bottom_color: Some(b.clone()),
                            border_left_color: Some(b),
                            ..crate::style_helpers::text_field_style()
                        }
                    },
                    test_id = "theme-editor-input",
                )
            }
        }
    }
}

/// The editor dialog: the name box, the 30 role rows under the group headings,
/// and Save/Cancel, in the small settings-modal look the import dialog uses.
/// Built inside the reactive switch, so only the open dialog is on screen.
// idealyst-lint-disable-next-line prefer-component -- matches the theme_card/icon_card idiom in this file
pub(crate) fn theme_editor_view(ex: &EditorCx) -> Element {
    let o = ex.open;
    let d = ex.draft;
    let e = ex.err;
    let busy = ex.busy;
    let colors = ex.colors;
    let apply = ex.apply_row.clone();
    let save_c = ex.save.clone();
    let cancel_c = ex.cancel.clone();
    let name_style = StyleRules {
        font_size: Some(px(14.0)),
        ..crate::style_helpers::text_field_style()
    };

    ui! {
        switch(move || o.get(), move |open| {
            if !open {
                return ui! { view(style = StyleRules { ..Default::default() }) {} };
            }
            let save = save_c.clone();
            let cancel = cancel_c.clone();
            let name_field = ui! {
                text_input(
                    value = d.clone(),
                    on_change = move |v: String| d.set(v),
                    placeholder = "Theme name",
                    style = name_style.clone(),
                    test_id = "theme-editor-name",
                )
            };
            let mut rows: Vec<Element> = Vec::new();
            for (heading, from, to) in GROUPS.iter() {
                rows.push(ui! { text(style = section_label()) { heading.to_string() } });
                for i in *from..*to {
                    rows.push(editor_row(i, colors, &apply));
                }
            }
            ui! {
                view(style = StyleRules {
                    padding_top: Some(px(16.0)),
                    padding_bottom: Some(px(16.0)),
                    padding_left: Some(px(16.0)),
                    padding_right: Some(px(16.0)),
                    ..crate::style_helpers::modal_card(340.0)
                }, test_id = "theme-editor") {
                    { name_field }
                    scroll_view(style = StyleRules { max_height: Some(px(420.0)), margin_top: Some(px(8.0)), ..Default::default() }) {
                        view(style = StyleRules { flex_direction: Some(FlexDirection::Column), gap: Some(px(6.0)), ..Default::default() }, test_id = "theme-editor-rows") { rows }
                    }
                    ui! { view(style = StyleRules { flex_direction: Some(FlexDirection::Row), gap: Some(px(8.0)), margin_top: Some(px(12.0)), ..Default::default() }) {
                        ui! { button(label = "Save".to_string(), disabled = move || busy.get(), on_click = move || save(), test_id = "theme-editor-save", style = crate::styles::ButtonBox().kind(crate::styles::ButtonBoxKind::Primary)) }
                        ui! { button(label = "Cancel".to_string(), on_click = move || cancel(), test_id = "theme-editor-cancel", style = crate::styles::ButtonBox().kind(crate::styles::ButtonBoxKind::Secondary)) }
                    } }
                    switch(move || e.get(), move |err| crate::settings_suite::card_error_line(&err))
                }
            }
        })
    }
}
