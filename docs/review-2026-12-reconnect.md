# Audit: how the live connection recovers after a drop (2026-12-05)

Scope: the idea-chat backend's live socket in discord-clone. Read-only audit; no source changed.

## What happens on reconnect

The client owns the reconnect loop; the server re-states the world on every new connection.

- `connect()` (discord-clone/src/backend/idea_chat/live.rs:901) spawns `run_once` detached; when the socket ends it returns `Why::Retry(failures)` and `retry()` (live.rs:935) re-arms after `backoff_secs(failures)` — 1, 2, 4, 8, 16 s capped at 30 s (live.rs:919). A connection that stayed open at least `RECONNECT_RESET_SECS` = 10 s resets the counter (live.rs:924, 1074-1077).
- `run_once` (live.rs:980) fetches a fresh `live_ticket` and opens a new WebSocket. The server answers every new connection with `Down::Snapshot` (crates/chat-api/src/live.rs:77-78 in idea-chat-unified; its `seq` starts at 0 per connection), and the client's `Down::Snapshot` arm (live.rs:1035-1042) calls `take_snapshot(state, seq)` (live.rs:108-111), which replaces the reducer state wholesale and sets the cursor to the snapshot's sequence — it does not merge or replay.
- After the snapshot the client pushes refresh frames for the new world via `deliver_spaced(incoming, frames_for_world(&state))` (live.rs:1041, 302-320): settings + roles per space, arrival frames for DM channels, voice rosters. Screens re-read from these frames.
- A ticket refused as signed-out is terminal: one `Error` frame, no retry (live.rs:952-956, 987-995).
- Keepalive: one `Up::Ping` per `KEEPALIVE_SECS` = 25 s while `Open` (live.rs:869, 880-890); the server replies `Down::Pong`, ignored (live.rs:1067).

Trigger: the client's retry timer, plus the server's contract that a new connection always gets a fresh snapshot (idea-state's `Down::Snapshot` doc: "A client replaces its state wholesale; it does not merge").

## Gaps, duplicates and out-of-order events

`fold(event, seq)` (live.rs:85-105) delegates classification to `idea_state`'s `Cursor::step` (crates/idea-state/src/lib.rs:198-207):

- In order (`seq == seen + 1`): `Step::Apply` — the event is folded into the state, `fold` returns true, and the caller emits its `WsServerMsg` frames (live.rs:1050-1058).
- Duplicate or out-of-order-old (`seq <= seen`): `Step::Duplicate` — `fold` returns false, the event is silently dropped, no frames (live.rs:99). A replay overlapping a resnapshot is therefore ignored, not double-applied.
- Gap (`seq > seen + 1`): `Step::Gap` — `fold` calls `drop_state()` (live.rs:100-103, 113-116: state reset to `State::default()`, cursor to `Cursor::at(0)`) and returns false. The client then applies nothing until the next snapshot.

Note the server increments `seq` once per connection and never re-sends events mid-connection, so on a single reliable stream a gap should not occur; but if one does, the client stalls — the server only sends a snapshot on a new connection or in answer to `Event::Resync` (chat-api/src/live.rs:112-120), and `Event::Resync` itself drops the client state again (live.rs:287). Recovery from a mid-connection gap therefore effectively requires the socket to drop and reconnect.

## What the user sees

- Indicators: the rail shows a yellow dot while `Connecting` and red while `Closed`/`Error`, nothing when connected (discord-clone/src/app/rail.rs:57-66). The message-pane banner "Connection lost — reconnecting…" shows only on `Closed`/`Error` (discord-clone/src/app/gateway_effects.rs:33, 61); it is hidden during `Connecting`, so between a drop and the retry firing (up to 30 s) the user sees the red dot and banner, then yellow while waiting for the snapshot.
- Messages: the reducer state does not hold messages (chat-model `State` doc, crates/chat-model/src/live.rs:8-9); the UI buffers rows in `live_messages`, and nothing clears or refills that buffer on reconnect. `frames_for_world` emits no message frames, and `request_history` fires only when a channel is opened or jumped to (discord-clone/src/app/messages.rs:88, 99). So messages created during the outage window are missing from an already-open channel until the user re-enters it.
- Sends: there are no optimistic or pending sends. `send_message` is a detached HTTP RPC; "nothing is injected here — only the socket's typing is an Action" (live.rs:663-677). A success comes back as a `MessageCreated` event over the socket; a failure sets an `Error` frame that raises the "Failed to send — Retry" banner (gateway_effects.rs:84-90). Consequences: a send whose HTTP response is lost (socket or network down) shows the failure banner even though the message may have been posted, and pressing Retry can double-post — there is no idempotency key anywhere on this path.

## Tests

Covered (unit, discord-clone/src/backend/idea_chat/live.rs):

- `the_cursor_ignores_a_duplicate_and_drops_on_a_gap` (live.rs:1447) — duplicate ignored, gap drops the world to `State::default()`.
- `the_reconnect_backoff_doubles_and_caps_at_thirty` (live.rs:1108) — the backoff schedule.
- `the_keepalive_ping_is_due_after_the_interval_and_not_before` (live.rs:1099) — ping timing.
- `a_snapshot_tells_the_screens_which_spaces_the_new_world_holds` (live.rs:1126) — the snapshot's refresh frames.
- The cursor semantics themselves are tested in idea-state (crates/idea-state/src/lib.rs:250-274).

Not covered: no robot test in discord-clone/tests/robot/idea_chat.rs drops the live socket mid-session and checks for lost or duplicated messages; no test that an open channel refills its message list after a reconnect; no test of the signed-out terminal path; no test of send retry after a lost response.

## Verdict

Recovery is present and correct at the reducer level — snapshot-on-reconnect, wholesale replace, duplicate-ignore, gap-drop — but partly missing at the user level:

1. Messages created during the outage window never reach an already-open channel: `frames_for_world` (discord-clone/src/backend/idea_chat/live.rs:302) emits no message refresh, and `request_history` only fires on channel entry (discord-clone/src/app/messages.rs:88). Fix: on the `Down::Snapshot` arm (live.rs:1035), also re-request history for the currently open channel (or have gateway_effects do it when a snapshot lands).
2. A mid-connection `Step::Gap` stalls the client indefinitely because the server only snapshots on new connections or `Resync` (chat-api/src/live.rs:112-120). Fix: in `fold`'s `Step::Gap` arm (live.rs:100), force the socket closed so `run_once` returns `Why::Retry` and a fresh snapshot arrives.
3. Sends have no idempotency: `GatewayHandle::send_message` (live.rs:666) plus the Retry banner (gateway_effects.rs:84-90) can double-post when the response is lost. Fix: attach a client-generated message id to the send RPC and drop the echo in `fold` if it duplicates.
