# Idea-chat walk review (November 2026)

Walked the app as a new person on the idea-chat backend (dev app served by the
roles-defaults chat-server, throwaway accounts rv1/rv2), desktop width and
phone width (390x844 via CDP device-metrics override; the MCP `viewport` tool
can't resize a web app's window). Persisted state checked against the live
Postgres db (`/_srv` RPC + `psql`), so a render claim and a persistence claim
are separated. Ranked by how much each hurts a new person. No code changed.

## Rough edges (worst first)

1. **False permission denial right after creating a server — breaks the first
   flow.** Did: created "Rev Server" as rv1 from the Add a Server dialog; saw:
   the main pane still read "# No channel selected — Create or join a server to
   start messaging" even though the server and its `general` channel existed in
   the db, and the composer printed "You don't have permission to send messages
   in this channel." while no channel was open (channel masks 0 = everyone can
   view/post, so the denial is false at that moment). A new owner reads this as
   "my server failed to create" or "I can't post." Fix: select the new
   server's first channel after create, and only show the composer permission
   line when a channel is open and its perms actually deny. Evidence: innerText
   above + `psql` spaces/channels rows (view_mask=0).

2. **Cold start has three competing prompts and three differently styled
   pluses.** Did: signed in a fresh account; saw: rail pane "NO SERVER SELECTED
   — CREATE OR JOIN ONE TO GET STARTED." in all caps, main area a circular +
   button reading "Create or join a server to start messaging.", members pane
   "No members yet — join a server to see its roster.", plus a bare + glyph
   with no button affordance in the rail, and the composer bar fully rendered
   (input, +, smiley) with no channel to send to. Exactly the moment a new
   person needs one direction, the app offers three. Fix: one primary CTA; hide
   or disable the composer when no channel exists. Evidence:
   /root/.idealyst/screenshots/app-1795313094735.png.

3. **Reload drops you back to the cold-start state even though the last view is
   saved.** Did: worked in #general, reloaded the same tab (login persisted via
   `discord-clone:last_view.1` in localStorage); saw: server rail shows the
   server tile, but the sidebar shows the cold-start "NO SERVER SELECTED" text
   and the header "No channel selected" — the saved server/channel is never
   restored. Confusing: the app remembers the id but not the selection. Fix:
   restore last_view on boot, or don't store it half-way. Evidence: localStorage
   key `s:2:c:3` read after reload + innerText.

4. **"Private channel" checkbox in the create-channel dialog does nothing.**
   Did: checked it when adding a channel; saw: no visible effect. Source-
   confirmed: `src/backend/idea_chat/impl_servers.rs` lines 40-41 state the
   `private` flag is dropped because visibility here is by role mask, and every
   app-created channel sits at view_mask=0 (everyone). A control that changes
   nothing on the wire is worse than no control. Fix: hide the checkbox (or map
   it to a role/permission on the backend when that lands). Evidence: `psql`
   channels rows all view_mask=0.

5. **The app seeds a voice channel that can never be used.** Did: created a
   server, clicked its seeded "lounge" row; saw: "voice is not enabled on this
   server". The app itself created the dead channel at signup time. Fix: don't
   seed voice channels until voice ships (AGENTS.md puts voice last), or show
   the row as disabled with the refusal inline. Evidence: innerText
   'lounge' + 'voice is not enabled on this server'.

