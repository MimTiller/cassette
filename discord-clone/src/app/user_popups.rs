//! Discord's click / right-click on a user: a profile card (avatar, name,
//! role, member-since date, mutual servers, Message / Add Friend) and a user
//! context menu (Profile, Mention, Message, Close DM, friend and block actions,
//! moderation, Copy User ID). Both float at the press position over a
//! transparent full-window catcher that closes them.
//!
//! The open popup and the fetched profile live in `ShellState`
//! (`user_popup` / `user_profile`), owned by `app_shell`, so the async
//! profile fetch can always write its result.

use crate::card_head::{CardHead, CardNames, CardPart};
use crate::controls::CloseLayer;
use crate::member_roles::RolesPart;
use crate::menu::MenuItem;
use crate::moderation::{Act, Case};
use crate::presence_dot::{DotSize, PresenceDot};
use crate::styles::{CardBody, CardScroll, CARD_PX};
use crate::text_button::{ButtonKind, TextButton};
use crate::theme;
use super::*;

use crate::backend::UserProfile;
use runtime_core::{on_scope_drop, ViewHandle};

/// Which popup is open, for whom, and where it was opened (window
/// coordinates of the press).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum UserPopup {
    Card { user_id: i64, x: f32, y: f32 },
    Menu { user_id: i64, x: f32, y: f32 },
}

impl UserPopup {
    /// Whose popup it is.
    pub(crate) fn user_id(self) -> i64 {
        match self {
            UserPopup::Card { user_id, .. } | UserPopup::Menu { user_id, .. } => user_id,
        }
    }
}

/// The handles a user press needs, all `Copy`.
#[derive(Clone, Copy)]
pub(crate) struct UserPopupCtx {
    popup: Signal<Option<UserPopup>>,
    profile: Signal<Option<UserProfile>>,
    /// The server in front: the popup shows the person's roles in it, and what
    /// a moderator can do to them there.
    server: Memo<Option<i64>>,
    /// The conversation in front, where "Mention" writes.
    conversation: Memo<Option<i64>>,
    blocked: Signal<Vec<crate::blocks::BlockedUser>>,
    live_rev: Signal<u32>,
    /// The server's settings are open.
    server_settings: Signal<bool>,
    /// The direct messages are open, and the conversations in their list.
    directs_open: Signal<bool>,
    directs: Signal<Vec<crate::dms::Dm>>,
}

impl UserPopupCtx {
    pub(super) fn of(s: &ShellState) -> Self {
        UserPopupCtx {
            popup: s.user_popup,
            profile: s.user_profile,
            server: s.server_in_front,
            conversation: s.on_screen,
            blocked: s.blocked_users,
            live_rev: s.live_revision,
            server_settings: s.ss_open,
            directs_open: s.live_dm_mode,
            directs: s.live_dms,
        }
    }

    /// The conversation with `user_id` alone, if it is in the list that is in
    /// front.
    fn listed(self, user_id: i64) -> Option<i64> {
        let with_them = |dm: &&crate::dms::Dm| !dm.is_group && dm.participants.iter().any(|p| p.user_id == user_id);
        self.directs.with(|list| list.iter().find(with_them).map(|dm| dm.channel_id)).filter(|_| self.directs_open.get())
    }

    /// Open the card (or, with `menu`, the context menu) for `user_id` at
    /// window position (`x`, `y`), and fetch the profile it shows.
    pub(crate) fn open(self, user_id: i64, x: f32, y: f32, menu: bool) {
        self.popup.set(Some(if menu {
            UserPopup::Menu { user_id, x, y }
        } else {
            UserPopup::Card { user_id, x, y }
        }));
        self.fetch(user_id);
    }

    /// Open the card of `user_id` beside their row in a list: at its left, or
    /// where there is no room for a card, at its right.
    pub(super) fn open_beside(self, user_id: i64, row: Ref<ViewHandle>) {
        let row = row.with(|r| r.absolute_frame()).flatten().unwrap_or_default();
        let left = row.x - CARD_PX - 2.0 * WINDOW_EDGE;
        let x = if left > 0.0 { left } else { row.x + row.width + 2.0 * WINDOW_EDGE };
        self.open(user_id, x - PRESS_X, row.y + PRESS_Y, false);
    }

