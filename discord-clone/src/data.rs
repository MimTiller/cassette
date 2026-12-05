//! Shared client data model: the presence status vocabulary and the wall-clock
//! timestamp helper. Server/channel/member data all comes from the backend.
use crate::theme;

/// The status the user picks from the user panel's menu.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Status {
    Online,
    Idle,
    Dnd,
    Invisible,
}

impl Status {
    pub const ALL: [Status; 4] = [Status::Online, Status::Idle, Status::Dnd, Status::Invisible];

    /// Profile-strip name, Discord's casing: "Online", "Idle", …
    pub fn name(self) -> &'static str {
        match self {
            Status::Online => "Online",
            Status::Idle => "Idle",
            Status::Dnd => "Do Not Disturb",
            Status::Invisible => "Invisible",
        }
    }

    /// The menu's line under the name, where Discord has one.
    pub fn hint(self) -> Option<&'static str> {
        match self {
            Status::Dnd => Some("You will not receive notifications"),
            Status::Invisible => Some("You will appear offline"),
            _ => None,
        }
    }

    /// The status dot color (Discord's palette).
    pub fn color(self) -> &'static str {
        match self {
            Status::Online => theme::SUCCESS,
            Status::Idle => theme::WARNING,
            Status::Dnd => theme::DANGER,
            Status::Invisible => theme::TEXT_FAINT,
        }
    }

    /// The gateway's name for it (`WsClientMsg::SetStatus`).
    pub fn wire(self) -> &'static str {
        match self {
            Status::Online => "online",
            Status::Idle => "idle",
            Status::Dnd => "dnd",
            Status::Invisible => "invisible",
        }
    }

    /// From the gateway's name; anything unknown is Online.
    pub fn from_wire(s: &str) -> Self {
        Status::ALL.into_iter().find(|st| st.wire() == s).unwrap_or(Status::Online)
    }
}

impl Default for Status {
    /// A fresh user is Online: the default presence for a new `Signal<Status>`
    /// (e.g. a component's default-valued status prop) and for any user before
    /// they pick a different status.
    fn default() -> Self {
        Status::Online
    }
}

/// Unix seconds right now (wall clock) — from the runtime's installed time
/// source (`js Date` on web, `SystemTime` elsewhere). Used for message
/// timestamps of messages the user sends this session.
pub fn now_secs() -> i64 {
    runtime_shared::time::epoch_millis() / 1_000
}

#[cfg(test)]
mod tests {
    use super::Status;

    #[test]
    fn every_status_has_its_discord_profile_name() {
        assert_eq!(Status::Online.name(), "Online");
        assert_eq!(Status::Idle.name(), "Idle");
        assert_eq!(Status::Dnd.name(), "Do Not Disturb");
        assert_eq!(Status::Invisible.name(), "Invisible");
    }

    #[test]
    fn only_dnd_and_invisible_carry_a_menu_hint() {
        assert_eq!(Status::Dnd.hint(), Some("You will not receive notifications"));
        assert_eq!(Status::Invisible.hint(), Some("You will appear offline"));
        assert_eq!(Status::Online.hint(), None);
        assert_eq!(Status::Idle.hint(), None);
    }

    #[test]
    fn every_status_has_a_distinct_dot_color() {
        let colors = [
            Status::Online.color(),
            Status::Idle.color(),
            Status::Dnd.color(),
            Status::Invisible.color(),
        ];
        for (i, c) in colors.iter().enumerate() {
            assert!(!c.is_empty(), "status {i} has no color");
            assert_eq!(colors.iter().filter(|x| *x == c).count(), 1, "duplicate color {c}");
        }
    }

    #[test]
    fn wire_names_round_trip_for_every_status() {
        for st in Status::ALL {
            assert_eq!(Status::from_wire(st.wire()), st);
        }
        assert_eq!(Status::Online.wire(), "online");
        assert_eq!(Status::Idle.wire(), "idle");
        assert_eq!(Status::Dnd.wire(), "dnd");
        assert_eq!(Status::Invisible.wire(), "invisible");
    }

    #[test]
    fn an_unknown_or_differently_cased_wire_name_is_online() {
        // The gateway only ever sends the four lowercase names; anything
        // else (a typo, an empty field, a renamed status) must not panic or
        // invent a status.
        assert_eq!(Status::from_wire("bogus"), Status::Online);
        assert_eq!(Status::from_wire(""), Status::Online);
        assert_eq!(Status::from_wire("ONLINE"), Status::Online, "matching is exact");
        assert_eq!(Status::from_wire(" online"), Status::Online);
    }

    #[test]
    fn a_fresh_user_is_online() {
        assert_eq!(Status::default(), Status::Online);
        assert_eq!(Status::ALL.len(), 4);
        assert!(Status::ALL.contains(&Status::Online));
        assert!(Status::ALL.contains(&Status::Invisible));
    }
}
