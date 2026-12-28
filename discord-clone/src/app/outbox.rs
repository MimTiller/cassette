//! Messages on their way to the server. One you send joins its conversation at
//! once and waits here until the server's copy of it arrives. One that did not
//! get through stays, with the reason, until it is sent again or deleted.
//!
//! The answer to a request and the copy of its message travel separately, and
//! the copy is usually first. The answer can also be lost on its way back, so a
//! message without one is compared with the copies that came in meanwhile
//! before it counts as not sent.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;

use discord_server::server_settings::{MessageAttachment, StickerCopy};
use runtime_core::{signal, Memo, Signal};

use super::drafts::{self, Draft};
use super::{format_full_when, format_when, same_group};
use crate::backend::{AttachmentInput, NotSent, Sticker};
use crate::staged_files::StagedFile;

/// How far the server's clock may be behind this one before the copy of a
/// message counts as an older message that says the same.
const CLOCK_SLACK_SECS: i64 = 5;

/// How much of the pictures you sent is kept, in bytes. The last one always is.
const OWN_PICTURES_BYTES: usize = 16 << 20;

/// How far a message has got.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Stage {
    Sending,
    /// The server has it, under this id. Its copy is still to arrive.
    Taken(i64),
    Failed(NotSent),
}

/// A message of yours that the server has not passed on yet.
#[derive(Clone)]
pub(crate) struct Waiting {
    /// Below zero, so never the id of a message the server knows.
    id: i64,
    conversation: i64,
    draft: Draft,
    sticker: Option<StickerCopy>,
    /// When it was sent, in seconds.
    sent: i64,
    stage: Stage,
}

/// A message of yours as the server passed it on.
#[derive(Clone)]
pub(crate) struct Echo {
    pub(crate) conversation: i64,
    pub(crate) id: i64,
    pub(crate) text: String,
    pub(crate) sticker: Option<i64>,
    pub(crate) files: usize,
    /// When it was sent, in seconds.
    pub(crate) at: i64,
}

/// What the row of a waiting message shows. How far the message has got is not
/// part of it (see [`stage`]), so the row stays while that changes.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct UnsentRow {
    pub(crate) id: i64,
    /// Your username.
    pub(crate) author: String,
    pub(crate) body: String,
    pub(crate) when: String,
    pub(crate) full: String,
    pub(crate) grouped: bool,
    /// The message it answers (author, snippet).
    pub(crate) reply: Option<(String, String)>,
    /// Moves when names change, so that the row draws the new ones.
    pub(crate) names_rev: u64,
}

impl Waiting {
    pub(crate) fn sent(&self) -> i64 {
        self.sent
    }

    /// The row of this message. `me` is your username, and `above` who wrote
    /// the message over it, and when.
    pub(crate) fn row(&self, me: &str, above: Option<(&str, i64)>, now: i64, names_rev: u64) -> UnsentRow {
        UnsentRow {
            id: self.id,
            author: me.to_string(),
            body: crate::sticker_msgs::channel_body(self.id, self.sticker.as_ref(), &self.draft.text),
            when: format_when(self.sent, now),
            full: format_full_when(self.sent),
            // The clock here may be behind the server's, which dated the message above.
            grouped: self.draft.reply.is_none()
                && above.is_some_and(|(author, at)| same_group(author, at, me, self.sent.max(at))),
            reply: self.draft.reply.clone().map(|(_, quote)| quote),
            names_rev,
        }
    }

    /// Whether the server may have it without having said so.
    fn unanswered(&self) -> bool {
        match &self.stage {
            Stage::Sending => true,
            Stage::Taken(_) => false,
            Stage::Failed(why) => !why.certain,
        }
    }

    /// Whether `echo` can be the server's copy of it. The server writes a
    /// mention the way the account does, so upper and lower case may differ.
    fn says_the_same(&self, echo: &Echo) -> bool {
        self.conversation == echo.conversation
            && self.draft.text.eq_ignore_ascii_case(echo.text.trim())
            && self.sticker.as_ref().map(|s| s.id) == echo.sticker
            && self.draft.files.len() == echo.files
            && echo.at + CLOCK_SLACK_SECS >= self.sent
    }
}

/// Which of `messages` `echo` is a copy of: one that is still being sent, else
/// one whose answer was lost.
fn original(messages: &[Waiting], echo: &Echo) -> Option<usize> {
    let copied = |w: &Waiting| w.unanswered() && w.says_the_same(echo);
    messages
        .iter()
        .position(|w| w.stage == Stage::Sending && copied(w))
        .or_else(|| messages.iter().position(copied))
}

