//! `settings_suite` — the full-screen User Settings screen opened by the gear
//! (and by "Profile"), laid out like Discord's: a section sidebar on the left
//! (My Account, Profile, Profile Effects, Appearance, Notifications, Keybinds,
//! then Log Out), the
//! selected section in a centred column, and a close button with "ESC" on the
//! right (Escape closes it too, see `app::popups`).
//!
//! Sections:
//!
//! - **Notifications** — the same three-level picker ("All messages" /
//!   "Mentions only" / "Nothing") the old screen had, now WIRE-D to the
//!   `crate::notify` engine: the level is persisted (localStorage) and read on
//!   every inbound gateway message, and picking a notifying level also requests
//!   the browser `Notification` permission so browser toasts start working.
//! - **Account** — change display name and password, both calling the REAL auth
//!   backend (`crate::auth::rename_handle` / `change_password`); the session
//!   token is preserved, so no re-login is needed.
//! - **Appearance** — an accent-color picker (preset swatches). A true
//!   dark/light theme toggle is not available to the component library in this
//!   pass (`StyleRules` has no theme/filter field), so the accent option is the
//!   shipped fallback per the feature spec. Also the app icon
//!   (`crate::app_icon`).
//!
//! Privacy & Safety, Voice & Video, and Accessibility are deliberate follow-ups
//! (out of scope here).
//!
//! Idioms are the crate's: plain `StyleRules` via `style_helpers::px`/`col`, a
//! reactive `if active.get() == n` per tab that lowers to a `when`, the
//! `view` + `.on_touch` click pattern guarded on `TouchPhase::Ended`,
//! `text_input(value = …, on_change = …)` for the fields, and `button(label = …,
//! on_click = …)` for the actions. `Signal` is `Copy`, so `move` closures
//! capture copies of the same signals and stay `Fn`.

use crate::theme;
use crate::cassette_pair::{CassetteOfferView, ThemeOfferView};
use crate::style_helpers::{col, pct, px, rounded, section_label};
use std::rc::Rc;
use runtime_core::{
    component, icon, signal, switch, ui, AlignItems, Element, FlexDirection, JustifyContent, Position,
    Signal, StyleRules, TouchPhase, TouchResponse,
};


// Small card controls: the chip look the custom theme cards use (the
// settings-row button look at card scale).
// idealyst-lint-disable-next-line prefer-component -- matches the theme_card/icon_card idiom in this file
fn card_control(label: &str, test_id: &'static str, action: &Rc<dyn Fn()>, danger: bool) -> Element {
    let a = action.clone();
    ui! {
        view(style = StyleRules {
            padding_top: Some(px(4.0)),
            padding_bottom: Some(px(4.0)),
            padding_left: Some(px(10.0)),
            padding_right: Some(px(10.0)),
            align_items: Some(AlignItems::Center),
            justify_content: Some(JustifyContent::Center),
            background: Some(col(if danger { theme::DANGER } else { theme::BUTTON_SECONDARY })),
            ..rounded(4.0)
        }, test_id = test_id) {
            text(style = StyleRules { font_size: Some(px(12.0)), color: Some(col(theme::TEXT_STRONG)), ..Default::default() }) {
                label.to_string()
            }
        }
        .on_touch(move |ev| {
            if ev.phase == TouchPhase::Ended {
                a();
            }
            TouchResponse::CONSUMED
        })
    }
}

// Discord dark palette (kept local so the component is self-contained).

// Accent presets (Discord blurple default + a spread for the picker).
const ACCENTS: [&str; 6] = ["#5865f2", "#9b6bff", "#23a559", "#f23f43", "#f0b232", "#eb459e"];

/// The three settings tabs, in order (the tab-bar index keys).
/// Sidebar entries in order: (group heading, or "" to continue the group; label).
const SECTIONS: [(&str, &str); 7] = [
    ("USER SETTINGS", "My Account"),
    ("", "Profile"),
    ("", "Profile Effects"),
    ("APP SETTINGS", "Appearance"),
    ("", "Notifications"),
    ("", "Keybinds"),
    ("", "Voice & Video"),
];

/// The Profile section's index, for openers that land on it.
pub const SECTION_PROFILE: usize = 1;

/// The sidebar row's robot anchor for a section label.
pub(crate) fn nav_id(label: &str) -> &'static str {
    match label {
        "My Account" => "settings-nav-my-account",
        "Profile" => "settings-nav-profile",
        "Profile Effects" => "settings-nav-profile-effects",
        "Appearance" => "settings-nav-appearance",
        "Notifications" => "settings-nav-notifications",
        "Keybinds" => "settings-nav-keybinds",
        "Voice & Video" => "settings-nav-voice-video",
        "Instance Settings" => "settings-nav-instance-settings",
        "Log Out" => "settings-nav-log-out",
        "Overview" => "settings-nav-overview",
        "Roles" => "settings-nav-roles",
        "Members" => "settings-nav-members",
        "Manage Members" => "settings-nav-members",
        "Emoji" => "settings-nav-emoji",
        "Stickers" => "settings-nav-stickers",
        _ => "settings-nav-other",
    }
}

/// Build one radio-style option row (the `notification_settings` shape): a dot
/// glyph (filled when `selected == idx`) and the label; pressing it sets
/// `selected` to `idx`, deselecting the others.
pub(crate) fn option_row(label: &str, idx: u32, selected: Signal<u32>, on_pick: Rc<dyn Fn(u32)>) -> Element {
    ui! {
        view(style = StyleRules {
            position: Some(Position::Relative),
            flex_direction: Some(FlexDirection::Row),
            align_items: Some(AlignItems::Center),
            gap: Some(px(10.0)),
            padding_top: Some(px(10.0)),
            padding_bottom: Some(px(10.0)),
            padding_left: Some(px(12.0)),
            padding_right: Some(px(12.0)),
            background: Some(col(theme::BG_PRIMARY)),
            ..rounded(6.0)
        }) {
            if selected.get() == idx {
                text(style = StyleRules {
                    font_size: Some(px(16.0)),
                    color: Some(col(theme::ACCENT)),
                    ..Default::default()
                }) { "◉".to_string() }
            } else {
                text(style = StyleRules {
                    font_size: Some(px(16.0)),
                    color: Some(col(theme::TEXT_FAINT)),
                    ..Default::default()
                }) { "○".to_string() }
            }
            text(style = StyleRules {
                font_size: Some(px(14.0)),
                color: Some(col(theme::TEXT_NORMAL)),
                ..Default::default()
            }) { label.to_string() }
        }
        .on_touch(move |ev| {
            if ev.phase == TouchPhase::Ended {
                selected.set(idx);
                on_pick(idx);
            }
            TouchResponse::CONSUMED
        })
    }
}

/// One group of related settings rows: a `BG_SECONDARY` card with a small
/// uppercase muted title and 16px rhythm inside; cards stack at 16px gaps.
/// The content column's grid unit for every settings pane.
pub(crate) fn settings_card(title: String, children: Vec<Element>) -> Element {
    let title_el: Element =
        if title.is_empty() {
            ui! { view {} }
        } else {
            ui! { text(style = section_label()) { title } }
        };
    ui! {
        view(style = StyleRules {
            flex_direction: Some(FlexDirection::Column),
            gap: Some(px(16.0)),
            padding_top: Some(px(16.0)),
            padding_bottom: Some(px(16.0)),
            padding_left: Some(px(16.0)),
            padding_right: Some(px(16.0)),
            background: Some(col(theme::BG_SECONDARY)),
            width: Some(pct(100.0)),
            ..rounded(8.0)
        }) {
            { title_el }
            { children }
        }
    }
}

/// The **Notifications** tab: the three-level picker, now wired. Selecting a
/// notifying level (0 or 1) persists it and requests browser permission;
/// selecting "Nothing" (2) just persists.
fn notifications_tab(selected: Signal<u32>) -> Element {
    let sel0 = selected.clone();
    let sel1 = selected.clone();
    let sel2 = selected.clone();

    // On picking a notifying level: persist + request browser permission.
    // Detached: the prompt is the browser's, nothing here reads the answer,
    // and it should still be asked if the tab closes first. "Nothing" just
    // persists (no permission need).
    let on_pick = Rc::new(move |idx: u32| {
        crate::notify::save_mode(idx);
        if idx < crate::notify::NOTHING {
            runtime_core::driver::spawn_detached(async move {
                crate::notify::request_permission().await;
            });
        }
    });

    let all = option_row("All messages", crate::notify::ALL_MESSAGES, sel0, on_pick.clone());
    let mentions = option_row("Mentions only", crate::notify::MENTIONS_ONLY, sel1, on_pick.clone());
    let nothing = option_row("Nothing", crate::notify::NOTHING, sel2, on_pick);

    ui! {
        view(style = StyleRules {
            flex_direction: Some(FlexDirection::Column),
            gap: Some(px(16.0)),
            padding_top: Some(px(16.0)),
            padding_bottom: Some(px(16.0)),
            padding_left: Some(px(16.0)),
            padding_right: Some(px(16.0)),
            ..Default::default()
        }) {
            { crate::settings_suite::settings_card("Message notifications".to_string(), vec![all, mentions, nothing]) }
            text(style = StyleRules {
                font_size: Some(px(12.0)),
                color: Some(col(theme::TEXT_MUTED)),
                ..Default::default()
            }) {
                "A toast appears for matches while the channel is not open; browser notifications fire once you grant permission."
                    .to_string()
            }
        }
    }
}

