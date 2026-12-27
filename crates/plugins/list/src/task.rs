//! The task list item: text with a checkbox.

use editor::{
    Block, BlockAttrs, BlockData, BlockParts, BlockPlugin, BlockRule, BlockType, Editor,
    HtmlElement, Plugin,
};
use freya::prelude::*;

use crate::html::{DATA_CHECKED, data_checked};
use crate::layout::item;

/// The kind of a task item.
pub const TASK: BlockType = BlockType::new("task");

/// The attribute a task item stores whether it is checked in.
pub const CHECKED: &str = "checked";

/// A task item: text with a checkbox.
pub struct Task;

impl Plugin for Task {
    fn block_at(&self) -> Option<&dyn BlockPlugin> {
        Some(self)
    }
}

impl BlockPlugin for Task {
    fn from_html(&self, element: &HtmlElement) -> Option<BlockData> {
        let checked = data_checked(element)?;

        (element.tag == "li").then(|| {
            BlockData::new(TASK, element.inlines.clone())
                .with_attrs(BlockAttrs::from_flag(CHECKED, checked))
        })
    }

    fn html(&self, block: &Block, inner: &str) -> String {
        let checked = is_checked(block);

        format!("<ul><li {DATA_CHECKED}=\"{checked}\">{inner}</li></ul>")
    }

    fn kind(&self) -> BlockType {
        TASK
    }

    fn render(&self, parts: BlockParts<'_>) -> Element {
        let checked = is_checked(parts.block);
        let marker = checkbox(parts.block, parts.state, checked);

        item(parts, marker)
    }

    fn rule(&self) -> BlockRule {
        BlockRule { is_continuation: true, ..BlockRule::default() }
    }
}

/// The checkbox a task item draws in its marker column, which toggles the item
/// when pressed.
fn checkbox(block: &Block, state: State<Editor>, checked: bool) -> Element {
    let attrs = block.attrs().clone().with_flag(CHECKED, !checked);
    let id = block.id();

    let on_press = move |_: Event<PressEventData>| {
        let mut state = state;
        let mut editor = state.write();
        let mut tx = editor.transaction();
        tx.set_block_attrs(id, attrs.clone());
    };

    Element::from(
        rect()
            .padding(Gaps::new(0., 6., 0., 0.))
            .cursor(CursorIcon::Pointer)
            .on_mouse_down(|event: Event<MouseEventData>| event.stop_propagation())
            .on_press(on_press)
            .child(Checkbox::new().selected(checked).size(16.)),
    )
}

/// Whether `block` is checked; a task item without the attribute is unchecked.
fn is_checked(block: &Block) -> bool {
    block.attrs().flag(CHECKED).unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use editor::{Document, GraphemeOffset, Point, Registry, Schema};

    /// The kind the editor falls back to.
    const TEXT: BlockType = BlockType::new("text");

    fn editor(blocks: &[(BlockType, BlockAttrs, &str)]) -> Editor {
        let mut schema = Schema::new(TEXT);
        schema.insert(TASK, Task.rule());

        Editor::new(
            Document::from_blocks(blocks.iter().map(|(kind, attrs, text)| {
                BlockData::from_text(*kind, text).with_attrs(attrs.clone())
            })),
            schema,
        )
    }

    fn element(tag: &str, attrs: &[(&str, &str)]) -> HtmlElement {
        HtmlElement {
            tag: tag.to_string(),
            attrs: attrs.iter().map(|(key, value)| (key.to_string(), value.to_string())).collect(),
            inlines: Vec::new(),
            children: Vec::new(),
        }
    }

    #[test]
    fn a_list_item_with_a_checked_attribute_is_a_task() {
        let checked = element("li", &[(DATA_CHECKED, "true")]);
        let unchecked = element("li", &[(DATA_CHECKED, "false")]);
        let bullet = element("li", &[("ordered", "false")]);

        assert_eq!(Task.from_html(&checked).unwrap().attrs.flag(CHECKED), Some(true));
        assert_eq!(Task.from_html(&unchecked).unwrap().attrs.flag(CHECKED), Some(false));
        assert!(Task.from_html(&bullet).is_none());
    }

    #[test]
    fn a_task_item_writes_its_state() {
        let editor = editor(&[
            (TASK, BlockAttrs::default(), "a"),
            (TASK, BlockAttrs::from_flag(CHECKED, true), "a"),
        ]);
        let blocks = editor.document().blocks();

        assert_eq!(Task.html(&blocks[0], "a"), "<ul><li data-checked=\"false\">a</li></ul>");
        assert_eq!(Task.html(&blocks[1], "a"), "<ul><li data-checked=\"true\">a</li></ul>");
    }

    #[test]
    fn enter_below_a_checked_task_starts_an_unchecked_one() {
        let mut editor = editor(&[(TASK, BlockAttrs::from_flag(CHECKED, true), "done")]);
        let id = editor.document().blocks()[0].id();
        editor.place_caret(Point { block_id: id, index: GraphemeOffset::new(4) }, false);
        {
            let mut tx = editor.transaction();
            tx.insert_newline_at_selection();
        }

        let blocks = editor.document().blocks();
        assert_eq!(blocks.len(), 2);
        assert_eq!(blocks[1].kind(), TASK);
        assert_eq!(blocks[1].attrs().flag(CHECKED), None);
    }

    #[test]
    fn a_checked_task_keeps_its_state_through_copy_and_paste() {
        let mut source = editor(&[(TASK, BlockAttrs::from_flag(CHECKED, true), "done")]);
        let id = source.document().blocks()[0].id();
        source.place_caret(Point { block_id: id, index: GraphemeOffset::ZERO }, false);
        source.place_caret(Point { block_id: id, index: GraphemeOffset::new(4) }, true);

        let registry = Registry::new(vec![Box::new(Task)]);
        let (plain, html) = registry.copy(&source).unwrap();

        let mut pasted = editor(&[(TASK, BlockAttrs::default(), "")]);
        let target = pasted.document().blocks()[0].id();
        pasted.place_caret(Point { block_id: target, index: GraphemeOffset::ZERO }, false);
        {
            let mut tx = pasted.transaction();
            registry.paste(&mut tx, &html);
        }

        let block = &pasted.document().blocks()[0];
        assert_eq!(plain, "done");
        assert_eq!(block.kind(), TASK);
        assert_eq!(block.attrs().flag(CHECKED), Some(true));
    }
}
