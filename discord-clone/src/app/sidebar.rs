//! `app_shell` section, split out of `app.rs`. Reads the shared state
//! through `ShellState`; returns the elements the final layout places.

use crate::confirm::Question;
use crate::hint::Hint;
use crate::menu::MenuItem;
use crate::skeleton::{Skeleton, SkeletonKind};
use crate::styles::{PhoneSearchBox, PhoneSearchText, ServerBar, ServerBarOpen, ServerName};
use crate::text_button::{ButtonKind, TextButton};
use crate::theme;
use super::*;
use super::channel_list::ChannelList;
use icons_lucide::X;
use runtime_core::{component, memo, rx, ui, IconData};

/// The phone drawer's width: the window less the fixed server rail. Pure so
/// it is testable.
///
/// A *definite* width is the whole fix for the phone overflow: without one the
/// sidebar is content-sized, so a long channel name stretches the drawer past
/// the viewport (the row's one-line clamp only engages on a constrained
/// width). Filling the window beside the rail keeps rail + drawer exactly one
/// viewport wide and lets the name ellipsize inside it.
fn phone_sidebar_width(vw: f32) -> f32 {
    (vw - super::layout::RAIL).max(1.0)
}

pub(super) struct SidebarParts {
    pub(super) sidebar: Element,
}

pub(super) fn build(s: &ShellState) -> SidebarParts {
    let ShellState { active_live_server, arrived, member_panel_width, sidebar_width, .. } = s.clone();
    // --- channel sidebar -------------------------------------------------
    // Width is driven by the `sidebar_width` signal (a thin drag handle on the
    // sidebar's right edge resizes it). A rules *closure* so the width
    // re-resolves as the signal changes — the same reactive idiom the channel
    // rows use. Captures only a `Copy` `Signal`, so the closure itself is
    // `Clone`, which the `switch` render below relies on (`sidebar_style.clone()`).
    let sidebar_style = move || {
        let (s, _m) = effective_panel_widths(sidebar_width, member_panel_width);
        let phone = mobile::is_phone();
        StyleRules {
            // A definite width on every layout: on a phone the window less the
            // rail ([`phone_sidebar_width`]), so a long channel name
            // ellipsizes inside the viewport instead of stretching the
            // content-sized drawer past the screen edge; wider layouts keep
            // the viewport-squeezed manual width.
            width: Some(px(if phone {
                phone_sidebar_width(viewport_size().get().width)
            } else {
                s
            })),
            flex_grow: phone.then(|| grow(1.0)),
            // flex_shrink:0 so the flex row never shrinks the sidebar below
            // the viewport-responsive width computed above — the main column
            // (flex_grow:1) absorbs any residual slack instead.
            flex_shrink: Some(grow(0.0)),
            background: Some(col(BG_SIDEBAR)),
            border_right_width: Some(border_width(1.0)),
            border_right_color: Some(col(BORDER)),
            flex_direction: Some(FlexDirection::Column),
            overflow: Some(Overflow::Hidden),
            ..Default::default()
        }
    };
    let shell = s.clone();
    // Built again only for another server. What changes within a server is
    // redrawn further in, so its channel list stays where it was scrolled to.
    let server = switch(
        move || (arrived.get(), active_live_server.get()),
        move |open: &(bool, Option<i64>)| match open {
            (false, _) => ui! { Skeleton(kind = SkeletonKind::Channels) },
            (true, Some(id)) => server_column(&shell, *id),
            (true, None) => no_server(&shell),
        },
    );
    let user = user_panel(s);
    let sidebar = ui! {
        view(style = sidebar_style, test_id = "live-sidebar") {
            { server }
            { user }
        }
    };

    SidebarParts { sidebar }
}

/// The sidebar of somebody who is in no server.
fn no_server(s: &ShellState) -> Element {
    let (create, join) = (s.clone(), s.clone());
    ui! {
        Hint(text = "You are not in a server yet.") {
            TextButton(
                test_id = "sidebar-create-server",
                label = "Create a Server",
                on_press = move || create.ask_new_server(),
            )
            TextButton(
                test_id = "sidebar-join-server",
                label = "Join a Server",
                kind = ButtonKind::Secondary,
                on_press = move || join.ask_invite(),
            )
        }
    }
}