/// A radio list of audio devices: "System default" and then each device the browser reports. `input` picks microphones or speakers;
/// the saved id is what the choice is kept as. Filled once the browser has listed the devices (blank labels, before microphone
/// permission is given, show as "Microphone 1", "Speaker 2").
fn device_card(title: &str, input: bool, devices: Signal<Vec<(String, String, bool)>>) -> Element {
    let title = title.to_string();
    // A dropdown, as Discord's: the chosen device on one row with a chevron; a click opens the list under it, a pick closes it.
    let open = signal(false);
    ui! {
        switch(
            move || (devices.get(), open.get()),
            move |(all, is_open): &(Vec<(String, String, bool)>, bool)| {
                let list: Vec<(String, String)> = all
                    .iter()
                    .filter(|(id, _, is_in)| *is_in == input && id != "default" && id != "communications")
                    .enumerate()
                    .map(|(n, (id, label, _))| {
                        let name = if label.is_empty() {
                            format!("{} {}", if input { "Microphone" } else { "Speaker" }, n + 1)
                        } else {
                            label.clone()
                        };
                        (id.clone(), name)
                    })
                    .collect();
                let saved = if input { crate::voice_prefs::input_device() } else { crate::voice_prefs::output_device() };
                // 0 is the default; device n is n + 1.
                let at = list.iter().position(|(id, _)| *id == saved).map(|i| i as u32 + 1).unwrap_or(0);
                let chosen = if at == 0 { "System default".to_string() } else { list[at as usize - 1].1.clone() };
                let selected: Signal<u32> = signal(at);
                let ids: Vec<String> = list.iter().map(|(id, _)| id.clone()).collect();
                let on_pick = Rc::new(move |idx: u32| {
                    let id = if idx == 0 { String::new() } else { ids.get(idx as usize - 1).cloned().unwrap_or_default() };
                    if input {
                        crate::voice_prefs::save_input_device(&id);
                    } else {
                        crate::voice_prefs::save_output_device(&id);
                    }
                    crate::backend::apply_audio_devices();
                    selected.set(idx);
                    open.set(false);
                });
                let header = ui! {
                    view(style = StyleRules {
                        flex_direction: Some(FlexDirection::Row),
                        align_items: Some(AlignItems::Center),
                        padding_top: Some(px(10.0)),
                        padding_bottom: Some(px(10.0)),
                        padding_left: Some(px(12.0)),
                        padding_right: Some(px(12.0)),
                        background: Some(col(theme::BG_INPUT)),
                        ..rounded(6.0)
                    }, test_id = if input { "mic-picker" } else { "speaker-picker" }) {
                        text(style = StyleRules { font_size: Some(px(14.0)), color: Some(col(theme::TEXT_NORMAL)), flex_grow: Some(runtime_core::Tokenized::Literal(1.0)), max_lines: Some(1u32), ..Default::default() }) { chosen }
                        icon(if *is_open { icons_lucide::CHEVRON_UP } else { icons_lucide::CHEVRON_DOWN }).color(|| theme::live(theme::TEXT_MUTED)).size(16.0)
                    }
                    .on_touch(move |ev| {
                        if ev.phase == TouchPhase::Ended {
                            open.set(!open.get());
                        }
                        TouchResponse::CONSUMED
                    })
                };
                let mut rows = vec![header];
                if *is_open {
                    rows.push(option_row("System default", 0, selected, on_pick.clone()));
                    for (i, (_, name)) in list.iter().enumerate() {
                        rows.push(option_row(name, i as u32 + 1, selected, on_pick.clone()));
                    }
                }
                crate::settings_suite::settings_card(title.clone(), rows)
            },
        )
    }
}

/// The **Voice & Video** tab: how the microphone is cleaned before it is sent. DeepFilterNet 3 (a neural model, much better on
/// keyboards, fans and voices in the background; fetched once, 8 MB) is the default; the browser's own suppressor and "off" are the
/// alternatives. Applies from the next time you join a call.
fn voice_tab() -> Element {
    // The devices the browser lists, filled in once it has answered.
    let devices: Signal<Vec<(String, String, bool)>> = signal(Vec::new());
    runtime_core::spawn_then_in(&crate::app::shell_alive(), crate::backend::audio_devices(), move |list| devices.set(list));
    let mic_card = device_card("Microphone", true, devices);
    let speaker_card = device_card("Speaker", false, devices);
    let selected: Signal<u32> = signal(crate::voice_prefs::load());
    let on_pick = Rc::new(move |idx: u32| {
        crate::voice_prefs::save(idx);
        selected.set(idx);
    });
    // Screen share defaults: what the "Share your screen" dialog opens on.
    let (h0, f0) = crate::voice_prefs::share_options();
    let height: Signal<u32> = signal(h0);
    let fps: Signal<u32> = signal(f0);
    let pick_height = Rc::new(move |v: u32| { crate::voice_prefs::save_share_height(v); height.set(v); });
    let pick_fps = Rc::new(move |v: u32| { crate::voice_prefs::save_share_fps(v); fps.set(v); });
    let res_rows = vec![
        option_row("720p", 720, height, pick_height.clone()),
        option_row("1080p", 1080, height, pick_height),
    ];
    let fps_rows = vec![
        option_row("15 fps", 15, fps, pick_fps.clone()),
        option_row("30 fps", 30, fps, pick_fps.clone()),
        option_row("60 fps", 60, fps, pick_fps),
    ];
    let neural = option_row("DeepFilterNet 3 (recommended)", crate::voice_prefs::DEEPFILTER, selected, on_pick.clone());
    let browser = option_row("Browser noise suppression", crate::voice_prefs::BROWSER, selected, on_pick.clone());
    let off = option_row("Off", crate::voice_prefs::OFF, selected, on_pick);
    ui! {
        view(style = StyleRules {
            flex_direction: Some(FlexDirection::Column),
            gap: Some(px(16.0)),
            padding_top: Some(px(16.0)),
            padding_bottom: Some(px(16.0)),
            padding_left: Some(px(16.0)),
            padding_right: Some(px(16.0)),
            ..Default::default()
        }, test_id = "voice-settings") {
            { mic_card }
            { speaker_card }
            { crate::settings_suite::settings_card("Background noise reduction".to_string(), vec![neural, browser, off]) }
            { crate::settings_suite::settings_card("Screen share resolution".to_string(), res_rows) }
            { crate::settings_suite::settings_card("Screen share frame rate".to_string(), fps_rows) }
            text(style = StyleRules {
                font_size: Some(px(12.0)),
                color: Some(col(theme::TEXT_MUTED)),
                ..Default::default()
            }) {
                "DeepFilterNet 3 removes keyboards, fans and room noise from your microphone before it is sent (an 8 MB download the first time); it applies from the next call you join. The microphone applies from the next call too; the speaker changes at once (Chrome and Edge). The screen share choices are what the Share your screen dialog opens on; you can still change them there for one share."
                    .to_string()
            }
        }
    }
}

/// One row of the blocked-users list: the user's chip and name, and an
/// Unblock button that removes them from the blocked set.
fn blocked_row(b: &crate::blocks::BlockedUser, blocked: Signal<Vec<crate::blocks::BlockedUser>>, live_rev: Signal<u32>) -> Element {
    let user_id = b.user_id;
    ui! {
        view(style = StyleRules {
            flex_direction: Some(FlexDirection::Row),
            align_items: Some(AlignItems::Center),
            gap: Some(px(10.0)),
            padding_top: Some(px(6.0)),
            padding_bottom: Some(px(6.0)),
            ..Default::default()
        }) {
            { crate::avatar_chip::avatar_chip(b.username.as_str(), theme::ACCENT, 28.0) }
            text(style = StyleRules { flex_grow: Some(runtime_core::Tokenized::Literal(1.0)), font_size: Some(px(14.0)), color: Some(col(theme::TEXT_STRONG)), ..Default::default() }) { b.username.clone() }
            view(style = StyleRules {
                height: Some(px(28.0)),
                padding_left: Some(px(12.0)),
                padding_right: Some(px(12.0)),
                align_items: Some(AlignItems::Center),
                justify_content: Some(JustifyContent::Center),
                background: Some(col(theme::BUTTON_SECONDARY)),
                ..rounded(4.0)
            }) {
                text(style = StyleRules { font_size: Some(px(13.0)), color: Some(col(theme::TEXT_STRONG)), ..Default::default() }) { "Unblock".to_string() }
            }
            .on_touch(move |ev| {
                if ev.phase == TouchPhase::Ended {
                    crate::blocks::set_blocked(user_id, false, blocked, live_rev, || {});
                }
                TouchResponse::CONSUMED
            })
        }
    }
}

