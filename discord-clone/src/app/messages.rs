//! `app_shell` section, split out of `app.rs`. Reads the shared state
//! through `ShellState`; returns the elements the final layout places.

use crate::conversation_start::{ConversationStart, StartGlyph};
use crate::day_line::DayLine;
use crate::hint::{Hint, HintPlace};
use crate::icon_button::{IconButton, IconButtonSize, Press};
use crate::skeleton::{Skeleton, SkeletonKind};
use crate::styles::{UnreadBar, UnreadBarAction, UnreadBarActionReach, UnreadBarText};
use crate::text_button::TextButton;
use crate::theme;
use crate::unsent_message::UnsentMessage;
use super::member_list::MembersButton;
use super::message_editor::{Changing, MessageEditor};
use super::pinned::Pins;
use super::*;
use discord_server::permissions::Permissions;
use icons_lucide::MESSAGES_SQUARE;
use runtime_core::component;

pub(super) struct MessagesParts {
    pub(super) header: Element,
    pub(super) sent_messages: Element,
    /// Over the list while the channel's messages are on their way, or no
    /// channel is open.
    pub(super) instead: Element,
    pub(super) typing_row: Element,
    pub(super) unread_bar: Element,
}

/// The messages that were unread when their channel was opened.
#[derive(Clone, Copy, PartialEq)]
struct Unread {
    channel: i64,
    span: crate::backend::UnreadSpan,
}

thread_local! {
    /// What the jump-to-first-unread bar tells of, while it shows.
    static UNREAD_BAR: Cell<Option<Signal<Option<Unread>>>> = const { Cell::new(None) };
}

/// The bar shows when a channel opens with more unread messages than fit
/// on a screen.
const UNREAD_BAR_MIN: usize = 10;

/// The header bar's height with its bottom line, the same as the sidebar's
/// header beside it, and the space above and below what it holds.
const HEADER_PX: f32 = 49.0;
const HEADER_PAD_Y: f32 = 8.0;

/// `channel` was opened, with the messages of `span` unread.
pub(super) fn note_unread_on_open(channel: i64, span: Option<crate::backend::UnreadSpan>) {
    if let Some(bar) = UNREAD_BAR.with(|b| b.get()) {
        bar.set(span.map(|span| Unread { channel, span }));
    }
}

/// The reader is at the first of them.
pub(super) fn drop_unread_bar() {
    if let Some(bar) = UNREAD_BAR.with(|b| b.get()).filter(|bar| bar.is_alive()) {
        bar.set(None);
    }
}

