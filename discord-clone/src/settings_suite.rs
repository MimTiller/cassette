//! `settings_suite` — the full-screen User Settings screen opened by the gear
//! (and by "Profile"), laid out like Discord's: a list of sections on the left
//! with Log Out under it, the open section in a centred column, and a close
//! button with "ESC" on the right (Escape closes it too, see `app::popups`).
//! The server's settings are laid out by the same `settings_layout`.
//!
//! Most sections have a file of their own: `account_settings`,
//! `profile_settings`, `profile_effects`, `appearance_settings` and
//! `app::keybinds`. Two are here:
//!
//! - **Notifications**: which messages say that they are there ("All messages",
//!   "Mentions only" or "Nothing"). `notify` keeps the choice, and it is read on
//!   every message that comes in. Picking one of the first two also asks for the
//!   browser's permission to show notifications.
//! - **Voice & Video**: the microphone and the speaker, how noise is taken out,
//!   and what the dialog that shares the screen starts with.

use crate::mic_check::MicCheck;
use crate::theme;
use crate::account_settings::AccountSettings;
use crate::choice::{ChoiceLine, ChoiceList};
use crate::confirm::Question;
use crate::icon_button::{IconButton, IconButtonSize, Press};
use crate::style_helpers::{col, pct, px, rounded, section_label};
use crate::styles::{
    ChoiceLines, NavLine, NavLineFill, NavLineTall, NavName, NavNameTone, SelectBox, SelectText, SettingsPage,
    SettingsPaneBox, SettingsTitle,
};
use std::cell::Cell;
use std::rc::Rc;
use runtime_core::accessibility::{AccessibilityTraits, Role};
use runtime_core::primitives::portal::ElementSide;
use runtime_core::{
    component, memo, rx, signal, ui, AlignItems, Element, FlexDirection,
    JustifyContent, Ref, ScrollViewHandle, Signal, StyleRules,
};

thread_local! {
    static PAGE: Cell<Option<Ref<ScrollViewHandle>>> = const { Cell::new(None) };
}

/// Set up the handle of a settings screen's page (once, from `app_shell`).
pub(crate) fn install() {
    PAGE.with(|page| page.set(Some(Ref::new())));
}

fn page() -> Ref<ScrollViewHandle> {
    PAGE.with(|page| page.get()).expect("settings_suite::install runs in app_shell")
}

/// Show the top of the open settings page, where its content is about to
/// change.
pub(crate) fn to_top() {
    if let Some(page) = page().get() {
        page.scroll_to_top();
    }
}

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

/// The column at the right of a settings screen that holds its close button.
pub(crate) const CLOSE_COLUMN_PX: f32 = 72.0;

/// One group of related settings rows: a `BG_SECONDARY` card with a small
/// uppercase muted title, if any, and 16px rhythm inside; cards stack at 16px gaps.
/// The content column's grid unit for every settings pane.
pub(crate) fn settings_card(title: String, children: Vec<Element>) -> Element {
    let title = (!title.is_empty()).then(|| ui! { text(style = section_label()) { title } });
    let children: Vec<Element> = title.into_iter().chain(children).collect();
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
            { children }
        }
    }
}

