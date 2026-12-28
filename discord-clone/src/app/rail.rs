//! `app_shell` section, split out of `app.rs`. Reads the shared state
//! through `ShellState`; returns the elements the final layout places.

use crate::count_badge::short_count;
use crate::picture::Picture;
use crate::rail_tile::{RailFill, RailTile, RAIL_TIP_GAP};
use crate::skeleton::{Skeleton, SkeletonKind};
use crate::styles::{RailLetter, RailLetterLit};
use crate::theme;
use crate::tooltip::Tooltip;
use super::*;
use runtime_core::rx;
use server::SocketStatus;

/// The space between the rail's tiles.
const RAIL_GAP: f32 = 8.0;

pub(super) struct RailParts {
    pub(super) rail_style: StyleRules,
    pub(super) rail_top: Element,
    pub(super) rail_list: Element,
}

pub(super) fn build(s: &ShellState) -> RailParts {
    let ShellState { active_live_server, friends_snap, gateway, live_dm_active, live_dm_mode, live_dms, live_servers, loaded, rail_unread, .. } = s.clone();
    // Owned copy for the tile handlers: the rail lambdas must be `'static`,
    // so they capture this clone (never the `s` reference) and hand it to
    // `enter_live_server` when a tile is tapped.
    let shell = s.clone();
    // --- server rail -----------------------------------------------------
    let rail_style = StyleRules {
        width: Some(px(72.0)),
        background: Some(col(BG_RAIL)),
        flex_direction: Some(FlexDirection::Column),
        align_items: Some(AlignItems::Center),
        gap: Some(px(RAIL_GAP)),
        padding_top: Some(px(12.0)),
        // The DM button stays put; only `rail_list` below it scrolls.
        overflow: Some(Overflow::Hidden),
        ..Default::default()
    };
    // Discord's rail separator: a short line between sections.
    let divider_style = StyleRules {
        width: Some(px(32.0)),
        height: Some(px(2.0)),
        flex_shrink: Some(grow(0.0)),
        background: Some(col(theme::BG_HOVER)),
        ..rounded(1.0)
    };

    // --- Top of the rail: Direct Messages ----------------------------------
    // Discord's rail leads with DMs, above a thin divider, before the server
    // tiles.
    let dm_list = live_dms.clone();
    // Toggles the DM screen. Every open re-fetches the conversation list and
    // records the open conversation as the last view so a refresh re-opens it.
    // Per-open state (`live_dm_active`, the fetched history) lives in
    // `app_shell` scope and survives a close.
    let toggle_dms = move || {
        let now_open = !live_dm_mode.get();
        live_dm_mode.set(now_open);
        if !now_open {
            return;
        }
        if let Some(dm_id) = live_dm_active.get() {
            crate::auth::save_last_view_dm(dm_id);
        }
        // Anchored on the app shell, where the DM list lives.
        runtime_core::spawn_then_in(&crate::app::shell_alive(), crate::backend::list_dms(), move |dms| {
            if let Ok(dms) = dms {
                dm_list.set(dms);
            }
        });
    };
    let dm_hovered = signal(false);
    let unread_in = unread::in_direct(s);
    // What waits there: messages, and requests to be a friend.
    let waiting = memo(move || {
        let messages: i64 = live_dms.get().iter().map(|dm| unread_in(dm.channel_id)).sum();
        messages + crate::friends_view::requests_in(&friends_snap.get())
    });
    let rail_top = ui! {
        view(style = StyleRules {
            flex_direction: Some(FlexDirection::Column),
            align_items: Some(AlignItems::Center),
            gap: Some(px(RAIL_GAP)),
            ..Default::default()
        }) {
            RailTile(
                test_id = "rail-direct-messages",
                label = "Direct Messages",
                hovered = dm_hovered,
                active = live_dm_mode,
                badge = rx!(short_count(waiting.get())),
                on_press = toggle_dms,
            ) {
                // The cassette: grey while DMs are closed, the chosen app
                // icon in colour while they're open or pointed at (read on
                // each change, so an Appearance change shows the next time).
                { switch(
                    move || live_dm_mode.get() || dm_hovered.get(),
                    |lit: &bool| ui! {
                        image(
                            src = if *lit {
                                crate::app_icon::current().data_url()
                            } else {
                                crate::app_icon::rail_mono_url()
                            },
                            alt = "",
                            style = StyleRules {
                                width: Some(px(32.0)),
                                height: Some(px(32.0)),
                                flex_shrink: Some(grow(0.0)),
                                ..Default::default()
                            },
                        )
                    },
                ) }
            }
            // The connection, when there is trouble with it: a small dot,
            // yellow while it is being made again and red while it is down.
            match gateway.connection_status() {
                SocketStatus::Open => {},
                SocketStatus::Connecting => {
                    { connection_dot("Reconnecting…", theme::WARNING) }
                },
                SocketStatus::Closed | SocketStatus::Error => {
                    { connection_dot("Disconnected", theme::DANGER) }
                },
            }
            view(style = divider_style) {}
        }
    };

    // Live (backend) servers — the tiles under the divider. Clicking a row
    // enters live mode: it sets `active_live_server` (so the channel sidebar
    // swaps to the live branch) and fetches that server's real channels into
    // `live_channels`. The active row is highlighted reactively (its key is
    // `live_servers`, and the render closure also reads
    // `active_live_server` reactively).
    let live_section = switch(
        move || live_servers.get(),
        move |servers: &Vec<crate::servers::ServerSummary>| {
            // The generated keyed loop body moves its captures on each
            // iteration, so hoist owned copies to sit outside it.
            let shell_c = shell.clone();
            let unread_c = rail_unread.clone();
            let active_c = active_live_server.clone();
            let rows_keyed = ui! {
                for s in servers.iter(), key = s.id {
                    { rail_server_tile(s, shell_c.clone(), unread_c.clone(), active_c.clone()) }
                }
            };
            ui! {
                view(style = StyleRules {
                    flex_direction: Some(FlexDirection::Column),
                    align_items: Some(AlignItems::Center),
                    gap: Some(px(RAIL_GAP)),
                    ..Default::default()
                }) {
                    rows_keyed
                }
            }
        },
    );

    let rail_actions = {
        let shell = s.clone();
        let add_hovered = signal(false);
        ui! {
            RailTile(
                test_id = "rail-create-server",
                label = "Add a Server",
                fill = RailFill::Success,
                hovered = add_hovered,
                on_press = move || shell.ask_new_server(),
            ) {
                icon(PLUS)
                    .color(move || theme::live(if add_hovered.get() { theme::TEXT_ON_ACCENT } else { theme::SUCCESS }))
                    .size(20.0)
            }
        }
    };

    // Servers and the add button scroll under the fixed DM button, as in
    // Discord. The column keeps the rail's width, which each tile's row fills
    // so that its pill sits on the rail's edge.
    let rail_list = ui! {
        view(style = StyleRules {
            flex_grow: Some(grow(1.0)),
            width: Some(px(72.0)),
            overflow: Some(Overflow::Hidden),
            ..Default::default()
        }) {
            scroll_view(style = StyleRules {
                flex_grow: Some(grow(1.0)),
                scrollbar: Some(runtime_core::ScrollbarVisibility::Hidden),
                ..Default::default()
            }) {
                view(style = StyleRules {
                    width: Some(px(72.0)),
                    flex_direction: Some(FlexDirection::Column),
                    align_items: Some(AlignItems::Center),
                    gap: Some(px(RAIL_GAP)),
                    padding_bottom: Some(px(12.0)),
                    ..Default::default()
                }) {
                    if !loaded.get() {
                        Skeleton(kind = SkeletonKind::Servers)
                    }
                    live_section
                    rail_actions
                }
            }
        }
    };

    RailParts { rail_style, rail_top, rail_list }
}

