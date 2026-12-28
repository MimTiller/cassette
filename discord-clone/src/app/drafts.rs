//! Half-written messages. Each conversation has its own: what was typed, the
//! message it answers and the files waiting to go with it. Opening another
//! conversation puts this one's away and brings that one's back.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use runtime_core::{signal, Signal};

use crate::staged_files::StagedFile;

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Draft {
    pub(crate) text: String,
    /// The message this one answers: its id, and what the bar over the message
    /// box says of it (author, snippet).
    pub(crate) reply: Option<(i64, (String, String))>,
    pub(crate) files: Vec<StagedFile>,
}

thread_local! {
    static DRAFTS: RefCell<HashMap<i64, Draft>> = RefCell::default();
    /// The conversation whose draft last changed outside its message box.
    static GIVEN_BACK: Cell<Option<Signal<Option<i64>>>> = const { Cell::new(None) };
}

/// Start without drafts (once, from `app_shell`: someone else may have signed
/// in).
pub(super) fn install() {
    DRAFTS.with(|d| d.borrow_mut().clear());
    GIVEN_BACK.with(|g| g.set(Some(signal(None))));
}

fn given_back() -> Option<Signal<Option<i64>>> {
    GIVEN_BACK.with(|g| g.get()).filter(|g| g.is_alive())
}

fn put_away(conversation: i64, draft: Draft) {
    DRAFTS.with(|d| {
        let mut drafts = d.borrow_mut();
        if draft == Draft::default() {
            drafts.remove(&conversation);
        } else {
            drafts.insert(conversation, draft);
        }
    });
}

fn bring_back(conversation: i64) -> Draft {
    DRAFTS.with(|d| d.borrow().get(&conversation).cloned()).unwrap_or_default()
}

/// `returned` with what is being written now after it. A message answers one
/// other at most: the one being written has the say.
fn joined(returned: Draft, now: Draft) -> Draft {
    let text = if returned.text.is_empty() || now.text.is_empty() {
        returned.text + &now.text
    } else {
        format!("{}\n{}", returned.text, now.text)
    };
    Draft { text, reply: now.reply.or(returned.reply), files: [returned.files, now.files].concat() }
}

/// Put a message that was not sent back into its conversation's message box,
/// before what is being written there.
pub(super) fn give_back(conversation: i64, returned: Draft) {
    put_away(conversation, joined(returned, bring_back(conversation)));
    if let Some(given) = given_back() {
        given.set_always(Some(conversation));
    }
}

/// `draft` with `words` at its end.
fn with(draft: Draft, words: &str) -> Draft {
    let gap = if draft.text.is_empty() || draft.text.ends_with(char::is_whitespace) { "" } else { " " };
    Draft { text: format!("{}{gap}{words}", draft.text), ..draft }
}

/// Write `words` at the end of what is being written in `conversation`, and put
/// the caret after them.
pub(super) fn add(conversation: i64, words: &str) {
    put_away(conversation, with(bring_back(conversation), words));
    if let Some(given) = given_back() {
        given.set_always(Some(conversation));
    }
}

/// Let `file` go with what was being written in `conversation`, which is not
/// open now.
pub(super) fn add_file(conversation: i64, file: StagedFile) -> Result<(), String> {
    let mut draft = bring_back(conversation);
    super::add_file(&mut draft.files, file)?;
    put_away(conversation, draft);
    Ok(())
}

/// Let a message box hold the draft of the conversation in `open`. `read` is
/// what the box holds now, `show` fills it, and `focus` puts the caret in it.
pub(crate) fn keep(
    open: Signal<Option<i64>>,
    read: impl Fn() -> Draft + 'static,
    show: impl Fn(Draft) + 'static,
    focus: impl Fn() + 'static,
) {
    // The conversation whose draft is in the box.
    let in_box: Rc<Cell<Option<i64>>> = Rc::default();
    {
        let in_box = in_box.clone();
        runtime_core::effect!({
            let draft = read();
            if let Some(conversation) = in_box.get() {
                put_away(conversation, draft);
            }
        });
    }
    runtime_core::effect!({
        let now = open.get();
        let given = given_back().and_then(|given| given.get());
        let opened = in_box.replace(now) != now;
        let returned = !opened && now.is_some() && given == now;
        if opened || returned {
            show(now.map(bring_back).unwrap_or_default());
        }
        if returned {
            focus();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn typed(text: &str) -> Draft {
        Draft { text: text.to_string(), ..Default::default() }
    }

    #[test]
    fn a_conversation_gets_its_own_draft_back() {
        put_away(1, typed("for one"));
        put_away(2, Draft { reply: Some((9, ("amy".into(), "hi".into()))), ..typed("for two") });
        assert_eq!(bring_back(1), typed("for one"));
        assert_eq!(bring_back(2).reply.map(|(id, _)| id), Some(9));
        assert_eq!(bring_back(3), Draft::default());
    }

    #[test]
    fn a_sent_draft_is_gone() {
        put_away(1, typed("sent"));
        put_away(1, Draft::default());
        assert_eq!(bring_back(1), Draft::default());
    }

    #[test]
    fn added_words_stand_apart_from_the_text_before_them() {
        assert_eq!(with(Draft::default(), "@amy ").text, "@amy ");
        assert_eq!(with(typed("ask"), "@amy ").text, "ask @amy ");
        assert_eq!(with(typed("ask "), "@amy ").text, "ask @amy ");
    }

    #[test]
    fn a_file_joins_the_draft_of_its_conversation() {
        let file = |key| StagedFile { key, name: String::new(), mime: String::new(), data: "".into(), size: None };
        let max = crate::profile_settings::ATTACHMENT_MAX_COUNT as i64;
        put_away(1, typed("look"));
        for key in 0..max {
            assert_eq!(add_file(1, file(key)), Ok(()));
        }
        assert!(add_file(1, file(max)).is_err());
        assert_eq!(bring_back(1), Draft { files: (0..max).map(file).collect(), ..typed("look") });
    }

    #[test]
    fn a_returned_message_goes_before_what_is_being_written() {
        let answer = |id| Some((id, ("amy".to_string(), "hi".to_string())));
        assert_eq!(joined(typed("not sent"), typed("next")).text, "not sent\nnext");
        assert_eq!(joined(typed("not sent"), Draft::default()).text, "not sent");
        assert_eq!(joined(Draft::default(), typed("next")).text, "next");
        let returned = Draft { reply: answer(1), ..typed("not sent") };
        assert_eq!(joined(returned.clone(), typed("next")).reply, answer(1));
        assert_eq!(joined(returned, Draft { reply: answer(2), ..typed("next") }).reply, answer(2));
    }
}
