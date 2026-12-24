//! The "Roles" page of the server's settings: a line that makes a role, and
//! the roles from the highest down with @everyone under them. A press on one
//! opens what can be changed about it, which is little for a role that is not
//! below the user's own. Members are given their roles from their profile card.

use std::rc::Rc;

use discord_server::server_roles::{CustomRole, RolesSnapshot};
use icons_lucide::{ARROW_DOWN, ARROW_UP, CHEVRON_DOWN, CHEVRON_RIGHT, TRASH_2};
use runtime_core::accessibility::{AccessibilityTraits, Role};
use runtime_core::{
    component, icon, memo, pressable, rx, signal, ui, untrack, Element, IntoElement, Memo, Signal, StyleRules,
};

use crate::backend::Permissions;
use crate::choice::{look, ChoiceColor};
use crate::confirm::Question;
use crate::controls::on_enter;
use crate::dialog::DialogPart;
use crate::icon_button::{IconButton, Press};
use crate::mentions::{can, reaches};
use crate::role_chip::tint;
use crate::style_helpers::{px, rounded, text_field_style};
use crate::styles::{
    ChoiceAbout, ChoiceRow, DialogList, RoleBox, RoleCard, RoleGap, RoleHead, RoleHeadFill, RoleNote, RoleNoteTone,
    RoleOpener, RoleTools, RolesBox, RolesList,
};
use crate::switch_row::SwitchRow;
use crate::text_button::TextButton;
use crate::theme;
use crate::unsaved_bar::UnsavedBar;

/// The colours to pick from: the colour ("" is none), what it is called, and
/// its test id.
const COLORS: [(&str, &str, &str); 11] = [
    ("", "No colour", "role-swatch-none"),
    ("#1abc9c", "Teal", "role-swatch-teal"),
    ("#2ecc71", "Green", "role-swatch-green"),
    ("#3498db", "Blue", "role-swatch-blue"),
    ("#9b59b6", "Purple", "role-swatch-purple"),
    ("#e91e63", "Pink", "role-swatch-pink"),
    ("#f1c40f", "Yellow", "role-swatch-yellow"),
    ("#e67e22", "Orange", "role-swatch-orange"),
    ("#e74c3c", "Red", "role-swatch-red"),
    ("#95a5a6", "Grey", "role-swatch-grey"),
    ("#607d8b", "Slate", "role-swatch-slate"),
];

const DOT_PX: f32 = 12.0;
const ARROW_PX: f32 = 16.0;
const NAME_PX: f32 = 15.0;

/// What a line of the list stands for.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Selected {
    Role(i64),
    Everyone,
}

/// What the parts of the page share.
#[derive(Clone, Copy)]
struct Page {
    server: i64,
    /// The server's roles as they are now: somebody else may change them too.
    roles: Memo<RolesSnapshot>,
    /// The line that is open.
    open: Signal<Option<Selected>>,
    /// Two roles are changing places.
    moving: Signal<bool>,
}

/// What can be changed about a role. @everyone has `permissions` only.
#[derive(Clone, PartialEq, Debug, Default)]
struct Draft {
    name: String,
    color: String,
    mentionable: bool,
    hoist: bool,
    permissions: Permissions,
}

impl Draft {
    /// `which` as it is now; nothing for a role that is gone.
    fn of(roles: &RolesSnapshot, which: Selected) -> Option<Draft> {
        let Selected::Role(id) = which else {
            return Some(Draft { permissions: roles.everyone_permissions, ..Draft::default() });
        };
        roles.roles.iter().find(|role| role.id == id).map(|role| Draft {
            name: role.name.clone(),
            color: role.color.clone(),
            mentionable: role.mentionable,
            hoist: role.hoist,
            permissions: role.permissions,
        })
    }

    /// As the server stores it: a name has no space around it.
    fn trimmed(&self) -> Draft {
        Draft { name: self.name.trim().to_string(), ..self.clone() }
    }

    /// This draft of `before` once that became `now`: what was changed here
    /// stays, and the rest follows.
    fn onto(&self, before: &Draft, now: &Draft) -> Draft {
        fn pick<T: Clone + PartialEq>(mine: &T, before: &T, now: &T) -> T {
            if mine == before { now.clone() } else { mine.clone() }
        }
        let given = self.permissions.minus(before.permissions);
        let taken = before.permissions.minus(self.permissions);
        Draft {
            name: pick(&self.name, &before.name, &now.name),
            color: pick(&self.color, &before.color, &now.color),
            mentionable: pick(&self.mentionable, &before.mentionable, &now.mentionable),
            hoist: pick(&self.hoist, &before.hoist, &now.hoist),
            permissions: now.permissions.minus(taken).union(given),
        }
    }

