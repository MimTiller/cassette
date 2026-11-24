# The known voice failure

`voice::the_other_caller_is_heard_deafen_is_local_and_speaking_shows`
(`discord-clone/tests/robot/voice.rs:293`) is the row people call "the known
voice failure". In the full suite run on 2026-11-18 (V100 host, RWND main,
commit 83e1ef6) all six `voice::` rows passed — but this row passed as a skip:
with `CALL_PROVIDER` unset it returned before running a single live assertion.
This document reads the test, the app's voice code and `support.rs`; nothing
here was run.

## The test

Step by step, with line numbers in `discord-clone/tests/robot/voice.rs`:

1. `signed_out_off_call(app)` (294) — leaves a call if one is up, then the
   `signed_out` teardown from `support.rs`.
2. The gate (297–300):

   ```rust
   if !live_provider() {
       eprintln!("[skip] hearing needs a live provider: set CALL_PROVIDER=idea-chat to run it");
       return;
   }
   ```

   `live_provider()` (42–47) reads the test process's own `CALL_PROVIDER` and
   is true only for the value `idea-chat`. Unset or any other value: the test
   exits with zero assertions run and the suite prints `ok`. This is exactly
   what the 2026-11-18 run did — a green row that proved nothing.
3. Setup (301–309): `voice_crew_with_sid(app, "heara")` signs account A into a
   fresh server with a fresh voice channel named `meet`; then
   `list_channels` picks the voice channel id and
   `assert!(cid > 0, "no voice channel listed: …")` (309).
4. A joins (313–314): `call_voice` taps `live-voice-row`, then
   `app.text("Voice Connected").assert_visible()` — the app paints that label
   only while `voice_connected` (`discord-clone/src/app/user_panel.rs:142`).
5. B joins from a second browser (317–332): A mints an invite
   (`create_invite`), raises everyone's permissions
   (`set_everyone_permissions`, 196609, asserted at 319), B signs in, redeems
   the invite through the rail's join modal, and taps `live-voice-row`; B's
   page must also show `Voice Connected` (332).
6. B hears A (336–351): through the `cassette.call_audio` hook
   (`discord-clone/src/robot_hooks.rs:181` → `backend::call_audio_state` →
   `backend/calls.rs::audio_state`), B's page must carry an element whose
   `identity` is A's user-id string (310: `a.id.to_string()`), with
   `paused == false` and `readyState >= 2` — polled with `eventually(20, …)`
   (337–343). Then `currentTime` must advance more than 0.5 s over a 1.5 s
   sleep (344–351): a paused or never-started playback element fails this.
