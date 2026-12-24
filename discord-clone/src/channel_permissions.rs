//! The channel permissions dialog: what a role may do in one channel where that
//! differs from the server's settings. Each permission is allowed, denied or
//! left as it is there. A channel's menu opens it for the owner and for
//! administrators, whose rules the server takes.
//!
//! On a backend with private channels the dialog also has the switch for that
//! and the list of who is let in, and @everyone and members beside the roles.

use std::cell::Cell;
use std::rc::Rc;

use discord_server::permissions::{Overwrite, Permissions, Rank, Target};
use discord_server::server_roles::CustomRole;
use icons_lucide::{CHECK, SLASH, X};
use runtime_core::accessibility::{AccessibilityTraits, Role};
use runtime_core::{component, memo, rx, signal, ui, Element, IconData, Memo, Signal};

use crate::app::mobile;
use crate::choice::ChoiceChip;
use crate::dialog::{Dialog, DialogPart, DialogSize};
use crate::icon_button::IconButton;
use crate::styles::{
    ChoiceAbout, ChoiceName, ChoiceRow, ChoiceText, DialogList, DialogRow, DialogText, RuleButton, RuleButtonFill,
    RuleButtonTall, RuleButtons, RuleLine,
};
use crate::switch_row::SwitchRow;
use crate::text_button::{ButtonKind, ButtonSize, TextButton};
use crate::theme;
use crate::tooltip::Tooltip;

const GLYPH_PX: f32 = 16.0;
const ABOUT: &str = "What it may do here where that differs from the server's settings.";

/// The state of the dialog, which goes on without it: what was pressed last is
/// still sent after it is closed.
#[derive(Clone, Copy)]
struct State {
    /// The channel it is about and its name; `None` = closed.
    open: Signal<Option<(i64, String)>>,
    /// The channel's rules, with what was pressed and is on its way.
    rules: Signal<Vec<Overwrite>>,
    /// Whose rules are shown, once somebody was picked.
    picked: Signal<Option<Target>>,
    /// Changes and their channel. The first is sent once the one before it is
    /// through: each holds all of its target's rules, so a later one that
    /// arrived first would be undone.
    waiting: Signal<Vec<(i64, Overwrite)>>,
    sending: Signal<Option<(i64, Overwrite)>>,
}

impl State {
    /// Read the rules of `channel` as they are now. What is on its way there
    /// goes on top.
    fn load(self, channel: i64) {
        let read = crate::backend::channel_overwrites(channel);
        runtime_core::spawn_then_in(&crate::app::shell_alive(), read, move |answer| match answer {
            Ok(rules) => {
                let on_its_way = self.sending.get().into_iter().chain(self.waiting.get()).filter(|(at, _)| *at == channel);
                self.rules.set(on_its_way.fold(rules, |rules, (_, rule)| with_rule(&rules, rule)));
            }
            Err(why) => crate::toast::failed(why),
        });
    }

    /// Show `rule` and send it.
    fn change(self, channel: i64, rule: Overwrite) {
        self.rules.update(|rules| with_rule(rules, rule));
        self.waiting.update(|waiting| {
            let same = |(at, waits): &(i64, Overwrite)| *at == channel && waits.target == rule.target;
            let mut waiting: Vec<_> = waiting.iter().filter(|&waits| !same(waits)).copied().collect();
            waiting.push((channel, rule));
            waiting
        });
    }

    fn send_next(self) {
        let next = self.waiting.with(|waiting| waiting.first().copied());
        let (Some((channel, rule)), None) = (next, self.sending.get()) else { return };
        self.sending.set(next);
        self.waiting.update(|waiting| waiting[1..].to_vec());
        let sent = crate::backend::set_channel_overwrite(channel, rule.target, rule.allow, rule.deny);
        runtime_core::spawn_then_in(&crate::app::shell_alive(), sent, move |answer| {
            self.sending.set(None);
            let Err(why) = answer else { return };
            // What waits was made on top of what is refused.
            self.waiting.update(|waiting| waiting.iter().filter(|(at, _)| *at != channel).copied().collect());
            crate::toast::failed(why);
            if self.open.with(|open| open.as_ref().is_some_and(|(id, _)| *id == channel)) {
                self.load(channel);
            }
        });
    }
}

