//! `discord-clone` — a Discord-style layout (server rail, channel sidebar,
//! message view + composer) on the Idealyst runtime. Pure platform-agnostic
//! Rust; the entry point is `src/main.rs`, one `idealyst::entry!(discord_clone)`
//! line whose shell the target triple selects. The app is composed in
//! `src/app.rs`; the mock data lives in `src/data.rs`.

mod data;
mod style_helpers;
mod app;
#[cfg(test)]
mod message_view;
mod robot_hooks;
mod auth;
mod identity;
mod servers;
mod moderation;
mod account_settings;
mod appearance_settings;
mod confirm;
mod form;
mod invite;
mod pins;
// Client-side wrapper for the backend's message-reaction `#[server]` RPCs
// (`discord_server::server_settings::{add_reaction, remove_reaction}`) — the
// live (persisted, synced) half of the reaction feature; the mock rows stay
// session-local. Same thin-stub shape as `pins.rs`.
mod reactions;
// `:shortcode:` autocomplete for the composer: the pure context scan and the
// suggestion list (custom server emoji first), built on the mention dropdown.
mod emoji_autocomplete;
// Static Unicode emoji table for the picker — names + keywords + categories.
mod emoji_data;
#[path = "components/typing_indicator.rs"]
mod typing_indicator;
mod share_watch;
mod call_people;
#[path = "components/call_video.rs"]
mod call_video;
#[path = "components/call_button.rs"]
mod call_button;
#[path = "components/voice_stage.rs"]
mod voice_stage;
#[path = "components/share_viewer.rs"]
mod share_viewer;
// The notification engine (in-app toast + browser Notification API + the
// localStorage persistence for the picker level / accent color). Wired into
// the gateway effect in `app.rs` and the `UserSettings` screen
// (`settings_suite`).
mod notify;
mod android_ui;
// Opening an external address: the one entry point every link tap (message
// body, link-preview card, file attachment) goes through.
mod open_url;
mod voice_prefs;
mod app_icon;
// Pairing themes with the cassette icons that share their name (the inline
// offer in Appearance; dismissals on the `storage` SDK per account).
mod cassette_pair;
mod avatar_crop;
mod mentions;
mod roles_settings;
// The full-screen user-settings screen opened by the settings gear.
mod settings_suite;
mod theme_editor;
mod theme_import;
mod profile_settings;
mod picture_part;
mod overview_settings;
mod members_settings;
mod member_roles;
mod profile_effects;
mod picture_size;
mod backend;
mod dms;
mod styles;
mod controls;
mod custom_emoji;
mod emoji_settings;
mod emoji_shortcode;
mod emoji_upload;
mod slash_commands;
mod sticker_msgs;
mod sticker_settings;
mod notif_prefs;
mod notif_menu;
mod embeds;
mod channel_permissions;
mod live_dm_view;
mod group_dm;
// The live friends panel view; the friend RPCs live in the backend seam.
mod friends_view;
// User-facing text for server-call errors.
mod errors;
// The colour theme: named roles, installed as idealyst tokens.
pub mod theme;
// Import/export of custom theme JSON (pure logic, no UI).
pub mod theme_io;
// Blocked list + block/unblock + the blocked-message placeholder.
mod blocks;
// Client-side wire-shape test for the password-reset result (test builds only).
#[cfg(test)]
mod password_resets;

