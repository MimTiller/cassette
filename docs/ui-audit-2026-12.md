# UI audit (December 2026): which November rough edges still need fixing

Re-verified the 15 rough edges in `docs/review-2026-11-idea-chat.md` against the
current `screen-quality` tree (042db5f). Read-only: no source changed. The branch
moved a lot since November — the biggest shift is that the idea-chat backend now
answers pins, GIFs, stickers, custom emoji and profile cosmetics, and the
capabilities report (`backend/capabilities_impl.rs`) was flipped from all-false to
true for those, so every "control that always refuses" edge was resolved by gating
on the report and wiring a real backend. Two fake controls (the voice-region
selector and the Add-a-Server icon upload) were deleted outright.

Priority tags follow the review's own grouping: P1 = items 1-3, P2 = items 4-8,
P3 = items 9-15.

## Status table

| # | Item (short) | State | Evidence (file:line) | Priority |
|---|--------------|-------|----------------------|----------|
| 1 | False permission denial right after create | Fixed (residual) | Create auto-enters + auto-selects the first text channel (`app/modals.rs:59,127`); the composer denial cover is now gated on `perms_known() && !can_here(SEND_MESSAGES)` (`app/composer.rs:773-776`, `mentions.rs:237-240`). Residual: the cover keys on `perms_known`, not on an open channel, so a false denial can still show if perms load while no channel is selected. | P1 |
| 2 | Cold start: three competing prompts, three pluses, live composer | Still present | All-caps rail prompt and the bare plus glyph are gone; the sidebar CTA is sentence-case and touch-wired (`app/sidebar.rs:496-512`). But the main area still shows a second (decorative, non-touch) plus + sentence (`app/messages.rs:583-604`), the members pane a third line (`app/member_list.rs:136`), and the composer is built unconditionally into the main column with no channel (`app.rs:1609,1832`; `app/composer.rs:672`). | P1 |
| 3 | Reload drops you to cold start though last view is saved | Fixed | Boot restores the saved server/channel from the per-user `last_view` key (`app.rs:876-882,925-930`). | P1 |
| 4 | "Private channel" checkbox does nothing | Fixed | The row renders empty when `capabilities().private_channels` is false (`components/create_channel_modal.rs:177`); the backend still drops `private` (`backend/idea_chat/impl_servers.rs:40-41`) but the control no longer lies. | P2 |
| 5 | App seeds a voice channel that can never be used | No longer applies | The seed still exists (`/root/idea-chat-unified/crates/chat-db/src/spaces.rs:128` seeds `general` + `lounge`), but voice now has a real backend (`backend/capabilities_impl.rs:92` `VoiceProvider::IdeaChat`; `backend/idea_chat/impl_voice.rs` `join_call`), so the channel is joinable; a `voice=None` backend reads the refusal inline instead of offering a dead join (`app/sidebar.rs:1272-1284`). | P2 |
| 6 | "Pin message" on every row, but pins refuse | Fixed | The menu entry is gated on `pin_entry_shown(MANAGE_MESSAGES, capabilities().pins)` (`app/message_view.rs:1229-1235`, `:26`); pins are real now (`backend/idea_chat/impl_messages.rs:141-151` pin/unpin verbs; `capabilities_impl.rs:107` `pins: true`). | P2 |
| 7 | Sticker/GIF pickers openable but always refuse | Fixed | The composer GIF/sticker buttons are gated on the report (`app/composer.rs:733,738`); the backends are real (`/root/idea-chat-unified/crates/chat-api/src/gifs.rs`, `spaces.rs:385` `list_stickers`; `components/sticker_picker.rs:202` calls `backend::list_stickers`). | P2 |
| 8 | Profile Effects screen with nothing to set | Fixed | The nav row hides when `capabilities().profile_effects` is false (`settings_suite.rs:1583-1585`, `section_shown` `:1657`); on idea-chat it is true and the screen sets real cosmetics (`profile_effects.rs:179,192` → server `auth.rs:344` `set_cosmetics`). | P2 |
| 9 | Fake voice-region latencies on Create Server | Fixed | `src/components/server_region_selector.rs` is gone (commit 377c850 "Remove fake voice region block from Create Server dialog"); no `server_region_selector` / "VOICE REGION" / latency references remain in the tree. | P3 |
| 10 | Malformed dashed upload box in Add a Server | Fixed | The fake icon upload was removed (commit 066aa07 "Remove the mock translate action and the fake icon upload"); `components/create_server_modal.rs` has no upload/dashed box (grep count 0). | P3 |
| 11 | Delete Channel dialog reads "Delete ?" | Fixed | The prompt interpolates the name (`format!("Delete {}?", name)`) and the `switch` is keyed on the name so the stale load-time `?` never renders (`components/delete_channel_modal.rs:190-209`). | P3 |
| 12 | Search refuses the filters a RWND user expects | Still present | The filters still refuse (`backend/idea_chat/impl_stubs.rs:142-160` refuses `pinned:`/`has:`/date/`mentions:`), while the search UI still advertises all of them in `FILTER_TIPS` (`app/search.rs:10-11`, shown at `:158`); no unsupported chips are hidden. | P3 |
| 13 | Server rail tiles indistinguishable from the user avatar | Partial | Tiles are now rounded-16 squares vs the avatar's circle (`app/rail.rs:203,319`; `components/avatar_chip.rs:250` "Every avatar is a CIRCLE") and uploaded icons carry `alt = name` (`app/rail.rs:312`). But the initial-letter fallback tile shows no name label (`app/rail.rs:303,323`), so at phone width "which tile is mine" is still position-only. | P3 |
| 14 | User-panel names truncate mid-word, no tooltip | Fixed (no tooltip) | The label is clamped to one line and shrinks (`max_lines: Some(1)`, `app/user_panel.rs:118-127`), so the two-line mid-word truncation is gone. No `title`/tooltip was added, so a long name is still silently cut. | P3 |
| 15 | Phone-width cold-start text clips mid-sentence | Fixed | The all-caps rail prompt is gone; the cold-start text is sentence-case in both places (`app/sidebar.rs:507`, `app/messages.rs:604`), removing the desktop-width assumption that caused the 390px clip. | P3 |

