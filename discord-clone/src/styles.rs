//! The app's stylesheets, one for each kind of element.
//! Declared once with `stylesheet!` instead of building `StyleRules` per
//! render: the sheet is resolved and cached once, hover can be a CSS state
//! rather than a signal, and a release build can premint it to CSS.
//! Colours are theme roles (`col(theme::ROLE)`), so theme swaps still apply.

use runtime_core::stylesheet;
use runtime_core::{
    AlignItems, AlignSelf, Color, Cursor, FlexDirection, FlexWrap, FontWeight, JustifyContent, Length, ObjectFit, Overflow,
    PointerEvents, Position, Shadow, TextAlign, TextTransform, Tokenized, Transform, UserSelect,
};

use crate::style_helpers::col;
use crate::theme;

stylesheet! {
    pub MessageRowBox<()> {
        base(_t) {
            padding_top: 8.0,
            padding_bottom: 2.0,
            padding_horizontal: 16.0,
            gap: 10.0,
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::FlexStart,
        }
        state hovered(_t) {
            background: col(theme::BG_HOVER),
        }
    }
}

stylesheet! {
    /// A grouped follow-up message: just the body, under the name column.
    pub MessageGroupedBox<()> {
        base(_t) {
            padding_top: 3.0,
            padding_bottom: 2.0,
            padding_left: 66.0,
            padding_right: 16.0,
        }
        state hovered(_t) {
            background: col(theme::BG_HOVER),
        }
    }
}

/// The height of the row that says who is typing, and the size of its text.
const TYPING_ROW_PX: f32 = 24.0;
const TYPING_PX: f32 = 12.0;
const TYPING_GAP: f32 = 4.0;

stylesheet! {
    pub TypingRow<()> {
        base(_t) {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            flex_shrink: 0.0,
            gap: 8.0,
            height: TYPING_ROW_PX,
            padding_horizontal: ROW_PAD,
            overflow: Overflow::Hidden,
        }
    }
}

stylesheet! {
    /// The dots, or the parts of the line beside them.
    pub TypingGroup<()> {
        base(_t) {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            gap: TYPING_GAP,
        }
    }
}

stylesheet! {
    pub TypingDot<()> {
        base(_t) {
            width: 6.0,
            height: 6.0,
            border_radius: 3.0,
            background: col(theme::TEXT_NORMAL),
        }
    }
}

stylesheet! {
    pub TypingText<()> {
        base(_t) {
            font_size: TYPING_PX,
        }
        variant part {
            #[default]
            word(_t) { color: col(theme::TEXT_MUTED) }
            name(_t) {
                font_weight: FontWeight::SemiBold,
                color: col(theme::TEXT_NORMAL),
            }
        }
    }
}

stylesheet! {
    /// The bar over a pane while the connection to the server is lost.
    pub ConnectionBarBox<()> {
        base(_t) {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            flex_shrink: 0.0,
            gap: 8.0,
            height: 36.0,
            background: col(theme::DANGER),
        }
    }
}

stylesheet! {
    pub ConnectionBarText<()> {
        base(_t) {
            font_size: 14.0,
            font_weight: FontWeight::Medium,
            color: col(theme::TEXT_ON_ACCENT),
        }
    }
}

/// Where the text of a message starts: after the row's padding, the avatar and
/// the gap beside it.
const TEXT_COLUMN: f32 = 66.0;
const ROW_PAD: f32 = 16.0;
/// The size of the note under a message that was not sent, and the space
/// between its parts.
const NOTICE_PX: f32 = 13.0;
const NOTICE_GAP: f32 = 6.0;

stylesheet! {
    /// A message of yours that the server does not have yet, and the note under
    /// it.
    pub UnsentBox<()> {
        base(_t) {
            flex_direction: FlexDirection::Column,
        }
    }
}

stylesheet! {
    /// Its files. They cannot be opened before the server has them.
    pub UnsentFiles<()> {
        base(_t) {
            pointer_events: PointerEvents::None,
        }
    }
}

stylesheet! {
    /// Why it was not sent, and what can be done with it, in line with its text.
    pub UnsentNotice<()> {
        base(_t) {
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            align_items: AlignItems::Center,
            gap: NOTICE_GAP,
            padding_left: TEXT_COLUMN,
            padding_right: ROW_PAD,
        }
    }
}

stylesheet! {
    pub UnsentTitle<()> {
        base(_t) {
            font_size: NOTICE_PX,
            font_weight: FontWeight::SemiBold,
            color: col(theme::DANGER),
        }
    }
}

stylesheet! {
    pub UnsentReason<()> {
        base(_t) {
            font_size: NOTICE_PX,
            color: col(theme::TEXT_MUTED),
        }
    }
}

/// The space around the field that changes a message, and under it; and the
/// size of the line that names its keys.
const EDIT_PAD: f32 = 4.0;
const EDIT_GAP: f32 = 6.0;
const EDIT_HINT_PX: f32 = 12.0;
const EDIT_HINT_GAP: f32 = 4.0;

stylesheet! {
    /// A message while it is changed, in the place of its text.
    pub MessageEdit<()> {
        base(_t) {
            flex_direction: FlexDirection::Column,
            gap: EDIT_GAP,
            padding_vertical: EDIT_PAD,
        }
    }
}

stylesheet! {
    /// The field, on the surface of a message box. It fades while the server
    /// has the change; most answers come before that can be seen.
    pub MessageEditField<()> {
        base(_t) {
            flex_direction: FlexDirection::Row,
            border_radius: 8.0,
            background: col(theme::BG_INPUT),
        }
        variant saving {
            #[default]
            no(_t) {}
            yes(_t) { opacity: 0.5 }
        }
        transitions {
            opacity: 400ms EaseIn,
        }
    }
}

stylesheet! {
    /// The line under it: what ends the change, in words or as buttons.
    pub MessageEditKeys<()> {
        base(_t) {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            gap: EDIT_HINT_GAP,
        }
        variant ways {
            #[default]
            words(_t) {}
            buttons(_t) { gap: DIALOG_GAP }
        }
    }
}

stylesheet! {
    pub MessageEditHint<()> {
        base(_t) {
            font_size: EDIT_HINT_PX,
            color: col(theme::TEXT_MUTED),
        }
    }
}

stylesheet! {
    /// A word of that line that can be pressed.
    pub MessageEditWord<()> {
        base(_t) {
            font_size: EDIT_HINT_PX,
            color: col(theme::TEXT_LINK),
            cursor: Cursor::Pointer,
            user_select: UserSelect::None,
        }
        state hovered(_t) { underline: true }
    }
}

stylesheet! {
    /// The column beside the avatar: header line, body, extras. No wider than
    /// the row, so that a word longer than the line breaks.
    pub MessageStack<()> {
        base(_t) {
            flex_direction: FlexDirection::Column,
            flex_grow: 1.0,
            min_width: 0.0,
            gap: 2.0,
        }
    }
}

stylesheet! {
    /// The header line: name, then time.
    pub MessageMeta<()> {
        base(_t) {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Baseline,
            gap: 6.0,
        }
    }
}

stylesheet! {
    /// The author name; the caller sets the role colour.
    pub AuthorName<()> {
        base(_t) {
            font_size: 15.0,
            font_weight: FontWeight::SemiBold,
            color: col(theme::TEXT_STRONG),
        }
        override color: Tokenized<Color>
    }
}

stylesheet! {
    /// The author name where a press on it opens their card.
    pub AuthorLink<()> {
        base(_t) {
            font_size: 15.0,
            font_weight: FontWeight::SemiBold,
            color: col(theme::TEXT_STRONG),
            cursor: Cursor::Pointer,
        }
        state hovered(_t) { underline: true }
        override color: Tokenized<Color>
    }
}

stylesheet! {
    /// The author's picture where a press on it opens their card.
    pub AuthorFace<()> {
        base(_t) {
            flex_shrink: 0.0,
            cursor: Cursor::Pointer,
            user_select: UserSelect::None,
        }
    }
}

stylesheet! {
    /// The body's inline flow: text runs, emoji, mention pills, spoilers.
    pub MessageBodyFlow<()> {
        base(_t) {
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            align_items: AlignItems::Baseline,
            flex_grow: 1.0,
        }
    }
}

stylesheet! {
    /// One run of body text; emoji runs are bigger, and bigger still when
    /// the message is nothing but emoji. A word longer than the line breaks.
    pub BodyText<()> {
        base(_t) {
            min_width: 0.0,
            font_size: 15.0,
            color: col(theme::TEXT_STRONG),
        }
        variant size {
            #[default]
            text(_t) {}
            emoji(_t) { font_size: 22.0 }
            emoji_only(_t) { font_size: 30.0 }
        }
    }
}

stylesheet! {
    /// A mention pill; the caller sets the tint (a role's own colour).
    pub MentionPill<()> {
        base(_t) {
            padding_horizontal: 2.0,
            border_radius: 3.0,
            background: col(theme::MENTION_BG),
        }
        override background: Tokenized<Color>
    }
}

stylesheet! {
    /// A mention of a person: a press on it opens their card.
    pub MentionLink<()> {
        base(_t) {
            padding_horizontal: 2.0,
            border_radius: 3.0,
            font_size: 15.0,
            font_weight: FontWeight::SemiBold,
            color: col(theme::MENTION_TEXT),
            background: col(theme::MENTION_BG),
            cursor: Cursor::Pointer,
        }
        state hovered(_t) {
            color: col(theme::TEXT_ON_ACCENT),
            background: col(theme::ACCENT),
        }
    }
}

stylesheet! {
    pub MentionPillText<()> {
        base(_t) {
            font_size: 15.0,
            font_weight: FontWeight::SemiBold,
            color: col(theme::MENTION_TEXT),
        }
        override color: Tokenized<Color>
    }
}

stylesheet! {
    /// A message that mentions the signed-in user.
    pub MentionHighlight<()> {
        base(_t) {
            background: col(theme::MENTION_ROW),
            border_left_width: 2.0,
            border_left_color: col(theme::WARNING),
        }
    }
}

const START_ABOVE: f32 = 24.0;
const START_GAP: f32 = 8.0;
const START_TITLE_PX: f32 = 32.0;
const START_TITLE_PHONE_PX: f32 = 24.0;
const START_HANDLE_PX: f32 = 20.0;
const START_ABOUT_PX: f32 = 15.0;

stylesheet! {
    /// Where a conversation starts, over its first message.
    pub StartBox<()> {
        base(_t) {
            align_items: AlignItems::FlexStart,
            gap: START_GAP,
            padding_horizontal: ROW_PAD,
            padding_top: START_ABOVE,
            padding_bottom: START_GAP,
        }
    }
}

stylesheet! {
    /// The disc behind the sign of a channel.
    pub StartDisc<()> {
        base(_t) {
            width: 68.0,
            height: 68.0,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            border_radius: 34.0,
            background: col(theme::BG_SELECTED),
        }
    }
}

stylesheet! {
    pub StartTitle<()> {
        base(_t) {
            font_size: START_TITLE_PX,
            line_height: 40.0,
            font_weight: FontWeight::Bold,
            color: col(theme::TEXT_STRONG),
        }
        variant narrow {
            #[default]
            no(_t) {}
            yes(_t) { font_size: START_TITLE_PHONE_PX, line_height: 30.0 }
        }
    }
}

stylesheet! {
    /// The username under a person's name.
    pub StartHandle<()> {
        base(_t) {
            font_size: START_HANDLE_PX,
            line_height: 26.0,
            color: col(theme::TEXT_NORMAL),
        }
    }
}

stylesheet! {
    pub StartAbout<()> {
        base(_t) {
            font_size: START_ABOUT_PX,
            line_height: 20.0,
            color: col(theme::TEXT_MUTED),
        }
    }
}

const DAY_PX: f32 = 12.0;
const DAY_GAP: f32 = 8.0;
const DAY_ABOVE: f32 = 16.0;
const DAY_BELOW: f32 = 8.0;

stylesheet! {
    /// The line between two days, across the message column.
    pub DateDivider<()> {
        base(_t) {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            gap: DAY_GAP,
            padding_horizontal: ROW_PAD,
            margin_top: DAY_ABOVE,
            margin_bottom: DAY_BELOW,
        }
    }
}

stylesheet! {
    /// The day, in the middle of the line.
    pub DateDividerLabel<()> {
        base(_t) {
            font_size: DAY_PX,
            font_weight: FontWeight::SemiBold,
            color: col(theme::TEXT_MUTED),
        }
    }
}

stylesheet! {
    /// The line on either side of the day.
    pub DateDividerRule<()> {
        base(_t) {
            flex_grow: 1.0,
            height: 1.0,
            background: col(theme::DIVIDER),
        }
    }
}

stylesheet! {
    /// The strip of reaction pills under a message, aligned with the body.
    pub ReactionStrip<()> {
        base(_t) {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            gap: 4.0,
            padding_top: 2.0,
            padding_left: 66.0,
            padding_right: 16.0,
        }
    }
}

stylesheet! {
    /// One reaction: emoji and count; tinted when the signed-in user reacted.
    pub ReactionPill<()> {
        base(_t) {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            gap: 5.0,
            padding_horizontal: 8.0,
            padding_vertical: 3.0,
            height: 22.0,
            flex_shrink: 0.0,
            border_radius: 11.0,
            border_width: 1.0,
            background: col(theme::BG_PRIMARY),
            border_color: col(theme::BUTTON_SECONDARY),
            cursor: Cursor::Pointer,
            user_select: UserSelect::None,
        }
        variant reacted {
            #[default]
            off(_t) {}
            on(_t) {
                background: col(theme::BG_ACCENT_SUBTLE),
                border_color: col(theme::ACCENT),
            }
        }
        state hovered(_t) {
            border_color: col(theme::INTERACTIVE),
        }
        state pressed(_t) {
            background: col(theme::BG_SELECTED),
        }
    }
}

stylesheet! {
    pub ReactionEmoji<()> {
        base(_t) {
            font_size: 14.0,
            color: col(theme::TEXT_NORMAL),
        }
    }
}

stylesheet! {
    pub ReactionCount<()> {
        base(_t) {
            font_size: 12.0,
            font_weight: FontWeight::SemiBold,
            color: col(theme::TEXT_STRONG),
        }
    }
}

/// The space around a search result, and between its lines.
const HIT_PAD_X: f32 = 12.0;
const HIT_PAD_Y: f32 = 10.0;
const HIT_GAP: f32 = 4.0;

stylesheet! {
    /// One message that a search found. A press leads to it.
    pub SearchHit<()> {
        base(_t) {
            flex_direction: FlexDirection::Column,
            flex_shrink: 0.0,
            gap: HIT_GAP,
            padding_horizontal: HIT_PAD_X,
            padding_vertical: HIT_PAD_Y,
            border_radius: 6.0,
            background: col(theme::BG_PRIMARY),
            cursor: Cursor::Pointer,
            user_select: UserSelect::None,
        }
        state hovered(_t) { background: col(theme::BG_SELECTED) }
    }
}

/// The height of the title over the pinned messages, and the space around the
/// messages. The button that unpins one stands in its corner, clear of the text.
const PINS_HEAD_PX: f32 = 48.0;
const PINS_PAD: f32 = 12.0;
const PIN_CORNER: f32 = 6.0;
const PIN_CLEAR: f32 = 24.0 + 2.0 * PIN_CORNER;

stylesheet! {
    /// Around the pin button in a channel's header. Its card opens under it.
    pub PinsSlot<()> {
        base(_t) { flex_shrink: 0.0 }
    }
}

stylesheet! {
    pub PinsHead<()> {
        base(_t) {
            flex_direction: FlexDirection::Row,
            flex_shrink: 0.0,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::SpaceBetween,
            height: PINS_HEAD_PX,
            padding_left: ROW_PAD,
            padding_right: PINS_PAD,
        }
    }
}

stylesheet! {
    pub PinsTitle<()> {
        base(_t) {
            font_size: 16.0,
            font_weight: FontWeight::SemiBold,
            color: col(theme::TEXT_STRONG),
        }
    }
}

stylesheet! {
    pub PinsList<()> {
        base(_t) {
            flex_shrink: 0.0,
            gap: 8.0,
            padding_horizontal: PINS_PAD,
            padding_bottom: PINS_PAD,
        }
    }
}

stylesheet! {
    pub PinLine<()> {
        base(_t) {
            position: Position::Relative,
            flex_shrink: 0.0,
        }
    }
}

stylesheet! {
    /// A pinned message. A press leads to it.
    pub PinBody<()> {
        base(_t) {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::FlexStart,
            gap: 12.0,
            padding_left: HIT_PAD_X,
            padding_right: PIN_CLEAR,
            padding_vertical: HIT_PAD_Y,
            border_radius: 6.0,
            background: col(theme::BG_PRIMARY),
            cursor: Cursor::Pointer,
            user_select: UserSelect::None,
        }
        state hovered(_t) { background: col(theme::BG_SELECTED) }
    }
}

stylesheet! {
    pub PinTexts<()> {
        base(_t) {
            flex_grow: 1.0,
            flex_basis: 0.0,
            min_width: 0.0,
            gap: HIT_GAP,
        }
    }
}

stylesheet! {
    /// Who wrote it, and when.
    pub PinWho<()> {
        base(_t) {
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            align_items: AlignItems::Center,
            column_gap: 8.0,
        }
    }
}

stylesheet! {
    pub PinRemove<()> {
        base(_t) {
            position: Position::Absolute,
            top: PIN_CORNER,
            right: PIN_CORNER,
        }
    }
}

stylesheet! {
    pub SearchHitText<()> {
        base(_t) { font_size: 14.0 }
        variant part {
            #[default]
            place(_t) { font_size: 12.0, color: col(theme::TEXT_MUTED) }
            author(_t) { font_weight: FontWeight::SemiBold, color: col(theme::TEXT_STRONG) }
            body(_t) { color: col(theme::TEXT_NORMAL) }
        }
    }
}

/// What a spoiler keeps free around its text, and a file's card around its
/// parts; the size of a file's name and of what stands under it.
const SPOILER_PAD_X: f32 = 8.0;
const SPOILER_PAD_Y: f32 = 4.0;
const FILE_PAD: f32 = 10.0;
const FILE_NAME_PX: f32 = 13.0;
const FILE_NOTE_PX: f32 = 11.0;

stylesheet! {
    /// Text between `||` and `||`. A press covers or uncovers it.
    pub Spoiler<()> {
        base(_t) {
            padding_horizontal: SPOILER_PAD_X,
            padding_vertical: SPOILER_PAD_Y,
            border_radius: 6.0,
            cursor: Cursor::Pointer,
        }
        variant covered {
            #[default]
            yes(_t) {
                background: theme::well(),
                user_select: UserSelect::None,
            }
            no(_t) { background: col(theme::BG_SELECTED) }
        }
        state hovered(_t) { background: col(theme::BG_SELECTED) }
    }
}

