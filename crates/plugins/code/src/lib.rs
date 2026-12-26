//! The code block kind: monospace text in a framed surface, with syntax colors
//! and a language picker, where Enter and Tab write inside the block.

mod lang;
mod theme;

pub use theme::CodeColor;

use editor::{
    Block, BlockData, BlockParts, BlockPlugin, BlockRule, BlockType, Editor, HtmlElement, Key,
    Modifiers, NamedKey, Plugin,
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

impl Plugin for Code {
    fn block_at(&self) -> Option<&dyn BlockPlugin> {
        Some(self)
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
            NamedKey::Enter if modifiers.contains(Modifiers::SHIFT) => {
                let mut tx = editor.transaction();
                tx.insert_newline_at_selection();
            }
            NamedKey::Enter => {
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
            NamedKey::Tab => {
                let mut tx = editor.transaction();
                tx.insert_text_at_selection(INDENT);
            }
            _ => return false,
        }

        true
    }

    fn render(&self, parts: BlockParts<'_>) -> Element {
        let surface: Color = theme::color(parts.theme, CodeColor::Background)
            .unwrap_or_else(|| parts.theme.color(ColorRole::SurfacePrimary));
        let id = parts.block.id();
        let active = parts.block.attrs().text(LANGUAGE).unwrap_or("");
        let state = parts.state;

        let picker = Select::new().selected_item(active.to_string()).children(
            lang::NAMES.iter().copied().map(|name| {
                let mut state = state;
                let next = parts.block.attrs().clone().with_text(LANGUAGE, name);

                MenuItem::new()
                    .selected(name == active)
                    .on_press(move |_: Event<PressEventData>| {
                        let mut state = state.write();
                        {
                            let mut tx = state.transaction();
                            tx.set_block_attrs(id, next.clone());
                        }
                        state.refocus_at_selection();
                    })
                    .child(name)
            }),
        );

        Element::from(
            rect()
                .width(Size::fill())
                .padding(Gaps::new(32., 20., 32., 20.))
                .background(surface)
                .corner_radius(8.)
                .spacing(8.)
                .border(Border::new().fill(parts.theme.color(ColorRole::Border)).width(1.))
                .child(
                    rect().position(Position::new_absolute().top(-28.).right(-16.)).child(picker),
                )
                .child(parts.text.font_size(15.).font_family(FONT_FAMILY)),
        )
    }

    fn rule(&self) -> BlockRule {
        BlockRule { is_verbatim: true, ..BlockRule::default() }
    }

    fn spans(&self, block: &Block, theme: &Theme) -> Option<Vec<Span<'static>>> {
        let language = block.attrs().text(LANGUAGE)?;

        lang::spans(language, &block.text_plain(), theme)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use editor::{Document, Editor, Schema};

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
            &Code,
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

        let handled =
            BlockPlugin::on_key(&Code, &mut editor, &Key::Named(NamedKey::Tab), Modifiers::empty());

        assert!(handled);
        assert_eq!(text(&editor), INDENT);
    }

    #[test]
    fn shift_enter_splits_the_block_into_the_default_kind() {
        let mut editor = editor();
        {
            let mut tx = editor.transaction();
            tx.insert_text_at_selection("hi");
        }

        let handled =
            BlockPlugin::on_key(&Code, &mut editor, &Key::Named(NamedKey::Enter), Modifiers::SHIFT);

        assert!(handled);
        let blocks = editor.document().blocks();
        assert_eq!(blocks.len(), 2);
        assert_eq!(blocks[0].kind(), KIND);
        assert_eq!(blocks[1].kind(), BlockType::new("text"));
    }
}
