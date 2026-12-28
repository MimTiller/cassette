//! Toasts: short notes in the window's top right corner. One says that someone
//! wrote in a conversation that is not open, and opens it when pressed; the
//! others say how something you just did turned out.
//!
//! Anything can raise one ([`message`], [`done`], [`failed`], [`copy`]). Each
//! leaves by itself after a few seconds, or on its "x".

use std::cell::Cell;
use std::time::Duration;

use icons_lucide::{CHECK, CIRCLE_ALERT, X};
use runtime_core::accessibility::Role;
use runtime_core::animation::{AnimProp, AnimatedValue, TweenTo};
use runtime_core::primitives::portal::ElementSide;
use runtime_core::{
    after_ms_detached, component, icon, reduce_motion, rx, signal, ui, untrack, Element, Ref,
    Signal, ViewHandle,
};

use crate::icon_button::{IconButton, IconButtonSize, Press};
use crate::styles::{
    ToastBody, ToastBox, ToastBoxKind, ToastFrom, ToastNote, ToastPlace, ToastStack, ToastStackPlace, ToastText,
    ToastWho, ToastWords,
};
use crate::theme;

/// At most this many show at once; one more pushes out the oldest.
const MOST: usize = 3;

/// How long a toast stays: one to read, and one that only confirms.
const READ_MS: i32 = 5_000;
const CONFIRM_MS: i32 = 2_500;

/// How long one takes to arrive or leave, and how far it slides in.
const FADE_MS: u64 = 140;
const SLIDE_PX: f32 = 16.0;

const AVATAR_PX: f32 = 36.0;
const GLYPH_PX: f32 = 18.0;

#[derive(Clone)]
enum Note {
    /// Someone wrote in a conversation that is not open.
    Message {
        /// The author's handle.
        author: String,
        /// Where they wrote it, `None` for a direct message.
        place: Option<String>,
        text: String,
        /// Shows the conversation.
        open: Press,
    },
    /// What you just did worked.
    Done(String),
    /// What you just did failed, and why.
    Failed(String),
}

#[derive(Clone)]
struct Toast {
    id: u64,
    note: Note,
}

