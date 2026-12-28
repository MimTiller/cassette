//! `emoji_autocomplete` — `:shortcode:` completion for the message composer.
//!
//! `shortcode_context` decides when the composer text ends with an open
//! `:shortcode` token, and `suggestions` which emoji match it: at most eight,
//! the active server's custom emoji first. Times like `10:30`, a colon inside
//! a URL, or a colon inside an inline code span or fenced block open nothing.
//! `app/completions.rs` shows them.

use runtime_core::{ui, Element, ObjectFit, StyleRules};

use crate::backend::ServerEmoji;
use crate::emoji_data::{self, Emoji};
use crate::picture::{NameTile, Picture};
use crate::style_helpers::px;

/// Whether `b` may appear in a shortcode: an ASCII letter, a digit or `_`.
fn is_shortcode_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

/// The open `:shortcode:` context at the end of the composer text: `Some`
/// with the shortcode typed so far when the text ends with a colon that
/// starts a word and is followed by at least two shortcode characters that
/// run to the end of the text, outside any code span or fence and outside
/// any URL. `None` means the suggestion list closes — a space, `a:b`,
/// `10:30`, or a colon inside a URL or code all give `None`.
pub(crate) fn shortcode_context(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    // While a context is open the shortcode run reaches the end of the text,
    // so the opening colon is the LAST colon in the text: any earlier colon
    // would carry a non-shortcode `:` inside its own run.
    let p = text.rfind(':')?;
    let after = &text[p + 1..];
    if after.len() < 2 || !after.bytes().all(|b| is_shortcode_byte(b)) {
        return None;
    }
    // Word start: `a:b` and `10:30` keep the colon inside a token.
    if p > 0 && is_shortcode_byte(bytes[p - 1]) {
        return None;
    }
    if in_code(text, p) || in_url(text, p) {
        return None;
    }
    Some(after.to_string())
}

/// Whether position `pos` (always a `:`) sits inside code: a fenced ```
/// block, or an inline span left open by a backtick before `pos`.
fn in_code(text: &str, pos: usize) -> bool {
    if inside_fence(text, pos) {
        return true;
    }
    // Inline spans: an ODD number of backticks before `pos` leaves a span
    // open, so everything after it reads as code.
    text[..pos].matches('`').count() % 2 == 1
}

/// Whether position `pos` sits inside a fenced ``` block: a line whose
/// trimmed text starts with ``` opens the fence, the next one closes it.
fn inside_fence(text: &str, pos: usize) -> bool {
    let mut open = false;
    let mut offset = 0;
    for line in text.split_inclusive('\n') {
        let end = offset + line.len();
        if line.trim_start().starts_with("```") {
            if pos >= offset && pos < end {
                // The marker line itself is fence chrome.
                return true;
            }
            open = !open;
        } else if open && pos >= offset && pos < end {
            return true;
        }
        offset = end;
    }
    false
}

/// Whether position `pos` sits inside a URL: the whitespace-delimited token
/// around it contains `://`. Catches `https://example.com/a:bc`, where the
/// word-start rule alone would let the `:` before `bc` through (`/` is a
/// non-word character).
fn in_url(text: &str, pos: usize) -> bool {
    let start = text[..pos].rfind(char::is_whitespace).map_or(0, |i| i + 1);
    let rest = &text[start..];
    let end = rest
        .find(char::is_whitespace)
        .map_or(text.len(), |i| start + i);
    text[start..end].contains("://")
}

/// One emoji to choose, in the autocomplete or in the picker: a built-in
/// Unicode emoji (inserts its glyph) or the active server's custom emoji
/// (inserts its `:name:`, which the send path turns into the server's
/// `<:name:id>` token).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum EmojiSuggestion {
    BuiltIn {
        name: &'static str,
        glyph: &'static str,
    },
    Custom {
        name: String,
        id: i64,
        image: String,
    },
}

impl From<&'static Emoji> for EmojiSuggestion {
    fn from(emoji: &'static Emoji) -> Self {
        Self::BuiltIn { name: emoji.name, glyph: emoji.glyph }
    }
}

impl From<ServerEmoji> for EmojiSuggestion {
    fn from(emoji: ServerEmoji) -> Self {
        Self::Custom { name: emoji.name, id: emoji.id, image: emoji.image }
    }
}

impl EmojiSuggestion {
    /// The text selecting the row inserts into the composer.
    pub(crate) fn insertion(&self) -> String {
        match self {
            Self::BuiltIn { glyph, .. } => (*glyph).to_string(),
            Self::Custom { name, .. } => format!(":{name}:"),
        }
    }

    /// What a message or a reaction carries for it.
    pub(crate) fn token(&self) -> String {
        match self {
            Self::BuiltIn { glyph, .. } => (*glyph).to_string(),
            Self::Custom { name, id, .. } => format!("<:{name}:{id}>"),
        }
    }

    /// The emoji itself, `size` high.
    pub(crate) fn face(&self, size: f32) -> Element {
        match self {
            Self::BuiltIn { glyph, .. } => ui! {
                text(style = StyleRules {
                    width: Some(px(size)),
                    font_size: Some(px(size * 0.8)),
                    text_align: Some(runtime_core::TextAlign::Center),
                    ..Default::default()
                }) { *glyph }
            },
            Self::Custom { name, image, .. } => {
                let tile = name.clone();
                ui! {
                    Picture(
                        test_id = "own-emoji",
                        src = image.clone(),
                        alt = format!(":{name}:"),
                        style = StyleRules {
                            width: Some(px(size)),
                            height: Some(px(size)),
                            object_fit: Some(ObjectFit::Contain),
                            ..Default::default()
                        },
                        instead = move || ui! { NameTile(name = tile.clone(), size = size) },
                    )
                }
            }
        }
    }

