//! `FileCard`: a file that came with a message, by name and kind. A press opens
//! it.

use runtime_core::{component, icon, pressable, ui, Element, FlexDirection, IntoElement, StyleRules, Tokenized};

use crate::icon_button::Press;
use crate::style_helpers::px;
use crate::styles::{self, FileText, FileTextPart};
use crate::theme;

#[component]
pub fn FileCard(
    #[prop(static)] name: String,
    #[prop(static)] kind: String,
    #[prop(static)] on_press: Press,
) -> Element {
    let content = vec![
        icon(icons_lucide::FILE).color(|| theme::live(theme::TEXT_LINK)).size(22.0).into_element(),
        ui! {
            view(style = StyleRules {
                flex_direction: Some(FlexDirection::Column),
                flex_shrink: Some(Tokenized::Literal(1.0)),
                min_width: Some(px(0.0)),
                ..Default::default()
            }) {
                text(style = FileText()) { name }
                text(style = FileText().part(FileTextPart::Note)) { kind }
            }
        },
    ];
    pressable(content, move || on_press.run())
        .with_style(styles::FileCard())
        .test_id("file-chip")
        .into_element()
}
