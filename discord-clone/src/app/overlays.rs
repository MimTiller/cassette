//! `app_shell` section, split out of `app.rs`. Reads the shared state
//! through `ShellState`; returns the elements the final layout places.

use super::*;

pub(super) struct OverlaysParts {
    pub(super) profile_region: Element,
    pub(super) notif_region: Element,
}

pub(super) fn build(s: &ShellState) -> OverlaysParts {
    let ShellState { authed, blocked_users, live_revision, notif_level, notif_mode, profile_mode, .. } = s.clone();

    // User Settings: one full-window screen (see `settings_suite`), shown
    // while `notif_mode` is on. "Profile" (`profile_mode`) opens it at the
    // Profile section. Log Out signs out as the user panel's button did.
    let settings_tab: Signal<usize> = signal(0);
    let profile_region = switch(
        move || profile_mode.get(),
        move |open: &bool| {
            if *open {
                after_ms_detached(0, move || {
                    profile_mode.set(false);
                    crate::settings_suite::open_section(settings_tab, crate::settings_suite::SECTION_PROFILE);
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
                )
            }
        },
    );
    let notif_region = ui! {
        view(style = notif_wrap) {
            { settings_body }
        }
    };

    OverlaysParts { profile_region, notif_region }
}