#[path = "components/tooltip.rs"]
mod tooltip;
#[path = "components/unsaved_bar.rs"]
mod unsaved_bar;
#[path = "components/menu.rs"]
mod menu;
#[path = "components/rail_tile.rs"]
mod rail_tile;
#[path = "components/icon_button.rs"]
mod icon_button;
#[path = "components/message_timestamp_tooltip.rs"]
mod message_timestamp_tooltip;
#[path = "components/edited_label.rs"]
mod edited_label;
#[path = "components/verified_badge.rs"]
mod verified_badge;
#[path = "components/jump_to_bottom_button.rs"]
mod jump_to_bottom_button;
#[path = "components/message_scroller.rs"]
mod message_scroller;
#[path = "components/staged_files.rs"]
mod staged_files;
#[path = "components/conversation_start.rs"]
mod conversation_start;
#[path = "components/day_line.rs"]
mod day_line;
#[path = "components/missing_messages.rs"]
mod missing_messages;
#[path = "components/more_button.rs"]
mod more_button;
#[path = "components/role_chip.rs"]
mod role_chip;
#[path = "components/skeleton.rs"]
mod skeleton;
#[path = "components/hint.rs"]
mod hint;
#[path = "components/message_action_bar.rs"]
mod message_action_bar;
#[path = "components/count_badge.rs"]
mod count_badge;
#[path = "components/text_button.rs"]
mod text_button;
#[path = "components/dialog.rs"]
mod dialog;
#[path = "components/card_head.rs"]
mod card_head;
#[path = "components/profile_preview.rs"]
mod profile_preview;
#[path = "components/choice.rs"]
mod choice;
#[path = "components/switch_row.rs"]
mod switch_row;
#[path = "components/avatar_chip.rs"]
mod avatar_chip;
#[path = "components/presence_dot.rs"]
mod presence_dot;
#[path = "components/link_embed_preview.rs"]
mod link_embed_preview;
#[path = "components/unsent_message.rs"]
mod unsent_message;
#[path = "components/connection_bar.rs"]
mod connection_bar;
#[path = "components/search_field.rs"]
mod search_field;
#[path = "components/pick_row.rs"]
mod pick_row;
#[path = "components/toast.rs"]
mod toast;
#[path = "components/file_card.rs"]
mod file_card;
#[path = "components/reply_preview_bar.rs"]
mod reply_preview_bar;
#[path = "components/reply_reference_strip.rs"]
mod reply_reference_strip;
#[path = "components/spoiler_tag.rs"]
mod spoiler_tag;
#[path = "components/invite_modal.rs"]
mod invite_modal;
#[path = "components/join_modal.rs"]
mod join_modal;
#[path = "components/create_server_modal.rs"]
mod create_server_modal;
#[path = "components/create_channel_modal.rs"]
mod create_channel_modal;
#[path = "components/rename_channel_modal.rs"]
mod rename_channel_modal;
#[path = "components/server_settings_panel.rs"]
mod server_settings_panel;
#[path = "components/picker_card.rs"]
mod picker_card;
#[path = "components/picture.rs"]
mod picture;
#[path = "components/emoji_picker.rs"]
pub mod emoji_picker;
#[path = "components/expression_row.rs"]
mod expression_row;
#[path = "components/gif_picker.rs"]
pub mod gif_picker;
#[path = "components/sticker_picker.rs"]
pub mod sticker_picker;
#[path = "composer_icons.rs"]
pub mod composer_icons;

pub use app::app;
pub use identity::{sign_in, sign_up};

// SDK-handler registration seam, invoked by the CLI-generated wrappers (web
// `start_in`/`hydrate_in`, macOS `run_with`, iOS `run_in_view`, terminal
// `run`) after `runtime_vocabulary::register_builtins`. Registry-generic over
// the scene `Host` so ONE seam serves every backend. This app renders only
// core primitives, so there is nothing extra to register.
pub fn register_scene_extensions<H>(
    registry: &mut runtime_scene::Registry<H>,
)
where
    H: runtime_vocabulary::style_attach::StyleServices
        + runtime_vocabulary::caps::TextOps
        + runtime_vocabulary::caps::ScrollOps
        + runtime_vocabulary::caps::IntrospectionOps
        + runtime_vocabulary::caps::ExternalOps
        + 'static,
{
    // The markdown SDK's payload handler — see `markdown::register` docs.
    markdown::register(registry);
    // The video SDK's `<video>` mount handler (voice tiles with live feeds).
    video_sdk::register(registry);
}

// Recorder-side registration seam for the runtime-server sidecar
// (`dev_server::sidecar::run_newcore`) — the recorder's scene-registry twin
// of `register_scene_extensions`. Gated by `sidecar` (set only by the
// generated sidecar wrapper) so device/web builds never pull `dev-server`.
#[cfg(feature = "sidecar")]
pub fn register_scene_extensions_recorder(registry: &mut dev_server::newcore::SceneRegistry) {
    markdown::register(registry);
}

// Android entry: the generated Android wrapper's `attach` mounts
// `scene_app()` through `backend_android::newcore::start`. `app()` already
// returns the scene `Element`, so this is a plain re-export shim.
pub fn scene_app() -> runtime_core::Element {
    app()
}