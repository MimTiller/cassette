//! The "Join a Server" dialog: takes an invite code, or a link that ends in
//! one, and leads into the server.

use std::rc::Rc;

use runtime_core::{component, rx, signal, ui, Element, ScopeAlive};

use crate::dialog::{Dialog, DialogField};
use crate::icon_button::Press;
use crate::text_button::{ButtonKind, TextButton};

/// `on_joined` gets the server once the user is in it, also when they were
/// before. What is wrong with an invite shows under the field.
#[component]
pub fn JoinServerModal(
    #[prop(static)] on_close: Press,
    #[prop(required)] on_joined: Rc<dyn Fn(i64)>,
) -> Element {
    let code = signal(String::new());
    let error = signal(String::new());
    let busy = signal(false);
    let alive = ScopeAlive::current();
    let join = Press::from(move || {
        let typed = crate::invite::code_from_input(&code.get());
        if typed.is_empty() || busy.get() {
            return;
        }
        busy.set(true);
        error.set(String::new());
        let on_joined = on_joined.clone();
        runtime_core::spawn_then_in(&alive, crate::backend::redeem_invite(typed), move |joined| match joined {
            Ok(server) => on_joined(server),
            Err(why) => {
                error.set(why);
                busy.set(false);
            }
        });
    });
    let submit = join.clone();
    let cancel = on_close.clone();
    let actions = vec![
        ui! {
            TextButton(test_id = "join-server-cancel", label = "Cancel", kind = ButtonKind::Secondary, on_press = cancel)
        },
        ui! {
            TextButton(
                test_id = "join-server-join",
                label = rx!((if busy.get() { "Joining…" } else { "Join" }).to_string()),
                disabled = rx!(busy.get() || code.with(|code| crate::invite::code_from_input(code).is_empty())),
                on_press = join,
            )
        },
    ];
    ui! {
        Dialog(
            test_id = "join-server",
            title = "Join a Server",
            about = "Paste the invite a friend sent you.",
            on_close = on_close,
            actions = actions,
        ) {
            DialogField(
                test_id = "join-server-code-input",
                label = "Invite code or link",
                value = code,
                error = error,
                on_submit = submit,
            )
        }
    }
}
