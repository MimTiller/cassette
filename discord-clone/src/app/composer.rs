//! `app_shell` section, split out of `app.rs`. Reads the shared state
//! through `ShellState`; returns the elements the final layout places.

use super::*;
use super::completions::{CompletionList, Completions, Names};
use super::message_box::{BoxPicker, MessageField, PickerButton, PickerPanel};
use crate::emoji_picker::EmojiSet;
use crate::icon_button::{IconButton, IconButtonSize};
use crate::reply_preview_bar::ReplyBar;
use crate::staged_files::StagedFiles;
use crate::styles::{MessageArea, MessageAreaNarrow, MessageBox, MessageButtons, MessageLine};

pub(super) struct ComposerParts {
    pub(super) composer_area: Element,
}

pub(super) fn build(s: &ShellState) -> ComposerParts {
    let ShellState { active_live_channel, arrived, attach_busy, attach_error, attach_next_key, composer, live_channels, live_editing, message_picker, on_screen, pending_attachment, reply_ctx, reply_target, .. } = s.clone();
    // What the message box holds.
    let in_box = move || drafts::Draft {
        text: composer.get(),
        reply: reply_target.get().zip(reply_ctx.get()),
        files: pending_attachment.get(),
    };
    // Whatever is sent answers the message named over the box, once.
    let take_reply = move || {
        let reply = reply_target.get().zip(reply_ctx.get());
        reply_target.set(None);
        reply_ctx.set(None);
        reply
    };

    // One send action, fired by the Enter key on the composer (Discord has no
    // visible Send button — Enter is the only submit affordance). The outbox
    // shows the message until the server's copy of it arrives.
    let do_send = move || {
        let Some(channel) = active_live_channel.get() else { return };
        let draft = in_box();
        // A message carries text or at least one file, as the server demands.
        if draft.text.trim().is_empty() && draft.files.is_empty() {
            return;
        }
        crate::app::request_scroll_to_latest();
        let text = crate::emoji_shortcode::encode_draft(&crate::slash_commands::run(&draft.text));
        outbox::send(channel, drafts::Draft { text, ..draft }, None);
        take_reply();
        composer.set(String::new());
        pending_attachment.set(Vec::new());
        attach_error.set(String::new());
    };
    // Robot test hook (`send.now`): Enter on the composer is a raw keyboard
    // event the robot bridge cannot synthesize, so an E2E test drives the
    // exact action Enter invokes — body + staged attachments included.
    runtime_vocabulary::robot_only! {
        register_send_now_hook(Rc::new(do_send));
    };

    // Derives the active live channel's display name (from the live backend's
    // channel list — the mock server/channel lookup is gone) and prefixes it
    // with "Message #". With no live channel there is no name, so no
    // placeholder.
    let ph_live = active_live_channel.clone();
    let ph_channels = live_channels.clone();
    let composer_placeholder = memo(move || {
        let Some(live_id) = ph_live.get() else { return String::new() };
        let name = ph_channels
            .get()
            .iter()
            .find(|c| c.id == live_id)
            .map(|c| c.name.to_string())
            .unwrap_or_default();
        format!("Message #{name}")
    });

    // What can complete the word being written.
    let completions = Completions::of(composer, Names::Server);
    // Each channel has its own draft. The completions, and what was wrong with
    // a file, belong to the draft that goes away.
    let field: Ref<TextAreaHandle> = Ref::new();
    drafts::keep(
        active_live_channel,
        in_box,
        move |draft| {
            let (target, quoted) = draft.reply.unzip();
            composer.set(draft.text);
            reply_target.set(target);
            reply_ctx.set(quoted);
            pending_attachment.set(draft.files);
            attach_error.set(String::new());
            completions.close();
        },
        move || {
            field.with(|field| field.focus());
        },
    );

    // The caret comes back from a message that was being changed.
    let was_changing = Cell::new(false);
    runtime_core::effect!({
        let is_changing = live_editing.get().is_some();
        let here = || mobile::takes_caret() && on_screen.get() == active_live_channel.get();
        if was_changing.replace(is_changing) && !is_changing && runtime_core::untrack(here) {
            field.with(|field| field.focus());
        }
    });

    // Attach flow: open the file picker (multi-image) and stage every picked
    // file through `stage_attachment` — the SAME validate + encode the
    // avatar-upload picker callback runs (`profile_settings`), against the
    // message-attachment limits. Rejections (empty / oversize / over count)
    // land in the visible `attach_error` line below the composer.
    // Same busy/error/picker triple idiom as the profile screen's avatar
    // upload; the '+' button calls it from its `on_touch`.
    let do_attach = move || {
        if attach_busy.get() {
            return;
        }
        let Some(channel) = active_live_channel.get() else { return };
        let busy = attach_busy;
        let err = attach_error;
        let pending = pending_attachment;
        let nextk = attach_next_key;
        busy.set(true);
        err.set(String::new());
        runtime_core::spawn_then_in(
            // Anchored on the app shell: the staged-attachment signals live
            // there, and the '+' handler rebuilds the composer it is inside.
            &crate::app::shell_alive(),
            // The picker and each file read await in the future; every signal
            // write happens in the callback. Per-file results keep their
            // order, and `err` keeps what was wrong with the last refused one.
            async move {
                match FilePicker::new()
                    .pick(PickRequest::documents(Vec::<String>::new()).multiple())
                    .await
                {
                    Err(e) => (Some(format!("file picker: {e}")), Vec::<(String, String, Result<Vec<u8>, String>)>::new()),
                    Ok(outcome) => {
                        match outcome {
                            PickOutcome::Picked(files) => {
                                let mut staged: Vec<(String, String, Result<Vec<u8>, String>)> = Vec::new();
                                for file in files.iter() {
                                    let read = match file.read_all().await {
                                        Ok(bytes) => Ok(bytes),
                                        Err(e) => Err(format!("could not read the file: {e}")),
                                    };
                                    staged.push((file.name().to_string(), file.mime().to_string(), read));
                                }
                                (None, staged)
                            }
                            // Cancelled (dismissed picker): back to idle, not an error.
                            _ => (None, Vec::<(String, String, Result<Vec<u8>, String>)>::new()),
                        }
                    }
                }
            },
            move |picked| {
                let (picker_err, staged) = picked;
                busy.set(false);
                // The files go with the message they were picked for. Its
                // channel may have been left meanwhile, with the line that says
                // what is wrong.
                let here = active_live_channel.get() == Some(channel);
                let refused = move |msg: String| if here { err.set(msg) } else { crate::toast::failed(msg) };
                if let Some(msg) = picker_err {
                    refused(msg);
                    return;
                }
                for (name, mime, read) in staged {
                    match read {
                        Ok(bytes) if here => stage_attachment(pending, nextk, err, name, mime, &bytes),
                        Ok(bytes) => {
                            let file = staged_file(nextk, name, mime, &bytes);
                            if let Err(msg) = file.and_then(|file| drafts::add_file(channel, file)) {
                                refused(msg);
                            }
                        }
                        Err(msg) => refused(msg),
                    }
                }
            },
        );
    };

    // Register the robot test hook so an MCP E2E can stage a composer
    // attachment through the same `stage_attachment` validate → encode path
    // the file-picker callback above runs — without driving the native file
    // dialog (which no in-page tool can tap). Rebuilt per screen open; a
    // no-op outside robot builds.
    runtime_vocabulary::robot_only! {
        register_attach_stage_hook(pending_attachment.clone(), attach_next_key.clone(), attach_error.clone());
    };

    // A picked GIF or sticker is sent at once as its own message (the draft
    // stays in the composer), as a reply when one is active.
    let send_picked = move |text: String, sticker: Option<&crate::backend::Sticker>| {
        message_picker.set(None);
        let Some(live_cid) = active_live_channel.get() else { return };
        crate::app::request_scroll_to_latest();
        outbox::send(live_cid, drafts::Draft { text, reply: take_reply(), ..Default::default() }, sticker);
    };
    let on_gif: Rc<dyn Fn(discord_server::gifs::Gif)> =
        Rc::new(move |gif| send_picked(discord_server::gifs::gif_message(&gif), None));
    let on_sticker: Rc<dyn Fn(crate::backend::Sticker)> = Rc::new(move |sticker| send_picked(String::new(), Some(&sticker)));

    // The composer column: built from the send handlers (enter/stop/close)
    // defined in the closures above.
    let composer_area = ui! {
        view(style = MessageArea().narrow(rx!(if mobile::is_phone() { MessageAreaNarrow::Yes } else { MessageAreaNarrow::No }))) {
            CompletionList(of = completions)
            // Without a channel there is nowhere to write to. Until it is
            // known which one opens, the box keeps its place.
            if active_live_channel.get().is_some() {
                view(style = MessageBox()) {
                    ReplyBar(reply = reply_ctx, on_cancel = move || { take_reply(); })
                    StagedFiles(files = pending_attachment)
                    PickerPanel(
                        open = message_picker,
                        text = composer,
                        field = field,
                        emoji = EmojiSet::Server,
                        on_gif = Some(on_gif.clone()),
                        on_sticker = Some(on_sticker.clone()),
                    )
                    view(style = MessageLine()) {
                        // Left out without Attach Files.
                        if !crate::mentions::denied_here(discord_server::permissions::Permissions::ATTACH_FILES) {
                            view(style = MessageButtons()) {
                                IconButton(
                                    test_id = "composer-attach",
                                    label = "Attach a File",
                                    glyph = PLUS,
                                    size = IconButtonSize::Large,
                                    on_press = do_attach,
                                )
                            }
                        }
                        MessageField(
                            test_id = "composer",
                            conversation = active_live_channel,
                            text = composer,
                            placeholder = composer_placeholder,
                            completions = completions,
                            field = field,
                            on_send = do_send,
                        )
                        view(style = MessageButtons()) {
                            // Hidden when the backend has no GIF service.
                            if crate::backend::capabilities().gifs {
                                PickerButton(kind = BoxPicker::Gif, open = message_picker)
                            }
                            // Hidden when the backend has no stickers.
                            if crate::backend::capabilities().stickers {
                                PickerButton(kind = BoxPicker::Sticker, open = message_picker)
                            }
                            PickerButton(kind = BoxPicker::Emoji, open = message_picker)
                        }
                    }
                    // When the open channel lacks Send Messages, a muted line
                    // covers the box. Reactive so a denial that lands while the
                    // composer is open — and a channel switch — re-evaluates it.
                    if crate::mentions::denied_here(discord_server::permissions::Permissions::SEND_MESSAGES) {
                        view(style = StyleRules {
                            position: Some(Position::Absolute),
                            left: Some(px(0.0)),
                            right: Some(px(0.0)),
                            top: Some(px(0.0)),
                            bottom: Some(px(0.0)),
                            padding_left: Some(px(16.0)),
                            flex_direction: Some(FlexDirection::Row),
                            align_items: Some(AlignItems::Center),
                            background: Some(col(COMPOSER)),
                            ..rounded(8.0)
                        }, test_id = "composer-no-permission") {
                            text(style = StyleRules {
                                font_size: Some(px(14.0)),
                                color: Some(col(TEXT_MUTED)),
                                ..Default::default()
                            }) { "You don't have permission to send messages in this channel.".to_string() }
                        }
                        .on_touch(|_| TouchResponse::CONSUMED)
                    }
                }
            } else if !arrived.get() {
                view(style = MessageBox()) {
                    view(style = MessageLine()) {}
                }
            }
            // Visible rejection line for the attach flow: a bad type
            // / oversize / over-count pick (or a picker error) shows
            // here in the app's error red; empty = nothing rendered.
            if !attach_error.get().is_empty() {
                text(style = StyleRules {
                    font_size: Some(px(12.0)),
                    color: Some(col(BADGE)),
                    margin_left: Some(px(16.0)),
                    ..Default::default()
                }) { move || attach_error.get().clone() }
            }
        }
    };
    ComposerParts { composer_area }
}

