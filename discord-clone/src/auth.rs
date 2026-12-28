//! Client-side auth wrapper.
//!
//! Thin front-end for the backend's `#[server] fn login`
//! ([`discord_server::auth::login`]). This crate is the client half of the
//! full-stack pair: it depends on `discord-server` with default features, so
//! `login` here is the codegen'd RPC *stub* — calling it `.await`s the same
//! typed transport every other `#[server]` fn in this codebase uses. There is
//! no manual HTTP in this crate; the stub + `server` SDK's transport do the
//! work.
//!
//! The wrapper flattens the backend's `Result<LoginResult, ServerError>` into
//! the numeric user id on success or a human-readable message on failure, so
//! the login UI ([`app/login_screen.rs`]) can work with a plain
//! `Result<i64, String>`. On success it also records the signed session token
//! process-wide ([`CURRENT_TOKEN`]) so every subsequent call authenticates as
//! `Authorization: Bearer <token>`.

/// Set (or clear) the SIGNED-IN account's avatar on the backend. `avatar` is
/// `None` to clear, or a `data:image/{png,jpeg,webp,gif};base64,` URL to set;
/// the backend validates the prefix and size and its rejection comes back as
/// the `Err` string. Self-only: the acting user is the bearer token.
pub async fn update_avatar(avatar: Option<String>) -> Result<(), String> {
    crate::backend::set_avatar(avatar).await.map(|_| ())
}

// Sign-in (`login`), sign-up, password change/reset and logout live in
// `crate::identity` — the `AuthProvider` seam calls this module's session
// storage (`save_session`/`load_session`) and writes the process-wide
// holders below when a provider hands back a signed-in identity.

/// Give the signed-in account a new username and answer it, or say why the
/// server refuses it (somebody has it, or it holds something it may not).
pub async fn rename_handle(new_username: &str) -> Result<String, String> {
    crate::backend::change_username(new_username.to_string()).await.map(|renamed| renamed.username)
}

/// The signed-in account is called `username` from now on, also when the app is
/// started again.
pub(crate) fn set_username(username: &str) {
    *CURRENT_USERNAME.lock().unwrap_or_else(|p| p.into_inner()) = username.to_string();
    let _ = store().set_now(&host_key(ID_USERNAME_KEY, &current_host()), username);
    crate::mentions::people_changed();
}

/// The signed-in account goes on with the session `token`, also when the app is
/// started again. (A browser has none: its session is a cookie.)
pub(crate) fn set_token(token: &str) {
    *CURRENT_TOKEN.lock().unwrap_or_else(|p| p.into_inner()) = token.to_string();
    store_token(&current_host(), token);
}

/// Keep the session token for `host` in the device's store for secrets.
fn store_token(_host: &str, _token: &str) {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = credentials::platform_credentials(CREDS_NS).set(&host_key(TOKEN_CRED_KEY, _host), _token);
    }
}

/// Keep under `to` what is stored under `from`.
pub(crate) fn move_stored(from: &str, to: &str) {
    if let Some(value) = store().get_now(from).ok().flatten() {
        let _ = store().set_now(to, &value);
        let _ = store().remove_now(from);
    }
}

/// The signed-in account's numeric id, kept process-wide so it outlives the
/// login screen (which unmounts the moment `authed` flips). `0` means "not
/// logged in" — the sentinel the store starts at. It still rides the realtime
/// gateway's connect URL as a query arg, while the actual auth credential
/// threaded on backend calls is the signed session token in [`CURRENT_TOKEN`].
pub(crate) static CURRENT_USER_ID: std::sync::atomic::AtomicI64 =
    std::sync::atomic::AtomicI64::new(0);

/// The signed, expiring session token issued by [`login`], kept process-wide
/// so it outlives the login screen. The credential provider reads it on every
/// outgoing call and sends it as `Authorization: Bearer <token>`. Empty means
/// "not logged in" — the sentinel the holder starts at.
pub(crate) static CURRENT_TOKEN: std::sync::Mutex<String> =
    std::sync::Mutex::new(String::new());

/// The signed-in account's username, kept process-wide so it outlives the
/// login screen. The profile strip reads it to label the signed-in identity
/// with the real name (the strip's own name).
/// Empty means "not logged in" (guest mode) — the sentinel the holder starts
/// at. Written by [`login`] (which signup also routes through) and by
/// [`set_username`], and restored from the persisted session on a page refresh
/// (see [`save_session`] / [`load_session`]).
pub(crate) static CURRENT_USERNAME: std::sync::Mutex<String> =
    std::sync::Mutex::new(String::new());

/// The backend host the current session belongs to — the base URL
/// `configure_server` pointed the RPC stubs at. The persisted session is a
/// map keyed by this, and `current_token`/`current_username` (which read the
/// process-wide holders) answer for the CURRENT host's entry. Today one host
/// is in play; a future multi-host client holds one entry per host.
pub(crate) static CURRENT_HOST: std::sync::Mutex<String> =
    std::sync::Mutex::new(String::new());

/// The backend host in effect (the base URL `configure_server` installed), or
/// an empty string before startup wired it up.
pub(crate) fn current_host() -> String {
    CURRENT_HOST.lock().map(|h| h.clone()).unwrap_or_else(|p| p.into_inner().clone())
}

/// The current session token, or an empty string when not logged in.
pub(crate) fn current_token() -> String {
    CURRENT_TOKEN.lock().map(|t| t.clone()).unwrap_or_default()
}

/// The signed-in account's username, or an empty string when not logged in
/// (guest mode). The profile strip shows no name for an empty value.
pub(crate) fn current_username() -> String {
    CURRENT_USERNAME.lock().map(|u| u.clone()).unwrap_or_default()
}

// --- the people registry (client-side, keyed by username) -------------------
//
// How everyone the client has heard of looks: their picture, their display name
// and the avatar decoration they wear. Every avatar and name on screen is drawn
// from here, by the username the surface already has (usernames are unique).
//
// The live connection is what fills it: each snapshot, and each event that
// describes a person, is recorded as it lands (`backend::idea_chat::live`). The
// sign-in answer, the saved session and your own settings write your own entry,
// which has to show before the next event comes back.
//
// A write that changes something says so (`mentions::people_changed`), and what
// is on screen follows, whether the row or the person arrived first.