/// The **Account** tab: change display name (handle) and password, both against
/// the real auth backend. Local field signals + a shared message line
/// (error red / success green) surface the backend's result inline.
fn account_tab(blocked: Signal<Vec<crate::blocks::BlockedUser>>, live_rev: Signal<u32>) -> Element {
    let name = signal(String::new());
    let cur_pw = signal(String::new());
    let new_pw = signal(String::new());
    let msg = signal(String::new());
    let msg_kind = signal(0u32); // 0 = idle, 1 = error, 2 = ok
    // The result lines are this tab's own signals, so the RPC callbacks are
    // anchored on the tab and dropped if it closes mid-request.
    let alive = runtime_core::ScopeAlive::current();

    // Change display name: spawn the RPC, surface the result inline.
    // A bare `move || {}` closure (its three `Signal` captures are `Copy`, so it
    // is itself `Copy` and satisfies `IntoAction`'s `F: Fn() + 'static` bound).
    // The `ui!` macro's `on_click = <closure>` sugar coerces it to an `Action`.
    // (Not `Rc<dyn Fn()>` — `IntoAction` is not impl'd for `Rc`.)
    let do_name = {
        let name = name.clone();
        let msg = msg.clone();
        let kind = msg_kind.clone();
        let alive = alive.clone();
        move || {
            let handle = name.get();
            if handle.trim().is_empty() {
                msg.set("A display name is required.".to_string());
                kind.set(1);
                return;
            }
            msg.set(String::new());
            runtime_core::spawn_then_in(&alive, async move { crate::auth::rename_handle(&handle).await }, move |result| {
                match result {
                    Ok(new_name) => {
                        msg.set(format!("Display name set to {new_name}."));
                        kind.set(2);
                    }
                    Err(e) => {
                        msg.set(e);
                        kind.set(1);
                    }
                }
            });
        }
    };

    // Change password: the current one is verified server-side before the new
    // one is applied; the session token is preserved.
    let do_pw = {
        let cur = cur_pw.clone();
        let new = new_pw.clone();
        let msg = msg.clone();
        let kind = msg_kind.clone();
        let alive = alive.clone();
        move || {
            let cur_v = cur.get();
            let new_v = new.get();
            if cur_v.trim().is_empty() || new_v.trim().is_empty() {
                msg.set("Current and new password are required.".to_string());
                kind.set(1);
                return;
            }
            msg.set(String::new());
            runtime_core::spawn_then_in(&alive, async move { crate::identity::apply_password_change(&cur_v, &new_v).await }, move |result| {
                match result {
                    Ok(()) => {
                        msg.set("Password changed.".to_string());
                        kind.set(2);
                    }
                    Err(e) => {
                        msg.set(e);
                        kind.set(1);
                    }
                }
            });
        }
    };

    let on_name_change = {
        let name = name.clone();
        move |s: String| name.set(s)
    };
    let on_cur_change = {
        let cur = cur_pw.clone();
        move |s: String| cur.set(s)
    };
    let on_new_change = {
        let new = new_pw.clone();
        move |s: String| new.set(s)
    };

    // `borderless_input()` zeroes the four border widths so the `<input>`
    // UA-default bevel (the light 3D bottom/right edge) doesn't leak as a
    // partial stroke — the same idiom every other `text_input` in the app uses.
    let input_style = StyleRules {
        font_size: Some(px(14.0)),
        ..crate::style_helpers::text_field_style()
    };

    let render_blocked_list =
        move |list: &Vec<crate::blocks::BlockedUser>| -> Element {
            if list.is_empty() {
                return ui! {
                    text(style = StyleRules { font_size: Some(px(13.0)), color: Some(col(theme::TEXT_MUTED)), ..Default::default() }) {
                        "You haven't blocked anyone.".to_string()
                    }
                };
            }
            ui! {
                view(style = StyleRules { flex_direction: Some(FlexDirection::Column), ..Default::default() }) {
                    for b in list.iter(), key = b.user_id {
                        { blocked_row(b, blocked, live_rev) }
                    }
                }
            }
        };
    let blocked_list = ui! {
        match blocked.get() {
            list => {{ (render_blocked_list)(&list) }},
        }
    };

    let name_field = ui! {
        text_input(
            value = name.clone(),
            on_change = on_name_change,
            placeholder = "New display name",
            style = input_style.clone(),
            test_id = "settings-name-input",
        )
    };
    let name_save = ui! {
        button(
            label = "Save name".to_string(),
            on_click = do_name,
            style = crate::styles::ButtonBox().kind(crate::styles::ButtonBoxKind::Primary)
        )
    };
    let pw_cur_field = ui! {
        text_input(
            value = cur_pw.clone(),
            on_change = on_cur_change,
            placeholder = "Current password",
            test_id = "settings-pw-current",
            style = input_style.clone(),
        )
    };
    let pw_new_field = ui! {
        text_input(
            value = new_pw.clone(),
            on_change = on_new_change,
            placeholder = "New password",
            test_id = "settings-pw-new",
            style = input_style.clone(),
        )
    };
    let pw_save = ui! {
        button(
            label = "Update password".to_string(),
            on_click = do_pw,
            test_id = "settings-pw-save",
            style = crate::styles::ButtonBox().kind(crate::styles::ButtonBoxKind::Primary)
        )
    };
    let logout_btn = ui! {
        button(
            label = "Log out of all devices".to_string(),
            on_click = move || crate::identity::request_logout_everywhere(),
            test_id = "logout-everywhere",
            style = crate::styles::ButtonBox().kind(crate::styles::ButtonBoxKind::DestructiveConfirm)
        )
    };
    let sessions_note = ui! {
        text(style = StyleRules {
            font_size: Some(px(13.0)),
            color: Some(col(theme::TEXT_MUTED)),
            ..Default::default()
        }) { "Signs this account out everywhere it is logged in, including here.".to_string() }
    };
    // Buttons sit at the right at their own width (as Discord's), not stretched across the card.
    let right = |b: Element| -> Element {
        ui! { view(style = StyleRules { flex_direction: Some(FlexDirection::Row), justify_content: Some(JustifyContent::FlexEnd), ..Default::default() }) { { b } } }
    };
    // The profile card at the top: the avatar, the display name and the @handle.
    let me = crate::auth::current_username();
    let shown = crate::auth::shown_name(&me);
    let profile_card = ui! {
        view(style = StyleRules {
            flex_direction: Some(FlexDirection::Row),
            align_items: Some(AlignItems::Center),
            gap: Some(px(16.0)),
            padding_top: Some(px(16.0)),
            padding_bottom: Some(px(16.0)),
            padding_left: Some(px(16.0)),
            padding_right: Some(px(16.0)),
            background: Some(col(theme::BG_TERTIARY)),
            ..rounded(8.0)
        }, test_id = "account-profile-card") {
            { crate::avatar_chip::avatar_chip(shown.as_str(), theme::ACCENT, 72.0) }
            view(style = StyleRules { flex_direction: Some(FlexDirection::Column), gap: Some(px(2.0)), ..Default::default() }) {
                text(style = StyleRules { font_size: Some(px(20.0)), font_weight: Some(runtime_core::FontWeight::Bold), color: Some(col(theme::TEXT_STRONG)), ..Default::default() }) { shown.clone() }
                text(style = StyleRules { font_size: Some(px(14.0)), color: Some(col(theme::TEXT_MUTED)), ..Default::default() }) { format!("@{me}") }
            }
        }
    };
    let name_card = settings_card("Display name".to_string(), vec![name_field, right(name_save)]);
    let pw_card = settings_card("Change password".to_string(), vec![pw_cur_field, pw_new_field, right(pw_save)]);
    let blocked_card = settings_card("Blocked users".to_string(), vec![blocked_list]);
    let sessions_card = settings_card("Sessions".to_string(), vec![sessions_note, right(logout_btn)]);

    ui! {
        view(style = StyleRules {
            flex_direction: Some(FlexDirection::Column),
            gap: Some(px(16.0)),
            padding_top: Some(px(16.0)),
            padding_bottom: Some(px(16.0)),
            padding_left: Some(px(16.0)),
            padding_right: Some(px(16.0)),
            ..Default::default()
        }) {
            { profile_card }
            { name_card }
            { pw_card }
            // ── Shared result line ── (reactive: reads `msg`/`msg_kind`)
            if !msg.get().is_empty() {
                if msg_kind.get() == 2 {
                    text(style = StyleRules {
                        font_size: Some(px(13.0)),
                        color: Some(col(theme::SUCCESS)),
                        ..Default::default()
                    }) { move || msg.get().to_string() }
                } else {
                    text(style = StyleRules {
                        font_size: Some(px(13.0)),
                        color: Some(col(theme::DANGER)),
                        ..Default::default()
                    }) { move || msg.get().to_string() }
                }
            }
            { blocked_card }
            { sessions_card }
        }
    }
}

/// One accent swatch: a rounded `view` filled with `hex`, with a ring on it
/// while it is the selected accent. `hex` is `&'static str` (Copy), so BOTH the
/// reactive `style` closure and the `on_touch` handler can capture a copy
/// without a double-move (the non-Copy-`String` form that would move it twice).
fn accent_swatch(
    hex: &'static str,
    accent: Signal<String>,
    on_pick: Rc<dyn Fn(String)>,
) -> Element {
    ui! {
        view(style = move || {
            let on = accent.get() == hex;
            StyleRules {
                width: Some(px(34.0)),
                height: Some(px(34.0)),
                background: Some(theme::fixed(hex)),
                border_top_width: Some(runtime_core::Tokenized::Literal(if on { 3.0 } else { 1.0 })),
                border_right_width: Some(runtime_core::Tokenized::Literal(if on { 3.0 } else { 1.0 })),
                border_bottom_width: Some(runtime_core::Tokenized::Literal(if on { 3.0 } else { 1.0 })),
                border_left_width: Some(runtime_core::Tokenized::Literal(if on { 3.0 } else { 1.0 })),
                border_top_color: Some(col(if on { theme::TEXT_STRONG } else { theme::TEXT_FAINT })),
                border_right_color: Some(col(if on { theme::TEXT_STRONG } else { theme::TEXT_FAINT })),
                border_bottom_color: Some(col(if on { theme::TEXT_STRONG } else { theme::TEXT_FAINT })),
                border_left_color: Some(col(if on { theme::TEXT_STRONG } else { theme::TEXT_FAINT })),
                ..rounded(8.0)
            }
        })
        .on_touch(move |ev| {
            if ev.phase == TouchPhase::Ended {
                on_pick(hex.to_string());
            }
            TouchResponse::CONSUMED
        })
    }
}