    fn has(&self, flag: Permissions) -> bool {
        self.permissions.contains(flag)
    }

    /// Whether `flag` comes with Administrator, which is on.
    fn comes_along(&self, flag: Permissions) -> bool {
        flag != Permissions::ADMINISTRATOR && self.has(Permissions::ADMINISTRATOR)
    }

    fn flipped(&self, flag: Permissions) -> Draft {
        let permissions = if self.has(flag) { self.permissions.minus(flag) } else { self.permissions.union(flag) };
        Draft { permissions, ..self.clone() }
    }
}

/// Why the signed-in user can't change `which`, if they can't.
fn refusal(roles: &RolesSnapshot, which: Selected) -> Option<&'static str> {
    let Selected::Role(id) = which else { return None };
    let below = roles.roles.iter().find(|role| role.id == id).is_some_and(|role| reaches(role.position));
    (!below).then_some("Only roles below your highest role can be changed.")
}

/// Send what is different between `was` and `now`.
async fn write(server: i64, which: Selected, was: Draft, now: Draft) -> Result<(), String> {
    let Selected::Role(id) = which else {
        return crate::backend::set_everyone_permissions(server, now.permissions).await.map(|_| ());
    };
    if now.hoist != was.hoist {
        crate::backend::set_role_hoist(id, now.hoist).await?;
    }
    let rest = Draft { hoist: was.hoist, ..now };
    if rest != was {
        let Draft { name, color, mentionable, permissions, .. } = rest;
        crate::backend::update_role(id, name, color, mentionable, Some(permissions)).await?;
    }
    Ok(())
}

/// A role's id and position. A higher position stands further up.
type Place = (i64, i64);

/// The roles over and under `id` in the list, which is sorted from the top.
fn around(roles: &[CustomRole], id: i64) -> (Option<Place>, Option<Place>) {
    let Some(at) = roles.iter().position(|role| role.id == id) else { return (None, None) };
    let place = |role: &CustomRole| (role.id, role.position);
    (at.checked_sub(1).and_then(|over| roles.get(over)).map(place), roles.get(at + 1).map(place))
}

/// The new positions of the role that goes up and of the one that goes down
/// when the two change places. Two roles may share a position.
fn swapped(rising: i64, sinking: i64) -> (i64, i64) {
    if rising == sinking { (rising + 1, sinking) } else { (sinking, rising) }
}

fn change_places(moving: Signal<bool>, rising: Place, sinking: Place) {
    if moving.get() {
        return;
    }
    moving.set(true);
    let (up, down) = swapped(rising.1, sinking.1);
    let both = async move {
        crate::backend::move_role(rising.0, up).await?;
        crate::backend::move_role(sinking.0, down).await
    };
    runtime_core::spawn_then_in(&crate::app::shell_alive(), both, move |moved| {
        if moving.is_alive() {
            moving.set(false);
        }
        if let Err(why) = moved {
            crate::toast::failed(why);
        }
    });
}

/// A test-id slug: the role name lowercased with every run of
/// non-alphanumeric characters turned into one `-`.
fn role_slug(name: &str) -> String {
    let mut out = String::new();
    let mut in_run = false;
    for c in name.chars() {
        if c.is_ascii_alphanumeric() {
            in_run = false;
            out.push(c.to_ascii_lowercase());
        } else if !in_run {
            out.push('-');
            in_run = true;
        }
    }
    out
}

#[component]
pub fn RolesPage(#[prop(static)] server: i64) -> Element {
    let page = Page {
        server,
        roles: memo(|| {
            crate::mentions::revision();
            crate::mentions::roles()
        }),
        open: signal(None),
        moving: signal(false),
    };
    let ids = memo(move || page.roles.with(|all| all.roles.iter().map(|role| role.id).collect::<Vec<i64>>()));
    ui! {
        view(style = RolesBox()) {
            text(style = ChoiceAbout()) {
                "Roles colour names, can be @mentioned and grant permissions. Higher roles outrank lower ones. Press a role to see what it lets people do; give a member a role from their profile card."
            }
            NewRole(page = page)
            view(style = RolesList()) {
                for id in ids, key = id {
                    RoleLine(page = page, which = Selected::Role(id))
                }
                RoleLine(page = page, which = Selected::Everyone)
            }
        }
    }
}

