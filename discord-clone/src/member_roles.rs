//! The roles on somebody's profile card. Whoever may change them gets a switch
//! for each role that they can give.

use std::cell::Cell;

use discord_server::server_roles::CustomRole;
use icons_lucide::{CHECK, PENCIL};
use runtime_core::{component, effect, memo, rx, signal, ui, untrack, Element, Signal};

use crate::icon_button::{IconButton, IconButtonSize};
use crate::mentions;
use crate::role_chip::{RoleChip, RoleSwitch};
use crate::styles::{CardHeading, CardLabel, CardRoles};

/// The roles that somebody is to hold in a server.
#[derive(Clone, Debug, PartialEq)]
struct Asked {
    server: i64,
    person: i64,
    roles: Vec<i64>,
    /// The server was told.
    sent: bool,
}

impl Asked {
    fn is_for(&self, server: i64, person: i64) -> bool {
        (self.server, self.person) == (server, person)
    }
}

/// What was asked for `person`, if anything was.
fn roles_asked(asked: &[Asked], server: i64, person: i64) -> Option<Vec<i64>> {
    asked.iter().find(|one| one.is_for(server, person)).map(|one| one.roles.clone())
}

/// `asked` without what is for `person`.
fn others(asked: &[Asked], server: i64, person: i64) -> Vec<Asked> {
    asked.iter().filter(|one| !one.is_for(server, person)).cloned().collect()
}

/// `asked` after a press that gives `role` to `person`, or takes it if they
/// have it. `known` are their roles as far as the server has told.
fn pressed(asked: &[Asked], server: i64, person: i64, role: i64, known: Vec<i64>) -> Vec<Asked> {
    let mut roles = roles_asked(asked, server, person).unwrap_or(known);
    match roles.iter().position(|&held| held == role) {
        Some(at) => {
            roles.remove(at);
        }
        None => roles.push(role),
    }
    let mut asked = others(asked, server, person);
    asked.push(Asked { server, person, roles, sent: false });
    asked
}

/// The changes made on cards. A card shows them at once, and they are sent even
/// if it is closed right after.
#[derive(Clone, Copy)]
struct State {
    /// One for each person at most, until there is news of roles.
    asked: Signal<Vec<Asked>>,
    /// The server was told one of them and has not answered yet. The next one
    /// waits for that: each states all the roles of somebody, so an earlier one
    /// that arrived last would undo it.
    sending: Signal<bool>,
}

impl State {
    /// The roles that `person` holds, with what was pressed.
    fn held(self, server: i64, person: i64) -> Vec<i64> {
        self.asked.with(|asked| roles_asked(asked, server, person)).unwrap_or_else(|| known_roles(person))
    }

    fn press(self, server: i64, person: i64, role: i64) {
        self.asked.update(|asked| pressed(asked, server, person, role, known_roles(person)));
    }

    fn send_next(self) {
        let next = self.asked.with(|asked| asked.iter().find(|one| !one.sent).cloned());
        let (Some(next), false) = (next, self.sending.get()) else { return };
        let Asked { server, person, roles, .. } = next.clone();
        self.sending.set(true);
        self.asked.update(|asked| {
            let mut asked = others(asked, server, person);
            asked.push(Asked { sent: true, ..next });
            asked
        });
        let sent = crate::backend::set_member_roles(server, person, roles);
        runtime_core::spawn_then_in(&crate::app::shell_alive(), sent, move |answer| {
            self.sending.set(false);
            if let Err(why) = answer {
                // What was pressed since was pressed on top of what is refused.
                self.asked.update(|asked| others(asked, server, person));
                crate::toast::failed(why);
            }
        });
    }

    /// There is news of roles, which holds what the server was told.
    fn settle(self) {
        if !self.sending.get() {
            self.asked.update(|asked| asked.iter().filter(|one| !one.sent).cloned().collect());
        }
    }
}

/// The roles of `person` in the server in front, as far as it has told.
fn known_roles(person: i64) -> Vec<i64> {
    mentions::roles_of(person).iter().map(|role| role.id).collect()
}

thread_local! {
    static STATE: Cell<Option<State>> = const { Cell::new(None) };
}

