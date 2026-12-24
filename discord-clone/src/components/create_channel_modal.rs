//! The "Create Channel" dialog, which also makes a category.
//!
//! What the server says against a name shows under the field, or in a toast
//! when the dialog was closed before the answer came.

use std::rc::Rc;

use runtime_core::{component, rx, signal, ui, Element};

use crate::choice::ChoiceCard;
use crate::dialog::{Dialog, DialogField, DialogPart};
use crate::icon_button::Press;
use crate::servers::ChannelSummary;
use crate::switch_row::SwitchRow;
use crate::text_button::{ButtonKind, TextButton};

/// What the dialog adds to `server`. `kind` is `"text"`, `"voice"` or
/// `"category"`: the first two are picked in the dialog, the last one by the
/// caller.
#[derive(Clone, PartialEq, Debug)]
pub struct NewChannel {
    pub server: i64,
    pub kind: String,
}

/// `on_channels` gets the server and its channels once the new one is among
/// them. `on_text_channel` gets the server and the new text channel, unless the
/// dialog was closed meanwhile.
#[component]
pub fn CreateChannelModal(
    #[prop(required)] what: NewChannel,
    #[prop(static)] on_close: Press,
    #[prop(required)] on_channels: Rc<dyn Fn(i64, Vec<ChannelSummary>)>,
    #[prop(required)] on_text_channel: Rc<dyn Fn(i64, i64)>,
) -> Element {
    let NewChannel { server, kind } = what;
    let is_category = kind == "category";
    let (title, label, placeholder) = if is_category {
        ("Create Category", "Category name", "New Category")
    } else {
        ("Create Channel", "Channel name", "new-channel")
    };
    let name = signal(String::new());
    let kind = signal(kind);
    // Hidden from everybody but its maker and the people let in later.
    let private = signal(false);
    let error = signal(String::new());
    let busy = signal(false);

    let (close, cancel) = (on_close.clone(), on_close.clone());
    let create = Press::from(move || {
        let typed = name.get().trim().to_string();
        if typed.is_empty() || busy.get() {
            return;
        }
        let (kind, private) = (kind.get(), private.get());
        let on_made = (kind == "text").then(|| on_text_channel.clone());
        let (close, on_channels) = (close.clone(), on_channels.clone());
        busy.set(true);
        error.set(String::new());
        runtime_core::spawn_then_in(
            &crate::app::shell_alive(),
            async move {
                let made = crate::backend::create_channel(server, typed, kind, None, private).await;
                let list = match made {
                    Ok(_) => crate::backend::list_channels(server).await.ok(),
                    Err(_) => None,
                };
                (made, list)
            },
            move |(made, list)| {
                // The dialog may be closed, or ask for something else, by now.
                let still_asked = busy.is_alive();
                match made {
                    Ok(made) => {
                        if let Some(list) = list {
                            on_channels(server, list);
                        }
                        // The permission snapshot predates this channel: reload it, or the new channel reads as
                        // "no permission to send" (it is not in the per-channel list).
                        crate::mentions::reload_perms(server);
                        if still_asked {
                            close.run();
                            if let Some(on_made) = on_made {
                                on_made(server, made.channel_id);
                            }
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
    let submit = create.clone();
    let actions = vec![
        ui! {
            TextButton(test_id = "create-channel-cancel", label = "Cancel", kind = ButtonKind::Secondary, on_press = cancel)
        },
        ui! {
            TextButton(
                test_id = "create-channel-create",
                label = rx!((if busy.get() { "Creating…" } else { title }).to_string()),
                disabled = rx!(busy.get() || name.get().trim().is_empty()),
                on_press = create,
            )
        },
    ];
    let glyph = rx!((!is_category).then(|| if kind.get() == "voice" { icons_lucide::VOLUME_2 } else { icons_lucide::HASH }));
    let can_be_private = !is_category && crate::backend::capabilities().private_channels;
    ui! {
        Dialog(test_id = "create-channel", title = title, on_close = on_close, actions = actions) {
            if !is_category {
                DialogPart(label = "Channel type") {
                    ChoiceCard(
                        test_id = "create-channel-kind-text",
                        glyph = icons_lucide::HASH,
                        label = "Text",
                        about = "Send messages, images, GIFs and links",
                        chosen = rx!(kind.get() == "text"),
                        on_press = move || kind.set("text".to_string()),
                    )
                    ChoiceCard(
                        test_id = "create-channel-kind-voice",
                        glyph = icons_lucide::VOLUME_2,
                        label = "Voice",
                        about = "Hang out together with voice and screen share",
                        chosen = rx!(kind.get() == "voice"),
                        on_press = move || kind.set("voice".to_string()),
                    )
                }
            }
            DialogField(
                test_id = "create-channel-name-input",
                label = label,
                value = name,
                placeholder = placeholder,
                glyph = glyph,
                error = error,
                on_submit = submit,
            )
            if can_be_private {
                SwitchRow(
                    test_id = "create-channel-private",
                    label = "Private channel",
                    about = "Only you and the people you let in can see it.",
                    on = private,
                    on_press = move || private.update(|on| !on),
                )
            }
        }
    }
}
