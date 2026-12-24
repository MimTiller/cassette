//! "Position your picture": after a still picture is picked, drag it inside
//! its [`Frame`] and zoom, then the browser crops what the frame shows and
//! re-encodes it small enough for the upload cap. So a full-size phone photo
//! works, and the frame shows exactly the part the person chose. Web only:
//! elsewhere `picture_part` hands on the picked file as it is.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use runtime_core::{
    pan, signal, ui, Cursor, Element, Overflow, PanEvent, PanRecognizer, PointerEvents, Position, Signal, StyleRules,
    TouchEvent, TouchResponse,
};

use crate::controls::{button_view, ButtonKind};
use crate::dialog::{Dialog, DialogSize};
use crate::icon_button::IconButton;
use crate::style_helpers::{col, px, rounded};
use crate::styles::{CropSlider, CropStage, CropZoom, DialogError, CARD_BANNER_PX, CARD_PX};
use crate::theme;

/// The frame's width on screen, and the circle's height.
const FRAME: f32 = 280.0;
/// The most the picture can be zoomed past filling the frame.
const MAX_ZOOM: f32 = 4.0;
/// How much closer or further one press of a button takes it.
const ZOOM_STEP: f32 = 1.25;
/// The biggest picture accepted for cropping (it is shrunk before upload).
pub(crate) const MAX_SOURCE_BYTES: usize = 20 * 1024 * 1024;

/// The longest side of the on-screen copy of the picture.
const PREVIEW_MAX: f32 = 1200.0;

/// What a picture is positioned in: the shape it will have.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Frame {
    /// An avatar or a server's icon.
    Circle,
    /// The top of a profile card.
    Banner,
}

impl Frame {
    /// How wide and how high it is on screen.
    fn size(self) -> (f32, f32) {
        match self {
            Frame::Circle => (FRAME, FRAME),
            Frame::Banner => (FRAME, FRAME * CARD_BANNER_PX / CARD_PX),
        }
    }

    /// The widths, heights and qualities that a picture may be stored in, from
    /// the best one down.
    #[cfg(target_arch = "wasm32")]
    fn stored(self) -> [(u32, u32, f64); 4] {
        match self {
            Frame::Circle => [(512, 512, 0.9), (512, 512, 0.75), (384, 384, 0.75), (256, 256, 0.7)],
            Frame::Banner => [(900, 360, 0.9), (900, 360, 0.75), (600, 240, 0.75), (600, 240, 0.6)],
        }
    }
}

/// The picture being positioned: a downscaled copy to show (`image()` takes
/// http and data URLs, not `blob:`), the full-size original and its size.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Picked {
    url: String,
    #[cfg(target_arch = "wasm32")]
    original: Rc<Original>,
    w: f32,
    h: f32,
    frame: Frame,
}

/// A picture as it was picked. Its object URL keeps the file in the browser's
/// memory until it is revoked.
#[cfg(target_arch = "wasm32")]
#[derive(Debug, PartialEq)]
struct Original {
    img: web_sys::HtmlImageElement,
    blob: String,
}

#[cfg(target_arch = "wasm32")]
impl Drop for Original {
    fn drop(&mut self) {
        let _ = web_sys::Url::revoke_object_url(&self.blob);
    }
}

#[derive(Clone, Copy)]
struct State {
    open: Signal<Option<Picked>>,
    zoom: Signal<f32>,
    off: Signal<(f32, f32)>,
    error: Signal<String>,
}

thread_local! {
    static STATE: Cell<Option<State>> = const { Cell::new(None) };
    static ON_APPLY: RefCell<Option<Rc<dyn Fn(String)>>> = const { RefCell::new(None) };
}

/// Set up the dialog's state (once, from `app_shell`).
pub(crate) fn install() {
    STATE.with(|s| {
        s.set(Some(State { open: signal(None), zoom: signal(1.0), off: signal((0.0, 0.0)), error: signal(String::new()) }))
    });
}

