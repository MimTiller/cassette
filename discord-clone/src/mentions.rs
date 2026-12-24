//! What the message list needs to draw mentions and role colours for the
//! active server: its members, its named roles and who holds them, which
//! loaded messages mention the signed-in user, and how to open a user's
//! card from a mention. It also holds what the signed-in user may do there
//! ([`can`], [`can_in`], [`can_here`], [`my_rank`], [`rank_of`]), which
//! decides which controls show; the server enforces the same rules.
//!
//! The data lives here (one active server at a time) rather than being
//! threaded through every row builder; the server switch effect fills it,
//! and a `RolesChanged` gateway frame refreshes it. Changing it bumps the
//! message list's revision signal so rows redraw.

use discord_server::permissions::{Permissions, Rank};
use discord_server::server_roles::MentionSeg;
use crate::backend::{MyPermissions, RolesSnapshot, CustomRole};
use runtime_core::Signal;
use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;

#[derive(Default)]
struct Ctx {
    server_id: Option<i64>,
    users: Vec<(i64, String)>,
    /// The server owner's user id.
    owner_id: Option<i64>,
    /// What the signed-in user may do in the server (`None` until fetched).
    perms: Option<MyPermissions>,
    /// Bumped when `perms` changes, so reactive reads of [`can`] redraw.
    perms_rev: Option<Signal<u32>>,
    /// Bumped when how someone looks changes (see [`people_revision`]).
    people_rev: Option<Signal<u32>>,
    /// The open channel, for [`can_here`].
    channel: Option<Signal<Option<i64>>>,
    roles: RolesSnapshot,
    mentions_me: HashSet<i64>,
    rev: Option<Signal<u32>>,
    /// Counts changes to names, members and roles (see [`names_version`]).
    names_version: u64,
    open_user: Option<Rc<dyn Fn(i64, f32, f32)>>,
    open_user_menu: Option<Rc<dyn Fn(i64, f32, f32)>>,
}

thread_local! {
    static CTX: RefCell<Ctx> = RefCell::new(Ctx::default());
}

fn with<R>(f: impl FnOnce(&mut Ctx) -> R) -> R {
    CTX.with(|c| f(&mut c.borrow_mut()))
}

fn bump() {
    let rev = with(|c| {
        c.names_version += 1;
        c.rev
    });
    // A name can be recorded on the login screen, where the last shell's
    // signals are gone.
    if let Some(rev) = rev.filter(|rev| rev.is_alive()) {
        rev.set(rev.get() + 1);
    }
}

/// How many times names, members or roles have changed. Unlike
/// [`revision`] (the message list's counter, bumped by every message), this
/// only moves when what a row shows about its author can change.
pub fn names_version() -> u64 {
    with(|c| c.names_version)
}

/// Read the revision signal, so a reactive closure that calls this redraws
/// when names, roles or members change.
pub fn revision() -> u32 {
    with(|c| c.rev).map(|rev| rev.get()).unwrap_or(0)
}

/// Read the people revision, so a reactive closure that calls this redraws
/// when anyone's picture, display name or decoration changes. Unlike
/// [`revision`], a new message does not move it.
pub fn people_revision() -> u32 {
    with(|c| c.people_rev).filter(|rev| rev.is_alive()).map(|rev| rev.get()).unwrap_or(0)
}

/// The signed-in account's username, for a reactive closure: it can change.
pub(crate) fn my_username() -> String {
    people_revision();
    crate::auth::current_username()
}

/// Redraw everything that shows how a person looks (the people registry in
/// `crate::auth` calls this when an entry changes).
pub fn people_changed() {
    if let Some(rev) = with(|c| c.people_rev).filter(|rev| rev.is_alive()) {
        rev.update(|n| n + 1);
    }
}

/// Start with no server (once, from `app_shell`: someone else may have signed
/// in). `rev` is the message list's revision signal, bumped whenever roles
/// change.
pub fn install(rev: Signal<u32>) {
    let perms_rev = runtime_core::signal(0u32);
    let people_rev = runtime_core::signal(0u32);
    with(|c| {
        *c = Ctx { rev: Some(rev), perms_rev: Some(perms_rev), people_rev: Some(people_rev), ..Default::default() };
    });
}

/// The open channel's signal, which [`can_here`] reads.
pub fn install_channel(channel: Signal<Option<i64>>) {
    with(|c| c.channel = Some(channel));
}

/// How a mention opens a user's card (set by the message list).
pub fn set_open_user(f: Rc<dyn Fn(i64, f32, f32)>) {
    with(|c| c.open_user = Some(f));
}