7. Speaking shows (354–357): B's voice list must contain a
   `voice-user-speaking` element. The sidebar emits that id only for rows the
   backend flags talking — `sidebar.rs:927`
   `test_id = if talking { "voice-user-speaking" } else { "voice-user" }`,
   with `talking` from `crate::backend::is_speaking(u.user_id)` (sidebar.rs:921,
   fed by `refresh_speaking` in `discord-clone/src/backend/mod.rs:1329`, which
   asks `calls::speaking_ids`, calls.rs:459 — the relay's announcements plus
   the session's own detection). A's fake-mic beeping tone is what should light
   the dot.
8. Deafen is local (360–376): tapping `user-deafen` (`user_panel.rs:318`) must
   flip A's element in B's page to `muted == true` with `paused == false` still
   — muted but still playing — and a second tap must return `muted == false`.
   Nothing on the call server changes (the client-side deafen rides
   `backend/calls.rs` `DEAFENED`, "LOCAL ONLY").
9. Mute is announced, idea-chat only (383–393): under
   `if env::var("CALL_PROVIDER").unwrap_or_default() == "idea-chat"` (383)
   A taps `user-mic` (`user_panel.rs:276`) and A's own mic line in A's page
   must flip to `paused == true` (385–391) — muting stops A's publication, so
   `audio_state`'s own-mic line reports `!sending` (calls.rs:572). A second tap
   restores it (392). Note this guard can never be false once the test is past
   step 2, since `live_provider()` is idea-chat-only — it is belt-and-braces.
10. Teardown (395–396): `leave_voice(app)`, `signed_out_off_call(app)`.

Which assertions only run with `CALL_PROVIDER=idea-chat`: steps 3–10, all of
them — the entire live body sits below the `return` at 299. The only assertion
additionally wrapped in its own env check is the mute-announcement block at
383–393.

## What can make it fail

Ranked by likelihood, from reading the code:

**Environment — the run never had a provider, and the "pass" is a skip.**
The gate at voice.rs:297–300 prints `[skip] …` and returns; the runner scores
a returning test as ok. The 2026-11-18 report ("all six `voice::` rows PASSED,
did not run its live assertions") matches this branch exactly: the wrapper
`/root/bin/robot-test` only forwards `CALL_PROVIDER=idea-chat`,
`IDEA_CHAT_RELAY_URL`, `IDEA_CHAT_RELAY_CERT_HASH`, `IDEA_CHAT_RELAY_SECRET`
when `CALL_PROVIDER=idea-chat` was already set in the caller's environment and
`/root/idea-chat-relay.env` exists. So the first failure mode is: nobody set
the provider, and every later symptom in this report is "the test skipped",
not "the test failed". This is why the row has been called a known failure
despite being green.

**Environment — split-brain between test process and server.** `live_provider()`
reads the test binary's env. The server derives its call config from its own
process env or the DB instance settings:
`discord-server/src/instance.rs:168–171` (`db_or_env` over
`CALL_PROVIDER`, `IDEA_CHAT_RELAY_URL`, `IDEA_CHAT_RELAY_CERT_HASH`,
`IDEA_CHAT_RELAY_SECRET`) and `discord-server/src/voice.rs:193–196`
(`CallConfig::from_env`). `CallConfig.refusal()` (voice.rs:207) refuses a join
when provider is `idea-chat` but the relay URL or secret is missing, and
`voice.rs:54` `NOT_ENABLED` ("voice is not enabled on this server") is what a
provider-`none` server answers with — the very sentence the sibling test
`joining_the_voice_row_goes_through_the_backend_seam` asserts in its `else`
branch. Env only reaches the isolated dev server through `--env KEY=VALUE` on
the `idealyst test` invocation; a wrapper that forwards shell env to the test
binary but not `--env` to the server gives precisely this state: the test takes
the live branch (asserting `Voice Connected` visible at 314/332) while the
server refuses the join. The wrapper lives under `/root` (mode 700 from this
uid) and could not be read here, so whether it passes `--env` is unverified —
that is one of the things this document cannot tell.

**Environment — headless Chrome has no microphone device.** The client call
code is wasm-only (`backend/calls.rs:222`: the non-wasm `connect` is a no-op
that answers "you are not connected to this voice channel"), so A's publication
is `getUserMedia` inside the robot browser. Chrome's fake-media flags
(`--use-fake-device-for-media-stream --use-fake-capture-for-mic`) are what make
that succeed headlessly; the documented `chrome-robot` wrapper carries only
`--no-sandbox --disable-dev-shm-usage`. With no mic, the join may still paint
`Voice Connected` (that label follows the ticket/roster, not the track), but A
publishes nothing: B's `HEARD` map (calls.rs) never marks A live, so the
element at 337 never reaches `paused == false && readyState >= 2`, and 351's
`currentTime` advance fails. This matches "the voice row that fails only in
live runs".

**Environment — relay down or its pinned cert stale.** The browser pins the
relay certificate from its own environment: `backend/calls.rs:138`
(`relay_cert_hash()` reads `IDEA_CHAT_RELAY_CERT_HASH` via `app_env`; the
comment at 137 says "The run's environment is the browser's own: the server
never sees it"). The relay serves a self-signed ECDSA P-256 cert valid ≤14
days whose sha256-of-DER is the hash (the parked relay lives at
`~/opt/idea-chat-demo` on the V100 host, serving 192.168.0.32:4433, with
`cert-hash.txt`, `relay-secret` and `renew-cert.sh` beside it). A lapsed cert
or a hash/env desync fails the WebTransport handshake before any track is
published: joins hang, `Voice Connected` at 314 never appears. Whether the
cert was fresh on 2026-11-18 is not observable from this repo.

**Could be the test — identity matching is asserted, not proven, by reading.**
`mic_element_of` (278–285) matches the hook's `"identity"` field against
`a_id = a.id.to_string()` (310). `audio_state` emits `identity` from the relay
roster names (`calls.rs:563`, `roster.names.get(id)`) or from `OWN_USER`
derived off the grant's user field (`calls.rs:121`,
`user_of(grant)`). The grant is server-minted with the RWND user id and
`idea_chat/idmap.rs` bridges UUIDv7↔i64, so the strings should line up — but
this is the one place where a live relay could key names by UUIDv7 or relay
number instead, and only a run can say. Same class of unknown for the
`voice-user-speaking` dot (355): whether the relay's speech detection fires on
Chrome's synthetic beeping tone is an empirical question; the code path exists
and looks right.

**Could be the app, but nothing read says so.** The pieces the test reads are
all present and consistent: `Voice Connected` is gated on `voice_connected`
(user_panel.rs:142), `live-voice-row` exists in the sidebar (sidebar.rs:1005),
`user-mic`/`user-deafen` are mounted in the user panel (user_panel.rs:276/318),
`cassette.call_audio` is registered (robot_hooks.rs:241), deafen is
documented LOCAL ONLY both sides (call_media.rs `apply_flags`, calls.rs
`DEAFENED`). No dead selector, no test id missing from the tree. I cannot rule
out an app bug without running the live leg.

**Not the run's fault for the other five rows:** they assert the provider-agnostic
seam (the refusal sentence paints verbatim when provider is none), so they
genuinely run their assertions on every run; this row is the only one that
skips its whole body.

What could not be told without running it: which of the three legs (test env,
server env, browser media/cert) actually failed on the V100 host; whether the
relay roster's identity string equals the RWND user id string; whether the
relay's speaking detection lights Chrome's fake-mic tone; whether the WebTransport
join completes at all in the harness's browser.

## Environment it needs

For the live body to run and pass:

- `CALL_PROVIDER=idea-chat` — must reach **both** the test process
  (voice.rs:42 `live_provider()` and the 383 block) and the dev server
  process (discord-server/src/voice.rs:193, discord-server/src/instance.rs:168;
  DB instance settings `call_provider` override it per `db_or_env`).
- `IDEA_CHAT_RELAY_URL` — server (voice.rs:194 / instance.rs:169); the ticket
  carries it to the client as `CallTicket::IdeaChat { relay, grant }`
  (call_media.rs `connect`).
- `IDEA_CHAT_RELAY_SECRET` — server signs the join ticket JWT with it
  (voice.rs:195/207 refuses without it); the test's `robot_jwt_sign`
  (voice.rs:250–257) pins the same HMAC-SHA256 stack.
- `IDEA_CHAT_RELAY_CERT_HASH` — server (voice.rs:195) and **the browser's own
  env** (calls.rs:138, "the server never sees it"): sha256 of the relay's DER
  cert; must match the cert currently on the wire.
- The relay service itself: the WebTransport call relay running on the V100
  host (parked at `~/opt/idea-chat-demo`, serving 192.168.0.32:4433;
  `cert-hash.txt`, `relay-secret`, `renew-cert.sh` beside it;
  `systemctl --user restart idea-chat-relay` after re-mint; cert ≤14 days).
- The browser the harness drives must carry Chrome fake-media flags
  (`--use-fake-device-for-media-stream --use-fake-capture-for-mic`) — the test
  depends on a synthetic real audio track ("A's fake-mic tone", comments at
  voice.rs:217–227 and 312).
- `IDEALYST_TEST_PORT` (support.rs:25 — the suite only runs via `idealyst test`),
  the wrapper `/root/bin/robot-test` on the V100 host, and its
  `/root/idea-chat-relay.env` (the wrapper forwards the four relay variables
  only when `CALL_PROVIDER=idea-chat` is set and that file exists).
- Build side: the web build needs `RUSTFLAGS="--cfg=web_sys_unstable_apis"`
  or the harness dies at the build stage (a known wrapper gap; release builds
  get the flag from `deploy/install.sh`).

## Next step

On the V100 host, single-test filter with the provider configured, and the
relay variables forwarded to the dev server as well (the wrapper's `--env`
behaviour must be confirmed first):

```sh
CALL_PROVIDER=idea-chat \
IDEA_CHAT_RELAY_URL=<relay url from ~/opt/idea-chat-demo> \
IDEA_CHAT_RELAY_CERT_HASH=$(sha256sum … | cut -d' ' -f1 over the current cert DER) \
IDEA_CHAT_RELAY_SECRET=<relay-secret file> \
sh /root/bin/robot-test the_other_caller_is_heard_deafen_is_local_and_speaking_shows
```

Reading `discord-clone/.idealyst/robot-last.txt` and the run log: the row must
now be absent of the `[skip]` line (voice.rs:298) — a green row still carrying
`[skip] hearing needs a live provider` proves the gate, not the code. If it
then fails, the failing assertion names the leg: 314/332 down = server env or
relay/cert; 337/351 down = browser media or identity mismatch; 355 down =
speaking detection.

What it needs from the owner: the contents of `/root/bin/robot-test` (unreadable
here — `/root` is mode 700 from this uid) or its explicit answer to: does it
pass `--env CALL_PROVIDER=… --env IDEA_CHAT_RELAY_*=…` to the `idealyst test`
invocation, and does the Chrome it starts carry fake-media flags? Without those,
the command above can still land in the split-brain state described in
"What can make it fail".
