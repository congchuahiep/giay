//! The code block kind: monospace text in a framed surface, with syntax colors
//! and a language picker, where Enter and Tab write inside the block.

mod lang;

use editor::{
    Block, BlockChrome, BlockPlugin, BlockType, DocumentEditor, Key, Modifiers, NamedKey,
};
use freya::prelude::*;

/// The kind of a code block.
pub const KIND: BlockType = BlockType::new("code");

/// The attribute a code block stores its language in.
pub const LANGUAGE: &str = "language";

/// The spaces Tab writes.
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
pub struct Code;

impl BlockPlugin for Code {
    fn kind(&self) -> BlockType {
        KIND
    }

    fn on_key(&self, editor: &mut DocumentEditor, key: &Key, modifiers: Modifiers) -> bool {
        let Key::Named(key) = key else {
            return false;
        };

        match key {
            NamedKey::Enter if modifiers.contains(Modifiers::SHIFT) => editor.insert_newline(),
            NamedKey::Enter => editor.insert_text("\n"),
            // A real `\t` would need the paragraph's text to differ from the
            // block's text, and the caret, the selection and hit-testing all use
            // the paragraph's offsets. Three ways to do it later:
            // 1. one space per tab, which keeps every offset but shows one column;
            // 2. a plugin-provided layout text, with offsets mapped where the two
            //    texts differ;
            // 3. an inline placeholder with the tab's width, whose byte offsets
            //    must match what `measured_cursor_rect` walks.
            NamedKey::Tab => editor.insert_text(INDENT),
            _ => return false,
        }

        true
    }

    fn render(&self, chrome: BlockChrome<'_>) -> Element {
        let surface: Color = chrome.theme.color(ColorRole::SurfacePrimary);
        let muted = chrome.theme.color(ColorRole::TextSecondary);
        let id = chrome.block.id();
        let active = chrome.block.attrs().text(LANGUAGE).unwrap_or("");
        let state = chrome.state;

        let picker =
            rect().horizontal().spacing(6.).children(lang::NAMES.iter().copied().map(|name| {
                let mut state = state;
                let next = chrome.block.attrs().clone().with_text(LANGUAGE, name);

                Button::new()
                    .on_press(move |_: Event<PressEventData>| {
                        let mut editor = state.write();
                        editor.set_block_attrs(id, next.clone());
                        editor.refocus();
                    })
                    .child(
                        label()
                            .font_size(12.)
                            .color(muted)
                            .font_weight(if name == active {
                                FontWeight::BOLD
                            } else {
                                FontWeight::NORMAL
                            })
                            .text(name),
                    )
            }));

        Element::from(
            rect()
                .width(Size::fill())
                .padding(Gaps::new_all(12.))
                .background(surface)
                .corner_radius(8.)
                .spacing(8.)
                .child(picker)
                .child(chrome.text.font_size(15.).font_family(FONT_FAMILY)),
        )
    }

    fn spans(&self, block: &Block, theme: &Theme) -> Option<Vec<Span<'static>>> {
        lang::spans(block.attrs().text(LANGUAGE)?, &block.plain_text(), theme)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use editor::{Document, Schema};

    fn editor() -> DocumentEditor {
        DocumentEditor::new(Document::new(KIND), Schema::new(BlockType::new("text")))
    }

    fn text(editor: &DocumentEditor) -> String {
        editor.doc().blocks()[0].plain_text()
    }

    #[test]
    fn enter_writes_a_newline_inside_the_block() {
        let mut editor = editor();

        let handled = Code.on_key(&mut editor, &Key::Named(NamedKey::Enter), Modifiers::empty());

        assert!(handled);
        assert_eq!(text(&editor), "\n");
        assert_eq!(editor.doc().blocks().len(), 1);
    }

    #[test]
    fn tab_writes_one_indent() {
        let mut editor = editor();

        let handled = Code.on_key(&mut editor, &Key::Named(NamedKey::Tab), Modifiers::empty());

        assert!(handled);
        assert_eq!(text(&editor), INDENT);
    }

    #[test]
    fn shift_enter_splits_the_block_into_the_default_kind() {
        let mut editor = editor();
        editor.insert_text("hi");

        let handled = Code.on_key(&mut editor, &Key::Named(NamedKey::Enter), Modifiers::SHIFT);

        assert!(handled);
        let blocks = editor.doc().blocks();
        assert_eq!(blocks.len(), 2);
        assert_eq!(blocks[0].kind(), KIND);
        assert_eq!(blocks[1].kind(), BlockType::new("text"));
    }
}
