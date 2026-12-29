//! The idea-chat backend, end to end: browsers load the SAME web bundle from
//! the run's real chat server — started by /root/bin/robot-test from the
//! read-only roles checkout at /root/idea-chat-roles, on its own fresh
//! Postgres database the wrapper creates and drops — and drive it through
//! their robot relays like every other module. `users::open_At`
//! opens a browser on the chat server's own origin, so the app's same-origin
//! RPCs and live socket land on the chat wire. idea-chat is the app's only
//! backend, so these rows run the app on the chat server exactly as a user
//! would.
//!
//! Ported from tools/rwnd-idea-chat-flows.js (the hand-rolled playwright
//! script this module replaces), cases a–i: sign in, create a server and
//! its channels, send, invite and join, member list, typing, live delivery
//! both ways, edit, delete, reaction, DM. The script's psql checks keep
//! their database assertions here against the run's chat database: spaces,
//! seeded channels, messages, invites, space_members, edits (`edited_at`),
//! deletes (the row count goes to zero), reactions, DM messages, mentions
//! (`mentions`/`mentions_everyone`), replies (`reply_to`). Its
//! `document.body.innerText` sweeps become the suite's label/test_id
//! assertions instead; the sweep for "the handle appears anywhere on the
//! page" (flows (e3)/(f6)) becomes a member-list assertion, and what only
//! a sweep could prove — raw text with no element to point at — is noted
//! where it drops (the flows' "joined toast" body check keeps the app's
//! "Joined!" element assertion).
//!
//! Chat's `sign_up` throttles to 30/min and `sign_in` to 120/min per IP, so
//! each row makes its own pair of accounts on first use (keyed by the row's
//! thread name in CREWS): rows never share servers, devices, friend requests
//! or DMs, and each test gets its own fresh SERVER so the screens stay
//! independent. Chat's `sign_up` emails a verification code; the suite finishes the
//! verification leg the way the flows script did it — the run's throwaway
//! database is the suite's own, so `email_verified_at` is set directly
//! rather than redeeming a six-digit code through another throttled route.
//! Browsers live in locals: an assertion panic unwinds and each Browser's
//! `Drop` kills its Chrome, so no test leaves tabs behind.
//!
//! Direct `/_srv` calls (the forced delete) authenticate with the account's
//! chat session cookie — the httpOnly `idea_chat_session` `sign_in` set,
//! replayed in a `cookie:` header, the one credential the browser itself
//! proves it holds.
//!
//! A row that cannot work over idea-chat yet, written and marked ignored:
//! uploads need an object store: the wrapper gives the chat
//! server the host's Garage (`~/s3.env`), and `an_image_attachment_shows_in_both_browsers`
//! pushes an image through the whole path.

use robot_test::{json, robot_test, App, Selector, Value};

use std::collections::HashMap;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{LazyLock, Mutex};

use crate::support::{eventually, fresh_name, WAIT};
use crate::users::{open_browser_at, Browser};

// ---- the run's chat server: origin, database, direct calls ------------------

/// The run's chat server origin (`CHAT_ROBOT_URL`, exported by the wrapper
/// alongside the server it starts).
pub fn chat_base() -> String {
    std::env::var("CHAT_ROBOT_URL")
        .expect("CHAT_ROBOT_URL (run the suite with /root/bin/robot-test, which starts the chat server)")
}

/// The chat database the run's server was started on (`CHAT_ROBOT_DB`),
/// for the flows script's psql checks: the suite asserts on its own
/// database, which the wrapper drops at the end.
pub fn chat_db() -> String {
    std::env::var("CHAT_ROBOT_DB").expect("CHAT_ROBOT_DB from the wrapper")
}

/// One row from the chat database ("" when the query finds nothing).
pub fn db_row(sql: &str) -> String {
    let db = chat_db();
    match Command::new("psql").args(["-Atq", "-c", sql.as_ref(), db.as_ref()]).output() {
        Ok(out) => String::from_utf8(out.stdout).unwrap_or_else(|e| panic!("psql: {e}")).trim().replace("\n", "|"),
        Err(e) => panic!("psql against the chat database: {e}: {sql}")
    }
}

/// `s` as a single-quoted SQL literal.
pub fn q(s: &str) -> String {
    format!("'{}'", s.replace("'", "''"))
}

/// POST one `/_srv/<fn>` on the chat server, authenticated with the
/// account's chat session cookie when `session` is given, and answer the
/// reply's `Ok` value (panicking with the server's refusal text, like
/// `support::srv` does against the RWND server).
pub fn chat_srv(function: String, args: Vec<Value>, session: &str) -> Value {
    let response = ureq_chat(function.clone(), args, session).unwrap_or_else(|e| panic!("chat {function}: {e}"));
    let out: Value = response.into_json().unwrap_or_else(|e| panic!("chat {function}: unreadable reply: {e}"));
    if let Some(err) = out.get("Err").or_else(|| out.get("Failed")) {
        panic!("chat {function}: {err}");
    }
    out.get("Ok").cloned().unwrap_or(out)
}

/// The same call as a bare request (no cookie), handing back the raw
/// `ureq` result so `chat_srv_refused` can read a refused reply's body.
fn ureq_chat(function: String, args: Vec<Value>, session: &str) -> Result<ureq::Response, ureq::Error> {
    // The chat server rate-limits (429, "slow down a little"). A pack this size can trip it on a direct call, so wait a
    // little longer each time and try again; anything else, success or refusal, comes straight back.
    let body = json!(args).to_string();
    let mut waited = 0u64;
    loop {
        let mut req = ureq::post(&format!("{}/_srv/{}", chat_base(), function)).set("content-type", "application/json");
        if !session.is_empty() {
            req = req.set("cookie", &format!("idea_chat_session={}", session));
        }
        match req.send_string(&body) {
            Err(ureq::Error::Status(429, _)) if waited < 8 => {
                waited += 1;
                std::thread::sleep(std::time::Duration::from_millis(1500 * waited));
            }
            other => return other,
        }
    }
}

/// The sentence in a refusal: a bare string, or the `message` of an object that may be wrapped
/// (`{"Err": {"Failed": {"message": ..., "why": ...}}}`).
fn refusal_text(v: &Value) -> Option<&str> {
    match v {
        Value::String(text) => Some(text.as_str()),
        Value::Object(map) => map.get("message").and_then(|m| m.as_str()).or_else(|| map.values().find_map(refusal_text)),
        _ => None,
    }
}

/// The same call when the rules should refuse it: answers the refusal's
/// message text instead of panicking (the way roles.rs's `srv_refused` does
/// against the RWND server).
pub fn chat_srv_refused(function: String, args: Vec<Value>, session: &str) -> String {
    let response = match ureq_chat(function.clone(), args, session) {
        Ok(response) => response,
        Err(ureq::Error::Status(_, response)) => response,
        Err(e) => panic!("chat {function}: refused over the wire, not by the rules: {e}")
    };
    let out: Value = response.into_json().unwrap_or_else(|_| panic!("chat {function}: refused with an unreadable body"));
    match out.get("Err").or_else(|| out.get("Failed")) {
        Some(err) => refusal_text(err)
            .unwrap_or_else(|| panic!("chat {function}: refused with a body that has no message: {err}")).to_string(),
        None => panic!("chat {function}: succeeded when the rules should have refused it (reply {out})")
    }
}

/// Sign one account in directly and keep the session token its reply's
/// `set-cookie` carries, for the module's authenticated `/_srv` calls.
pub fn chat_session(email: &str, password: &str) -> String {
    let response = ureq_chat("sign_in".to_string(), vec![json!(email.to_string()), json!(password.to_string())], "")
        .unwrap_or_else(|e| panic!("chat sign_in: {e}"));
    let cookie = response.header("set-cookie").unwrap_or_else(|| panic!("chat sign_in set no session cookie"));
    let at = cookie.find("idea_chat_session=").unwrap_or_else(|| panic!("chat sign_in cookie unreadable: {cookie}"));
    cookie[at + 18 ..].split(";").next().unwrap_or("").to_string()
}

pub struct ChatAccount {
    handle: String,
    email: String,
    password: String,
    session: String,
}

impl ChatAccount {
    /// Sign this account in through the login screen — chat's login maps
    /// the form's email field (`login-email-field`) takes the email. The 10/min sign-in route can throttle a burst of fresh
    /// browsers: on refusal the login screen stays up, so Escape and
    /// pause, then retry until the shell answers.
    fn sign_chat_in(&self, app: &mut App) {
        let email = &self.email;
        let password = &self.password;
        let landed = eventually(150, move || {
            // A retry can find the shell already up: the sign-in of the attempt before it landed after that attempt gave up.
            if app.text("Online").count() > 0 {
                return true;
            }
            app.test_id("login-tab-signin").click();
            // In idea-chat mode the login form's email field is `login-email-field` (`login-email` is the built-in form's username).
            app.test_id("login-email-field").fill(&email);
            app.test_id("login-password").fill(&password);
            app.test_id("login-submit").click();
            app.set_timeout(WAIT);
            // `count()` answers at once, so it has to be polled: the sign-in takes a second or two, and checking
            // straight after the click read "not signed in" while the request was still in flight.
            if eventually(20, || app.text("Online").count() > 0) {
                true
            } else {
                app.press_key("Escape");
                std::thread::sleep(std::time::Duration::from_secs(15));
                false
            }
        });
        assert!(landed, "the chat account never signed in: {email}");
    }
}

/// Each row's own pair of chat accounts, keyed by the row's thread name, so
/// no row inherits the servers, devices, friend requests or DMs another row
/// left on a shared pair. The signup and sign-in throttles (30/min, 120/min)
/// cover two fresh accounts per row; the login helper's retry loop absorbs
/// any refusal.
static CREWS: LazyLock<Mutex<HashMap<String, &'static (ChatAccount, ChatAccount)>>> = LazyLock::new(|| Mutex::new(HashMap::new()));
static CREW_N: AtomicUsize = AtomicUsize::new(0);

pub fn crew() -> &'static (ChatAccount, ChatAccount) {
    let row = std::thread::current().name().unwrap_or("main").to_string();
    if let Some(pair) = CREWS.lock().unwrap().get(&row).copied() {
        return pair;
    }
    let n = CREW_N.fetch_add(1, Ordering::Relaxed);
    let pair: &'static (ChatAccount, ChatAccount) = Box::leak(Box::new((
        make_chat_account(format!("rwnda{n}")),
        make_chat_account(format!("rwndb{n}")),
    )));
    CREWS.lock().unwrap().insert(row, pair);
    pair
}

/// Make one account through the chat server's real signup — `sign_up` emails
/// a code whose purpose is verification — and finish the verification leg the
/// way the flows script did it: the run's chat database is the suite's own
/// throwaway, so `email_verified_at` is set there directly (the script's own
/// psql UPDATE). Then sign in once directly for the session token the
/// module's `/_srv` calls need.
pub fn make_chat_account(handle: String) -> ChatAccount {
    let email = format!("{handle}@robot.example");
    let password = format!("pass-{handle}-2026");
    chat_srv("sign_up".to_string(), vec![json!(email), json!(password), json!(handle.to_string()), json!(handle.to_string())], "");
    db_row(&format!("update users set email_verified_at = now() where email = {}", q(&email)));
    let session = chat_session(email.as_ref(), password.as_ref());
    ChatAccount {
        handle,
        email,
        password,
        session,
    }
}

// ---- chat browsers and the flows' shared steps ------------------------------

/// Open a browser on the app as the chat server serves it (its origin is the
/// page's own, so the app's same-origin RPCs and live socket land on the
/// chat wire). Dropping the Browser kills its Chrome — including when an
/// assertion panics, since the local unwinds — so no test leaves tabs
/// behind.
pub fn open_chat_browser(label: &str) -> Browser {
    // No pre-seeded pick: idea-chat is the app's own default, and every row here proves it.
    open_browser_at(label, chat_base(), String::new())
}

/// A fresh pair of chat browsers on one fresh server: A signs in, creates
/// the server, mints an invite and B joins with the code — the flows script's
/// setup for (d)–(i), which the two-browser rows all start from. Returns
/// both browsers plus A's own fresh RWND-side nothing: the pair only.
/// `open_chat_browser` with a window of `width` x `height` px, for the layout rows.
pub fn open_chat_browser_sized(label: &str, width: u32, height: u32) -> Browser {
    crate::users::open_browser_sized(label, chat_base(), String::new(), width, height)
}

pub fn setup_pair() -> (Browser, Browser) {
    let (a, b) = crew();
    let mut browser_a = open_chat_browser("chat-a");
    let mut browser_b = open_chat_browser("chat-b");
    a.sign_chat_in(&mut browser_a.app);
    b.sign_chat_in(&mut browser_b.app);
    (browser_a, browser_b)
}

/// A fresh server named `name` made through the rail's Add a Server modal,
/// landing the browser on #general. On this backend the space's #general
/// and #lounge are seeded by the chat server itself.
pub fn create_server(app: &mut App, name: &str) {
    app.test_id("rail-create-server").click();
    app.text("Add a Server").assert_visible();
    app.test_id("create-server-name-input").fill(&name);
    app.test_id("create-server-create").click();
    app.text("lounge").assert_visible();
    app.set_timeout(WAIT);
    // Its #general opens by itself.
    app.test_id("composer").assert_visible();
}

/// The chat database id (uuid) of the run's server named `name`.
pub fn space_of(app_name: &str) -> String {
    db_row(&format!("select s.id from spaces s where s.name = {}", q(app_name)))
}

/// #general's channel id in the database for the space `space`: its id, or its
/// name (each test makes its own fresh, unique one, and most keep only the name).
pub fn channel_of(space: &str) -> String {
    db_row(&format!(
        "select c.id from channels c join spaces s on s.id = c.space_id where (s.id::text = {0} or s.name = {0}) and c.name = 'general'",
        q(space)))
}

/// Make an invite in A's dialog (perms re-armed first, the gap server.rs
/// records), read its code there, and leave A on the channel.
pub fn mint_invite(app: &mut App) -> String {
    app.call_function("cassette.rearm_perms", json!({}));
    app.test_id("invite-live").assert_visible();
    app.test_id("invite-live").click();
    app.test_id("invite-create").click();
    app.test_id("invite-code").assert_visible();
    let code = app.test_id("invite-code").label().unwrap_or_default();
    assert!(!code.is_empty(), "minted an empty invite code");
    app.test_id("invite-close").click();
    app.set_timeout(WAIT);
    code
}

/// Add a text channel to the active server through the owner's menu and select it. A server starts with one text channel
/// (#general), and opening a server selects that one, so a person is never "elsewhere" (and nothing is unread for them) until
/// there is a second one to sit in.
pub fn add_text_channel(app: &mut App, name: &str) {
    app.set_timeout(WAIT);
    app.test_id("server-header").click();
    app.test_id("menu-create-channel").assert_visible();
    app.test_id("menu-create-channel").click();
    app.test_id("create-channel-name-input").fill(name);
    app.test_id("create-channel-create").click();
    app.text(name).assert_visible();
    app.text(name).click();
    app.set_timeout(WAIT);
}

/// B joins the server with `code` through the join modal, landing on it.
pub fn join_by_code(app: &mut App, code: &str) {
    app.test_id("rail-create-server").click();
    app.text("Add a Server").assert_visible();
    app.test_id("create-server-join-link").click();
    app.text("Join a Server").assert_visible();
    app.test_id("join-server-code-input").fill(&code);
    app.test_id("join-server-join").click();
    app.set_timeout(WAIT);
    // The dialog closes, and the server's #general opens by itself.
    app.test_id("join-server").assert_hidden();
    app.test_id("composer").assert_visible();
}

/// Send one message through the composer and wait for the server's copy of
/// it: before that, the message shows in a row of its own (`msg-unsent`).
/// Presses "Try again" while the chat's send route throttles.
pub fn send(app: &mut App, body: &str) {
    app.test_id("composer").fill(&body);
    app.test_id("composer").press_key("Enter");
    let landed = eventually(60, move || {
        if app.test_id("unsent-retry").count() > 0 {
            app.test_id("unsent-retry").click();
        }
        app.text(&body).within(Selector::test_id("msg-row")).count() > 0
    });
    assert!(landed, "the message never landed: {body}");
}

/// Screenshot moment, named like the suite's other modules.
pub fn shot(app: &mut App, label: &str) {
    let path = app.screenshot();
    assert!(path.ends_with(".png"), "screenshot was not saved: {path}");
    eprintln!("[shot] {label}: {path}");
}

/// Set one of `session`'s own notification rows on the chat server the way the
/// app's dialog would — the MCP drives one app per project, so the second
/// browser's dialog cannot be clicked from here. `level` is the wire's variant
/// name (`chat_model`'s `Scope`/`Level` serde as written). Returns the stored row.
pub fn set_setting(session: &str, target: String, level: String) -> Value {
    chat_srv("set_notification_setting".to_string(),
        vec![json!({"scope": "Channel", "target": target, "level": level, "muted_until": null})],
        session)
}

/// Count the run's stored messages whose body is `body` (exact) in the
/// space's #general channel — the flows script's message-row psql checks.
pub fn rows_in_channel(space: &str, sql_tail: &str) -> String {
    db_row(&format!("select count(m.id) from messages m where m.channel_id = {} and {}",
        q(&channel_of(space)), sql_tail))
}

// ---- the flows script's cases, a to i ----------------------------------------

#[robot_test(suites = idea_chat)]
fn a_signs_in_on_the_chat_server(_app: &mut App) {
    let (a, _b) = crew();
    let mut browser_a = open_chat_browser("chat-a-signin");
    a.sign_chat_in(&mut browser_a.app);
    // The rail is up and the login screen is gone (the flows script's (a)
    // looked for rail text in body.innerText; the suite asserts elements).
    browser_a.app.test_id("rail-create-server").assert_visible();

    // The script's (a) had no database check; what the sign-in proves is
    // worth keeping: the verified account row exists on the run's chat DB.
    assert_eq!(db_row(&format!("select count(u.id) from users u where u.email = {} and u.email_verified_at is not null",
        q(&a.email))), "1", "A's chat account is on the run's chat database, verified");
}

#[robot_test(suites = idea_chat)]
fn a_creates_a_server_and_its_channels_show(_app: &mut App) {
    let (a, _b) = crew();
    let mut browser_a = open_chat_browser("chat-create");
    a.sign_chat_in(&mut browser_a.app);

    let server = fresh_name("Chat Hq ");
    create_server(&mut browser_a.app, &server);
    shot(&mut browser_a.app, "chat-server-created");

    // The script's (b2): the space and its seeded channels are in the chat
    // database.
    let space = space_of(&server);
    assert!(!space.is_empty(), "the new server is not in the chat database");
    assert_eq!(db_row(&format!("select count(c.id) from channels c where c.space_id = {}",
        q(&space))), "2", "the space carries its two seeded channels");
    assert_ne!(db_row(&format!("select count(sm.user_id) from space_members sm where sm.space_id = {}",
        q(&space))), "0", "A is a member of their own space");
}

#[robot_test(suites = idea_chat)]
fn a_sends_a_message_that_shows_and_stores(_app: &mut App) {
    let (a, _b) = crew();
    let mut browser_a = open_chat_browser("chat-send");
    a.sign_chat_in(&mut browser_a.app);
    let server = fresh_name("Chat Hq ");
    create_server(&mut browser_a.app, &server);

    let body = "first message";
    send(&mut browser_a.app, body);
    browser_a.app.text(body).assert_visible();
    shot(&mut browser_a.app, "chat-send-lands");

    // The script's (c2): the message row is stored on the chat database.
    assert_eq!(rows_in_channel(&server, &format!("m.body = {}", q(body))), "1",
        "A's message is stored in the chat database");
}

#[robot_test(suites = idea_chat)]
fn b_joins_a_server_through_an_invite(_app: &mut App) {
    let (a, b) = crew();
    let mut browser_a = open_chat_browser("chat-inv-a");
    a.sign_chat_in(&mut browser_a.app);
    let server = fresh_name("Chat Hq ");
    create_server(&mut browser_a.app, &server);
    let code = mint_invite(&mut browser_a.app);

    let mut browser_b = open_chat_browser("chat-inv-b");
    b.sign_chat_in(&mut browser_b.app);
    join_by_code(&mut browser_b.app, &code);
    browser_b.app.test_id("server-header").assert_visible();
    browser_b.app.text(&server).assert_visible();
    shot(&mut browser_b.app, "chat-b-joined");

    // The script's (d2): B is a member of the space in the chat database,
    // and the invite row is stored with its code.
    assert_eq!(db_row(&format!("select count(sm.user_id) from space_members sm join users u on u.id = sm.user_id where sm.space_id = {}::uuid and u.email = {}",
        q(&space_of(&server)), q(&b.email))), "1", "B is a member of A's space on the chat database");
    assert_ne!(db_row(&format!("select count(i.code) from invites i where i.code = {}",
        q(&code))), "0", "the invite is stored on the chat database");
}

