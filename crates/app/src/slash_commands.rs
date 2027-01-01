//! The slash items the app offers: block creation and block actions.

use editor::{BlockAttrs, Editor};
use freya::{
    clipboard::{Clipboard, TransferData},
    prelude::*,
};
use kubai_icons_freya::{KubaiIcon, line};
use slash_command::SlashItem;

/// The app's slash items, in menu order.
pub fn items() -> Vec<SlashItem> {
    vec![
        SlashItem::create_block(
            "Text",
            "Plain text block",
            icon(line::case_sensitive()),
            block_paragraph::KIND,
            BlockAttrs::default(),
        ),
        SlashItem::create_block(
            "Heading 1",
            "Large heading",
            icon(line::heading_1()),
            block_heading::KIND,
            BlockAttrs::from_number(block_heading::LEVEL, 1),
        )
        .with_shortcut("#"),
        SlashItem::create_block(
            "Heading 2",
            "Medium heading",
            icon(line::heading_2()),
            block_heading::KIND,
            BlockAttrs::from_number(block_heading::LEVEL, 2),
        )
        .with_shortcut("##"),
        SlashItem::create_block(
            "Heading 3",
            "Small heading",
            icon(line::heading_3()),
            block_heading::KIND,
            BlockAttrs::from_number(block_heading::LEVEL, 3),
        )
        .with_shortcut("###"),
        SlashItem::create_block(
            "Quote",
            "Quote block",
            icon(line::quote()),
            block_quote::KIND,
            BlockAttrs::default(),
        )
        .with_shortcut(">"),
        SlashItem::create_block(
            "Callout",
            "Callout block",
            icon(line::lightbulb()),
            block_callout::KIND,
            BlockAttrs::default(),
        ),
        SlashItem::create_block(
            "Bullet list",
            "Bullet list item",
            icon(line::list()),
            block_list::BULLET,
            BlockAttrs::default(),
        )
        .with_shortcut("-"),
        SlashItem::create_block(
            "Numbered list",
            "Numbered list item",
            icon(line::list_ordered()),
            block_list::NUMBERED,
            BlockAttrs::default(),
        )
        .with_shortcut("1."),
        SlashItem::create_block(
            "Task list",
            "Checkbox item",
            icon(line::list_todo()),
            block_list::TASK,
            BlockAttrs::from_flag(block_list::CHECKED, false),
        )
        .with_shortcut("[ ]"),
        SlashItem::create_block(
            "Code block",
            "Code block",
            icon(line::code()),
            block_code::KIND,
            BlockAttrs::from_text(block_code::LANGUAGE, block_code::DEFAULT_LANGUAGE),
        )
        .with_shortcut("```"),
        SlashItem::create_block(
            "Divider",
            "Horizontal divider",
            icon(line::minus()),
            block_divider::KIND,
            BlockAttrs::default(),
        )
        .with_shortcut("---"),
        SlashItem::create_block(
            "Image",
            "Image block",
            icon(line::image()),
            block_image::KIND,
            BlockAttrs::default(),
        ),
        SlashItem::create_block(
            "Table of contents",
            "Table of contents",
            icon(line::table_of_contents()),
            block_toc::KIND,
            BlockAttrs::default(),
        ),
        SlashItem::action(
            "Duplicate",
            "Duplicate the current block",
            icon(line::copy()),
            duplicate_block,
        ),
        SlashItem::action("Delete", "Delete the current block", icon(line::delete()), delete_block),
        SlashItem::action(
            "Copy block ID",
            "Copy the current block ID",
            icon(line::id_badge()),
            copy_block_id,
        ),
        SlashItem::action("Mention", "Mention a person", icon(line::at_sign()), mention)
            .with_shortcut("@"),
    ]
}

fn icon(icon: &'static line::Icon) -> Element {
    KubaiIcon::line(icon).size(18.).animated(true).into_element()
}

/// Duplicate the block at the caret, including its children.
fn duplicate_block(editor: &mut Editor) {
    let block = editor.caret().block_id;
    let _ = editor.transaction().duplicate_block(block);
}

/// Delete the block at the caret and move the caret to the returned point.
fn delete_block(editor: &mut Editor) {
    let block = editor.caret().block_id;
    let point = editor.transaction().delete_block(block);
    if let Some(point) = point {
        editor.place_caret(point, false);
        editor.refocus_at_selection();
    }
}

