//! `UnsavedBar`: what a settings page shows while something on it was changed
//! and not saved. It stays at the lower edge of the window over a long page.

use runtime_core::{component, memo, rx, ui, Element};

use crate::icon_button::Press;
use crate::styles::{UnsavedBox, UnsavedButtons, UnsavedNote, UnsavedNoteTone};
use crate::text_button::{ButtonKind, ButtonSize, TextButton};

/// "Reset" and "Save Changes", with `error` in front of them once saving
/// failed. In the page only while something is unsaved.
#[component]
pub fn UnsavedBar(
    error: String,
    busy: bool,
    #[prop(static)] on_reset: Press,
    #[prop(static)] on_save: Press,
) -> Element {
    let error = memo(move || error.get());
    let busy = memo(move || busy.get());
    let failed = memo(move || error.with(|why| !why.is_empty()));
    let tone = rx!(if failed.get() { UnsavedNoteTone::Error } else { UnsavedNoteTone::Rest });
    let note = move || if failed.get() { error.get() } else { "You have unsaved changes.".to_string() };
    ui! {
        view(style = UnsavedBox(), test_id = "unsaved") {
            text(style = UnsavedNote().tone(tone)) { note }
            view(style = UnsavedButtons()) {
                TextButton(
                    test_id = "unsaved-reset",
                    label = "Reset",
                    kind = ButtonKind::Link,
                    size = ButtonSize::Small,
                    disabled = busy,
                    on_press = on_reset,
                )
                TextButton(
                    test_id = "unsaved-save",
                    label = rx!((if busy.get() { "Saving…" } else { "Save Changes" }).to_string()),
                    kind = ButtonKind::Success,
                    size = ButtonSize::Small,
                    disabled = busy,
                    on_press = on_save,
                )
            }
        }
    }
}
