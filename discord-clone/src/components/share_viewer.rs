//! The screen-share viewer: a full-window layer that shows one or several
//! remote screen shares large, with a chip per active share to pick which ones
//! to watch and a button that puts the page into the browser's fullscreen.
//!
//! The small tiles in the sidebar cannot be watched (about 100 px wide), so a
//! share tile has an "open viewer" button; this layer is what it opens. The
//! video is the same `MediaStream` the tile uses (a handle, so two <video>
//! elements can show it); the viewer only draws while it is open.

use crate::call_people::{people_in, CallPerson, Roster};
use crate::call_video::CallVideo;
use crate::choice::ChoiceChip;
use crate::style_helpers::{col, pct, px};
use crate::text_button::{ButtonKind, TextButton};
use crate::theme;
use discord_server::voice::VoiceUser;
use runtime_core::accessibility::Role;
use runtime_core::{
    component, memo, rx, ui, AlignItems, Element, FlexDirection, FlexWrap, JustifyContent, Memo, Overflow, Position, Signal,
    StyleRules,
};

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

/// The viewer, while it is `open` during a call. It closes when the call ends.
#[component]
pub fn ShareViewer(
    open: Signal<bool>,
    watch: Signal<Vec<i64>>,
    joined: Signal<Option<(u32, u32)>>,
    rev: Signal<u32>,
    #[prop(static)] roster: Roster,
) -> Element {
    let shown = memo(move || joined.get().filter(|_| open.get()).map(|(_, channel)| i64::from(channel)));
    runtime_core::effect!({
        if joined.get().is_none() {
            open.set(false);
        }
    });
    ui! {
        match shown.get() {
            None => {},
            Some(channel) => {
                ShareScreens(channel = *channel, people = people_in(*channel, &roster, rev), rev = rev, open = open, watch = watch)
            }
        }
    }
}

/// The screens others share in `channel`: a chip for each, and the watched ones as large as they fit. None of it is built again
/// while people talk, or the videos would start over each time.
#[component]
fn ShareScreens(
    #[prop(static)] channel: i64,
    #[prop(required)] people: Memo<Vec<VoiceUser>>,
    #[prop(required)] rev: Signal<u32>,
    #[prop(required)] open: Signal<bool>,
    #[prop(required)] watch: Signal<Vec<i64>>,
) -> Element {
    let me = crate::auth::current_username();
    let sharers = memo(move || {
        people.with(|all| all.iter().filter(|p| p.screen_share && !p.username.eq_ignore_ascii_case(&me)).cloned().collect::<Vec<_>>())
    });
    let shown = memo(move || {
        let active: Vec<i64> = sharers.with(|all| all.iter().map(|p| p.user_id).collect());
        crate::share_watch::effective(&watch.get(), &active)
    });
    let count = memo(move || shown.with(|ids| ids.len()));
    ui! {
        view(style = StyleRules {
            position: Some(Position::Absolute),
            left: Some(px(0.0)),
            top: Some(px(0.0)),
            width: Some(pct(100.0)),
            height: Some(pct(100.0)),
            background: Some(col(theme::BG_PRIMARY)),
            flex_direction: Some(FlexDirection::Column),
            overflow: Some(Overflow::Hidden),
            ..Default::default()
        }, test_id = "share-viewer") {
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
                text(style = StyleRules { font_size: Some(px(12.0)), color: Some(col(theme::TEXT_FAINT)), ..Default::default() }) {
                    "Watching"
                }
                for person in sharers, key = person.user_id {
                    ShareChip(user = person.user_id, handle = person.username.clone(), shown = shown, watch = watch)
                }
                // The buttons stand at the right end.
                view(style = StyleRules { flex_grow: Some(crate::avatar_chip::grow(1.0)), ..Default::default() }) {}
                TextButton(
                    test_id = "share-popout",
                    label = "Pop out",
                    kind = ButtonKind::Secondary,
                    // One window per watched share.
                    on_press = move || {
                        for user in shown.peek() {
                            pop_out(channel, user);
                        }
                    },
                )
                TextButton(test_id = "share-fullscreen", label = "Fullscreen", kind = ButtonKind::Secondary, on_press = toggle_fullscreen)
                TextButton(test_id = "share-viewer-close", label = "Close", kind = ButtonKind::Secondary, on_press = move || open.set(false))
            }
            view(style = StyleRules {
                flex_direction: Some(FlexDirection::Row),
                flex_wrap: Some(FlexWrap::Wrap),
                flex_grow: Some(crate::avatar_chip::grow(1.0)),
                width: Some(pct(100.0)),
                ..Default::default()
            }, test_id = "share-grid") {
                for user in shown, key = user {
                    SharedScreen(who = CallPerson::new(channel, user, people, rev), count = count)
                }
                if count.get() == 0 {
                    view(style = StyleRules {
                        flex_grow: Some(crate::avatar_chip::grow(1.0)),
                        align_items: Some(AlignItems::Center),
                        justify_content: Some(JustifyContent::Center),
                        ..Default::default()
                    }) {
                        text(style = StyleRules { font_size: Some(px(14.0)), color: Some(col(theme::TEXT_FAINT)), ..Default::default() }) {
                            "Nobody else is sharing their screen right now."
                        }
                    }
                }
            }
        }
    }
}

/// Somebody who shares their screen; a press watches it or stops to.
#[component]
fn ShareChip(
    #[prop(static)] user: i64,
    #[prop(static)] handle: String,
    #[prop(required)] shown: Memo<Vec<i64>>,
    #[prop(required)] watch: Signal<Vec<i64>>,
) -> Element {
    let name = rx!({
        crate::mentions::people_revision();
        crate::auth::shown_name(&handle)
    });
    ui! {
        ChoiceChip(
            test_id = "share-chip",
            label = name,
            role = Role::Checkbox,
            chosen = rx!(shown.with(|ids| ids.contains(&user))),
            // Toggle against what is on screen, so the first click on a second chip adds it to the default pick instead of
            // replacing it.
            on_press = move || watch.set(crate::share_watch::toggle(&shown.peek(), user)),
        )
    }
}

/// One of `count` watched screens.
#[component]
fn SharedScreen(#[prop(required)] who: CallPerson, #[prop(required)] count: Memo<usize>) -> Element {
    let cell_style = move || {
        let (cols, rows) = (crate::share_watch::columns(count.get()), crate::share_watch::rows(count.get()));
        StyleRules {
            width: Some(pct(100.0 / cols as f32)),
            height: Some(pct(100.0 / rows as f32)),
            padding_left: Some(px(3.0)),
            padding_right: Some(px(3.0)),
            padding_top: Some(px(3.0)),
            padding_bottom: Some(px(3.0)),
            ..Default::default()
        }
    };
    ui! {
        view(style = cell_style, test_id = "share-view") {
            view(style = StyleRules {
                position: Some(Position::Relative),
                width: Some(pct(100.0)),
                height: Some(pct(100.0)),
                align_items: Some(AlignItems::Center),
                justify_content: Some(JustifyContent::Center),
                ..Default::default()
            }) {
                text(style = StyleRules { font_size: Some(px(13.0)), color: Some(col(theme::TEXT_FAINT)), ..Default::default() }) {
                    "Waiting for the video…"
                }
                CallVideo(who = who, fill = false)
            }
        }
    }
}