/// The **Appearance** tab: an accent-color picker. Tapping a swatch sets the
/// shared `accent` signal (owned by `UserSettings`) and persists it. A true
/// dark/light toggle is not supported by the component library yet.
/// One theme choice: a small preview of the theme's own colours (always
/// shown in that theme, whatever is active) and its name; the active one
/// has an accent outline.
fn theme_card(name: theme::ThemeName, active: Signal<theme::ThemeName>, custom_active: Signal<Option<String>>, on_pick: Rc<dyn Fn(theme::ThemeName)>, open_editor: &Rc<dyn Fn(String, String, Vec<String>, bool)>) -> Element {
    let test_id: &'static str = match name {
        theme::ThemeName::Dark => "theme-card-dark",
        theme::ThemeName::Light => "theme-card-light",
        theme::ThemeName::Purple => "theme-card-purple",
        theme::ThemeName::Sunset => "theme-card-sunset",
        theme::ThemeName::Miami => "theme-card-miami",
        theme::ThemeName::Memphis => "theme-card-memphis",
        theme::ThemeName::Bubblegum => "theme-card-bubblegum",
        theme::ThemeName::GameBoy => "theme-card-gameboy",
        theme::ThemeName::Win95 => "theme-card-win95",
        theme::ThemeName::Vhs => "theme-card-vhs",
        theme::ThemeName::Blockbuster => "theme-card-blockbuster",
    };
    let bar = |w: f32, c: &str| ui! {
        view(style = StyleRules {
            width: Some(px(w)),
            height: Some(px(6.0)),
            background: Some(theme::fixed(c)),
            ..rounded(3.0)
        }) {}
    };
    let preview = ui! {
        view(style = StyleRules {
            width: Some(px(132.0)),
            height: Some(px(84.0)),
            flex_direction: Some(FlexDirection::Row),
            background: Some(theme::fixed(name.value(theme::BG_PRIMARY))),
            overflow: Some(runtime_core::Overflow::Hidden),
            ..rounded(6.0)
        }) {
            view(style = StyleRules { width: Some(px(14.0)), background: Some(theme::fixed(name.value(theme::BG_TERTIARY))), ..Default::default() }) {}
            view(style = StyleRules { width: Some(px(30.0)), background: Some(theme::fixed(name.value(theme::BG_SECONDARY))), ..Default::default() }) {}
            view(style = StyleRules {
                flex_grow: Some(runtime_core::Tokenized::Literal(1.0)),
                flex_direction: Some(FlexDirection::Column),
                gap: Some(px(7.0)),
                padding_top: Some(px(12.0)),
                padding_left: Some(px(8.0)),
                ..Default::default()
            }) {
                { bar(52.0, name.value(theme::TEXT_STRONG)) }
                { bar(70.0, name.value(theme::TEXT_MUTED)) }
                { bar(40.0, name.value(theme::ACCENT)) }
            }
        }
    };
    // Copy: this theme's palette as export JSON on the system clipboard.
    // Detached (the write's result is not read by the screen), the same
    // idiom as the message menu's "Copy text".
    let copy: Rc<dyn Fn()> = Rc::new(move || {
        let json = crate::theme_io::export_json(
            name.key(),
            crate::theme_io::builtin_base(name),
            &crate::theme_io::builtin_colors(name),
        );
        runtime_core::driver::spawn_detached(async move {
            let _ = clipboard::set_text(&json).await;
        });
    });
    let copy_chip = card_control("Copy", "theme-copy", &copy, false);
    // Customise: open the editor from a copy of this theme's palette.
    let customise: Rc<dyn Fn()> = {
        let label = name.label().to_string();
        let oe = open_editor.clone();
        Rc::new(move || {
            oe(label.clone(), crate::theme_io::builtin_base(name).to_string(), crate::theme_io::builtin_colors(name), false);
        })
    };
    let customise_chip = card_control("Customise", "theme-customise", &customise, false);
    ui! {
        view(style = StyleRules {
            flex_direction: Some(FlexDirection::Column),
            align_items: Some(AlignItems::Center),
            gap: Some(px(8.0)),
            ..Default::default()
        }, test_id = test_id) {
            view(style = move || {
                let on = active.get() == name && custom_active.get().is_none();
                let w = runtime_core::Tokenized::Literal(2.0);
                let c = col(if on { theme::ACCENT } else { theme::DIVIDER });
                StyleRules {
                    padding_top: Some(px(3.0)),
                    padding_bottom: Some(px(3.0)),
                    padding_left: Some(px(3.0)),
                    padding_right: Some(px(3.0)),
                    border_top_width: Some(w.clone()),
                    border_right_width: Some(w.clone()),
                    border_bottom_width: Some(w.clone()),
                    border_left_width: Some(w),
                    border_top_color: Some(c.clone()),
                    border_right_color: Some(c.clone()),
                    border_bottom_color: Some(c.clone()),
                    border_left_color: Some(c),
                    ..rounded(9.0)
                }
            }) { preview }
            text(style = StyleRules { font_size: Some(px(14.0)), color: Some(col(theme::TEXT_NORMAL)), ..Default::default() }) {
                name.label().to_string()
            }
            // Copy and Customise only under the chosen theme: on every card they crowded the grid.
            view(style = move || {
                let on = active.get() == name && custom_active.get().is_none();
                StyleRules {
                    flex_direction: Some(FlexDirection::Row),
                    gap: Some(px(6.0)),
                    height: (!on).then(|| px(0.0)),
                    overflow: Some(runtime_core::Overflow::Hidden),
                    ..Default::default()
                }
            }) {
                { copy_chip }
                { customise_chip }
            }
        }
        .on_touch(move |ev| {
            if ev.phase == TouchPhase::Ended {
                on_pick(name);
            }
            TouchResponse::CONSUMED
        })
    }
}

/// The pick/refresh wiring shared by the custom theme cards: the cards' own
/// signals (Copy), the shared handlers (`Rc<dyn Fn(T)>`) and the tab's scope
/// for the RPC callbacks.
struct CustomCardCx {
    custom_active: Signal<Option<String>>,
    customs: Signal<Vec<crate::backend::CustomTheme>>,
    on_pick: Rc<dyn Fn(crate::backend::CustomTheme)>,
    on_theme: Rc<dyn Fn(theme::ThemeName)>,
    alive: runtime_core::ScopeAlive,
    open_editor: Rc<dyn Fn(String, String, Vec<String>, bool)>,
}

/// One custom theme choice: its name and a few colour swatches from its
/// palette; the active one has an accent outline. Each card carries small
/// Rename and Delete controls: Rename is an inline text edit (the settings
/// name-field look), Delete an inline confirm (the delete-channel-modal look
/// at card scale). No cassette is ever offered for a custom theme.
// idealyst-lint-disable-next-line prefer-component -- matches the theme_card/icon_card idiom in this file
/// One custom theme choice: its name and a few colour swatches from its
/// palette; the active one has an accent outline. Each card carries small
/// Rename and Delete controls: Rename is an inline text edit (the settings
/// name-field look), Delete an inline confirm (the delete-channel-modal look
/// at card scale). No cassette is ever offered for a custom theme.
// idealyst-lint-disable-next-line prefer-component -- matches the theme_card/icon_card idiom in this file
pub(crate) fn card_error_line(e: &str) -> Element {
    if e.is_empty() {
        return ui! { view(style = StyleRules { ..Default::default() }) {} };
    }
    ui! {
        text(style = StyleRules { font_size: Some(px(12.0)), color: Some(col(theme::DANGER)), ..Default::default() }) {
            e.to_string()
        }
    }
}