/// The connection indicator's dot; `label` is its tooltip.
fn connection_dot(label: &'static str, color: &'static str) -> Element {
    ui! {
        Tooltip(label = label, side = ElementSide::End, gap = RAIL_TIP_GAP) {
            view(style = StyleRules {
                width: Some(px(8.0)),
                height: Some(px(8.0)),
                background: Some(col(color)),
                ..rounded(4.0)
            }, test_id = "conn-dot") {}
        }
    }
}

/// One server tile on the rail: its picture (or initial letter), the pill and
/// the mention count, with a press that enters live mode for this server.
/// Keyed by the server id in the caller's loop, so the state and the press
/// stay on the right tile when the server list changes.
fn rail_server_tile(
    s: &discord_server::servers::ServerSummary,
    shell: ShellState,
    unread_buf: Rc<RefCell<HashMap<i64, (i64, i64)>>>,
    active_live: Signal<Option<i64>>,
) -> Element {
    let sid = s.id;
    let hovered = signal(false);
    let dm_open = shell.live_dm_mode;
    let active = memo(move || active_live.get() == Some(sid) && !dm_open.get());
    // (unread messages, unread mentions): `live_unread` summed over this
    // server's channels (via the channel->server owner map) — the same
    // per-channel data the sidebar badges read, under the same mutes and
    // notification levels. Nothing while this server is the open one, whose
    // channels are being read. `unread_rev` is the change counter every bump
    // writes, so the tile follows live frames and clears when a channel is
    // opened.
    let counts = {
        let unread_buf = unread_buf.clone();
        let owner_map = shell.unread_channel_server.clone();
        let (unread_rev, level) = (shell.live_unread_rev, shell.notif_level);
        memo(move || {
            unread_rev.get();
            if active.get() {
                return (0, 0);
            }
            let owners = owner_map.borrow();
            unread_buf.borrow().iter().filter(|(cid, _)| owners.get(cid) == Some(&sid)).fold(
                (0i64, 0i64),
                |(unread, mentions), (cid, (u, m))| {
                    let (dot, badge) = crate::notif_prefs::shows(sid, *cid, level.get());
                    (unread + if dot { *u } else { 0 }, mentions + if badge { *m } else { 0 })
                },
            )
        })
    };
    let initial = s.name.chars().next().unwrap_or('?').to_string();
    let face = ui! {
        Picture(
            test_id = "rail-server-icon",
            src = s.icon_url.clone().unwrap_or_default(),
            style = StyleRules {
                width: Some(px(48.0)),
                height: Some(px(48.0)),
                flex_shrink: Some(grow(0.0)),
                object_fit: Some(ObjectFit::Cover),
                ..Default::default()
            },
            instead = move || {
                let lit = rx!(if hovered.get() || active.get() { RailLetterLit::On } else { RailLetterLit::Off });
                ui! { text(style = RailLetter().lit(lit)) { initial.clone() } }
            },
        )
    };
    ui! {
        RailTile(
            test_id = "rail-server",
            label = s.name.clone(),
            fill = RailFill::Accent,
            hovered = hovered,
            active = active,
            unread = rx!(counts.get().0 > 0),
            badge = rx!(short_count(counts.get().1)),
            // Enter live mode: select this real server and pull its
            // channels/roster/unread via the shared enter-live helper
            // (same one the Create and Join modals call). The rail
            // displays unread from `rail_unread`.
            on_press = move || enter_live_server(shell.clone(), sid, unread_buf.clone(), None),
        ) {
            face
        }
    }
}
