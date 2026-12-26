//! The overlay a selected block draws over its own content.

use freya::prelude::*;

/// Radius of the selection fill and focus ring around a block, in pixels.
const BLOCK_CORNER_RADIUS: f32 = 8.;

/// Width of the focus ring around a void block, in pixels.
const FOCUS_RING_WIDTH: f32 = 2.;

/// The overlay a block draws over itself when it is selected as a whole.
///
/// `size` is the measured size of the block the overlay covers. `is_selected`
/// fills the overlay with [`ColorRole::TextHighlight`]; `is_focused` draws a
/// [`ColorRole::Primary`] border outside the block. Returns `None` when neither
/// is set. The overlay ignores pointer events, so clicks still reach the block
/// beneath it.
pub fn block_selection_overlay(
    theme: &Theme,
    size: Size2D,
    is_selected: bool,
    is_focused: bool,
) -> Option<Element> {
    if (!is_selected && !is_focused) || size.width <= 0. || size.height <= 0. {
        return None;
    }

    let mut overlay = rect()
        .position(Position::new_absolute().top(0.).left(0.))
        .width(Size::px(size.width))
        .height(Size::px(size.height))
        .corner_radius(BLOCK_CORNER_RADIUS)
        .interactive(false);
    if is_selected {
        overlay = overlay.background(theme.color(ColorRole::TextHighlight));
    }
    if is_focused {
        overlay = overlay.border(
            Border::new()
                .fill(theme.color(ColorRole::Primary))
                .width(FOCUS_RING_WIDTH)
                .alignment(BorderAlignment::Outer),
        );
    }

    Some(overlay.into_element())
}
