//! The signed-in user's notification settings per server and channel
//! (fetched from the server, changed with [`set`]), and whether a message
//! notifies: a muted channel or server never does; otherwise the channel's
//! level applies, else its server's, else the default from User Settings.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;

use discord_server::notification_settings::{Level, NotificationSetting, Scope, MUTED_UNTIL_TURNED_OFF, is_muted};
use runtime_core::Signal;

thread_local! {
    static ROWS: RefCell<HashMap<(Scope, i64), NotificationSetting>> = RefCell::new(HashMap::new());
    static REV: Cell<Option<Signal<u32>>> = const { Cell::new(None) };
}

/// Start with no settings (once, from `app_shell`: someone else may have signed
/// in).
pub(crate) fn install() {
    ROWS.with(|r| r.borrow_mut().clear());
    REV.with(|r| r.set(Some(runtime_core::signal(0))));
}

fn bump() {
    // The end of a timed mute can come after signing out.
    if let Some(rev) = REV.with(|r| r.get()).filter(|rev| rev.is_alive()) {
        rev.set(rev.get() + 1);
    }
}

/// Read the change signal, so a reactive closure that calls this redraws
/// when settings change.
pub(crate) fn revision() -> u32 {
    REV.with(|r| r.get()).map(|rev| rev.get()).unwrap_or(0)
}

fn now_ms() -> i64 {
    runtime_shared::time::epoch_millis()
}

/// Fetch all of the user's settings.
pub(crate) fn load() {
    // The RPC runs in the future; the row table and the revision bump land
    // in the callback, anchored on the app shell that owns REV.
    runtime_core::spawn_then_in(
        &crate::app::shell_alive(),
        crate::backend::notification_settings(None),
        move |result| {
            if let Ok(rows) = result {
                for row in rows.iter() {
                    arm_expiry(row.muted_until);
                }
                ROWS.with(|r| *r.borrow_mut() = rows.into_iter().map(|s| ((s.scope, s.scope_id), s)).collect());
                bump();
            }
        },
    );
}

/// The setting for one server or channel (inherit / not muted when unset).
pub(crate) fn get(scope: Scope, id: i64) -> NotificationSetting {
    revision();
    ROWS.with(|r| r.borrow().get(&(scope, id)).copied())
        .unwrap_or(NotificationSetting { scope, scope_id: id, level: None, muted_until: None })
}

/// Whether a server or channel is muted right now.
pub(crate) fn muted(scope: Scope, id: i64) -> bool {
    is_muted(get(scope, id).muted_until, now_ms())
}

/// Schedule a redraw for the moment a timed mute ends. The marks and the bell
/// read the mute through `now_ms()`, so nothing else repaints a row when the
/// clock crosses its deadline: without this a mute that expires on its own
/// stays painted until a reload. `None` and the no-end marker have no deadline
/// to wait for.
fn arm_expiry(until: Option<i64>) {
    let Some(until) = until else { return };
    if until == MUTED_UNTIL_TURNED_OFF {
        return;
    }
    let delay = (until - now_ms()).clamp(0, i32::MAX as i64) as i32;
    runtime_core::after_ms_detached(delay, bump);
}

/// Save a setting: shown at once, then sent; a refusal reloads them all.
pub(crate) fn set(s: NotificationSetting) {
    ROWS.with(|r| {
        let mut r = r.borrow_mut();
        if s.level.is_none() && s.muted_until.is_none() {
            r.remove(&(s.scope, s.scope_id));
        } else {
            r.insert((s.scope, s.scope_id), s);
        }
    });
    bump();
    // A timed mute repaints when its deadline passes: the marks and the bell
    // read the mute through `now_ms()`, so nothing else redraws a row at the
    // deadline — schedule the bump for it. `arm_expiry` is the same rule for
    // rows that arrive through `load()` (a second browser, a robot set).
    arm_expiry(s.muted_until);
    // Detached on purpose: the save RPC's result is never put on screen
    // (the row was already shown optimistically above); it only reloads
    // everything on a refusal, and that reload re-anchors through
    // `load()` itself, so nothing here must run inside this caller's scope.
    runtime_core::driver::spawn_detached(async move {
        if crate::backend::set_notification_setting(s).await.is_err() {
            load();
        }
    });
}

