//! Finding the nearest caret across a block and its descendants.

use crate::editing::{Editor, Point};
use crate::layout::{nearest_caret_offset_in_paragraph, paragraph_line_areas};
use crate::model::BlockId;

use super::editor::BlockLayouts;

/// The nearest caret in `root` and its descendants to the window point `(x, y)`.
///
/// Blocks are visited in document order; a tie keeps the earlier block.
pub(super) fn nearest_caret_point_in_block_tree(
    editor: &Editor,
    layouts: &BlockLayouts,
    root: BlockId,
    x: f32,
    y: f32,
) -> Option<Point> {
    let mut best = None;
    visit(editor, layouts, root, x, y, &mut best);
    best.map(|(_, point)| point)
}

fn visit(
    editor: &Editor,
    layouts: &BlockLayouts,
    id: BlockId,
    x: f32,
    y: f32,
    best: &mut Option<(f32, Point)>,
) {
    let Some(block) = editor.document().block(id) else {
        return;
    };

    if !editor.is_void(id)
        && let Some(holder) = layouts.holder(id)
        && let Some(paragraph) = layouts.paragraph(id)
        && !paragraph_line_areas(&holder, paragraph).is_empty()
        && let Some(text) = editor.block_text(id)
        && let Some((index, distance)) =
            nearest_caret_offset_in_paragraph(&holder, paragraph, &text, x, y)
        && best.as_ref().is_none_or(|(closest, _)| distance < *closest)
    {
        *best = Some((distance, Point { block_id: id, index }));
    }

    for child in block.children() {
        visit(editor, layouts, child.id(), x, y, best);
    }
}
