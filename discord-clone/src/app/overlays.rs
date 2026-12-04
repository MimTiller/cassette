//! `app_shell` section, split out of `app.rs`. Reads the shared state
//! through `ShellState`; returns the elements the final layout places.

use crate::theme;
use super::*;

pub(super) struct OverlaysParts {
    pub(super) profile_region: Element,
    pub(super) instance_region: Element,
    pub(super) notif_region: Element,
    pub(super) shortcuts_region: Element,
    pub(super) live_dm_region: Element,
    pub(super) live_invite_region: Element,
}

pub(super) fn build(s: &ShellState) -> OverlaysParts {
    // (Instance Settings installs its own area state above; see the
    // `crate::instance_settings_panel::install()` block before the tabs.)
    let ShellState { active_live_server, authed, blocked_users, send_failed,
        deafened, camera, screen_share, voice_error, joined_voice,
        friends_add_error, friends_add_username, friends_entry, friends_open, friends_snap, friends_tab, gateway, live_dm_active, live_dm_messages, live_dm_mode, live_dm_new_id, live_dm_revision, live_dms, live_invite_code, live_invite_error, live_invite_mode, live_members, live_presence, live_presence_rev, live_revision, muted, notif_level, notif_mode, on_dm_message, profile_mode, shortcuts_mode, share_dialog_open, live_channels, live_servers, status_menu, user_status, .. } = s.clone();

    // The DM screen's left column ends with the same profile bar the server
    // sidebar shows (Discord convention). Built here because `user_panel`
    // needs the shell's signals; `live_dm_screen` places it.
    let live_dm_profile: Rc<dyn Fn() -> Element> = Rc::new(move || {
        user_panel(
            user_status.clone(),
            joined_voice.clone(),
            profile_mode.clone(),
            notif_mode.clone(),
            muted.clone(),
            deafened.clone(),
            camera.clone(),
            screen_share.clone(),
            voice_error.clone(),
            status_menu.clone(),
            share_dialog_open.clone(),
            live_channels.clone(),
            live_servers.clone(),
            gateway.clone(),
        )
    });

    // User Settings: one full-window screen (see `settings_suite`), shown
    // while `notif_mode` is on. "Profile" (`profile_mode`) opens it at the
    // Profile section. Log Out signs out as the user panel's button did.
    // Instance Settings: the area owns its state (the `notif_menu` thread-local
    // idiom) so both the User Settings row and the full-screen region can
    // reach it. Install once here in `app_shell` scope, then seed the gates
    // at login from the public `instance_info` card; the admin additionally
    // gets the saved read so the source labels are fresh when the row opens.
    crate::instance_settings_panel::install();

    runtime_core::spawn_then_in(
        &crate::app::shell_alive(),
        async move {
            let info = crate::backend::instance_info().await;
            let is_admin = matches!(&info, Ok(v) if v.is_instance_admin);
            let saved = if is_admin { Some(crate::backend::get_instance_settings().await) } else { None };
            (info, saved)
        },
        move |(info, saved)| {
            if let Ok(v) = info {
                crate::instance_settings_panel::seed(v.is_instance_admin, v.setup_complete);
            }
            if let Some(Ok(v)) = saved {
                crate::instance_settings_panel::seed_saved(v);
            }
        },
    );

    let inst_action: Rc<dyn Fn()> = Rc::new(move || crate::instance_settings_panel::open_area());
    let settings_tab: Signal<usize> = signal(0);
    let profile_region = switch(
        move || profile_mode.get(),
        move |open: &bool| {
            if *open {
                after_ms_detached(0, move || {
                    profile_mode.set(false);
                    settings_tab.set(crate::settings_suite::SECTION_PROFILE);
                    notif_mode.set(true);
                });
            }
            ui! { view(style = StyleRules { width: Some(px(0.0)), height: Some(px(0.0)), ..Default::default() }) {} }
        },
    );
    let on_close: Rc<dyn Fn()> = Rc::new(move || notif_mode.set(false));
    let on_logout: Rc<dyn Fn()> = Rc::new(move || {
        crate::auth::clear_session();
        crate::identity::request_logout();
        *super::SESSION_NOTE.lock().unwrap_or_else(|p| p.into_inner()) = None;
        notif_mode.set(false);
        authed.set(false);
    });
    let notif_open_chk = notif_mode.clone();
    let notif_wrap = move || StyleRules {
        position: Some(Position::Absolute),
        left: Some(px(0.0)),
        top: Some(px(0.0)),
        width: Some(if notif_open_chk.get() { pct(100.0) } else { px(0.0) }),
        height: Some(if notif_open_chk.get() { pct(100.0) } else { px(0.0) }),
        background: Some(col(BG_MAIN)),
        overflow: Some(Overflow::Hidden),
        ..Default::default()
    };
    // Built when it opens and dropped when it closes, not once at start: on Android the screen built at a cold start
    // with a saved session came up blank, with taps landing on the views beneath it.
    let notif_level_s = notif_level.clone();
    let inst_action_s = inst_action.clone();
    let settings_body = switch(
        move || notif_open_chk.get(),
        move |open: &bool| {
            if !*open {
                return ui! { view(style = StyleRules { width: Some(px(0.0)), height: Some(px(0.0)), ..Default::default() }) {} };
            }
            ui! {
                UserSettings(
                    notif_mode = notif_level_s.clone(),
                    blocked = blocked_users,
                    live_rev = live_revision,
                    active = settings_tab,
                    on_close = Some(on_close.clone()),
                    on_logout = Some(on_logout.clone()),
                    instance_visible = crate::instance_settings_panel::entry_visible_view(),
                    on_instance_settings = Some(inst_action_s.clone()),
                )
            }
        },
    );
    let notif_region = ui! {
        view(style = notif_wrap) {
            { settings_body }
        }
    };

    // Keyboard Shortcuts overlay (same shape as the two above): built once,
    // collapsed to zero size while `shortcuts_mode` is off, fills the window
    // when on. The panel's own ✕ flips `shortcuts_mode` back off (it receives
    // a clone of the signal as its `open` flag); the user panel's '?' icon
    // opens it.
    let shortcuts_el = keyboard_shortcuts_overlay(shortcuts_mode.clone());
    let shortcuts_close = shortcuts_mode.clone();
    let shortcuts_header = ui! {
        view(style = StyleRules {
            flex_direction: Some(FlexDirection::Row),
            align_items: Some(AlignItems::Center),
            justify_content: Some(JustifyContent::SpaceBetween),
            padding_top: Some(px(16.0)),
            padding_bottom: Some(px(16.0)),
            padding_left: Some(px(16.0)),
            padding_right: Some(px(16.0)),
            ..Default::default()
        }) {
            text(style = StyleRules {
                font_size: Some(px(18.0)),
                font_weight: Some(FontWeight::Bold),
                color: Some(col(TEXT)),
                ..Default::default()
            }) { "Keyboard Shortcuts".to_string() }
            view(style = StyleRules {
                height: Some(px(26.0)),
                padding_left: Some(px(12.0)),
                padding_right: Some(px(12.0)),
                background: Some(col(BG_SIDEBAR)),
                align_items: Some(AlignItems::Center),
                justify_content: Some(JustifyContent::Center),
                ..rounded(6.0)
            }) {
                text(style = StyleRules {
                    color: Some(col(TEXT)),
                    font_size: Some(px(12.0)),
                    font_weight: Some(FontWeight::SemiBold),
                    ..Default::default()
                }) { "Done".to_string() }
            }
            .on_touch(move |ev| {
                if ev.phase == TouchPhase::Ended {
                    shortcuts_close.set(false);
                }
                TouchResponse::CONSUMED
            })
        }
    };
    let shortcuts_open_chk = shortcuts_mode.clone();
    let shortcuts_wrap = move || StyleRules {
        position: Some(Position::Absolute),
        left: Some(px(0.0)),
        top: Some(px(0.0)),
        width: Some(if shortcuts_open_chk.get() { pct(100.0) } else { px(0.0) }),
        height: Some(if shortcuts_open_chk.get() { pct(100.0) } else { px(0.0) }),
        background: Some(col(theme::OVERLAY)),
        flex_direction: Some(FlexDirection::Column),
        overflow: Some(Overflow::Hidden),
        ..Default::default()
    };
    let shortcuts_region = ui! {
        view(style = shortcuts_wrap) {
            shortcuts_header
            view(style = StyleRules { flex_grow: Some(grow(1.0)), background: Some(col(BG_MAIN)), overflow: Some(Overflow::Hidden), ..Default::default() }) {
                scroll_view(style = StyleRules { flex_grow: Some(grow(1.0)), ..Default::default() }) { shortcuts_el }
            }
        }
    };
    // Direct Messages are LIVE only — the mock DM screen (dm_screen) and its
    // header/wrap region were deleted with it; see `live_dm_region` below.

    // Live (backend) Direct Messages screen: same full-screen, paint-last idiom
    // as the mock `dm_region` above, but a separate, independent entry point.
    // Its three data inputs (`live_dms` / `live_dm_active` / `live_dm_messages`
    // + `live_dm_revision`) are owned in `app_shell` scope, so the open
    // conversation and its fetched history survive a close/re-open. A "Done"
    // pill in the header flips `live_dm_mode` back off to close it.
    // Friends panel (live): the factory the live DM screen's main area calls
    // while `friends_open` is on (`Element` is not `Clone`, hence a factory —
    // all state is signals owned in app_shell scope, so a rebuild is cheap and
    // state-stable). Reads the app_shell live-presence map for the Online tab.
    let live_presence_rc = live_presence.clone();
    let friends_panel = Rc::new(
        move || crate::friends_view::friends_screen(
            friends_snap.clone(),
            friends_tab.clone(),
            friends_add_username.clone(),
            friends_add_error.clone(),
            live_presence_rc.clone(),
            live_presence_rev.clone(),
            on_dm_message.clone(),
        ),
    );
    let live_dm_el = crate::live_dm_view::live_dm_screen(
        live_dms,
        live_dm_active,
        live_dm_messages,
        live_dm_revision,
        live_dm_new_id,
        friends_snap,
        live_members,
        gateway.incoming(),
        friends_entry,
        friends_open,
        friends_panel,
        live_presence.clone(),
        live_presence_rev.clone(),
        blocked_users,
        send_failed.clone(),
        live_dm_profile,
    );
    let live_dm_close = live_dm_mode.clone();
    // The "Direct Messages" title bar with its Done button only on a phone, where the DM screen is full screen and needs a way
    // back. On a desktop the server rail stays beside it, and clicking a server leaves the DMs, as in Discord.
    let live_dm_header = ui! {
        view(style = move || {
            let phone = crate::app::mobile::is_phone();
            StyleRules {
                flex_direction: Some(FlexDirection::Row),
                align_items: Some(AlignItems::Center),
                justify_content: Some(JustifyContent::SpaceBetween),
                padding_top: Some(px(if phone { 16.0 } else { 0.0 })),
                padding_bottom: Some(px(if phone { 16.0 } else { 0.0 })),
                padding_left: Some(px(if phone { 16.0 } else { 0.0 })),
                padding_right: Some(px(if phone { 16.0 } else { 0.0 })),
                height: (!phone).then(|| px(0.0)),
                overflow: Some(Overflow::Hidden),
                border_bottom_width: Some(border_width(if phone { 1.0 } else { 0.0 })),
                border_bottom_color: Some(col(BORDER)),
                background: Some(col(BG_MAIN)),
                ..Default::default()
            }
        }) {
            text(style = StyleRules {
                font_size: Some(px(18.0)),
                font_weight: Some(FontWeight::Bold),
                color: Some(col(TEXT)),
                ..Default::default()
            }) { "Direct Messages".to_string() }
            view(style = StyleRules {
                height: Some(px(26.0)),
                padding_left: Some(px(12.0)),
                padding_right: Some(px(12.0)),
                background: Some(col(BG_SIDEBAR)),
                align_items: Some(AlignItems::Center),
                justify_content: Some(JustifyContent::Center),
                ..rounded(6.0)
            }, test_id = "dm-done-pill") {
                text(style = StyleRules {
                    color: Some(col(TEXT)),
                    font_size: Some(px(12.0)),
                    font_weight: Some(FontWeight::SemiBold),
                    ..Default::default()
                }) { "Done".to_string() }
            }
            .on_touch(move |ev| {
                if ev.phase == TouchPhase::Ended {
                    live_dm_close.set(false);
                }
                TouchResponse::CONSUMED
            })
        }
    };
    let live_dm_open_chk = live_dm_mode.clone();
    // On a desktop the DM screen starts after the 72px server rail, so the
    // rail stays on screen and a server tile switches back (as in Discord).
    // A phone shows it full-screen.
    let live_dm_wrap = move || StyleRules {
        position: Some(Position::Absolute),
        left: Some(px(if crate::app::mobile::is_phone() { 0.0 } else { 72.0 })),
        top: Some(px(0.0)),
        right: live_dm_open_chk.get().then(|| px(0.0)),
        bottom: live_dm_open_chk.get().then(|| px(0.0)),
        width: (!live_dm_open_chk.get()).then(|| px(0.0)),
        height: (!live_dm_open_chk.get()).then(|| px(0.0)),
        background: Some(col(theme::OVERLAY)),
        flex_direction: Some(FlexDirection::Column),
        overflow: Some(Overflow::Hidden),
        ..Default::default()
    };
    let live_dm_region = ui! {
        view(style = live_dm_wrap) {
            live_dm_header
            view(style = StyleRules { flex_grow: Some(grow(1.0)), background: Some(col(BG_MAIN)), overflow: Some(Overflow::Hidden), ..Default::default() }) { live_dm_el }
        }
    };


    let section_label_style = section_label();

    // Member profile overlay removed — the mock member profile panel is gone
    // (live profile cards come from user_popups instead).

    // --- Live "Invite People" overlay (real backend) ----------------------
    // The live channel header's `USER_PLUS` action opens this: it mints a
    // REAL invite via `crate::backend::create_invite` against `active_live_server`
    // (the only context with a real backend `server_id`) and shows the resulting
    // code in `InviteLinkDisplay`, whose Copy button now writes the link to the
    // system clipboard. `live_invite_expiry` is the expiry the user picked
    // (index 0/1/2 = 30 min / 1 day / never, per `InviteExpirySelector`); the
    // Create tap converts it to an `expires_at` epoch-seconds `Option` for the
    // backend. The content `switch`es on `live_invite_code` so the view flips
    // from the create form to the link display the moment a code is minted.
    // Same full-screen, paint-last idiom as `moderation_region`; inert outside
    // live mode (no entry point + `active_live_server` is None on a mock server).
    let live_invite_close = live_invite_mode.clone();
    // The header carries the page's own fill so the strip never shows the
    // channel chrome underneath it while the page is open.
    let live_invite_header = ui! {
        view(style = StyleRules {
            flex_direction: Some(FlexDirection::Row),
            align_items: Some(AlignItems::Center),
            justify_content: Some(JustifyContent::SpaceBetween),
            padding_top: Some(px(16.0)),
            padding_bottom: Some(px(16.0)),
            padding_left: Some(px(16.0)),
            padding_right: Some(px(16.0)),
            background: Some(col(BG_MAIN)),
            ..Default::default()
        }, test_id = "live-invite-open") {
            text(style = StyleRules {
                font_size: Some(px(18.0)),
                font_weight: Some(FontWeight::Bold),
                color: Some(col(TEXT)),
                ..Default::default()
            }) { "Invite People".to_string() }
            view(style = StyleRules {
                height: Some(px(26.0)),
                padding_left: Some(px(12.0)),
                padding_right: Some(px(12.0)),
                background: Some(col(BG_SIDEBAR)),
                align_items: Some(AlignItems::Center),
                justify_content: Some(JustifyContent::Center),
                ..rounded(6.0)
            }, test_id = "invite-done") {
                text(style = StyleRules {
                    color: Some(col(TEXT)),
                    font_size: Some(px(12.0)),
                    font_weight: Some(FontWeight::SemiBold),
                    ..Default::default()
                }) { "Done".to_string() }
            }
            .on_touch(move |ev| {
                if ev.phase == TouchPhase::Ended {
                    live_invite_close.set(false);
                }
                TouchResponse::CONSUMED
            })
        }
    };
    let live_invite_open_chk = live_invite_mode.clone();
    let live_invite_wrap = move || StyleRules {
        position: Some(Position::Absolute),
        left: Some(px(0.0)),
        top: Some(px(0.0)),
        width: Some(if live_invite_open_chk.get() { pct(100.0) } else { px(0.0) }),
        height: Some(if live_invite_open_chk.get() { pct(100.0) } else { px(0.0) }),
        background: Some(col(theme::OVERLAY)),
        flex_direction: Some(FlexDirection::Column),
        overflow: Some(Overflow::Hidden),
        ..Default::default()
    };
    // Local expiry picker for this flow (separate from the mock panel's
    // `invite_expiry` signal); the Create tap reads it at submit time.
    let live_invite_expiry = signal(0usize);
    // The "Create" action: read the live server id + chosen expiry, compute the
    // `expires_at` epoch-seconds (`None` = never expires), then spawn the RPC
    // and write the resulting code back to `live_invite_code` (which flips the
    // content view). On rejection, the backend message lands in
    // `active_live_server.get()` is `Option<i64>`; `None` (no live server —
    // shouldn't happen, the entry point only exists in live mode) reports the
    // rejection rather than panicking. The closure captures only `Copy` signal
    // handles (the spawned async block clones the ones it needs to outlive the
    // `Fn`), so the closure itself is `Copy` and can be passed into `ui!` across
    // `switch` re-renders (the same idiom as `on_submit_click`).
    let live_invite_create = move || {
        let sid = match active_live_server.get() {
            Some(s) => s,
            None => {
                live_invite_error.set("No live server selected.".to_string());
                return;
            }
        };
        let exp = live_invite_expiry.get();
        let code = live_invite_code.clone();
        let err = live_invite_error.clone();
        let expires_at: Option<i64> = match exp {
            0 => Some(runtime_shared::time::epoch_millis() / 1000 + 30 * 60),
            1 => Some(runtime_shared::time::epoch_millis() / 1000 + 24 * 60 * 60),
            _ => None,
        };
        runtime_core::spawn_then_in(
            // Anchored on the app shell: the invite code and error live there,
            // and this handler rebuilds the overlay it is inside.
            &crate::app::shell_alive(),
            crate::backend::create_invite(sid, expires_at, None),
            move |invited| {
                match invited {
                    Ok(inv) => code.set(Some(inv.code)),
                    Err(msg) => err.set(msg),
                }
            },
        );
    };
    // The content `switch`es on `(code, error)`: with a code it shows the link;
    // otherwise it shows the create form, plus the backend rejection (if the
    // last Create failed) under it. Keying on both means the view also rebuilds
    // when an error lands (a failed submit sets `error` while `code` stays None).
    let live_invite_content = switch(
        move || (live_invite_code.get(), live_invite_error.get()),
        move |state: &(Option<String>, String)| {
            let (code, err) = (&state.0, state.1.clone());
            if let Some(c) = code {
                let code = c.clone();
                ui! {
                    text(style = section_label_style.clone()) { "Your invite link".to_string() }
                    InviteLinkDisplay(code = code)
                }
            } else {
                // The rejection, shown only while non-empty (a successful
                // Create clears it by setting `code`, which rebuilds the view).
                let err_style = StyleRules {
                    margin_top: Some(px(8.0)),
                    margin_left: Some(px(16.0)),
                    margin_right: Some(px(16.0)),
                    font_size: Some(px(13.0)),
                    color: Some(col(TEXT_MUTED)),
                    ..Default::default()
                };
                let err_el = if err.is_empty() {
                    None
                } else {
                    Some(ui! { text(style = err_style) { err } })
                };
                ui! {
                    InviteExpirySelector(value = live_invite_expiry)
                    if let Some(el) = err_el {
                        el
                    }
                    button(
                        label = "Create invite".to_string(),
                        on_click = live_invite_create,
                        test_id = "live-invite-create",
                        style = StyleRules {
                            height: Some(px(40.0)),
                            margin_top: Some(px(16.0)),
                            margin_left: Some(px(16.0)),
                            margin_right: Some(px(16.0)),
                            background: Some(col(BUTTON)),
                            color: Some(col(TEXT)),
                            font_size: Some(px(15.0)),
                            font_weight: Some(FontWeight::SemiBold),
                            align_items: Some(AlignItems::Center),
                            justify_content: Some(JustifyContent::Center),
                            ..rounded(8.0)
                        },
                    )
                }
            }
        },
    );
    let live_invite_region = ui! {
        view(style = live_invite_wrap) {
            live_invite_header
            view(style = StyleRules { flex_grow: Some(grow(1.0)), background: Some(col(BG_MAIN)), overflow: Some(Overflow::Hidden), ..Default::default() }) {
                scroll_view(style = StyleRules { flex_grow: Some(grow(1.0)), ..Default::default() }) { live_invite_content }
            }
        }
    };

    // Instance Settings: the full-screen admin area (same paint-last
    // idiom) — the panel collapses to zero size while its open flag is off.
    let instance_region: Element = ui! {
        view { crate::instance_settings_panel::InstanceSettingsPanel() }
    };

    OverlaysParts { profile_region, instance_region, notif_region, shortcuts_region, live_dm_region, live_invite_region }
}
