//! A message of yours that the server does not have yet, at the end of its
//! conversation. It fades when sending takes a while, and one that was not sent
//! says why and what can be done with it.

use std::time::Duration;

use icons_lucide::CIRCLE_ALERT;
use runtime_core::accessibility::Role;
use runtime_core::animation::{AnimProp, AnimatedValue, SequenceFactory, TweenTo, Wait};
use runtime_core::{component, icon, memo, ui, Element, Ref, ViewHandle};

use crate::app::outbox::{self, Stage, UnsentRow};
use crate::app::{attachment_row, message_row};
use crate::controls::{button_view_live, ButtonKind};
use crate::reply_reference_strip::reply_reference_strip;
use crate::styles::{UnsentBox, UnsentFiles, UnsentNotice, UnsentReason, UnsentTitle};
use crate::theme;

/// Most messages are through before this long, and never fade.
const PATIENCE_MS: u64 = 250;
const FADE_MS: u64 = 200;
const FADED: f32 = 0.5;

const GLYPH_PX: f32 = 16.0;

/// `width` is the room there is for a picture.
#[component]
pub fn UnsentMessage(#[prop(required)] row: UnsentRow, #[prop(static, default = 520.0)] width: f32) -> Element {
    let UnsentRow { id, author, body, when, full, grouped, reply, .. } = row;
    let stage = memo(move || outbox::stage(id));

    let content: Ref<ViewHandle> = Ref::new();
    let opacity = AnimatedValue::new(1.0_f32);
    opacity.bind(content, AnimProp::Opacity);
    runtime_core::effect!({
        let fade = |to| TweenTo::new(to, Duration::from_millis(FADE_MS)).ease_out();
        if stage.get() == Some(Stage::Sending) {
            let patience = Wait::new(Duration::from_millis(PATIENCE_MS));
            opacity.animate(SequenceFactory::new().then(patience).then(fade(FADED)));
        } else {
            opacity.animate(fade(1.0));
        }
    });

    let files = outbox::files(id);
    // A sticker or a GIF has no text to change.
    let editable = crate::sticker_msgs::from_body(&body).is_none() && discord_server::gifs::gif_body(&body).is_none();
    let quote = reply.map(|(author, snippet)| reply_reference_strip(author, snippet));
    let message = message_row(&author, theme::ACCENT, &body, when, full, false, grouped, None);
    let attached = (!files.is_empty()).then(|| attachment_row(&files, width));
    let not_sent = move || match stage.get() {
        Some(Stage::Failed(why)) => Some(why.reason),
        _ => None,
    };
    ui! {
        view(style = UnsentBox(), test_id = "msg-unsent") {
            view {
                if let Some(quote) = quote { quote }
                message
                if let Some(attached) = attached {
                    view(style = UnsentFiles()) { attached }
                }
            }
            .bind(content)
            if not_sent().is_some() {
                view(style = UnsentNotice()) {
                    icon(CIRCLE_ALERT).color(|| theme::live(theme::DANGER)).size(GLYPH_PX)
                    text(style = UnsentTitle()) { "Not sent" }
                    text(style = UnsentReason()) { move || not_sent().unwrap_or_default() }
                    button_view_live("unsent-retry", ButtonKind::Link, || "Try again".to_string(), move || outbox::again(id))
                    if editable {
                        button_view_live("unsent-edit", ButtonKind::Link, || "Edit".to_string(), move || outbox::edit(id))
                    }
                    button_view_live("unsent-delete", ButtonKind::Link, || "Delete".to_string(), move || outbox::discard(id))
                }
                .a11y_role(Role::Alert)
            }
        }
    }
}
