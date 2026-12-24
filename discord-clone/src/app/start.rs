//! Where the app starts: at the place the user was last, as soon as a
//! connection has said what they are in. And where it goes when they are out of
//! the server that is open, or the channel that is open is gone.

use super::shell_state::{enter_live_server, show_direct};
use super::*;
use crate::servers::{ChannelSummary, ServerSummary};

/// What to open: a server, with one of its channels if that was open, and in
/// front of it a direct conversation.
#[derive(Debug, Default, PartialEq)]
struct Start {
    server: Option<i64>,
    channel: Option<i64>,
    direct: Option<i64>,
}

/// Where to start when `last` was saved as the last place (see
/// [`crate::auth::load_last_view`]) and the user is in `servers` and `directs`
/// now. The first server stands in for one that is gone, and is behind a direct
/// conversation.
fn start_at(last: Option<(i64, i64, i64)>, servers: &[i64], directs: &[i64]) -> Start {
    let server = servers.first().copied();
    match last {
        Some((0, last, channel)) if servers.contains(&last) => {
            Start { server: Some(last), channel: Some(channel), direct: None }
        }
        Some((1, last, _)) if directs.contains(&last) => Start { server, channel: None, direct: Some(last) },
        _ => Start { server, ..Default::default() },
    }
}

/// The server has sent the whole state, which holds every server and every
/// direct conversation of the user: a connection starts with it, and it comes
/// again once the user joined or made a server. The first one after signing in
/// also opens the place to start at.
pub(super) fn state_arrived(s: &ShellState) {
    let s = s.clone();
    let lists = async { (crate::backend::list_servers().await, crate::backend::list_dms().await) };
    runtime_core::spawn_then_in(&shell_alive(), lists, move |(servers, directs)| {
        let (Ok(servers), Ok(directs)) = (servers, directs) else { return };
        // The server that was just joined or made comes with its channels.
        let awaited = s.active_live_server.get().filter(|_| !s.arrived.get());
        let direct_ids: Vec<i64> = directs.iter().map(|dm| dm.channel_id).collect();
        directs::told(&s, directs);
        if !s.loaded.get() {
            s.loaded.set(true);
            let server_ids: Vec<i64> = servers.iter().map(|server| server.id).collect();
            open(&s, start_at(crate::auth::load_last_view(), &server_ids, &direct_ids));
        }
        match awaited {
            Some(new) => server_changed(&s, new),
            None => told_servers(&s, servers),
        }
    });
}

/// Take over `servers`, the ones the user is in now. Says which they are out of
/// since the last time: they left, were taken out, or it was deleted. When that
/// one is open, the first of the others opens in its place.
pub(super) fn told_servers(s: &ShellState, servers: Vec<ServerSummary>) {
    let gone = no_longer_in(&s.live_servers.get(), &servers);
    for server in &gone {
        crate::toast::done(format!("You are no longer in {}.", server.name));
    }
    if gone.iter().any(|server| s.active_live_server.get() == Some(server.id)) {
        // Whoever has a direct conversation in front stays there.
        if !s.live_dm_mode.get() {
            // Its settings and what is open about it would go on with the
            // server that opens now. The user's own settings stay.
            if !s.notif_mode.get() && !s.profile_mode.get() {
                popups::leave_place(s);
            }
            mobile::show(mobile::Pane::List);
        }
        let ids: Vec<i64> = servers.iter().map(|server| server.id).collect();
        open(s, start_at(None, &ids, &[]));
    }
    s.live_servers.set(servers);
}

/// The servers of `before` that are not in `now`.
fn no_longer_in(before: &[ServerSummary], now: &[ServerSummary]) -> Vec<ServerSummary> {
    before.iter().filter(|old| !now.iter().any(|server| server.id == old.id)).cloned().collect()
}

/// Something about `server` changed, or the user joined or left it: read again which servers there are, what is unread in
/// this one, and its channels while it is open. When the connection opens this is called for every server, so the rail
/// knows at once where something waits, also what came while the connection was down.
pub(super) fn server_changed(s: &ShellState, server: i64) {
    let s = s.clone();
    let open = s.active_live_server.get() == Some(server);
    let now = async move {
        let servers = crate::backend::list_servers().await.ok();
        let counts = crate::backend::unread_counts(server).await.ok();
        let channels = if open { crate::backend::list_channels(server).await.ok() } else { None };
        (servers, counts, channels)
    };
    // In one step, so that a server that was just joined is never on the screen without its channels.
    runtime_core::spawn_then_in(&shell_alive(), now, move |(servers, counts, channels)| {
        if let Some(servers) = servers {
            told_servers(&s, servers);
        }
        // Before a channel opens, as `enter_live_server` does it.
        if let Some(counts) = counts {
            // There is one for every channel of the server that the user can see.
            let channels: Vec<i64> = counts.iter().map(|c| c.channel_id).collect();
            if unread::told_owned(&mut s.unread_channel_server.borrow_mut(), server, &channels) {
                s.live_unread_rev.set(s.live_unread_rev.get() + 1);
            }
            unread::told(&s.live_unread, s.live_unread_rev, s.on_screen.get(), counts);
        }
        if let Some(channels) = channels {
            told_channels(&s, server, channels, None);
            // What may be done in a channel is known by channel, and there may be a new one.
            crate::mentions::reload_perms(server);
        }
    });
}

