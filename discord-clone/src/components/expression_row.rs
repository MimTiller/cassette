//! `ExpressionRow`: one of a server's own emoji or stickers on its settings
//! page: the picture, its name in a field, and the buttons to rename and to
//! delete it.

use std::rc::Rc;

use runtime_core::{component, memo, rx, signal, ui, Element, ObjectFit, StyleRules, Tokenized};

use crate::controls::on_enter;
use crate::form::Form;
use crate::icon_button::Press;
use crate::picture::{NameTile, Picture};
use crate::style_helpers::{px, text_field_style};
use crate::styles::{DialogError, ExpressionLine, ExpressionName, FormButtons, FriendRule, SettingsNote};
use crate::text_button::{ButtonKind, ButtonSize, TextButton};

/// `image` is drawn `size` wide, with `about` under the field that holds its
/// `name`. `rename` stores what was typed there, and its form says how that
/// goes; `on_delete` asks before it deletes.
#[component]
pub fn ExpressionRow(
    #[prop(static)] test_id: &'static str,
    #[prop(static)] image: String,
    #[prop(static)] size: f32,
    #[prop(static)] name: String,
    #[prop(static)] about: String,
    #[prop(required)] rename: Rc<dyn Fn(Form, String)>,
    #[prop(static)] on_delete: Press,
) -> Element {
    let form = Form::new();
    let Form { busy, error } = form;
    let typed = signal(name.clone());
    let stored = name.clone();
    let changed = memo(move || typed.with(|typed| !typed.trim().is_empty() && typed.trim() != stored));
    let save = Press::from(move || {
        if changed.get() {
            rename(form, typed.get().trim().to_string());
        }
    });
    let enter = save.clone();
    let failed = memo(move || error.with(|why| !why.is_empty()));
    let has_about = !about.is_empty();
    let tile = name.clone();
    let face = ui! {
        Picture(
            test_id = "expression-picture",
            src = image,
            alt = name,
            style = StyleRules {
                width: Some(px(size)),
                height: Some(px(size)),
                flex_shrink: Some(Tokenized::Literal(0.0)),
                object_fit: Some(ObjectFit::Contain),
                ..Default::default()
            },
            instead = move || ui! { NameTile(name = tile.clone(), size = size) },
        )
    };
    ui! {
        view {
            view(style = FriendRule()) {}
            view(style = ExpressionLine(), test_id = test_id) {
                { face }
                view(style = ExpressionName()) {
                    text_input(
                        value = typed,
                        on_change = move |name: String| typed.set(name),
                        placeholder = "Name",
                        style = text_field_style(),
                        test_id = "expression-name",
                    )
                        .a11y_label("Name")
                        .on_key_down(on_enter(move || enter.run()))
                    if has_about {
                        text(style = SettingsNote()) { about.clone() }
                    }
                    if failed.get() {
                        text(style = DialogError()) { move || error.get() }
                    }
                }
                view(style = FormButtons()) {
                    TextButton(
                        test_id = "expression-rename",
                        label = rx!((if busy.get() { "Saving…" } else { "Rename" }).to_string()),
                        kind = ButtonKind::Secondary,
                        size = ButtonSize::Small,
                        disabled = rx!(busy.get() || !changed.get()),
                        on_press = save,
                    )
                    TextButton(
                        test_id = "expression-delete",
                        label = "Delete",
                        kind = ButtonKind::Secondary,
                        size = ButtonSize::Small,
                        on_press = on_delete,
                    )
                }
            }
        }
    }
}
