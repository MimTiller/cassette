//! "Import theme": a box for the text that "Copy" puts on the clipboard, read
//! as it is pasted (`theme_io::import_json`).

use std::rc::Rc;

use runtime_core::{component, memo, rx, signal, ui, Element, IntoElement, StyleRules};

use crate::app::mobile;
use crate::backend::CustomTheme;
use crate::form::{Form, FormFoot};
use crate::icon_button::Press;
use crate::settings_suite::settings_card;
use crate::style_helpers::{px, text_field_style};
use crate::styles::{DialogError, SettingsNote};
use crate::text_button::{ButtonKind, TextButton};
use crate::theme_editor::store;
use crate::theme_io::import_json;

const BOX_PX: f32 = 220.0;
const BOX_PAD: f32 = 8.0;

#[component]
pub(crate) fn ThemeImport(
    #[prop(required)] on_saved: Rc<dyn Fn(CustomTheme)>,
    #[prop(static)] on_close: Press,
) -> Element {
    let form = Form::new();
    let text = signal(String::new());
    let is_empty = memo(move || text.with(|text| text.trim().is_empty()));
    let read = memo(move || if is_empty.get() { None } else { Some(text.with(|text| import_json(text))) });
    let wrong = memo(move || match read.get() {
        Some(Err(why)) => why,
        _ => String::new(),
    });
    let warnings = memo(move || match read.get() {
        Some(Ok(theme)) => theme.warnings,
        _ => Vec::new(),
    });
    let save = move || {
        let Some(Ok(theme)) = read.get() else { return };
        let on_saved = on_saved.clone();
        let theme = CustomTheme { name: theme.name, base: theme.base, colors: theme.colors };
        form.send(store(theme, None), "Theme saved", move |theme| on_saved(theme));
    };
    let field = runtime_vocabulary::builders::text_area()
        .value(text)
        .on_change(move |typed: String| text.set(typed))
        .placeholder("Paste a copied theme…".to_string())
        .min_rows(8)
        .max_rows(12)
        .style(StyleRules {
            height: Some(px(BOX_PX)),
            padding_top: Some(px(BOX_PAD)),
            padding_bottom: Some(px(BOX_PAD)),
            ..text_field_style()
        })
        .test_id("theme-import-input")
        .on_handle(|field| {
            if mobile::takes_caret() {
                field.focus();
            }
        })
        .build()
        .into_element();
    let fine = memo(move || wrong.with(|why| why.is_empty()) && warnings.with(|all| all.is_empty()));
    let said = ui! {
        if !fine.get() {
            view {
                if !wrong.with(|why| why.is_empty()) {
                    text(style = DialogError(), test_id = "theme-import-error") { move || wrong.get() }
                }
                for warning in warnings, key = warning.clone() {
                    text(style = SettingsNote(), test_id = "theme-import-warning") { warning }
                }
            }
        }
    };
    let foot = ui! {
        FormFoot(
            test_id = "theme-import-save",
            form = form,
            label = "Save",
            ready = rx!(!is_empty.get()),
            on_press = save,
        ) {
            TextButton(
                test_id = "theme-import-cancel",
                label = "Cancel",
                kind = ButtonKind::Secondary,
                on_press = on_close,
            )
        }
    };
    settings_card("Import theme".to_string(), vec![field, said, foot])
}
