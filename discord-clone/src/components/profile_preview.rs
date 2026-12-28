//! `ProfilePreview`: the signed-in account's profile card as others see it,
//! beside what is edited on a settings page.

use runtime_core::{component, memo, ui, Element, Signal};

use crate::card_head::{CardHead, CardNames, CardPart};
use crate::profile_effects::EffectOverlay;
use crate::style_helpers::section_label;
use crate::styles::{CardBody, PreviewBox, PreviewCard};

/// `name` is the display name; the username stands in for an empty one.
#[component]
pub(crate) fn ProfilePreview(
    name: String,
    about: String,
    #[prop(required)] banner: Signal<Option<String>>,
    #[prop(required)] effect: Signal<Option<String>>,
) -> Element {
    let username = crate::auth::current_username();
    let shown = {
        let username = username.clone();
        memo(move || match name.get().trim() {
            "" => username.clone(),
            name => name.to_string(),
        })
    };
    ui! {
        view(style = PreviewBox()) {
            text(style = section_label()) { "Preview" }
            view(style = PreviewCard(), test_id = "profile-preview") {
                CardHead(name = username.clone(), banner = banner)
                view(style = CardBody()) {
                    CardNames(shown = shown, username = username)
                    CardPart(title = "About me", says = about)
                }
                EffectOverlay(effect = effect, test_id = "profile-effect-preview")
            }
        }
    }
}
