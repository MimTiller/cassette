//! The channels of the open server, each category followed by its own.
//!
//! A row is built when its channel appears, and again only when that gets
//! another name. Whether it is open, what waits in it and who is in its call
//! each row shows by itself: a message somewhere else neither starts the videos
//! under a voice channel again nor takes a row away from under the pointer.

use super::member_panels::{action_menu, MenuEntry};
use super::shell_state::open_channel;
use super::voice_people::VoicePeople;
use super::*;
use crate::controls::{on_press_key, on_press_or_menu};
use crate::count_badge::CountBadge;
use crate::icon_button::{IconButton, IconButtonSize, Press};
use crate::servers::ChannelSummary;
use crate::styles::{
    CategoryChevron, CategoryChevronShut, CategoryGear, CategoryName, CategoryNameLit, CategoryRow, ChannelName,
    ChannelNameInk, ChannelRow, ChannelRowFill, ChannelRowTall, ChannelRows, UnreadEdge, UnreadMark, VoiceChannel,
    VoiceNote, VoiceNoteTone, CHANNEL_GLYPH_PX,
};
use discord_server::notification_settings::{NotificationSetting, Scope};
use discord_server::permissions::Permissions;
use runtime_core::accessibility::Role;
use runtime_core::{component, rx, IconData, Memo};

/// The size of the bell after a muted channel's name, and of a category's arrow.
const BELL_PX: f32 = 14.0;
const ARROW_PX: f32 = 12.0;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Category,
    Text { private: bool },
    Voice,
}

/// One line of the list.
#[derive(Clone, Debug, PartialEq)]
struct Line {
    id: i64,
    name: String,
    kind: Kind,
}

impl Line {
    fn of(channel: &ChannelSummary) -> Self {
        let kind = match channel.kind.as_str() {
            "category" => Kind::Category,
            "text" => Kind::Text { private: channel.private },
            _ => Kind::Voice,
        };
        Self { id: channel.id, name: channel.name.clone(), kind }
    }
}

/// The lines of `channels`: those outside any category, then every category
/// followed by its own. One that is `shut` keeps them to itself.
fn lines(channels: &[ChannelSummary], shut: &[i64]) -> Vec<Line> {
    let (categories, channels): (Vec<_>, Vec<_>) = channels.iter().partition(|c| c.kind == "category");
    let within = |category: i64| channels.iter().filter(move |c| c.parent_channel_id == Some(category)).map(|c| Line::of(c));
    let outside = channels.iter().filter(|c| !categories.iter().any(|category| c.parent_channel_id == Some(category.id)));
    let mut lines: Vec<Line> = outside.map(|c| Line::of(c)).collect();
    for category in &categories {
        lines.push(Line::of(category));
        if !shut.contains(&category.id) {
            lines.extend(within(category.id));
        }
    }
    lines
}

/// The channels of `server`, which is the open one.
#[component]
pub(super) fn ChannelList(#[prop(required)] shell: ShellState, #[prop(static)] server: i64) -> Element {
    let ShellState { live_channels, live_collapsed, .. } = shell.clone();
    let rows = memo(move || live_channels.with(|channels| live_collapsed.with(|shut| lines(channels, shut))));
    ui! {
        view(style = ChannelRows()) {
            if rows.with(Vec::is_empty) {
                text(style = empty_note()) { "No channels yet" }
            }
            for line in rows, key = row_key(&line) {
                Row(shell = shell.clone(), server = server, line = line)
            }
        }
    }
}

/// The small uppercase line that stands in for a list with nothing in it.
fn empty_note() -> StyleRules {
    StyleRules {
        padding_top: Some(px(14.0)),
        padding_bottom: Some(px(4.0)),
        padding_left: Some(px(16.0)),
        padding_right: Some(px(16.0)),
        ..section_label()
    }
}

#[component]
fn Row(#[prop(required)] shell: ShellState, #[prop(static)] server: i64, #[prop(required)] line: Line) -> Element {
    let Line { id, name, kind } = line;
    match kind {
        Kind::Category => ui! { Category(shell = shell, server = server, id = id, name = name) },
        Kind::Text { private } => ui! { TextChannel(shell = shell, server = server, id = id, name = name, private = private) },
        Kind::Voice => ui! { VoiceLine(shell = shell, server = server, id = id, name = name) },
    }
}

