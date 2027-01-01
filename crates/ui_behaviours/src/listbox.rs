//! A listbox: the highlighted item inside a list and the keys that move it.

use freya::prelude::*;

use crate::utils::attach::AttachBehavior;

/// Number of items PageUp and PageDown move by before a page size is set.
const DEFAULT_PAGE_SIZE: usize = 10;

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
    page_size: usize,
    highlighted: State<usize>,
}

impl Listbox {
    /// The same listbox whose PageUp and PageDown move by `rows` items.
    pub fn with_page_size(mut self, rows: usize) -> Self {
        self.page_size = rows.max(1);
        self
    }
}

impl Listbox {
    /// Attaches a key-down listener that moves the highlight and consumes
    /// handled keys. Existing key-down handlers run before this one.
    pub fn attach<T>(&self, element: T) -> T
    where
        T: EventHandlersExt,
    {
        self.attach_to(element)
    }

    /// Moves the highlight to `index`, or to the first item when there is none.
    pub fn focus(&self, index: Option<usize>) {
        let mut highlighted = self.highlighted;
        let index = index.unwrap_or(0).min(self.len.saturating_sub(1));
        highlighted.set_if_modified(index);
    }

    /// Handles ArrowUp, ArrowDown, Home, End, PageUp and PageDown directly from
    /// `key` and `modifiers`, and reports whether the key was handled. Arrow
    /// keys wrap at both ends; the other keys stop at the list edges.
    pub fn handle_key(&self, key: &Key, modifiers: &Modifiers) -> bool {
        if self.len == 0 || !modifiers.is_empty() {
            return false;
        }

        let current = (*self.highlighted.peek()).min(self.len - 1);
        let Some(next) = target_index(current, self.len, self.page_size, key) else {
            return false;
        };
        let mut highlighted = self.highlighted;
        highlighted.set_if_modified(next);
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

impl<T> AttachBehavior<T> for Listbox
where
    T: EventHandlersExt,
{
    fn attach_to(&self, element: T) -> T {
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
}

/// A listbox over `len` items whose first item is highlighted.
pub fn use_listbox(len: usize) -> Listbox {
    Listbox { len, page_size: DEFAULT_PAGE_SIZE, highlighted: use_state(|| 0) }
}

/// The index next to `current` in a list of `len` items, wrapping at both ends.
fn step(current: usize, len: usize, direction: Direction) -> usize {
    match direction {
        Direction::Previous => (current + len - 1) % len,
        Direction::Next => (current + 1) % len,
    }
}

/// The index `key` moves `current` to in a list of `len` items.
fn target_index(current: usize, len: usize, page_size: usize, key: &Key) -> Option<usize> {
    match key {
        Key::Named(NamedKey::ArrowUp) => Some(step(current, len, Direction::Previous)),
        Key::Named(NamedKey::ArrowDown) => Some(step(current, len, Direction::Next)),
        Key::Named(NamedKey::Home) => Some(0),
        Key::Named(NamedKey::End) => Some(len - 1),
        Key::Named(NamedKey::PageUp) => Some(current.saturating_sub(page_size)),
        Key::Named(NamedKey::PageDown) => Some(current.saturating_add(page_size).min(len - 1)),
        _ => None,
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

    #[test]
    fn home_and_end_move_to_the_list_edges() {
        assert_eq!(target_index(4, 10, 5, &Key::Named(NamedKey::Home)), Some(0));
        assert_eq!(target_index(4, 10, 5, &Key::Named(NamedKey::End)), Some(9));
    }

    #[test]
    fn page_keys_move_by_the_page_size_and_clamp() {
        assert_eq!(target_index(4, 10, 5, &Key::Named(NamedKey::PageUp)), Some(0));
        assert_eq!(target_index(4, 10, 5, &Key::Named(NamedKey::PageDown)), Some(9));
        assert_eq!(target_index(8, 20, 5, &Key::Named(NamedKey::PageDown)), Some(13));
        assert_eq!(target_index(2, 2, 5, &Key::Named(NamedKey::PageUp)), Some(0));
        assert_eq!(target_index(0, 2, 5, &Key::Named(NamedKey::PageUp)), Some(0));
        assert_eq!(target_index(1, 2, 5, &Key::Named(NamedKey::PageDown)), Some(1));
    }

    #[test]
    fn an_unhandled_key_moves_nothing() {
        assert_eq!(target_index(4, 10, 5, &Key::Named(NamedKey::Enter)), None);
    }
}
