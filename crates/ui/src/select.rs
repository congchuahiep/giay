//! A compact select: a trigger that opens a floating panel of choices.

use freya::prelude::*;
use theme::{ThemeColor, use_theme};
use ui_behaviours::{AttachExt, use_hover};

/// The distance between the trigger and the panel, in pixels.
const PANEL_GAP: f32 = 4.;

/// The padding inside the panel, in pixels.
const PANEL_PADDING: f32 = 6.;

/// The space between two choices, in pixels.
const OPTION_GAP: f32 = 2.;

/// A compact select: a trigger that opens a floating panel of choices.
#[derive(Clone, PartialEq)]
pub struct Select {
    trigger: Element,
    children: Vec<Element>,
    key: DiffKey,
}

impl Select {
    /// A select whose trigger is `trigger`, with no choices yet.
    pub fn new(trigger: impl Into<Element>) -> Self {
        Self { trigger: trigger.into(), children: Vec::new(), key: DiffKey::None }
    }
}

impl ChildrenExt for Select {
    fn children_mut(&mut self) -> &mut Vec<Element> {
        &mut self.children
    }
}

impl KeyExt for Select {
    fn key_mut(&mut self) -> &mut DiffKey {
        &mut self.key
    }
}

impl Component for Select {
    fn render(&self) -> impl IntoElement {
        let theme = use_theme();
        let theme = theme.read();
        let mut open = use_state(|| false);
        let hover = use_hover();
        let mut trigger_height = use_state(|| 0.0);

        let on_sized = move |event: Event<SizedEventData>| {
            trigger_height.set_if_modified(event.area.size.height);
        };
        let on_global_pointer_up = move |_: Event<PointerEventData>| open.set_if_modified(false);
        let on_global_key_down = move |event: Event<KeyboardEventData>| {
            if event.key == Key::Named(NamedKey::Escape) {
                open.set_if_modified(false);
            }
        };
        let on_press = move |event: Event<PressEventData>| {
            event.prevent_default();
            event.stop_propagation();
            open.toggle();
        };
        let close = move |_: Event<PressEventData>| open.set(false);

        let trigger = if *open.read() || hover.is_hovered() {
            theme.color(ThemeColor::BgHover)
        } else {
            Color::TRANSPARENT
        };

        rect()
            .on_sized(on_sized)
            .child(
                rect()
                    .cursor(CursorIcon::Pointer)
                    .on_press(on_press)
                    .on_global_pointer_up(on_global_pointer_up)
                    .on_global_key_down(on_global_key_down)
                    .padding(Gaps::new_all(4.))
                    .corner_radius(6.)
                    .background(trigger)
                    .child(self.trigger.clone())
                    .attach(hover),
            )
            .maybe_child(open().then(|| {
                Element::from(
                    rect()
                        .position(
                            Position::new_absolute().top(trigger_height() + PANEL_GAP).left(0.),
                        )
                        .layer(Layer::Overlay)
                        .background(theme.color(ThemeColor::BgPopup))
                        .backdrop_blur(32.)
                        .border(
                            Border::new()
                                .fill(theme.color(ThemeColor::Border))
                                .width(1.)
                                .alignment(BorderAlignment::Inner),
                        )
                        .corner_radius(10.)
                        .shadow(Shadow::new().y(6.).blur(18.).color((0, 0, 0, 0.25)))
                        .padding(Gaps::new_all(PANEL_PADDING))
                        .spacing(OPTION_GAP)
                        .on_press(close)
                        .children(self.children.clone()),
                )
            }))
    }

    fn render_key(&self) -> DiffKey {
        self.key.clone().or(self.default_key())
    }
}
