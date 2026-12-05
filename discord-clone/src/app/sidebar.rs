//! `app_shell` section, split out of `app.rs`. Reads the shared state
//! through `ShellState`; returns the elements the final layout places.

use crate::theme;
use super::*;
use runtime_core::{component, ui};

/// The voice-list row's ring decision, kept pure so it is testable:
/// a speaking person who is not muted — neither server-side nor locally on
/// this tab — wears the speaking-tone ring; everyone else wears none.
pub fn voice_ring_role(speaking: bool, muted: bool, local_muted: bool) -> Option<&'static str> {
    if speaking && !muted && !local_muted {
        Some(theme::SUCCESS)
    } else {
        None
    }
}

/// The per-person volume menu for a row in the voice list (right-click a person): a slider (0-200%, 100% = as sent) and a
/// local mute. LOCAL ONLY, like the video tile's menu: both write into this device's own call and nothing is sent to the room.
/// Muting keeps the slider position, so unmuting restores it.
fn person_volume_menu(channel_id: i64, user_id: i64, open: Signal<Option<i64>>, anchor: Ref<ViewHandle>) -> Element {
    ui! {
        switch(
            move || open.get() == Some(user_id),
            move |on: &bool| {
                if !*on {
                    return ui! { view(style = StyleRules { width: Some(px(0.0)), height: Some(px(0.0)), ..Default::default() }) {} };
                }
                let vol = signal(crate::backend::get_user_volume(channel_id, user_id));
                let mute_local = signal(crate::backend::get_user_muted(channel_id, user_id));
                ui! {
                    anchored_overlay(
                        target = AnchorTarget::from(anchor),
                        side = ElementSide::Below,
                        align = ElementAlign::Start,
                        offset = 4.0,
                        backdrop = BackdropMode::None,
                    ) {
                        view(style = StyleRules {
                            flex_direction: Some(FlexDirection::Column),
                            gap: Some(px(6.0)),
                            padding_left: Some(px(8.0)),
                            padding_right: Some(px(8.0)),
                            ..crate::style_helpers::popover_panel()
                        }, test_id = "voice-user-menu") {
                            text(style = StyleRules { font_size: Some(px(11.0)), font_weight: Some(FontWeight::Bold), color: Some(col(TEXT_MUTED)), ..Default::default() }) {
                                "USER VOLUME".to_string()
                            }
                            slider(
                                value = vol,
                                min = 0.0,
                                max = 2.0,
                                step = 0.05,
                                on_change = move |v: f32| {
                                    vol.set(v);
                                    crate::backend::set_user_volume(channel_id, user_id, v).ok();
                                },
                                test_id = "voice-user-volume",
                            ) {}
                            view(style = StyleRules { flex_direction: Some(FlexDirection::Row), align_items: Some(AlignItems::Center), gap: Some(px(8.0)), ..Default::default() }) {
                                toggle(
                                    value = mute_local,
                                    on_change = move |on2: bool| {
                                        mute_local.set(on2);
                                        crate::backend::set_user_mute(channel_id, user_id, on2).ok();
                                    },
                                    test_id = "voice-user-mute",
                                ) {}
                                text(style = StyleRules { font_size: Some(px(11.0)), color: Some(col(TEXT_MUTED)), ..Default::default() }) {
                                    move || if mute_local.get() { "Muted for you".to_string() } else { format!("{:.0}%", vol.get() * 100.0) }
                                }
                            }
                        }
                    }
                }
            },
        )
    }
}

/// One video tile in a voice row's grid: Discord's camera/screen-share
/// panel — the person's live video (or their avatar chip until a frame
/// arrives) with their name, ringed in the speaking tone when their mic is
/// on and dim when they are muted (the ring follows the server's flags, so
/// every client draws the same one). Screen shares get the taller box and
/// are letterboxed; cameras fill theirs. `test_id = "voice-tile"` lets the
/// robot count the grid.
#[component]
pub(super) fn VoiceTile(
    #[prop(static)] name: String,
    #[prop(static)] muted: bool,
    #[prop(static)] screen_share: bool,
    #[prop(static)] channel_id: i64,
    #[prop(static)] user_id: i64,
    #[prop(static)] tile_menu: Signal<Option<i64>>,
    #[prop(static)] viewer_open: Signal<bool>,
    #[prop(static)] watch: Signal<Vec<i64>>,
) -> Element {
    // LOCAL ONLY: this tab's volume (slider position: 0 silent, 1 exactly as
    // sent, 2 double) and local mute for the person on this tile. Both start
    // from the seam's remembered table (which survives hangs-up), ride this
    // tab's own `Call` when set, and nothing here is sent to the room.
    let vol = signal(crate::backend::get_user_volume(channel_id, user_id));
    let mute_local = signal(crate::backend::get_user_muted(channel_id, user_id));
    let tile_ref: Ref<ViewHandle> = Ref::<ViewHandle>::new();
    let speaking = move || !muted && !mute_local.get();
    let ring = move || if speaking() {
        col(theme::SUCCESS)
    } else {
        col(theme::DIVIDER)
    };
    let size = if screen_share { 96.0 } else { 68.0 };
    let chip_size = if screen_share { 40.0 } else { 28.0 };
    // `avatar_chip` and the label are free helpers, not `ui!` tags: built as
    // locals and splat in as braced children.
    // The live video when this tab has one for the person, the avatar otherwise.
    let chip: Element = match crate::backend::video_feed(channel_id, user_id) {
        Some(stream) => video_sdk::Video(video_sdk::VideoProps {
            source: video_sdk::stream(stream),
            autoplay: true,
            // Sound comes through the call's audio elements, never the tile.
            muted: true,
            object_fit: if screen_share { video_sdk::ObjectFit::Contain } else { video_sdk::ObjectFit::Cover },
            ..Default::default()
        })
        .with_style(StyleRules {
            width: Some(px(100.0)),
            height: Some(px(size - 20.0)),
            ..Default::default()
        })
        .into(),
        None => crate::avatar_chip::avatar_chip(name.as_str(), theme::ACCENT, chip_size),
    };
    let label = ui! {
        text(style = move || StyleRules {
            font_size: Some(px(11.0)),
            // A locally muted remote reads dim on their name, as the room's
            // channel rows treat a muted channel.
            color: Some(col(if mute_local.get() { theme::TEXT_FAINT } else { TEXT_MUTED })),
            max_lines: Some(1u32),
            ..Default::default()
        }) { name }
    };
    // The tile's menu: a context tap opens a popover anchored below the tile
    // with a per-person volume slider (0-200%, 100% = as sent) and a local
    // mute. Both write through the seam into THIS tab's call session —
    // nothing is sent to the room and no other tab can see it. Muting keeps
    // the slider position, so unmuting restores it.
    let menu: Element = ui! {
        switch(
            move || tile_menu.get() == Some(user_id),
            move |on: &bool| {
                if !*on {
                    return ui! {
                        view(style = StyleRules {
                            width: Some(px(0.0)),
                            height: Some(px(0.0)),
                            ..Default::default()
                        }) {}
                    };
                }
                ui! {
                    anchored_overlay(
                        target = AnchorTarget::from(tile_ref),
                        side = ElementSide::Below,
                        align = ElementAlign::Center,
                        offset = 6.0,
                        backdrop = BackdropMode::None,
                    ) {
                        view(style = StyleRules {
                            flex_direction: Some(FlexDirection::Column),
                            gap: Some(px(6.0)),
                            padding_left: Some(px(8.0)),
                            padding_right: Some(px(8.0)),
                            ..crate::style_helpers::popover_panel()
                        }) {
                            // 0-200%: the slider's position is the seam's
                            // position (1.0 = exactly as sent), so the gain
                            // rides through `taper` in the seam.
                            slider(
                                value = vol,
                                min = 0.0,
                                max = 2.0,
                                step = 0.05,
                                on_change = move |v: f32| {
                                    vol.set(v);
                                    crate::backend::set_user_volume(channel_id, user_id, v).ok();
                                },
                                test_id = "voice-tile-volume",
                            ) {}
                            toggle(
                                value = mute_local,
                                on_change = move |on2: bool| {
                                    mute_local.set(on2);
                                    crate::backend::set_user_mute(channel_id, user_id, on2).ok();
                                },
                                test_id = "voice-tile-mute",
                            ) {}
                            text(style = StyleRules {
                                font_size: Some(px(11.0)),
                                color: Some(col(TEXT_MUTED)),
                                ..Default::default()
                            }) {
                                move || if mute_local.get() {
                                    "Muted".to_string()
                                } else {
                                    format!("{:.0}%", vol.get() * 100.0)
                                }
                            }
                        }
                    }
                }
            },
        )
    };
    // Screen shares are too small to watch in the sidebar: this button opens the
    // viewer on this person's share (the video itself swallows clicks, so the
    // button rides the name row like the tile menu does).
    let watch_btn: Element = if screen_share {
        ui! {
            view(style = StyleRules {
                padding_left: Some(px(4.0)),
                padding_right: Some(px(4.0)),
                ..rounded(4.0)
            }, test_id = "share-open-viewer") {
                text(style = StyleRules { font_size: Some(px(10.0)), color: Some(col(theme::ACCENT)), ..Default::default() }) { "Watch".to_string() }
            }
                .on_touch(move |ev| {
                    if ev.phase == TouchPhase::Began && !runtime_shared::touch::pointer_button().opens_context_menu() {
                        watch.set(vec![user_id]);
                        viewer_open.set(true);
                        TouchResponse::CONSUMED
                    } else {
                        TouchResponse::IGNORED
                    }
                })
        }
    } else {
        ui! { view(style = StyleRules { width: Some(px(0.0)), height: Some(px(0.0)), ..Default::default() }) {} }
    };
    ui! {
        view(style = move || StyleRules {
            width: Some(px(104.0)),
            height: Some(px(size)),
            background: Some(col(theme::BG_TERTIARY)),
            align_items: Some(AlignItems::Center),
            justify_content: Some(JustifyContent::Center),
            flex_direction: Some(FlexDirection::Column),
            border_top_width: Some(Tokenized::Literal(2.0)),
            border_right_width: Some(Tokenized::Literal(2.0)),
            border_bottom_width: Some(Tokenized::Literal(2.0)),
            border_left_width: Some(Tokenized::Literal(2.0)),
            border_top_color: Some(ring()),
            border_right_color: Some(ring()),
            border_bottom_color: Some(ring()),
            border_left_color: Some(ring()),
            ..rounded(6.0)
        }, test_id = "voice-tile") {
            { chip }
            view(style = StyleRules {
                flex_direction: Some(FlexDirection::Row),
                gap: Some(px(4.0)),
                flex_shrink: Some(grow(1.0)),
                ..Default::default()
            }, test_id = "voice-tile-label") {
                // The room's mute treatment: the dimmed name plus a small
                // speaker-off icon the robot can read. A `switch` keyed on
                // the local mute, so unmuting drops the icon without a
                // rebuild of the whole tile.
                switch(
                    move || mute_local.get(),
                    move |on: &bool| {
                        if !*on {
                            return ui! {
                                view(style = StyleRules {
                                    width: Some(px(0.0)),
                                    height: Some(px(0.0)),
                                    ..Default::default()
                                }) {}
                            };
                        }
                        ui! {
                            view(test_id = "voice-tile-muted-icon") {
                                icon(MIC_OFF).color(|| theme::live(theme::TEXT_FAINT)).size(12.0)
                            }
                        }
                    },
                )
                { label }
                { watch_btn }
            }
                .on_touch(move |ev| {
                    // A context tap (secondary press) on the name row opens
                    // this tile's menu; the tile body is a live video the
                    // browser hit-tests away from us, so the opener rides the
                    // plain label row. A plain tap bubbles to the voice row.
                    if ev.phase == TouchPhase::Began
                        && runtime_shared::touch::pointer_button().opens_context_menu()
                        && crate::backend::capabilities().voice
                            == crate::backend::VoiceProvider::IdeaChat
                    {
                        if tile_menu.get() == Some(user_id) {
                            tile_menu.set(None)
                        } else {
                            tile_menu.set(Some(user_id))
                        };
                        TouchResponse::CONSUMED
                    } else {
                        TouchResponse::IGNORED
                    }
                })
            { menu }
        }
        .bind(tile_ref)
    }
}