/// A category's line. A press shows or hides its channels. Whoever may change
/// it gets a menu, by the button at its end or a right press.
#[component]
fn Category(
    #[prop(required)] shell: ShellState,
    #[prop(static)] server: i64,
    #[prop(static)] id: i64,
    #[prop(static)] name: String,
) -> Element {
    let ShellState { live_collapsed, live_chan_menu: menu, .. } = shell.clone();
    let shut = memo(move || live_collapsed.with(|all| all.contains(&id)));
    // What the server asks of whoever renames or deletes a category.
    let manages = memo(|| crate::mentions::can(Permissions::MANAGE_SERVER));
    let hovered = signal(false);
    // The keyboard is on it, or on its button.
    let focused = signal(false);
    let row: Ref<ViewHandle> = Ref::new();
    let toggle = move || {
        live_collapsed.update(|all| {
            if all.contains(&id) {
                all.iter().copied().filter(|other| *other != id).collect()
            } else {
                all.iter().copied().chain([id]).collect()
            }
        });
    };
    let entries = {
        let name = name.clone();
        move || {
            let (rename, delete) = ((shell.clone(), name.clone()), (shell.clone(), name.clone()));
            vec![
                ("Rename", false, Rc::new(move || rename.0.ask_rename(Renamed::Category { server, id }, &rename.1)) as Rc<dyn Fn()>),
                ("Delete", true, Rc::new(move || delete.0.ask_delete(id, &delete.1, true))),
            ]
        }
    };
    ui! {
        view(style = CategoryRow(), test_id = "live-category") {
            view(style = CategoryChevron().shut(rx!(if shut.get() { CategoryChevronShut::Yes } else { CategoryChevronShut::No }))) {
                icon(CHEVRON_DOWN)
                    .color(move || theme::live(if hovered.get() { theme::TEXT_NORMAL } else { theme::TEXT_FAINT }))
                    .size(ARROW_PX)
            }
            text(style = CategoryName().lit(rx!(if hovered.get() { CategoryNameLit::Yes } else { CategoryNameLit::No }))) { name }
            if manages.get() && (hovered.get() || focused.get() || menu.get() == Some(id)) {
                view(style = CategoryGear()) {
                    IconButton(
                        test_id = "live-category-gear",
                        label = "Edit Category",
                        glyph = SETTINGS,
                        size = IconButtonSize::Small,
                        open = rx!(menu.get() == Some(id)),
                        on_press = move || menu.set(Some(id)),
                    )
                }
            }
            { action_menu(menu, id, row, entries) }
        }
        .bind(row)
        .a11y_role(Role::Button)
        .focusable(true)
        .on_key_down(on_press_key(toggle))
        .on_focus(move |within| focused.set(within))
        .on_hover(move |over| hovered.set(over))
        .on_touch(on_press_or_menu(
            move |_, _| toggle(),
            move |_, _| {
                if manages.peek() {
                    menu.set(Some(id));
                }
            },
        ))
    }
}

/// A text channel. A press opens it.
#[component]
fn TextChannel(
    #[prop(required)] shell: ShellState,
    #[prop(static)] server: i64,
    #[prop(static)] id: i64,
    #[prop(static)] name: String,
    #[prop(static)] private: bool,
) -> Element {
    let open = {
        let shell = shell.clone();
        move || {
            shell.voice_stage.set(None);
            mobile::show(mobile::Pane::Chat);
            open_channel(&shell, server, id);
        }
    };
    ui! {
        ChannelLine(
            test_id = "live-channel-row",
            shell = shell,
            server = server,
            id = id,
            name = name,
            glyph = if private { LOCK } else { HASH },
            on_press = open,
        )
    }
}

/// A voice channel, the people in it, and why it could not be joined. A press
/// joins it; on the one this tab is in it opens or closes the stage. The stage
/// of one it is joining opens when the call is there.
#[component]
fn VoiceLine(
    #[prop(required)] shell: ShellState,
    #[prop(static)] server: i64,
    #[prop(static)] id: i64,
    #[prop(static)] name: String,
) -> Element {
    let ShellState { joined_voice, joining, live_voice_roster, live_voice_rev, voice_error, voice_stage, .. } = shell.clone();
    let here = memo(move || voice_call::current(joining.get(), joined_voice.get()).is_some_and(|(_, at)| at == id));
    let people = crate::call_people::people_in(id, &live_voice_roster, live_voice_rev);
    let problem = memo(move || voice_error.get().and_then(|(at, why)| (at == id).then_some(why)));
    let no_calls = crate::backend::capabilities().voice == crate::backend::VoiceProvider::None;
    let press = {
        let shell = shell.clone();
        move || {
            if here.peek() {
                // Leaving is the strip's button, and the stage's.
                voice_stage.set(if voice_stage.get() == Some(id) { None } else { Some(id) });
            } else {
                voice_call::join(&shell, server, id);
            }
        }
    };
    ui! {
        view(style = VoiceChannel()) {
            ChannelLine(
                test_id = "live-voice-row",
                shell = shell.clone(),
                server = server,
                id = id,
                name = name,
                glyph = VOLUME_2,
                here = here,
                on_press = press,
            )
            VoicePeople(shell = shell, channel = id, people = people)
            match problem.get() {
                None => {},
                Some(why) => { text(style = VoiceNote().tone(VoiceNoteTone::Wrong)) { why.clone() } }
            }
            // The row says that there are no calls, rather than refuse every press.
            if no_calls {
                text(style = VoiceNote()) { crate::backend::VOICE_NOT_ENABLED }
            }
        }
    }
}