thread_local! {
    static STATE: Cell<Option<State>> = const { Cell::new(None) };
}

fn state() -> State {
    STATE.with(|s| s.get()).expect("channel_permissions::install runs in app_shell")
}

/// Set up the dialog's state (once, from `app_shell`).
pub(crate) fn install() {
    let s = State {
        open: signal(None),
        rules: signal(Vec::new()),
        picked: signal(None),
        waiting: signal(Vec::new()),
        sending: signal(None),
    };
    STATE.with(|c| c.set(Some(s)));
    runtime_core::effect!({ s.send_next() });
}

/// The open/closed signal, for Escape (see `app::popups`).
pub(crate) fn open_signal() -> Signal<Option<(i64, String)>> {
    state().open
}

/// Open the dialog for `channel_id`.
pub(crate) fn open_for(channel_id: i64, name: String) {
    let s = state();
    s.rules.set(Vec::new());
    s.picked.set(None);
    s.open.set(Some((channel_id, name)));
    s.load(channel_id);
}

/// Something about a server or its channels changed, here or elsewhere: show the
/// rules as they are now, unless the dialog's channel is gone.
pub(crate) fn read_again() {
    let s = state();
    let Some((channel, _)) = s.open.get() else { return };
    if crate::backend::channel_gone(channel) {
        s.open.set(None);
    } else {
        s.load(channel);
    }
}

/// `target`'s rules: what it is allowed, and what it is denied.
fn rules_of(rules: &[Overwrite], target: Target) -> Overwrite {
    let known = rules.iter().find(|rule| rule.target == target).copied();
    known.unwrap_or(Overwrite { target, allow: Permissions::NONE, deny: Permissions::NONE })
}

fn with_rule(rules: &[Overwrite], rule: Overwrite) -> Vec<Overwrite> {
    let mut rules: Vec<_> = rules.iter().filter(|known| known.target != rule.target).copied().collect();
    rules.push(rule);
    rules
}

/// What a channel says about one permission.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Rule {
    Deny,
    AsServer,
    Allow,
}

impl Rule {
    /// The buttons of a permission: what each stands for, its name and test id.
    const ALL: [(Rule, &'static str, &'static str, IconData); 3] = [
        (Rule::Deny, "Deny", "rule-deny", X),
        (Rule::AsServer, "As in the server", "rule-as-server", SLASH),
        (Rule::Allow, "Allow", "rule-allow", CHECK),
    ];

    fn of(rules: &Overwrite, flag: Permissions) -> Rule {
        if rules.allow.contains(flag) {
            Rule::Allow
        } else if rules.deny.contains(flag) {
            Rule::Deny
        } else {
            Rule::AsServer
        }
    }

    /// `rules` with this for `flag`.
    fn put(self, flag: Permissions, rules: &Overwrite) -> Overwrite {
        let (allow, deny) = (rules.allow.minus(flag), rules.deny.minus(flag));
        let (allow, deny) = match self {
            Rule::Deny => (allow, deny.union(flag)),
            Rule::AsServer => (allow, deny),
            Rule::Allow => (allow.union(flag), deny),
        };
        Overwrite { allow, deny, ..*rules }
    }

    fn fill(self) -> RuleButtonFill {
        match self {
            Rule::Deny => RuleButtonFill::Deny,
            Rule::AsServer => RuleButtonFill::AsServer,
            Rule::Allow => RuleButtonFill::Allow,
        }
    }
}

/// Whose rules can be set, the ones that have some first: the server's `roles`,
/// and with `everybody` @everyone and the members named in `rules` too.
fn targets(everybody: bool, rules: &[Overwrite], roles: &[CustomRole]) -> Vec<Target> {
    let roles = roles.iter().map(|role| Target::Role(role.id));
    if !everybody {
        return roles.collect();
    }
    let mut targets = vec![Target::Everyone];
    for target in rules.iter().map(|rule| rule.target).chain(roles) {
        if !targets.contains(&target) {
            targets.push(target);
        }
    }
    targets
}