// idealyst-lint-disable-next-line prefer-component -- matches the theme_card/icon_card idiom in this file
fn custom_theme_card(
    t: crate::backend::CustomTheme,
    cx: &CustomCardCx,
) -> Element {
    // Copy the shared handlers and the card data into locals so the render
    // closures below stay 'static and each consumer site gets its own copy
    // (Elements are not Copy, and an Fn closure cannot move a capture out).
    let on_pick = cx.on_pick.clone();
    let on_theme = cx.on_theme.clone();
    let open_editor = cx.open_editor.clone();
    let al0 = cx.alive.clone();
    let al1 = al0.clone();
    let ca = cx.custom_active;
    let customs = cx.customs;
    // This card's state: the edit and confirm flags, the draft name, the
    // inline refusal line and the in-flight flag. A successful call refreshes
    // the cards by re-reading the list, as the delete modal re-fetches.
    let editing: Signal<bool> = signal(false);
    let confirming: Signal<bool> = signal(false);
    let draft: Signal<String> = signal(String::new());
    let err: Signal<String> = signal(String::new());
    let busy: Signal<bool> = signal(false);
    let input_style = StyleRules {
        font_size: Some(px(13.0)),
        ..crate::style_helpers::text_field_style()
    };

    // Rename: the name is gated by the server validator (`name_ok`) before the
    // call, and the server's refusal sentence is shown inline on a clash. When
    // the renamed theme is the active one, its stored selection follows the
    // new name.
    let rename: Rc<dyn Fn()> = {
        let n = t.name.clone();
        Rc::new(move || {
            let to = draft.get();
            if !discord_server::custom_themes::name_ok(&to) {
                err.set("a theme name is 2-32 letters, digits, underscores, dashes or spaces".to_string());
                return;
            }
            busy.set(true);
            let al = al0.clone();
            let nn = n.clone();
            runtime_core::spawn_then_in(&al, async move {
                let done = crate::backend::rename_custom_theme(nn, to).await;
                let list = if done.is_ok() { crate::backend::list_custom_themes().await.ok() } else { None };
                (done, list)
            }, move |(done, list)| {
                match done {
                    Ok(renamed) => {
                        if let Some(list) = list { customs.set(list); }
                        if ca.get().as_deref() == Some(renamed.name.as_str()) {
                            crate::notify::save_custom_choice(&renamed.name, &renamed.base, &renamed.colors);
                            ca.set(Some(renamed.name.clone()));
                        }
                        err.set(String::new());
                    }
                    Err(msg) => err.set(msg),
                }
                busy.set(false);
            });
        })
    };

    // Delete: confirm first. If the deleted theme was the active one, the app
    // switches to Dark, which persists that pick and drops the custom choice.
    let confirm_delete: Rc<dyn Fn()> = {
        let n = t.name.clone();
        let theme_handler = on_theme.clone();
        Rc::new(move || {
            let was_active = ca.get().as_deref() == Some(n.as_str());
            busy.set(true);
            let al = al1.clone();
            let nn = n.clone();
            let th = theme_handler.clone();
            runtime_core::spawn_then_in(&al, async move {
                let done = crate::backend::delete_custom_theme(nn).await;
                let list = if done.is_ok() { crate::backend::list_custom_themes().await.ok() } else { None };
                (done, list)
            }, move |(done, list)| {
                match done {
                    Ok(()) => {
                        if let Some(list) = list { customs.set(list); }
                        err.set(String::new());
                        confirming.set(false);
                        if was_active {
                            th(theme::ThemeName::Dark);
                        }
                    }
                    Err(msg) => err.set(msg),
                }
                busy.set(false);
            });
        })
    };

    // Copy: this theme's palette as export JSON on the system clipboard.
    // Detached (the write's result is not read by the screen), the same
    // idiom as the message menu's "Copy text".
    let copy: Rc<dyn Fn()> = {
        let card = t.clone();
        Rc::new(move || {
            let json = crate::theme_io::export_json(&card.name, &card.base, &card.colors);
            runtime_core::driver::spawn_detached(async move {
                let _ = clipboard::set_text(&json).await;
            });
        })
    };

    // Opening a form seeds its state; closing clears it.
    let open_rename: Rc<dyn Fn()> = {
        let n = t.name.clone();
        Rc::new(move || {
            err.set(String::new());
            confirming.set(false);
            draft.set(n.clone());
            editing.set(true);
        })
    };
    let open_delete: Rc<dyn Fn()> = Rc::new(move || {
        err.set(String::new());
        editing.set(false);
        confirming.set(true);
    });
    let close_forms: Rc<dyn Fn()> = Rc::new(move || {
        err.set(String::new());
        editing.set(false);
        confirming.set(false);
    });

    // The Rename form: the name field and Save/Cancel, the small settings-row
    // button look.
    let render_rename: Rc<dyn Fn(&str) -> Element> = {
        let close = close_forms.clone();
        Rc::new(move |e: &str| {
            let field = ui! {
                text_input(
                    value = draft.clone(),
                    on_change = move |v: String| draft.set(v),
                    placeholder = "New name",
                    style = input_style.clone(),
                    test_id = "custom-theme-rename-input",
                )
            };
            let r = rename.clone();
            let c = close.clone();
            let save = ui! { button(label = "Save".to_string(), disabled = move || busy.get(), on_click = move || r(), test_id = "custom-theme-rename-save", style = crate::styles::ButtonBox().kind(crate::styles::ButtonBoxKind::Primary)) };
            let cancel = ui! { button(label = "Cancel".to_string(), on_click = move || c(), test_id = "custom-theme-rename-cancel", style = crate::styles::ButtonBox().kind(crate::styles::ButtonBoxKind::Secondary)) };
            ui! {
                view(style = StyleRules { flex_direction: Some(FlexDirection::Column), gap: Some(px(6.0)), ..Default::default() }) {
                    { field }
                    ui! { view(style = StyleRules { flex_direction: Some(FlexDirection::Row), gap: Some(px(6.0)), ..Default::default() }) {
                        { save }
                        { cancel }
                    } }
                    { card_error_line(e) }
                }
            }
        })
    };

    // The Delete confirm: the question and Confirm/Cancel.
    let render_confirm: Rc<dyn Fn(&str) -> Element> = {
        let card = t.clone();
        let close = close_forms.clone();
        Rc::new(move |e: &str| {
            let d = confirm_delete.clone();
            let c = close.clone();
            let confirm = ui! { button(label = "Confirm".to_string(), disabled = move || busy.get(), on_click = move || d(), test_id = "custom-theme-delete-confirm", style = crate::styles::ButtonBox().kind(crate::styles::ButtonBoxKind::Destructive)) };
            let cancel = ui! { button(label = "Cancel".to_string(), on_click = move || c(), test_id = "custom-theme-delete-cancel", style = crate::styles::ButtonBox().kind(crate::styles::ButtonBoxKind::Secondary)) };
            ui! {
                view(style = StyleRules { flex_direction: Some(FlexDirection::Column), gap: Some(px(6.0)), ..Default::default() }) {
                    text(style = StyleRules { font_size: Some(px(13.0)), color: Some(col(theme::TEXT_MUTED)), ..Default::default() }) {
                        format!("Delete theme \"{}\"?", card.name.clone())
                    }
                    ui! { view(style = StyleRules { flex_direction: Some(FlexDirection::Row), gap: Some(px(6.0)), ..Default::default() }) {
                        { confirm }
                        { cancel }
                    } }
                    { card_error_line(e) }
                }
            }
        })
    };

    // Customise: open the editor from a copy of this theme's palette,
    // keeping its own name so Save replaces it.
    let customise: Rc<dyn Fn()> = {
        let card = t.clone();
        let oe = open_editor.clone();
        Rc::new(move || {
            oe(card.name.clone(), card.base.clone(), card.colors.clone(), true);
        })
    };

    // The card as it reads normally: swatches, the name and the controls.
    let render_plain: Rc<dyn Fn(&str) -> Element> = {
        let open_r = open_rename.clone();
        let open_d = open_delete.clone();
        let cust = customise.clone();
        Rc::new(move |e: &str| {
            let name = t.name.clone();
            let name_style = name.clone();
            let picked = t.clone();
            let pick = on_pick.clone();
            let swatch = |c: String| ui! {
                view(style = StyleRules {
                    width: Some(px(22.0)),
                    height: Some(px(22.0)),
                    background: Some(theme::fixed(&c)),
                    ..rounded(4.0)
                }) {}
            };
            let idx = theme::role_index(theme::BG_PRIMARY).unwrap();
            let swatches: Vec<Element> = [idx, idx + 1, theme::role_index(theme::TEXT_NORMAL).unwrap(), theme::role_index(theme::ACCENT).unwrap()]
                .iter()
                .map(|i| swatch(picked.colors[*i].clone()))
                .collect();
            let control = |label: &str, tid: &'static str, action: &Rc<dyn Fn()>, danger: bool| {
                let a = action.clone();
                ui! {
                    view(style = StyleRules {
                        padding_top: Some(px(4.0)),
                        padding_bottom: Some(px(4.0)),
                        padding_left: Some(px(10.0)),
                        padding_right: Some(px(10.0)),
                        align_items: Some(AlignItems::Center),
                        justify_content: Some(JustifyContent::Center),
                        background: Some(col(if danger { theme::DANGER } else { theme::BUTTON_SECONDARY })),
                        ..rounded(4.0)
                    }, test_id = tid) {
                        text(style = StyleRules { font_size: Some(px(12.0)), color: Some(col(theme::TEXT_STRONG)), ..Default::default() }) {
                            label.to_string()
                        }
                    }
                    .on_touch(move |ev| {
                        if ev.phase == TouchPhase::Ended {
                            a();
                        }
                        TouchResponse::CONSUMED
                    })
                }
            };
            ui! {
                view(style = StyleRules { flex_direction: Some(FlexDirection::Column), gap: Some(px(6.0)), ..Default::default() }) {
                    view(style = move || {
                        let on = ca.get().as_deref() == Some(name_style.as_str());
                        let w = runtime_core::Tokenized::Literal(2.0);
                        let c = col(if on { theme::ACCENT } else { theme::DIVIDER });
                        StyleRules {
                            padding_top: Some(px(3.0)),
                            padding_bottom: Some(px(3.0)),
                            padding_left: Some(px(3.0)),
                            padding_right: Some(px(3.0)),
                            border_top_width: Some(w.clone()),
                            border_right_width: Some(w.clone()),
                            border_bottom_width: Some(w.clone()),
                            border_left_width: Some(w),
                            border_top_color: Some(c.clone()),
                            border_right_color: Some(c.clone()),
                            border_bottom_color: Some(c.clone()),
                            border_left_color: Some(c),
                            ..rounded(9.0)
                        }
                    }) {
                        ui! { view(style = StyleRules {
                            flex_direction: Some(FlexDirection::Row),
                            gap: Some(px(4.0)),
                            ..Default::default()
                        }) { swatches } }
                    }
                    text(style = StyleRules { font_size: Some(px(14.0)), color: Some(col(theme::TEXT_NORMAL)), ..Default::default() }) {
                        name.clone()
                    }
                    ui! { view(style = StyleRules { flex_direction: Some(FlexDirection::Row), gap: Some(px(6.0)), ..Default::default() }) {
                        { control("Copy", "theme-copy", &copy, false) }
                        { control("Customise", "theme-customise", &cust, false) }
                        { control("Rename", "custom-theme-rename", &open_r, false) }
                        { control("Delete", "custom-theme-delete", &open_d, true) }
                    } }
                    { card_error_line(e) }
                }
                .on_touch(move |ev| {
                    if ev.phase == TouchPhase::Ended {
                        pick(picked.clone());
                    }
                    TouchResponse::CONSUMED
                })
            }
        })
    };

    // The card body is a reactive switch: the rename form, the delete confirm,
    // or the plain card with its two controls.
    ui! {
        view(style = StyleRules { flex_direction: Some(FlexDirection::Column), gap: Some(px(8.0)), ..Default::default() }, test_id = "custom-theme-card") {
            match (editing.get(), confirming.get(), err.get().clone()) {
                key => {{
                    let (edit, confirm, e) = (key.0, key.1, &key.2);
                    if edit {
                        render_rename(e)
                    } else if confirm {
                        render_confirm(e)
                    } else {
                        render_plain(e)
                    }
                }},
            }
        }
    }
}

/// One app icon choice: the cassette and its name; the active one has an
/// accent outline.
fn icon_card(icon: crate::app_icon::AppIcon, active: Signal<crate::app_icon::AppIcon>, on_pick: Rc<dyn Fn(crate::app_icon::AppIcon)>) -> Element {
    let test_id: &'static str = match icon {
        crate::app_icon::AppIcon::Sunset => "icon-card-sunset",
        crate::app_icon::AppIcon::Memphis => "icon-card-memphis",
        crate::app_icon::AppIcon::Miami => "icon-card-miami",
        crate::app_icon::AppIcon::Bubblegum => "icon-card-bubblegum",
        crate::app_icon::AppIcon::Classic => "icon-card-classic",
    };
    let img = ui! {
        image(
            src = icon.data_url(),
            alt = format!("{} app icon", icon.label()),
            style = StyleRules {
                width: Some(px(56.0)),
                height: Some(px(56.0)),
                ..Default::default()
            },
        )
    };
    ui! {
        view(style = StyleRules {
            flex_direction: Some(FlexDirection::Column),
            align_items: Some(AlignItems::Center),
            gap: Some(px(6.0)),
            ..Default::default()
        }, test_id = test_id) {
            view(style = move || {
                let on = active.get() == icon;
                let w = runtime_core::Tokenized::Literal(2.0);
                let c = col(if on { theme::ACCENT } else { theme::DIVIDER });
                StyleRules {
                    padding_top: Some(px(6.0)),
                    padding_bottom: Some(px(6.0)),
                    padding_left: Some(px(6.0)),
                    padding_right: Some(px(6.0)),
                    border_top_width: Some(w.clone()),
                    border_right_width: Some(w.clone()),
                    border_bottom_width: Some(w.clone()),
                    border_left_width: Some(w),
                    border_top_color: Some(c.clone()),
                    border_right_color: Some(c.clone()),
                    border_bottom_color: Some(c.clone()),
                    border_left_color: Some(c),
                    ..rounded(10.0)
                }
            }) { img }
            text(style = StyleRules { font_size: Some(px(13.0)), color: Some(col(theme::TEXT_NORMAL)), ..Default::default() }) {
                icon.label().to_string()
            }
        }
        .on_touch(move |ev| {
            if ev.phase == TouchPhase::Ended {
                active.set(icon);
                on_pick(icon);
            }
            TouchResponse::CONSUMED
        })
    }
}

