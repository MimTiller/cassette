//! The dialog that asks before something that can't be undone. It runs what was
//! asked about, and shows what the server says against it.

use std::cell::Cell;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;

use runtime_core::{component, rx, signal, ui, Element, Signal};

use crate::dialog::Dialog;
use crate::icon_button::Press;
use crate::styles::{DialogError, DialogText};
use crate::text_button::{ButtonKind, TextButton};

type Answer = Pin<Box<dyn Future<Output = Result<(), String>>>>;

/// Something the user is about to do.
#[derive(Clone)]
pub(crate) struct Question {
    title: &'static str,
    doing: &'static str,
    text: String,
    act: Rc<dyn Fn() -> Answer>,
    then: Press,
}

impl Question {
    /// `title` is what is done, over the dialog and on its button ("Delete
    /// Role"); `doing` stands there while `act` is under way ("Deleting…").
    /// `text` asks, and says what it means.
    pub(crate) fn new<A>(
        title: &'static str,
        doing: &'static str,
        text: String,
        act: impl Fn() -> A + 'static,
    ) -> Self
    where
        A: Future<Output = Result<(), String>> + 'static,
    {
        Question { title, doing, text, act: Rc::new(move || Box::pin(act())), then: Press::default() }
    }

    /// Run `then` once it is done.
    pub(crate) fn then(self, then: impl Fn() + 'static) -> Self {
        Question { then: Press::from(then), ..self }
    }
}

impl PartialEq for Question {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.act, &other.act)
    }
}

thread_local! {
    static OPEN: Cell<Option<Signal<Option<Question>>>> = const { Cell::new(None) };
}

/// Set up the dialog's state (once, from `app_shell`).
pub(crate) fn install() {
    OPEN.with(|open| open.set(Some(signal(None))));
}

/// The open/closed signal, for Escape (see `app::popups`).
pub(crate) fn open_signal() -> Signal<Option<Question>> {
    OPEN.with(|open| open.get()).expect("confirm::install runs in app_shell")
}

pub(crate) fn ask(question: Question) {
    open_signal().set(Some(question));
}

/// The dialog, in the page while something is asked.
pub(crate) fn dialog() -> Element {
    let open = open_signal();
    ui! {
        match open.get() {
            None => {},
            Some(question) => { ConfirmDialog(question = question.clone()) },
        }
    }
}

#[component]
fn ConfirmDialog(#[prop(required)] question: Question) -> Element {
    let open = open_signal();
    let Question { title, doing, text, act, then } = question;
    let busy = signal(false);
    let error = signal(String::new());
    let close = move || open.set(None);
    let go = Press::from(move || {
        if busy.get() {
            return;
        }
        busy.set(true);
        error.set(String::new());
        let then = then.clone();
        runtime_core::spawn_then_in(&crate::app::shell_alive(), act(), move |answer| {
            // The dialog may be closed, or ask something else, by now.
            let still_asked = busy.is_alive();
            match answer {
                Ok(()) => {
                    then.run();
                    if still_asked {
                        open.set(None);
                    }
                }
                Err(why) if still_asked => {
                    error.set(why);
                    busy.set(false);
                }
                Err(why) => crate::toast::failed(why),
            }
        });
    });
    let actions = vec![
        ui! {
            TextButton(test_id = "confirm-cancel", label = "Cancel", kind = ButtonKind::Secondary, on_press = close)
        },
        ui! {
            TextButton(
                test_id = "confirm-go",
                label = rx!((if busy.get() { doing } else { title }).to_string()),
                kind = ButtonKind::DestructiveConfirm,
                disabled = busy,
                on_press = go,
            )
        },
    ];
    ui! {
        Dialog(test_id = "confirm", title = title, on_close = close, actions = actions) {
            text(style = DialogText()) { text }
            if !error.get().is_empty() {
                text(style = DialogError()) { move || error.get() }
            }
        }
    }
}
