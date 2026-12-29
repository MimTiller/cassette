//! `CallVideo`: the camera or the screen somebody sends into a call.

use runtime_core::{component, ui, Element, StyleRules};
use video_sdk::{ObjectFit, Video, VideoProps};

use crate::call_people::CallPerson;
use crate::style_helpers::pct;
use crate::styles::CallVideoLayer;

/// `who`'s video over the whole of the box it is put in, which has to be
/// `Position::Relative`; nothing while they send none. What the box draws
/// under it stands in until the first picture is there.
///
/// The player stays in the page for as long as the same track is sent,
/// whatever else changes in the call: a new one shows an empty frame first.
/// It takes no presses, so they reach the box, and it has no sound, which the
/// call plays by itself.
#[component]
pub fn CallVideo(
    #[prop(required)] who: CallPerson,
    /// Their screen, not their camera.
    #[prop(static)]
    screen: bool,
    /// Fill the box and cut off what does not fit, as for a face; a screen is
    /// shown whole.
    #[prop(static)]
    fill: bool,
) -> Element {
    let track = who.video(screen);
    ui! {
        match track.get() {
            None => {},
            Some(_) => {{
                let picture: Option<Element> = crate::backend::video_feed(who.channel, who.user, screen).map(|stream| {
                    Video(VideoProps {
                        source: video_sdk::stream(stream),
                        autoplay: true,
                        muted: true,
                        object_fit: if fill { ObjectFit::Cover } else { ObjectFit::Contain },
                        ..Default::default()
                    })
                    .with_style(StyleRules { width: Some(pct(100.0)), height: Some(pct(100.0)), ..Default::default() })
                    .into()
                });
                ui! {
                    view(style = CallVideoLayer()) {
                        if let Some(picture) = picture { picture }
                    }
                }
            }}
        }
    }
}
