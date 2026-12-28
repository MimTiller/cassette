//! The "Invite People" dialog: asks how long an invite should last, makes it,
//! and shows its code.

use runtime_core::{component, rx, signal, ui, Element, ScopeAlive, Signal};

use crate::choice::ChoiceChip;
use crate::dialog::{Dialog, DialogPart};
use crate::icon_button::Press;
use crate::servers::ServerSummary;
use crate::styles::{ChoiceRow, CodeBox, CodeText, SettingsNote};
use crate::text_button::{ButtonKind, ButtonSize, TextButton};

/// How long an invite can last: the id of its chip, what the chip says, and the
/// hours, of which the server takes only whole ones.
const LASTING: [(&str, &str, Option<i64>); 4] = [
    ("invite-1-hour", "1 hour", Some(1)),
    ("invite-1-day", "1 day", Some(24)),
    ("invite-7-days", "7 days", Some(7 * 24)),
    ("invite-never", "Never", None),
];

/// The one that is picked at first.
const USUAL: usize = 2;

/// What is said below a code about how long it lasts.
fn lasts(picked: usize) -> String {
    match LASTING[picked] {
        (_, name, Some(_)) => format!("It runs out in {name}."),
        (_, _, None) => "It never runs out.".to_string(),
    }
}

/// Makes an invite to `server`.
#[component]
pub fn InviteModal(#[prop(required)] server: ServerSummary, #[prop(static)] on_close: Press) -> Element {
    let picked = signal(USUAL);
    let code: Signal<Option<String>> = signal(None);
    let error = signal(String::new());
    let busy = signal(false);
    let alive = ScopeAlive::current();
    let id = server.id;
    let create = Press::from(move || {
        if busy.get() {
            return;
        }
        busy.set(true);
        error.set(String::new());
        let until = LASTING[picked.get()].2.map(|hours| crate::data::now_secs() + hours * 60 * 60);
        runtime_core::spawn_then_in(&alive, crate::backend::create_invite(id, until, None), move |made| {
            match made {
                Ok(invite) => code.set(Some(invite.code)),
                Err(why) => error.set(why),
            }
            busy.set(false);
        });
    });
    let (done, cancel) = (on_close.clone(), on_close.clone());
    let actions = vec![ui! {
        if code.get().is_some() {
            TextButton(test_id = "invite-close", label = "Done", on_press = done.clone())
        } else {
            TextButton(test_id = "invite-cancel", label = "Cancel", kind = ButtonKind::Secondary, on_press = cancel.clone())
            TextButton(
                test_id = "invite-create",
                label = rx!((if busy.get() { "Creating…" } else { "Create invite" }).to_string()),
                disabled = rx!(busy.get()),
                on_press = create.clone(),
            )
        }
    }];
    let about = rx!(if code.get().is_some() {
        "Send this code to a friend. They paste it into Add a Server → Join a Server.".to_string()
    } else {
        format!("Whoever has the code can join {}.", server.name)
    });
    let choices = move || {
        LASTING
            .iter()
            .enumerate()
            .map(|(index, (id, name, _))| {
                ui! {
                    ChoiceChip(
                        test_id = *id,
                        label = *name,
                        chosen = rx!(picked.get() == index),
                        on_press = move || picked.set(index),
                    )
                }
            })
            .collect::<Vec<Element>>()
    };
    ui! {
        Dialog(test_id = "invite", title = "Invite People", about = about, on_close = on_close, actions = actions) {
            match code.get() {
                Some(code) => {
                    DialogPart(label = "Invite code") {
                        view(style = CodeBox()) {
                            text(style = CodeText(), test_id = "invite-code") { code.clone() }
                            TextButton(test_id = "invite-copy", label = "Copy", size = ButtonSize::Small, on_press = {
                                let code = code.clone();
                                move || crate::toast::copy(code.clone(), "Invite code copied")
                            })
                        }
                        text(style = SettingsNote()) { lasts(picked.peek()) }
                    }
                },
                None => {
                    DialogPart(label = "Expires after", error = error) {
                        view(style = ChoiceRow()) { choices() }
                    }
                },
            }
        }
    }
}
