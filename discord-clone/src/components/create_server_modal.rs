//! The "Add a Server" dialog: names a new server, or leads to joining one.
//!
//! What the server says against a name shows under the field, or in a toast
//! when the dialog was closed before the answer came.

use std::rc::Rc;

use runtime_core::{component, rx, signal, ui, Element};

use crate::dialog::{Dialog, DialogField};
use crate::icon_button::Press;
use crate::styles::{DialogAbout, DialogAside};
use crate::text_button::{ButtonKind, TextButton};

/// `on_made` gets the new server. One that is made after the dialog was closed
/// only shows in the rail. `on_join` opens the dialog for joining a server in
/// place of this one.
#[component]
pub fn CreateServerModal(
    #[prop(static)] on_close: Press,
    #[prop(required)] on_made: Rc<dyn Fn(i64)>,
    #[prop(static)] on_join: Press,
) -> Element {
    let name = signal(String::new());
    let error = signal(String::new());
    let busy = signal(false);
    let (cancel, leave) = (on_close.clone(), on_close.clone());
    let create = Press::from(move || {
        let typed = name.get().trim().to_string();
        if typed.is_empty() || busy.get() {
            return;
        }
        busy.set(true);
        error.set(String::new());
        let on_made = on_made.clone();
        runtime_core::spawn_then_in(&crate::app::shell_alive(), crate::backend::create_server(typed), move |made| {
            let still_asked = busy.is_alive();
            match made {
                Ok(server) if still_asked => on_made(server.id),
                Ok(_) => {}
                Err(why) if still_asked => {
                    error.set(why);
                    busy.set(false);
                }
                Err(why) => crate::toast::failed(why),
            }
        });
    });
    let submit = create.clone();
    let actions = vec![
        ui! {
            TextButton(test_id = "create-server-cancel", label = "Cancel", kind = ButtonKind::Secondary, on_press = cancel)
        },
        ui! {
            TextButton(
                test_id = "create-server-create",
                label = rx!((if busy.get() { "Creating…" } else { "Create" }).to_string()),
                disabled = rx!(busy.get() || name.get().trim().is_empty()),
                on_press = create,
            )
        },
    ];
    ui! {
        Dialog(
            test_id = "create-server",
            title = "Add a Server",
            about = "Your server is where you and your friends hang out.",
            on_close = on_close,
            actions = actions,
        ) {
            DialogField(
                test_id = "create-server-name-input",
                label = "Server name",
                value = name,
                error = error,
                on_submit = submit,
            )
            view(style = DialogAside()) {
                text(style = DialogAbout()) { "Have an invite already?" }
                TextButton(
                    test_id = "create-server-join-link",
                    label = "Join a Server",
                    kind = ButtonKind::Link,
                    on_press = move || {
                        leave.run();
                        on_join.run();
                    },
                )
            }
        }
    }
}
