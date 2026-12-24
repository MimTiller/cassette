//! Message reactions: the reaction map, live add/remove requests, the reaction row and picker.
//! Split out of `app.rs`; `use super::*` keeps app.rs's imports and shared
//! colors/helpers in scope.

use crate::controls::CloseLayer;
use crate::emoji_picker::EmojiSet;
use crate::icon_button::{IconButton, IconButtonSize};
use crate::picture::Picture;
use super::*;
use runtime_core::accessibility::AccessibilityTraits;
use runtime_core::{pressable, IntoElement};

// --- message reactions (mock session-local + live persisted/synced) --------
// Per-message reaction state shared by BOTH the MOCK and the LIVE (gateway)
// message lists. Keyed by `MessageKey`: MOCK rows key by `(channel_id,
// rendered-list-index)` (seed messages first, then this session's sends — a
// stable identity across `revision` bumps, since the list order is
// deterministic), LIVE rows key by their real wire `message_id`. Each value is
// a list of `(emoji, count, reacted_by_me)` pills. Mutating the map does not
// fire reactivity, so the message-list `switch` folds `reaction_rev` into its
// key (the `revision` idiom) and re-reads the map on every rebuild. MOCK pills
// stay session-local (demo content); LIVE pills are persisted server-side:
// clicks call the `add_reaction` / `remove_reaction` RPCs (see `crate::reactions`),
// the gateway's history frames restore persisted pills on a cold load, and
// `WsServerMsg::ReactionAdd` / `ReactionRemove` frames update every connected
// client live.
pub(super) type Reaction = (String, u32, bool);

/// The identity key for per-message session-local state (the reaction `picker`
/// and the `reactions` pill map). MOCK rows key by their
/// `(channel_id, rendered-list-index)` — the pre-existing stable-enough key —
/// while LIVE (gateway) rows key by their real wire `message_id`. The two are
/// disjoint enum variants, so a live message's id can never collide with a mock
/// `(cid, idx)`; the mock path's existing keys are preserved exactly (wrapped in
/// `Mock { .. }`) and the live path gets its own namespace beside them.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum MessageKey {
    Live { id: i64 },
}

pub(super) type ReactionMap = HashMap<MessageKey, Vec<Reaction>>;

/// Route a reaction click on a LIVE (gateway) row through the backend RPCs:
/// `add_reaction` / `remove_reaction` persist the `(message, user, emoji)` row
/// and broadcast a `ReactionAdd` / `ReactionRemove` frame to every connected
/// member (the caller's own echo included), so the pill map is updated in
/// `gateway_incoming_effect` — never optimistically here. A rejected call
/// leaves the pills as they are (no optimistic one to roll back) and says why
/// in a toast. Also closes the picker overlay when one was open for this
/// message. MOCK rows never call this (they stay session-local demo state).
pub(super) fn request_live_reaction(
    key: MessageKey,
    emoji: String,
    remove: bool,
    picker: Signal<Option<MessageKey>>,
) {
    let id = match key {
        MessageKey::Live { id } => id,
    };
    picker.set(None);
    let request = async move {
        if remove {
            crate::backend::remove_reaction(id, emoji).await
        } else {
            crate::backend::add_reaction(id, emoji).await
        }
    };
    // The pill that was pressed may be gone when the answer comes.
    runtime_core::spawn_then_in(&crate::app::shell_alive(), request, |answer| {
        if let Err(why) = answer {
            crate::toast::failed(why);
        }
    });
}

