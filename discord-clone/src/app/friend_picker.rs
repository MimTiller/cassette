//! The dialog that picks friends for a group conversation: a new one, or more
//! people for one that is there.

use runtime_core::accessibility::{AccessibilityTraits, Role};
use runtime_core::{component, rx, Memo};

use super::shell_state::open_direct;
use super::*;
use crate::dialog::{Dialog, DialogField};
use crate::dms::Dm;
use crate::friends_view::{FriendRow, FRIEND};
use crate::icon_button::Press;
use crate::styles::{DialogError, DialogText, OptionList, PickName, PickNote, TickBox, TickBoxOn, TickLine, TickScroll};
use crate::text_button::{ButtonKind, TextButton};
use crate::theme;

const FACE_PX: f32 = 32.0;
const TICK_PX: f32 = 16.0;

/// What the friends are picked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PickFor {
    /// A new group. One friend alone opens the conversation with them instead.
    NewGroup,
    /// The group with this id.
    Group(i64),
}

impl PickFor {
    fn title(self) -> &'static str {
        match self {
            PickFor::NewGroup => "Select Friends",
            PickFor::Group(_) => "Add Friends to Group",
        }
    }

    /// The button's label with `picked` friends, and while it is at it.
    fn does(self, picked: usize, busy: bool) -> &'static str {
        match (self, picked, busy) {
            (PickFor::NewGroup, 1, false) => "Open DM",
            (PickFor::NewGroup, 1, true) => "Opening…",
            (PickFor::NewGroup, _, false) => "Create Group DM",
            (PickFor::NewGroup, _, true) => "Creating…",
            (PickFor::Group(_), _, false) => "Add",
            (PickFor::Group(_), _, true) => "Adding…",
        }
    }
}

/// How many more people fit in a group of `inside` once `picked` are in it.
fn room_left(inside: usize, picked: usize) -> usize {
    discord_server::dms::MAX_GROUP_MEMBERS.saturating_sub(inside + picked)
}

/// The friends in `rows` who are not `inside` the group yet, by name.
fn to_pick(rows: &[FriendRow], inside: &[i64]) -> Vec<(i64, String)> {
    let mut friends: Vec<(i64, String)> = rows
        .iter()
        .filter(|(tag, id, _)| *tag == FRIEND && !inside.contains(id))
        .map(|(_, id, handle)| (*id, handle.clone()))
        .collect();
    friends.sort_by_key(|(_, handle)| crate::auth::shown_name(handle).to_lowercase());
    friends
}

/// `picked` with `id` added, or without it if it was there.
fn toggled(picked: &[i64], id: i64) -> Vec<i64> {
    let mut picked = picked.to_vec();
    match picked.iter().position(|at| *at == id) {
        Some(at) => drop(picked.remove(at)),
        None => picked.push(id),
    }
    picked
}

/// The dialog, in the page while friends are picked.
pub(super) fn dialog(s: &ShellState) -> Element {
    let shell = s.clone();
    let open = s.friend_picker;
    ui! {
        match open.get() {
            None => {},
            Some(purpose) => { FriendPicker(shell = shell.clone(), purpose = *purpose) },
        }
    }
}

#[component]
fn FriendPicker(#[prop(required)] shell: ShellState, #[prop(required)] purpose: PickFor) -> Element {
    let ShellState { friend_picker, friends_snap, live_dms, .. } = shell;
    let me = crate::auth::CURRENT_USER_ID.load(std::sync::atomic::Ordering::SeqCst);
    let picked: Signal<Vec<i64>> = signal(Vec::new());
    let name = signal(String::new());
    let error = signal(String::new());
    let busy = signal(false);
    // Who is in the group already.
    let inside = memo(move || match purpose {
        PickFor::NewGroup => vec![me],
        PickFor::Group(id) => live_dms.with(|dms| {
            let group = dms.iter().find(|dm| dm.channel_id == id);
            group.map(|dm| dm.participants.iter().map(|p| p.user_id).collect()).unwrap_or_default()
        }),
    });
    // When adding them fails halfway, some of the picked are in.
    runtime_core::effect!({
        let inside = inside.get();
        picked.update(|ids| ids.iter().copied().filter(|id| !inside.contains(id)).collect());
    });
    let friends = memo(move || to_pick(&friends_snap.get(), &inside.get()));
    let room = memo(move || room_left(inside.get().len(), picked.get().len()));
    let about = rx!(match room.get() {
        _ if friends.get().is_empty() => String::new(),
        1 => "You can add 1 more friend.".to_string(),
        more => format!("You can add {more} more friends."),
    });
    let nobody = match purpose {
        PickFor::NewGroup => "You have no friends yet. The Friends page is where you add some.",
        PickFor::Group(_) => "All of your friends are in this group.",
    };
    let go = Press::from(move || {
        let ids = picked.get();
        if ids.is_empty() || busy.get() {
            return;
        }
        busy.set(true);
        error.set(String::new());
        let called = name.get();
        let shell = shell.clone();
        runtime_core::spawn_then_in(&shell_alive(), bring_together(purpose, ids, called), move |answer| {
            // The dialog may be closed by now.
            let still_open = busy.is_alive();
            match answer {
                Ok(dm) => {
                    if still_open {
                        friend_picker.set(None);
                    }
                    open(&shell, dm);
                }
                Err(why) if still_open => {
                    error.set(why);
                    busy.set(false);
                }
                Err(why) => crate::toast::failed(why),
            }
        });
    });
    let close = move || friend_picker.set(None);
    let submit = go.clone();
    let actions = vec![
        ui! {
            TextButton(test_id = "friend-picker-cancel", label = "Cancel", kind = ButtonKind::Secondary, on_press = close)
        },
        ui! {
            TextButton(
                test_id = "friend-picker-go",
                label = rx!(purpose.does(picked.get().len(), busy.get()).to_string()),
                disabled = rx!(busy.get() || picked.get().is_empty()),
                on_press = go,
            )
        },
    ];
    ui! {
        Dialog(test_id = "friend-picker", title = purpose.title(), about = about, on_close = close, actions = actions) {
            if friends.get().is_empty() {
                text(style = DialogText()) { nobody }
            } else {
                scroll_view(style = TickScroll()) {
                    view(style = OptionList()) {
                        for friend in friends, key = friend.0 {
                            FriendLine(id = friend.0, handle = friend.1, picked = picked, room = room)
                        }
                    }
                }
            }
            if purpose == PickFor::NewGroup && picked.get().len() > 1 {
                DialogField(
                    test_id = "picker-group-name",
                    label = "Group name",
                    value = name,
                    placeholder = "Optional",
                    takes_caret = false,
                    on_submit = submit.clone(),
                )
            }
            if !error.get().is_empty() {
                text(style = DialogError()) { move || error.get() }
            }
        }
    }
}

