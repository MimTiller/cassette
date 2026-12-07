# Plan: moving the shared wire types out of discord-server

Census at `bbec89b`: `grep -rhoE 'discord_server::[a-z_]+' discord-clone/src | sort | uniq -c`
reports 19 modules with 176 mentions across 54 of the client's 132 source files. The
client depends on `discord-server = { path = "../discord-server", default-features = false }`
(`discord-clone/Cargo.toml:83`), so its wire types are owned by the crate that also hosts
the server — while the live backend (`discord-clone/src/backend/`) talks to idea-chat, not to
discord-server. The council's refactor: a client-owned wire crate, discord-server re-exporting
so its own tests stay green, then a check banning `discord_server::` paths in the client.
This document is the survey: which modules can move verbatim, and in what order.

## What the client uses

Counts are `discord_server::<module>` mentions (first column of the census grep);
lines are the module's source size; "uses" says whether the client only names types
or also calls the module's pure functions and consts.

| module | uses | lines | types only / functions too |
|---|---|---|---|
| server_settings | 43 | 2,959 (`src/server_settings/*.rs`, 8 files) | both: gateway frame enums, `WsClientMsg`, `MessageAttachment`, `StickerCopy`, `MemberInfo`, `PinnedMessage`, `UnreadCount` + `next_frame_seq()` (`backend/idea_chat/live.rs:16`) |
| permissions | 22 | 1,047 (`src/permissions.rs`) | both: `Permissions`/`Rank`/`Overwrite`/`Target`/`MyPermissions` + pure bit math (`mentions.rs:13`, `channel_permissions.rs:8`) |
| search | 15 | 503 (`src/search.rs`) | both: `Query`/`SearchHit`/`SearchResults` + `parse()` — the client's search box parses queries locally (`backend/idea_chat/impl_stubs.rs:41,262-310`) |
| gifs | 15 | 261 (`src/gifs.rs`) | both: `Gif`/`GifPage` + `gif_body`/`gif_message` render helpers (`components/gif_picker.rs:16`, `app/message_view.rs:573`) |
| voice | 11 | 853 (`src/voice.rs`) | types only: `VoiceUser` rosters, `CallTicket`, `LeaveVoiceResult`, `VoiceStateResult` (`components/voice_stage.rs:72`) |
| custom_themes | 11 | 302 (`src/custom_themes.rs`) | both: `CustomTheme` + validators `name_ok`/`palette_ok`/`color_ok` and consts `BASES`/`COLOR_COUNT`/`MAX_PER_USER` (`theme_io.rs:10`, `notify.rs:206`) |
| notification_settings | 10 | 231 (`src/notification_settings.rs`) | both: `NotificationSetting`/`Scope`/`Level` + `is_muted()` and `MUTED_UNTIL_TURNED_OFF` (`notif_prefs.rs:9,66`) |
| server_roles | 9 | 843 (`src/server_roles.rs`) | both: `MentionSeg`/`CustomRole`/`RolesSnapshot` + `segments()`/`validate_color()` (`mentions.rs:276`, `backend/idea_chat/roles.rs:13`) |
| auth | 8 | 884 (`src/auth.rs`) | both: `LoginResult` and friends (`identity.rs:124`) — but every RPC goes through `crate::backend` now, and the two live `discord_server::auth::` references are doc-comments (`src/auth.rs:4`, `src/identity.rs:5`); the `#[server]` stubs are effectively dead |
| profiles | 7 | 516 (`src/profiles.rs`) | both: `UserProfile`/`ProfileFields` + consts `AVATAR_DECORATIONS`/`PROFILE_EFFECTS` (`profile_effects.rs:301`) |
| invites | 7 | 661 (`src/invites.rs`) | types only: `Invite`, `RedeemResult` ride signals (`app.rs:1401,1445`, `app/shell_state.rs:42,145`) |
| link_previews | 5 | 662 (`src/link_previews.rs`) | types only: `Embed` (`embeds.rs:5,41`) |
| dms | 5 | 1,383 (`src/dms.rs`) | types only: `Dm`, `DmParticipant`, `MAX_GROUP_MEMBERS` (`dms.rs:7`, `group_dm.rs`) |
| server_emoji | 4 | 396 (`src/server_emoji.rs`) | both: `ServerEmoji` + `name_ok` (`emoji_settings.rs:5`, `custom_emoji.rs:9`) |
| servers | 3 | 188 (`src/servers.rs`) | types only: `ServerSummary`, `ChannelSummary` (`servers.rs:10`) |
| stickers | 2 | 442 (`src/stickers.rs`) | functions only: validators `description_ok`/`name_ok`/`related_ok`, `MAX_BYTES` (`sticker_settings.rs:7`) |
| password_resets | 2 | 234 (`src/password_resets.rs`) | both: `ResetPasswordResult` type + `URL_PARAM` const compared in `src/auth.rs:1010` |
| blocks | 2 | 551 (`src/blocks.rs`) | types only: `BlockedUser` (`backend/mod.rs:46`) |
| friends | 1 | 755 (`src/friends.rs`) | types only: `FriendList`, `FriendUser`, `SendFriendRequestResult` re-export (`backend/mod.rs:45`) |