/// How one person looks.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Person {
    /// Their picture's URL; without one, surfaces draw their initial.
    pub(crate) avatar: Option<String>,
    /// Their display name, when it isn't just their username.
    pub(crate) display_name: Option<String>,
    /// The catalog id of the avatar decoration they wear.
    pub(crate) decoration: Option<String>,
}

static PEOPLE: std::sync::Mutex<std::collections::BTreeMap<String, Person>> =
    std::sync::Mutex::new(std::collections::BTreeMap::new());

fn people() -> std::sync::MutexGuard<'static, std::collections::BTreeMap<String, Person>> {
    PEOPLE.lock().unwrap_or_else(|p| p.into_inner())
}

/// Record everyone in `described` (username, looks), then redraw once if any of
/// it was news.
pub(crate) fn remember_people(described: impl IntoIterator<Item = (String, Person)>) {
    let (mut changed, mut renamed) = (false, false);
    {
        let mut known = people();
        for (username, person) in described {
            if username.is_empty() {
                continue;
            }
            let entry = known.entry(username).or_default();
            if *entry != person {
                changed = true;
                renamed |= entry.display_name != person.display_name;
                *entry = person;
            }
        }
    }
    // The registry is unlocked by now: a redraw reads it.
    if changed {
        crate::mentions::people_changed();
    }
    if renamed {
        crate::mentions::names_changed();
    }
}

/// Change one thing about `username`, leaving the rest as it was.
fn update_person(username: &str, change: impl FnOnce(&mut Person)) {
    let mut person = people().get(username).cloned().unwrap_or_default();
    change(&mut person);
    remember_people([(username.to_string(), person)]);
}

/// Record a user's avatar, or erase it with `None`.
pub(crate) fn remember_avatar(username: &str, avatar_url: Option<String>) {
    update_person(username, |p| p.avatar = avatar_url);
}

/// Record `username`'s display name, or forget it with `None`.
pub(crate) fn remember_display_name(username: &str, display_name: Option<String>) {
    update_person(username, |p| p.display_name = display_name);
}

/// Record the decoration `username` wears, or forget it with `None`.
pub(crate) fn remember_avatar_decoration(username: &str, decoration: Option<String>) {
    update_person(username, |p| p.decoration = decoration);
}

/// The name to show for `username`: their display name when they have one.
pub(crate) fn shown_name(username: &str) -> String {
    people()
        .get(username)
        .and_then(|p| p.display_name.clone())
        .unwrap_or_else(|| username.to_string())
}

/// The stored avatar for `username`, or `None` = draw the initial circle.
pub(crate) fn avatar_for(username: &str) -> Option<String> {
    people().get(username).and_then(|p| p.avatar.clone())
}

/// The catalog id of the decoration `username` wears.
pub(crate) fn avatar_decoration_for(username: &str) -> Option<String> {
    people().get(username).and_then(|p| p.decoration.clone())
}

/// The page's own origin on the web target (the bundle is served same-origin
/// with the API); `None` off-web.
#[cfg(target_arch = "wasm32")]
fn page_origin() -> Option<String> {
    web_sys::window()?.location().origin().ok()
}

#[cfg(not(target_arch = "wasm32"))]
fn page_origin() -> Option<String> {
    None
}

/// Point the `#[server]` RPC stubs at a base URL and attach credentials on
/// every outgoing call.
///
/// Called once at startup, before any backend call. The base URL comes from
/// `server::dev_base_url()` (the dev server on native, `None` on the web
/// target), then the page origin on web (same-origin), then a localhost
/// fallback. The credential provider reads [`current_token()`] on each call,
/// so the header appears only after a successful login; on WEB an empty token
/// slot is normal — the browser attaches the httpOnly `session` cookie
/// automatically to every same-origin request (the backend accepts either),
/// which is what keeps the token out of any client-readable storage.
/// Where an app with no page to ask (a native Android or desktop build) finds its server: rwnd.chat, or RWND_SERVER set at build
/// time (a test build against another server). A browser always has a page origin, so this only matters off the web.
fn default_server() -> String {
    #[cfg(target_arch = "wasm32")]
    {
        "http://127.0.0.1:3000".to_string()
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        option_env!("RWND_SERVER").unwrap_or("https://rwnd.chat").to_string()
    }
}

pub fn configure_server() {
    let base = server::dev_base_url()
        .or_else(page_origin)
        .unwrap_or_else(default_server);
    // The host the session map is keyed by: the persisted session lives
    // under this base URL's entry, and `current_token`/`current_username`
    // answer for it.
    *CURRENT_HOST.lock().unwrap_or_else(|p| p.into_inner()) = base.clone();
    server::configure(
        server::ClientConfig::new(base).with_credentials(server::credentials_from_fn(|| {
            let token = current_token();
            if !token.is_empty() {
                vec![("authorization".to_string(), format!("Bearer {token}"))]
            } else {
                Vec::new()
            }
        })),
    );
}

/// Turn a backend media path (`/media/<sha>.<ext>`, what the DB and wire frames
/// carry) into the ABSOLUTE URL `image()` accepts: relative paths are rejected
/// on every backend, so the base URL `configure_server` installed is prefixed.
/// Anything else (`data:` previews, `http(s)://` URLs) passes through untouched.
pub fn media_url(value: String) -> String {
    match server::base_url() {
        Some(base) if value.starts_with("/media/") => format!("{}{}", base.trim_end_matches('/'), value),
        _ => value,
    }
}

// --- persisted session ------------------------------------------------------
//
// The WASM module reloads its process-wide statics from scratch on every page
// refresh. Two SDK-backed stores keep the returning visitor signed in:
//
// - the session TOKEN is a secret: on NATIVE targets it lives in the
//   platform's real secure store (Keychain / Keystore / OS vault) via the
//   `credentials` SDK. On WEB the token is never stored client-side at all —
//   the `login` server fn sets an httpOnly `session` cookie that the browser
//   replays on every request AND the WebSocket upgrade, while JS cannot read
//   it (the credentials README's BFF pattern; calling `credentials` on web
//   errors loudly, which is exactly why this half is web-gated off).
// - the non-secret identity (user id, username, avatar) rides the plaintext
//   `storage` SDK — `localStorage` namespaced `discord-clone:` on web and
//   the native key-value store otherwise, so a restored session keeps its
//   profile strip on every target.
//
// A stale cookie / invalid token does not restore a broken shell: identity
// alone cannot authenticate, so the server refuses the connection and the app
// shell routes back to the login screen (see `session_expired` in
// `crate::app`). Legacy pre-migration keys (`discord_session`, which held
// the RAW TOKEN in localStorage, and `discord.last_view.<id>`) are removed
// on load — old sessions simply require one fresh login.

