//! The dot on an avatar that says whether somebody is there. The statuses
//! differ in shape as well as in colour: a disc for online, a crescent for
//! idle, a disc with a bar for "do not disturb", a ring for offline.

use crate::style_helpers::{col, px, rounded};
use crate::theme;
use runtime_core::{component, ui, Element, Overflow, Position, StyleRules};

/// The colour role of a status, by the gateway's word for it. An unknown word
/// means offline.
pub fn presence_status_role(status: &str) -> &'static str {
    match status {
        "online" => theme::SUCCESS,
        "away" | "idle" => theme::WARNING,
        "dnd" | "do_not_disturb" => theme::DANGER,
        _ => theme::TEXT_FAINT,
    }
}

/// How big the avatar under the dot is: one in a bar, one in a row, or the one
/// of a card.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum DotSize {
    Bar,
    #[default]
    Row,
    Card,
}

impl DotSize {
    /// The dot's width, that of the ring around it, and how far the dot stays
    /// from the corner of the avatar's box.
    fn measures(self) -> (f32, f32, f32) {
        match self {
            DotSize::Bar => (8.0, 2.0, 0.0),
            DotSize::Row => (10.0, 2.0, 0.0),
            DotSize::Card => (16.0, 4.0, 4.0),
        }
    }
}

/// What is cut out of the dot of a status colour: left, top, width and height,
/// in parts of the dot's width.
fn cut_of(role: &str) -> (f32, f32, f32, f32) {
    match role {
        theme::WARNING => (-0.125, -0.125, 0.75, 0.75),
        theme::DANGER => (0.125, 0.375, 0.75, 0.25),
        theme::TEXT_FAINT => (0.25, 0.25, 0.5, 0.5),
        _ => (0.0, 0.0, 0.0, 0.0),
    }
}

/// The dot at the lower right of an avatar, whose box must be
/// `Position::Relative`. `role` is the colour of the status. `ring` is the
/// colour of what is behind the avatar, so that the dot seems to stand in a
/// hole of the picture.
#[component]
pub fn PresenceDot(
    #[prop(static, default = "presence-dot")] test_id: &'static str,
    #[prop(static)] size: DotSize,
    #[prop(reactive)] role: &'static str,
    #[prop(reactive)] ring: &'static str,
) -> Element {
    let (dot, edge, inset) = size.measures();
    let hole = {
        let ring = ring.clone();
        move || StyleRules {
            position: Some(Position::Absolute),
            right: Some(px(inset - edge)),
            bottom: Some(px(inset - edge)),
            padding_top: Some(px(edge)),
            padding_left: Some(px(edge)),
            width: Some(px(dot + 2.0 * edge)),
            height: Some(px(dot + 2.0 * edge)),
            background: Some(col(ring.get())),
            ..rounded(dot / 2.0 + edge)
        }
    };
    let disc = {
        let role = role.clone();
        move || StyleRules {
            position: Some(Position::Relative),
            width: Some(px(dot)),
            height: Some(px(dot)),
            overflow: Some(Overflow::Hidden),
            background: Some(col(role.get())),
            ..rounded(dot / 2.0)
        }
    };
    let cut = move || {
        let (left, top, width, height) = cut_of(role.get());
        StyleRules {
            position: Some(Position::Absolute),
            left: Some(px(left * dot)),
            top: Some(px(top * dot)),
            width: Some(px(width * dot)),
            height: Some(px(height * dot)),
            background: Some(col(ring.get())),
            ..rounded(height * dot / 2.0)
        }
    };
    ui! {
        view(style = hole, test_id = test_id) {
            view(style = disc) {
                view(style = cut) {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{cut_of, presence_status_role};

    #[test]
    fn every_status_has_a_colour_and_a_shape_of_its_own() {
        let looks = ["online", "idle", "dnd", "offline"].map(|status| {
            let role = presence_status_role(status);
            (role, cut_of(role))
        });
        for (at, one) in looks.iter().enumerate() {
            for other in &looks[at + 1..] {
                assert_ne!(one.0, other.0);
                assert_ne!(one.1, other.1);
            }
        }
    }

    #[test]
    fn an_unknown_status_is_offline() {
        assert_eq!(presence_status_role("elsewhere"), presence_status_role("offline"));
    }
}