pub(super) fn build(s: &ShellState) -> MessagesParts {
    let ShellState { active_live_channel, active_live_server, arrived, blocked_users, gateway, live_attachments, live_channels, live_editing, live_messages, live_servers, live_presence_rev, live_revision, member_panel_width, members_pref, picker, pin_counts, reaction_rev, reactions, reply_ctx, reply_target, revealed_blocked, search_results, sidebar_width, .. } = s.clone();
    // --- main view -------------------------------------------------------
    let header_style = StyleRules {
        // At least as tall as the sidebar's header; the phone's two-line title
        // needs more, so the row must not shrink back to this.
        min_height: Some(px(HEADER_PX)),
        flex_shrink: Some(grow(0.0)),
        padding_top: Some(px(HEADER_PAD_Y)),
        padding_bottom: Some(px(HEADER_PAD_Y)),
        padding_left: Some(px(16.0)),
        padding_right: Some(px(16.0)),
        border_bottom_width: Some(border_width(1.0)),
        border_bottom_color: Some(col(BORDER)),
        // A phone window can't fit title + search + all moderation icons on
        // one line; let them wrap onto a second line instead of clipping the
        // right-hand controls out of the header.
        flex_direction: Some(FlexDirection::Row),
        flex_wrap: Some(FlexWrap::Wrap),
        align_items: Some(AlignItems::Center),
        gap: Some(px(8.0)),
        ..Default::default()
    };
    let hash_style = StyleRules { font_size: Some(px(20.0)), color: Some(col(TEXT_MUTED)), ..Default::default() };
    let title_style = StyleRules { font_size: Some(px(15.0)), font_weight: Some(FontWeight::SemiBold), color: Some(col(TEXT)), ..Default::default() };
    // Opening a search result: switch to its channel the way the sidebar
    // does, then let `jump` page back until the message is loaded.
    let on_goal: Rc<dyn Fn(i64, super::jump::Goal)> = Rc::new({
        let live_messages = live_messages.clone();
        let gw = gateway;
        move |channel_id: i64, goal: super::jump::Goal| {
            if active_live_channel.get() != Some(channel_id) {
                active_live_channel.set(Some(channel_id));
                if let Some(sid) = active_live_server.get() {
                    crate::auth::save_last_view_channel(sid, channel_id);
                }
                gw.request_history(channel_id, None);
            }
            let jump = super::jump::Jump {
                channel_id,
                live_messages: live_messages.clone(),
                live_revision,
                load: Rc::new(move |before| gw.request_history(channel_id, before)),
            };
            super::jump::start(jump, goal);
        }
    });
    let on_jump: Rc<dyn Fn(i64, i64)> = Rc::new({
        let on_goal = on_goal.clone();
        move |channel_id: i64, message_id: i64| on_goal(channel_id, super::jump::Goal::Message(message_id))
    });
    let shell = s.clone();
    let header = switch(
        move || {
            // The active live server's name rides in the key so a rename (the
            // `ServerSettingsChanged` frame's refetch of `live_servers`) re-renders
            // this header: the search box bakes its placeholder from the name.
            let server_name =
                live_servers.get().into_iter().find(|x| Some(x.id) == active_live_server.get()).map(|x| x.name).unwrap_or_default();
            (
                active_live_channel.get(),
                server_name,
                mobile::is_phone(),
                mobile::search_open(),
            )
        },
        move |(live_cid, search_server_name, phone, searching): &(Option<i64>, String, bool, bool)| {
            let header_style = header_style.clone();
            let hash_style = hash_style.clone();
            let title_style = title_style.clone();
            // Backend channels have no topic, so the header shows just the
            // channel's name.
            match *live_cid {
            None => ui! {
                    view(style = header_style) {
                        { mobile::back_button("mobile-back", || mobile::show(mobile::Pane::List)) }
                        text(style = StyleRules {
                            color: Some(col(TEXT_MUTED)),
                            ..hash_style
                        }) { "#".to_string() }
                        if arrived.get() {
                            text(style = title_style.clone()) { "No channel selected".to_string() }
                        } else {
                            Skeleton(kind = SkeletonKind::Title)
                        }
                    }
                },
            Some(live_id) => {
                let title = memo(move || {
                    live_channels
                        .with(|all| all.iter().find(|c| c.id == live_id).map(|c| c.name.clone()))
                        .unwrap_or_default()
                });
                // Phones: Discord's mobile header. Back, the channel name over "N Online", and a search icon that swaps the
                // title for the search box (and back).
                if *phone {
                    let online = move || {
                        // From the presence the server streams, not the member list (which a phone loads only with the member
                        // panel): every status but "offline" counts as online, as the member list groups them.
                        live_presence_rev.get();
                        active_live_server.get().map_or(0, crate::backend::online_in)
                    };
                    let searching = *searching;
                    let middle: Element = if searching {
                        ui! {
                            view(style = StyleRules { flex_grow: Some(grow(1.0)), min_width: Some(px(0.0)), ..Default::default() }) {
                                { super::search::search_box(active_live_server, search_server_name.clone(), on_jump.clone(), search_results.clone()) }
                            }
                        }
                    } else {
                        ui! {
                            view(style = StyleRules { flex_direction: Some(FlexDirection::Column), flex_grow: Some(grow(1.0)), min_width: Some(px(0.0)), ..Default::default() }, test_id = "phone-channel-title") {
                                view(style = StyleRules { flex_direction: Some(FlexDirection::Row), align_items: Some(AlignItems::Center), gap: Some(px(4.0)), ..Default::default() }) {
                                    text(style = hash_style.clone()) { "#".to_string() }
                                    text(style = StyleRules { max_lines: Some(1u32), ..title_style.clone() }) { move || title.get() }
                                }
                                view(style = StyleRules { flex_direction: Some(FlexDirection::Row), align_items: Some(AlignItems::Center), gap: Some(px(5.0)), ..Default::default() }) {
                                    view(style = StyleRules { width: Some(px(8.0)), height: Some(px(8.0)), background: Some(col(theme::SUCCESS)), ..rounded(4.0) }) {}
                                    text(style = StyleRules { font_size: Some(px(12.0)), color: Some(col(TEXT_MUTED)), ..Default::default() }) {
                                        move || format!("{} Online", online())
                                    }
                                }
                            }
                        }
                    };
                    return ui! {
                        view(style = header_style) {
                            { mobile::back_button("mobile-back", || { mobile::set_search(false); mobile::show(mobile::Pane::List) }) }
                            { middle }
                            IconButton(
                                test_id = "phone-search",
                                label = if searching { "Close Search" } else { "Search" },
                                glyph = if searching { icons_lucide::X } else { icons_lucide::SEARCH },
                                size = IconButtonSize::Touch,
                                side = ElementSide::Below,
                                on_press = move || mobile::set_search(!searching),
                            )
                            MembersButton(test_id = "toggle-members", pref = members_pref, size = IconButtonSize::Touch)
                        }
                    };
                }
                let members = ui! {
                    MembersButton(test_id = "toggle-members", pref = members_pref, size = IconButtonSize::Large)
                };
                let invite = Press::from({
                    let shell = shell.clone();
                    move || shell.invite_people()
                });
                return ui! {
                    view(style = header_style) {
                        { mobile::back_button("mobile-back", || mobile::show(mobile::Pane::List)) }
                        text(style = hash_style) { "#".to_string() }
                        text(style = title_style) { move || title.get() }
                        // The e2ee lock shows only when the backend truly
                        // encrypts; IdeaChat stores plaintext, so it stays off.
                        if crate::backend::capabilities().e2ee {
                            view(test_id = "e2ee-lock") {
                                icon(icons_lucide::LOCK).color(|| theme::live(TEXT_MUTED)).size(14.0)
                            }
                        }
                        // Spacer: eats the row's remaining width so the pin /
                        // invite actions sit at the far right.
                        view(style = StyleRules { flex_grow: Some(grow(1.0)), ..Default::default() }) {}
                        Pins(shell = shell.clone(), channel = live_id, on_jump = on_jump.clone())
                        // Hidden without Create Invite.
                        if crate::mentions::can(discord_server::permissions::Permissions::CREATE_INVITE) {
                            IconButton(
                                test_id = "invite-live",
                                label = "Invite People",
                                glyph = USER_PLUS,
                                size = IconButtonSize::Large,
                                side = ElementSide::Below,
                                on_press = invite.clone(),
                            )
                        }
                        { members }
                        { super::search::search_box(active_live_server, search_server_name.clone(), on_jump.clone(), search_results.clone()) }
                    }
                };
            }
            }
        },
    );

    // Message list — the gateway-fed buffer for the open channel.
    let live_read = live_messages.clone();
    // Attachments per wire `message_id` cloned for the row renderer below —
    // the gateway effect stored each frame's list; a row looks its id up.
    let attach_render = live_attachments.clone();
    // Shared reply/pin handles cloned so the `sent_messages` closure can move
    // its own copies (the action-bar wiring in `message_row_with_actions`).
    let reply_ctx_k = reply_ctx.clone();
    let reply_target_k = reply_target.clone();
    // The message list. `rows` turns the channel's buffer into plain row
    // data; the keyed `for` renders it. A row's key hashes everything it
    // shows, so a new message, an edit or a reaction rebuilds only the rows
    // it touches and every other row keeps its nodes.
    let popup_ctx = user_popups::UserPopupCtx::of(s);
    crate::mentions::set_open_user(Rc::new(move |uid, x, y| popup_ctx.open(uid, x, y, false)));
    crate::mentions::set_open_user_menu(Rc::new(move |uid, x, y| popup_ctx.open(uid, x, y, true)));
    let reactions_read = reactions.clone();
    // The chat column's content width: what row-level blocks (attachments,
    // embed cards) fill so they end on the same right edge as the message
    // rows, rather than hugging fixed caps and leaving a dead strip. Keyed on
    // the same inputs the layout's own reactive widths read (manual panel
    // widths + viewport + the member-list toggle), so it re-resolves on a
    // resize or drag; the member panel deducts 0 while hidden, exactly like
    // the layout collapses it.
    let col_w = memo(move || {
        super::layout::chat_content_width(
            sidebar_width.clone(),
            member_panel_width.clone(),
            super::members_visible(members_pref.clone()),
        )
    });
    let rows = memo(move || -> Vec<ListRow> {
        let names_rev = crate::mentions::names_version();
        let _ = (live_revision.get(), reaction_rev.get());
        let Some(live_id) = active_live_channel.get() else { return Vec::new() };
        let page = pages::of(live_id);
        let self_id = crate::auth::CURRENT_USER_ID.load(std::sync::atomic::Ordering::SeqCst);
        let mut mine: Vec<LiveMsg> = live_read.borrow().get(&live_id).cloned().unwrap_or_default();
        // What came in live waits for the channel's newest page, unless it is
        // your own.
        if !page.here {
            mine.retain(|m| m.1 == self_id && pages::is_fresh(m.0));
        }
        let unsent = outbox::waiting_in(live_id);
        let lost = page.lost && !page.here;
        if !page.here && mine.is_empty() && unsent.is_empty() && !lost {
            return Vec::new();
        }
        let now = crate::data::now_secs();
        let rights = crate::backend::message_rights(live_id);
        let editing = live_editing.get();
        let jumped = super::jump::target();
        let blocked_now = blocked_users.get();
        let revealed_now = revealed_blocked.get();
        let channel = live_channels
            .get()
            .iter()
            .find(|c| c.id == live_id)
            .map(|c| c.name.clone())
            .unwrap_or_default();
        let mut out = Vec::with_capacity(mine.len() + 1);
        if lost || page.more {
            let oldest = mine.first().filter(|_| page.here).map(|m| m.0);
            out.push(ListRow::Missing { channel_id: live_id, oldest });
        } else if page.here {
            out.push(ListRow::Start { channel });
        }
        // The previous row's author and time (for grouping) and local day
        // (a new day gets a divider and breaks the group).
        let mut prev: Option<(String, i64)> = None;
        let mut prev_day: Option<i64> = None;
        // Messages from blocked users collapse into one row per run.
        let mut hidden_run: Vec<i64> = Vec::new();
        for (mid, aid, author, body, sent_ms, edited_at, reply_to) in mine.iter() {
            let ts = sent_ms / 1000;
            if crate::blocks::is_blocked(&blocked_now, *aid) && !revealed_now.contains(mid) {
                hidden_run.push(*mid);
                continue;
            }
            if !hidden_run.is_empty() {
                out.push(ListRow::Hidden(std::mem::take(&mut hidden_run)));
                prev = None;
            }
            let day = local_day_clock(ts).0;
            let new_day = prev_day != Some(day);
            if new_day {
                out.push(ListRow::Day(format_day_label(ts)));
            }
            if body == crate::backend::JOINED_MARKER {
                out.push(ListRow::Joined { id: *mid, author: author.clone(), when: format_when(ts, now) });
                // A system line breaks the group: the next message shows its header again.
                prev = None;
                prev_day = Some(day);
                continue;
            }
            // An edited message or a reply keeps its own header, so neither
            // joins the group above.
            let grouped = prev.as_ref().is_some_and(|(pa, pts)| same_group(pa, *pts, author.as_str(), ts))
                && edited_at.is_none()
                && !new_day
                && reply_to.is_none();
            let reply = reply_to.and_then(|orig_id| {
                mine.iter()
                    .find(|o| o.0 == orig_id)
                    .map(|o| (o.2.clone(), crate::reply_reference_strip::reply_snippet(&o.3)))
            });
            let own = self_id != 0 && *aid == self_id;
            out.push(ListRow::Message(Box::new(MsgRow {
                id: *mid,
                author_id: *aid,
                author: author.clone(),
                body: body.clone(),
                when: format_when(ts, now),
                full: format_full_when(ts),
                edited: edited_at.is_some(),
                can_edit: own && rights.edit_own,
                can_delete: if own { rights.delete_own } else { rights.delete_others },
                grouped,
                reply,
                editing: editing == Some(*mid),
                mentions_me: crate::mentions::mentions_me(*mid),
                jumped: jumped == Some(*mid),
                attachments: attach_render.borrow().get(mid).cloned().unwrap_or_default(),
                embeds: crate::embeds::get(*mid),
                reactions: reactions_read.borrow().get(&MessageKey::Live { id: *mid }).cloned().unwrap_or_default(),
                names_rev,
            })));
            prev = Some((author.clone(), ts));
            prev_day = Some(day);
        }
        if !hidden_run.is_empty() {
            out.push(ListRow::Hidden(hidden_run));
            prev = None;
        }
        // Your messages that the server does not have yet, after all it has.
        let me = crate::auth::current_username();
        for message in &unsent {
            let day = local_day_clock(message.sent()).0;
            if prev_day.is_none_or(|last| day > last) {
                out.push(ListRow::Day(format_day_label(message.sent())));
                prev = None;
                prev_day = Some(day);
            }
            let above = prev.as_ref().map(|(author, at)| (author.as_str(), *at));
            out.push(ListRow::Unsent(message.row(&me, above, now, names_rev)));
            prev = Some((me.clone(), message.sent()));
        }
        out
    });
    let ctx = RowCtx {
        gateway,
        changing: Changing::of(s),
        picker,
        reply_ctx: reply_ctx_k,
        reply_target: reply_target_k,
        pin_counts,
        reactions: reactions.clone(),
        revealed_blocked,
        popup_ctx,
        col_w,
    };
    let feed = memo(move || match active_live_channel.get() {
        None if !arrived.get() => Feed::Coming,
        None => Feed::NoChannel,
        Some(_) if !rows.get().is_empty() => Feed::Rows,
        Some(_) => Feed::Coming,
    });
    // Another channel only changes the rows: the list and its place stay.
    let sent_messages = ui! {
        if feed.get() == Feed::Rows {{
            let ctx = ctx.clone();
            ui! {
                view(style = StyleRules {
                    flex_direction: Some(FlexDirection::Column),
                    ..Default::default()
                }) {
                    for row in rows, key = row.key() {
                        { ctx.render(&row) }
                    }
                }
            }
        }}
    };

    let shell = s.clone();
    let instead = ui! {
        match feed.get() {
            Feed::Coming => { Skeleton(kind = SkeletonKind::Messages) },
            Feed::NoChannel => { NoChannel(shell = shell.clone()) },
            Feed::Rows => {}
        }
    };

    let typing_row = ui! { TypingIndicator(conversation = active_live_channel) };

    // "N new messages since …": a tap jumps to the first unread message
    // (paging older history in if needed); Mark As Read dismisses it.
    let unread_bar_sig: Signal<Option<Unread>> = signal(None);
    UNREAD_BAR.with(|b| b.set(Some(unread_bar_sig)));
    let unread_bar = {
        let live_messages = live_messages.clone();
        switch(
            move || (unread_bar_sig.get(), active_live_channel.get(), live_revision.get()),
            move |(bar, open, _rev): &(Option<Unread>, Option<i64>, u32)| {
                let none = || ui! { view(style = StyleRules { height: Some(px(0.0)), ..Default::default() }) {} };
                let Some(Unread { channel: cid, span }) = *bar else { return none() };
                let pages = pages::of(cid);
                if *open != Some(cid) || !pages.here {
                    return none();
                }
                let (count, since, last_id, earlier) = {
                    let msgs = live_messages.borrow();
                    let Some(list) = msgs.get(&cid) else { return none() };
                    let unread: Vec<&LiveMsg> = list.iter().filter(|m| span.has(m.0)).collect();
                    if unread.len() < UNREAD_BAR_MIN {
                        return none();
                    }
                    // Unread ones may be on the pages before, too.
                    let earlier = pages.more && unread[0].0 == list[0].0;
                    (unread.len(), unread[0].4 / 1000, list[list.len() - 1].0, earlier)
                };
                let label = if earlier {
                    format!("{count}+ new messages")
                } else {
                    format!("{count} new messages since {}", super::time_fmt::format_when(since, crate::data::now_secs()))
                };
                // The bar goes when the jump is there. Until then it counts on.
                let jump = on_goal.clone();
                ui! {
                    view(style = UnreadBar()) {
                        pressable(
                            on_click = move || jump(cid, super::jump::Goal::FirstUnread(span)),
                            style = UnreadBarAction().reach(UnreadBarActionReach::Rest),
                            test_id = "unread-bar-jump",
                        ) {
                            text(style = UnreadBarText()) { label }
                        }
                        pressable(
                            on_click = move || {
                                unread_bar_sig.set(None);
                                // Detached: the mark-read's result isn't read by the
                                // screen (the badge above already cleared), so the RPC
                                // must outlive this row's handler.
                                runtime_core::driver::spawn_detached(async move {
                                    let _ = crate::backend::mark_read(cid, last_id).await;
                                });
                            },
                            style = UnreadBarAction(),
                        ) {
                            text(style = UnreadBarText()) { "Mark As Read" }
                        }
                    }
                }
            },
        )
    };

    MessagesParts { header, sent_messages, instead, typing_row, unread_bar }
}

