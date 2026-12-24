//! `profile_settings` — the Profile page of the settings: the display name and
//! "About me" (stored with `set_profile` from the bar that shows up once one
//! of them was changed), and the avatar (`PicturePart`), stored with
//! `set_avatar`. Beside the fields stands the card that others see
//! (`ProfilePreview`).
//!
//! Also the encoding of picked files, which the message box and the server's
//! icon share.

use std::rc::Rc;

use crate::backend::ABOUT_MAX;
use crate::dialog::{DialogField, DialogPart};
use crate::form::Form;
use crate::icon_button::Press;
use crate::picture_part::PicturePart;
use crate::profile_preview::ProfilePreview;
use crate::settings_suite::settings_card;
use crate::style_helpers::{px, text_field_style};
use crate::styles::{LengthNote, LengthNoteTone, ProfileColumns, ProfileForm, SettingsPage};
use crate::unsaved_bar::UnsavedBar;
use runtime_core::accessibility::AccessibilityProps;
use runtime_core::{component, memo, rx, signal, ui, untrack, Element, IntoElement, Signal, StyleRules};

const ABOUT_ROWS: u32 = 5;
const ABOUT_PAD: f32 = 8.0;

/// Make `picture`, a `data:` URL, the account's avatar, or take the avatar off.
fn save_avatar(form: Form, picture: Option<String>) {
    let done = if picture.is_some() { "Avatar changed" } else { "Avatar removed" };
    form.send(crate::auth::update_avatar(picture), done, |()| {});
}

// --- avatar upload plumbing (picker callback + robot hook share these) -----

/// The backend's avatar URL cap (`AVATAR_MAX_BYTES` in discord-server's auth
/// layer) — the whole `data:<mime>;base64,…` URL must fit it. Enforced
/// client-side so the rejection shows inline instead of a pointless RPC.
pub(crate) const AVATAR_URL_MAX_BYTES: usize = 256 * 1024;

/// The most a picture that moves may have, which is stored as it was picked:
/// the server's cap for pictures.
const MOVING_MAX_BYTES: usize = 8 * 1024 * 1024;

const B64_ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Base64-encode `data` (standard alphabet, padded). The app crate carries no
/// `base64` dependency — avatars are tiny and the encoder is fifteen lines.
pub(crate) fn b64_encode(data: &[u8]) -> String {
    let out_len = (data.len() + 2) / 3 * 4;
    let mut out: Vec<u8> = Vec::new();
    out.reserve(out_len);
    for chunk_start in 0..data.len().div_ceil(3) {
        let i = chunk_start * 3;
        let b0 = data[i];
        let b1 = if i + 1 < data.len() { data[i + 1] } else { 0 };
        let b2 = if i + 2 < data.len() { data[i + 2] } else { 0 };
        let v = (u32::from(b0) << 16) | (u32::from(b1) << 8) | u32::from(b2);
        out.push(B64_ALPHABET[((v >> 18) & 63) as usize]);
        out.push(B64_ALPHABET[((v >> 12) & 63) as usize]);
        out.push(B64_ALPHABET[((v >> 6) & 63) as usize]);
        out.push(B64_ALPHABET[(v & 63) as usize]);
    }
    match data.len() % 3 {
        1 => {
            let n = out.len();
            out[n - 2] = b'=';
            out[n - 1] = b'=';
        }
        2 => {
            let n = out.len();
            out[n - 1] = b'=';
        }
        _ => {}
    }
    String::from_utf8(out).unwrap()
}

/// Decode standard padded base64 (the robot hooks' argument; the picker path
/// never needs it).
pub fn b64_decode(s: &str) -> Result<Vec<u8>, String> {
    let mut out: Vec<u8> = Vec::new();
    let mut acc: u32 = 0;
    let mut bits: u32 = 0;
    for i in 0..s.len() {
        let byte = s.as_bytes()[i];
        if byte == b'=' {
            break;
        }
        if byte.is_ascii_whitespace() {
            continue;
        }
        let sextet = B64_ALPHABET.iter().position(|x| *x == byte).ok_or("bad base64 character")?;
        acc = (acc << 6) | sextet as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((acc >> bits) & 0xFF) as u8);
        }
    }
    Ok(out)
}