    /// Open the card of `user_id` under their name over a conversation.
    pub(crate) fn open_under(self, user_id: i64, name: Ref<ViewHandle>) {
        let name = name.with(|n| n.absolute_frame()).flatten().unwrap_or_default();
        let y = name.y + name.height + WINDOW_EDGE;
        self.open(user_id, name.x - PRESS_X, y + PRESS_Y, false);
    }

    /// Whether the card or the menu of `user_id` is open. Reactive.
    pub(crate) fn is_open_for(self, user_id: i64) -> bool {
        self.popup.get().is_some_and(|open| open.user_id() == user_id)
    }

    /// Fetch `user_id`'s profile again, if their card or menu is open.
    pub(crate) fn refresh(self, user_id: i64) {
        if self.is_open_for(user_id) {
            self.fetch(user_id);
        }
    }

    /// Fetch `user_id`'s profile; a different user's stale profile is
    /// cleared first so the popup never shows the wrong person.
    fn fetch(self, user_id: i64) {
        if self.profile.get().map(|p| p.user_id) != Some(user_id) {
            self.profile.set(None);
        }
        let server_id = self.server.get();
        runtime_core::spawn_then_in(
            // Anchored on the app shell: the profile signal lives there, and
            // a popup that closes tears down the node that started this fetch.
            &crate::app::shell_alive(),
            crate::backend::get_user_profile(user_id, server_id),
            move |result| {
                // It is closed by now, or somebody else's is open.
                if !self.is_open_for(user_id) {
                    return;
                }
                match result {
                    Ok(p) => self.profile.set(Some(p)),
                    // There is nothing to put on a card of them. Their menu
                    // does without a profile.
                    Err(why) => {
                        if matches!(self.popup.get(), Some(UserPopup::Card { .. })) {
                            self.popup.set(None);
                            crate::toast::failed(why);
                        }
                    }
                }
            },
        );
    }

    /// A press handler for a user's avatar or name: a press opens the card, a
    /// right press the context menu.
    pub(crate) fn on_press(self, user_id: i64) -> impl Fn(&TouchEvent) -> TouchResponse {
        crate::controls::on_press_or_menu(
            move |x, y| self.open(user_id, x, y, false),
            move |x, y| self.open(user_id, x, y, true),
        )
    }
}

/// The "Member since" line for the profile popover. A zero `created_at`
/// means the account-creation time is unknown, so the row shows only the
/// server-join date when one is known, and is omitted entirely otherwise.
fn member_since(created_at: i64, joined_server_at: Option<i64>) -> Option<String> {
    if created_at == 0 {
        return joined_server_at.map(|j| format!("joined this server {}", short_date(j)));
    }
    let created = short_date(created_at);
    Some(match joined_server_at {
        Some(j) => format!("{}  ·  joined this server {}", created, short_date(j)),
        None => created,
    })
}

/// The least room between a popup and the window's edge.
const WINDOW_EDGE: f32 = 8.0;
/// How far a popup opens to the right of a press, and how far above it.
const PRESS_X: f32 = 8.0;
const PRESS_Y: f32 = 16.0;

/// Keep a `w` x `h` box opened at (`x`, `y`) inside the window.
fn place(x: f32, y: f32, w: f32, h: f32) -> (f32, f32) {
    let vp = viewport_size().get();
    let left = (x + PRESS_X).min(vp.width - w - WINDOW_EDGE).max(WINDOW_EDGE);
    let top = (y - PRESS_Y).min(vp.height - h - WINDOW_EDGE).max(WINDOW_EDGE);
    (left, top)
}