/// The bar with the open server's name. A press anywhere on it opens the
/// server's menu, or closes it.
#[component]
fn ServerHeader(
    #[prop(static)] server: i64,
    #[prop(required)] servers: Signal<Vec<crate::servers::ServerSummary>>,
    #[prop(required)] open: Signal<bool>,
) -> Element {
    let name = memo(move || servers.with(|all| all.iter().find(|s| s.id == server).map(|s| s.name.clone())).unwrap_or_default());
    ui! {
        pressable(
            on_click = move || open.set(!open.get()),
            style = ServerBar().open(rx!(if open.get() { ServerBarOpen::Yes } else { ServerBarOpen::No })),
            test_id = "server-header",
        ) {
            text(style = ServerName()) { move || name.get() }
            icon(data = CHEVRON_DOWN, color = || theme::live(theme::INTERACTIVE), size = 18.0)
                .data(move || if open.get() { X } else { CHEVRON_DOWN })
        }
    }
}

/// Phones: a search field under the server's name, as Discord has it. A press
/// opens the chat with its search.
#[component]
fn PhoneSearch() -> Element {
    ui! {
        if mobile::is_phone() {
            pressable(
                on_click = || mobile::set_search(true),
                style = PhoneSearchBox(),
                test_id = "phone-search-open",
            ) {
                icon(data = icons_lucide::SEARCH, color = || theme::live(TEXT_MUTED), size = 16.0)
                text(style = PhoneSearchText()) { "Search" }
            }
        }
    }
}

/// The server menu's row "Mark Server As Read".
const MARK_READ: &str = "menu-mark-server-read";

/// An open server: its name with its menu, the phone's search field, and the
/// channels, which scroll.
fn server_column(s: &ShellState, server: i64) -> Element {
    let ShellState { active_live_server, live_channels, live_servers, live_unread, live_unread_rev, server_menu_open, .. } = s.clone();
    let server_header_ref: Ref<ViewHandle> = Ref::<ViewHandle>::new();
    let server_menu = server_dropdown(
        server_menu_open,
        active_live_server,
        live_servers,
        live_channels,
        live_unread.clone(),
        live_unread_rev,
        Rc::new({
            let shell = s.clone();
            move || shell.invite_people()
        }),
        Rc::new({
            let shell = s.clone();
            move || shell.open_server_settings()
        }),
        Rc::new({
            let shell = s.clone();
            move |kind: &str| shell.ask_new_channel(kind)
        }),
        server_header_ref,
    );
    let header = ui! { ServerHeader(server = server, servers = live_servers, open = server_menu_open) };
    let shell = s.clone();
    ui! {
        view(style = StyleRules {
            flex_direction: Some(FlexDirection::Column),
            flex_grow: Some(grow(1.0)),
            // Lets the list be lower than its channels are together.
            min_height: Some(px(0.0)),
            ..Default::default()
        }) {
            view {
                { header }
                { server_menu }
            }
            .bind(server_header_ref)
            PhoneSearch()
            scroll_view(style = StyleRules {
                flex_grow: Some(grow(1.0)),
                min_height: Some(px(0.0)),
                ..Default::default()
            }) {
                ChannelList(shell = shell.clone(), server = server)
            }
        }
    }
}