pub fn open_user(user_id: i64, x: f32, y: f32) {
    if let Some(f) = with(|c| c.open_user.clone()) {
        f(user_id, x, y);
    }
}

/// How the DM screen opens a user's context menu (set by the message list).
pub fn set_open_user_menu(f: Rc<dyn Fn(i64, f32, f32)>) {
    with(|c| c.open_user_menu = Some(f));
}

pub fn open_user_menu(user_id: i64, x: f32, y: f32) {
    if let Some(f) = with(|c| c.open_user_menu.clone()) {
        f(user_id, x, y);
    }
}

/// A press handler for `user_id`'s avatar or name: a press opens their card, a
/// right press their menu.
pub fn author_press(user_id: i64) -> Rc<dyn Fn(&runtime_core::TouchEvent) -> runtime_core::TouchResponse> {
    Rc::new(crate::controls::on_press_or_menu(
        move |x, y| open_user(user_id, x, y),
        move |x, y| open_user_menu(user_id, x, y),
    ))
}

/// The active server's members. Switching servers drops the old server's
/// roles and permissions until [`load_roles`] fetches the new ones; returns
/// whether it switched.
fn set_members(server_id: Option<i64>, members: &[discord_server::server_settings::MemberInfo]) -> bool {
    let switched = with(|c| {
        let switched = c.server_id != server_id;
        if Some(c.roles.server_id) != server_id {
            c.roles = RolesSnapshot::default();
        }
        if switched {
            c.perms = None;
        }
        c.server_id = server_id;
        c.users = members.iter().map(|m| (m.user_id, m.username.clone())).collect();
        // `role` only still marks the owner.
        c.owner_id = members.iter().find(|m| m.role == "owner").map(|m| m.user_id);
        switched
    });
    if switched {
        bump_perms();
    }
    switched
}

/// A freshly fetched roster for `server_id`: record it, then redraw. The
/// first roster for a server (entering it from the rail, creating it, a
/// refresh) also fetches its roles and the signed-in user's permissions.
pub fn members_loaded(server_id: i64, members: &[discord_server::server_settings::MemberInfo]) {
    let switched = set_members(Some(server_id), members);
    bump();
    if switched {
        load_roles(server_id);
    }
}

/// Fetch `server_id`'s roles and the signed-in user's permissions there,
/// then redraw. Runs on entering a server and on every `RolesChanged`.
pub fn load_roles(server_id: i64) {
    crate::notif_prefs::load();
    crate::custom_emoji::load(server_id);
    runtime_core::spawn_then_in(
        // Anchored on the app shell: the revision signals written below were
        // installed by app_shell, and this runs from short-lived handlers
        // (a row tap, a gateway frame) whose own nodes die before the reply.
        &crate::app::shell_alive(),
        async move {
            let snap = crate::backend::server_roles(server_id).await;
            let mine = crate::backend::my_permissions(server_id).await;
            (snap, mine)
        },
        move |result| {
            let (snap, mine) = result;
            if let Ok(snap) = snap {
                with(|c| c.roles = snap);
                bump();
            }
            if let Ok(mine) = mine {
                if apply_perms(mine) {
                    bump();
                }
            }
        },
    );
}

/// Store `mine` as the signed-in user's permissions if it is for the server on
/// screen, and redraw what reads them. True when it was applied.
fn apply_perms(mine: MyPermissions) -> bool {
    let current = with(|c| {
        let current = c.server_id.is_none_or(|s| s == mine.server_id);
        if current {
            c.perms = Some(mine);
        }
        current
    });
    if current {
        bump_perms();
    }
    current
}

/// Re-read only the signed-in user's permissions for `server_id`. Their
/// per-channel list is a snapshot: a channel made (or removed, or whose
/// overwrites changed) after it was taken is simply not in it, and `can_in`
/// answers "no" for a channel it does not list - which put the "no permission to
/// send" cover over the composer of every channel created after entering the
/// server. Call this wherever the channel list is re-read.
pub fn reload_perms(server_id: i64) {
    runtime_core::spawn_then_in(
        &crate::app::shell_alive(),
        async move { crate::backend::my_permissions(server_id).await },
        move |mine| {
            if let Ok(mine) = mine {
                if apply_perms(mine) {
                    bump();
                }
            }
        },
    );
}

fn bump_perms() {
    if let Some(rev) = with(|c| c.perms_rev) {
        rev.set(rev.get() + 1);
    }
}