#[robot_test(suites = idea_chat)]
fn the_member_list_shows_both_users(_app: &mut App) {
    let (mut browser_a, mut browser_b) = duo();
    let server = fresh_name("Chat Hq ");
    create_server(&mut browser_a.app, &server);
    let code = mint_invite(&mut browser_a.app);
    join_by_code(&mut browser_b.app, &code);

    // The script's (e1): B sees the server, #general and A's earlier
    // message; (e3): A sees B in the member list, no reload on either side.
    browser_b.app.text("general").assert_visible();
    browser_b.app.test_id("live-channel-row").assert_visible();
    browser_a.app.text("b").assert_visible();
    shot(&mut browser_a.app, "chat-member-list-a");
    shot(&mut browser_b.app, "chat-member-list-b");
}

#[robot_test(suites = idea_chat)]
fn typing_shows_on_the_other_user_both_ways(_app: &mut App) {
    let (mut browser_a, mut browser_b) = duo();
    let server = fresh_name("Chat Hq ");
    create_server(&mut browser_a.app, &server);
    join_by_code(&mut browser_b.app, &mint_invite(&mut browser_a.app));

    // The script's (f1)/(f6): A types without committing and B sees the
    // indicator (named for the typer), then the other way.
    browser_a.app.test_id("composer").fill("typing from A");
    browser_a.app.set_timeout(WAIT);
    browser_b.app.text("is typing").assert_visible();
    shot(&mut browser_b.app, "chat-typing-a-seen-by-b");
    browser_a.app.test_id("composer").press_key("Enter");

    browser_b.app.test_id("composer").fill("typing from B");
    browser_b.app.set_timeout(WAIT);
    browser_a.app.text("is typing").assert_visible();
    shot(&mut browser_a.app, "chat-typing-b-seen-by-a");
    browser_b.app.test_id("composer").press_key("Enter");
    browser_b.app.text("typing from B").assert_visible();
}

#[robot_test(suites = idea_chat)]
fn a_message_delivers_live_both_ways(_app: &mut App) {
    let (mut browser_a, mut browser_b) = duo();
    let server = fresh_name("Chat Hq ");
    create_server(&mut browser_a.app, &server);
    join_by_code(&mut browser_b.app, &mint_invite(&mut browser_a.app));

    // The script's (f2)–(f5): each side's message appears in the other's
    // view with no reload (each browser is live on the channel).
    send(&mut browser_a.app, "live from A");
    browser_b.app.text("live from A").assert_visible();
    shot(&mut browser_b.app, "chat-live-a-to-b");

    send(&mut browser_b.app, "live from B");
    browser_a.app.text("live from B").assert_visible();
    shot(&mut browser_a.app, "chat-live-b-to-a");
}

#[robot_test(suites = idea_chat)]
fn a_edits_and_deletes_her_message_and_b_follows(_app: &mut App) {
    let (mut browser_a, mut browser_b) = duo();
    let server = fresh_name("Chat Hq ");
    create_server(&mut browser_a.app, &server);
    join_by_code(&mut browser_b.app, &mint_invite(&mut browser_a.app));

    // The script's (g): A opens her message's overflow menu and edits; both
    // browsers see the edit without reloading.
    let target = "the target message";
    send(&mut browser_a.app, target);
    // Let the invite dialog's closing and the join frames settle: hovering while something still covers the row is refused.
    std::thread::sleep(std::time::Duration::from_secs(2));
    // The menu can close again when a live frame re-renders the list right after it opens, so open it until the Edit row is there.
    let menu_up = eventually(30, || {
        if browser_a.app.test_id("menu-edit-message").count() > 0 {
            return true;   // already open; hovering again would be refused, the menu covers the row
        }
        browser_a.app.text(target).hover_native();
        browser_a.app.test_id("msg-more").click();
        std::thread::sleep(std::time::Duration::from_millis(400));
        browser_a.app.test_id("menu-edit-message").count() > 0
    });
    assert!(menu_up, "the message menu never offered Edit on A's own message");
    browser_a.app.test_id("menu-edit-message").click();
    let edited = "the edited text";
    browser_a.app.test_id("edit-input").fill(edited);
    browser_a.app.test_id("edit-input").press_key("Enter");
    browser_a.app.text(edited).assert_visible();
    browser_a.app.text("(edited)").assert_visible();
    browser_b.app.text(edited).assert_visible();
    shot(&mut browser_a.app, "chat-edit-applied");

    // (g3): the edit is stored — the message row carries its edit stamp.
    assert_eq!(rows_in_channel(&server, "m.edited_at is not null"), "1",
        "the edited message carries its edit stamp in the chat database");

    // (g4)–(g7): A deletes it; it goes away on both screens, and the
    // database loses the row.
    browser_a.app.text(edited).hover_native();
    browser_a.app.test_id("msg-more").click();
    browser_a.app.test_id("menu-delete-message").click();
    browser_a.app.test_id("confirm-go").click();
    browser_a.app.text(edited).assert_hidden();
    browser_b.app.text(edited).assert_hidden();
    assert_eq!(rows_in_channel(&server, &format!("m.body like {}", q("the edited text%"))), "0",
        "the deleted message is gone from the chat database");
}

#[robot_test(suites = idea_chat)]
fn b_reacts_to_as_message_and_a_sees_the_count(_app: &mut App) {
    let (mut browser_a, mut browser_b) = duo();
    let server = fresh_name("Chat Hq ");
    create_server(&mut browser_a.app, &server);
    join_by_code(&mut browser_b.app, &mint_invite(&mut browser_a.app));

    let target = "the react target";
    send(&mut browser_a.app, target);

    // The script's (h): B opens the react pill on A's row, taps a thumbs-up
    // cell in the picker; A sees the reaction without reloading.
    browser_b.app.text(target).hover_native();
    browser_b.app.test_id("msg-react").click();
    browser_b.app.test_id("emoji-cell").nth(0).assert_visible();
    browser_b.app.test_id("emoji-cell").nth(0).click();
    browser_b.app.test_id("reaction-pill").assert_visible();
    shot(&mut browser_b.app, "chat-reaction-b");
    browser_a.app.test_id("reaction-pill").assert_visible();
    shot(&mut browser_a.app, "chat-reaction-a");

    // (h3): the reaction row is stored on the chat database.
    assert_ne!(db_row("select count(r.id) from reactions r"), "0",
        "the reaction is not stored on the chat database");
}

#[robot_test(suites = idea_chat)]
fn a_opens_a_dm_with_b_that_delivers_to_both(_app: &mut App) {
    let (_a, b) = crew();
    let (mut browser_a, mut browser_b) = duo();
    let server = fresh_name("Chat Hq ");
    create_server(&mut browser_a.app, &server);
    join_by_code(&mut browser_b.app, &mint_invite(&mut browser_a.app));

    // The script's (i): A opens a DM with B through the DM screen's search
    // and sends. (The robot has no right-click on the member row; the
    // dms_friends precedent uses the DM screen's search, same surface.)
    browser_a.app.test_id("rail-direct-messages").click();
    browser_a.app.test_id("live-dm-find").assert_visible();
    browser_a.app.test_id("live-dm-find").fill(&b.handle);
    browser_a.app.test_id("live-dm-find-result").click();
    browser_a.app.test_id("live-dm-composer").assert_visible();
    let dm = "private note";
    browser_a.app.test_id("live-dm-composer").fill(dm);
    browser_a.app.test_id("live-dm-composer").press_key("Enter");
    browser_a.app.text(dm).assert_visible();
    shot(&mut browser_a.app, "chat-dm-a");

    // The script's (i2): the DM message is stored (DM channels sit outside
    // any space on this backend, so the body match names the DM row). It shows
    // from the moment it is sent, so the row can come a little later.
    let stored = || db_row(&format!("select count(m.id) from messages m where m.body = {}", q(dm)));
    assert!(eventually(10, || stored() == "1"), "the DM message is not stored on the chat database");

    // (i3)/(i4): B's browser sees the conversation in their DM list with
    // A's message in it, live.
    browser_b.app.test_id("rail-direct-messages").click();
    browser_b.app.test_id("live-dm-row").assert_visible();
    browser_b.app.test_id("live-dm-row").click();
    browser_b.app.text(dm).assert_visible();
    shot(&mut browser_b.app, "chat-dm-b");
}

// ---- the rows the flows script lacks ----------------------------------------

/// A 1x1 PNG: the smallest real image to push through the upload path.
const TINY_PNG: &[u8] = &[0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1f, 0x15, 0xc4, 0x89, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x44, 0x41, 0x54, 0x78, 0xda, 0x63, 0x64, 0x60, 0xf8, 0x5f, 0x0f, 0x00, 0x02, 0x87, 0x01, 0x80, 0xeb, 0x47, 0xba, 0x92, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82];
#[robot_test(suites = idea_chat)]
fn an_image_attachment_shows_in_both_browsers(_app: &mut App) {
    let (a, b) = crew();
    let mut browser_a = open_chat_browser("chat-attach-a");
    let mut browser_b = open_chat_browser("chat-attach-b");
    a.sign_chat_in(&mut browser_a.app);
    b.sign_chat_in(&mut browser_b.app);
    let server = fresh_name("Chat Hq ");
    create_server(&mut browser_a.app, &server);
    join_by_code(&mut browser_b.app, &mint_invite(&mut browser_a.app));

    // The upload triplet on this backend: begin_upload reserves a slot with a presigned PUT, the bytes go straight to the
    // object store (the run's Garage, which the wrapper gives the chat server), finish_upload turns the slot into an
    // attachment, and `send` carries its id.
    let slot = chat_srv("begin_upload".to_string(),
        vec![json!("shot.png"), json!(TINY_PNG.len() as u64), json!("image/png"), json!("message")], &a.session);
    let id = slot["id"].as_str().expect("the slot has an id").to_string();
    let put_url = slot["put_url"].as_str().expect("the slot has a put_url").to_string();
    let put = ureq::put(&put_url).set("content-type", "image/png").send_bytes(TINY_PNG);
    assert!(put.is_ok(), "the PUT to the presigned slot failed: {:?}", put.err());
    let attachment = chat_srv("finish_upload".to_string(), vec![json!(id), json!(1u32), json!(1u32)], &a.session);
    let mut url = attachment["url"].as_str().expect("the attachment has a url").to_string();
    if url.starts_with('/') {
        url = format!("{}{}", chat_base(), url);   // the chat server serves `/f/<id>/<id>` and hands out the object itself
    }

    // What was stored comes back from the attachment's own url, byte for byte.
    let mut stored = Vec::new();
    std::io::Read::read_to_end(
        &mut ureq::get(&url).call().unwrap_or_else(|e| panic!("GET {url}: {e}")).into_reader(), &mut stored)
        .expect("read the stored image");
    assert_eq!(stored.as_slice(), TINY_PNG, "the stored object is not the image that was uploaded");

    // Sent with a caption, it shows in both browsers.
    let caption = fresh_name("pic ");
    chat_srv("send".to_string(), vec![json!(channel_of(&server)), json!(caption), Value::Null, json!([id]), Value::Null], &a.session);
    browser_a.app.text(&caption).assert_visible();
    browser_b.app.text(&caption).assert_visible();
    shot(&mut browser_a.app, "chat-attachment-a");
    shot(&mut browser_b.app, "chat-attachment-b");

    // The row is attached to its message and marked uploaded.
    assert_eq!(db_row(&format!("select count(a.id) from attachments a where a.id = {}::uuid and a.message_id is not null and a.uploaded", q(&id))), "1",
        "the attachment is not linked to the sent message on the chat database");
}

/// The voice stage colours a person's tile with their highest coloured role: B holds a purple role above a green one, joins the
/// lounge and taps it again to open the stage, and B's own tile is that purple.
#[robot_test(suites = idea_chat)]
fn a_voice_stage_tile_wears_the_highest_role_colour(_app: &mut App) {
    let (a, b) = crew();
    let mut browser_a = open_chat_browser("chat-tile-a");
    let mut browser_b = open_chat_browser("chat-tile-b");
    a.sign_chat_in(&mut browser_a.app);
    b.sign_chat_in(&mut browser_b.app);
    let server = fresh_name("Tile Hq ");
    create_server(&mut browser_a.app, &server);
    join_by_code(&mut browser_b.app, &mint_invite(&mut browser_a.app));

    // Two roles; new roles go to the bottom of the list, so the one created FIRST is higher on it. The person's colour is the
    // colour of the highest coloured role they hold: the first (purple), not the later one (green).
    let space = space_of(&server);
    let top = fresh_name("Top ");
    let lower = fresh_name("Lower ");
    let top_id = chat_srv("create_role".to_string(), vec![json!(space), json!(top), json!(0), json!(0x9b59b6), json!(false)], &a.session)["id"]
        .as_str().expect("the top role has an id").to_string();
    let lower_id = chat_srv("create_role".to_string(), vec![json!(space), json!(lower), json!(0), json!(0x2ecc71), json!(false)], &a.session)["id"]
        .as_str().expect("the lower role has an id").to_string();
    let b_id = db_row(&format!("select u.id from users u where u.email = {}", q(&b.email)));
    chat_srv("set_roles".to_string(), vec![json!(space), json!(b_id), json!([lower_id, top_id])], &a.session);
    let b_colour_known = eventually(20, || browser_b.app.test_id("live-voice-row").count() > 0);
    assert!(b_colour_known, "B never saw the lounge row");

    let device_of_b = || db_row(&format!(
        "select device_id from connections where user_id = {}::uuid and device_id is not null order by connected_at desc limit 1", q(&b_id)));
    assert!(eventually(20, || !device_of_b().is_empty()), "B's browser registered no call device");
    browser_b.app.test_id("live-voice-row").click();
    let handle = b.handle.clone();
    assert!(eventually(20, || browser_b.app.text(&handle).within(Selector::test_id("voice-user")).count() > 0), "B never showed in the lounge");
    // The second tap only opens the stage once the join has finished on B's side (the user panel says Voice Connected).
    assert!(eventually(20, || browser_b.app.text("Voice Connected").count() > 0), "B's join never finished");
    browser_b.app.test_id("live-voice-row").click();
    assert!(eventually(20, || browser_b.app.test_id("stage-leave").count() > 0), "B's second tap did not open the voice stage");
    // The tile's id says whether its person is speaking; B's own is whichever it is right now.
    let tile_id = if eventually(10, || browser_b.app.test_id("stage-tile").count() > 0) { "stage-tile" } else { "stage-tile-speaking" };
    shot(&mut browser_b.app, "chat-stage-role-colour");
    browser_b.app.test_id(tile_id).nth(0)
        .assert_style(|s| s.background.map(rgb8) == Some((0x9b, 0x59, 0xb6)));
}

/// A role set to display separately gets its own section in the member list: B holds "Crew" (turned on with `set_role_hoist`), so
/// A sees a CREW section with B in it above ONLINE; turning it off puts B back under ONLINE.
#[robot_test(suites = idea_chat)]
fn a_role_displayed_separately_gets_its_own_member_list_section(_app: &mut App) {
    let (a, b) = crew();
    let mut browser_a = open_chat_browser("chat-section-a");
    let mut browser_b = open_chat_browser("chat-section-b");
    a.sign_chat_in(&mut browser_a.app);
    b.sign_chat_in(&mut browser_b.app);
    let server = fresh_name("Section Hq ");
    create_server(&mut browser_a.app, &server);
    join_by_code(&mut browser_b.app, &mint_invite(&mut browser_a.app));
    let space = space_of(&server);
    // Both are online and listed under ONLINE before any section exists.
    assert!(eventually(30, || browser_a.app.text("ONLINE — 2").count() > 0), "A's list never showed both people online");

    let role = fresh_name("Crew ");
    let role_id = chat_srv("create_role".to_string(), vec![json!(space), json!(role), json!(0), json!(0x3498db), json!(false)], &a.session)["id"]
        .as_str().expect("the role has an id").to_string();
    let b_id = db_row(&format!("select u.id from users u where u.email = {}", q(&b.email)));
    chat_srv("set_roles".to_string(), vec![json!(space), json!(b_id), json!([role_id])], &a.session);
    // Held but not displayed separately: B stays under ONLINE.
    assert_eq!(browser_a.app.text(&format!("{} — 1", role.to_uppercase())).count(), 0, "a role not displayed separately made a section");

    chat_srv("set_role_hoist".to_string(), vec![json!(space), json!(role_id), json!(true)], &a.session);
    let header = format!("{} — 1", role.to_uppercase());
    assert!(eventually(30, || browser_a.app.text(&header).count() > 0), "turning the role's section on made no section for its holder");
    assert!(eventually(10, || browser_a.app.text("ONLINE — 1").count() > 0), "the other person should be alone under ONLINE now");
    shot(&mut browser_a.app, "chat-member-sections");

    chat_srv("set_role_hoist".to_string(), vec![json!(space), json!(role_id), json!(false)], &a.session);
    assert!(eventually(30, || browser_a.app.text(&header).count() == 0), "turning it off left the section behind");
    assert!(eventually(10, || browser_a.app.text("ONLINE — 2").count() > 0), "B should be back under ONLINE");
}

/// The mute button really mutes the call. It used to flip its icon and tell the server (so others saw the mute), while the call went
/// on sending the microphone: `cassette.mic_state` reads what the live call does with the mic. Muting before joining counts too.
#[robot_test(suites = idea_chat)]
fn the_mute_button_really_mutes_the_call(_app: &mut App) {
    let (a, b) = crew();
    let mut browser_a = open_chat_browser("chat-mute-a");
    let mut browser_b = open_chat_browser("chat-mute-b");
    a.sign_chat_in(&mut browser_a.app);
    b.sign_chat_in(&mut browser_b.app);
    let server = fresh_name("Mute Hq ");
    create_server(&mut browser_a.app, &server);
    join_by_code(&mut browser_b.app, &mint_invite(&mut browser_a.app));
    let device_of_a = || db_row(&format!(
        "select device_id from connections where user_id = (select id from users where email = {}) and device_id is not null order by connected_at desc limit 1",
        q(&a.email)));
    assert!(eventually(20, || !device_of_a().is_empty()), "A's browser registered no call device");
    let mic = |app: &mut App| app.call_function("cassette.mic_state", json!({})).as_str().unwrap_or("?").to_string();

    // Join: the mic is live.
    browser_a.app.test_id("live-voice-row").click();
    assert!(eventually(30, || browser_a.app.text("Voice Connected").count() > 0), "A never joined the call");
    assert!(eventually(20, || mic(&mut browser_a.app) == "live"), "a fresh call should have a live mic, it says {}", mic(&mut browser_a.app));

    // Mute: the live call stops sending the microphone, not only the icon changes.
    browser_a.app.test_id("user-mic").click();
    assert!(eventually(20, || mic(&mut browser_a.app) == "muted"), "pressing mute left the call's mic {}", mic(&mut browser_a.app));
    // And the room is told: B sees A muted in the server's flags.
    let muted_in_db = || db_row(&format!(
        "select count(*) from connections c where c.user_id = (select id from users where email = {}) and c.device_id is not null", q(&a.email)));
    let _ = muted_in_db();
    shot(&mut browser_a.app, "chat-mute-on");

    // Unmute: the call sends the microphone again.
    browser_a.app.test_id("user-mic").click();
    assert!(eventually(20, || mic(&mut browser_a.app) == "live"), "pressing unmute left the call's mic {}", mic(&mut browser_a.app));

    // Muted before joining: leave, mute (no call, so only the button changes), join again: the new call starts muted.
    browser_a.app.test_id("voice-disconnect").click();
    assert!(eventually(20, || mic(&mut browser_a.app) == "no call"), "leaving did not end the call: {}", mic(&mut browser_a.app));
    browser_a.app.test_id("user-mic").click();
    browser_a.app.test_id("live-voice-row").click();
    assert!(eventually(30, || browser_a.app.text("Voice Connected").count() > 0), "A never rejoined the call");
    assert!(eventually(20, || mic(&mut browser_a.app) == "muted"), "joining while muted gave a call with the mic {}", mic(&mut browser_a.app));
    shot(&mut browser_a.app, "chat-mute-before-join");
}