stylesheet! {
    pub SpoilerText<()> {
        base(_t) { font_size: 15.0 }
        variant covered {
            #[default]
            yes(_t) { color: col("transparent") }
            no(_t) { color: col(theme::TEXT_STRONG) }
        }
    }
}

stylesheet! {
    /// The card of a file that a message carries. A press opens the file.
    pub FileCard<()> {
        base(_t) {
            width: 260.0,
            height: 52.0,
            flex_direction: FlexDirection::Row,
            flex_shrink: 0.0,
            align_items: AlignItems::Center,
            gap: 8.0,
            padding_horizontal: FILE_PAD,
            border_radius: 6.0,
            overflow: Overflow::Hidden,
            background: theme::well(),
            cursor: Cursor::Pointer,
            user_select: UserSelect::None,
        }
        state hovered(_t) { background: col(theme::BG_SELECTED) }
    }
}

stylesheet! {
    pub FileText<()> {
        base(_t) { max_lines: 1u32 }
        variant part {
            #[default]
            name(_t) { font_size: FILE_NAME_PX, color: col(theme::TEXT_LINK) }
            note(_t) { font_size: FILE_NOTE_PX, color: col(theme::TEXT_MUTED) }
        }
    }
}

stylesheet! {
    /// The bar over a channel's messages that says how many are new.
    pub UnreadBar<()> {
        base(_t) {
            position: Position::Absolute,
            top: 0.0,
            left: 0.0,
            right: 0.0,
            height: 30.0,
            padding_left: 16.0,
            padding_right: 12.0,
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            background: col(theme::ACCENT),
            z_index: 5,
        }
    }
}

stylesheet! {
    /// One of the two actions in that bar.
    pub UnreadBarAction<()> {
        base(_t) {
            height: 30.0,
            justify_content: JustifyContent::Center,
            cursor: Cursor::Pointer,
            user_select: UserSelect::None,
        }
        variant reach {
            #[default]
            own(_t) { flex_shrink: 0.0 }
            rest(_t) { flex_grow: 1.0, flex_shrink: 1.0, min_width: 0.0 }
        }
        state hovered(_t) { opacity: 0.85 }
        state pressed(_t) { opacity: 0.7 }
    }
}

stylesheet! {
    pub UnreadBarText<()> {
        base(_t) {
            font_size: 13.0,
            font_weight: FontWeight::SemiBold,
            max_lines: 1u32,
            color: col(theme::TEXT_ON_ACCENT),
        }
    }
}

stylesheet! {
    /// The button over the messages that leads back to the newest one.
    pub JumpButton<()> {
        base(_t) {
            position: Position::Absolute,
            bottom: 16.0,
            right: 16.0,
            height: 32.0,
            padding_horizontal: 12.0,
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            gap: 6.0,
            border_radius: 16.0,
            background: col(theme::ACCENT),
            shadow: Shadow { x: 0.0, y: 2.0, blur: 8.0, color: col(theme::SHADOW) },
            cursor: Cursor::Pointer,
            user_select: UserSelect::None,
        }
        state hovered(_t) { background: col(theme::ACCENT_HOVER) }
        state pressed(_t) { opacity: 0.85 }
    }
}

stylesheet! {
    pub JumpLabel<()> {
        base(_t) {
            font_size: 13.0,
            font_weight: FontWeight::SemiBold,
            color: col(theme::TEXT_ON_ACCENT),
        }
    }
}

/// The space around a tooltip's text, and the text's size.
const TOOLTIP_PAD_X: f32 = 10.0;
const TOOLTIP_PAD_Y: f32 = 6.0;
const TOOLTIP_TEXT_PX: f32 = 13.0;
/// The side of the square a tooltip's arrow is drawn with.
const TOOLTIP_ARROW_PX: f32 = 8.0;
/// Moves the arrow by half of itself: onto the bubble's edge, and centred
/// along it.
const TOOLTIP_ARROW_SHIFT: f32 = -TOOLTIP_ARROW_PX / 2.0;

stylesheet! {
    /// The bubble a `Tooltip` shows beside its trigger. It never takes the
    /// pointer from what it covers.
    pub TooltipBubble<()> {
        base(_t) {
            max_width: 240.0,
            padding_horizontal: TOOLTIP_PAD_X,
            padding_vertical: TOOLTIP_PAD_Y,
            border_radius: 6.0,
            background: col(theme::BG_FLOATING),
            shadow: Shadow { x: 0.0, y: 4.0, blur: 12.0, color: col(theme::SHADOW) },
            pointer_events: PointerEvents::None,
        }
    }
}

stylesheet! {
    pub TooltipLabel<()> {
        base(_t) {
            font_size: TOOLTIP_TEXT_PX,
            font_weight: FontWeight::SemiBold,
            color: col(theme::TEXT_STRONG),
        }
    }
}

stylesheet! {
    /// The bubble's arrow: a square turned on its corner, half of it past the
    /// `edge` that faces the trigger.
    pub TooltipArrow<()> {
        base(_t) {
            position: Position::Absolute,
            width: TOOLTIP_ARROW_PX,
            height: TOOLTIP_ARROW_PX,
            background: col(theme::BG_FLOATING),
            transform: vec![Transform::Rotate(45.0)],
        }
        variant edge {
            #[default]
            bottom(_t) {
                bottom: TOOLTIP_ARROW_SHIFT,
                left: Length::pct(50.0),
                margin_left: TOOLTIP_ARROW_SHIFT,
            }
            top(_t) {
                top: TOOLTIP_ARROW_SHIFT,
                left: Length::pct(50.0),
                margin_left: TOOLTIP_ARROW_SHIFT,
            }
            left(_t) {
                left: TOOLTIP_ARROW_SHIFT,
                top: Length::pct(50.0),
                margin_top: TOOLTIP_ARROW_SHIFT,
            }
            right(_t) {
                right: TOOLTIP_ARROW_SHIFT,
                top: Length::pct(50.0),
                margin_top: TOOLTIP_ARROW_SHIFT,
            }
        }
    }
}

/// The space beside the digits of an icon's count, and the digits' size.
const ICON_COUNT_PAD: f32 = 4.0;
const ICON_COUNT_TEXT_PX: f32 = 10.0;

stylesheet! {
    /// A small count over the lower right corner of an icon, cut out of the
    /// bar behind it.
    pub IconCount<()> {
        base(_t) {
            position: Position::Absolute,
            right: 0.0,
            bottom: 0.0,
            min_width: 18.0,
            height: 18.0,
            padding_horizontal: ICON_COUNT_PAD,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            border_radius: 9.0,
            border_width: 2.0,
            border_color: col(theme::BG_PRIMARY),
            background: col(theme::BUTTON_SECONDARY),
        }
    }
}

stylesheet! {
    pub IconCountText<()> {
        base(_t) {
            font_size: ICON_COUNT_TEXT_PX,
            font_weight: FontWeight::Bold,
            color: col(theme::TEXT_STRONG),
        }
    }
}

stylesheet! {
    /// The square behind an `IconButton`'s icon. `touch` is the size for a
    /// finger; `open` is on while the button's own menu is showing.
    pub IconButtonBox<()> {
        base(_t) {
            position: Position::Relative,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            flex_shrink: 0.0,
            border_radius: 6.0,
            cursor: Cursor::Pointer,
            background: col("transparent"),
        }
        variant size {
            small(_t) { width: 24.0, height: 24.0 }
            #[default]
            medium(_t) { width: 28.0, height: 28.0 }
            large(_t) { width: 32.0, height: 32.0 }
            touch(_t) { width: 36.0, height: 36.0 }
        }
        variant open {
            #[default]
            off(_t) {}
            on(_t) { background: col(theme::BG_SELECTED) }
        }
        variant shape {
            #[default]
            square(_t) {}
            round(_t) {
                border_radius: 18.0,
                background: col(theme::BG_SECONDARY),
            }
        }
        state hovered(_t) {
            background: col(theme::BG_SELECTED),
        }
        state pressed(_t) {
            transform: vec![Transform::Scale(0.9)],
        }
        transitions {
            background: 120ms EaseOut,
            transform: 120ms EaseOut,
        }
    }
}

stylesheet! {
    /// The ring around the ✕ that closes a full-screen page.
    pub CloseRing<()> {
        base(_t) {
            width: 36.0,
            height: 36.0,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            border_radius: 18.0,
            border_width: 2.0,
            border_color: col(theme::TEXT_MUTED),
            cursor: Cursor::Pointer,
        }
        state hovered(_t) {
            background: col(theme::BG_HOVER),
            border_color: col(theme::TEXT_STRONG),
        }
        state pressed(_t) {
            transform: vec![Transform::Scale(0.92)],
        }
        transitions {
            background: 120ms EaseOut,
            transform: 120ms EaseOut,
        }
    }
}

stylesheet! {
    /// One of the app's own drawings as an `IconButton`'s icon.
    pub IconDrawing<()> {
        base(_t) {
            width: 24.0,
            height: 24.0,
        }
    }
}

/// The server rail's width, and the size of a tile on it.
const RAIL_PX: f32 = 72.0;
const RAIL_TILE_PX: f32 = 48.0;

stylesheet! {
    /// One row of the server rail. It is as wide as the rail, so the pill at
    /// its start sits on the window's edge.
    pub RailSlot<()> {
        base(_t) {
            position: Position::Relative,
            width: RAIL_PX,
            height: RAIL_TILE_PX,
            flex_shrink: 0.0,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
        }
    }
}

stylesheet! {
    /// The pill at the rail's edge, centred beside its tile.
    pub RailPill<()> {
        base(_t) {
            position: Position::Absolute,
            left: 0.0,
            width: 4.0,
            border_top_right_radius: 4.0,
            border_bottom_right_radius: 4.0,
            background: col(theme::TEXT_STRONG),
            pointer_events: PointerEvents::None,
        }
        variant reach {
            #[default]
            hidden(_t) { height: 0.0, top: 24.0 }
            unread(_t) { height: 8.0, top: 20.0 }
            pointed(_t) { height: 20.0, top: 14.0 }
            open(_t) { height: 40.0, top: 4.0 }
        }
        transitions {
            height: 150ms EaseOut,
            top: 150ms EaseOut,
        }
    }
}

stylesheet! {
    /// A rail tile: a circle at rest, a rounded square while `lit`. It cuts a
    /// server's picture to its own shape.
    pub RailTileBox<()> {
        base(_t) {
            width: RAIL_TILE_PX,
            height: RAIL_TILE_PX,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            overflow: Overflow::Hidden,
            border_radius: 24.0,
            cursor: Cursor::Pointer,
            user_select: UserSelect::None,
        }
        variant lit {
            #[default]
            off(_t) {}
            on(_t) { border_radius: 16.0 }
        }
        variant fill {
            #[default]
            rest(_t) { background: col(theme::BG_SECONDARY) }
            raised(_t) { background: col(theme::BG_SELECTED) }
            accent(_t) { background: col(theme::ACCENT) }
            success(_t) { background: col(theme::SUCCESS_STRONG) }
        }
        state pressed(_t) {
            transform: vec![Transform::TranslateY(Length::Px(1.0))],
        }
        transitions {
            border_radius: 150ms EaseOut,
            background: 150ms EaseOut,
        }
    }
}

/// The size of a server's letter on its tile.
const RAIL_LETTER_PX: f32 = 18.0;

stylesheet! {
    /// The letter of a server that has no picture.
    pub RailLetter<()> {
        base(_t) {
            font_size: RAIL_LETTER_PX,
            font_weight: FontWeight::Bold,
            color: col(theme::TEXT_NORMAL),
        }
        variant lit {
            #[default]
            off(_t) {}
            on(_t) { color: col(theme::TEXT_ON_ACCENT) }
        }
    }
}

/// The space beside a badge's digits, and the digits' size.
const BADGE_PAD: f32 = 4.0;
const BADGE_TEXT_PX: f32 = 11.0;

stylesheet! {
    /// The red pill of a count at the end of a row.
    pub CountBadgeBox<()> {
        base(_t) {
            min_width: 16.0,
            height: 16.0,
            flex_shrink: 0.0,
            padding_horizontal: BADGE_PAD,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            border_radius: 8.0,
            background: col(theme::DANGER),
        }
    }
}

stylesheet! {
    /// The red count over a rail tile's lower right corner, with a ring of the
    /// rail's colour around it.
    pub RailBadge<()> {
        base(_t) {
            position: Position::Absolute,
            right: 9.0,
            bottom: -3.0,
            min_width: 22.0,
            height: 22.0,
            padding_horizontal: BADGE_PAD,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            border_radius: 11.0,
            border_width: 3.0,
            border_color: col(theme::BG_TERTIARY),
            background: col(theme::DANGER),
            pointer_events: PointerEvents::None,
        }
    }
}

stylesheet! {
    /// The digits of a count, on red.
    pub BadgeText<()> {
        base(_t) {
            font_size: BADGE_TEXT_PX,
            font_weight: FontWeight::Bold,
            color: col(theme::TEXT_ON_ACCENT),
        }
    }
}

/// The space inside the user panel's avatar-and-name button.
const USER_TAG_PAD: f32 = 4.0;
const USER_TAG_GAP: f32 = 8.0;

stylesheet! {
    /// Where the avatar-and-name button sits in the user panel's row. It takes
    /// the room the icon buttons leave, down to the avatar and a few letters.
    pub UserTagSlot<()> {
        base(_t) {
            flex_grow: 1.0,
            flex_basis: 0.0,
            min_width: 88.0,
        }
    }
}

stylesheet! {
    /// The avatar-and-name button; `open` is on while its menu is showing.
    pub UserTag<()> {
        base(_t) {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            gap: USER_TAG_GAP,
            padding: USER_TAG_PAD,
            border_radius: 6.0,
            cursor: Cursor::Pointer,
            user_select: UserSelect::None,
            background: col("transparent"),
        }
        variant open {
            #[default]
            off(_t) {}
            on(_t) { background: col(theme::BG_SELECTED) }
        }
        state hovered(_t) {
            background: col(theme::BG_SELECTED),
        }
        transitions {
            background: 120ms EaseOut,
        }
    }
}

/// The space inside a menu row, and between its parts.
const MENU_ROW_PAD_X: f32 = 8.0;
const MENU_ROW_PAD_Y: f32 = 6.0;
const MENU_ROW_GAP: f32 = 10.0;
/// The size of a menu row's label, and of the small print under it.
const MENU_LABEL_PX: f32 = 14.0;
const MENU_HINT_PX: f32 = 12.0;

stylesheet! {
    /// One choice in a popup menu. `selected` marks the one in force; `lit`
    /// and `danger` are the fills under the pointer.
    pub MenuRow<()> {
        base(_t) {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            flex_shrink: 0.0,
            gap: MENU_ROW_GAP,
            min_height: 32.0,
            padding_horizontal: MENU_ROW_PAD_X,
            padding_vertical: MENU_ROW_PAD_Y,
            border_radius: 4.0,
            cursor: Cursor::Pointer,
            user_select: UserSelect::None,
        }
        variant fill {
            #[default]
            rest(_t) { background: col("transparent") }
            selected(_t) { background: col(theme::BG_SELECTED) }
            lit(_t) { background: col(theme::ACCENT_HOVER) }
            danger(_t) { background: col(theme::DANGER_STRONG) }
        }
        state pressed(_t) {
            transform: vec![Transform::Scale(0.98)],
        }
        state disabled(_t) {
            opacity: 0.5,
            cursor: Cursor::Default,
        }
    }
}

stylesheet! {
    /// The column a menu row's label and small print stand in.
    pub MenuText<()> {
        base(_t) {
            flex_direction: FlexDirection::Column,
            flex_grow: 1.0,
            flex_shrink: 1.0,
        }
    }
}

stylesheet! {
    pub MenuLabel<()> {
        base(_t) {
            font_size: MENU_LABEL_PX,
            font_weight: FontWeight::Medium,
        }
        variant tone {
            #[default]
            rest(_t) { color: col(theme::TEXT_NORMAL) }
            danger(_t) { color: col(theme::DANGER) }
            lit(_t) { color: col(theme::TEXT_ON_ACCENT) }
        }
    }
}

stylesheet! {
    pub MenuHint<()> {
        base(_t) {
            font_size: MENU_HINT_PX,
        }
        variant tone {
            #[default]
            rest(_t) { color: col(theme::TEXT_MUTED) }
            lit(_t) { color: col(theme::TEXT_ON_ACCENT) }
        }
    }
}

/// The space around a menu's dividing line.
const MENU_DIVIDER_GAP: f32 = 4.0;

stylesheet! {
    /// The line between two groups of menu rows.
    pub MenuDivider<()> {
        base(_t) {
            height: 1.0,
            flex_shrink: 0.0,
            margin_vertical: MENU_DIVIDER_GAP,
            margin_horizontal: MENU_DIVIDER_GAP,
            background: col(theme::DIVIDER),
        }
    }
}

/// The space inside the message bar, and between its buttons.
const MESSAGE_BAR_PAD: f32 = 2.0;

stylesheet! {
    /// The bar of buttons over a message's top right corner. It straddles the
    /// row's top edge, so it covers little of what the message says.
    pub MessageBar<()> {
        base(_t) {
            position: Position::Absolute,
            top: -16.0,
            right: 16.0,
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            gap: MESSAGE_BAR_PAD,
            padding: MESSAGE_BAR_PAD,
            border_radius: 8.0,
            border_width: 1.0,
            border_color: col(theme::DIVIDER),
            background: col(theme::BG_PRIMARY),
            shadow: Shadow { x: 0.0, y: 2.0, blur: 8.0, color: col(theme::SHADOW) },
        }
    }
}

/// The space around the staged files' row, inside a card, and between a card's
/// picture and its name; and the name's size.
const STAGED_ROW_PAD: f32 = 16.0;
const STAGED_GAP: f32 = 8.0;
const STAGED_NAME_GAP: f32 = 6.0;
const STAGED_NAME_PX: f32 = 12.0;

stylesheet! {
    /// The row of staged files in the message box.
    pub StagedRow<()> {
        base(_t) {
            flex_direction: FlexDirection::Row,
            flex_shrink: 0.0,
            gap: STAGED_GAP,
            padding_horizontal: STAGED_ROW_PAD,
            padding_vertical: STAGED_GAP,
        }
    }
}