No client file calls a discord-server function over the wire any more: every RPC
`#[server]` stub call site was moved behind `crate::backend` (`backend/mod.rs:788`
`login` → `IdeaChatBackend::login`, `:975` `gif_search`, `:494` `create_invite`,
etc.). What remains is types, consts and pure helpers.

## What each module drags in

"crate imports" = `use crate::…` in the module file; everything below is behind
`#[cfg(feature = "server")]` in these modules unless noted. `#[server]`-fn bodies
call `db_from_state()` from `server_settings/mod.rs`, and the gateway handler uses
`crate::realtime` — neither belongs in a wire crate.

- **server_settings** (`mod.rs:27-63` re-exports `gateway`, `settings`, `channels`,
  `members`, `reads`, `pins`, `reactions`): the client's types all live in
  `gateway.rs` — `AttachmentInput` (:29), `StickerCopy` (:39), `MessageAttachment`
  (:51), `WsClientMsg` (:84), `next_frame_seq` (:124, a plain process-global
  `AtomicU64` — no server deps), `WsServerMsg` (:139). `gateway.rs:6-12` imports
  `crate::permissions::Permissions` and `crate::server_settings::db_from_state`
  but only under `cfg(feature = "server")`; the ungated frame types are serde +
  `std` only. `message_gateway` (:429, `#[server::channel]`) and the sibling
  files' services (members.rs `MemberInfo` :316 is ungated) stay. Moves as:
  `gateway.rs` split into `wire.rs` (types) + `gateway.rs` (handler).
- **permissions**: ungated top is `Permissions` (:36), `Target` (:147),
  `Overwrite` (:175), `Rank` (:184), pure `server_permissions`/`channel_permissions`
  /`refuse_outranked` (:205-260) and the `*Input` structs (:469-499) — serde only.
  Gated: `Db` import (:32), `Member` (:275), `ServerContext` (:292),
  `PermissionService` (:506), the four `#[server]` fns (:650-688), `grant` (:697).
  Moves verbatim up to the first gated block; server half stays and re-imports.
- **search**: ungated `Query` (:31), `Has` (:23), `parse_date` (:83), `parse`
  (:109), `SearchHit` (:199), `SearchResults` (:213); gated `Db`/`Permissions`
  imports (:15-17) and `SearchService` (:222). Moves verbatim to the first gate.
- **gifs**: ungated `PAGE_SIZE` (:26), `GifSearchInput` (:34), `Gif` (:43),
  `GifPage` (:54), `parse_giphy` (:63), `gif_message` (:106), `gif_body` (:113);
  gated `acting_user` (:24), `CACHE_SECS` (:30), `api_key`/cache (:142-163) and the
  `#[server] gif_search` (:167). Client needs the ungated half + `GifPage`.
- **voice**: ungated wire block is `CallTicket` (:62), `VoiceUser` (:77),
  `LeaveVoiceResult` (:114), `VoiceStateResult` (:155) — serde + `std` only;
  every gated import (:31-45: `Db`, `permissions`, `roles`, `session`, `realtime`,
  `server_settings::{next_frame_seq, WsServerMsg}`, `hmac`) and the ticket-issuing
  service (:418) stays. Clean split, no reordering needed.