/// Tells the lines of a list of targets apart.
fn key_of(target: Target) -> i64 {
    target.db_parts().1
}

fn role(target: Target) -> Option<CustomRole> {
    let Target::Role(id) = target else { return None };
    crate::mentions::revision();
    crate::mentions::roles().roles.into_iter().find(|role| role.id == id)
}

/// A role's or member's name for the dialog.
fn target_name(target: Target) -> String {
    match target {
        Target::Everyone => "@everyone".to_string(),
        Target::Role(_) => role(target).map_or_else(|| "(deleted role)".to_string(), |role| role.name),
        Target::Member(id) => {
            crate::mentions::username_of(id).map_or_else(|| format!("user {id}"), |user| crate::auth::shown_name(&user))
        }
    }
}

/// Why nothing can be changed for `target`, if it can't.
fn refusal(target: Target) -> Option<&'static str> {
    let role = role(target)?;
    if role.permissions.contains(Permissions::ADMINISTRATOR) {
        Some("This role has Administrator, which allows everything in every channel.")
    } else {
        (!crate::mentions::reaches(role.position)).then_some("Only roles below your highest role can be changed.")
    }
}

/// The dialog, in the page while it is open for a channel.
pub(crate) fn dialog() -> Element {
    let open = state().open;
    ui! {
        match open.get() {
            None => {},
            Some((channel, name)) => { ChannelPermissions(channel = *channel, name = name.clone()) },
        }
    }
}

#[component]
fn ChannelPermissions(#[prop(static)] channel: i64, #[prop(static)] name: String) -> Element {
    let State { open, rules, picked, .. } = state();
    let everybody = crate::backend::capabilities().private_channels;
    let all = memo(move || {
        crate::mentions::revision();
        rules.with(|rules| targets(everybody, rules, &crate::mentions::roles().roles))
    });
    // The first that can be changed, until one is picked.
    let shown = memo(move || {
        all.with(|all| {
            let picked = picked.get().filter(|picked| all.contains(picked));
            let open_to_change = || all.iter().find(|target| refusal(**target).is_none()).copied();
            picked.or_else(open_to_change).or_else(|| all.first().copied())
        })
    });
    let refused = memo(move || shown.get().and_then(refusal));
    let flags: Vec<_> =
        Permissions::FLAGS.into_iter().filter(|(flag, ..)| Permissions::CHANNEL_SCOPED.contains(*flag)).collect();
    ui! {
        Dialog(
            test_id = "channel-permissions",
            title = "Channel Permissions",
            about = format!("#{name}"),
            size = DialogSize::Wide,
            on_close = move || open.set(None),
        ) {
            if everybody {
                PrivateChannel(channel = channel)
            }
            if shown.get().is_none() {
                text(style = DialogText()) {
                    "This server has no roles yet. They are made in its settings, on the page Roles."
                }
            } else {
                view(style = DialogList()) {
                    DialogPart(label = "Role") {
                        view(style = ChoiceRow()) {
                            for target in all, key = key_of(target) {
                                ChoiceChip(
                                    test_id = "rules-of",
                                    label = rx!(target_name(target)),
                                    chosen = rx!(shown.get() == Some(target)),
                                    on_press = move || picked.set(Some(target)),
                                )
                            }
                        }
                        .a11y_role(Role::RadioGroup)
                        text(style = ChoiceAbout()) { move || refused.get().unwrap_or(ABOUT).to_string() }
                    }
                    DialogPart(label = "Permissions") {
                        for entry in flags.iter(), key = entry.1 {{
                            let (flag, name, about) = *entry;
                            let set = move |rule: Rule| {
                                if let Some(target) = shown.get() {
                                    state().change(channel, rules.with(|rules| rule.put(flag, &rules_of(rules, target))));
                                }
                            };
                            ui! {
                                PermissionLine(
                                    name = name,
                                    about = about,
                                    rule = memo(move || shown.get().map_or(Rule::AsServer, |target| {
                                        rules.with(|rules| Rule::of(&rules_of(rules, target), flag))
                                    })),
                                    locked = memo(move || refused.get().is_some()),
                                    on_pick = Rc::new(set) as Rc<dyn Fn(Rule)>,
                                )
                            }
                        }}
                    }
                }
            }
        }
    }
}

