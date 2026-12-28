//! `ServerSettingsPanel`: the settings of the server in front, full-screen like
//! the user's own (`settings_suite::settings_layout`): the server's name over
//! its sections at the left, and the page of the open section at the right.
//!
//! Only the sections that the user's permissions allow are listed. The backend
//! checks every change again, and the pages show what it answers.

use std::rc::Rc;

use runtime_core::{
    component, effect, memo, rx, signal, ui, Element, Overflow, Position, Signal, StyleRules, TouchResponse,
};

use crate::backend::Permissions;
use crate::emoji_settings::EmojiPage;
use crate::members_settings::MembersPage;
use crate::moderation::MemberInfo;
use crate::overview_settings::OverviewPage;
use crate::roles_settings::RolesPage;
use crate::servers::ServerSummary;
use crate::settings_suite::{nav_heading, nav_id, open_section, settings_layout, NavRow, SettingsPane};
use crate::sticker_settings::StickersPage;
use crate::style_helpers::{col, pct, px};
use crate::theme;

/// The sidebar's sections, in order (the `section` signal's index).
const SECTIONS: [&str; 5] = ["Overview", "Roles", "Manage Members", "Emoji", "Stickers"];

const SECTION_OVERVIEW: usize = 0;
const SECTION_ROLES: usize = 1;
const SECTION_MEMBERS: usize = 2;
const SECTION_EMOJI: usize = 3;

/// Whether the signed-in user may use section `i` (the owner may use all). The
/// members are there for whoever can do something about them.
fn section_allowed(i: usize) -> bool {
    use Permissions as P;
    let any: &[Permissions] = match i {
        SECTION_OVERVIEW => &[P::MANAGE_SERVER],
        SECTION_ROLES => &[P::MANAGE_ROLES],
        SECTION_MEMBERS => &[P::MANAGE_ROLES, P::KICK_MEMBERS, P::BAN_MEMBERS, P::MODERATE_MEMBERS],
        _ => &[P::MANAGE_EXPRESSIONS],
    };
    any.iter().any(|&needed| crate::mentions::can(needed))
}

/// The sections the signed-in user may use.
fn allowed_sections() -> impl Iterator<Item = usize> {
    (0..SECTIONS.len()).filter(|&i| section_allowed(i))
}

/// Whether the signed-in user may use any section; the server menu offers
/// "Server Settings" only then.
pub(crate) fn any_section() -> bool {
    allowed_sections().next().is_some()
}

/// `open` closes it. `server_id` is the server in front, one of `servers`, and
/// `members` are those who are in it.
#[component]
pub fn ServerSettingsPanel(
    #[prop(required)] open: Signal<bool>,
    #[prop(required)] server_id: Signal<Option<i64>>,
    #[prop(required)] servers: Signal<Vec<ServerSummary>>,
    #[prop(required)] members: Signal<Vec<MemberInfo>>,
) -> Element {
    let section = signal(SECTION_OVERVIEW);
    // Until another one is picked, and when the user loses the permission for
    // it, the first section that they may use is open.
    let shown = memo(move || {
        let picked = section.get();
        if section_allowed(picked) { picked } else { allowed_sections().next().unwrap_or(picked) }
    });
    // Whoever gave the server away may have none left.
    effect!({
        if crate::mentions::perms_known() && !any_section() {
            open.set(false);
        }
    });
    let page = ui! {
        match (shown.get(), server_id.get()) {
            (section, Some(server)) => {{
                let (section, server) = (*section, *server);
                let page = match section {
                    SECTION_OVERVIEW => ui! { OverviewPage(server = server, servers = servers) },
                    SECTION_ROLES => ui! { RolesPage(server = server) },
                    SECTION_MEMBERS => ui! { MembersPage(members = members) },
                    SECTION_EMOJI => ui! { EmojiPage(server = server) },
                    _ => ui! { StickersPage(server = server) },
                };
                ui! {
                    SettingsPane(title = SECTIONS[section]) {
                        { page }
                    }
                }
            }},
            (_, None) => {},
        }
    };

    let name = move || {
        servers.with(|all| {
            all.iter().find(|server| Some(server.id) == server_id.get()).map(|server| server.name.to_uppercase()).unwrap_or_default()
        })
    };
    let mut nav: Vec<Element> = vec![nav_heading(name, true)];
    for (i, label) in SECTIONS.iter().enumerate() {
        let allowed = memo(move || section_allowed(i));
        nav.push(ui! {
            if allowed.get() {
                NavRow(
                    test_id = nav_id(label),
                    label = *label,
                    chosen = rx!(shown.get() == i),
                    on_press = move || open_section(section, i),
                )
            }
        });
    }
    let close: Rc<dyn Fn()> = Rc::new(move || open.set(false));
    let layout = settings_layout(nav, page, Some(close));
    ui! {
        view(style = StyleRules {
            position: Some(Position::Absolute),
            left: Some(px(0.0)),
            top: Some(px(0.0)),
            width: Some(pct(100.0)),
            height: Some(pct(100.0)),
            background: Some(col(theme::BG_PRIMARY)),
            overflow: Some(Overflow::Hidden),
            ..Default::default()
        }) {
            { layout }
        }
            .on_touch(|_| TouchResponse::CONSUMED)
    }
}