6. **"Pin message" on every message row, but pins refuse on this backend.**
   The overflow menu offers Pin message for every row; `impl_messages.rs`
   `pin_message` answers the shared "not supported on this server", and the
   pins panel has an error state that never gets clicked into view unless the
   user finds the header pin icon. A control present everywhere that always
   refuses is a dead-for-real-users bug only source-reading shows (capabilities
   report pins=false but the menu entry doesn't gate on it). Fix: gate the menu
   entry on `capabilities().pins`. Evidence:
   src/backend/idea_chat/impl_messages.rs:27-35, src/backend/capabilities_impl.rs
   (pins: false), live click showed no toast and no error anywhere on screen.

7. **Sticker and GIF pickers are openable surfaces that always refuse.** Same
   shape as pins: the composer's sticker/GIF buttons exist, the Server Settings
   nav lists Emoji and Stickers, but the backend refuses all of it (gifs:
   false, stickers: false, custom_emoji: false in
   capabilities_impl.rs). A new person clicks, gets a one-line refusal, and
   assumes the feature is broken rather than absent. Fix: hide these entries
   under the capabilities report. Evidence: capabilities_impl.rs comment "the
   EmojiApi, StickersApi, ThemesApi, GifApi … refuse".

8. **Profile Effects screen with nothing to set.** The settings nav offers
   Profile Effects; there is no decoration or effect anywhere in the idea-chat
   model (gaps doc marks both **missing**), so the screen is a dead control on
   the path real users take. Fix: hide the nav row on this backend. Evidence:
   docs/idea-chat-gaps.md ("set_avatar_decoration — missing",
   "set_profile_effect — missing").

9. **Fake voice-region latencies on the Create Server dialog.** "VOICE REGION"
   shows three hardcoded options with invented ping times (US East 12ms, US
   West 45ms, Europe 80ms) and no backend consumes the choice — the spaces
   table has no region column, and the pick is neither sent nor persisted. AGENTS
  .md bans mock data on screen. Fix: drop the numbers or the selector until a
   voice backend uses them. Evidence: src/components/server_region_selector.rs
   lines 2-53 (hardcoded pairs), `psql` spaces schema, screenshot
   app-1795313160255.png.

10. **Malformed dashed upload box in the Add a Server dialog.** The "Click to
    upload" square draws its dashed border on three sides only; the right edge
    renders as a stray L-shaped corner at the bottom right. Cosmetic, but it is
    the first dialog a new person sees. Fix: complete the dashed rectangle.
    Evidence: /root/.idealyst/screenshots/app-1795313160255.png.

11. **Delete Channel dialog reads "Delete ?" — the channel name is missing.**
    Saw live: `Delete Channel / Delete ? / This can't be undone.` The `?`
    placeholder never fills with the channel name. Fix: interpolate the name.
    Evidence: innerText 'Delete ?'.

12. **Search refuses the filters a RWND user expects.** Full-text search works
    (typed "edited", got "1 result" and a jump), but `pinned:` refuses with
    "this server cannot search for pinned messages", and `mentions:`, `has:`,
    and the date filters each refuse with a named sentence. Honest refusals, but
    they fire on search — the one screen where a new person expects plain
    behaviour. Fix: hide filter chips for unsupported filters. Evidence:
    impl_stubs.rs refused_filter, live search behaviour.

13. **Server rail tiles are indistinguishable from the user's own avatar.**
    With no server icon, the server tile is a letter initial ("R") identical in
    shape and colour idiom to the user-panel avatar ("r"), and the rail never
    shows the space's own name in body text. At phone width the only reading of
    which tile is "your server" is position. Fix: differentiate server tiles
    (square vs circle, or show the space name on hover/label). Evidence:
    screenshots app-1795314770236.png (phone) and app-1795313094735.png.

14. **User-panel display names truncate mid-word with no tooltip.** A long
    display name ("CardCheck Name") renders as "CardCh…" over two lines in the
    user panel at desktop width. Cosmetic. Fix: one line + title attribute, or
    ellipsis at word boundaries. Evidence:
    /root/.idealyst/screenshots/app-1795312569372.png.

15. **Phone-width cold-start text clips mid-sentence.** At 390px the rail
    prompt "NO SERVER SELECTED — CREATE OR JOIN ONE TO GET STARTED." clips at
    "…ONE TO" because the all-caps line assumes the desktop pane width, while
    the main-area duplicate fits. Pick one line (the sentence-case one) at
    phone width. Evidence: /root/.idealyst/screenshots/app-1795314770236.png
    (scrollWidth == innerWidth == 390, so no sideways scroll — the clip is the
    text itself).

**Total rough edges: 15** (3 confusing-plus-breaks-flow at the top, 4
dead-for-real-users, 4 cosmetic, 4 parity/mock).

## Works well

- Signup → verification code → login, and login persists across reloads
  (identity keys survive; the reload only loses the channel selection).
- Message round-trips land in the db and render live for a second client
  without reload: send, reply (`reply_to` set), reaction (db row + pill
  count), edit (edited marker), delete (confirm dialog, row vanishes).
- Markdown renders correctly: bold, underlined coloured link, monospace code
  run with chip background; `@rv1` resolves to a named mention and the
  `mentions` array fills.
- Live join broadcast: rv2 joined via an invite from rv1's dialog and rv1's
  member list grew to "ONLINE — 1 / OFFLINE — 1" without a reload; the
  presence grouping is correct.
- Roles: create with colour swatches, mention pill ("@ anyone" / "@ mods
  only"), reorder arrows, delete, and a Permissions panel per role with the
  Administrator over-privilege warning; the created role lands in `space_roles`
  with the mapped permission bits.
- Search jump and result count are honest ("1 result", × to clear).
- Phone width keeps one pane visible with no horizontal scroll; the user
  controls stack vertically instead of overflowing.