/// The shared storage-SDK namespace for every non-secret client key
/// (identity, last view, notification prefs). Namespacing is what lets
/// `clear()` and key reads stay collision-free across the origin/device.
pub(crate) const STORE_NS: &str = "discord-clone";

/// The credentials-SDK namespace (an OS-vault scope, not a storage key).
const CREDS_NS: &str = "discord-clone";

/// The storage-SDK key for the session token on NATIVE targets (the OS
/// secure-store slot — never a `localStorage` key: on web the httpOnly
/// `session` cookie set by the `login` server fn carries the session, and
/// the credentials SDK errors there on purpose).
const TOKEN_CRED_KEY: &str = "session_token";

/// Storage-SDK keys for the NON-SECRET identity parts (the plaintext half —
/// `storage` is explicitly not for secrets, so the token never appears here).
const ID_USER_KEY: &str = "identity.user_id";
const ID_USERNAME_KEY: &str = "identity.username";
const ID_AVATAR_KEY: &str = "identity.avatar";
// Which provider created the session ("password" for the username +
// password RPCs); an older build's session has no key and restores as the
// password provider (see `crate::identity::parse_provider_id`).
const ID_PROVIDER_KEY: &str = "identity.provider";

// --- host-keyed session map -------------------------------------------------
//
// The saved session is a MAP keyed by the backend host it was signed against
// (the base URL `configure_server` installed), so a client that later
// connects to several community hosts at once keeps one identity per host.
// Today exactly one entry exists: the current host's. The keys above are the
// LEGACY un-namespaced form (one session, no host) and migrate into the map
// on load, so an account signed in before the restructure restores signed-in
// rather than being signed out.
//
// A host-scoped key is `<field>@<host>` inside the same `discord-clone:`
// namespace, plus a `session.hosts` line listing which hosts have entries.
// Hosts contain no `@`, and the list is ':'-free, so the grammar stays a
// compact tagged line (no JSON parser dep).

/// The storage-SDK key listing the hosts that have session entries.
const HOSTS_KEY: &str = "session.hosts";

/// Split the host-list value. The separator is `|` (never `:` — a base URL
/// like `http://127.0.0.1:3000` carries colons; a URL never contains `|`).
pub(crate) fn parse_host_list(raw: &str) -> Vec<String> {
    raw.split('|').filter(|h| !h.is_empty()).map(String::from).collect()
}

/// The host-list value for a set of hosts.
pub(crate) fn format_host_list(hosts: &[String]) -> String {
    hosts.join("|")
}

/// The host-scoped key for an identity field. Hosts contain no `@` and the
/// field name has a fixed `.` prefix, so `<field>@<host>` never collides with
/// another key.
pub(crate) fn host_key(field: &str, host: &str) -> String {
    format!("{field}@{host}")
}

/// The map's `HostSession` for `host`, read straight off the storage-SDK
/// keys (its own credential slot per host, so it lives under
/// `host_key(TOKEN_CRED_KEY, host)`). `None` when the host has no saved
/// entry (no identity id) — a legacy un-namespaced session is not in the
/// map, and `load_session` migrates it in before consulting this.
pub(crate) fn host_entry(store: std::sync::Arc<dyn storage::Storage>, host: &str) -> Option<HostSession> {
    if host.is_empty() {
        return None;
    }
    let raw_id = store.get_now(&host_key(ID_USER_KEY, host)).ok().flatten().unwrap_or_default();
    let user_id = raw_id.trim().parse::<i64>().unwrap_or(0);
    if user_id == 0 {
        return None;
    }
    let username =
        store.get_now(&host_key(ID_USERNAME_KEY, host)).ok().flatten().unwrap_or_default();
    let avatar_raw =
        store.get_now(&host_key(ID_AVATAR_KEY, host)).ok().flatten().unwrap_or_default();
    let provider =
        store.get_now(&host_key(ID_PROVIDER_KEY, host)).ok().flatten().unwrap_or_default();
    // The secret half from this host's credential slot: on native the OS
    // secure store holds it; on web there is no client-side token (empty),
    // the httpOnly session cookie authenticates every replay instead.
    #[cfg(not(target_arch = "wasm32"))]
    let token =
        credentials::platform_credentials(CREDS_NS)
            .get(&host_key(TOKEN_CRED_KEY, host))
            .ok()
            .flatten()
            .unwrap_or_default();
    #[cfg(target_arch = "wasm32")]
    let token = String::new();
    let avatar_url = if avatar_raw.is_empty() { None } else { Some(avatar_raw) };
    Some(HostSession { host: host.to_string(), provider, user_id, username, token, avatar_url })
}

/// Write a `HostSession` into the map under `host` and index the host.
pub(crate) fn save_host_entry(store: std::sync::Arc<dyn storage::Storage>, entry: HostSession) {
    let host = entry.host.as_str();
    if host.is_empty() {
        return;
    }
    let uid_str = entry.user_id.to_string();
    let avatar = entry.avatar_url.unwrap_or_default();
    let name = entry.username;
    let prov = entry.provider;
    let tok = entry.token;
    let _ = store.set_now(&host_key(ID_USER_KEY, host), &uid_str);
    let _ = store.set_now(&host_key(ID_USERNAME_KEY, host), &name);
    let _ = store.set_now(&host_key(ID_AVATAR_KEY, host), &avatar);
    let _ = store.set_now(&host_key(ID_PROVIDER_KEY, host), &prov);
    store_token(host, &tok);
    remember_host(host);
}