#[derive(Default)]
struct Outbox {
    /// Oldest first.
    waiting: Vec<Waiting>,
    /// Copies that came in while a message was being sent to the same
    /// conversation: which message each belongs to is known once the answers
    /// are in.
    echoes: Vec<Echo>,
    last_id: i64,
}

impl Outbox {
    fn find(&self, id: i64) -> Option<&Waiting> {
        self.waiting.iter().find(|w| w.id == id)
    }

    fn add(&mut self, conversation: i64, draft: Draft, sticker: Option<StickerCopy>, sent: i64) -> i64 {
        self.last_id -= 1;
        self.waiting.push(Waiting { id: self.last_id, conversation, draft, sticker, sent, stage: Stage::Sending });
        self.last_id
    }

    fn again(&mut self, id: i64, now: i64) {
        if let Some(message) = self.waiting.iter_mut().find(|w| w.id == id) {
            message.stage = Stage::Sending;
            message.sent = now;
        }
    }

    fn take_out(&mut self, id: i64) -> Option<Waiting> {
        let at = self.waiting.iter().position(|w| w.id == id)?;
        Some(self.waiting.remove(at))
    }

    fn came_back(&mut self, echo: Echo) {
        if let Some(at) = self.waiting.iter().position(|w| w.stage == Stage::Taken(echo.id)) {
            self.waiting.remove(at);
            return;
        }
        let conversation = echo.conversation;
        self.echoes.push(echo);
        self.settle(conversation);
    }

    /// The outcome of sending message `id`: the id the server gave it, or why it
    /// was not sent. Answers the reason if it now shows as not sent.
    fn answered(&mut self, id: i64, outcome: Result<i64, NotSent>) -> Option<NotSent> {
        let at = self.waiting.iter().position(|w| w.id == id)?;
        let conversation = self.waiting[at].conversation;
        match outcome {
            Ok(message) => match self.echoes.iter().position(|e| e.id == message) {
                Some(echo) => {
                    self.echoes.remove(echo);
                    self.waiting.remove(at);
                }
                None => self.waiting[at].stage = Stage::Taken(message),
            },
            Err(why) => self.waiting[at].stage = Stage::Failed(why),
        }
        self.settle(conversation);
        match self.showing(conversation).into_iter().find(|w| w.id == id)?.stage {
            Stage::Failed(why) => Some(why),
            _ => None,
        }
    }

    /// Once nothing is being sent to `conversation` any more, a copy that no
    /// answer claimed belongs to a message whose answer was lost, or to another
    /// device.
    fn settle(&mut self, conversation: i64) {
        if self.waiting.iter().any(|w| w.conversation == conversation && w.stage == Stage::Sending) {
            return;
        }
        let (here, elsewhere) = std::mem::take(&mut self.echoes).into_iter().partition(|e| e.conversation == conversation);
        self.echoes = elsewhere;
        let here: Vec<Echo> = here;
        for echo in &here {
            if let Some(at) = original(&self.waiting, echo) {
                self.waiting.remove(at);
            }
        }
    }

    /// The messages to show at the end of `conversation`. One whose copy may be
    /// in the list already is left out, so that it does not show twice.
    fn showing(&self, conversation: i64) -> Vec<Waiting> {
        let mut shown: Vec<Waiting> = self.waiting.iter().filter(|w| w.conversation == conversation).cloned().collect();
        for echo in &self.echoes {
            if let Some(at) = original(&shown, echo) {
                shown.remove(at);
            }
        }
        shown
    }
}

/// The pictures you sent lately, by the id of the attachment, oldest first.
#[derive(Default)]
struct OwnPictures(VecDeque<(i64, Rc<str>)>);

impl OwnPictures {
    fn keep(&mut self, attachment: i64, data: Rc<str>) {
        self.0.push_back((attachment, data));
        while self.0.len() > 1 && self.0.iter().map(|(_, data)| data.len()).sum::<usize>() > OWN_PICTURES_BYTES {
            self.0.pop_front();
        }
    }

    fn get(&self, attachment: i64) -> Option<String> {
        self.0.iter().find(|(id, _)| *id == attachment).map(|(_, data)| data.to_string())
    }
}

thread_local! {
    static OUTBOX: RefCell<Outbox> = RefCell::default();
    static OWN_PICTURES: RefCell<OwnPictures> = RefCell::default();
    /// Moves with every change of the outbox.
    static REVISION: Cell<Option<Signal<u32>>> = const { Cell::new(None) };
    /// The conversation in front of the user.
    static ON_SCREEN: Cell<Option<Memo<Option<i64>>>> = const { Cell::new(None) };
}

