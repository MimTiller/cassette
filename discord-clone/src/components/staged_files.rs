//! The files waiting to go with the message being written: a card for each, in
//! one row over its text. A full row scrolls sideways, so ten files take no more
//! of the conversation's height than one.

use std::rc::Rc;

use runtime_core::{component, icon, ui, Element, Signal};

use crate::icon_button::{IconButton, IconButtonSize};
use crate::styles::{StagedCard, StagedImage, StagedName, StagedPreview, StagedRemove, StagedRow};
use crate::theme;

/// One file waiting to go with a message.
#[derive(Clone, Debug, PartialEq)]
pub struct StagedFile {
    /// Tells it from the other files, two of the same name included.
    pub key: i64,
    pub name: String,
    pub mime: String,
    /// What is in it, as a `data:` address. Shared, not copied: it can be
    /// megabytes long, and a draft is stored on every keystroke.
    pub data: Rc<str>,
    /// A picture's size in pixels.
    pub size: Option<(u32, u32)>,
}

#[component]
pub fn StagedFiles(#[prop(required)] files: Signal<Vec<StagedFile>>) -> Element {
    ui! {
        if !files.get().is_empty() {
            scroll_view(horizontal = true, style = StagedRow()) {
                for file in files, key = file.key {
                    StagedFileCard(file = file.clone(), files = files)
                }
            }
        }
    }
}

/// A picture shows itself; any other file shows a document icon.
#[component]
fn StagedFileCard(#[prop(required)] file: StagedFile, #[prop(required)] files: Signal<Vec<StagedFile>>) -> Element {
    let StagedFile { key, name, data, .. } = file;
    let picture = data.starts_with("data:image/").then(|| data.to_string());
    ui! {
        view(style = StagedCard(), test_id = "composer-staged") {
            view(style = StagedPreview()) {
                if let Some(src) = picture {
                    image(src = src, alt = "", style = StagedImage())
                } else {
                    icon(icons_lucide::FILE).color(|| theme::live(theme::INTERACTIVE)).size(28.0)
                }
            }
            text(style = StagedName()) { name }
            view(style = StagedRemove()) {
                IconButton(
                    test_id = "composer-unstage",
                    label = "Remove Attachment",
                    glyph = icons_lucide::X,
                    size = IconButtonSize::Small,
                    on_press = move || files.update(|staged| staged.iter().filter(|file| file.key != key).cloned().collect()),
                )
            }
        }
    }
}
