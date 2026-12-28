//! The "Share your screen" dialog: asked before a share starts, what resolution (720p / 1080p), what frame rate
//! (15 / 30 / 60) and what to give up last when the two do not both fit: smoothness or quality. Go Live starts the share with those; the browser then shows its own screen picker. Opened by the share
//! buttons of the strip above the user panel and of the voice stage.

use runtime_core::{component, rx};

use super::*;
use crate::choice::ChoiceChip;
use crate::dialog::{Dialog, DialogPart};
use crate::icon_button::Press;
use crate::styles::ChoiceRow;
use crate::text_button::{ButtonKind, TextButton};

/// A chip per option of `choices` (its label, its test id and its value),
/// lit when it is `picked`.
fn chips(picked: Signal<u32>, choices: &[(&'static str, &'static str, u32)]) -> Vec<Element> {
    let chip = |&(label, id, value): &(&'static str, &'static str, u32)| {
        ui! {
            ChoiceChip(
                test_id = id,
                label = label,
                chosen = rx!(picked.get() == value),
                on_press = move || picked.set(value),
            )
        }
    };
    choices.iter().map(chip).collect()
}

#[component]
pub(super) fn ShareDialog(open: Signal<bool>, #[prop(static)] on_share: Press) -> Element {
    // What was picked the last time.
    let (height, fps, smooth) = crate::voice_prefs::share_options();
    let height = signal(height);
    let fps = signal(fps);
    let smooth = signal(smooth as u32);

    let close = move || open.set(false);
    let go_live = move || {
        close();
        crate::backend::set_screen_options(height.get(), fps.get(), smooth.get() == 1);
        on_share.run();
    };

    let sizes = chips(height, &[("720p", "share-res-720", 720), ("1080p", "share-res-1080", 1080)]);
    let rates = chips(fps, &[("15 fps", "share-fps-15", 15), ("30 fps", "share-fps-30", 30), ("60 fps", "share-fps-60", 60)]);
    let priorities = chips(smooth, &[("Smoothness", "share-smooth", 1), ("Quality", "share-quality", 0)]);
    let actions = vec![
        ui! { TextButton(test_id = "share-cancel", label = "Cancel", kind = ButtonKind::Secondary, on_press = close) },
        ui! { TextButton(test_id = "share-go-live", label = "Go Live", on_press = go_live) },
    ];
    ui! {
        Dialog(test_id = "share-dialog", title = "Share your screen", on_close = close, actions = actions) {
            DialogPart(label = "Resolution") {
                view(style = ChoiceRow()) { sizes }
            }
            DialogPart(label = "Frame rate") {
                view(style = ChoiceRow()) { rates }
            }
            DialogPart(label = "Prioritize") {
                view(style = ChoiceRow()) { priorities }
            }
        }
    }
}