/// What a row shows of the messages that nobody has read yet.
#[derive(Clone, Copy, PartialEq)]
struct Waiting {
    /// The channel is muted, by its own setting or its server's.
    muted: bool,
    /// Its name stands out.
    news: bool,
    /// The mark at the sidebar's edge. A number takes its place.
    mark: bool,
    mentions: i64,
}

/// What waits in `channel`, as far as the user wants to know.
fn waiting(s: &ShellState, server: i64, channel: i64) -> Memo<Waiting> {
    let ShellState { live_unread, live_unread_rev, notif_level, .. } = s.clone();
    memo(move || {
        live_unread_rev.get();
        crate::notif_prefs::revision();
        let (messages, mentions) = live_unread.borrow().get(&channel).copied().unwrap_or_default();
        let (mark, badge) = crate::notif_prefs::shows(server, channel, notif_level.get());
        let muted = crate::notif_prefs::muted(Scope::Channel, channel) || crate::notif_prefs::muted(Scope::Server, server);
        Waiting {
            muted,
            news: messages > 0 && !muted,
            mark: mark && messages > 0 && mentions == 0,
            mentions: if badge { mentions } else { 0 },
        }
    })
}

/// A channel's own line: what it is, its name, and at its end how often the
/// user is named in what waits there and, under the pointer or the keyboard's
/// focus, the button of its menu. A right press opens the menu too.
#[component]
fn ChannelLine(
    #[prop(static)] test_id: &'static str,
    #[prop(required)] shell: ShellState,
    #[prop(static)] server: i64,
    #[prop(static)] id: i64,
    #[prop(static)] name: String,
    #[prop(static, default = HASH)] glyph: IconData,
    /// The voice channel this tab is in, or on its way into.
    here: bool,
    #[prop(static)] on_press: Press,
) -> Element {
    let ShellState { active_live_channel, live_chan_menu: menu, stage_shown, .. } = shell.clone();
    let here = memo(move || here.get());
    let hovered = signal(false);
    // The keyboard is on it, or on its button.
    let focused = signal(false);
    let row: Ref<ViewHandle> = Ref::new();
    let waiting = waiting(&shell, server, id);
    // What the chat column shows: the open channel, or the stage over it.
    let selected = memo(move || stage_shown.get().or(active_live_channel.get()) == Some(id));
    let fill = rx!(match (selected.get(), hovered.get()) {
        (true, _) => ChannelRowFill::Open,
        (false, true) => ChannelRowFill::Lit,
        (false, false) => ChannelRowFill::Rest,
    });
    let ink = rx!(if selected.get() || here.get() || waiting.get().news {
        ChannelNameInk::Strong
    } else if hovered.get() {
        ChannelNameInk::Lit
    } else if waiting.get().muted {
        ChannelNameInk::Faint
    } else {
        ChannelNameInk::Rest
    });
    let entries = {
        let name = name.clone();
        move || channel_menu(&shell, server, id, &name)
    };
    let key = on_press.clone();
    ui! {
        view(style = ChannelRow().fill(fill).tall(rx!(if mobile::is_phone() { ChannelRowTall::Yes } else { ChannelRowTall::No })), test_id = test_id) {
            icon(glyph).color(move || theme::live(if here.get() { TEXT } else { TEXT_MUTED })).size(CHANNEL_GLYPH_PX)
            text(style = ChannelName().ink(ink)) { name }
            if waiting.get().muted {
                view(test_id = "muted-bell-icon") {
                    icon(BELL_OFF).color(|| theme::live(theme::TEXT_FAINT)).size(BELL_PX)
                }
            }
            CountBadge(count = rx!(waiting.get().mentions), test_id = "unread-count-badge")
            if hovered.get() || focused.get() || menu.get() == Some(id) {
                IconButton(
                    test_id = "live-channel-gear",
                    label = "Edit Channel",
                    glyph = SETTINGS,
                    size = IconButtonSize::Small,
                    open = rx!(menu.get() == Some(id)),
                    on_press = move || menu.set(Some(id)),
                )
            }
            if waiting.get().mark {
                view(style = UnreadEdge()) {
                    view(style = UnreadMark(), test_id = "unread-side-pill") {}
                }
            }
            { action_menu(menu, id, row, entries) }
        }
        .bind(row)
        .a11y_role(Role::Button)
        .focusable(true)
        .on_key_down(on_press_key(move || key.run()))
        .on_focus(move |within| focused.set(within))
        .on_hover(move |over| hovered.set(over))
        .on_touch(on_press_or_menu(move |_, _| on_press.run(), move |_, _| menu.set(Some(id))))
    }
}