/// Canonicalize the picker's reported `mime` (possibly empty /
/// `application/octet-stream`) against the backend's accepted set, falling
/// back to magic-byte sniffing. `Some(mime)` = one of the four accepted
/// `data:image/…` kinds, `None` = rejected.
pub(crate) fn accepted_mime(mime: &str, bytes: &[u8]) -> Option<&'static str> {
    // The accepted set is exactly the backend's (`avatar_is_valid_spec`).
    const ACCEPTED: [&'static str; 4] = ["image/png", "image/jpeg", "image/webp", "image/gif"];
    let lowered = mime.to_ascii_lowercase();
    if lowered == "image/jpg" {
        return Some("image/jpeg");
    }
    if let Some(hit) = ACCEPTED.iter().find(|m| **m == lowered.as_str()) {
        return Some(hit);
    }
    if bytes.starts_with(b"\x89PNG") {
        return Some("image/png");
    }
    if bytes.starts_with(b"\xFF\xD8\xFF") {
        return Some("image/jpeg");
    }
    if bytes.starts_with(b"GIF8") {
        return Some("image/gif");
    }
    if bytes.len() >= 12 && bytes.starts_with(b"RIFF") && bytes[8..12].starts_with(b"WEBP") {
        return Some("image/webp");
    }
    None
}

/// Why a file is refused that is no picture of the accepted kinds.
pub(crate) const WRONG_KIND: &str = "Pick a PNG, JPEG, WebP or GIF picture.";

/// Encode a picture, checked against the backend's kinds and its cap for
/// avatars and server icons, into the data URL that is stored. `Err` says why
/// not.
pub(crate) fn encode_small_image(mime: &str, bytes: &[u8]) -> Result<String, String> {
    let kind = accepted_mime(mime, bytes).ok_or(WRONG_KIND)?;
    let moving = crate::emoji_upload::animated(bytes);
    if moving && bytes.len() > MOVING_MAX_BYTES {
        return Err("That picture is over 8 MB.".to_string());
    }
    let url = format!("data:{};base64,{}", kind, b64_encode(bytes));
    if !moving && url.len() > AVATAR_URL_MAX_BYTES {
        return Err("That picture is over 256 KB.".to_string());
    }
    Ok(url)
}

// --- message-attachment upload plumbing (app.rs composer shares these) ----

/// Per-image decoded cap the backend enforces on channel-message attachments
/// (`MAX_ATTACHMENT_BYTES` in discord-server's realtime layer) — mirrored
/// client-side so an oversized pick rejects visibly, not in a dropped frame.
const ATTACHMENT_MAX_BYTES: usize = 2 * 1024 * 1024;

/// Max images one message may carry (`MAX_ATTACHMENTS_PER_MESSAGE`).
pub const ATTACHMENT_MAX_COUNT: usize = 10;

/// Largest file one message attachment may be. The server takes 50 MB; the client holds the bytes base64-encoded in memory
/// while staging and sending, so it stops at 25 MB.
pub const ATTACHMENT_FILE_MAX_BYTES: usize = 25 * 1024 * 1024;

/// The mime type for a file the person picked: a sniffed image type first, then the type the picker reported, then one guessed
/// from the extension, else `application/octet-stream`.
pub fn attachment_mime(filename: &str, declared: &str, bytes: &[u8]) -> String {
    if let Some(image) = accepted_mime(declared, bytes) {
        return image.to_string();
    }
    let declared = declared.trim().to_ascii_lowercase();
    if declared.len() <= 100 && declared.contains('/') && declared != "application/octet-stream" {
        return declared;
    }
    let ext = filename.rsplit('.').next().filter(|e| *e != filename).map(|e| e.to_ascii_lowercase()).unwrap_or_default();
    match ext.as_str() {
        "pdf" => "application/pdf",
        "txt" | "log" => "text/plain",
        "md" => "text/markdown",
        "csv" => "text/csv",
        "json" => "application/json",
        "zip" => "application/zip",
        "7z" => "application/x-7z-compressed",
        "tar" => "application/x-tar",
        "gz" => "application/gzip",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "ogg" => "audio/ogg",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        "mov" => "video/quicktime",
        "doc" => "application/msword",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "xls" => "application/vnd.ms-excel",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "rs" => "text/x-rust",
        _ => "application/octet-stream",
    }
    .to_string()
}