fn state() -> State {
    STATE.with(|s| s.get()).expect("avatar_crop::install runs in app_shell")
}

/// The open/closed signal, for Escape (see `app::popups`).
pub(crate) fn open_signal() -> Signal<Option<Picked>> {
    state().open
}

/// Open the dialog on a picture. `on_apply` gets the cropped one as a `data:`
/// URL.
pub(crate) fn open(picked: Picked, on_apply: impl Fn(String) + 'static) {
    let st = state();
    ON_APPLY.with(|a| *a.borrow_mut() = Some(Rc::new(on_apply)));
    st.zoom.set(1.0);
    st.off.set((0.0, 0.0));
    st.error.set(String::new());
    st.open.set(Some(picked));
}

/// Read picked image bytes, to be positioned in `frame`. `Err` when the
/// browser can't show them.
#[cfg(target_arch = "wasm32")]
pub(crate) async fn load(bytes: Vec<u8>, mime: &str, frame: Frame) -> Result<Picked, String> {
    let parts = js_sys::Array::of1(&js_sys::Uint8Array::from(&bytes[..]));
    let opts = web_sys::BlobPropertyBag::new();
    opts.set_type(mime);
    let blob = web_sys::Blob::new_with_u8_array_sequence_and_options(&parts, &opts)
        .map_err(|_| "could not read the picture".to_string())?;
    let img = web_sys::HtmlImageElement::new().map_err(|_| "could not read the picture".to_string())?;
    let blob = web_sys::Url::create_object_url_with_blob(&blob).map_err(|_| "could not read the picture".to_string())?;
    let original = Original { img, blob };
    let img = &original.img;
    img.set_src(&original.blob);
    if wasm_bindgen_futures::JsFuture::from(img.decode()).await.is_err() {
        return Err("This browser can't open that picture. Try a PNG or JPEG.".to_string());
    }
    let (w, h) = (img.natural_width() as f32, img.natural_height() as f32);
    if w < 1.0 || h < 1.0 {
        return Err("That picture is empty".to_string());
    }
    let fit = (PREVIEW_MAX / w.max(h)).min(1.0);
    let url = draw(img, (0.0, 0.0, w, h), ((w * fit).round() as u32, (h * fit).round() as u32), 0.85)?;
    Ok(Picked { url, original: Rc::new(original), w, h, frame })
}

pub(crate) fn close() {
    ON_APPLY.with(|a| *a.borrow_mut() = None);
    state().open.set(None);
}

/// Screen pixels per picture pixel: at zoom 1 the picture just covers the frame.
fn scale(p: &Picked, zoom: f32) -> f32 {
    let (w, h) = p.frame.size();
    (w / p.w).max(h / p.h) * zoom
}

/// `off` (the picture's centre, relative to the frame's) kept so the
/// picture always covers the whole frame.
fn clamp_off(p: &Picked, zoom: f32, (x, y): (f32, f32)) -> (f32, f32) {
    let s = scale(p, zoom);
    let (w, h) = p.frame.size();
    let mx = ((p.w * s - w) / 2.0).max(0.0);
    let my = ((p.h * s - h) / 2.0).max(0.0);
    (x.clamp(-mx, mx), y.clamp(-my, my))
}

/// Where the picture's top-left corner sits in the frame.
fn corner(p: &Picked, zoom: f32, (x, y): (f32, f32)) -> (f32, f32) {
    let s = scale(p, zoom);
    let (w, h) = p.frame.size();
    (w / 2.0 - p.w * s / 2.0 + x, h / 2.0 - p.h * s / 2.0 + y)
}

/// The part of the picture the frame shows, in picture pixels:
/// `(x, y, width, height)`.
fn crop_rect(p: &Picked, zoom: f32, off: (f32, f32)) -> (f32, f32, f32, f32) {
    let s = scale(p, zoom);
    let (left, top) = corner(p, zoom, off);
    let (w, h) = p.frame.size();
    (-left / s, -top / s, w / s, h / s)
}