- **custom_themes**: ungated consts (:15-22), `CustomTheme` (:25), the three input
  structs (:34-49), validators `name_ok`/`color_ok`/`palette_ok` (:57-70); gated
  `Db` (:12), `list`/`save`/`rename`/`remove` (:83-165), the four `#[server]` fns
  (:189-207). Moves verbatim to the first gate.
- **notification_settings**: ungated `MUTED_UNTIL_TURNED_OFF` (:15), `Scope` (:18),
  `Level` (:24), `NotificationSetting` (:55), `is_muted` (:63),
  `NotificationSettingsInput` (:74); gated `Db` + `permissions::{self, Permissions}`
  (:9-12) and `list`/`set` (:83-113), two `#[server]` fns (:157-164). Moves verbatim.
- **server_roles**: ungated consts (:32-34), `CustomRole` (:38 — its `permissions`
  field is `crate::permissions::Permissions`, :50, so it moves *after* permissions),
  `RolesSnapshot` (:56), input structs (:85-121), `MentionSeg` (:132),
  `segments` (:164), `validate_name` (:217), `validate_color` (:236); gated
  `Db` (:25), `permissions::{self, Member, Permissions, ServerContext}` (:27),
  `session` (:29), `RoleService` (:253), `load_snapshot`/`resolve_mentions`
  (:435-475), six `#[server]` fns. Moves verbatim after permissions.
- **auth**: ungated input/result structs (:42-90), `AVATAR_MAX_BYTES`/
  `avatar_is_valid_spec` (:109-111), `LoginInput` (:280), `LoginResult` (:291);
  gated `AuthService` (:100), `identity` provider imports (:269), and the
  `#[server]` fns (:226, 414, 433, 444). The `#[server]` stubs must stay in
  discord-server (the macro generates the client RPC there); only the structs move,
  with the stub fns' signatures re-imported.
- **profiles**: ungated consts and validators (:39-79), `ProfileFields` (:105),
  `UserProfile` (:112), input structs (:84-97); gated `Db`/`session` (:23-27),
  `ProfileService` (:145), four `#[server]` fns (:283-321). Moves verbatim.
- **invites**: ungated `Invite` (:140) and `RedeemResult` (:175); everything else
  (`UseLimit` :97, `CreateInviteInput` :118, `RedeemInviteInput` :133, the
  `From<InviteRow>` impl :158, service, five `#[server]` fns) is gated on
  `crate::db::InviteRow`/`crate::permissions`/`crate::roles` (:47-53). Two structs
  move; the rest stays.
- **link_previews**: `Embed` (:17), `MAX_LINKS` (:30), `ip_allowed` (:38),
  `extract_links` (:83), `PageMeta` (:117), `parse_html` (:126) are ungated and
  `std`-only (`std::net`, :13); the fetch/cache half imports `crate::db::Db` and
  `crate::rate_limit::RateLimiter` behind gates (:209-216, 572-618). `Embed` (the
  only client use) moves; the parsing helpers can follow or stay.
- **dms**: ungated `StartDmInput` (:68), `DmParticipant` (:76), consts (:89-91),
  `Dm` (:95), group-DM inputs (:114-129), `validate_group_name` (:137),
  `SendDmMessageInput` (:153); gated `Db`/`session` (:46-52), service and
  twelve `#[server]` fns. No cross-module imports in the ungated half. Moves verbatim.
- **server_emoji**: ungated consts (:15-17), `ServerEmoji` (:20), inputs (:29-48),
  `name_ok` (:53); gated `Db`/`permissions` (:9-12) and the service + four
  `#[server]` fns. Moves verbatim.
- **servers**: ungated `CreateServerInput` (:15), `ServerSummary` (:20),
  `ListChannelsInput` (:27), `ChannelSummary` (:32); gated `Db` (:11),
  `crate::roles::ChannelKind` (:44), `session` (:47), four `#[server]` fns.
  Moves verbatim.
- **stickers**: ungated consts (:17-21), `Sticker` (:24), inputs (:36-59),
  `name_ok`/`related_ok`/`description_ok` (:65-82); gated `Db`/`permissions`
  (:11-14) and four `#[server]` fns. Moves verbatim.