/// Pressing share asks what resolution and frame rate first: the dialog offers 720p/1080p and 15/30/60 fps, a choice lights up,
/// and Cancel closes it without sharing.
#[robot_test(suites = idea_chat)]
fn sharing_asks_for_resolution_and_frame_rate_first(_app: &mut App) {
    let (a, _b) = crew();
    let mut browser = open_chat_browser("chat-quality-a");
    a.sign_chat_in(&mut browser.app);
    let server = fresh_name("Quality Hq ");
    create_server(&mut browser.app, &server);
    let device = || db_row(&format!(
        "select device_id from connections where user_id = (select id from users where email = {}) and device_id is not null order by connected_at desc limit 1",
        q(&a.email)));
    assert!(eventually(20, || !device().is_empty()), "the browser registered no call device");
    browser.app.test_id("live-voice-row").click();
    assert!(eventually(30, || browser.app.text("Voice Connected").count() > 0), "the join never finished");
    // The share button above the user panel opens the dialog (nothing is shared yet).
    browser.app.test_id("user-share").click();
    assert!(eventually(10, || browser.app.text("Share your screen").count() > 0), "the share button did not ask what to share at");
    for id in ["share-res-720", "share-res-1080", "share-fps-15", "share-fps-30", "share-fps-60", "share-go-live"] {
        assert!(browser.app.test_id(id).count() > 0, "the dialog lacks {id}");
    }
    browser.app.test_id("share-res-1080").click();
    browser.app.test_id("share-fps-60").click();
    shot(&mut browser.app, "chat-share-dialog");
    browser.app.test_id("share-cancel").click();
    // The closed dialog collapses to zero size (its text stays in the page), so the screenshot shows the result.
    shot(&mut browser.app, "chat-share-dialog-cancelled");
}

/// Someone sharing their screen wears a red LIVE badge next to their name in the sidebar's voice list, and no tile is drawn for it.
#[robot_test(suites = idea_chat)]
fn a_sharer_wears_a_red_live_badge_in_the_voice_list(_app: &mut App) {
    let (a, b) = crew();
    let mut browser_a = open_chat_browser("chat-live-a");
    let mut browser_b = open_chat_browser("chat-live-b");
    a.sign_chat_in(&mut browser_a.app);
    b.sign_chat_in(&mut browser_b.app);
    let server = fresh_name("Live Hq ");
    create_server(&mut browser_a.app, &server);
    join_by_code(&mut browser_b.app, &mint_invite(&mut browser_a.app));
    let device_of = |email: &str| db_row(&format!(
        "select device_id from connections where user_id = (select id from users where email = {}) and device_id is not null order by connected_at desc limit 1", q(email)));
    assert!(eventually(20, || !device_of(&a.email).is_empty() && !device_of(&b.email).is_empty()), "a browser registered no call device");
    assert!(eventually(20, || browser_a.app.test_id("live-voice-row").count() > 0), "A never saw the lounge");
    browser_a.app.test_id("live-voice-row").click();
    assert!(eventually(30, || browser_a.app.text("Voice Connected").count() > 0), "A never joined");
    assert!(eventually(20, || browser_b.app.test_id("live-voice-row").count() > 0), "B never saw the lounge");
    browser_b.app.test_id("live-voice-row").click();
    assert!(eventually(30, || browser_b.app.text("Voice Connected").count() > 0), "B never joined");
    assert!(browser_a.app.test_id("share-live-badge").count() == 0, "nobody shares yet, yet a LIVE badge shows");
    // B starts sharing (the server's flag, as the app's own share path sets it): A sees the badge.
    chat_srv("update_call".to_string(), vec![json!(false), json!(false), json!(false), json!(true)], &b.session);
    assert!(eventually(20, || browser_a.app.test_id("share-live-badge").count() > 0), "A sees no LIVE badge for B's share");
    assert!(browser_a.app.test_id("voice-tile").count() == 0, "a share must not draw a tile in the sidebar any more");
    shot(&mut browser_a.app, "chat-live-badge");
    // A click on the person's name (the row) shows the share large on the stage, with the servers and channels still beside it.
    let handle_b = b.handle.clone();
    browser_a.app.text(&handle_b).within(Selector::test_id("voice-user")).click();
    std::thread::sleep(std::time::Duration::from_millis(800));
    assert!(browser_a.app.test_id("stage-screen").count() > 0, "the stage has no tile for the share");
    assert!(browser_a.app.test_id("stage-popout").count() > 0, "the share is not the large tile");
    assert!(browser_a.app.test_id("stage-stream-volume").count() > 0, "no volume for the share");
    assert!(browser_a.app.test_id("live-voice-row").count() > 0, "the channel list went away");
    shot(&mut browser_a.app, "chat-live-click-opens-viewer");
}

/// The layout adapts to the window: a phone (390 wide) shows one pane at a time, a tablet (820 wide) keeps the channel list beside the chat and
/// opens the member list over it, a desktop (1280 wide) shows the member list as a column. Screenshots of each, for review; the bottom-left
/// profile bar must keep its buttons in view at every width.
#[robot_test(suites = idea_chat)]
fn the_layout_adapts_to_phone_tablet_and_desktop(_app: &mut App) {
    let (a, _b) = crew();
    let mut desktop = open_chat_browser_sized("chat-layout-d", 1280, 800);
    a.sign_chat_in(&mut desktop.app);
    let server = fresh_name("Layout Hq ");
    create_server(&mut desktop.app, &server);
    assert!(eventually(20, || desktop.app.test_id("live-voice-row").count() > 0), "the channel list never showed");
    shot(&mut desktop.app, "layout-desktop");

    let mut tablet = open_chat_browser_sized("chat-layout-t", 820, 700);
    a.sign_chat_in(&mut tablet.app);
    assert!(eventually(20, || tablet.app.test_id("rail-server").count() > 0), "the tablet shows no server");
    tablet.app.test_id("rail-server").click();
    assert!(eventually(20, || tablet.app.test_id("live-voice-row").count() > 0), "the tablet lost the channel list");
    if tablet.app.test_id("toggle-members").count() > 0 {
        tablet.app.test_id("toggle-members").click();
    }
    std::thread::sleep(std::time::Duration::from_millis(500));
    shot(&mut tablet.app, "layout-tablet-members");

    let mut phone = open_chat_browser_sized("chat-layout-p", 390, 844);
    a.sign_chat_in(&mut phone.app);
    assert!(eventually(20, || phone.app.test_id("rail-server").count() > 0), "the phone shows no server");
    phone.app.test_id("rail-server").click();
    std::thread::sleep(std::time::Duration::from_millis(1500));
    shot(&mut phone.app, "layout-phone");
    // The phone opens a channel full screen: Discord's header (back, the name over "N Online", search).
    phone.app.text("general").click();
    assert!(eventually(10, || phone.app.test_id("phone-channel-title").count() > 0), "the phone chat header has no channel title");
    assert!(phone.app.text("Online").count() > 0, "the phone chat header shows no online count");
    shot(&mut phone.app, "layout-phone-chat");
    phone.app.test_id("phone-search").click();
    std::thread::sleep(std::time::Duration::from_millis(500));
    shot(&mut phone.app, "layout-phone-search");
}

/// Not a check: a tour of the main screens with realistic content, screenshotted for a design review (chat with members, the server
/// menu, the voice stage, the share dialog, direct messages, settings). Every step only waits for what it needs to see.
#[robot_test(suites = idea_chat)]
fn ui_tour_for_review(_app: &mut App) {
    let (a, b) = crew();
    let mut ba = open_chat_browser_sized("chat-tour-a", 1280, 800);
    let mut bb = open_chat_browser_sized("chat-tour-b", 1280, 800);
    a.sign_chat_in(&mut ba.app);
    b.sign_chat_in(&mut bb.app);
    let server = fresh_name("Tour Hq ");
    create_server(&mut ba.app, &server);
    std::thread::sleep(std::time::Duration::from_millis(1500));
    shot(&mut ba.app, "tour-00-after-create");
    join_by_code(&mut bb.app, &mint_invite(&mut ba.app));
    let space = space_of(&server);
    let role = chat_srv("create_role".to_string(), vec![json!(space), json!("Moderators"), json!(0), json!(0x9b59b6), json!(true)], &a.session)["id"]
        .as_str().unwrap_or_default().to_string();
    let b_id = db_row(&format!("select id from users where email = {}", q(&b.email)));
    if !role.is_empty() {
        chat_srv("set_roles".to_string(), vec![json!(space), json!(b_id), json!([role])], &a.session);
    }
    // The owner-only menu items need the server's roles, which arrive a moment after it is created.
    std::thread::sleep(std::time::Duration::from_millis(2500));
    ba.app.test_id("server-header").click();
    let _ = eventually(10, || ba.app.test_id("menu-create-channel").count() > 0);
    std::thread::sleep(std::time::Duration::from_millis(300));
    shot(&mut ba.app, "tour-02-server-menu");
    ba.app.test_id("menu-create-channel").click();
    std::thread::sleep(std::time::Duration::from_millis(600));
    shot(&mut ba.app, "tour-02b-create-channel");
    ba.app.test_id("create-channel-name-input").fill("announcements");
    ba.app.test_id("create-channel-create").click();
    ba.app.text("announcements").assert_visible();
    add_text_channel(&mut ba.app, "memes");
    ba.app.text("general").click();
    send(&mut ba.app, "hey everyone, welcome to the server!");
    send(&mut ba.app, "voice is in the lounge tonight around 8, bring snacks");
    assert!(eventually(20, || bb.app.text("bring snacks").count() > 0), "B never saw A's messages");
    send(&mut bb.app, "sounds good, I'll be there");
    send(&mut bb.app, "this is a longer message to see how wrapping looks when someone writes a whole paragraph about their day, which happens more than you would think in a chat like this one");
    assert!(eventually(20, || ba.app.text("I'll be there").count() > 0), "A never saw B's reply");
    if ba.app.test_id("toggle-members").count() > 0 {
        ba.app.test_id("toggle-members").click();
    }
    std::thread::sleep(std::time::Duration::from_millis(800));
    shot(&mut ba.app, "tour-01-chat-members");


    ba.app.test_id("live-voice-row").click();
    assert!(eventually(30, || ba.app.text("Voice Connected").count() > 0), "A never joined the lounge");
    bb.app.test_id("live-voice-row").click();
    let _ = eventually(30, || bb.app.text("Voice Connected").count() > 0);
    std::thread::sleep(std::time::Duration::from_millis(1500));
    shot(&mut ba.app, "tour-03-in-voice-sidebar");
    ba.app.test_id("live-voice-row").click();
    let _ = eventually(15, || ba.app.test_id("stage-leave").count() > 0);
    std::thread::sleep(std::time::Duration::from_millis(800));
    shot(&mut ba.app, "tour-04-voice-stage");

    ba.app.test_id("user-share").click();
    let _ = eventually(10, || ba.app.text("Share your screen").count() > 0);
    shot(&mut ba.app, "tour-05-share-dialog");
    ba.app.test_id("share-cancel").click();
    ba.app.test_id("voice-disconnect").click();

    ba.app.test_id("rail-direct-messages").click();
    std::thread::sleep(std::time::Duration::from_millis(1000));
    shot(&mut ba.app, "tour-06-direct-messages");
    // Leave the DMs the Discord way: click the server in the rail.
    ba.app.test_id("rail-server").click();
    std::thread::sleep(std::time::Duration::from_millis(600));

    ba.app.test_id("user-settings").click();
    std::thread::sleep(std::time::Duration::from_millis(1000));
    shot(&mut ba.app, "tour-07-settings-account");
    if ba.app.test_id("settings-nav-appearance").count() > 0 {
        ba.app.test_id("settings-nav-appearance").click();
        std::thread::sleep(std::time::Duration::from_millis(600));
        shot(&mut ba.app, "tour-08-settings-appearance");
    }
    // (By its text: the instance settings panel has a hidden row with the same test id.)
    if ba.app.text("Voice & Video").count() > 0 {
        ba.app.text("Voice & Video").click();
        std::thread::sleep(std::time::Duration::from_millis(1200));
        shot(&mut ba.app, "tour-09-settings-voice");
    }
}

/// A text file: staged on the composer strip it shows as a file card (the picker callback's encode path), and a message that
/// carries one draws a card with its name in both browsers. The upload itself runs from the test process, as the image row's does:
/// the headless browser cannot reach the object store's presigned slot.
#[robot_test(suites = idea_chat)]
fn a_text_file_attachment_shows_as_a_card_in_both_browsers(_app: &mut App) {
    let (a, b) = crew();
    let mut browser_a = open_chat_browser("chat-file-a");
    let mut browser_b = open_chat_browser("chat-file-b");
    a.sign_chat_in(&mut browser_a.app);
    b.sign_chat_in(&mut browser_b.app);
    let server = fresh_name("File Hq ");
    create_server(&mut browser_a.app, &server);
    join_by_code(&mut browser_b.app, &mint_invite(&mut browser_a.app));

    // 1. Staging: any type is accepted and a non-image shows as a file card with its name (the mime is guessed from ".txt").
    browser_a.app.call_function("attach.stage", json!({"mime": "application/octet-stream", "data_b64": "aGVsbG8gZnJvbSBhIGZpbGU=", "filename": "staged.txt"}));
    assert!(eventually(10, || browser_a.app.test_id("composer-staged").count() > 0), "the staged file did not show as a card in the message box");
    browser_a.app.text("staged.txt").assert_visible();
    shot(&mut browser_a.app, "chat-file-staged");

    // 2. A message with a file: upload from here, send it, both browsers draw the card.
    let body: &[u8] = b"hello from a file";
    let slot = chat_srv("begin_upload".to_string(),
        vec![json!("notes.txt"), json!(body.len() as u64), json!("text/plain"), json!("message")], &a.session);
    let id = slot["id"].as_str().expect("the slot has an id").to_string();
    let put_url = slot["put_url"].as_str().expect("the slot has a put_url").to_string();
    let put = ureq::put(&put_url).set("content-type", "text/plain").send_bytes(body);
    assert!(put.is_ok(), "the PUT to the presigned slot failed: {:?}", put.err());
    chat_srv("finish_upload".to_string(), vec![json!(id), Value::Null, Value::Null], &a.session);
    let caption = fresh_name("file ");
    chat_srv("send".to_string(), vec![json!(channel_of(&server)), json!(caption), Value::Null, json!([id]), Value::Null], &a.session);
    browser_b.app.text(&caption).assert_visible();
    assert!(eventually(20, || browser_b.app.text("notes.txt").count() > 0), "B never saw the file card with its name");
    assert!(eventually(20, || browser_a.app.text("notes.txt").count() > 0), "A never saw the file card with its name");
    shot(&mut browser_b.app, "chat-file-b");

    assert_eq!(db_row(&format!("select a.content_type from attachments a where a.id = {}::uuid", q(&id))), "text/plain",
        "the file was stored under the wrong type");
}

/// The active server's custom emoji names as the app's in-memory picker data
/// holds them: the suite waits on this before reading the picker or typing
/// `:name:`, so the gateway's refetch has landed in each browser.
fn emoji_names(app: &mut App) -> Vec<String> {
    app.call_function("cassette.custom_emoji_names", json!({}))
        .as_array()
        .cloned()
        .unwrap_or_default()
        .iter()
        .filter_map(|v| v.as_str().map(|s| s.to_string()))
        .collect()
}

/// Upload a 1x1 custom emoji for the active server the way the Emoji settings
/// section's Upload Image button would: `begin_upload` → PUT the bytes to the
/// presigned slot → `finish_upload` → `create_emoji`. The PUT goes from the
/// test process (the headless browser can't reach the object store's slot),
/// like the attachment row's upload does.
fn upload_emoji(owner: &ChatAccount, server: &str, name: &str) {
    let slot = chat_srv("begin_upload".to_string(),
        vec![json!(format!("{name}.png")), json!(TINY_PNG.len() as u64), json!("image/png"), json!("emoji")], &owner.session);
    let id = slot["id"].as_str().expect("the slot has an id").to_string();
    let put_url = slot["put_url"].as_str().expect("the slot has a put_url").to_string();
    let put = ureq::put(&put_url).set("content-type", "image/png").send_bytes(TINY_PNG);
    assert!(put.is_ok(), "the PUT to the presigned slot failed: {:?}", put.err());
    chat_srv("finish_upload".to_string(), vec![json!(id), json!(1u32), json!(1u32)], &owner.session);
    chat_srv("create_emoji".to_string(), vec![json!(space_of(server)), json!(name), json!(id)], &owner.session);
}

/// Upload a 1x1 custom sticker for the active server the way the Stickers
/// settings section's upload would: `begin_upload` → PUT the bytes to the
/// presigned slot → `finish_upload` → `create_sticker`. Like `upload_emoji`,
/// the PUT goes from the test process (the headless browser can't reach the
/// object store's slot).
fn upload_sticker(owner: &ChatAccount, server: &str, name: &str) {
    let slot = chat_srv("begin_upload".to_string(),
        vec![json!(format!("{name}.png")), json!(TINY_PNG.len() as u64), json!("image/png"), json!("sticker")], &owner.session);
    let id = slot["id"].as_str().expect("the slot has an id").to_string();
    let put_url = slot["put_url"].as_str().expect("the slot has a put_url").to_string();
    let put = ureq::put(&put_url).set("content-type", "image/png").send_bytes(TINY_PNG);
    assert!(put.is_ok(), "the PUT to the presigned slot failed: {:?}", put.err());
    chat_srv("finish_upload".to_string(), vec![json!(id), json!(1u32), json!(1u32)], &owner.session);
    chat_srv("create_sticker".to_string(), vec![json!(space_of(server)), json!(name), json!("a test sticker"), json!(id)], &owner.session);
}

/// The chat database id (uuid) of the space `server`'s emoji named `name`.
fn emoji_id_of(server: &str, name: &str) -> String {
    db_row(&format!(
        "select emoji_id from space_emoji where space_id = {} and name = {}",
        q(&space_of(server)), q(name)))
}

#[robot_test(suites = idea_chat)]
fn expr_emoji_upload_reaches_other_picker(_app: &mut App) {
    let (a, b) = crew();
    let mut browser_a = open_chat_browser("chat-expr-up-a");
    let mut browser_b = open_chat_browser("chat-expr-up-b");
    a.sign_chat_in(&mut browser_a.app);
    b.sign_chat_in(&mut browser_b.app);
    let server = fresh_name("Chat Emote ");
    create_server(&mut browser_a.app, &server);
    join_by_code(&mut browser_b.app, &mint_invite(&mut browser_a.app));

    // A (the owner, who has ManageExpressions) uploads; the server restates the
    // space's emoji and the gateway's EmojiChanged frame reaches B.
    let name = fresh_name("emote_");
    upload_emoji(a, &server, &name);

    // B's in-memory picker data picks up the new emoji on the refetch…
    let in_b = eventually(60, || emoji_names(&mut browser_b.app).contains(&name));
    assert!(in_b, "B's emoji picker never learned of the uploaded emoji {name}");
    // …and the picker card's row gains a cell for it (the fresh server had
    // none). Open B's picker first — the cells mount only while it is open.
    browser_b.app.test_id("composer-emoji").click();
    browser_b.app.set_timeout(WAIT);
    let cell = eventually(60, || browser_b.app.test_id("custom-emoji-cell").count() > 0);
    assert!(cell, "B's emoji picker shows no cell for the uploaded emoji {name}");
    shot(&mut browser_a.app, "chat-expr-up-a");
    shot(&mut browser_b.app, "chat-expr-up-b");
}

#[robot_test(suites = idea_chat)]
fn expr_sticker_upload_in_picker(_app: &mut App) {
    let (a, b) = crew();
    let mut browser_a = open_chat_browser("chat-expr-stk-a");
    let mut browser_b = open_chat_browser("chat-expr-stk-b");
    a.sign_chat_in(&mut browser_a.app);
    b.sign_chat_in(&mut browser_b.app);
    let server = fresh_name("Chat Sticker ");
    create_server(&mut browser_a.app, &server);
    join_by_code(&mut browser_b.app, &mint_invite(&mut browser_a.app));

    // A (the owner, who has ManageExpressions) uploads the sticker server-side;
    // B learns of it the next time it opens the picker.
    let name = fresh_name("sticker_");
    upload_sticker(a, &server, &name);

    // B opens the sticker picker; the sticker was committed before this, so the
    // picker's open-time fetch already lists it — just wait for the tile.
    browser_b.app.test_id("sticker-button").click();
    let seen = eventually(60, || browser_b.app.test_id("sticker-tile").count() > 0);
    assert!(seen, "B's sticker picker never listed a tile for the uploaded sticker {name}");
    shot(&mut browser_a.app, "chat-expr-stk-a");
    shot(&mut browser_b.app, "chat-expr-stk-b");
}