/// A permission, and the three buttons that say what goes for it here.
#[component]
fn PermissionLine(
    #[prop(static)] name: &'static str,
    #[prop(static)] about: &'static str,
    #[prop(required)] rule: Memo<Rule>,
    #[prop(required)] locked: Memo<bool>,
    #[prop(required)] on_pick: Rc<dyn Fn(Rule)>,
) -> Element {
    ui! {
        view(style = RuleLine()) {
            view(style = ChoiceText()) {
                text(style = ChoiceName()) { name }
                text(style = ChoiceAbout()) { about }
            }
            view(style = RuleButtons()) {
                for button in Rule::ALL.iter(), key = button.1 {{
                    let (stands_for, label, test_id, glyph) = *button;
                    let on_pick = on_pick.clone();
                    let chosen = memo(move || rule.get() == stands_for);
                    let tint = move || {
                        theme::live(if !chosen.get() {
                            theme::TEXT_MUTED
                        } else if stands_for == Rule::AsServer {
                            theme::TEXT_STRONG
                        } else {
                            theme::TEXT_ON_ACCENT
                        })
                    };
                    let fill = rx!(if chosen.get() { stands_for.fill() } else { RuleButtonFill::Rest });
                    let tall = rx!(if mobile::is_phone() { RuleButtonTall::Yes } else { RuleButtonTall::No });
                    ui! {
                        Tooltip(label = label) {
                            pressable(
                                on_click = move || {
                                    if !chosen.get() {
                                        on_pick(stands_for);
                                    }
                                },
                                disabled = move || locked.get(),
                                style = RuleButton().fill(fill).tall(tall),
                                test_id = test_id,
                                a11y_label = label,
                                a11y_role = Role::RadioButton,
                                a11y_state = move || if chosen.get() { AccessibilityTraits::CHECKED } else { AccessibilityTraits::empty() },
                            ) {
                                icon(data = glyph, color = tint, size = GLYPH_PX)
                            }
                        }
                    }
                }}
            }
            .a11y_role(Role::RadioGroup)
            .a11y_label(name)
        }
    }
}