/// Zoom to `z`, keeping the same point of the picture under the frame's centre.
fn set_zoom(st: State, p: &Picked, z: f32) {
    let z = z.clamp(1.0, MAX_ZOOM);
    let ratio = z / st.zoom.get();
    let (x, y) = st.off.get();
    st.off.set(clamp_off(p, z, (x * ratio, y * ratio)));
    st.zoom.set(z);
}

/// Draw `(sx, sy, sw, sh)` of the picture into a `w` x `h` canvas and encode
/// it: WebP where the browser can write it, else JPEG on white.
#[cfg(target_arch = "wasm32")]
fn draw(img: &web_sys::HtmlImageElement, (sx, sy, sw, sh): (f32, f32, f32, f32), (w, h): (u32, u32), quality: f64) -> Result<String, String> {
    use wasm_bindgen::{JsCast, JsValue};
    let fail = |_| "could not draw the picture".to_string();
    let doc = web_sys::window().and_then(|w| w.document()).ok_or("no document")?;
    let canvas: web_sys::HtmlCanvasElement = doc.create_element("canvas").map_err(fail)?.dyn_into().map_err(|_| fail(JsValue::NULL))?;
    canvas.set_width(w.max(1));
    canvas.set_height(h.max(1));
    let ctx: web_sys::CanvasRenderingContext2d =
        canvas.get_context("2d").map_err(fail)?.ok_or("no canvas")?.dyn_into().map_err(|_| fail(JsValue::NULL))?;
    let (dw, dh) = (w.max(1) as f64, h.max(1) as f64);
    ctx.set_image_smoothing_enabled(true);
    ctx.draw_image_with_html_image_element_and_sw_and_sh_and_dx_and_dy_and_dw_and_dh(
        img, sx as f64, sy as f64, sw as f64, sh as f64, 0.0, 0.0, dw, dh,
    )
    .map_err(fail)?;
    let url = canvas.to_data_url_with_type_and_encoder_options("image/webp", &JsValue::from_f64(quality)).map_err(fail)?;
    if url.starts_with("data:image/webp") {
        return Ok(url);
    }
    ctx.set_global_composite_operation("destination-over").map_err(fail)?;
    ctx.set_fill_style_str("#ffffff");
    ctx.fill_rect(0.0, 0.0, dw, dh);
    canvas.to_data_url_with_type_and_encoder_options("image/jpeg", &JsValue::from_f64(quality)).map_err(fail)
}

/// The chosen part as a `data:` URL under the avatar cap, stepping size
/// and quality down until it fits.
#[cfg(target_arch = "wasm32")]
fn encode(picked: &Picked, part: (f32, f32, f32, f32)) -> Result<String, String> {
    for (w, h, quality) in picked.frame.stored() {
        let url = draw(&picked.original.img, part, (w, h), quality)?;
        if url.len() <= crate::profile_settings::AVATAR_URL_MAX_BYTES {
            return Ok(url);
        }
    }
    Err("That picture is still too large after shrinking it".to_string())
}

#[cfg(not(target_arch = "wasm32"))]
fn encode(_picked: &Picked, _part: (f32, f32, f32, f32)) -> Result<String, String> {
    Err("positioning a picture needs the web app".to_string())
}

fn apply() {
    let st = state();
    let Some(p) = st.open.get() else { return };
    match encode(&p, crop_rect(&p, st.zoom.get(), st.off.get())) {
        Ok(url) => {
            let cb = ON_APPLY.with(|a| a.borrow().clone());
            close();
            if let Some(cb) = cb {
                cb(url);
            }
        }
        Err(msg) => st.error.set(msg),
    }
}