/// Copy the block ID at the caret to the clipboard.
fn copy_block_id(editor: &mut Editor) {
    let id = editor.caret().block_id.get().to_string();
    Clipboard::set_deferred(TransferData::text(id));
}

/// Insert `@` at the caret to open the mention menu.
fn mention(editor: &mut Editor) {
    let mut tx = editor.transaction();
    tx.insert_text_at_selection("@");
}

#[cfg(test)]
mod tests {
    use super::*;
    use editor::{BlockData, BlockType, Document, GraphemeOffset, Point, Schema};

    const TEXT: BlockType = BlockType::new("paragraph");

    fn editor(texts: &[&str]) -> Editor {
        Editor::new(
            Document::from_blocks(texts.iter().map(|text| BlockData::from_text(TEXT, text))),
            Schema::new(TEXT),
        )
    }

    #[test]
    fn items_cover_every_block_and_action() {
        let titles = items().iter().map(|item| item.title).collect::<Vec<_>>();

        assert_eq!(
            titles,
            [
                "Text",
                "Heading 1",
                "Heading 2",
                "Heading 3",
                "Quote",
                "Callout",
                "Bullet list",
                "Numbered list",
                "Task list",
                "Code block",
                "Divider",
                "Image",
                "Table of contents",
                "Duplicate",
                "Delete",
                "Copy block ID",
                "Mention",
            ]
        );
    }

    #[test]
    fn block_items_carry_their_markdown_shortcuts() {
        let items = items();
        let shortcut = |title: &str| {
            items.iter().find(|item| item.title == title).and_then(|item| item.shortcut)
        };

        assert_eq!(shortcut("Heading 1"), Some("#"));
        assert_eq!(shortcut("Heading 2"), Some("##"));
        assert_eq!(shortcut("Quote"), Some(">"));
        assert_eq!(shortcut("Task list"), Some("[ ]"));
        assert_eq!(shortcut("Code block"), Some("```"));
        assert_eq!(shortcut("Divider"), Some("---"));
        assert_eq!(shortcut("Mention"), Some("@"));
        assert_eq!(shortcut("Text"), None);
    }

    #[test]
    fn heading_and_code_items_carry_their_default_attributes() {
        let items = items();
        let heading = items.iter().find(|item| item.title == "Heading 2").expect("heading");
        let code = items.iter().find(|item| item.title == "Code block").expect("code");
        let task = items.iter().find(|item| item.title == "Task list").expect("task");

        assert!(matches!(
            &heading.action,
            slash_command::SlashAction::CreateBlock { kind, .. } if *kind == block_heading::KIND
        ));
        assert!(matches!(
            &code.action,
            slash_command::SlashAction::CreateBlock { attrs, .. } if attrs.text(block_code::LANGUAGE) == Some(block_code::DEFAULT_LANGUAGE)
        ));
        assert!(matches!(
            &task.action,
            slash_command::SlashAction::CreateBlock { attrs, .. } if attrs.flag(block_list::CHECKED) == Some(false)
        ));
    }

    #[test]
    fn duplicate_block_inserts_a_copy_after_the_current_block() {
        let mut state = editor(&["hello", "other"]);
        let first = state.document().blocks()[0].id();
        state.place_caret(Point { block_id: first, index: GraphemeOffset::ZERO }, false);

        duplicate_block(&mut state);

        let blocks = state.document().blocks();
        assert_eq!(blocks.len(), 3);
        assert_eq!(blocks[0].id(), first);
        assert_eq!(blocks[1].text_plain(), "hello");
        assert_ne!(blocks[1].id(), first);
        assert_eq!(blocks[2].text_plain(), "other");
    }

    #[test]
    fn delete_block_removes_the_current_block_and_moves_the_caret() {
        let mut state = editor(&["hello", "other"]);
        let second = state.document().blocks()[1].id();
        state.place_caret(Point { block_id: second, index: GraphemeOffset::ZERO }, false);

        delete_block(&mut state);

        let blocks = state.document().blocks();
        assert_eq!(blocks.len(), 1);
        assert_eq!(blocks[0].text_plain(), "hello");
        assert_eq!(state.caret().block_id, blocks[0].id());
        assert_eq!(state.caret().index, GraphemeOffset::new(5));
    }

    #[test]
    fn mention_inserts_an_at_sign() {
        let mut state = editor(&[""]);

        mention(&mut state);

        assert_eq!(state.document().blocks()[0].text_plain(), "@");
        assert_eq!(state.caret().index, GraphemeOffset::new(1));
    }
}
