//! Robot functions the E2E suite (`tests/robot.rs`) reads app state through,
//! for state no element shows: the colour theme, the message a search result
//! jumped to, and the chosen app icon. They are read-only, and like all robot
//! functions they do nothing outside an `idealyst dev` / `idealyst test` build.
//!
//! Outside a robot build `register` compiles to nothing, so rustc sees the
//! functions (and `crate::app::jump_target`) as unused there; they are not.
#![allow(dead_code)]

/// The active colour theme's key (`"dark"`, `"ash"`, ...).
#[runtime_core::robot_fn(name = "cassette.theme")]
fn theme_key() -> Result<String, String> {
    Ok(crate::theme::current().key().to_string())
}

/// The active custom palette, its 30 colours joined in role order ("" when a
/// built-in theme is active): no element paints the theme's live tokens, so
/// the suite reads the background colour through this.
#[runtime_core::robot_fn(name = "cassette.custom_colors")]
fn custom_colors() -> Result<String, String> {
    Ok(crate::theme::current_custom().map(|c| c.join(",")).unwrap_or_default())
}

/// The JSON the Appearance tab's Copy control puts on the clipboard for the
/// built-in theme `name`: the robot has no clipboard read, so the suite reads
/// the copy's source through this hook instead.
#[runtime_core::robot_fn(name = "cassette.theme_export")]
fn theme_export(name: String) -> Result<String, String> {
    let theme = crate::theme::ThemeName::from_key(&name).ok_or_else(|| "no such theme".to_string())?;
    Ok(crate::theme_io::export_json(&name, crate::theme_io::builtin_base(theme), &crate::theme_io::builtin_colors(theme)))
}

/// The id of the message a jump (search result, reply, pin) is highlighting.
#[runtime_core::robot_fn(name = "cassette.jump_target")]
fn jump_target() -> Result<Option<i64>, String> {
    Ok(crate::app::jump_target())
}

/// The chosen app icon's key.
#[runtime_core::robot_fn(name = "cassette.app_icon")]
fn app_icon() -> Result<String, String> {
    Ok(crate::app_icon::current().key().to_string())
}

/// The colour the active server's named role of this name is drawn in, as
/// stored in the role snapshot ("" when no such role).
#[runtime_core::robot_fn(name = "cassette.role_named")]
fn role_named_color(name: String) -> Result<String, String> {
    let color = crate::mentions::roles()
        .roles
        .into_iter()
        .find(|r| r.name == name)
        .map(|r| r.color.clone())
        .unwrap_or_default();
    Ok(color)
}

/// The colour `username`'s name is drawn in, from their highest held role
/// ("" when they hold no coloured role).
#[runtime_core::robot_fn(name = "cassette.name_color")]
fn name_color(username: String) -> Result<String, String> {
    Ok(crate::mentions::name_color(username.as_str()).unwrap_or_default())
}

/// The runs the markdown SDK's renderer paints for `body`, one line per run
/// as `text~flags` (e.g. `boldword~bold`, `codeword~code`, plain runs bare):
/// the SDK builds its semantic DOM outside the robot registry, so the suite
/// reads the parse this way instead of hunting text nodes it cannot see.
/// The walk mirrors the SDK's own pulldown-cmark state machine
/// (`markdown::parse`) with the same option flags.
#[runtime_core::robot_fn(name = "cassette.md_runs")]
fn md_runs(body: String) -> Result<Vec<String>, String> {
    use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};
    let mut opts = Options::empty();
    opts.insert(Options::ENABLE_STRIKETHROUGH);
    opts.insert(Options::ENABLE_TABLES);
    opts.insert(Options::ENABLE_TASKLISTS);
    let mut out: Vec<String> = Vec::new();
    let mut bold: usize = 0;
    let mut italic: usize = 0;
    let mut strike: usize = 0;
    for ev in Parser::new_ext(body.as_str(), opts) {
        match ev {
            Event::Start(Tag::Strong) => bold += 1,
            Event::End(TagEnd::Strong) => bold = bold.saturating_sub(1),
            Event::Start(Tag::Emphasis) => italic += 1,
            Event::End(TagEnd::Emphasis) => italic = italic.saturating_sub(1),
            Event::Start(Tag::Strikethrough) => strike += 1,
            Event::End(TagEnd::Strikethrough) => strike = strike.saturating_sub(1),
            Event::Text(t) => out.push(run(&t, bold, italic, strike, false)),
            Event::Code(t) => out.push(run(&t, bold, italic, strike, true)),
            Event::SoftBreak => out.push(run(" ", bold, italic, strike, false)),
            Event::HardBreak => out.push(run("\n", bold, italic, strike, false)),
            _ => {},
        }
    }
    Ok(out)
}