stylesheet! {
    /// One staged file.
    pub StagedCard<()> {
        base(_t) {
            position: Position::Relative,
            flex_direction: FlexDirection::Column,
            flex_shrink: 0.0,
            width: 136.0,
            gap: STAGED_NAME_GAP,
            padding: STAGED_GAP,
            border_radius: 8.0,
            background: col(theme::BG_SECONDARY),
        }
    }
}

stylesheet! {
    /// The upper part of a staged file's card: its picture, or an icon.
    pub StagedPreview<()> {
        base(_t) {
            height: 80.0,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            overflow: Overflow::Hidden,
            border_radius: 4.0,
            background: theme::well(),
        }
    }
}

stylesheet! {
    pub StagedImage<()> {
        base(_t) {
            width: Length::pct(100.0),
            height: Length::pct(100.0),
            object_fit: ObjectFit::Contain,
        }
    }
}

stylesheet! {
    pub StagedName<()> {
        base(_t) {
            font_size: STAGED_NAME_PX,
            color: col(theme::TEXT_NORMAL),
            max_lines: 1u32,
        }
    }
}

stylesheet! {
    /// The plate under the ✕ in a card's corner, so that it reads over any
    /// picture.
    pub StagedRemove<()> {
        base(_t) {
            position: Position::Absolute,
            top: 4.0,
            right: 4.0,
            border_radius: 6.0,
            background: col(theme::BG_FLOATING),
        }
    }
}

/// The space between toasts, and inside one.
const TOAST_EDGE: f32 = 16.0;
const TOAST_GAP: f32 = 8.0;
const TOAST_PAD: f32 = 10.0;
/// The size of a toast's first line, and of what stands beside and under it.
const TOAST_TITLE_PX: f32 = 14.0;
const TOAST_NOTE_PX: f32 = 13.0;

stylesheet! {
    /// The toasts' column, under the header bar at the window's right edge. A
    /// press beside a toast reaches what is behind the column.
    pub ToastStack<()> {
        base(_t) {
            position: Position::Absolute,
            top: 56.0,
            left: TOAST_EDGE,
            right: TOAST_EDGE,
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::FlexEnd,
            gap: TOAST_GAP,
            pointer_events: PointerEvents::None,
        }
        variant place {
            #[default]
            corner(_t) {}
            // The settings have their close button in the corner.
            settings(_t) { right: crate::settings_suite::CLOSE_COLUMN_PX + TOAST_EDGE }
        }
    }
}

stylesheet! {
    /// One toast. It is drawn see-through: its arrival fades it in.
    pub ToastBox<()> {
        base(_t) {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            gap: TOAST_GAP,
            max_width: Length::pct(100.0),
            padding_right: TOAST_PAD,
            border_radius: 8.0,
            border_width: 1.0,
            border_color: col(theme::DIVIDER),
            background: col(theme::BG_FLOATING),
            shadow: Shadow { x: 0.0, y: 8.0, blur: 16.0, color: col(theme::SHADOW) },
            pointer_events: PointerEvents::Auto,
            opacity: 0.0,
        }
        variant kind {
            // As wide as its text.
            #[default]
            note(_t) {}
            // Always the same width, so that a stack of them lines up.
            message(_t) { width: 320.0 }
        }
    }
}

stylesheet! {
    /// What a toast says: a picture or an icon, then its text.
    pub ToastBody<()> {
        base(_t) {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            flex_grow: 1.0,
            flex_shrink: 1.0,
            min_width: 0.0,
            gap: TOAST_PAD,
            padding_vertical: TOAST_PAD,
            padding_left: TOAST_PAD,
        }
    }
}

stylesheet! {
    pub ToastText<()> {
        base(_t) {
            flex_direction: FlexDirection::Column,
            flex_grow: 1.0,
            flex_shrink: 1.0,
            min_width: 0.0,
            overflow: Overflow::Hidden,
        }
    }
}

stylesheet! {
    /// A message toast's first line: who wrote, and where.
    pub ToastFrom<()> {
        base(_t) {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Baseline,
            gap: TOAST_GAP,
        }
    }
}

stylesheet! {
    /// The name. The place after it gives way first.
    pub ToastWho<()> {
        base(_t) {
            flex_shrink: 0.0,
            max_width: Length::pct(60.0),
            font_size: TOAST_TITLE_PX,
            font_weight: FontWeight::SemiBold,
            color: col(theme::TEXT_STRONG),
            max_lines: 1u32,
        }
    }
}

stylesheet! {
    pub ToastPlace<()> {
        base(_t) {
            font_size: TOAST_NOTE_PX,
            color: col(theme::TEXT_MUTED),
            max_lines: 1u32,
        }
    }
}

stylesheet! {
    /// The start of the message.
    pub ToastWords<()> {
        base(_t) {
            font_size: TOAST_NOTE_PX,
            color: col(theme::TEXT_NORMAL),
            max_lines: 2u32,
        }
    }
}

stylesheet! {
    /// How something you just did turned out.
    pub ToastNote<()> {
        base(_t) {
            font_size: TOAST_TITLE_PX,
            font_weight: FontWeight::SemiBold,
            color: col(theme::TEXT_STRONG),
        }
    }
}

/// The size of a text button's label.
const BUTTON_TEXT_PX: f32 = 14.0;
const BUTTON_SMALL_TEXT_PX: f32 = 13.0;
/// The space beside the label of a small text button.
const BUTTON_SMALL_PAD_X: f32 = 12.0;
/// The space beside the label of a link button.
pub const LINK_PAD_X: f32 = 6.0;

stylesheet! {
    /// A text button; `kind` picks its colours. The whole app's button
    /// vocabulary: `primary` is the one action of the moment (accent fill),
    /// `secondary` a neutral companion, `success` takes somebody in as a
    /// friend (green fill), `destructive` removes something at
    /// rest (danger outline + danger text, no fill), `destructive_confirm` is
    /// the final yes-click of a danger flow (danger fill), and `link` is an
    /// inline link-style control. Height, padding, radius, flex-shrink and
    /// font weight are shared by every kind so pairs of buttons sit on one
    /// grid.
    pub ButtonBox<()> {
        base(_t) {
            height: 36.0,
            padding_horizontal: 16.0,
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            border_radius: 6.0,
            flex_shrink: 0.0,
            cursor: Cursor::Pointer,
            user_select: UserSelect::None,
            font_size: BUTTON_TEXT_PX,
            font_weight: FontWeight::SemiBold,
            color: col(theme::TEXT_ON_ACCENT),
            background: col(theme::ACCENT),
        }
        variant kind {
            #[default]
            primary(_t) {}
            secondary(_t) {
                background: col(theme::BUTTON_SECONDARY),
                color: col(theme::TEXT_STRONG),
            }
            success(_t) { background: col(theme::SUCCESS_STRONG) }
            destructive(_t) {
                background: col("transparent"),
                border_width: 1.0,
                border_color: col(theme::DANGER),
                color: col(theme::DANGER),
            }
            destructive_confirm(_t) {
                background: col(theme::DANGER_STRONG),
                color: col(theme::TEXT_ON_ACCENT),
            }
            link(_t) {
                background: col("transparent"),
                height: 28.0,
                padding_horizontal: LINK_PAD_X,
                color: col(theme::TEXT_LINK),
            }
        }
        variant size {
            #[default]
            regular(_t) {}
            // For a row or a card.
            small(_t) {
                height: 28.0,
                padding_horizontal: BUTTON_SMALL_PAD_X,
                font_size: BUTTON_SMALL_TEXT_PX,
            }
        }
        variant reach {
            #[default]
            own(_t) {}
            wide(_t) { flex_grow: 1.0, flex_basis: 0.0 }
        }
        state hovered(_t) {
            opacity: 0.88,
        }
        state pressed(_t) {
            opacity: 0.75,
        }
        state disabled(_t) {
            opacity: 0.5,
            cursor: Cursor::Default,
        }
        transitions {
            opacity: 120ms EaseOut,
        }
    }
}

stylesheet! {
    /// The label inside a `button_view` pill; mirrors `ButtonBox`'s kinds so
    /// the text colour matches its box (an inherited `color` would do it on
    /// native, but the framework's `text` nodes take their own style).
    pub ButtonLabel<()> {
        base(_t) {
            font_size: BUTTON_TEXT_PX,
            font_weight: FontWeight::SemiBold,
            color: col(theme::TEXT_ON_ACCENT),
        }
        variant kind {
            #[default]
            primary(_t) {}
            secondary(_t) { color: col(theme::TEXT_STRONG) }
            success(_t) {}
            destructive(_t) { color: col(theme::DANGER) }
            destructive_confirm(_t) {}
            link(_t) { color: col(theme::TEXT_LINK) }
        }
        variant size {
            #[default]
            regular(_t) {}
            small(_t) { font_size: BUTTON_SMALL_TEXT_PX }
        }
        variant line {
            #[default]
            none(_t) {}
            under(_t) { underline: true }
        }
    }
}

/// The space between a dialog's edge and what is in it, and between its parts.
const DIALOG_PAD: f32 = 16.0;
/// The least space between a dialog and the window's edge.
const DIALOG_EDGE: f32 = 12.0;
/// The room the close button takes at the end of a dialog's title.
const DIALOG_CLOSE_W: f32 = 52.0;
const DIALOG_TITLE_PX: f32 = 20.0;
const DIALOG_TEXT_PX: f32 = 15.0;
const DIALOG_ABOUT_PX: f32 = 14.0;
const DIALOG_ERROR_PX: f32 = 13.0;
const DIALOG_LABEL_PX: f32 = 12.0;
const DIALOG_GAP: f32 = 8.0;
/// The icon in front of what is typed into a dialog's field.
pub const FIELD_ICON_PX: f32 = 18.0;
/// Where the text of a field with an icon starts.
pub const FIELD_ICON_ROOM: f32 = 34.0;
/// The height of the shared text field (`style_helpers::text_field_style`).
const FIELD_H: f32 = 34.0;

stylesheet! {
    /// The dimmed window behind a dialog. It is drawn see-through: opening
    /// the dialog fades it in.
    pub DialogLayer<()> {
        base(_t) {
            position: Position::Absolute,
            left: 0.0,
            top: 0.0,
            width: Length::pct(100.0),
            height: Length::pct(100.0),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            padding: DIALOG_EDGE,
            overflow: Overflow::Hidden,
            background: col(theme::OVERLAY),
            opacity: 0.0,
        }
    }
}

stylesheet! {
    /// A dialog's card.
    pub DialogCard<()> {
        base(_t) {
            position: Position::Relative,
            flex_direction: FlexDirection::Column,
            width: 440.0,
            max_width: Length::pct(100.0),
            max_height: Length::pct(100.0),
            border_radius: 8.0,
            overflow: Overflow::Hidden,
            background: col(theme::BG_PRIMARY),
            shadow: Shadow { x: 0.0, y: 8.0, blur: 16.0, color: col(theme::SHADOW) },
        }
        variant size {
            #[default]
            regular(_t) {}
            narrow(_t) { width: 360.0 }
            wide(_t) { width: 520.0 }
        }
    }
}

stylesheet! {
    /// The title and the line under it.
    pub DialogHead<()> {
        base(_t) {
            flex_direction: FlexDirection::Column,
            flex_shrink: 0.0,
            gap: 4.0,
            padding_top: DIALOG_PAD,
            padding_left: DIALOG_PAD,
            padding_right: DIALOG_CLOSE_W,
        }
    }
}

stylesheet! {
    pub DialogTitle<()> {
        base(_t) {
            font_size: DIALOG_TITLE_PX,
            font_weight: FontWeight::Bold,
            color: col(theme::TEXT_STRONG),
        }
    }
}

stylesheet! {
    pub DialogAbout<()> {
        base(_t) {
            font_size: DIALOG_ABOUT_PX,
            color: col(theme::TEXT_MUTED),
        }
    }
}

stylesheet! {
    /// What is between the title and the buttons. It scrolls in a window that
    /// is too low for the card, so the buttons stay in reach.
    pub DialogScroll<()> {
        base(_t) {
            flex_shrink: 1.0,
            min_height: 0.0,
        }
    }
}

stylesheet! {
    pub DialogBody<()> {
        base(_t) {
            flex_direction: FlexDirection::Column,
            flex_shrink: 0.0,
            gap: DIALOG_PAD,
            padding: DIALOG_PAD,
        }
    }
}

stylesheet! {
    /// Parts of a dialog that are drawn together.
    pub DialogList<()> {
        base(_t) {
            flex_direction: FlexDirection::Column,
            gap: DIALOG_PAD,
        }
    }
}

stylesheet! {
    /// Options under each other.
    pub OptionList<()> {
        base(_t) {
            flex_direction: FlexDirection::Column,
        }
    }
}

stylesheet! {
    /// The strip of buttons along a dialog's lower edge, the main one last.
    pub DialogFoot<()> {
        base(_t) {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::FlexEnd,
            flex_shrink: 0.0,
            gap: DIALOG_GAP,
            padding: DIALOG_PAD,
            background: col(theme::BG_SECONDARY),
        }
    }
}

stylesheet! {
    /// A sentence in a dialog.
    pub DialogText<()> {
        base(_t) {
            font_size: DIALOG_TEXT_PX,
            color: col(theme::TEXT_NORMAL),
        }
    }
}

stylesheet! {
    /// Why the server said no.
    pub DialogError<()> {
        base(_t) {
            font_size: DIALOG_ERROR_PX,
            color: col(theme::DANGER),
        }
    }
}

stylesheet! {
    /// A part of a dialog under its name: a field, or a set of choices.
    pub DialogPartBox<()> {
        base(_t) {
            flex_direction: FlexDirection::Column,
            gap: DIALOG_GAP,
        }
    }
}

stylesheet! {
    pub DialogLabel<()> {
        base(_t) {
            font_size: DIALOG_LABEL_PX,
            font_weight: FontWeight::Bold,
            text_transform: TextTransform::Uppercase,
            color: col(theme::TEXT_MUTED),
        }
    }
}

/// The space between the parts of a form on the log-in page.
const LOGIN_GAP: f32 = 14.0;
/// The space between a field there and what belongs to it.
const LOGIN_NOTE_GAP: f32 = 6.0;
/// The space between a form's title and the line under it.
const LOGIN_ABOUT_GAP: f32 = 4.0;

stylesheet! {
    /// Holds the card of the log-in page and scrolls in a window that is too
    /// low for it. It is placed, so that it is drawn over the washes behind it:
    /// a browser draws a placed view over its siblings that are not.
    pub LoginScroll<()> {
        base(_t) {
            position: Position::Relative,
            width: Length::pct(100.0),
            height: Length::pct(100.0),
        }
    }
}

stylesheet! {
    /// What it scrolls: the card in the middle of at least the whole window.
    pub LoginStage<()> {
        base(_t) {
            min_height: Length::pct(100.0),
            flex_shrink: 0.0,
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            padding_vertical: LIST_EDGE,
        }
    }
}

stylesheet! {
    /// The two tabs over a form on the log-in page.
    pub LoginTabs<()> {
        base(_t) {
            flex_direction: FlexDirection::Row,
            margin_top: LIST_EDGE,
        }
    }
}

stylesheet! {
    pub LoginTabBox<()> {
        base(_t) {
            flex_grow: 1.0,
            flex_basis: 0.0,
            align_items: AlignItems::Center,
            padding_vertical: CHOICE_PAD_Y,
            border_bottom_width: 3.0,
            cursor: Cursor::Pointer,
            user_select: UserSelect::None,
        }
        variant open {
            #[default]
            no(_t) { border_color: col(theme::DIVIDER) }
            yes(_t) { border_color: col(theme::ACCENT) }
        }
        transitions {
            border_color: 120ms EaseOut,
        }
    }
}

stylesheet! {
    pub LoginTabName<()> {
        base(_t) {
            font_size: LINE_NAME_PX,
            font_weight: FontWeight::SemiBold,
        }
        variant tone {
            #[default]
            rest(_t) { color: col(theme::TEXT_MUTED) }
            lit(_t) { color: col(theme::TEXT_STRONG) }
        }
        transitions {
            color: 120ms EaseOut,
        }
    }
}

stylesheet! {
    /// A form on the log-in page.
    pub LoginFields<()> {
        base(_t) {
            flex_direction: FlexDirection::Column,
            gap: LOGIN_GAP,
            margin_top: LIST_EDGE,
        }
    }
}

stylesheet! {
    pub LoginTitle<()> {
        base(_t) {
            font_size: 22.0,
            font_weight: FontWeight::Bold,
            text_align: TextAlign::Center,
            color: col(theme::TEXT_STRONG),
        }
    }
}

stylesheet! {
    pub LoginAbout<()> {
        base(_t) {
            margin_top: LOGIN_ABOUT_GAP,
            font_size: CHOICE_PX,
            text_align: TextAlign::Center,
            color: col(theme::TEXT_MUTED),
        }
    }
}

stylesheet! {
    /// A field, and what belongs to it.
    pub LoginField<()> {
        base(_t) {
            flex_direction: FlexDirection::Column,
            gap: LOGIN_NOTE_GAP,
        }
    }
}

stylesheet! {
    /// A remark under a field, or what came of a press.
    pub LoginNote<()> {
        base(_t) {
            font_size: DIALOG_ERROR_PX,
        }
        variant tone {
            #[default]
            hint(_t) { font_size: CHOICE_ABOUT_PX, color: col(theme::TEXT_MUTED) }
            done(_t) { color: col(theme::SUCCESS), text_align: TextAlign::Center }
            error(_t) { color: col(theme::DANGER), text_align: TextAlign::Center }
        }
    }
}

stylesheet! {
    /// A link under a field, its label in line with the field's left edge.
    pub LoginLink<()> {
        base(_t) {
            flex_direction: FlexDirection::Row,
            margin_left: -LINK_PAD_X,
        }
    }
}

stylesheet! {
    /// The button that sends the form.
    pub LoginSend<()> {
        base(_t) {
            flex_direction: FlexDirection::Row,
            margin_top: LOGIN_NOTE_GAP,
        }
    }
}

stylesheet! {
    /// The way to the other form.
    pub LoginSwitch<()> {
        base(_t) {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
        }
    }
}

stylesheet! {
    pub LoginSwitchText<()> {
        base(_t) {
            font_size: CHOICE_PX,
            color: col(theme::TEXT_MUTED),
        }
    }
}

stylesheet! {
    /// A picture in its circle over the slider that zooms it.
    pub CropStage<()> {
        base(_t) {
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            gap: DIALOG_PAD,
        }
    }
}