/// Add `host` to the persisted host index (no-op if already present).
pub(crate) fn remember_host(host: &str) {
    if host.is_empty() {
        return;
    }
    let store = store();
    let raw = store.get_now(HOSTS_KEY).ok().flatten().unwrap_or_default();
    let hosts = parse_host_list(&raw);
    if hosts.iter().any(|h| h == host) {
        return;
    }
    let updated = format_host_list(&hosts);
    let updated = if updated.is_empty() { host.to_string() } else { format!("{updated}|{host}") };
    let _ = store.set_now(HOSTS_KEY, &updated);
}

/// Remove `host` from the persisted host index (no-op if absent).
pub(crate) fn forget_host(host: &str) {
    if host.is_empty() {
        return;
    }
    let store = store();
    let raw = store.get_now(HOSTS_KEY).ok().flatten().unwrap_or_default();
    let hosts = parse_host_list(&raw);
    if hosts.iter().all(|h| h != host) {
        return;
    }
    let kept: Vec<String> = hosts.iter().filter(|h| *h != host)
        .map(|h| h.to_string()).collect();
    let updated = format_host_list(&kept);
    let _ = store.set_now(HOSTS_KEY, &updated);
}

/// The process-wide storage-SDK handle (`platform_storage(STORE_NS)`) —
/// `localStorage` prefixed `discord-clone:` on web, the platform's native
/// key-value store otherwise. Built on first use; backend failures surface
/// per-operation as `StorageError`, which every call site here folds into a
/// no-op (a missing store must not break the app, only persistence).
pub(crate) static STORE: std::sync::OnceLock<std::sync::Arc<dyn storage::Storage>> = std::sync::OnceLock::new();

pub(crate) fn store() -> std::sync::Arc<dyn storage::Storage> {
    STORE.get_or_init(|| storage::platform_storage(STORE_NS)).clone()
}

// The legacy pre-migration keys that used to hold the RAW session TOKEN in
// localStorage. They are removed on load; an old session simply requires one
// fresh login. (The old `discord.last_view.<id>` keys die the same way — the
// new keys live inside the `discord-clone:` storage-SDK namespace.)
#[cfg(target_arch = "wasm32")]
const LEGACY_SESSION_KEY: &str = "discord_session";

/// Persist the signed-in session through the framework SDKs:
/// - the TOKEN is a secret → the `credentials` SDK on native targets (OS
///   Keychain/Keystore/vault). On web the credentials SDK errors on purpose
///   and the token is NEVER stored client-side: the `login` server fn set an
///   httpOnly `session` cookie, which the browser replays on every request
///   and on the WebSocket upgrade, so restoring after a reload needs no
///   client-side token at all — an identity key in `storage` is the signal
///   that a session was started, and any authed backend call validates it.
/// - the non-secret identity (id, username, avatar) rides the `storage` SDK.
pub(crate) fn save_session(token: &str, user_id: i64, username: &str, avatar_url: Option<String>, provider: &str) {
    if user_id == 0 {
        return;
    }
    // The signed session is one entry in the host-keyed map: the CURRENT
    // host's slot (the base URL `configure_server` installed). Today that is
    // the only entry; a multi-host client signs into several hosts and keeps
    // one `HostSession` per host.
    let host = current_host();
    save_host_entry(store(), HostSession {
        host,
        provider: provider.to_string(),
        user_id,
        username: username.to_string(),
        token: token.to_string(),
        avatar_url,
    });
    // Sweep the legacy un-namespaced keys: a re-login replaces the single
    // pre-host session with this host's entry, so the stale copy must not
    // linger and get re-migrated on the next load.
    let _ = store().remove_now(ID_USER_KEY);
    let _ = store().remove_now(ID_USERNAME_KEY);
    let _ = store().remove_now(ID_AVATAR_KEY);
    let _ = store().remove_now(ID_PROVIDER_KEY);
    #[cfg(not(target_arch = "wasm32"))]
    {
        // The legacy secret slot (native): drop it once the fresh token is
        // written into this host's slot above.
        let _ = credentials::platform_credentials(CREDS_NS).remove(TOKEN_CRED_KEY);
    }
    #[cfg(target_arch = "wasm32")]
    {
        // Drop the pre-migration raw-token key: old builds kept the session
        // in localStorage; those accounts get one fresh login, not a
        // resurrected secret.
        if let Some(legacy) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
            let _ = legacy.remove_item(LEGACY_SESSION_KEY);
        }
    }
}

/// Rewrite the persisted identity's avatar after a set/clear that did not go
/// through login, so a page refresh restores the NEW avatar (the value written
/// at login time would be stale). No-op when not signed in.
pub(crate) fn refresh_saved_avatar(avatar_url: Option<String>) {
    let user_id = CURRENT_USER_ID.load(std::sync::atomic::Ordering::SeqCst);
    if user_id == 0 {
        return;
    }
    let host = current_host();
    if host.is_empty() {
        return;
    }
    let avatar = avatar_url.unwrap_or_default();
    let host_own = current_host();
    let _ = store().set_now(&host_key(ID_AVATAR_KEY, &host_own), &avatar);
}

/// A saved session for one backend host: the identity that host certified
/// this device with. The persisted session is a map of these keyed by `host`
/// (the base URL `configure_server` installed); today the map holds exactly
/// the current host's entry. A future multi-host client holds one per host.
pub(crate) struct HostSession {
    /// The backend host this entry belongs to (its base URL).
    pub host: String,
    /// Which provider created it ("password" today); an older build's entry
    /// has no tag and restores as the password provider.
    pub provider: String,
    /// The account's numeric id on that host.
    pub user_id: i64,
    /// The account's username.
    pub username: String,
    /// The signed session token (empty on web — the cookie authenticates).
    pub token: String,
    /// The account's stored avatar (`None` = the default initial circle).
    pub avatar_url: Option<String>,
}