/// A toast never changes once it is raised, so its id says which it is.
impl PartialEq for Toast {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

thread_local! {
    static SHOWING: Cell<Option<Signal<Vec<Toast>>>> = const { Cell::new(None) };
    static LAST_ID: Cell<u64> = const { Cell::new(0) };
}

/// Set up the list of toasts (once, from `app_shell`).
pub(crate) fn install() {
    SHOWING.with(|s| s.set(Some(signal(Vec::new()))));
}

/// The list of toasts, `None` while nobody is signed in.
fn showing() -> Option<Signal<Vec<Toast>>> {
    SHOWING.with(|s| s.get()).filter(|s| s.is_alive())
}

/// `list` with `toast` last, and the oldest gone when that makes too many.
fn joined_by(mut list: Vec<Toast>, toast: Toast) -> Vec<Toast> {
    list.push(toast);
    let extra = list.len().saturating_sub(MOST);
    list.split_off(extra)
}

fn raise(note: Note) {
    let Some(showing) = showing() else { return };
    let id = LAST_ID.with(|last| {
        last.set(last.get() + 1);
        last.get()
    });
    showing.update(|list| joined_by(list.clone(), Toast { id, note: note.clone() }));
}

fn remove(id: u64) {
    if let Some(showing) = showing() {
        showing.update(|list| list.iter().filter(|t| t.id != id).cloned().collect());
    }
}

/// `author` (a handle) wrote `text`; `place` says where when it is not a
/// direct message, and `open` shows the conversation.
pub(crate) fn message(author: &str, place: Option<String>, text: String, open: Press) {
    raise(Note::Message { author: author.to_string(), place, text, open });
}

/// Confirm something that leaves no other trace on the screen.
pub(crate) fn done(text: impl Into<String>) {
    raise(Note::Done(text.into()));
}

/// Say that something failed, and why.
pub(crate) fn failed(text: impl Into<String>) {
    raise(Note::Failed(text.into()));
}

/// Put `text` on the clipboard, and confirm it with `said`.
pub(crate) fn copy(text: String, said: &'static str) {
    // Called from menus that close, so the reply is anchored to the shell.
    runtime_core::spawn_then_in(
        &crate::app::shell_alive(),
        async move { clipboard::set_text(&text).await },
        move |result| match result {
            Ok(()) => done(said),
            Err(_) => failed("Couldn't copy. Allow clipboard access and try again."),
        },
    );
}

/// The toasts that are showing, newest last. With `aside` they leave the
/// settings' close button free.
#[component]
pub(crate) fn Toasts(aside: bool) -> Element {
    let list = showing().expect("toast::install runs in app_shell");
    let place = rx!(if aside.get() { ToastStackPlace::Settings } else { ToastStackPlace::Corner });
    ui! {
        view(style = ToastStack().place(place)) {
            for toast in list, key = toast.id {
                ToastCard(toast = toast)
            }
        }
    }
}

#[component]
fn ToastCard(#[prop(required)] toast: Toast) -> Element {
    let id = toast.id;
    let card: Ref<ViewHandle> = Ref::new();
    let time = Duration::from_millis(FADE_MS);
    let fade = AnimatedValue::new(0.0_f32);
    fade.bind(card, AnimProp::Opacity);
    fade.animate(TweenTo::new(1.0, time).ease_out());
    if !untrack(|| reduce_motion().get()) {
        let slide = AnimatedValue::new(SLIDE_PX);
        slide.bind(card, AnimProp::TranslateX);
        slide.animate(TweenTo::new(0.0, time).ease_out());
    }
    let leave = move || {
        let still_here = showing().is_some_and(|s| s.get().iter().any(|t| t.id == id));
        if still_here {
            fade.animate(TweenTo::new(0.0, time).ease_out());
            after_ms_detached(FADE_MS as i32, move || remove(id));
        }
    };
    let closes = !matches!(toast.note, Note::Done(_));
    after_ms_detached(if closes { READ_MS } else { CONFIRM_MS }, leave.clone());

    let (kind, body) = match toast.note {
        Note::Message { author, place, text, open } => {
            let who = crate::auth::shown_name(&author);
            let face = crate::avatar_chip::avatar_chip(author.as_str(), theme::ACCENT, AVATAR_PX);
            let shown = leave.clone();
            let body = ui! {
                pressable(
                    on_click = move || {
                        open.run();
                        shown();
                    },
                    style = ToastBody(),
                    test_id = "toast-open",
                ) {
                    face
                    view(style = ToastText()) {
                        view(style = ToastFrom()) {
                            text(style = ToastWho()) { who }
                            if let Some(place) = place {
                                text(style = ToastPlace()) { place }
                            }
                        }
                        text(style = ToastWords()) { text }
                    }
                }
            };
            (ToastBoxKind::Message, body)
        }
        Note::Done(text) => (ToastBoxKind::Note, note(CHECK, theme::SUCCESS, text)),
        Note::Failed(text) => (ToastBoxKind::Note, note(CIRCLE_ALERT, theme::DANGER, text)),
    };
    ui! {
        view(style = ToastBox().kind(kind), test_id = "toast") {
            body
            if closes {
                IconButton(
                    test_id = "toast-dismiss",
                    label = "Dismiss",
                    glyph = X,
                    size = IconButtonSize::Small,
                    side = ElementSide::Below,
                    on_press = leave.clone(),
                )
            }
        }
            .bind(card)
            .a11y_role(Role::Status)
    }
}

/// A line of text after a coloured icon.
fn note(glyph: runtime_core::IconData, tint: &'static str, said: String) -> Element {
    ui! {
        view(style = ToastBody()) {
            icon(glyph).color(move || theme::live(tint)).size(GLYPH_PX)
            text(style = ToastNote()) { said }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(list: &[Toast]) -> Vec<u64> {
        list.iter().map(|t| t.id).collect()
    }

    #[test]
    fn a_new_toast_goes_last_and_pushes_out_the_oldest() {
        let mut list = Vec::new();
        for id in 1..=MOST as u64 {
            list = joined_by(list, Toast { id, note: Note::Done("Copied".to_string()) });
        }
        assert_eq!(ids(&list), [1, 2, 3]);
        list = joined_by(list, Toast { id: 4, note: Note::Done("Copied".to_string()) });
        assert_eq!(ids(&list), [2, 3, 4]);
    }
}
