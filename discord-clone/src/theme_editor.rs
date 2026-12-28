//! The editor of a theme of the user's own: its name, and one line per colour
//! in `theme::ROLES` order.
//!
//! The whole app shows the colours as they are typed. Leaving the editor in
//! any way but "Save" puts back what the app wore before.

use std::cell::Cell;
use std::rc::Rc;

use discord_server::custom_themes::{color_ok, palette_ok};
use runtime_core::{component, memo, on_scope_drop, signal, ui, Element, Signal, StyleRules};

use crate::avatar_chip::grow;
use crate::backend::CustomTheme;
use crate::dialog::DialogField;
use crate::form::{Form, FormFoot};
use crate::icon_button::Press;
use crate::settings_suite::settings_card;
use crate::style_helpers::{col, px, section_label, text_field_style};
use crate::styles::{ColorColumn, ColorColumns, ColorGroup, ColorLine, ColorSwatch, ColorToken, EditorFoot};
use crate::text_button::{ButtonKind, TextButton};
use crate::theme;

/// Wide enough for the longest value, `rgba(88, 101, 242, 0.25)`.
const VALUE_PX: f32 = 156.0;

/// The columns of colours: for each its groups, as a heading and the range of
/// `theme::ROLES` under it.
const COLUMNS: [&[(&str, usize, usize)]; 2] = [&[("Background", 0, 9), ("Text", 9, 16)], &[("Other", 16, 30)]];

/// A theme of the user's own, before it is saved.
#[derive(Clone, PartialEq)]
pub(crate) struct Draft {
    /// What it was called when it was saved last; a new one never was.
    pub(crate) saved_as: Option<String>,
    pub(crate) name: String,
    pub(crate) base: String,
    pub(crate) colors: Vec<String>,
}

/// Save `theme`, in the place of the one called `before` if there is one.
pub(crate) async fn store(theme: CustomTheme, before: Option<String>) -> Result<CustomTheme, String> {
    let CustomTheme { name, base, colors } = theme;
    palette_ok(&colors)?;
    if before.as_deref() != Some(name.as_str()) {
        let themes = crate::backend::list_custom_themes().await?;
        if themes.iter().any(|theme| theme.name == name) {
            return Err("a theme with that name already exists".to_string());
        }
        if let Some(before) = before {
            crate::backend::rename_custom_theme(before, name.clone()).await?;
        }
    }
    crate::backend::save_custom_theme(name, base, colors).await
}

#[component]
pub(crate) fn ThemeEditor(
    #[prop(required)] draft: Draft,
    #[prop(required)] on_saved: Rc<dyn Fn(CustomTheme)>,
    #[prop(static)] on_close: Press,
) -> Element {
    let Draft { saved_as, name, base, colors } = draft;
    let title = if saved_as.is_some() { "Edit theme" } else { "New theme" };
    let form = Form::new();
    let (name, colors) = (signal(name), signal(colors));

    let (worn, saved) = (theme::worn(), Rc::new(Cell::new(false)));
    let is_saved = saved.clone();
    on_scope_drop(move || {
        if !is_saved.get() {
            theme::wear(worn);
        }
    });

    let from = base.clone();
    let on_color: Rc<dyn Fn(usize, String)> = Rc::new(move |index, value| {
        let mut all = colors.get();
        all[index] = value;
        // A colour that is not whole yet leaves the app as it is.
        theme::set_custom(&from, &all);
        colors.set(all);
    });
    let save = Press::from(move || {
        let theme = CustomTheme { name: name.get().trim().to_string(), base: base.clone(), colors: colors.get() };
        let (saved, on_saved) = (saved.clone(), on_saved.clone());
        form.send(store(theme, saved_as.clone()), "Theme saved", move |theme| {
            saved.set(true);
            on_saved(theme);
        });
    });

    let field = ui! {
        DialogField(
            test_id = "theme-editor-name",
            label = "Name",
            value = name,
            placeholder = "Theme name",
            takes_caret = false,
            on_submit = save.clone(),
        )
    };
    let lines = ui! {
        view(style = ColorColumns(), test_id = "theme-editor-rows") {
            for column in COLUMNS.iter(), key = column[0].1 {{
                let on_color = on_color.clone();
                ui! {
                    view(style = ColorColumn()) {
                        for group in column.iter(), key = group.1 {{
                            let on_color = on_color.clone();
                            ui! {
                                view(style = ColorGroup()) {
                                    text(style = section_label()) { group.0 }
                                    for index in group.1..group.2, key = index {
                                        ColorRow(index = index, colors = colors, on_color = on_color.clone())
                                    }
                                }
                            }
                        }}
                    }
                }
            }}
        }
    };
    let foot = ui! {
        view(style = EditorFoot()) {
            FormFoot(test_id = "theme-editor-save", form = form, label = "Save", ready = true, on_press = save) {
                TextButton(
                    test_id = "theme-editor-cancel",
                    label = "Cancel",
                    kind = ButtonKind::Secondary,
                    on_press = on_close,
                )
            }
        }
    };
    settings_card(title.to_string(), vec![field, lines, foot])
}

/// The colour of one role: its token's name, a swatch, and its value, with a
/// red edge while that is not a colour.
#[component]
fn ColorRow(
    #[prop(static)] index: usize,
    #[prop(required)] colors: Signal<Vec<String>>,
    #[prop(required)] on_color: Rc<dyn Fn(usize, String)>,
) -> Element {
    let token = theme::ROLES[index].1;
    let value = memo(move || colors.with(|all| all[index].clone()));
    let valid = memo(move || value.with(|value| color_ok(value)));
    let field = move || {
        let edge = col(if valid.get() { theme::DIVIDER } else { theme::DANGER });
        StyleRules {
            width: Some(px(VALUE_PX)),
            border_top_color: Some(edge.clone()),
            border_right_color: Some(edge.clone()),
            border_bottom_color: Some(edge.clone()),
            border_left_color: Some(edge),
            ..text_field_style()
        }
    };
    let swatch = move || StyleRules {
        flex_grow: Some(grow(1.0)),
        background: Some(theme::fixed(&value.get())),
        ..Default::default()
    };
    ui! {
        view(style = ColorLine(), test_id = "theme-editor-row") {
            text(style = ColorToken()) { token.trim_start_matches("color-") }
            view(style = ColorSwatch()) {
                view(style = swatch) {}
            }
            text_input(
                value = value,
                on_change = move |typed: String| on_color(index, typed),
                style = field,
                test_id = "theme-editor-input",
            )
            .a11y_label(token)
        }
    }
}
