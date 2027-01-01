//! The code block kind: monospace text in a framed surface, with syntax colors
//! and a language picker, where Enter and Tab write inside the block.

mod colors;
pub mod hotkeys;
mod lang;
mod view;

pub use colors::CodeColor;

use view::CodeView;

use editor::{
    Block, BlockAttrs, BlockData, BlockParts, BlockPlugin, BlockRule, BlockType, Editor,
    GraphemeOffset, HtmlElement, Key, Modifiers, NamedKey, Plugin, Point, len_graphemes,
    slice_graphemes,
};
use freya::prelude::*;
use theme::Theme;

/// The kind of a code block.
pub const KIND: BlockType = BlockType::new("code");

/// The attribute a code block stores its language in.
pub const LANGUAGE: &str = "language";

/// The language a code block starts with.
pub const DEFAULT_LANGUAGE: &str = "plaintext";

/// The spaces Tab writes, and the most Shift+Tab removes from a line.
const INDENT: &str = "    ";

/// The monospace family the platform is most likely to have.
const FONT_FAMILY: &str = if cfg!(target_os = "windows") {
    "Consolas"
} else if cfg!(target_os = "macos") {
    "Menlo"
} else {
    "DejaVu Sans Mono"
};

/// A code block: monospace text, where Enter writes a newline in the block.
pub struct Code {
    convertible_kinds: Vec<BlockType>,
}

impl Code {
    /// A code plugin whose text rule converts no block kinds.
    pub fn new() -> Self {
        Self { convertible_kinds: Vec::new() }
    }

    /// The same plugin, allowing blocks of `kinds` to turn into code blocks.
    pub fn with_kinds_convertible_to_code(
        mut self,
        kinds: impl IntoIterator<Item = BlockType>,
    ) -> Self {
        self.convertible_kinds = kinds.into_iter().collect();
        self
    }
}

/// Removes up to one indent from the caret line or every selected line.
fn dedent(editor: &mut Editor) -> bool {
    let caret = editor.caret();
    let block = caret.block_id;
    let Some(text) = editor.block_text(block) else {
        return false;
    };
    let (start, end) = editor.get_selection_points();
    if start.block_id != block || end.block_id != block {
        return false;
    }

    let ranges = dedent_ranges(&text, start.index, end.index);
    if ranges.is_empty() {
        return false;
    }

    let next_start = shifted_offset(start.index, &ranges);
    let next_end = shifted_offset(end.index, &ranges);
    {
        let mut tx = editor.transaction();
        for (line_start, count) in ranges.iter().rev() {
            let line_end = GraphemeOffset::new(line_start.get() + count.get());
            tx.remove_range(block, *line_start..line_end);
        }
    }

    if start == end {
        editor.place_caret(Point { block_id: block, index: next_start }, false);
    } else {
        editor.place_caret(Point { block_id: block, index: next_start }, false);
        editor.place_caret(Point { block_id: block, index: next_end }, true);
    }
    true
}

/// The ranges to remove from `text` for the lines between `start` and `end`.
fn dedent_ranges(
    text: &str,
    start: GraphemeOffset,
    end: GraphemeOffset,
) -> Vec<(GraphemeOffset, GraphemeOffset)> {
    let total = len_graphemes(text);
    let mut starts = vec![GraphemeOffset::ZERO];
    starts.extend(
        text.match_indices('\n')
            .map(|(byte, _)| GraphemeOffset::new(len_graphemes(&text[..byte + 1]))),
    );
    let line_of =
        |offset: GraphemeOffset| starts.partition_point(|start| *start <= offset).saturating_sub(1);
    let first = line_of(start);
    let last = if start == end {
        first
    } else {
        let end_line = line_of(end);
        if end_line > first && starts.get(end_line).copied() == Some(end) {
            end_line - 1
        } else {
            end_line
        }
    };

    starts[first..=last]
        .iter()
        .filter_map(|line_start| {
            let remaining = slice_graphemes(text, *line_start..GraphemeOffset::new(total));
            let count = remaining
                .chars()
                .take(INDENT.len())
                .take_while(|character| *character == ' ')
                .count();
            (count > 0).then(|| (*line_start, GraphemeOffset::new(count)))
        })
        .collect()
}

/// The offset `offset` moves to after removing `ranges`.
fn shifted_offset(
    offset: GraphemeOffset,
    ranges: &[(GraphemeOffset, GraphemeOffset)],
) -> GraphemeOffset {
    let mut index = offset.get();
    for (line_start, count) in ranges {
        let start = line_start.get();
        let end = start + count.get();
        if index >= end {
            index -= count.get();
        } else if index > start {
            index = start;
        }
    }
    GraphemeOffset::new(index)
}

