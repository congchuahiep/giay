use block_code::Code;
use block_heading::{Heading, LEVEL as HEADING_LEVEL};
use block_list::{List, ORDERED as LIST_ORDERED};
use block_paragraph::Paragraph;
use editor::{BlockAttrs, Document, DocumentEditor, Editor, Registry};
use freya::{
    prelude::*,
    winit::platform::windows::{BackdropType, WindowExtWindows},
};
use toolbar::Toolbar;

fn main() {
    launch(
        LaunchConfig::new().with_window(
            WindowConfig::new(|| {
                let registry = registry();
                let editor =
                    DocumentEditor::new(sample_document(), registry.schema(block_paragraph::KIND));

                App {
                    editor,
                    registry,
                    key: DiffKey::None,
                }
            })
            .with_title("Freya WYSIWYG")
            .with_transparency(true)
            .with_background(Color::TRANSPARENT)
            .with_window_handle(|window| {
                window.set_system_backdrop(BackdropType::MainWindow);
            })
            .with_size(900., 700.),
        ),
    )
}

/// The window: the toolbar above the block list.
#[derive(PartialEq)]
struct App {
    editor: DocumentEditor,
    registry: Registry,
    key: DiffKey,
}

impl KeyExt for App {
    fn key_mut(&mut self) -> &mut DiffKey {
        &mut self.key
    }
}

impl Component for App {
    fn render(&self) -> impl IntoElement {
        let preferred_theme = Platform::get().current_window().preferred_theme;
        let theme = use_init_theme(|| preferred_theme.peek().to_theme());

        use_side_effect(move || {
            let mut theme = theme;
            theme.set(preferred_theme.read().to_theme());
        });

        // The editing state is built once, when the window mounts; the toolbar
        // and the block list share it.
        let editor = use_state(|| self.editor.clone());
        let text_color = theme.read().color(ColorRole::TextPrimary);

        rect()
            .expanded()
            .background(Color::TRANSPARENT)
            .color(text_color)
            .content(Content::Flex)
            .padding(Gaps::new_all(24.))
            .spacing(12.)
            .child(Toolbar::new(editor))
            .child(Editor::new(editor, self.registry.clone()))
    }
}

/// The plugins the editor runs with.
fn registry() -> Registry {
    Registry::new(vec![
        Box::new(Paragraph),
        Box::new(Heading),
        Box::new(List),
        Box::new(Code),
    ])
}

fn sample_document() -> Document {
    Document::from_blocks([
        (
            block_heading::KIND,
            BlockAttrs::from_number(HEADING_LEVEL, 1),
            "Freya WYSIWYG".to_string(),
        ),
        (
            block_paragraph::KIND,
            BlockAttrs::default(),
            "A block based editor built with Freya. Every line is its own block, and inline formatting lives on runs inside the block.".to_string(),
        ),
        (
            block_heading::KIND,
            BlockAttrs::from_number(HEADING_LEVEL, 2),
            "Try it".to_string(),
        ),
        (
            block_code::KIND,
            BlockAttrs::default(),
            "fn main() {\n    println!(\"xin chào\");\n}".to_string(),
        ),
        (
            block_list::KIND,
            BlockAttrs::default(),
            "Select text across two blocks: press Shift+Down, then Shift+Right".to_string(),
        ),
        (
            block_list::KIND,
            BlockAttrs::default(),
            "Enter splits a block, Backspace at the start merges it back".to_string(),
        ),
        (
            block_list::KIND,
            BlockAttrs::default(),
            "The caret steps over ế, 👨‍👩‍👧‍👦 and 🇻🇳 as one character each".to_string(),
        ),
        (
            block_list::KIND,
            BlockAttrs::from_flag(LIST_ORDERED, true),
            "Headings and lists are block kinds".to_string(),
        ),
        (
            block_list::KIND,
            BlockAttrs::from_flag(LIST_ORDERED, true),
            "The toolbar acts on the block you edited last".to_string(),
        ),
    ])
}