/// Where a menu of the height `h` begins that a finger opened at `y`, in a
/// window of the height `window`: under the finger, which would hide it and is
/// still there, or over it where that leaves no room.
fn beside_finger(y: f32, h: f32, window: f32) -> f32 {
    let under = y + mobile::FINGER_PX;
    if under + h + WINDOW_EDGE <= window {
        under
    } else {
        (y - mobile::FINGER_PX - h).max(WINDOW_EDGE)
    }
}

pub(super) struct UserPopupsParts {
    pub(super) user_popup_el: Element,
}

pub(super) fn build(s: &ShellState) -> UserPopupsParts {
    let ShellState { on_dm_message: open_dm, profile_mode, user_popup, user_profile, .. } = s.clone();
    let ctx = UserPopupCtx::of(s);
    // Rebuilding a card starts its decoration and its effect over, so the key
    // holds what the popup shows and nothing that moves for other reasons (a
    // new message; the dot and the roles on a card follow by themselves). What
    // a menu offers depends on roles, which `names_version` covers.
    let presence_role = s.presence_role();
    let user_popup_el = switch(
        move || {
            let popup = user_popup.get()?;
            let profile = user_profile.get().filter(|p| p.user_id == popup.user_id());
            let roles = match popup {
                UserPopup::Card { .. } => 0,
                UserPopup::Menu { .. } => {
                    crate::mentions::revision();
                    crate::mentions::names_version()
                }
            };
            Some((popup, profile, roles))
        },
        move |open: &Option<(UserPopup, Option<UserProfile>, u64)>| {
            let Some((popup, profile, _roles)) = open.clone() else {
                return ui! { view(style = StyleRules { width: Some(px(0.0)), height: Some(px(0.0)), ..Default::default() }) {} };
            };
            let body = match popup {
                UserPopup::Card { x, y, .. } => profile_card(profile, x, y, ctx, open_dm.clone(), profile_mode, presence_role.clone()),
                UserPopup::Menu { user_id, x, y } => user_menu(user_id, profile, x, y, ctx, open_dm.clone()),
            };
            ui! {
                view(style = StyleRules {
                    position: Some(Position::Absolute),
                    left: Some(px(0.0)),
                    top: Some(px(0.0)),
                    width: Some(pct(100.0)),
                    height: Some(pct(100.0)),
                    ..Default::default()
                }) {
                    // Any press outside the popup closes it (the popup itself
                    // consumes its own presses).
                    CloseLayer(on_press = move || user_popup.set(None))
                    body
                }
            }
        },
    );
    UserPopupsParts { user_popup_el }
}

/// How tall a card is taken to be until it has been laid out.
const CARD_FIRST_H: f32 = 360.0;