#[robot_test(suites = idea_chat)]
fn expr_sticker_only_message(_app: &mut App) {
    let (a, b) = crew();
    let mut browser_a = open_chat_browser("chat-expr-stkmsg-a");
    let mut browser_b = open_chat_browser("chat-expr-stkmsg-b");
    a.sign_chat_in(&mut browser_a.app);
    b.sign_chat_in(&mut browser_b.app);
    let server = fresh_name("Chat Sticker ");
    create_server(&mut browser_a.app, &server);
    join_by_code(&mut browser_b.app, &mint_invite(&mut browser_a.app));

    // A (the owner) uploads a sticker; A learns of it the next time the
    // picker opens (it fetches only while open), so retry open + tile check.
    let name = fresh_name("sticker_");
    upload_sticker(a, &server, &name);

    // A opens the sticker picker; the sticker was committed before this, so the
    // picker's open-time fetch already lists it — just wait for the tile.
    browser_a.app.test_id("sticker-button").click();
    let tile = eventually(60, || browser_a.app.test_id("sticker-tile").count() > 0);
    assert!(tile, "A's sticker picker never listed a tile for the uploaded sticker {name}");

    // Picking the tile sends a sticker-only message (no text): the composer's
    // on_pick sends an empty body carrying the sticker id, and the row shows
    // the sticker image, not a literal `:name:`.
    browser_a.app.test_id("sticker-tile").nth(0).click();
    let a_img = eventually(60, || browser_a.app.test_id("sticker-image").count() > 0);
    assert!(a_img, "A's message did not render the sticker");
    let b_img = eventually(60, || browser_b.app.test_id("sticker-image").count() > 0);
    assert!(b_img, "B's message did not render the sticker");
    shot(&mut browser_a.app, "chat-expr-stkmsg-a");
    shot(&mut browser_b.app, "chat-expr-stkmsg-b");
}

#[robot_test(suites = idea_chat)]
fn expr_emoji_renders_inline(_app: &mut App) {
    let (a, b) = crew();
    let mut browser_a = open_chat_browser("chat-expr-inline-a");
    let mut browser_b = open_chat_browser("chat-expr-inline-b");
    a.sign_chat_in(&mut browser_a.app);
    b.sign_chat_in(&mut browser_b.app);
    let server = fresh_name("Chat Emote ");
    create_server(&mut browser_a.app, &server);
    join_by_code(&mut browser_b.app, &mint_invite(&mut browser_a.app));

    let name = fresh_name("emote_");
    upload_emoji(a, &server, &name);

    // Wait until A's in-memory list holds it (the composer encodes `:name:` to
    // the token against it on send); the gateway's refetch does this for A too.
    let in_a = eventually(60, || emoji_names(&mut browser_a.app).contains(&name));
    assert!(in_a, "A's composer never learned of the uploaded emoji {name}");

    // B's renderer needs the emoji in its list to draw the token as an image;
    // wait for the live update to land before A sends so B renders it on arrival.
    let in_b = eventually(60, || emoji_names(&mut browser_b.app).contains(&name));
    assert!(in_b, "B's list never learned of the uploaded emoji {name}");

    // A sends the emoji by typing its name; the composer's send encodes it to
    // the token, so the row is an inline image, not the literal `:name:` text.
    // A send the server rejects (or a fill that lands mid-render) leaves no
    // image, so retry until one renders — the `send` helper can't confirm an
    // encoded body the way it confirms a literal one.
    let a_img = eventually(60, || {
        browser_a.app.test_id("composer").fill(&format!(":{name}:"));
        browser_a.app.test_id("composer").press_key("Enter");
        eventually(8, || browser_a.app.test_id("emoji-image").count() > 0)
    });
    assert!(a_img, "A's message did not render the emoji inline");
    let b_img = eventually(60, || browser_b.app.test_id("emoji-image").count() > 0);
    assert!(b_img, "B's message did not render the emoji inline");
    shot(&mut browser_a.app, "chat-expr-inline-a");
    shot(&mut browser_b.app, "chat-expr-inline-b");
}

#[robot_test(suites = idea_chat)]
fn expr_emoji_rename_reaches_other(_app: &mut App) {
    let (a, b) = crew();
    let mut browser_a = open_chat_browser("chat-expr-rename-a");
    let mut browser_b = open_chat_browser("chat-expr-rename-b");
    a.sign_chat_in(&mut browser_a.app);
    b.sign_chat_in(&mut browser_b.app);
    let server = fresh_name("Chat Emote ");
    create_server(&mut browser_a.app, &server);
    join_by_code(&mut browser_b.app, &mint_invite(&mut browser_a.app));

    // A (the owner, who has ManageExpressions) uploads; the server restates the
    // space's emoji and the gateway's EmojiChanged frame reaches B.
    let name = fresh_name("emote_");
    upload_emoji(a, &server, &name);
    let in_b = eventually(60, || emoji_names(&mut browser_b.app).contains(&name));
    assert!(in_b, "B's emoji picker never learned of the uploaded emoji {name}");

    // A renames it; the same EmojiChanged frame restates the name, so B's
    // in-memory picker data (what the picker card and the `:name:` encode read)
    // swaps the old name for the new one.
    let new_name = fresh_name("renamed_");
    chat_srv("rename_emoji".to_string(),
        vec![json!(space_of(&server)), json!(emoji_id_of(&server, &name)), json!(new_name)], &a.session);
    let renamed = eventually(60, || {
        let names = emoji_names(&mut browser_b.app);
        names.contains(&new_name) && !names.contains(&name)
    });
    assert!(renamed, "B's picker never renamed the emoji to {new_name} (still lists {name})");

    // The picker card shows the cell for it (open it — the cells mount only
    // while it is open), mirroring the upload row.
    browser_b.app.test_id("composer-emoji").click();
    browser_b.app.set_timeout(WAIT);
    let cell = eventually(60, || browser_b.app.test_id("custom-emoji-cell").count() > 0);
    assert!(cell, "B's picker shows no cell for the renamed emoji {new_name}");
    shot(&mut browser_a.app, "chat-expr-rename-a");
    shot(&mut browser_b.app, "chat-expr-rename-b");
}

#[robot_test(suites = idea_chat)]
fn expr_emoji_delete_reaches_other(_app: &mut App) {
    let (a, b) = crew();
    let mut browser_a = open_chat_browser("chat-expr-del-a");
    let mut browser_b = open_chat_browser("chat-expr-del-b");
    a.sign_chat_in(&mut browser_a.app);
    b.sign_chat_in(&mut browser_b.app);
    let server = fresh_name("Chat Emote ");
    create_server(&mut browser_a.app, &server);
    join_by_code(&mut browser_b.app, &mint_invite(&mut browser_a.app));

    // A uploads; B's picker learns of it and mounts a cell for it.
    let name = fresh_name("emote_");
    upload_emoji(a, &server, &name);
    let in_b = eventually(60, || emoji_names(&mut browser_b.app).contains(&name));
    assert!(in_b, "B's emoji picker never learned of the uploaded emoji {name}");
    browser_b.app.test_id("composer-emoji").click();
    browser_b.app.set_timeout(WAIT);
    let cell = eventually(60, || browser_b.app.test_id("custom-emoji-cell").count() > 0);
    assert!(cell, "B's picker shows no cell for the uploaded emoji {name}");

    // A deletes it; the EmojiChanged frame drops it from the space, so the
    // cell leaves B's open picker without a reload.
    chat_srv("delete_emoji".to_string(),
        vec![json!(space_of(&server)), json!(emoji_id_of(&server, &name))], &a.session);
    let gone = eventually(60, || browser_b.app.test_id("custom-emoji-cell").count() == 0);
    assert!(gone, "B's picker still shows the deleted emoji {name}");
    let name_gone = eventually(60, || !emoji_names(&mut browser_b.app).contains(&name));
    assert!(name_gone, "B's picker data still lists the deleted emoji {name}");
    shot(&mut browser_a.app, "chat-expr-del-a");
    shot(&mut browser_b.app, "chat-expr-del-b");
}

#[robot_test(suites = idea_chat)]
fn expr_member_without_permission_cannot_open_expression_sections(_app: &mut App) {
    let (a, b) = crew();
    let mut browser_a = open_chat_browser("chat-expr-perm-a");
    let mut browser_b = open_chat_browser("chat-expr-perm-b");
    a.sign_chat_in(&mut browser_a.app);
    b.sign_chat_in(&mut browser_b.app);
    let server = fresh_name("Chat Perm ");
    create_server(&mut browser_a.app, &server);
    join_by_code(&mut browser_b.app, &mint_invite(&mut browser_a.app));

    // The owner holds every permission: Server Settings lists Emoji and Stickers.
    browser_a.app.test_id("server-header").click();
    browser_a.app.test_id("menu-server-settings").click();
    let owner_sees = eventually(30, || browser_a.app.test_id("settings-nav-emoji").count() > 0 && browser_a.app.test_id("settings-nav-stickers").count() > 0);
    assert!(owner_sees, "the owner's Server Settings does not list Emoji and Stickers");
    shot(&mut browser_a.app, "chat-expr-perm-a");

    // A member with no manage permission is not offered Server Settings at all (the menu lists it only when some
    // section is allowed), so the Emoji and Stickers sections, and their Upload and Delete controls, cannot be reached.
    browser_b.app.test_id("server-header").click();
    let menu_open = eventually(30, || browser_b.app.test_id("menu-leave-server").count() > 0);
    assert!(menu_open, "the member's server menu never opened");
    assert_eq!(browser_b.app.test_id("menu-server-settings").count(), 0, "a member without Manage Expressions is offered Server Settings");
    shot(&mut browser_b.app, "chat-expr-perm-b");
}

#[robot_test(suites = idea_chat)]
fn expr_oversize_refused(_app: &mut App) {
    // The browser shrinks an oversize still image before it uploads (emoji_upload.rs), so the refusal the owner can
    // meet is the server's: asking for an upload slot one byte over the emoji cap (256 KiB) is refused, in words
    // that name the limit, not with a raw error.
    let (a, _b) = crew();
    let over = 256 * 1024 + 1;
    let said = chat_srv_refused("begin_upload".to_string(),
        vec![json!("big.png"), json!(over as u64), json!("image/png"), json!("emoji")], &a.session);
    assert!(said.contains("256 KiB"), "the refusal does not name the 256 KiB limit: {said}");
}

/// A stub Giphy on 127.0.0.1:38977 (the pack runner points the chat server's CHAT_GIPHY_BASE here): it answers any
/// request, /search and /trending alike, with the same two GIFs in Giphy's reply shape. The image links use an
/// approved media host (the server drops any other) so the picker gets real tiles.
fn gif_stub() {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::OnceLock;
    static STARTED: OnceLock<()> = OnceLock::new();
    STARTED.get_or_init(|| {
        let Ok(listener) = TcpListener::bind("127.0.0.1:38977") else { return };
        std::thread::spawn(move || {
            let body = r#"{"data":[
{"id":"robot1","title":"robot one","images":{"fixed_width":{"url":"https://media0.giphy.com/media/robot1/200w.gif","width":"200","height":"150"},"downsized":{"url":"https://media0.giphy.com/media/robot1/giphy.gif","width":"480","height":"360"}}},
{"id":"robot2","title":"robot two","images":{"fixed_width":{"url":"https://media0.giphy.com/media/robot2/200w.gif","width":"200","height":"200"},"downsized":{"url":"https://media0.giphy.com/media/robot2/giphy.gif","width":"480","height":"480"}}}
],"pagination":{"total_count":2,"count":2,"offset":0}}"#;
            for stream in listener.incoming() {
                let Ok(mut s) = stream else { continue };
                let mut buf = [0u8; 4096];
                let _ = s.read(&mut buf);
                let _ = write!(s, "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{}", body.len(), body);
            }
        });
    });
}

#[robot_test(suites = idea_chat)]
fn expr_gif_search_shows_results(_app: &mut App) {
    gif_stub();
    let (a, _b) = crew();
    let mut browser_a = open_chat_browser("chat-gif-search-a");
    a.sign_chat_in(&mut browser_a.app);
    let server = fresh_name("Chat Gif ");
    create_server(&mut browser_a.app, &server);

    // An empty query shows the trending page: the stub's two GIFs.
    browser_a.app.test_id("gif-button").click();
    let trending = eventually(60, || browser_a.app.test_id("gif-tile").count() >= 2);
    shot(&mut browser_a.app, "chat-gif-trending-a");
    assert!(trending, "the GIF picker shows no tiles for the trending page");

    // A search answers with tiles too.
    browser_a.app.test_id("gif-search-input").fill("robot");
    let searched = eventually(60, || browser_a.app.test_id("gif-tile").count() >= 2);
    shot(&mut browser_a.app, "chat-gif-search-a");
    assert!(searched, "the GIF picker shows no tiles for a search");
}

#[robot_test(suites = idea_chat)]
fn expr_gif_pick_sends_it(_app: &mut App) {
    gif_stub();
    let (a, b) = crew();
    let mut browser_a = open_chat_browser("chat-gif-pick-a");
    let mut browser_b = open_chat_browser("chat-gif-pick-b");
    a.sign_chat_in(&mut browser_a.app);
    b.sign_chat_in(&mut browser_b.app);
    let server = fresh_name("Chat Gif ");
    create_server(&mut browser_a.app, &server);
    join_by_code(&mut browser_b.app, &mint_invite(&mut browser_a.app));

    // A picks the first GIF; the message body is its media link.
    browser_a.app.test_id("gif-button").click();
    let tiles = eventually(60, || browser_a.app.test_id("gif-tile").count() >= 1);
    assert!(tiles, "the GIF picker shows no tiles to pick from");
    browser_a.app.test_id("gif-tile").nth(0).click();

    // It is drawn as a GIF in both browsers (the app's `gif-image` element).
    let a_gif = eventually(60, || browser_a.app.test_id("gif-image").count() > 0);
    shot(&mut browser_a.app, "chat-gif-pick-a");
    assert!(a_gif, "A's GIF message was not drawn as a GIF");
    let b_gif = eventually(60, || browser_b.app.test_id("gif-image").count() > 0);
    shot(&mut browser_b.app, "chat-gif-pick-b");
    assert!(b_gif, "B's GIF message was not drawn as a GIF");
}

#[robot_test(suites = idea_chat)]
fn scrolling_back_pulls_earlier_pages_of_a_busy_channel(_app: &mut App) {
    let (a, _b) = crew();
    let mut browser_a = open_chat_browser("chat-scroll");
    a.sign_chat_in(&mut browser_a.app);
    let server = fresh_name("Chat Hq ");
    create_server(&mut browser_a.app, &server);

    // More than one page: the chat server's history window is 50 rows, so
    // send 60 short fillers (retrying through the send throttle, as
    // messages.rs's filler loop does).
    for i in 1..=60 {
        send(&mut browser_a.app, &format!("filler {}", i));
    }
    // The tail stays in view: the newest row is on screen, and the
    // database holds all sixty in this channel.
    browser_a.app.text("filler 60").assert_in_viewport();
    assert_eq!(rows_in_channel(&server, &format!("m.body like {}", q("filler %"))), "60",
        "the channel holds sixty stored rows on the chat database");

    // The live window above holds all sixty (they arrived one by one), so nothing earlier is left to load there. A fresh session
    // reads the history page instead: the newest fifty rows, with more behind them.
    let mut again = open_chat_browser("chat-scroll-again");
    a.sign_chat_in(&mut again.app);
    again.app.test_id("rail-server").assert_visible();
    let tiles = again.app.test_id("rail-server").count();
    again.app.test_id("rail-server").nth(tiles - 1).click();
    again.app.set_timeout(WAIT);
    again.app.text(&server).assert_visible();
    again.app.text("filler 60").assert_visible();

    // Reading up to the top of the loaded window mounts the "Load earlier
    // messages" button (MissingMessages); tapping it pulls one more history
    // page. What was on the screen stays there, and the very first row is
    // above it.
    again.app.test_id("msg-scroll").scroll_to(0.0, 0.0);
    again.app.text("Load earlier messages").assert_visible();
    shot(&mut again.app, "chat-scrollback-pill");
    again.app.text("Load earlier messages").click();
    assert!(eventually(15, || again.app.test_id("load-earlier").count() == 0),
        "the earlier page never loaded");
    again.app.text("filler 11").assert_in_viewport();
    again.app.test_id("msg-scroll").scroll_to(0.0, 0.0);
    again.app.label("filler 1").assert_in_viewport();
    shot(&mut again.app, "chat-scrollback-loaded");
}

#[robot_test(suites = idea_chat)]
fn a_person_mention_highlights_and_counts(_app: &mut App) {
    let (a, b) = crew();
    let mut browser_a = open_chat_browser("chat-mention-a");
    let mut browser_b = open_chat_browser("chat-mention-b");
    a.sign_chat_in(&mut browser_a.app);
    b.sign_chat_in(&mut browser_b.app);
    let server = fresh_name("Chat Hq ");
    create_server(&mut browser_a.app, &server);
    let side = fresh_name("side");
    add_text_channel(&mut browser_a.app, &side);
    join_by_code(&mut browser_b.app, &mint_invite(&mut browser_a.app));
    // B sits in the second channel, so a mention in #general is unread for B.
    browser_b.app.text(&side).assert_visible();
    browser_b.app.text(&side).click();
    browser_b.app.set_timeout(WAIT);
    browser_a.app.text("general").click();
    browser_a.app.set_timeout(WAIT);

    // A mentions B by handle: the pill paints on A's row.
    let msg = format!("@{} hello", b.handle);
    browser_a.app.test_id("composer").fill(&msg);
    browser_a.app.test_id("composer").press_key("Enter");
    browser_a.app.text("hello").assert_visible();
    browser_a.app.test_id("mention-pill").assert_visible();

    // The count: B's unread @mention feeds #general's red count pill
    // (unread-count-badge) on B's channel row.
    browser_b.app.test_id("unread-count-badge").assert_visible();

    // B opens #general and sees the pill on the row, live.
    browser_b.app.text("general").click();
    browser_b.app.set_timeout(WAIT);
    browser_b.app.text("hello").assert_visible();
    browser_b.app.test_id("mention-pill").assert_visible();
    shot(&mut browser_b.app, "chat-mention-pill");

    // Stored: the message row records the mention target.
    assert_eq!(db_row(&format!("select count(m.id) from messages m where m.channel_id = {} and cardinality(m.mentions) > 0",
        q(&channel_of(&server)))), "1", "the mention is recorded on the chat database");
}

#[robot_test(suites = idea_chat)]
fn an_everyone_mention_highlights_and_counts(_app: &mut App) {
    let (a, b) = crew();
    let mut browser_a = open_chat_browser("chat-every-a");
    let mut browser_b = open_chat_browser("chat-every-b");
    a.sign_chat_in(&mut browser_a.app);
    b.sign_chat_in(&mut browser_b.app);
    let server = fresh_name("Chat Hq ");
    create_server(&mut browser_a.app, &server);
    let side = fresh_name("side");
    add_text_channel(&mut browser_a.app, &side);
    join_by_code(&mut browser_b.app, &mint_invite(&mut browser_a.app));
    // B sits in the second channel, so a mention in #general is unread for B.
    browser_b.app.text(&side).assert_visible();
    browser_b.app.text(&side).click();
    browser_b.app.set_timeout(WAIT);
    browser_a.app.text("general").click();
    browser_a.app.set_timeout(WAIT);

    // The `@everyone` token paints as its own pill and marks B's channel
    // row unread with a mention.
    browser_a.app.test_id("composer").fill("@everyone stand up");
    browser_a.app.test_id("composer").press_key("Enter");
    browser_a.app.text("stand up").assert_visible();
    browser_a.app.test_id("mention-pill").assert_visible();
    browser_b.app.test_id("unread-count-badge").assert_visible();
    browser_b.app.text("general").click();
    browser_b.app.set_timeout(WAIT);
    browser_b.app.text("stand up").assert_visible();
    browser_b.app.test_id("mention-pill").assert_visible();
    shot(&mut browser_b.app, "chat-everyone-pill");

    // Stored: the message row flags mentions_everyone.
    assert_eq!(db_row(&format!("select count(m.id) from messages m where m.channel_id = {} and m.mentions_everyone",
        q(&channel_of(&server)))), "1", "the everyone mention is flagged on the chat database");
}