/// Validate one picked file for a message and encode it as a `data:<mime>;base64,` URL (the form the send path uploads from).
/// Any type is accepted; the only rules are not empty and at most [`ATTACHMENT_FILE_MAX_BYTES`].
pub fn validate_and_encode_file(filename: &str, declared_mime: &str, bytes: &[u8]) -> Result<String, String> {
    if bytes.is_empty() {
        return Err("That file is empty".to_string());
    }
    if bytes.len() > ATTACHMENT_FILE_MAX_BYTES {
        return Err(format!("File too large (max {} MB)", ATTACHMENT_FILE_MAX_BYTES / 1024 / 1024));
    }
    let mime = attachment_mime(filename, declared_mime, bytes);
    Ok(format!("data:{};base64,{}", mime, b64_encode(bytes)))
}

/// A short size for a file card: "850 B", "12 KB", "3.4 MB".
pub fn human_size(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{} KB", bytes / 1024)
    } else {
        format!("{:.1} MB", bytes as f64 / 1024.0 / 1024.0)
    }
}

/// The same validate + encode as [`encode_small_image`] but against the
/// message-attachment cap (avatars are capped far tighter). Reuses the
/// shared `b64_encode` and `accepted_mime` rather than duplicating them.
pub fn validate_and_encode_attachment(mime: &str, bytes: &[u8]) -> Result<String, String> {
    let kind = accepted_mime(mime, bytes).ok_or("Not a PNG/JPEG/WebP/GIF image — pick an image file")?;
    let url = format!("data:{};base64,{}", kind, b64_encode(bytes));
    if bytes.len() > ATTACHMENT_MAX_BYTES {
        return Err("image too large (max 2 MB)".to_string());
    }
    Ok(url)
}

// The imports of the robot test hook (`avatar.upload`), compiled only into
// robot builds.
runtime_vocabulary::robot_only! {
    use runtime_vocabulary::robot_fn::{RobotArg, RobotCall, RobotFunction, RobotReply, register as robot_register};
    use runtime_shared::__serde_json as robot_json;
}

/// The display name and "About me" that a profile has, as the fields show them:
/// without a display name the username stands in for it.
fn fields_of(display_name: Option<String>, about: String) -> (String, String) {
    (display_name.unwrap_or_default(), about)
}

