//! The built-in text marks and their keymap actions.

use editor::{Editor, MarkPlugin, MarkType, Plugin};
use freya::prelude::*;
use keymap::{HotkeyAction, use_hotkey};
use theme::{Theme, ThemeColor};

use crate::hotkeys;

/// The built-in bold mark.
pub const BOLD: MarkType = MarkType::new("bold");

/// The built-in italic mark.
pub const ITALIC: MarkType = MarkType::new("italic");

/// The built-in code mark.
pub const CODE: MarkType = MarkType::new("code");

/// The built-in strikethrough mark.
pub const STRIKETHROUGH: MarkType = MarkType::new("strikethrough");

/// The plugin supplying the built-in text marks.
pub struct TextMarks;

impl Plugin for TextMarks {
    fn mark(&self) -> Option<&dyn MarkPlugin> {
        Some(self)
    }

    fn use_hotkeys(&self, editor: State<Editor>) {
        use_mark_hotkey(&hotkeys::TOGGLE_BOLD, editor, BOLD);
        use_mark_hotkey(&hotkeys::TOGGLE_ITALIC, editor, ITALIC);
        use_mark_hotkey(&hotkeys::TOGGLE_CODE, editor, CODE);
        use_mark_hotkey(&hotkeys::TOGGLE_STRIKETHROUGH, editor, STRIKETHROUGH);
    }
}

/// Register `action` to toggle `mark` over the editor selection.
fn use_mark_hotkey(action: &'static HotkeyAction, editor: State<Editor>, mark: MarkType) {
    use_hotkey(
        action,
        move || {
            let mut editor = editor;
            let mut state = editor.write();
            let mut tx = state.transaction();
            tx.toggle_mark_at_selection(mark);
        },
        true,
    );
}

impl MarkPlugin for TextMarks {
    fn html_tags(&self, kind: MarkType) -> &'static [&'static str] {
        if kind == BOLD {
            &["strong", "b"]
        } else if kind == ITALIC {
            &["em", "i"]
        } else if kind == CODE {
            &["code"]
        } else if kind == STRIKETHROUGH {
            &["s", "del"]
        } else {
            &[]
        }
    }

    fn kinds(&self) -> &'static [MarkType] {
        &[BOLD, ITALIC, CODE, STRIKETHROUGH]
    }

    fn style(&self, kind: MarkType, span: Span<'static>, theme: &Theme) -> Span<'static> {
        if kind == BOLD {
            span.font_weight(FontWeight::BOLD)
        } else if kind == ITALIC {
            span.font_slant(FontSlant::Italic)
        } else if kind == CODE {
            span.color(theme.color(ThemeColor::TextAccent))
        } else if kind == STRIKETHROUGH {
            span.text_decoration(TextDecoration::LineThrough)
        } else {
            span
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use editor::{BlockData, BlockId, BlockType, Document, Schema};

    const TEXT: BlockType = BlockType::new("text");

    fn editor() -> (Editor, BlockId) {
        let mut editor = Editor::new(
            Document::from_blocks([BlockData::from_text(TEXT, "text")]),
            Schema::new(TEXT),
        );
        let block = editor.document().blocks()[0].id();
        editor.select_all();
        (editor, block)
    }

    #[test]
    fn the_plugin_declares_its_four_marks() {
        let plugin = TextMarks;

        assert_eq!(plugin.kinds(), &[BOLD, ITALIC, CODE, STRIKETHROUGH]);
        let (editor, _) = editor();
        assert!(!editor.marks_at_selection().has(BOLD));
    }

    #[test]
    fn strikethrough_defaults_to_ctrl_shift_s() {
        let chord = hotkeys::TOGGLE_STRIKETHROUGH.defaults()[0];

        assert_eq!(chord.key, keymap::HotkeyKey::Character('s'));
        assert_eq!(chord.modifiers, Modifiers::CONTROL.union(Modifiers::SHIFT));
    }

    #[test]
    fn html_tags_cover_the_built_in_mark_names() {
        let plugin = TextMarks;

        assert_eq!(plugin.html_tags(BOLD).first(), Some(&"strong"));
        assert_eq!(plugin.html_tags(ITALIC).first(), Some(&"em"));
        assert_eq!(plugin.html_tags(CODE).first(), Some(&"code"));
        assert_eq!(plugin.html_tags(STRIKETHROUGH).first(), Some(&"s"));
        assert!(plugin.html_tags(BOLD).contains(&"b"));
    }
}