/// Apply the server's authoritative post-state count for one emoji pill to the
/// shared reaction map (the LIVE path). The `ReactionAdd` / `ReactionRemove`
/// broadcast frames carry the total for the emoji, so the client SETS the pill
/// rather than tracking deltas — duplicate or out-of-order frames converge.
/// `reacted_override` is `Some(...)` only when the frame names this client's
/// own user (it sets the "you reacted" highlight); otherwise the existing
/// highlight is kept. Returns whether anything changed (the caller bumps
/// `reaction_rev` on `true` so the message list rebuilds).
pub(super) fn apply_reaction(
    map: Rc<RefCell<ReactionMap>>,
    key: MessageKey,
    emoji: String,
    count: u32,
    reacted_override: Option<bool>,
) -> bool {
    let mut m = map.borrow_mut();
    let inner = m.entry(key).or_default();
    let pos = inner.iter().position(|(e, _, _)| e == &emoji);
    let changed: bool;
    if count == 0 {
        if let Some(p) = pos {
            inner.remove(p);
            changed = true;
        } else {
            changed = false;
        }
    } else if let Some(p) = pos {
        let (e, c, reacted) = inner[p].clone();
        let reacted = reacted_override.unwrap_or(reacted);
        if c != count || reacted != inner[p].2 {
            inner[p] = (e, count, reacted);
            changed = true;
        } else {
            changed = false;
        }
    } else {
        inner.push((emoji, count, reacted_override.unwrap_or(false)));
        changed = true;
    }
    if m.get(&key).map_or(false, |v| v.is_empty()) {
        m.remove(&key);
    }
    changed
}

/// The reactions under a message, and a button to add another one. A message
/// without reactions gets neither: the bar over a message offers the first.
pub(super) fn reaction_area(
    key: MessageKey,
    reactions: Rc<RefCell<ReactionMap>>,
    picker: Signal<Option<MessageKey>>,
) -> Element {
    // One pill per current reaction (`styles::ReactionPill`, tinted when the
    // signed-in user reacted). A tap toggles it through the server; the pill
    // map then updates from the server's echo frames.
    let list: Vec<Reaction> = reactions.borrow().get(&key).cloned().unwrap_or_default();
    // Discord shows the add-reaction button only next to existing pills.
    if list.is_empty() {
        return ui! { view(style = StyleRules { ..Default::default() }) {} };
    }

    // The picker opens under the button.
    let place: Ref<ViewHandle> = Ref::new();
    let add = move || {
        if let Some(button) = AnchorTarget::from(place).rect() {
            crate::emoji_picker::set_anchor(button.x, button.y + button.height);
        }
        picker.set(Some(key));
    };
    let add_button = crate::mentions::can_here(discord_server::permissions::Permissions::ADD_REACTIONS).then(|| ui! {
        view {
            IconButton(
                test_id = "reaction-add",
                label = "Add Reaction",
                glyph = SMILE_PLUS,
                size = IconButtonSize::Small,
                round = true,
                on_press = add,
            )
        }
        .bind(place)
    });

    ui! {
        view(style = crate::styles::ReactionStrip()) {
            for (emoji, count, reacted) in list.iter(), key = emoji.to_string() {
                { reaction_pill(emoji, *count, *reacted, key, picker) }
            }
            if let Some(button) = add_button {
                button
            }
        }
    }
}

/// One reaction pill: the glyph (or custom-emoji chip), the count, tinted
/// when the signed-in user reacted, and a tap that toggles the current user's
/// reaction through the server. Keyed by the emoji glyph in the caller's loop:
/// pills appear and disappear as reactions change.
fn reaction_pill(emoji: &str, count: u32, reacted_by_me: bool, key: MessageKey, picker: Signal<Option<MessageKey>>) -> Element {
    let em = emoji.to_string();
    // The glyph, or the `:name:` of a server's own emoji.
    let word = crate::custom_emoji::plain(&em);
    let said = word.clone();
    let face = ui! {
        Picture(
            test_id = "reaction-emoji",
            src = crate::custom_emoji::token_emoji(&em).map(|e| e.image).unwrap_or_default(),
            alt = word,
            style = StyleRules {
                width: Some(px(18.0)),
                height: Some(px(18.0)),
                object_fit: Some(ObjectFit::Contain),
                ..Default::default()
            },
            instead = move || ui! { text(style = crate::styles::ReactionEmoji()) { said.clone() } },
        )
    };
    let reacted = if reacted_by_me { crate::styles::ReactionPillReacted::On } else { crate::styles::ReactionPillReacted::Off };
    let content = vec![face, ui! { text(style = crate::styles::ReactionCount()) { count.to_string() } }];
    // The pill follows from the server's echo, not from the press.
    pressable(content, move || request_live_reaction(key, em.clone(), reacted_by_me, picker))
        .with_style(crate::styles::ReactionPill().reacted(reacted))
        .a11y_state(move || if reacted_by_me { AccessibilityTraits::PRESSED } else { AccessibilityTraits::UNPRESSED })
        .test_id("reaction-pill")
        .into_element()
}

