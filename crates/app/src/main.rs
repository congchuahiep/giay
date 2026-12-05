use freya::{
    prelude::*,
    winit::platform::windows::{BackdropType, WindowExtWindows},
};

use editor::{
    BlockAttrs, BlockType, Document, DocumentEditor, Editor, HEADING_LEVEL, LIST_ORDERED,
};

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
        (
            BlockType::heading(),
            heading(1),
            "Freya WYSIWYG".to_string(),
        ),
        (
            BlockType::paragraph(),
            BlockAttrs::default(),
            "A block based editor built with Freya. Every line is its own block, and inline formatting lives on runs inside the block.".to_string(),
        ),
        (
            BlockType::heading(),
            heading(2),
            "Try it".to_string(),
        ),
        (
            BlockType::list(),
            BlockAttrs::default(),
            "Select text across two blocks: press Shift+Down, then Shift+Right".to_string(),
        ),
        (
            BlockType::list(),
            BlockAttrs::default(),
            "Enter splits a block, Backspace at the start merges it back".to_string(),
        ),
        (
            BlockType::list(),
            BlockAttrs::default(),
            "The caret steps over ế, 👨‍👩‍👧‍👦 and 🇻🇳 as one character each".to_string(),
        ),
        (
            BlockType::list(),
            ordered(),
            "Headings and lists are block kinds".to_string(),
        ),
        (
            BlockType::list(),
            ordered(),
            "The toolbar acts on the block you edited last".to_string(),
        ),
    ])
}

/// The attributes a heading of `level` carries.
fn heading(level: i64) -> BlockAttrs {
    BlockAttrs::default().with_number(HEADING_LEVEL, level)
}

/// The attributes of an ordered list item.
fn ordered() -> BlockAttrs {
    BlockAttrs::default().with_flag(LIST_ORDERED, true)
}
