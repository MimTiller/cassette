//! The page "Emoji" of the server's settings (with Manage Expressions): upload
//! a picture as an emoji, rename or delete one, and see how many of the
//! server's 50 are there.

use std::rc::Rc;

use discord_server::server_emoji::{name_ok, MAX_PER_SERVER};
use runtime_core::{component, memo, signal, ui, Element, ScopeAlive};

use crate::backend::ServerEmoji;
use crate::confirm::Question;
use crate::dialog::DialogField;
use crate::expression_row::ExpressionRow;
use crate::form::{Form, FormFoot};
use crate::icon_button::Press;
use crate::picture_part::pick_file;
use crate::settings_suite::settings_card;
use crate::style_helpers::section_label;
use crate::styles::{SettingsNote, SettingsPage};

const FACE_PX: f32 = 32.0;

/// What is wrong with the name of an emoji, if anything.
fn check(name: &str) -> Option<&'static str> {
    if !name_ok(name) {
        return Some("A name has 2 to 32 letters, digits or underscores.");
    }
    if crate::emoji_data::collides_with_builtin(name) {
        return Some("That name is used by a standard emoji; pick another.");
    }
    None
}

/// Turn a picked picture into the `data:` URL the upload takes. A still one
/// that is bigger than the 128×128 draw box or over 256 KB is shrunk on the
/// browser's canvas; an animated one that is over it is refused, since it
/// would lose its motion there.
pub(crate) async fn encode(mime: &str, bytes: Vec<u8>) -> Result<String, String> {
    if !crate::emoji_upload::animated(&bytes) {
        return crate::emoji_upload::encode_still_resized(bytes, mime).await;
    }
    if bytes.len() > crate::emoji_upload::MAX_BYTES {
        return Err("An animated emoji may have up to 256 KB. Pick a smaller GIF or WebP.".to_string());
    }
    crate::emoji_upload::encode_as_is(mime, &bytes)
}

#[component]
pub(crate) fn EmojiPage(#[prop(static)] server: i64) -> Element {
    let list = memo(|| {
        crate::mentions::revision();
        crate::custom_emoji::list()
    });
    let form = Form::new();
    let name = signal(String::new());
    let named = memo(move || name.with(|name| !name.trim().is_empty()));
    let page = ScopeAlive::current();
    let upload = Press::from(move || {
        if form.busy.get() {
            return;
        }
        let wanted = name.get().trim().to_string();
        if let Some(why) = check(&wanted) {
            form.error.set(why.to_string());
            return;
        }
        form.error.set(String::new());
        runtime_core::spawn_then_in(&page, pick_file(), move |picked| match picked {
            Ok(Some((mime, bytes))) => {
                let sent = async move {
                    let url = encode(&mime, bytes).await?;
                    crate::backend::upload_emoji(server, wanted, url).await
                };
                form.send(sent, "Emoji added", move |_| {
                    name.set(String::new());
                    crate::custom_emoji::load(server);
                });
            }
            Ok(None) => {}
            Err(why) => form.error.set(why),
        });
    });
    let field = ui! {
        DialogField(
            test_id = "emoji-name",
            label = "Emoji name",
            value = name,
            placeholder = "party_cat",
            takes_caret = false,
            on_submit = upload.clone(),
        )
    };
    let foot = ui! {
        FormFoot(
            test_id = "emoji-upload",
            form = form,
            hint = "PNG, JPEG, GIF or WebP, animated or not, up to 256 KB. A still picture may be bigger: it is shrunk.",
            label = "Upload Image",
            ready = named,
            on_press = upload,
        )
    };
    ui! {
        view(style = SettingsPage()) {
            text(style = SettingsNote()) { "Everybody in the server can write these in their messages, as :name:." }
            { settings_card(String::new(), vec![field, foot]) }
            text(style = section_label()) { move || format!("Emoji — {} of {MAX_PER_SERVER}", list.with(Vec::len)) }
            view {
                for emoji in list, key = format!("{} {} {}", emoji.id, emoji.name, emoji.image) {
                    { emoji_row(emoji, server) }
                }
            }
        }
    }
}

// idealyst-lint-disable-next-line prefer-component -- a loop's row, made from an owned record
fn emoji_row(emoji: ServerEmoji, server: i64) -> Element {
    let ServerEmoji { id, name, image, .. } = emoji;
    let rename: Rc<dyn Fn(Form, String)> = Rc::new(move |form, name| {
        if let Some(why) = check(&name) {
            form.error.set(why.to_string());
            return;
        }
        form.send(crate::backend::rename_emoji(id, name), "Emoji renamed", move |_| crate::custom_emoji::load(server));
    });
    let said = name.clone();
    let delete = move || {
        let sure = format!("Delete :{said}:? Messages show its name in its place, and this can't be undone.");
        let question = Question::new("Delete Emoji", "Deleting…", sure, move || crate::backend::delete_emoji(id));
        crate::confirm::ask(question.then(move || crate::custom_emoji::load(server)));
    };
    ui! {
        ExpressionRow(
            test_id = "emoji-row",
            image = image,
            size = FACE_PX,
            name = name,
            rename = rename,
            on_delete = delete,
        )
    }
}