/// Which marks a channel row shows for the viewer, as `(unread dot, mention
/// badge)`. `Nothing` hides both, `Mentions` hides the dot and keeps the
/// badge, `All` shows the dot unless a mute is in force (a mute keeps the
/// badge). The level is the channel's own, else the server's, else the User
/// Settings default.
pub(crate) fn shows_for(
    server: &NotificationSetting,
    channel: &NotificationSetting,
    default_mode: u32,
    now: i64,
) -> (bool, bool) {
    let level = channel.level.or(server.level);
    let muted = is_muted(server.muted_until, now) || is_muted(channel.muted_until, now);
    match level {
        Some(Level::Nothing) => (false, false),
        Some(Level::Mentions) => (false, true),
        Some(Level::All) => (!muted, true),
        None => match default_mode {
            crate::notify::NOTHING => (false, false),
            crate::notify::MENTIONS_ONLY => (false, true),
            _ => (!muted, true),
        },
    }
}

/// The same rule read from the live rows for one channel.
pub(crate) fn shows(server_id: i64, channel_id: i64, default_mode: u32) -> (bool, bool) {
    let server = get(Scope::Server, server_id);
    let channel = get(Scope::Channel, channel_id);
    shows_for(&server, &channel, default_mode, now_ms())
}

/// The notification mode (`notify::ALL_MESSAGES` / `MENTIONS_ONLY` /
/// `NOTHING`) for a message in `channel_id` of `server_id`, given the
/// User Settings default.
pub(crate) fn mode_for(server_id: i64, channel_id: i64, default_mode: u32) -> u32 {
    if muted(Scope::Server, server_id) || muted(Scope::Channel, channel_id) {
        return crate::notify::NOTHING;
    }
    let level = get(Scope::Channel, channel_id).level.or(get(Scope::Server, server_id).level);
    match level {
        Some(Level::All) => crate::notify::ALL_MESSAGES,
        Some(Level::Mentions) => crate::notify::MENTIONS_ONLY,
        Some(Level::Nothing) => crate::notify::NOTHING,
        None => default_mode,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(scope: Scope, id: i64, level: Option<Level>, muted_until: Option<i64>) -> NotificationSetting {
        NotificationSetting { scope, scope_id: id, level, muted_until }
    }

    #[test]
    fn a_mentions_level_hides_the_dot_and_keeps_the_badge() {
        let server = row(Scope::Server, 1, None, None);
        let channel = row(Scope::Channel, 2, Some(Level::Mentions), None);
        assert_eq!(shows_for(&server, &channel, crate::notify::ALL_MESSAGES, 1000), (false, true));
    }

    #[test]
    fn a_nothing_level_hides_both_marks() {
        let server = row(Scope::Server, 1, None, None);
        let channel = row(Scope::Channel, 2, Some(Level::Nothing), None);
        assert_eq!(shows_for(&server, &channel, crate::notify::ALL_MESSAGES, 1000), (false, false));
    }

    #[test]
    fn a_channel_row_beats_the_servers_level_and_an_empty_one_inherits_it() {
        let server = row(Scope::Server, 1, Some(Level::Nothing), None);
        let own = row(Scope::Channel, 2, Some(Level::Mentions), None);
        assert_eq!(shows_for(&server, &own, crate::notify::ALL_MESSAGES, 1000), (false, true), "the channel's own level wins");
        let plain = row(Scope::Channel, 2, None, None);
        assert_eq!(shows_for(&server, &plain, crate::notify::ALL_MESSAGES, 1000), (false, false), "no channel row inherits the server's");
    }

    #[test]
    fn the_user_settings_default_applies_when_no_row_names_a_level() {
        let server = row(Scope::Server, 1, None, None);
        let channel = row(Scope::Channel, 2, None, None);
        assert_eq!(shows_for(&server, &channel, crate::notify::MENTIONS_ONLY, 1000), (false, true));
        assert_eq!(shows_for(&server, &channel, crate::notify::NOTHING, 1000), (false, false));
    }

    #[test]
    fn a_mute_in_force_hides_only_the_dot() {
        let server = row(Scope::Server, 1, None, None);
        let channel = row(Scope::Channel, 2, Some(Level::All), Some(1000));
        assert_eq!(shows_for(&server, &channel, crate::notify::ALL_MESSAGES, 999), (false, true), "in force before the deadline");
        assert_eq!(shows_for(&server, &channel, crate::notify::ALL_MESSAGES, 1000), (true, true), "expired at the deadline");
    }
}
