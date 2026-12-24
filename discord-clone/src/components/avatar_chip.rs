//! `avatar_chip` — the shared avatar chip every surface draws: the user's
//! uploaded image (round-cropped) when the people registry
//! (`crate::auth::avatar_for`) carries a mountable URL, else the colored
//! initial-letter circle.
//!
//! Why one shared helper instead of per-site `image(...)` literals: a surface
//! is often drawn before the client has heard what a person looks like, and
//! people change their picture while they are on screen. The chip and the
//! decoration over it read the registry reactively, so both follow it wherever
//! they show.
//!
//! The web backend refuses to mount an `image()` src it cannot resolve and
//! removes the `src` attribute, so the browser paints a broken-image
//! placeholder whose `alt` text leaks onto the row. The gate here (plus the
//! non-empty base64 body check) keeps such users on the initial chip instead,
//! and so does a picture that passes the gate but does not load (a 404).

use crate::picture::Picture;
use crate::theme;
use crate::style_helpers::{col, px, rounded};
use runtime_core::{
    component, signal, switch, ui, AlignItems, Element, FontWeight, JustifyContent, ObjectFit,
    PointerEvents, Position, StyleRules, Tokenized, TouchPhase, TouchResponse,
};

/// True when `url` may be mounted as an `image()` src: the
/// `image_src::classify` scheme gate, plus a non-empty base64 body (an empty
/// payload decodes to nothing to paint), plus a valid image signature (the
/// PNG/JPEG/WEBP/GIF magic bytes, and for PNG the `IHDR` chunk at offset 12 —
/// a corrupt-stream body decodes fine but paints as a broken image, which is
/// what leaked alt text onto friend/DM rows).
pub fn mountable_avatar_url(url: &str) -> bool {
    // An upload is stored as a path on the backend; the image base turns it
    // into a full URL.
    if url.starts_with("/f/") || url.starts_with("/media/") {
        return true
    }
    let scheme_ok = url.starts_with("data:")
        || url.starts_with("http://")
        || url.starts_with("https://");
    if !scheme_ok {
        return false
    }
    if !url.starts_with("http") {
        match url.find("base64,") {
            Some(i) => {
                let body = &url[i + "base64,".len()..];
                if body.is_empty() {
                    return false
                }
                match crate::profile_settings::b64_decode(body) {
                    Ok(bytes) => signature_ok(&bytes),
                    Err(_) => false,
                }
            }
            None => false,
        }
    } else {
        true
    }
}

/// Magic-number check for the avatar mimes the server accepts
/// (png/jpeg/webp/gif). For PNG the IHDR chunk must sit at offset 12 with the
/// canonical 13-byte length — a corrupt-stream body decodes fine from base64
/// but its chunk table is mangled (length reads 12, type bytes shifted), so it
/// never paints and must fall back to the chip instead of leaking alt text.
fn signature_ok(bytes: &[u8]) -> bool {
    let n = bytes.len();
    let png = n >= 16
        && bytes[0] == 0x89
        && bytes[1] == b'P'
        && bytes[2] == b'N'
        && bytes[3] == b'G'
        && bytes[8] == 0
        && bytes[9] == 0
        && bytes[10] == 0
        && bytes[11] == 13
        && bytes[12] == b'I'
        && bytes[13] == b'H'
        && bytes[14] == b'D'
        && bytes[15] == b'R';
    let jpeg = n >= 3 && bytes[0] == 0xff && bytes[1] == 0xd8 && bytes[2] == 0xff;
    let webp = n >= 12
        && bytes[0] == b'R'
        && bytes[1] == b'I'
        && bytes[2] == b'F'
        && bytes[3] == b'F'
        && bytes[8] == b'W'
        && bytes[9] == b'E'
        && bytes[10] == b'B'
        && bytes[11] == b'P';
    let gif = n >= 6
        && bytes[0] == b'G'
        && bytes[1] == b'I'
        && bytes[2] == b'F'
        && bytes[3] == b'8'
        && (bytes[4] == b'9' || bytes[4] == b'7')
        && bytes[5] == b'a';
    png || jpeg || webp || gif
}

pub fn grow(v: f32) -> Tokenized<f32> {
    Tokenized::Literal(v)
}

/// Avatars smaller than this wear no decoration: the art stops reading.
const DECORATION_MIN_PX: f32 = 24.0;
/// How wide decoration art is, as a multiple of the avatar's size. Its viewBox
/// is 140 square, with the avatar's circle centred in it, 100 across.
const DECORATION_SCALE: f32 = 1.4;
/// Avatars at least this big (the profile card, the settings preview) play
/// their decoration once as they appear.
const DECORATION_GREET_PX: f32 = 64.0;

