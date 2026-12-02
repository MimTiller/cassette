//! The screen-share viewer: a full-window layer that shows one or several
//! remote screen shares large, with a chip per active share to pick which ones
//! to watch and a button that puts the page into the browser's fullscreen.
//!
//! The small tiles in the sidebar cannot be watched (about 100 px wide), so a
//! share tile has an "open viewer" button; this layer is what it opens. The
//! video is the same `MediaStream` the tile uses (a handle, so two <video>
//! elements can show it); the viewer only draws while it is open.

use crate::style_helpers::{col, pct, px, rounded};
use crate::theme;
use runtime_core::{
    component, switch, ui, AlignItems, Element, FlexDirection, FlexWrap, FontWeight, JustifyContent, Overflow,
    Position, Signal, StyleRules, TouchPhase, TouchResponse,
};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;


#[cfg(target_arch = "wasm32")]
web_glue::import! {
    // Enter or leave the browser's fullscreen for the whole page. Returns 1
    // when it asked to enter, 0 when it left.
    fn js_toggle_fullscreen() -> u32 =
        "() => { if (document.fullscreenElement) { document.exitFullscreen(); return 0; } document.documentElement.requestFullscreen(); return 1; }";
}

#[cfg(target_arch = "wasm32")]
web_glue::import! {
    // Open (or reuse) a small window for one share and play the stream `s` in it. The window is same-origin, so it can play
    // the page's own MediaStream directly: nothing more is sent over the network. 1 when it opened, 0 when the browser
    // blocked the popup.
    fn js_pop_out(s: u32, key: u32) -> u32 =
        "(s, key) => { const stream = G.get(s); \
           const w = window.open('', 'share-' + key, 'popup=yes,width=960,height=540'); \
           if (!w) return 0; \
           const d = w.document; \
           if (!d.getElementById('v')) { \
             d.title = 'Screen share'; \
             d.body.style.cssText = 'margin:0;background:#000;height:100vh'; \
             const v = d.createElement('video'); v.id = 'v'; v.autoplay = true; v.muted = true; v.playsInline = true; \
             v.style.cssText = 'width:100%;height:100%;object-fit:contain;background:#000'; \
             d.body.appendChild(v); } \
           const v = d.getElementById('v'); v.srcObject = stream; \
           const p = v.play(); if (p) p.catch(() => {}); \
           for (const t of stream.getVideoTracks()) t.addEventListener('ended', () => { try { w.close(); } catch (_) {} }); \
           w.focus(); return 1; }";
}

/// Show one remote share in its own browser window, so it can sit on another monitor or beside other windows. Must be called
/// from a click (browsers block popups otherwise). False when the share has no browser stream here or the popup was blocked.
pub(crate) fn pop_out(channel_id: i64, user_id: i64) -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        let Some(stream) = crate::backend::video_feed(channel_id, user_id) else { return false };
        let Some(native) = stream.native_source() else { return false };
        let Some(js) = native.downcast_ref::<web_glue::dom::MediaStream>() else { return false };
        // SAFETY: a live stream handle; the key is a plain number naming the window.
        unsafe { js_pop_out(js.as_js().raw(), user_id as u32) == 1 }
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = (channel_id, user_id);
        false
    }
}

fn toggle_fullscreen() {
    #[cfg(target_arch = "wasm32")]
    {
        // SAFETY: the snippet takes no handles and only toggles page fullscreen.
        let _ = unsafe { js_toggle_fullscreen() };
    }
}

/// The sharers in the joined channel, as (user id, name), in roster order.
fn active_shares(
    roster: &Rc<RefCell<HashMap<i64, Vec<discord_server::voice::VoiceUser>>>>,
    channel_id: i64,
) -> Vec<(i64, String)> {
    match roster.borrow().get(&channel_id) {
        Some(users) => users.iter().filter(|u| u.screen_share).map(|u| (u.user_id, u.username.clone())).collect(),
        None => Vec::new(),
    }
}

fn pill(label: &str, test_id: &'static str, on: bool) -> StyleRules {
    let _ = (label, test_id);
    StyleRules {
        height: Some(px(28.0)),
        padding_left: Some(px(12.0)),
        padding_right: Some(px(12.0)),
        background: Some(col(if on { theme::ACCENT } else { theme::BG_SECONDARY })),
        align_items: Some(AlignItems::Center),
        justify_content: Some(JustifyContent::Center),
        ..rounded(14.0)
    }
}

