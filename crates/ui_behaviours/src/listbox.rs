//! A listbox: the highlighted item inside a list and the arrow keys that move
//! it.

use freya::prelude::*;

/// The direction one arrow key moves the highlighted item.
#[derive(Clone, Copy)]
enum Direction {
    Previous,
    Next,
}

/// A list of `len` items with one highlighted item.
#[derive(Clone, Copy, PartialEq)]
pub struct Listbox {
    len: usize,
    highlighted: State<usize>,
}

impl Listbox {
    /// Attaches an arrow-key listener that moves the highlight and consumes
    /// handled keys. Existing key-down handlers run before this one.
    pub fn attach<T>(&self, element: T) -> T
    where
        T: EventHandlersExt,
    {
        let listbox = *self;
        element.on_key_down(
            EventHandler::new(move |event: Event<KeyboardEventData>| {
                if listbox.handle_key(&event.key, &event.modifiers) {
                    event.stop_propagation();
                    event.prevent_default();
                }
            })
            .stacked(),
        )
    }

    /// Moves the highlight to `index`, or to the first item when there is none.
    pub fn focus(&self, index: Option<usize>) {
        let mut highlighted = self.highlighted;
        let index = index.unwrap_or(0).min(self.len.saturating_sub(1));
        highlighted.set_if_modified(index);
    }

    /// Handles ArrowUp and ArrowDown directly from `key` and `modifiers`,
    /// wrapping at both ends, and reports whether the key was handled.
    pub fn handle_key(&self, key: &Key, modifiers: &Modifiers) -> bool {
        if self.len == 0 || !modifiers.is_empty() {
            return false;
        }

        let direction = if *key == Key::Named(NamedKey::ArrowUp) {
            Direction::Previous
        } else if *key == Key::Named(NamedKey::ArrowDown) {
            Direction::Next
        } else {
            return false;
        };

        let current = (*self.highlighted.peek()).min(self.len - 1);
        let mut highlighted = self.highlighted;
        highlighted.set_if_modified(step(current, self.len, direction));
        true
    }

    /// The highlighted index, or `None` when the list is empty.
    pub fn highlighted(&self) -> Option<usize> {
        if self.len == 0 {
            return None;
        }
        Some((*self.highlighted.read()).min(self.len - 1))
    }
}

/// A listbox over `len` items whose first item is highlighted.
pub fn use_listbox(len: usize) -> Listbox {
    Listbox { len, highlighted: use_state(|| 0) }
}

/// The index next to `current` in a list of `len` items, wrapping at both ends.
fn step(current: usize, len: usize, direction: Direction) -> usize {
    match direction {
        Direction::Previous => (current + len - 1) % len,
        Direction::Next => (current + 1) % len,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn next_moves_down_and_wraps() {
        assert_eq!(step(0, 3, Direction::Next), 1);
        assert_eq!(step(2, 3, Direction::Next), 0);
    }

    #[test]
    fn previous_moves_up_and_wraps() {
        assert_eq!(step(2, 3, Direction::Previous), 1);
        assert_eq!(step(0, 3, Direction::Previous), 2);
    }

    #[test]
    fn a_single_item_stays_highlighted() {
        assert_eq!(step(0, 1, Direction::Next), 0);
        assert_eq!(step(0, 1, Direction::Previous), 0);
    }
}