/// One run line: the text plus its flags joined after `~` (no suffix for a
/// plain run).
fn run(t: &str, bold: usize, italic: usize, strike: usize, code: bool) -> String {
    let mut flags: Vec<String> = Vec::new();
    if bold > 0 { flags.push("bold".to_string()) }
    if italic > 0 { flags.push("italic".to_string()) }
    if strike > 0 { flags.push("strike".to_string()) }
    if code { flags.push("code".to_string()) }
    match flags.is_empty() {
        true => t.to_string(),
        false => t.to_string() + "~" + &flags.join("+"),
    }
}

/// Re-enter the active server the way a page reload does: fetch its roles and
/// the signed-in user's permissions, arming the dropdown's permission rows.
#[runtime_core::robot_fn(name = "cassette.rearm_perms")]
fn rearm_perms() -> Result<(), String> {
    match crate::mentions::server_id() {
        Some(sid) => {
            crate::mentions::load_roles(sid);
            Ok(())
        }
        None => Err("no active server".to_string()),
    }
}

/// Open a user's context menu (Profile, Mention, Message, friend and block
/// actions) the way a right-click on their name does: the robot has no
/// secondary press, so the suite calls this instead of right-clicking.
#[runtime_core::robot_fn(name = "cassette.open_user_menu")]
fn open_user_menu(user_id: i64) -> Result<(), String> {
    crate::mentions::open_user_menu(user_id, 200.0, 200.0);
    Ok(())
}

/// The app's i64 for a chat handle: the suite needs it to name a person to
/// `cassette.open_user_menu`, since the chat database speaks UUIDs and the
/// app its first-seen ids.
#[runtime_core::robot_fn(name = "cassette.handle_id")]
fn handle_id(handle: String) -> Result<i64, String> {
    Ok(crate::backend::chat_user_id_of(&handle))
}

/// The active server's custom emoji names. The suite waits on this before
/// typing `:name:` so the composer's client-side encode sees the new emoji.
#[runtime_core::robot_fn(name = "cassette.custom_emoji_names")]
fn custom_emoji_names() -> Result<Vec<String>, String> {
    Ok(crate::custom_emoji::list().iter().map(|e| e.name.clone()).collect())
}

/// Upload a server icon for the active live server the way the settings
/// panel's Change Icon button does, minus the native file picker (which no
/// in-page robot can tap): `mime` + base64 `data_b64` bytes run through the
/// same validate → encode → `set_server_icon` path.
#[runtime_core::robot_fn(name = "cassette.upload_server_icon")]
async fn upload_server_icon(mime: String, data_b64: String) -> Result<String, String> {
    let sid = crate::mentions::server_id().ok_or_else(|| "no active live server".to_string())?;
    let bytes = crate::profile_settings::b64_decode(&data_b64)?;
    let url = crate::profile_settings::encode_small_image(&mime, &bytes)?;
    match crate::backend::set_server_icon(sid, Some(url)).await {
        Ok(res) => Ok(res.icon_url.clone().unwrap_or_default()),
        Err(e) => Err(e),
    }
}

/// Upload a profile banner for the signed-in account the way its tile on the
/// Profile Effects page does, minus the native file picker and the dialog that
/// positions a still picture. Answers the picture's address.
#[runtime_core::robot_fn(name = "cassette.upload_profile_banner")]
async fn upload_profile_banner(mime: String, data_b64: String) -> Result<String, String> {
    let bytes = crate::profile_settings::b64_decode(&data_b64)?;
    let url = crate::profile_settings::encode_small_image(&mime, &bytes)?;
    crate::backend::set_profile_banner(Some(url)).await.map(Option::unwrap_or_default)
}

/// Upload a custom emoji for the active live server the way the Emoji
/// settings section's Upload Image button does, minus the native file
/// picker. Answers the emoji's `/media/…` image path.
#[runtime_core::robot_fn(name = "cassette.upload_server_emoji")]
async fn upload_server_emoji(name: String, mime: String, data_b64: String) -> Result<String, String> {
    let sid = crate::mentions::server_id().ok_or_else(|| "no active live server".to_string())?;
    let bytes = crate::profile_settings::b64_decode(&data_b64)?;
    let url = crate::emoji_settings::encode(&mime, bytes).await?;
    match crate::backend::upload_emoji(sid, name.to_string(), url).await {
        Ok(e) => Ok(e.image.clone()),
        Err(err) => Err(err),
    }
}