fn appearance_tab(accent: Signal<String>) -> Element {
    // The theme: picking one saves it, recolours the app and brings the
    // theme's own accent back.
    let active = signal(theme::current());
    // The custom theme picked (its name), seeded from storage so a reload
    // opens with it active. A built-in card shows active only when no custom
    // theme is picked.
    let custom_active: Signal<Option<String>> = signal(crate::notify::load_custom_choice().map(|c| c.name));
    // The person's saved custom themes, loaded once like the other tabs load
    // their data; nothing shows while loading or on error.
    let customs: Signal<Vec<crate::backend::CustomTheme>> = signal(Vec::new());
    let alive = runtime_core::ScopeAlive::current();
    let al_import = alive.clone();
    {
        runtime_core::spawn_then_in(&alive, crate::backend::list_custom_themes(), move |result| {
            if let Ok(list) = result {
                customs.set(list);
            }
        });
    }
    // Pairing: picking a theme whose matching cassette is not the active
    // icon offers the cassette ("Switch icon" / "No thanks"), and picking an
    // icon whose theme is not the active one offers the theme. A dismissed
    // pair is remembered per account on the storage SDK and never offers
    // again; pairs with no partner (Game Boy…, Classic) never arm either.
    let icon = signal(crate::app_icon::current());
    let offer_icon: Signal<Option<crate::app_icon::AppIcon>> = signal(None);
    let offer_theme: Signal<Option<crate::theme::ThemeName>> = signal(None);
    let on_theme: Rc<dyn Fn(theme::ThemeName)> = Rc::new(move |name: theme::ThemeName| {
        active.set(name);
        custom_active.set(None);
        crate::notify::save_theme(name);
        theme::set_theme_name(name);
        accent.set(name.value(theme::ACCENT).to_string());
        offer_theme.set(None);
        offer_icon.set(match crate::cassette_pair::cassette_for(name) {
            Some(c) if icon.get() != c && !crate::cassette_pair::dismissed(name.key()) => Some(c),
            _ => None,
        });
    });
    // A custom card applies its palette, marks it active, and sets the accent
    // to the palette's own accent; it never offers a cassette.
    let accent_c = accent.clone();
    let custom_c = custom_active.clone();
    let on_custom: Rc<dyn Fn(crate::backend::CustomTheme)> = Rc::new(move |t: crate::backend::CustomTheme| {
        if !theme::set_custom(&t.base, &t.colors) {
            return;
        }
        custom_c.set(Some(t.name.clone()));
        crate::notify::save_custom_choice(&t.name, &t.base, &t.colors);
        accent_c.set(t.colors[theme::role_index(theme::ACCENT).unwrap()].clone());
    });
    // The editor's Customise wiring, shared by every card: open from a copy,
    // live-apply, Save through the seam, Cancel restores the open-time theme.
    let ex = crate::theme_editor::build_editor_cx(active, custom_active, customs, alive.clone(), on_custom.clone(), on_theme.clone());
    // The custom cards share this wiring: the active name, the card list to
    // refresh, the pick handler, the theme handler (a deleted active card
    // switches the app to Dark) and the tab's scope for their RPC callbacks.
    let cx = CustomCardCx {
        custom_active,
        customs,
        on_pick: on_custom.clone(),
        on_theme: on_theme.clone(),
        alive: alive.clone(),
        open_editor: ex.open_editor.clone(),
    };
    let theme_cards: Vec<Element> = theme::ThemeName::ALL.iter().map(|t| theme_card(*t, active, custom_active, on_theme.clone(), &ex.open_editor)).collect();

    // Import theme: a paste box, live-validated by `theme_io::import_json`
    // (the error sentence under the box, warnings listed but never blocking),
    // and Save through the seam, which refreshes the cards and applies the
    // new theme. The look is the small settings modal (the create-channel
    // card). No file picker: paste only.
    let import_open: Signal<bool> = signal(false);
    let import_text: Signal<String> = signal(String::new());
    let import_err: Signal<String> = signal(String::new());
    let import_warns: Signal<Vec<String>> = signal(Vec::new());
    let import_busy: Signal<bool> = signal(false);
    let import_customs = customs;
    let open_import: Rc<dyn Fn()> = Rc::new(move || {
        import_err.set(String::new());
        import_warns.set(Vec::new());
        import_open.set(true);
    });
    let validate_import: Rc<dyn Fn(String)> = Rc::new(move |v: String| {
        import_text.set(v.clone());
        match crate::theme_io::import_json(&v) {
            Ok(imported) => {
                import_err.set(String::new());
                import_warns.set(imported.warnings);
            }
            Err(e) => {
                import_err.set(e);
                import_warns.set(Vec::new());
            }
        }
    });
    // Save: validate again at click, then the RPC in the future and every
    // signal write in the callback; a success refreshes the cards and applies
    // the saved theme through the same handler the custom cards use.
    let save_import: Rc<dyn Fn()> = {
        let al = al_import.clone();
        let apply = on_custom.clone();
        Rc::new(move || {
            if import_busy.get() {
                return;
            }
            let parsed = match crate::theme_io::import_json(&import_text.get()) {
                Ok(p) => p,
                Err(e) => {
                    import_err.set(e);
                    return;
                }
            };
            import_busy.set(true);
            let al = al.clone();
            let apply_ref = apply.clone();
            runtime_core::spawn_then_in(&al, async move {
                let done = crate::backend::save_custom_theme(parsed.name, parsed.base, parsed.colors).await;
                let list = if done.is_ok() { crate::backend::list_custom_themes().await.ok() } else { None };
                (done, list)
            }, move |(done, list)| {
                match done {
                    Ok(saved) => {
                        if let Some(list) = list {
                            import_customs.set(list);
                        }
                        import_err.set(String::new());
                        import_warns.set(Vec::new());
                        import_open.set(false);
                        apply_ref.clone()(saved);
                    }
                    Err(msg) => import_err.set(msg),
                }
                import_busy.set(false);
            });
        })
    };
    let open_import_c = open_import.clone();
    let validate_c = validate_import.clone();
    let save_c = save_import.clone();
    let import_open_view = ui! { button(label = "Import theme".to_string(), on_click = move || open_import_c(), test_id = "theme-import-open", style = crate::styles::ButtonBox().kind(crate::styles::ButtonBoxKind::Primary)) };
    let import_view: Element = ui! {
        switch(move || import_open.get(), move |open| {
            if !open {
                return ui! { view(style = StyleRules { ..Default::default() }) {} };
            }
            let validate = validate_c.clone();
            let save = save_c.clone();
            let area = runtime_vocabulary::builders::text_area()
                .value(import_text.clone())
                .on_change(move |v: String| validate(v))
                .placeholder("Paste a theme JSON…".to_string())
                .min_rows(6)
                .max_rows(12)
                .style(StyleRules { height: Some(px(160.0)), ..crate::style_helpers::text_field_style() })
                .test_id("theme-import-input")
                .build();
            let lines = ui! {
                switch(move || (import_err.get(), import_warns.get()), move |key| {
                    let (e, w) = (&key.0, &key.1);
                    let err_line: Element = if e.is_empty() {
                        ui! { view(style = StyleRules { ..Default::default() }) {} }
                    } else {
                        ui! { text(style = StyleRules { font_size: Some(px(13.0)), color: Some(col(theme::DANGER)), margin_top: Some(px(8.0)), ..Default::default() }, test_id = "theme-import-error") { e.clone() } }
                    };
                    let warns: Vec<Element> = w.iter().map(|w| ui! { text(style = StyleRules { font_size: Some(px(12.0)), color: Some(col(theme::TEXT_MUTED)), margin_top: Some(px(4.0)), ..Default::default() }, test_id = "theme-import-warning") { w.clone() } }).collect();
                    ui! { view(style = StyleRules { flex_direction: Some(FlexDirection::Column), gap: Some(px(4.0)), ..Default::default() }) { { err_line } { warns } } }
                })
            };
            ui! {
                view(style = StyleRules { padding_top: Some(px(16.0)), padding_bottom: Some(px(16.0)), padding_left: Some(px(16.0)), padding_right: Some(px(16.0)), ..crate::style_helpers::modal_card(340.0) }) {
                    text(style = StyleRules { font_size: Some(px(16.0)), font_weight: Some(runtime_core::FontWeight::SemiBold), color: Some(col(theme::TEXT_STRONG)), ..Default::default() }) { "Import theme" }
                    { area }
                    { lines }
                    ui! { view(style = StyleRules { flex_direction: Some(FlexDirection::Row), gap: Some(px(8.0)), margin_top: Some(px(12.0)), ..Default::default() }) {
                        ui! { button(label = "Save".to_string(), disabled = move || import_busy.get(), on_click = move || save(), test_id = "theme-import-save", style = crate::styles::ButtonBox().kind(crate::styles::ButtonBoxKind::Primary)) }
                        ui! { button(label = "Cancel".to_string(), on_click = move || import_open.set(false), test_id = "theme-import-cancel", style = crate::styles::ButtonBox().kind(crate::styles::ButtonBoxKind::Secondary)) }
                    } }
                }
            }
        })
    };
    // The custom cards build inside the reactive match (Elements aren't
    // Copy), so a freshly-loaded list shows on the load, and nothing shows
    // while loading or after an error (the list stays empty).
    let render_custom_cards = move |list: &Vec<crate::backend::CustomTheme>| -> Element {
        if list.is_empty() {
            return ui! { view(style = StyleRules { ..Default::default() }) {} };
        }
        let cards: Vec<Element> = list.iter().map(|t| custom_theme_card(t.clone(), &cx)).collect();
        ui! {
            view(style = StyleRules {
                flex_direction: Some(FlexDirection::Row),
                flex_wrap: Some(runtime_core::FlexWrap::Wrap),
                gap: Some(px(16.0)),
                ..Default::default()
            }) { cards }
        }
    };
    // The Customise dialog: built once from the shared editor wiring, shown
    // only while open, so a card's chip just opens it.
    let editor_view: Element = crate::theme_editor::theme_editor_view(&ex);
    let custom_cards: Element = ui! {
        match customs.get() {
            list => {{ (render_custom_cards)(&list) }},
        }
    };
    let accent_chk = accent.clone();
    let on_pick = Rc::new(move |hex: String| {
        accent_chk.set(hex.clone());
        crate::notify::save_accent(&hex);
        crate::theme::set_accent(&hex);
    });
    let icon_signal = icon.clone();
    let active_theme = active.clone();
    let offer_icon_c = offer_icon.clone();
    let on_icon: Rc<dyn Fn(crate::app_icon::AppIcon)> = Rc::new(move |pick: crate::app_icon::AppIcon| {
        icon_signal.set(pick);
        crate::app_icon::choose(pick);
        offer_icon_c.set(None);
        offer_theme.set(match crate::cassette_pair::theme_for(pick) {
            Some(t) if active_theme.get() != t && !crate::cassette_pair::dismissed(t.key()) => Some(t),
            _ => None,
        });
    });
    let icon_cards: Vec<Element> = crate::app_icon::AppIcon::ALL.iter().map(|i| icon_card(*i, icon, on_icon.clone())).collect();

    // The offer buttons. "Switch icon" applies the cassette and marks the
    // pair dismissed (applying it keeps it from re-offering after, say, a
    // later theme change); "No thanks" dismisses without applying. Both
    // clear the signal, so the inline card drops either way. Signals are
    // Copy, so the bare `move ||` closures stay `Fn` across taps.
    let switch_icon: Rc<dyn Fn()> = Rc::new(move || {
        if let Some(c) = offer_icon.get() {
            crate::cassette_pair::dismiss(c.key());
            icon.set(c);
            crate::app_icon::choose(c);
        }
        offer_icon.set(None);
    });
    let dismiss_icon_offer: Rc<dyn Fn()> = Rc::new(move || {
        if let Some(c) = offer_icon.get() {
            crate::cassette_pair::dismiss(c.key());
        }
        offer_icon.set(None);
    });
    let switch_theme: Rc<dyn Fn()> = Rc::new(move || {
        if let Some(t) = offer_theme.get() {
            crate::cassette_pair::dismiss(t.key());
            active.set(t);
            crate::notify::save_theme(t);
            theme::set_theme_name(t);
            accent.set(t.value(theme::ACCENT).to_string());
        }
        offer_theme.set(None);
    });
    let dismiss_theme_offer: Rc<dyn Fn()> = Rc::new(move || {
        if let Some(t) = offer_theme.get() {
            crate::cassette_pair::dismiss(t.key());
        }
        offer_theme.set(None);
    });
    // Build the offer views inside the render closure (Elements are not Copy).
    let icon_offer_view = ui! { CassetteOfferView(
        offer = offer_icon.clone(),
        switch = Some(switch_icon.clone()),
        no_thanks = Some(dismiss_icon_offer.clone()),
    ) };
    let theme_offer_view = ui! { ThemeOfferView(
        offer = offer_theme.clone(),
        switch = Some(switch_theme.clone()),
        no_thanks = Some(dismiss_theme_offer.clone()),
    ) };

    ui! {
        view(style = StyleRules {
            flex_direction: Some(FlexDirection::Column),
            gap: Some(px(12.0)),
            padding_top: Some(px(16.0)),
            padding_bottom: Some(px(16.0)),
            padding_left: Some(px(16.0)),
            padding_right: Some(px(16.0)),
            ..Default::default()
        }) {
            { crate::settings_suite::settings_card("Theme".to_string(), vec![
                ui! { view(style = StyleRules {
                    flex_direction: Some(FlexDirection::Row),
                    flex_wrap: Some(runtime_core::FlexWrap::Wrap),
                    gap: Some(px(16.0)),
                    ..Default::default()
                }) { theme_cards } },
                // The person's custom themes, after the built-in cards.
                custom_cards,
                import_open_view,
                import_view,
                editor_view,
                // The offer for a cassette matching the newly active theme:
                // under the theme cards, "Use the matching X cassette too?".
                icon_offer_view,
            ]) }
            { crate::settings_suite::settings_card("Accent color".to_string(), vec![
                ui! { text(style = StyleRules {
                    font_size: Some(px(12.0)),
                    color: Some(col(theme::TEXT_MUTED)),
                    ..Default::default()
                }) { "The highlight colour for buttons, selection and mentions. Picking a theme resets it to that theme's own.".to_string() } },
                ui! { view(style = StyleRules {
                    flex_direction: Some(FlexDirection::Row),
                    gap: Some(px(10.0)),
                    ..Default::default()
                }) {
                    for hex in ACCENTS.iter() {
                        accent_swatch(*hex, accent.clone(), on_pick.clone())
                    }
                } },
            ]) }
            { crate::settings_suite::settings_card("App icon".to_string(), vec![
                ui! { text(style = StyleRules {
                    font_size: Some(px(12.0)),
                    color: Some(col(theme::TEXT_MUTED)),
                    ..Default::default()
                }) { "The app icon in your browser tab.".to_string() } },
                ui! { view(style = StyleRules {
                    flex_direction: Some(FlexDirection::Row),
                    flex_wrap: Some(runtime_core::FlexWrap::Wrap),
                    gap: Some(px(16.0)),
                    ..Default::default()
                }) { icon_cards } },
                // The offer for a theme matching the newly chosen cassette.
                theme_offer_view,
            ]) }
        }
    }
}