/// Start with nothing on its way (once, from `app_shell`: someone else may have
/// signed in). `on_screen` is the conversation in front of the user.
pub(super) fn install(on_screen: Memo<Option<i64>>) {
    OUTBOX.with(|o| *o.borrow_mut() = Outbox::default());
    OWN_PICTURES.with(|p| *p.borrow_mut() = OwnPictures::default());
    REVISION.with(|r| r.set(Some(signal(0))));
    ON_SCREEN.with(|c| c.set(Some(on_screen)));
}

fn revision() -> Option<Signal<u32>> {
    REVISION.with(|r| r.get()).filter(|r| r.is_alive())
}

fn change<R>(how: impl FnOnce(&mut Outbox) -> R) -> R {
    let result = OUTBOX.with(|o| how(&mut o.borrow_mut()));
    if let Some(revision) = revision() {
        revision.update(|n| n.wrapping_add(1));
    }
    result
}

/// Read the outbox. What reads it this way runs again when it changes.
fn watch<R>(how: impl FnOnce(&Outbox) -> R) -> R {
    if let Some(revision) = revision() {
        revision.get();
    }
    OUTBOX.with(|o| how(&o.borrow()))
}

/// Send `draft` to a conversation: its text and files, or `sticker`, as an
/// answer to the message it replies to.
pub(crate) fn send(conversation: i64, draft: Draft, sticker: Option<&Sticker>) {
    let draft = Draft { text: draft.text.trim().to_string(), ..draft };
    let sticker = sticker.map(|s| StickerCopy { id: s.id, name: s.name.clone(), image: s.image.clone() });
    post(change(|outbox| outbox.add(conversation, draft, sticker, crate::data::now_secs())));
}

/// Send a message that was not sent once more.
pub(crate) fn again(id: i64) {
    change(|outbox| outbox.again(id, crate::data::now_secs()));
    post(id);
}

/// Forget a message that was not sent.
pub(crate) fn discard(id: i64) {
    change(|outbox| outbox.take_out(id));
}

/// Put a message that was not sent back into the message box.
pub(crate) fn edit(id: i64) {
    if let Some(message) = change(|outbox| outbox.take_out(id)) {
        let text = crate::custom_emoji::plain(&message.draft.text);
        drafts::give_back(message.conversation, Draft { text, ..message.draft });
    }
}

fn post(id: i64) {
    let Some(message) = OUTBOX.with(|o| o.borrow().find(id).cloned()) else { return };
    let Waiting { conversation, draft, sticker, .. } = message;
    let reply = draft.reply.map(|(message, _)| message);
    let delivery = async move {
        let mut attachments = Vec::new();
        for StagedFile { name, mime, data, .. } in draft.files {
            let picture = mime.starts_with("image/").then(|| data.clone());
            let id = crate::backend::upload_file(AttachmentInput { filename: name, mime, data: data.to_string() }).await?;
            if let Some(picture) = picture {
                OWN_PICTURES.with(|p| p.borrow_mut().keep(id, picture));
            }
            attachments.push(id);
        }
        crate::backend::send_message(conversation, draft.text, reply, attachments, sticker.map(|s| s.id)).await
    };
    runtime_core::spawn_then_in(
        // The message box and the row this can start from come and go.
        &super::shell_alive(),
        delivery,
        move |outcome| {
            let Some(why) = change(|outbox| outbox.answered(id, outcome)) else { return };
            if ON_SCREEN.with(|c| c.get()).and_then(|c| c.get()) != Some(conversation) {
                let which = match crate::backend::channel_name(conversation) {
                    Some(name) => format!("Your message in #{name}"),
                    None => "Your direct message".to_string(),
                };
                crate::toast::failed(format!("{which} was not sent. {}", why.reason));
            }
        },
    );
}

/// The server passed on a message of yours, sent from here or anywhere else.
pub(crate) fn came_back(echo: Echo) {
    if OUTBOX.with(|o| o.borrow().waiting.iter().any(|w| w.conversation == echo.conversation)) {
        change(|outbox| outbox.came_back(echo));
    }
}

/// The messages that go after the last one of `conversation`, oldest first.
pub(crate) fn waiting_in(conversation: i64) -> Vec<Waiting> {
    watch(|outbox| outbox.showing(conversation))
}