impl Plugin for Code {
    fn block_at(&self) -> Option<&dyn BlockPlugin> {
        Some(self)
    }

    fn on_text(&self, editor: &mut Editor, typed: &str) -> bool {
        if typed != "`" {
            return false;
        }
        let Some(kind) = editor.block_kind_at_caret() else {
            return false;
        };
        if !self.convertible_kinds.contains(&kind) {
            return false;
        }
        let caret = editor.caret();
        if caret.index != GraphemeOffset::new(3) {
            return false;
        }
        let Some(block) = editor.block_at_caret() else {
            return false;
        };
        if !block.text().starts_with("```") {
            return false;
        }

        let block_id = caret.block_id;
        {
            let mut tx = editor.transaction();
            tx.set_block_kind(block_id, KIND, BlockAttrs::from_text(LANGUAGE, DEFAULT_LANGUAGE));
            tx.remove_range(block_id, GraphemeOffset::ZERO..GraphemeOffset::new(3));
        }
        editor.place_caret(Point { block_id, index: GraphemeOffset::ZERO }, false);
        true
    }
}

impl BlockPlugin for Code {
    fn from_html(&self, element: &HtmlElement) -> Option<BlockData> {
        (element.tag == "pre").then(|| BlockData::new(KIND, element.inlines.clone()))
    }

    fn html(&self, _block: &Block, inner: &str) -> String {
        format!("<pre><code>{inner}</code></pre>")
    }

    fn kind(&self) -> BlockType {
        KIND
    }

    fn on_key(&self, editor: &mut Editor, key: &Key, modifiers: Modifiers) -> bool {
        let Key::Named(key) = key else {
            return false;
        };

        match key {
            NamedKey::Enter if modifiers == Modifiers::SHIFT => {
                let mut tx = editor.transaction();
                tx.insert_newline_at_selection();
            }
            NamedKey::Enter if modifiers.is_empty() => {
                let mut tx = editor.transaction();
                tx.insert_text_at_selection("\n");
            }
            // TODO: A real `\t` would need the paragraph's text to differ from the
            // block's text, and the caret, the selection and hit-testing all use
            // the paragraph's offsets. Three ways to do it later:
            // 1. one space per tab, which keeps every offset but shows one column;
            // 2. a plugin-provided layout text, with offsets mapped where the two
            //    texts differ;
            // 3. an inline placeholder with the tab's width, whose byte offsets
            //    must match what `measured_cursor_rect` walks.
            NamedKey::Tab if modifiers == Modifiers::SHIFT => return dedent(editor),
            NamedKey::Tab if modifiers.is_empty() => {
                let mut tx = editor.transaction();
                tx.insert_text_at_selection(INDENT);
            }
            _ => return false,
        }

        true
    }

    fn render(&self, parts: BlockParts<'_>) -> Element {
        let language = parts.block.attrs().text(LANGUAGE).unwrap_or(DEFAULT_LANGUAGE).to_string();
        let text = Element::from(parts.text.font_size(15.).font_family(FONT_FAMILY));

        Element::from(CodeView::new(
            parts.block.id(),
            parts.state,
            language,
            text,
            parts.is_caret_focused,
        ))
    }

    fn rule(&self) -> BlockRule {
        BlockRule { is_verbatim: true, ..BlockRule::default() }
    }

    fn spans(&self, block: &Block, theme: &Theme) -> Option<Vec<Span<'static>>> {
        let language = block.attrs().text(LANGUAGE).unwrap_or(DEFAULT_LANGUAGE);

        lang::spans(language, &block.text_plain(), theme)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use editor::{BlockData, BlockId, Document, Editor, EditorView, Registry, Schema};
    use freya_testing::prelude::{KeyboardEventName, PlatformEvent, TestingRunner};
    use theme::ThemeMode;

    fn editor() -> Editor {
        Editor::new(Document::new(KIND), Schema::new(BlockType::new("text")))
    }

    fn text(editor: &Editor) -> String {
        editor.document().blocks()[0].text_plain()
    }

    #[test]
    fn enter_writes_a_newline_inside_the_block() {
        let mut editor = editor();

        let handled = BlockPlugin::on_key(
            &Code::new(),
            &mut editor,
            &Key::Named(NamedKey::Enter),
            Modifiers::empty(),
        );

        assert!(handled);
        assert_eq!(text(&editor), "\n");
        assert_eq!(editor.document().blocks().len(), 1);
    }