stylesheet! {
    /// The slider, with a button at either end.
    pub CropZoom<()> {
        base(_t) {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            gap: DIALOG_GAP,
        }
    }
}

stylesheet! {
    pub CropSlider<()> {
        base(_t) {
            width: 200.0,
            cursor: Cursor::Pointer,
        }
    }
}

stylesheet! {
    /// A sentence in a dialog, and a button for it at the end.
    pub DialogRow<()> {
        base(_t) {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::SpaceBetween,
            gap: DIALOG_PAD,
        }
    }
}

stylesheet! {
    /// A remark with a link behind it.
    pub DialogAside<()> {
        base(_t) {
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            align_items: AlignItems::Center,
        }
    }
}

stylesheet! {
    /// Holds a field and the icon drawn over its start.
    pub FieldWithIcon<()> {
        base(_t) {
            position: Position::Relative,
            flex_direction: FlexDirection::Column,
        }
    }
}

stylesheet! {
    pub FieldIcon<()> {
        base(_t) {
            position: Position::Absolute,
            left: 10.0,
            top: 0.0,
            height: FIELD_H,
            justify_content: JustifyContent::Center,
            pointer_events: PointerEvents::None,
        }
    }
}

const CHOICE_PAD_X: f32 = 14.0;
const CHOICE_PAD_Y: f32 = 10.0;
const CHOICE_PX: f32 = 14.0;
const CHOICE_NAME_PX: f32 = 15.0;
const CHOICE_ABOUT_PX: f32 = 12.0;

stylesheet! {
    /// Options side by side.
    pub ChoiceRow<()> {
        base(_t) {
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            gap: DIALOG_GAP,
        }
    }
}

stylesheet! {
    /// A code to pass on, with the button that copies it.
    pub CodeBox<()> {
        base(_t) {
            min_height: 40.0,
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            gap: DIALOG_GAP,
            padding_left: SEARCH_PAD,
            padding_right: SEARCH_END,
            border_width: 1.0,
            border_color: col(theme::DIVIDER),
            border_radius: 4.0,
            background: theme::well(),
        }
    }
}

stylesheet! {
    pub CodeText<()> {
        base(_t) {
            flex_grow: 1.0,
            flex_shrink: 1.0,
            min_width: 0.0,
            font_size: CHOICE_NAME_PX,
            color: col(theme::TEXT_STRONG),
        }
    }
}

stylesheet! {
    /// A short option.
    pub ChipBox<()> {
        base(_t) {
            height: 34.0,
            padding_horizontal: CHOICE_PAD_X,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            border_radius: 6.0,
            cursor: Cursor::Pointer,
            user_select: UserSelect::None,
            background: col(theme::BG_SECONDARY),
        }
        variant fill {
            #[default]
            rest(_t) {}
            lit(_t) { background: col(theme::BG_SELECTED) }
            chosen(_t) { background: col(theme::ACCENT) }
        }
        transitions {
            background: 120ms EaseOut,
        }
    }
}

stylesheet! {
    pub ChipLabel<()> {
        base(_t) {
            font_size: CHOICE_PX,
            font_weight: FontWeight::SemiBold,
            color: col(theme::TEXT_NORMAL),
        }
        variant tone {
            #[default]
            rest(_t) {}
            chosen(_t) { color: col(theme::TEXT_ON_ACCENT) }
        }
    }
}

stylesheet! {
    /// An option that also says what it is for.
    pub ChoiceBox<()> {
        base(_t) {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            gap: 12.0,
            padding_horizontal: CHOICE_PAD_X,
            padding_vertical: CHOICE_PAD_Y,
            border_radius: 6.0,
            border_width: 1.0,
            border_color: col("transparent"),
            cursor: Cursor::Pointer,
            user_select: UserSelect::None,
            background: col(theme::BG_SECONDARY),
        }
        variant fill {
            #[default]
            rest(_t) {}
            lit(_t) { background: col(theme::BG_HOVER) }
            chosen(_t) {
                background: col(theme::BG_SELECTED),
                border_color: col(theme::ACCENT),
            }
        }
        transitions {
            background: 120ms EaseOut,
        }
    }
}

stylesheet! {
    pub ChoiceText<()> {
        base(_t) {
            flex_direction: FlexDirection::Column,
            flex_grow: 1.0,
            flex_shrink: 1.0,
            min_width: 0.0,
            gap: 2.0,
        }
    }
}

stylesheet! {
    pub ChoiceName<()> {
        base(_t) {
            font_size: CHOICE_NAME_PX,
            font_weight: FontWeight::SemiBold,
            color: col(theme::TEXT_NORMAL),
        }
        variant tone {
            #[default]
            rest(_t) {}
            chosen(_t) { color: col(theme::TEXT_STRONG) }
        }
    }
}

stylesheet! {
    pub ChoiceAbout<()> {
        base(_t) {
            font_size: CHOICE_ABOUT_PX,
            color: col(theme::TEXT_MUTED),
        }
    }
}

/// The ring in front of an option's line, and the dot that fills it.
const CHOICE_RING_PX: f32 = 20.0;
const CHOICE_DOT_PX: f32 = 10.0;

stylesheet! {
    /// Options under each other, each on a line.
    pub ChoiceLines<()> {
        base(_t) {
            flex_direction: FlexDirection::Column,
            gap: 4.0,
        }
    }
}

stylesheet! {
    pub ChoiceLineBox<()> {
        base(_t) {
            min_height: 40.0,
            flex_direction: FlexDirection::Row,
            flex_shrink: 0.0,
            align_items: AlignItems::Center,
            gap: 12.0,
            padding_horizontal: CHOICE_PAD_Y,
            padding_vertical: DIALOG_GAP,
            border_radius: 6.0,
            cursor: Cursor::Pointer,
            user_select: UserSelect::None,
            background: col(theme::BG_PRIMARY),
        }
        variant fill {
            #[default]
            rest(_t) {}
            lit(_t) { background: col(theme::BG_HOVER) }
            chosen(_t) { background: col(theme::BG_SELECTED) }
        }
        transitions {
            background: 120ms EaseOut,
        }
    }
}

stylesheet! {
    pub ChoiceRing<()> {
        base(_t) {
            width: CHOICE_RING_PX,
            height: CHOICE_RING_PX,
            flex_shrink: 0.0,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            border_radius: CHOICE_RING_PX / 2.0,
            border_width: 2.0,
            border_color: col(theme::TEXT_MUTED),
        }
        variant picked {
            #[default]
            no(_t) {}
            yes(_t) { border_color: col(theme::ACCENT) }
        }
    }
}

stylesheet! {
    pub ChoiceDot<()> {
        base(_t) {
            width: CHOICE_DOT_PX,
            height: CHOICE_DOT_PX,
            border_radius: CHOICE_DOT_PX / 2.0,
            background: col(theme::ACCENT),
        }
    }
}

stylesheet! {
    pub ChoiceLineName<()> {
        base(_t) {
            flex_grow: 1.0,
            flex_shrink: 1.0,
            min_width: 0.0,
            font_size: CHOICE_PX,
            font_weight: FontWeight::Medium,
            color: col(theme::TEXT_NORMAL),
        }
        variant tone {
            #[default]
            rest(_t) {}
            chosen(_t) { color: col(theme::TEXT_STRONG) }
        }
    }
}

stylesheet! {
    /// An option that is a picture in a frame over its name.
    pub ChoicePictureBox<()> {
        base(_t) {
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            gap: DIALOG_GAP,
            cursor: Cursor::Pointer,
            user_select: UserSelect::None,
        }
    }
}

stylesheet! {
    pub ChoiceFrame<()> {
        base(_t) {
            padding: 4.0,
            border_radius: 10.0,
            border_width: 2.0,
            border_color: col(theme::DIVIDER),
        }
        variant edge {
            #[default]
            rest(_t) {}
            lit(_t) { border_color: col(theme::TEXT_MUTED) }
            chosen(_t) { border_color: col(theme::ACCENT) }
        }
        transitions {
            border_color: 120ms EaseOut,
        }
    }
}

stylesheet! {
    pub ChoicePictureName<()> {
        base(_t) {
            max_width: Length::pct(100.0),
            max_lines: 1u32,
            font_size: CHOICE_PX,
            color: col(theme::TEXT_NORMAL),
        }
        variant tone {
            #[default]
            rest(_t) {}
            lit(_t) { color: col(theme::TEXT_STRONG) }
        }
    }
}

stylesheet! {
    /// Pictures to choose from, side by side.
    pub ChoicePictures<()> {
        base(_t) {
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            gap: DIALOG_PAD,
        }
    }
}

stylesheet! {
    /// The room of one theme's picture, which a longer name is cut to.
    pub ThemeSlot<()> {
        base(_t) {
            width: 144.0,
        }
    }
}

stylesheet! {
    /// What stands around a colour: nothing until the pointer is on it.
    pub ColorFrame<()> {
        base(_t) {
            width: 34.0,
            height: 34.0,
            flex_shrink: 0.0,
            padding: 2.0,
            border_radius: 10.0,
            border_width: 2.0,
            border_color: col("transparent"),
            cursor: Cursor::Pointer,
        }
        variant edge {
            #[default]
            rest(_t) {}
            lit(_t) { border_color: col(theme::TEXT_FAINT) }
            chosen(_t) { border_color: col(theme::TEXT_STRONG) }
        }
        state pressed(_t) {
            transform: vec![Transform::Scale(0.92)],
        }
        transitions {
            transform: 120ms EaseOut,
        }
    }
}

/// A switch: its track, the space around the knob, and the knob.
const SWITCH_W: f32 = 40.0;
const SWITCH_H: f32 = 24.0;
const SWITCH_PAD: f32 = 3.0;
const SWITCH_KNOB_PX: f32 = SWITCH_H - 2.0 * SWITCH_PAD;

stylesheet! {
    /// A setting that is on or off: what it does, and its switch at the end.
    pub SwitchLine<()> {
        base(_t) {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            gap: DIALOG_PAD,
            cursor: Cursor::Pointer,
            user_select: UserSelect::None,
        }
        state disabled(_t) {
            cursor: Cursor::Default,
        }
    }
}

stylesheet! {
    pub SwitchTrack<()> {
        base(_t) {
            width: SWITCH_W,
            height: SWITCH_H,
            flex_shrink: 0.0,
            padding: SWITCH_PAD,
            border_radius: SWITCH_H / 2.0,
            background: col(theme::BUTTON_SECONDARY),
        }
        variant dim {
            #[default]
            no(_t) {}
            yes(_t) { opacity: 0.5 }
        }
        variant on {
            #[default]
            no(_t) {}
            yes(_t) { background: col(theme::SUCCESS) }
        }
        transitions {
            background: 150ms EaseOut,
        }
    }
}

stylesheet! {
    pub SwitchKnob<()> {
        base(_t) {
            width: SWITCH_KNOB_PX,
            height: SWITCH_KNOB_PX,
            border_radius: SWITCH_KNOB_PX / 2.0,
            background: col(theme::TEXT_ON_ACCENT),
        }
        variant on {
            #[default]
            no(_t) {}
            yes(_t) { transform: vec![Transform::TranslateX(Length::Px(SWITCH_W - SWITCH_H))] }
        }
        transitions {
            transform: 150ms EaseOut,
        }
    }
}

stylesheet! {
    /// What to think of before a switch is turned on.
    pub SwitchWarning<()> {
        base(_t) {
            font_size: CHOICE_ABOUT_PX,
            color: col(theme::WARNING),
        }
    }
}

/// The width of the page of roles, and what is around a role's name.
const ROLES_W: f32 = 660.0;
const ROLE_PX: f32 = 44.0;
const ROLE_GAP: f32 = 8.0;

stylesheet! {
    /// The parts of the page of a server's roles.
    pub RolesBox<()> {
        base(_t) {
            flex_direction: FlexDirection::Column,
            gap: DIALOG_PAD,
            max_width: ROLES_W,
        }
    }
}

stylesheet! {
    pub RolesList<()> {
        base(_t) {
            flex_direction: FlexDirection::Column,
            gap: 2.0,
        }
    }
}

stylesheet! {
    /// A role's line, and under it what can be changed while it is open.
    pub RoleBox<()> {
        base(_t) {
            flex_direction: FlexDirection::Column,
            gap: ROLE_GAP,
        }
    }
}

stylesheet! {
    pub RoleHead<()> {
        base(_t) {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            gap: ROLE_GAP,
            padding_right: ROLE_GAP,
            border_radius: 6.0,
            background: col(theme::BG_PRIMARY),
        }
        variant fill {
            #[default]
            rest(_t) {}
            lit(_t) { background: col(theme::BG_HOVER) }
            open(_t) { background: col(theme::BG_SELECTED) }
        }
        transitions {
            background: 120ms EaseOut,
        }
    }
}

stylesheet! {
    /// The part of a role's line that opens it: all but the buttons.
    pub RoleOpener<()> {
        base(_t) {
            min_height: ROLE_PX,
            min_width: 0.0,
            flex_direction: FlexDirection::Row,
            flex_grow: 1.0,
            flex_shrink: 1.0,
            align_items: AlignItems::Center,
            gap: ROLE_GAP,
            padding_left: ROLE_GAP,
            cursor: Cursor::Pointer,
            user_select: UserSelect::None,
        }
    }
}

stylesheet! {
    /// A role's buttons, or a field and its button.
    pub RoleTools<()> {
        base(_t) {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            gap: ROLE_GAP,
        }
    }
}

stylesheet! {
    /// The room of a button that a role does not have.
    pub RoleGap<()> {
        base(_t) {
            width: 28.0,
            height: 28.0,
        }
    }
}

stylesheet! {
    pub RoleNote<()> {
        base(_t) {
            flex_shrink: 0.0,
            font_size: CHOICE_ABOUT_PX,
            color: col(theme::TEXT_MUTED),
        }
        variant tone {
            #[default]
            rest(_t) {}
            unsaved(_t) { color: col(theme::WARNING) }
        }
    }
}

stylesheet! {
    /// What can be changed about a role.
    pub RoleCard<()> {
        base(_t) {
            flex_direction: FlexDirection::Column,
            gap: DIALOG_PAD,
            margin_bottom: ROLE_GAP,
            padding: DIALOG_PAD,
            border_radius: 8.0,
            background: col(theme::BG_SECONDARY),
        }
    }
}

stylesheet! {
    /// Stays at the window's lower edge while the page goes on below it.
    pub UnsavedBox<()> {
        base(_t) {
            position: Position::Sticky,
            bottom: DIALOG_PAD,
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            align_items: AlignItems::Center,
            column_gap: DIALOG_PAD,
            row_gap: DIALOG_GAP,
            padding_vertical: CHOICE_PAD_Y,
            padding_left: DIALOG_PAD,
            padding_right: CHOICE_PAD_Y,
            border_radius: 8.0,
            border_width: 1.0,
            border_color: col(theme::DIVIDER),
            background: col(theme::BG_FLOATING),
            shadow: Shadow { x: 0.0, y: 4.0, blur: 12.0, color: col(theme::SHADOW) },
        }
    }
}

stylesheet! {
    pub UnsavedNote<()> {
        base(_t) {
            flex_grow: 1.0,
            flex_shrink: 1.0,
            min_width: 0.0,
            font_size: CHOICE_PX,
            color: col(theme::TEXT_NORMAL),
        }
        variant tone {
            #[default]
            rest(_t) {}
            error(_t) { color: col(theme::DANGER) }
        }
    }
}

stylesheet! {
    /// At the end of the bar, also where they stand on a line of their own.
    pub UnsavedButtons<()> {
        base(_t) {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::FlexEnd,
            flex_grow: 1.0,
            flex_shrink: 0.0,
            gap: DIALOG_GAP,
        }
    }
}

/// What a form's remark needs beside its button before it takes a line of its
/// own.
const FORM_NOTE_MIN: f32 = 180.0;

stylesheet! {
    /// Under a form's fields: a remark, and the button that sends it.
    pub FormFootBox<()> {
        base(_t) {
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::FlexEnd,
            column_gap: DIALOG_PAD,
            row_gap: DIALOG_GAP,
        }
    }
}

stylesheet! {
    pub FormButtons<()> {
        base(_t) {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            flex_shrink: 0.0,
            gap: DIALOG_GAP,
        }
    }
}

stylesheet! {
    /// A picture of a form beside what changes it.
    pub PictureRow<()> {
        base(_t) {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            gap: DIALOG_PAD,
        }
    }
}

stylesheet! {
    pub PictureTools<()> {
        base(_t) {
            flex_direction: FlexDirection::Column,
            flex_grow: 1.0,
            flex_shrink: 1.0,
            flex_basis: 0.0,
            min_width: 0.0,
            gap: DIALOG_GAP,
        }
    }
}

stylesheet! {
    pub FormNote<()> {
        base(_t) {
            flex_grow: 1.0,
            flex_shrink: 1.0,
            flex_basis: FORM_NOTE_MIN,
            font_size: DIALOG_ERROR_PX,
        }
        variant tone {
            #[default]
            hint(_t) { color: col(theme::TEXT_MUTED) }
            error(_t) { color: col(theme::DANGER) }
        }
    }
}

stylesheet! {
    /// The cards of a settings page, under each other.
    pub SettingsPage<()> {
        base(_t) {
            flex_direction: FlexDirection::Column,
            gap: DIALOG_PAD,
        }
    }
}

stylesheet! {
    pub SettingsPaneBox<()> {
        base(_t) {
            flex_direction: FlexDirection::Column,
        }
    }
}

stylesheet! {
    /// The name of a section over its page.
    pub SettingsTitle<()> {
        base(_t) {
            margin_bottom: 20.0,
            font_size: 20.0,
            font_weight: FontWeight::SemiBold,
            color: col(theme::TEXT_STRONG),
        }
    }
}

stylesheet! {
    /// The title of a card with buttons at its right.
    pub SettingsCardHead<()> {
        base(_t) {
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            align_items: AlignItems::Center,
            gap: DIALOG_GAP,
        }
    }
}

stylesheet! {
    /// What a card is about, under its title.
    pub SettingsNote<()> {
        base(_t) {
            font_size: CHOICE_ABOUT_PX,
            color: col(theme::TEXT_MUTED),
        }
    }
}

stylesheet! {
    /// A shortcut and what it does, on the page "Keybinds".
    pub KeyRow<()> {
        base(_t) {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            gap: LINE_GAP,
        }
    }
}

stylesheet! {
    pub KeyAbout<()> {
        base(_t) {
            flex_grow: 1.0,
            flex_shrink: 1.0,
            min_width: 0.0,
            font_size: CHOICE_NAME_PX,
            color: col(theme::TEXT_NORMAL),
        }
    }
}