/// How far message `id` has got, `None` once it is gone from here.
pub(crate) fn stage(id: i64) -> Option<Stage> {
    watch(|outbox| outbox.find(id).map(|w| w.stage.clone()))
}

/// The files of message `id`, the way a message holds them.
pub(crate) fn files(id: i64) -> Vec<MessageAttachment> {
    let shown = |f: &StagedFile| MessageAttachment {
        // Below zero, so never the id of an attachment the server knows.
        id: -f.key,
        filename: f.name.clone(),
        mime: f.mime.clone(),
        url: f.data.to_string(),
        width: f.size.map(|(width, _)| width),
        height: f.size.map(|(_, height)| height),
    };
    OUTBOX.with(|o| o.borrow().find(id).map(|w| w.draft.files.iter().map(shown).collect()).unwrap_or_default())
}

/// Where the picture `attachment` is. One you sent a moment ago is still here,
/// so it does not load again when the server's copy of its message arrives.
pub(crate) fn picture_address(attachment: &MessageAttachment) -> String {
    OWN_PICTURES
        .with(|p| p.borrow().get(attachment.id))
        .unwrap_or_else(|| crate::auth::media_url(attachment.url.clone()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const HERE: i64 = 1;
    const ELSEWHERE: i64 = 2;
    const NOW: i64 = 1_000;

    fn text(text: &str) -> Draft {
        Draft { text: text.to_string(), ..Default::default() }
    }

    fn sending(outbox: &mut Outbox, words: &str) -> i64 {
        outbox.add(HERE, text(words), None, NOW)
    }

    fn echo(id: i64, words: &str) -> Echo {
        Echo { conversation: HERE, id, text: words.to_string(), sticker: None, files: 0, at: NOW }
    }

    fn refused() -> Result<i64, NotSent> {
        Err(NotSent { reason: "You can't post here.".to_string(), certain: true })
    }

    fn no_answer() -> Result<i64, NotSent> {
        Err(NotSent { reason: "Can't reach the server.".to_string(), certain: false })
    }

    fn shown(outbox: &Outbox) -> Vec<i64> {
        outbox.showing(HERE).iter().map(|w| w.id).collect()
    }

    #[test]
    fn a_message_shows_until_its_copy_arrives() {
        let mut outbox = Outbox::default();
        let id = sending(&mut outbox, "hi");
        assert_eq!(shown(&outbox), [id]);
        assert_eq!(outbox.answered(id, Ok(70)), None);
        assert_eq!(shown(&outbox), [id]);
        outbox.came_back(echo(70, "hi"));
        assert!(outbox.waiting.is_empty() && outbox.echoes.is_empty());
    }

    #[test]
    fn a_copy_before_the_answer_does_not_show_twice() {
        let mut outbox = Outbox::default();
        let id = sending(&mut outbox, "hi @Amy");
        outbox.came_back(echo(70, "hi @amy"));
        assert!(shown(&outbox).is_empty());
        assert_eq!(outbox.answered(id, Ok(70)), None);
        assert!(outbox.waiting.is_empty() && outbox.echoes.is_empty());
    }

    #[test]
    fn a_refused_message_stays_and_can_be_sent_again() {
        let mut outbox = Outbox::default();
        let id = sending(&mut outbox, "hi");
        assert_eq!(outbox.answered(id, refused()).map(|why| why.reason), Some("You can't post here.".to_string()));
        // The same words from another device are another message.
        outbox.came_back(echo(70, "hi"));
        assert_eq!(shown(&outbox), [id]);
        outbox.again(id, NOW + 60);
        assert_eq!(outbox.find(id).map(|w| (&w.stage, w.sent)), Some((&Stage::Sending, NOW + 60)));
        outbox.answered(id, Ok(71));
        outbox.came_back(Echo { at: NOW + 60, ..echo(71, "hi") });
        assert!(outbox.waiting.is_empty());
    }

    #[test]
    fn a_message_whose_answer_was_lost_goes_when_its_copy_is_there() {
        let mut outbox = Outbox::default();
        let first = sending(&mut outbox, "hi");
        outbox.came_back(echo(70, "hi"));
        assert_eq!(outbox.answered(first, no_answer()), None);
        assert!(outbox.waiting.is_empty() && outbox.echoes.is_empty());

        // The copy can also come much later, with a page of history. An older
        // message that says the same is no copy.
        let second = sending(&mut outbox, "hi");
        assert!(outbox.answered(second, no_answer()).is_some());
        outbox.came_back(Echo { at: NOW - 60, ..echo(60, "hi") });
        assert_eq!(shown(&outbox), [second]);
        outbox.came_back(echo(71, "hi"));
        assert!(outbox.waiting.is_empty());
    }

    #[test]
    fn equal_messages_are_told_apart_by_their_answers() {
        // The first of two was refused.
        let mut outbox = Outbox::default();
        let (first, second) = (sending(&mut outbox, "hi"), sending(&mut outbox, "hi"));
        outbox.came_back(echo(70, "hi"));
        assert_eq!(shown(&outbox).len(), 1);
        assert!(outbox.answered(first, refused()).is_some());
        assert_eq!(shown(&outbox), [first]);
        outbox.answered(second, Ok(70));
        assert_eq!(shown(&outbox), [first]);
        assert!(outbox.echoes.is_empty());

        // The answer to the second of two was lost.
        let mut outbox = Outbox::default();
        let (first, second) = (sending(&mut outbox, "hi"), sending(&mut outbox, "hi"));
        outbox.came_back(echo(70, "hi"));
        outbox.came_back(echo(71, "hi"));
        assert!(shown(&outbox).is_empty());
        assert_eq!(outbox.answered(second, no_answer()), None);
        outbox.answered(first, Ok(70));
        assert!(outbox.waiting.is_empty() && outbox.echoes.is_empty());
    }

    #[test]
    fn only_the_same_message_counts_as_a_copy() {
        let file = StagedFile {
            key: 1,
            name: "a.txt".to_string(),
            mime: "text/plain".to_string(),
            data: "data:text/plain;base64,YQ==".into(),
            size: None,
        };
        let sticker = StickerCopy { id: 9, name: "wave".to_string(), image: "/media/w.png".to_string() };
        let mut outbox = Outbox::default();
        let with_file = outbox.add(HERE, Draft { files: vec![file], ..text("hi") }, None, NOW);
        let with_sticker = outbox.add(HERE, Draft::default(), Some(sticker), NOW);
        outbox.came_back(echo(70, "hi"));
        outbox.came_back(echo(71, ""));
        outbox.came_back(Echo { conversation: ELSEWHERE, files: 1, ..echo(72, "hi") });
        assert_eq!(shown(&outbox), [with_file, with_sticker]);
        outbox.came_back(Echo { files: 1, ..echo(73, "hi") });
        outbox.came_back(Echo { sticker: Some(9), ..echo(74, "") });
        assert!(shown(&outbox).is_empty());
    }

    #[test]
    fn copies_are_not_kept_once_nothing_is_being_sent() {
        let mut outbox = Outbox::default();
        let id = sending(&mut outbox, "hi");
        outbox.came_back(echo(70, "from my phone"));
        outbox.came_back(Echo { conversation: ELSEWHERE, ..echo(71, "hi") });
        assert_eq!(outbox.echoes.len(), 1);
        assert!(outbox.answered(id, refused()).is_some());
        assert!(outbox.echoes.is_empty());
        assert_eq!(shown(&outbox), [id]);
    }

    #[test]
    fn own_pictures_are_kept_up_to_a_size() {
        let mut pictures = OwnPictures::default();
        let half: Rc<str> = "x".repeat(OWN_PICTURES_BYTES / 2).into();
        pictures.keep(1, half.clone());
        pictures.keep(2, half);
        assert!(pictures.get(1).is_some());
        pictures.keep(3, "small".into());
        assert_eq!((pictures.get(1), pictures.get(3)), (None, Some("small".to_string())));
        pictures.keep(4, "x".repeat(OWN_PICTURES_BYTES + 1).into());
        assert_eq!(pictures.0.len(), 1);
        assert!(pictures.get(4).is_some());
    }

    #[test]
    fn a_row_joins_the_message_above_unless_it_answers_another() {
        let mut outbox = Outbox::default();
        let id = sending(&mut outbox, "hi");
        let row = |outbox: &Outbox, above| outbox.find(id).unwrap().row("nova", above, NOW, 0).grouped;
        assert!(row(&outbox, Some(("nova", NOW - 60))));
        // The server's clock can be ahead of this one.
        assert!(row(&outbox, Some(("nova", NOW + 2))));
        assert!(!row(&outbox, Some(("amy", NOW - 60))));
        assert!(!row(&outbox, None));
        outbox.waiting[0].draft.reply = Some((5, ("amy".to_string(), "hello".to_string())));
        assert!(!row(&outbox, Some(("nova", NOW - 60))));
    }
}