#[cfg(test)]
mod tests {
    use crate::emoji_autocomplete::shortcode_context;

    #[test]
    fn pasted_newlines_survive() {
        // A pasted multi-line block flows through the composer's value into
        // the send path unchanged: the only text transform on send is the
        // custom-emoji draft encoder, and it keeps every newline.
        let pasted = "first line\nsecond line\n\n- bullet\n| col a | col b |\n";
        assert_eq!(crate::custom_emoji::encode_draft(pasted), pasted);
    }

    #[test]
    fn shortcode_query_extracts_name() {
        // Two shortcode characters at the start of a word open the list.
        assert_eq!(shortcode_context(":sm"), Some("sm".to_string()));
        assert_eq!(shortcode_context("hi :smile"), Some("smile".to_string()));
        assert_eq!(shortcode_context("(y):party"), Some("party".to_string()));
        assert_eq!(shortcode_context("re::sm"), Some("sm".to_string()));
        // Too short, or closed by a space / following text.
        assert_eq!(shortcode_context(":"), None);
        assert_eq!(shortcode_context(":s"), None);
        assert_eq!(shortcode_context(":sm "), None);
        assert_eq!(shortcode_context(":smile: done"), None);
        assert_eq!(shortcode_context(""), None);
    }

    #[test]
    fn shortcode_context_ignores_time_like_colons() {
        // `10:30` and `10:30:45`: the colon sits inside a token (a word
        // character precedes it), so no list opens.
        assert_eq!(shortcode_context("10:30"), None);
        assert_eq!(shortcode_context("meet at 10:30"), None);
        assert_eq!(shortcode_context("10:30:45"), None);
        assert_eq!(shortcode_context("it is 10:30:45 now"), None);
    }

