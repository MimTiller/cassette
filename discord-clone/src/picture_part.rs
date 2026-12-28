//! `PicturePart`: the part of a form that holds a picture, such as the
//! account's avatar or the server's icon. The platform's own file dialog picks
//! it. On the web a still one is then positioned in the frame it will fill
//! (`avatar_crop`), which also makes it small enough to be stored. One that
//! moves is stored as it was picked, since drawing it anew would leave it a
//! single frame. The profile's banner is picked the same way ([`ask_picture`]).

use std::rc::Rc;

use file_picker::{FilePicker, MediaKind, PickOutcome, PickRequest};
use runtime_core::{component, rx, ui, Element, ScopeAlive};

use crate::avatar_crop::Frame;
use crate::dialog::DialogPart;
use crate::form::Form;
use crate::profile_settings::encode_small_image;
use crate::styles::{FormButtons, PictureRow, PictureTools, SettingsNote};
use crate::text_button::{ButtonKind, TextButton};

/// A picture the user picked.
enum Picked {
    /// To be positioned first.
    #[cfg(target_arch = "wasm32")]
    Still(crate::avatar_crop::Picked),
    /// The `data:` URL to store.
    Ready(String),
}

/// What can be picked.
#[cfg(target_arch = "wasm32")]
pub(crate) const NOTE: &str =
    "PNG, JPEG or WebP, up to 20 MB. You can position it after picking. A GIF can have up to 8 MB and keeps moving.";
#[cfg(not(target_arch = "wasm32"))]
pub(crate) const NOTE: &str = "PNG, JPEG or WebP, up to 256 KB, or a GIF, up to 8 MB.";

/// Let the user pick a picture: its kind as the platform names it, and its
/// bytes. `None` when they closed the file dialog.
pub(crate) async fn pick_file() -> Result<Option<(String, Vec<u8>)>, String> {
    let picked = FilePicker::new().pick(PickRequest::media(MediaKind::Images)).await;
    let PickOutcome::Picked(files) = picked.map_err(|e| format!("file picker: {e}"))? else { return Ok(None) };
    let Some(file) = files.first() else { return Ok(None) };
    let bytes = file.read_all().await.map_err(|e| format!("could not read the file: {e}"))?;
    Ok(Some((file.mime().to_string(), bytes)))
}

/// Let the user pick a picture that will fill `frame`.
#[cfg_attr(not(target_arch = "wasm32"), expect(unused_variables))]
async fn pick(frame: Frame) -> Result<Option<Picked>, String> {
    let Some((mime, bytes)) = pick_file().await? else { return Ok(None) };
    #[cfg(target_arch = "wasm32")]
    if !crate::emoji_upload::animated(&bytes) {
        use crate::profile_settings::{accepted_mime, WRONG_KIND};
        let mime = accepted_mime(&mime, &bytes).ok_or(WRONG_KIND)?;
        if bytes.len() > crate::avatar_crop::MAX_SOURCE_BYTES {
            return Err("That picture is over 20 MB.".to_string());
        }
        return Ok(Some(Picked::Still(crate::avatar_crop::load(bytes, mime, frame).await?)));
    }
    Ok(Some(Picked::Ready(encode_small_image(&mime, &bytes)?)))
}

/// Let the user pick a picture, and position it in `frame` if it is a still
/// one on the web. `done` gets the `data:` URL to store, `failed` why there is
/// none. Nothing comes of it when `page` was closed meanwhile.
pub(crate) fn ask_picture(
    page: &ScopeAlive,
    frame: Frame,
    failed: impl Fn(String) + 'static,
    done: impl Fn(String) + 'static,
) {
    runtime_core::spawn_then_in(page, pick(frame), move |picked| match picked {
        #[cfg(target_arch = "wasm32")]
        Ok(Some(Picked::Still(picture))) => crate::avatar_crop::open(picture, done),
        Ok(Some(Picked::Ready(url))) => done(url),
        Ok(None) => {}
        Err(why) => failed(why),
    });
}

/// The part called `label`: `children` show the picture, and buttons `change`
/// it and `remove` it while it is `there`; each is a test id and its words.
/// `save` stores the picked one, a `data:` URL, or takes it off, and `form`
/// says how that goes.
#[component]
pub(crate) fn PicturePart(
    #[prop(static)] label: &'static str,
    #[prop(static)] change: (&'static str, &'static str),
    #[prop(static)] remove: (&'static str, &'static str),
    there: bool,
    #[prop(required)] form: Form,
    #[prop(required)] save: Rc<dyn Fn(Option<String>)>,
    children: Vec<Element>,
) -> Element {
    let Form { busy, error } = form;
    let page = ScopeAlive::current();
    let store = save.clone();
    let pick_one = move || {
        if busy.get() {
            return;
        }
        error.set(String::new());
        let store = store.clone();
        ask_picture(&page, Frame::Circle, move |why| error.set(why), move |url| store(Some(url)));
    };
    ui! {
        DialogPart(label = label, error = error) {
            view(style = PictureRow()) {
                children
                view(style = PictureTools()) {
                    view(style = FormButtons()) {
                        TextButton(
                            test_id = change.0,
                            label = rx!(if busy.get() { "Saving…" } else { change.1 }.to_string()),
                            disabled = busy,
                            on_press = pick_one,
                        )
                        if there.get() {
                            TextButton(
                                test_id = remove.0,
                                label = remove.1,
                                kind = ButtonKind::Link,
                                disabled = busy,
                                on_press = {
                                    let save = save.clone();
                                    move || save(None)
                                },
                            )
                        }
                    }
                    text(style = SettingsNote()) { NOTE }
                }
            }
        }
    }
}
