//! Typed `:shortcode:` names become the unicode emoji at send time, so stored
//! messages hold the glyph and every client shows it. The active server's
//! custom emoji stay untouched here — `custom_emoji::encode_draft` turns those
//! into `<:name:id>` tokens right after this runs.

use crate::custom_emoji::{self, Piece};
use crate::emoji_data;

/// Shortcodes whose Discord name differs from the table's name. The table
/// (`emoji_data`) is keyed by the gemoji-style name, which covers most
/// shortcodes; these are the common ones that diverge.
const ALIASES: &[(&str, &str)] = &[
    ("100", "hundred_points"),
    ("+1", "thumbsup"),
    ("-1", "thumbsdown"),
    ("blood_drop", "drop_of_blood"),
    ("chain", "chains"),
    ("cigarette", "smoking"),
    ("cloud_with_lightning_and_rain", "thunder_cloud_and_rain"),
    ("collision", "boom"),
    ("computer", "laptop"),
    ("couch", "couch_and_lamp"),
    ("dashing_away", "dash"),
    ("dolphin", "flipper"),
    ("face_with_hand_over_mouth", "hand_over_mouth"),
    ("face_with_raised_eyebrow", "raised_eyebrow"),
    ("first_place_medal", "1st_place_medal"),
    ("first_quarter_moon_with_face", "first_quarter_moon_face"),
    ("fox_face", "fox"),
    ("glass_of_milk", "milk_glass"),
    ("honeybee", "bee"),
    ("headphones", "headphone"),
    ("hugging_face", "hugs"),
    ("japanese_goblin", "goblin"),
    ("japanese_ogre", "ogre"),
    ("ladybug", "lady_beetle"),
    ("last_quarter_moon_with_face", "last_quarter_moon_face"),
    ("leaf_fluttering_in_wind", "leaves"),
    ("musical_notes", "notes"),
    ("new_moon_with_face", "new_moon_face"),
    ("plead", "pleading_face"),
    ("puzzle_piece", "jigsaw"),
    ("racehorse", "horse2"),
    ("raised_hand", "hand"),
    ("running_shirt_with_sash", "running_shirt"),
    ("satisfied", "laughing"),
    ("sawblade", "carpentry_saw"),
    ("second_place_medal", "2nd_place_medal"),
    ("sign_of_the_horns", "metal"),
    ("shortcake", "cake"),
    ("sleeping_face", "sleeping"),
    ("spiral_shell", "shell"),
    ("spouting_whale", "whale"),
    ("tangerine", "orange"),
    ("telephone", "phone"),
    ("third_place_medal", "3rd_place_medal"),
    ("tools", "hammer_and_wrench"),
    ("v", "victory_hand"),
];

/// The glyph a typed `:name:` names, if the table knows it. Exact match: the
/// table's names are lowercase, so `:SMILE:` is left alone.
fn glyph_for(name: &str) -> Option<&'static str> {
    let resolved = ALIASES
        .iter()
        .find(|(shortcode, _)| *shortcode == name)
        .map(|(_, table_name)| *table_name)
        .unwrap_or(name);
    emoji_data::all_emojis()
        .find(|e| e.name == resolved)
        .map(|e| e.glyph)
}

/// `:shortcode:` → unicode glyph outside code and outside existing
/// `<:name:id>` tokens, for names the server's emoji list doesn't handle
/// (those become tokens in `encode_draft`). Unknown names stay as typed;
/// times like `10:30:45` and URLs fall out because their colon pairs aren't
/// known shortcodes.
pub(crate) fn convert(text: &str) -> String {
    let server_names: Vec<String> = custom_emoji::list().into_iter().map(|e| e.name).collect();
    convert_except(text, &server_names)
}

/// A draft about to go to a direct conversation, where the emoji of a server
/// have no picture.
pub(crate) fn encode_direct_draft(text: &str) -> String {
    convert_except(text, &[])
}

fn convert_except(text: &str, server_names: &[String]) -> String {
    custom_emoji::outside_code(text, |s| {
        custom_emoji::split(s)
            .into_iter()
            .map(|piece| match piece {
                Piece::Emoji { name, id } => format!("<:{name}:{id}>"),
                Piece::Text(t) => convert_plain(&t, server_names),
            })
            .collect()
    })
}