- **password_resets**: ungated `TOKEN_TTL_MS` (:19), `URL_PARAM` (:22),
  `ResetPasswordInput` (:26), `ResetPasswordResult` (:34); gated `Db`/`hash_password`
  (:14-15), `ResetService` (:42), `now_ms` (:124), one `#[server]` fn.
  Moves verbatim.
- **blocks**: ungated `BlockUserInput` (:48), `BlockedUser` (:54); gated
  `Db`/`session` (:38-42), `BlockService` (:68), six `#[server]` fns.
  Moves verbatim.
- **friends**: ungated `FriendUser` (:75), `FriendList` (:91), input/result structs
  (:99-128); gated `Db`/`session` (:50-56), `FriendService` (:139), nine
  `#[server]` fns. Moves verbatim.
- Not used by the client, stays put: `instance`, `role_rules`, `roles` (except as
  dependencies of the above), plus every gated service/`#[server]` surface.

Summary: every module the client imports already follows the house pattern — an
ungated serde wire block and a `#[cfg(feature = "server")]` service/endpoint block
(`discord-server/src/lib.rs:36-62` documents exactly this). Nothing needs
rusqlite/axum/tokio in the moved half; the only tokio/axum users
(`server_settings/reads.rs:160,379`, `server_settings/gateway.rs` handler) are
server-only.

## Proposed crate and move order