#[component]
pub fn ProfileSettings() -> Element {
    let form = Form::new();
    let (name, about) = (signal(String::new()), signal(String::new()));
    let (banner, effect) = (signal(None), signal(None));
    // What the server has, once it is known.
    let saved: Signal<Option<(String, String)>> = signal(None);
    let changed = memo(move || saved.get().is_some_and(|saved| saved != (name.get(), about.get())));
    // The server says who is here soon after the start of the app, which may
    // be after this page was opened.
    let page = runtime_core::ScopeAlive::current();
    runtime_core::effect!({
        crate::mentions::people_revision();
        if untrack(move || saved.get().is_some()) {
            return;
        }
        let me = crate::auth::CURRENT_USER_ID.load(std::sync::atomic::Ordering::SeqCst);
        runtime_core::spawn_then_in(&page, crate::backend::get_user_profile(me, None), move |profile| {
            let (Ok(profile), None) = (profile, saved.get()) else { return };
            let fields = fields_of(profile.display_name, profile.about);
            name.set(fields.0.clone());
            about.set(fields.1.clone());
            saved.set(Some(fields));
            banner.set(profile.profile_banner);
            effect.set(profile.profile_effect);
        });
    });
    let save = Press::from(move || {
        let Some(before) = saved.get().filter(|_| changed.get()) else { return };
        let sent = (name.get(), about.get());
        // The other one may have been changed on another device meanwhile.
        let new_name = Some(sent.0.clone()).filter(|name| *name != before.0);
        let new_about = Some(sent.1.clone()).filter(|about| *about != before.1);
        form.send(crate::backend::set_profile(new_name, new_about), "Changes saved", move |stored| {
            let stored = fields_of(stored.display_name, stored.about);
            // What was typed since then is the next change.
            if name.get() == sent.0 {
                name.set(stored.0.clone());
            }
            if about.get() == sent.1 {
                about.set(stored.1.clone());
            }
            saved.set(Some(stored));
        });
    });
    let reset = move || {
        if let Some((saved_name, saved_about)) = saved.get() {
            name.set(saved_name);
            about.set(saved_about);
        }
        form.error.set(String::new());
    };

    let has_avatar = memo(|| {
        crate::mentions::people_revision();
        crate::auth::avatar_for(&crate::mentions::my_username()).is_some()
    });
    let avatar = Form::new();
    let store: Rc<dyn Fn(Option<String>)> = Rc::new(move |picture| save_avatar(avatar, picture));

    // Register the robot test hook so an MCP E2E can call `avatar.upload
    // {mime, data_b64}`, which stores a picture without the native file dialog.
    // Rebuilt per screen open: `robot_fn::register` replaces by name, and the
    // hook is a no-op outside robot builds.
    runtime_vocabulary::robot_only! {
        register_avatar_upload_hook(avatar);
    };

    let name_part = ui! {
        DialogField(
            test_id = "profile-display-name",
            label = "Display name",
            value = name,
            placeholder = crate::auth::current_username(),
            takes_caret = false,
            on_submit = save.clone(),
        )
    };
    let avatar_part = ui! {
        PicturePart(
            label = "Avatar",
            change = ("profile-change-avatar", "Change Avatar"),
            remove = ("profile-remove-avatar", "Remove Avatar"),
            there = has_avatar,
            form = avatar,
            save = store,
        )
    };
    let about_field = runtime_vocabulary::builders::text_area()
        .value(about)
        .on_change(move |typed: String| about.set(typed))
        .placeholder("Tell people about yourself")
        .min_rows(ABOUT_ROWS)
        .max_rows(ABOUT_ROWS)
        .style(StyleRules {
            height: None,
            padding_top: Some(px(ABOUT_PAD)),
            padding_bottom: Some(px(ABOUT_PAD)),
            ..text_field_style()
        })
        .a11y(AccessibilityProps { label: Some("About me".into()), ..Default::default() })
        .test_id("profile-about")
        .build()
        .into_element();
    let length = memo(move || about.with(|about| about.trim().chars().count()));
    let about_part = ui! {
        DialogPart(label = "About me") {
            { about_field }
            text(style = LengthNote().tone(rx!(if length.get() > ABOUT_MAX { LengthNoteTone::Over } else { LengthNoteTone::Fits }))) {
                move || format!("{}/{ABOUT_MAX}", length.get())
            }
        }
    };

    ui! {
        view(style = SettingsPage()) {
            view(style = ProfileColumns()) {
                view(style = ProfileForm()) {
                    { settings_card(String::new(), vec![name_part, avatar_part, about_part]) }
                }
                ProfilePreview(name = name, about = about, banner = banner, effect = effect)
            }
            if changed.get() {
                UnsavedBar(error = form.error, busy = form.busy, on_reset = reset, on_save = save.clone())
            }
        }
    }
}

runtime_vocabulary::robot_only! {
/// Register `avatar.upload {mime, data_b64}` with the robot: a picked picture's
/// way to the server minus the native file-open dialog (which an in-page test
/// cannot tap). `data_b64` is the raw image bytes base64-encoded.
fn register_avatar_upload_hook(form: Form) {
    let hook: RobotCall = Rc::new(
        move |args: &robot_json::Value| -> Result<RobotReply, String> {
            let mime = args.get("mime").and_then(|v| v.as_str()).ok_or("avatar.upload: 'mime' must be a string")?;
            let data_b64 = args.get("data_b64").and_then(|v| v.as_str()).ok_or("avatar.upload: 'data_b64' must be a string")?;
            let url = encode_small_image(mime, &b64_decode(data_b64)?)?;
            if form.busy.is_alive() && form.busy.get() {
                return Err("an avatar upload is already in flight".to_string());
            }
            save_avatar(form, Some(url));
            Ok(RobotReply::Ready(robot_json::Value::Null))
        },
    );
    robot_register(
        RobotFunction {
            name: "avatar.upload",
            doc: "Upload an avatar for the signed-in account from base64 image bytes ({mime, data_b64}), for tests that cannot drive the native file dialog. The Profile page has to be open.",
            args: &[
                RobotArg { name: "mime", ty: "String" },
                RobotArg { name: "data_b64", ty: "String" },
            ],
            returns: "()",
            is_async: false,
            call: Some(hook),
        },
    );
}
}

