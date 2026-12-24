//! The page "Manage Members" of the server's settings: everybody who is in the
//! server, with the roles they hold. A press on somebody opens their card,
//! where they are given roles. Their menu holds what else can be done about
//! them, for the owner also giving them the server.

use std::rc::Rc;

use icons_lucide::CROWN;
use runtime_core::{
    component, icon, memo, rx, signal, ui, Element, Signal,
};

use crate::avatar_chip::avatar_chip;
use crate::confirm::Question;
use crate::controls::on_press_or_menu;
use crate::hint::{Hint, HintPlace};
use crate::moderation::MemberInfo;
use crate::more_button::MoreButton;
use crate::role_chip::RoleChip;
use crate::search_field::SearchField;
use crate::style_helpers::section_label;
use crate::styles::{
    FriendLineBox, FriendName, FriendNameLine, FriendRule, FriendStatus, MemberNames, MemberParts, MemberRoles, MemberYou,
    SettingsPage,
};
use crate::theme;
use crate::tooltip::Tooltip;

const FACE_PX: f32 = 32.0;
const CROWN_PX: f32 = 14.0;

/// Somebody in the list.
#[derive(Clone, Debug, PartialEq)]
struct Person {
    id: i64,
    handle: String,
    owns: bool,
    /// When they came into the server, in milliseconds.
    joined: Option<i64>,
}

impl Person {
    /// Whoever gets another username, or the server, has another line.
    fn key(&self) -> String {
        format!("{self:?}")
    }

    /// The line under their name.
    fn about(&self) -> String {
        match self.joined {
            Some(at) => format!("{}  ·  joined {}", self.handle, crate::app::short_date(at)),
            None => self.handle.clone(),
        }
    }
}

/// The members whose name or username holds `query`, by the name that is
/// `shown` for them.
fn listed(members: &[MemberInfo], query: &str, shown: impl Fn(&str) -> String) -> Vec<Person> {
    let query = query.trim().to_lowercase();
    let mut people: Vec<(String, Person)> = members
        .iter()
        .map(|member| {
            let person = Person {
                id: member.user_id,
                handle: member.username.clone(),
                owns: member.role == "owner",
                joined: member.joined_at,
            };
            (shown(&member.username).to_lowercase(), person)
        })
        .filter(|(name, person)| name.contains(&query) || person.handle.to_lowercase().contains(&query))
        .collect();
    people.sort_by(|(a, _), (b, _)| a.cmp(b));
    people.into_iter().map(|(_, person)| person).collect()
}

/// `members` are those of the server that is in front.
#[component]
pub(crate) fn MembersPage(#[prop(required)] members: Signal<Vec<MemberInfo>>) -> Element {
    let query = signal(String::new());
    let people = memo(move || {
        crate::mentions::people_revision();
        members.with(|members| listed(members, &query.get(), crate::auth::shown_name))
    });
    let nobody = memo(move || people.with(Vec::is_empty));
    ui! {
        view(style = SettingsPage()) {
            SearchField(test_id = "members-search", query = query, placeholder = "Search", label = "Search the members")
            if nobody.get() {
                Hint(text = rx!(format!("Nobody here is called \u{201c}{}\u{201d}.", query.get().trim())), place = HintPlace::Top)
            } else {
                text(style = section_label()) { move || format!("Members — {}", people.with(Vec::len)) }
                view {
                    for person in people, key = person.key() {
                        MemberLine(person = person)
                    }
                }
            }
        }
    }
}