/// A name and a colour, and the button that makes a role of them. The new role
/// opens in the list.
#[component]
fn NewRole(#[prop(required)] page: Page) -> Element {
    let name = signal(String::new());
    let color = signal(String::new());
    let busy = signal(false);
    let error = signal(String::new());
    let make = Press::from(move || {
        if busy.get() {
            return;
        }
        busy.set(true);
        error.set(String::new());
        let asked = crate::backend::create_role(page.server, name.get(), color.get(), true);
        runtime_core::spawn_then_in(&crate::app::shell_alive(), asked, move |made| {
            let here = busy.is_alive();
            if here {
                busy.set(false);
            }
            match made {
                Ok(role) if here => {
                    name.set(String::new());
                    page.open.set(Some(Selected::Role(role.id)));
                }
                Ok(_) => {}
                Err(why) if here => error.set(why),
                Err(why) => crate::toast::failed(why),
            }
        });
    });
    let enter = make.clone();
    let field = StyleRules {
        flex_grow: Some(crate::avatar_chip::grow(1.0)),
        flex_shrink: Some(crate::avatar_chip::grow(1.0)),
        min_width: Some(px(0.0)),
        ..text_field_style()
    };
    ui! {
        DialogPart(label = "New role", error = error) {
            view(style = RoleTools()) {
                text_input(
                    value = name,
                    on_change = move |typed: String| name.set(typed),
                    placeholder = "New role name",
                    style = field,
                    test_id = "role-create-name-input",
                )
                    .a11y_label("New role name")
                    .on_key_down(on_enter(move || enter.run()))
                TextButton(test_id = "create-role", label = "Create", disabled = busy, on_press = make)
            }
            RoleColors(picked = color, on_pick = Rc::new(move |picked: &str| color.set(picked.to_string())) as Rc<dyn Fn(&str)>)
        }
    }
}

/// The colours to pick from, `picked` among them marked.
#[component]
fn RoleColors(picked: String, #[prop(required)] on_pick: Rc<dyn Fn(&str)>) -> Element {
    let picked = memo(move || picked.get());
    ui! {
        view(style = ChoiceRow()) {
            for preset in COLORS.iter(), key = preset.2 {{
                let (color, label, test_id) = *preset;
                let on_pick = on_pick.clone();
                ui! {
                    ChoiceColor(
                        test_id = test_id,
                        label = label,
                        color = tint(color, theme::TEXT_MUTED),
                        chosen = rx!(picked.with(|picked| picked == color)),
                        on_press = move || on_pick(color),
                    )
                }
            }}
        }
        .a11y_role(Role::RadioGroup)
    }
}

/// A role as the server has it, and as it was changed here.
#[derive(Clone, Copy)]
struct Edit {
    stored: Signal<Draft>,
    draft: Signal<Draft>,
    /// Something is not saved.
    changed: Memo<bool>,
}

impl Edit {
    fn of(page: Page, which: Selected) -> Edit {
        let now = memo(move || page.roles.with(|all| Draft::of(all, which)).unwrap_or_default());
        let (stored, draft) = (signal(now.peek()), signal(now.peek()));
        let edit = Edit { stored, draft, changed: memo(move || stored.get() != draft.with(Draft::trimmed)) };
        // Somebody else may change the role too.
        runtime_core::effect!({
            let now = now.get();
            untrack(move || edit.is_now(&stored.get(), now));
        });
        edit
    }

    fn change(&self, how: impl FnOnce(&Draft) -> Draft) {
        self.draft.update(how);
    }

    /// The server has `now` in the place of `before`.
    fn is_now(&self, before: &Draft, now: Draft) {
        self.draft.update(|mine| mine.onto(before, &now));
        self.stored.set(now);
    }
}