/// The art for a catalog id (`discord_server::profiles::AVATAR_DECORATIONS`),
/// or `None` for an id this build doesn't know. Each file's root element has
/// `class="still"`, which [`decoration_url`] swaps to start its motion.
pub(crate) fn decoration_svg(id: &str) -> Option<&'static str> {
    match id {
        "cat_ears" => Some(include_str!("../../icons/cat_ears.svg")),
        "cassette_reels" => Some(include_str!("../../icons/cassette_reels.svg")),
        "halo" => Some(include_str!("../../icons/halo.svg")),
        "flower_crown" => Some(include_str!("../../icons/flower_crown.svg")),
        "sparkles" => Some(include_str!("../../icons/sparkles.svg")),
        _ => None,
    }
}

/// `svg` as a mountable URL: moving on a loop while `hovered`, playing once
/// after a press, otherwise still. Each press gets its own URL, because a new
/// URL is what restarts the motion.
pub(crate) fn decoration_url(svg: &str, hovered: bool, presses: u32) -> String {
    let motion = if hovered {
        "moving"
    } else if presses > 0 {
        "once"
    } else {
        "still"
    };
    let root = format!("class=\"{motion}\" data-press=\"{presses}\"");
    crate::app_icon::svg_data_url(&svg.replacen("class=\"still\"", &root, 1))
}

/// The box every avatar on every surface sits in: `size` square and
/// `Position::Relative`, with the chip as its child and `name`'s decoration
/// over it.
///
/// The art follows the people registry, so it appears and changes without the
/// surface rebuilding. It takes no pointer events, so a press on it lands on
/// the avatar, and the frame only watches that press on its way to the
/// surface's own handler. A presence dot goes after this frame in its parent,
/// which keeps the dot on top.
#[component]
fn AvatarFrame(#[prop(static)] name: String, #[prop(static)] size: f32, children: Vec<Element>) -> Element {
    // A signal, not the String, so the closures below stay `Copy`.
    let name = signal(name);
    let hovered = signal(false);
    let presses = signal(u32::from(size >= DECORATION_GREET_PX));
    let overhang = size * (DECORATION_SCALE - 1.0) / 2.0;
    let art = move || {
        crate::mentions::people_revision();
        if size < DECORATION_MIN_PX {
            return None;
        }
        crate::auth::avatar_decoration_for(&name.get()).and_then(|id| decoration_svg(&id))
    };
    ui! {
        view(style = StyleRules {
            position: Some(Position::Relative),
            width: Some(px(size)),
            height: Some(px(size)),
            flex_shrink: Some(grow(0.0)),
            ..Default::default()
        }) {
            { children }
            if art().is_some() {
                image(
                    src = move || {
                        art()
                            .map(|svg| decoration_url(svg, hovered.get(), presses.get()))
                            .unwrap_or_default()
                    },
                    alt = "",
                    style = StyleRules {
                        position: Some(Position::Absolute),
                        left: Some(px(-overhang)),
                        top: Some(px(-overhang)),
                        width: Some(px(size * DECORATION_SCALE)),
                        height: Some(px(size * DECORATION_SCALE)),
                        pointer_events: Some(PointerEvents::None),
                        ..Default::default()
                    },
                    test_id = "avatar-decoration",
                )
            }
        }
        // Presses outlive the hover, so a press whose popup takes the pointer
        // away still plays. Coming back forgets them.
        .on_hover(move |on| {
            hovered.set(on);
            if on {
                presses.set(0);
            }
        })
        .on_touch(move |ev| {
            if ev.phase == TouchPhase::Began {
                presses.set(presses.get() + 1);
            }
            TouchResponse::IGNORED
        })
    }
}

/// The first letter of a name, on a circle of the colour `tint`.
#[component]
fn Initial(#[prop(static)] letter: char, #[prop(static)] tint: String, #[prop(static)] size: f32) -> Element {
    // The accent has a text colour of its own: in a light theme the usual one is dark.
    let ink = if tint == theme::ACCENT { theme::TEXT_ON_ACCENT } else { theme::TEXT_STRONG };
    ui! {
        view(style = StyleRules {
            width: Some(px(size)),
            height: Some(px(size)),
            flex_shrink: Some(grow(0.0)),
            align_items: Some(AlignItems::Center),
            justify_content: Some(JustifyContent::Center),
            background: Some(col(&tint)),
            ..rounded(size / 2.0)
        }) {
            text(style = StyleRules {
                font_size: Some(px(size * 0.44)),
                font_weight: Some(FontWeight::Bold),
                color: Some(col(ink)),
                ..Default::default()
            }) { letter.to_uppercase().to_string() }
        }
    }
}

