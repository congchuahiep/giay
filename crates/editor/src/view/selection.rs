//! Shared visuals for blocks: selection fill and focus ring.

use freya::prelude::*;
use theme::{Theme, ThemeColor};

/// Padding between a block's hit shell and its body, in pixels.
pub(super) const HIT_SHELL_PADDING: f32 = 4.;

/// Width of a focus ring around a block, in pixels.
const FOCUS_RING_WIDTH: f32 = 2.;

/// Distance between a block's content and its focus ring, in pixels.
const FOCUS_RING_OFFSET: f32 = 2.;

/// Radius of the selection fill and focus ring, in pixels.
///
/// Matches the two-pixel distance between a block's content and focus box.
const CORNER_RADIUS: f32 = FOCUS_RING_OFFSET;

/// The selection highlight over a block's drawn surface.
///
/// `size` is the measured size of the surface the highlight covers. Returns
/// `None` when either side is zero. The overlay ignores pointer events.
pub fn block_selection_fill(theme: &Theme, size: Size2D) -> Option<Rect> {
    block_selection_fill_at(theme, size, 0., 0.)
}

/// The selection highlight offset by `(x, y)` within its parent.
pub(super) fn block_selection_fill_at(theme: &Theme, size: Size2D, x: f32, y: f32) -> Option<Rect> {
    if size.width <= 0. || size.height <= 0. {
        return None;
    }

    Some(
        rect()
            .position(Position::new_absolute().top(y).left(x))
            .width(Size::px(size.width))
            .height(Size::px(size.height))
            .corner_radius(CORNER_RADIUS)
            .background(theme.color(ThemeColor::BgHighlight))
            .interactive(false),
    )
}

/// The focus ring around a block's own content.
///
/// `size` is the measured size of the content surface. The ring is rounded and
/// sits [`FOCUS_RING_OFFSET`] pixels outside that surface. A block without
/// children has equal focus and paint boxes. A block with children has a paint
/// box covering its whole body, including children, and a focus box covering
/// only the block's own content. The ring ignores pointer events.
pub fn focus_ring(theme: &Theme, size: Size2D) -> Rect {
    let mut ring = rect()
        .position(Position::new_absolute().top(-FOCUS_RING_OFFSET).left(-FOCUS_RING_OFFSET))
        .width(Size::px((size.width + FOCUS_RING_OFFSET * 2.).max(0.)))
        .height(Size::px((size.height + FOCUS_RING_OFFSET * 2.).max(0.)))
        .corner_radius(CORNER_RADIUS)
        .interactive(false);
    if size.width > 0. && size.height > 0. {
        ring = ring.border(
            Border::new()
                .fill(theme.color(ThemeColor::Focus))
                .width(FOCUS_RING_WIDTH)
                .alignment(BorderAlignment::Outer),
        );
    }
    ring
}