/// A line of the list. A press opens what can be changed about the role under
/// it, and a second one shuts it; what is not saved is kept.
#[component]
fn RoleLine(#[prop(required)] page: Page, #[prop(required)] which: Selected) -> Element {
    let edit = Edit::of(page, which);
    let mine = memo(move || page.roles.with(|all| refusal(all, which)).is_none());
    let hovered = signal(false);
    let chosen = memo(move || page.open.get() == Some(which));
    let waits = memo(move || edit.changed.get() && !chosen.get());
    let fill = rx!(look(chosen, hovered, RoleHeadFill::Open, RoleHeadFill::Lit, RoleHeadFill::Rest));
    let color = move |plain| edit.stored.with(|role| tint(&role.color, plain));
    let dot = move || StyleRules {
        width: Some(px(DOT_PX)),
        height: Some(px(DOT_PX)),
        flex_shrink: Some(crate::avatar_chip::grow(0.0)),
        background: Some(color(theme::TEXT_MUTED)),
        ..rounded(DOT_PX / 2.0)
    };
    let said = move || StyleRules {
        min_width: Some(px(0.0)),
        max_lines: Some(1),
        font_size: Some(px(NAME_PX)),
        font_weight: Some(runtime_core::FontWeight::SemiBold),
        color: Some(color(theme::TEXT_NORMAL)),
        ..Default::default()
    };
    let name = move || match which {
        Selected::Everyone => "@everyone".to_string(),
        Selected::Role(_) => edit.stored.with(|role| role.name.clone()),
    };
    let content = vec![
        icon(CHEVRON_RIGHT)
            .data(move || if chosen.get() { CHEVRON_DOWN } else { CHEVRON_RIGHT })
            .color(|| theme::live(theme::TEXT_MUTED))
            .size(ARROW_PX)
            .into_element(),
        ui! { view(style = dot) {} },
        ui! { text(style = said) { name } },
    ];
    let opener = pressable(content, move || {
        page.open.update(|open| if *open == Some(which) { None } else { Some(which) });
    })
    .with_style(RoleOpener())
    .test_id("role-line")
    .a11y_state(move || if chosen.get() { AccessibilityTraits::EXPANDED } else { AccessibilityTraits::COLLAPSED })
    .into_element();
    ui! {
        view(style = RoleBox()) {
            view(style = RoleHead().fill(fill)) {
                opener
                if waits.get() {
                    text(style = RoleNote().tone(RoleNoteTone::Unsaved)) { "unsaved" }
                }
                match which {
                    Selected::Everyone => { text(style = RoleNote()) { "every member" } }
                    Selected::Role(id) => {
                        if mine.get() {
                            RoleButtons(page = page, id = id)
                        }
                    }
                }
            }
            .on_hover(move |over| hovered.set(over))
            if chosen.get() {
                RoleEditor(page = page, which = which, edit = edit)
            }
        }
    }
}

#[component]
fn RoleButtons(#[prop(required)] page: Page, #[prop(static)] id: i64) -> Element {
    let me = memo(move || page.roles.with(|all| all.roles.iter().find(|role| role.id == id).cloned()));
    let next = memo(move || page.roles.with(|all| around(&all.roles, id)));
    let rises = memo(move || next.get().0.is_some_and(|(_, position)| reaches(position)));
    let sinks = memo(move || next.get().1.is_some());
    let place = move || me.with(|me| me.as_ref().map(|me| (me.id, me.position)));
    let up = move || {
        if let (Some(me), (Some(over), _)) = (place(), next.get()) {
            change_places(page.moving, me, over);
        }
    };
    let down = move || {
        if let (Some(me), (_, Some(under))) = (place(), next.get()) {
            change_places(page.moving, under, me);
        }
    };
    let delete = move || {
        let Some(role) = me.get() else { return };
        let text = format!(
            "Delete {}? Whoever has it loses its colour and what it lets them do, and this can't be undone.",
            role.name,
        );
        crate::confirm::ask(Question::new("Delete Role", "Deleting…", text, move || crate::backend::delete_role(id)));
    };
    // Named after the role, so a test can reach one role's own buttons.
    let slug = me.with(|me| me.as_ref().map(|me| role_slug(&me.name)).unwrap_or_default());
    let named = |button: &str| -> &'static str { format!("role-{button}-{slug}").leak() };
    let (up_id, down_id, delete_id) = (named("up"), named("down"), named("delete"));
    ui! {
        view(style = RoleTools()) {
            if rises.get() {
                IconButton(test_id = up_id, label = "Move Up", glyph = ARROW_UP, on_press = up)
            } else {
                view(style = RoleGap()) {}
            }
            if sinks.get() {
                IconButton(test_id = down_id, label = "Move Down", glyph = ARROW_DOWN, on_press = down)
            } else {
                view(style = RoleGap()) {}
            }
            IconButton(test_id = delete_id, label = "Delete Role", glyph = TRASH_2, lit = theme::DANGER, on_press = delete)
        }
    }
}

