//! The page "Stickers" of the server's settings (with Manage Expressions):
//! upload a picture as a sticker, with a description that the picker's search
//! also finds, rename or delete one, and see how many of the server's 30 are
//! there.

use std::rc::Rc;

use discord_server::stickers::{description_ok, name_ok, MAX_BYTES};
use runtime_core::{component, memo, signal, ui, Element, ScopeAlive, Signal};

use crate::backend::{Sticker, STICKERS_MAX_PER_SERVER};
use crate::confirm::Question;
use crate::dialog::DialogField;
use crate::expression_row::ExpressionRow;
use crate::form::{Form, FormFoot};
use crate::icon_button::Press;
use crate::picture_part::pick_file;
use crate::settings_suite::settings_card;
use crate::style_helpers::section_label;
use crate::styles::{SettingsNote, SettingsPage};

const FACE_PX: f32 = 64.0;

/// What is wrong with the name of a sticker, if anything.
fn check_name(name: &str) -> Option<&'static str> {
    (!name_ok(name)).then_some("A name has 2 to 30 characters, without colons and angle brackets.")
}

fn check(name: &str, description: &str) -> Option<&'static str> {
    let too_long = (!description_ok(description)).then_some("A description has up to 100 characters.");
    check_name(name).or(too_long)
}

#[component]
pub(crate) fn StickersPage(#[prop(static)] server: i64) -> Element {
    let list: Signal<Vec<Sticker>> = signal(Vec::new());
    let form = Form::new();
    let page = ScopeAlive::current();
    // What the server has now. The answer is for the page, whichever row of it
    // was pressed.
    let read = Press::from({
        let page = page.clone();
        move || {
            runtime_core::spawn_then_in(&page, crate::backend::list_stickers(server), move |answer| match answer {
                Ok(stickers) => list.set(stickers),
                Err(why) => form.error.set(why),
            });
        }
    });
    read.run();

    let (name, description) = (signal(String::new()), signal(String::new()));
    let named = memo(move || name.with(|name| !name.trim().is_empty()));
    let after = read.clone();
    let upload = Press::from(move || {
        if form.busy.get() {
            return;
        }
        let (wanted, about) = (name.get().trim().to_string(), description.get().trim().to_string());
        if let Some(why) = check(&wanted, &about) {
            form.error.set(why.to_string());
            return;
        }
        form.error.set(String::new());
        let after = after.clone();
        runtime_core::spawn_then_in(&page, pick_file(), move |picked| match picked {
            Ok(Some((mime, bytes))) => {
                let sent = async move {
                    let url = encode(&mime, &bytes)?;
                    crate::backend::upload_sticker(server, wanted, about, url).await
                };
                form.send(sent, "Sticker added", move |_| {
                    name.set(String::new());
                    description.set(String::new());
                    after.run();
                });
            }
            Ok(None) => {}
            Err(why) => form.error.set(why),
        });
    });
    let field = |test_id: &'static str, label: &'static str, value: Signal<String>, placeholder: &'static str| {
        let upload = upload.clone();
        ui! {
            DialogField(
                test_id = test_id,
                label = label,
                value = value,
                placeholder = placeholder,
                takes_caret = false,
                on_submit = upload,
            )
        }
    };
    let fields = [
        field("sticker-name", "Sticker name", name, "Waving cat"),
        field("sticker-description", "Description", description, "Optional"),
    ];
    let foot = ui! {
        FormFoot(
            test_id = "sticker-upload",
            form = form,
            hint = "PNG, APNG, GIF or WebP, up to 512 KB. It is shown at 160×160.",
            label = "Upload Image",
            ready = named,
            on_press = upload,
        )
    };
    ui! {
        view(style = SettingsPage()) {
            text(style = SettingsNote()) { "Everybody in the server can send these from the sticker picker." }
            { settings_card(String::new(), fields.into_iter().chain([foot]).collect()) }
            text(style = section_label()) { move || format!("Stickers — {} of {STICKERS_MAX_PER_SERVER}", list.with(Vec::len)) }
            view {
                for sticker in list, key = format!("{} {} {}", sticker.id, sticker.name, sticker.image) {
                    { sticker_row(sticker, read.clone()) }
                }
            }
        }
    }
}

// idealyst-lint-disable-next-line prefer-component -- a loop's row, made from an owned record
fn sticker_row(sticker: Sticker, read: Press) -> Element {
    let Sticker { id, name, description, image, .. } = sticker;
    let after = read.clone();
    let rename: Rc<dyn Fn(Form, String)> = Rc::new(move |form, name| {
        if let Some(why) = check_name(&name) {
            form.error.set(why.to_string());
            return;
        }
        let after = after.clone();
        form.send(crate::backend::rename_sticker(id, name), "Sticker renamed", move |()| after.run());
    });
    let said = name.clone();
    let delete = move || {
        let read = read.clone();
        let sure = format!("Delete {said}? This can't be undone.");
        let question = Question::new("Delete Sticker", "Deleting…", sure, move || crate::backend::delete_sticker(id));
        crate::confirm::ask(question.then(move || read.run()));
    };
    ui! {
        ExpressionRow(
            test_id = "sticker-row",
            image = image,
            size = FACE_PX,
            name = name,
            about = description,
            rename = rename,
            on_delete = delete,
        )
    }
}

/// Check a picked sticker image and turn it into the `data:` URL the upload
/// takes. Stickers are PNG (APNG included), GIF or WebP up to 512 KB.
pub(crate) fn encode(mime: &str, bytes: &[u8]) -> Result<String, String> {
    let kind = crate::profile_settings::accepted_mime(mime, bytes)
        .filter(|k| *k != "image/jpeg")
        .ok_or("Stickers must be PNG, APNG, GIF or WebP")?;
    if bytes.len() > MAX_BYTES {
        return Err("Sticker too large (max 512 KB)".to_string());
    }
    Ok(format!("data:{};base64,{}", kind, crate::profile_settings::b64_encode(bytes)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fields_are_checked_like_the_server_does() {
        assert_eq!(check("wave", ""), None);
        assert!(check("w", "").is_some(), "too short");
        assert!(check("wave:", "").is_some(), "holds a colon");
        assert!(check("wave", &"x".repeat(101)).is_some(), "description too long");
    }

    #[test]
    fn jpeg_and_oversize_images_are_refused() {
        let png = b"\x89PNG\r\n\x1a\n0000";
        assert!(encode("image/png", png).unwrap().starts_with("data:image/png;base64,"));
        assert!(encode("image/jpeg", b"\xff\xd8\xff\xe0").is_err());
        let mut big = png.to_vec();
        big.resize(MAX_BYTES + 1, 0);
        assert!(encode("image/png", &big).is_err());
    }
}
