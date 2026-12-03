//! `create_channel_modal` — the "New Channel" modal for a live server's
//! channel sidebar.
//!
//! A centered card over a dimmed full-screen backdrop (the build-once/toggle
//! idiom of `join_modal.rs` / `invite_modal.rs`: when `open` is false the
//! wrapper collapses to zero size; when true it fills the window). It has
//! three visual states:
//!
//! - **Input** (default): a channel-name `text_input`, a two-button kind
//!   toggle ("Text" / "Voice"), and a **Create** button.
//! - **Error**: when the backend rejects the call (e.g. insufficient
//!   privileges), the backend's own message is shown inline above the Create
//!   button (the input keeps the typed name so it can be corrected).
//!
//! The `open` / `name` / `kind` / `busy` / `error` signals are owned by the
//! caller (`app.rs`), which resets them on open so a re-open starts fresh.
//! `server_id` is the caller's `active_live_server` (read at submit time — the
//! modal is built once and lives across live-server switches). `channels` is
//! the caller's live channel list; on a successful create it is re-fetched via
//! `crate::servers::list_channels` so the new channel appears without a reload
//! (the same refresh `join_modal.rs` uses for `live_servers`). The only
//! client-side gate is a non-empty name; all real rejection and its wording
//! comes from the backend.
//!
//! Idioms: the states are one `switch` keyed on `(error, busy)`; each arm
//! builds its own `Element` (`Element` is not `Copy`). `Signal` is `Copy`, so
//! every `move` closure captures a copy and stays `Fn`. Buttons carrying an
//! `.on_touch` chain are built as `let` bindings (the `close_btn` idiom in
//! `invite_modal.rs`) so the method chain lives outside the `ui!` child
//! position.
use crate::theme;
use runtime_core::{
    component, icon, ui, AlignItems, Tokenized, Element, FlexDirection, FontWeight, JustifyContent,
    Overflow, Position, Signal, StyleRules, TouchPhase, TouchResponse,
};

use crate::style_helpers::{col, pct, px, rounded};

// Discord dark palette (kept local so the component is self-contained).