const KEY_GAP: f32 = 4.0;
const KEY_PAD: f32 = 8.0;
const KEY_PX: f32 = 12.0;

stylesheet! {
    /// The keys of a shortcut, side by side.
    pub KeyCaps<()> {
        base(_t) {
            flex_direction: FlexDirection::Row,
            flex_shrink: 0.0,
            gap: KEY_GAP,
        }
    }
}

stylesheet! {
    pub KeyCap<()> {
        base(_t) {
            min_width: 26.0,
            height: 26.0,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            padding_horizontal: KEY_PAD,
            border_radius: 4.0,
            background: theme::well(),
        }
    }
}

stylesheet! {
    pub KeyCapText<()> {
        base(_t) {
            font_size: KEY_PX,
            font_weight: FontWeight::SemiBold,
            color: col(theme::TEXT_NORMAL),
        }
    }
}

/// What the lines of a theme's colours need to stand in two columns.
const COLOR_COLUMN_MIN: f32 = 270.0;

stylesheet! {
    pub ColorColumns<()> {
        base(_t) {
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            column_gap: 24.0,
            row_gap: DIALOG_PAD,
        }
    }
}

stylesheet! {
    pub ColorColumn<()> {
        base(_t) {
            flex_direction: FlexDirection::Column,
            flex_grow: 1.0,
            flex_shrink: 1.0,
            flex_basis: COLOR_COLUMN_MIN,
            gap: DIALOG_PAD,
        }
    }
}

stylesheet! {
    pub ColorGroup<()> {
        base(_t) {
            flex_direction: FlexDirection::Column,
            gap: 6.0,
        }
    }
}

stylesheet! {
    pub ColorLine<()> {
        base(_t) {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            gap: DIALOG_GAP,
        }
    }
}

stylesheet! {
    pub ColorToken<()> {
        base(_t) {
            flex_grow: 1.0,
            flex_shrink: 1.0,
            flex_basis: 0.0,
            max_lines: 1u32,
            font_size: CHOICE_ABOUT_PX,
            color: col(theme::TEXT_NORMAL),
        }
    }
}

stylesheet! {
    /// A colour in an edge of its own: it may be the card's.
    pub ColorSwatch<()> {
        base(_t) {
            width: 24.0,
            height: 24.0,
            flex_shrink: 0.0,
            align_items: AlignItems::Stretch,
            overflow: Overflow::Hidden,
            border_radius: 6.0,
            border_width: 1.0,
            border_color: col(theme::TEXT_FAINT),
        }
    }
}

stylesheet! {
    /// The buttons under a long editor. They stay at the window's lower edge
    /// while the lines above them pass under them.
    pub EditorFoot<()> {
        base(_t) {
            position: Position::Sticky,
            bottom: 0.0,
            padding_vertical: PINS_PAD,
            background: col(theme::BG_SECONDARY),
        }
    }
}

/// What the names on the account card need beside the button.
const ACCOUNT_NAMES_MIN: f32 = 140.0;

stylesheet! {
    /// Who is signed in: the picture, the names, and a button, which goes under
    /// them where the card is narrow.
    pub AccountCard<()> {
        base(_t) {
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::FlexEnd,
            gap: DIALOG_PAD,
            padding: DIALOG_PAD,
            border_radius: 8.0,
            background: theme::well(),
        }
    }
}

stylesheet! {
    pub AccountNames<()> {
        base(_t) {
            flex_direction: FlexDirection::Column,
            flex_grow: 1.0,
            flex_shrink: 1.0,
            flex_basis: ACCOUNT_NAMES_MIN,
            min_width: 0.0,
            gap: 2.0,
        }
    }
}

stylesheet! {
    pub AccountName<()> {
        base(_t) {
            font_size: 20.0,
            font_weight: FontWeight::Bold,
            color: col(theme::TEXT_STRONG),
        }
    }
}

stylesheet! {
    pub AccountHandle<()> {
        base(_t) {
            font_size: CHOICE_PX,
            color: col(theme::TEXT_MUTED),
        }
    }
}

stylesheet! {
    /// Somebody the user blocked, and the button that ends it.
    pub BlockedLine<()> {
        base(_t) {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            gap: CHOICE_PAD_Y,
            padding_vertical: 6.0,
        }
    }
}

stylesheet! {
    pub BlockedName<()> {
        base(_t) {
            flex_grow: 1.0,
            flex_shrink: 1.0,
            min_width: 0.0,
            font_size: CHOICE_PX,
            color: col(theme::TEXT_STRONG),
        }
    }
}

/// The buttons that say what goes for a permission in a channel.
const RULE_W: f32 = 36.0;
const RULE_H: f32 = 28.0;

stylesheet! {
    /// A permission, with those buttons at its end.
    pub RuleLine<()> {
        base(_t) {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            gap: DIALOG_PAD,
            padding_vertical: 4.0,
        }
    }
}

stylesheet! {
    pub RuleButtons<()> {
        base(_t) {
            flex_direction: FlexDirection::Row,
            flex_shrink: 0.0,
            gap: 2.0,
        }
    }
}

stylesheet! {
    pub RuleButton<()> {
        base(_t) {
            width: RULE_W,
            height: RULE_H,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            border_radius: 4.0,
            cursor: Cursor::Pointer,
            background: theme::well(),
        }
        variant fill {
            #[default]
            rest(_t) {}
            deny(_t) { background: col(theme::DANGER_STRONG) }
            as_server(_t) { background: col(theme::BUTTON_SECONDARY) }
            allow(_t) { background: col(theme::SUCCESS_STRONG) }
        }
        // For a thumb.
        variant tall {
            #[default]
            no(_t) {}
            yes(_t) { width: 40.0, height: 36.0 }
        }
        state hovered(_t) {
            opacity: 0.8,
        }
        state disabled(_t) {
            opacity: 0.5,
            cursor: Cursor::Default,
        }
        transitions {
            background: 120ms EaseOut,
        }
    }
}

stylesheet! {
    /// The box that shows what is picked, and opens the list to pick from.
    pub SelectBox<()> {
        base(_t) {
            min_height: 40.0,
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            gap: DIALOG_GAP,
            padding_horizontal: CHOICE_PAD_Y,
            border_radius: 6.0,
            cursor: Cursor::Pointer,
            user_select: UserSelect::None,
            background: col(theme::BG_INPUT),
        }
        state hovered(_t) {
            background: col(theme::BG_SELECTED),
        }
        transitions {
            background: 120ms EaseOut,
        }
    }
}

stylesheet! {
    pub SelectText<()> {
        base(_t) {
            flex_grow: 1.0,
            flex_shrink: 1.0,
            min_width: 0.0,
            max_lines: 1u32,
            font_size: CHOICE_PX,
            color: col(theme::TEXT_NORMAL),
        }
    }
}

stylesheet! {
    /// One line in the sidebar of a settings screen.
    pub NavLine<()> {
        base(_t) {
            height: 32.0,
            flex_direction: FlexDirection::Row,
            flex_shrink: 0.0,
            align_items: AlignItems::Center,
            padding_horizontal: CHOICE_PAD_Y,
            border_radius: 4.0,
            cursor: Cursor::Pointer,
            user_select: UserSelect::None,
        }
        variant fill {
            #[default]
            rest(_t) {}
            lit(_t) { background: col(theme::BG_HOVER) }
            chosen(_t) { background: col(theme::BG_SELECTED) }
        }
        // For a thumb.
        variant tall {
            #[default]
            no(_t) {}
            yes(_t) { height: 44.0 }
        }
    }
}

stylesheet! {
    pub NavName<()> {
        base(_t) {
            font_size: 15.0,
            font_weight: FontWeight::Medium,
            color: col(theme::TEXT_MUTED),
        }
        variant tone {
            #[default]
            rest(_t) {}
            lit(_t) { color: col(theme::TEXT_STRONG) }
            danger(_t) { color: col(theme::DANGER) }
        }
    }
}

/// The bar over the friends page.
const PAGE_BAR_H: f32 = 48.0;
const PAGE_BAR_PAD: f32 = 16.0;
const PAGE_BAR_GAP: f32 = 12.0;
const PAGE_BAR_WRAP_GAP: f32 = 8.0;
const PAGE_TITLE_PX: f32 = 16.0;
const TAB_PAD_X: f32 = 10.0;
const TAB_PX: f32 = 15.0;
/// The room left and right of the list.
const LIST_EDGE: f32 = 20.0;
const LIST_GAP: f32 = 16.0;
const LIST_HEADING_PX: f32 = 12.0;
const LINE_PAD_X: f32 = 10.0;
const LINE_GAP: f32 = 12.0;
const LINE_NAME_PX: f32 = 15.0;
const LINE_SMALL_PX: f32 = 13.0;
const FACE_PX: f32 = 32.0;

stylesheet! {
    pub FriendsPane<()> {
        base(_t) {
            flex_grow: 1.0,
            flex_direction: FlexDirection::Column,
            overflow: Overflow::Hidden,
            background: col(theme::BG_PRIMARY),
        }
    }
}

stylesheet! {
    /// The tabs go under the title where the page is too narrow for both.
    pub FriendsBar<()> {
        base(_t) {
            min_height: PAGE_BAR_H,
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            flex_shrink: 0.0,
            align_items: AlignItems::Center,
            column_gap: PAGE_BAR_GAP,
            row_gap: PAGE_BAR_WRAP_GAP,
            padding_horizontal: PAGE_BAR_PAD,
            padding_vertical: PAGE_BAR_WRAP_GAP,
            border_bottom_width: 1.0,
            border_bottom_color: col(theme::BG_TERTIARY),
        }
    }
}

stylesheet! {
    pub FriendsTitle<()> {
        base(_t) {
            font_size: PAGE_TITLE_PX,
            font_weight: FontWeight::SemiBold,
            color: col(theme::TEXT_STRONG),
        }
    }
}

stylesheet! {
    pub FriendsDivider<()> {
        base(_t) {
            width: 1.0,
            height: 24.0,
            background: col(theme::DIVIDER),
        }
    }
}

stylesheet! {
    /// One tab of the friends page.
    pub FriendsTabBox<()> {
        base(_t) {
            height: 28.0,
            flex_direction: FlexDirection::Row,
            flex_shrink: 0.0,
            align_items: AlignItems::Center,
            gap: 6.0,
            padding_horizontal: TAB_PAD_X,
            border_radius: 4.0,
            cursor: Cursor::Pointer,
            user_select: UserSelect::None,
        }
        variant fill {
            #[default]
            rest(_t) {}
            lit(_t) { background: col(theme::BG_HOVER) }
            open(_t) { background: col(theme::BG_SELECTED) }
            add(_t) { background: col(theme::SUCCESS_STRONG) }
            add_lit(_t) { background: col(theme::SUCCESS_STRONG), opacity: 0.88 }
        }
        transitions {
            background: 120ms EaseOut,
            opacity: 120ms EaseOut,
        }
    }
}

stylesheet! {
    pub FriendsTabText<()> {
        base(_t) {
            font_size: TAB_PX,
            font_weight: FontWeight::Medium,
            color: col(theme::INTERACTIVE),
        }
        variant tone {
            #[default]
            rest(_t) {}
            bright(_t) { color: col(theme::TEXT_STRONG) }
            green(_t) { color: col(theme::SUCCESS) }
            on_fill(_t) { color: col(theme::TEXT_ON_ACCENT) }
        }
    }
}

stylesheet! {
    pub FriendsBody<()> {
        base(_t) {
            flex_grow: 1.0,
            min_height: 0.0,
            flex_direction: FlexDirection::Column,
            overflow: Overflow::Hidden,
            padding_top: LIST_GAP,
        }
    }
}

stylesheet! {
    pub FriendsSearch<()> {
        base(_t) {
            flex_shrink: 0.0,
            padding_horizontal: LIST_EDGE + LINE_PAD_X,
        }
    }
}

stylesheet! {
    pub FriendsListBox<()> {
        base(_t) {
            flex_grow: 1.0,
            flex_shrink: 1.0,
            min_height: 0.0,
            flex_direction: FlexDirection::Column,
        }
    }
}

stylesheet! {
    pub FriendsHeading<()> {
        base(_t) {
            flex_shrink: 0.0,
            margin_top: LIST_GAP,
            margin_bottom: 8.0,
            margin_horizontal: LIST_EDGE + LINE_PAD_X,
            font_size: LIST_HEADING_PX,
            font_weight: FontWeight::SemiBold,
            text_transform: TextTransform::Uppercase,
            color: col(theme::TEXT_MUTED),
        }
    }
}

stylesheet! {
    pub FriendsScroll<()> {
        base(_t) {
            flex_grow: 1.0,
            flex_shrink: 1.0,
            min_height: 0.0,
            padding_horizontal: LIST_EDGE,
            padding_bottom: LIST_GAP,
        }
    }
}

stylesheet! {
    /// One of a server's own emoji or stickers on its settings page. The
    /// buttons go under the name where the row is too narrow for both.
    pub ExpressionLine<()> {
        base(_t) {
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::FlexEnd,
            column_gap: DIALOG_PAD,
            row_gap: DIALOG_GAP,
            padding_vertical: DIALOG_GAP,
            padding_horizontal: LINE_PAD_X,
        }
    }
}

stylesheet! {
    pub ExpressionName<()> {
        base(_t) {
            flex_direction: FlexDirection::Column,
            flex_grow: 1.0,
            flex_shrink: 1.0,
            flex_basis: FORM_NOTE_MIN,
            min_width: 0.0,
            gap: 4.0,
        }
    }
}

stylesheet! {
    /// The line over each row of the friends page.
    pub FriendRule<()> {
        base(_t) {
            height: 1.0,
            margin_horizontal: LINE_PAD_X,
            background: col(theme::DIVIDER),
        }
    }
}

stylesheet! {
    /// Somebody's row on the friends page, and among the members in the
    /// settings of a server.
    pub FriendLineBox<()> {
        base(_t) {
            min_height: 58.0,
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            gap: LINE_GAP,
            padding_horizontal: LINE_PAD_X,
            padding_vertical: 8.0,
            border_radius: 8.0,
            cursor: Cursor::Pointer,
            user_select: UserSelect::None,
        }
        state hovered(_t) {
            background: col(theme::BG_HOVER),
        }
    }
}

stylesheet! {
    /// The picture at the start of somebody's row, and the dot on it.
    pub RowFace<()> {
        base(_t) {
            position: Position::Relative,
            width: FACE_PX,
            height: FACE_PX,
            flex_shrink: 0.0,
        }
    }
}

stylesheet! {
    pub FriendTexts<()> {
        base(_t) {
            flex_direction: FlexDirection::Column,
            flex_grow: 1.0,
            flex_basis: 0.0,
            min_width: 0.0,
        }
    }
}

stylesheet! {
    pub FriendNameLine<()> {
        base(_t) {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            gap: 6.0,
        }
    }
}

stylesheet! {
    pub FriendName<()> {
        base(_t) {
            flex_shrink: 1.0,
            min_width: 0.0,
            max_lines: 1u32,
            font_size: LINE_NAME_PX,
            font_weight: FontWeight::SemiBold,
            color: col(theme::TEXT_STRONG),
        }
    }
}

stylesheet! {
    pub FriendHandle<()> {
        base(_t) {
            flex_shrink: 0.0,
            font_size: LINE_SMALL_PX,
            color: col(theme::TEXT_MUTED),
        }
    }
}

stylesheet! {
    pub FriendStatus<()> {
        base(_t) {
            max_lines: 1u32,
            font_size: LINE_SMALL_PX,
            color: col(theme::TEXT_MUTED),
        }
    }
}

stylesheet! {
    /// The buttons at the end of a row, faint while the last press is on its
    /// way.
    pub RowActions<()> {
        base(_t) {
            flex_direction: FlexDirection::Row,
            flex_shrink: 0.0,
            gap: 10.0,
        }
        variant ready {
            #[default]
            on(_t) {}
            off(_t) { opacity: 0.5 }
        }
    }
}

/// What a member's names and their roles each need to stand side by side.
const MEMBER_NAMES_MIN: f32 = 200.0;
const MEMBER_ROLES_MIN: f32 = 200.0;

stylesheet! {
    /// What the settings of a server show of a member: who they are, and their
    /// roles beside it, or under it where there is no room.
    pub MemberParts<()> {
        base(_t) {
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            align_items: AlignItems::Center,
            flex_grow: 1.0,
            flex_basis: 0.0,
            min_width: 0.0,
            column_gap: LINE_GAP,
            row_gap: 6.0,
        }
    }
}

stylesheet! {
    pub MemberNames<()> {
        base(_t) {
            flex_direction: FlexDirection::Column,
            flex_grow: 1.0,
            flex_basis: MEMBER_NAMES_MIN,
            min_width: 0.0,
        }
    }
}

stylesheet! {
    pub MemberRoles<()> {
        base(_t) {
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            flex_grow: 1.0,
            flex_basis: MEMBER_ROLES_MIN,
            min_width: 0.0,
            gap: 4.0,
        }
    }
}

stylesheet! {
    /// A role that somebody holds.
    pub RoleChipBox<()> {
        base(_t) {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            max_width: Length::pct(100.0),
            height: 22.0,
            gap: 5.0,
            padding_left: 6.0,
            padding_right: 8.0,
            border_radius: 4.0,
            background: theme::well(),
        }
    }
}

stylesheet! {
    pub RoleChipName<()> {
        base(_t) {
            flex_shrink: 1.0,
            min_width: 0.0,
            max_lines: 1u32,
            font_size: 12.0,
            color: col(theme::TEXT_NORMAL),
        }
        variant tone {
            #[default]
            rest(_t) {}
            faint(_t) { color: col(theme::TEXT_MUTED) }
        }
    }
}

stylesheet! {
    /// A role that can be given and taken.
    pub RoleSwitchBox<()> {
        base(_t) {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            max_width: Length::pct(100.0),
            height: 24.0,
            gap: 5.0,
            padding_horizontal: 6.0,
            border_radius: 4.0,
            border_width: 1.0,
            border_color: col(theme::DIVIDER),
            cursor: Cursor::Pointer,
            user_select: UserSelect::None,
        }
        variant held {
            #[default]
            no(_t) {}
            yes(_t) { background: theme::well() }
        }
        variant tall {
            #[default]
            no(_t) {}
            yes(_t) {
                height: 34.0,
                padding_horizontal: 10.0,
            }
        }
        state hovered(_t) {
            background: col(theme::BG_HOVER),
        }
        transitions {
            background: 120ms EaseOut,
        }
    }
}

