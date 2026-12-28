//! What a profile card and its preview in the settings are made of: the
//! person's banner, or else a strip in their colour, with their picture over
//! its lower edge, their names, and titled parts.

use crate::avatar_chip::{avatar_chip, decoration_url, grow};
use crate::style_helpers::{col, pct, px};
use crate::styles::{
    CardFace, CardFaceRing, CardHandle, CardLabel, CardName, CardText, CARD_BANNER_PX, CARD_FACE_PX, CARD_STRIP_PX,
};
use crate::theme;
use runtime_core::{component, memo, ui, Color, Easing, Element, ObjectFit, Signal, StyleRules, Tokenized, Transition};

/// The art for a catalog id (`discord_server::profiles::PROFILE_BANNERS`), or
/// `None` for an id this build doesn't know. Each file's root element has
/// `class="still"`, which [`banner_url`] swaps to start its motion.
pub(crate) fn banner_svg(id: &str) -> Option<&'static str> {
    match id {
        "night_drive" => Some(include_str!("../../icons/night_drive.svg")),
        "moonlit_cat" => Some(include_str!("../../icons/moonlit_cat.svg")),
        "northern_lights" => Some(include_str!("../../icons/northern_lights.svg")),
        "night_train" => Some(include_str!("../../icons/night_train.svg")),
        "koi_pond" => Some(include_str!("../../icons/koi_pond.svg")),
        "balloon_ride" => Some(include_str!("../../icons/balloon_ride.svg")),
        "mixtape" => Some(include_str!("../../icons/mixtape.svg")),
        "deep_sea" => Some(include_str!("../../icons/deep_sea.svg")),
        "cherry_branch" => Some(include_str!("../../icons/cherry_branch.svg")),
        "paper_dunes" => Some(include_str!("../../icons/paper_dunes.svg")),
        _ => None,
    }
}

/// `svg` as a mountable URL, moving or at rest.
pub(crate) fn banner_url(svg: &str, moving: bool) -> String {
    decoration_url(svg, moving, 0)
}

/// Whether `banner` is a picture of the person's own and no catalog id: the
/// address of an upload, or the `data:` URL of one that is on its way.
pub(crate) fn is_picture(banner: &str) -> bool {
    banner.starts_with('/') || banner.starts_with("data:")
}

/// What `banner` looks like, as an image's source.
fn banner_src(banner: &str) -> Option<String> {
    if is_picture(banner) {
        return Some(banner.to_string());
    }
    banner_svg(banner).map(|svg| banner_url(svg, true))
}

/// How tall the top of a card is with this banner on it.
fn strip_px(banner: Option<&str>) -> f32 {
    if banner.is_some_and(|banner| is_picture(banner) || banner_svg(banner).is_some()) {
        CARD_BANNER_PX
    } else {
        CARD_STRIP_PX
    }
}

/// How the top makes room for a banner.
fn strip_grows() -> Option<Transition> {
    Some(Transition::new(160, Easing::EaseOut))
}

/// The person's highest role colour, or else one of a few tones picked from
/// the name, so that somebody always has the same one.
fn strip_color(name: &str) -> Tokenized<Color> {
    if let Some(hex) = crate::mentions::name_color(name).filter(|c| !c.is_empty()) {
        return theme::fixed(&hex);
    }
    const TONES: [&str; 5] = [theme::ACCENT, theme::SUCCESS, theme::WARNING, theme::DANGER, theme::TEXT_LINK];
    let sum: u32 = name.bytes().map(u32::from).sum();
    col(TONES[(sum % TONES.len() as u32) as usize])
}