/// In place of the messages while no channel is open: why there is none, and
/// for those who may, the button that makes one.
#[component]
fn NoChannel(#[prop(required)] shell: ShellState) -> Element {
    let server = shell.active_live_server;
    ui! {
        match (server.get().is_some(), crate::mentions::can(Permissions::MANAGE_CHANNELS)) {
            (false, _) => {
                Hint(
                    text = "Create or join a server to start messaging.",
                    glyph = Some(MESSAGES_SQUARE),
                    place = HintPlace::Over,
                )
            },
            (true, true) => {{
                let shell = shell.clone();
                ui! {
                    Hint(text = "This server has no text channels yet.", glyph = Some(HASH), place = HintPlace::Over) {
                        TextButton(
                            test_id = "pane-create-channel",
                            label = "Create a Channel",
                            on_press = move || shell.ask_new_channel("text"),
                        )
                    }
                }
            }},
            (true, false) => {
                Hint(
                    text = "This server has no text channel that you can open.",
                    glyph = Some(HASH),
                    place = HintPlace::Over,
                )
            }
        }
    }
}

/// What the message pane shows.
#[derive(Clone, Copy, PartialEq)]
enum Feed {
    NoChannel,
    /// The open channel's messages are on their way, or which one is open is
    /// not known yet.
    Coming,
    Rows,
}

