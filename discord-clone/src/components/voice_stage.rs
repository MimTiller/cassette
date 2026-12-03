//! The voice stage: Discord's big voice-channel view. Opened by tapping the voice channel you are already in; it covers the main
//! column (the sidebar stays) with one large tile per person: their screen share or camera when they have one, otherwise their
//! avatar centred on a colour, with their name bottom-left and a ring while they speak. A bar at the bottom has the mic, camera
//! and share buttons and the red leave button.
//!
//! Three parts redraw on their own signals: the header (channel name), the tiles (every roster / speaking change) and the control
//! bar (only its own button states). The bar must not redraw with the tiles: the speaking ring changes several times a second, and
//! a button replaced between a press and its release never sees the release.

use crate::style_helpers::{col, pct, px, rounded};
use crate::theme;
use icons_lucide::{MIC, MIC_OFF, PHONE_OFF, SCREEN_SHARE, VIDEO, VIDEO_OFF, VOLUME_2};
use runtime_core::{
    component, icon, switch, ui, AlignItems, Element, FlexDirection, FlexWrap, FontWeight, JustifyContent, Overflow, Position,
    Signal, StyleRules, TouchPhase, TouchResponse, Tokenized,
};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

/// The speaking ring: green while they talk and neither they nor this tab muted them.
fn ring_role(speaking: bool, muted: bool, local_muted: bool) -> Option<&'static str> {
    if speaking && !muted && !local_muted { Some(theme::SUCCESS) } else { None }
}

/// A person's tile colour: the colour of their highest coloured role (the same one their name wears in chat), or a neutral grey when
/// they hold none. Roles are read for the server being viewed; a person it does not know gets the grey.
fn tile_background(username: &str) -> runtime_core::Tokenized<runtime_core::Color> {
    match crate::mentions::name_color(username) {
        Some(hex) if !hex.is_empty() => theme::fixed(&hex),
        _ => col(theme::BUTTON_SECONDARY),
    }
}

fn round_btn(on: bool, danger: bool) -> StyleRules {
    StyleRules {
        width: Some(px(48.0)),
        height: Some(px(48.0)),
        background: Some(col(if danger { theme::DANGER } else if on { theme::TEXT_STRONG } else { theme::BG_SECONDARY })),
        align_items: Some(AlignItems::Center),
        justify_content: Some(JustifyContent::Center),
        ..rounded(24.0)
    }
}

/// The channel whose stage is showing: the stage's channel when it is also the one the caller is in.
fn open_channel(stage: Option<i64>, joined: Option<(u32, u32)>) -> Option<i64> {
    match (stage, joined) {
        (Some(c), Some((_, j))) if c == j as i64 => Some(c),
        _ => None,
    }
}

fn nothing() -> Element {
    ui! { view(style = StyleRules { width: Some(px(0.0)), height: Some(px(0.0)), ..Default::default() }) {} }
}