/// `name` is the person's handle and `banner` what they have put there: a
/// catalog id or a picture of their own. The children go on their avatar, like
/// the dot that shows whether they are there.
#[component]
pub(crate) fn CardHead(
    #[prop(static)] name: String,
    #[prop(static)] banner: Signal<Option<String>>,
    children: Vec<Element>,
) -> Element {
    let face = avatar_chip(name.as_str(), theme::ACCENT, CARD_FACE_PX);
    let src = memo(move || banner.with(|banner| banner.as_deref().and_then(banner_src)));
    let strip = move || {
        crate::mentions::revision();
        StyleRules {
            height: Some(px(banner.with(|banner| strip_px(banner.as_deref())))),
            height_transition: strip_grows(),
            background: Some(strip_color(&name)),
            ..Default::default()
        }
    };
    ui! {
        view {
            view(style = strip) {
                if src.with(|src| src.is_some()) {
                    image(
                        src = move || src.get().unwrap_or_default(),
                        alt = "",
                        style = StyleRules {
                            width: Some(pct(100.0)),
                            height: Some(pct(100.0)),
                            object_fit: Some(ObjectFit::Cover),
                            ..Default::default()
                        },
                        test_id = "profile-banner",
                    )
                }
            }
            view(style = CardFaceRing()) {
                view(style = CardFace()) {
                    { face }
                    { children }
                }
            }
        }
    }
}

/// The room that a banner takes, for the place under a card. It shrinks as the
/// card grows, so what follows the two never moves.
#[component]
pub(crate) fn RoomForBanner(#[prop(static)] banner: Signal<Option<String>>) -> Element {
    ui! {
        view(style = move || StyleRules {
            height: Some(px(CARD_BANNER_PX - banner.with(|banner| strip_px(banner.as_deref())))),
            height_transition: strip_grows(),
            flex_shrink: Some(grow(0.0)),
            ..Default::default()
        }) {}
    }
}

/// The name a person goes by over their username.
#[component]
pub(crate) fn CardNames(shown: String, #[prop(static)] username: String) -> Element {
    ui! {
        view {
            text(style = CardName()) { move || shown.get() }
            text(style = CardHandle()) { username }
        }
    }
}

/// The lines of `text`, for a `text` each: one alone would run them together.
/// An empty line keeps its height.
fn lines(text: &str) -> Vec<String> {
    let line = |line: &str| if line.trim().is_empty() { "\u{a0}" } else { line }.to_string();
    text.lines().map(line).collect()
}

/// A part of a card under its `title`. There is none while it `says` nothing.
#[component]
pub(crate) fn CardPart(#[prop(static)] title: String, says: String) -> Element {
    let lines = memo(move || lines(&says.get()).into_iter().enumerate().collect::<Vec<_>>());
    ui! {
        if !lines.with(|lines| lines.is_empty()) {
            view {
                text(style = CardLabel()) { title.clone() }
                for line in lines, key = format!("{} {}", line.0, line.1) {
                    text(style = CardText()) { line.1 }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{banner_src, banner_svg, banner_url, lines, strip_color, strip_px, CARD_BANNER_PX, CARD_STRIP_PX};
    use discord_server::profiles::PROFILE_BANNERS;

    #[test]
    fn a_text_keeps_its_lines() {
        assert_eq!(lines("tapes"), ["tapes"]);
        assert_eq!(lines("tapes\r\n\nand cats\n"), ["tapes", "\u{a0}", "and cats"]);
        assert!(lines("").is_empty());
    }

    #[test]
    fn every_catalog_banner_has_art_at_rest() {
        for id in PROFILE_BANNERS {
            let art = banner_svg(id).unwrap_or_else(|| panic!("{id} has no art"));
            assert!(art.contains("class=\"still\""), "{id} would move in the picker");
            assert_ne!(banner_url(art, false), banner_url(art, true));
        }
        assert!(banner_svg("starfield").is_none());
    }

    #[test]
    fn a_picture_of_ones_own_shows_like_a_catalog_banner() {
        for own in ["/f/01a2b3", "data:image/gif;base64,R0lG"] {
            assert_eq!(banner_src(own).as_deref(), Some(own));
            assert_eq!(strip_px(Some(own)), CARD_BANNER_PX);
        }
        assert_eq!(strip_px(Some("koi_pond")), CARD_BANNER_PX);
        // An id of a later version leaves the strip of colour.
        assert_eq!(banner_src("not_drawn_here"), None);
        assert_eq!(strip_px(Some("not_drawn_here")), CARD_STRIP_PX);
    }

    #[test]
    fn a_name_always_gets_the_same_strip() {
        assert_eq!(strip_color("blake"), strip_color("blake"));
        // Different names spread over the palette rather than all sharing one.
        assert!(["b", "c", "d", "e", "f"].iter().any(|n| strip_color(n) != strip_color("a")));
    }
}
