//! What a message will answer, as the top of the box it is written in.

use runtime_core::{component, ui, Element, Signal};

use crate::icon_button::{IconButton, IconButtonSize, Press};
use crate::styles::{ReplyStrip, ReplyText, ReplyTextPart};

/// "Replying to <name>", the start of that message, and a ✕ that takes the
/// answer back. Nothing while no message is being answered.
#[component]
pub fn ReplyBar(
    /// The author and the start of the message that is answered.
    #[prop(required)] reply: Signal<Option<(String, String)>>,
    #[prop(static)] on_cancel: Press,
) -> Element {
    ui! {
        match reply.get() {
            None => {},
            Some((author, snippet)) => {{
                let (author, snippet, cancel) = (crate::auth::shown_name(author), snippet.clone(), on_cancel.clone());
                ui! {
                    view(style = ReplyStrip()) {
                        text(style = ReplyText()) { "Replying to" }
                        text(style = ReplyText().part(ReplyTextPart::Name)) { author }
                        text(style = ReplyText().part(ReplyTextPart::Snippet)) { snippet }
                        IconButton(
                            test_id = "reply-cancel",
                            label = "Cancel Reply",
                            glyph = icons_lucide::X,
                            size = IconButtonSize::Small,
                            on_press = cancel,
                        )
                    }
                }
            }},
        }
    }
}