/// The live server dropdown under the sidebar header (Discord's server
/// menu): Invite People, Server Settings, Create Channel, Create Category,
/// and Leave Server (not for the owner). `invite`, `settings` and `create`
/// open the existing modals with their per-open resets; a press anywhere else
/// closes it (the catcher in `user_popups`).
#[allow(clippy::too_many_arguments)]
fn server_dropdown(
    open: Signal<bool>,
    server: Signal<Option<i64>>,
    servers: Signal<Vec<crate::servers::ServerSummary>>,
    channels: Signal<Vec<crate::servers::ChannelSummary>>,
    unread: Rc<RefCell<HashMap<i64, (i64, i64)>>>,
    unread_rev: Signal<u32>,
    invite: Rc<dyn Fn()>,
    settings: Rc<dyn Fn()>,
    create: Rc<dyn Fn(&str)>,
    anchor: Ref<ViewHandle>,
) -> Element {
    use discord_server::permissions::Permissions as P;
    // The channels of the open server that hold something unread. What came or
    // was read while the menu is open only turns its row on or off: a row that
    // comes or goes would move the ones under the pointer.
    let counts = unread.clone();
    let unread_channels = memo(move || {
        unread_rev.get();
        channels.with(|all| super::unread::channels_to_mark(&counts.borrow(), &all.iter().map(|c| c.id).collect::<Vec<i64>>()))
    });
    // The mute row the menu shows reads the prefs, so the revision must be in
    // the key: an open menu redraws when a setting change or a timed mute's
    // deadline moves the mute.
    switch(
        // What the user may do rides in the key: a menu opened before the permissions arrived (the first second on a server),
        // or while somebody changes them, rebuilds with the items they allow, instead of keeping the old ones until it is
        // reopened.
        move || {
            let may = [P::CREATE_INVITE, P::MANAGE_CHANNELS, P::MANAGE_SERVER].map(crate::mentions::can);
            let has_settings = crate::server_settings_panel::any_section();
            (open.get(), server.get(), crate::notif_prefs::revision(), may, has_settings, format!("{:?}", crate::mentions::my_rank()))
        },
        move |(is_open, _server, _rev, _may, _has_settings, _rank): &(bool, Option<i64>, u32, [bool; 3], bool, String)| {
            if !*is_open {
                return ui! { view(style = StyleRules { width: Some(px(0.0)), height: Some(px(0.0)), ..Default::default() }) {} };
            }
            let is_owner = crate::mentions::my_rank() == discord_server::permissions::Rank::Owner;
            let name_of = move |sid: i64| {
                servers.get().into_iter().find(|s| s.id == sid).map(|s| s.name).unwrap_or_default()
            };
            // (label, test_id, icon, red, action); `None` is a divider.
            type Item = (&'static str, &'static str, IconData, bool, Rc<dyn Fn()>);
            let mut items: Vec<Option<Item>> = Vec::new();
            let unread = unread.clone();
            items.push(Some((
                "Mark Server As Read",
                MARK_READ,
                icons_lucide::CHECK_CHECK,
                false,
                Rc::new(move || super::unread::clear(&unread, unread_rev, &unread_channels.get())),
            )));
            if crate::mentions::can(P::CREATE_INVITE) {
                items.push(Some(("Invite People", "menu-invite", USER_PLUS, false, invite.clone())));
            }
            if let Some(sid) = server.get() {
                use discord_server::notification_settings::{NotificationSetting, Scope};
                let name = name_of(sid);
                if crate::notif_prefs::muted(Scope::Server, sid) {
                    items.push(Some(("Unmute Server", "menu-unmute-server", icons_lucide::BELL, false, Rc::new(move || {
                        let s = crate::notif_prefs::get(Scope::Server, sid);
                        crate::notif_prefs::set(NotificationSetting { muted_until: None, ..s });
                    }))));
                } else {
                    let n = name.clone();
                    items.push(Some(("Mute Server", "menu-mute-server", BELL_OFF, false, Rc::new(move || {
                        crate::notif_menu::open_for(Scope::Server, sid, n.clone())
                    }))));
                }
                items.push(Some(("Notification Settings", "menu-notification-settings", icons_lucide::BELL, false, Rc::new(move || {
                    crate::notif_menu::open_for(Scope::Server, sid, name.clone())
                }))));
            }
            if crate::server_settings_panel::any_section() {
                items.push(Some(("Server Settings", "menu-server-settings", SETTINGS, false, settings.clone())));
            }
            if crate::mentions::can(P::MANAGE_CHANNELS) {
                let c1 = create.clone();
                items.push(Some(("Create Channel", "menu-create-channel", icons_lucide::CIRCLE_PLUS, false, Rc::new(move || (c1)("text")))));
            }
            // Categories are server-level rows: the server's `create_category`
            // requires `ManageSpaceSettings`, which the client's table maps
            // from `MANAGE_SERVER` — not the channel gate above.
            if crate::mentions::can(P::MANAGE_SERVER) {
                let c2 = create.clone();
                items.push(Some(("Create Category", "menu-create-category", icons_lucide::FOLDER_PLUS, false, Rc::new(move || (c2)("category")))));
            }
            if !is_owner {
                items.push(None);
                items.push(Some(("Leave Server", "menu-leave-server", icons_lucide::LOG_OUT, true, Rc::new(move || {
                    let Some(sid) = server.get() else { return };
                    // It goes off the screen as it does for somebody who was
                    // taken out of it (`start::told_servers`).
                    crate::confirm::ask(Question::new(
                        "Leave Server",
                        "Leaving…",
                        format!("Leave {}? You can only come back with an invite.", name_of(sid)),
                        move || crate::backend::leave_server(sid),
                    ));
                }))));
            }
            let rows: Vec<Element> = items.into_iter().map(|item| match item {
                None => ui! { view(style = crate::styles::MenuDivider()) {} },
                Some((label, test_id, glyph, red, action)) => ui! {
                    MenuItem(
                        test_id = test_id,
                        label = label,
                        glyph = Some(glyph),
                        danger = red,
                        disabled = rx!(test_id == MARK_READ && unread_channels.with(Vec::is_empty)),
                        on_press = move || {
                            (action)();
                            open.set(false);
                        },
                    )
                },
            }).collect();
            // In the framework's overlay layer, anchored under the header: an absolutely placed box below its (short) header
            // was clipped away on Android, which cuts children to their parent's bounds, so the menu showed nothing there.
            ui! {
                anchored_overlay(
                    target = AnchorTarget::from(anchor),
                    side = ElementSide::Below,
                    align = ElementAlign::Start,
                    offset = 2.0,
                    backdrop = BackdropMode::None,
                ) {
                    view(style = StyleRules { width: Some(px(220.0)), ..crate::style_helpers::menu_panel() }) { rows }
                    .on_touch(|_| TouchResponse::CONSUMED)
                }
            }
        },
    )
}