fn profile_card(
    profile: Option<UserProfile>,
    x: f32,
    y: f32,
    ctx: UserPopupCtx,
    open_dm: Rc<dyn Fn(i64)>,
    profile_mode: Signal<bool>,
    presence_role: PresenceRole,
) -> Element {
    let effect = signal(profile.as_ref().and_then(|p| p.profile_effect.clone()));
    let banner = signal(profile.as_ref().and_then(|p| p.profile_banner.clone()));
    // Roles, a bio and shared servers each make a card taller, so where it
    // goes follows the height it really has.
    let height = signal(CARD_FIRST_H);
    let frame = move || {
        let (left, top) = place(x, y, CARD_PX, height.get());
        StyleRules {
            position: Some(Position::Absolute),
            left: Some(px(left)),
            top: Some(px(top)),
            width: Some(px(CARD_PX)),
            max_height: Some(px(viewport_size().get().height - 2.0 * WINDOW_EDGE)),
            background: Some(col(theme::BG_USER_PANEL)),
            overflow: Some(Overflow::Hidden),
            ..crate::style_helpers::popover_panel()
        }
    };
    let measure = move |card: &ViewHandle| {
        let sizes = card.on_layout(move |_, h| height.set(h));
        on_scope_drop(move || drop(sizes));
    };
    let Some(p) = profile else {
        return ui! {
            view(style = frame) {
                text(style = StyleRules { padding_top: Some(px(24.0)), padding_bottom: Some(px(24.0)), padding_left: Some(px(16.0)), color: Some(col(TEXT_MUTED)), ..Default::default() }) { "Loading…".to_string() }
            }
            .on_touch(|_| TouchResponse::CONSUMED)
        };
    };
    let since = member_since(p.created_at, p.joined_server_at);
    let mutual = p.mutual_servers.iter().map(|s| s.1.clone()).collect::<Vec<_>>().join(", ");
    let mutual_title = format!("Mutual servers — {}", p.mutual_servers.len());
    let user_id = p.user_id;
    let name = p.username.clone();
    let shown = p.display_name.clone().unwrap_or_else(|| p.username.clone());
    // The server that they are in, if it is in front.
    let server = ctx.server.get().filter(|_| p.server_role.is_some());
    // The action row: your own card edits your profile; anyone else's
    // offers Message plus the friend action that fits.
    let actions: Element = if p.relationship == "self" {
        ui! {
            TextButton(label = "Edit Profile", on_press = move || {
                ctx.popup.set(None);
                ctx.server_settings.set(false);
                profile_mode.set(true);
            })
        }
    } else {
        let blocked = p.blocked;
        let friend: Option<(&str, ButtonKind)> = match p.relationship.as_str() {
            _ if blocked => Some(("Unblock", ButtonKind::Secondary)),
            "none" => Some(("Add Friend", ButtonKind::Success)),
            "incoming" => Some(("Accept Request", ButtonKind::Success)),
            "outgoing" => Some(("Request Sent", ButtonKind::Secondary)),
            _ => None,
        };
        let waits = !blocked && p.relationship == "outgoing";
        let relationship = p.relationship.clone();
        let friend_name = name.clone();
        ui! {
            view(style = StyleRules { flex_direction: Some(FlexDirection::Row), gap: Some(px(8.0)), ..Default::default() }) {
                TextButton(label = "Message", wide = true, on_press = move || {
                    ctx.popup.set(None);
                    (open_dm)(user_id);
                })
                if let Some((label_text, kind)) = friend {
                    TextButton(
                        label = label_text,
                        kind = kind,
                        wide = true,
                        disabled = waits,
                        on_press = {
                            let relationship = relationship.clone();
                            let friend_name = friend_name.clone();
                            move || {
                                if blocked {
                                    block_action(false, user_id, ctx, None);
                                } else {
                                    friend_action(&relationship, user_id, friend_name.clone(), ctx, None);
                                }
                            }
                        },
                    )
                }
            }
        }
    };
    ui! {
        view(style = frame) {
            scroll_view(style = CardScroll()) {
                CardHead(name = name.clone(), banner = banner) {
                    PresenceDot(size = DotSize::Card, role = rx!(presence_role(user_id)), ring = theme::BG_USER_PANEL)
                }
                view(style = CardBody()) {
                    CardNames(shown = shown.clone(), username = name.clone())
                    if let Some(role) = &p.server_role {
                        text(style = StyleRules { font_size: Some(px(12.0)), color: Some(col(TEXT_MUTED)), margin_top: Some(px(2.0)), ..Default::default() }) { role.clone() }
                    }
                    if let Some(server) = server {
                        RolesPart(server = server, person = user_id)
                    }
                    CardPart(title = "About me", says = p.about.clone())
                    CardPart(title = "Member since", says = since.unwrap_or_default())
                    CardPart(title = mutual_title, says = mutual)
                    view(style = StyleRules { height: Some(px(16.0)), ..Default::default() }) {}
                    { actions }
                }
            }
            crate::profile_effects::EffectOverlay(effect, "profile-effect")
        }
        .on_mount(measure)
        .on_touch(|_| TouchResponse::CONSUMED)
    }
}

/// The friend entry in the menu of somebody the user stands in `relationship`
/// to, and what is said once it is done.
fn friend_entry(relationship: &str, name: &str) -> (&'static str, String) {
    match relationship {
        "none" => ("Add Friend", format!("Friend request sent to {name}")),
        "incoming" => ("Accept Friend Request", format!("{name} is now your friend")),
        "outgoing" => ("Cancel Friend Request", "Friend request cancelled".to_string()),
        _ => ("Remove Friend", format!("{name} is no longer your friend")),
    }
}