/// One row of the message list, as plain data (see `build`'s `rows`).
#[derive(Debug, Clone, PartialEq)]
enum ListRow {
    /// The messages before `oldest` that are not here, or the newest ones when
    /// they could not be loaded.
    Missing { channel_id: i64, oldest: Option<i64> },
    /// The start of the channel.
    Start { channel: String },
    /// The line over the first message of a day.
    Day(String),
    /// A run of messages from blocked users, collapsed.
    Hidden(Vec<i64>),
    /// "→ name joined the server." (a system line, not a message).
    Joined { id: i64, author: String, when: String },
    Message(Box<MsgRow>),
    /// A message of yours that the server does not have yet.
    Unsent(outbox::UnsentRow),
}

impl ListRow {
    /// Changes with what the row shows, which draws the row anew. A message
    /// that is being changed keeps its field, whatever happens around it.
    fn key(&self) -> u64 {
        match self {
            ListRow::Message(m) if m.editing => row_key(&("changing", m.id, m.jumped)),
            row => row_key(row),
        }
    }
}

/// Everything one message row shows.
#[derive(Debug, Clone, PartialEq)]
struct MsgRow {
    id: i64,
    author_id: i64,
    author: String,
    body: String,
    when: String,
    full: String,
    edited: bool,
    can_edit: bool,
    can_delete: bool,
    grouped: bool,
    /// The quoted original (author, snippet) when this is a reply.
    reply: Option<(String, String)>,
    editing: bool,
    mentions_me: bool,
    jumped: bool,
    attachments: Vec<discord_server::server_settings::MessageAttachment>,
    embeds: Vec<discord_server::link_previews::Embed>,
    reactions: Vec<super::reactions_ui::Reaction>,
    /// Bumped when names or roles change, so rows redraw them.
    names_rev: u64,
}