/// A persisted session `(token, user_id, username, avatar_url)` for the
/// CURRENT host, or `None` when there is none to restore. The persisted
/// session is a map keyed by host (see [`HostSession`]); this reads the
/// current host's entry. A session saved before the host-keyed restructure
/// (a single un-namespaced identity) migrates into the map under the
/// current host here, so a returning account stays signed in rather than
/// being signed out. On NATIVE the token comes back from the `credentials`
/// SDK (the OS secure store) under this host's slot; on WEB the token slot
/// is always empty — the httpOnly `session` cookie the browser replays
/// authenticates every request and the WebSocket upgrade after a reload, and
/// JS can (by design) never read the cookie to put it back in the slot. The
/// identity keys decide whether a reload restores a signed-in shell. The
/// username segment is absent in sessions persisted before it was persisted
/// (they restore with an empty name), and the avatar is `None` for accounts
/// that had none when saved.
pub(crate) fn load_session() -> Option<(String, i64, String, Option<String>)> {
    let store = store();
    let host = current_host();
    // Read the current host's entry from the map.
    if let Some(entry) = host_entry(store.clone(), &host) {
        // Which provider created this session: route the restored session
        // back through the provider that created it (an older build wrote no
        // tag, which `remember_provider` maps back to the password provider).
        crate::identity::remember_provider(entry.provider);
        return Some((entry.token, entry.user_id, entry.username, entry.avatar_url));
    }
    // Migrate a legacy single saved session (pre-host-restructure) into the
    // map under the current host, so an existing account restores signed-in.
    let legacy_id = store.get_now(ID_USER_KEY).ok().flatten().unwrap_or_default();
    let legacy_uid = legacy_id.trim().parse::<i64>().unwrap_or(0);
    if legacy_uid != 0 && !host.is_empty() {
        let legacy_username =
            store.get_now(ID_USERNAME_KEY).ok().flatten().unwrap_or_default();
        let legacy_avatar_raw =
            store.get_now(ID_AVATAR_KEY).ok().flatten().unwrap_or_default();
        let legacy_provider =
            store.get_now(ID_PROVIDER_KEY).ok().flatten().unwrap_or_default();
        // The native secret half rides in the legacy credential slot; web has
        // no client-side token (the cookie authenticates).
        #[cfg(not(target_arch = "wasm32"))]
        let legacy_token =
            credentials::platform_credentials(CREDS_NS)
                .get(TOKEN_CRED_KEY)
                .ok()
                .flatten()
                .unwrap_or(String::new());
        #[cfg(target_arch = "wasm32")]
        let legacy_token = String::new();
        let legacy_avatar =
            if legacy_avatar_raw.is_empty() { None } else { Some(legacy_avatar_raw) };
        crate::identity::remember_provider(legacy_provider.clone());
        let entry = HostSession {
            host: host.to_string(),
            provider: legacy_provider,
            user_id: legacy_uid,
            username: legacy_username,
            token: legacy_token,
            avatar_url: legacy_avatar,
        };
        // Snapshot the restore tuple before the entry moves into the map.
        let restored = (entry.token.clone(), entry.user_id, entry.username.clone(), entry.avatar_url.clone());
        save_host_entry(store.clone(), entry);
        // Drop the legacy keys so the migrated entry is not re-written (and
        // can't resurrect after a logout) on the next load.
        let _ = store.remove_now(ID_USER_KEY);
        let _ = store.remove_now(ID_USERNAME_KEY);
        let _ = store.remove_now(ID_AVATAR_KEY);
        let _ = store.remove_now(ID_PROVIDER_KEY);
        #[cfg(not(target_arch = "wasm32"))]
        {
            // The legacy secret slot's token rode into the host's slot above
            // (via `save_host_entry`); just drop the old slot.
            let _ = credentials::platform_credentials(CREDS_NS).remove(TOKEN_CRED_KEY);
        }
        return Some(restored);
    }
    // Nothing to restore — and sweep the pre-migration raw-token keys so an
    // old session's secret never lingers in localStorage once a fresh login
    // rewrites through the SDK stores.
    #[cfg(target_arch = "wasm32")]
    {
        if let Some(legacy) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
            let _ = legacy.remove_item(LEGACY_SESSION_KEY);
        }
    }
    None
}

/// Drop the persisted session (logout), so a refresh doesn't restore it. The
/// web half also relies on the `logout` server fn having cleared the httpOnly
/// cookie — both halves are needed: keys gone AND cookie gone. Only the
/// CURRENT host's entry is dropped from the map; a future multi-host client
/// logging out of one host leaves the others' sessions intact.
pub(crate) fn clear_session() {
    // Only the SIGNED-IN user's last-view key is dropped — other accounts
    // sharing this browser/origin keep their own last-view so logging A out
    // never erases B's landing spot. `CURRENT_USER_ID` still holds the id
    // being logged out at this call site (logout clears the statics after).
    let uid = CURRENT_USER_ID.load(std::sync::atomic::Ordering::SeqCst);
    if uid != 0 {
        let _ = store().remove_now(&format!("last_view.{uid}"));
    }
    // Drop the current host's map entry and de-index it.
    let host = current_host();
    if !host.is_empty() {
        let _ = store().remove_now(&host_key(ID_USER_KEY, &host));
        let _ = store().remove_now(&host_key(ID_USERNAME_KEY, &host));
        let _ = store().remove_now(&host_key(ID_AVATAR_KEY, &host));
        let _ = store().remove_now(&host_key(ID_PROVIDER_KEY, &host));
        forget_host(&host);
    }
    // Sweep any legacy un-namespaced identity left by a pre-restructure build
    // that never migrated (a logout before any reload), so it can't restore.
    let _ = store().remove_now(ID_USER_KEY);
    let _ = store().remove_now(ID_USERNAME_KEY);
    let _ = store().remove_now(ID_AVATAR_KEY);
    let _ = store().remove_now(ID_PROVIDER_KEY);
    #[cfg(not(target_arch = "wasm32"))]
    {
        // Drop both the current host's secret slot and the legacy slot.
        let creds = credentials::platform_credentials(CREDS_NS);
        if !host.is_empty() {
            let _ = creds.remove(&host_key(TOKEN_CRED_KEY, &host));
        }
        let _ = creds.remove(TOKEN_CRED_KEY);
    }
    // Drop the pre-migration raw-token key that lived in localStorage.
    #[cfg(target_arch = "wasm32")]
    {
        if let Some(legacy) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
            let _ = legacy.remove_item(LEGACY_SESSION_KEY);
        }
    }
}

