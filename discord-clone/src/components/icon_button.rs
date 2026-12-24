//! `IconButton`: a square button holding one icon.
//!
//! Every icon button gives the same feedback: a fill and a brighter icon under
//! the pointer, a dip while it is pressed, a focus ring from the keyboard, and
//! a tooltip that names it.

use std::rc::Rc;

use runtime_core::accessibility::AccessibilityTraits;
use runtime_core::primitives::portal::ElementSide;
use runtime_core::{component, icon, pressable, rx, signal, ui, Element, IconData, IntoElement};

use crate::styles::{IconButtonBox, IconButtonBoxOpen, IconButtonBoxShape, IconButtonBoxSize, IconDrawing};
use crate::theme;
use crate::tooltip::Tooltip;

pub use crate::styles::IconButtonBoxSize as IconButtonSize;

/// What the button shows.
#[derive(Clone, Copy)]
pub enum Glyph {
    /// A line icon.
    Icon(IconData),
    /// The app's own drawing: returns its image address for a colour.
    Drawing(fn(String) -> String),
}

impl From<IconData> for Glyph {
    fn from(icon: IconData) -> Self {
        Glyph::Icon(icon)
    }
}

/// What a press runs; any closure converts into one, so a call site can write
/// `on_press = move || …`.
#[derive(Clone)]
pub struct Press(Rc<dyn Fn()>);

impl Press {
    pub fn run(&self) {
        (self.0)()
    }
}

impl<F: Fn() + 'static> From<F> for Press {
    fn from(run: F) -> Self {
        Press(Rc::new(run))
    }
}

impl Default for Press {
    fn default() -> Self {
        Press::from(|| {})
    }
}

/// A line icon's size in each size of box.
fn icon_px(size: IconButtonSize) -> f32 {
    match size {
        IconButtonBoxSize::Small => 16.0,
        IconButtonBoxSize::Medium => 18.0,
        IconButtonBoxSize::Large | IconButtonBoxSize::Touch => 20.0,
    }
}

/// A square button showing `glyph`; `label` says what a press does.
///
/// A button that switches something on and off passes `active`, live. While it
/// is on the button takes `active_label`, `active_glyph` (a line icon in place
/// of a line icon) and `active_tint`.
/// `children` are drawn over the icon (a count badge). A `round` button is a
/// filled disc, for the end of a list row. `lit` is the icon's colour under
/// the pointer.
#[component]
pub fn IconButton(
    #[prop(static)] test_id: &'static str,
    #[prop(static)] label: &'static str,
    #[prop(static, default = Glyph::Icon(icons_lucide::CIRCLE))] glyph: Glyph,
    #[prop(static)] on_press: Press,
    active: bool,
    #[prop(static)] active_label: Option<&'static str>,
    #[prop(static)] active_glyph: Option<IconData>,
    #[prop(static, default = theme::TEXT_STRONG)] active_tint: &'static str,
    /// The button's own menu is open: it stays filled and shows no tooltip.
    open: bool,
    #[prop(static)] round: bool,
    #[prop(static, default = theme::TEXT_STRONG)] lit: &'static str,
    #[prop(default = IconButtonSize::Medium)] size: IconButtonSize,
    #[prop(static, default = ElementSide::Above)] side: ElementSide,
    children: Vec<Element>,
) -> Element {
    let hovered = signal(false);
    // Set by a press that leads somewhere, until the pointer leaves: the
    // tooltip has done its job and would cover what just opened. A switch
    // keeps its tooltip, which now names the way back.
    let used = signal(false);
    let switches = active_label.is_some();

    let hint = {
        let (active, open) = (active.clone(), open.clone());
        rx!(if open.get() || used.get() {
            String::new()
        } else if active.get() {
            active_label.unwrap_or(label).to_string()
        } else {
            label.to_string()
        })
    };
    let tint = {
        let active = active.clone();
        move || {
            theme::live(if active.get() {
                active_tint
            } else if hovered.get() {
                lit
            } else {
                theme::INTERACTIVE
            })
        }
    };
    let glyph_el = match glyph {
        Glyph::Icon(glyph) => {
            let active = active.clone();
            icon(glyph)
                .data(move || if active.get() { active_glyph.unwrap_or(glyph) } else { glyph })
                .color(tint)
                .size(icon_px(size.get_untracked()))
                .into_element()
        }
        Glyph::Drawing(paint) => ui! { image(src = move || paint(tint().0), alt = "", style = IconDrawing()) },
    };
    let shape = if round { IconButtonBoxShape::Round } else { IconButtonBoxShape::Square };
    let mut content = vec![glyph_el];
    content.extend(children);
    let mut button = pressable(content, move || {
        used.set(!switches);
        on_press.run();
    })
    .on_hover(move |over| {
        hovered.set(over);
        if !over {
            used.set(false);
        }
    })
    .with_style(IconButtonBox().size(size).shape(shape).open(open.map(|o| if o { IconButtonBoxOpen::On } else { IconButtonBoxOpen::Off })))
    .test_id(test_id)
    .a11y_label(label);
    if switches {
        button = button
            .a11y_state(move || if active.get() { AccessibilityTraits::PRESSED } else { AccessibilityTraits::UNPRESSED });
    }
    ui! {
        Tooltip(label = hint, side = side) { button }
    }
}