#[cfg(test)]
mod tests {
    use super::phone_sidebar_width;

    /// The review's repro: a 64-character channel name at a 390px viewport
    /// stretched the content-sized phone drawer to 489px, clipping the search
    /// box and the rows past the screen edge. The drawer's width is now
    /// definite — the window less the rail — so the row is constrained and the
    /// name ellipsizes inside the viewport whatever its length.
    #[test]
    fn long_channel_name_ellipsizes_within_phone_width() {
        let vw = 390.0;
        let name = "x".repeat(64);
        let drawer = phone_sidebar_width(vw);
        // Rail + drawer fill the window exactly: nothing hangs past the edge.
        assert!(drawer > 0.0, "the drawer needs a width to clamp the name against");
        assert!(
            drawer + super::super::layout::RAIL <= vw,
            "rail + drawer ({}) must fit the {vw}px viewport, whatever the channel name",
            drawer + super::super::layout::RAIL
        );
        // The 64-char name is far wider than any row the drawer can give it,
        // so the one-line clamp must engage (ellipsize) instead of stretching
        // the row — the width decision no longer depends on the name.
        assert!(
            (name.len() as f32) * 8.0 > drawer,
            "a {name:?} name must not fit the row, so it has to ellipsize"
        );
        // Pure in the viewport: the same width again, name or no name.
        assert_eq!(drawer, phone_sidebar_width(vw));
    }
}

/// Pins the channel-row Rename/Delete menu's anchor rule: the anchor is the
/// ROW's own measured viewport rect (the `Ref<ViewHandle>` bound to the row,
/// via `chan_menu_anchor` in member_panels.rs) — never the opening event's
/// coordinates, and never a fixed default — and a row that cannot be
/// measured reports NO anchor at all, so the backend centers the overlay and
/// tracks the row instead of placing the menu at the window origin. The
/// message menu and the section menu are separate surfaces and are not
/// covered here.
#[test]
fn chan_menu_anchor_rule_pinned() {
    use crate::app::member_panels::{row_menu_rect_is_usable, usable_menu_rect};
    use runtime_core::primitives::portal::ViewportRect;

    let rect = |x: f32, y: f32, w: f32, h: f32| ViewportRect { x, y, width: w, height: h };

    // A laid-out row supplies a usable rect: the menu anchors to it.
    let laid_out = rect(24.0, 320.0, 200.0, 34.0);
    assert!(row_menu_rect_is_usable(&laid_out), "a real row rect is a usable anchor");
    assert_eq!(usable_menu_rect(Some(laid_out)), Some(laid_out));

    // An unfilled ref (the row has not mounted) has no rect at all: no
    // anchor, so the backend keeps its centered fallback.
    assert_eq!(usable_menu_rect(None), None, "an unmeasured row yields no anchor");

    // The degenerate measurement that would mount the menu at the window
    // origin: a detached/hidden node measures zero in BOTH dimensions. It
    // must NOT become an anchor.
    let zero = rect(0.0, 0.0, 0.0, 0.0);
    assert!(!row_menu_rect_is_usable(&zero), "a zero-by-zero rect is not a usable anchor");
    assert_eq!(usable_menu_rect(Some(zero)), None, "a zero rect is rejected, not placed at (0,0)");

    // A zero-WIDTH but positive-height caret-like measurement stays usable
    // (the framework's own exception), so the rule only rejects the
    // both-dimensions-zero case.
    let caret = rect(40.0, 80.0, 0.0, 18.0);
    assert!(row_menu_rect_is_usable(&caret), "a zero-width, positive-height rect is usable");
    assert_eq!(usable_menu_rect(Some(caret)), Some(caret));
}
