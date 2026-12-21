//! Where the caret and the blocks sit in the window.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use freya::elements::paragraph::{ParagraphCursorExt, ParagraphHolder};
use freya::prelude::*;
use freya::torin::prelude::Point2D;

use crate::model::{BlockId, GraphemeOffset, grapheme_to_utf16};

/// The measured paragraph of the block holding the caret and the window-space
/// origin of every block's paragraph.
///
/// Measurements are recorded while the block list draws. Reading `revision`
/// subscribes to geometry changes after layout or scrolling.
#[derive(Clone)]
pub struct CaretSelection {
    /// Shared measurements filled by the block list.
    inner: Rc<RefCell<Measured>>,
    /// Counter incremented when the caret block's paragraph is laid out or moved.
    revision: State<u64>,
}

#[derive(Default)]
struct Measured {
    /// The block holding the caret and its measured paragraph.
    caret: Option<(BlockId, ParagraphHolder)>,
    /// Window-space origin of each block's paragraph, keyed by block.
    origins: HashMap<BlockId, Point2D>,
}

impl CaretSelection {
    /// Creates an empty handle whose revision state belongs to the current
    /// component scope.
    pub fn new() -> Self {
        Self { inner: Rc::new(RefCell::new(Measured::default())), revision: State::create(0) }
    }
}

impl CaretSelection {
    /// The window-space rect of the caret at grapheme `offset` in `block`.
    pub fn caret(&self, block: BlockId, offset: GraphemeOffset, text: &str) -> Option<Area> {
        let measured = self.inner.borrow();
        let (caret_block, holder) = measured.caret.as_ref()?;
        if *caret_block != block {
            return None;
        }

        let origin = measured.origins.get(&block)?;
        let holder = holder.0.borrow();
        let inner = holder.as_ref()?;
        let rect = inner.paragraph.measured_cursor_rect(text, grapheme_to_utf16(text, offset))?;
        let scale = inner.scale_factor as f32;

        Some(Area::new(
            Point2D::new(
                origin.x + (inner.padding.left() + rect.left) / scale,
                origin.y + (inner.padding.top() + rect.top) / scale,
            ),
            Size2D::new(0., (rect.bottom - rect.top) / scale),
        ))
    }
}

impl CaretSelection {
    /// Stores `holder` as the measured paragraph of the caret block `block`.
    pub(crate) fn remember_holder(&self, block: BlockId, holder: ParagraphHolder) {
        self.inner.borrow_mut().caret = Some((block, holder));
    }

    /// Stores the window-space origin of `block`'s paragraph and bumps the
    /// revision when `block` holds the caret.
    pub(crate) fn remember_origin(&self, block: BlockId, origin: Point2D, caret: bool) {
        self.inner.borrow_mut().origins.insert(block, origin);

        if caret {
            let mut revision = self.revision;
            let next = (*revision.peek()).wrapping_add(1);
            revision.set(next);
        }
    }

    /// Counter that changes when the caret block's measured paragraph changes.
    pub(crate) fn revision(&self) -> State<u64> {
        self.revision
    }
}

impl Default for CaretSelection {
    fn default() -> Self {
        Self::new()
    }
}

impl PartialEq for CaretSelection {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.inner, &other.inner)
    }
}