// --- persisted last view (per user) ----------------------------------------
//
// Selection lives only in memory, so a page refresh drops the user back on
// whatever the auto-enter fallback picks. Persist the last ENTERED view the
// same way the session survives a refresh — one key PER USER ID
// (`discord.last_view.<user_id>`) so two accounts sharing one browser each
// land back on THEIR OWN last server + channel (or last open DM), never the
// first server or another account's spot. Guest ids (0) never write a key.
//
// Value grammar (a compact tagged line, not JSON — no parser dep):
//   `s:<server_id>:c:<channel_id>`   a live channel inside a live server
//   `d:<dm_channel_id>`             the live DM conversation that was open
// Anything unparseable (a hand-crafted bogus value from devtools, a key
// written by an older build) parses to `None` = fall back to the default
// behaviour.

/// The pure half of the last-view grammar: parse a saved value's text into
/// `(kind, a, b)` — kind `0` = live server+channel (`a` = server id, `b` =
/// channel id); kind `1` = live DM (`a` = DM channel id). `None` when
/// unparseable. Split out from `load_last_view` so it can be unit-tested on
/// any target (the localStorage read itself only exists on wasm).
pub(crate) fn parse_last_view(raw: &str) -> Option<(i64, i64, i64)> {
    let parts: Vec<&str> = raw.split(':').collect();
    if parts.len() < 2 {
        return None;
    }
    let tag = parts[0];
    match parts.len() {
        // `s:8:c:9` → ["s","8","c","9"]: 4 tokens (tag, server id, literal 'c',
        // channel id) — matches exactly what `save_last_view_channel` writes.
        4 if tag == "s" && parts[2] == "c" =>
            Some((0, parts[1].parse().ok()?, parts[3].parse().ok()?)),
        2 if tag == "d" => Some((1, parts[1].parse().ok()?, 0)),
        _ => None,
    }
}

#[cfg(test)]
mod host_session_tests {
    use crate::auth::host_key;
    use crate::auth::parse_host_list;
    use crate::auth::format_host_list;
    use crate::auth::ID_USER_KEY;
    use crate::auth::ID_USERNAME_KEY;

    #[test]
    fn host_scoped_keys_are_unique_per_host() {
        // The map's keys carry the host so two community servers keep
        // separate entries inside the same storage namespace.
        let a = host_key(ID_USER_KEY, "http://127.0.0.1:8085");
        let b = host_key(ID_USER_KEY, "http://other.host:9000");
        assert_ne!(a, b);
        assert!(a.contains("@http://127.0.0.1:8085"));
        // Same field on the same host round-trips identically.
        assert_eq!(host_key(ID_USERNAME_KEY, "http://x"), host_key(ID_USERNAME_KEY, "http://x"));
    }

    #[test]
    fn the_host_index_survives_colons_in_urls() {
        // Base URLs carry ':' (scheme and port) — the index separator must not
        // be ':' or every host would split into fragments.
        let hosts: Vec<String> = Vec::from([
            "http://127.0.0.1:8085".to_string(),
            "https://a.b:1/c".to_string(),
        ]);
        assert_eq!(parse_host_list(&format_host_list(&hosts)), hosts);
        assert!(hosts.iter().all(|h| !h.contains("|")));
    }

    #[test]
    fn an_empty_or_bogus_host_index_parses_cleanly() {
        // Hand-edited localStorage garbage must not crash the restore.
        let empty: Vec<String> = Vec::new();
        assert_eq!(parse_host_list(""), empty);
        assert_eq!(parse_host_list("||"), empty);
        assert_eq!(parse_host_list("http://a||http://b"),
            Vec::from(["http://a", "http://b"]));
    }
}

#[cfg(test)]
mod last_view_tests {
    use crate::auth::parse_last_view;
    use crate::auth::format_last_view_channel;
    use crate::auth::format_last_view_dm;

    #[test]
    fn saved_channel_view_round_trips_through_the_parser() {
        // Regression for the 3-vs-4 token parse bug: `save_last_view_channel`
        // writes `s:<server>:c:<channel>` (4 tokens on ':'); a parser matching
        // on 3 tokens silently turns EVERY saved spot into a fallback.
        assert_eq!(parse_last_view(&format_last_view_channel(9, 12)), Some((0, 9, 12)));
        assert_eq!(parse_last_view(&format_last_view_channel(1, 1)), Some((0, 1, 1)));
    }

    #[test]
    fn saved_dm_view_round_trips_through_the_parser() {
        assert_eq!(parse_last_view(&format_last_view_dm(7)), Some((1, 7, 0)));
    }

    #[test]
    fn bogus_or_stale_values_parse_to_none() {
        // Hand-crafted garbage from devtools, old-build keys, stale ids:
        // all must fall back (None) rather than crash or restore garbage.
        assert_eq!(parse_last_view("s:9:c:abc"), None);
        assert_eq!(parse_last_view("s:notanum:c:1"), None);
        assert_eq!(parse_last_view("garbage"), None);
        assert_eq!(parse_last_view(""), None);
        assert_eq!(parse_last_view(":"), None);
        assert_eq!(parse_last_view("x:1"), None);
        assert_eq!(parse_last_view("s:9:c:1:extra"), None);
        assert_eq!(parse_last_view("d:1:c:2"), None);
    }
}

/// The saved-value text for a live server+channel view. Split from
/// `save_last_view_channel` (wasm-only) so the grammar is testable anywhere.
pub(crate) fn format_last_view_channel(server_id: i64, channel_id: i64) -> String {
    format!("s:{server_id}:c:{channel_id}")
}

/// The saved-value text for an open live DM. Split from `save_last_view_dm`
/// (wasm-only) so the grammar is testable anywhere.
pub(crate) fn format_last_view_dm(dm_channel_id: i64) -> String {
    format!("d:{dm_channel_id}")
}

#[cfg(target_arch = "wasm32")]
const LEGACY_LAST_VIEW_PREFIX: &str = "discord.last_view.";

/// Remember the live channel `channel_id` inside server `server_id` as this
/// user's last view. Written on every live-server enter and every live-channel
/// selection, so the persisted spot is exactly where the user last clicked —
/// a non-first server AND a non-first channel. Rides the storage SDK (every
/// target: localStorage on web, the native store elsewhere), keyed per user
/// id inside the namespace.
pub(crate) fn save_last_view_channel(server_id: i64, channel_id: i64) {
    let uid = CURRENT_USER_ID.load(std::sync::atomic::Ordering::SeqCst);
    if uid == 0 {
        return; // guest: no identity to key a per-user view on
    }
    let _ = store().set_now(&format!("last_view.{uid}"), &format_last_view_channel(server_id, channel_id));
}