/// One plain run of text (no tokens, no code): swap known `:shortcode:` for
/// their glyph, leave everything else byte for byte.
fn convert_plain(s: &str, server_names: &[String]) -> String {
    let mut out = String::new();
    let mut i = 0;
    while i < s.len() {
        if s[i..].starts_with(':') {
            if let Some(end) = s[i + 1..].find(':') {
                let name = &s[i + 1..i + 1 + end];
                if !name.is_empty() && !server_names.iter().any(|n| n == name) {
                    if let Some(glyph) = glyph_for(name) {
                        out.push_str(glyph);
                        i += end + 2;
                        continue;
                    }
                }
            }
        }
        let c = s[i..].chars().next().unwrap();
        out.push(c);
        i += c.len_utf8();
    }
    out
}

/// A draft about to be sent: typed `:shortcode:` become their glyph first,
/// and the server's own emoji still encode to `<:name:id>` tokens. The send
/// path and the edit-save sites all run this one function, so they cannot
/// drift apart again.
pub(crate) fn encode_draft(text: &str) -> String {
    custom_emoji::encode_draft(&convert(text))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_shortcode_converts() {
        assert_eq!(convert(":smile:"), "\u{1F604}");
        assert_eq!(convert(":thumbsup:"), "\u{1F44D}");
        assert_eq!(convert("hi :smile: there"), "hi \u{1F604} there");
    }

    #[test]
    fn custom_emoji_named_like_shortcode_wins() {
        use crate::backend::ServerEmoji;
        let seed = |names: Vec<(&str, i64)>| {
            custom_emoji::set_list_for_test(
                names
                    .into_iter()
                    .map(|(name, id)| ServerEmoji {
                        id,
                        server_id: 1,
                        name: name.into(),
                        image: format!("/media/{name}"),
                    })
                    .collect(),
            )
        };
        seed(vec![("smile", 42)]);
        // 'smile' is a server emoji now, so it stays `:smile:` for the
        // encoder, which turns it into the token instead of the glyph.
        assert_eq!(encode_draft("hi :smile:"), "hi <:smile:42>");
        // No clash: the built-in shortcode still becomes its glyph.
        assert_eq!(encode_draft(":thumbsup:"), "\u{1F44D}");
        // A direct conversation knows no server emoji.
        assert_eq!(encode_direct_draft("hi :smile:"), "hi \u{1F604}");
        seed(vec![]);
    }

    #[test]
    fn two_shortcodes_in_one_message() {
        assert_eq!(
            convert("lol :smile: and :thumbsup: ok"),
            "lol \u{1F604} and \u{1F44D} ok"
        );
    }

    #[test]
    fn unknown_shortcode_left_alone() {
        assert_eq!(
            convert(":definitely_not_an_emoji:"),
            ":definitely_not_an_emoji:"
        );
        assert_eq!(convert("a :smil: b"), "a :smil: b");
    }

    #[test]
    fn inline_code_span_left_alone() {
        assert_eq!(convert("use `:smile:` in code"), "use `:smile:` in code");
        assert_eq!(convert("` :thumbsup: `"), "` :thumbsup: `");
    }

    #[test]
    fn fenced_block_left_alone() {
        assert_eq!(convert("```\n:smile:\n```"), "```\n:smile:\n```");
        assert_eq!(
            convert("before\n```\n:thumbsup:\n```\nafter"),
            "before\n```\n:thumbsup:\n```\nafter"
        );
    }

    #[test]
    fn url_and_time_left_alone() {
        let text = "see https://example.com:8080/x at 10:30:45";
        assert_eq!(convert(text), text);
    }

    #[test]
    fn adjacent_punctuation_untouched() {
        assert_eq!(
            convert("wow :smile::thumbsup:!"),
            "wow \u{1F604}\u{1F44D}!"
        );
        assert_eq!(convert("hi :smile: !"), "hi \u{1F604} !");
    }

    #[test]
    fn uppercase_shortcode_left_alone() {
        assert_eq!(convert(":SMILE:"), ":SMILE:");
    }
}