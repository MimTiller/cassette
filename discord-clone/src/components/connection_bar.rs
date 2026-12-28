//! Says at the top of a pane that the connection to the server is lost, until
//! it is back.

use icons_lucide::WIFI_OFF;
use runtime_core::accessibility::Role;
use runtime_core::{component, icon, signal, ui, Element};
use server::SocketStatus;

use crate::backend::Gateway;
use crate::styles::{ConnectionBarBox, ConnectionBarText};
use crate::theme;

/// Most drops are over after the first new try, and are not worth a word.
const PATIENCE_MS: i32 = 2_000;

const GLYPH_PX: f32 = 16.0;

#[component]
pub fn ConnectionBar(#[prop(required)] gateway: Gateway) -> Element {
    let lost = signal(false);
    runtime_core::effect!({
        match gateway.connection_status() {
            SocketStatus::Open => lost.set(false),
            // A new try: nothing has changed yet.
            SocketStatus::Connecting => {}
            SocketStatus::Closed | SocketStatus::Error => runtime_core::after_ms_detached(PATIENCE_MS, move || {
                if lost.is_alive() && gateway.connection_status() != SocketStatus::Open {
                    lost.set(true);
                }
            }),
        }
    });
    ui! {
        if lost.get() {
            view(style = ConnectionBarBox(), test_id = "connection-lost") {
                icon(WIFI_OFF).color(|| theme::live(theme::TEXT_ON_ACCENT)).size(GLYPH_PX)
                text(style = ConnectionBarText()) { "Connection lost. Reconnecting…" }
            }
            .a11y_role(Role::Alert)
        }
    }
}