/// Send, accept, cancel or end a friendship, whichever fits `relationship`,
/// then refresh the profile so the card shows the new one. `said` goes into a
/// toast once it is done, for a menu that is gone by then. A refusal always does.
fn friend_action(relationship: &str, user_id: i64, username: String, ctx: UserPopupCtx, said: Option<String>) {
    let relationship = relationship.to_string();
    runtime_core::spawn_then_in(
        // Anchored on the app shell: the follow-up refresh writes the shell's
        // profile signal, and this fires from the popup that closes over it.
        &crate::app::shell_alive(),
        async move {
            match relationship.as_str() {
                "none" => crate::backend::send_friend_request(username).await,
                "incoming" => crate::backend::accept_friend_request(user_id).await,
                "outgoing" => crate::backend::decline_or_cancel(user_id).await,
                _ => crate::backend::remove_friend(user_id).await,
            }
        },
        move |result| {
            match (result, said) {
                (Err(why), _) => crate::toast::failed(why),
                (Ok(_), Some(said)) => crate::toast::done(said),
                (Ok(_), None) => {}
            }
            ctx.refresh(user_id);
        },
    );
}

/// Block or unblock somebody. `said` is for a menu, as in [`friend_action`].
fn block_action(block: bool, user_id: i64, ctx: UserPopupCtx, said: Option<String>) {
    crate::blocks::set_blocked(user_id, block, ctx.blocked, ctx.live_rev, move || {
        if let Some(said) = said {
            crate::toast::done(said);
        }
        ctx.refresh(user_id);
    });
}

const MENU_W: f32 = 220.0;

