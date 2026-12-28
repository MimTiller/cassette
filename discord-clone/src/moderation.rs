//! Kicking a member, timing them out and banning them, and the dialog that
//! asks first. The server decides who may do it; what it says against it shows
//! in the dialog.

use std::cell::Cell;

use runtime_core::{component, rx, signal, ui, Element, Signal};

pub use crate::backend::MemberInfo;

use crate::choice::ChoiceChip;
use crate::dialog::{Dialog, DialogPart};
use crate::icon_button::Press;
use crate::styles::{ChoiceRow, DialogError, DialogText};
use crate::text_button::{ButtonKind, TextButton};

/// What can be done to a member.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    Kick,
    TimeOut,
    Ban,
}

impl Act {
    pub fn name(self) -> &'static str {
        match self {
            Act::Kick => "Kick",
            Act::TimeOut => "Time Out",
            Act::Ban => "Ban",
        }
    }

    fn doing(self) -> &'static str {
        match self {
            Act::Kick => "Kicking…",
            Act::TimeOut => "Timing Out…",
            Act::Ban => "Banning…",
        }
    }

    /// What it means for `name`.
    fn means(self, name: &str) -> String {
        match self {
            Act::Kick => format!("{name} leaves the server. An invite lets them back in."),
            Act::TimeOut => {
                format!("{name} stays in the server, but can't write or speak there until the time is over.")
            }
            Act::Ban => format!("{name} leaves the server, and no invite lets them back in."),
        }
    }

    /// Said once it is done.
    fn done(self, name: &str, time: &str) -> String {
        match self {
            Act::Kick => format!("{name} was kicked"),
            Act::TimeOut => format!("{name} is timed out for {time}"),
            Act::Ban => format!("{name} was banned"),
        }
    }
}

/// An action somebody is about to take.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Case {
    pub act: Act,
    pub server_id: i64,
    pub user_id: i64,
}

/// How long somebody can be timed out, in seconds.
const TIMES: [(&str, i64); 6] = [
    ("1 minute", 60),
    ("5 minutes", 5 * 60),
    ("10 minutes", 10 * 60),
    ("1 hour", 60 * 60),
    ("1 day", 24 * 60 * 60),
    ("1 week", 7 * 24 * 60 * 60),
];

thread_local! {
    static OPEN: Cell<Option<Signal<Option<Case>>>> = const { Cell::new(None) };
}

/// Set up the dialog's state (once, from `app_shell`).
pub(crate) fn install() {
    OPEN.with(|open| open.set(Some(signal(None))));
}

/// The open/closed signal, for Escape (see `app::popups`).
pub(crate) fn open_signal() -> Signal<Option<Case>> {
    OPEN.with(|open| open.get()).expect("moderation::install runs in app_shell")
}

/// Ask before `case` is carried out.
pub(crate) fn ask(case: Case) {
    open_signal().set(Some(case));
}

/// The dialog, in the page while something is asked.
pub(crate) fn dialog() -> Element {
    let open = open_signal();
    ui! {
        match open.get() {
            None => {},
            Some(case) => { ActDialog(case = *case) },
        }
    }
}

#[component]
fn ActDialog(#[prop(required)] case: Case) -> Element {
    let Case { act, server_id, user_id } = case;
    let open = open_signal();
    let handle = crate::mentions::username_of(user_id).unwrap_or_default();
    let name = crate::auth::shown_name(&handle);
    let time = signal(0usize);
    let busy = signal(false);
    let error = signal(String::new());
    let (title, meaning) = (format!("{} {name}", act.name()), act.means(&name));
    let close = move || open.set(None);
    let go = Press::from(move || {
        if busy.get() {
            return;
        }
        busy.set(true);
        error.set(String::new());
        let (said, secs) = TIMES[time.get()];
        let done = act.done(&name, said);
        let asking = async move {
            match act {
                Act::Kick => crate::backend::remove_member(server_id, user_id).await,
                Act::TimeOut => crate::backend::timeout_member(server_id, user_id, secs).await,
                Act::Ban => crate::backend::ban_member(server_id, user_id, None).await,
            }
        };
        runtime_core::spawn_then_in(&crate::app::shell_alive(), asking, move |answer| {
            // The dialog may be closed, or open for somebody else, by now.
            let still_asked = busy.is_alive();
            match answer {
                Ok(_) => {
                    crate::toast::done(done);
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
            TextButton(test_id = "moderation-cancel", label = "Cancel", kind = ButtonKind::Secondary, on_press = close)
        },
        ui! {
            TextButton(
                test_id = "moderation-go",
                label = rx!((if busy.get() { act.doing() } else { act.name() }).to_string()),
                kind = ButtonKind::DestructiveConfirm,
                disabled = busy,
                on_press = go,
            )
        },
    ];
    let chip = |(at, (label, _)): (usize, &(&'static str, i64))| {
        let label = *label;
        ui! {
            ChoiceChip(
                test_id = "moderation-time",
                label = label,
                chosen = rx!(time.get() == at),
                on_press = move || time.set(at),
            )
        }
    };
    let times: Vec<Element> = TIMES.iter().enumerate().map(chip).collect();
    ui! {
        Dialog(test_id = "moderation", title = title, on_close = close, actions = actions) {
            text(style = DialogText()) { meaning }
            if act == Act::TimeOut {
                DialogPart(label = "For") {
                    view(style = ChoiceRow()) { times }
                }
            }
            if !error.get().is_empty() {
                text(style = DialogError()) { move || error.get() }
            }
        }
    }
}