/// The full-screen user-settings screen (the gear's target). Owns the tab state
/// (0..=2) and the accent (seeded from storage), then composes the tab bar over
/// the active panel. The notification level is NOT owned here — it is passed in
/// as a shared `Signal` (owned by `app_shell`), because the GATEWAY effect reads
/// that same level on every inbound message; a single source of truth means a
/// picker change is live for the next message without a re-open.
#[component]
pub fn UserSettings(
    notif_mode: Signal<u32>,
    blocked: Signal<Vec<crate::blocks::BlockedUser>>,
    live_rev: Signal<u32>,
    active: Signal<usize>,
    on_close: Option<Rc<dyn Fn()>>,
    on_logout: Option<Rc<dyn Fn()>>,
    instance_visible: Signal<bool>,
    on_instance_settings: Option<Rc<dyn Fn()>>,
) -> Element {
    // The accent is owned here (the gateway doesn't read it) and seeded from
    // storage (default Discord blurple).
    let accent = signal(crate::notify::load_accent().unwrap_or_else(|| theme::current().value(theme::ACCENT).to_string()));
    // Profile Effects is a backend capability: an idea-chat build has nothing
    // to set there, so its sidebar row is hidden.
    let effects = crate::backend::capabilities().profile_effects;

    // The selected section, rebuilt when `active` changes. `notif_mode` is
    // the SHARED notification level the gateway reads on every message.
    let render_panel =
        move |tab: &usize| -> Element {
            let body = match *tab {
                0 => account_tab(blocked, live_rev),
                1 => crate::profile_settings::ProfileSettings(),
                2 => crate::profile_effects::ProfileEffects(),
                3 => appearance_tab(accent),
                4 => notifications_tab(notif_mode),
                6 => voice_tab(),
                _ => crate::keyboard_shortcuts_overlay::shortcuts_list(),
            };
            let title = SECTIONS.get(*tab).map(|(_, l)| *l).unwrap_or_default().to_string();
            ui! {
                view(style = StyleRules { flex_direction: Some(FlexDirection::Column), ..Default::default() }) {
                    text(style = StyleRules {
                        font_size: Some(px(20.0)),
                        font_weight: Some(runtime_core::FontWeight::SemiBold),
                        color: Some(col(theme::TEXT_STRONG)),
                        margin_bottom: Some(px(20.0)),
                        ..Default::default()
                    }) { title }
                    { body }
                }
            }
        };
    let panel = ui! {
        match active.get() {
            tab => {{ (render_panel)(&tab) }},
        }
    };

    // Sidebar rows: group headings, the sections, a divider, Log Out.
    let mut nav: Vec<Element> = Vec::new();
    for (i, (group, label)) in SECTIONS.iter().enumerate() {
        if !group.is_empty() {
            let group = group.to_string();
            nav.push(nav_heading(move || group.clone(), i == 0));
        }
        if !section_shown(label, effects) {
            continue;
        }
        nav.push(nav_row(label, false, nav_id(label), active, i, None));
    }
    // The Instance Settings row: shown only to instance admins (and while
    // no admin exists yet, the setup flow), so it switches itself in place.
    let vis = instance_visible.clone();
    let inst_row: Element = switch(
        move || vis.get(),
        move |on: &bool| {
            if *on {
                ui! {
                    view(style = StyleRules { ..Default::default() }) {
                        nav_row("Instance Settings", false, nav_id("Instance Settings"), active, usize::MAX, on_instance_settings.clone())
                    }
                }
            } else {
                ui! { view(style = StyleRules { width: Some(px(0.0)), height: Some(px(0.0)), ..Default::default() }) {} }
            }
        },
    );
    nav.push(inst_row);
    nav.push(nav_divider());
    nav.push(nav_row("Log Out", true, nav_id("Log Out"), active, usize::MAX, on_logout));
    settings_layout(nav, panel, on_close)
}

/// The Profile Effects row is hidden when the active backend has nothing to
/// set there; every other sidebar label is always shown.
pub(crate) fn section_shown(label: &str, profile_effects: bool) -> bool {
    label != "Profile Effects" || profile_effects
}

/// A sidebar group heading ("USER SETTINGS", a server's name). `first` drops
/// the space above it.
pub(crate) fn nav_heading(label: impl Fn() -> String + 'static, first: bool) -> Element {
    let base = section_label();
    ui! {
        text(style = StyleRules {
            padding_left: Some(px(10.0)),
            padding_top: Some(px(if first { 0.0 } else { 16.0 })),
            padding_bottom: Some(px(6.0)),
            ..base.clone()
        }) { move || label() }
    }
}

/// The thin rule between sidebar groups.
pub(crate) fn nav_divider() -> Element {
    ui! {
        view(style = StyleRules {
            height: Some(px(1.0)),
            background: Some(col(theme::DIVIDER)),
            margin_top: Some(px(8.0)),
            margin_bottom: Some(px(8.0)),
            margin_left: Some(px(10.0)),
            margin_right: Some(px(10.0)),
            ..Default::default()
        }) {}
    }
}