pub(super) struct SidebarParts {
    pub(super) sidebar: Element,
}

pub(super) fn build(s: &ShellState) -> SidebarParts {
    // The microphone and deafen buttons' state (a voice row's own `muted` below is the CHANNEL's notification mute).
    let (mic_muted, mic_deafened) = (s.muted, s.deafened);
    // Which voice-list row's volume menu is open (by user id): one at a time, kept outside the rows (they rebuild as people speak).
    let voice_row_menu: Signal<Option<i64>> = signal(None);
    let ShellState { active_live_channel, active_live_server, cc_busy, cc_err, cc_kind, cc_name, cc_open, collapsed, create_busy, create_error, create_name, create_open, dc_busy, dc_cid, dc_err, dc_is_category, dc_name, dc_open, deafened, gateway, invite_created, invite_err, invite_expiry, invite_mode, joined_voice, live_at_bottom, live_chan_menu, live_channels, live_collapsed, live_mentioned, live_mention_rev, live_scroll_handle, live_servers, live_unread, live_unread_rev, live_voice_roster, live_voice_rev, member_panel_width, muted, notif_level, notif_mode, profile_mode, camera, screen_share, rc_busy, rc_cid, rc_err, rc_is_category, rc_name, rc_open, server_menu_open, sidebar_width, ss_add_user_id, ss_busy, ss_err, ss_icon, ss_name, ss_open, ss_owner, status_menu, user_status, voice_error, voice_tile_menu, share_viewer_open, share_dialog_open, share_watch, voice_stage, ..} = s.clone();
    // --- channel sidebar -------------------------------------------------
    // Width is driven by the `sidebar_width` signal (a thin drag handle on the
    // sidebar's right edge resizes it). A rules *closure* so the width
    // re-resolves as the signal changes — the same reactive idiom the channel
    // rows use. Captures only a `Copy` `Signal`, so the closure itself is
    // `Clone`, which the `switch` render below relies on (`sidebar_style.clone()`).
    let sidebar_style = move || {
        let (s, _m) = effective_panel_widths(sidebar_width, member_panel_width);
        let phone = mobile::is_phone();
        StyleRules {
            width: (!phone).then(|| px(s)),
            flex_grow: phone.then(|| grow(1.0)),
            // flex_shrink:0 so the flex row never shrinks the sidebar below
            // the viewport-responsive width computed above — the main column
            // (flex_grow:1) absorbs any residual slack instead.
            flex_shrink: Some(grow(0.0)),
            background: Some(col(BG_SIDEBAR)),
            border_right_width: Some(border_width(1.0)),
            border_right_color: Some(col(BORDER)),
            flex_direction: Some(FlexDirection::Column),
            overflow: Some(Overflow::Hidden),
            ..Default::default()
        }
    };
    let sidebar_header_style = StyleRules {
        padding_top: Some(px(14.0)),
        padding_bottom: Some(px(14.0)),
        padding_left: Some(px(16.0)),
        padding_right: Some(px(16.0)),
        border_bottom_width: Some(border_width(1.0)),
        border_bottom_color: Some(col(BORDER)),
        flex_direction: Some(FlexDirection::Row),
        align_items: Some(AlignItems::Center),
        gap: Some(px(6.0)),
        ..Default::default()
    };
    // Category section header: the small uppercase "TEXT CHANNELS" label.
    let cat_style = StyleRules {
        padding_top: Some(px(14.0)),
        padding_bottom: Some(px(4.0)),
        padding_left: Some(px(16.0)),
        padding_right: Some(px(16.0)),
        ..section_label()
    };

    // Profile panel toggle, cloned so the `move` switch closure below can
    // own this copy while the overlay (built later) keeps the original.
    let user_profile_mode = profile_mode.clone();
    // Notification panel toggle, cloned the same way.
    let user_notif_mode = notif_mode.clone();
    // The `collapsed` map is `Rc<RefCell<..>>` (not `Copy`, since `RefCell`
    // isn't `Copy`). The key and render closures are both `move`, so each
    // captures its own clone; the shared `RefCell` inside keeps them in sync.
    let collapsed_key = collapsed.clone();
    let sidebar = switch(
        move || {
            // Fingerprint (id, name, kind) so the key is `PartialEq` even
            // though `ChannelSummary` itself isn't; it changes when a live
            // server's channels are fetched, forcing the live branch below to
            // rebuild and show them.
            let live_fp: Vec<(i64, String, String)> = live_channels
                .get()
                .iter()
                .map(|c| {
                    // A row is muted for the viewer by its own setting or by
                    // the server's: the bell and the dim name follow either,
                    // so the key must carry both.
                    let muted = crate::notif_prefs::muted(discord_server::notification_settings::Scope::Channel, c.id)
                        || crate::notif_prefs::muted(discord_server::notification_settings::Scope::Server, active_live_server.get().unwrap_or(0));
                    (c.id, c.name.clone(), format!("{}{}{}", c.kind, if c.private { " private" } else { "" }, if muted { " muted" } else { "" }))
                })
                .collect();
            // Collapse fingerprint: (category id, collapsed) pairs, ordered by
            // id so it's stable. Read from the shared `collapsed` map — when a
            // CategoryHeader flips its signal, this changes and the row loop
            // re-runs to re-gate each category's rows on the new flag.
            let cat_collapsed: Vec<(u32, bool)> = {
                let mut v: Vec<(u32, bool)> = collapsed_key
                    .borrow()
                    .iter()
                    .map(|(id, sig)| (*id, sig.get()))
                    .collect();
                v.sort_by_key(|(id, _)| *id);
                // Collapsed live categories ride the same key (high bit set so
                // they never collide with a mock category id).
                v.extend(live_collapsed.get().iter().map(|id| (0x8000_0000 | *id as u32, true)));
                v
            };
            (
                joined_voice.get(),
                active_live_server.get(),
                live_fp,
                live_mention_rev.get(),
                live_unread_rev.get(),
                // Per-category collapse flags, so the row loop re-runs (and
                // re-gates each category's rows) when a CategoryHeader toggles.
                cat_collapsed,
                // Which channel row's management popup is open — in the key so
                // a gear tap rebuilds the rows and mounts/unmounts the portal.
                live_chan_menu.get(),
                // The backend's last voice-join refusal (painted under the
                // row), so a refusal rebuilds the rows.
                voice_error.get(),
                // Bumped on every VoiceRoster frame, so the roster rows under
                // a voice channel rebuild when the connected list changes.
                live_voice_rev.get(),
                // The call provider, so the rows re-render when voice turns
                // on/off at the seam.
                crate::backend::capabilities().voice,
                // The notification settings, so picking a level redraws the
                // rows (each row's marks follow the level, not just the counts).
                crate::notif_prefs::revision(),
            )
        },
        move |(_voice, _live_server, _live_fp, _mention_rev, _unread_rev, _cat_collapsed, _chan_menu, _voice_status, _voice_rev, _voice_provider, _notif_rev): &(
            Option<(u32, u32)>,
            Option<i64>,
            Vec<(i64, String, String)>,
            u32,
            u32,
            Vec<(u32, bool)>,
            Option<i64>,
            Option<(i64, String)>,
            u32,
            crate::backend::VoiceProvider,
            u32,
        )| {
            // `switch`'s render is `Fn` — clone the captured styles so the
            // closure borrows them rather than moving them out (whiteboard idiom).
            let sidebar_style = sidebar_style.clone();
            // [Feature 16] A signed-in account with no live channel selected
            // renders the onboarding hint (below) instead of any mock render.
            if _live_server.is_none() {
                // The profile bar still shows here — a real (authed) user's
                // bottom-left sidebar bar is present for the login -> fetch
                // race and the zero-server state, not just once a live server
                // is entered. Without it this onboarding hint is the only thing
                // in the sidebar, leaving it without a profile bar. `user_panel` renders the presence
                // status dot ON the avatar, coexisting with the gateway badge.
                let user = user_panel(
                    user_status,
                    joined_voice,
                    user_profile_mode,
                    user_notif_mode,
                    muted,
                    deafened,
                    camera,
                    screen_share,
                    voice_error,
                    status_menu,
                    share_dialog_open,
                    live_channels,
                    live_servers,
                    gateway.clone(),
                );
                return ui! {
                    view(style = sidebar_style.clone()) {
                        // "No servers yet" is a call to action: the same
                        // green add-server affordance the rail shows, wired
                        // to the create-server modal it opens.
                        view(style = StyleRules {
                            flex_grow: Some(grow(1.0)),
                            align_items: Some(AlignItems::Center),
                            justify_content: Some(JustifyContent::Center),
                            padding_top: Some(px(16.0)),
                            ..Default::default()
                        }, test_id = "sidebar-no-servers") {
                            view(style = StyleRules {
                                width: Some(px(48.0)),
                                height: Some(px(48.0)),
                                align_items: Some(AlignItems::Center),
                                justify_content: Some(JustifyContent::Center),
                                background: Some(col(BG_SIDEBAR)),
                                ..rounded(24.0)
                            }) {
                                icon(PLUS).color(|| theme::live(theme::SUCCESS)).size(20.0)
                            }
                            text(style = cat_style.clone()) {
                                "No server selected — create or join one to get started.".to_string()
                            }
                        }
                        .on_touch(move |ev| {
                            if ev.phase == TouchPhase::Ended {
                                create_name.set(String::new());
                                create_error.set(String::new());
                                create_busy.set(false);
                                create_open.set(true);
                            }
                            TouchResponse::CONSUMED
                        })
                        // Keeps the user panel at the bottom, as with a server.
                        view(style = StyleRules {
                            flex_grow: Some(grow(1.0)),
                            ..Default::default()
                        }) {}
                        user
                    }
                };
            }
            let sidebar_style = sidebar_style.clone();
            let sidebar_header_style = sidebar_header_style.clone();
            let cat_style = cat_style.clone();

            // Live (backend) mode: build the live channel rows up front
            // (harmless when not in live mode — `live_channels` is empty).
            let live = live_channels.get();
                // Static row style mirroring the mock channel rows' geometry
                // (34px pill, inset 8px) so live rows line up with the mock
                // ones. `row_style` is a `Fn` closure, so it can be captured
                // by the per-row `ui!` below without being moved.
                let live_row_style = move || StyleRules {
                    height: Some(px(super::mobile::row_height())),
                    margin_left: Some(px(8.0)),
                    margin_right: Some(px(8.0)),
                    padding_left: Some(px(12.0)),
                    // Gap between the channel-type icon and the name.
                    gap: Some(px(6.0)),
                    padding_right: Some(px(8.0)),
                    background: Some(col("transparent")),
                    // Positioning ancestor for the absolutely-positioned mention
                    // badge on the row's right edge (the mock rows do the same).
                    position: Some(Position::Relative),
                    flex_direction: Some(FlexDirection::Row),
                    align_items: Some(AlignItems::Center),
                    ..rounded(8.0)
                };
                let live_glyph_style = move || StyleRules {
                    width: Some(px(20.0)),
                    align_items: Some(AlignItems::Center),
                    justify_content: Some(JustifyContent::Center),
                    flex_shrink: Some(grow(0.0)),
                    font_size: Some(px(15.0)),
                    color: Some(col(TEXT_MUTED)),
                    ..Default::default()
                };
                let live_label_style = move || StyleRules {
                    flex_grow: Some(grow(1.0)),
                    flex_shrink: Some(grow(0.0)),
                    font_size: Some(px(15.0)),
                    color: Some(col(TEXT_CHANNEL)),
                    ..Default::default()
                };
                    // Build the live channel rows here, inside the live arm, so
                    // they're a local of this block. Splatting a captured outer
                    // `Vec<Element>` out of the inner `ui!` closure would be a
                    // move out of an `Fn` closure (`Element` is not `Clone`).
                    let live_sel = active_live_channel.clone();
                    // The live server id — read by the channel-row select
                    // handler to key the persisted last view (server+channel).
                    let live_sid = active_live_server.clone();
                    let gw = gateway.clone();
                    let live_unread_map = live_unread.clone();
                    // Scroll-back state for the live list, captured for the
                    // channel-select handler: selecting a channel re-arms the
                    // "follow the live tail" mode (the list starts at the
                    // bottom) and clears the scroll handle the old pane had
                    // captured, so the fresh pane's `on_handle` callback can
                    // store its own.
                    let live_at_bottom_row = live_at_bottom.clone();
                    let live_scroll_handle_row = live_scroll_handle.clone();
                    // The channel-row management-menu state (which hovered row's
                    // Rename/Delete popup is open), captured for `chan_actions`
                    // and the per-row hover handlers.
                    let chan_menu = live_chan_menu.clone();
                    // Shared style for the live channel row action icon buttons
                    // (hover gear) and the new-channel "+" header action. A
                    // rules *closure* (like `live_row_style` below) so the
                    // gear's nested `move` render closures can capture it and
                    // re-build it on every re-render (StyleRules is not `Copy`)
                    // without the E0507 "move out of Fn" the per-use `.clone()`
                    // hits when the style itself is a plain local.
                    let chan_btn_style = move || StyleRules {
                        width: Some(px(22.0)),
                        height: Some(px(22.0)),
                        align_items: Some(AlignItems::Center),
                        justify_content: Some(JustifyContent::Center),
                        flex_shrink: Some(runtime_core::Tokenized::Literal(0.0)),
                        ..rounded(6.0)
                    };
                    // The per-row name is shared into both `move` tap handlers via
                    // an `Rc<String>` (`Clone`), so neither handler moves a `String`
                    // out of this `Fn` closure (E0507) — the established idiom for
                    // non-`Copy` data in `'static` handlers here.
                    let chan_actions = |cid: i64, nm: Rc<String>, u_mentions: i64, badge_on: bool, hovered: Signal<bool>, row_ref: Ref<ViewHandle>| -> Element {
                        // `nm` is an `Rc` (`Clone`, not `Copy`): each `move` tap
                        // handler captures its own clone, and reads the name via
                        // `(*nm)` without ever moving the `String` out of this
                        // `Fn` render closure (E0507).
                        let nm_rename = nm.clone();
                        let nm_delete = nm.clone();
                        // The unread badge, fed by the REAL per-channel
                        // `unread_counts` data: a red count pill showing the
                        // mention count only when the channel has an unread
                        // @mention (a plain unread has no pill here — its
                        // unread pill sits at the row's left edge instead).
                        // `badge_on` is the notification rule's half: a `Nothing`
                        // level hides the count even when mentions are stored.
                        let badge = if u_mentions > 0 && badge_on {
                            Some(ui! {
                                view(style = StyleRules {
                                    min_width: Some(px(16.0)),
                                    height: Some(px(16.0)),
                                    background: Some(col(BADGE)),
                                    align_items: Some(AlignItems::Center),
                                    justify_content: Some(JustifyContent::Center),
                                    padding_left: Some(px(4.0)),
                                    padding_right: Some(px(4.0)),
                                    flex_shrink: Some(runtime_core::Tokenized::Literal(0.0)),
                                    ..rounded(8.0)
                                }, test_id = "unread-count-badge") {
                                    text(style = StyleRules {
                                        font_size: Some(px(11.0)),
                                        font_weight: Some(FontWeight::Bold),
                                        color: Some(col(TEXT)),
                                        ..Default::default()
                                    }) { u_mentions.to_string() }
                                }
                            })
                        } else {
                            None
                        };
                        // The ALWAYS-VISIBLE pencil + trash icons are gone: a
                        // single settings GEAR renders only while the row is
                        // hovered (per-row `hovered`, the `message_action_bar`
                        // idiom), and only for users whose own roster role
                        // may manage the channel — the menu below still arms
                        // the existing rename/delete modals (permission checks
                        // and their confirm/commit steps stay the backend's).
                        let manage = crate::mentions::can_in(cid, discord_server::permissions::Permissions::MANAGE_CHANNELS);
                        let menu_items: Vec<(String, bool, Rc<dyn Fn()>)> = {
                            let mut items: Vec<(String, bool, Rc<dyn Fn()>)> =
                                Vec::<(String, bool, Rc<dyn Fn()>)>::new();
                            // Everyone: show "Mark As Read" only for a channel
                            // that actually carries unread state, and clear it
                            // through the shared helper — zeroes the unread-map
                            // entry and the mention-buffer count (the row's red
                            // pill reads the mention half of `live_unread`, not
                            // that buffer), bumps each revision signal once for
                            // the map it changed, and fire-and-forgets the
                            // backend mark (message id 0 means "up to the
                            // newest message", so it works for a channel whose
                            // messages were never loaded). A channel with no
                            // unread state is left alone entirely. The sidebar
                            // switch keys on both revisions, so the row
                            // rebuilds when the badge state changes.
                            let unread = live_unread_map.clone();
                            let mentioned = live_mentioned.clone();
                            let has_unread =
                                !super::unread::channels_to_mark(&unread.borrow(), &[cid]).is_empty();
                            if has_unread {
                                items.push((
                                    "Mark As Read".to_string(),
                                    false,
                                    Rc::new(move || {
                                        super::unread::mark_channel_read(
                                            &unread,
                                            live_unread_rev,
                                            &mentioned,
                                            live_mention_rev,
                                            cid,
                                        );
                                    }),
                                ));
                            }
                            items.push((
                                "Copy Channel ID".to_string(),
                                false,
                                Rc::new(move || {
                                    // Detached: the clipboard write's result is not
                                    // read by the screen, and the menu closes at once.
                                    runtime_core::driver::spawn_detached(async move {
                                        let _ = clipboard::set_text(&cid.to_string()).await;
                                    });
                                }),
                            ));
                            {
                                use discord_server::notification_settings::{NotificationSetting, Scope};
                                if crate::notif_prefs::muted(Scope::Channel, cid) {
                                    items.push((
                                        "Unmute Channel".to_string(),
                                        false,
                                        Rc::new(move || {
                                            let s = crate::notif_prefs::get(Scope::Channel, cid);
                                            crate::notif_prefs::set(NotificationSetting { muted_until: None, ..s });
                                        }),
                                    ));
                                } else {
                                    let nm_mute = nm.clone();
                                    items.push((
                                        "Mute Channel".to_string(),
                                        false,
                                        Rc::new(move || crate::notif_menu::open_for(Scope::Channel, cid, (*nm_mute).clone())),
                                    ));
                                }
                                let nm_notif = nm.clone();
                                items.push((
                                    "Notification Settings".to_string(),
                                    false,
                                    Rc::new(move || crate::notif_menu::open_for(Scope::Channel, cid, (*nm_notif).clone())),
                                ));
                            }
                            if manage {
                                let nm_perms = nm.clone();
                                items.push((
                                    "Permissions".to_string(),
                                    false,
                                    Rc::new(move || crate::channel_permissions::open_for(cid, (*nm_perms).clone())),
                                ));
                                items.push((
                                    "Rename".to_string(),
                                    false,
                                    Rc::new(move || {
                                        rc_cid.set(Some(cid));
                                        // This row is a channel, not a category:
                                        // capture the kind now, so the dialog's
                                        // submit cannot pick the category verb
                                        // after a refetch drops the row.
                                        rc_is_category.set(false);
                                        rc_name.set((*nm_rename).clone());
                                        rc_busy.set(false);
                                        rc_err.set(String::new());
                                        rc_open.set(true);
                                    }),
                                ));
                            }
                            if manage {
                                items.push((
                                    "Delete".to_string(),
                                    true,
                                    Rc::new(move || {
                                        dc_cid.set(Some(cid));
                                        dc_is_category.set(false);
                                        dc_name.set((*nm_delete).clone());
                                        dc_busy.set(false);
                                        dc_err.set(String::new());
                                        dc_open.set(true);
                                    }),
                                ));
                            }
                            items
                        };
                        let has_menu = !menu_items.is_empty();
                        let menu = action_menu(chan_menu, cid, row_ref, menu_items);
                        // The gear: mounted only while hovered (and only when
                        // this row has any menu entry at all — `has_menu` is
                        // the Copy snapshot computed BEFORE `menu_items` is
                        // moved into `action_menu` above, so the gear's `Fn`
                        // render closure borrows a bool, never the Vec), and a
                        // tap opens this row's Rename/Delete menu.
                        let gear = ui! {
                            switch(
                                move || hovered.get() && has_menu,
                                move |on: &bool| {
                                    if !*on {
                                        ui! {
                                            view(style = StyleRules {
                                                width: Some(px(0.0)),
                                                height: Some(px(0.0)),
                                                ..Default::default()
                                            }) {}
                                        }
                                    } else {
                                        ui! {
                                            view(style = chan_btn_style(), test_id = "live-channel-gear") {
                                                icon(SETTINGS).color(|| theme::live(TEXT_MUTED)).size(14.0)
                                            }
                                            .on_touch(move |ev| {
                                                if ev.phase == TouchPhase::Ended {
                                                    chan_menu.set(Some(cid));
                                                }
                                                TouchResponse::CONSUMED
                                            })
                                        }
                                    }
                                },
                            )
                        };
                        ui! {
                            view(style = StyleRules {
                                position: Some(Position::Absolute),
                                top: Some(px(6.0)),
                                right: Some(px(8.0)),
                                flex_direction: Some(FlexDirection::Row),
                                align_items: Some(AlignItems::Center),
                                gap: Some(px(2.0)),
                                ..Default::default()
                            }) {
                                if let Some(b) = badge {
                                    { b }
                                }
                                { gear }
                                { menu }
                            }
                        }
                    };
                    // Discord's order: channels outside any category first,
                    // then each category's header followed by its own
                    // channels (left out while the category is collapsed).
                    let is_cat = |c: &&crate::servers::ChannelSummary| c.kind == "category";
                    let cat_ids: Vec<i64> = live.iter().filter(is_cat).map(|c| c.id).collect();
                    let collapsed_cats = live_collapsed.get();
                    let mut ordered: Vec<&crate::servers::ChannelSummary> = live
                        .iter()
                        .filter(|c| !is_cat(c) && !c.parent_channel_id.is_some_and(|p| cat_ids.contains(&p)))
                        .collect();
                    for cat in live.iter().filter(is_cat) {
                        ordered.push(cat);
                        if !collapsed_cats.contains(&cat.id) {
                            ordered.extend(live.iter().filter(|c| !is_cat(c) && c.parent_channel_id == Some(cat.id)));
                        }
                    }
                    let live_rows: Vec<Element> = ordered
                        .into_iter()
                        .map(|c| {
                            if c.kind == "category" {
                                return live_category_header(
                                    c.id,
                                    c.name.clone(),
                                    live_collapsed,
                                    chan_menu,
                                    rc_cid,
                                    rc_is_category,
                                    rc_name,
                                    rc_busy,
                                    rc_err,
                                    rc_open,
                                    dc_cid,
                                    dc_is_category,
                                    dc_name,
                                    dc_busy,
                                    dc_err,
                                    dc_open,
                                );
                            }
                            // '#' for text channels, a speaker icon for voice —
                            // the same icons the mock rows use below.
                            let name = c.name.clone();
                            let is_text = c.kind == "text";
                            let cid = c.id;
                            let private = c.private;
                            let muted = crate::notif_prefs::muted(discord_server::notification_settings::Scope::Channel, cid)
                                || crate::notif_prefs::muted(discord_server::notification_settings::Scope::Server, live_sid.get().unwrap_or(0));
                            // Which marks this row may show at the viewer's current
                            // settings (`(unread dot, mention badge)`), so a level
                            // change redraws the row.
                            let marks = crate::notif_prefs::shows(live_sid.get().unwrap_or(0), cid, notif_level.get());
                            // `live_scroll_handle_row` is an `Rc` (not `Copy`); the
                            // row's `on_touch(move …)` closure moves it, so each
                            // row needs its own clone (the `nm: Rc<String>` idiom
                            // a few lines up) — the first row would otherwise
                            // move the single shared binding out of this `FnMut`
                            // and the second row hits E0507.
                            let live_scroll_handle_row = live_scroll_handle_row.clone();
                            // The REAL per-channel unread state from the backend
                            // `unread_counts` fetch (fetched when the live server
                            // was selected, bumped per new inbound frame, zeroed
                            // when the channel is opened). Drives the row's
                            // badge: red count pill when `count > 0` with an
                            // unread @mention, a plain dot when `count > 0`
                            // without one, nothing when fully read — the exact
                            // visual contract the mock rows use for
                            // `c.mentions` / `c.unread`.
                            let (u_count, u_mentions) = *live_unread_map
                                .borrow()
                                .get(&cid)
                                .unwrap_or(&(0, 0));
                            // Reactive, per-row — the mock path's rows work the
                            // same way: background fills with the active colour
                            // when selected, and the glyph/label go semi-bold
                            // (label also brightens) — nothing changes when no
                            // live channel is active, so the unselected rows
                            // render exactly as before.
                            // Reactive, per-row — the mock path's rows work the
                            // same way: background fills with the active colour
                            // when selected, and the glyph/label go semi-bold
                            // (label also brightens) — nothing changes when no
                            // live channel is active, so the unselected rows
                            // render exactly as before.
                            // Hover + selection state minted here (before the
                            // style closures below) so every closure reads the
                            // same signals the row's handlers set.
                            let hovered = signal(false);
                            let row_ref: Ref<ViewHandle> = Ref::<ViewHandle>::new();
                            // Unread with no mention shows Discord's unread
                            // pill: a small white sliver at the very left edge
                            // of the row (a mention keeps the red count pill on
                            // the right instead, inside `chan_actions`).
                            let unread_pill = ui! {
                                switch(
                                    move || marks.0 && u_count > 0 && u_mentions == 0 && !muted,
                                    move |on: &bool| {
                                        if !*on {
                                            ui! {
                                                view(style = StyleRules {
                                                    width: Some(px(0.0)),
                                                    height: Some(px(0.0)),
                                                    ..Default::default()
                                                }) {}
                                            }
                                        } else {
                                            ui! {
                                                view(style = StyleRules {
                                                    position: Some(Position::Absolute),
                                                    // Row starts 8px inside the
                                                    // sidebar — pull the pill to
                                                    // the sidebar's left edge.
                                                    left: Some(px(-8.0)),
                                                    top: Some(px(13.0)),
                                                    width: Some(px(4.0)),
                                                    height: Some(px(8.0)),
                                                    background: Some(col(PILL)),
                                                    ..rounded(2.0)
                                                }, test_id = "unread-side-pill") {}
                                            }
                                        }
                                    },
                                )
                            };
                            let row_style = move || StyleRules {
                                background: Some(crate::style_helpers::selected_fill(live_sel.get() == Some(cid), hovered.get())),
                                ..live_row_style()
                            };
                            let _glyph_style = move || StyleRules {
                                font_weight: Some(if live_sel.get() == Some(cid) {
                                    FontWeight::SemiBold
                                } else {
                                    FontWeight::Normal
                                }),
                                ..live_glyph_style()
                            };
                            let label_style = move || StyleRules {
                                font_weight: Some(if live_sel.get() == Some(cid) || (u_count > 0 && !muted) {
                                    FontWeight::SemiBold
                                } else {
                                    FontWeight::Normal
                                }),
                                // Inactive names sit in muted grey; a hovered
                                // row brightens them, the open channel and any
                                // channel with real unread messages go white.
                                // A muted channel stays dim even with unread.
                                color: Some(col(if muted && live_sel.get() != Some(cid) {
                                    theme::TEXT_FAINT
                                } else if live_sel.get() == Some(cid) || u_count > 0 {
                                    TEXT
                                } else if hovered.get() {
                                    TEXT_CHANNEL
                                } else {
                                    TEXT_MUTED
                                })),
                                // Names clamp to one line so long ones end
                                // "…" instead of pushing the action cluster.
                                flex_shrink: Some(grow(1.0)),
                                max_lines: Some(1u32),
                                ..live_label_style()
                            };
                            // The right-side action cluster for this row (mention
                            // pill + hover-gated gear + the gear's Rename/Delete
                            // menu), built once per row. `chan_actions` is
                            // `Copy` (all `Copy` captures), so calling it here
                            // does not move it out of the `switch` render
                            // closure.
                            let actions =
                                chan_actions(cid, Rc::new(name.clone()), u_mentions, marks.1, hovered, row_ref);
                            let row = if is_text {
                                // Voice rows stay non-clickable for now — a later
                                // task handles voice selection. Text rows select
                                // the channel and request its history over the
                                // gateway (the echo/History frames land in
                                // `gateway.incoming()`). The right-side action
                                // cluster (mention pill + rename/delete buttons)
                                // is `chan_actions`, built per row above.
                                ui! {
                                    view(style = row_style, test_id = "live-channel-row") {
                                        icon(if private { LOCK } else { HASH })
                                            .color(|| theme::live(TEXT_MUTED))
                                            .size(18.0)
                                        text(style = label_style) { name }
                                        if muted {
                                            // The robot reads a channel's live
                                            // mute through this bell: the dim
                                            // label colour it pairs with is
                                            // not a value the bridge can see.
                                            view(test_id = "muted-bell-icon") {
                                                icon(BELL_OFF).color(|| theme::live(theme::TEXT_FAINT)).size(14.0)
                                            }
                                        }
                                        { actions }
                                        { unread_pill }
                                    }
                                    .on_touch(move |ev| {
                                        // Right-click: the channel menu (a
                                        // secondary press only ever delivers
                                        // `Began`).
                                        if ev.phase == TouchPhase::Began
                                            && runtime_shared::touch::pointer_button().opens_context_menu()
                                        {
                                            chan_menu.set(Some(cid));
                                            return TouchResponse::CONSUMED;
                                        }
                                        if ev.phase == TouchPhase::Ended {
                                            live_sel.set(Some(cid));
                                            voice_stage.set(None);
                                            mobile::show(mobile::Pane::Chat);
                                            // Persist THIS channel (and its
                                            // server) as the account's last
                                            // view: the tap path is the
                                            // canonical "selection", so the
                                            // saved value always tracks where
                                            // the user last clicked — a
                                            // non-first server AND a non-first
                                            // channel.
                                            if let Some(sid) = live_sid.get() {
                                                crate::auth::save_last_view_channel(sid, cid);
                                            }
                                            // Re-arm the live list's scroll state for the
                                            // freshly opened channel: start "following the
                                            // live tail" (at the bottom) and drop the old
                                            // pane's scroll handle so the new pane's
                                            // `on_handle` callback can capture its own.
                                            live_at_bottom_row.set(true);
                                            *live_scroll_handle_row.borrow_mut() = None;
                                            gw.request_history(cid, None);
                                        }
                                        TouchResponse::CONSUMED
                                    })
                                    .bind(row_ref)
                                    .on_hover(move |on| hovered.set(on))
                                }
                            } else {
// Voice rows join/leave their channel: tapping joins (the backend
                                // issues a call ticket the client treats as opaque) and tapping a
                                // joined channel again leaves it. The backend refuses while no
                                // provider is enabled, with its own user-facing sentence,
                                // painted under the row in red.
                                let joined_row = joined_voice.clone();
                                let err_row = voice_error.clone();
                                let roster_row = live_voice_roster.clone();
                                let roster: Vec<discord_server::voice::VoiceUser> =
                                    match roster_row.borrow().get(&cid) {
                                        Some(v) => v.clone(),
                                        None => Vec::new(),
                                    };
                                let hover_uid: Signal<Option<i64>> = signal(None);
                                let roster_view: Element = if roster.is_empty() {
                                    ui! {
                                        view(style = StyleRules { height: Some(px(0.0)), ..Default::default() }) {}
                                    }
                                } else {
                                    ui! {
                                        view(style = StyleRules {
                                            padding_left: Some(px(8.0)),
                                            gap: Some(px(4.0)),
                                            ..Default::default()
                                        }) {
                                            for (uid, name, talking, ring_role, name_hex, live, row_ref, me) in roster.iter().map(|u| {
                                                let talking = crate::backend::is_speaking(u.user_id);
                                                (
                                                    u.user_id,
                                                    u.username.clone(),
                                                    talking,
                                                    voice_ring_role(talking, u.muted, crate::backend::get_user_muted(cid, u.user_id)),
                                                    // The colour of their highest coloured role, when they have one.
                                                    crate::mentions::name_color(&u.username).filter(|c| !c.is_empty()),
                                                    // Sharing their screen: a red LIVE badge in place of a share tile.
                                                    u.screen_share,
                                                    // What the volume menu anchors to, and whether the row is me (no volume for myself).
                                                    Ref::<ViewHandle>::new(),
                                                    u.username.eq_ignore_ascii_case(&crate::auth::current_username()),
                                                )
                                            }), key = uid {
                                                view(style = move || StyleRules {
                                                    flex_direction: Some(FlexDirection::Row),
                                                    align_items: Some(AlignItems::Center),
                                                    gap: Some(px(5.0)),
                                                    padding_top: Some(px(2.0)),
                                                    padding_bottom: Some(px(2.0)),
                                                    padding_left: Some(px(2.0)),
                                                    padding_right: Some(px(6.0)),
                                                    background: Some(col(if hover_uid.get() == Some(uid) { theme::BG_HOVER } else { "transparent" })),
                                                    ..rounded(4.0)
                                                }, test_id = if talking { "voice-user-speaking" } else { "voice-user" }) {
                                                    // The round avatar (the shared chip) with the row's ring decision
                                                    // applied: a speaking, unmuted person gets the 2 px speaking-tone
                                                    // ring, everyone else draws the chip bare.
                                                    view(style = move || StyleRules {
                                                        flex_direction: Some(FlexDirection::Row),
                                                        align_items: Some(AlignItems::Center),
                                                        justify_content: Some(JustifyContent::Center),
                                                        border_top_width: Some(border_width(if ring_role.is_some() { 2.0 } else { 0.0 })),
                                                        border_right_width: Some(border_width(if ring_role.is_some() { 2.0 } else { 0.0 })),
                                                        border_bottom_width: Some(border_width(if ring_role.is_some() { 2.0 } else { 0.0 })),
                                                        border_left_width: Some(border_width(if ring_role.is_some() { 2.0 } else { 0.0 })),
                                                        border_top_color: Some(col(ring_role.unwrap_or(theme::DIVIDER))),
                                                        border_right_color: Some(col(ring_role.unwrap_or(theme::DIVIDER))),
                                                        border_bottom_color: Some(col(ring_role.unwrap_or(theme::DIVIDER))),
                                                        border_left_color: Some(col(ring_role.unwrap_or(theme::DIVIDER))),
                                                        ..rounded(14.0)
                                                    }) {
                                                        { crate::avatar_chip::avatar_chip(&name, theme::ACCENT, 24.0) }
                                                    }
                                                    text(style = StyleRules {
                                                        font_size: Some(px(11.0)),
                                                        color: Some(match name_hex.as_deref() {
                                                            Some(hex) => theme::fixed(hex),
                                                            None => col(if talking { theme::SUCCESS } else { TEXT_MUTED }),
                                                        }),
                                                        max_lines: Some(1u32),
                                                        flex_shrink: Some(grow(1.0)),
                                                        ..Default::default()
                                                    }) { name }
                                                    if live {
                                                        view(style = StyleRules {
                                                            padding_left: Some(px(4.0)),
                                                            padding_right: Some(px(4.0)),
                                                            height: Some(px(14.0)),
                                                            background: Some(col(theme::DANGER)),
                                                            align_items: Some(AlignItems::Center),
                                                            justify_content: Some(JustifyContent::Center),
                                                            flex_shrink: Some(grow(0.0)),
                                                            ..rounded(3.0)
                                                        }, test_id = "share-live-badge") {
                                                            text(style = StyleRules {
                                                                font_size: Some(px(9.0)),
                                                                font_weight: Some(FontWeight::Bold),
                                                                color: Some(col(theme::TEXT_ON_ACCENT)),
                                                                ..Default::default()
                                                            }) { "LIVE".to_string() }
                                                        }
                                                    }
                                                    { person_volume_menu(cid, uid, voice_row_menu, row_ref) }
                                                }
                                                // Any click on the person (their name, avatar or the LIVE badge) opens the viewer on
                                                // their share; the row lights up while the pointer is over it.
                                                .on_hover(move |on_| hover_uid.set(if on_ { Some(uid) } else { None }))
                                                .on_touch(move |ev| {
                                                    // A right-click on someone else opens their volume menu (and closes it again).
                                                    if ev.phase == TouchPhase::Began
                                                        && runtime_shared::touch::pointer_button().opens_context_menu()
                                                        && !me
                                                    {
                                                        voice_row_menu.set(if voice_row_menu.get() == Some(uid) { None } else { Some(uid) });
                                                        return TouchResponse::CONSUMED;
                                                    }
                                                    // Began, like the tile menu and the old Watch button: the channel row under this one
                                                    // takes the later phases to open the stage.
                                                    if live && ev.phase == TouchPhase::Began && !runtime_shared::touch::pointer_button().opens_context_menu() {
                                                        share_watch.set(vec![uid]);
                                                        share_viewer_open.set(true);
                                                        return TouchResponse::CONSUMED;
                                                    }
                                                    TouchResponse::IGNORED
                                                })
                                                .bind(row_ref)
                                            }
                                        }
                                    }
                                };
                                let error_line = ui! {
                                    text(style = StyleRules {
                                        font_size: Some(px(11.0)),
                                        color: Some(col(theme::DANGER)),
                                        max_lines: Some(1u32),
                                        flex_shrink: Some(grow(1.0)),
                                        ..Default::default()
                                    }) { move || match err_row.get() {
                                        Some((c, msg)) if c == cid => msg,
                                        _ => String::new(),
                                    } }
                                };
                                // The video grid: while this caller is in the
                                // channel, anyone publishing video (a camera
                                // or a screen share) gets a Discord-style
                                // tile here — screen shares larger than
                                // cameras — ringed in the speaking tone
                                // (mic on) or dim when muted, labelled with
                                // the person's name. The tiles build straight
                                // off the roster snapshot; the row's `switch`
                                // key includes `live_voice_rev`, so a roster
                                // frame repaints the grid.
                                let joined_here = match joined_row.get() {
                                    Some((_, ch)) => (ch as i64) == cid,
                                    None => false,
                                };
                                let video_users: Vec<discord_server::voice::VoiceUser> =
                                    if joined_here {
                                        roster
                                            .iter()
                                            .filter(move |u| u.camera)
                                            .map(move |u| u.clone())
                                            .collect::<Vec<discord_server::voice::VoiceUser>>()
                                    } else {
                                        Vec::new()
                                    };
                                let video_grid: Element = if video_users.is_empty() {
                                    ui! {
                                        view(style = StyleRules { height: Some(px(0.0)), ..Default::default() }) {}
                                    }
                                } else {
                                    ui! {
                                        view(style = StyleRules {
                                            flex_wrap: Some(FlexWrap::Wrap),
                                            gap: Some(px(6.0)),
                                            flex_shrink: Some(grow(1.0)),
                                            ..Default::default()
                                        }) {
                                            for u in video_users.iter(), key = u.user_id {
                                            VoiceTile(name = u.username.clone(), muted = u.muted, screen_share = u.screen_share, channel_id = cid, user_id = u.user_id, tile_menu = voice_tile_menu.clone(), viewer_open = share_viewer_open.clone(), watch = share_watch.clone())
                                            }
                                        }
                                    }
                                };
                                ui! {
                                    view(style = move || StyleRules {
                                        // A column: the channel line on top, the people (and their video) under it, like Discord.
                                        height: None,
                                        min_height: Some(px(super::mobile::row_height())),
                                        flex_direction: Some(FlexDirection::Column),
                                        align_items: Some(AlignItems::Stretch),
                                        ..row_style()
                                    }, test_id = "live-voice-row") {
                                        view(style = StyleRules {
                                            height: Some(px(super::mobile::row_height())),
                                            flex_direction: Some(FlexDirection::Row),
                                            align_items: Some(AlignItems::Center),
                                            gap: Some(px(6.0)),
                                            ..Default::default()
                                        }) {
                                        icon(VOLUME_2)
                                            .color(|| theme::live(TEXT_MUTED))
                                            .size(18.0)
                                        text(style = label_style) { name }
                                        if muted {
                                            icon(BELL_OFF).color(|| theme::live(theme::TEXT_FAINT)).size(14.0)
                                        }
                                        { actions }
                                        { unread_pill }
                                        }
                                        { roster_view }
                                        { video_grid }
                                        { error_line }
                                        // Voice is off: the row says so rather
                                        // than offering a join button that
                                        // would only ever refuse.
                                        if crate::backend::capabilities().voice
                                            == crate::backend::VoiceProvider::None
                                        {
                                            text(style = StyleRules {
                                                font_size: Some(px(11.0)),
                                                color: Some(col(theme::TEXT_MUTED)),
                                                max_lines: Some(1u32),
                                                flex_shrink: Some(grow(1.0)),
                                                ..Default::default()
                                            }) {
                                                crate::backend::VOICE_NOT_ENABLED
                                            }
                                        }
                                    }
                                    .bind(row_ref)
                                    .on_hover(move |on| hovered.set(on))
                                    .on_touch(move |ev| {
                                        if ev.phase == TouchPhase::Began
                                            && runtime_shared::touch::pointer_button().opens_context_menu()
                                        {
                                            chan_menu.set(Some(cid));
                                            return TouchResponse::CONSUMED;
                                        }
                                        if ev.phase == TouchPhase::Ended {
                                            let already_in = match joined_row.get() {
                                                Some((_, ch)) => (ch as i64) == cid,
                                                None => false,
                                            };
                                            if already_in {
                                                // A second tap on the channel you are in opens (or closes) its stage; leaving is the Leave button.
                                                voice_stage.set(if voice_stage.get() == Some(cid) { None } else { Some(cid) });
                                            } else {
                                                runtime_core::spawn_then_in(
                                                    &crate::app::shell_alive(),
                                                    crate::backend::join_voice(cid),
                                                    move |result| {
                                                        match result {
                                                            Ok(_) => {
                                                                if let Some(sid) = live_sid.get() {
                                                                    joined_row.set(Some((sid as u32, cid as u32)));
                                                                }
                                                                err_row.set(None);
                                                                voice_stage.set(None);
                                                                watch_call(cid, joined_row, live_voice_rev, err_row);
                                                                // Muted or deafened before joining: the button only flipped its icon then, and the new call starts
                                                                // with an open mic. Tell the call (and the server) what the buttons say.
                                                                let (m, d) = (mic_muted.get(), mic_deafened.get());
                                                                if m || d {
                                                                    runtime_core::spawn_then_in(
                                                                        &crate::app::shell_alive(),
                                                                        crate::backend::set_voice_flags(cid, m, d, false, false),
                                                                        move |result| {
                                                                            if let Err(msg) = result {
                                                                                err_row.set(Some((cid, msg)));
                                                                            }
                                                                        },
                                                                    );
                                                                }
                                                            }
                                                            Err(msg) => err_row.set(Some((cid, msg))),
                                                        };
                                                    },
                                                );
                                            }
                                        }
                                        TouchResponse::CONSUMED
                                    })
                                }
                            };
                            row
                        })
                        .collect();
                    // Resolve the channels content as a local `Element` *outside*
                    // the `ui!` below. An `if/else` written directly inside `ui!`
                    // wraps its branches in a reactivity closure that captures
                    // `live_rows`, and that closure is `Fn` (re-runs) so it can't
                    // move the captured `Vec<Element>` into `view { live_rows }`
                    // (`Element` is not `Clone`). The mock branch avoids this by
                    // splatting `rows` directly, never in a conditional.
                    let live_content: Element = if live_rows.is_empty() {
                        ui! {
                            text(style = cat_style.clone()) {
                                "No channels yet".to_string()
                            }
                        }
                    } else {
                        ui! {
                            view { live_rows }
                        }
                    };
                    // The header's server-name label: clamped to one line
                    // ("…" tails it when it doesn't fit), and `max_lines`
                    // makes it shrink below its natural width so the chevron
                    // next to it keeps its room.
                    let header_label_style = move || StyleRules {
                        font_size: Some(px(15.0)),
                        font_weight: Some(FontWeight::SemiBold),
                        color: Some(col(TEXT)),
                        max_lines: Some(1u32),
                        ..Default::default()
                    };
                    // Hovering the name+chevron row previews the click that
                    // opens the server dropdown — same hover fill as rows.
                    let header_hovered = signal(false);
                    // The user profile bar is the bottom-left of the sidebar in
                    // BOTH branches (Discord convention). The mock branch builds
                    // it as `user` below; the live branch must do the same. Real
                    // logged-in users always take the live branch (they have a
                    // backend server), so omitting it here is the "missing
                    // bottom-left profile bar" bug: the header shows a live
                    // channel but the sidebar never renders the profile.
                    // `user_panel` renders the presence status dot ON the avatar
                    // (like real Discord), so it coexists with the gateway
                    // "Open/Closed" badge in the 72px rail — no separate text
                    // badge is needed in the sidebar slot.
                    let user = user_panel(
                        user_status,
                        joined_voice,
                        user_profile_mode,
                        user_notif_mode,
                        muted,
                        deafened,
                        camera,
                        screen_share,
                        voice_error,
                        status_menu,
                        share_dialog_open,
                        live_channels,
                        live_servers,
                        gateway.clone(),
                    );
                    // The header: the server's name and a chevron; a click
                    // toggles the server dropdown below it.
                    let header_name = move || {
                        let sid = active_live_server.get();
                        live_servers
                            .get()
                            .into_iter()
                            .find(|s| Some(s.id) == sid)
                            .map(|s| s.name)
                            .unwrap_or_default()
                    };
                    let server_header_ref: Ref<ViewHandle> = Ref::<ViewHandle>::new();
                    let server_menu = server_dropdown(
                        server_menu_open,
                        active_live_server,
                        live_servers,
                        live_channels,
                        active_live_channel,
                        live_unread.clone(),
                        live_unread_rev,
                        live_mentioned.clone(),
                        live_mention_rev,
                        Rc::new(move || {
                            invite_expiry.set(0);
                            invite_created.set(None);
                            invite_err.set(String::new());
                            invite_mode.set(true);
                        }),
                        Rc::new(move || {
                            if let Some(active_id) = active_live_server.get() {
                                if let Some(s) = live_servers.get().into_iter().find(|s| s.id == active_id) {
                                    ss_name.set(s.name.clone());
                                    ss_icon.set(s.icon_url.clone().unwrap_or_default());
                                }
                            }
                            ss_owner.set(String::new());
                            ss_add_user_id.set(String::new());
                            ss_busy.set(false);
                            ss_err.set(String::new());
                            ss_open.set(true);
                        }),
                        Rc::new(move |kind: &str| {
                            cc_name.set(String::new());
                            cc_kind.set(kind.to_string());
                            cc_busy.set(false);
                            cc_err.set(String::new());
                            cc_open.set(true);
                        }),
                        server_header_ref,
                    );
                    let phone_search = ui! {
                        view(style = move || StyleRules {
                            height: Some(px(if super::mobile::is_phone() { 38.0 } else { 0.0 })),
                            margin_left: Some(px(if super::mobile::is_phone() { 10.0 } else { 0.0 })),
                            margin_right: Some(px(if super::mobile::is_phone() { 10.0 } else { 0.0 })),
                            margin_bottom: Some(px(if super::mobile::is_phone() { 8.0 } else { 0.0 })),
                            background: Some(col(theme::BG_TERTIARY)),
                            flex_direction: Some(FlexDirection::Row),
                            align_items: Some(AlignItems::Center),
                            justify_content: Some(JustifyContent::Center),
                            gap: Some(px(6.0)),
                            overflow: Some(Overflow::Hidden),
                            flex_shrink: Some(grow(0.0)),
                            ..rounded(8.0)
                        }, test_id = "phone-search-open") {
                            icon(icons_lucide::SEARCH).color(|| theme::live(TEXT_MUTED)).size(16.0)
                            text(style = StyleRules { font_size: Some(px(14.0)), color: Some(col(TEXT_MUTED)), ..Default::default() }) { "Search".to_string() }
                        }
                        .on_touch(move |ev| {
                            if ev.phase == TouchPhase::Ended {
                                super::mobile::set_search(true);
                            }
                            TouchResponse::CONSUMED
                        })
                    };
                    ui! {
                        view(style = sidebar_style.clone(), test_id = "live-sidebar") {
                            view(style = StyleRules { position: Some(Position::Relative), ..sidebar_header_style.clone() }) {
                                view(style = move || StyleRules {
                                    flex_direction: Some(FlexDirection::Row),
                                    align_items: Some(AlignItems::Center),
                                    gap: Some(px(6.0)),
                                    // The name+chevron row spans the header's
                                    // full width so it is the whole click target
                                    // for the dropdown.
                                    flex_grow: Some(runtime_core::Tokenized::Literal(1.0)),
                                    overflow: Some(runtime_core::Overflow::Hidden),
                                    background: Some(col(if header_hovered.get() { BG_HOVER } else { "transparent" })),
                                    ..rounded(6.0)
                                }, test_id = "server-header") {
                                    text(style = header_label_style.clone()) { move || header_name() }
                                    icon(CHEVRON_DOWN).color(|| theme::live(TEXT_MUTED)).size(14.0)
                                }
                                .on_hover(move |on| header_hovered.set(on))
                                .on_touch(move |ev| {
                                    if ev.phase == TouchPhase::Ended {
                                        server_menu_open.set(!server_menu_open.get());
                                    }
                                    TouchResponse::CONSUMED
                                })
                                { server_menu }
                            }
                            .bind(server_header_ref)
                            // Phones: a search bar under the server name, as Discord has it; it opens the chat with its search.
                            { phone_search }
                            // Channel list fills the available vertical space
                            // (flex_grow:1), pinning the user profile bar to
                            // the bottom of the sidebar — Discord convention,
                            // and the same layout the mock branch below uses
                            // (its `view(flex_grow){ scroll_view }` wraps `rows`
                            // before `user`). Without the grow, a short live
                            // channel list leaves the profile bar floating
                            // mid-sidebar instead of bottom-left.
                            view(style = StyleRules {
                                flex_grow: Some(runtime_core::Tokenized::Literal(1.0)),
                                overflow: Some(runtime_core::Overflow::Hidden),
                                ..Default::default()
                            }) {
                                live_content
                            }
                            user
                        }
                    }
        },
    );

    SidebarParts { sidebar }
}

