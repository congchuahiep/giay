//! Element-first attachment for behaviors.

use freya::prelude::EventHandlersExt;

/// A behavior that wires its listeners onto an element.
pub trait AttachBehavior<T> {
    /// Returns `element` with the behavior's listeners attached.
    fn attach_to(&self, element: T) -> T;
}

/// Attaches behaviors to an element after it is built.
pub trait AttachExt: EventHandlersExt {
    /// Attaches `behavior` to this element.
    fn attach<B>(self, behavior: B) -> Self
    where
        B: AttachBehavior<Self>,
    {
        behavior.attach_to(self)
    }
}

impl<T> AttachExt for T where T: EventHandlersExt {}