    #[test]
    fn shortcode_context_ignores_url_colon() {
        // A colon inside a URL's token never opens the list, even when the
        // word-start rule alone would allow it (`/` precedes the colon).
        assert_eq!(shortcode_context("see https://example.com/a:bc"), None);
        assert_eq!(shortcode_context("https://example.com"), None);
        assert_eq!(shortcode_context("http://x.io:8080/a:b"), None);
        // A shortcode after the URL, separated by a space, still works.
        assert_eq!(
            shortcode_context("https://example.com :sm"),
            Some("sm".to_string())
        );
    }

    #[test]
    fn shortcode_context_ignores_code_and_fence() {
        // An open inline span or an open fence makes everything after it
        // code: no suggestions.
        assert_eq!(shortcode_context("use `:sm"), None);
        assert_eq!(shortcode_context("```\n:sm"), None);
        // Closed spans before the colon do not leak into it.
        assert_eq!(shortcode_context("`done` then :sm"), Some("sm".to_string()));
    }

    #[test]
    fn shortcode_context_ignores_non_word_prefix() {
        // A word character before the colon keeps it out of shortcode
        // context: `a:b`, `hi:smile`, `x_1:ab`.
        assert_eq!(shortcode_context("a:b"), None);
        assert_eq!(shortcode_context("hi:smile"), None);
        assert_eq!(shortcode_context("x_1:ab"), None);
        // A non-word character before the colon opens the context.
        assert_eq!(shortcode_context("(:s"), None); // one character: too short
        assert_eq!(shortcode_context("(:sm"), Some("sm".to_string()));
    }
}