New crate `cassette-wire` (path `../cassette-wire` beside `discord-server`; a
standalone crate like `discord-server` is, with its own empty `[workspace]` table
and the registry pinned through the repo's `.cargo/config.toml`). Dependencies:
`serde` + `serde_json` at the same pins discord-server uses
(`discord-server/Cargo.toml:76-77`: serde 1.0.228, serde_json 1.0.150) — no `server`
SDK, no rusqlite, no tokio. It is wasm-clean by construction.

`discord-server` keeps compiling its server halves unchanged and re-exports:
`pub use cassette_wire::permissions;` etc. in `discord-server/src/lib.rs`, so every
existing `discord_server::X` path and every in-crate `mod tests` (26 files carry
`mod tests`; there is no `discord-server/tests/` directory) stays green without
edits. `discord-server` gains `cassette-wire = { path = "../cassette-wire" }`.
Order: smallest dependency-free modules first, one commit each; each commit =
move the ungated block into `cassette-wire`, re-export from discord-server, add the
module's `mod tests` if they test only moved logic, run the named checks.

1. **commit 1 — scaffolding**: create `cassette-wire` (lib.rs with `pub mod` list,
   Cargo.toml as above); add the dep to `discord-server/Cargo.toml`; switch
   `discord-clone/Cargo.toml:83` to also depend on it (keep `discord-server` for
   now). No module moves yet. Client files: none.
2. **commit 2 — `link_previews::Embed`** (5 uses, 1 file: `embeds.rs:5,41`;
   `app/message_view.rs`, `app/messages.rs` reach it via `crate::embeds`). Zero
   crate deps even in the gated half's neighbours; proves the re-export path.
3. **commit 3 — `password_resets`** (2 uses: `src/auth.rs:1010` for `URL_PARAM`,
   `backend/mod.rs:55` for `ResetPasswordResult`). Zero ungated crate deps.
4. **commit 4 — `blocks`**, then **commit 5 — `friends`** (2 and 1 uses;
   `blocks.rs`, `backend/mod.rs:45-46`). Zero ungated crate deps.
5. **commit 6 — `servers`** (3 uses: `servers.rs:10`, `app/rail.rs`,
   `backend/mod.rs:43`). Ungated half has no crate imports.
6. **commit 7 — `permissions`** (22 uses, 14 files — the largest pure-types win:
   `mentions.rs`, `channel_permissions.rs`, `roles_settings.rs`,
   `components/server_settings_panel.rs`, `app/sidebar.rs` ×3, `app/user_popups.rs`,
   `app/messages.rs`, `app/message_view.rs`, `app/reactions_ui.rs`,
   `app/composer.rs`, `backend/idea_chat/perms.rs`, `perms_map.rs`,
   `backend/mod.rs:72`). Ungated half imports only serde; move the bit consts,
   `Permissions`, `Target`, `Overwrite`, `Rank`, the pure fns and the `*Input`
   structs.
7. **commit 8 — `server_roles`** (9 uses, 5 files: `mentions.rs:13-14`,
   `app/message_view.rs:499`, `app/user_popups.rs:367`, `backend/idea_chat/roles.rs:13`,
   `backend/mod.rs:71`). Depends on `permissions::Permissions` in `CustomRole`
   (:50), so it must follow commit 7; its ungated `segments`/`validate_*` move too.
8. **commit 9 — `search`** (15 uses, 3 files: `app/search.rs:7`,
   `backend/idea_chat/impl_stubs.rs:12,211`, `backend/mod.rs:69`). Pure parser +
   result types; ungated imports are serde only.
9. **commit 10 — `gifs`** (15 uses, 7 files: `components/gif_picker.rs:16`,
   `components/reply_reference_strip.rs:94`, `live_dm_view.rs:794`,
   `app/message_view.rs` ×3, `app/composer.rs:596`, `backend/idea_chat/gifs.rs:11`,
   `backend/mod.rs:68`). Moves `Gif`, `GifPage`, `gif_body`, `gif_message`,
   `parse_giphy`; the `#[server] gif_search` and its key/cache stay.
10. **commit 11 — `custom_themes`** (11 uses, 6 files: `theme_editor.rs:14`,
    `theme_io.rs:10`, `notify.rs:206-208`, `settings_suite.rs:888`,
    `backend/idea_chat/themes.rs:12,139`, `backend/mod.rs:74`). Validators +
    `CustomTheme` + consts move.
11. **commit 12 — `notification_settings`** (10 uses, 4 files: `app/sidebar.rs:705,1775`,
    `notif_prefs.rs:9`, `notif_menu.rs`, `backend/mod.rs:57-63`). Includes
    `is_muted` + `MUTED_UNTIL_TURNED_OFF` the settings screens call directly.
12. **commit 13 — `server_emoji`** (4 uses, 4 files: `emoji_settings.rs:5`,
    `custom_emoji.rs:9`, `backend/idea_chat/emoji.rs:15,39`, `backend/mod.rs:66`).
13. **commit 14 — `stickers`** (2 uses: `sticker_settings.rs:7`,
    `backend/mod.rs:67`). Validators only.
14. **commit 15 — `voice`** (11 uses, 7 files: `components/voice_stage.rs:72,125`,
    `components/share_viewer.rs:79,107`, `app.rs:516`, `app/shell_state.rs:47`,
    `app/sidebar.rs:1066,1212,1218`, `backend/idea_chat/live.rs:17`,
    `backend/mod.rs:73`). The four ungated structs move; `CallTicket`'s provider
    service stays. (No LiveKit work — this moves type definitions only.)
15. **commit 16 — `profiles`** (7 uses, 5 files: `components/avatar_chip.rs`,
    `app.rs`, `profile_effects.rs:301`, `app/shell_state.rs`, `backend/mod.rs:56`).
16. **commit 17 — `invites`** (7 uses, 5 files: `components/invite_modal.rs:52`,
    `components/join_modal.rs:57`, `app.rs:1401,1445`, `app/shell_state.rs:42,145`,
    `backend/mod.rs:44`). Just `Invite` + `RedeemResult`.
17. **commit 18 — `dms`** (5 uses, 4 files: `dms.rs:7`, `group_dm.rs`,
    `backend/idea_chat/impl_dms.rs:10`, `backend/mod.rs:42`). Ungated structs +
    `validate_group_name` + `MAX_GROUP_MEMBERS`.
18. **commit 19 — `auth` structs** (8 mentions, 2 of them doc-comments:
    `src/auth.rs:37`, `src/identity.rs:5`; real use is `identity.rs:124`
    `LoginResult` and `backend/mod.rs:47-54`). Move the input/result structs;
    leave the `#[server]` stubs in discord-server re-pointed at the moved types
    (their signatures name `LoginInput`/`LoginResult`, which the re-export keeps
    resolving).
19. **commit 20 — `server_settings` gateway types** (43 uses, 15 files — the
    biggest, done last once every dependency it names has moved): split
    `gateway.rs` into `wire.rs` (`AttachmentInput`, `StickerCopy`,
    `MessageAttachment`, `WsClientMsg`, `WsServerMsg`, `next_frame_seq`) and the
    `#[server::channel]` handler; re-export both from `server_settings/mod.rs:50`.
    Client files: `backend/idea_chat/live.rs:16`, `backend/mod.rs:27-41`,
    `backend/mod.rs:363-405` (`Gateway::Cassette` uses `WsClientMsg`),
    `app/gateway_effects.rs`, `app/shell_state.rs`, `app/messages.rs`,
    `app/composer.rs`, `pins.rs:13`, `servers.rs:9`, `sticker_msgs.rs:12`,
    `mentions.rs`, `live_dm_view.rs`, `app.rs`, `app/message_view.rs`, `lib.rs`.
    `MemberInfo`/`MemberResult`/`UnreadCount`/`PinnedMessage` (members.rs:316,
    reads.rs, pins.rs:207) are ungated and move with it, or in a follow-up commit.
20. **commit 21 — flip the client's imports and add the ban**: point every
    `discord_server::` path in `discord-clone/src` at `cassette_wire::` (mechanical;
    `backend/mod.rs` is the single choke point for ~30 of them), drop the
    `discord-server` dependency from `discord-clone/Cargo.toml:83`, and extend
    `tools/check-backend-boundary.sh` with a grep that fails on
    `discord_server::` anywhere under `discord-clone/src`.

Checks after every commit (AGENTS.md): `(cd discord-server && cargo check --features
server && cargo test --features server)`, `(cd discord-clone && cargo check &&
cargo test)`, `idealyst lint discord-clone`, `sh tools/check-backend-boundary.sh`.

## Risks

1. **Serde attributes ARE the wire format.** `WsServerMsg`'s `#[serde(default)]`
   fields and its `seq` field exist so older clients keep parsing new frames
   (`discord-server/src/server_settings/gateway.rs:139-405`, documented at :116-123);
   `CustomRole.hoist` (`server_roles.rs:45-47`) and `SearchResults`/`SearchHit`
   (`search.rs:199-220`) ride the same rule. The move must be verbatim — doc
   comments may go, attribute lines may not — and a diff of the derive/serde lines
   before vs after each move is the check.
2. **The wasm build must never link SQLite.** `permissions.rs:32`,
   `server_roles.rs:25`, `gifs.rs:24` etc. gate `crate::db`/`crate::session`
   behind `cfg(feature = "server")`; if a move accidentally drags a gated import
   out with its module, `discord-clone`'s wasm check (`cargo check
   --target wasm32-unknown-unknown`, run via the AGENTS.md checks) is the tripwire,
   and rusqlite in `cassette-wire/Cargo.toml` would fail that immediately.
3. **In-crate tests, not `discord-server/tests/`.** There is no `discord-server/tests`
   directory; 26 source files carry `mod tests` that name moved types via
   `super::*` (e.g. `gifs.rs:218`, `server_roles.rs` tests use `rusqlite::params!`
   at :316). Tests of moved *pure* logic move with the code; tests of the gated
   service halves stay and must reach the moved types through the re-export —
   verified by `cargo test --features server` staying green after every commit.
4. **Feature unification across the two crates.** `discord-clone` depends on
   `discord-server` with `default-features = false` (`discord-clone/Cargo.toml:83`)
   while the server bin uses `--features server` (`discord-server/Cargo.toml:45`);
   a `cassette-wire` that accidentally re-enables `server` SDK features, or a
   second `serde` pin, would fork trait instances (the repo already pins serde
   "at the SAME pin" for exactly this reason, `discord-clone/Cargo.toml:168-170`).
   `cassette-wire` must carry no `server` feature of its own and match the pins.
5. **`#[server]` stubs must stay where the macro generates them.** The client's
   RPC stubs are generated by the `server` SDK inside discord-server
   (`permissions.rs:650-688`, `auth.rs:226-458`); if a struct moves but its stub's
   signature still names the old path, codegen breaks only in the *server* build.
   Move structs first, re-point stub signatures in the same commit, and let
   `cargo check --features server` in discord-server gate it.

Single module to move first: **`link_previews::Embed`** — five client uses in one
file (`embeds.rs:5`), zero crate dependencies in either half, and it exercises the
whole scaffolding (new crate, re-export, import flip) with the smallest blast radius.