fn user_menu(
    user_id: i64,
    profile: Option<UserProfile>,
    x: f32,
    y: f32,
    ctx: UserPopupCtx,
    open_dm: Rc<dyn Fn(i64)>,
) -> Element {
    // (label, red, action); `None` is a divider.
    let mut items: Vec<Option<(String, bool, Rc<dyn Fn()>)>> = Vec::new();
    let close = move || ctx.popup.set(None);
    items.push(Some(("Profile".to_string(), false, Rc::new(move || ctx.open(user_id, x, y, false)))));
    let name = profile.as_ref().map(|p| p.username.clone());
    let me = profile.as_ref().is_some_and(|p| p.relationship == "self");
    if let (Some(name), Some(conversation)) = (name, ctx.conversation.get()) {
        items.push(Some(("Mention".to_string(), false, Rc::new(move || {
            close();
            drafts::add(conversation, &format!("@{name} "));
        }))));
    }
    if let Some(p) = profile.as_ref().filter(|_| !me) {
        let dm = open_dm.clone();
        items.push(Some(("Message".to_string(), false, Rc::new(move || {
            close();
            (dm)(user_id);
        }))));
        if let Some(conversation) = ctx.listed(user_id) {
            items.push(Some(("Close DM".to_string(), false, Rc::new(move || {
                close();
                crate::live_dm_view::close_dm(conversation);
            }))));
        }
        items.push(None);
        let shown = crate::auth::shown_name(&p.username);
        let blocked = p.blocked;
        if !blocked {
            let (label, said) = friend_entry(&p.relationship, &shown);
            let (rel, uname) = (p.relationship.clone(), p.username.clone());
            items.push(Some((label.to_string(), p.relationship == "friends", Rc::new(move || {
                friend_action(&rel, user_id, uname.clone(), ctx, Some(said.clone()));
                close();
            }))));
        }
        let (block_label, block_said) =
            if blocked { ("Unblock", format!("{shown} is no longer blocked")) } else { ("Block", format!("{shown} is blocked")) };
        items.push(Some((block_label.to_string(), !blocked, Rc::new(move || {
            block_action(!blocked, user_id, ctx, Some(block_said.clone()));
            close();
        }))));
        // Moderation, for someone holding the permission and acting on a
        // member ranked below them (the backend enforces the same rules).
        use discord_server::permissions::Permissions as P;
        let is_member = crate::mentions::username_of(user_id).is_some();
        let server = ctx.server.get().filter(|_| is_member && crate::mentions::my_rank().outranks(crate::mentions::rank_of(user_id)));
        if let Some(server_id) = server {
            let allowed = [(Act::Kick, P::KICK_MEMBERS), (Act::TimeOut, P::MODERATE_MEMBERS), (Act::Ban, P::BAN_MEMBERS)]
                .into_iter()
                .filter(|&(_, needs)| crate::mentions::can(needs));
            let mut acts = allowed.map(|(act, _)| {
                let ask = move || {
                    close();
                    crate::moderation::ask(Case { act, server_id, user_id });
                };
                Some((format!("{} {shown}", act.name()), act != Act::TimeOut, Rc::new(ask) as Rc<dyn Fn()>))
            }).peekable();
            if acts.peek().is_some() {
                items.push(None);
            }
            items.extend(acts);
            // Giving the server away is offered in its settings only.
            if ctx.server_settings.get() && crate::mentions::my_rank() == discord_server::permissions::Rank::Owner {
                items.push(Some(("Transfer Ownership".to_string(), true, Rc::new(move || {
                    close();
                    crate::members_settings::ask_transfer(server_id, user_id, &shown);
                }))));
            }
        }
    }
    items.push(None);
    items.push(Some(("Copy User ID".to_string(), false, Rc::new(move || {
        crate::toast::copy(user_id.to_string(), "User ID copied");
        close();
    }))));

    // About how tall it will be, to place it: a row or a line with the gap
    // after it, and the panel's own padding.
    let est_h = items.iter().map(|i| if i.is_some() { 34.0 } else { 11.0 }).sum::<f32>() + 14.0;
    let (left, top) = place(x, y, MENU_W, est_h);
    let top = if mobile::by_touch() { beside_finger(y, est_h, viewport_size().get().height) } else { top };
    let rows: Vec<Element> = items.into_iter().map(|item| match item {
        None => ui! { view(style = crate::styles::MenuDivider()) {} },
        Some((label, red, action)) => ui! {
            MenuItem(test_id = "user-menu-action", label = label, danger = red, on_press = move || (action)())
        },
    }).collect();
    ui! {
        view(style = StyleRules {
            position: Some(Position::Absolute),
            left: Some(px(left)),
            top: Some(px(top)),
            width: Some(px(MENU_W)),
            ..crate::style_helpers::menu_panel()
        }) { rows }
        .on_touch(|_| TouchResponse::CONSUMED)
    }
}

#[cfg(test)]
mod user_popup_tests {
    use super::{beside_finger, member_since};

    #[test]
    fn a_menu_stays_clear_of_the_finger_that_opened_it() {
        assert_eq!(beside_finger(100.0, 300.0, 844.0), 120.0);
        assert_eq!(beside_finger(700.0, 300.0, 844.0), 380.0);
        // Room on neither side: the menu is whole.
        assert_eq!(beside_finger(200.0, 300.0, 390.0), 8.0);
    }

    #[test]
    fn member_since_omits_epoch_created_at() {
        // No account-creation time and no join date: the whole row is omitted.
        assert_eq!(member_since(0, None), None);
        // Epoch created_at but a join date: joined-only, never the epoch date.
        let joined_only = member_since(0, Some(1_700_000_000_000)).expect("join date renders");
        assert!(joined_only.starts_with("joined this server "));
        assert!(!joined_only.contains('·'));
        // A real created_at keeps the current combined string.
        let combined = member_since(1_600_000_000_000, Some(1_700_000_000_000)).expect("dates render");
        assert!(combined.contains('·'));
        assert!(combined.contains("joined this server"));
        // A real created_at with no join date: just the created date.
        let created_only = member_since(1_600_000_000_000, None).expect("created date renders");
        assert!(!created_only.contains('·'));
        assert!(!created_only.contains("joined"));
    }
}
