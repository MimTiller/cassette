# Architecture

How Cassette fits together. Read this before changing anything that crosses
the client/server line. House rules for making changes are in
[AGENTS.md](AGENTS.md).

## The big picture

```
 the app (WASM / Android)                        idea-chat server (native)
┌──────────────────────────┐   POST /_srv/<fn>   ┌───────────────────────────────┐
│ discord-clone            │ ──────────────────▶ │ idea-chat's /_srv verbs:      │
│  app_shell + sections    │ ◀────────────────── │ accounts, messages, roles,    │
│  backend seam            │      JSON reply     │ presence, uploads, invites    │
│  signals (ShellState)    │                     │                               │
│                          │                     │                               │
│  gateway_effects  ◀──────┼──── WebSocket ──────┼── /_srv/_ws/live: reducer     │
└──────────────────────────┘   reducer frames    └───────────────────────────────┘
```

- **The client reaches its backend only through one seam**
  (`discord-clone/src/backend/`): a trait per area, one implementation
  (`IdeaChatBackend`, in `backend/idea_chat/`) that speaks idea-chat's routes,
  and the realtime handle whose frames the UI watches.
  `sh tools/check-backend-boundary.sh` enforces it: UI files outside `backend/`
  never call a `#[server]` function or open the socket.
- **Chat is not end-to-end encrypted; calls are.** The idea-chat server stores
  readable messages — whoever runs the server can read them, which is a
  deliberate choice. Voice and video ride idea-chat's QUIC/WebTransport relay
  encrypted end to end (SFrame, signed grants), which forwards datagrams it
  cannot read.
- **The standalone server (`discord-server/`) is the legacy path.** The app no
  longer talks to it at runtime; it stays in the repo for the wire types the
  client still imports, and the pre-move backend is tagged
  `standalone-server-2026-11-05` for history. Its own instance settings still
  carry a `CHAT_BACKEND` switch (`rwnd` by default,
  `discord-server/src/instance.rs`), but nothing in the client reads it — the
  seam is fixed to idea-chat.
- **One source for the wire types:** `discord-clone` still depends on
  `discord-server` without the `server` feature, and imports its wire
  vocabulary — the `WsServerMsg` frames, the auth, server and permission
  shapes. The idea-chat implementation folds its reducer's events into those
  same `WsServerMsg` frames, so the frame watcher in `gateway_effects.rs`
  speaks one frame language. That dependency goes away with the legacy server.

## Server (`discord-server`) — the legacy path

The client does not talk to this server at runtime any more (the section above).
It stays in the repo because the client still imports its wire types, and it
still compiles and tests as a self-contained backend. What follows describes
what is in `discord-server/`, not what the app connects to.

### Layers

Each feature module (`auth`, `servers`, `server_settings`, `server_roles`,
`dms`, `friends`, `blocks`, `invites`, `profiles`, `media`, `gifs`) follows
the same three layers:

1. **`#[server]` functions.** These are thin. They get the database with
   `db_from_state()`, the caller with `crate::session::acting_user()`, call
   the service, and broadcast any change. They return
   `Result<T, ServerError>`; a refusal is `ServerError::failed("message")`,
   and the client shows that message to the user verbatim.
2. **A service** (`RoleService`, `InviteService`, …). This holds the rules:
   every permission check happens here, in plain Rust that takes `caller: i64`.
   That makes it unit-testable without HTTP.
3. **`db::Db`** (`src/db/mod.rs`). These are typed queries over one SQLite
   connection behind a mutex. Some newer modules (`server_roles`) keep their
   SQL in the module itself and take the connection with `db.lock()`.

Everything behind `#[cfg(feature = "server")]` is compiled only into the
server, so the WASM client never links SQLite.

### Permissions

`src/permissions.rs` is Discord's model:

- **Permission bits** (`Permissions::VIEW_CHANNEL`, `KICK_MEMBERS`, …). Each
  server stores what @everyone may do (`servers.everyone_permissions`), and
  each named role (`server_roles.rs`) adds its own set. The owner, and
  anyone holding `ADMINISTRATOR`, has everything.
