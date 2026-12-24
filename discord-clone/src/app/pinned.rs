//! The pinned messages of the open channel: their number on the pin button of
//! its header, and the messages in a card under that button.

use icons_lucide::{PIN, X};
use runtime_core::{component, memo, pressable, IntoElement, Memo, ScopeAlive};

use super::*;
use crate::avatar_chip::avatar_chip;
use crate::count_badge::short_count;
use crate::hint::{Hint, HintPlace};
use crate::icon_button::{IconButton, IconButtonSize, Press};
use crate::pins::PinnedMessage;
use crate::skeleton::{Skeleton, SkeletonKind};
use crate::styles::{
    IconCount, IconCountText, PinBody, PinLine, PinRemove, PinTexts, PinWho, PinsHead, PinsList, PinsSlot, PinsTitle,
    SearchHitText, SearchHitTextPart,
};
use crate::text_button::{ButtonKind, ButtonSize, TextButton};
use crate::theme;
use discord_server::permissions::Permissions;

/// The card is as large as the one with the results of a search.
const CARD_W: f32 = 420.0;
const CARD_MAX_H: f32 = 520.0;
/// Between the button and the card.
const CARD_GAP: f32 = 8.0;
const FACE_PX: f32 = 32.0;
/// As much of a long message as the card shows, in characters.
const BODY_MAX: usize = 300;

/// How many messages a channel has pinned, as far as the server was asked.
pub(super) type PinCounts = Signal<HashMap<i64, i64>>;

fn told(counts: PinCounts, channel: i64, count: i64) {
    counts.update(|counts| {
        let mut counts = counts.clone();
        counts.insert(channel, count);
        counts
    });
}

/// Ask for the number whenever a channel opens (once, from `app_shell`): no
/// live event tells of a pin.
pub(super) fn install(s: &ShellState) {
    let ShellState { active_live_channel, pin_counts, pins_open, .. } = s.clone();
    runtime_core::effect!({
        let channel = active_live_channel.get();
        runtime_core::untrack(move || {
            pins_open.set(false);
            if let Some(channel) = channel {
                let asked = crate::backend::pinned_count(channel);
                runtime_core::spawn_then_in(&crate::app::shell_alive(), asked, move |count| {
                    // The button does without a number when there is no answer.
                    if let Ok(count) = count {
                        told(pin_counts, channel, count);
                    }
                });
            }
        });
    });
}

/// Pin `message`, and say what came of it.
pub(super) fn pin(message: i64, counts: PinCounts) {
    let asked = crate::backend::pin_message(message);
    runtime_core::spawn_then_in(&crate::app::shell_alive(), asked, move |pinned| match pinned {
        Ok(now) => {
            told(counts, now.channel_id, now.pinned_count);
            crate::toast::done("Message pinned");
        }
        Err(why) => crate::toast::failed(why),
    });
}

/// The pin button of `channel`'s header. `on_jump` leads to one of the messages.
#[component]
pub(super) fn Pins(
    #[prop(required)] shell: ShellState,
    #[prop(static)] channel: i64,
    #[prop(required)] on_jump: Rc<dyn Fn(i64, i64)>,
) -> Element {
    let ShellState { pin_counts, pins_open, .. } = shell;
    let slot: Ref<ViewHandle> = Ref::new();
    let count = memo(move || pin_counts.with(|counts| counts.get(&channel).copied().unwrap_or(0)));
    ui! {
        view(style = PinsSlot()) {
            IconButton(
                test_id = "pin-live",
                label = "Pinned Messages",
                glyph = PIN,
                open = pins_open,
                size = IconButtonSize::Large,
                side = ElementSide::Below,
                on_press = move || pins_open.set(!pins_open.get()),
            ) {
                if count.get() > 0 {
                    view(style = IconCount(), test_id = "pin-count-badge") {
                        text(style = IconCountText()) { move || short_count(count.get()) }
                    }
                }
            }
            if pins_open.get() {
                PinnedCard(channel = channel, counts = pin_counts, open = pins_open, under = slot, on_jump = on_jump.clone())
            }
        }
        .bind(slot)
    }
}

/// What the card has to show.
#[derive(Clone, Debug, PartialEq)]
enum Found {
    Coming,
    Lost(String),
    Nothing,
    Messages,
}

