//! The page "Overview" of the server's settings: its name, stored from the bar
//! that shows up once it was changed, and its icon.

use std::rc::Rc;

use runtime_core::{
    component, effect, memo, rx, signal, switch, ui, untrack, AlignItems, Element, FontWeight, JustifyContent,
    ObjectFit, Signal, StyleRules,
};

use crate::avatar_chip::grow;
use crate::dialog::DialogField;
use crate::form::Form;
use crate::icon_button::Press;
use crate::picture::Picture;
use crate::picture_part::PicturePart;
use crate::servers::ServerSummary;
use crate::settings_suite::settings_card;
use crate::style_helpers::{col, px, rounded};
use crate::styles::SettingsPage;
use crate::theme;
use crate::unsaved_bar::UnsavedBar;

const FACE_PX: f32 = 72.0;
const LETTER_PX: f32 = 28.0;

fn face_style() -> StyleRules {
    StyleRules {
        width: Some(px(FACE_PX)),
        height: Some(px(FACE_PX)),
        flex_shrink: Some(grow(0.0)),
        align_items: Some(AlignItems::Center),
        justify_content: Some(JustifyContent::Center),
        background: Some(theme::well()),
        object_fit: Some(ObjectFit::Cover),
        ..rounded(FACE_PX / 2.0)
    }
}

#[component]
pub(crate) fn OverviewPage(#[prop(static)] server: i64, #[prop(required)] servers: Signal<Vec<ServerSummary>>) -> Element {
    // The server as it is now: somebody else may change it too.
    let now = memo(move || servers.with(|all| all.iter().find(|one| one.id == server).cloned()));
    let form = Form::new();
    let stored = now.peek().map(|one| one.name).unwrap_or_default();
    let (name, saved) = (signal(stored.clone()), signal(stored));
    effect!({
        let Some(ServerSummary { name: stored, .. }) = now.get() else { return };
        untrack(move || {
            // The field follows until something else was typed.
            if name.get() == saved.get() {
                name.set(stored.clone());
            }
            saved.set(stored);
        });
    });
    let changed = memo(move || saved.with(|saved| name.with(|name| name.trim() != saved)));
    let save = Press::from(move || {
        if !changed.get() {
            return;
        }
        let typed = name.get();
        let sent = typed.trim().to_string();
        form.send(crate::backend::rename_server(server, sent.clone()), "Changes saved", move |_| {
            // What was typed since then is the next change.
            if name.get() == typed {
                name.set(sent.clone());
            }
            saved.set(sent);
        });
    });
    let reset = move || {
        name.set(saved.get());
        form.error.set(String::new());
    };
    let name_part = ui! {
        DialogField(
            test_id = "server-rename-input",
            label = "Server name",
            value = name,
            placeholder = "Server name",
            takes_caret = false,
            on_submit = save.clone(),
        )
    };

    let icon = Form::new();
    let save_icon: Rc<dyn Fn(Option<String>)> = Rc::new(move |picture| {
        let done = if picture.is_some() { "Icon changed" } else { "Icon removed" };
        icon.send(crate::backend::set_server_icon(server, picture), done, |_| {});
    });
    let picture = memo(move || now.get().and_then(|server| server.icon_url).unwrap_or_default());
    let letter = memo(move || name.with(|name| name.trim().chars().next()).unwrap_or('?').to_string());
    let face = switch(
        move || picture.get(),
        move |src: &String| {
            let letter = move || {
                ui! {
                    view(style = face_style()) {
                        text(style = StyleRules {
                            font_size: Some(px(LETTER_PX)),
                            font_weight: Some(FontWeight::Bold),
                            color: Some(col(theme::TEXT_STRONG)),
                            ..Default::default()
                        }) { move || letter.get() }
                    }
                }
            };
            ui! { Picture(src = src.clone(), alt = "Server icon", style = face_style(), instead = letter) }
        },
    );
    let icon_part = ui! {
        PicturePart(
            label = "Server icon",
            change = ("server-icon-save", "Change Icon"),
            remove = ("server-icon-remove", "Remove Icon"),
            there = rx!(!picture.get().is_empty()),
            form = icon,
            save = save_icon,
        ) {
            face
        }
    };
    ui! {
        view(style = SettingsPage()) {
            { settings_card(String::new(), vec![name_part, icon_part]) }
            if changed.get() {
                UnsavedBar(error = form.error, busy = form.busy, on_reset = reset, on_save = save.clone())
            }
        }
    }
}