- **Channel overwrites** (`channel_overwrites`) allow or deny bits per
  channel for @everyone, a role or one member. A channel inherits its
  category's. A private channel denies `VIEW_CHANNEL` to @everyone; without
  it a channel is invisible, and every other bit in it is off.
- **Rank.** A member's highest role position. Managing a role, or kicking,
  banning or timing out a member, needs a strictly higher rank.

Services load a server once with `ServerContext::load` (or the
`member_in` / `for_channel` helpers) and check `perms.contains(..)`. Anything
that shows or sends a channel's messages must use the channel's permissions,
not the server's: history, broadcasts (`realtime::channel_audience`),
mentions, unread counts and the channel list all filter on `VIEW_CHANNEL`.
The `server_memberships.role` column is a membership label ('owner', 'admin',
'moderator', 'member') used for ordering and membership checks; ownership for
permissions comes from `servers.owner_id`.

### Database and migrations

- The schema lives entirely in `discord-server/migrations/NNNN_name.sql`.
  Files run once each, in filename order, at startup, and are recorded so
  they never re-run.
- Foreign keys are on. Membership-owned rows clean themselves up through
  `ON DELETE CASCADE` or triggers (for example `member_roles_on_leave`).
- Timestamps are UTC epoch milliseconds (`INTEGER`).
- Never edit a migration that has shipped; add a new one.

### Realtime

`src/realtime/` runs the gateway. Each connected browser is registered in
`hub()` under its user id.

- **Client to server:** `WsClientMsg` covers sending a message, typing,
  asking for history, and so on.
- **Server to client:** `WsServerMsg` covers new, edited and deleted
  messages, reactions, presence, `RolesChanged`, and so on. Both enums live
  in `server_settings/gateway.rs`.
- **Sending a frame:**
  `hub().publish(&audience, &WsServerMsg::X { .. })`, where the audience is
  usually `server_audience(db, server_id)` or a DM's two members.
- **When to broadcast:** a `#[server]` function that changes data other
  people can see should publish a frame, so open clients update without
  polling.

### Sessions and security

`session.rs` verifies the signed `v2.` token, from the cookie or a bearer
header, and checks it against `users.token_version` for revocation.
`rate_limit.rs` throttles logins, sign-ups and invites. Details are in
[discord-clone/README.md](discord-clone/README.md).

### Media

`media.rs` stores uploads by content hash under `MEDIA_DIR` (default
`media/` next to the database) and serves them at `/media/<sha256>.<ext>`. The
database stores only the path.

## Client (`discord-clone`)

### Startup

`app()` (in `src/app.rs`):
1. Installs the theme (a saved custom choice, else the saved theme + accent).
2. Points the backend seam at its base URL (`auth::configure_server`) and
   seeds the idea-chat schema config; from there the seam is fixed to idea-chat.
3. Restores a saved session.
4. Shows `login_screen` until `authed` is true.
5. Then builds `app_shell`.

### `app_shell` and its sections

`app_shell` declares the app's shared state, which is signals plus a few
`Rc<RefCell<…>>` buffers. It gathers them into one `ShellState`
(`src/app/shell_state.rs`) and hands that to section builders in `src/app/`:

| Section | File | Owns |
|---|---|---|
| Start | `start.rs` | Where the app opens, and where it goes when the open server or channel is gone |
| Gateway | `gateway_effects.rs` | Applying incoming `WsServerMsg` frames to state |
| Server rail | `rail.rs` | The left column of server icons |
| Channel sidebar | `sidebar.rs`, `channel_list.rs`, `user_panel.rs` | The server menu, categories and channels, the panel of the signed-in user |
| Unread | `unread.rs` | Which channels still carry unread messages or mentions, and the one path that clears them (`mark_read`, shared by the channel and server "Mark As Read" items) |
| Messages | `messages.rs`, `message_view.rs`, `message_editor.rs`, `pages.rs` | Header, message list, one message row, changing a message, which pages of the history are here |
| Search | `search.rs`, `jump.rs`, `pinned.rs` | The header search box, jumping to a message, the pinned ones |
| Composer | `composer.rs`, `message_box.rs`, `completions.rs`, `drafts.rs`, `outbox.rs`, `typing.rs` | The input that channels and DMs share, what it completes, half-written messages, the ones on their way, who is typing |
| Direct messages | `directs.rs`, `dm_history.rs`, `friend_picker.rs` | The list of conversations, the open one or the friends page, picking people for a group |
| Calls | `voice_call.rs`, `voice_people.rs`, `voice_strip.rs`, `share_dialog.rs` | Joining and leaving, who is in a call, the strip over the user panel, sharing a screen |
| Members | `member_list.rs` | The people of the open server or group |
| Dialogs | `modals.rs` | Create/join server, channel dialogs, Server Settings |
| Full-screen overlays | `overlays.rs` | User Settings |
| Popups | `popups.rs`, `user_popups.rs` | Menus, profile cards, Escape handling; the one-at-a-time and click-outside behaviour |
| Responsive layout | `mobile.rs`, `layout.rs` | The compact/tablet/expanded classes and the phone one-pane layout; Android's Back button and gesture go back inside the app (`install_back`), not out of it |

