mod editing;
mod model;
mod ui;

#[cfg(test)]
mod layering;

use freya::{
    prelude::*,
    winit::platform::windows::{BackdropType, WindowExtWindows},
};

use crate::editing::DocumentEditor;
use crate::model::{BlockKind, Document};
use crate::ui::Editor;

fn main() {
    launch(
        LaunchConfig::new().with_window(
            WindowConfig::new(|| Editor::new(DocumentEditor::new(sample_document())))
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

fn sample_document() -> Document {
    Document::from_blocks([
        (BlockKind::Heading(1), "Freya WYSIWYG".to_string()),
        (
            BlockKind::Paragraph,
            "A block based editor built with Freya. Every line is its own block, and inline formatting lives on runs inside the block.".to_string(),
        ),
        (BlockKind::Heading(2), "Try it".to_string()),
        (
            BlockKind::Bulleted,
            "Select text across two blocks: press Shift+Down, then Shift+Right".to_string(),
        ),
        (
            BlockKind::Bulleted,
            "Enter splits a block, Backspace at the start merges it back".to_string(),
        ),
        (
            BlockKind::Bulleted,
            "The caret steps over ế, 👨‍👩‍👧‍👦 and 🇻🇳 as one character each".to_string(),
        ),
        (
            BlockKind::Numbered,
            "Headings and lists are block kinds".to_string(),
        ),
        (
            BlockKind::Numbered,
            "The toolbar acts on the block you edited last".to_string(),
        ),
    ])
}