/// The chip at a given box size (px): the picture of the handle `name`, or the
/// first letter of the name they show on `tint` while there is none to mount.
/// Every avatar is a CIRCLE — the radius
/// is always size/2 and decided here, so a call site cannot reintroduce a
/// rounded square; a surface that wants the chip bigger just passes a bigger
/// size.
pub fn avatar_chip(name: &str, tint: &str, size: f32) -> Element {
    let alt = format!("{name} avatar");
    let tint = tint.to_string();
    let username = name.to_string();
    // Keyed on what is drawn, so news about anyone else leaves the picture be.
    let face = switch(
        move || {
            crate::mentions::people_revision();
            let initial = crate::auth::shown_name(&username).chars().next().unwrap_or('?');
            (crate::auth::avatar_for(&username), initial)
        },
        move |(url, initial)| {
            let (initial, tint) = (*initial, tint.clone());
            ui! {
                Picture(
                    test_id = "avatar-picture",
                    src = url.clone().filter(|url| mountable_avatar_url(url)).unwrap_or_default(),
                    alt = alt.clone(),
                    style = StyleRules {
                        width: Some(px(size)),
                        height: Some(px(size)),
                        flex_shrink: Some(grow(0.0)),
                        object_fit: Some(ObjectFit::Cover),
                        ..rounded(size / 2.0)
                    },
                    instead = move || ui! { Initial(letter = initial, tint = tint.clone(), size = size) },
                )
            }
        },
    );
    ui! { AvatarFrame(name = name, size = size) { face } }
}

#[cfg(test)]
mod avatar_gate_tests {
    use crate::avatar_chip::{decoration_svg, decoration_url, mountable_avatar_url};

    #[test]
    fn every_catalog_decoration_has_art_that_can_move() {
        for id in discord_server::profiles::AVATAR_DECORATIONS {
            let svg = decoration_svg(id).unwrap_or_else(|| panic!("{id} has no art"));
            assert!(svg.contains("class=\"still\""), "{id} has no still root class to swap");
        }
        assert!(decoration_svg("dog_ears").is_none());
    }

    #[test]
    fn decoration_art_moves_on_hover_and_plays_once_per_press() {
        let svg = "<svg class=\"still\"/>";
        assert!(decoration_url(svg, false, 0).contains("class='still'"));
        assert!(decoration_url(svg, true, 0).contains("class='moving'"));
        assert!(decoration_url(svg, false, 1).contains("class='once'"));
        assert!(decoration_url(svg, true, 1).contains("class='moving'"), "hover outranks a press");
        assert_ne!(decoration_url(svg, false, 1), decoration_url(svg, false, 2), "a new press restarts");
        assert_ne!(decoration_url(svg, true, 1), decoration_url(svg, true, 2), "a press restarts the hover loop");
    }

    #[test]
    fn regression_avatar_corrupt_png_chunk_never_mounts() {
        // A seeded account's avatar: base64 decodes but the IHDR chunk length
        // reads 12, not 13 — the PNG never paints, so mounting it showed a
        // broken-image placeholder with leaking alt text on friend/DM rows.
        let corrupt = "data:image/png;base64,iVBORw0KGgoAAAAMSUhEUgAAAAQAAAAECAAAAEbXIXgAAAASSURBVHicY/jPwPAfGTOQLgAAPEAf4eCBd7QAAAAASUVORK5CYII=";
        // A well-formed 1x1 PNG (what the seed scripts upload).
        let good = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQg";
        assert!(!mountable_avatar_url(corrupt), "corrupt chunk stream falls back to the initial chip");
        assert!(mountable_avatar_url(good), "a valid PNG mounts");
        // Scheme gate still holds, and an empty body never mounts.
        assert!(!mountable_avatar_url("not a url"), "no scheme = no mount");
        assert!(!mountable_avatar_url("data:image/png;base64,"), "empty body = no mount");
    }

    #[test]
    fn an_uploaded_picture_mounts_by_its_server_path() {
        // What idea-chat stores for an upload: a path on the server the page came from.
        assert!(mountable_avatar_url("/f/01a29ea793b27182a38d824183b258fc/0ef625f43a004d95a6270ac6"));
        // Both versions of the GIF header are pictures.
        for gif in ["data:image/gif;base64,R0lGODlhAQAB", "data:image/gif;base64,R0lGODdhAQAB"] {
            assert!(mountable_avatar_url(gif), "{gif}");
        }
        // Any other path is not an upload.
        assert!(!mountable_avatar_url("/login"));
        assert!(!mountable_avatar_url("f/no-leading-slash"));
    }
}