stylesheet! {
    /// A label on a profile card with a button at its right, in the middle of
    /// the label's own height (it has more room above it than below).
    pub CardHeading<()> {
        base(_t) {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::FlexEnd,
            justify_content: JustifyContent::SpaceBetween,
        }
    }
}

stylesheet! {
    /// The roles on a profile card.
    pub CardRoles<()> {
        base(_t) {
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            align_items: AlignItems::Center,
            gap: 4.0,
        }
    }
}

/// The room beside the member list's rows, and in them.
const MEMBER_EDGE: f32 = 8.0;
const MEMBER_PAD: f32 = 8.0;
const MEMBER_HEADING_ROOM: f32 = 20.0;

stylesheet! {
    pub MemberScroll<()> {
        base(_t) {
            flex_grow: 1.0,
            flex_shrink: 1.0,
            min_height: 0.0,
            padding_bottom: MEMBER_EDGE,
        }
    }
}

stylesheet! {
    pub MemberHeading<()> {
        base(_t) {
            flex_shrink: 0.0,
            max_lines: 1u32,
            padding_top: MEMBER_HEADING_ROOM,
            padding_bottom: 4.0,
            padding_horizontal: MEMBER_EDGE + MEMBER_PAD,
            font_size: LIST_HEADING_PX,
            font_weight: FontWeight::SemiBold,
            color: col(theme::TEXT_MUTED),
        }
    }
}

stylesheet! {
    /// Somebody in the member list. The row of somebody who is not there is
    /// faint until the pointer or their own popup is on it.
    pub MemberRow<()> {
        base(_t) {
            height: 42.0,
            flex_direction: FlexDirection::Row,
            flex_shrink: 0.0,
            align_items: AlignItems::Center,
            gap: LINE_GAP,
            margin_horizontal: MEMBER_EDGE,
            margin_bottom: 2.0,
            padding_horizontal: MEMBER_PAD,
            border_radius: 6.0,
            cursor: Cursor::Pointer,
            user_select: UserSelect::None,
        }
        variant away {
            #[default]
            no(_t) {}
            yes(_t) { opacity: 0.5 }
        }
        // Applied after `away`, so a lit row is never faint.
        variant fill {
            #[default]
            rest(_t) {}
            lit(_t) { background: col(theme::BG_HOVER), opacity: 1.0 }
            open(_t) { background: col(theme::BG_SELECTED), opacity: 1.0 }
        }
        transitions {
            background: 120ms EaseOut,
        }
    }
}

stylesheet! {
    /// The people of a group conversation, and under them the way out of it.
    pub GroupPeople<()> {
        base(_t) {
            width: 240.0,
            flex_direction: FlexDirection::Column,
            flex_shrink: 0.0,
            border_left_width: 1.0,
            border_left_color: col(theme::BG_TERTIARY),
            background: col(theme::BG_SECONDARY),
        }
    }
}

stylesheet! {
    pub GroupWayOut<()> {
        base(_t) {
            flex_shrink: 0.0,
            padding: MEMBER_EDGE,
        }
    }
}

stylesheet! {
    /// After the user's own name in the member list.
    pub MemberYou<()> {
        base(_t) {
            flex_shrink: 0.0,
            font_size: LINE_SMALL_PX,
            color: col(theme::TEXT_MUTED),
        }
    }
}

/// The size of the picture at the start of a line to pick, and the space
/// between what stands in the line.
pub const PICK_FACE_PX: f32 = 24.0;
const PICK_GAP: f32 = 8.0;

/// The ends of a search field: its text starts further in than the cross at the
/// other end stands.
const SEARCH_PAD: f32 = 10.0;
const SEARCH_END: f32 = 6.0;

stylesheet! {
    /// The field over a list that says what to look for.
    pub SearchBox<()> {
        base(_t) {
            height: 36.0,
            flex_direction: FlexDirection::Row,
            flex_shrink: 0.0,
            align_items: AlignItems::Center,
            gap: 8.0,
            padding_left: SEARCH_PAD,
            padding_right: SEARCH_END,
            border_width: 1.0,
            border_color: col(theme::DIVIDER),
            border_radius: 4.0,
            background: theme::well(),
        }
    }
}

stylesheet! {
    /// The magnifier has the room of the cross that takes its place.
    pub SearchGlyph<()> {
        base(_t) {
            width: 24.0,
            height: 24.0,
            flex_shrink: 0.0,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
        }
    }
}

/// The card of a picker: the space around its search field, and from its edge
/// to what there is to pick.
pub const PICKER_PAD_PX: f32 = 12.0;
pub const PICKER_EDGE_PX: f32 = 8.0;
/// The height of the title of a section.
pub const PICKER_TITLE_PX: f32 = 32.0;
const PICKER_TITLE_TEXT_PX: f32 = 12.0;
const PICKER_FOOT_PX: f32 = 48.0;

stylesheet! {
    pub PickerSearch<()> {
        base(_t) {
            flex_shrink: 0.0,
            padding: PICKER_PAD_PX,
        }
    }
}

stylesheet! {
    pub PickerBody<()> {
        base(_t) {
            flex_grow: 1.0,
            flex_basis: 0.0,
            min_height: 0.0,
            flex_direction: FlexDirection::Row,
        }
    }
}

stylesheet! {
    pub PickerTitleBox<()> {
        base(_t) {
            height: PICKER_TITLE_PX,
            flex_shrink: 0.0,
            justify_content: JustifyContent::Center,
            padding_horizontal: PICKER_PAD_PX,
            background: col(theme::BG_SECONDARY),
        }
    }
}

stylesheet! {
    pub PickerTitleText<()> {
        base(_t) {
            font_size: PICKER_TITLE_TEXT_PX,
            font_weight: FontWeight::Bold,
            text_transform: TextTransform::Uppercase,
            color: col(theme::TEXT_MUTED),
            max_lines: 1u32,
        }
    }
}

stylesheet! {
    /// The line under what there is to pick: what the pointer is on.
    pub PickerFoot<()> {
        base(_t) {
            height: PICKER_FOOT_PX,
            flex_direction: FlexDirection::Row,
            flex_shrink: 0.0,
            align_items: AlignItems::Center,
            gap: PICK_GAP,
            padding_horizontal: PICKER_PAD_PX,
            background: col(theme::BG_USER_PANEL),
        }
    }
}

stylesheet! {
    pub PickerFootFace<()> {
        base(_t) { flex_shrink: 0.0 }
    }
}

stylesheet! {
    pub PickerFootName<()> {
        base(_t) {
            flex_shrink: 1.0,
            min_width: 0.0,
            font_size: 15.0,
            font_weight: FontWeight::SemiBold,
            color: col(theme::TEXT_STRONG),
            max_lines: 1u32,
        }
    }
}

/// The column with the buttons of the emoji picker's sections, and the box of
/// one emoji.
pub const EMOJI_RAIL_PX: f32 = 48.0;
pub const EMOJI_CELL_PX: f32 = 40.0;

stylesheet! {
    pub EmojiRail<()> {
        base(_t) {
            width: EMOJI_RAIL_PX,
            flex_shrink: 0.0,
            align_items: AlignItems::Center,
            gap: 2.0,
            padding_top: 2.0,
            background: theme::well(),
        }
    }
}

stylesheet! {
    pub EmojiPane<()> {
        base(_t) {
            flex_grow: 1.0,
            flex_basis: 0.0,
            min_width: 0.0,
        }
    }
}

stylesheet! {
    pub EmojiLines<()> {
        base(_t) {
            position: Position::Relative,
            flex_grow: 1.0,
            flex_basis: 0.0,
            min_height: 0.0,
        }
    }
}

stylesheet! {
    /// The title of the section in view, over the list but not its scrollbar.
    pub EmojiPinned<()> {
        base(_t) {
            position: Position::Absolute,
            top: 0.0,
            left: 0.0,
            right: 10.0,
        }
    }
}

stylesheet! {
    pub EmojiCellBox<()> {
        base(_t) {
            width: EMOJI_CELL_PX,
            height: EMOJI_CELL_PX,
            flex_shrink: 0.0,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            border_radius: 4.0,
            cursor: Cursor::Pointer,
            user_select: UserSelect::None,
        }
        variant marked {
            #[default]
            no(_t) {}
            yes(_t) { background: col(theme::BG_SELECTED) }
        }
        state hovered(_t) { background: col(theme::BG_SELECTED) }
        state pressed(_t) { transform: vec![Transform::Scale(0.9)] }
    }
}

/// Between two GIFs, and the ring around the one under the pointer.
pub const GIF_GAP_PX: f32 = 8.0;
const GIF_RING_PX: f32 = 2.0;
const GIF_CREDIT_TEXT_PX: f32 = 11.0;

stylesheet! {
    pub GifList<()> {
        base(_t) {
            flex_shrink: 0.0,
            gap: GIF_GAP_PX,
            padding_horizontal: PICKER_PAD_PX,
            padding_bottom: PICKER_PAD_PX,
        }
    }
}

stylesheet! {
    pub GifColumns<()> {
        base(_t) {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::FlexStart,
            gap: GIF_GAP_PX,
        }
    }
}

stylesheet! {
    pub GifColumn<()> {
        base(_t) {
            flex_grow: 1.0,
            flex_basis: 0.0,
            min_width: 0.0,
            gap: GIF_GAP_PX,
        }
    }
}

stylesheet! {
    /// A GIF, grey until its picture is there. The ring has the colour of the
    /// card until the pointer is over it.
    pub GifTileBox<()> {
        base(_t) {
            position: Position::Absolute,
            left: 0.0,
            top: 0.0,
            width: Length::pct(100.0),
            height: Length::pct(100.0),
            overflow: Overflow::Hidden,
            border_width: GIF_RING_PX,
            border_color: col(theme::BG_SECONDARY),
            border_radius: 6.0,
            background: col(theme::BG_SELECTED),
            cursor: Cursor::Pointer,
            user_select: UserSelect::None,
        }
        state hovered(_t) { border_color: col(theme::ACCENT) }
        state pressed(_t) { transform: vec![Transform::Scale(0.97)] }
    }
}

stylesheet! {
    pub GifTilePicture<()> {
        base(_t) {
            width: Length::pct(100.0),
            height: Length::pct(100.0),
            object_fit: ObjectFit::Cover,
        }
    }
}

stylesheet! {
    pub GifCredit<()> {
        base(_t) {
            height: 28.0,
            flex_shrink: 0.0,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            background: col(theme::BG_USER_PANEL),
        }
    }
}

stylesheet! {
    pub GifCreditText<()> {
        base(_t) {
            font_size: GIF_CREDIT_TEXT_PX,
            color: col(theme::TEXT_MUTED),
        }
    }
}

/// The size of a sticker in the picker.
pub const STICKER_FACE_PX: f32 = 80.0;

stylesheet! {
    /// The stickers of one server, under its name.
    pub StickerGroup<()> {
        base(_t) {
            flex_shrink: 0.0,
            padding_bottom: PICKER_EDGE_PX,
        }
    }
}

stylesheet! {
    pub StickerGrid<()> {
        base(_t) {
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            gap: 4.0,
            padding_horizontal: PICKER_EDGE_PX,
        }
    }
}

stylesheet! {
    pub StickerTileBox<()> {
        base(_t) {
            flex_shrink: 0.0,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            padding: 6.0,
            border_radius: 6.0,
            cursor: Cursor::Pointer,
            user_select: UserSelect::None,
        }
        variant marked {
            #[default]
            no(_t) {}
            yes(_t) { background: col(theme::BG_SELECTED) }
        }
        state hovered(_t) { background: col(theme::BG_SELECTED) }
        state pressed(_t) { transform: vec![Transform::Scale(0.97)] }
    }
}

stylesheet! {
    /// One line of a list to pick from.
    pub PickLine<()> {
        base(_t) {
            height: 36.0,
            flex_direction: FlexDirection::Row,
            flex_shrink: 0.0,
            align_items: AlignItems::Center,
            gap: PICK_GAP,
            padding_horizontal: PICK_GAP,
            border_radius: 4.0,
            cursor: Cursor::Pointer,
            user_select: UserSelect::None,
        }
        variant fill {
            #[default]
            rest(_t) {}
            lit(_t) { background: col(theme::BG_HOVER) }
            marked(_t) { background: col(theme::BG_SELECTED) }
        }
        // For a thumb.
        variant tall {
            #[default]
            no(_t) {}
            yes(_t) { height: 44.0 }
        }
        state pressed(_t) {
            background: col(theme::BG_SELECTED),
        }
    }
}

stylesheet! {
    /// What a [`PickLine`] is called. A long name ends in "…".
    pub PickName<()> {
        base(_t) {
            flex_grow: 1.0,
            flex_shrink: 1.0,
            min_width: 0.0,
            max_lines: 1u32,
            font_size: 14.0,
            font_weight: FontWeight::Medium,
            color: col(theme::TEXT_STRONG),
        }
    }
}

stylesheet! {
    /// The small print at the end of a [`PickLine`].
    pub PickNote<()> {
        base(_t) {
            max_lines: 1u32,
            font_size: 13.0,
            color: col(theme::TEXT_MUTED),
        }
    }
}

stylesheet! {
    /// The round sign of a [`PickLine`] that is about nobody in particular.
    pub PickSign<()> {
        base(_t) {
            width: PICK_FACE_PX,
            height: PICK_FACE_PX,
            flex_shrink: 0.0,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            border_radius: PICK_FACE_PX / 2.0,
            background: theme::well(),
        }
    }
}

stylesheet! {
    /// A list to tick lines of, which scrolls inside its dialog.
    pub TickScroll<()> {
        base(_t) {
            flex_shrink: 0.0,
            max_height: 320.0,
        }
    }
}

stylesheet! {
    /// A line that can be ticked.
    pub TickLine<()> {
        base(_t) {
            height: 48.0,
            flex_direction: FlexDirection::Row,
            flex_shrink: 0.0,
            align_items: AlignItems::Center,
            gap: ENTRY_GAP,
            padding_horizontal: PICK_GAP,
            border_radius: 4.0,
            cursor: Cursor::Pointer,
            user_select: UserSelect::None,
        }
        state hovered(_t) {
            background: col(theme::BG_HOVER),
        }
        state pressed(_t) {
            background: col(theme::BG_SELECTED),
        }
        state disabled(_t) {
            opacity: 0.5,
            cursor: Cursor::Default,
        }
    }
}

stylesheet! {
    /// The box at the end of a [`TickLine`].
    pub TickBox<()> {
        base(_t) {
            width: 22.0,
            height: 22.0,
            flex_shrink: 0.0,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            border_radius: 6.0,
            border_width: 1.0,
            border_color: col(theme::TEXT_FAINT),
        }
        variant on {
            #[default]
            no(_t) {}
            yes(_t) {
                background: col(theme::ACCENT),
                border_color: col(theme::ACCENT),
            }
        }
    }
}

stylesheet! {
    /// A message box with all that belongs to it, in line with the messages
    /// over it.
    pub MessageArea<()> {
        base(_t) {
            position: Position::Relative,
            flex_direction: FlexDirection::Column,
            flex_shrink: 0.0,
            margin_horizontal: ROW_PAD,
        }
        // On a phone the width is for the text.
        variant narrow {
            #[default]
            no(_t) {}
            yes(_t) { margin_horizontal: 8.0 }
        }
    }
}

stylesheet! {
    /// What a message is written in, as one surface: what it answers, the files
    /// that go with it, and the line with the field.
    pub MessageBox<()> {
        base(_t) {
            // Holds the cover for those who may not write.
            position: Position::Relative,
            flex_direction: FlexDirection::Column,
            flex_shrink: 0.0,
            margin_bottom: 8.0,
            border_radius: 8.0,
            background: col(theme::BG_INPUT),
        }
    }
}

/// The height of a message box's field while it holds one line of text.
pub const MESSAGE_FIELD_PX: f32 = 40.0;
/// The space around a message box's line, and between what stands in it.
const MESSAGE_LINE_PAD: f32 = 4.0;
const MESSAGE_LINE_GAP: f32 = 8.0;

stylesheet! {
    /// The field with the buttons beside it. While it holds one line of text,
    /// its top lines up with the user panel's.
    pub MessageLine<()> {
        base(_t) {
            min_height: MESSAGE_FIELD_PX + 2.0 * MESSAGE_LINE_PAD,
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::FlexStart,
            gap: MESSAGE_LINE_GAP,
            padding: MESSAGE_LINE_PAD,
        }
    }
}

stylesheet! {
    /// Buttons beside the field. They stay at its first line while it grows.
    pub MessageButtons<()> {
        base(_t) {
            height: MESSAGE_FIELD_PX,
            flex_direction: FlexDirection::Row,
            flex_shrink: 0.0,
            align_items: AlignItems::Center,
            gap: MESSAGE_LINE_GAP,
        }
    }
}

/// The space over and under the line that names what is answered, and between
/// its parts; and the size of its text.
const REPLY_PAD_Y: f32 = 6.0;
const REPLY_GAP: f32 = 4.0;
const REPLY_PX: f32 = 13.0;

stylesheet! {
    /// The top of a message box while its message answers another one.
    pub ReplyStrip<()> {
        base(_t) {
            flex_direction: FlexDirection::Row,
            flex_shrink: 0.0,
            align_items: AlignItems::Center,
            gap: REPLY_GAP,
            padding_left: ROW_PAD,
            padding_right: REPLY_PAD_Y,
            padding_vertical: REPLY_PAD_Y,
            border_top_left_radius: 8.0,
            border_top_right_radius: 8.0,
            background: col(theme::BG_SECONDARY),
        }
    }
}

stylesheet! {
    /// "Replying to", whom, and the start of what they wrote, on one line.
    pub ReplyText<()> {
        base(_t) {
            font_size: REPLY_PX,
            max_lines: 1u32,
            color: col(theme::TEXT_MUTED),
        }
        variant part {
            #[default]
            lead(_t) { flex_shrink: 0.0 }
            name(_t) {
                flex_shrink: 0.0,
                max_width: Length::pct(50.0),
                font_weight: FontWeight::SemiBold,
                color: col(theme::TEXT_NORMAL),
            }
            snippet(_t) {
                flex_grow: 1.0,
                flex_shrink: 1.0,
                min_width: 0.0,
            }
        }
    }
}

stylesheet! {
    /// Where the list of completions stands: right over the message box and
    /// whatever is attached to it.
    pub CompletionAnchor<()> {
        base(_t) {
            position: Position::Relative,
            height: 0.0,
            flex_shrink: 0.0,
            // Over the marks that float on the messages.
            z_index: 10,
        }
    }
}

