//! `app_shell` section, split out of `app.rs`. Reads the shared state
//! through `ShellState`; returns the elements the final layout places.

use std::collections::HashSet;

use super::message_view::LiveMsg;
use super::shell_state::{open_channel, open_direct};
use super::*;

/// The list's copy of a channel message, `None` for any other frame.
fn live_msg(frame: &discord_server::server_settings::WsServerMsg) -> Option<LiveMsg> {
    match frame {
        discord_server::server_settings::WsServerMsg::Message {
            message_id,
            author_id,
            author_username,
            content,
            created_at,
            edited_at,
            reply_to_message_id,
            sticker,
            ..
        } => Some((
            *message_id,
            *author_id,
            author_username.clone(),
            crate::sticker_msgs::channel_body(*message_id, sticker.as_ref(), content),
            *created_at,
            edited_at.map(|ms| ms / 1000),
            *reply_to_message_id,
        )),
        _ => None,
    }
}

pub(super) fn build(s: &ShellState) -> Element {
    let ShellState { active_live_channel, active_live_server, friends_snap, gateway, live_attachments, live_dm_active, live_dm_messages, live_editing, live_members, live_messages, live_presence, live_presence_rev, live_revision, live_unread, live_unread_rev, unread_channel_server, notif_level, on_screen, reaction_rev, reactions, user_status, authed, user_popup, blocked_users, .. } = s.clone();
    let popup_ctx = user_popups::UserPopupCtx::of(s);
    // The rail shows connection state itself (see `rail.rs`: a red/yellow dot
    // only while Closed/Error/Connecting, nothing while connected), so no
    // status element is emitted here.

    // Messages sent while the connection was down do not come by themselves. The
    // open channel and the open direct conversation ask for them when the next
    // connection has brought its state (`WhoIsOnline` below).
    let was_down = Rc::new(Cell::new(false));
    {
        let was_down = was_down.clone();
        runtime_core::effect!({
            if gateway.connection_status() != server::SocketStatus::Open {
                was_down.set(true);
            }
        });
    }

    // Reactive "watch every frame" effect: `switch` re-runs its arm with every
    // frame. This one runs a SIDE EFFECT (absorb the message into `live_messages`
    // and bump `live_revision`), not a render — so it returns an inert 0-height
    // `view` (the no-op-render idiom; the element itself is never seen, mounted
    // in the rail below). A live message is a frame of its own, a page of history
    // is one `History` frame with all of its rows.
    let live_buf = live_messages.clone();
    let live_rev = live_revision.clone();
    let unread_live = live_unread.clone();
    let unread_live_rev = live_unread_rev.clone();
    let unread_owner = unread_channel_server.clone();
    let my_id = crate::auth::CURRENT_USER_ID.load(std::sync::atomic::Ordering::SeqCst);
    let presence_buf = live_presence.clone();
    let presence_rev = live_presence_rev.clone();
    // Reaction handles cloned so the gateway effect's `move` closure owns them:
    // history `Message` frames restore persisted pills, and the `ReactionAdd`
    // / `ReactionRemove` broadcast frames update them live for every viewer.
    let reactions_map = reactions.clone();
    let reaction_rev_sig = reaction_rev.clone();
    // Persisted/live attachments cloned so the gateway effect can store each
    // message frame's `attachments` list for the row renderer below.
    let attach_buf = live_attachments.clone();
    // The members of the open server, for the member list with its count.
    // Recording the roster also names newcomers in the typing row.
    let read_members = move || {
        let Some(server) = active_live_server.get() else { return };
        runtime_core::spawn_then_in(&shell_alive(), crate::backend::list_members(server), move |members| {
            if let Ok(members) = members {
                crate::mentions::members_loaded(server, &members);
                live_members.set(members);
            }
        });
    };
    let notif_level_sig = notif_level.clone();
    let shell = s.clone();
    // Friends, requests and blocked people come with the first state of a
    // connection, so they are read when that is there.
    let read_relations = move || {
        crate::friends_view::load(friends_snap);
        crate::blocks::load(blocked_users, live_revision);
    };
    switch(
        move || gateway.incoming().get(),
        move |frame: &Option<discord_server::server_settings::WsServerMsg>| {
            // A page of history is one frame that holds its rows; a live message
            // is a frame of its own. Either way the list redraws once.
            let (mut landed, mut reacted) = (false, false);
            // The messages of a page that were not here before it.
            let mut added = HashSet::new();
            let page = match frame {
                Some(discord_server::server_settings::WsServerMsg::History { channel_id, has_more, messages, .. }) => {
                    let mut all = live_buf.borrow_mut();
                    let rows = all.entry(*channel_id).or_default();
                    let before: HashSet<i64> = rows.iter().map(|m| m.0).collect();
                    let page = messages.iter().filter_map(live_msg).collect();
                    let more = pages::put(rows, pages::of(*channel_id), page, *has_more, |m| (m.4, m.0));
                    let after: HashSet<i64> = rows.iter().map(|m| m.0).collect();
                    pages::came(*channel_id, more);
                    if live_editing.get().is_some_and(|id| before.contains(&id) && !after.contains(&id)) {
                        live_editing.set(None);
                    }
                    added = &after - &before;
                    landed = true;
                    messages.as_slice()
                }
                _ => &[],
            };
            for frame in page.iter().chain(frame) {
                let discord_server::server_settings::WsServerMsg::Message {
                    message_id,
                    channel_id,
                    server_id,
                    author_id,
                    author_username,
                    content,
                    created_at,
                    new,
                    mentioned_user_ids,
                    reactions,
                    attachments,
                    embeds,
                    sticker,
                    ..
                } = frame
                else {
                    continue;
                };
                let text = content;
                // A sticker message has no text: its row shows the sticker.
                let content = &crate::sticker_msgs::channel_body(*message_id, sticker.as_ref(), content);
                crate::embeds::set(*message_id, embeds.clone());
                let me = crate::auth::CURRENT_USER_ID.load(std::sync::atomic::Ordering::SeqCst);
                crate::mentions::mark_message(*message_id, me != 0 && mentioned_user_ids.contains(&me));
                // The messages of a page are in the list by now, a live one goes
                // in here.
                let changed = match live_msg(frame).filter(|_| *new) {
                    Some(message) => insert_live_msg(live_buf.borrow_mut().entry(*channel_id).or_default(), message),
                    None => added.contains(message_id),
                };
                // Bump the revision only when a message actually landed — a pure
                // dedup (re-delivery) is a no-op that must not force a rebuild.
                landed |= changed;
                if *new {
                    pages::heard(*message_id);
                    typing::stopped(*channel_id, *author_id);
                }
                if changed && *author_id == me {
                    outbox::came_back(outbox::Echo {
                        conversation: *channel_id,
                        id: *message_id,
                        text: text.clone(),
                        sticker: sticker.as_ref().map(|s| s.id),
                        files: attachments.len(),
                        at: if *new { crate::data::now_secs() } else { *created_at / 1000 },
                    });
                }
                // Persist the frame's attachments for the row renderer (the
                // same frames — history pages AND live fan-out — carry the
                // persisted `MessageAttachment` lists from the server).
                if !attachments.is_empty() {
                    attach_buf.borrow_mut().insert(*message_id, attachments.clone());
                }
                // News is what somebody else posts while the channel is not in
                // front of you. Your own message, sent from another device, says
                // that you have read the channel. History frames (`new: false`)
                // are never news.
                let mine = *author_id == me;
                let in_front = on_screen.get() == Some(*channel_id);
                let news = *new && !mine && !in_front;
                if *new && mine {
                    unread::clear(&unread_live, unread_live_rev, &[*channel_id]);
                } else if *new && in_front {
                    unread::seen(*channel_id, *message_id);
                }
                let is_mention = me != 0 && mentioned_user_ids.contains(&me);
                // Real unread counts: news adds one unread to its channel (and
                // one unread mention when it names the signed-in user — the
                // `unread_mentions` invariant is `0..=count`, so both counters
                // move together). History frames are the initial-load backlog,
                // already reflected by the `unread_counts` fetch — never
                // double-counted here. Showing the channel resets the entry to
                // `(0, 0)` (see `unread::follow_screen`), so a frame landing
                // after the reset just re-adds it.
                if news {
                    // The frame names the server its channel lives on, so a
                    // channel that was never in the entered server's list
                    // (another server's channel, delivering to this viewer)
                    // still records its owner for the rail's per-server sums.
                    if *server_id != 0 {
                        unread_owner.borrow_mut().insert(*channel_id, *server_id);
                    }
                    let mut map = unread_live.borrow_mut();
                    let entry = map.entry(*channel_id).or_insert((0, 0));
                    entry.0 += 1;
                    if is_mention {
                        entry.1 += 1;
                    }
                    drop(map);
                    unread_live_rev.set(unread_live_rev.get() + 1);
                }
                // [Feature 10] Notification: news that matches the notification
                // level (always for `ALL_MESSAGES`, only when it names me for
                // `MENTIONS_ONLY`, never for `NOTHING`) fires an in-app toast
                // (always, so the user sees it in the app) plus a browser
                // `Notification` when the Notification API is granted. The toast
                // names the author and the channel, shows the start of the
                // message, and opens the channel when it is pressed.
                // The User Settings default, overridden by the server's and
                // channel's own settings and mutes. Somebody joining is a line
                // in the channel and nothing to be told about.
                let level = crate::notif_prefs::mode_for(*server_id, *channel_id, notif_level_sig.get());
                let matches = match level {
                    crate::notify::NOTHING => false,
                    crate::notify::MENTIONS_ONLY => is_mention,
                    _ => true, // ALL_MESSAGES (0) or any future value
                };
                if news && matches && content != crate::backend::JOINED_MARKER {
                    let (shell, sid, cid) = (shell.clone(), *server_id, *channel_id);
                    crate::notify::notify_message(
                        author_username,
                        crate::backend::channel_name(cid),
                        content,
                        is_mention,
                        level,
                        (move || open_channel(&shell, sid, cid)).into(),
                    );
                }
                // Cold-load persistence: a history frame (`new: false`) carries
                // the message's persisted reactions, which take the place of the
                // ones in the live pill map keyed by the wire `message_id`
                // (`reacted_by_me` came relative to the socket's own user,
                // resolved server-side from the verified token). Fresh-post
                // echoes (`new: true`) are empty — their later reaction changes
                // ride the frames below.
                if !*new {
                    let key = MessageKey::Live { id: *message_id };
                    let mut pills = reactions_map.borrow_mut();
                    let before = match reactions.is_empty() {
                        true => pills.remove(&key),
                        false => pills.insert(key, reactions.clone()),
                    };
                    reacted |= before.unwrap_or_default() != *reactions;
                }
            }
            // A direct message (the DM screen draws it, see `dm_incoming_effect`)
            // notifies at every level but "Nothing", unless you wrote it or have
            // the conversation in front of you.
            if let Some(discord_server::server_settings::WsServerMsg::DmMessage {
                dm_id, author_id, author_username, content, sticker, message_id, created_at, ..
            }) = frame
            {
                // A sticker message has no text: its row shows the sticker.
                let body = crate::sticker_msgs::dm_body(*message_id, sticker.as_ref(), content);
                let message = (author_username.clone(), body.clone(), *created_at, None, *message_id);
                pages::heard(*message_id);
                directs::take_in(&shell, *dm_id, message);
                typing::stopped(*dm_id, *author_id);
                if *author_id == crate::auth::CURRENT_USER_ID.load(std::sync::atomic::Ordering::SeqCst) {
                    outbox::came_back(outbox::Echo {
                        conversation: *dm_id,
                        id: *message_id,
                        text: content.clone(),
                        sticker: sticker.as_ref().map(|s| s.id),
                        files: 0,
                        at: crate::data::now_secs(),
                    });
                }
                // Writing reads what is there, wherever you did it.
                unread::told(&unread_live, unread_live_rev, on_screen.get(), vec![crate::backend::unread_in(*dm_id)]);
                if *author_id != my_id && on_screen.get() != Some(*dm_id) {
                    let level = match crate::notif_prefs::mode_for(0, *dm_id, notif_level_sig.get()) {
                        crate::notify::NOTHING => crate::notify::NOTHING,
                        _ => crate::notify::ALL_MESSAGES,
                    };
                    let (shell, dm_id) = (shell.clone(), *dm_id);
                    crate::notify::notify_message(
                        author_username,
                        None,
                        &body,
                        false,
                        level,
                        (move || open_direct(&shell, dm_id)).into(),
                    );
                }
            }
            if landed {
                live_rev.set(live_rev.get() + 1);
            }
            if reacted {
                reaction_rev_sig.set(reaction_rev_sig.get() + 1);
            }
            // A member — including the caller via its own echo — added or
            // removed an emoji reaction. The frame carries the message's
            // post-operation total for the emoji, so apply it authoritatively
            // (SET, not increment): duplicate frames and a cold-load race
            // converge. `count == 0` drops the pill. The highlight flips only
            // on a frame naming THIS client's user; other members' frames keep
            // whatever highlight the pill already has. Bumping `reaction_rev`
            // rebuilds the live list, so every connected client sees it.
            if let Some(discord_server::server_settings::WsServerMsg::ReactionAdd {
                message_id,
                channel_id,
                user_id,
                emoji,
                count,
                seq: _,
            }) = frame
            {
                let _ = channel_id;
                let key = MessageKey::Live { id: *message_id };
                let reacted_hint = if *user_id == my_id { Some(true) } else { None };
                if apply_reaction(reactions_map.clone(), key, emoji.clone(), *count, reacted_hint) {
                    reaction_rev_sig.set(reaction_rev_sig.get() + 1);
                }
            }
            if let Some(discord_server::server_settings::WsServerMsg::ReactionRemove {
                message_id,
                channel_id,
                user_id,
                emoji,
                count,
                seq: _,
            }) = frame
            {
                let _ = channel_id;
                let key = MessageKey::Live { id: *message_id };
                let reacted_hint = if *user_id == my_id { Some(false) } else { None };
                if apply_reaction(reactions_map.clone(), key, emoji.clone(), *count, reacted_hint) {
                    reaction_rev_sig.set(reaction_rev_sig.get() + 1);
                }
            }
            // A channel message the signed-in user edited: replace the stored
            // content + `edited_at` for `message_id` so the row shows the new
            // text and its "(edited)" marker (the marker reads `edited_at` is
            // `Some`). Mutating the buffer alone would not rebuild the list, so
            // bump `live_revision` (the list `switch`'s key) to re-render.
            if let Some(discord_server::server_settings::WsServerMsg::MessageEdited {
                message_id,
                channel_id,
                content,
                edited_at,
                mentioned_user_ids,
                seq: _,
            }) = frame
            {
                let me = crate::auth::CURRENT_USER_ID.load(std::sync::atomic::Ordering::SeqCst);
                crate::mentions::mark_message(*message_id, me != 0 && mentioned_user_ids.contains(&me));
                let channel_id = *channel_id;
                let message_id = *message_id;
                pages::heard(message_id);
                live_dm_messages.edited(channel_id, message_id, content, *edited_at);
                let edited_secs = *edited_at / 1000;
                let changed = live_buf
                    .borrow_mut()
                    .get_mut(&channel_id)
                    .map(|msgs| {
                        msgs.iter_mut()
                            .find(|m| m.0 == message_id)
                            .map(|m| {
                                m.3 = content.clone();
                                m.5 = Some(edited_secs);
                            })
                            .is_some()
                    })
                    .unwrap_or(false);
                // Also clear a pending edit mode for this message so the
                // row drops back to its normal (edited) rendering rather than
                // staying in an input that no longer matches the server.
                if changed {
                    if live_editing.get() == Some(message_id) {
                        live_editing.set(None);
                    }
                    live_rev.set(live_rev.get() + 1);
                }
            }
            // A channel message was deleted: drop its stored entry so it
            // disappears from the list. The `MessageDeleted` frame is the server's
            // authoritative confirmation, so no client-side optimistic removal is
            // needed — the row vanishes once this lands.
            if let Some(discord_server::server_settings::WsServerMsg::MessageDeleted {
                message_id,
                channel_id,
                seq: _,
            }) = frame
            {
                let channel_id = *channel_id;
                let message_id = *message_id;
                live_dm_messages.deleted(channel_id, message_id);
                let changed = live_buf
                    .borrow_mut()
                    .get_mut(&channel_id)
                    .map(|msgs| {
                        let before = msgs.len();
                        msgs.retain(|m| m.0 != message_id);
                        msgs.len() != before
                    })
                    .unwrap_or(false);
                // Clear a pending edit of the now-gone message so a stale input
                // can't outlive it.
                if changed {
                    if live_editing.get() == Some(message_id) {
                        live_editing.set(None);
                    }
                    live_rev.set(live_rev.get() + 1);
                }
            }
            // A server's custom emoji changed: refetch them if it's on screen.
            if let Some(discord_server::server_settings::WsServerMsg::EmojiChanged { server_id, seq: _ }) = frame {
                if crate::mentions::server_id() == Some(*server_id) {
                    crate::custom_emoji::load(*server_id);
                }
            }
            // A message's link preview cards arrived, or an edit changed them.
            if let Some(discord_server::server_settings::WsServerMsg::MessageEmbeds { message_id, embeds, .. }) = frame {
                if crate::embeds::set(*message_id, embeds.clone()) {
                    live_revision.set(live_revision.get() + 1);
                }
            }
            // The status this user picked, sent on connect and when another
            // of their tabs changes it.
            if let Some(discord_server::server_settings::WsServerMsg::StatusChoice { status, seq: _ }) = frame {
                super::user_panel::set_status(user_status, Status::from_wire(status));
            }
            // A presence change for a user on a shared server: record
            // `user_id -> status` in `live_presence` and bump `live_presence_rev`
            // so the live member panel's `switch` re-renders (the row's dot
            // updates). The backend sends 'online' on socket auth + activity,
            // 'away' after the idle timeout, and 'offline' on the user's last
            // socket disconnect — so every status we can receive is a real
            // server value (no client-invented states). `frame` is a `&WsServerMsg`
            // borrowed for this one call, so copy the fields out to owned values.
            if let Some(discord_server::server_settings::WsServerMsg::Presence {
                user_id,
                status,
                seq: _,
            }) = frame
            {
                let user_id = *user_id;
                let status = status.clone();
                presence_buf.borrow_mut().insert(user_id, status);
                presence_rev.set(presence_rev.get() + 1);
            }
            if let Some(discord_server::server_settings::WsServerMsg::WhoIsOnline { people, .. }) = frame {
                *presence_buf.borrow_mut() = people.iter().cloned().collect();
                presence_rev.set(presence_rev.get() + 1);
                voice_call::leave_gone(&shell);
                // It comes with every fresh connection. Whoever left a call while there was none is still on the lists here.
                if voice_call::heard_rosters(&shell, |all| *all = crate::backend::voice_rosters()) {
                    crate::toast::failed("The connection was lost, so you left the call.");
                }
                if was_down.replace(false) {
                    let (channel, dm) = (active_live_channel.get(), live_dm_active.get());
                    pages::start_over(&[channel, dm]);
                    if let Some(channel) = channel {
                        gateway.request_history(channel, None);
                    }
                    if let Some(dm) = dm {
                        live_dm_messages.load(dm);
                    }
                }
                read_relations();
                start::state_arrived(&shell);
            }
            // Every conversation gets this frame when the connection opens, as every server gets its settings frame.
            if let Some(discord_server::server_settings::WsServerMsg::DmChanged { dm_id, .. }) = frame {
                directs::read_again(&shell);
                unread::told(&unread_live, unread_live_rev, on_screen.get(), vec![crate::backend::unread_in(*dm_id)]);
            }
            // Read here, or on another of your devices.
            if let Some(discord_server::server_settings::WsServerMsg::ChannelRead { channel_id, .. }) = frame {
                unread::told(&unread_live, unread_live_rev, on_screen.get(), vec![crate::backend::unread_in(*channel_id)]);
            }
            if let Some(discord_server::server_settings::WsServerMsg::NotificationSettingsChanged { .. }) = frame {
                crate::notif_prefs::load();
            }
            if let Some(discord_server::server_settings::WsServerMsg::Typing { channel_id, user_id, .. }) = frame {
                typing::heard(*channel_id, *user_id);
            }
            // A member joined or left the server (another account redeemed an
            // invite, or was kicked/banned by someone else).
            if let Some(discord_server::server_settings::WsServerMsg::MemberChanged { server_id, .. }) = frame {
                if active_live_server.get() == Some(*server_id) {
                    read_members();
                }
            }
            // A server's named roles changed: refetch them (name colours,
            // role mentions) when it is the one on screen.
            if let Some(discord_server::server_settings::WsServerMsg::RolesChanged { server_id, .. }) = frame {
                if crate::mentions::server_id() == Some(*server_id) {
                    crate::mentions::load_roles(*server_id);
                }
                // Its members too. The frame also stands for a new owner, whom the roster names, and for a new
                // snapshot: people may have come and gone while there was no connection. And the first snapshot with
                // a server just made comes after that server was entered: its members could not be read by then, so
                // the permissions context does not know the server yet. Recording the roster tells it, and loads the
                // roles.
                if active_live_server.get() == Some(*server_id) {
                    read_members();
                }
                // Roles and overwrites decide which channels this user can see.
                start::read_channels(&shell, *server_id);
            }
            // A server was renamed, its icon set/cleared, a channel of it was
            // made, changed or deleted, or the user joined or left it.
            if let Some(discord_server::server_settings::WsServerMsg::ServerSettingsChanged { server_id, .. }) = frame {
                voice_call::leave_gone(&shell);
                start::server_changed(&shell, *server_id);
                crate::channel_permissions::read_again();
            }
            if let Some(discord_server::server_settings::WsServerMsg::ProfileChanged { user_id, .. }) = frame {
                // Their open card shows the change too.
                if user_popup.get().is_some_and(|open| open.user_id() == *user_id) {
                    popup_ctx.refresh(*user_id);
                }
                read_members();
            }
            // Somebody asked to be a friend, answered, or was blocked, here or
            // on another of your devices.
            if let Some(discord_server::server_settings::WsServerMsg::FriendChanged { .. }) = frame {
                read_relations();
            }
            // Somebody came into a call, left it, or changed what they send into it.
            if let Some(discord_server::server_settings::WsServerMsg::VoiceRoster { channel_id, entries, seq: _ }) = frame {
                voice_call::heard_rosters(&shell, |all| {
                    all.insert(*channel_id, entries.clone());
                });
            }
            // Something asked of the backend failed: an edit, a delete, a page
            // of history, a status. Or the session is over.
            if let Some(discord_server::server_settings::WsServerMsg::Error { reason, .. }) = frame {
                if reason == crate::backend::SIGNED_OUT {
                    crate::app::session_expired(authed);
                } else {
                    crate::toast::failed(reason);
                }
            }
            ui! {
                view(style = StyleRules {
                    height: Some(px(0.0)),
                    ..Default::default()
                }) {}
            }
        },
    )
}