#[cfg(test)]
mod tests {
    // Encode/validate half of the upload path — the functions the picker
    // callback (and the robot hook) run. The picker dialog itself is OS UI,
    // exercised per the file-picker SDK tests.
    use super::{b64_encode, b64_decode, encode_small_image, accepted_mime, AVATAR_URL_MAX_BYTES, MOVING_MAX_BYTES, validate_and_encode_file, ATTACHMENT_FILE_MAX_BYTES, human_size};

    #[test]
    fn b64_encode_matches_reference_vectors() {
        assert!(b64_encode("".as_bytes()) == "");
        assert!(b64_encode("f".as_bytes()) == "Zg==");
        assert!(b64_encode("fo".as_bytes()) == "Zm8=");
        assert!(b64_encode("foo".as_bytes()) == "Zm9v");
        assert!(b64_encode("foob".as_bytes()) == "Zm9vYg==");
        assert!(b64_encode("fooba".as_bytes()) == "Zm9vYmE=");
    }

    #[test]
    fn b64_roundtrips_through_decode() {
        for len in [0, 1, 2, 3, 4, 5, 255, 256] {
            let data: Vec<u8> = (0..len).map(|i| (((i * 31 + 7) % 256) as u32) as u8).collect();
            let enc = b64_encode(data.as_slice());
            assert!(b64_decode(&enc) == Ok(data));
        }
    }

    #[test]
    fn accepted_mime_covers_backend_set_with_sniffing() {
        assert!(accepted_mime("image/png", "".as_bytes()) == Some("image/png"));
        assert!(accepted_mime("IMAGE/JPG", "".as_bytes()) == Some("image/jpeg"));
        assert!(accepted_mime("application/octet-stream", &[0x89, 0x50, 0x4E, 0x47]) == Some("image/png"));
        assert!(accepted_mime("text/plain", "hello".as_bytes()) == None);
    }

    #[test]
    fn regression_size_cap_enforced_before_rpc() {
        // Just under the cap: accepted; over: refused.
        let room = AVATAR_URL_MAX_BYTES - "data:image/png;base64,".len();
        let fits = "A".repeat(room / 4 * 3);
        assert!(encode_small_image("image/png", fits.as_bytes()).is_ok());
        let big = fits + "AAAA";
        let res = encode_small_image("image/png", big.as_bytes());
        assert!(res.unwrap_err() == "That picture is over 256 KB.");
    }

    #[test]
    fn a_gif_may_be_as_big_as_the_server_takes() {
        let gif = |len: usize| [b"GIF89a".as_slice(), &vec![0; len - 6]].concat();
        assert!(encode_small_image("image/gif", &gif(MOVING_MAX_BYTES)).unwrap().starts_with("data:image/gif;base64,"));
        assert_eq!(encode_small_image("image/gif", &gif(MOVING_MAX_BYTES + 1)).unwrap_err(), "That picture is over 8 MB.");
    }

    #[test]
    fn any_file_type_can_be_attached_up_to_the_size_cap() {
        let url = validate_and_encode_file("report.pdf", "application/pdf", b"%PDF-1.4 hi").unwrap();
        assert!(url.starts_with("data:application/pdf;base64,"));
        // The picker reported nothing useful: the extension decides.
        assert!(validate_and_encode_file("notes.txt", "", b"hello").unwrap().starts_with("data:text/plain;base64,"));
        assert!(validate_and_encode_file("blob.xyz", "application/octet-stream", b"x").unwrap().starts_with("data:application/octet-stream;base64,"));
        // An image is still recognised by its bytes even when it is named oddly.
        assert!(validate_and_encode_file("pic", "application/octet-stream", &[0x89, 0x50, 0x4E, 0x47]).unwrap().starts_with("data:image/png;base64,"));
        assert!(validate_and_encode_file("empty.txt", "text/plain", b"").is_err());
        let big = vec![0u8; ATTACHMENT_FILE_MAX_BYTES + 1];
        assert!(validate_and_encode_file("big.bin", "", &big).unwrap_err().contains("25 MB"));
    }

    #[test]
    fn file_sizes_read_short() {
        assert_eq!(human_size(850), "850 B");
        assert_eq!(human_size(12 * 1024), "12 KB");
        assert_eq!(human_size(3_500_000), "3.3 MB");
    }
}