#[component]
fn PinnedCard(
    #[prop(static)] channel: i64,
    #[prop(required)] counts: PinCounts,
    #[prop(required)] open: Signal<bool>,
    #[prop(required)] under: Ref<ViewHandle>,
    #[prop(required)] on_jump: Rc<dyn Fn(i64, i64)>,
) -> Element {
    // `None` until the server has answered.
    let answer: Signal<Option<Result<Vec<PinnedMessage>, String>>> = signal(None);
    let alive = ScopeAlive::current();
    let ask: Rc<dyn Fn()> = Rc::new(move || {
        answer.set(None);
        runtime_core::spawn_then_in(&alive, crate::backend::list_pinned(channel), move |list| {
            if let Ok(list) = &list {
                told(counts, channel, list.len() as i64);
            }
            answer.set(Some(list));
        });
    });
    ask();

    let found = memo(move || {
        answer.with(|answer| match answer {
            None => Found::Coming,
            Some(Err(why)) => Found::Lost(why.clone()),
            Some(Ok(list)) if list.is_empty() => Found::Nothing,
            Some(Ok(_)) => Found::Messages,
        })
    });
    let list = memo(move || answer.with(|answer| answer.iter().flatten().flatten().cloned().collect::<Vec<_>>()));
    let may_unpin = memo(|| crate::mentions::can_here(Permissions::MANAGE_MESSAGES));
    let unpin = move |message: i64| {
        let asked = crate::backend::unpin_message(message);
        runtime_core::spawn_then_in(&crate::app::shell_alive(), asked, move |unpinned| match unpinned {
            Ok(now) => {
                told(counts, now.channel_id, now.pinned_count);
                if answer.is_alive() {
                    answer.update(|answer| {
                        let mut answer = answer.clone();
                        if let Some(Ok(list)) = &mut answer {
                            list.retain(|pin| pin.message_id != message);
                        }
                        answer
                    });
                }
                crate::toast::done("Message unpinned");
            }
            Err(why) => crate::toast::failed(why),
        });
    };

    ui! {
        anchored_overlay(
            target = AnchorTarget::from(under),
            side = ElementSide::Below,
            align = ElementAlign::End,
            offset = CARD_GAP,
            backdrop = BackdropMode::None,
        ) {
            view(style = StyleRules {
                width: Some(px(mobile::fit_width(CARD_W))),
                max_height: Some(px(CARD_MAX_H)),
                background: Some(col(theme::BG_SECONDARY)),
                overflow: Some(Overflow::Hidden),
                ..crate::style_helpers::popover_panel()
            }, test_id = "pins-panel") {
                view(style = PinsHead()) {
                    text(style = PinsTitle(), test_id = "pins-panel-title") { "Pinned Messages" }
                    IconButton(
                        test_id = "pins-panel-close",
                        label = "Close",
                        glyph = X,
                        size = IconButtonSize::Small,
                        on_press = move || open.set(false),
                    )
                }
                scroll_view(style = StyleRules { flex_shrink: Some(grow(1.0)), ..Default::default() }) {
                    match found.get() {
                        Found::Coming => { Skeleton(kind = SkeletonKind::Pins) },
                        Found::Lost(why) => {{
                            let (why, ask) = (why.clone(), ask.clone());
                            ui! {
                                Hint(text = why, place = HintPlace::Top) {
                                    TextButton(
                                        test_id = "pins-again",
                                        label = "Try Again",
                                        kind = ButtonKind::Secondary,
                                        size = ButtonSize::Small,
                                        on_press = move || ask(),
                                    )
                                }
                            }
                        }},
                        Found::Nothing => {
                            Hint(text = "This channel has no pinned messages yet.", glyph = Some(PIN), place = HintPlace::Top)
                        },
                        Found::Messages => {{
                            let on_jump = on_jump.clone();
                            ui! {
                                view(style = PinsList()) {
                                    for pin in list, key = pin.message_id {
                                        {
                                            let (id, on_jump) = (pin.message_id, on_jump.clone());
                                            let jump = move || {
                                                open.set(false);
                                                on_jump(channel, id);
                                            };
                                            ui! {
                                                PinnedLine(
                                                    pin = pin,
                                                    may_unpin = may_unpin,
                                                    on_press = jump,
                                                    on_unpin = move || unpin(id),
                                                )
                                            }
                                        }
                                    }
                                }
                            }
                        }},
                    }
                }
            }
            .on_touch(|_| TouchResponse::CONSUMED)
        }
    }
}

/// One of them: a press leads to it.
#[component]
fn PinnedLine(
    #[prop(required)] pin: PinnedMessage,
    #[prop(required)] may_unpin: Memo<bool>,
    #[prop(static)] on_press: Press,
    #[prop(static)] on_unpin: Press,
) -> Element {
    let who = crate::auth::shown_name(&pin.author_username);
    let when = format_when(pin.created_at / 1000, crate::data::now_secs());
    let body = shown_body(&pin.content);
    let line = |part, says: String| ui! { text(style = SearchHitText().part(part)) { says } };
    let head = vec![line(SearchHitTextPart::Author, who), line(SearchHitTextPart::Place, when)];
    let texts = vec![
        ui! { view(style = PinWho()) { head } },
        line(SearchHitTextPart::Body, body),
    ];
    let face = avatar_chip(&pin.author_username, BUTTON, FACE_PX);
    let content = vec![face, ui! { view(style = PinTexts()) { texts } }];
    let message = pressable(content, move || on_press.run()).with_style(PinBody()).test_id("pin-line").into_element();
    ui! {
        view(style = PinLine()) {
            message
            if may_unpin.get() {
                view(style = PinRemove()) {
                    IconButton(
                        test_id = "pin-remove",
                        label = "Unpin",
                        glyph = X,
                        size = IconButtonSize::Small,
                        on_press = on_unpin.clone(),
                    )
                }
            }
        }
    }
}

/// A message's text as the card has it; one without text came with a file.
fn shown_body(content: &str) -> String {
    let text = crate::reply_reference_strip::excerpt_text(content);
    if text.is_empty() {
        return "(attachment)".to_string();
    }
    match text.char_indices().nth(BODY_MAX) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text,
    }
}

#[cfg(test)]
mod tests {
    use super::{shown_body, BODY_MAX};

    #[test]
    fn a_long_message_is_cut_between_characters() {
        let long = "é".repeat(BODY_MAX);
        assert_eq!(shown_body(&long), long);
        assert_eq!(shown_body(&format!("{long}é")), format!("{long}…"));
    }

    #[test]
    fn a_message_without_text_is_an_attachment() {
        assert_eq!(shown_body(""), "(attachment)");
    }
}