/// Read the permissions' revision, so a reactive closure redraws when they
/// change.
fn track_perms() {
    if let Some(rev) = with(|c| c.perms_rev) {
        rev.get();
    }
}

/// Whether the signed-in user's permissions for the active server have
/// loaded (controls that are normally there wait for them before hiding).
pub fn perms_known() -> bool {
    track_perms();
    with(|c| c.perms.is_some())
}

/// Whether the signed-in user has `perm` server-wide in the active server.
pub fn can(perm: Permissions) -> bool {
    track_perms();
    with(|c| c.perms.as_ref().is_some_and(|p| p.server.contains(perm)))
}

/// Whether the signed-in user has `perm` in `channel_id`.
pub fn can_in(channel_id: i64, perm: Permissions) -> bool {
    track_perms();
    with(|c| {
        c.perms.as_ref().is_some_and(|p| {
            p.channels.iter().any(|(id, have)| *id == channel_id && have.contains(perm))
        })
    })
}

/// The open channel.
pub fn here() -> Option<i64> {
    with(|c| c.channel).and_then(|ch| ch.get())
}

/// Whether the signed-in user has `perm` in the open channel.
pub fn can_here(perm: Permissions) -> bool {
    here().is_some_and(|id| can_in(id, perm))
}

/// Whether the signed-in user is known to lack `perm` in the open channel. That
/// is not known before the permissions have loaded, nor for a channel that was
/// made since.
pub fn denied_here(perm: Permissions) -> bool {
    here().is_some_and(|id| denied_in(id, perm))
}

fn denied_in(channel_id: i64, perm: Permissions) -> bool {
    track_perms();
    with(|c| {
        c.perms.as_ref().is_some_and(|p| {
            p.channels.iter().any(|(id, have)| *id == channel_id && !have.contains(perm))
        })
    })
}

/// The signed-in user's standing in the active server.
pub fn my_rank() -> Rank {
    track_perms();
    with(|c| c.perms.as_ref().map_or(Rank::Everyone, |p| p.rank))
}

/// Whether the signed-in user may change a role at `position`: the owner any,
/// everybody else those below their own.
pub fn reaches(position: i64) -> bool {
    my_rank().outranks(Rank::Role(position))
}

/// Whether the signed-in user may change `user_id`'s roles: the owner
/// everybody's, their own too, and others those of whoever stands below them.
/// The server also wants the permission to kick for it.
pub(crate) fn gives_roles_to(user_id: i64) -> bool {
    let mine = my_rank();
    can(Permissions::MANAGE_ROLES)
        && can(Permissions::KICK_MEMBERS)
        && (mine == Rank::Owner || mine.outranks(rank_of(user_id)))
}

/// `user_id`'s standing in the active server: owner, else their highest
/// role's position, else plain member.
pub fn rank_of(user_id: i64) -> Rank {
    with(|c| rank_in(&c.roles, c.owner_id, user_id))
}

fn rank_in(roles: &RolesSnapshot, owner_id: Option<i64>, user_id: i64) -> Rank {
    Rank::of(owner_id == Some(user_id), roles.roles_of(user_id).into_iter().map(|r| r.position))
}

pub fn server_id() -> Option<i64> {
    with(|c| c.server_id)
}

pub fn roles() -> RolesSnapshot {
    with(|c| c.roles.clone())
}

/// Whether the signed-in user's `@everyone` / `@here` notify anyone.
pub fn can_mention_everyone() -> bool {
    can(Permissions::MENTION_EVERYONE)
}

/// Split message text into text and mentions for the active server.
pub fn segments(text: &str) -> Vec<MentionSeg> {
    if !text.contains('@') {
        return vec![MentionSeg::Text(text.to_string())];
    }
    with(|c| discord_server::server_roles::segments(text, &c.users, &c.roles.roles))
}