#[component]
pub fn ShareViewer(
    open: Signal<bool>,
    watch: Signal<Vec<i64>>,
    joined: Signal<Option<(u32, u32)>>,
    rev: Signal<u32>,
    #[prop(static)] roster: Rc<RefCell<HashMap<i64, Vec<discord_server::voice::VoiceUser>>>>,
) -> Element {
    let open_for_wrap = open;
    let wrap_style = move || StyleRules {
        position: Some(Position::Absolute),
        left: Some(px(0.0)),
        top: Some(px(0.0)),
        width: Some(if open_for_wrap.get() { pct(100.0) } else { px(0.0) }),
        height: Some(if open_for_wrap.get() { pct(100.0) } else { px(0.0) }),
        background: Some(col(theme::BG_PRIMARY)),
        flex_direction: Some(FlexDirection::Column),
        overflow: Some(Overflow::Hidden),
        ..Default::default()
    };

    let body = ui! {
        switch(
            move || (open.get(), rev.get(), watch.get(), joined.get()),
            move |state: &(bool, u32, Vec<i64>, Option<(u32, u32)>)| {
                let (is_open, _, picked, joined_now) = state.clone();
                if !is_open {
                    return ui! { view(style = StyleRules { width: Some(px(0.0)), height: Some(px(0.0)), ..Default::default() }) {} };
                }
                let channel_id = joined_now.map(|(_, ch)| ch as i64).unwrap_or(-1);
                let active = active_shares(&roster, channel_id);
                let ids: Vec<i64> = active.iter().map(|(u, _)| *u).collect();
                let shown = crate::share_watch::effective(&picked, &ids);

                // Header: one chip per active share, then fullscreen and close.
                let mut chips: Vec<Element> = Vec::new();
                for (uid, name) in active.iter().cloned() {
                    let on = shown.contains(&uid);
                    let toggle_watch = watch;
                    let picked_now = shown.clone();
                    chips.push(ui! {
                        view(style = pill(&name, "share-chip", on), test_id = "share-chip") {
                            text(style = StyleRules {
                                font_size: Some(px(12.0)),
                                font_weight: Some(FontWeight::SemiBold),
                                color: Some(col(theme::TEXT_STRONG)),
                                max_lines: Some(1u32),
                                ..Default::default()
                            }) { name }
                        }
                            .on_touch(move |ev| {
                                if ev.phase == TouchPhase::Began {
                                    // Toggle against what is on screen, so the
                                    // first click on a second chip adds it to the
                                    // default pick instead of replacing it.
                                    toggle_watch.set(crate::share_watch::toggle(&picked_now, uid));
                                    TouchResponse::CONSUMED
                                } else {
                                    TouchResponse::IGNORED
                                }
                            })
                    });
                }
                let close_open = open;
                let popout_ids = shown.clone();
                let header = ui! {
                    view(style = StyleRules {
                        flex_direction: Some(FlexDirection::Row),
                        align_items: Some(AlignItems::Center),
                        gap: Some(px(8.0)),
                        padding_left: Some(px(12.0)),
                        padding_right: Some(px(12.0)),
                        padding_top: Some(px(8.0)),
                        padding_bottom: Some(px(8.0)),
                        flex_wrap: Some(FlexWrap::Wrap),
                        ..Default::default()
                    }, test_id = "share-viewer-header") {
                        text(style = StyleRules {
                            font_size: Some(px(12.0)),
                            color: Some(col(theme::TEXT_FAINT)),
                            ..Default::default()
                        }) { "Watching".to_string() }
                        for chip in chips.into_iter() { { chip } }
                        view(style = StyleRules { flex_shrink: Some(crate::avatar_chip::grow(1.0)), ..Default::default() }) {}
                        view(style = pill("Pop out", "share-popout", false), test_id = "share-popout") {
                            text(style = StyleRules { font_size: Some(px(12.0)), color: Some(col(theme::TEXT_STRONG)), ..Default::default() }) { "Pop out".to_string() }
                        }
                            .on_touch(move |ev| {
                                if ev.phase == TouchPhase::Began {
                                    // One window per watched share.
                                    for uid in popout_ids.iter().copied() {
                                        pop_out(channel_id, uid);
                                    }
                                    TouchResponse::CONSUMED
                                } else {
                                    TouchResponse::IGNORED
                                }
                            })
                        view(style = pill("Fullscreen", "share-fullscreen", false), test_id = "share-fullscreen") {
                            text(style = StyleRules { font_size: Some(px(12.0)), color: Some(col(theme::TEXT_STRONG)), ..Default::default() }) { "Fullscreen".to_string() }
                        }
                            .on_touch(move |ev| {
                                if ev.phase == TouchPhase::Began {
                                    toggle_fullscreen();
                                    TouchResponse::CONSUMED
                                } else {
                                    TouchResponse::IGNORED
                                }
                            })
                        view(style = pill("Close", "share-viewer-close", false), test_id = "share-viewer-close") {
                            text(style = StyleRules { font_size: Some(px(12.0)), color: Some(col(theme::TEXT_STRONG)), ..Default::default() }) { "Close".to_string() }
                        }
                            .on_touch(move |ev| {
                                if ev.phase == TouchPhase::Began {
                                    close_open.set(false);
                                    TouchResponse::CONSUMED
                                } else {
                                    TouchResponse::IGNORED
                                }
                            })
                    }
                };

                // The grid of shown shares (or a line when nobody shares).
                let n = shown.len();
                let cols = crate::share_watch::columns(n);
                let rows = crate::share_watch::rows(n);
                let cell_w = 100.0 / cols as f32;
                let cell_h = 100.0 / rows as f32;
                let mut cells: Vec<Element> = Vec::new();
                for uid in shown.iter().copied() {
                    let name = active.iter().find(|(u, _)| *u == uid).map(|(_, n)| n.clone()).unwrap_or_default();
                    let video: Element = match crate::backend::video_feed(channel_id, uid) {
                        Some(stream) => video_sdk::Video(video_sdk::VideoProps {
                            source: video_sdk::stream(stream),
                            autoplay: true,
                            muted: true,
                            object_fit: video_sdk::ObjectFit::Contain,
                            ..Default::default()
                        })
                        .with_style(StyleRules { width: Some(pct(100.0)), height: Some(pct(100.0)), ..Default::default() })
                        .into(),
                        None => ui! {
                            text(style = StyleRules { font_size: Some(px(13.0)), color: Some(col(theme::TEXT_FAINT)), ..Default::default() }) {
                                "Waiting for the video…".to_string()
                            }
                        },
                    };
                    cells.push(ui! {
                        view(style = StyleRules {
                            width: Some(pct(cell_w)),
                            height: Some(pct(cell_h)),
                            align_items: Some(AlignItems::Center),
                            justify_content: Some(JustifyContent::Center),
                            padding_left: Some(px(3.0)),
                            padding_right: Some(px(3.0)),
                            padding_top: Some(px(3.0)),
                            padding_bottom: Some(px(3.0)),
                            ..Default::default()
                        }, test_id = "share-view") {
                            { video }
                        }
                    });
                    let _ = name;
                }
                let grid: Element = if n == 0 {
                    ui! {
                        view(style = StyleRules { flex_shrink: Some(crate::avatar_chip::grow(1.0)), align_items: Some(AlignItems::Center), justify_content: Some(JustifyContent::Center), ..Default::default() }) {
                            text(style = StyleRules { font_size: Some(px(14.0)), color: Some(col(theme::TEXT_FAINT)), ..Default::default() }) {
                                "Nobody is sharing their screen right now.".to_string()
                            }
                        }
                    }
                } else {
                    ui! {
                        view(style = StyleRules {
                            flex_direction: Some(FlexDirection::Row),
                            flex_wrap: Some(FlexWrap::Wrap),
                            flex_shrink: Some(crate::avatar_chip::grow(1.0)),
                            width: Some(pct(100.0)),
                            ..Default::default()
                        }, test_id = "share-grid") {
                            for cell in cells.into_iter() { { cell } }
                        }
                    }
                };
                ui! {
                    view(style = StyleRules { flex_direction: Some(FlexDirection::Column), width: Some(pct(100.0)), height: Some(pct(100.0)), ..Default::default() }) {
                        { header }
                        { grid }
                    }
                }
            },
        )
    };
    ui! {
        view(style = wrap_style, test_id = "share-viewer") {
            { body }
        }
    }
}