#[component]
fn MemberLine(#[prop(required)] person: Person) -> Element {
    let about = person.about();
    let Person { id, handle, owns, .. } = person;
    let me = id == crate::auth::CURRENT_USER_ID.load(std::sync::atomic::Ordering::SeqCst);
    let face = avatar_chip(&handle, theme::ACCENT, FACE_PX);
    let name = move || {
        crate::mentions::people_revision();
        crate::auth::shown_name(&handle)
    };
    let roles = memo(move || {
        crate::mentions::revision();
        crate::mentions::roles_of(id)
    });
    let has_roles = memo(move || !roles.with(Vec::is_empty));
    let card = move |x, y| crate::mentions::open_user(id, x, y);
    let menu = move |x, y| crate::mentions::open_user_menu(id, x, y);
    let more: Rc<dyn Fn(f32, f32)> = Rc::new(menu);
    ui! {
        view {
            view(style = FriendRule()) {}
            view(style = FriendLineBox(), test_id = "member-line") {
                { face }
                view(style = MemberParts()) {
                    view(style = MemberNames()) {
                        view(style = FriendNameLine()) {
                            text(style = FriendName()) { name }
                            if owns {
                                Tooltip(label = "Server Owner") {
                                    icon(CROWN).color(|| theme::live(theme::WARNING)).size(CROWN_PX)
                                }
                            }
                            if me {
                                text(style = MemberYou()) { "(you)" }
                            }
                        }
                        text(style = FriendStatus()) { about }
                    }
                    if has_roles.get() {
                        view(style = MemberRoles()) {
                            for role in roles, key = format!("{} {} {}", role.id, role.color, role.name) {
                                RoleChip(name = role.name, color = role.color)
                            }
                        }
                    }
                }
                MoreButton(test_id = "member-more", open = more)
            }
                .on_touch(on_press_or_menu(card, menu))
        }
    }
}

/// Ask before `server` goes over to `to`, who is shown as `name`.
pub(crate) fn ask_transfer(server: i64, to: i64, name: &str) {
    let text =
        format!("Make {name} the owner of this server? You keep your roles, but only the new owner can give it back.");
    let transfer = move || async move { crate::backend::transfer_server_ownership(server, to).await.map(|_| ()) };
    let said = format!("The server belongs to {name} now");
    let question = Question::new("Transfer Ownership", "Transferring…", text, transfer);
    crate::confirm::ask(question.then(move || crate::toast::done(said.clone())));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn member(user_id: i64, username: &str, role: &str) -> MemberInfo {
        MemberInfo {
            user_id,
            username: username.to_string(),
            role: role.to_string(),
            display_name: None,
            avatar_url: None,
            avatar_decoration: None,
            presence: None,
            joined_at: None,
        }
    }

    /// Bo is shown as "Zoe".
    fn shown(handle: &str) -> String {
        if handle == "bo" { "Zoe".to_string() } else { handle.to_string() }
    }

    fn found(query: &str) -> Vec<String> {
        let members = [member(1, "bo", "member"), member(2, "Cleo", "owner"), member(3, "ada", "moderator")];
        listed(&members, query, shown).into_iter().map(|person| person.handle).collect()
    }

    #[test]
    fn members_stand_in_the_order_of_the_names_shown() {
        assert_eq!(found(""), ["ada", "Cleo", "bo"]);
    }

    #[test]
    fn a_member_is_found_by_either_name() {
        assert_eq!(found(" zo "), ["bo"]);
        assert_eq!(found("BO"), ["bo"]);
        assert!(found("nobody").is_empty());
    }

    #[test]
    fn the_line_under_a_name_tells_the_username_and_since_when() {
        // Noon in UTC is the same day nearly everywhere.
        let since = MemberInfo { joined_at: Some(1_796_385_600_000), ..member(1, "bo", "member") };
        let about = |member| listed(&[member], "", shown)[0].about();
        assert_eq!(about(since), "bo  ·  joined Dec 4, 2026");
        assert_eq!(about(member(1, "bo", "member")), "bo");
    }

    #[test]
    fn a_new_owner_has_another_line() {
        let line = |role| listed(&[member(2, "cleo", role)], "", shown).remove(0);
        assert!(line("owner").owns && !line("moderator").owns);
        assert_ne!(line("owner").key(), line("member").key());
    }
}
