//! `app_shell` section, split out of `app.rs`. Reads the shared state
//! through `ShellState`; returns the elements the final layout places.

use crate::theme;
use super::*;

pub(super) struct MessagesParts {
    pub(super) header: Element,
    pub(super) sent_messages: Element,
    pub(super) typing_row: Element,
    pub(super) unread_bar: Element,
}

thread_local! {
    /// The jump-to-first-unread bar: `(channel, unread count)` while shown.
    static UNREAD_BAR: Cell<Option<Signal<Option<(i64, i64)>>>> = const { Cell::new(None) };
}

/// The bar shows when a channel opens with more unread messages than fit
/// on a screen.
const UNREAD_BAR_MIN: i64 = 10;

/// A channel was opened with `count` unread messages.
pub(super) fn note_unread_on_open(channel_id: i64, count: i64) {
    if let Some(bar) = UNREAD_BAR.with(|b| b.get()) {
        bar.set((count >= UNREAD_BAR_MIN).then_some((channel_id, count)));
    }
}

pub(super) fn build(s: &ShellState) -> MessagesParts {
    let ShellState { active_live_channel, active_live_server, blocked_users, gateway, has_more_earlier, live_at_bottom, live_attachments, live_channels, live_delete_confirm, live_edit_text, live_editing, live_invite_mode, live_messages, live_servers, live_presence, live_presence_rev, live_revision, live_scroll_handle, live_typing, live_typing_rev, load_busy, member_panel_width, members_pref, picker, pin_visible, pinned_count, pinned_error, pinned_messages, pinned_panel_open, pinned_revision, reaction_rev, reactions, reply_ctx, reply_target, revealed_blocked, sidebar_width, user_popup, user_profile, .. } = s.clone();
    // --- main view -------------------------------------------------------
    let header_style = StyleRules {
        padding_top: Some(px(10.0)),
        padding_bottom: Some(px(10.0)),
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
    // Small muted-grey icon button (the gavel) that opens the Server
    // Moderation panel. A `Copy` handle on `moderation_open` is captured by
    // its `.on_touch` closure below.
    let moderation_style = StyleRules {
        width: Some(px(28.0)),
        height: Some(px(28.0)),
        align_items: Some(AlignItems::Center),
        justify_content: Some(JustifyContent::Center),
        background: Some(col(COMPOSER)),
        ..rounded(14.0)
    };

    // Live-mode header: a live channel's name has no mock counterpart, so it's
    // looked up from `live_channels` (fetched when the live server was
    // selected). Backend channels have no topic, so the header shows just the
    // channel name. `live_channels` is a `Copy` `Signal`, so
    // capturing it here is cheap; the arm re-runs whenever
    // `active_live_channel` (in the key) changes. `None` falls through to the
    // mock header below, byte-for-byte unchanged.
    // Live-mode invite entry: the `USER_PLUS` action in the live header flips
    // this (a clone of `live_invite_mode`, declared above). The live header arm
    // is the only place a real backend `server_id` (`active_live_server`) is
    // in scope, so the invite flow lives here.
    let live_invite_open = live_invite_mode.clone();
    // Opening a search result: switch to its channel the way the sidebar
    // does, then let `jump` page back until the message is loaded.
    let on_jump: Rc<dyn Fn(i64, i64)> = Rc::new({
        let live_messages = live_messages.clone();
        let live_scroll_handle = live_scroll_handle.clone();
        let gw = gateway;
        move |channel_id: i64, message_id: i64| {
            if active_live_channel.get() != Some(channel_id) {
                active_live_channel.set(Some(channel_id));
                if let Some(sid) = active_live_server.get() {
                    crate::auth::save_last_view_channel(sid, channel_id);
                }
                *live_scroll_handle.borrow_mut() = None;
                gw.request_history(channel_id, None);
            }
            live_at_bottom.set(false);
            super::jump::start(super::jump::Jump {
                channel_id,
                message_id,
                live_messages: live_messages.clone(),
                has_more_earlier,
                load_busy,
                live_revision,
                load_older: Rc::new(move |before: i64| {
                    gw.request_history(channel_id, Some(before));
                }),
            });
        }
    });
    let on_jump_bar = on_jump.clone();
    let header = switch(
        move || {
            // The active live server's name rides in the key so a rename (the
            // `ServerSettingsChanged` frame's refetch of `live_servers`) re-renders
            // this header: the search box bakes its placeholder from the name.
            let server_name =
                live_servers.get().into_iter().find(|x| Some(x.id) == active_live_server.get()).map(|x| x.name).unwrap_or_default();
            (
                active_live_channel.get(),
                pinned_count.get(),
                server_name,
                mobile::is_phone(),
                mobile::search_open(),
            )
        },
        move |(live_cid, pinned_cnt, search_server_name, phone, searching): &(Option<i64>, i64, String, bool, bool)| {
            let header_style = header_style.clone();
            let hash_style = hash_style.clone();
            let title_style = title_style.clone();
            let moderation_style = moderation_style.clone();
            // [Feature 16] Real account with no live channel: don't fall
            // through to a mock header (it would show the demo `SERVERS[0]`
            // channel). Show a neutral onboarding title during the login ->
            // server-fetch race / for a zero-server account.
            match *live_cid {
            None => ui! {
                    view(style = header_style) {
                        { mobile::back_button("mobile-back", || mobile::show(mobile::Pane::List)) }
                        text(style = StyleRules {
                            color: Some(col(TEXT_MUTED)),
                            ..hash_style
                        }) { "#".to_string() }
                        text(style = title_style) { "No channel selected".to_string() }
                    }
                },
            Some(live_id) => {
                let title = live_channels
                    .get()
                    .iter()
                    .find(|c| c.id == live_id)
                    .map(|c| c.name.clone())
                    .unwrap_or_default();
                // Hoisted before `ui!` (the macro has no `let`-child form):
                // `pin_live` feeds the pin icon's open handler; `pin_count_label`
                // is the badge's count text (read from the `switch` key's tuple).
                let pin_live = live_id;
                let pin_count_label = pinned_cnt.to_string();
                // The live header early-returns here (before the mock server
                // lookup at the bottom of this `switch` render, which would
                // `unwrap()` a non-mock id and panic in live mode).
                // Phones: Discord's mobile header. Back, the channel name over "N Online", and a search icon that swaps the
                // title for the search box (and back).
                if *phone {
                    let presence = live_presence.clone();
                    let online = move || {
                        // From the presence the server streams, not the member list (which a phone loads only with the member
                        // panel): every status but "offline" counts as online, as the member list groups them.
                        live_presence_rev.get();
                        presence.borrow().values().filter(|s| s.as_str() != "offline").count()
                    };
                    let searching = *searching;
                    let middle: Element = if searching {
                        ui! {
                            view(style = StyleRules { flex_grow: Some(grow(1.0)), min_width: Some(px(0.0)), ..Default::default() }) {
                                { super::search::search_box(active_live_server, search_server_name.clone(), on_jump.clone()) }
                            }
                        }
                    } else {
                        ui! {
                            view(style = StyleRules { flex_direction: Some(FlexDirection::Column), flex_grow: Some(grow(1.0)), min_width: Some(px(0.0)), ..Default::default() }, test_id = "phone-channel-title") {
                                view(style = StyleRules { flex_direction: Some(FlexDirection::Row), align_items: Some(AlignItems::Center), gap: Some(px(4.0)), ..Default::default() }) {
                                    text(style = hash_style.clone()) { "#".to_string() }
                                    text(style = StyleRules { max_lines: Some(1u32), ..title_style.clone() }) { title.clone() }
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
                            view(style = moderation_style.clone(), test_id = "phone-search") {
                                icon(if searching { icons_lucide::X } else { icons_lucide::SEARCH }).color(|| theme::live(TEXT_MUTED)).size(20.0)
                            }
                            .on_touch(move |ev| {
                                if ev.phase == TouchPhase::Ended {
                                    mobile::set_search(!searching);
                                }
                                TouchResponse::CONSUMED
                            })
                            view(style = moderation_style.clone(), test_id = "toggle-members") {
                                icon(USERS).color(|| theme::live(TEXT_MUTED)).size(20.0)
                            }
                            .on_touch(move |ev| {
                                if ev.phase == TouchPhase::Ended {
                                    members_pref.set(Some(!super::members_visible(members_pref)));
                                }
                                TouchResponse::CONSUMED
                            })
                        }
                    };
                }
                return ui! {
                    view(style = header_style) {
                        { mobile::back_button("mobile-back", || mobile::show(mobile::Pane::List)) }
                        text(style = hash_style) { "#".to_string() }
                        text(style = title_style) { title }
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
                        // Pin: opens the "Pinned messages" panel and fetches this
                        // channel's REAL pinned list (the panel's Unpin buttons
                        // and the badge below both read the same signals the
                        // backend round trips update). `pinned_count > 0` is
                        // folded into the `switch` key so the badge count
                        // re-renders when an Unpin lands.
                        view(style = moderation_style.clone(), test_id = "pin-live") {
                            icon(PIN).color(|| theme::live(TEXT_MUTED)).size(20.0)
                        }
                        .on_touch(move |ev| {
                            // Mouse hover arrives as `Hovered`; only a finished press opens.
                            if ev.phase != TouchPhase::Ended {
                                return TouchResponse::CONSUMED;
                            }
                            let open_p = pinned_panel_open;
                            let msgs_p = pinned_messages;
                            let err_p = pinned_error;
                            let rev_p = pinned_revision;
                            let cnt_p = pinned_count;
                            open_p.set(true);
                            err_p.set(String::new());
                            runtime_core::spawn_then_in(
                                // Anchored on the app shell: the pin panel's
                                // list, badge and error live there, and opening
                                // the panel rebuilds the header node.
                                &crate::app::shell_alive(),
                                async move {
                                    (crate::backend::list_pinned(pin_live).await,
                                     crate::backend::pinned_count(pin_live).await)
                                },
                                move |pinned| {
                                    let (list, count) = pinned;
                                    match list {
                                        Ok(list) => {
                                            msgs_p.set(list);
                                            rev_p.set(rev_p.get() + 1);
                                        }
                                        Err(e) => {
                                            err_p.set(e);
                                            rev_p.set(rev_p.get() + 1);
                                        }
                                    }
                                    // Refresh the badge count in the same round
                                    // trip (the backend also returns it on Unpin,
                                    // but on open we pull it once so the badge is
                                    // fresh).
                                    if let Ok(c) = count {
                                        cnt_p.set(c);
                                    }
                                },
                            );
                            TouchResponse::CONSUMED
                        })
                        // Real pin count badge (replaces the static mock `3`).
                        // `pinned_cnt` comes from the `switch` key above; a
                        // zero count mounts no node (the runtime `if` lowers to
                        // the `when` primitive). Same pill style as the mock
                        // `PinCountBadge`.
                        if *pinned_cnt > 0 {
                            view(style = StyleRules {
                                flex_direction: Some(FlexDirection::Row),
                                align_items: Some(AlignItems::Center),
                                gap: Some(px(4.0)),
                                padding_left: Some(px(7.0)),
                                padding_right: Some(px(7.0)),
                                padding_top: Some(px(3.0)),
                                padding_bottom: Some(px(3.0)),
                                background: Some(col(theme::BG_HOVER)),
                                ..rounded(8.0)
                            }, test_id = "pin-count-badge") {
                                text(style = StyleRules {
                                    font_size: Some(px(13.0)),
                                    color: Some(col(theme::TEXT_STRONG)),
                                    ..Default::default()
                                }) { "📌".to_string() }
                                text(style = StyleRules {
                                    font_size: Some(px(12.0)),
                                    font_weight: Some(FontWeight::SemiBold),
                                    color: Some(col(theme::TEXT_STRONG)),
                                    ..Default::default()
                                }) { pin_count_label }
                            }
                        }
                        // Invite: opens the live "Invite People" overlay, which
                        // mints a real invite for this live server.
                        // Hidden without Create Invite.
                        view(style = {
                            let s = moderation_style.clone();
                            move || if crate::mentions::can(discord_server::permissions::Permissions::CREATE_INVITE) {
                                s.clone()
                            } else {
                                StyleRules {
                                    width: Some(px(0.0)),
                                    padding_left: Some(px(0.0)),
                                    padding_right: Some(px(0.0)),
                                    overflow: Some(Overflow::Hidden),
                                    ..s.clone()
                                }
                            }
                        }, test_id = "invite-live") {
                            icon(USER_PLUS).color(|| theme::live(TEXT_MUTED)).size(20.0)
                        }
                        .on_touch(move |ev| {
                            if ev.phase == TouchPhase::Ended {
                                live_invite_open.set(true);
                            }
                            TouchResponse::CONSUMED
                        })
                        // Show / hide the member list.
                        view(style = moderation_style.clone(), test_id = "toggle-members") {
                            icon(USERS).color(move || theme::live(if super::members_visible(members_pref) { theme::TEXT_STRONG } else { TEXT_MUTED })).size(20.0)
                        }
                        .on_touch(move |ev| {
                            if ev.phase == TouchPhase::Ended {
                                members_pref.set(Some(!super::members_visible(members_pref)));
                            }
                            TouchResponse::CONSUMED
                        })
                        { super::search::search_box(active_live_server, search_server_name.clone(), on_jump.clone()) }
                    }
                };
            }
            }
        },
    );

    // Slowmode indicator for the active channel: a channel-keyed `switch` that
    // resolves the current channel's `slowmode_secs` (`Option<u32>`) and feeds
    // it to `SlowmodeIndicator(secs)`. When the active channel has no slowmode
    // (`None`) — or when on a live channel (backend channels have no slowmode
    // column yet) — it passes `0`, and the component renders *nothing* (no
    // pill, no empty node). Only the couple of mock channels with
    // `slowmode_secs: Some(_)` show the pill. Gated per-channel rather than
    // unconditional, so the "every channel shows a timer" anti-pattern (the one
    // that spliced a bare `SlowmodeIndicator()` into the composer column) is
    // gone. `active_server`/`active_channel` are `Copy` signals, so capturing
    // them is cheap; the arm re-runs only on a real channel/server change.
    // Slowmode was a mock-channel-only feature (live backend channels have no
    // slowmode column); deleted with the mock data.

    // Message list — the gateway-fed buffer for the live channel (the mock
    // seed-message render is gone). `sent_read` handled the mock send log
    // below; it's now unused there but kept for the live on_send path.
    let live_read = live_messages.clone();
    // Attachments per wire `message_id` cloned for the row renderer below —
    // the gateway effect stored each frame's list; a row looks its id up.
    let attach_render = live_attachments.clone();
    // Handles for the per-row edit/delete mode (see `live_edit_row`). Cloned so
    // the `sent_messages` closure moves its own copies (the closures below all
    // `move`-capture their handles rather than sharing one non-`Copy` value).
    let live_editing_k = live_editing.clone();
    let live_delete_k = live_delete_confirm.clone();
    // Shared reply/pin handles cloned so the `sent_messages` closure can move
    // its own copies (the action-bar wiring in `message_row_with_actions`).
    let reply_ctx_k = reply_ctx.clone();
    let reply_target_k = reply_target.clone();
    let pin_visible_k = pin_visible.clone();
    // LIVE pin state cloned so the `sent_messages` closure can move its own
    // copies into each live row's real "Pin message" handler (the mock rows
    // instead flash the `pin_visible_k` toast).
    let pinned_msgs_k = pinned_messages.clone();
    let pinned_count_k = pinned_count.clone();
    let pinned_rev_k = pinned_revision.clone();
    let pinned_err_k = pinned_error.clone();
    // The message list. `rows` turns the channel's buffer into plain row
    // data; the keyed `for` renders it. A row's key hashes everything it
    // shows, so a new message, an edit or a reaction rebuilds only the rows
    // it touches and every other row keeps its nodes.
    let popup_ctx = user_popups::UserPopupCtx {
        popup: user_popup,
        profile: user_profile,
        server: active_live_server,
        blocked: blocked_users,
        live_rev: live_revision,
    };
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
        let mine: Vec<LiveMsg> = live_read.borrow().get(&live_id).cloned().unwrap_or_default();
        if mine.is_empty() {
            return Vec::new();
        }
        let now = crate::data::now_secs();
        let self_id = crate::auth::CURRENT_USER_ID.load(std::sync::atomic::Ordering::SeqCst);
        let editing = live_editing_k.get();
        let confirming = live_delete_k.get();
        let jumped = super::jump::target();
        let blocked_now = blocked_users.get();
        let revealed_now = revealed_blocked.get();
        let channel = live_channels
            .get()
            .iter()
            .find(|c| c.id == live_id)
            .map(|c| c.name.clone())
            .unwrap_or_default();
        let mut out = vec![ListRow::Top {
            more: has_more_earlier.get(),
            busy: load_busy.get(),
            channel,
            channel_id: live_id,
            oldest: mine.first().map(|m| m.0),
        }];
        // The previous row's author and time (for grouping) and local day
        // (a new day gets a divider and breaks the group).
        let mut prev: Option<(String, i64)> = None;
        let mut prev_day: Option<i64> = None;
        // Messages from blocked users collapse into one row per run.
        let mut hidden_run: Vec<i64> = Vec::new();
        for (mid, aid, author, body, ts, edited_at, reply_to) in mine.iter() {
            if crate::blocks::is_blocked(&blocked_now, *aid) && !revealed_now.contains(mid) {
                hidden_run.push(*mid);
                continue;
            }
            if !hidden_run.is_empty() {
                out.push(ListRow::Hidden(std::mem::take(&mut hidden_run)));
                prev = None;
            }
            let day = local_day_clock(*ts).0;
            let new_day = prev_day != Some(day);
            if new_day {
                out.push(ListRow::Day(format_day_label(*ts)));
            }
            if body == crate::backend::JOINED_MARKER {
                out.push(ListRow::Joined { id: *mid, author: author.clone(), when: format_when(*ts, now) });
                // A system line breaks the group: the next message shows its header again.
                prev = None;
                prev_day = Some(day);
                continue;
            }
            // An edited message or a reply keeps its own header, so neither
            // joins the group above.
            let grouped = prev.as_ref().is_some_and(|(pa, pts)| same_group(pa, *pts, author.as_str(), *ts))
                && edited_at.is_none()
                && !new_day
                && reply_to.is_none();
            let reply = reply_to.and_then(|orig_id| {
                mine.iter()
                    .find(|o| o.0 == orig_id)
                    .map(|o| (o.2.clone(), crate::reply_reference_strip::reply_snippet(&o.3)))
            });
            out.push(ListRow::Message(Box::new(MsgRow {
                id: *mid,
                author_id: *aid,
                author: author.clone(),
                body: body.clone(),
                when: format_when(*ts, now),
                full: format_full_when(*ts),
                edited: edited_at.is_some(),
                mine: self_id != 0 && *aid == self_id,
                grouped,
                reply,
                editing: editing == Some(*mid),
                confirming: confirming == Some(*mid),
                mentions_me: crate::mentions::mentions_me(*mid),
                jumped: jumped == Some(*mid),
                attachments: attach_render.borrow().get(mid).cloned().unwrap_or_default(),
                embeds: crate::embeds::get(*mid),
                reactions: reactions_read.borrow().get(&MessageKey::Live { id: *mid }).cloned().unwrap_or_default(),
                names_rev,
            })));
            prev = Some((author.clone(), *ts));
            prev_day = Some(day);
        }
        if !hidden_run.is_empty() {
            out.push(ListRow::Hidden(hidden_run));
        }
        out
    });
    let ctx = RowCtx {
        gateway,
        editing: live_editing,
        edit_text: live_edit_text,
        delete_confirm: live_delete_confirm,
        picker,
        reply_ctx: reply_ctx_k,
        reply_target: reply_target_k,
        pin_visible: pin_visible_k,
        pinned_messages: pinned_msgs_k,
        pinned_count: pinned_count_k,
        pinned_revision: pinned_rev_k,
        pinned_error: pinned_err_k,
        reactions: reactions.clone(),
        revealed_blocked,
        live_revision,
        load_busy,
        popup_ctx,
        col_w,
    };
    // Which of the list's three states shows: no channel, an empty channel,
    // or the messages.
    let list_state = memo(move || match active_live_channel.get() {
        None => 0u8,
        Some(_) if rows.get().is_empty() => 1,
        Some(_) => 2,
    });
    let sent_messages = switch(
        move || list_state.get(),
        move |state: &u8| {
            if *state == 2u8 {
                let ctx = ctx.clone();
                return ui! {
                    view(style = StyleRules {
                        flex_direction: Some(FlexDirection::Column),
                        ..Default::default()
                    }) {
                        for row in rows, key = row.key() {
                            { ctx.render(&row) }
                        }
                    }
                };
            }
            // An empty channel opens with Discord's "Welcome to #name!" block
            // pinned to the top of the feed: a big # in a circle, the heading
            // and a muted line, with the composer left bottom-pinned below.
            if *state == 1u8 {
                let channel = active_live_channel
                    .get()
                    .and_then(|cid|
                        live_channels
                            .get()
                            .iter()
                            .find(|c| c.id == cid)
                            .map(|c| c.name.clone())
                    )
                    .unwrap_or_default();
                return welcome_block(&channel);
            }
            ui! {
                view(style = StyleRules {
                    flex_grow: Some(grow(1.0)),
                    align_items: Some(AlignItems::Center),
                    justify_content: Some(JustifyContent::Center),
                    padding_top: Some(px(24.0)),
                    ..Default::default()
                }) {
                    // "no servers yet" gets a call to action, not just a
                    // muted sentence: a plus-disc icon matching the rail's
                    // green add-server button.
                    view(style = StyleRules {
                        width: Some(px(48.0)),
                        height: Some(px(48.0)),
                        align_items: Some(AlignItems::Center),
                        justify_content: Some(JustifyContent::Center),
                        background: Some(col(theme::BG_INPUT)),
                        ..rounded(24.0)
                    }) {
                        icon(PLUS).color(|| theme::live(theme::SUCCESS)).size(22.0)
                    }
                    view(style = StyleRules {
                        margin_top: Some(px(12.0)),
                        align_items: Some(AlignItems::Center),
                        justify_content: Some(JustifyContent::Center),
                        ..Default::default()
                    }) {
                        text(style = StyleRules {
                            font_size: Some(px(14.0)),
                            color: Some(col(TEXT_MUTED)),
                            ..Default::default()
                        }) { "Create or join a server to start messaging.".to_string() }
                    }
                }
            }
        },
    );

    // Typing indicator row — sits directly above the composer. In live mode
    // (a real backend channel is open) it renders the latest typer in
    // `live_typing`, keyed on `(active_live_channel, live_typing_rev)`. The
    // mock fallback (server 1, channel 101 = #general, reads "dyno is
    // typing...") is kept for the mock path. Both branches render a row with
    // the same line-box height (4/4/16/16 paddings + 12px font) so the
    // composer's y-offset never jumps on channel switch.
    let typing_live_chan = active_live_channel.clone();
    let typing_rev_for_key = live_typing_rev.clone();
    let typing_map_for_key = live_typing.clone();
    // Typing indicator row: the live gateway typer (the mock "dyno is
    // typing..." fallback was deleted with the mock channel data). Same line
    // box height (4/4/16/16 paddings + 12px font) as before so the composer's
    // y-offset never jumps.
    let typing_row = switch(
        move || (typing_live_chan.get(), typing_rev_for_key.get()),
        move |(live_chan, _rev): &(Option<i64>, u32)| {
            match *live_chan {
            None => ui! {
                    view(style = StyleRules { height: Some(px(0.0)), ..Default::default() }) {}
                },
            Some(live_id) => {
                let label = {
                    let map = typing_map_for_key.borrow();
                    map.get(&live_id).map(|e| e.1.clone())
                };
                if let Some(label) = label {
                    ui! { TypingIndicator(name = label.clone()) }
                } else {
                    ui! {
                        view(style = StyleRules {
                            flex_direction: Some(FlexDirection::Row),
                            align_items: Some(AlignItems::Center),
                            padding_top: Some(px(4.0)),
                            padding_bottom: Some(px(4.0)),
                            padding_left: Some(px(16.0)),
                            padding_right: Some(px(16.0)),
                            ..Default::default()
                        }) {
                            text(style = StyleRules {
                                font_size: Some(px(12.0)),
                                ..Default::default()
                            }) { "".to_string() }
                        }
                    }
                }
            }
            }
        },
    );

    // "N new messages since …": a tap jumps to the first unread message
    // (paging older history in if needed); Mark As Read dismisses it.
    let unread_bar_sig: Signal<Option<(i64, i64)>> = signal(None);
    UNREAD_BAR.with(|b| b.set(Some(unread_bar_sig)));
    let unread_bar = {
        let live_messages = live_messages.clone();
        let on_jump = on_jump_bar;
        switch(
            move || (unread_bar_sig.get(), active_live_channel.get(), live_revision.get()),
            move |(bar, open, _rev): &(Option<(i64, i64)>, Option<i64>, u32)| {
                let none = || ui! { view(style = StyleRules { height: Some(px(0.0)), ..Default::default() }) {} };
                let Some((cid, count)) = *bar else { return none() };
                if *open != Some(cid) {
                    return none();
                }
                let (first_id, since, last_id, all_loaded) = {
                    let msgs = live_messages.borrow();
                    let Some(list) = msgs.get(&cid).filter(|l| !l.is_empty()) else { return none() };
                    let first = &list[list.len().saturating_sub(count as usize)];
                    (first.0, first.4, list[list.len() - 1].0, list.len() >= count as usize)
                };
                let label = if all_loaded {
                    format!("{count} new messages since {}", super::time_fmt::format_when(since, crate::data::now_secs()))
                } else {
                    format!("{count} new messages")
                };
                let jump = on_jump.clone();
                ui! {
                    view(style = StyleRules {
                        position: Some(Position::Absolute),
                        top: Some(px(0.0)),
                        left: Some(px(0.0)),
                        right: Some(px(0.0)),
                        height: Some(px(30.0)),
                        padding_left: Some(px(16.0)),
                        padding_right: Some(px(12.0)),
                        flex_direction: Some(FlexDirection::Row),
                        align_items: Some(AlignItems::Center),
                        background: Some(col(theme::ACCENT)),
                        z_index: Some(5),
                        ..Default::default()
                    }) {
                        view(style = StyleRules { flex_grow: Some(grow(1.0)), ..Default::default() }, test_id = "unread-bar-jump") {
                            text(style = StyleRules {
                                font_size: Some(px(13.0)),
                                font_weight: Some(FontWeight::SemiBold),
                                color: Some(col(theme::TEXT_ON_ACCENT)),
                                ..Default::default()
                            }) { label }
                        }
                        .on_touch(move |ev| {
                            if ev.phase == TouchPhase::Ended {
                                unread_bar_sig.set(None);
                                jump(cid, first_id);
                            }
                            TouchResponse::CONSUMED
                        })
                        view {
                            text(style = StyleRules {
                                font_size: Some(px(13.0)),
                                font_weight: Some(FontWeight::SemiBold),
                                color: Some(col(theme::TEXT_ON_ACCENT)),
                                ..Default::default()
                            }) { "Mark As Read".to_string() }
                        }
                        .on_touch(move |ev| {
                            if ev.phase == TouchPhase::Ended {
                                unread_bar_sig.set(None);
                                // Detached: the mark-read's result isn't read by the
                                // screen (the badge above already cleared), so the RPC
                                // must outlive this row's handler.
                                runtime_core::driver::spawn_detached(async move {
                                    let _ = crate::backend::mark_read(cid, last_id).await;
                                });
                            }
                            TouchResponse::CONSUMED
                        })
                    }
                }
            },
        )
    };

    MessagesParts { header, sent_messages, typing_row, unread_bar }
}

/// One row of the message list, as plain data (see `build`'s `rows`).
#[derive(Debug, Clone, PartialEq)]
enum ListRow {
    /// "Load earlier messages", or the start-of-channel anchor.
    Top { more: bool, busy: bool, channel: String, channel_id: i64, oldest: Option<i64> },
    /// A date divider.
    Day(String),
    /// A run of messages from blocked users, collapsed.
    Hidden(Vec<i64>),
    /// "→ name joined the server." (a system line, not a message).
    Joined { id: i64, author: String, when: String },
    Message(Box<MsgRow>),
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
    mine: bool,
    grouped: bool,
    /// The quoted original (author, snippet) when this is a reply.
    reply: Option<(String, String)>,
    editing: bool,
    confirming: bool,
    mentions_me: bool,
    jumped: bool,
    attachments: Vec<discord_server::server_settings::MessageAttachment>,
    embeds: Vec<discord_server::link_previews::Embed>,
    reactions: Vec<super::reactions_ui::Reaction>,
    /// Bumped when names or roles change, so rows redraw them.
    names_rev: u64,
}

impl ListRow {
    /// The keyed list's key: a hash of the whole row, so any change to what
    /// it shows rebuilds it. Rows are unique (messages by id, days by date,
    /// hidden runs by their ids, one top row).
    fn key(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        format!("{self:?}").hash(&mut h);
        h.finish()
    }
}

/// The handles rows need for their actions.
#[derive(Clone)]
struct RowCtx {
    gateway: crate::backend::Gateway,
    editing: Signal<Option<i64>>,
    edit_text: Signal<String>,
    delete_confirm: Signal<Option<i64>>,
    picker: Signal<Option<MessageKey>>,
    reply_ctx: Signal<Option<(String, String)>>,
    reply_target: Signal<Option<i64>>,
    pin_visible: Signal<bool>,
    pinned_messages: Signal<Vec<crate::pins::PinnedMessage>>,
    pinned_count: Signal<i64>,
    pinned_revision: Signal<u32>,
    pinned_error: Signal<String>,
    reactions: Rc<RefCell<super::reactions_ui::ReactionMap>>,
    revealed_blocked: Signal<Vec<i64>>,
    live_revision: Signal<u32>,
    load_busy: Signal<bool>,
    popup_ctx: user_popups::UserPopupCtx,
    /// The chat column's content width (pane less gutters): row-level blocks
    /// (attachments, embed cards) size to it so they share the text column's
    /// right edge instead of hugging fixed caps and leaving a dead strip.
    col_w: runtime_core::Memo<f32>,
}

impl RowCtx {
    fn render(&self, row: &ListRow) -> Element {
        match row {
            ListRow::Top { more: true, channel_id, oldest, .. } => {
                let (busy, gw, cid, oldest) = (self.load_busy, self.gateway, *channel_id, *oldest);
                let on_load = Rc::new(move || {
                    busy.set(true);
                    if let Some(before) = oldest {
                        gw.request_history(cid, Some(before));
                    }
                });
                load_earlier_button(self.load_busy, on_load)
            }
            ListRow::Top { channel, .. } => channel_anchor(channel),
            ListRow::Day(label) => date_divider(label.clone()),
            ListRow::Hidden(ids) => crate::blocks::hidden_run_row(ids.clone(), self.revealed_blocked, self.live_revision),
            ListRow::Joined { author, when, .. } => super::message_view::joined_row(author, when),
            ListRow::Message(m) => self.message(m),
        }
    }

    fn message(&self, m: &MsgRow) -> Element {
        let key = MessageKey::Live { id: m.id };
        let mid = m.id;
        let (pin_msgs, pin_cnt, pin_rev, pin_err) = (self.pinned_messages, self.pinned_count, self.pinned_revision, self.pinned_error);
        let pin_vis = self.pin_visible;
        let on_pin = Rc::new(move || {
            runtime_core::spawn_then_in(
                // Anchored on the app shell: the pin toast, badge, list and
                // revision live there, and this row's handler rebuilds.
                &crate::app::shell_alive(),
                async move {
                    let res = crate::backend::pin_message(mid).await;
                    let list = match &res {
                        Ok(r) => Some(crate::backend::list_pinned(r.channel_id.clone()).await),
                        Err(_) => None,
                    };
                    (res, list)
                },
                move |pinned| {
                    let (res, list) = pinned;
                    match res {
                        Ok(res) => {
                            // Show the "Message pinned!" toast for a moment.
                            pin_vis.set(true);
                            runtime_core::after_ms_detached(4_500, move || pin_vis.set(false));
                            pin_cnt.set(res.pinned_count);
                            if let Some(Ok(rows)) = list {
                                pin_msgs.set(rows);
                            }
                        }
                        Err(e) => pin_err.set(e),
                    }
                    pin_rev.set(pin_rev.get() + 1);
                },
            );
        });
        let row = live_edit_row(
            m.id,
            m.author.as_str(),
            BUTTON,
            m.body.as_str(),
            m.when.clone(),
            m.full.clone(),
            m.edited,
            m.mine,
            m.grouped,
            self.editing,
            self.edit_text,
            self.delete_confirm,
            self.gateway,
            key,
            self.picker,
            self.reply_ctx,
            self.reply_target,
            self.pin_visible,
            on_pin,
            Some(Rc::new(self.popup_ctx.on_press(m.author_id))),
        );
        let row = if m.mentions_me { mention_highlight(row) } else { row };
        let reply = m
            .reply
            .clone()
            .map(|(author, snippet)| crate::reply_reference_strip::reply_reference_strip(author, snippet));
        let attachments = (!m.attachments.is_empty()).then(|| attachment_row(&m.attachments, self.col_w.get()));
        let cards = (!m.embeds.is_empty()).then(|| super::message_view::embed_cards(&m.embeds, self.col_w.get()));
        let reactions = reaction_area(key, self.reactions.clone(), self.picker);
        ui! {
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
        }
    }
}