stylesheet! {
    pub CompletionPanel<()> {
        base(_t) {
            position: Position::Absolute,
            left: 0.0,
            right: 0.0,
            bottom: PICK_GAP,
            flex_direction: FlexDirection::Column,
            padding: PICK_GAP,
            border_radius: 8.0,
            background: col(theme::BG_SECONDARY),
            shadow: Shadow { x: 0.0, y: 2.0, blur: 12.0, color: col(theme::SHADOW) },
        }
    }
}

stylesheet! {
    /// The line over the completions: what they are, and for which word.
    pub CompletionHeading<()> {
        base(_t) {
            padding_horizontal: PICK_GAP,
            padding_top: 2.0,
            padding_bottom: 6.0,
            font_size: LIST_HEADING_PX,
            font_weight: FontWeight::SemiBold,
            color: col(theme::TEXT_MUTED),
        }
    }
}

/// How far the fill of a [`DmNameButton`] reaches past the name.
const DM_NAME_PAD: f32 = 8.0;
const DM_NAME_GAP: f32 = 8.0;

stylesheet! {
    /// The name over a direct conversation, in one line.
    pub DmName<()> {
        base(_t) {
            min_width: 0.0,
            max_lines: 1u32,
            font_size: LINE_NAME_PX,
            font_weight: FontWeight::SemiBold,
            color: col(theme::TEXT_STRONG),
        }
    }
}

/// The bar over the channels ends where the one over the chat does
/// (`app::messages`).
const SERVER_BAR_H: f32 = 49.0;

stylesheet! {
    /// The bar over a direct conversation, as tall as the one over a channel.
    pub DirectBar<()> {
        base(_t) {
            min_height: SERVER_BAR_H,
            flex_direction: FlexDirection::Row,
            flex_shrink: 0.0,
            align_items: AlignItems::Center,
            gap: LINE_GAP,
            padding_horizontal: ROW_PAD,
            border_bottom_width: 1.0,
            border_bottom_color: col(theme::BG_TERTIARY),
        }
    }
}

stylesheet! {
    /// The bar with the open server's name, all of which opens the server's
    /// menu.
    pub ServerBar<()> {
        base(_t) {
            height: SERVER_BAR_H,
            flex_direction: FlexDirection::Row,
            flex_shrink: 0.0,
            align_items: AlignItems::Center,
            gap: LINE_GAP,
            padding_horizontal: ROW_PAD,
            border_bottom_width: 1.0,
            border_bottom_color: col(theme::BG_TERTIARY),
            cursor: Cursor::Pointer,
            user_select: UserSelect::None,
        }
        // Its menu is open.
        variant open {
            #[default]
            no(_t) {}
            yes(_t) { background: col(theme::BG_HOVER) }
        }
        state hovered(_t) { background: col(theme::BG_HOVER) }
        state pressed(_t) { background: col(theme::BG_SELECTED) }
        transitions {
            background: 120ms EaseOut,
        }
    }
}

stylesheet! {
    /// The server's name, in one line; the arrow stands at the bar's end.
    pub ServerName<()> {
        base(_t) {
            flex_grow: 1.0,
            min_width: 0.0,
            max_lines: 1u32,
            font_size: LINE_NAME_PX,
            font_weight: FontWeight::SemiBold,
            color: col(theme::TEXT_STRONG),
        }
    }
}

stylesheet! {
    /// Phones: what looks like a search field under the server's name.
    pub PhoneSearchBox<()> {
        base(_t) {
            height: 38.0,
            flex_direction: FlexDirection::Row,
            flex_shrink: 0.0,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            gap: DM_NAME_GAP,
            margin_top: SEARCH_PAD,
            margin_horizontal: SEARCH_PAD,
            border_radius: 8.0,
            background: theme::well(),
            cursor: Cursor::Pointer,
            user_select: UserSelect::None,
        }
        state pressed(_t) { opacity: 0.8 }
    }
}

stylesheet! {
    pub PhoneSearchText<()> {
        base(_t) {
            font_size: LINE_NAME_PX,
            color: col(theme::TEXT_MUTED),
        }
    }
}

stylesheet! {
    /// Around the picture and the [`DmName`] of a conversation, which answer a
    /// press. The picture stays in line with the messages under it.
    pub DmNameButton<()> {
        base(_t) {
            min_width: 0.0,
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            gap: DM_NAME_GAP,
            margin_left: -DM_NAME_PAD,
            padding_horizontal: DM_NAME_PAD,
            padding_vertical: 4.0,
            border_radius: 4.0,
            cursor: Cursor::Pointer,
            user_select: UserSelect::None,
        }
        state hovered(_t) { background: col(theme::BG_HOVER) }
        state pressed(_t) { background: col(theme::BG_SELECTED) }
        transitions {
            background: 120ms EaseOut,
        }
    }
}

const ENTRY_GAP: f32 = 12.0;

stylesheet! {
    /// A row of the home list: "Friends", and below it every direct
    /// conversation.
    pub HomeRow<()> {
        base(_t) {
            height: 42.0,
            flex_direction: FlexDirection::Row,
            flex_shrink: 0.0,
            align_items: AlignItems::Center,
            gap: ENTRY_GAP,
            margin_horizontal: 8.0,
            margin_bottom: 2.0,
            padding_horizontal: ENTRY_GAP,
            border_radius: 6.0,
            cursor: Cursor::Pointer,
            user_select: UserSelect::None,
        }
        variant fill {
            #[default]
            rest(_t) {}
            lit(_t) { background: col(theme::BG_HOVER) }
            open(_t) { background: col(theme::BG_SELECTED) }
        }
        // For a thumb.
        variant tall {
            #[default]
            no(_t) {}
            yes(_t) { height: 54.0 }
        }
        state pressed(_t) {
            background: col(theme::BG_SELECTED),
        }
        transitions {
            background: 120ms EaseOut,
        }
    }
}

stylesheet! {
    /// What a [`HomeRow`] is called. A long name ends in "…".
    pub HomeRowName<()> {
        base(_t) {
            min_width: 0.0,
            max_lines: 1u32,
            font_size: LINE_NAME_PX,
            font_weight: FontWeight::Medium,
            color: col(theme::TEXT_MUTED),
        }
        variant tone {
            #[default]
            rest(_t) {}
            bright(_t) { color: col(theme::TEXT_STRONG) }
        }
        transitions {
            color: 120ms EaseOut,
        }
    }
}

stylesheet! {
    /// The text of a [`HomeRow`]: its name, and what is below that.
    pub HomeRowTexts<()> {
        base(_t) {
            flex_direction: FlexDirection::Column,
            flex_grow: 1.0,
            flex_shrink: 1.0,
            min_width: 0.0,
        }
    }
}

stylesheet! {
    pub AddFriendForm<()> {
        base(_t) {
            flex_direction: FlexDirection::Column,
            gap: 8.0,
            padding: LIST_EDGE + LINE_PAD_X,
        }
    }
}

stylesheet! {
    pub AddFriendTitle<()> {
        base(_t) {
            font_size: PAGE_TITLE_PX,
            font_weight: FontWeight::Bold,
            text_transform: TextTransform::Uppercase,
            color: col(theme::TEXT_STRONG),
        }
    }
}

stylesheet! {
    /// What the form says, and what came of the last request.
    pub AddFriendLine<()> {
        base(_t) {
            font_size: ADD_LINE_PX,
            color: col(theme::TEXT_MUTED),
        }
        variant tone {
            #[default]
            plain(_t) {}
            good(_t) { color: col(theme::SUCCESS) }
            bad(_t) { color: col(theme::DANGER) }
        }
    }
}

const ADD_LINE_PX: f32 = 14.0;

stylesheet! {
    /// The field with its button in it. Its edge says how the last request
    /// went.
    pub AddFriendBox<()> {
        base(_t) {
            min_height: 48.0,
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            gap: LINE_PAD_X,
            margin_top: 8.0,
            padding_left: LINE_GAP,
            padding_right: LINE_PAD_X,
            border_width: 1.0,
            border_color: col(theme::DIVIDER),
            border_radius: 8.0,
            background: theme::well(),
        }
        variant mood {
            #[default]
            plain(_t) {}
            good(_t) { border_color: col(theme::SUCCESS) }
            bad(_t) { border_color: col(theme::DANGER) }
        }
        transitions {
            border_color: 120ms EaseOut,
        }
    }
}

stylesheet! {
    /// What a profile card says. It scrolls in a window too low for the card.
    pub CardScroll<()> {
        base(_t) {
            flex_shrink: 1.0,
            min_height: 0.0,
        }
    }
}

/// How wide a profile card is.
pub const CARD_PX: f32 = 300.0;

stylesheet! {
    pub CardBody<()> {
        base(_t) {
            flex_direction: FlexDirection::Column,
            padding_top: 8.0,
            padding_bottom: CARD_PAD,
            padding_horizontal: CARD_PAD,
        }
    }
}

stylesheet! {
    pub CardName<()> {
        base(_t) {
            font_size: 20.0,
            font_weight: FontWeight::Bold,
            color: col(theme::TEXT_STRONG),
        }
    }
}

stylesheet! {
    pub CardHandle<()> {
        base(_t) {
            font_size: 14.0,
            color: col(theme::TEXT_MUTED),
        }
    }
}

stylesheet! {
    /// The title of a part of a card, like its roles.
    pub CardLabel<()> {
        base(_t) {
            margin_top: 12.0,
            margin_bottom: 4.0,
            font_size: 12.0,
            font_weight: FontWeight::Bold,
            text_transform: TextTransform::Uppercase,
            color: col(theme::TEXT_STRONG),
        }
    }
}

stylesheet! {
    pub CardText<()> {
        base(_t) {
            font_size: 14.0,
            color: col(theme::TEXT_NORMAL),
        }
    }
}

stylesheet! {
    /// The account's own card on a settings page, under its title.
    pub PreviewBox<()> {
        base(_t) {
            flex_direction: FlexDirection::Column,
            flex_shrink: 0.0,
            gap: DIALOG_GAP,
        }
    }
}

stylesheet! {
    pub PreviewCard<()> {
        base(_t) {
            position: Position::Relative,
            width: CARD_PX,
            border_radius: 8.0,
            overflow: Overflow::Hidden,
            background: col(theme::BG_USER_PANEL),
        }
    }
}

/// What the fields of the profile page need beside the preview before it goes
/// under them.
const PROFILE_FORM_MIN: f32 = 300.0;

stylesheet! {
    pub ProfileColumns<()> {
        base(_t) {
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            align_items: AlignItems::FlexStart,
            gap: DIALOG_PAD,
        }
    }
}

stylesheet! {
    pub ProfileForm<()> {
        base(_t) {
            flex_grow: 1.0,
            flex_shrink: 1.0,
            flex_basis: PROFILE_FORM_MIN,
        }
    }
}

stylesheet! {
    /// How much of what may be written is used up, under the field.
    pub LengthNote<()> {
        base(_t) {
            align_self: AlignSelf::FlexEnd,
            font_size: CHOICE_ABOUT_PX,
        }
        variant tone {
            #[default]
            fits(_t) { color: col(theme::TEXT_MUTED) }
            over(_t) { color: col(theme::DANGER) }
        }
    }
}

/// The strip at the top of a profile card, and how tall it is with a banner in
/// it. The picture on its lower edge has a ring in the card's own fill around
/// it.
pub const CARD_STRIP_PX: f32 = 60.0;
pub const CARD_BANNER_PX: f32 = 120.0;
pub const CARD_FACE_PX: f32 = 80.0;
const CARD_RING_PX: f32 = 4.0;
const CARD_RING_BOX: f32 = CARD_FACE_PX + 2.0 * CARD_RING_PX;
/// How far the picture reaches up into the strip.
const CARD_FACE_RISE: f32 = -40.0;
const CARD_PAD: f32 = 16.0;

stylesheet! {
    pub CardFaceRing<()> {
        base(_t) {
            margin_top: CARD_FACE_RISE,
            margin_left: CARD_PAD,
            width: CARD_RING_BOX,
            height: CARD_RING_BOX,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            border_radius: 44.0,
            background: col(theme::BG_USER_PANEL),
        }
    }
}

stylesheet! {
    pub CardFace<()> {
        base(_t) {
            position: Position::Relative,
            width: CARD_FACE_PX,
            height: CARD_FACE_PX,
        }
    }
}

/// The picture of a choice, and an avatar's circle inside it: a decoration is
/// 1.4 times as wide as the avatar it sits on.
const PICTURE_PX: f32 = 56.0;
const PICTURE_AVATAR_PX: f32 = 40.0;
/// The picture of a banner, in the banner's own shape.
const PICTURE_WIDE_PX: f32 = 135.0;
const PICTURE_WIDE_H: f32 = 54.0;
const PICTURE_NAME_PX: f32 = 12.0;

stylesheet! {
    /// A choice shown by its picture, with its name under it.
    pub PictureChoice<()> {
        base(_t) {
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            gap: 6.0,
            width: 88.0,
            padding_vertical: 8.0,
            border_radius: 6.0,
            cursor: Cursor::Pointer,
            user_select: UserSelect::None,
        }
        variant fill {
            #[default]
            rest(_t) {}
            lit(_t) { background: col(theme::BG_HOVER) }
            chosen(_t) { background: col(theme::BG_SELECTED) }
        }
        variant wide {
            #[default]
            off(_t) {}
            on(_t) { width: 150.0 }
        }
        transitions {
            background: 120ms EaseOut,
        }
    }
}

stylesheet! {
    pub PictureFrame<()> {
        base(_t) {
            position: Position::Relative,
            width: PICTURE_PX,
            height: PICTURE_PX,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            border_radius: 6.0,
            overflow: Overflow::Hidden,
        }
        variant wide {
            #[default]
            off(_t) {}
            on(_t) {
                width: PICTURE_WIDE_PX,
                height: PICTURE_WIDE_H,
            }
        }
    }
}

stylesheet! {
    /// What the art lies on: a little card, or an avatar.
    pub PictureGround<()> {
        base(_t) {
            background: col(theme::BG_USER_PANEL),
        }
        variant shape {
            #[default]
            card(_t) {
                width: Length::pct(100.0),
                height: Length::pct(100.0),
            }
            avatar(_t) {
                width: PICTURE_AVATAR_PX,
                height: PICTURE_AVATAR_PX,
                border_radius: 20.0,
            }
        }
    }
}

stylesheet! {
    pub PictureName<()> {
        base(_t) {
            font_size: PICTURE_NAME_PX,
            text_align: TextAlign::Center,
            color: col(theme::TEXT_MUTED),
        }
        variant tone {
            #[default]
            rest(_t) {}
            chosen(_t) { color: col(theme::TEXT_STRONG) }
        }
    }
}

/// A channel's row in the sidebar: how far it stays from the sidebar's edge,
/// and what stands before the channel's name.
const CHANNEL_EDGE: f32 = 8.0;
const CHANNEL_PAD: f32 = 12.0;
pub const CHANNEL_GLYPH_PX: f32 = 18.0;
const CHANNEL_GAP: f32 = 6.0;
const CHANNEL_NAME_PX: f32 = 15.0;
const CATEGORY_NAME_PX: f32 = 12.0;

stylesheet! {
    /// The channels of a server, below each other.
    pub ChannelRows<()> {
        base(_t) {
            flex_direction: FlexDirection::Column,
            flex_shrink: 0.0,
            padding_vertical: CHANNEL_EDGE,
        }
    }
}

stylesheet! {
    pub ChannelRow<()> {
        base(_t) {
            position: Position::Relative,
            flex_direction: FlexDirection::Row,
            flex_shrink: 0.0,
            align_items: AlignItems::Center,
            gap: CHANNEL_GAP,
            height: 34.0,
            margin_horizontal: CHANNEL_EDGE,
            padding_left: CHANNEL_PAD,
            padding_right: CHANNEL_GAP,
            border_radius: 8.0,
            cursor: Cursor::Pointer,
            user_select: UserSelect::None,
        }
        variant fill {
            #[default]
            rest(_t) {}
            lit(_t) { background: col(theme::BG_HOVER) }
            open(_t) { background: col(theme::BG_SELECTED) }
        }
        // For a thumb.
        variant tall {
            #[default]
            no(_t) {}
            yes(_t) { height: 44.0 }
        }
        state pressed(_t) {
            background: col(theme::BG_SELECTED),
        }
        transitions {
            background: 120ms EaseOut,
        }
    }
}

stylesheet! {
    /// A channel's name. A long one ends in "…" before what follows it.
    pub ChannelName<()> {
        base(_t) {
            flex_grow: 1.0,
            flex_shrink: 1.0,
            min_width: 0.0,
            max_lines: 1u32,
            font_size: CHANNEL_NAME_PX,
            color: col(theme::TEXT_MUTED),
        }
        variant ink {
            #[default]
            rest(_t) {}
            faint(_t) { color: col(theme::TEXT_FAINT) }
            lit(_t) { color: col(theme::TEXT_NORMAL) }
            strong(_t) { color: col(theme::TEXT_STRONG), font_weight: FontWeight::SemiBold }
        }
        transitions {
            color: 120ms EaseOut,
        }
    }
}

stylesheet! {
    /// Where a row's unread mark stands: at the sidebar's edge, in the row's
    /// middle.
    pub UnreadEdge<()> {
        base(_t) {
            position: Position::Absolute,
            left: -CHANNEL_EDGE,
            top: 0.0,
            bottom: 0.0,
            justify_content: JustifyContent::Center,
            pointer_events: PointerEvents::None,
        }
    }
}

stylesheet! {
    pub UnreadMark<()> {
        base(_t) {
            width: 4.0,
            height: 8.0,
            border_radius: 2.0,
            background: col(theme::TEXT_STRONG),
        }
    }
}

stylesheet! {
    /// A category's line over its channels.
    pub CategoryRow<()> {
        base(_t) {
            position: Position::Relative,
            flex_direction: FlexDirection::Row,
            flex_shrink: 0.0,
            align_items: AlignItems::Center,
            gap: 2.0,
            padding_top: 16.0,
            padding_bottom: 4.0,
            padding_left: CHANNEL_EDGE,
            padding_right: 2.0 * CHANNEL_EDGE,
            cursor: Cursor::Pointer,
            user_select: UserSelect::None,
        }
    }
}

stylesheet! {
    /// The arrow before a category's name. It points at the name while its
    /// channels are hidden.
    pub CategoryChevron<()> {
        base(_t) {
            flex_shrink: 0.0,
        }
        variant shut {
            #[default]
            no(_t) {}
            yes(_t) { transform: vec![Transform::Rotate(-90.0)] }
        }
        transitions {
            transform: 120ms EaseOut,
        }
    }
}

