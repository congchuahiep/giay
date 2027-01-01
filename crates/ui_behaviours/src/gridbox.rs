//! A gridbox: the highlighted cell inside a grid and the arrow keys that
//! move it.

use freya::prelude::*;

use crate::utils::attach::AttachBehavior;

/// The direction one arrow key moves the highlighted cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Direction {
    Left,
    Right,
    Up,
    Down,
}

/// A grid of `len` cells with one highlighted cell.
#[derive(Clone, Copy, PartialEq)]
pub struct Gridbox {
    len: usize,
    columns: usize,
    highlighted: State<usize>,
}

impl Gridbox {
    /// Attaches an arrow-key listener that moves the highlight and consumes
    /// handled keys. Existing key-down handlers run before this one.
    pub fn attach<T>(&self, element: T) -> T
    where
        T: EventHandlersExt,
    {
        self.attach_to(element)
    }

    /// Moves the highlight to `index`, or to the first cell when there is none.
    pub fn focus(&self, index: Option<usize>) {
        let mut highlighted = self.highlighted;
        let index = index.unwrap_or(0).min(self.len.saturating_sub(1));
        highlighted.set_if_modified(index);
    }

    /// Handles the arrow keys directly from `key` and `modifiers` and reports
    /// whether the key was handled. Left and right wrap across the grid; up
    /// and down stay in the same column when that column has no cell in the
    /// next row.
    #[must_use]
    pub fn handle_key(&self, key: &Key, modifiers: &Modifiers) -> bool {
        if self.len == 0 || self.columns == 0 || !modifiers.is_empty() {
            return false;
        }

        let direction = if *key == Key::Named(NamedKey::ArrowLeft) {
            Direction::Left
        } else if *key == Key::Named(NamedKey::ArrowRight) {
            Direction::Right
        } else if *key == Key::Named(NamedKey::ArrowUp) {
            Direction::Up
        } else if *key == Key::Named(NamedKey::ArrowDown) {
            Direction::Down
        } else {
            return false;
        };

        let current = (*self.highlighted.peek()).min(self.len - 1);
        let next = next_index(current, self.len, self.columns, direction);
        let mut highlighted = self.highlighted;
        highlighted.set_if_modified(next);
        true
    }

    /// The highlighted cell index, or `None` when the grid is empty.
    #[must_use]
    pub fn highlighted(&self) -> Option<usize> {
        if self.len == 0 {
            return None;
        }
        Some((*self.highlighted.read()).min(self.len - 1))
    }
}

impl<T> AttachBehavior<T> for Gridbox
where
    T: EventHandlersExt,
{
    fn attach_to(&self, element: T) -> T {
        let gridbox = *self;
        element.on_key_down(
            EventHandler::new(move |event: Event<KeyboardEventData>| {
                if gridbox.handle_key(&event.key, &event.modifiers) {
                    event.stop_propagation();
                    event.prevent_default();
                }
            })
            .stacked(),
        )
    }
}

/// A gridbox over `len` cells in `columns` equal columns whose first cell is
/// highlighted. A column count of zero is treated as one column.
#[must_use]
pub fn use_gridbox(len: usize, columns: usize) -> Gridbox {
    Gridbox { len, columns: columns.max(1), highlighted: use_state(|| 0) }
}

/// The index next to `current` in a grid of `len` cells with `columns` columns.
fn next_index(current: usize, len: usize, columns: usize, direction: Direction) -> usize {
    match direction {
        Direction::Left => (current + len - 1) % len,
        Direction::Right => (current + 1) % len,
        Direction::Up => current.checked_sub(columns).unwrap_or(current),
        Direction::Down => {
            current.checked_add(columns).filter(|next| *next < len).unwrap_or(current)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn left_and_right_wrap_across_the_grid() {
        assert_eq!(next_index(0, 9, 6, Direction::Right), 1);
        assert_eq!(next_index(8, 9, 6, Direction::Right), 0);
        assert_eq!(next_index(0, 9, 6, Direction::Left), 8);
        assert_eq!(next_index(5, 9, 6, Direction::Left), 4);
    }

    #[test]
    fn up_and_down_move_by_one_row() {
        assert_eq!(next_index(0, 9, 6, Direction::Down), 6);
        assert_eq!(next_index(1, 9, 6, Direction::Down), 7);
        assert_eq!(next_index(2, 9, 6, Direction::Down), 8);
        assert_eq!(next_index(6, 9, 6, Direction::Up), 0);
        assert_eq!(next_index(8, 9, 6, Direction::Up), 2);
    }

    #[test]
    fn up_and_down_stay_when_the_next_row_has_no_cell() {
        assert_eq!(next_index(0, 9, 6, Direction::Up), 0);
        assert_eq!(next_index(3, 9, 6, Direction::Down), 3);
        assert_eq!(next_index(5, 9, 6, Direction::Down), 5);
    }

    #[test]
    fn a_single_cell_stays_highlighted() {
        assert_eq!(next_index(0, 1, 6, Direction::Left), 0);
        assert_eq!(next_index(0, 1, 6, Direction::Right), 0);
        assert_eq!(next_index(0, 1, 6, Direction::Up), 0);
        assert_eq!(next_index(0, 1, 6, Direction::Down), 0);
    }
}