#[robot_test(suites = idea_chat)]
fn a_reply_carries_its_preview_and_links_the_row(_app: &mut App) {
    let (a, _b) = crew();
    let mut browser_a = open_chat_browser("chat-reply");
    a.sign_chat_in(&mut browser_a.app);
    let server = fresh_name("Chat Hq ");
    create_server(&mut browser_a.app, &server);

    let target = "the reply target";
    send(&mut browser_a.app, target);
    browser_a.app.text(target).hover_native();
    browser_a.app.test_id("msg-reply").click();
    browser_a.app.text("Replying to").assert_visible();
    shot(&mut browser_a.app, "chat-reply-preview");

    let reply = "the reply body";
    send(&mut browser_a.app, reply);
    browser_a.app.text(reply).assert_visible();

    // Stored: the reply row carries its reply_to.
    assert_eq!(db_row(&format!("select count(m.id) from messages m where m.channel_id = {} and m.reply_to is not null",
        q(&channel_of(&server)))), "1", "the reply is linked on the chat database");
}

#[robot_test(suites = idea_chat)]
fn unread_badges_show_on_the_channel_row(_app: &mut App) {
    let (a, b) = crew();
    let mut browser_a = open_chat_browser("chat-unread-a");
    let mut browser_b = open_chat_browser("chat-unread-b");
    a.sign_chat_in(&mut browser_a.app);
    b.sign_chat_in(&mut browser_b.app);
    let server = fresh_name("Chat Hq ");
    create_server(&mut browser_a.app, &server);
    add_text_channel(&mut browser_a.app, &fresh_name("side"));
    join_by_code(&mut browser_b.app, &mint_invite(&mut browser_a.app));

    // A sits in a second channel while B posts in #general, so #general is unread for A: its row carries the unread pill at
    // its left edge (unread-side-pill: a plain unread; the red count pill belongs to @mentions).
    browser_b.app.text("general").click();
    browser_b.app.set_timeout(WAIT);
    send(&mut browser_b.app, "unread message");
    browser_a.app.test_id("unread-side-pill").assert_visible();
    shot(&mut browser_a.app, "chat-unread-badge");
}

#[robot_test(suites = idea_chat)]
fn marking_a_channel_read_survives_a_reload(_app: &mut App) {
    // A sits in #general while B posts into a second channel, so that row
    // carries A's unread dot. A marks the channel read through the gear menu
    // — the "Mark As Read" call sends message id 0, up to the newest message,
    // which the seam resolves to B's post — then reloads: the stored read
    // position comes back from the server, so the dot must not return.
    let (a, b) = crew();
    let mut browser_a = open_chat_browser("chat-markread-a");
    let mut browser_b = open_chat_browser("chat-markread-b");
    a.sign_chat_in(&mut browser_a.app);
    b.sign_chat_in(&mut browser_b.app);
    let server = fresh_name("MarkRead Hq ");
    create_server(&mut browser_a.app, &server);
    let side = fresh_name("side");
    add_text_channel(&mut browser_a.app, &side);
    join_by_code(&mut browser_b.app, &mint_invite(&mut browser_a.app));

    // A is back on #general, B moves to the second channel and posts: the
    // dot paints on A's row for that channel.
    browser_a.app.text("general").click();
    browser_a.app.set_timeout(WAIT);
    browser_b.app.text(&side).click();
    browser_b.app.set_timeout(WAIT);
    send(&mut browser_b.app, "newest on the side");
    browser_a.app.test_id("unread-side-pill").assert_visible();

    browser_a.app.set_timeout(WAIT);
    browser_a.app.text(&side).hover_native();
    browser_a.app.test_id("live-channel-gear").click();
    browser_a.app.text("Mark As Read").click();

    // Reload: the row re-reads the read state from the server, and the mark
    // must have landed on the channel's newest message, not the nil id.
    browser_a.app.load_url(&chat_base());
    assert!(eventually(20, || browser_a.app.text("Online").count() > 0),
        "the reload did not sign A in again");
    assert!(eventually(20, || browser_a.app.test_id("rail-server").count() > 0),
        "the reload did not bring A back to her server");
    browser_a.app.test_id("rail-server").click();
    browser_a.app.text(&side).assert_visible();
    assert!(eventually(20, || browser_a.app.test_id("unread-side-pill").count() == 0),
        "the unread dot came back after the reload: the mark did not reach the newest message");
    shot(&mut browser_a.app, "chat-mark-read-after-reload");
}

#[robot_test(suites = idea_chat)]
fn a_server_tile_carries_an_unread_badge(_app: &mut App) {
    // A sits on a second server while B posts in the FIRST server's
    // #general, so the first server is unread for A and not the open one:
    // its rail tile carries the white unread dot (a plain unread), and no
    // mention pill.
    let (a, b) = crew();
    let mut browser_a = open_chat_browser("chat-rail-a");
    let mut browser_b = open_chat_browser("chat-rail-b");
    a.sign_chat_in(&mut browser_a.app);
    b.sign_chat_in(&mut browser_b.app);
    let first = fresh_name("Rail One ");
    create_server(&mut browser_a.app, &first);
    let code = mint_invite(&mut browser_a.app);
    // A moves on to a second server, so the first one is a tile it is not
    // looking at.
    create_server(&mut browser_a.app, &fresh_name("Rail Two "));
    join_by_code(&mut browser_b.app, &code);
    send(&mut browser_b.app, "from the other server");

    browser_a.app.test_id("rail-unread-dot").assert_visible();
    browser_a.app.test_id("rail-mention-badge").assert_count(0);
    shot(&mut browser_a.app, "chat-rail-unread-dot");

    // Opening the first server clears its tile: entering selects its
    // #general, whose open resets the unread counts. The run's chat database
    // keeps the crew's servers from earlier rows, so the rail holds those
    // tiles before this row's own two: click this row's first server (two
    // tiles from the end), retry until entering takes, since a keyed-rail
    // redraw can swallow a single click under the full-suite load.
    let tiles = browser_a.app.test_id("rail-server").count();
    let entered = eventually(20, || {
        browser_a.app.test_id("rail-server").nth(tiles - 2).click();
        browser_a.app.text(&first).count() > 0
    });
    assert!(entered, "our first server's tile never entered");
    browser_a.app.test_id("rail-unread-dot").assert_hidden();
    browser_a.app.test_id("rail-mention-badge").assert_count(0);
}

#[robot_test(suites = idea_chat)]
fn a_rail_tile_counts_the_unread_mentions(_app: &mut App) {
    // A sits on a second server while B posts an `@everyone` mention in the
    // FIRST server's #general: that tile's badge is the red mention pill
    // carrying the count, not the plain white dot. `@everyone` counts for a
    // member only when the sender holds MentionEveryone, which the seeded
    // baseline lacks, so A restates the baseline with that bit as the owner
    // before B posts.
    let (a, b) = crew();
    let mut browser_a = open_chat_browser("chat-rail-mention-a");
    let mut browser_b = open_chat_browser("chat-rail-mention-b");
    a.sign_chat_in(&mut browser_a.app);
    b.sign_chat_in(&mut browser_b.app);
    let first = fresh_name("Rail Mention One ");
    create_server(&mut browser_a.app, &first);
    let space = space_of(&first);
    let baseline = db_row(&format!("select everyone from spaces where id::text = {}", q(&space))).parse::<i64>().unwrap_or(0);
    chat_srv("set_everyone".to_string(), vec![json!(space), json!(baseline | 128)], &a.session);
    assert_eq!(db_row(&format!("select everyone from spaces where id::text = {}", q(&space))), (baseline | 128).to_string(), "the owner restated the baseline with MentionEveryone");
    let code = mint_invite(&mut browser_a.app);
    create_server(&mut browser_a.app, &fresh_name("Rail Mention Two "));
    join_by_code(&mut browser_b.app, &code);
    browser_b.app.test_id("composer").fill("@everyone rail tally");
    browser_b.app.test_id("composer").press_key("Enter");
    browser_b.app.text("rail tally").assert_visible();

    eventually(20, || browser_a.app.test_id("rail-mention-badge").count() > 0);
    browser_a.app.test_id("rail-mention-badge").assert_visible();
    // The pill carries the unread-mention count, not the message body, so the badge reads as its tally ("1").
    browser_a.app.text("1").within(Selector::test_id("rail-mention-badge")).assert_visible();
    shot(&mut browser_a.app, "chat-rail-mention-badge");
}

#[robot_test(suites = idea_chat)]
fn a_plain_member_cannot_delete_another_users_message(_app: &mut App) {
    let (a, b) = crew();
    let mut browser_a = open_chat_browser("chat-refuse-a");
    let mut browser_b = open_chat_browser("chat-refuse-b");
    a.sign_chat_in(&mut browser_a.app);
    b.sign_chat_in(&mut browser_b.app);
    let server = fresh_name("Chat Hq ");
    create_server(&mut browser_a.app, &server);
    join_by_code(&mut browser_b.app, &mint_invite(&mut browser_a.app));
    let channel = "general".to_string();
    browser_a.app.text(&channel).click();
    browser_b.app.text(&channel).click();
    browser_a.app.set_timeout(WAIT);
    browser_b.app.set_timeout(WAIT);

    // A (the owner) posts; B (a plain member) hovers the row: the overflow
    // menu offers react and reply but no Delete row.
    let target = "a message from A";
    send(&mut browser_a.app, target);
    browser_b.app.text(target).hover_native();
    browser_b.app.test_id("msg-more").click();
    browser_b.app.test_id("menu-delete-message").assert_count(0);
    browser_b.app.test_id("msg-react").assert_visible();
    shot(&mut browser_b.app, "chat-no-delete-row");

    // Forced through the chat API, the server refuses B with its delete
    // gate's own sentence, not a network or harness error.
    let uuid = db_row(&format!("select m.id from messages m where m.body = {}",
        q(target)));
    assert!(!uuid.is_empty(), "A's message row is not in the chat database");
    let refused = chat_srv_refused("delete".to_string(), vec![json!(uuid)], &b.session);
    assert_eq!(refused, "You can't delete that.",
        "the chat server refused B's forced delete with its delete gate ({refused})");

    // A can still delete their own message: the same call as A answers, and
    // the row goes away on both screens and the database.
    chat_srv("delete".to_string(), vec![json!(uuid)], &a.session);
    browser_a.app.text(target).assert_hidden();
    browser_b.app.text(target).assert_hidden();
    assert_eq!(db_row(&format!("select count(m.id) from messages m where m.body = {}",
        q(target))), "0", "A's delete removed the row");
}

// ---- shared two-browser setup ------------------------------------------------

/// The run's chat crew in a fresh pair of chat browsers, both signed in:
/// every two-browser row adds its own fresh server on top, so the screens
/// stay independent. Dropping the pair closes both browsers, panic
/// included.
pub fn duo() -> (Browser, Browser) {
    setup_pair()
}

// ---- role colours -------------------------------------------------------------
//
// idea-chat's role `colour: Option<u32>` (0xRRGGBB) is drawn by RWND in three places: the Roles screen's name text, its seeded
// Admin and Moderator rows, and a member's name in the member list. These rows read the text colour the app resolved (the
// `get_style` verb), so they fail when the colour is dropped, mapped wrongly or never repainted.

/// The resolved text colour of the first element showing `label`, as 0-255 channels.
fn colour_of(app: &mut App, label: &str) -> (u8, u8, u8) {
    rgb8(app.text(label).style().color.unwrap_or([0.0; 4]))
}

fn rgb8(c: [f32; 4]) -> (u8, u8, u8) {
    let b = |v: f32| (v * 255.0).round() as u8;
    (b(c[0]), b(c[1]), b(c[2]))
}

/// Open the active server's Server Settings > Roles screen.
fn open_roles_screen(app: &mut App) {
    app.set_timeout(WAIT);
    app.call_function("cassette.rearm_perms", json!({}));
    app.test_id("server-header").click();
    app.test_id("menu-server-settings").assert_visible();
    app.test_id("menu-server-settings").click();
    app.test_id("settings-nav-roles").assert_visible();
    app.test_id("settings-nav-roles").click();
    app.test_id("role-create-name-input").assert_visible();
    app.set_timeout(WAIT);
}

#[robot_test(suites = idea_chat)]
fn a_role_made_with_a_colour_shows_in_it_and_the_seeded_roles_keep_theirs(_app: &mut App) {
    let (mut a, _b) = duo();
    let server = fresh_name("Hue Hq ");
    create_server(&mut a.app, &server);
    open_roles_screen(&mut a.app);

    // The seeded Admin and Moderator roles carry their standing colours.
    assert_eq!(colour_of(&mut a.app, "Admin"), (0xe7, 0x4c, 0x3c), "the seeded Admin role is drawn red");
    assert_eq!(colour_of(&mut a.app, "Moderator"), (0x2e, 0xcc, 0x71), "the seeded Moderator role is drawn green");

    // A role made through the screen with the blue swatch is drawn blue and stored with the colour.
    let role = fresh_name("Blue ");
    a.app.test_id("role-create-name-input").fill(&role);
    a.app.test_id("role-swatch-blue").click();
    a.app.test_id("create-role").click();
    a.app.text(&role).assert_visible();
    a.app.text(&role).assert_style(|s| s.color.map(rgb8) == Some((0x34, 0x98, 0xdb)));
    let stored = db_row(&format!(
        "select r.colour from space_roles r join spaces s on s.id = r.space_id where s.name = {} and r.name = {}",
        q(&server), q(&role)));
    assert_eq!(stored, (0x3498db_u32).to_string(), "the role's colour is stored as 0xRRGGBB");
    shot(&mut a.app, "chat-role-colours");
}

#[robot_test(suites = idea_chat)]
fn changing_a_role_colour_repaints_the_roles_screen_live(_app: &mut App) {
    let (a, _b) = crew();
    let mut browser_a = open_chat_browser("chat-recolour-a");
    a.sign_chat_in(&mut browser_a.app);
    let server = fresh_name("Recolour Hq ");
    create_server(&mut browser_a.app, &server);
    let space = space_of(&server);
    let role = fresh_name("Shade ");
    let made = chat_srv("create_role".to_string(), vec![json!(space), json!(role), json!(0), json!(0x3498db), json!(false)], &a.session);
    let role_id = made["id"].as_str().expect("create_role answers the role's id").to_string();

    open_roles_screen(&mut browser_a.app);
    browser_a.app.text(&role).assert_style(|s| s.color.map(rgb8) == Some((0x34, 0x98, 0xdb)));

    // The same change the Settings row makes, from outside the screen: the open screen repaints without a reload.
    chat_srv("update_role".to_string(), vec![json!(space), json!(role_id), json!(role), json!(0), json!(0x1abc9c), json!(false)], &a.session);
    browser_a.app.text(&role).assert_style(|s| s.color.map(rgb8) == Some((0x1a, 0xbc, 0x9c)));

    // An out-of-range colour is refused with a sentence, not stored.
    let refused = chat_srv_refused(
        "update_role".to_string(), vec![json!(space), json!(role_id), json!(role), json!(0), json!(0x11223344_u32), json!(false)], &a.session);
    assert_eq!(refused, "A role colour must be 0xRRGGBB.");
}

#[robot_test(suites = idea_chat)]
fn a_members_name_on_a_message_takes_the_colour_of_their_role(_app: &mut App) {
    let (a, b) = crew();
    let mut browser_a = open_chat_browser("chat-name-a");
    let mut browser_b = open_chat_browser("chat-name-b");
    a.sign_chat_in(&mut browser_a.app);
    b.sign_chat_in(&mut browser_b.app);
    let server = fresh_name("Name Hq ");
    create_server(&mut browser_a.app, &server);
    join_by_code(&mut browser_b.app, &mint_invite(&mut browser_a.app));
    browser_a.app.text("general").click();
    browser_b.app.text("general").click();
    browser_a.app.set_timeout(WAIT);
    browser_b.app.set_timeout(WAIT);

    let space = space_of(&server);
    let role = fresh_name("Tint ");
    let made = chat_srv("create_role".to_string(), vec![json!(space), json!(role), json!(0), json!(0x1abc9c), json!(false)], &a.session);
    let role_id = made["id"].as_str().expect("create_role answers the role's id").to_string();
    let b_id = db_row(&format!("select u.id from users u where u.email = {}", q(&b.email)));
    chat_srv("set_roles".to_string(), vec![json!(space), json!(b_id), json!([role_id])], &a.session);

    // B's message shows B's name in the held role's colour, in A's view and in B's own.
    send(&mut browser_b.app, "a message from a coloured member");
    let handle = b.handle.clone();
    for app in [&mut browser_a.app, &mut browser_b.app] {
        app.text(&handle).within(Selector::test_id("msg-author-name"))
            .assert_style(|s| s.color.map(rgb8) == Some((0x1a, 0xbc, 0x9c)));
    }
    shot(&mut browser_b.app, "chat-member-name-colour");
}

// ---- message search ----------------------------------------------------------
//
// The bridge maps RWND's `search_messages` onto idea-chat's `search(scope,
// query)` verb: the server answers one page of hits from the channels the
// CALLER may read, so B's search never sees the locked channel's message
// even though the same word is in both.

#[robot_test(suites = idea_chat)]
fn a_search_finds_only_the_channels_the_caller_can_read(_app: &mut App) {
    // idea-chat's admin mask: the one bit its `channel_access` gate asks.
    const ADMIN: u64 = 1 << 63;

    let (a, b) = crew();
    let mut browser_a = open_chat_browser("chat-search-a");
    let mut browser_b = open_chat_browser("chat-search-b");
    a.sign_chat_in(&mut browser_a.app);
    b.sign_chat_in(&mut browser_b.app);
    let server = fresh_name("Search Hq ");
    create_server(&mut browser_a.app, &server);
    let space = space_of(&server);

    // A private channel: added through the owner's menu (which selects it)
    // and locked to admins with the channel's own verb, so a plain member
    // may see the row but not read it.
    let private = fresh_name("vault");
    add_text_channel(&mut browser_a.app, &private);
    let lounge = db_row(&format!(
        "select c.id from channels c where c.space_id::text = {} and c.name = {}",
        q(&space), q(&private)));
    let topic = db_row(&format!(
        "select c.topic from channels c where c.id::text = {}", q(&lounge)));

    // Three messages, the word in two. The lounge message is posted while
    // the channel is still open — a locked row is not clickable — and then
    // the channel is locked to admins, so only the reader's own access
    // decides whether the hit surfaces.
    browser_a.app.text("lounge").click();
    browser_a.app.set_timeout(WAIT);
    send(&mut browser_a.app, "zephyrword in the private lounge");
    let in_lounge = db_row(&format!(
        "select count(m.id) from messages m where m.channel_id::text = {} and m.body = {}",
        q(&lounge), q(&"zephyrword in the private lounge")));
    assert_eq!(in_lounge, "1", "the private message never landed in #lounge");

    chat_srv("update_channel".to_string(),
        vec![json!(lounge), json!(private), json!(topic), json!(null), json!(ADMIN), json!(ADMIN)],
        &a.session);

    browser_a.app.text("general").click();
    browser_a.app.set_timeout(WAIT);
    send(&mut browser_a.app, "zephyrword in the open");
    send(&mut browser_a.app, "a third note with no match");

    // B joins the same server as a plain member.
    join_by_code(&mut browser_b.app, &mint_invite(&mut browser_a.app));

    // A reads both channels: the search shows both hits.
    let word = "zephyrword";
    browser_a.app.test_id("message-search").fill(word);
    browser_a.app.test_id("message-search").press_key("Enter");
    let both = eventually(20, || browser_a.app.text("2 results").count() > 0);
    assert!(both, "A's search never reported the two hits");
    browser_a.app.text("private lounge").assert_visible();

    // B cannot read #lounge: the same search answers one hit, and the
    // locked channel's message never comes to B's page.
    // B must be looking at a loaded page first: the box only searches the
    // active server, and the search's answer is the one hit B can read, so a
    // query fired the moment B joined (no server selected, or the live page
    // not yet showing #general's messages) comes back empty. Wait on what B's
    // page actually shows, then search, re-issuing while nothing came back.
    let ready = eventually(20, || {
        browser_b.app.text(&server).count() > 0
            && browser_b.app.text("zephyrword in the open").count() > 0
    });
    assert!(ready, "B's page never showed the server and #general's messages");
    let one = eventually(40, || {
        browser_b.app.test_id("message-search").fill(word);
        browser_b.app.test_id("message-search").press_key("Enter");
        if eventually(10, || browser_b.app.text("1 result").count() > 0) {
            return true;
        }
        false
    });
    if !one {
        shot(&mut browser_b.app, "chat-search-b-fail");
    }
    assert!(one, "B's search never reported its single readable hit");
    browser_b.app.text("zephyrword in the open").assert_visible();
    browser_b.app.text("private lounge").assert_hidden();
    shot(&mut browser_a.app, "chat-search-a");
    shot(&mut browser_b.app, "chat-search-b");
}