stylesheet! {
    pub CategoryName<()> {
        base(_t) {
            flex_grow: 1.0,
            flex_shrink: 1.0,
            min_width: 0.0,
            max_lines: 1u32,
            font_size: CATEGORY_NAME_PX,
            font_weight: FontWeight::SemiBold,
            letter_spacing: 0.3,
            text_transform: TextTransform::Uppercase,
            color: col(theme::TEXT_MUTED),
        }
        variant lit {
            #[default]
            no(_t) {}
            yes(_t) { color: col(theme::TEXT_NORMAL) }
        }
        transitions {
            color: 120ms EaseOut,
        }
    }
}

stylesheet! {
    /// The button over the end of a category's line. It is higher than the
    /// line, so it takes no room there: its coming would move the channels.
    pub CategoryGear<()> {
        base(_t) {
            position: Position::Absolute,
            top: 12.0,
            right: CHANNEL_EDGE + CHANNEL_GAP,
        }
    }
}

/// The people of a voice channel in the channel list. Their pictures stand
/// under the channel's name, less the padding of their own rows.
const VOICE_LIST_INDENT: f32 = CHANNEL_EDGE + CHANNEL_PAD + CHANNEL_GLYPH_PX + CHANNEL_GAP - VOICE_ROW_PAD;
const VOICE_LIST_END: f32 = 8.0;
const VOICE_ROW_GAP: f32 = 8.0;
const VOICE_ROW_PAD: f32 = 4.0;
const VOICE_MARK_GAP: f32 = 4.0;
const VOICE_NOTE_PX: f32 = 12.0;
const VOICE_NOTE_PAD: f32 = 4.0;
/// The ring around somebody who is heard, outside their picture's 24 px.
const SPEAKING_RING_PX: f32 = 2.0;
const SPEAKING_RING_BOX: f32 = 24.0 + 2.0 * SPEAKING_RING_PX;

stylesheet! {
    /// A voice channel in the channel list: its own line, then the people in
    /// it.
    pub VoiceChannel<()> {
        base(_t) {
            flex_direction: FlexDirection::Column,
            flex_shrink: 0.0,
            user_select: UserSelect::None,
        }
    }
}

stylesheet! {
    pub VoicePeopleList<()> {
        base(_t) {
            flex_direction: FlexDirection::Column,
            margin_left: VOICE_LIST_INDENT,
            margin_right: VOICE_LIST_END,
        }
    }
}

stylesheet! {
    pub VoicePersonRow<()> {
        base(_t) {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            gap: VOICE_ROW_GAP,
            height: 32.0,
            padding_horizontal: VOICE_ROW_PAD,
            border_radius: 4.0,
            cursor: Cursor::Pointer,
        }
        state hovered(_t) {
            background: col(theme::BG_HOVER),
        }
        state pressed(_t) {
            background: col(theme::BG_SELECTED),
        }
    }
}

stylesheet! {
    /// A person's picture in the list, and the ring around it.
    pub VoiceFace<()> {
        base(_t) {
            position: Position::Relative,
            flex_shrink: 0.0,
        }
    }
}

stylesheet! {
    /// The ring of somebody who is heard. It takes no room, so nothing moves
    /// when it comes and goes.
    pub SpeakingRing<()> {
        base(_t) {
            position: Position::Absolute,
            left: -SPEAKING_RING_PX,
            top: -SPEAKING_RING_PX,
            width: SPEAKING_RING_BOX,
            height: SPEAKING_RING_BOX,
            border_radius: SPEAKING_RING_BOX / 2.0,
            border_width: SPEAKING_RING_PX,
            border_color: col(theme::SUCCESS),
            pointer_events: PointerEvents::None,
        }
    }
}

stylesheet! {
    /// The marks at the end of a person's row: what they switched off or on.
    pub VoiceMarks<()> {
        base(_t) {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            flex_shrink: 0.0,
            gap: VOICE_MARK_GAP,
        }
    }
}

stylesheet! {
    /// A sentence under a voice channel's line: why it could not be joined, or
    /// that there are no calls here.
    pub VoiceNote<()> {
        base(_t) {
            margin_left: VOICE_LIST_INDENT,
            margin_right: VOICE_LIST_END,
            padding_horizontal: VOICE_NOTE_PAD,
            padding_bottom: VOICE_NOTE_PAD,
            font_size: VOICE_NOTE_PX,
            color: col(theme::TEXT_MUTED),
        }
        variant tone {
            #[default]
            plain(_t) {}
            wrong(_t) { color: col(theme::DANGER) }
        }
    }
}

const VOICE_STRIP_GAP: f32 = 8.0;
const VOICE_STRIP_PAD: f32 = 6.0;
const VOICE_STRIP_PLACE_PX: f32 = 12.0;

stylesheet! {
    /// The call this tab is in, above the user panel's own row: its line, and
    /// below that what is wrong with it.
    pub VoiceStripBox<()> {
        base(_t) {
            flex_direction: FlexDirection::Column,
            gap: VOICE_STRIP_PAD,
            padding_bottom: VOICE_STRIP_PAD,
            border_bottom_width: 1.0,
            border_bottom_color: col(theme::BG_TERTIARY),
        }
    }
}

stylesheet! {
    pub VoiceStripLine<()> {
        base(_t) {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            gap: VOICE_STRIP_GAP,
            padding_left: VOICE_STRIP_PAD,
        }
    }
}

stylesheet! {
    pub VoiceStripText<()> {
        base(_t) {
            flex_direction: FlexDirection::Column,
            flex_grow: 1.0,
            min_width: 0.0,
            overflow: Overflow::Hidden,
        }
    }
}

stylesheet! {
    /// Where the call is. A long name ends in "…".
    pub VoiceStripPlace<()> {
        base(_t) {
            font_size: VOICE_STRIP_PLACE_PX,
            color: col(theme::TEXT_MUTED),
            max_lines: 1u32,
        }
    }
}

stylesheet! {
    /// The buttons that send the camera and the screen, side by side.
    pub VoiceStripSends<()> {
        base(_t) {
            flex_direction: FlexDirection::Row,
            gap: VOICE_STRIP_GAP,
        }
    }
}

stylesheet! {
    /// The half of the row that each of them fills.
    pub VoiceStripSend<()> {
        base(_t) {
            flex_grow: 1.0,
            flex_basis: 0.0,
        }
    }
}

stylesheet! {
    /// Why no sound goes through the call.
    pub VoiceStripWhy<()> {
        base(_t) {
            padding_horizontal: VOICE_STRIP_PAD,
            font_size: VOICE_STRIP_PLACE_PX,
            color: col(theme::TEXT_NORMAL),
        }
    }
}

const LIVE_BADGE_PAD: f32 = 4.0;
const LIVE_BADGE_TEXT_PX: f32 = 9.0;

stylesheet! {
    /// The mark of somebody who shares their screen.
    pub LiveBadge<()> {
        base(_t) {
            height: 14.0,
            flex_shrink: 0.0,
            padding_horizontal: LIVE_BADGE_PAD,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            border_radius: 3.0,
            background: col(theme::DANGER),
        }
    }
}

stylesheet! {
    pub LiveBadgeText<()> {
        base(_t) {
            font_size: LIVE_BADGE_TEXT_PX,
            font_weight: FontWeight::Bold,
            color: col(theme::TEXT_ON_ACCENT),
        }
    }
}

const VOICE_TILE_GAP: f32 = 6.0;
const VOICE_TILE_SHAPE: f32 = 16.0 / 9.0;
const VOICE_TILE_LABEL_GAP: f32 = 4.0;
const VOICE_TILE_WATCH_PX: f32 = 10.0;

stylesheet! {
    /// The videos sent into a voice channel, under its people.
    pub VoiceTileGrid<()> {
        base(_t) {
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            gap: VOICE_TILE_GAP,
            margin_left: VOICE_LIST_INDENT,
            margin_right: VOICE_LIST_END,
        }
    }
}

stylesheet! {
    /// One of them: two stand side by side, a shared screen has the whole
    /// width. Its edge is the ring of somebody who is heard.
    pub VoiceTileBox<()> {
        base(_t) {
            flex_grow: 1.0,
            align_items: AlignItems::Center,
            border_radius: 6.0,
            border_width: 2.0,
            border_color: col(theme::DIVIDER),
            background: theme::well(),
            cursor: Cursor::Pointer,
        }
        variant heard {
            #[default]
            off(_t) {}
            on(_t) { border_color: col(theme::SUCCESS) }
        }
        variant shape {
            #[default]
            camera(_t) { flex_basis: 88.0, max_width: 160.0 }
            screen(_t) { flex_basis: Length::pct(100.0) }
        }
    }
}

stylesheet! {
    pub VoiceTilePicture<()> {
        base(_t) {
            position: Position::Relative,
            width: Length::pct(100.0),
            aspect_ratio: VOICE_TILE_SHAPE,
            flex_shrink: 0.0,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
        }
    }
}

stylesheet! {
    pub VoiceTileLabel<()> {
        base(_t) {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            max_width: Length::pct(100.0),
            height: 18.0,
            padding_horizontal: VOICE_TILE_LABEL_GAP,
            gap: VOICE_TILE_LABEL_GAP,
        }
    }
}

stylesheet! {
    pub VoiceTileWatch<()> {
        base(_t) {
            flex_shrink: 0.0,
            padding_horizontal: VOICE_TILE_LABEL_GAP,
            border_radius: 4.0,
            cursor: Cursor::Pointer,
            user_select: UserSelect::None,
        }
        state hovered(_t) {
            background: col(theme::BG_HOVER),
        }
    }
}

stylesheet! {
    pub VoiceTileWatchText<()> {
        base(_t) {
            font_size: VOICE_TILE_WATCH_PX,
            color: col(theme::ACCENT),
        }
    }
}

stylesheet! {
    /// A `CallButton`: `round` ones and the `long` one that hangs up are the
    /// stage's, `flat` ones share a row of the user panel's strip. `on` is the
    /// light fill while what the button switches is being sent, `leave` the
    /// red of hanging up; each has a step for the pointer.
    pub CallButtonBox<()> {
        base(_t) {
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            cursor: Cursor::Pointer,
        }
        variant body {
            #[default]
            round(_t) {
                width: 48.0, height: 48.0, flex_shrink: 0.0, border_radius: 24.0,
                background: col(theme::BG_SECONDARY),
            }
            long(_t) { width: 72.0, height: 48.0, flex_shrink: 0.0, border_radius: 24.0 }
            flat(_t) { height: 32.0, border_radius: 8.0, background: col(theme::BG_HOVER) }
        }
        variant fill {
            #[default]
            rest(_t) {}
            lit(_t) { background: col(theme::BG_SELECTED) }
            on(_t) { background: col(theme::TEXT_STRONG) }
            on_lit(_t) { background: col(theme::INTERACTIVE) }
            leave(_t) { background: col(theme::DANGER) }
            leave_lit(_t) { background: col(theme::DANGER_STRONG) }
        }
        state pressed(_t) {
            transform: vec![Transform::Scale(0.92)],
        }
        transitions {
            background: 120ms EaseOut,
            transform: 120ms EaseOut,
        }
    }
}

const TILE_BUTTONS_GAP: f32 = 6.0;
const TILE_BUTTON_PAD: f32 = 8.0;
const TILE_BUTTON_PX: f32 = 12.0;

stylesheet! {
    /// The buttons in the corner of a shared screen on the stage.
    pub TileButtons<()> {
        base(_t) {
            position: Position::Absolute,
            top: 10.0,
            right: 10.0,
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::FlexEnd,
            gap: TILE_BUTTONS_GAP,
        }
    }
}

stylesheet! {
    pub TileButtonBox<()> {
        base(_t) {
            height: 24.0,
            padding_horizontal: TILE_BUTTON_PAD,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            border_radius: 5.0,
            cursor: Cursor::Pointer,
            user_select: UserSelect::None,
            background: col(theme::OVERLAY),
        }
        state hovered(_t) {
            background: col(theme::BG_FLOATING),
        }
        state pressed(_t) {
            transform: vec![Transform::Scale(0.95)],
        }
        transitions {
            background: 120ms EaseOut,
            transform: 120ms EaseOut,
        }
    }
}

stylesheet! {
    pub TileButtonText<()> {
        base(_t) {
            font_size: TILE_BUTTON_PX,
            color: col(theme::TEXT_STRONG),
        }
    }
}

stylesheet! {
    /// The ring of somebody who is heard, over the edge of their tile on the
    /// stage. It takes no room, so their video keeps its size.
    pub StageRing<()> {
        base(_t) {
            position: Position::Absolute,
            left: 0.0,
            top: 0.0,
            width: Length::pct(100.0),
            height: Length::pct(100.0),
            border_radius: 10.0,
            border_width: 3.0,
            border_color: col(theme::SUCCESS),
            pointer_events: PointerEvents::None,
        }
    }
}

stylesheet! {
    /// See `MissingMessages`.
    pub MissingRow<()> {
        base(_t) {
            align_items: AlignItems::Center,
            gap: 8.0,
            padding_top: 16.0,
            padding_bottom: 16.0,
        }
    }
}

stylesheet! {
    pub MissingText<()> {
        base(_t) {
            font_size: 14.0,
            color: col(theme::TEXT_MUTED),
        }
    }
}

stylesheet! {
    /// See `Hint`. In the `middle` of the room its pane has left, at the `top`
    /// of it, or `over` a list that stays in the page.
    pub HintBox<()> {
        base(_t) {
            align_items: AlignItems::Center,
            gap: 12.0,
            padding: 20.0,
        }
        variant place {
            #[default]
            middle(_t) {
                flex_grow: 1.0,
                justify_content: JustifyContent::Center,
            }
            top(_t) {}
            over(_t) {
                position: Position::Absolute,
                left: 0.0,
                right: 0.0,
                top: 0.0,
                bottom: 0.0,
                justify_content: JustifyContent::Center,
            }
        }
    }
}

stylesheet! {
    pub HintText<()> {
        base(_t) {
            max_width: 420.0,
            font_size: 15.0,
            line_height: 20.0,
            text_align: TextAlign::Center,
            color: col(theme::TEXT_MUTED),
        }
    }
}

stylesheet! {
    /// A hint's buttons, one under the other and equally wide.
    pub HintActions<()> {
        base(_t) {
            width: Length::pct(100.0),
            max_width: 220.0,
            gap: 8.0,
        }
    }
}

stylesheet! {
    /// See `Skeleton`: all its shapes, which come and fade together.
    pub SkeletonGroup<()> {
        base(_t) {
            flex_direction: FlexDirection::Column,
            overflow: Overflow::Hidden,
            pointer_events: PointerEvents::None,
            opacity: 0.0,
        }
        variant fit {
            #[default]
            list(_t) {
                flex_grow: 1.0,
                min_height: 0.0,
            }
            rail(_t) {
                flex_shrink: 0.0,
                align_items: AlignItems::Center,
                gap: 8.0,
            }
            pane(_t) {
                position: Position::Absolute,
                left: 0.0,
                right: 0.0,
                top: 0.0,
                bottom: 0.0,
                justify_content: JustifyContent::FlexEnd,
                padding_bottom: 12.0,
            }
            card(_t) {
                padding_horizontal: PICKER_PAD_PX,
            }
        }
    }
}

stylesheet! {
    /// The bar with a server's name, over its channels.
    pub SkeletonServer<()> {
        base(_t) {
            height: 49.0,
            flex_direction: FlexDirection::Row,
            flex_shrink: 0.0,
            align_items: AlignItems::Center,
            padding_horizontal: 16.0,
            border_bottom_width: 1.0,
            border_bottom_color: col(theme::BG_TERTIARY),
        }
    }
}

stylesheet! {
    pub SkeletonHeading<()> {
        base(_t) {
            flex_shrink: 0.0,
        }
        variant over {
            #[default]
            channels(_t) {
                padding_top: 18.0,
                padding_bottom: 8.0,
                padding_horizontal: 16.0,
            }
            friends(_t) {
                margin_top: LIST_GAP,
                margin_horizontal: LIST_EDGE + LINE_PAD_X,
                padding_bottom: 12.0,
            }
            members(_t) {
                padding_top: MEMBER_HEADING_ROOM + 3.0,
                padding_bottom: 6.0,
                padding_horizontal: MEMBER_EDGE + MEMBER_PAD,
            }
        }
    }
}

stylesheet! {
    /// A row of the size it has in that list.
    pub SkeletonRow<()> {
        base(_t) {
            flex_direction: FlexDirection::Row,
            flex_shrink: 0.0,
            align_items: AlignItems::Center,
        }
        variant of {
            #[default]
            channel(_t) { height: 34.0, gap: 6.0, padding_horizontal: 20.0 }
            touch_channel(_t) { height: 44.0, gap: 6.0, padding_horizontal: 20.0 }
            direct(_t) { height: 44.0, gap: ENTRY_GAP, padding_horizontal: 8.0 + ENTRY_GAP }
            touch_direct(_t) { height: 56.0, gap: ENTRY_GAP, padding_horizontal: 8.0 + ENTRY_GAP }
            friend(_t) { height: 58.0, gap: LINE_GAP, padding_horizontal: LINE_PAD_X }
            member(_t) { height: 44.0, gap: LINE_GAP, padding_horizontal: MEMBER_EDGE + MEMBER_PAD }
            message(_t) {
                align_items: AlignItems::FlexStart,
                gap: 10.0,
                padding_horizontal: ROW_PAD,
                padding_vertical: 8.0,
            }
            pin(_t) {
                align_items: AlignItems::FlexStart,
                gap: 12.0,
                padding_horizontal: PINS_PAD + HIT_PAD_X,
                padding_vertical: HIT_PAD_Y,
            }
        }
    }
}

stylesheet! {
    /// The lines beside the picture of a row.
    pub SkeletonBars<()> {
        base(_t) {
            flex_grow: 1.0,
            flex_basis: 0.0,
            min_width: 0.0,
            align_items: AlignItems::FlexStart,
            gap: 6.0,
        }
    }
}

stylesheet! {
    /// Beside the friends page's rows.
    pub SkeletonInset<()> {
        base(_t) {
            padding_horizontal: LIST_EDGE,
        }
    }
}

stylesheet! {
    /// The video of somebody in a call, over the whole of its box.
    pub CallVideoLayer<()> {
        base(_t) {
            position: Position::Absolute,
            left: 0.0,
            top: 0.0,
            width: Length::pct(100.0),
            height: Length::pct(100.0),
            pointer_events: PointerEvents::None,
        }
    }
}
