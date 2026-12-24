//! The list over the message box: what can stand where the word at the end of
//! the text stands. After an `@` it offers people, everyone and roles, after a
//! `:` emoji, and after a `/` that starts the message its commands.

use super::*;
use crate::backend::ServerEmoji;
use crate::emoji_autocomplete::{shortcode_context, suggestions, EmojiSuggestion};
use crate::mentions::Mentionable;
use crate::pick_row::PickRow;
use crate::slash_commands::{self, Command};
use crate::styles::{
    CompletionAnchor, CompletionHeading, CompletionPanel, PickName, PickNote, PickSign, PICK_FACE_PX,
};
use icons_lucide::{AT_SIGN, SLASH};
use runtime_core::{component, IconData, Memo};

/// The most lines the list has. One more letter finds the others.
const MOST: usize = 8;

#[derive(Clone, Debug, PartialEq)]
enum Offer {
    Mention(Mentionable),
    Emoji(EmojiSuggestion),
    Command(&'static Command),
}

/// Whom and what a message box can name.
#[derive(Clone, Copy)]
pub(crate) enum Names {
    /// The members and roles of the open server, and its emoji.
    Server,
    /// The other people of a direct conversation, by handle.
    People(Memo<Vec<String>>),
}

impl Names {
    fn mentionable(self) -> Vec<Mentionable> {
        match self {
            Names::Server => crate::mentions::completion_pool(),
            Names::People(handles) => handles.get().into_iter().map(Mentionable::Member).collect(),
        }
    }

    fn custom_emoji(self) -> Vec<ServerEmoji> {
        match self {
            Names::Server => crate::custom_emoji::list(),
            Names::People(_) => Vec::new(),
        }
    }
}

/// What is offered for the word at the end of a text.
#[derive(Clone, Debug, Default, PartialEq)]
struct Offers {
    about: &'static str,
    /// The word as far as it is written, with its sign.
    word: String,
    lines: Vec<Offer>,
}

impl Offers {
    fn heading(&self) -> String {
        // The sign alone narrows nothing down.
        if self.word.chars().count() > 1 {
            format!("{} matching {}", self.about, self.word)
        } else {
            self.about.to_string()
        }
    }
}

/// The name being written at the end of `text`: what follows an `@` that
/// starts a word. An address such as `amy@mail` names nobody.
fn mention_query(text: &str) -> Option<&str> {
    let word = text.rsplit(char::is_whitespace).next()?;
    let (before, name) = word.rsplit_once('@')?;
    (!before.ends_with(char::is_alphanumeric)).then_some(name)
}

fn offers(text: &str, names: Names) -> Offers {
    if let Some(name) = mention_query(text) {
        let named = names.mentionable().into_iter().filter(|who| who.begins_with(name));
        return Offers {
            about: "Members",
            word: format!("@{name}"),
            lines: named.take(MOST).map(Offer::Mention).collect(),
        };
    }
    if let Some(name) = shortcode_context(text) {
        return Offers {
            about: "Emoji",
            lines: suggestions(&name, &names.custom_emoji()).into_iter().take(MOST).map(Offer::Emoji).collect(),
            word: format!(":{name}"),
        };
    }
    let commands = slash_commands::beginning_with(text);
    Offers { about: "Commands", word: text.to_string(), lines: commands.into_iter().map(Offer::Command).collect() }
}

/// `text` with `offer` in the place of its last word.
fn completed(text: &str, offer: &Offer) -> String {
    let (sign, word) = match offer {
        Offer::Mention(who) => ('@', format!("@{} ", who.name())),
        Offer::Emoji(emoji) => (':', emoji.insertion()),
        Offer::Command(command) => ('/', format!("/{} ", command.name)),
    };
    let start = text.rfind(sign).unwrap_or(text.len());
    format!("{}{word}", &text[..start])
}

/// The completions of one message box: [`CompletionList`] shows them, and
/// [`Completions::key`] lets the keyboard act on them.
#[derive(Clone, Copy)]
pub(crate) struct Completions {
    text: Signal<String>,
    offers: Memo<Offers>,
    /// The marked line, which Enter takes.
    at: Signal<usize>,
    /// Closed until the next letter.
    shut: Signal<bool>,
}

impl Completions {
    /// Those of the message box that holds `text`.
    pub(crate) fn of(text: Signal<String>, names: Names) -> Self {
        let (at, shut) = (signal(0), signal(false));
        let offers = memo(move || {
            // Members come and go while the list is open.
            crate::mentions::revision();
            if shut.get() {
                Offers::default()
            } else {
                text.with(|text| offers(text, names))
            }
        });
        Self { text, offers, at, shut }
    }

    /// The user changed the text.
    pub(super) fn typed(self) {
        self.at.set(0);
        self.shut.set(false);
    }

    /// Offer nothing for the text as it is.
    pub(crate) fn close(self) {
        self.shut.set(true);
    }