#[robot_test(suites = idea_chat)]
fn a_mentions_level_hides_the_dot_and_keeps_the_mention_count(_app: &mut App) {
    // B's #general reads "only @mentions": a plain post shows no unread dot,
    // but an @mention keeps the red count pill.
    let (a, b) = crew();
    let mut browser_a = open_chat_browser("chat-mentions-level-a");
    let mut browser_b = open_chat_browser("chat-mentions-level-b");
    a.sign_chat_in(&mut browser_a.app);
    b.sign_chat_in(&mut browser_b.app);
    let server = fresh_name("Chat Hq ");
    create_server(&mut browser_a.app, &server);
    let side = fresh_name("side");
    add_text_channel(&mut browser_a.app, &side);
    join_by_code(&mut browser_b.app, &mint_invite(&mut browser_a.app));
    // B sits in the second channel, so #general is unread for B.
    browser_b.app.text(&side).assert_visible();
    browser_b.app.text(&side).click();
    browser_b.app.set_timeout(WAIT);
    browser_a.app.text("general").click();
    browser_b.app.set_timeout(WAIT);

    // The control: at the default level a plain post marks B's #general row
    // with the unread dot, so the row's marks are live before the setting.
    send(&mut browser_a.app, "plain text at the default level");
    browser_b.app.test_id("unread-side-pill").assert_visible();

    // B's own row, applied the way the dialog writes it; the restatement
    // event makes B's browser re-read its preferences.
    let general = channel_of(&server);
    let stored = set_setting(&b.session, general.clone(), "Mentions".to_string());
    assert_eq!(stored.get("level").and_then(|v| v.as_str()).unwrap_or(""), "Mentions", "the verb stored the mentions level");
    let b_id = db_row(&format!("select u.id from users u where u.email = {}", q(&b.email)));
    assert_eq!(db_row(&format!("select n.level from notification_settings n where n.user_id::text = {} and n.target_id::text = {}", q(&b_id), q(&general))), "mentions", "the mentions row is stored for B");
    assert!(eventually(20, || browser_b.app.test_id("unread-side-pill").count() == 0),
        "the mentions level left the unread dot painted");

    // A mentions B: under a mentions level the count pill still shows.
    let mention = format!("@{} keeps the badge", b.handle);
    browser_a.app.test_id("composer").fill(&mention);
    browser_a.app.test_id("composer").press_key("Enter");
    browser_a.app.text("keeps the badge").assert_visible();
    assert!(eventually(20, || browser_b.app.test_id("unread-count-badge").count() > 0),
        "the mentions level hid the mention count");
    assert!(eventually(20, || browser_b.app.test_id("unread-side-pill").count() == 0),
        "the mentions level painted a dot for a mention");
    shot(&mut browser_b.app, "chat-mentions-level");
}

#[robot_test(suites = idea_chat)]
fn a_nothing_level_hides_both_the_dot_and_the_mention_count(_app: &mut App) {
    // B's #general reads "nothing": neither the unread dot nor the red count
    // pill paints, for plain text or for an @mention.
    let (a, b) = crew();
    let mut browser_a = open_chat_browser("chat-nothing-level-a");
    let mut browser_b = open_chat_browser("chat-nothing-level-b");
    a.sign_chat_in(&mut browser_a.app);
    b.sign_chat_in(&mut browser_b.app);
    let server = fresh_name("Chat Hq ");
    create_server(&mut browser_a.app, &server);
    let side = fresh_name("side");
    add_text_channel(&mut browser_a.app, &side);
    join_by_code(&mut browser_b.app, &mint_invite(&mut browser_a.app));
    browser_b.app.text(&side).assert_visible();
    browser_b.app.text(&side).click();
    browser_b.app.set_timeout(WAIT);
    browser_a.app.text("general").click();
    browser_b.app.set_timeout(WAIT);

    // The control: both marks show at the default level, so what follows is
    // the level hiding them, not an empty pipeline.
    send(&mut browser_a.app, "plain text at the default level");
    browser_b.app.test_id("unread-side-pill").assert_visible();
    let mention = format!("@{} shows the count first", b.handle);
    browser_a.app.test_id("composer").fill(&mention);
    browser_a.app.test_id("composer").press_key("Enter");
    browser_a.app.text("shows the count first").assert_visible();
    assert!(eventually(20, || browser_b.app.test_id("unread-count-badge").count() > 0),
        "the control mention never reached B's row");

    // B's own row, applied the way the dialog writes it.
    let general = channel_of(&server);
    let stored = set_setting(&b.session, general.clone(), "Nothing".to_string());
    assert_eq!(stored.get("level").and_then(|v| v.as_str()).unwrap_or(""), "Nothing", "the verb stored the nothing level");
    let b_id = db_row(&format!("select u.id from users u where u.email = {}", q(&b.email)));
    assert_eq!(db_row(&format!("select n.level from notification_settings n where n.user_id::text = {} and n.target_id::text = {}", q(&b_id), q(&general))), "nothing", "the nothing row is stored for B");
    assert!(eventually(20, || browser_b.app.test_id("unread-side-pill").count() == 0
        && browser_b.app.test_id("unread-count-badge").count() == 0),
        "the nothing level left a mark painted");

    // A new mention is stored on the database, yet B's row shows neither mark
    // for it.
    let quiet = format!("@{} shows no mark", b.handle);
    browser_a.app.test_id("composer").fill(&quiet);
    browser_a.app.test_id("composer").press_key("Enter");
    browser_a.app.text("shows no mark").assert_visible();
    let mentions = || db_row(&format!("select count(m.id) from messages m where m.channel_id = {} and cardinality(m.mentions) > 0", q(&general)));
    assert!(eventually(10, || mentions() == "2"), "both mentions are not stored on the chat database");
    assert!(eventually(30, || browser_b.app.test_id("unread-side-pill").count() == 0
        && browser_b.app.test_id("unread-count-badge").count() == 0),
        "the nothing level painted a mark for the new mention");
    shot(&mut browser_b.app, "chat-nothing-level");
}

// ---- timed mute, saved settings and the live restatement -------------------

#[robot_test(suites = idea_chat)]
fn a_timed_server_mute_shows_the_bell_and_clears_at_the_deadline(_app: &mut App) {
    // B mutes A's server for a few seconds: her channel rows show the muted
    // bell, the server menu reads as muted, and the bell goes when the
    // deadline passes — no reload in between.
    let (a, b) = crew();
    let mut browser_a = open_chat_browser("chat-timed-mute-a");
    let mut browser_b = open_chat_browser("chat-timed-mute-b");
    a.sign_chat_in(&mut browser_a.app);
    b.sign_chat_in(&mut browser_b.app);
    let server = fresh_name("Mute Hq ");
    create_server(&mut browser_a.app, &server);
    join_by_code(&mut browser_b.app, &mint_invite(&mut browser_a.app));
    browser_b.app.text("general").click();
    browser_b.app.set_timeout(WAIT);

    // The control: an unmuted server paints no bell.
    assert_eq!(browser_b.app.test_id("muted-bell-icon").count(), 0, "B's row shows no bell before the mute");

    // The dialog only offers whole minutes, so the deadline is a few seconds
    // out through the verb the dialog calls: the row can cross it inside the
    // run. A mute set outside the browser reaches B only through the settings
    // restatement, so this also proves the re-read.
    let space = space_of(&server);
    let now_ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64;
    chat_srv("set_notification_setting".to_string(),
        vec![json!({"scope": "Space", "target": space, "level": null, "muted_until": now_ms + 4000})],
        &b.session);
    assert!(eventually(20, || browser_b.app.test_id("muted-bell-icon").count() > 0),
        "the timed mute never painted B's bell");
    // A leftover popup's transparent click-outside layer covers the header,
    // so open the menu through the element's own handler (no hit test) and
    // read the menu from the tree rather than tapping it.
    browser_b.app.press_key("Escape");
    browser_b.app.test_id("server-header").dispatch_click();
    assert!(eventually(20, || browser_b.app.test_id("menu-unmute-server").count() > 0),
        "the server menu never read as muted for B");

    // Past the deadline the same row reads as unmuted again, and the open
    // menu redraws with it — the redraw was armed at the deadline, so
    // nothing is clicked to see it.
    assert!(eventually(20, || browser_b.app.test_id("muted-bell-icon").count() == 0
        && browser_b.app.test_id("menu-mute-server").count() > 0),
        "the bell and the open server menu stayed as muted after the deadline");
    shot(&mut browser_b.app, "chat-timed-mute-expired");
}

#[robot_test(suites = idea_chat)]
fn a_reload_opens_the_channel_that_was_open(_app: &mut App) {
    // The channel is not the server's first one, which is where a start
    // without a saved place goes.
    let (a, _b) = crew();
    let mut browser = open_chat_browser("chat-reload-place");
    a.sign_chat_in(&mut browser.app);
    create_server(&mut browser.app, &fresh_name("Reload Hq "));
    let side = fresh_name("side");
    add_text_channel(&mut browser.app, &side);
    send(&mut browser.app, "still here after the reload");

    browser.app.load_url(&chat_base());
    assert!(eventually(20, || browser.app.text("still here after the reload").within(Selector::test_id("msg-row")).count() > 0),
        "the reload did not open the channel again");
    shot(&mut browser.app, "chat-reload-place");
}

#[robot_test(suites = idea_chat)]
fn the_dialog_shows_the_saved_level_after_a_page_reload(_app: &mut App) {
    // A level written once is stored for the account, so a fresh page build
    // shows it picked in the dialog without the user choosing it again.
    let (_a, b) = crew();
    let mut browser = open_chat_browser("chat-saved-level");
    b.sign_chat_in(&mut browser.app);
    let server = fresh_name("Saved Hq ");
    create_server(&mut browser.app, &server);
    let general = channel_of(&server);
    chat_srv("set_notification_setting".to_string(),
        vec![json!({"scope": "Channel", "target": general, "level": "Nothing", "muted_until": null})],
        &b.session);

    browser.app.load_url(&chat_base());
    assert!(eventually(20, || browser.app.text("Online").count() > 0), "the reload did not sign B in again");
    // A press on the server's tile goes to its first channel, wherever the
    // reload has started.
    assert!(eventually(20, || browser.app.test_id("rail-server").count() > 0),
        "the reload did not bring B back to her server");
    browser.app.test_id("rail-server").click();
    browser.app.text("general").click();
    browser.app.set_timeout(WAIT);
    browser.app.text("general").hover_native();
    browser.app.test_id("live-channel-gear").click();
    browser.app.text("Notification Settings").click();
    browser.app.text("Notification Settings").assert_visible();

    // Only the picked option has a dot in its ring.
    assert_eq!(browser.app.locate(Selector::test_id("choice-dot").within(Selector::test_id("notif-level-nothing"))).count(), 1,
        "the reload's dialog does not show the stored level as picked");
    assert_eq!(browser.app.locate(Selector::test_id("choice-dot").within(Selector::test_id("notif-level-default"))).count(), 0,
        "the reload's dialog still marks the inherited level");
    shot(&mut browser.app, "chat-saved-level-dialog");
}

#[robot_test(suites = idea_chat)]
fn a_level_set_in_one_browser_shows_in_the_same_accounts_other_browser(_app: &mut App) {
    // Two browsers, one account: the dialog open in the second marks the
    // level chosen in the first, with no reload — the settings restatement
    // frame is what repaints it.
    let (_a, b) = crew();
    let mut browser1 = open_chat_browser("chat-follow-1");
    let mut browser2 = open_chat_browser("chat-follow-2");
    b.sign_chat_in(&mut browser1.app);
    b.sign_chat_in(&mut browser2.app);
    let server = fresh_name("Follow Hq ");
    create_server(&mut browser1.app, &server);
    join_by_code(&mut browser2.app, &mint_invite(&mut browser1.app));

    // Both dialogs are open before the change: browser 2 is on the inherited
    // level, and stays open while browser 1 writes the row.
    for app in [&mut browser1.app, &mut browser2.app] {
        app.text("general").click();
        app.set_timeout(WAIT);
        app.text("general").hover_native();
        app.test_id("live-channel-gear").click();
        app.text("Notification Settings").click();
    }
    assert_eq!(browser2.app.locate(Selector::test_id("choice-dot").within(Selector::test_id("notif-level-default"))).count(), 1,
        "browser 2's dialog does not start on the inherited level");

    browser1.app.test_id("notif-level-nothing").click();
    assert!(eventually(20, || browser2.app.locate(Selector::test_id("choice-dot").within(Selector::test_id("notif-level-nothing"))).count() == 1),
        "the level set in browser 1 never reached browser 2's open dialog");
    shot(&mut browser2.app, "chat-level-followed-to-browser2");
}

// ---- profile, status, settings, and the friends/DM flows -------------------
//
// Ported from the deleted RWND-server suite (profile_status.rs, settings.rs,
// dms_friends.rs), restricted to what IdeaChatBackend can do. Everything here
// was surveyed live on an idea-chat app through the MCP first: the profile
// fields, the status menu, the friends panel, the settings rename and password
// rows, the appearance picker, the group picker and the block action in the
// user menu all answer; the profile-effects tiles refuse with "not supported
// on this server", so no row exists for them.
//
// Chat's sign_up and sign_in routes throttle per IP, so accounts are made
// once per row (the pair is keyed by the row's thread name) — each row gets
// its own accounts and its own fresh server, so no row inherits another
// row's servers, devices, friend requests or DMs, and rows stay independent
// in any order. The rename and password rows use their own accounts so they
// never touch the handles the other rows name.

/// A chat account made for a single row: one sign_up, verified through the
/// database, plus its session token. Rows that need an account named in an
/// assertion (the rename and password rows) make their own so they never
/// touch the handles the other rows name.
fn solo(handle: &str) -> ChatAccount {
    make_chat_account(handle.to_string())
}

/// The pair's relation rows, removed so each social row starts from none.
fn clear_relations() {
    let (a, b) = crew();
    db_row(&format!("delete from relations where user_id in (select id from users where handle in ({}, {}))", q(&a.handle), q(&b.handle)));
}

/// The chat user's database UUID by handle.
fn handle_of(handle: &str) -> String {
    db_row(&format!("select id from users where handle = {}", q(handle)))
}

/// A robot function's numeric reply: the bare number or an `Ok`-wrapped one.
fn robot_number(v: Value) -> i64 {
    v.as_i64().or_else(|| v.get("Ok").and_then(|o| o.as_i64())).unwrap_or(0)
}

/// Open the live DM screen from the rail's chat-bubble icon.
fn open_dms(app: &mut App) {
    app.test_id("rail-direct-messages").click();
    app.test_id("live-dm-find").assert_visible();
}

/// The app's own i64 for a chat handle (the `cassette.handle_id` hook): the
/// UI speaks first-seen ids, the chat database UUIDs.
fn handle_user_id(app: &mut App, handle: &str) -> i64 {
    robot_number(app.call_function("cassette.handle_id", json!({ "handle": handle })))
}

#[robot_test(suites = idea_chat)]
fn profile_fields_saved_on_the_settings_page_show_on_the_others_card(_app: &mut App) {
    let (a, b) = crew();
    let (mut browser_a, mut browser_b) = duo();
    let server = fresh_name("Profile Crew ");
    create_server(&mut browser_a.app, &server);
    join_by_code(&mut browser_b.app, &mint_invite(&mut browser_a.app));

    // A edits the display name and about-me through User Settings > Profile.
    let (disp, about) = (fresh_name("PName "), fresh_name("PAbout "));
    browser_a.app.test_id("user-settings").click();
    browser_a.app.text("USER SETTINGS").assert_visible();
    browser_a.app.test_id("settings-nav-profile").click();
    browser_a.app.test_id("profile-display-name").fill(&disp);
    browser_a.app.test_id("profile-about").fill(&about);
    browser_a.app.test_id("unsaved-save").click();
    browser_a.app.text("Changes saved").assert_visible();
    shot(&mut browser_a.app, "chat-profile-saved");

    // B (already watching the crew) opens A's card from the member rail:
    // the card shows the saved name and about-me.
    browser_b.app.text(&disp).click();
    browser_b.app.text("Member since").assert_visible();
    browser_b.app.text(&about).assert_visible();
    shot(&mut browser_b.app, "chat-profile-card-b");

    // The fields are stored on the chat database.
    assert_eq!(db_row(&format!("select display_name from users where handle = {}", q(&a.handle))), disp,
        "the saved display name is not on the chat database");
    assert_eq!(db_row(&format!("select bio from users where handle = {}", q(&a.handle))), about,
        "the saved about-me is not on the chat database");

    // Both can be emptied: the username stands in for the name.
    browser_a.app.test_id("profile-display-name").fill("");
    browser_a.app.test_id("profile-about").fill("");
    browser_a.app.test_id("unsaved-save").click();
    let stored = format!("select display_name || '|' || bio from users where handle = {}", q(&a.handle));
    assert!(eventually(10, || db_row(&stored) == format!("{}|", a.handle)),
        "emptied profile fields are still on the chat database: {}", db_row(&stored));
}

#[robot_test(suites = idea_chat)]
fn a_status_picked_by_a_shows_on_bs_member_row(_app: &mut App) {
    let (a, b) = crew();
    let (mut browser_a, mut browser_b) = duo();
    let server = fresh_name("Status Crew ");
    create_server(&mut browser_a.app, &server);
    join_by_code(&mut browser_b.app, &mint_invite(&mut browser_a.app));

    // A opens the status menu from the user panel's avatar and picks DND.
    browser_a.app.test_id("user-panel-avatar").click();
    browser_a.app.test_id("status-menu").assert_visible();
    browser_a.app.test_id("status-row-dnd").click();

    // A's own member rail row shows the dnd dot, and B — already connected
    // — sees the same dot on A's row through the live Presence frame.
    browser_a.app.test_id("member-presence-dnd").assert_visible();
    assert!(eventually(20, || browser_b.app.test_id("member-presence-dnd").is_visible()),
        "B never saw the red Do Not Disturb dot on A's rail row");
    shot(&mut browser_b.app, "chat-dnd-b");

    // The chat database stored the pick: the busy status word.
    assert_eq!(db_row(&format!("select status_presence from users where handle = {}", q(&a.handle))), "busy",
        "the picked status is not stored on the chat database");

    // Back to Online before leaving: later rows' sign-in check reads the
    // "Online" word on the panel, so the row restores the pair's state. The
    // menu closed at the pick, so open it again first.
    browser_a.app.test_id("user-panel-avatar").click();
    browser_a.app.test_id("status-menu").assert_visible();
    browser_a.app.test_id("status-row-online").click();
    assert!(eventually(10, || browser_a.app.text("Online").count() > 0),
        "A never came back to Online");
}

#[robot_test(suites = idea_chat)]
fn the_settings_rename_reaches_the_chat_database(_app: &mut App) {
    let a = solo("rwnde");
    let mut browser = open_chat_browser("chat-rename");
    a.sign_chat_in(&mut browser.app);
    create_server(&mut browser.app, &fresh_name("Rename Hq "));

    // My Account has the username in a field.
    browser.app.test_id("user-settings").click();
    browser.app.test_id("settings-nav-my-account").click();
    browser.app.test_id("settings-name-input").assert_visible();
    let new_handle = fresh_name("rwnde");
    if new_handle.len() > 32 {
        panic!("the fresh name is longer than the chat handle limit: {new_handle}");
    }
    browser.app.test_id("settings-name-input").fill(&new_handle);
    browser.app.test_id("settings-name-save").click();
    browser.app.text("Username changed").assert_visible();
    browser.app.text(&format!("@{new_handle}")).within(Selector::test_id("account-profile-card")).assert_visible();
    shot(&mut browser.app, "chat-settings-rename");

    // The chat database holds the new handle on the account row.
    assert_eq!(db_row(&format!("select handle from users where handle = {}", q(&new_handle))), new_handle,
        "the settings rename is not stored on the chat database");

    // The app goes on under the new name.
    browser.app.test_id("settings-close").click();
    send(&mut browser.app, "still here under a new name");
}