Each builder starts with `let ShellState { a, b, .. } = s.clone();` and
returns a `XParts` struct of elements, which `app_shell` places into the
layout.

**Adding shared state:**
1. Declare the signal in `app_shell`.
2. Add a field to `ShellState`.
3. Add the `x: x.clone()` line where `ShellState` is built.

### Feature modules

Logic that isn't a screen section lives in `src/*.rs`:
- `auth` (session storage), `identity` (the pluggable sign-in seam)
- `servers`, `dms`, `friends_view`, `blocks`, `pins`, `reactions`, `invite`,
  `moderation` (client-side fronts that route every call through the backend
  seam, `crate::backend`)
- `notify` (in-app toasts and browser notifications)
- `mentions` (the active server's members and roles, for mention rendering)
- `theme`, `theme_editor`, `theme_io`
- `errors`
- `android_ui` (the Android-only system-bar tint), `open_url` (the one entry
  point every link tap goes through)

Reusable widgets live in `src/components/`.

### UI idioms (idealyst)

- **`ui! { … }`** builds elements. **`signal(x)`** makes reactive state.
  `Signal` is `Copy`, so `move` closures each capture their own copy.
- **`switch(key_fn, render_fn)`** rebuilds a subtree whenever the key changes.
  Anything the subtree depends on must be part of the key.
- **Dialogs and full-screen pages are in the page only while they are open**
  (`components/dialog.rs`), so each one starts fresh. A reply that may come
  after one was closed is anchored on `crate::app::shell_alive()` and asks a
  signal `is_alive()` before it writes to it.
- **Server calls from UI** run in `runtime_core::spawn_then_in(&alive, …)`:
  the call goes in the future and every signal write in the callback, which is
  skipped if its scope has gone. `spawn_async` is deprecated (and `idealyst lint`
  flags the unsafe form); use `spawn_detached` only for fire-and-forget work
  that writes no signals.
- **Errors:** show failures with `crate::errors::friendly(&e)`.

### Theme

`src/theme.rs` defines 30 colour roles (`BG_PRIMARY`, `TEXT_MUTED`,
`ACCENT`, …) and eleven palettes (Dark, Light, Dark Purple, Sunset, Miami,
Memphis, Bubblegum, Game Boy, Windows 95, VHS, Blockbuster) over those roles.

- **Themed colours:** `col(theme::ROLE)`, which follows the active theme.
- **Icon colours:** `theme::live(theme::ROLE)`.
- **Data colours** (a role's colour, a swatch): `theme::fixed("#hex")`.

## Testing

- **Server:** `cargo test --features server` in `discord-server/`. This runs
  unit tests on services and pure functions, `db_tests` against a
  temporary database, and a real WebSocket round-trip against a booted
  router.
- **Client:** `cargo test --lib` in `discord-clone/`, which covers pure logic
  only. The end-to-end robot suite (`discord-clone/tests/robot/`) runs
  separately against a live idea-chat server — `idealyst test --web
  discord-clone`, or `sh /root/bin/robot-test` on this host (see AGENTS.md).
- **UI:** checked in a real browser against a dev server (see AGENTS.md).

## Running it

See the [README](README.md#press-play-getting-started). The live instance runs
`idealyst dev` under systemd.