/// The add-reaction picker: a full-window overlay (opaque backdrop + centered
/// emoji grid) shown while `picker` names a message. Tapping a glyph adds a
/// reaction for that message and closes the picker; tapping the backdrop closes
/// it without adding. Reuses the overlay idiom (a `Position::Absolute` child of
/// the root `Relative` ancestor, painted last like `profile_region` /
/// `notif_region`) and the composer's emoji grid.
pub(super) fn reaction_picker_overlay(
    picker: Signal<Option<MessageKey>>,
    reactions: Rc<RefCell<ReactionMap>>,
    reaction_rev: Signal<u32>,
) -> Element {
    switch(
        move || picker.get(),
        move |p: &Option<MessageKey>| {
            let Some(sel) = p else {
                return ui! {
                    view(style = StyleRules {
                        width: Some(px(0.0)),
                        height: Some(px(0.0)),
                        ..Default::default()
                    }) {}
                };
            };
            let key = *sel;
            // Add (or bump) the picked emoji's reaction for this message, then
            // close the picker. LIVE rows (gateway-keyed) route through the
            // backend RPC (`request_live_reaction`) which persists a row and
            // broadcasts the count frame back into `gateway_incoming_effect` —
            // the pill is NOT mutated optimistically, the echo frame is the
            // single source of truth. MOCK rows keep the session-local mutation.
            let r = reactions.clone();
            let rev = reaction_rev;
            let close = picker;
            let pick_cb: Rc<dyn Fn(String)> = Rc::new(move |glyph: String| {
                let live = matches!(key, MessageKey::Live { .. });
                if live {
                    request_live_reaction(key, glyph, false, close);
                } else {
                    let mut m = r.borrow_mut();
                    let inner = m.entry(key).or_default();
                    if let Some(pos) = inner.iter().position(|(e, _, _)| e == &glyph) {
                        let (e, c, _) = inner[pos].clone();
                        inner[pos] = (e, c + 1, true);
                    } else {
                        inner.push((glyph, 1, true));
                    }
                    rev.set(rev.get() + 1);
                    close.set(None);
                }
            });
            // Transparent full-window layer (dismiss-on-outside-tap) with the
            // emoji picker card beside the button that opened it (centered
            // when no press was recorded); the chat stays visible behind it.
            let vp = viewport_size().get();
            let (width, height) = (crate::picker_card::card_width(), crate::picker_card::CARD_H);
            let (card_left, card_top) = match crate::emoji_picker::anchor() {
                Some(at) => crate::emoji_picker::place_card(at, width, height, vp.width, vp.height),
                None => ((vp.width - width) / 2.0, (vp.height - height) / 2.0),
            };
            ui! {
                view(style = StyleRules {
                    position: Some(Position::Absolute),
                    left: Some(px(0.0)),
                    top: Some(px(0.0)),
                    width: Some(pct(100.0)),
                    height: Some(pct(100.0)),
                    background: Some(col("transparent")),
                    ..Default::default()
                }) {
                    CloseLayer(on_press = move || picker.set(None))
                    view(style = StyleRules {
                        position: Some(Position::Absolute),
                        left: Some(px(card_left)),
                        top: Some(px(card_top)),
                        ..Default::default()
                    }) {
                        EmojiPicker(on_pick = Some(pick_cb), set = EmojiSet::Reaction)
                    }
                    .on_touch(|_| TouchResponse::CONSUMED)
                }
            }
        },
    )
}