## Fixed since the review

Resolved by a real backend + the capabilities report, or by deleting the fake
control:

- **4** Private-channel checkbox now hidden under `private_channels` (was a no-op control).
- **5** Seeded voice channel is joinable now that voice has a backend (premise no longer applies).
- **6** Pin menu gated on `capabilities().pins`; pins answered over the real pin verbs.
- **7** GIF/sticker pickers gated on the report; Giphy + sticker backends are live.
- **8** Profile Effects nav hidden when the backend has nothing to set; screen sets real cosmetics.
- **9** Fake voice-region selector deleted (377c850).
- **10** Fake Add-a-Server icon upload deleted (066aa07).
- **11** Delete Channel dialog interpolates the channel/category name.
- **3** Last view restored on boot (per-user key).
- **14** User-panel name clamped to one line (truncation fixed; tooltip still missing).
- **15** Cold-start text is sentence-case, so the phone-width clip is gone.
- **1** (core) Create auto-enters and auto-selects the first text channel, removing the
  right-after-create false denial.

Still present or only partially addressed: **2** (cold start still has multiple prompts and a
live composer with no channel), **12** (search advertises filters that refuse), **13** (initial-letter
server tile shows no name), plus the residuals under **1** (denial cover not gated on an open channel)
and **14** (no tooltip).

## Ranked fix queue

Six one-commit deliverables, ranked by user impact (first-flow P1 edges first):

1. **Item 1 (P1):** Gate the composer permission cover on an open channel, not just
   `perms_known()`, so it cannot show a false denial when perms load with no channel
   selected (`app/composer.rs:773`).
2. **Item 2 (P1):** Hide or disable the composer and collapse the cold-start prompts to a
   single CTA when no channel is open (`app/composer.rs:672`, `app/messages.rs:583`).
3. **Item 12 (P2):** Trim `FILTER_TIPS` and hide the filter chips the backend refuses
   (`pinned:`/`has:`/date/`mentions:`) so search only advertises what it answers
   (`app/search.rs:10`, `backend/idea_chat/impl_stubs.rs:142`).
4. **Item 13 (P3):** Show the space name on the initial-letter server tile (label or hover)
   so it is not position-only at phone width (`app/rail.rs:303`).
5. **Item 14 (P3):** Add a tooltip/title with the full display name to the one-line-clamped
   user-panel name (`app/user_panel.rs:121`).
6. **Item 2 (P3):** Suppress the members-pane "No members yet" prompt when no server is
   selected, folding cold start to one direction (`app/member_list.rs:136`).