    fn take(self, offer: &Offer) {
        self.text.update(|text| completed(text, offer));
    }

    fn marked(self) -> Option<Offer> {
        let at = self.at.get();
        self.offers.with(|offers| offers.lines.get(at).or(offers.lines.last()).cloned())
    }

    /// What a key does to an open list: the arrows move the mark, Enter and
    /// Tab take the marked line, and Escape closes the list.
    pub(super) fn key(self, ev: &KeyEvent) -> KeyOutcome {
        let Some(marked) = self.marked() else { return KeyOutcome::Default };
        // An input method has the keys to itself while it forms a word, and
        // Shift+Enter starts a new line.
        if ev.composing || ev.shift || ev.ctrl || ev.alt || ev.meta {
            return KeyOutcome::Default;
        }
        let count = self.offers.with(|offers| offers.lines.len());
        let at = self.at.get().min(count - 1);
        match ev.key.as_str() {
            "Enter" | "Tab" => self.take(&marked),
            "ArrowDown" => self.at.set((at + 1) % count),
            "ArrowUp" => self.at.set((at + count - 1) % count),
            "Escape" => {
                self.close();
                popups::escape_used();
            }
            _ => return KeyOutcome::Default,
        }
        KeyOutcome::PreventDefault
    }
}

/// The list, right over what it is put before.
#[component]
pub(crate) fn CompletionList(#[prop(required)] of: Completions) -> Element {
    let offers = of.offers;
    let lines = memo(move || offers.with(|offers| offers.lines.clone()));
    ui! {
        view(style = CompletionAnchor()) {
            if !lines.with(Vec::is_empty) {
                view(style = CompletionPanel(), test_id = "completions") {
                    text(style = CompletionHeading()) { move || offers.with(Offers::heading) }
                    for offer in lines, key = row_key(&offer) {
                        CompletionLine(of = of, offer = offer)
                    }
                }
            }
        }
    }
}

/// What stands in the place of a picture, for what is not a person.
fn sign(glyph: IconData) -> Element {
    ui! {
        view(style = PickSign()) { icon(glyph).color(|| theme::live(theme::INTERACTIVE)).size(14.0) }
    }
}

#[component]
fn CompletionLine(#[prop(required)] of: Completions, #[prop(required)] offer: Offer) -> Element {
    let (face, name, note) = match &offer {
        Offer::Mention(Mentionable::Member(handle)) => {
            let name = crate::auth::shown_name(handle);
            let note = if name == *handle { String::new() } else { handle.clone() };
            (crate::avatar_chip::avatar_chip(handle, theme::ACCENT, PICK_FACE_PX), name, note)
        }
        Offer::Mention(others) => {
            let note = match others {
                Mentionable::Everyone => "Notify everyone in this server",
                Mentionable::Here => "Notify everyone online",
                _ => "Role",
            };
            (sign(AT_SIGN), format!("@{}", others.name()), note.to_string())
        }
        Offer::Emoji(emoji) => {
            let note = if emoji.is_custom() { "From this server" } else { "" };
            (emoji.face(PICK_FACE_PX), format!(":{}:", emoji.name()), note.to_string())
        }
        Offer::Command(command) => (sign(SLASH), format!("/{}", command.name), format!("Ends the message with {}", command.face)),
    };
    let marked = {
        let offer = offer.clone();
        memo(move || of.marked().as_ref() == Some(&offer))
    };
    ui! {
        PickRow(test_id = "completion", marked = marked, on_press = move || of.take(&offer)) {
            face
            text(style = PickName()) { name }
            text(style = PickNote()) { note }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_follows_an_at_sign_that_starts_a_word() {
        assert_eq!(mention_query("@"), Some(""));
        assert_eq!(mention_query("hi @jo"), Some("jo"));
        assert_eq!(mention_query("hi\n@jo"), Some("jo"));
        assert_eq!(mention_query("(@jo"), Some("jo"));
        assert_eq!(mention_query("hi @jo "), None);
        assert_eq!(mention_query("@jo said"), None);
        assert_eq!(mention_query("amy@mail"), None);
        assert_eq!(mention_query("héé@mail"), None);
        assert_eq!(mention_query(""), None);
    }

    #[test]
    fn an_offer_takes_the_place_of_the_last_word() {
        let amy = Offer::Mention(Mentionable::Member("amy".into()));
        assert_eq!(completed("@", &amy), "@amy ");
        assert_eq!(completed("@bo hi @a", &amy), "@bo hi @amy ");
        let grin = Offer::Emoji(EmojiSuggestion::BuiltIn { name: "grinning", glyph: "😀" });
        assert_eq!(completed("é :gri", &grin), "é 😀");
    }

    #[test]
    fn the_heading_names_the_word() {
        let offers = |word: &str| Offers { about: "Members", word: word.into(), lines: Vec::new() };
        assert_eq!(offers("@").heading(), "Members");
        assert_eq!(offers("@jo").heading(), "Members matching @jo");
    }
}