/// Upload a sticker for the active live server the way the Stickers
/// settings section's Upload Image button does, minus the native file
/// picker. Answers the new sticker's id.
#[runtime_core::robot_fn(name = "cassette.upload_server_sticker")]
async fn upload_server_sticker(name: String, mime: String, data_b64: String) -> Result<String, String> {
    let sid = crate::mentions::server_id().ok_or_else(|| "no active live server".to_string())?;
    let bytes = crate::profile_settings::b64_decode(&data_b64)?;
    let url = crate::sticker_settings::encode(&mime, &bytes)?;
    crate::backend::upload_sticker(sid, name, String::new(), url).await.map(|s| s.id.to_string())
}

/// The joined voice channel's call-audio elements as JSON: one entry per
/// other person's audio track, with whether it is paused or muted, its
/// readyState and currentTime ("[]" outside a call).
#[runtime_core::robot_fn(name = "cassette.call_audio")]
fn call_audio(channel_id: i64) -> Result<String, String> {
    Ok(crate::backend::call_audio_state(channel_id))
}

/// THIS tab's local per-person volume table, one line per remote:
/// `<user id>=<position>,<muted>` (LOCAL ONLY — no other tab's hook sees it).
#[runtime_core::robot_fn(name = "cassette.call_volume")]
fn call_volume() -> Result<String, String> {
    Ok(crate::backend::call_volume_state())
}

/// Open (or close) one remote's voice-tile volume menu in THIS tab. The web
/// bridge never delivers a secondary press, so the suite drives the tile's
/// opener through this hook instead — the same flip a real browser's right
/// click on the tile's name row makes.
#[runtime_core::robot_fn(name = "cassette.open_voice_tile")]
fn open_voice_tile(user_id: i64) -> Result<(), String> {
    crate::app::open_voice_tile(user_id);
    Ok(())
}

/// What this tab's live call does with the microphone: "muted" (sends silence), "live" or "no call".
#[runtime_core::robot_fn(name = "cassette.mic_state")]
fn mic_state() -> Result<String, String> {
    Ok(crate::backend::mic_state())
}

/// How many <video> elements on the page are painting a frame: a tile that
/// shows a real camera or screen, not the avatar stand-in.
#[runtime_core::robot_fn(name = "cassette.video_playing")]
fn video_playing() -> Result<u32, String> {
    Ok(crate::backend::playing_videos())
}

/// The active backend's capability report, as `describe`'s `key=value`
/// clauses: the suite asserts what the seam says the backend can do.
#[runtime_core::robot_fn(name = "cassette.capabilities")]
fn capabilities() -> Result<String, String> {
    Ok(crate::backend::capabilities_impl::describe())
}

/// Override the cached capability report at runtime — e.g.
/// `cassette.force_capabilities("gifs=false e2ee=true")` hides the GIF
/// button and shows the e2ee lock in the default (Cassette) build, so the
/// suite can watch a capability-gated control hide without rebuilding the
/// app against the other backend. An empty spec restores the backend's own
/// report.
#[runtime_core::robot_fn(name = "cassette.force_capabilities")]
fn force_capabilities(spec: String) -> Result<String, String> {
    crate::backend::capabilities_impl::force(spec);
    Ok(crate::backend::capabilities_impl::describe())
}

/// Register the functions; called once from `app()`.
pub(crate) fn register() {
    runtime_vocabulary::robot_fn::register(theme_key::robot());
    runtime_vocabulary::robot_fn::register(custom_colors::robot());
    runtime_vocabulary::robot_fn::register(theme_export::robot());
    runtime_vocabulary::robot_fn::register(jump_target::robot());
    runtime_vocabulary::robot_fn::register(app_icon::robot());
    runtime_vocabulary::robot_fn::register(role_named_color::robot());
    runtime_vocabulary::robot_fn::register(name_color::robot());
    runtime_vocabulary::robot_fn::register(rearm_perms::robot());
    runtime_vocabulary::robot_fn::register(open_user_menu::robot());
    runtime_vocabulary::robot_fn::register(handle_id::robot());
    runtime_vocabulary::robot_fn::register(md_runs::robot());
    runtime_vocabulary::robot_fn::register(custom_emoji_names::robot());
    runtime_vocabulary::robot_fn::register(upload_server_icon::robot());
    runtime_vocabulary::robot_fn::register(upload_profile_banner::robot());
    runtime_vocabulary::robot_fn::register(upload_server_emoji::robot());
    runtime_vocabulary::robot_fn::register(upload_server_sticker::robot());
    runtime_vocabulary::robot_fn::register(call_audio::robot());
    runtime_vocabulary::robot_fn::register(call_volume::robot());
    runtime_vocabulary::robot_fn::register(open_voice_tile::robot());
    runtime_vocabulary::robot_fn::register(video_playing::robot());
    runtime_vocabulary::robot_fn::register(mic_state::robot());
    runtime_vocabulary::robot_fn::register(capabilities::robot());
    runtime_vocabulary::robot_fn::register(force_capabilities::robot());
}