/// Remember the open live DM conversation `dm_channel_id` as this user's last
/// view — it takes precedence over the channel form (a DM being the last open
/// surface is the "last thing open" the refresh must restore).
pub(crate) fn save_last_view_dm(dm_channel_id: i64) {
    let uid = CURRENT_USER_ID.load(std::sync::atomic::Ordering::SeqCst);
    if uid == 0 {
        return;
    }
    let _ = store().set_now(&format!("last_view.{uid}"), &format_last_view_dm(dm_channel_id));
}

/// The signed-in user's persisted last view as `(kind, a, b)`: kind `0` =
/// live server+channel (`a` = server id, `b` = channel id); kind `1` = live
/// DM (`a` = DM channel id). `None` when nothing is saved, the value is
/// unparseable, or the user has no key (guest / first visit / logged out
/// since).
pub(crate) fn load_last_view() -> Option<(i64, i64, i64)> {
    let uid = CURRENT_USER_ID.load(std::sync::atomic::Ordering::SeqCst);
    if uid == 0 {
        return None;
    }
    // A value from a pre-migration key ("discord.last_view.<id>" outside the
    // SDK namespace) is removed on load; those sessions fall back to the
    // default landing spot once.
    #[cfg(target_arch = "wasm32")]
    {
        if let Some(legacy) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
            let _ = legacy.remove_item(&format!("{LEGACY_LAST_VIEW_PREFIX}{uid}"));
        }
    }
    let raw = store().get_now(&format!("last_view.{uid}")).ok().flatten().unwrap_or_default();
    if raw.is_empty() {
        return None;
    }
    // Shared, tested parser (the pure half of the grammar).
    parse_last_view(&raw)
}

/// The token from a password reset link (`/?reset=<token>`), if the page was
/// opened from one.
#[cfg(target_arch = "wasm32")]
pub fn reset_token_in_url() -> Option<String> {
    reset_token_from_query(&web_sys::window()?.location().search().ok()?)
}

#[cfg(not(target_arch = "wasm32"))]
pub fn reset_token_in_url() -> Option<String> {
    None
}

/// A link from one of the server's emails: the account it is about and the
/// code the mail carried. The server mails `/verify?email=…&code=…` and
/// `/reset?email=…&code=…` (the email percent-encoded), and answers every
/// path with this same app.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EmailLink {
    /// `/verify?email=…&code=…` — confirm the emailed code, which signs in.
    Verify { email: String, code: String },
    /// `/reset?email=…&code=…` — set a new password with the emailed code.
    Reset { email: String, code: String },
}

/// Which flow a link's path asks for.
#[derive(Clone, Copy, PartialEq)]
enum LinkKind {
    Verify,
    Reset,
}

/// The emailed link in `pathname` + `search`, or `None` for any other page —
/// including the legacy `/?reset=<token>` link, whose path is `/`. Both query
/// values are required and non-empty; the code must be 4 to 8 ASCII digits.
/// Nothing here panics: a hand-edited address answers `None` like any other
/// page that is not one of ours.
fn email_link_from_url(pathname: &str, search: &str) -> Option<EmailLink> {
    // The server serves the app on every path, so the link's own path is what
    // picks the flow. A trailing slash is the same page.
    let kind = match pathname.trim_end_matches('/') {
        "/verify" => LinkKind::Verify,
        "/reset" => LinkKind::Reset,
        _ => return None,
    };
    let mut email: Option<String> = None;
    let mut code: Option<String> = None;
    for pair in search.trim_start_matches('?').split('&') {
        let Some((key, value)) = pair.split_once('=') else { continue };
        let Some(value) = percent_decode(value) else { continue };
        match key {
            // The first of a repeated parameter wins; the rest are ignored.
            "email" if email.is_none() => email = Some(value),
            "code" if code.is_none() => code = Some(value),
            _ => {}
        }
    }
    let email = email?.trim().to_string();
    let code = code?.trim().to_string();
    if email.is_empty() || !is_emailed_code(&code) {
        return None;
    }
    Some(match kind {
        LinkKind::Verify => EmailLink::Verify { email, code },
        LinkKind::Reset => EmailLink::Reset { email, code },
    })
}

