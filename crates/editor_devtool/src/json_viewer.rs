//! The read-only JSON viewer built on Freya's code editor.

use std::time::Duration;

use editor::{Editor, document_json_pretty};
use freya::{
    code_editor::{CodeEditor, CodeEditorData, EditorLanguage, EditorSyntaxTheme, Rope},
    prelude::*,
    text_edit::TextEditor,
};
use theme::{ThemeMode, use_theme};

/// The monospace family the platform is most likely to have.
const FONT_FAMILY: &str = if cfg!(target_os = "windows") {
    "Consolas"
} else if cfg!(target_os = "macos") {
    "Menlo"
} else {
    "DejaVu Sans Mono"
};

/// The font size of the JSON text, in pixels.
const FONT_SIZE: f32 = 13.;

/// The line height multiplier of the JSON text.
const LINE_HEIGHT: f32 = 1.4;

/// Delay that coalesces document updates before reparsing the JSON.
const UPDATE_DEBOUNCE: Duration = Duration::from_millis(60);

/// The selectable JSON viewer filling its container.
#[derive(PartialEq)]
pub(super) struct JsonViewer {
    editor: State<Editor>,
    key: DiffKey,
}

impl JsonViewer {
    /// The viewer showing the document JSON of `editor`.
    pub(super) fn new(editor: State<Editor>) -> Self {
        Self { editor, key: DiffKey::None }
    }
}

impl KeyExt for JsonViewer {
    fn key_mut(&mut self) -> &mut DiffKey {
        &mut self.key
    }
}

/// The code editor syntax theme matching the active window theme.
fn syntax_theme(dark: bool) -> EditorSyntaxTheme {
    if dark { EditorSyntaxTheme::dark() } else { EditorSyntaxTheme::light() }
}

/// Whether the code editor may process `key` while the viewer is read-only.
fn read_only_key_allowed(key: &Key, modifiers: Modifiers) -> bool {
    let ctrl_or_meta =
        modifiers.contains(Modifiers::CONTROL) || modifiers.contains(Modifiers::META);

    match key {
        Key::Named(
            NamedKey::ArrowUp
            | NamedKey::ArrowDown
            | NamedKey::ArrowLeft
            | NamedKey::ArrowRight
            | NamedKey::Home
            | NamedKey::End
            | NamedKey::Escape
            | NamedKey::Shift,
        ) => true,
        Key::Character(character) if ctrl_or_meta => {
            character.eq_ignore_ascii_case("a") || character.eq_ignore_ascii_case("c")
        }
        _ => false,
    }
}

impl Component for JsonViewer {
    fn render(&self) -> impl IntoElement {
        let theme = use_theme();
        let dark = theme.read().mode() == ThemeMode::Dark;
        let editor = self.editor;
        let initial_revision = editor.peek().document_revision();
        let mut code_editor = use_hook(move || {
            let pretty = document_json_pretty(&editor.peek());
            let language =
                EditorLanguage::new(tree_sitter_json::LANGUAGE, tree_sitter_json::HIGHLIGHTS_QUERY);
            let mut data = CodeEditorData::new(Rope::from_str(&pretty), Some(language));
            data.set_theme(syntax_theme(dark));
            data.parse();
            data.measure(FONT_SIZE, FONT_FAMILY);
            State::create(data)
        });
        let pending_revision = use_state(|| initial_revision);
        let applied_dark = use_state(|| dark);

        use_side_effect(move || {
            let revision = editor.read().document_revision();
            if revision == *pending_revision.peek() {
                return;
            }

            let mut pending = pending_revision;
            pending.set(revision);
            let mut code_editor = code_editor;
            spawn(async move {
                timer(UPDATE_DEBOUNCE).await;
                if *pending.peek() != revision {
                    return;
                }

                let pretty = document_json_pretty(&editor.peek());
                let dark = theme.peek().mode() == ThemeMode::Dark;
                let mut data = code_editor.write();
                data.set(&pretty);
                data.set_theme(syntax_theme(dark));
                data.parse();
                data.measure(FONT_SIZE, FONT_FAMILY);
            });
        });

        use_side_effect(move || {
            let dark = theme.read().mode() == ThemeMode::Dark;
            if dark == *applied_dark.peek() {
                return;
            }

            let mut applied_dark = applied_dark;
            applied_dark.set(dark);
            let mut data = code_editor.write();
            data.set_theme(syntax_theme(dark));
            data.parse();
        });

        let a11y_id = use_a11y();
        let on_pre_key_down = move |event: Event<KeyboardEventData>| -> bool {
            let allowed = read_only_key_allowed(&event.key, event.modifiers);
            event.stop_propagation();
            if !allowed {
                event.prevent_default();
            }
            allowed
        };

        CodeEditor::new(code_editor, a11y_id)
            .font_size(FONT_SIZE)
            .line_height(LINE_HEIGHT)
            .font_family(FONT_FAMILY)
            .gutter(true)
            .show_whitespace(false)
            .read_only(false)
            .a11y_auto_focus(true)
            .on_pre_key_down(on_pre_key_down)
    }

    fn render_key(&self) -> DiffKey {
        self.key.clone().or(self.default_key())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_only_allows_navigation_selection_and_copy() {
        for key in [
            Key::Named(NamedKey::ArrowUp),
            Key::Named(NamedKey::ArrowDown),
            Key::Named(NamedKey::ArrowLeft),
            Key::Named(NamedKey::ArrowRight),
            Key::Named(NamedKey::Home),
            Key::Named(NamedKey::End),
            Key::Named(NamedKey::Escape),
            Key::Named(NamedKey::Shift),
        ] {
            assert!(read_only_key_allowed(&key, Modifiers::empty()));
        }
        assert!(read_only_key_allowed(&Key::Character("a".into()), Modifiers::CONTROL));
        assert!(read_only_key_allowed(&Key::Character("C".into()), Modifiers::META));
    }

    #[test]
    fn read_only_blocks_editing_keys() {
        for key in [
            Key::Character("x".into()),
            Key::Named(NamedKey::Backspace),
            Key::Named(NamedKey::Delete),
            Key::Named(NamedKey::Enter),
            Key::Named(NamedKey::Tab),
        ] {
            assert!(!read_only_key_allowed(&key, Modifiers::empty()));
        }
        for key in ["v", "x", "z", "y"] {
            assert!(!read_only_key_allowed(&Key::Character(key.into()), Modifiers::CONTROL));
        }
    }
}