#[component]
pub fn VoiceStage(
    stage: Signal<Option<i64>>,
    joined: Signal<Option<(u32, u32)>>,
    rev: Signal<u32>,
    muted: Signal<bool>,
    deafened: Signal<bool>,
    camera: Signal<bool>,
    screen_share: Signal<bool>,
    err: Signal<Option<(i64, String)>>,
    viewer_open: Signal<bool>,
    share_dialog: Signal<bool>,
    watch: Signal<Vec<i64>>,
    channels: Signal<Vec<crate::servers::ChannelSummary>>,
    #[prop(static)] roster: Rc<RefCell<HashMap<i64, Vec<discord_server::voice::VoiceUser>>>>,
) -> Element {
    let wrap_style = move || {
        let on = open_channel(stage.get(), joined.get()).is_some();
        StyleRules {
            position: Some(Position::Absolute),
            left: Some(px(0.0)),
            top: Some(px(0.0)),
            width: Some(if on { pct(100.0) } else { px(0.0) }),
            height: Some(if on { pct(100.0) } else { px(0.0) }),
            background: Some(col(theme::BG_FLOATING)),
            flex_direction: Some(FlexDirection::Column),
            overflow: Some(Overflow::Hidden),
            ..Default::default()
        }
    };

    // --- header: the channel's name -------------------------------------------------------------------------------------
    let header = ui! {
        switch(
            move || (open_channel(stage.get(), joined.get()), channels.get().len()),
            move |state: &(Option<i64>, usize)| {
                let Some(cid) = state.0 else { return nothing() };
                let chan_name = channels.get().iter().find(|c| c.id == cid).map(|c| c.name.clone()).unwrap_or_default();
                ui! {
                    view(style = StyleRules {
                        flex_direction: Some(FlexDirection::Row),
                        align_items: Some(AlignItems::Center),
                        gap: Some(px(8.0)),
                        height: Some(px(48.0)),
                        padding_left: Some(px(16.0)),
                        flex_shrink: Some(crate::avatar_chip::grow(0.0)),
                        ..Default::default()
                    }, test_id = "stage-header") {
                        icon(VOLUME_2).color(|| theme::live(theme::TEXT_MUTED)).size(18.0)
                        text(style = StyleRules {
                            font_size: Some(px(15.0)),
                            font_weight: Some(FontWeight::SemiBold),
                            color: Some(col(theme::TEXT_STRONG)),
                            ..Default::default()
                        }) { chan_name }
                    }
                }
            },
        )
    };

    // --- tiles: one per person ------------------------------------------------------------------------------------------
    let grid = ui! {
        switch(
            move || (open_channel(stage.get(), joined.get()), rev.get()),
            move |state: &(Option<i64>, u32)| {
                let Some(cid) = state.0 else { return nothing() };
                let people: Vec<discord_server::voice::VoiceUser> = roster.borrow().get(&cid).cloned().unwrap_or_default();
                let n = people.len();
                let cols = crate::share_watch::stage_columns(n);
                let rows = crate::share_watch::rows_for(n, cols);
                let mut tiles: Vec<Element> = Vec::new();
                for u in people.iter() {
                    let uid = u.user_id;
                    let has_share = u.screen_share;
                    let video = if has_share || u.camera { crate::backend::video_feed(cid, uid) } else { None };
                    let talking = crate::backend::is_speaking(uid);
                    let ring = ring_role(talking, u.muted, crate::backend::get_user_muted(cid, uid));
                    let face: Element = match video {
                        Some(stream) => video_sdk::Video(video_sdk::VideoProps {
                            source: video_sdk::stream(stream),
                            autoplay: true,
                            muted: true,
                            object_fit: if has_share { video_sdk::ObjectFit::Contain } else { video_sdk::ObjectFit::Cover },
                            ..Default::default()
                        })
                        .with_style(StyleRules { width: Some(pct(100.0)), height: Some(pct(100.0)), ..Default::default() })
                        .into(),
                        None => match u.avatar_url.as_deref() {
                            Some(url) if !url.is_empty() => crate::avatar_chip::avatar_chip_url(&u.username, url, 84.0),
                            _ => crate::avatar_chip::avatar_chip(&u.username, theme::ACCENT, 84.0),
                        },
                    };
                    let name = u.username.clone();
                    let label = ui! {
                        view(style = StyleRules {
                            position: Some(Position::Absolute),
                            left: Some(px(10.0)),
                            bottom: Some(px(10.0)),
                            padding_left: Some(px(8.0)),
                            padding_right: Some(px(8.0)),
                            padding_top: Some(px(3.0)),
                            padding_bottom: Some(px(3.0)),
                            flex_direction: Some(FlexDirection::Row),
                            align_items: Some(AlignItems::Center),
                            gap: Some(px(4.0)),
                            background: Some(col(theme::OVERLAY)),
                            ..rounded(5.0)
                        }, test_id = "stage-name") {
                            if u.muted {
                                icon(MIC_OFF).color(|| theme::live(theme::DANGER)).size(12.0)
                            }
                            text(style = StyleRules {
                                font_size: Some(px(13.0)),
                                color: Some(col(theme::TEXT_STRONG)),
                                max_lines: Some(1u32),
                                ..Default::default()
                            }) { name }
                        }
                    };
                    // A share can be watched large: this opens the viewer on it.
                    let watch_btn: Element = if has_share {
                        ui! {
                            view(style = StyleRules {
                                position: Some(Position::Absolute),
                                right: Some(px(10.0)),
                                top: Some(px(10.0)),
                                padding_left: Some(px(8.0)),
                                padding_right: Some(px(8.0)),
                                padding_top: Some(px(3.0)),
                                padding_bottom: Some(px(3.0)),
                                background: Some(col(theme::OVERLAY)),
                                ..rounded(5.0)
                            }, test_id = "stage-watch") {
                                text(style = StyleRules { font_size: Some(px(12.0)), color: Some(col(theme::TEXT_STRONG)), ..Default::default() }) {
                                    "Watch".to_string()
                                }
                            }
                            .on_touch(move |ev| {
                                if ev.phase == TouchPhase::Ended {
                                    watch.set(vec![uid]);
                                    viewer_open.set(true);
                                    }
                                    TouchResponse::CONSUMED
                            })
                        }
                    } else {
                        nothing()
                    };
                    let popout_btn: Element = if has_share {
                        ui! {
                            view(style = StyleRules {
                                position: Some(Position::Absolute),
                                right: Some(px(10.0)),
                                top: Some(px(40.0)),
                                padding_left: Some(px(8.0)),
                                padding_right: Some(px(8.0)),
                                padding_top: Some(px(3.0)),
                                padding_bottom: Some(px(3.0)),
                                background: Some(col(theme::OVERLAY)),
                                ..rounded(5.0)
                            }, test_id = "stage-popout") {
                                text(style = StyleRules { font_size: Some(px(12.0)), color: Some(col(theme::TEXT_STRONG)), ..Default::default() }) {
                                    "Pop out".to_string()
                                }
                            }
                            .on_touch(move |ev| {
                                if ev.phase == TouchPhase::Began {
                                    crate::share_viewer::pop_out(cid, uid);
                                }
                                TouchResponse::CONSUMED
                            })
                        }
                    } else {
                        nothing()
                    };
                    let ring_col = ring.unwrap_or(theme::DIVIDER);
                    let ring_w = if ring.is_some() { 3.0 } else { 0.0 };
                    tiles.push(ui! {
                        view(style = StyleRules {
                            width: Some(pct(100.0 / cols as f32)),
                            height: Some(pct(100.0 / rows as f32)),
                            padding_left: Some(px(4.0)),
                            padding_right: Some(px(4.0)),
                            padding_top: Some(px(4.0)),
                            padding_bottom: Some(px(4.0)),
                            ..Default::default()
                        }) {
                            view(style = StyleRules {
                                width: Some(pct(100.0)),
                                height: Some(pct(100.0)),
                                background: Some(tile_background(&u.username)),
                                position: Some(Position::Relative),
                                align_items: Some(AlignItems::Center),
                                justify_content: Some(JustifyContent::Center),
                                overflow: Some(Overflow::Hidden),
                                border_top_width: Some(Tokenized::Literal(ring_w)),
                                border_right_width: Some(Tokenized::Literal(ring_w)),
                                border_bottom_width: Some(Tokenized::Literal(ring_w)),
                                border_left_width: Some(Tokenized::Literal(ring_w)),
                                border_top_color: Some(col(ring_col)),
                                border_right_color: Some(col(ring_col)),
                                border_bottom_color: Some(col(ring_col)),
                                border_left_color: Some(col(ring_col)),
                                ..rounded(10.0)
                            }, test_id = if talking { "stage-tile-speaking" } else { "stage-tile" }) {
                                { face }
                                { label }
                                { watch_btn }
                                { popout_btn }
                            }
                        }
                    });
                }
                ui! {
                    view(style = StyleRules {
                        flex_direction: Some(FlexDirection::Row),
                        flex_wrap: Some(FlexWrap::Wrap),
                        flex_grow: Some(crate::avatar_chip::grow(1.0)),
                        width: Some(pct(100.0)),
                        padding_left: Some(px(12.0)),
                        padding_right: Some(px(12.0)),
                        ..Default::default()
                    }, test_id = "stage-grid") {
                        for t in tiles.into_iter() { { t } }
                    }
                }
            },
        )
    };

    // --- control bar: mic, camera, share, leave -------------------------------------------------------------------------
    let bar = ui! {
        switch(
            move || (open_channel(stage.get(), joined.get()), muted.get(), camera.get(), screen_share.get()),
            move |state: &(Option<i64>, bool, bool, bool)| {
                let Some(cid) = state.0 else { return nothing() };
                let (is_muted, cam_on, share_on) = (state.1, state.2, state.3);
                // Flag changes go through the same call the user panel's buttons make: post all four flags, then follow the answer.
                let flip = move |which: u8| {
                    // Starting a share asks first: what resolution and frame rate.
                    if which == 2 && !screen_share.get() {
                        share_dialog.set(true);
                        return;
                    }
                    let (m, c, s) = (muted.get(), camera.get(), screen_share.get());
                    let (m2, c2, s2) = match which { 0 => (!m, c, s), 1 => (m, !c, s), _ => (m, c, !s) };
                    runtime_core::spawn_then_in(
                        &crate::app::shell_alive(),
                        crate::backend::set_voice_flags(cid, m2, deafened.get(), c2, s2),
                        move |result| match result {
                            Ok(_) => {
                                muted.set(m2);
                                camera.set(c2);
                                screen_share.set(s2);
                                err.set(None);
                            }
                            Err(msg) => err.set(Some((cid, msg))),
                        },
                    );
                };
                let btn = |on: bool, id: &'static str, glyph: Element, which: u8| {
                    ui! {
                        view(style = round_btn(on, false), test_id = id) { { glyph } }
                            .on_touch(move |ev| {
                                if ev.phase == TouchPhase::Ended {
                                    flip(which);
                                    }
                                    TouchResponse::CONSUMED
                            })
                    }
                };
                let mic_glyph: Element = if is_muted {
                    ui! { icon(MIC_OFF).color(|| theme::live(theme::DANGER)).size(22.0) }
                } else {
                    ui! { icon(MIC).color(|| theme::live(theme::TEXT_STRONG)).size(22.0) }
                };
                let cam_glyph: Element = if cam_on {
                    ui! { icon(VIDEO).color(|| theme::live(theme::BG_FLOATING)).size(22.0) }
                } else {
                    ui! { icon(VIDEO_OFF).color(|| theme::live(theme::TEXT_STRONG)).size(22.0) }
                };
                let share_glyph: Element = if share_on {
                    ui! { icon(SCREEN_SHARE).color(|| theme::live(theme::BG_FLOATING)).size(22.0) }
                } else {
                    ui! { icon(SCREEN_SHARE).color(|| theme::live(theme::TEXT_STRONG)).size(22.0) }
                };
                let mic_btn = btn(false, "stage-mic", mic_glyph, 0);
                let cam_btn = btn(cam_on, "stage-camera", cam_glyph, 1);
                let share_btn = btn(share_on, "stage-share", share_glyph, 2);
                let leave_btn = ui! {
                    view(style = StyleRules { width: Some(px(72.0)), ..round_btn(false, true) }, test_id = "stage-leave") {
                        icon(PHONE_OFF).color(|| theme::live(theme::TEXT_ON_ACCENT)).size(22.0)
                    }
                    .on_touch(move |ev| {
                        if ev.phase == TouchPhase::Ended {
                            runtime_core::spawn_then_in(
                                &crate::app::shell_alive(),
                                crate::backend::leave_voice(cid),
                                move |result| {
                                    if let Err(msg) = result {
                                        err.set(Some((cid, msg)));
                                    }
                                    if matches!(joined.get(), Some((_, ch)) if ch as i64 == cid) {
                                        joined.set(None);
                                    }
                                    stage.set(None);
                                },
                            );
                            }
                            TouchResponse::CONSUMED
                    })
                };
                ui! {
                    view(style = StyleRules {
                        flex_direction: Some(FlexDirection::Row),
                        justify_content: Some(JustifyContent::Center),
                        align_items: Some(AlignItems::Center),
                        gap: Some(px(10.0)),
                        height: Some(px(76.0)),
                        flex_shrink: Some(crate::avatar_chip::grow(0.0)),
                        ..Default::default()
                    }, test_id = "stage-controls") {
                        { mic_btn }
                        { cam_btn }
                        { share_btn }
                        { leave_btn }
                    }
                }
            },
        )
    };

    ui! {
        view(style = wrap_style, test_id = "voice-stage") {
            { header }
            { grid }
            { bar }
        }
    }
}
