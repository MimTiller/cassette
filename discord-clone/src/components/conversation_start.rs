//! `ConversationStart`: what stands over the first message of a channel or a
//! direct conversation.

use runtime_core::{component, icon, rx, ui, Element, IconData};

use crate::app::mobile;
use crate::styles::{StartAbout, StartBox, StartDisc, StartHandle, StartTitle, StartTitleNarrow};
use crate::theme;

const GLYPH_PX: f32 = 40.0;

/// Where a conversation starts: its picture (`children`), its `title`, the
/// `handle` of the person it is with, if it is with one, and `about`, what
/// starts here.
#[component]
pub fn ConversationStart(title: String, handle: String, about: String, children: Vec<Element>) -> Element {
    let has_handle = {
        let handle = handle.clone();
        move || !handle.get().is_empty()
    };
    ui! {
        view(style = StartBox(), test_id = "conversation-start") {
            children
            text(style = StartTitle().narrow(rx!(if mobile::is_phone() { StartTitleNarrow::Yes } else { StartTitleNarrow::No }))) {
                title
            }
            if has_handle() {
                text(style = StartHandle()) { handle.clone() }
            }
            text(style = StartAbout()) { about }
        }
    }
}

/// The picture of a conversation that has no face: its `glyph` in a disc.
#[component]
pub fn StartGlyph(#[prop(required)] glyph: IconData) -> Element {
    ui! {
        view(style = StartDisc()) {
            icon(glyph).color(|| theme::live(theme::TEXT_STRONG)).size(GLYPH_PX)
        }
    }
}
