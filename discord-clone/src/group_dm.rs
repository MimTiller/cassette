//! Group DMs: the people of one (its owner marked), the way out of it, and the
//! title of a conversation. `live_dm_view` hosts them; `app::friend_picker`
//! makes a group and adds people to one.

use icons_lucide::LOG_OUT;
use runtime_core::{component, memo, ui, Element, Memo};

use crate::app::member_list::{People, PersonRow};
use crate::confirm::Question;
use crate::dms::Dm;
use crate::menu::MenuItem;
use crate::styles::{GroupPeople, GroupWayOut, MemberHeading, MemberScroll};

/// The signed-in user's id.
fn me() -> i64 {
    crate::auth::CURRENT_USER_ID.load(std::sync::atomic::Ordering::SeqCst)
}

/// A DM's title: a group's name, else the other members' names; a 1:1 DM's
/// other person.
pub(crate) fn dm_title(dm: &Dm) -> String {
    if let Some(name) = dm.name.as_ref().filter(|n| !n.is_empty()) {
        return name.clone();
    }
    let me = me();
    let others: Vec<String> = dm
        .participants
        .iter()
        .filter(|p| p.user_id != me)
        .map(|p| crate::auth::shown_name(&p.username))
        .collect();
    if others.is_empty() {
        if dm.is_group { "Just you".to_string() } else { format!("user #{}", dm.channel_id) }
    } else {
        others.join(", ")
    }
}

/// Ask before the user leaves the group `dm`.
pub(crate) fn ask_leave(dm: &Dm) {
    let id = dm.channel_id;
    crate::confirm::ask(Question::new(
        "Leave Group",
        "Leaving…",
        format!("Leave {}? You can only come back when somebody in it adds you again.", dm_title(dm)),
        move || crate::backend::remove_group_dm_member(id, me()),
    ))
}

/// Somebody in a group.
#[derive(Clone, Debug, PartialEq)]
struct Member {
    id: i64,
    handle: String,
    owner: bool,
}

/// Everybody in `dm`, in the order of the names shown.
fn members(dm: &Dm) -> Vec<Member> {
    let mut members: Vec<Member> = dm
        .participants
        .iter()
        .map(|p| Member { id: p.user_id, handle: p.username.clone(), owner: dm.owner_id == Some(p.user_id) })
        .collect();
    members.sort_by_cached_key(|member| crate::auth::shown_name(&member.handle).to_lowercase());
    members
}

/// The people of the open group `dm`, and "Leave Group". Nobody can take another
/// member out of a group: the backend has no way to.
#[component]
pub(crate) fn GroupMembers(#[prop(required)] dm: Memo<Option<Dm>>, #[prop(required)] people: People) -> Element {
    let list = memo(move || {
        crate::mentions::people_revision();
        dm.with(|dm| dm.as_ref().map(members).unwrap_or_default())
    });
    let leave = move || {
        if let Some(dm) = dm.get() {
            ask_leave(&dm);
        }
    };
    ui! {
        view(style = GroupPeople()) {
            text(style = MemberHeading()) { move || format!("MEMBERS — {}", list.with(Vec::len)) }
            scroll_view(style = MemberScroll(), test_id = "group-members") {
                for member in list, key = format!("{member:?}") {
                    PersonRow(id = member.id, handle = member.handle, owner = member.owner, people = people.clone())
                }
            }
            view(style = GroupWayOut()) {
                MenuItem(test_id = "group-leave", label = "Leave Group", glyph = Some(LOG_OUT), danger = true, on_press = leave)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use discord_server::dms::DmParticipant;

    #[test]
    fn a_group_lists_its_people_by_the_names_shown() {
        let person = |user_id, username: &str| DmParticipant {
            user_id,
            username: username.to_string(),
            display_name: None,
            avatar_url: None,
            avatar_decoration: None,
        };
        crate::auth::remember_display_name("group_dm_zed", Some("Ada".to_string()));
        let dm = Dm {
            channel_id: 1,
            created_at: 0,
            participants: vec![person(7, "group_dm_Milo"), person(8, "group_dm_zed"), person(9, "group_dm_bea")],
            is_group: true,
            name: None,
            owner_id: Some(9),
        };
        let list: Vec<(i64, bool)> = members(&dm).into_iter().map(|m| (m.id, m.owner)).collect();
        assert_eq!(list, [(8, false), (9, true), (7, false)]);
    }
}