/// The switch that makes the channel private, and who is let in while it is.
#[component]
fn PrivateChannel(#[prop(static)] channel: i64) -> Element {
    let s = state();
    let adding = signal(false);
    let private = memo(move || {
        s.rules.with(|rules| rules_of(rules, Target::Everyone).deny.contains(Permissions::VIEW_CHANNEL))
    });
    let inside = memo(move || {
        s.rules.with(|rules| {
            let let_in = |rule: &&Overwrite| {
                rule.target != Target::Everyone && rule.allow.contains(Permissions::VIEW_CHANNEL)
            };
            rules.iter().filter(let_in).map(|rule| rule.target).collect::<Vec<Target>>()
        })
    });
    let outside = memo(move || {
        crate::mentions::revision();
        let roles = crate::mentions::roles().roles.into_iter().map(|role| Target::Role(role.id));
        let members = crate::mentions::member_ids().into_iter().map(Target::Member);
        roles.chain(members).filter(|target| inside.with(|inside| !inside.contains(target))).collect::<Vec<Target>>()
    });
    let see = move |target: Target, rule: Rule| {
        s.change(channel, s.rules.with(|rules| rule.put(Permissions::VIEW_CHANNEL, &rules_of(rules, target))));
    };
    let turn = move || {
        if private.get() {
            return see(Target::Everyone, Rule::AsServer);
        }
        // Whoever is no administrator is let in by name first, or they would
        // lock themselves out.
        if crate::mentions::my_rank() != Rank::Owner && !crate::mentions::can(Permissions::ADMINISTRATOR) {
            let me = crate::auth::CURRENT_USER_ID.load(std::sync::atomic::Ordering::SeqCst);
            see(Target::Member(me), Rule::Allow);
        }
        see(Target::Everyone, Rule::Deny);
    };
    ui! {
        view(style = DialogList()) {
            SwitchRow(
                test_id = "channel-private",
                label = "Private channel",
                about = "Only the roles and members you choose can see it.",
                on = private,
                on_press = turn,
            )
            if private.get() {
                DialogPart(label = "Who can access this channel") {
                    for target in inside, key = key_of(target) {
                        view(style = DialogRow()) {
                            text(style = DialogText()) { move || target_name(target) }
                            IconButton(
                                test_id = "channel-access-remove",
                                label = "Remove",
                                glyph = X,
                                on_press = move || see(target, Rule::AsServer),
                            )
                        }
                    }
                    if adding.get() {
                        view(style = ChoiceRow()) {
                            for target in outside, key = key_of(target) {
                                TextButton(
                                    test_id = "channel-access-target",
                                    label = rx!(target_name(target)),
                                    kind = ButtonKind::Secondary,
                                    size = ButtonSize::Small,
                                    on_press = move || {
                                        adding.set(false);
                                        see(target, Rule::Allow);
                                    },
                                )
                            }
                        }
                    } else {
                        view(style = ChoiceRow()) {
                            TextButton(
                                test_id = "channel-access-add",
                                label = "Add role or member",
                                kind = ButtonKind::Secondary,
                                size = ButtonSize::Small,
                                on_press = move || adding.set(true),
                            )
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SEND: Permissions = Permissions::SEND_MESSAGES;
    const REACT: Permissions = Permissions::ADD_REACTIONS;

    fn overwrite(target: Target, allow: Permissions, deny: Permissions) -> Overwrite {
        Overwrite { target, allow, deny }
    }

    #[test]
    fn a_permission_is_allowed_denied_or_left_to_the_server() {
        let start = overwrite(Target::Role(7), SEND, REACT);
        assert_eq!(Rule::of(&start, SEND), Rule::Allow);
        assert_eq!(Rule::of(&start, REACT), Rule::Deny);
        assert_eq!(Rule::of(&start, Permissions::VIEW_CHANNEL), Rule::AsServer);
        for (rule, ..) in Rule::ALL {
            let changed = rule.put(SEND, &start);
            assert_eq!(Rule::of(&changed, SEND), rule);
            assert_eq!(Rule::of(&changed, REACT), Rule::Deny, "the others stay");
        }
    }

    #[test]
    fn a_rule_takes_the_place_of_the_one_before() {
        let rules = [overwrite(Target::Role(7), SEND, REACT), overwrite(Target::Role(8), REACT, SEND)];
        let changed = with_rule(&rules, overwrite(Target::Role(7), REACT, SEND));
        assert_eq!(changed.len(), 2);
        assert_eq!(rules_of(&changed, Target::Role(7)).allow, REACT);
        assert_eq!(rules_of(&changed, Target::Role(8)), rules[1]);
        assert_eq!(rules_of(&changed, Target::Role(9)).allow, Permissions::NONE);
    }

    #[test]
    fn everyone_and_members_are_offered_only_where_they_can_have_rules() {
        let role = |id| CustomRole {
            id,
            server_id: 1,
            name: format!("role {id}"),
            color: String::new(),
            mentionable: false,
            hoist: false,
            position: id,
            permissions: Permissions::NONE,
        };
        let roles = [role(8), role(7)];
        let rules = [overwrite(Target::Member(3), SEND, REACT), overwrite(Target::Role(7), SEND, REACT)];
        assert_eq!(targets(false, &rules, &roles), [Target::Role(8), Target::Role(7)]);
        assert_eq!(
            targets(true, &rules, &roles),
            [Target::Everyone, Target::Member(3), Target::Role(7), Target::Role(8)],
        );
    }
}