/// The handles rows need for their actions.
#[derive(Clone)]
struct RowCtx {
    gateway: crate::backend::Gateway,
    changing: Changing,
    picker: Signal<Option<MessageKey>>,
    reply_ctx: Signal<Option<(String, String)>>,
    reply_target: Signal<Option<i64>>,
    pin_counts: super::pinned::PinCounts,
    reactions: Rc<RefCell<super::reactions_ui::ReactionMap>>,
    revealed_blocked: Signal<Vec<i64>>,
    popup_ctx: user_popups::UserPopupCtx,
    /// The chat column's content width (pane less gutters): row-level blocks
    /// (attachments, embed cards) size to it so they share the text column's
    /// right edge instead of hugging fixed caps and leaving a dead strip.
    col_w: runtime_core::Memo<f32>,
}

impl RowCtx {
    fn render(&self, row: &ListRow) -> Element {
        match row {
            ListRow::Missing { channel_id, oldest } => {
                let (gateway, channel, oldest) = (self.gateway, *channel_id, *oldest);
                ui! { MissingMessages(conversation = channel, on_press = move || gateway.request_history(channel, oldest)) }
            }
            ListRow::Start { channel } => {
                let title = format!("Welcome to #{channel}!");
                let about = format!("This is the start of the #{channel} channel.");
                ui! {
                    ConversationStart(title = title, about = about) { StartGlyph(glyph = HASH) }
                }
            }
            ListRow::Day(day) => {
                let day = day.clone();
                ui! { DayLine(day = day) }
            }
            ListRow::Hidden(ids) => crate::blocks::hidden_run_row(ids.clone(), self.revealed_blocked),
            ListRow::Joined { author, when, .. } => super::message_view::joined_row(author, when),
            ListRow::Message(m) => self.message(m),
            ListRow::Unsent(row) => {
                let (row, width) = (row.clone(), self.col_w.get());
                ui! { UnsentMessage(row = row, width = width) }
            }
        }
    }