fn state() -> State {
    STATE.with(|s| s.get()).expect("member_roles::install runs in app_shell")
}

/// Set up what is on its way (once, from `app_shell`, after
/// [`mentions::install`]).
pub(crate) fn install() {
    let s = State { asked: signal(Vec::new()), sending: signal(false) };
    STATE.with(|c| c.set(Some(s)));
    effect!({ s.send_next() });
    let news = memo(|| {
        mentions::revision();
        mentions::names_version()
    });
    effect!({
        news.get();
        untrack(move || s.settle());
    });
}

fn key(role: &CustomRole) -> String {
    format!("{} {} {}", role.id, role.color, role.name)
}

/// What `person` holds in `server`, which is the one in front.
#[component]
pub(crate) fn RolesPart(#[prop(static)] server: i64, #[prop(static)] person: i64) -> Element {
    let all = memo(|| {
        mentions::revision();
        mentions::roles().roles
    });
    let held = memo(move || {
        mentions::revision();
        state().held(server, person)
    });
    let chips = memo(move || {
        all.with(|all| held.with(|held| all.iter().filter(|role| held.contains(&role.id)).cloned().collect::<Vec<_>>()))
    });
    // Those that the user can give and take.
    let theirs = memo(move || {
        mentions::revision();
        if !mentions::gives_roles_to(person) {
            return Vec::new();
        }
        all.with(|all| all.iter().filter(|role| mentions::reaches(role.position)).cloned().collect())
    });
    let changes = memo(move || !theirs.with(Vec::is_empty));
    let editing = signal(false);
    let shown = memo(move || changes.get() || !chips.with(Vec::is_empty));
    ui! {
        if shown.get() {
            view(style = CardHeading()) {
                text(style = CardLabel()) { "Roles" }
                if changes.get() {
                    IconButton(
                        test_id = "card-roles-edit",
                        label = "Edit Roles",
                        glyph = PENCIL,
                        size = IconButtonSize::Small,
                        active = editing,
                        active_label = "Done",
                        active_glyph = CHECK,
                        on_press = move || editing.set(!editing.get()),
                    )
                }
            }
            view(style = CardRoles()) {
                if editing.get() && changes.get() {
                    for role in theirs, key = key(&role) {{
                        let CustomRole { id, name, color, .. } = role;
                        ui! {
                            RoleSwitch(
                                name = name,
                                color = color,
                                held = rx!(held.with(|held| held.contains(&id))),
                                on_press = move || state().press(server, person, id),
                            )
                        }
                    }}
                } else {
                    for role in chips, key = key(&role) {
                        RoleChip(name = role.name, color = role.color)
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HERE: i64 = 1;
    const BO: i64 = 2;
    const CLEO: i64 = 3;

    fn after(presses: &[(i64, i64)], known: &[i64]) -> Vec<Asked> {
        presses.iter().fold(Vec::new(), |asked, &(person, role)| pressed(&asked, HERE, person, role, known.to_vec()))
    }

    #[test]
    fn a_press_holds_what_was_pressed_before_it() {
        let asked = after(&[(BO, 10), (BO, 11)], &[]);
        assert_eq!(asked, [Asked { server: HERE, person: BO, roles: vec![10, 11], sent: false }]);
    }

    #[test]
    fn a_press_takes_a_role_that_is_held() {
        assert_eq!(roles_asked(&after(&[(BO, 10)], &[10, 11]), HERE, BO), Some(vec![11]));
        assert_eq!(roles_asked(&after(&[(BO, 12), (BO, 12)], &[10]), HERE, BO), Some(vec![10]));
    }

    #[test]
    fn everybody_and_every_server_have_their_own() {
        let asked = after(&[(BO, 10), (CLEO, 11)], &[]);
        assert_eq!(roles_asked(&asked, HERE, BO), Some(vec![10]));
        assert_eq!(roles_asked(&asked, HERE, CLEO), Some(vec![11]));
        assert_eq!(roles_asked(&asked, HERE + 1, BO), None);
        assert_eq!(others(&asked, HERE, BO).len(), 1);
    }
}