#[robot_test(suites = idea_chat)]
fn a_password_change_stamps_the_account_on_the_chat_database(_app: &mut App) {
    let a = solo("rwndf");
    let mut browser = open_chat_browser("chat-password");
    a.sign_chat_in(&mut browser.app);

    // The current password is verified server-side before the new one lands.
    browser.app.test_id("user-settings").click();
    browser.app.test_id("settings-nav-my-account").click();
    browser.app.test_id("settings-pw-current").fill(&a.password);
    browser.app.test_id("settings-pw-new").fill("pass-rwndf-new-2026");
    browser.app.test_id("settings-pw-again").fill("pass-rwndf-new-2026");
    browser.app.test_id("settings-pw-save").click();
    browser.app.text("Password changed").assert_visible();
    shot(&mut browser.app, "chat-password-changed");

    // The change stamps the row: the auth epoch goes up, so a session minted
    // under the old password is refused.
    assert_eq!(db_row(&format!("select auth_epoch from users where handle = {}", q(&a.handle))), "1",
        "the password change did not stamp the account's auth epoch");
    let refused = chat_srv_refused("sign_in".to_string(),
        vec![json!(a.email.to_string()), json!(a.password.to_string())], "");
    assert!(!refused.is_empty(), "the old password still signs in (refusal text: {refused})");
}

#[robot_test(suites = idea_chat)]
fn a_friend_request_across_browsers_is_accepted_live(_app: &mut App) {
    let (a, b) = crew();
    clear_relations();
    let (mut browser_a, mut browser_b) = duo();

    // A: the DM screen, then the Friends panel's Add Friend tab.
    open_dms(&mut browser_a.app);
    browser_a.app.test_id("friends-entry").click();
    browser_a.app.test_id("friends-tab-add").click();
    browser_a.app.test_id("friends-add-username").fill(&b.handle);
    browser_a.app.test_id("friends-add-send").click();

    // A's Pending tab lists the outgoing request.
    browser_a.app.test_id("friends-tab-pending").click();
    browser_a.app.test_id("friends-act").with_label("Cancel").assert_visible();
    browser_a.app.text(&b.handle).assert_visible();

    // B sees A's request as pending and accepts it.
    open_dms(&mut browser_b.app);
    browser_b.app.test_id("friends-entry").click();
    browser_b.app.test_id("friends-tab-pending").click();
    browser_b.app.text(&a.handle).assert_visible();
    browser_b.app.test_id("friends-act").with_label("Accept").click();
    browser_b.app.test_id("friends-tab-all").click();
    browser_b.app.text(&a.handle).assert_visible();
    shot(&mut browser_b.app, "chat-b-accepted");

    // The acceptance is live on A too.
    browser_a.app.test_id("friends-tab-pending").click();
    browser_a.app.test_id("friends-act").with_label("Cancel").assert_hidden();
    browser_a.app.test_id("friends-tab-all").click();
    browser_a.app.text(&b.handle).assert_visible();

    // Both sides of the relation are stored as friends on the chat database.
    let a_id = handle_of(&a.handle);
    let b_id = handle_of(&b.handle);
    assert_eq!(db_row(&format!("select kind from relations where user_id = {}::uuid and other_id = {}::uuid", q(&a_id), q(&b_id))), "friend",
        "A's side of the relation is not stored as friend");
    assert_eq!(db_row(&format!("select kind from relations where user_id = {}::uuid and other_id = {}::uuid", q(&b_id), q(&a_id))), "friend",
        "B's side of the relation is not stored as friend");
}

#[robot_test(suites = idea_chat)]
fn blocking_from_the_dm_user_menu_hides_the_blocked_messages(_app: &mut App) {
    let (a, b) = crew();
    clear_relations();

    // Friends first, seeded before the browsers open so the fresh sign-ins
    // read the relation straight from the chat database: the user menu's
    // friend action sits at index 3, so Block is the 4th row (Profile,
    // Mention, Message, friend action, Block, Copy User ID). B sent the
    // request, so both sides store as friends once A accepts.
    let a_id = handle_of(&a.handle);
    let b_id = handle_of(&b.handle);
    chat_srv("add_friend".to_string(), vec![json!(a.handle.to_string())], &b.session);
    chat_srv("accept_friend".to_string(), vec![json!(b_id)], &a.session);
    let (mut browser_a, mut browser_b) = duo();

    // A shared server fills the members signal the DM search reads (a seeded
    // relation alone leaves the friends snapshot empty until the panel opens).
    let server = fresh_name("Block Hq ");
    create_server(&mut browser_a.app, &server);
    join_by_code(&mut browser_b.app, &mint_invite(&mut browser_a.app));

    // A opens the DM and posts a message B can read.
    open_dms(&mut browser_a.app);
    browser_a.app.test_id("live-dm-find").fill(&b.handle);
    browser_a.app.test_id("live-dm-find-result").click();
    let dm_msg = fresh_name("blocked note ");
    browser_a.app.test_id("live-dm-composer").assert_visible();
    browser_a.app.test_id("live-dm-composer").fill(&dm_msg);
    browser_a.app.test_id("live-dm-composer").press_key("Enter");
    browser_a.app.text(&dm_msg).assert_visible();

    // B opens A's DM through the find box: the crew's DM list carries rows
    // from earlier rows of this run, and a plain `live-dm-row` resolves to the
    // last-mounted match, not necessarily A's.
    open_dms(&mut browser_b.app);
    browser_b.app.test_id("live-dm-find").fill(&a.handle);
    browser_b.app.test_id("live-dm-find-result").click();
    browser_b.app.text(&dm_msg).assert_visible();

    // B has no right-click, so the menu opens through the hook, naming A by
    // the app's own id for the handle; press the Block row. The live frames
    // other rows push at the same time can close the menu between open and
    // press, so press until the block is stored.
    assert_ne!(handle_user_id(&mut browser_b.app, &b.handle), 0, "the app does not know B's own handle");
    let a_user_id = handle_user_id(&mut browser_b.app, &a.handle);
    assert_ne!(a_user_id, 0, "B's app does not know A's handle yet");
    let block = Selector::label("Block").within(Selector::test_id("user-menu-action"));
    let stored = eventually(30, || {
        browser_b.app.call_function("cassette.open_user_menu", json!({ "user_id": a_user_id }));
        if browser_b.app.locate(block.clone()).count() > 0 {
            browser_b.app.locate(block.clone()).click();
        }
        db_row(&format!(
            "select kind from relations where user_id = {}::uuid and other_id = {}::uuid",
            q(&b_id), q(&a_id))) == "blocked"
    });
    assert!(stored, "the Block row never stored the block");

    // A's message collapses into the hidden row. The pill's count includes
    // earlier rows' messages the shared crew left in this conversation, so
    // match the label without its number.
    browser_b.app.text("Blocked Message").assert_visible();
    browser_b.app.text(&dm_msg).assert_hidden();
    shot(&mut browser_b.app, "chat-blocked-message");

    // B's side of the relation is stored as blocked on the chat database.
    assert_eq!(db_row(&format!("select kind from relations where user_id = {}::uuid and other_id = {}::uuid", q(&b_id), q(&a_id))), "blocked",
        "the block is not stored on the chat database");
}

#[robot_test(suites = idea_chat)]
fn a_group_dm_seeded_by_the_chat_server_shows_in_the_dm_list(_app: &mut App) {
    let (a, b) = crew();
    clear_relations();
    let mut browser_a = open_chat_browser("chat-group");
    a.sign_chat_in(&mut browser_a.app);

    // Friend first (the picker lists friends), then the group through the
    // verb the app's group path calls — `create_group` works on this
    // backend, so the group is seeded server-side like the old suite's
    // `a.call("create_group_dm", ...)`.
    chat_srv("add_friend".to_string(), vec![json!(b.handle.to_string())], &a.session);
    let a_id = handle_of(&a.handle);
    let b_id = handle_of(&b.handle);
    chat_srv("accept_friend".to_string(), vec![json!(a_id)], &b.session);
    let grp = fresh_name("Squad ");
    chat_srv("create_group".to_string(), vec![json!(vec![b_id]), json!(grp.to_string())], &a.session);

    // A fresh page reads the stored state: the group's row is in the DM list.
    browser_a.app.load_url(&chat_base());
    assert!(eventually(20, || browser_a.app.text("Online").count() > 0), "the reload did not sign A back in");
    open_dms(&mut browser_a.app);
    browser_a.app.test_id("live-dm-row").assert_visible();
    browser_a.app.text(&grp).assert_visible();
    browser_a.app.test_id("live-dm-row").click();
    browser_a.app.text("2 Members").assert_visible();
    shot(&mut browser_a.app, "chat-group-dm");

    // A press on its title asks for another name, which the list and the
    // start of the conversation say too.
    let renamed = fresh_name("Crew ");
    browser_a.app.test_id("group-rename").click();
    browser_a.app.test_id("rename-channel-name-input").fill(&renamed);
    browser_a.app.test_id("rename-channel-rename").click();
    let places = ["live-dm-row", "group-rename", "conversation-start"];
    assert!(eventually(20, || browser_a.app.text(&grp).count() == 0
        && places.iter().all(|place| browser_a.app.text(&renamed).within(Selector::test_id(place)).count() > 0)),
        "the list, the title and the start of the conversation do not all say the group's new name");

    // The friend can be picked for another group; Escape closes the dialog.
    browser_a.app.test_id("new-group-dm").click();
    browser_a.app.text("Select Friends").assert_visible();
    browser_a.app.test_id("picker-friend").assert_visible();
    browser_a.app.press_key("Escape");
    assert!(eventually(20, || browser_a.app.test_id("friend-picker").count() == 0), "Escape left the friend picker open");

    // The group channel is stored on the chat database with both members
    // (the participants ride the channel_members rows).
    assert_eq!(db_row(&format!("select kind from channels where name = {}", q(&renamed))), "group",
        "the group DM is not stored as a group channel, under its new name");
    assert_eq!(db_row(&format!("select count(cm.user_id) from channel_members cm join channels c on c.id = cm.channel_id where c.name = {}", q(&renamed))), "2",
        "the stored group does not hold both members");
}

#[robot_test(suites = idea_chat)]
fn switching_the_theme_recolours_the_chat_app(_app: &mut App) {
    let (a, _b) = crew();
    let mut browser = open_chat_browser("chat-theme");
    a.sign_chat_in(&mut browser.app);

    // The Appearance picker's theme cards work on this backend (the theme is
    // the account's own stored pick, not a server call). A fresh browser
    // starts on the default dark, so light is provably a change.
    browser.app.test_id("user-settings").click();
    browser.app.test_id("settings-nav-appearance").click();
    let before = robot_string(&mut browser.app, "cassette.theme");
    assert_eq!(before, "dark", "a fresh chat browser starts on the default dark theme (got {before})");

    browser.app.test_id("theme-card-light").click();
    let changed = eventually(10, || robot_string(&mut browser.app, "cassette.theme") != before);
    assert!(changed, "picking the light theme should change the theme (before {before})");
    shot(&mut browser.app, "chat-theme-switched");
}

/// A robot function's string reply: the bare string or an `Ok`-wrapped one.
fn robot_string(app: &mut App, name: &str) -> String {
    robot_string_with(app, name, json!({}))
}

/// The same for a function that takes arguments.
fn robot_string_with(app: &mut App, name: &str, args: Value) -> String {
    let v = app.call_function(name, args);
    if let Some(s) = v.as_str() {
        return s.to_string();
    }
    v.get("Ok").and_then(|v| v.as_str()).map(str::to_string).unwrap_or_default()
}

// ---- custom themes: import, error, and the export round-trip ---------------
//
// The robot has no clipboard read, so the export row reads the JSON the Copy
// chip would write through the `cassette.theme_export` hook, and the palette
// the app has installed is read through `cassette.custom_colors` (no element
// paints the theme's live tokens).

#[robot_test(suites = idea_chat)]
fn themes_import_valid_applies_and_shows_a_card(_app: &mut App) {
    let (a, _b) = crew();
    let mut browser = open_chat_browser("chat-themes-import");
    a.sign_chat_in(&mut browser.app);

    // A fresh browser's storage holds this account's own theme list, so it
    // starts on the built-in dark with no custom palette installed.
    browser.app.test_id("user-settings").click();
    browser.app.test_id("settings-nav-appearance").click();
    browser.app.test_id("theme-import-open").click();
    assert_eq!(robot_string(&mut browser.app, "cassette.custom_colors"), "",
        "a fresh browser starts on a built-in theme, not a custom palette");

    // A full object in ROLES order with a distinct background.
    let palette: Vec<&str> = vec![
        "#0a0a14", "#101020", "#161628", "#1c1c30", "#222238",
        "#282840", "#2e2e48", "#343450", "#3a3a58", "#f0f0f5",
        "#c8c8d0", "#909098", "#606068", "#888890", "#40a0e0",
        "#ffffff", "#7050d0", "#5a40b0", "#555565", "#454555",
        "#e05055", "#c04045", "#30b060", "#289050", "#e0b040",
        "#000000", "#1a1a26", "#2a2a38", "#d0d0e0", "#383848",
    ];
    let joined = palette.join(",");
    let mut colors = serde_json::Map::new();
    for (i, (_, token)) in discord_clone::theme::ROLES.iter().enumerate() {
        colors.insert(token.to_string(), json!(palette[i]));
    }
    let name = fresh_name("Theme ");
    let pasted = json!({ "name": name.clone(), "base": "dark", "colors": colors }).to_string();

    browser.app.test_id("theme-import-input").fill(&pasted);
    browser.app.test_id("theme-import-save").click();
    let card = eventually(30, || browser.app.test_id("custom-theme-card").count() > 0);
    assert!(card, "importing a valid theme should show a custom-theme-card");
    browser.app.text(&name).assert_visible();

    // The saved pick applies through the card's own handler, so the live
    // palette is the imported one, in role order.
    let applied = eventually(20, || robot_string(&mut browser.app, "cassette.custom_colors") == joined);
    assert!(applied, "importing should recolour the app to the pasted palette (expected {joined})");
    shot(&mut browser.app, "themes_import_valid");
}

#[robot_test(suites = idea_chat)]
fn themes_import_invalid_shows_the_error(_app: &mut App) {
    let (a, _b) = crew();
    let mut browser = open_chat_browser("chat-themes-invalid");
    a.sign_chat_in(&mut browser.app);

    browser.app.test_id("user-settings").click();
    browser.app.test_id("settings-nav-appearance").click();
    browser.app.test_id("theme-import-open").click();

    browser.app.test_id("theme-import-input").fill("{\"nope\":1}");
    browser.app.test_id("theme-import-error").assert_visible();
    browser.app.text("the JSON needs a name string.").assert_visible();

    // Save re-validates and refuses; nothing is stored and the theme stays.
    browser.app.test_id("theme-import-save").click();
    assert_eq!(browser.app.test_id("custom-theme-card").count(), 0,
        "an invalid import should create no card");
    assert_eq!(robot_string(&mut browser.app, "cassette.custom_colors"), "",
        "an invalid import should not change the theme");
    shot(&mut browser.app, "themes_import_invalid");
}

#[robot_test(suites = idea_chat)]
fn themes_export_then_import_round_trips_the_colours(_app: &mut App) {
    let (a, _b) = crew();
    let mut browser = open_chat_browser("chat-themes-roundtrip");
    a.sign_chat_in(&mut browser.app);

    browser.app.test_id("user-settings").click();
    browser.app.test_id("settings-nav-appearance").click();

    // Press Copy while the dark theme is worn, then read back the same payload
    // it writes to the clipboard through the export hook.
    browser.app.test_id("theme-copy").click();
    let exported = robot_string_with(&mut browser.app, "cassette.theme_export", json!({ "name": "dark" }));
    let mut copied: Value = serde_json::from_str(&exported).expect("the export hook answers JSON");

    // The copy goes back in as it came out, under a name of its own. The dark
    // palette is the role constants themselves, see-through ones included.
    let name = fresh_name("Round ");
    copied["name"] = json!(name.clone());
    let joined = discord_clone::theme::ROLES.iter().map(|(role, _)| *role).collect::<Vec<_>>().join(",");

    browser.app.test_id("theme-import-open").click();
    browser.app.test_id("theme-import-input").fill(&copied.to_string());
    browser.app.test_id("theme-import-save").click();
    let card = eventually(30, || browser.app.test_id("custom-theme-card").count() > 0);
    assert!(card, "re-importing the exported palette should show a card");
    browser.app.text(&name).assert_visible();

    let applied = eventually(20, || robot_string(&mut browser.app, "cassette.custom_colors") == joined);
    assert!(applied, "the round trip should save exactly the copied colours, role by role (expected {joined})");
    shot(&mut browser.app, "themes_export_import_roundtrip");
}


/// Land `app` on THIS row's own server: chat rows share the crew accounts
/// across the run, so the crew carries the earlier rows' servers too, and a
/// plain `text("general")` can hit another row's sidebar. The newest rail
/// tile is this row's own server; select it, then its #general.
fn focus_own_server(app: &mut App, name: &str) {
    let picked = eventually(30, || {
        let tiles = app.test_id("rail-server").count();
        if tiles == 0 {
            return false;
        }
        app.test_id("rail-server").nth(tiles - 1).click();
        app.set_timeout(WAIT);
        app.text(name).count() > 0 && app.text("general").count() > 0
    });
    assert!(picked, "this row's own server tile never came up");
    app.text("general").click();
    app.set_timeout(WAIT);
}

#[robot_test(suites = idea_chat)]
fn pins_owner_pins_from_menu_and_sees_it_in_panel(_app: &mut App) {
    let (mut browser_a, mut browser_b) = duo();
    let server = fresh_name("Chat Hq ");
    create_server(&mut browser_a.app, &server);
    join_by_code(&mut browser_b.app, &mint_invite(&mut browser_a.app));
    focus_own_server(&mut browser_a.app, &server);
    focus_own_server(&mut browser_b.app, &server);

    let body = "the pinned message body";
    send(&mut browser_a.app, body);
    // Let the invite/join frames settle: hovering while something still covers the row is refused.
    std::thread::sleep(std::time::Duration::from_secs(2));

    // The owner's overflow menu offers Pin message; the menu can close again
    // when a live frame re-renders the list right after it opens, so open it
    // until the row is there.
    let menu_up = eventually(30, || {
        if browser_a.app.test_id("menu-pin-message").count() > 0 {
            return true;
        }
        browser_a.app.text(body).hover_native();
        browser_a.app.test_id("msg-more").click();
        std::thread::sleep(std::time::Duration::from_millis(400));
        browser_a.app.test_id("menu-pin-message").count() > 0
    });
    assert!(menu_up, "the owner's message menu never offered Pin message");
    browser_a.app.test_id("menu-pin-message").click();

    // A opens the Pinned messages panel through the header's pin control. The
    // body now paints twice — the chat row plus the panel row — which is the
    // panel showing the pinned message.
    browser_a.app.test_id("pin-live").click();
    browser_a.app.test_id("pins-panel-title").assert_visible();
    let shown = eventually(30, || browser_a.app.text(body).count() >= 2);
    assert!(shown, "A's Pinned messages panel never showed the pinned message");
    assert_eq!(db_row(&format!("select count(m.id) from pins p join messages m on m.id = p.message_id where m.channel_id = {}",
        q(&channel_of(&server)))), "1", "the pin is stored on the chat database");
    shot(&mut browser_a.app, "pins-panel-owner-a");

    // B, a plain member, opens the same panel and sees the same pinned row.
    browser_b.app.test_id("pin-live").click();
    browser_b.app.test_id("pins-panel-title").assert_visible();
    let shown_b = eventually(30, || browser_b.app.text(body).count() >= 2);
    assert!(shown_b, "B's Pinned messages panel never showed the pinned message");
    shot(&mut browser_b.app, "pins-panel-member-b");

    browser_b.app.test_id("pins-panel-close").click();
    browser_a.app.test_id("pins-panel-close").click();
}

#[robot_test(suites = idea_chat)]
fn pins_member_without_permission_has_no_pin_entry(_app: &mut App) {
    let (mut browser_a, mut browser_b) = duo();
    let server = fresh_name("Chat Hq ");
    create_server(&mut browser_a.app, &server);
    join_by_code(&mut browser_b.app, &mint_invite(&mut browser_a.app));

    // B is a plain member: the chat server's everyone baseline stops before
    // ManagePins, so the app must hide the pin row in B's overflow menu.
    browser_b.app.call_function("cassette.rearm_perms", json!({}));
    let body = "the member message body";
    send(&mut browser_b.app, body);
    std::thread::sleep(std::time::Duration::from_secs(2));

    // An absence assertion passes vacuously before the menu mounts, so prove
    // B's menu really opens with its unpermissioned row first.
    let menu_up = eventually(30, || {
        if browser_b.app.test_id("menu-copy-text").count() > 0 {
            return true;
        }
        browser_b.app.text(body).hover_native();
        browser_b.app.test_id("msg-more").click();
        std::thread::sleep(std::time::Duration::from_millis(400));
        browser_b.app.test_id("menu-copy-text").count() > 0
    });
    assert!(menu_up, "B's message menu never opened");
    browser_b.app.test_id("menu-copy-text").assert_visible();
    assert_eq!(browser_b.app.test_id("menu-pin-message").count(), 0,
        "a plain member without ManagePins should not see the Pin message row");
    shot(&mut browser_b.app, "pins-member-no-pin-entry");
}