    fn message(&self, m: &MsgRow) -> Element {
        let key = MessageKey::Live { id: m.id };
        let on_author: AuthorPress = Rc::new(self.popup_ctx.on_press(m.author_id));
        let row = if m.editing {
            self.changed(m, on_author)
        } else {
            let (when, full) = (m.when.clone(), m.full.clone());
            message_row(&m.author, BUTTON, &m.body, when, full, m.edited, m.grouped, Some(on_author))
        };
        let row = if m.mentions_me { mention_highlight(row) } else { row };
        let reply = m
            .reply
            .clone()
            .map(|(author, snippet)| crate::reply_reference_strip::reply_reference_strip(author, snippet));
        let attachments = (!m.attachments.is_empty()).then(|| attachment_row(&m.attachments, self.col_w.get()));
        let cards = (!m.embeds.is_empty()).then(|| super::message_view::embed_cards(&m.embeds, self.col_w.get()));
        let reactions = reaction_area(key, self.reactions.clone(), self.picker);
        let message = ui! {
            view(style = StyleRules { flex_direction: Some(FlexDirection::Column), ..Default::default() }) {
                if let Some(el) = reply {
                    el
                }
                row
                if let Some(el) = attachments {
                    el
                }
                if let Some(el) = cards {
                    el
                }
                reactions
            }
        };
        let message = if m.editing { message } else { self.with_actions(m, message) };
        marked_if_sought(m.id, message)
    }