/// The frame with the picture in it: drag to move, wheel or pinch to zoom.
fn stage(st: State, p: Picked) -> Element {
    let (zoom, off) = (st.zoom, st.off);
    let shown = p.clone();
    let img_style = move || {
        let s = scale(&shown, zoom.get());
        let (left, top) = corner(&shown, zoom.get(), off.get());
        StyleRules {
            position: Some(Position::Absolute),
            left: Some(px(left)),
            top: Some(px(top)),
            width: Some(px(shown.w * s)),
            height: Some(px(shown.h * s)),
            pointer_events: Some(PointerEvents::None),
            ..Default::default()
        }
    };
    let img = ui! { image(src = p.url.clone(), alt = "Your picture", style = img_style) };
    // Dims everything outside the circle: a ring as thick as the frame's
    // corners are far from the circle, clipped by the frame.
    let band = 64.0;
    let outer = FRAME + 2.0 * band;
    let dim = ui! {
        view(style = StyleRules {
            position: Some(Position::Absolute),
            left: Some(px(-band)),
            top: Some(px(-band)),
            width: Some(px(outer)),
            height: Some(px(outer)),
            border_top_width: Some(runtime_core::Tokenized::Literal(band)),
            border_right_width: Some(runtime_core::Tokenized::Literal(band)),
            border_bottom_width: Some(runtime_core::Tokenized::Literal(band)),
            border_left_width: Some(runtime_core::Tokenized::Literal(band)),
            border_top_color: Some(col(theme::OVERLAY)),
            border_right_color: Some(col(theme::OVERLAY)),
            border_bottom_color: Some(col(theme::OVERLAY)),
            border_left_color: Some(col(theme::OVERLAY)),
            pointer_events: Some(PointerEvents::None),
            ..rounded(outer / 2.0)
        }) {}
    };
    let ring = ui! {
        view(style = StyleRules {
            position: Some(Position::Absolute),
            left: Some(px(0.0)),
            top: Some(px(0.0)),
            width: Some(px(FRAME)),
            height: Some(px(FRAME)),
            border_top_width: Some(runtime_core::Tokenized::Literal(2.0)),
            border_right_width: Some(runtime_core::Tokenized::Literal(2.0)),
            border_bottom_width: Some(runtime_core::Tokenized::Literal(2.0)),
            border_left_width: Some(runtime_core::Tokenized::Literal(2.0)),
            border_top_color: Some(col(theme::TEXT_STRONG)),
            border_right_color: Some(col(theme::TEXT_STRONG)),
            border_bottom_color: Some(col(theme::TEXT_STRONG)),
            border_left_color: Some(col(theme::TEXT_STRONG)),
            pointer_events: Some(PointerEvents::None),
            ..rounded(FRAME / 2.0)
        }) {}
    };
    let mask = match p.frame {
        Frame::Circle => vec![dim, ring],
        Frame::Banner => Vec::new(),
    };
    let (width, height) = p.frame.size();
    let start = Cell::new((0.0f32, 0.0f32));
    let dragged = p.clone();
    let wheeled = p;
    ui! {
        view(style = StyleRules {
            position: Some(Position::Relative),
            width: Some(px(width)),
            height: Some(px(height)),
            overflow: Some(Overflow::Hidden),
            background: Some(col(theme::BG_TERTIARY)),
            cursor: Some(Cursor::Grab),
            ..rounded(8.0)
        }) {
            { img }
            mask
        }
        .on_touch({
            let h = pan(PanRecognizer::default(), move |ev: &PanEvent| match ev {
                PanEvent::Began { .. } => start.set(off.get()),
                PanEvent::Moved { delta, .. } => {
                    let (x, y) = start.get();
                    off.set(clamp_off(&dragged, zoom.get(), (x + delta.x, y + delta.y)));
                }
                PanEvent::Ended { .. } | PanEvent::Cancelled => {}
            });
            move |ev: &TouchEvent| h(ev)
        })
        .on_wheel(move |ev| {
            match ev.kind {
                runtime_core::WheelKind::Zoom => set_zoom(st, &wheeled, zoom.get() * ev.scale),
                runtime_core::WheelKind::Scroll => set_zoom(st, &wheeled, zoom.get() * (1.0 - ev.delta_y * 0.002)),
                _ => {}
            }
            TouchResponse::CONSUMED
        })
    }
}