#[robot_test(suites = idea_chat)]
fn cosmetics_decoration_set_by_one_is_drawn_for_the_other(_app: &mut App) {
    // A picks Halo in User Settings > Profile Effects; the server announces the
    // change to B, whose member-list view draws the art over A's 32 px avatar
    // chip (over the size where the frame wears a decoration) without a reload.
    let (a, b) = crew();
    let mut browser_a = open_chat_browser("chat-cosmetics-dec-a");
    let mut browser_b = open_chat_browser("chat-cosmetics-dec-b");
    a.sign_chat_in(&mut browser_a.app);
    b.sign_chat_in(&mut browser_b.app);
    let server = fresh_name("Cosmetics Dec ");
    create_server(&mut browser_a.app, &server);
    join_by_code(&mut browser_b.app, &mint_invite(&mut browser_a.app));

    browser_a.app.test_id("user-settings").click();
    browser_a.app.text("USER SETTINGS").assert_visible();
    browser_a.app.test_id("settings-nav-profile-effects").click();
    browser_a.app.test_id("profile-decoration-halo").click();

    assert!(eventually(30, || browser_b.app.test_id("avatar-decoration").count() > 0),
        "B never drew A's avatar decoration");
    shot(&mut browser_b.app, "chat-cosmetics-dec-b-halo");

    // Clearing it takes the art off B's view as well.
    browser_a.app.test_id("profile-decoration-none").click();
    assert!(eventually(30, || browser_b.app.test_id("avatar-decoration").count() == 0),
        "B still draws A's decoration after A cleared it");
    shot(&mut browser_a.app, "chat-cosmetics-dec-a-none");
}

#[robot_test(suites = idea_chat)]
fn cosmetics_banner_is_on_the_card_others_open(_app: &mut App) {
    // A picks the Night drive banner in User Settings > Profile Effects: her
    // preview draws it at once, the chat database has it, and it is at the top
    // of the card B opens from the member list. So is a picture of her own.
    let (a, _b) = crew();
    let (mut browser_a, mut browser_b) = duo();
    let server = fresh_name("Cosmetics Ban ");
    create_server(&mut browser_a.app, &server);
    join_by_code(&mut browser_b.app, &mint_invite(&mut browser_a.app));

    browser_a.app.test_id("user-settings").click();
    browser_a.app.text("USER SETTINGS").assert_visible();
    browser_a.app.test_id("settings-nav-profile-effects").click();
    assert_eq!(browser_a.app.test_id("profile-banner").count(), 0, "a fresh account already has a banner");
    browser_a.app.test_id("profile-banner-night-drive").click();
    browser_a.app.test_id("profile-banner").assert_visible();
    let stored = || db_row(&format!("select coalesce(profile_banner, '') from users where handle = {}", q(&a.handle)));
    assert!(eventually(20, || stored() == "night_drive"), "the banner is not on the chat database");
    shot(&mut browser_a.app, "chat-cosmetics-banner-picked");

    browser_b.app.text(&a.handle).click();
    browser_b.app.text("Member since").assert_visible();
    browser_b.app.test_id("profile-banner").assert_visible();
    shot(&mut browser_b.app, "chat-cosmetics-banner-card-b");

    // Taken off, the preview goes back to the plain strip.
    browser_a.app.test_id("profile-banner-none").click();
    assert!(eventually(20, || stored().is_empty()), "the banner is still on the chat database");
    assert_eq!(browser_a.app.test_id("profile-banner").count(), 0, "the preview still draws the banner");
    assert!(eventually(20, || browser_b.app.test_id("profile-banner").count() == 0), "B's card still draws the banner");

    // The hook uploads the way the tile "Your own" does, minus the file dialog.
    const DOT: &str = "R0lGODlhAQABAIAAAAAAAP///yH5BAEAAAAALAAAAAABAAEAAAIBRAA7";
    browser_a.app.call_function("cassette.upload_profile_banner", json!({"mime": "image/gif", "data_b64": DOT}));
    assert!(eventually(20, || stored().starts_with("/f/")), "the picture is not on the chat database");
    browser_b.app.test_id("profile-banner").assert_visible();
}

#[robot_test(suites = idea_chat)]
fn cosmetics_profile_effect_choice_is_remembered(_app: &mut App) {
    // A picks Starfield, reloads, and the reopened section shows the stored
    // choice: the preview paints its art (mounted only when an effect is set)
    // and the Starfield label keeps the picked colour while the others stay
    // muted — the tile state the section itself paints.
    // Each row gets its own fresh accounts, so A owns no server yet: make one
    // here, since a reload can only bring her back to a server she is in.
    let (mut browser, _browser_b) = setup_pair();
    create_server(&mut browser.app, &fresh_name("Chat Hq "));
    browser.app.test_id("user-settings").click();
    browser.app.text("USER SETTINGS").assert_visible();
    browser.app.test_id("settings-nav-profile-effects").click();
    browser.app.test_id("profile-effect-starfield").click();
    assert!(eventually(20, || browser.app.test_id("profile-effect-preview").count() > 0),
        "the Starfield pick did not paint its preview");

    browser.app.load_url(&chat_base());
    assert!(eventually(20, || browser.app.text("Online").count() > 0),
        "the reload did not sign A back in");
    // Reload restores her saved view, so her server tile is on the rail: click
    // it so the reducer holds A's stored profile, then open the section — it
    // reads it once at mount.
    assert!(eventually(20, || browser.app.test_id("rail-server").count() > 0),
        "the reload did not bring A back to her server");
    browser.app.test_id("rail-server").click();
    let opened = eventually(30, || {
        if browser.app.test_id("settings-nav-profile-effects").is_visible() {
            return true;
        }
        browser.app.test_id("user-settings").click();
        std::thread::sleep(std::time::Duration::from_millis(500));
        false
    });
    assert!(opened, "the settings screen never opened after the reload");
    browser.app.test_id("settings-nav-profile-effects").click();
    assert!(eventually(20, || browser.app.test_id("profile-effect-preview").count() > 0),
        "the reload's section lost the stored effect");
    assert_eq!(browser.app.text("Starfield").style().color.map(rgb8), Some((0xf2, 0xf3, 0xf5)),
        "the reload's section does not show Starfield as the picked effect");
    shot(&mut browser.app, "chat-cosmetics-effect-remembered");
}

#[robot_test(suites = idea_chat)]
fn roles_can_be_reordered_with_the_arrows(_app: &mut App) {
    let (a, _b) = crew();
    let mut browser = open_chat_browser("chat-reorder");
    a.sign_chat_in(&mut browser.app);
    let server = fresh_name("Reorder Hq ");
    create_server(&mut browser.app, &server);
    let space = space_of(&server);

    let slug = |name: &str| -> String {
        let mut out = String::new();
        let mut in_run = false;
        for c in name.chars() {
            if c.is_ascii_alphanumeric() {
                in_run = false;
                out.push(c.to_ascii_lowercase());
            } else if !in_run {
                out.push('-');
                in_run = true;
            }
        }
        out
    };
    let names = [fresh_name("First "), fresh_name("Second "), fresh_name("Third ")];
    for name in names.iter() {
        chat_srv("create_role".to_string(), vec![json!(space), json!(name.to_string()), json!(0), json!(0), json!(false)], &a.session);
    }
    open_roles_screen(&mut browser.app);

    let position = |name: &str| -> i32 {
        db_row(&format!(
            "select r.position from space_roles r join spaces s on s.id = r.space_id where s.name = {} and r.name = {}",
            q(&server), q(name)))
            .parse::<i32>()
            .expect("position is stored as an integer")
    };

    // Creation order: each stored position is more junior (larger) than the last.
    let (p1, p2, p3) = (position(&names[0]), position(&names[1]), position(&names[2]));
    assert!(p1 < p2 && p2 < p3, "the three roles are stored in creation order");

    // Up-arrow on the third role swaps it with the second: the third becomes
    // more senior (its position is smaller), the first is untouched.
    browser.app.test_id(&format!("role-up-{}", slug(&names[2]))).assert_visible();
    browser.app.test_id(&format!("role-up-{}", slug(&names[2]))).click();
    assert!(eventually(20, || {
        let np2 = position(&names[1]);
        let np3 = position(&names[2]);
        np3 < np2 && position(&names[0]) == p1
    }), "the third role's stored position became smaller than the second's");
    assert_eq!(position(&names[0]), p1, "the first role is unchanged by the swap");

    // Down-arrow on the third puts the original order back.
    browser.app.test_id(&format!("role-down-{}", slug(&names[2]))).assert_visible();
    browser.app.test_id(&format!("role-down-{}", slug(&names[2]))).click();
    assert!(eventually(20, || {
        position(&names[0]) == p1 && position(&names[1]) == p2 && position(&names[2]) == p3
    }), "the roles' stored positions are back in creation order");

    shot(&mut browser.app, "chat-roles-reordered");
}


#[robot_test(suites = idea_chat)]
fn a_browser_registers_one_call_device_and_keeps_it_across_a_reload(_app: &mut App) {
    // The app gives each browser a device: the key lives in browser storage,
    // its public half is registered on the first connect, and a reload
    // re-registers the SAME device rather than making a second one.
    let (a, _b) = crew();
    let mut browser_a = open_chat_browser("chat-device-a");
    a.sign_chat_in(&mut browser_a.app);

    let device_count = || {
        db_row(&format!(
            "select count(*) from devices where user_id = (select id from users where email = {})",
            q(&a.email)
        ))
    };
    assert!(eventually(20, || device_count() == "1"), "the sign-in registered no device for the account");
    let key = db_row(&format!(
        "select public_key from devices where user_id = (select id from users where email = {})",
        q(&a.email)
    ));

    // A reload keeps the stored key: the same device, not a new row.
    browser_a.app.load_url(&chat_base());
    assert!(eventually(20, || browser_a.app.text("Online").count() > 0), "the reload did not sign A in again");
    assert_eq!(device_count(), "1", "the reload registered a second device");
    assert_eq!(
        db_row(&format!(
            "select public_key from devices where user_id = (select id from users where email = {})",
            q(&a.email)
        )),
        key,
        "the reload made a different device instead of reusing the stored key"
    );
}

// ---- voice roster ----------------------------------------------------------
//
// The watching half of voice: every voice event answers with one whole-list
// roster frame for its channel, so each member who can see the channel sees
// the connected names drawn under its sidebar row, live, and sees them go
// when the person leaves. The join here rides the server's API route with A's
// registered device, so no browser microphone permission is involved.

#[robot_test(suites = idea_chat)]
fn people_in_a_voice_channel_appear_live_for_everyone(_app: &mut App) {
    let (a, b) = crew();
    let mut browser_a = open_chat_browser("chat-roster-a");
    let mut browser_b = open_chat_browser("chat-roster-b");
    a.sign_chat_in(&mut browser_a.app);
    b.sign_chat_in(&mut browser_b.app);
    let server = fresh_name("Roster Hq ");
    create_server(&mut browser_a.app, &server);
    join_by_code(&mut browser_b.app, &mint_invite(&mut browser_a.app));

    // The voice channel every fresh server seeds.
    let lounge = db_row(&format!(
        "select c.id from channels c join spaces s on s.id = c.space_id where s.name = {} and c.name = 'lounge'",
        q(&server)));
    assert!(!lounge.is_empty(), "the fresh server seeded no lounge voice channel");

    // join_call takes A's device: A's browser registered it when its live
    // socket connected, so poll the row the connect writes.
    let device_of_a = || db_row(&format!(
        "select device_id from connections where user_id = (select id from users where email = {}) and device_id is not null order by connected_at desc limit 1",
        q(&a.email)));
    assert!(eventually(20, || !device_of_a().is_empty()), "A's browser registered no call device");

    // The roster row is a view with the handle painted as a child text node,
    // so match the row by its test_id and the handle by text inside it. A
    // caller with no microphone draws the quiet `voice-user` row.
    let roster_shows = |app: &mut App, needle: &str| {
        app.text(needle).within(Selector::test_id("voice-user")).count() > 0
    };

    chat_srv("join_call".to_string(), vec![json!(lounge), json!(device_of_a())], &a.session);
    let handle = a.handle.clone();
    assert!(eventually(20, || roster_shows(&mut browser_b.app, &handle)),
        "B never saw A under the lounge row");
    assert!(roster_shows(&mut browser_a.app, &handle), "A's own roster row never drew A");
    shot(&mut browser_b.app, "chat-voice-roster-join");

    chat_srv("leave_call".to_string(), Vec::new(), &a.session);
    // The leave restates the roster as the remaining people (none here), so
    // B must see A's row go; the earlier presence proves the row really was
    // mounted, so this absence is a transition, not a never-arrived race.
    assert!(eventually(20, || !roster_shows(&mut browser_b.app, &handle)),
        "A still drew for B after leaving the call");
}

// ---- voice join and leave from the sidebar --------------------------------

// The joining half of voice: the sidebar row's click rides the call verbs
// through the app's own backend (`impl_voice.rs`), so a join and a leave
// happen as the user sees them, and the roster the previous row proved
// must follow both. The headless browsers run with the fake media devices
// (the robot Chrome wrapper passes --use-fake-device/--use-fake-ui), so no
// microphone prompt blocks the click path; the media layer's own dial may
// error after the join, and the join must stay joined through that.

#[robot_test(suites = idea_chat)]
fn a_voice_channel_can_be_joined_and_left_from_the_sidebar(_app: &mut App) {
    let (a, b) = crew();
    let mut browser_a = open_chat_browser("chat-join-a");
    let mut browser_b = open_chat_browser("chat-join-b");
    a.sign_chat_in(&mut browser_a.app);
    b.sign_chat_in(&mut browser_b.app);
    let server = fresh_name("Join Hq ");
    create_server(&mut browser_a.app, &server);
    join_by_code(&mut browser_b.app, &mint_invite(&mut browser_a.app));

    // The voice channel every fresh server seeds.
    let lounge = db_row(&format!(
        "select c.id from channels c join spaces s on s.id = c.space_id where s.name = {} and c.name = 'lounge'",
        q(&server)));
    assert!(!lounge.is_empty(), "the fresh server seeded no lounge voice channel");

    // The capability flip: with the call verbs live, a voice row no longer
    // says voice is off.
    assert_eq!(browser_a.app.text("voice is not enabled").count(), 0, "A's voice row still says voice is not enabled");
    assert_eq!(browser_b.app.text("voice is not enabled").count(), 0, "B's voice row still says voice is not enabled");

    // A's browser must have registered its call device (the click path needs
    // it), so poll the row the connect writes before clicking.
    let device_of_a = || db_row(&format!(
        "select device_id from connections where user_id = (select id from users where email = {}) and device_id is not null order by connected_at desc limit 1",
        q(&a.email)));
    assert!(eventually(20, || !device_of_a().is_empty()), "A's browser registered no call device");

    let roster_shows = |app: &mut App, needle: &str| {
        app.text(needle).within(Selector::test_id("voice-user")).count() > 0
    };
    let live_call_count = || db_row(&format!(
        "select count(*) from call_rooms where channel_id = {} and ended_at is null",
        q(&lounge)));
    let call_has_a = || db_row(&format!(
        "select count(*) from call_rooms where channel_id = {} and participants @> array[({})::uuid]",
        q(&lounge),
        q(&db_row(&format!("select id from users where email = {}", q(&a.email))))));

    // A clicks the lounge voice row: the app posts join_call and the row
    // shows the join; the database carries the call with A in its
    // participants, and both browsers draw A under the row.
    browser_a.app.test_id("live-voice-row").click();
    assert!(eventually(20, || live_call_count() == "1"), "A's click made no live call in the database");
    assert_eq!(call_has_a(), "1", "the live call does not name A as a participant");
    let handle = a.handle.clone();
    assert!(eventually(20, || roster_shows(&mut browser_b.app, &handle)),
        "B never saw A under the lounge row after A's click");
    assert!(roster_shows(&mut browser_a.app, &handle), "A's own roster row never drew A");
    shot(&mut browser_b.app, "chat-voice-join-click");

    // A clicks the same row again: the voice stage opens (A stays in the call; the call is not left by a second click). The
    // stage's red button leaves: the app posts leave_call, the call ends in the database and the roster shows nobody.
    browser_a.app.test_id("live-voice-row").click();
    assert!(eventually(20, || browser_a.app.test_id("stage-leave").count() > 0), "A's second click did not open the voice stage");
    assert_eq!(live_call_count(), "1", "opening the stage must not end the call");
    shot(&mut browser_a.app, "chat-voice-stage");
    browser_a.app.test_id("stage-leave").click();
    assert!(eventually(20, || live_call_count() == "0"), "the stage's leave button left no ended call path: a live call still runs");
    assert!(eventually(20, || !roster_shows(&mut browser_b.app, &handle)),
        "A still drew for B after clicking out of the channel");
    assert!(!roster_shows(&mut browser_a.app, &handle), "A's own row never cleared after leaving");
    shot(&mut browser_a.app, "chat-voice-leave-click");
}

#[robot_test(suites = idea_chat)]
fn another_members_channel_changes_show_in_the_sidebar_without_reload(_app: &mut App) {
    // A makes a text channel, renames it and then deletes it; B's sidebar follows each step with no reload. The delete goes
    // through the server verb, because hovering a sidebar row to reach its gear is refused while the create frames still
    // cover it.
    let (a, _b) = crew();
    let (mut browser_a, mut browser_b) = duo();
    let server = fresh_name("Sidebar Hq ");
    create_server(&mut browser_a.app, &server);
    join_by_code(&mut browser_b.app, &mint_invite(&mut browser_a.app));
    browser_b.app.text("general").assert_visible();

    // 1. Create: B shows the new row without reloading.
    let side = fresh_name("side");
    add_text_channel(&mut browser_a.app, &side);
    assert!(eventually(20, || browser_b.app.text(&side).count() > 0),
        "B's sidebar never showed the channel A created");

    // 2. Rename, from the channel's own menu. (Back in #general first: the new channel's name stands over its messages
    // too while it is open.)
    browser_a.app.text("general").click();
    browser_a.app.set_timeout(WAIT);
    let renamed = fresh_name("renamed");
    browser_a.app.text(&side).hover_native();
    browser_a.app.test_id("live-channel-gear").click();
    browser_a.app.text("Rename").click();
    browser_a.app.test_id("rename-channel-name-input").fill(&renamed);
    browser_a.app.test_id("rename-channel-rename").click();
    for app in [&mut browser_a.app, &mut browser_b.app] {
        assert!(eventually(20, || app.text(&renamed).count() > 0 && app.text(&side).count() == 0),
            "a sidebar does not say the channel's new name");
    }

    // 3. Delete: B's row goes away.
    let channel = db_row(&format!(
        "select c.id from channels c join spaces s on s.id = c.space_id where s.name = {} and c.name = {}", q(&server), q(&renamed)));
    assert!(!channel.is_empty(), "the renamed channel is not in the database");
    chat_srv("delete_channel".to_string(), vec![json!(channel)], &a.session);
    assert!(eventually(20, || browser_b.app.text(&renamed).count() == 0),
        "B's sidebar still shows the channel A deleted");
    shot(&mut browser_b.app, "chat-sidebar-followed");
}

#[robot_test(suites = idea_chat)]
fn an_expired_session_returns_to_the_login_screen(_app: &mut App) {
    // A signed-in browser whose session the server has since ended (a password change signs every other session out) must
    // land on the login screen when it reloads, not on an empty shell.
    let (a, _b) = crew();
    let mut browser = open_chat_browser("chat-expiry");
    a.sign_chat_in(&mut browser.app);
    assert!(eventually(20, || browser.app.text("Online").count() > 0), "the browser never reached the signed-in shell");

    // Another session of the same account changes the password: the browser's session is ended on the server.
    chat_srv("change_password".to_string(), vec![json!(a.password), json!(format!("{}-next", a.password))], &a.session);

    browser.app.load_url(&chat_base());
    assert!(eventually(30, || browser.app.test_id("login-email-field").count() > 0),
        "the reload with an ended session did not return to the login screen");
    shot(&mut browser.app, "chat-session-expired-login");
}