/// Decode the `%XX` escapes in a query value. A `+` stays a plus: the server
/// percent-encodes the email itself and never means a space. An incomplete or
/// non-hex escape, or bytes that are not UTF-8, answers `None`.
fn percent_decode(value: &str) -> Option<String> {
    let bytes = value.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hi = bytes.get(i + 1).and_then(|b| (*b as char).to_digit(16));
            let lo = bytes.get(i + 2).and_then(|b| (*b as char).to_digit(16));
            let (Some(hi), Some(lo)) = (hi, lo) else { return None };
            out.push((hi * 16 + lo) as u8);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// The shape of a code the server mails: 4 to 8 ASCII digits, nothing else.
fn is_emailed_code(code: &str) -> bool {
    (4..=8).contains(&code.len()) && code.bytes().all(|b| b.is_ascii_digit())
}

/// The page's own `pathname` + `search` on the web target; `None` off-web
/// (there is no address bar to read). Split out so the parser stays compiled
/// and reachable on every target.
#[cfg(target_arch = "wasm32")]
fn page_address() -> Option<(String, String)> {
    let location = web_sys::window()?.location();
    Some((location.pathname().ok()?, location.search().ok()?))
}

#[cfg(not(target_arch = "wasm32"))]
fn page_address() -> Option<(String, String)> {
    None
}

/// The emailed link in the page's own address, or `None` when the page was
/// not opened from one.
pub fn email_link_in_url() -> Option<EmailLink> {
    let (pathname, search) = page_address()?;
    email_link_from_url(&pathname, &search)
}

/// Replace the address bar with `path` without adding a history entry, so a
/// reload does not replay a link the app has already consumed.
#[cfg(target_arch = "wasm32")]
fn replace_address(path: &str) {
    if let Some(history) = web_sys::window().and_then(|w| w.history().ok()) {
        let _ = history.replace_state_with_url(&wasm_bindgen::JsValue::NULL, "", Some(path));
    }
}

/// Take the reset token out of the address bar, so a reload shows the login
/// form rather than a used-up link.
#[cfg(target_arch = "wasm32")]
pub fn clear_reset_token_from_url() {
    replace_address("/");
}

#[cfg(not(target_arch = "wasm32"))]
pub fn clear_reset_token_from_url() {}

/// Take a consumed `/verify` or `/reset` link out of the address bar, for the
/// same reason as [`clear_reset_token_from_url`].
#[cfg(target_arch = "wasm32")]
pub fn clear_email_link_from_url() {
    replace_address("/");
}

#[cfg(not(target_arch = "wasm32"))]
pub fn clear_email_link_from_url() {}

#[cfg(any(target_arch = "wasm32", test))]
fn reset_token_from_query(search: &str) -> Option<String> {
    search.trim_start_matches('?').split('&').find_map(|pair| {
        let (key, value) = pair.split_once('=')?;
        (key == discord_server::password_resets::URL_PARAM && !value.is_empty())
            .then(|| value.to_string())
    })
}

#[cfg(test)]
mod tests {
    use super::reset_token_from_query;
    use super::email_link_from_url;
    use super::EmailLink;

    #[test]
    fn finds_the_reset_token_in_a_query_string() {
        assert_eq!(reset_token_from_query("?reset=abc123").as_deref(), Some("abc123"));
        assert_eq!(reset_token_from_query("?x=1&reset=abc").as_deref(), Some("abc"));
        assert_eq!(reset_token_from_query("?reset="), None);
        assert_eq!(reset_token_from_query("?resets=abc"), None);
        assert_eq!(reset_token_from_query(""), None);
    }

    fn verify(email: &str, code: &str) -> EmailLink {
        EmailLink::Verify { email: email.to_string(), code: code.to_string() }
    }

    fn reset(email: &str, code: &str) -> EmailLink {
        EmailLink::Reset { email: email.to_string(), code: code.to_string() }
    }

    #[test]
    fn both_emailed_links_parse() {
        assert_eq!(
            email_link_from_url("/verify", "?email=a%40b.c&code=123456"),
            Some(verify("a@b.c", "123456"))
        );
        assert_eq!(
            email_link_from_url("/reset", "?email=a%40b.c&code=123456"),
            Some(reset("a@b.c", "123456"))
        );
        // The path alone decides which; a trailing slash is the same page.
        assert_eq!(email_link_from_url("/verify/", "?email=a@b.c&code=1234"), Some(verify("a@b.c", "1234")));
        assert_eq!(email_link_from_url("/reset/", "?email=a@b.c&code=12345678"), Some(reset("a@b.c", "12345678")));
    }

    #[test]
    fn a_percent_encoded_email_decodes() {
        // The server's own encoder escapes everything outside the unreserved
        // set, so a `+` in an address stays a plus, not a space.
        assert_eq!(
            email_link_from_url("/verify", "?email=a%2Bb%40example.com&code=000000"),
            Some(verify("a+b@example.com", "000000"))
        );
        assert_eq!(
            email_link_from_url("/verify", "?email=ada%20l%40example.com&code=4321"),
            Some(verify("ada l@example.com", "4321"))
        );
        // A broken escape is not a link, not a panic.
        assert_eq!(email_link_from_url("/verify", "?email=a%4&code=1234"), None);
        assert_eq!(email_link_from_url("/verify", "?email=a%zzb@c.d&code=1234"), None);
    }

    #[test]
    fn extra_parameters_are_ignored_and_order_does_not_matter() {
        assert_eq!(
            email_link_from_url("/verify", "?utm=x&code=123456&email=a@b.c&extra=1"),
            Some(verify("a@b.c", "123456"))
        );
        // A repeated parameter: the first one wins.
        assert_eq!(
            email_link_from_url("/verify", "?email=a@b.c&email=z@y.x&code=1234"),
            Some(verify("a@b.c", "1234"))
        );
    }

    #[test]
    fn a_link_missing_its_email_or_code_is_not_one() {
        assert_eq!(email_link_from_url("/verify", "?code=123456"), None);
        assert_eq!(email_link_from_url("/verify", "?email=a@b.c"), None);
        assert_eq!(email_link_from_url("/verify", ""), None);
        assert_eq!(email_link_from_url("/verify", "?email=&code=123456"), None);
        assert_eq!(email_link_from_url("/verify", "?email=a@b.c&code="), None);
        // A value with no `=` at all is skipped, not a panic.
        assert_eq!(email_link_from_url("/verify", "?email&code=123456"), None);
    }

    #[test]
    fn only_a_4_to_8_digit_code_is_a_code() {
        for bad in ["", "1", "12", "123", "123456789", "abcd", "12a456", "-12345", "12 456", "１２３４"] {
            assert_eq!(email_link_from_url("/verify", &format!("?email=a@b.c&code={bad}")), None, "code {bad:?}");
        }
        // Surrounding whitespace is trimmed, then re-checked.
        assert_eq!(
            email_link_from_url("/reset", "?email=a%40b.c&code=%20123456%20"),
            Some(reset("a@b.c", "123456"))
        );
    }

    #[test]
    fn other_paths_are_not_emailed_links() {
        for path in ["", "/", "/signin", "/verify/extra", "/resetting", "/verifyx", "/app/verify"] {
            assert_eq!(email_link_from_url(path, "?email=a@b.c&code=123456"), None, "path {path:?}");
        }
        // Empty input on both halves.
        assert_eq!(email_link_from_url("", ""), None);
    }

    #[test]
    fn the_legacy_reset_link_is_not_claimed() {
        // `/?reset=<token>` belongs to the old standalone server's token and
        // is read by `reset_token_from_query`; this parser must leave it alone
        // so the two never fight over the same address.
        assert_eq!(email_link_from_url("/", "?reset=abc123"), None);
        assert_eq!(email_link_from_url("/", "?email=a@b.c&code=123456"), None);
        assert_eq!(reset_token_from_query("?reset=abc123").as_deref(), Some("abc123"));
        assert_eq!(reset_token_from_query("?email=a@b.c&code=123456"), None);
    }
}