/// What can be changed about `which`. Nothing is sent before "Save Changes".
#[component]
fn RoleEditor(
    #[prop(required)] page: Page,
    #[prop(required)] which: Selected,
    #[prop(required)] edit: Edit,
) -> Element {
    let Edit { stored, draft, changed } = edit;
    let refused = memo(move || page.roles.with(|all| refusal(all, which)));
    let locked = memo(move || refused.get().is_some());
    let busy = signal(false);
    let error = signal(String::new());
    // What the server said is about changes that may be taken back since.
    runtime_core::effect!({
        if !changed.get() {
            error.set(String::new());
        }
    });

    let reset = move || draft.set(stored.get());
    let save = move || {
        if busy.get() || !changed.get() {
            return;
        }
        busy.set(true);
        error.set(String::new());
        let typed = draft.get();
        let sent = typed.trimmed();
        let writes = write(page.server, which, stored.get(), sent.clone());
        runtime_core::spawn_then_in(&crate::app::shell_alive(), writes, move |answer| {
            let here = busy.is_alive();
            if here {
                busy.set(false);
            }
            match answer {
                Ok(()) => {
                    crate::toast::done("Changes saved");
                    // The line outlives this card.
                    if stored.is_alive() {
                        edit.is_now(&typed, sent);
                    }
                }
                Err(why) if here => error.set(why),
                Err(why) => crate::toast::failed(why),
            }
        });
    };

    let is_role = which != Selected::Everyone;
    let renames = memo(move || is_role && !locked.get());
    // @everyone can't be made an administrator.
    let flags: Vec<_> =
        Permissions::FLAGS.into_iter().filter(|(flag, ..)| is_role || *flag != Permissions::ADMINISTRATOR).collect();
    // The server takes no role with a permission that its author lacks.
    let has_all = memo(|| Permissions::FLAGS.iter().all(|(flag, ..)| can(*flag)));
    ui! {
        view(style = RoleCard(), test_id = "role-editor") {
            if locked.get() {
                text(style = ChoiceAbout()) { move || refused.get().unwrap_or_default().to_string() }
            }
            if renames.get() {
                RoleLook(edit = edit, on_enter = save)
            }
            if is_role {
                SwitchRow(
                    test_id = "role-hoist",
                    label = "Display members separately",
                    about = "They stand in a section of their own in the member list.",
                    on = rx!(draft.with(|role| role.hoist)),
                    disabled = locked,
                    on_press = move || edit.change(|role| Draft { hoist: !role.hoist, ..role.clone() }),
                )
                SwitchRow(
                    test_id = "role-mentionable",
                    label = "Allow anyone to @mention this role",
                    about = "Without this, only members who may mention @everyone can.",
                    on = rx!(draft.with(|role| role.mentionable)),
                    disabled = locked,
                    on_press = move || edit.change(|role| Draft { mentionable: !role.mentionable, ..role.clone() }),
                )
            }
            DialogPart(label = "Permissions") {
                if !has_all.get() && !locked.get() {
                    text(style = ChoiceAbout()) { "You can only give permissions that you have yourself." }
                }
                view(style = DialogList()) {
                    for entry in flags.iter(), key = entry.1 {{
                        let (flag, label, about) = *entry;
                        let is_on = memo(move || draft.with(|role| role.has(flag)));
                        let lacks = memo(move || !can(flag));
                        let warning = rx!(if is_on.get() && lacks.get() && !locked.get() {
                            Some("You don't have this permission. The role can only be saved without it.")
                        } else if flag == Permissions::ADMINISTRATOR {
                            Some("This grants every permission and overrides channel settings. Give it only to people you trust.")
                        } else {
                            None
                        });
                        ui! {
                            SwitchRow(
                                test_id = "role-permission",
                                label = label,
                                about = about,
                                warning = warning,
                                on = rx!(is_on.get() || draft.with(|role| role.comes_along(flag))),
                                disabled = rx!(
                                    locked.get() || lacks.get() && !is_on.get() || draft.with(|role| role.comes_along(flag))
                                ),
                                on_press = move || edit.change(|role| role.flipped(flag)),
                            )
                        }
                    }}
                }
            }
            if changed.get() {
                UnsavedBar(error = error, busy = busy, on_reset = reset, on_save = save)
            }
        }
    }
}