/// The **Notifications** tab: the three-level picker. Selecting a notifying
/// level (0 or 1) persists it and requests browser permission; selecting
/// "Nothing" (2) just persists.
fn notifications_tab(selected: Signal<u32>) -> Element {
    // On picking a notifying level: persist + request browser permission.
    // Detached: the prompt is the browser's, nothing here reads the answer,
    // and it should still be asked if the tab closes first. "Nothing" just
    // persists (no permission need).
    let on_pick: Rc<dyn Fn(u32)> = Rc::new(move |level: u32| {
        selected.set(level);
        crate::notify::save_mode(level);
        if level < crate::notify::NOTHING {
            runtime_core::driver::spawn_detached(async move {
                crate::notify::request_permission().await;
            });
        }
    });
    let levels = vec![
        ("All messages", crate::notify::ALL_MESSAGES),
        ("Mentions only", crate::notify::MENTIONS_ONLY),
        ("Nothing", crate::notify::NOTHING),
    ];
    let choices = ui! { ChoiceList(options = levels, picked = selected, on_pick = on_pick) };

    ui! {
        view(style = SettingsPage()) {
            { settings_card("Message notifications".to_string(), vec![choices]) }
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

/// The devices of one sort out of what the browser lists, as (id, name) with
/// the system's own choice first. Until it may use the microphone, a browser
/// can leave out the names, and those devices are counted. One without an id
/// can't be chosen.
fn offered(all: &[(String, String, bool)], input: bool) -> Vec<(String, String)> {
    let sort = if input { "Microphone" } else { "Speaker" };
    let own = all
        .iter()
        .filter(|(id, _, is_input)| *is_input == input && !["", "default", "communications"].contains(&id.as_str()))
        .enumerate()
        .map(|(n, (id, name, _))| {
            let name = if name.is_empty() { format!("{sort} {}", n + 1) } else { name.clone() };
            (id.clone(), name)
        });
    std::iter::once((String::new(), "System default".to_string())).chain(own).collect()
}

/// The microphone (`input`) or the speaker to use: a box with the chosen one,
/// which opens the list under it. A pick closes the list and is kept by the
/// device's id.
#[component]
fn DevicePicker(
    #[prop(static)] test_id: &'static str,
    #[prop(static)] title: &'static str,
    #[prop(static)] input: bool,
    #[prop(required)] devices: Signal<Vec<(String, String, bool)>>,
    /// Moves with every pick.
    #[prop(required)] picks: Signal<u32>,
) -> Element {
    let open = signal(false);
    let saved = signal(if input { crate::voice_prefs::input_device() } else { crate::voice_prefs::output_device() });
    let list = memo(move || offered(&devices.get(), input));
    // A device that is not there any more leaves the choice to the system.
    let chosen = memo(move || list.get().into_iter().find(|(id, _)| *id == saved.get()).unwrap_or_else(|| list.get().remove(0)));
    let pick = move |id: &str| {
        if input {
            crate::voice_prefs::save_input_device(id);
        } else {
            crate::voice_prefs::save_output_device(id);
        }
        crate::backend::apply_audio_devices();
        // The gain to start from goes with the microphone.
        crate::backend::apply_voice();
        picks.update(|n| n.wrapping_add(1));
        saved.set(id.to_string());
        open.set(false);
    };
    let arrow = move || if open.get() { icons_lucide::CHEVRON_UP } else { icons_lucide::CHEVRON_DOWN };
    let shown = ui! {
        pressable(
            on_click = move || open.update(|open| !open),
            style = SelectBox(),
            test_id = test_id,
            a11y_state = move || if open.get() { AccessibilityTraits::EXPANDED } else { AccessibilityTraits::COLLAPSED },
        ) {
            text(style = SelectText()) { move || chosen.get().1 }
            icon(data = icons_lucide::CHEVRON_DOWN, color = || theme::live(theme::TEXT_MUTED), size = 16.0).data(arrow)
        }
    };
    let choices = ui! {
        view(style = ChoiceLines()) {
            shown
            if open.get() {
                view(style = ChoiceLines()) {
                    for device in list, key = device.0.clone() {{
                        let (id, name) = device;
                        let of_line = id.clone();
                        ui! { ChoiceLine(label = name, chosen = rx!(chosen.get().0 == of_line), on_press = move || pick(&id)) }
                    }}
                }
            }
        }
    };
    settings_card(title.to_string(), vec![choices])
}

/// The **Voice & Video** tab: how the microphone is cleaned before it is sent. DeepFilterNet 3 (a neural model, much better on
/// keyboards, fans and voices in the background; fetched once, 8 MB) is the default; the browser's own suppressor and "off" are the
/// alternatives. Applies from the next time you join a call.
fn voice_tab() -> Element {
    // The devices the browser lists, filled in once it has answered. The page
    // may be closed by then.
    let devices: Signal<Vec<(String, String, bool)>> = signal(Vec::new());
    let page = runtime_core::ScopeAlive::current();
    runtime_core::spawn_then_in(&page, crate::backend::audio_devices(), move |list| devices.set(list));
    let picks = signal(0u32);
    let microphone = ui! { DevicePicker(test_id = "mic-picker", title = "Microphone", input = true, devices = devices, picks = picks) };
    let speaker = ui! { DevicePicker(test_id = "speaker-picker", title = "Speaker", devices = devices, picks = picks) };
    let suppressor: Signal<u32> = signal(crate::voice_prefs::load());
    let pick_suppressor: Rc<dyn Fn(u32)> = Rc::new(move |v: u32| {
        crate::voice_prefs::save(v);
        suppressor.set(v);
    });
    let phone = crate::voice_prefs::on_phone();
    let suppressors = vec![
        (if phone { "DeepFilterNet 3" } else { "DeepFilterNet 3 (recommended)" }, crate::voice_prefs::DEEPFILTER),
        (if phone { "Your phone's own (recommended)" } else { "Browser noise suppression" }, crate::voice_prefs::BROWSER),
        ("Off", crate::voice_prefs::OFF),
    ];
    // Screen share defaults: what the "Share your screen" dialog opens on.
    let (h0, f0, s0) = crate::voice_prefs::share_options();
    let height: Signal<u32> = signal(h0);
    let fps: Signal<u32> = signal(f0);
    let pick_height: Rc<dyn Fn(u32)> = Rc::new(move |v: u32| {
        crate::voice_prefs::save_share_height(v);
        height.set(v);
    });
    let pick_fps: Rc<dyn Fn(u32)> = Rc::new(move |v: u32| {
        crate::voice_prefs::save_share_fps(v);
        fps.set(v);
    });
    let smooth: Signal<u32> = signal(s0 as u32);
    let pick_smooth: Rc<dyn Fn(u32)> = Rc::new(move |v: u32| {
        crate::voice_prefs::save_share_smooth(v == 1);
        smooth.set(v);
    });
    let priorities = ui! {
        ChoiceList(
            options = vec![("Smoothness, for games and films", 1), ("Quality, for text and detail", 0)],
            picked = smooth,
            on_pick = pick_smooth,
        )
    };
    let noise = ui! { ChoiceList(options = suppressors, picked = suppressor, on_pick = pick_suppressor) };
    let check = ui! { MicCheck(suppressor = suppressor, picks = picks) };
    let heights = ui! { ChoiceList(options = vec![("720p", 720), ("1080p", 1080)], picked = height, on_pick = pick_height) };
    let rates = ui! {
        ChoiceList(options = vec![("15 fps", 15), ("30 fps", 30), ("60 fps", 60)], picked = fps, on_pick = pick_fps)
    };
    ui! {
        view(style = SettingsPage(), test_id = "voice-settings") {
            { microphone }
            { speaker }
            { settings_card("Background noise reduction".to_string(), vec![noise]) }
            { check }
            { settings_card("Screen share resolution".to_string(), vec![heights]) }
            { settings_card("Screen share frame rate".to_string(), vec![rates]) }
            { settings_card("Screen share priority".to_string(), vec![priorities]) }
            text(style = StyleRules {
                font_size: Some(px(12.0)),
                color: Some(col(theme::TEXT_MUTED)),
                ..Default::default()
            }) {
                "DeepFilterNet 3 removes keyboards, fans and room noise from your microphone before it is sent (an 8 MB download the first time); it applies from the next call you join, and at once in the microphone test. The microphone applies from the next call too; the speaker changes at once (Chrome and Edge). The screen share choices are what the Share your screen dialog opens on; you can still change them there for one share."
                    .to_string()
            }
        }
    }
}

/// The full-screen user-settings screen (the gear's target): the sections
/// beside the open one. The notification level is NOT owned here — it is passed
/// in as a shared `Signal` (owned by `app_shell`), because the GATEWAY effect
/// reads that same level on every inbound message; a single source of truth
/// means a picker change is live for the next message without a re-open.
#[component]
pub fn UserSettings(
    notif_mode: Signal<u32>,
    blocked: Signal<Vec<crate::blocks::BlockedUser>>,
    live_rev: Signal<u32>,
    active: Signal<usize>,
    on_close: Option<Rc<dyn Fn()>>,
    on_logout: Option<Rc<dyn Fn()>>,
) -> Element {
    // Not every backend keeps profile effects.
    let effects = crate::backend::capabilities().profile_effects;
    let on_logout = Press::from(move || {
        if let Some(run) = &on_logout {
            run();
        }
    });
    let left = on_logout.clone();

    // The selected section, rebuilt when `active` changes. `notif_mode` is
    // the SHARED notification level the gateway reads on every message.
    let render_panel =
        move |tab: &usize| -> Element {
            let body = match *tab {
                0 => ui! {
                    AccountSettings(section = active, blocked = blocked, live_rev = live_rev, on_logout = left.clone())
                },
                1 => crate::profile_settings::ProfileSettings(),
                2 => crate::profile_effects::ProfileEffects(),
                3 => crate::appearance_settings::AppearanceSettings(),
                4 => notifications_tab(notif_mode),
                6 => voice_tab(),
                _ => crate::app::keybinds::KeybindsPage(),
            };
            let title = SECTIONS.get(*tab).map(|(_, l)| *l).unwrap_or_default();
            ui! {
                SettingsPane(title = title) {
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
        nav.push(ui! {
            NavRow(
                test_id = nav_id(label),
                label = *label,
                chosen = rx!(active.get() == i),
                on_press = move || open_section(active, i),
            )
        });
    }
    nav.push(nav_divider());
    let log_out = move || {
        let on_logout = on_logout.clone();
        let sure = "Are you sure you want to log out?".to_string();
        let question = Question::new("Log Out", "Logging out…", sure, || async { Ok(()) });
        crate::confirm::ask(question.then(move || on_logout.run()));
    };
    nav.push(ui! { NavRow(test_id = nav_id("Log Out"), label = "Log Out", danger = true, on_press = log_out) });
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

/// Rule for the exit control at the top of the settings section list: it
/// shows on a phone while the list is up. The desktop close/ESC column is
/// zero-width on a phone, so without it the index has no way out; an open
/// section doesn't need it (its back arrow returns to the list).
pub(crate) fn phone_index_exit_shown(is_phone: bool, nav_visible: bool) -> bool {
    is_phone && nav_visible
}

/// The exit control at the top of a phone's settings section list: a back
/// arrow that closes settings, returning to the view it opened from. Renders
/// zero-sized off a phone (or while a section is open), where the desktop
/// close column or the section's own back arrow handles exiting.
fn phone_index_exit(close: &Option<Rc<dyn Fn()>>) -> Element {
    let close = close.clone();
    ui! {
        if phone_index_exit_shown(crate::app::mobile::is_phone(), !crate::app::mobile::settings_hidden(true)) {{
            let close = close.clone();
            ui! {
                view(style = StyleRules { margin_bottom: Some(px(8.0)), ..Default::default() }) {
                    IconButton(
                        test_id = "settings-exit",
                        label = "Close Settings",
                        glyph = icons_lucide::ARROW_LEFT,
                        size = IconButtonSize::Touch,
                        side = ElementSide::Below,
                        on_press = move || {
                            if let Some(c) = &close {
                                // The next settings screen opens on its list.
                                crate::app::mobile::show_settings_nav(true);
                                c();
                            }
                        },
                    )
                }
            }
        }}
    }
}

/// The full-screen settings layout shared by User Settings and Server
/// Settings: `nav` in a sidebar on the left (right-aligned in its half like
/// Discord's), `panel` in a centred scrolling column, and a close button with
/// "ESC" on the right.
pub(crate) fn settings_layout(nav: Vec<Element>, panel: Element, close: Option<Rc<dyn Fn()>>) -> Element {
    let exit_close = close.clone();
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
                    }) {
                        // The phone index's way out: the desktop close/ESC
                        // column is zero-width on a phone.
                        { phone_index_exit(&exit_close) }
                        { nav }
                    }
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
                    // Without it a page is at least as wide as its longest
                    // text of one line, on a phone wider than the window.
                    min_width: Some(px(0.0)),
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
                    scrollbar: Some(runtime_core::ScrollbarVisibility::Hidden),
                    ..Default::default()
                }) {
                    view(style = move || {
                        let pad = if crate::app::mobile::is_phone() { 16.0 } else { 40.0 };
                        StyleRules {
                            flex_direction: Some(FlexDirection::Column),
                            max_width: Some(px(740.0)),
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
                .bind(page())
                view(style = StyleRules { flex_grow: Some(runtime_core::Tokenized::Literal(1.0)), ..Default::default() }) {}
                // The ESC column: not on a phone, where the header's back arrow and the system Back close settings and the
                // 72px column only narrowed every card.
                view(style = move || StyleRules {
                    width: Some(px(if crate::app::mobile::is_phone() { 0.0 } else { CLOSE_COLUMN_PX })),
                    overflow: Some(runtime_core::Overflow::Hidden),
                    flex_grow: Some(runtime_core::Tokenized::Literal(0.0)),
                    flex_shrink: Some(runtime_core::Tokenized::Literal(0.0)),
                    padding_top: Some(px(60.0)),
                    flex_direction: Some(FlexDirection::Column),
                    align_items: Some(AlignItems::Center),
                    gap: Some(px(6.0)),
                    ..Default::default()
                }) {
                    close_ring(move || {
                        if let Some(c) = &close {
                            // The next settings screen opens on its list.
                            crate::app::mobile::show_settings_nav(true);
                            c();
                        }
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

/// The ✕ in a ring that closes settings, above the "ESC" that names its key.
fn close_ring(on_press: impl Fn() + 'static) -> Element {
    let hovered = signal(false);
    let color = move || theme::live(if hovered.get() { theme::TEXT_STRONG } else { theme::TEXT_MUTED });
    ui! {
        pressable(
            on_click = on_press,
            on_hover = move |on| hovered.set(on),
            style = crate::styles::CloseRing(),
            test_id = "settings-close",
            a11y_label = "Close Settings",
        ) {
            icon(data = icons_lucide::X, color = color, size = 18.0)
        }
    }
}

/// Shows the section `index` of a settings screen; on a phone it takes the
/// place of the list.
pub(crate) fn open_section(section: Signal<usize>, index: usize) {
    section.set(index);
    to_top();
    crate::app::mobile::show_settings_nav(false);
}

/// The page of a section, under the section's name.
#[component]
pub(crate) fn SettingsPane(#[prop(static)] title: &'static str, children: Vec<Element>) -> Element {
    ui! {
        view(style = SettingsPaneBox()) {
            text(style = SettingsTitle()) { title }
            { children }
        }
    }
}

/// One line of the sidebar: a section, lit while it is the `chosen` one, or
/// with `danger` the way out of the account.
#[component]
pub(crate) fn NavRow(
    #[prop(static)] test_id: &'static str,
    #[prop(static)] label: &'static str,
    chosen: bool,
    #[prop(static)] danger: bool,
    #[prop(static)] on_press: Press,
) -> Element {
    let chosen = memo(move || chosen.get());
    let hovered = signal(false);
    let fill = rx!(match (chosen.get(), hovered.get()) {
        (true, _) => NavLineFill::Chosen,
        (false, true) => NavLineFill::Lit,
        (false, false) => NavLineFill::Rest,
    });
    let tone = rx!(if danger {
        NavNameTone::Danger
    } else if chosen.get() || hovered.get() {
        NavNameTone::Lit
    } else {
        NavNameTone::Rest
    });
    let tall = rx!(if crate::app::mobile::is_phone() { NavLineTall::Yes } else { NavLineTall::No });
    let style = NavLine().fill(fill).tall(tall);
    let name = ui! { text(style = NavName().tone(tone)) { label } };
    // The way out opens no section, so it is a plain button and not a tab.
    if danger {
        return ui! {
            pressable(
                on_click = move || on_press.run(),
                on_hover = move |over| hovered.set(over),
                style = style,
                test_id = test_id,
            ) {
                name
            }
        };
    }
    ui! {
        pressable(
            on_click = move || on_press.run(),
            on_hover = move |over| hovered.set(over),
            style = style,
            test_id = test_id,
            a11y_role = Role::Tab,
            a11y_state = move || if chosen.get() { AccessibilityTraits::SELECTED } else { AccessibilityTraits::empty() },
        ) {
            name
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{offered, phone_index_exit_shown, section_shown};

    #[test]
    fn profile_effects_row_hides_only_when_the_backend_has_nothing_to_set() {
        assert_eq!(section_shown("Profile Effects", false), false);
        assert_eq!(section_shown("Profile Effects", true), true);
    }

    #[test]
    fn phone_settings_index_offers_a_reachable_close_control() {
        // The phone index shows its exit control (the desktop close/ESC
        // column is zero-width on a phone); an open section doesn't (its own
        // back arrow returns to the list), and desktop keeps its column.
        assert!(phone_index_exit_shown(true, true), "phone index shows the exit control");
        assert!(!phone_index_exit_shown(true, false), "an open section's back arrow returns to the list");
        assert!(!phone_index_exit_shown(false, true), "desktop keeps its close/ESC column");
    }

    #[test]
    fn a_device_list_starts_with_the_system_and_names_what_the_browser_does_not() {
        let device = |id: &str, name: &str, input: bool| (id.to_string(), name.to_string(), input);
        let all = [
            device("default", "Default - Desk microphone", true),
            device("communications", "Communications - Desk microphone", true),
            device("a", "Desk microphone", true),
            device("b", "", true),
            device("c", "Headphones", false),
            device("", "", false),
        ];
        let pairs = |list: &[(&str, &str)]| list.iter().map(|(id, name)| (id.to_string(), name.to_string())).collect::<Vec<_>>();
        // The browser's own "default" and "communications" entries double real
        // devices, and before the microphone is allowed a device can lack its
        // name, or its id too.
        assert_eq!(offered(&all, true), pairs(&[("", "System default"), ("a", "Desk microphone"), ("b", "Microphone 2")]));
        assert_eq!(offered(&all, false), pairs(&[("", "System default"), ("c", "Headphones")]));
        assert_eq!(offered(&[], true), pairs(&[("", "System default")]));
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