/// The "New Channel" modal for a live server. `server_id` is the caller's
/// `active_live_server` (`None` when not in live mode — submit is a no-op);
/// `name` is the typed channel name; `kind` is `"text"` or `"voice"`; `busy`
/// is true while the RPC is in flight; `error` holds the backend's rejection
/// message; `channels` is the live channel list, re-fetched on a successful
/// create. All signals are owned by the caller and reset on re-open.
#[component]
pub fn CreateChannelModal(
    open: Signal<bool>,
    server_id: Signal<Option<i64>>,
    name: Signal<String>,
    kind: Signal<String>,
    busy: Signal<bool>,
    error: Signal<String>,
    channels: Signal<Vec<crate::servers::ChannelSummary>>,
) -> Element {
    let close = open;
    let sid = server_id;
    let n = name;
    let k = kind;
    let b = busy;
    let e = error;
    let ch = channels;
    // "Private channel": hidden from @everyone; only its creator (and anyone
    // later let in) can see it.
    let private = runtime_core::signal(false);

    // Shared card/field/button styles (one static pass).
    let card_style = StyleRules {
        padding_top: Some(px(20.0)),
        padding_bottom: Some(px(20.0)),
        padding_left: Some(px(20.0)),
        padding_right: Some(px(20.0)),
        ..crate::style_helpers::modal_card(340.0)
    };
    let title_style = StyleRules {
        font_size: Some(px(18.0)),
        font_weight: Some(FontWeight::Bold),
        color: Some(col(theme::TEXT_STRONG)),
        ..Default::default()
    };
    let sub_style = StyleRules {
        font_size: Some(px(13.0)),
        color: Some(col(theme::TEXT_MUTED)),
        margin_top: Some(px(4.0)),
        ..Default::default()
    };
    let input_style = StyleRules {
        margin_top: Some(px(16.0)),
        ..crate::style_helpers::text_field_style()
    };
    let seg_row_style = StyleRules {
        margin_top: Some(px(12.0)),
        flex_direction: Some(FlexDirection::Row),
        gap: Some(px(8.0)),
        ..Default::default()
    };
    // The kind segment buttons: one `StyleRules` per button, driven by whether
    // the current `kind` signal matches (re-runs reactively on toggle).
    let seg_style = move |selected: bool| StyleRules {
        height: Some(px(32.0)),
        flex_grow: Some(runtime_core::Tokenized::Literal(1.0)),
        background: Some(col(if selected { theme::ACCENT } else { theme::BUTTON_SECONDARY })),
        align_items: Some(AlignItems::Center),
        justify_content: Some(JustifyContent::Center),
        ..rounded(8.0)
    };
    let seg_label_style = StyleRules {
        font_size: Some(px(14.0)),
        font_weight: Some(FontWeight::SemiBold),
        color: Some(col(theme::TEXT_STRONG)),
        ..Default::default()
    };
    let err_style = StyleRules {
        font_size: Some(px(13.0)),
        color: Some(col(theme::DANGER)),
        margin_top: Some(px(12.0)),
        ..Default::default()
    };

    // --- Create handler ------------------------------------------------------
    // `move` closure: every captured copy is `Copy`, so it stays `Fn` across
    // taps. The client-side gates are: (1) the in-flight `busy` guard — without
    // it a fast double-tap fires two `create_channel` RPCs and mints two
    // duplicate channels (the backend has no unique-name constraint and never
    // rejects "already taken", so the client guard is the only protection);
    // the same guard the `create_server_modal` uses. (2) A non-empty name (and
    // a live server). The backend's rejection is surfaced verbatim in `error`.
    // The `name` signal is the input's source of truth. `value = name` is the
    // signal→widget leg only: keystrokes arrive via `on_change` (per the
    // `input_with_submit.rs` recipe — "without this, the signal never updates
    // and `get()` is always empty"). Without this callback the `name` signal
    // stayed empty while the DOM field showed the typed text, so Create always
    // hit the empty-name guard and silently did nothing. `Signal` is `Copy`,
    // so this closure captures a copy of `n` and stays `Fn` on each keystroke.
    let on_name_change = move |s: String| n.set(s);

    let on_create = move || {
        if b.get() {
            return;
        }
        let raw = n.get();
        let trimmed = raw.trim().to_string();
        let Some(sid0) = sid.get() else {
            return;
        };
        if trimmed.is_empty() {
            return;
        }
        let kind0 = k.get();
        let private0 = private.get();
        b.set(true);
        e.set(String::new());
        let e2 = e;
        let b2 = b;
        let ch2 = ch;
        let close2 = close;
        // `spawn_then_in` anchored on the app shell: both RPCs happen in the
        // future and every signal write happens in the callback, so a torn-
        // down scope can't land a write on a freed slot (join_modal idiom).
        runtime_core::spawn_then_in(
            &crate::app::shell_alive(),
            async move {
                let created = crate::backend::create_channel(sid0, trimmed, kind0, None, private0).await;
                let list = match created {
                    Ok(_) => crate::backend::list_channels(sid0).await.ok(),
                    Err(_) => None,
                };
                (created, list)
            },
            move |(created, list)| {
                match created {
                    Ok(_) => {
                        private.set(false);
                        // The backend persisted the channel; re-fetch the live
                        // channel list (the same RPC the live sidebar's row
                        // fetch uses) so the new channel appears without a
                        // reload, then close the modal.
                        if let Some(list) = list {
                            ch2.set(list);
                        }
                        close2.set(false);
                    }
                    Err(msg) => e2.set(msg),
                }
                b2.set(false);
            },
        );
    };

    // --- Body: a match keyed on (error, busy, is_category, private) ---------
    // Error > input. The busy state only changes the Create button label, so
    // it stays on the input arm. `ui!` lowers the `match` to the reactive
    // switch, so the key still re-runs the arm whenever any of its four
    // inputs change. Each arm builds its own `Element`.
    //
    // The two cards share the whole prelude, so it lives in a closure called
    // fresh from each arm: Elements aren't `Copy`, and each call builds new
    // ones (a pre-built one splatted into an `Fn` render closure is moved out
    // on the first rebuild — E0507). The two kind segments + the Create
    // button are built inside it, per rebuild, which is also why every
    // closure they reference (`seg_style`, `on_create`) captures only `Copy`
    // signals.
    let card = move |err: String, is_category: bool, is_private: bool| -> Element {
            let private_row = || -> Element {
                if !crate::backend::capabilities().private_channels {
                    return ui! { view {} };
                }
                ui! {
                    view(style = StyleRules {
                        flex_direction: Some(FlexDirection::Row),
                        align_items: Some(AlignItems::Center),
                        gap: Some(px(12.0)),
                        ..Default::default()
                    }) {
                        text(style = StyleRules {
                            font_size: Some(px(14.0)),
                            color: Some(col(theme::TEXT_NORMAL)),
                            flex_grow: Some(runtime_core::Tokenized::Literal(1.0)),
                            ..Default::default()
                        }) { "Private channel".to_string() }
                        { crate::controls::toggle(is_private, true, move || private.set(!private.get())) }
                    }
                }
            };
            // The channel type, as Discord shows it: two option cards (icon, name, one line on what it is for), the chosen one
            // lit. Each sets `kind`; the style closures re-run on toggle. Test ids as before.
            let option_style = move |on: bool| StyleRules {
                flex_direction: Some(FlexDirection::Row),
                align_items: Some(AlignItems::Center),
                gap: Some(px(12.0)),
                padding_top: Some(px(10.0)),
                padding_bottom: Some(px(10.0)),
                padding_left: Some(px(12.0)),
                padding_right: Some(px(12.0)),
                background: Some(col(if on { theme::BG_SELECTED } else { theme::BG_SECONDARY })),
                border_top_width: Some(Tokenized::Literal(1.0)),
                border_right_width: Some(Tokenized::Literal(1.0)),
                border_bottom_width: Some(Tokenized::Literal(1.0)),
                border_left_width: Some(Tokenized::Literal(1.0)),
                border_top_color: Some(col(if on { theme::ACCENT } else { "transparent" })),
                border_right_color: Some(col(if on { theme::ACCENT } else { "transparent" })),
                border_bottom_color: Some(col(if on { theme::ACCENT } else { "transparent" })),
                border_left_color: Some(col(if on { theme::ACCENT } else { "transparent" })),
                ..crate::style_helpers::rounded(6.0)
            };
            let option_name = StyleRules { font_size: Some(px(15.0)), font_weight: Some(FontWeight::SemiBold), color: Some(col(theme::TEXT_NORMAL)), ..Default::default() };
            let option_about = StyleRules { font_size: Some(px(12.0)), color: Some(col(theme::TEXT_MUTED)), ..Default::default() };
            let section = StyleRules { font_size: Some(px(12.0)), font_weight: Some(FontWeight::Bold), color: Some(col(theme::TEXT_MUTED)), margin_top: Some(px(14.0)), margin_bottom: Some(px(6.0)), ..Default::default() };
            let text_seg = ui! {
                view(style = move || option_style(k.get() == "text"), test_id = "create-channel-kind-text") {
                    icon(icons_lucide::HASH).color(|| theme::live(theme::TEXT_MUTED)).size(22.0)
                    view(style = StyleRules { flex_direction: Some(FlexDirection::Column), flex_grow: Some(Tokenized::Literal(1.0)), ..Default::default() }) {
                        text(style = option_name.clone()) { "Text".to_string() }
                        text(style = option_about.clone()) { "Send messages, images, GIFs and links".to_string() }
                    }
                }
                .on_touch(move |ev| {
                    if ev.phase == TouchPhase::Ended {
                        k.set("text".to_string());
                    }
                    TouchResponse::CONSUMED
                })
            };
            let voice_seg = ui! {
                view(style = move || option_style(k.get() == "voice"), test_id = "create-channel-kind-voice") {
                    icon(icons_lucide::VOLUME_2).color(|| theme::live(theme::TEXT_MUTED)).size(22.0)
                    view(style = StyleRules { flex_direction: Some(FlexDirection::Column), flex_grow: Some(Tokenized::Literal(1.0)), ..Default::default() }) {
                        text(style = option_name.clone()) { "Voice".to_string() }
                        text(style = option_about.clone()) { "Hang out together with voice and screen share".to_string() }
                    }
                }
                .on_touch(move |ev| {
                    if ev.phase == TouchPhase::Ended {
                        k.set("voice".to_string());
                    }
                    TouchResponse::CONSUMED
                })
            };
            let (title, placeholder, name_label, create_label) = if is_category {
                ("Create Category", "New Category", "CATEGORY NAME", "Create Category")
            } else {
                ("Create Channel", "new-channel", "CHANNEL NAME", "Create Channel")
            };
            let kind_block = || -> Element {
                if is_category {
                    return ui! { view(style = StyleRules { height: Some(px(0.0)), ..Default::default() }) {} };
                }
                ui! {
                    view(style = StyleRules { flex_direction: Some(FlexDirection::Column), gap: Some(px(8.0)), ..Default::default() }) {
                        text(style = section.clone()) { "CHANNEL TYPE".to_string() }
                        { text_seg }
                        { voice_seg }
                    }
                }
            };
            let creating = b.clone();
            let create_btn = crate::controls::button_view_live("create-channel-create", crate::controls::ButtonKind::Primary, {
                let creating = creating.clone();
                move || if creating.get() { "Creating…".to_string() } else { create_label.to_string() }
            }, on_create);
            let close2 = close;
            let close_btn = ui! { crate::controls::modal_close_button(move || close2.set(false)) };
            let close3 = close;
            let cancel_btn = ui! {
                view(style = StyleRules {
                    padding_top: Some(px(8.0)),
                    padding_bottom: Some(px(8.0)),
                    padding_left: Some(px(14.0)),
                    padding_right: Some(px(14.0)),
                    ..crate::style_helpers::rounded(4.0)
                }, test_id = "create-channel-cancel") {
                    text(style = StyleRules { font_size: Some(px(14.0)), color: Some(col(theme::TEXT_NORMAL)), ..Default::default() }) { "Cancel".to_string() }
                }
                .on_touch(move |ev| {
                    if ev.phase == TouchPhase::Ended {
                        close3.set(false);
                    }
                    TouchResponse::CONSUMED
                })
            };
            let error_line: Element = if err.is_empty() {
                ui! { view {} }
            } else {
                ui! { text(style = err_style.clone()) { err.clone() } }
            };
            // The name field with the kind's icon in front of it (Discord's "# new-channel").
            let kind_icon = move || if k.get() == "voice" { icons_lucide::VOLUME_2 } else { icons_lucide::HASH };
            let name_field = ui! {
                view(style = StyleRules {
                    flex_direction: Some(FlexDirection::Row),
                    align_items: Some(AlignItems::Center),
                    gap: Some(px(6.0)),
                    ..Default::default()
                }) {
                    if !is_category {
                        icon(kind_icon()).color(|| theme::live(theme::TEXT_MUTED)).size(18.0)
                    }
                    view(style = StyleRules { flex_grow: Some(Tokenized::Literal(1.0)), ..Default::default() }) {
                        text_input(
                            value = name.clone(),
                            on_change = on_name_change.clone(),
                            placeholder = placeholder.to_string(),
                            style = input_style.clone(),
                            test_id = "create-channel-name-input",
                        )
                    }
                }
            };
            ui! {
                view(style = card_style.clone()) {
                    text(style = title_style.clone()) { title.to_string() }
                    { kind_block() }
                    text(style = section.clone()) { name_label.to_string() }
                    { name_field }
                    { private_row() }
                    { error_line }
                    view(style = StyleRules {
                        flex_direction: Some(FlexDirection::Row),
                        justify_content: Some(JustifyContent::FlexEnd),
                        align_items: Some(AlignItems::Center),
                        gap: Some(px(8.0)),
                        margin_top: Some(px(18.0)),
                        ..Default::default()
                    }) {
                        { cancel_btn }
                        { create_btn }
                    }
                    { close_btn }
                }
            }
    };

    let body = ui! {
        match (error.get().clone(), busy.get(), k.get() == "category", private.get()) {
            // `kind == "category"` is in the key: a category gets its own
            // title and no Text/Voice toggle (the server menu's Create
            // Category opens this modal with that kind preset).
            (err, _, is_category, is_private) if !err.is_empty() => {{
                card(err.clone(), *is_category, *is_private)
            }},
            // No error: the input arm.
            (_, _, is_category, is_private) => {{
                card(String::default(), *is_category, *is_private)
            }},
        }
    };

    // --- Full-screen backdrop + centered card --------------------------------
    // The card wrapper consumes its own touch so a tap on the card does NOT
    // close; a tap on the backdrop (outside the card) closes the modal.
    let open_chk = open;
    let wrap_style = move || StyleRules {
        position: Some(Position::Absolute),
        left: Some(px(0.0)),
        top: Some(px(0.0)),
        width: Some(if open_chk.get() { pct(100.0) } else { px(0.0) }),
        height: Some(if open_chk.get() { pct(100.0) } else { px(0.0) }),
        background: Some(col(theme::OVERLAY)),
        align_items: Some(AlignItems::Center),
        justify_content: Some(JustifyContent::Center),
        overflow: Some(Overflow::Hidden),
        ..Default::default()
    };
    let card = ui! {
        view {
            { body }
        }
        .on_touch(move |_ev| TouchResponse::CONSUMED)
    };
    ui! {
        view(style = wrap_style) {
            { card }
        }
        .on_touch(move |ev| {
            if ev.phase == TouchPhase::Ended {
                close.set(false);
            }
            TouchResponse::CONSUMED
        })
    }
}