    /// The suggestion's name — its `:shortcode:`.
    pub(crate) fn name(&self) -> &str {
        match self {
            Self::BuiltIn { name, .. } => name,
            Self::Custom { name, .. } => name,
        }
    }

    /// Whether the row is one of the active server's custom emoji.
    pub(crate) fn is_custom(&self) -> bool {
        matches!(self, Self::Custom { .. })
    }
}

/// The built-in emoji that `query` finds by name or keyword, ranked by
/// relevance: the one of that name, then names starting with the query, then
/// names containing it, then keyword (alias) matches, table order within a
/// tier. A keyword-only match never outranks a name match: `:smi` surfaces
/// emoji whose name starts with "smi" before ones that merely carry the
/// keyword "smiling".
pub(crate) fn matching(query: &str) -> Vec<&'static Emoji> {
    // Names are written with `_` where a reader sees a space.
    let query = query.trim().trim_matches(':').to_lowercase().replace(' ', "_");
    let mut found: Vec<_> = emoji_data::all_emojis().filter(|e| emoji_data::matches(&query, e)).collect();
    found.sort_by_key(|e| match e.name {
        name if name == query => 0,
        name if name.starts_with(&query) => 1,
        name if name.contains(&query) => 2,
        _ => 3,
    });
    found
}

/// The suggestion rows for `query`: the active server's custom emoji first
/// (the row marks them), then the built-in ones that match — at most eight
/// rows. Rows that do not match at all are never padded in.
pub(crate) fn suggestions(query: &str, custom: &[ServerEmoji]) -> Vec<EmojiSuggestion> {
    const MAX_ROWS: usize = 8;
    let q = query.to_lowercase();
    let mut out: Vec<EmojiSuggestion> = Vec::new();
    for e in custom {
        if out.len() >= MAX_ROWS {
            break;
        }
        if e.name.to_lowercase().contains(&q) {
            out.push(e.clone().into());
        }
    }
    let room = MAX_ROWS - out.len();
    out.extend(matching(&q).into_iter().take(room).map(EmojiSuggestion::from));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suggestions_custom_first_and_capped() {
        let custom = vec![
            ServerEmoji {
                id: 1,
                server_id: 1,
                name: "partyparrot".into(),
                image: "/media/1.png".into(),
            },
            ServerEmoji {
                id: 2,
                server_id: 1,
                name: "SMILE_custom".into(),
                image: "/media/2.png".into(),
            },
        ];
        // Custom matches come first, case-insensitively, and are marked.
        let got = suggestions("sm", &custom);
        assert!(
            matches!(got[0], EmojiSuggestion::Custom { .. }),
            "custom first"
        );
        assert_eq!(got[0].name(), "SMILE_custom");
        assert!(got
            .iter()
            .all(|s| s.is_custom() || matches!(s, EmojiSuggestion::BuiltIn { .. })));
        // Never more than eight rows, whatever matches.
        assert!(got.len() <= 8);
        assert!(suggestions("e", &custom).len() <= 8);
        // Insertion text: a custom row keeps `:name:`, a built-in is the glyph.
        let custom_row = EmojiSuggestion::Custom {
            name: "x".into(),
            id: 1,
            image: String::new(),
        };
        assert_eq!(custom_row.insertion(), ":x:");
        let grin = suggestions("grinning", &[])
            .into_iter()
            .find(|s| matches!(s, EmojiSuggestion::BuiltIn { name, .. } if *name == "grinning"))
            .expect("grinning is in the built-in table");
        assert_eq!(grin.insertion(), "😀");
    }

    #[test]
    fn smi_query_does_not_return_grinning() {
        // QA integration-2 check 6: `:smi` must not list grinning, grin,
        // laughing or rofl — their names do not contain "smi"; they only
        // carry the keyword "smiling". The built-in table has nine names
        // starting with "smi", so the eight-row cap fills with prefix
        // matches before any keyword-only row could appear.
        let sugg = suggestions("smi", &[]);
        let names: Vec<&str> = sugg.iter().map(|s| s.name()).collect();
        for bad in ["grinning", "grin", "laughing", "rofl"] {
            assert!(
                !names.contains(&bad),
                "`:smi` must not suggest {bad}; got {names:?}"
            );
        }
        assert!(
            names.iter().all(|n| n.starts_with("smi")),
            "every row should match the query by name prefix; got {names:?}"
        );
    }

    #[test]
    fn the_emoji_of_that_name_comes_first() {
        // "heart_eyes" stands before "heart" in the table.
        assert_eq!(matching("heart")[0].name, "heart");
        assert_eq!(matching(" Heart Eyes ")[0].name, "heart_eyes");
    }

    #[test]
    fn ranking_prefers_prefix_then_substring_then_keyword() {
        // `smilin` matches by name prefix: smiling_face_with_hearts,
        // smiling_face_with_tear, smiling_imp; by name substring only:
        // slightly_smiling_face, kissing_smiling_eyes; by keyword only
        // ("smiling"): grinning, smiley, smile, ... Rows come back tier by
        // tier, table order within a tier, and the eight-row cap cuts the
        // keyword tail — a keyword-only row never precedes a name match.
        let sugg = suggestions("smilin", &[]);
        let names: Vec<&str> = sugg.iter().map(|s| s.name()).collect();
        assert_eq!(
            names,
            vec![
                "smiling_face_with_hearts",
                "smiling_face_with_tear",
                "smiling_imp",
                "slightly_smiling_face",
                "kissing_smiling_eyes",
                "grinning",
                "smiley",
                "smile",
            ]
        );
    }
}