/// A live channel category: a small uppercase name with a chevron. Clicking
/// it collapses or expands the category's channels (its id joins or leaves
/// `collapsed`, which the sidebar's key reads). Users who may manage
/// channels (the same gate as the "Create Category" item) also get a
/// right-click/long-press Rename/Delete menu, wired to the same `rc_*` /
/// `dc_*` dialog signals the channel rows arm.
fn live_category_header(
    id: i64,
    name: String,
    collapsed: Signal<Vec<i64>>,
    chan_menu: Signal<Option<i64>>,
    rc_cid: Signal<Option<i64>>,
    rc_is_category: Signal<bool>,
    rc_name: Signal<String>,
    rc_busy: Signal<bool>,
    rc_err: Signal<String>,
    rc_open: Signal<bool>,
    dc_cid: Signal<Option<i64>>,
    dc_is_category: Signal<bool>,
    dc_name: Signal<String>,
    dc_busy: Signal<bool>,
    dc_err: Signal<String>,
    dc_open: Signal<bool>,
) -> Element {
    use discord_server::permissions::Permissions as P;
    let is_collapsed = collapsed.get().contains(&id);
    // The server's category verbs (`create_category` / `rename_category` /
    // `delete_category` in chat-api's spaces.rs) require
    // `ManageSpaceSettings`, which the client's table maps from
    // `MANAGE_SERVER` — not `MANAGE_CHANNELS`.
    let manage = crate::mentions::can(P::MANAGE_SERVER);
    // Whether the pointer is over this header. The manage gear shows only
    // while hovered (the channel rows' rule), and only for a viewer who may
    // manage the category.
    let hovered = signal(false);
    // The header's anchor doubles as the menu's target; one `Ref` per header
    // (the row-loop idiom below), `Copy` so binding and the menu share it.
    let row_ref: Ref<ViewHandle> = Ref::<ViewHandle>::new();
    let menu_items: Vec<(String, bool, Rc<dyn Fn()>)> = if manage {
        let nm_rename = name.clone();
        let nm_delete = name.clone();
        vec![
            (
                "Rename".to_string(),
                false,
                Rc::new(move || {
                    rc_cid.set(Some(id));
                    // This header is a category: capture the kind now, so the
                    // dialog's submit cannot pick the channel verb after a
                    // refetch drops the row.
                    rc_is_category.set(true);
                    rc_name.set(nm_rename.clone());
                    rc_busy.set(false);
                    rc_err.set(String::new());
                    rc_open.set(true);
                }),
            ),
            (
                "Delete".to_string(),
                true,
                Rc::new(move || {
                    dc_cid.set(Some(id));
                    dc_is_category.set(true);
                    dc_name.set(nm_delete.clone());
                    dc_busy.set(false);
                    dc_err.set(String::new());
                    dc_open.set(true);
                }),
            ),
        ]
    } else {
        Vec::new()
    };
    let menu = action_menu(chan_menu, id, row_ref, menu_items);
    // The manage gear: the channel rows' rule (mounted only while the row is
    // hovered) plus `manage` — a viewer who may manage the category gets it,
    // everyone else never sees it. A tap opens this category's Rename/Delete
    // menu; the gear consumes the press, so the row's own collapse toggle
    // (its `Ended` handler) does not also fire.
    let gear: Element = ui! {
        switch(
            move || hovered.get() && manage,
            move |on: &bool| {
                if !*on {
                    ui! {
                        view(style = StyleRules {
                            width: Some(px(0.0)),
                            height: Some(px(0.0)),
                            ..Default::default()
                        }) {}
                    }
                } else {
                    ui! {
                        view(style = StyleRules {
                            width: Some(px(22.0)),
                            height: Some(px(22.0)),
                            align_items: Some(AlignItems::Center),
                            justify_content: Some(JustifyContent::Center),
                            flex_shrink: Some(grow(0.0)),
                            ..rounded(6.0)
                        }, test_id = "live-category-gear") {
                            icon(SETTINGS).color(|| theme::live(TEXT_MUTED)).size(14.0)
                        }
                        .on_touch(move |ev| {
                            if ev.phase == TouchPhase::Ended {
                                chan_menu.set(Some(id));
                            }
                            TouchResponse::CONSUMED
                        })
                    }
                }
            },
        )
    };
    ui! {
        view(style = StyleRules {
            flex_direction: Some(FlexDirection::Row),
            align_items: Some(AlignItems::Center),
            gap: Some(px(2.0)),
            padding_top: Some(px(16.0)),
            padding_bottom: Some(px(4.0)),
            padding_left: Some(px(8.0)),
            padding_right: Some(px(16.0)),
            position: Some(Position::Relative),
            ..Default::default()
        }, test_id = "live-category") {
            icon(if is_collapsed { CHEVRON_RIGHT } else { CHEVRON_DOWN })
                .color(|| theme::live(theme::TEXT_FAINT))
                .size(12.0)
            text(style = StyleRules {
                font_size: Some(px(12.0)),
                font_weight: Some(FontWeight::SemiBold),
                color: Some(col(TEXT_MUTED)),
                letter_spacing: Some(Tokenized::Literal(0.3)),
                text_transform: Some(TextTransform::Uppercase),
                // The name takes the row's slack, so the gear sits at the
                // row's right end.
                flex_grow: Some(grow(1.0)),
                ..Default::default()
            }) { name }
            { gear }
            { menu }
        }
        .bind(row_ref)
        .on_hover(move |on| hovered.set(on))
        .on_touch(move |ev| {
            if ev.phase == TouchPhase::Began
                && runtime_shared::touch::pointer_button().opens_context_menu()
            {
                // Same gesture the channel rows use: a secondary press opens
                // the menu (a plain tap still toggles collapse below).
                if manage {
                    chan_menu.set(Some(id));
                }
                return TouchResponse::CONSUMED;
            }
            if ev.phase == TouchPhase::Ended {
                let mut ids = collapsed.get();
                match ids.iter().position(|c| *c == id) {
                    Some(i) => {
                        ids.remove(i);
                    }
                    None => ids.push(id),
                }
                collapsed.set(ids);
            }
            TouchResponse::CONSUMED
        })
    }
}

