<p align="center">
  <img src="discord-clone/icons/sunset.svg" width="112" alt="RWND logo: a black cassette tape with an orange label">
</p>

# RWND

**Be kind, rewind.** Discord, but it lives on your own box.

RWND (once called Cassette) is a group chat you host yourself. If you've used
Discord you already know your way around: servers down the left, channels next
to them, the conversation in the middle, and everyone who's online on the right.
The difference is where it runs. It talks only to an idea-chat server — one
process and one database — on a machine you own, and the only admin is you.

It's Rust from end to end. The browser client is compiled to WebAssembly with
the [idealyst](https://github.com/IdealystIO/idealyst-native) UI framework, so
there's no JavaScript framework underneath. Client and server share their types
and talk through plain Rust function calls, which means there's no REST API for
the two sides to drift apart on. Anything live, like new messages, typing and
who's online, comes in over a WebSocket.

<p align="center">
  <img src="docs/screenshot.png" width="900" alt="RWND in its default dark theme: a server called Late Night Rentals with channels general, new-releases, be-kind-rewind and a back-room voice channel, a conversation in #general about restocked new releases and movie night with bold, italic and inline-code text and a reaction, and four members online on the right">
</p>

## Coming Attractions: where it's heading

It was called Cassette; it's now **RWND** ([rwnd.chat](https://rwnd.chat)), and
it's becoming the front end for [idea-chat](https://github.com/IdealystIO/idea-chat),
a chat and calling backend built on the same idealyst framework.

- **idea-chat brings the backend:** accounts, spaces, channels and messages over
  one live connection. Chat itself is not end-to-end encrypted — whoever runs
  the server can read the messages, which is a deliberate choice. Voice and
  video are: they ride idea-chat's relay end-to-end encrypted, which forwards
  media it can't read.
- **RWND brings the app people use:** the screens, the settings, the theming and
  the robot test suite. Every screen already talks to one backend interface
  (`discord-clone/src/backend`), so moving from this repo's own server to
  idea-chat was a matter of filling in the other side of that interface. That
  move is done.
- **The app speaks only to an idea-chat server.** The client's backend is the
  upstream [idea-chat](https://github.com/IdealystIO/idea-chat) project. The old
  standalone server lives only in the git tag
  [`standalone-server-2026-11-05`](../../tree/standalone-server-2026-11-05)
  for history.

**Platforms:** the web app, an installable web app (PWA — manifest and service
worker, so it installs like a desktop app), and a native Android app (see
[`docs/ANDROID.md`](docs/ANDROID.md)). iOS is parked; Linux and Windows desktop
apps are being planned.

## Track Listing: what it does

**Side A: talking**
- Messages land the moment they're sent, and you can see when someone's typing.
  Edit them, delete them, reply to them, react to them, pin the good ones
- Markdown, image uploads, an emoji picker, a GIF picker (bring your own Giphy
  key) and stickers
- Your server's own custom emoji (PNG, JPEG, GIF or WebP), used as `:name:` in
  messages and reactions. Rename one and every old message picks up the new name
- Paste a link and a preview card shows up with the page's title, blurb and image
- `@someone`, `@role`, `@everyone` and `@here`, with autocomplete. Messages that
  mention you light up
- Search a server's whole history and jump straight to the hit
- Come back to a busy channel and a "new messages since…" bar takes you to where
  you left off

**Side B: running a server**
- Start one, share an invite link, and people are in
- Text and voice channels, sorted into categories you can fold away
- Roles with colours and 16 separate permissions, plus per-channel overrides
- Private channels, hidden from everyone you haven't let in
- Kick, ban and time out. You can only do that to people ranked below you, so
  moderators can't gang up on the owner

**Bonus tracks: you**
- A display name, avatar and "about me", plus free avatar decorations (cat ears,
  cassette reels, a halo and more) and animated profile card effects
- Online, Idle, Do Not Disturb or Invisible
- Friends, DMs and group DMs, plus a block button for when you need it
- Browser notifications you control per server and per channel: everything,
  only @mentions, or nothing, or mute for 15 minutes, a day, or until you say so
- Themes straight off the shelf: **Sunset, Miami, Memphis, Bubblegum, Game Boy,
  Windows 95, VHS and Blockbuster**, plus plain Dark, Light and Dark Purple. Pick
  one and RWND offers the matching cassette as its app icon
- Keyboard shortcuts. Press `?` to see them

**Voice and video: the B-side, still being mixed**
- Join a voice channel and you can talk and hear everyone in it, see who's
  speaking, mute your mic, and deafen (which only silences things on your end;
  nobody else is affected)
- Turn your camera on, or share your screen with its sound, and everyone in the
  channel gets a live video tile. Screen share asks for a resolution (720p or
  1080p) and a frame rate (15, 30 or 60 fps) before it starts
- All of it goes through one call-provider interface (`backend/call_media.rs`),
  and the provider is idea-chat's encrypted relay. Voice is still off by
  default until an admin turns it on, and voice channels say so
- Noise suppression lives in Settings > Voice & Video: DeepFilterNet (a neural
  model) by default, or the browser's own suppressor, or off

## Liner Notes: what's inside

| Path | What it is |
|---|---|
| [`discord-clone/`](discord-clone) | The client: every screen, style and bit of client state. Compiles to WASM. |
| [`discord-server/`](discord-server) | Legacy, being removed: the old standalone backend. Kept for now only for the shared types the client still imports. |
| [`discord-server/migrations/`](discord-server/migrations) | Legacy: the old standalone server's database schema, kept for history. |
| [`deploy/`](deploy) | A one-command installer and templates for running RWND as a service. |
| [`docs/`](docs) | The self-hosting guide and the idea-chat wire notes. |

The client still pulls `discord-server` for the shared types; that dependency
goes away with the legacy server. Each `#[server]`
function is written once: in the client build it turns into a typed network
call, and in the server build it's the real handler. In production a single
binary serves the API and the client on one port.

[ARCHITECTURE.md](ARCHITECTURE.md) has the full tour. If you're about to change
something, read [AGENTS.md](AGENTS.md) first. It's the house rules, for people
and AI agents alike.

## Press Play: getting started

### What's in the box (prerequisites)

1. **Rust** (stable) via [rustup](https://rustup.rs/), with the WASM target:
   `rustup target add wasm32-unknown-unknown`
2. The **idealyst CLI 2.0** or newer. See the
   [idealyst README](https://github.com/IdealystIO/idealyst-native#installing-the-cli).
3. **`wasm-bindgen-cli` 0.2.122**, to match the version pinned in
   `discord-clone/Cargo.toml`:
   `cargo install wasm-bindgen-cli --version 0.2.122`

The framework crates (idealyst 9.x) come from the idealyst registry, which is
already configured in [`.cargo/config.toml`](.cargo/config.toml). SQLite is
compiled in (`rusqlite` with `bundled`), so there's no database to install.

### Hit play (run it locally)

From the repository root:

```bash
idealyst dev --web --local discord-clone
```

This serves the app on a free port with hot reload. Sign up to create the
first account, then create a server.

Useful options: `--port <n>` changes the port, and `HOST=0.0.0.0` makes it
reachable from other machines on your network.

### Dub a master copy (production build)

```bash
cd discord-clone
idealyst build --web --release
```

### Put it on the shelf (self-hosting)

[`deploy/install.sh`](deploy/README.md) is legacy: it installed the old
standalone server as a per-user `systemd` service. [`docs/self-hosting.md`](docs/self-hosting.md)
covers HTTPS, reverse proxies and tunnels. Voice and video go through the
idea-chat relay.

## DIP Switches: configuration

All settings are read by the server:

| Setting | Purpose |
|---|---|
| `DISCORD_DB` | Path to the SQLite database. Default: `./discord.db`. |
| `MEDIA_DIR` | Where uploaded images are stored. Default: `media/` next to the database. |
| `DISCORD_SESSION_SECRET` | Hex key for signing session tokens. If unset, a random one is created in `<db>.session-secret` (mode 0600) and reused. |
| `PUBLIC_URL` | The address people use to reach the site, e.g. `https://chat.example.com`. Password reset links start with it. Default: `http://localhost:<PORT>`. |
| `TRUSTED_PROXIES` | Comma-separated IP addresses of reverse proxies in front of the server, e.g. `127.0.0.1,::1` for Caddy on the same host. Requests from them are attributed to the client named in `X-Forwarded-For`, so per-IP rate limits still apply. Leave unset when the server is reached directly. |
| `INSTANCE_ADMINS` | Comma-separated usernames who run this instance (its instance-wide settings). |
| `CALL_PROVIDER` | Voice and video. Unset (the default) means voice is off; set it to `idea-chat` to use the relay. See [`docs/self-hosting.md`](docs/self-hosting.md). |
| `GIPHY_API_KEY` | Enables GIF search. Alternatively, put the key in a `giphy.key` file next to the database. |
| `CHAT_BACKEND` | Which chat backend to use. Default: `rwnd` (this repo's own server). |
| `IDEA_CHAT_URL` | The address of the idea-chat server, when `CHAT_BACKEND=idea-chat`. |
| `IDEA_CHAT_RELAY_URL` / `_CERT_HASH` / `_SECRET` | The idea-chat call relay's address, certificate hash and shared secret. Provisional names — see [`docs/self-hosting.md`](docs/self-hosting.md). |
| `DISCORD_ALLOW_USER_ID_HEADER=1` | Accepts the legacy `x-user-id` header. Only for local test tooling; never enable it in production. |

The database, session secret, media folder and `giphy.key` are all gitignored.

## Lost Your Password? (the reset link)

This describes the standalone server (the "legacy" server under
`discord-server/`), not an idea-chat deployment.

There's no email, so whoever runs the server makes a reset link and passes it
on. With the same settings as the running server:

```bash
server reset-link <username>
```

It prints a link that works once, for 24 hours. Opening it shows a form for
choosing a new password; using it logs the account out everywhere and lifts any
failed-login lockout. Making a new link cancels the previous one.

## Copy Protection: security

This describes the standalone server (the "legacy" server under
`discord-server/`), not an idea-chat deployment.

It's your server, so it should be hard to break into.

- Passwords are hashed with PBKDF2-HMAC-SHA256 at 600,000 iterations.
- You stay logged in with a signed token kept in an httpOnly cookie, good for
  12 hours. Changing your password or hitting "Log out of all devices" kills
  every session at once.
- Logins, sign-ups and invite links are rate-limited, and an account locks for a
  bit after too many wrong passwords.
- The server checks every permission itself and never takes the client's word
  for it.
- Link previews won't fetch anything on your own network, so nobody can post a
  link that gets the server to go poking at your router.

The token format, revocation and the exact throttling limits are in
[`discord-clone/README.md`](discord-clone/README.md).

## Quality Control: tests

```bash
cd discord-server && cargo test --features server   # legacy standalone server: data layer, permissions, gateway round-trip
cd discord-clone && cargo test --lib                # client logic
idealyst test --web discord-clone                   # end-to-end robot suite in a real browser
```

The robot suite (`discord-clone/tests/robot/`) drives the app the way a person
does, with several real browsers signed in as different people for anything
involving more than one user. Voice tests that need a live call provider skip
themselves unless one is configured. [`e2e/README.md`](e2e/README.md) explains
how to run it.

GitHub Actions runs the unit tests and a compile of the browser build on every
push to main and every pull request (`.github/workflows/ci.yml`).

## The Fine Print: license

MIT or Apache-2.0, whichever you prefer. Both are declared in each crate's
`Cargo.toml`.