/// What the menu of the channel `id` offers right now, to somebody who may do
/// what this user may.
fn channel_menu(s: &ShellState, server: i64, id: i64, name: &str) -> Vec<MenuEntry> {
    let mut entries: Vec<MenuEntry> = Vec::new();
    let (unread, unread_rev) = (s.live_unread.clone(), s.live_unread_rev);
    if !super::unread::channels_to_mark(&unread.borrow(), &[id]).is_empty() {
        let unread = unread.clone();
        entries.push(("Mark As Read", false, Rc::new(move || super::unread::clear(&unread, unread_rev, &[id]))));
    }
    entries.push(("Copy Channel ID", false, Rc::new(move || crate::toast::copy(id.to_string(), "Channel ID copied"))));
    let named = |run: fn(i64, String)| {
        let name = name.to_string();
        Rc::new(move || run(id, name.clone())) as Rc<dyn Fn()>
    };
    let notifications = |id, name| crate::notif_menu::open_for(Scope::Channel, id, name);
    if crate::notif_prefs::muted(Scope::Channel, id) {
        entries.push((
            "Unmute Channel",
            false,
            Rc::new(move || {
                crate::notif_prefs::set(NotificationSetting { muted_until: None, ..crate::notif_prefs::get(Scope::Channel, id) })
            }),
        ));
    } else {
        entries.push(("Mute Channel", false, named(notifications)));
    }
    entries.push(("Notification Settings", false, named(notifications)));
    // The server asks for a right that no role made here has by itself. The
    // owner and administrators have every right.
    if crate::mentions::can(Permissions::ADMINISTRATOR) {
        entries.push(("Permissions", false, named(crate::channel_permissions::open_for)));
    }
    // What the server asks of whoever renames or deletes a channel.
    if crate::mentions::can(Permissions::MANAGE_SERVER) {
        let (rename, delete) = ((s.clone(), name.to_string()), (s.clone(), name.to_string()));
        entries.push(("Rename", false, Rc::new(move || rename.0.ask_rename(Renamed::Channel { server, id }, &rename.1))));
        entries.push(("Delete", true, Rc::new(move || delete.0.ask_delete(id, &delete.1, false))));
    }
    entries
}

#[cfg(test)]
mod tests {
    use super::*;

    fn channel(id: i64, kind: &str, parent: Option<i64>) -> ChannelSummary {
        ChannelSummary {
            id,
            name: format!("{kind} {id}"),
            kind: kind.to_string(),
            position: id,
            parent_channel_id: parent,
            private: false,
        }
    }

    fn ids(channels: &[ChannelSummary], shut: &[i64]) -> Vec<i64> {
        lines(channels, shut).iter().map(|line| line.id).collect()
    }

    #[test]
    fn a_category_is_followed_by_its_own_channels() {
        let all = [
            channel(1, "category", None),
            channel(2, "text", Some(1)),
            channel(3, "category", None),
            channel(4, "text", None),
            channel(5, "voice", Some(1)),
            channel(6, "voice", Some(3)),
        ];
        assert_eq!(ids(&all, &[]), [4, 1, 2, 5, 3, 6]);
        assert_eq!(ids(&all, &[1]), [4, 1, 3, 6], "a shut one hides them");
        assert_eq!(lines(&all, &[]).last().map(|line| line.kind), Some(Kind::Voice));
    }

    #[test]
    fn a_channel_of_a_category_that_is_not_there_stands_outside() {
        assert_eq!(ids(&[channel(1, "category", None), channel(2, "text", Some(9))], &[]), [2, 1]);
    }
}