/// The live server dropdown under the sidebar header (Discord's server
/// menu): Invite People, Server Settings, Create Channel, Create Category,
/// and Leave Server (not for the owner; a second click confirms). `invite`,
/// `settings` and `create` open the existing modals with their per-open
/// resets; a press anywhere else closes it (the catcher in `user_popups`).
#[allow(clippy::too_many_arguments)]
fn server_dropdown(
    open: Signal<bool>,
    server: Signal<Option<i64>>,
    servers: Signal<Vec<crate::servers::ServerSummary>>,
    channels: Signal<Vec<crate::servers::ChannelSummary>>,
    channel: Signal<Option<i64>>,
    unread: Rc<RefCell<HashMap<i64, (i64, i64)>>>,
    unread_rev: Signal<u32>,
    mentioned: Rc<RefCell<HashMap<i64, i64>>>,
    mention_rev: Signal<u32>,
    invite: Rc<dyn Fn()>,
    settings: Rc<dyn Fn()>,
    create: Rc<dyn Fn(&str)>,
    anchor: Ref<ViewHandle>,
) -> Element {
    let confirm_leave = signal(false);
    // The mute row the menu shows reads the prefs, so the revision must be in
    // the key: an open menu redraws when a setting change or a timed mute's
    // deadline moves the mute.
    switch(
        // The permissions ride in the key: a menu opened before they arrived (the first second on a server) rebuilds with the
        // owner and manager items once they do, instead of keeping the reduced list until it is reopened.
        // The active server and both unread revisions ride in the key too: the "Mark Server As Read"
        // item is gated on the active server's channels carrying unread state, so it must appear and
        // disappear as that state moves while the menu is open.
        move || (open.get(), server.get(), confirm_leave.get(), crate::notif_prefs::revision(), crate::mentions::perms_known(), format!("{:?}", crate::mentions::my_rank()), unread_rev.get(), mention_rev.get()),
        move |(is_open, _server, confirming, _rev, _known, _rank, _u_rev, _m_rev): &(bool, Option<i64>, bool, u32, bool, String, u32, u32)| {
            if !*is_open {
                return ui! { view(style = StyleRules { width: Some(px(0.0)), height: Some(px(0.0)), ..Default::default() }) {} };
            }
            use discord_server::permissions::Permissions as P;
            let is_owner = crate::mentions::my_rank() == discord_server::permissions::Rank::Owner;
            // (label, test_id, red, close after, action); `None` is a divider.
            let mut items: Vec<Option<(String, &'static str, bool, bool, Rc<dyn Fn()>)>> = Vec::new();
            // Everyone: "Mark Server As Read" when some channel of the active
            // server still carries unread state, cleared through the shared
            // batch helper — one pass over the channels, each revision signal
            // bumped once at the end, one backend mark per channel that had
            // unread state. The server's channel ids are what the sidebar
            // already renders for it, so the set is exactly the rows whose
            // badges the item clears.
            let sid = server.get();
            let to_mark = super::unread::channels_to_mark(
                &unread.borrow(),
                &channels.get().iter().map(|c| c.id).collect::<Vec<i64>>(),
            );
            if sid.is_some() && !to_mark.is_empty() {
                let ids = to_mark;
                let u = unread.clone();
                let ur = unread_rev;
                let m = mentioned.clone();
                let mr = mention_rev;
                items.push(Some((
                    "Mark Server As Read".to_string(),
                    "menu-mark-server-read",
                    false,
                    true,
                    Rc::new(move || {
                        super::unread::mark_channels_read(&u, ur, &m, mr, &ids);
                    }),
                )));
            }
            if crate::mentions::can(P::CREATE_INVITE) {
                items.push(Some(("Invite People".to_string(), "menu-invite", false, true, invite.clone())));
            }
            if let Some(sid) = server.get() {
                use discord_server::notification_settings::{NotificationSetting, Scope};
                let name = servers.get().into_iter().find(|s| s.id == sid).map(|s| s.name).unwrap_or_default();
                if crate::notif_prefs::muted(Scope::Server, sid) {
                    items.push(Some(("Unmute Server".to_string(), "menu-unmute-server", false, true, Rc::new(move || {
                        let s = crate::notif_prefs::get(Scope::Server, sid);
                        crate::notif_prefs::set(NotificationSetting { muted_until: None, ..s });
                    }))));
                } else {
                    let n = name.clone();
                    items.push(Some(("Mute Server".to_string(), "menu-mute-server", false, true, Rc::new(move || {
                        crate::notif_menu::open_for(Scope::Server, sid, n.clone())
                    }))));
                }
                items.push(Some(("Notification Settings".to_string(), "menu-notification-settings", false, true, Rc::new(move || {
                    crate::notif_menu::open_for(Scope::Server, sid, name.clone())
                }))));
            }
            if crate::server_settings_panel::any_section() {
                items.push(Some(("Server Settings".to_string(), "menu-server-settings", false, true, settings.clone())));
            }
            if crate::mentions::can(P::MANAGE_CHANNELS) {
                let c1 = create.clone();
                items.push(Some(("Create Channel".to_string(), "menu-create-channel", false, true, Rc::new(move || (c1)("text")))));
            }
            // Categories are server-level rows: the server's `create_category`
            // requires `ManageSpaceSettings`, which the client's table maps
            // from `MANAGE_SERVER` — not the channel gate above.
            if crate::mentions::can(P::MANAGE_SERVER) {
                let c2 = create.clone();
                items.push(Some(("Create Category".to_string(), "menu-create-category", false, true, Rc::new(move || (c2)("category")))));
            }
            if !is_owner {
                items.push(None);
                let label = if *confirming { "Click again to leave" } else { "Leave Server" };
                items.push(Some((label.to_string(), "menu-leave-server", true, *confirming, Rc::new(move || {
                    if !confirm_leave.get() {
                        confirm_leave.set(true);
                        return;
                    }
                    confirm_leave.set(false);
                    let Some(sid) = server.get() else { return };
                    let request = async move {
                        crate::backend::leave_server(sid).await.ok()?;
                        Some(crate::backend::list_servers().await.ok())
                    };
                    // The menu that started this closes, so anchor to the shell.
                    runtime_core::spawn_then_in(&crate::app::shell_alive(), request, move |left| {
                        if let Some(list) = left {
                            server.set(None);
                            channel.set(None);
                            channels.set(Vec::new());
                            if let Some(list) = list {
                                servers.set(list);
                            }
                        }
                    });
                }))));
            }
            let rows: Vec<Element> = items.into_iter().map(|item| match item {
                None => ui! {
                    view(style = StyleRules { height: Some(px(1.0)), margin_top: Some(px(4.0)), margin_bottom: Some(px(4.0)), margin_left: Some(px(8.0)), margin_right: Some(px(8.0)), background: Some(col(BORDER)), ..Default::default() }) {}
                },
                Some((label, test_id, red, close_after, action)) => {
                    let hovered = signal(false);
                    ui! {
                        view(style = move || StyleRules {
                            height: Some(px(32.0)),
                            padding_left: Some(px(8.0)),
                            padding_right: Some(px(8.0)),
                            margin_left: Some(px(6.0)),
                            margin_right: Some(px(6.0)),
                            flex_direction: Some(FlexDirection::Row),
                            align_items: Some(AlignItems::Center),
                            background: Some(col(if hovered.get() { if red { theme::DANGER_STRONG } else { theme::ACCENT_HOVER } } else { "transparent" })),
                            ..rounded(4.0)
                        }, test_id = test_id) {
                            text(style = move || StyleRules {
                                font_size: Some(px(14.0)),
                                font_weight: Some(FontWeight::SemiBold),
                                color: Some(col(if red && !hovered.get() { theme::DANGER } else { TEXT })),
                                ..Default::default()
                            }) { label.clone() }
                        }
                        .on_hover(move |on| hovered.set(on))
                        .on_touch(move |ev| {
                            if ev.phase == TouchPhase::Ended {
                                (action)();
                                if close_after || !red {
                                    open.set(false);
                                }
                            }
                            TouchResponse::CONSUMED
                        })
                    }
                }
            }).collect();
            // In the framework's overlay layer, anchored under the header: an absolutely placed box below its (short) header
            // was clipped away on Android, which cuts children to their parent's bounds, so the menu showed nothing there.
            ui! {
                anchored_overlay(
                    target = AnchorTarget::from(anchor),
                    side = ElementSide::Below,
                    align = ElementAlign::Start,
                    offset = 2.0,
                    backdrop = BackdropMode::None,
                ) {
                    view(style = StyleRules {
                        width: Some(px(220.0)),
                        padding_top: Some(px(6.0)),
                        padding_bottom: Some(px(6.0)),
                        ..crate::style_helpers::popover_panel()
                    }) { rows }
                    .on_touch(|_| TouchResponse::CONSUMED)
                }
            }
        },
    )
}

/// While this tab is in voice channel `cid`: every 400 ms ask the call who is
/// speaking and repaint the voice rows when that changes, and say so under
/// the row while the browser is holding the call's audio back. Stops (and
/// clears the speaking marks) once the tab leaves or switches channel.
fn watch_call(
    cid: i64,
    joined: Signal<Option<(u32, u32)>>,
    voice_rev: Signal<u32>,
    err: Signal<Option<(i64, String)>>,
) {
    const BLOCKED: &str = "click anywhere on the page to hear the call";
    runtime_core::after_ms_detached(400, move || {
        let here = matches!(joined.get(), Some((_, ch)) if ch as i64 == cid);
        if !here {
            if crate::backend::clear_speaking() {
                voice_rev.update(|r| r.wrapping_add(1));
            }
            return;
        }
        runtime_core::spawn_then_in(
            &crate::app::shell_alive(),
            async move {
                let speaking = crate::backend::refresh_speaking(cid).await;
                let videos = crate::backend::refresh_video_feeds(cid).await;
                let blocked = crate::backend::call_audio_blocked(cid).await;
                (speaking || videos, blocked)
            },
            move |(changed, blocked)| {
                if changed {
                    voice_rev.update(|r| r.wrapping_add(1));
                }
                let showing = matches!(err.get(), Some((c, ref m)) if c == cid && m == BLOCKED);
                if blocked && !showing {
                    err.set(Some((cid, BLOCKED.to_string())));
                } else if !blocked && showing {
                    err.set(None);
                }
                watch_call(cid, joined, voice_rev, err);
            },
        );
    });
}

#[cfg(test)]
mod voice_ring_tests {
    use super::voice_ring_role;

    #[test]
    fn a_speaking_unmuted_person_rings_and_nobody_else_does() {
        assert_eq!(voice_ring_role(true, false, false), Some(crate::theme::SUCCESS));
        assert_eq!(voice_ring_role(true, true, false), None, "server-muted speaks on someone else's channel");
        assert_eq!(voice_ring_role(true, false, true), None, "this tab has them locally muted");
        assert_eq!(voice_ring_role(false, false, false), None);
    }
}
