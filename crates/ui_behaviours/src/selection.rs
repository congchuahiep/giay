//! A selection: the single value a control currently has chosen.
//!
//! TODO: add `MultiSelection<T>` for multi-select controls.

use super::binding::Binding;

/// One chosen value over a binding of optional values.
#[derive(Clone)]
pub struct Selection<T> {
    binding: Binding<Option<T>>,
}

impl<T: Clone + PartialEq + 'static> Selection<T> {
    /// Clears the chosen value.
    pub fn clear(&self) {
        self.binding.set(None);
    }

    /// Whether `value` is the chosen value.
    pub fn is_selected(&self, value: &T) -> bool {
        self.value().as_ref() == Some(value)
    }

    /// Chooses `value`.
    pub fn select(&self, value: T) {
        self.binding.set(Some(value));
    }

    /// A clone of the chosen value, or `None` when nothing is chosen.
    pub fn value(&self) -> Option<T> {
        self.binding.value()
    }
}

/// A single selection over `binding`.
pub fn use_selection<T: Clone + PartialEq + 'static>(binding: Binding<Option<T>>) -> Selection<T> {
    Selection { binding }
}
