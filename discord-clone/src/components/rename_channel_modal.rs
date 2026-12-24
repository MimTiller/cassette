//! The dialog that renames a channel, a category or a group conversation.
//!
//! What the server says against a name shows under the field, or in a toast
//! when the dialog was closed before the answer came.

use std::rc::Rc;

use runtime_core::{component, rx, signal, ui, Element};

use crate::dialog::{Dialog, DialogField};
use crate::icon_button::Press;
use crate::servers::ChannelSummary;
use crate::text_button::{ButtonKind, TextButton};

/// What gets another name.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Renamed {
    Channel { server: i64, id: i64 },
    Category { server: i64, id: i64 },
    Group { id: i64 },
}

/// `name` is the present one. `on_channels` gets the server and its channels
/// once a channel or a category has its new name. A group's comes back as a
/// `DmChanged` frame.
#[component]
pub fn RenameChannelModal(
    #[prop(required)] what: Renamed,
    #[prop(static)] name: String,
    #[prop(static)] on_close: Press,
    #[prop(required)] on_channels: Rc<dyn Fn(i64, Vec<ChannelSummary>)>,
) -> Element {
    let (title, label) = match what {
        Renamed::Channel { .. } => ("Rename Channel", "Channel name"),
        Renamed::Category { .. } => ("Rename Category", "Category name"),
        Renamed::Group { .. } => ("Rename Group", "Group name"),
    };
    let name = signal(name);
    let error = signal(String::new());
    let busy = signal(false);
    let (close, cancel) = (on_close.clone(), on_close.clone());
    let rename = Press::from(move || {
        let typed = name.get().trim().to_string();
        if typed.is_empty() || busy.get() {
            return;
        }
        let (close, on_channels) = (close.clone(), on_channels.clone());
        busy.set(true);
        error.set(String::new());
        runtime_core::spawn_then_in(
            &crate::app::shell_alive(),
            async move {
                let (server, done) = match what {
                    Renamed::Channel { server, id } => {
                        (Some(server), crate::backend::rename_channel(server, id, typed).await.map(|_| ()))
                    }
                    Renamed::Category { server, id } => {
                        (Some(server), crate::backend::rename_category(server, id, typed).await)
                    }
                    Renamed::Group { id } => (None, crate::backend::rename_group_dm(id, typed).await.map(|_| ())),
                };
                let list = match (&done, server) {
                    (Ok(()), Some(server)) => {
                        crate::backend::list_channels(server).await.ok().map(|channels| (server, channels))
                    }
                    _ => None,
                };
                (done, list)
            },
            move |(done, list)| {
                // The dialog may be closed, or ask for something else, by now.
                let still_asked = busy.is_alive();
                match done {
                    Ok(()) => {
                        if let Some((server, channels)) = list {
                            on_channels(server, channels);
                        }
                        if still_asked {
                            close.run();
                        }
                    }
                    Err(why) if still_asked => {
                        error.set(why);
                        busy.set(false);
                    }
                    Err(why) => crate::toast::failed(why),
                }
            },
        );
    });
    let submit = rename.clone();
    let actions = vec![
        ui! {
            TextButton(test_id = "rename-channel-cancel", label = "Cancel", kind = ButtonKind::Secondary, on_press = cancel)
        },
        ui! {
            TextButton(
                test_id = "rename-channel-rename",
                label = rx!((if busy.get() { "Renaming…" } else { "Rename" }).to_string()),
                disabled = rx!(busy.get() || name.get().trim().is_empty()),
                on_press = rename,
            )
        },
    ];
    ui! {
        Dialog(test_id = "rename-channel", title = title, on_close = on_close, actions = actions) {
            DialogField(
                test_id = "rename-channel-name-input",
                label = label,
                value = name,
                error = error,
                on_submit = submit,
            )
        }
    }
}