/// `text` with its mentions taken out (to judge whether the rest is Markdown).
pub fn without_mentions(text: &str) -> String {
    segments(text)
        .into_iter()
        .filter_map(|s| match s {
            MentionSeg::Text(t) => Some(t),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// `text` with the people it mentions under the names a message shows for them,
/// for where it stands as plain text.
pub fn with_shown_names(text: &str) -> String {
    segments(text)
        .into_iter()
        .map(|s| match s {
            MentionSeg::Text(t) => t,
            MentionSeg::Everyone(name) | MentionSeg::Role { name, .. } => format!("@{name}"),
            MentionSeg::User { name, .. } => format!("@{}", crate::auth::shown_name(&name)),
        })
        .collect()
}

/// The role colour for `username`'s name, if they hold a coloured role.
pub fn name_color(username: &str) -> Option<String> {
    with(|c| {
        let id = c.users.iter().find(|(_, n)| n == username)?.0;
        c.roles.color_of(id).map(str::to_string)
    })
}

/// The roles `user_id` holds in the active server, highest first.
pub fn roles_of(user_id: i64) -> Vec<CustomRole> {
    with(|c| c.roles.roles_of(user_id).into_iter().cloned().collect())
}

/// Record whether a loaded message mentions the signed-in user.
pub fn mark_message(message_id: i64, mentions_me: bool) {
    with(|c| {
        if mentions_me {
            c.mentions_me.insert(message_id);
        } else {
            c.mentions_me.remove(&message_id);
        }
    });
}

pub fn mentions_me(message_id: i64) -> bool {
    with(|c| c.mentions_me.contains(&message_id))
}

/// Something an `@` can name.
#[derive(Clone, Debug, PartialEq)]
pub enum Mentionable {
    /// A member, by handle.
    Member(String),
    Everyone,
    /// Everyone who is online.
    Here,
    Role(String),
}

impl Mentionable {
    /// What stands after the `@`.
    pub fn name(&self) -> &str {
        match self {
            Mentionable::Member(name) | Mentionable::Role(name) => name,
            Mentionable::Everyone => "everyone",
            Mentionable::Here => "here",
        }
    }

    /// Whether a word that begins like this can become this name. Somebody is
    /// found by the name that shows as well as by the handle.
    pub fn begins_with(&self, start: &str) -> bool {
        let start = start.to_lowercase();
        let shown = match self {
            Mentionable::Member(handle) => crate::auth::shown_name(handle).to_lowercase(),
            _ => String::new(),
        };
        self.name().to_lowercase().starts_with(&start) || shown.starts_with(&start)
    }
}

/// What `@` can complete to: members, then `everyone` / `here`, then roles
/// (only the mentionable ones unless the user may mention everyone). Roles
/// can share a name, which is all that an `@` says of them, so it is there
/// once.
pub fn completion_pool() -> Vec<Mentionable> {
    let everyone = can_mention_everyone();
    with(|c| {
        let mut members: Vec<&String> = c.users.iter().map(|(_, handle)| handle).collect();
        members.sort_by_key(|handle| handle.to_lowercase());
        let mut roles: Vec<&String> = Vec::new();
        for role in c.roles.roles.iter().filter(|r| everyone || r.mentionable) {
            if !roles.contains(&&role.name) {
                roles.push(&role.name);
            }
        }
        members
            .into_iter()
            .map(|handle| Mentionable::Member(handle.clone()))
            .chain([Mentionable::Everyone, Mentionable::Here])
            .chain(roles.into_iter().map(|name| Mentionable::Role(name.clone())))
            .collect()
    })
}

/// The user ids of the active server's members.
pub fn member_ids() -> Vec<i64> {
    with(|c| c.users.iter().map(|(id, _)| *id).collect())
}

/// The username of member `user_id` in the active server.
pub fn username_of(user_id: i64) -> Option<String> {
    with(|c| c.users.iter().find(|(id, _)| *id == user_id).map(|(_, n)| n.clone()))
}

/// Redraw everything that shows names (after a display name changed).
pub fn names_changed() {
    bump();
}

/// `#rrggbb` at `alpha`, as `rgba(…)` (for tinted role pills).
pub fn tint(hex: &str, alpha: f32) -> String {
    let h = hex.trim_start_matches('#');
    let v = |i: usize| u8::from_str_radix(h.get(i..i + 2).unwrap_or("00"), 16).unwrap_or(0);
    format!("rgba({}, {}, {}, {alpha})", v(0), v(2), v(4))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn role(id: i64, position: i64) -> CustomRole {
        CustomRole {
            id,
            server_id: 1,
            name: format!("r{id}"),
            color: String::new(),
            mentionable: false, hoist: false,
            position,
            permissions: Permissions::NONE,
        }
    }

    #[test]
    fn rank_comes_from_owner_then_highest_role() {
        let snap = RolesSnapshot {
            server_id: 1,
            roles: vec![role(10, 3), role(11, 1)],
            assignments: vec![(2, 11), (3, 10), (3, 11)],
            ..Default::default()
        };
        assert_eq!(rank_in(&snap, Some(1), 1), Rank::Owner);
        assert_eq!(rank_in(&snap, Some(1), 2), Rank::Role(1));
        assert_eq!(rank_in(&snap, Some(1), 3), Rank::Role(3));
        assert_eq!(rank_in(&snap, Some(1), 4), Rank::Everyone);
        assert!(Rank::Role(3).outranks(rank_in(&snap, Some(1), 2)));
        assert!(!rank_in(&snap, Some(1), 2).outranks(Rank::Role(1)));
    }

    #[test]
    fn tint_reads_hex() {
        assert_eq!(tint("#e91e63", 0.1), "rgba(233, 30, 99, 0.1)");
    }

    #[test]
    fn tint_accepts_bare_hex_and_an_alpha_of_any_shape() {
        // The '#' is optional; an untrimmed role colour still parses.
        assert_eq!(tint("e91e63", 0.5), "rgba(233, 30, 99, 0.5)");
        // The alpha is interpolated verbatim, whatever it looks like.
        assert_eq!(tint("#000000", 1.0), "rgba(0, 0, 0, 1)");
        assert_eq!(tint("#ff00ff", 0.25), "rgba(255, 0, 255, 0.25)");
    }

    #[test]
    fn tint_survives_a_short_or_bogus_hex() {
        // A missing pair reads as 00 and a non-hex digit as 0 — the pill may
        // lose its colour tint, but nothing may panic.
        assert_eq!(tint("#fff", 0.1), "rgba(255, 0, 0, 0.1)");
        assert_eq!(tint("", 0.1), "rgba(0, 0, 0, 0.1)");
        assert_eq!(tint("#zzzzzz", 0.1), "rgba(0, 0, 0, 0.1)");
        assert_eq!(tint("#gggggg", 0.1), "rgba(0, 0, 0, 0.1)");
    }

    /// The permission helpers read the thread-local CTX. No other test in
    /// this binary writes it (the installers that do all spawn RPCs, which
    /// never answer in a test), so writing it here is safe; the state is
    /// reset to the default afterwards so a later test in the same binary
    /// sees the untouched state.
    fn with_ctx(f: impl FnOnce()) {
        let installed = Ctx {
            server_id: Some(1),
            users: vec![(7, "ada".into()), (8, "bob".into())],
            owner_id: Some(7),
            perms: Some(discord_server::permissions::MyPermissions {
                server_id: 1,
                server: Permissions::MANAGE_MESSAGES.union(Permissions::MENTION_EVERYONE),
                channels: vec![(42, Permissions::SEND_MESSAGES)],
                rank: Rank::Role(3),
            }),
            channel: None,
            roles: RolesSnapshot {
                server_id: 1,
                // r10 is coloured, so ada (its holder) resolves a name colour.
                roles: vec![CustomRole { color: "#e91e63".into(), ..role(10, 5) }],
                assignments: vec![(7, 10)],
                ..Default::default()
            },
            ..Default::default()
        };
        CTX.with(|c| *c.borrow_mut() = installed);
        f();
        CTX.with(|c| *c.borrow_mut() = Ctx::default());
    }

    #[test]
    fn server_wide_permissions_are_read_from_the_snapshot() {
        with_ctx(|| {
            assert!(can(Permissions::MANAGE_MESSAGES));
            assert!(can(Permissions::MENTION_EVERYONE));
            assert!(can_mention_everyone());
            assert!(!can(Permissions::BAN_MEMBERS), "not in the snapshot");
        });
    }

    #[test]
    fn a_channel_made_after_the_snapshot_is_covered_once_permissions_are_reloaded() {
        with_ctx(|| {
            // The snapshot knows channel 42 only; 77 was created afterwards.
            assert!(!can_in(77, Permissions::SEND_MESSAGES), "not listed yet: the stale-cache state");
            let fresh = discord_server::permissions::MyPermissions {
                server_id: 1,
                server: Permissions::MANAGE_MESSAGES,
                channels: vec![(42, Permissions::SEND_MESSAGES), (77, Permissions::SEND_MESSAGES)],
                rank: Rank::Role(3),
            };
            assert!(apply_perms(fresh), "for the server on screen");
            assert!(can_in(77, Permissions::SEND_MESSAGES), "the new channel is listed after the reload");
            assert!(can_in(42, Permissions::SEND_MESSAGES), "the old one is kept");
        });
    }

    #[test]
    fn permissions_for_another_server_are_not_applied() {
        with_ctx(|| {
            let other = discord_server::permissions::MyPermissions {
                server_id: 2,
                server: Permissions::NONE,
                channels: vec![(99, Permissions::SEND_MESSAGES)],
                rank: Rank::Everyone,
            };
            assert!(!apply_perms(other), "a late answer for a server we left is dropped");
            assert!(!can_in(99, Permissions::SEND_MESSAGES));
            assert!(can_in(42, Permissions::SEND_MESSAGES), "still the server on screen");
        });
    }

    #[test]
    fn channel_permissions_come_from_the_channels_list() {
        with_ctx(|| {
            assert!(can_in(42, Permissions::SEND_MESSAGES));
            assert!(!can_in(42, Permissions::BAN_MEMBERS), "only SEND_MESSAGES there");
            assert!(!can_in(99, Permissions::SEND_MESSAGES), "a channel not in the list");
            assert!(!can_in(99, Permissions::NONE), "an unknown channel grants nothing");
        });
    }

    #[test]
    fn a_channel_not_in_the_list_neither_grants_nor_denies() {
        with_ctx(|| {
            assert!(!denied_in(42, Permissions::SEND_MESSAGES));
            assert!(denied_in(42, Permissions::BAN_MEMBERS));
            assert!(!denied_in(99, Permissions::SEND_MESSAGES));
        });
        assert!(!denied_in(42, Permissions::SEND_MESSAGES), "nor does anything before the permissions load");
    }

    #[test]
    fn my_rank_is_the_snapshot_rank() {
        with_ctx(|| {
            assert_eq!(my_rank(), Rank::Role(3));
        });
    }

    #[test]
    fn before_permissions_load_nothing_is_granted() {
        // The default CTX (nothing installed, no fetch answered yet).
        assert!(!can(Permissions::MANAGE_MESSAGES));
        assert!(!can_in(42, Permissions::SEND_MESSAGES));
        assert_eq!(my_rank(), Rank::Everyone);
        assert!(!perms_known());
    }

    #[test]
    fn a_user_name_resolves_to_their_role_colour() {
        with_ctx(|| {
            // ada holds r10, which is coloured.
            assert_eq!(name_color("ada").as_deref(), Some("#e91e63"));
            // bob holds no roles, and a non-member has none either.
            assert_eq!(name_color("bob"), None);
            assert_eq!(name_color("nobody"), None);
        });
    }

    #[test]
    fn member_lookups_go_by_id_and_name() {
        with_ctx(|| {
            assert_eq!(member_ids(), vec![7, 8]);
            assert_eq!(username_of(7).as_deref(), Some("ada"));
            assert_eq!(username_of(8).as_deref(), Some("bob"));
            assert_eq!(username_of(99), None);
        });
    }

    #[test]
    fn mention_marking_round_trips() {
        with_ctx(|| {
            assert!(!mentions_me(5));
            mark_message(5, true);
            assert!(mentions_me(5));
            mark_message(5, false);
            assert!(!mentions_me(5));
            // Marking an unmarked message is a no-op, not an error.
            mark_message(6, false);
            assert!(!mentions_me(6));
        });
    }

    #[test]
    fn the_completion_pool_lists_members_then_channels_then_roles() {
        with_ctx(|| {
            // The signed-in user may mention everyone, so the roles join too.
            // Two have one name.
            with(|c| c.roles.roles.extend([role(11, 4), CustomRole { name: "r10".into(), ..role(12, 3) }]));
            let names: Vec<String> = completion_pool().iter().map(|m| m.name().to_string()).collect();
            assert_eq!(names, ["ada", "bob", "everyone", "here", "r10", "r11"]);
        });
    }

    #[test]
    fn plain_text_names_people_as_a_message_does() {
        with_ctx(|| {
            crate::auth::remember_display_name("ada", Some("Ada L.".into()));
            assert_eq!(with_shown_names("@ada and @bob, ask @r10"), "@Ada L. and @bob, ask @r10");
            assert_eq!(with_shown_names("ada@example.com, @everyone"), "ada@example.com, @everyone");
            crate::auth::remember_display_name("ada", None);
        });
    }

    #[test]
    fn a_word_finds_a_member_by_either_name() {
        let ada = Mentionable::Member("al1815".into());
        crate::auth::remember_people([("al1815".to_string(), crate::auth::Person { display_name: Some("Ada".into()), ..Default::default() })]);
        assert!(ada.begins_with("") && ada.begins_with("AL") && ada.begins_with("ad"));
        assert!(!ada.begins_with("1815"));
        assert!(Mentionable::Everyone.begins_with("ev") && !Mentionable::Here.begins_with("ev"));
    }
}