    #[test]
    fn tab_writes_one_indent() {
        let mut editor = editor();

        let handled = BlockPlugin::on_key(
            &Code::new(),
            &mut editor,
            &Key::Named(NamedKey::Tab),
            Modifiers::empty(),
        );

        assert!(handled);
        assert_eq!(text(&editor), INDENT);
    }

    #[test]
    fn shift_tab_dedents_the_current_line() {
        let mut editor = editor();
        {
            let mut tx = editor.transaction();
            tx.insert_text_at_selection("    let x = 1;");
        }

        let handled = BlockPlugin::on_key(
            &Code::new(),
            &mut editor,
            &Key::Named(NamedKey::Tab),
            Modifiers::SHIFT,
        );

        assert!(handled);
        assert_eq!(text(&editor), "let x = 1;");
        assert_eq!(editor.caret().index, GraphemeOffset::new(10));
    }

    #[test]
    fn shift_tab_dedents_every_selected_line() {
        let mut editor = editor();
        {
            let mut tx = editor.transaction();
            tx.insert_text_at_selection("  one\n      two\nthree");
        }
        let block = editor.document().blocks()[0].id();
        editor.place_caret(Point { block_id: block, index: GraphemeOffset::ZERO }, false);
        editor.place_caret(Point { block_id: block, index: GraphemeOffset::new(21) }, true);

        let handled = BlockPlugin::on_key(
            &Code::new(),
            &mut editor,
            &Key::Named(NamedKey::Tab),
            Modifiers::SHIFT,
        );

        assert!(handled);
        assert_eq!(text(&editor), "one\n  two\nthree");
    }

    #[test]
    fn shift_tab_without_indent_falls_back() {
        let mut editor = editor();
        {
            let mut tx = editor.transaction();
            tx.insert_text_at_selection("let x = 1;");
        }

        let handled = BlockPlugin::on_key(
            &Code::new(),
            &mut editor,
            &Key::Named(NamedKey::Tab),
            Modifiers::SHIFT,
        );

        assert!(!handled);
        assert_eq!(text(&editor), "let x = 1;");
    }

    #[test]
    fn shift_enter_splits_the_block_into_the_default_kind() {
        let mut editor = editor();
        {
            let mut tx = editor.transaction();
            tx.insert_text_at_selection("hi");
        }

        let handled = BlockPlugin::on_key(
            &Code::new(),
            &mut editor,
            &Key::Named(NamedKey::Enter),
            Modifiers::SHIFT,
        );

        assert!(handled);
        let blocks = editor.document().blocks();
        assert_eq!(blocks.len(), 2);
        assert_eq!(blocks[0].kind(), KIND);
        assert_eq!(blocks[1].kind(), BlockType::new("text"));
    }

    const PARAGRAPH: BlockType = BlockType::new("paragraph");

    fn rule(kinds: impl IntoIterator<Item = BlockType>) -> Code {
        Code::new().with_kinds_convertible_to_code(kinds)
    }

    fn block_editor(kind: BlockType, text: &str) -> (Editor, BlockId) {
        let mut editor = Editor::new(
            Document::from_blocks([BlockData::from_text(kind, text)]),
            Schema::new(PARAGRAPH),
        );
        let block = editor.document().blocks()[0].id();
        let end = editor.block_len(block).unwrap();
        editor.place_caret(Point { block_id: block, index: end }, false);
        (editor, block)
    }

    #[test]
    fn a_fence_turns_an_allowed_block_into_a_code_block() {
        let rule = rule([PARAGRAPH]);
        let (mut editor, block) = block_editor(PARAGRAPH, "```");

        assert!(rule.on_text(&mut editor, "`"));

        let block_data = editor.document().block(block).unwrap();
        assert_eq!(block_data.kind(), KIND);
        assert_eq!(block_data.attrs().text(LANGUAGE), Some("plaintext"));
        assert_eq!(block_data.text_plain(), "");
        assert_eq!(editor.caret(), Point { block_id: block, index: GraphemeOffset::ZERO });
    }

    #[test]
    fn the_fence_keeps_text_after_it_and_moves_the_caret_to_it() {
        let rule = rule([PARAGRAPH]);
        let (mut editor, block) = block_editor(PARAGRAPH, "```body");
        editor.place_caret(Point { block_id: block, index: GraphemeOffset::new(3) }, false);

        assert!(rule.on_text(&mut editor, "`"));

        let block_data = editor.document().block(block).unwrap();
        assert_eq!(block_data.kind(), KIND);
        assert_eq!(block_data.text_plain(), "body");
        assert_eq!(editor.caret(), Point { block_id: block, index: GraphemeOffset::ZERO });
    }