/// Read the channels of `server` again, if it is the open one: the user may see others now.
pub(super) fn read_channels(s: &ShellState, server: i64) {
    if s.active_live_server.get() != Some(server) {
        return;
    }
    let s = s.clone();
    runtime_core::spawn_then_in(&shell_alive(), crate::backend::list_channels(server), move |channels| {
        if let Ok(channels) = channels {
            told_channels(&s, server, channels, None);
        }
    });
}

/// Take over `channels`, the ones of `server` that the user can see now, if it is still the open server. When no channel
/// is open, or the open one is not among them, `asked` opens, or else the first text channel.
pub(super) fn told_channels(s: &ShellState, server: i64, channels: Vec<ChannelSummary>, asked: Option<i64>) {
    if s.active_live_server.get() != Some(server) {
        return;
    }
    // By this the rail counts what is unread in each server.
    s.unread_channel_server.borrow_mut().extend(channels.iter().map(|channel| (channel.id, server)));
    let open = s.active_live_channel.get();
    let next = next_channel(&channels, open, asked);
    s.live_channels.set(channels);
    if next == open {
        return;
    }
    s.active_live_channel.set(next);
    let Some(next) = next else { return };
    // The place to start at the next time, unless a direct conversation is in front of it.
    if !s.live_dm_mode.get() {
        crate::auth::save_last_view_channel(server, next);
    }
    s.gateway.request_history(next, None);
}

/// Which of `channels` to show: the `open` one while it is there, else the one that was `asked` for, else the first text
/// channel.
fn next_channel(channels: &[ChannelSummary], open: Option<i64>, asked: Option<i64>) -> Option<i64> {
    let there = |id: &i64| channels.iter().any(|channel| channel.id == *id);
    let first = || channels.iter().find(|channel| channel.kind == "text").map(|channel| channel.id);
    open.filter(there).or(asked.filter(there)).or_else(first)
}

fn open(s: &ShellState, start: Start) {
    // Entering a server puts it in front, but the user may be at their direct
    // messages.
    let in_directs = s.live_dm_mode.get();
    match start.server {
        Some(server) => enter_live_server(s.clone(), server, s.live_unread.clone(), start.channel),
        None => {
            s.active_live_server.set(None);
            s.active_live_channel.set(None);
            s.live_channels.set(Vec::new());
            s.live_members.set(Vec::new());
        }
    }
    s.live_dm_mode.set(in_directs);
    if let Some(direct) = start.direct {
        show_direct(s, direct);
    }
}

#[cfg(test)]
mod tests {
    use super::{next_channel, no_longer_in, start_at, ChannelSummary, ServerSummary, Start};

    #[test]
    fn a_server_that_is_not_in_the_new_list_is_gone() {
        let server = |id: i64| ServerSummary { id, name: format!("Server {id}"), icon_url: None };
        let (seven, eight, nine) = (server(7), server(8), server(9));
        let before = [seven.clone(), eight.clone()];
        assert_eq!(no_longer_in(&before, &[eight, nine]), vec![seven]);
        assert!(no_longer_in(&before, &before).is_empty());
        assert!(no_longer_in(&[], &before).is_empty());
    }

    #[test]
    fn the_first_text_channel_opens_when_the_open_one_is_gone() {
        let channel = |id: i64, kind: &str| ChannelSummary {
            id,
            name: format!("channel-{id}"),
            kind: kind.to_string(),
            position: id,
            parent_channel_id: None,
            private: false,
        };
        let all = [channel(1, "category"), channel(2, "voice"), channel(3, "text"), channel(4, "text")];
        assert_eq!(next_channel(&all, Some(4), Some(3)), Some(4), "the open one stays");
        assert_eq!(next_channel(&all, None, Some(4)), Some(4), "the one asked for");
        assert_eq!(next_channel(&all, Some(9), None), Some(3));
        assert_eq!(next_channel(&all, None, Some(9)), Some(3));
        assert_eq!(next_channel(&all[..2], Some(3), None), None, "a voice channel shows no messages");
    }

    #[test]
    fn it_starts_where_the_user_was() {
        let channel = Start { server: Some(8), channel: Some(81), direct: None };
        assert_eq!(start_at(Some((0, 8, 81)), &[7, 8], &[3]), channel);
        let direct = Start { server: Some(7), channel: None, direct: Some(3) };
        assert_eq!(start_at(Some((1, 3, 0)), &[7, 8], &[2, 3]), direct);
    }

    #[test]
    fn the_first_server_stands_in_for_a_place_that_is_gone() {
        let first = || Start { server: Some(7), channel: None, direct: None };
        assert_eq!(start_at(None, &[7, 8], &[3]), first());
        assert_eq!(start_at(Some((0, 9, 91)), &[7, 8], &[3]), first());
        assert_eq!(start_at(Some((1, 4, 0)), &[7, 8], &[3]), first());
        assert_eq!(start_at(Some((0, 9, 91)), &[], &[]), Start::default());
    }
}