/// Make the conversation of `ids`, or add them to the one that is there.
async fn bring_together(purpose: PickFor, ids: Vec<i64>, called: String) -> Result<Dm, String> {
    match (purpose, ids.as_slice()) {
        (PickFor::NewGroup, [one]) => crate::backend::start_dm(*one).await,
        (PickFor::NewGroup, _) => crate::backend::create_group_dm(ids, called).await,
        (PickFor::Group(group), _) => {
            let mut last = Err("Nobody was picked.".to_string());
            for id in ids {
                last = Ok(crate::backend::add_group_dm_member(group, id).await?);
            }
            last
        }
    }
}

/// Show `dm`, which the list of conversations may not have yet.
fn open(shell: &ShellState, dm: Dm) {
    let id = dm.channel_id;
    shell.live_dms.update(|list| {
        let mut list = list.clone();
        match list.iter_mut().find(|known| known.channel_id == id) {
            Some(known) => *known = dm.clone(),
            None => list.insert(0, dm.clone()),
        }
        list
    });
    open_direct(shell, id);
}

/// A friend to pick: the whole line ticks them.
#[component]
fn FriendLine(
    #[prop(static)] id: i64,
    #[prop(static)] handle: String,
    #[prop(required)] picked: Signal<Vec<i64>>,
    #[prop(required)] room: Memo<usize>,
) -> Element {
    let on = memo(move || picked.get().contains(&id));
    let shown = crate::auth::shown_name(&handle);
    let note = if shown == handle { String::new() } else { handle.clone() };
    let face = crate::avatar_chip::avatar_chip(&handle, theme::ACCENT, FACE_PX);
    ui! {
        pressable(
            on_click = move || picked.update(|now| toggled(now, id)),
            disabled = move || !on.get() && room.get() == 0,
            style = TickLine(),
            test_id = "picker-friend",
            a11y_role = Role::Checkbox,
            a11y_label = shown.clone(),
            a11y_state = move || if on.get() { AccessibilityTraits::CHECKED } else { AccessibilityTraits::empty() },
        ) {
            face
            text(style = PickName()) { shown.clone() }
            text(style = PickNote()) { note }
            view(style = TickBox().on(rx!(if on.get() { TickBoxOn::Yes } else { TickBoxOn::No }))) {
                if on.get() {
                    icon(data = icons_lucide::CHECK, color = || theme::live(theme::TEXT_ON_ACCENT), size = TICK_PX)
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_group_has_room_for_ten_with_the_user() {
        assert_eq!(room_left(1, 0), 9);
        assert_eq!(room_left(1, 9), 0);
        assert_eq!(room_left(10, 1), 0);
    }

    #[test]
    fn only_friends_outside_the_group_are_offered_by_name() {
        let rows = vec![
            (FRIEND, 1, "pickzoe".to_string()),
            (FRIEND, 2, "Pickabe".to_string()),
            (FRIEND, 3, "pickmia".to_string()),
            (crate::friends_view::INCOMING, 4, "pickned".to_string()),
        ];
        assert_eq!(to_pick(&rows, &[3]), vec![(2, "Pickabe".to_string()), (1, "pickzoe".to_string())]);
    }

    #[test]
    fn a_second_press_takes_the_pick_back() {
        let one = toggled(&[], 7);
        assert_eq!(one, vec![7]);
        assert_eq!(toggled(&toggled(&one, 8), 7), vec![8]);
    }

    #[test]
    fn the_button_says_what_it_does() {
        assert_eq!(PickFor::NewGroup.does(1, false), "Open DM");
        assert_eq!(PickFor::NewGroup.does(2, false), "Create Group DM");
        assert_eq!(PickFor::Group(5).does(1, true), "Adding…");
    }
}