    #[test]
    fn invalid_fences_and_disallowed_kinds_leave_the_block_unchanged() {
        let rule = rule([PARAGRAPH]);
        for text in ["``", "abc", " ```` "] {
            let (mut editor, block) = block_editor(PARAGRAPH, text);
            assert!(!rule.on_text(&mut editor, "`"), "text {text:?}");
            assert_eq!(editor.document().block(block).unwrap().kind(), PARAGRAPH);
        }

        let (mut editor, block) = block_editor(PARAGRAPH, "```");
        assert!(!rule.on_text(&mut editor, "x"));
        assert_eq!(editor.document().block(block).unwrap().kind(), PARAGRAPH);

        let (mut editor, block) = block_editor(BlockType::new("other"), "```");
        assert!(!rule.on_text(&mut editor, "`"));
        assert_eq!(editor.document().block(block).unwrap().kind(), BlockType::new("other"));

        let (mut editor, _) = block_editor(PARAGRAPH, "```body");
        assert!(!rule.on_text(&mut editor, "`"));

        let (mut editor, block) = block_editor(PARAGRAPH, "```");
        assert!(!Code::new().on_text(&mut editor, "`"));
        assert_eq!(editor.document().block(block).unwrap().kind(), PARAGRAPH);
    }

    #[test]
    fn ctrl_enter_is_left_for_the_language_picker_hotkey() {
        let mut editor = editor();

        let handled = BlockPlugin::on_key(
            &Code::new(),
            &mut editor,
            &Key::Named(NamedKey::Enter),
            Modifiers::CONTROL,
        );

        assert!(!handled);
        assert_eq!(text(&editor), "");
    }

    fn label_area(runner: &TestingRunner, text: &str) -> Option<Area> {
        runner.find(|node, element| {
            Label::try_downcast(element)
                .filter(|label| label.text == text)
                .map(|_| node.layout().area)
        })
    }

    fn sync(runner: &mut TestingRunner) {
        for _ in 0..4 {
            runner.sync_and_update();
        }
    }

    fn launch(editor: Editor) -> (TestingRunner, State<Editor>) {
        let registry = Registry::new(vec![Box::new(Code::new())]);
        TestingRunner::new(
            move || {
                let editor = use_consume::<State<Editor>>();
                let registry = registry.clone();
                rect().expanded().child(EditorView::new(editor, registry))
            },
            (500., 400.).into(),
            move |runner| {
                runner.provide_root_context(|| State::create(Theme::new(ThemeMode::Light, &[])));
                runner.provide_root_context(|| State::create(editor.clone()))
            },
            1.,
        )
    }

    #[test]
    fn control_enter_opens_the_language_picker_and_enter_chooses() {
        let mut editor = Editor::new(
            Document::from_blocks([BlockData::from_text(KIND, "fn main() {}")]),
            Schema::new(PARAGRAPH),
        );
        let block = editor.document().blocks()[0].id();
        let end = editor.block_len(block).unwrap();
        editor.place_caret(Point { block_id: block, index: end }, false);
        editor.refocus_at_selection();
        let (mut runner, state) = launch(editor);
        sync(&mut runner);
        assert!(label_area(&runner, "plaintext").is_some());
        assert!(label_area(&runner, "typescript").is_none());

        runner.send_event(PlatformEvent::Keyboard {
            name: KeyboardEventName::KeyDown,
            key: Key::Named(NamedKey::Enter),
            code: freya::prelude::Code::Unidentified,
            modifiers: Modifiers::CONTROL,
        });
        sync(&mut runner);
        assert!(label_area(&runner, "typescript").is_some());

        runner.press_key(Key::Named(NamedKey::ArrowDown));
        sync(&mut runner);
        runner.press_key(Key::Named(NamedKey::Enter));
        sync(&mut runner);

        assert_eq!(
            state.read().document().block(block).unwrap().attrs().text(LANGUAGE),
            Some("rust")
        );
        assert!(label_area(&runner, "typescript").is_none());
        assert!(label_area(&runner, "rust").is_some());

        runner.press_key(Key::Character("x".into()));
        sync(&mut runner);
        assert_eq!(state.read().document().block(block).unwrap().text_plain(), "fn main() {}x");
    }
}