/// What a role is called and its colour.
#[component]
fn RoleLook(#[prop(required)] edit: Edit, #[prop(static)] on_enter: Press) -> Element {
    let name = memo(move || edit.draft.with(|role| role.name.clone()));
    let color = rx!(edit.draft.with(|role| role.color.clone()));
    let recolor = move |picked: &str| edit.change(|role| Draft { color: picked.to_string(), ..role.clone() });
    ui! {
        view(style = DialogList()) {
            DialogPart(label = "Role name") {
                text_input(
                    value = name,
                    on_change = move |typed: String| edit.change(|role| Draft { name: typed, ..role.clone() }),
                    placeholder = "Role name",
                    style = text_field_style(),
                    test_id = "role-name",
                )
                    .a11y_label("Role name")
                    .on_key_down(crate::controls::on_enter(move || on_enter.run()))
            }
            DialogPart(label = "Role colour") {
                RoleColors(picked = color, on_pick = Rc::new(recolor) as Rc<dyn Fn(&str)>)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn role(id: i64, position: i64) -> CustomRole {
        CustomRole {
            id,
            server_id: 1,
            name: format!("role {id}"),
            color: String::new(),
            mentionable: false,
            hoist: false,
            position,
            permissions: Permissions::NONE,
        }
    }

    #[test]
    fn role_slug_lowercases_and_collapses_runs_of_non_alphanumerics() {
        assert_eq!(role_slug("Shade 4821"), "shade-4821");
        assert_eq!(role_slug("Mod -- Team!!"), "mod-team-");
        assert_eq!(role_slug("  a b"), "-a-b");
    }

    #[test]
    fn every_preset_colour_has_its_own_name_and_anchor() {
        for (i, (color, label, test_id)) in COLORS.iter().enumerate() {
            for (other, its_label, its_id) in &COLORS[i + 1..] {
                assert!(color != other && label != its_label && test_id != its_id, "{label} and {its_label}");
            }
        }
    }

    #[test]
    fn a_role_moves_between_its_neighbours() {
        let roles = [role(7, 9), role(5, 4), role(6, 4)];
        assert_eq!(around(&roles, 7), (None, Some((5, 4))));
        assert_eq!(around(&roles, 5), (Some((7, 9)), Some((6, 4))));
        assert_eq!(around(&roles, 6), (Some((5, 4)), None));
        assert_eq!(around(&roles, 8), (None, None));

        assert_eq!(swapped(4, 9), (9, 4));
        // Two at one position: the one that goes up takes the place over it.
        assert_eq!(swapped(4, 4), (5, 4));
    }

    #[test]
    fn administrator_brings_every_permission_and_leaves_what_was_picked() {
        let picked = Draft { permissions: Permissions::MANAGE_ROLES, ..Draft::default() };
        let admin = picked.flipped(Permissions::ADMINISTRATOR);
        assert!(admin.comes_along(Permissions::MANAGE_CHANNELS) && !admin.has(Permissions::MANAGE_CHANNELS));
        assert!(!admin.comes_along(Permissions::ADMINISTRATOR));
        assert_eq!(admin.flipped(Permissions::ADMINISTRATOR), picked);
    }

    #[test]
    fn a_space_around_a_name_is_no_change() {
        let role = Draft { name: "Crew".to_string(), ..Draft::default() };
        let typed = Draft { name: " Crew ".to_string(), ..role.clone() };
        assert_eq!(typed.trimmed(), role);
    }

    #[test]
    fn a_draft_keeps_its_changes_and_follows_the_rest() {
        let role = |name: &str, color: &str, permissions| Draft {
            name: name.to_string(),
            color: color.to_string(),
            permissions,
            ..Draft::default()
        };
        let (invite, kick) = (Permissions::CREATE_INVITE, Permissions::KICK_MEMBERS);
        let before = role("Crew", "", Permissions::SPEAK.union(invite));
        // Here the name was changed, Speak taken away and Kick given; somebody
        // else gave it a colour, and Connect in the place of the invites.
        let mine = role("Team", "", invite.union(kick));
        let now = role("Crew", "#e74c3c", Permissions::SPEAK.union(Permissions::CONNECT));
        assert_eq!(mine.onto(&before, &now), role("Team", "#e74c3c", kick.union(Permissions::CONNECT)));
        assert_eq!(before.onto(&before, &now), now);
    }
}
