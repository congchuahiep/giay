// ui/button.rs
use freya::animation::*;
use freya::prelude::*;

pub use freya::components::Button;

/// Scale applied to a pressed button unless a call site chooses another value.
const DEFAULT_PRESS_SCALE: f32 = 0.97;

/// Adds a scale animation to a [`Button`] while it is pressed.
pub trait PressScaleExt: Sized {
    /// Wraps the button into an element that scales to `scale` while pressed.
    fn press_scale(self) -> PressScale;
}

impl PressScaleExt for Button {
    fn press_scale(self) -> PressScale {
        PressScale {
            inner: self,
            scale: DEFAULT_PRESS_SCALE,
        }
    }
}

/// A button that scales while pressed.
#[derive(Clone, PartialEq)]
pub struct PressScale {
    inner: Button,
    scale: f32,
}

impl Component for PressScale {
    fn render(&self) -> impl IntoElement {
        let mut pressing = use_state(|| false);

        let target = self.scale;

        let scale = use_animation_transition(pressing, move |from: bool, to: bool| {
            AnimNum::new(
                if from { target } else { 1.0 },
                if to { target } else { 1.0 },
            )
            .time(120)
        });

        let on_pointer_down = move |_: Event<PointerEventData>| {
            pressing.set_if_modified(true);
        };
        let on_global_pointer_up = move |_: Event<PointerEventData>| {
            pressing.set_if_modified(false);
        };

        rect()
            .scale(scale.read().value())
            .on_pointer_down(on_pointer_down)
            .on_global_pointer_up(on_global_pointer_up)
            .child(self.inner.clone())
    }

    fn render_key(&self) -> DiffKey {
        self.inner.render_key()
    }
}