/// The zoom slider with − and + either side.
fn zoom_row(st: State, p: Picked) -> Element {
    let zoom = st.zoom;
    let (slid, out, closer) = (p.clone(), p.clone(), p);
    ui! {
        view(style = CropZoom()) {
            IconButton(
                test_id = "crop-zoom-out",
                label = "Zoom Out",
                glyph = icons_lucide::MINUS,
                on_press = move || set_zoom(st, &out, zoom.get() / ZOOM_STEP),
            )
            slider(value = zoom, min = 1.0, max = MAX_ZOOM, on_change = move |z: f32| set_zoom(st, &slid, z), style = CropSlider()) {}
                .a11y_label("Zoom")
            IconButton(
                test_id = "crop-zoom-in",
                label = "Zoom In",
                glyph = icons_lucide::PLUS,
                on_press = move || set_zoom(st, &closer, zoom.get() * ZOOM_STEP),
            )
        }
    }
}

/// The dialog, in the page while there is a picture to position.
pub(crate) fn dialog() -> Element {
    let st = state();
    let (open, error) = (st.open, st.error);
    ui! {
        match open.get() {
            None => {},
            Some(p) => {{
                let stage = stage(st, p.clone());
                let slider = zoom_row(st, p.clone());
                let actions = vec![
                    button_view("Cancel", ButtonKind::Secondary, close),
                    button_view("Apply", ButtonKind::Primary, apply),
                ];
                ui! {
                    Dialog(
                        test_id = "avatar-crop",
                        title = "Position your picture",
                        about = "Drag to move it. Scroll or use the slider to zoom.",
                        size = DialogSize::Narrow,
                        on_close = close,
                        actions = actions,
                    ) {
                        view(style = CropStage()) {
                            stage
                            slider
                            if !error.get().is_empty() {
                                text(style = DialogError()) { move || error.get() }
                            }
                        }
                    }
                }
            }},
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn photo() -> Picked {
        Picked { url: String::new(), w: 4000.0, h: 3000.0, frame: Frame::Circle }
    }

    #[test]
    fn centred_at_zoom_one_shows_the_middle_square() {
        let (x, y, w, h) = crop_rect(&photo(), 1.0, (0.0, 0.0));
        assert_eq!((x.round(), y.round(), w.round(), h.round()), (500.0, 0.0, 3000.0, 3000.0));
    }

    #[test]
    fn a_banner_shows_as_much_of_a_picture_as_its_shape_takes() {
        // The whole width of a photo, and the whole height of a panorama.
        let banner = Picked { frame: Frame::Banner, ..photo() };
        let (x, y, w, h) = crop_rect(&banner, 1.0, (0.0, 0.0));
        assert_eq!((x.round(), y.round(), w.round(), h.round()), (0.0, 700.0, 4000.0, 1600.0));
        let (x, y, w, h) = crop_rect(&Picked { h: 1000.0, ..banner }, 1.0, (0.0, 0.0));
        assert_eq!((x.round(), y.round(), w.round(), h.round()), (750.0, 0.0, 2500.0, 1000.0));
    }

    #[test]
    fn dragging_stops_at_the_picture_edge() {
        // At zoom 1 the 3000 px side fills the circle, so no vertical slack.
        let (x, y) = clamp_off(&photo(), 1.0, (10_000.0, 50.0));
        assert_eq!(x, (4000.0 * FRAME / 3000.0 - FRAME) / 2.0);
        assert_eq!(y, 0.0);
        let (x, ..) = crop_rect(&photo(), 1.0, (x, y));
        assert_eq!(x.round(), 0.0, "dragged right as far as it goes shows the left edge");
    }

    #[test]
    fn zooming_in_shows_a_smaller_square() {
        let (_, _, w, h) = crop_rect(&photo(), 2.0, (0.0, 0.0));
        assert_eq!((w.round(), h.round()), (1500.0, 1500.0));
    }
}
