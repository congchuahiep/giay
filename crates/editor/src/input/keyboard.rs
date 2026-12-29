//! Routes keys to editor commands and layout-aware caret movement.

use freya::prelude::*;

use super::context::{CaretInputContext, ClipboardHost};
use crate::editing::Editor;
use crate::layout::{horizontal_target, vertical_target};
use crate::model::Mark;

/// Run the command a key means, if the editor has one for it.
///
/// The plugin of the block holding the caret sees the key first; a key it
/// handles stops there. Everything else reaches the table below, which is the
/// whole default key map: the row names the key, the arm names the command.
pub(crate) fn handle_key(
    editor: &mut Editor,
    key: &Key,
    modifiers: Modifiers,
    layout: Option<CaretInputContext<'_>>,
    clipboard: &dyn ClipboardHost,
) -> bool {
    let plugin = layout.as_ref().and_then(|layout| layout.plugin);
    let text_plugin = layout.as_ref().and_then(|layout| layout.text_plugin);
    if plugin.is_some_and(|plugin| plugin.on_key(editor, key, modifiers)) {
        return true;
    }

    let is_shift = modifiers.contains(Modifiers::SHIFT);
    let is_ctrl = modifiers.contains(Modifiers::CONTROL) || modifiers.contains(Modifiers::META);

    match key {
        Key::Named(NamedKey::Enter) if !is_shift => {
            let mut tx = editor.transaction();
            tx.insert_newline_at_selection();
        }

        Key::Named(NamedKey::Tab) if is_shift => {
            let mut tx = editor.transaction();
            tx.outdent_at_selection();
        }

        Key::Named(NamedKey::Tab) => {
            let mut tx = editor.transaction();
            tx.indent_at_selection();
        }

        Key::Named(NamedKey::Backspace) => {
            let mut tx = editor.transaction();
            tx.delete_backward_at_selection();
        }

        Key::Named(NamedKey::Delete) => {
            let mut tx = editor.transaction();
            tx.delete_forward_at_selection();
        }

        Key::Named(
            key @ (NamedKey::ArrowLeft | NamedKey::ArrowRight | NamedKey::Home | NamedKey::End),
        ) => {
            let neighbour = layout.as_ref().map(|layout| layout.neighbour);
            if let Some(point) = horizontal_target(editor, key, is_ctrl, neighbour, is_shift) {
                editor.place_caret(point, is_shift);
            }
            if let Some(layout) = &layout {
                layout.goal.clear();
            }
            return true;
        }

        Key::Named(key @ (NamedKey::ArrowUp | NamedKey::ArrowDown)) => {
            let Some(layout) = &layout else {
                return false;
            };
            if let Some((point, column)) = vertical_target(
                editor,
                key,
                layout.block,
                layout.paragraph_area,
                layout.holder,
                layout.neighbour,
                layout.goal.get(),
            ) {
                layout.goal.set(column);
                editor.place_caret(point, is_shift);
            }
            return true;
        }

        Key::Named(NamedKey::Escape) => editor.place_caret(editor.caret(), false),

        Key::Character(character) if is_ctrl => match character.to_ascii_lowercase().as_str() {
            "a" => editor.select_all(),
            "b" => {
                let mut tx = editor.transaction();
                tx.toggle_mark_at_selection(Mark::Bold);
            }
            "c" => clipboard.copy(editor),
            "e" => {
                let mut tx = editor.transaction();
                tx.toggle_mark_at_selection(Mark::Code);
            }
            "i" => {
                let mut tx = editor.transaction();
                tx.toggle_mark_at_selection(Mark::Italic);
            }
            "v" => clipboard.paste(),
            "x" => {
                let mut tx = editor.transaction();
                clipboard.cut(&mut tx);
            }
            _ => return false,
        },

        Key::Character(character) => {
            {
                let mut tx = editor.transaction();
                tx.insert_text_at_selection(character);
            }
            if let Some(plugin) = text_plugin {
                plugin.on_text(editor, character);
            }
        }

        _ => return false,
    }

    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editing::{Editor, Point, Transaction};
    use crate::input::{ClipboardHost, KeyPlugin};
    use crate::layout::GoalColumn;
    use crate::model::{
        Block, BlockAttrs, BlockData, BlockId, BlockRule, BlockType, Document, GraphemeOffset,
        Schema,
    };
    use crate::plugin::{Plugin, Registry};

    /// A kind the core knows nothing about.
    const TEXT: BlockType = BlockType::new("text");

    fn editor(blocks: &[(BlockType, &str)]) -> Editor {
        Editor::new(
            Document::from_blocks(
                blocks.iter().map(|(kind, text)| BlockData::from_text(*kind, text)),
            ),
            Schema::new(TEXT),
        )
    }

    fn ids(editor: &Editor) -> Vec<BlockId> {
        editor.document().blocks().iter().map(Block::id).collect()
    }

    /// A clipboard that reads and writes nothing.
    struct NoClipboard;

    impl ClipboardHost for NoClipboard {
        fn copy(&self, _editor: &Editor) {}
        fn cut(&self, _tx: &mut Transaction<'_>) {}
        fn paste(&self) {}
    }

    fn press(editor: &mut Editor, key: Key, modifiers: Modifiers) {
        handle_key(editor, &key, modifiers, None, &NoClipboard);
    }

    /// The key sent to `plugin` as the plugin of `block`.
    fn press_with_plugin(
        editor: &mut Editor,
        block: BlockId,
        plugin: &dyn KeyPlugin,
        key: Key,
    ) -> bool {
        let holder = ParagraphHolder::default();
        let goal = GoalColumn::default();
        let neighbour = |_: BlockId| None;

        handle_key(
            editor,
            &key,
            Modifiers::empty(),
            Some(CaretInputContext {
                block,
                paragraph_area: None,
                holder: &holder,
                neighbour: &neighbour,
                goal: &goal,
                plugin: Some(plugin),
                text_plugin: None,
            }),
            &NoClipboard,
        )
    }

    /// A plugin that handles Tab and leaves every other key alone.
    struct SwallowsTab;

    impl KeyPlugin for SwallowsTab {
        fn on_key(&self, _editor: &mut Editor, key: &Key, _modifiers: Modifiers) -> bool {
            matches!(key, Key::Named(NamedKey::Tab))
        }
    }

    #[test]
    fn a_key_the_plugin_handles_never_reaches_the_default_table() {
        let mut editor = editor(&[(TEXT, "hello")]);
        let id = ids(&editor)[0];

        let handled = press_with_plugin(&mut editor, id, &SwallowsTab, Key::Named(NamedKey::Tab));

        assert!(handled);
        assert_eq!(editor.document().block(id).unwrap().text_plain(), "hello");
    }

    #[test]
    fn a_key_the_plugin_declines_reaches_the_default_table() {
        let mut editor = editor(&[(TEXT, "hello")]);
        let id = ids(&editor)[0];
        editor.place_caret(Point { block_id: id, index: GraphemeOffset::new(5) }, false);

        let handled =
            press_with_plugin(&mut editor, id, &SwallowsTab, Key::Named(NamedKey::Backspace));

        assert!(handled);
        assert_eq!(editor.document().block(id).unwrap().text_plain(), "hell");
    }

    #[test]
    fn control_right_moves_to_the_end_of_the_next_word() {
        let mut editor = editor(&[(TEXT, "xin chào bạn")]);
        let id = ids(&editor)[0];
        editor.place_caret(Point { block_id: id, index: GraphemeOffset::ZERO }, false);

        press(&mut editor, Key::Named(NamedKey::ArrowRight), Modifiers::CONTROL);
        assert_eq!(editor.caret().index, GraphemeOffset::new(3));

        press(&mut editor, Key::Named(NamedKey::ArrowRight), Modifiers::CONTROL);
        assert_eq!(editor.caret().index, GraphemeOffset::new(8));
    }

    #[test]
    fn control_left_walks_back_over_words_and_spaces() {
        let mut editor = editor(&[(TEXT, "xin chào bạn")]);
        let id = ids(&editor)[0];
        editor.place_caret(Point { block_id: id, index: GraphemeOffset::new(12) }, false);

        press(&mut editor, Key::Named(NamedKey::ArrowLeft), Modifiers::CONTROL);
        assert_eq!(editor.caret().index, GraphemeOffset::new(9));

        press(&mut editor, Key::Named(NamedKey::ArrowLeft), Modifiers::CONTROL);
        assert_eq!(editor.caret().index, GraphemeOffset::new(4));
    }

    #[test]
    fn control_left_at_the_start_of_a_block_lands_at_the_end_of_the_previous_one() {
        let mut editor = editor(&[(TEXT, "one"), (TEXT, "two")]);
        let ids = ids(&editor);
        editor.place_caret(Point { block_id: ids[1], index: GraphemeOffset::ZERO }, false);

        press(&mut editor, Key::Named(NamedKey::ArrowLeft), Modifiers::CONTROL);

        assert_eq!(editor.caret(), Point { block_id: ids[0], index: GraphemeOffset::new(3) });
    }

    #[test]
    fn the_caret_steps_over_a_whole_grapheme() {
        let mut editor = editor(&[(TEXT, "👨‍👩‍👧‍👦b")]);
        let id = ids(&editor)[0];
        editor.place_caret(Point { block_id: id, index: GraphemeOffset::ZERO }, false);

        press(&mut editor, Key::Named(NamedKey::ArrowRight), Modifiers::empty());
        assert_eq!(editor.caret().index, GraphemeOffset::new(1));

        press(&mut editor, Key::Named(NamedKey::ArrowRight), Modifiers::empty());
        press(&mut editor, Key::Named(NamedKey::ArrowRight), Modifiers::empty());
        assert_eq!(editor.caret().index, GraphemeOffset::new(2));
    }

    #[test]
    fn moving_the_caret_into_another_block_asks_for_focus_there() {
        let mut editor = editor(&[(TEXT, "one"), (TEXT, "two")]);
        let ids = ids(&editor);
        editor.place_caret(Point { block_id: ids[0], index: GraphemeOffset::new(3) }, false);
        assert_eq!(editor.focus_request(), None);

        press(&mut editor, Key::Named(NamedKey::ArrowRight), Modifiers::empty());

        assert_eq!(editor.focus_request().map(|(block, _)| block), Some(ids[1]));
    }

    #[test]
    fn shift_left_across_blocks_selects_the_previous_grapheme_without_a_boundary_stop() {
        let mut editor = editor(&[(TEXT, "Xin chào"), (TEXT, "bạn")]);
        let ids = ids(&editor);
        let first = ids[0];
        let second = ids[1];
        editor.place_caret(Point { block_id: second, index: GraphemeOffset::new(1) }, false);

        press(&mut editor, Key::Named(NamedKey::ArrowLeft), Modifiers::SHIFT);
        assert_eq!(editor.caret(), Point { block_id: second, index: GraphemeOffset::ZERO });
        assert_eq!(
            editor.selection_range_in(second),
            Some(GraphemeOffset::ZERO..GraphemeOffset::new(1))
        );

        press(&mut editor, Key::Named(NamedKey::ArrowLeft), Modifiers::SHIFT);
        assert_eq!(editor.caret(), Point { block_id: first, index: GraphemeOffset::new(7) });
        assert_eq!(
            editor.selection_range_in(first),
            Some(GraphemeOffset::new(7)..GraphemeOffset::new(8))
        );
        assert_eq!(
            editor.selection_range_in(second),
            Some(GraphemeOffset::ZERO..GraphemeOffset::new(1))
        );

        press(&mut editor, Key::Named(NamedKey::ArrowRight), Modifiers::SHIFT);
        assert_eq!(editor.caret(), Point { block_id: first, index: GraphemeOffset::new(8) });
        assert_eq!(editor.selection_range_in(first), None);
        assert_eq!(
            editor.selection_range_in(second),
            Some(GraphemeOffset::ZERO..GraphemeOffset::new(1))
        );

        press(&mut editor, Key::Named(NamedKey::ArrowRight), Modifiers::SHIFT);
        assert_eq!(editor.caret(), Point { block_id: second, index: GraphemeOffset::new(1) });
        assert_eq!(editor.selection_range_in(first), None);
        assert_eq!(editor.selection_range_in(second), None);
    }

    #[test]
    fn shift_right_from_the_end_of_a_block_selects_the_first_grapheme_of_the_next_block() {
        let mut editor = editor(&[(TEXT, "Xin chào"), (TEXT, "bạn")]);
        let ids = ids(&editor);
        let first = ids[0];
        let second = ids[1];
        editor.place_caret(Point { block_id: first, index: GraphemeOffset::new(8) }, false);

        press(&mut editor, Key::Named(NamedKey::ArrowRight), Modifiers::SHIFT);

        assert_eq!(editor.caret(), Point { block_id: second, index: GraphemeOffset::new(1) });
        assert_eq!(editor.selection_range_in(first), None);
        assert_eq!(
            editor.selection_range_in(second),
            Some(GraphemeOffset::ZERO..GraphemeOffset::new(1))
        );
    }

    #[test]
    fn shift_arrows_skip_empty_text_blocks_when_extending_the_selection() {
        let mut editor = editor(&[(TEXT, "one"), (TEXT, ""), (TEXT, "two")]);
        let ids = ids(&editor);
        let first = ids[0];
        let last = ids[2];
        editor.place_caret(Point { block_id: last, index: GraphemeOffset::ZERO }, false);

        press(&mut editor, Key::Named(NamedKey::ArrowLeft), Modifiers::SHIFT);

        assert_eq!(editor.caret(), Point { block_id: first, index: GraphemeOffset::new(2) });
        assert_eq!(
            editor.selection_range_in(first),
            Some(GraphemeOffset::new(2)..GraphemeOffset::new(3))
        );
    }

    const HEADING: BlockType = BlockType::new("heading");
    const LEVEL: &str = "level";

    /// A plugin that turns a leading `# ` into a heading when space is typed.
    struct HashHeading;

    impl Plugin for HashHeading {
        fn on_text(&self, editor: &mut Editor, typed: &str) -> bool {
            if typed != " " {
                return false;
            }
            let block = editor.caret().block_id;
            let Some(text) = editor.block_text(block) else {
                return false;
            };
            if !text.starts_with("# ") {
                return false;
            }

            {
                let mut tx = editor.transaction();
                tx.set_block_kind(block, HEADING, BlockAttrs::from_number(LEVEL, 1));
                tx.remove_range(block, GraphemeOffset::ZERO..GraphemeOffset::new(2));
            }
            editor.place_caret(Point { block_id: block, index: GraphemeOffset::ZERO }, false);
            true
        }
    }

    /// A plugin whose text rule always tries to change the block.
    struct ForcingRule;

    impl Plugin for ForcingRule {
        fn on_text(&self, editor: &mut Editor, _typed: &str) -> bool {
            let block = editor.caret().block_id;
            {
                let mut tx = editor.transaction();
                tx.set_block_kind(block, HEADING, BlockAttrs::from_number(LEVEL, 1));
            }
            true
        }
    }

    /// A plugin that does not define a text rule.
    struct Plain;

    impl Plugin for Plain {}

    fn press_with_registry(
        editor: &mut Editor,
        block: BlockId,
        registry: &Registry,
        key: Key,
    ) -> bool {
        let holder = ParagraphHolder::default();
        let goal = GoalColumn::default();
        let neighbour = |_: BlockId| None;

        handle_key(
            editor,
            &key,
            Modifiers::empty(),
            Some(CaretInputContext {
                block,
                paragraph_area: None,
                holder: &holder,
                neighbour: &neighbour,
                goal: &goal,
                plugin: Some(registry),
                text_plugin: Some(registry),
            }),
            &NoClipboard,
        )
    }

    #[test]
    fn a_text_rule_turns_a_typed_marker_into_a_heading() {
        let registry = Registry::new(vec![Box::new(HashHeading)]);
        let mut editor = Editor::new(
            Document::from_blocks([BlockData::from_text(TEXT, "")]),
            registry.schema(TEXT),
        );
        let id = ids(&editor)[0];

        press_with_registry(&mut editor, id, &registry, Key::Character("#".into()));
        assert_eq!(editor.document().block(id).unwrap().kind(), TEXT);
        assert_eq!(editor.document().block(id).unwrap().text_plain(), "#");

        press_with_registry(&mut editor, id, &registry, Key::Character(" ".into()));
        let block = editor.document().block(id).unwrap();
        assert_eq!(block.kind(), HEADING);
        assert_eq!(block.attrs().number(LEVEL), Some(1));
        assert_eq!(block.text_plain(), "");
        assert_eq!(editor.caret(), Point { block_id: id, index: GraphemeOffset::ZERO });
    }

    #[test]
    fn a_text_rule_keeps_the_text_after_the_marker_and_moves_the_caret_to_it() {
        let registry = Registry::new(vec![Box::new(HashHeading)]);
        let mut editor = Editor::new(
            Document::from_blocks([BlockData::from_text(TEXT, "body")]),
            registry.schema(TEXT),
        );
        let id = ids(&editor)[0];
        editor.place_caret(Point { block_id: id, index: GraphemeOffset::ZERO }, false);

        press_with_registry(&mut editor, id, &registry, Key::Character("#".into()));
        press_with_registry(&mut editor, id, &registry, Key::Character(" ".into()));

        let block = editor.document().block(id).unwrap();
        assert_eq!(block.kind(), HEADING);
        assert_eq!(block.text_plain(), "body");
        assert_eq!(editor.caret(), Point { block_id: id, index: GraphemeOffset::ZERO });
    }

    #[test]
    fn a_text_rule_does_not_run_in_a_verbatim_block() {
        let registry = Registry::new(vec![Box::new(ForcingRule)]);
        let mut schema = Schema::new(TEXT);
        schema.insert(TEXT, BlockRule { is_verbatim: true, ..BlockRule::default() });
        let mut editor =
            Editor::new(Document::from_blocks([BlockData::from_text(TEXT, "")]), schema);
        let id = ids(&editor)[0];

        press_with_registry(&mut editor, id, &registry, Key::Character("#".into()));
        press_with_registry(&mut editor, id, &registry, Key::Character(" ".into()));

        let block = editor.document().block(id).unwrap();
        assert_eq!(block.kind(), TEXT);
        assert_eq!(block.text_plain(), "# ");
        assert_eq!(editor.caret(), Point { block_id: id, index: GraphemeOffset::new(2) });
    }

    #[test]
    fn a_text_rule_does_not_run_in_a_void_block() {
        let registry = Registry::new(vec![Box::new(ForcingRule)]);
        let mut schema = Schema::new(TEXT);
        schema.insert(TEXT, BlockRule { is_void: true, ..BlockRule::default() });
        let mut editor =
            Editor::new(Document::from_blocks([BlockData::new(TEXT, Vec::new())]), schema);
        let id = ids(&editor)[0];

        press_with_registry(&mut editor, id, &registry, Key::Character("#".into()));

        let block = editor.document().block(id).unwrap();
        assert_eq!(block.kind(), TEXT);
        assert!(block.is_empty());
        assert_eq!(editor.caret(), Point { block_id: id, index: GraphemeOffset::ZERO });
    }

    #[test]
    fn a_plugin_without_a_text_rule_leaves_typed_text_alone() {
        let registry = Registry::new(vec![Box::new(Plain)]);
        let mut editor = Editor::new(
            Document::from_blocks([BlockData::from_text(TEXT, "")]),
            registry.schema(TEXT),
        );
        let id = ids(&editor)[0];

        press_with_registry(&mut editor, id, &registry, Key::Character("x".into()));

        let block = editor.document().block(id).unwrap();
        assert_eq!(block.kind(), TEXT);
        assert_eq!(block.text_plain(), "x");
        assert_eq!(editor.caret(), Point { block_id: id, index: GraphemeOffset::new(1) });
    }

    #[test]
    fn shift_right_from_a_selected_void_block_collapses_onto_the_anchor() {
        const VOID: BlockType = BlockType::new("void_for_selection");
        let mut schema = Schema::new(TEXT);
        schema.insert(VOID, BlockRule { is_void: true, ..BlockRule::default() });
        let mut editor = Editor::new(
            Document::from_blocks([
                BlockData::from_text(TEXT, "one"),
                BlockData::new(VOID, Vec::new()),
                BlockData::from_text(TEXT, "two"),
            ]),
            schema,
        );
        let ids = ids(&editor);
        let void = ids[1];
        let last = ids[2];
        editor.place_caret(Point { block_id: last, index: GraphemeOffset::ZERO }, false);

        press(&mut editor, Key::Named(NamedKey::ArrowLeft), Modifiers::SHIFT);
        assert_eq!(editor.caret(), Point { block_id: void, index: GraphemeOffset::ZERO });
        assert!(editor.is_block_selected(void));

        press(&mut editor, Key::Named(NamedKey::ArrowRight), Modifiers::SHIFT);
        assert_eq!(editor.caret(), Point { block_id: last, index: GraphemeOffset::ZERO });
        assert!(!editor.is_block_selected(void));
        assert_eq!(editor.selection_range_in(last), None);
    }
}
