//! A hover state: whether the pointer is over an element.

use freya::prelude::*;

use crate::utils::attach::AttachBehavior;

/// Whether a pointer is over the element it is attached to.
#[derive(Clone, Copy, PartialEq)]
pub struct Hover {
    hovered: State<bool>,
}

impl Hover {
    /// Attaches pointer enter and leave listeners that update the hover state.
    pub fn attach<T>(&self, element: T) -> T
    where
        T: EventHandlersExt,
    {
        self.attach_to(element)
    }

    /// Whether the pointer is currently over the attached element.
    pub fn is_hovered(&self) -> bool {
        *self.hovered.read()
    }
}

impl<T> AttachBehavior<T> for Hover
where
    T: EventHandlersExt,
{
    fn attach_to(&self, element: T) -> T {
        let hover = *self;
        element
            .on_pointer_enter(move |_: Event<PointerEventData>| {
                let mut hovered = hover.hovered;
                hovered.set_if_modified(true);
            })
            .on_pointer_leave(move |_: Event<PointerEventData>| {
                let mut hovered = hover.hovered;
                hovered.set_if_modified(false);
            })
    }
}

/// A hover state starting outside the element.
pub fn use_hover() -> Hover {
    Hover { hovered: use_state(|| false) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::AttachExt;
    use freya_testing::prelude::*;

    const HOVERED: Color = Color::from_rgb(17, 88, 143);
    const IDLE: Color = Color::from_rgb(88, 143, 17);

    fn app() -> impl IntoElement {
        let hover = use_hover();
        rect()
            .width(Size::px(100.))
            .height(Size::px(100.))
            .background(if hover.is_hovered() { HOVERED } else { IDLE })
            .attach(hover)
    }

    fn area_with_color(runner: &TestingRunner, color: Color) -> Option<Area> {
        runner.find(|node, element| {
            Rect::try_downcast(element)
                .filter(|rect| rect.style.background.as_color() == Some(color))
                .map(|_| node.layout().area)
        })
    }

    #[test]
    fn pointer_enter_and_leave_update_the_hover_state() {
        let (mut runner, _) = TestingRunner::new(app, (200., 200.).into(), |_| {}, 1.);
        runner.sync_and_update();
        assert!(area_with_color(&runner, IDLE).is_some());
        assert!(area_with_color(&runner, HOVERED).is_none());

        runner.move_cursor_to((50., 50.));
        runner.sync_and_update();
        assert!(area_with_color(&runner, HOVERED).is_some());

        runner.move_cursor_to((150., 150.));
        runner.sync_and_update();
        assert!(area_with_color(&runner, IDLE).is_some());
        assert!(area_with_color(&runner, HOVERED).is_none());
    }
}