    /// The `message` with its bar and its menu.
    fn with_actions(&self, m: &MsgRow, message: Element) -> Element {
        let (mid, gateway, pin_counts, changing) = (m.id, self.gateway, self.pin_counts, self.changing);
        let on_pin = Rc::new(move || super::pinned::pin(mid, pin_counts));
        let on_edit = m.can_edit.then(|| -> Rc<dyn Fn()> {
            let body = m.body.clone();
            Rc::new(move || changing.begin(mid, crate::custom_emoji::plain(&body)))
        });
        let on_delete =
            m.can_delete.then(|| -> Rc<dyn Fn()> { Rc::new(move || super::message_view::ask_delete(gateway, mid)) });
        message_row_with_actions(
            message,
            &m.author,
            &m.body,
            MessageKey::Live { id: mid },
            self.picker,
            self.reply_ctx,
            self.reply_target,
            on_pin,
            on_edit,
            on_delete,
        )
    }

    /// The message with a field in the place of its text.
    fn changed(&self, m: &MsgRow, on_author: AuthorPress) -> Element {
        let editor = ui! {
            MessageEditor(
                message = m.id,
                before = crate::custom_emoji::plain(&m.body),
                has_files = !m.attachments.is_empty(),
                changing = self.changing,
                gateway = self.gateway,
            )
        };
        message_frame(&m.author, BUTTON, m.when.clone(), m.full.clone(), m.grouped, Some(on_author), vec![editor])
    }
}