/// The full-screen settings layout shared by User Settings and Server
/// Settings: `nav` in a sidebar on the left (right-aligned in its half like
/// Discord's), `panel` in a centred scrolling column, and a close button with
/// "ESC" on the right.
pub(crate) fn settings_layout(nav: Vec<Element>, panel: Element, close: Option<Rc<dyn Fn()>>) -> Element {
    ui! {
        view(style = StyleRules {
            width: Some(pct(100.0)),
            height: Some(pct(100.0)),
            flex_direction: Some(FlexDirection::Row),
            ..Default::default()
        }) {
            // Left: the sidebar, right-aligned in its half like Discord's.
            // On a phone it fills the window until a section opens.
            view(style = move || {
                let hidden = crate::app::mobile::settings_hidden(true);
                StyleRules {
                    // On a phone the nav sidebar fills the window while it
                    // shows (basis 0 + grow), instead of collapsing to zero.
                    flex_grow: Some(runtime_core::Tokenized::Literal(if crate::app::mobile::is_phone() && !hidden { 1.0 } else { 0.0 })),
                    flex_shrink: Some(runtime_core::Tokenized::Literal(0.0)),
                    flex_basis: Some(px(if crate::app::mobile::is_phone() { 0.0 } else { 260.0 })),
                    width: hidden.then(|| px(0.0)),
                    flex_direction: Some(FlexDirection::Row),
                    justify_content: Some(if crate::app::mobile::is_phone() { JustifyContent::FlexStart } else { JustifyContent::FlexEnd }),
                    background: Some(col(theme::BG_SECONDARY)),
                    overflow: Some(runtime_core::Overflow::Hidden),
                    ..Default::default()
                }
            }) {
                scroll_view(style = move || StyleRules {
                    width: (!crate::app::mobile::is_phone()).then(|| px(218.0)),
                    flex_grow: crate::app::mobile::is_phone().then(|| runtime_core::Tokenized::Literal(1.0)),
                    scrollbar: Some(runtime_core::ScrollbarVisibility::Hidden),
                    ..Default::default()
                }) {
                    view(style = move || StyleRules {
                        flex_direction: Some(FlexDirection::Column),
                        gap: Some(px(2.0)),
                        padding_top: Some(px(if crate::app::mobile::is_phone() { 16.0 } else { 60.0 })),
                        padding_bottom: Some(px(60.0)),
                        padding_left: Some(px(6.0)),
                        padding_right: Some(px(6.0)),
                        ..Default::default()
                    }) { nav }
                }
            }
            // Right: the section in a centred column, and the close button.
            // On a phone, while the section list shows, only the close
            // button column stays visible here.
            view(style = move || {
                let hidden = crate::app::mobile::settings_hidden(false);
                StyleRules {
                    flex_grow: Some(runtime_core::Tokenized::Literal(if hidden { 0.0 } else { 1.0 })),
                    flex_shrink: Some(runtime_core::Tokenized::Literal(1.0)),
                    flex_basis: (!hidden).then(|| px(if crate::app::mobile::is_phone() { 0.0 } else { 800.0 })),
                    flex_direction: Some(FlexDirection::Row),
                    background: Some(col(theme::BG_PRIMARY)),
                    ..Default::default()
                }
            }) {
                scroll_view(style = move || StyleRules {
                    flex_grow: Some(runtime_core::Tokenized::Literal(0.0)),
                    flex_shrink: Some(runtime_core::Tokenized::Literal(1.0)),
                    flex_basis: Some(px(if crate::app::mobile::settings_hidden(false) { 0.0 } else { 740.0 })),
                    width: crate::app::mobile::settings_hidden(false).then(|| px(0.0)),
                    ..Default::default()
                }) {
                    view(style = move || {
                        let pad = if crate::app::mobile::is_phone() { 16.0 } else { 40.0 };
                        StyleRules {
                            flex_direction: Some(FlexDirection::Column),
                            max_width: Some(px(crate::app::mobile::fit_width(740.0))),
                            padding_top: Some(px(if crate::app::mobile::is_phone() { 16.0 } else { 60.0 })),
                            padding_bottom: Some(px(80.0)),
                            padding_left: Some(px(pad)),
                            padding_right: Some(px(pad)),
                            ..Default::default()
                        }
                    }) {
                        { crate::app::mobile::back_button("settings-back", || crate::app::mobile::show_settings_nav(true)) }
                        { panel }
                    }
                }
                view(style = StyleRules { flex_grow: Some(runtime_core::Tokenized::Literal(1.0)), ..Default::default() }) {}
                // The ESC column: not on a phone, where the header's back arrow and the system Back close settings and the
                // 72px column only narrowed every card.
                view(style = move || StyleRules {
                    width: Some(px(if crate::app::mobile::is_phone() { 0.0 } else { 72.0 })),
                    overflow: Some(runtime_core::Overflow::Hidden),
                    flex_grow: Some(runtime_core::Tokenized::Literal(0.0)),
                    flex_shrink: Some(runtime_core::Tokenized::Literal(0.0)),
                    padding_top: Some(px(60.0)),
                    flex_direction: Some(FlexDirection::Column),
                    align_items: Some(AlignItems::Center),
                    gap: Some(px(6.0)),
                    ..Default::default()
                }) {
                    view(style = StyleRules {
                        width: Some(px(36.0)),
                        height: Some(px(36.0)),
                        align_items: Some(AlignItems::Center),
                        justify_content: Some(JustifyContent::Center),
                        border_top_width: Some(runtime_core::Tokenized::Literal(2.0)),
                        border_right_width: Some(runtime_core::Tokenized::Literal(2.0)),
                        border_bottom_width: Some(runtime_core::Tokenized::Literal(2.0)),
                        border_left_width: Some(runtime_core::Tokenized::Literal(2.0)),
                        border_top_color: Some(col(theme::TEXT_MUTED)),
                        border_right_color: Some(col(theme::TEXT_MUTED)),
                        border_bottom_color: Some(col(theme::TEXT_MUTED)),
                        border_left_color: Some(col(theme::TEXT_MUTED)),
                        ..rounded(18.0)
                    }, test_id = "settings-close") {
                        text(style = StyleRules { font_size: Some(px(16.0)), color: Some(col(theme::TEXT_MUTED)), pointer_events: Some(runtime_core::PointerEvents::None), ..Default::default() }) { "✕".to_string() }
                    }
                    .on_touch(move |ev| {
                        if ev.phase == TouchPhase::Ended {
                            if let Some(c) = &close {
                                // The next settings screen opens on its list.
                                crate::app::mobile::show_settings_nav(true);
                                c();
                            }
                        }
                        TouchResponse::CONSUMED
                    })
                    text(style = StyleRules {
                        font_size: Some(px(13.0)),
                        font_weight: Some(runtime_core::FontWeight::SemiBold),
                        color: Some(col(theme::TEXT_MUTED)),
                        ..Default::default()
                    }) { "ESC".to_string() }
                }
            }
        }
    }
}

/// One sidebar row: a section (selects `index`), or with `danger` the Log
/// Out row (runs `action`). Hover lightens it; the selected section is
/// filled. `test_id` names the row for the robot suite ("" = no id).
pub(crate) fn nav_row(label: &str, danger: bool, test_id: &'static str, active: Signal<usize>, index: usize, action: Option<Rc<dyn Fn()>>) -> Element {
    let hovered = signal(false);
    let label = label.to_string();
    ui! {
        view(style = move || {
            let on = active.get() == index;
            StyleRules {
                height: Some(px(32.0)),
                padding_left: Some(px(10.0)),
                padding_right: Some(px(10.0)),
                flex_direction: Some(FlexDirection::Row),
                align_items: Some(AlignItems::Center),
                background: Some(crate::style_helpers::selected_fill(on, hovered.get())),
                ..rounded(4.0)
            }
        }, test_id = test_id) {
            text(style = move || {
                let on = active.get() == index;
                StyleRules {
                    font_size: Some(px(15.0)),
                    font_weight: Some(runtime_core::FontWeight::Medium),
                    color: Some(col(if danger { theme::DANGER } else if on || hovered.get() { theme::TEXT_STRONG } else { theme::TEXT_MUTED })),
                    ..Default::default()
                }
            }) { label.clone() }
        }
        .on_hover(move |on| hovered.set(on))
        .on_touch(move |ev| {
            if ev.phase == TouchPhase::Ended {
                match &action {
                    Some(a) => a(),
                    None => {
                        active.set(index);
                        crate::app::mobile::show_settings_nav(false);
                    }
                }
            }
            TouchResponse::CONSUMED
        })
    }
}

#[cfg(test)]
mod tests {
    use super::section_shown;

    #[test]
    fn profile_effects_row_hides_only_when_the_backend_has_nothing_to_set() {
        assert_eq!(section_shown("Profile Effects", false), false);
        assert_eq!(section_shown("Profile Effects", true), true);
    }

    #[test]
    fn every_other_label_shows_whatever_the_backend_can_do() {
        for label in ["My Account", "Profile", "Appearance", "Notifications", "Keybinds", "Voice & Video"] {
            assert_eq!(section_shown(label, false), true);
            assert_eq!(section_shown(label, true), true);
        }
    }
}

#[cfg(test)]
mod nav_id_tests {
    use super::nav_id;

    #[test]
    fn every_known_label_has_its_own_anchor() {
        // The robot suite addresses each row by these ids, so a typo in one
        // would silently break a test; pin the whole mapping.
        for (label, id) in [
            ("My Account", "settings-nav-my-account"),
            ("Profile", "settings-nav-profile"),
            ("Profile Effects", "settings-nav-profile-effects"),
            ("Appearance", "settings-nav-appearance"),
            ("Notifications", "settings-nav-notifications"),
            ("Keybinds", "settings-nav-keybinds"),
            ("Voice & Video", "settings-nav-voice-video"),
            ("Instance Settings", "settings-nav-instance-settings"),
            ("Log Out", "settings-nav-log-out"),
            ("Overview", "settings-nav-overview"),
            ("Roles", "settings-nav-roles"),
            ("Members", "settings-nav-members"),
            ("Manage Members", "settings-nav-members"),
            ("Emoji", "settings-nav-emoji"),
            ("Stickers", "settings-nav-stickers"),
        ] {
            assert_eq!(nav_id(label), id, "label {label:?}");
        }
    }

    #[test]
    fn members_and_manage_members_share_one_anchor() {
        // The same row under two labels: one anchor, on purpose.
        assert_eq!(nav_id("Members"), nav_id("Manage Members"));
    }

    #[test]
    fn an_unknown_label_falls_back_to_a_shared_anchor() {
        // A new label nobody wired up yet gets a stable fallback, never a
        // panic or an empty id.
        assert_eq!(nav_id("Something New"), "settings-nav-other");
        assert_eq!(nav_id(""), "settings-nav-other");
    }
}
