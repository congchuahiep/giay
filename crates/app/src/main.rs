use block_code::Code;
use block_divider::Divider;
use block_heading::{Heading, LEVEL as HEADING_LEVEL};
use block_list::{Bullet, CHECKED as LIST_CHECKED, Numbered, Task};
use block_paragraph::Paragraph;
use block_quote::Quote;
use editor::{
    Block, BlockAttrs, Document, Editor, EditorView, GraphemeOffset, PluginOverlays, Point,
    Registry,
};
use freya::{
    prelude::*,
    winit::platform::windows::{BackdropType, WindowExtWindows},
};
use mention::{Mention, Person};
use theme::use_window_theme;
use toolbar::Toolbar;

fn main() {
    launch(
        LaunchConfig::new().with_window(
            WindowConfig::new(|| {
                let registry = registry();
                let mut editor =
                    Editor::new(sample_document(), registry.schema(block_paragraph::KIND));
                sample_mention(&mut editor);

                App { editor, registry, key: DiffKey::None }
            })
            .with_title("Giấy")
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
    editor: Editor,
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
        let theme = use_window_theme();

        // The editing state is built once, when the window mounts; the toolbar
        // and the block list share it.
        let editor = use_state(|| self.editor.clone());
        let theme = theme.read();
        let text_color = theme.color(ColorRole::TextPrimary);

        rect()
            .expanded()
            .max_height(Size::Fill)
            .background(Color::TRANSPARENT)
            .color(text_color)
            .padding(5.)
            .child(
                rect()
                    .background(theme.color(ColorRole::Background))
                    .rounded()
                    .border(
                        Border::new()
                            .fill(theme.color(ColorRole::Border))
                            .width(1.)
                            .alignment(BorderAlignment::Outer),
                    )
                    .overflow(Overflow::Clip)
                    .content(Content::Flex)
                    .child(
                        rect()
                            .position(Position::new_absolute().bottom(16.))
                            .layer(Layer::Overlay)
                            .width(Size::fill())
                            .horizontal()
                            .main_align(Alignment::Center)
                            .child(Toolbar::new(editor)),
                    )
                    .child(PluginOverlays::new(editor, self.registry.clone()))
                    .child(
                        ScrollView::new()
                            .width(Size::fill())
                            .height(Size::flex(1.))
                            .spacing(12.)
                            .child(
                                EditorView::new(editor, self.registry.clone())
                                    .padding(24.)
                                    .margin(Gaps::new(0., 0., 88., 0.)),
                            ),
                    ),
            )
    }
}

/// The plugins the editor runs with.
fn registry() -> Registry {
    Registry::new(vec![
        Box::new(Paragraph),
        Box::new(Heading),
        Box::new(Quote),
        Box::new(Bullet),
        Box::new(Numbered),
        Box::new(Task),
        Box::new(Code),
        Box::new(Divider),
        Box::new(Mention::new(people())),
    ])
}

/// The people the demo can mention.
fn people() -> Vec<Person> {
    vec![
        Person { id: "u_alice".to_string(), name: "Alice".to_string() },
        Person { id: "u_bao".to_string(), name: "Bảo".to_string() },
        Person { id: "u_chi".to_string(), name: "Chi".to_string() },
        Person { id: "u_dung".to_string(), name: "Dũng".to_string() },
    ]
}

fn sample_document() -> Document {
    Document::from_blocks([
        (
            block_heading::KIND,
            BlockAttrs::from_number(HEADING_LEVEL, 1),
            "Giấy".to_string(),
        ),
        (
            block_paragraph::KIND,
            BlockAttrs::default(),
            "A block based editor built with Freya. Every line is its own block, and inline formatting lives on runs inside the block.".to_string(),
        ),
        (
            block_quote::KIND,
            BlockAttrs::default(),
            "A quote keeps a bar on its left, and Enter starts the paragraph under it.".to_string(),
        ),
        (block_divider::KIND, BlockAttrs::default(), String::new()),
        (
            block_heading::KIND,
            BlockAttrs::from_number(HEADING_LEVEL, 2),
            "Try it".to_string(),
        ),
        (
            block_code::KIND,
            BlockAttrs::from_text(block_code::LANGUAGE, "rust"),
            "fn main() {\n    println!(\"xin chào\");\n}".to_string(),
        ),
        (
            block_list::BULLET,
            BlockAttrs::default(),
            "Select text across two blocks: press Shift+Down, then Shift+Right".to_string(),
        ),
        (
            block_list::BULLET,
            BlockAttrs::default(),
            "Enter splits a block, Backspace at the start merges it back".to_string(),
        ),
        (
            block_list::BULLET,
            BlockAttrs::default(),
            "The caret steps over ế, 👨‍👩‍👧‍👦 and 🇻🇳 as one character each".to_string(),
        ),
        (
            block_list::TASK,
            BlockAttrs::from_flag(LIST_CHECKED, true),
            "Click a checkbox to toggle it".to_string(),
        ),
        (
            block_list::TASK,
            BlockAttrs::default(),
            "Enter starts the next item unchecked".to_string(),
        ),
        (
            block_list::NUMBERED,
            BlockAttrs::default(),
            "Headings and lists are block kinds".to_string(),
        ),
        (
            block_list::NUMBERED,
            BlockAttrs::default(),
            "The toolbar acts on the block you edited last".to_string(),
        ),
        (
            block_heading::KIND,
            BlockAttrs::from_number(HEADING_LEVEL, 1),
            "Giấy".to_string(),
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
            BlockAttrs::from_text(block_code::LANGUAGE, "rust"),
            "fn main() {\n    println!(\"xin chào\");\n}".to_string(),
        ),
        (
            block_list::BULLET,
            BlockAttrs::default(),
            "Select text across two blocks: press Shift+Down, then Shift+Right".to_string(),
        ),
        (
            block_list::BULLET,
            BlockAttrs::default(),
            "Enter splits a block, Backspace at the start merges it back".to_string(),
        ),
        (
            block_list::BULLET,
            BlockAttrs::default(),
            "The caret steps over ế, 👨‍👩‍👧‍👦 and 🇻🇳 as one character each".to_string(),
        ),
        (
            block_list::NUMBERED,
            BlockAttrs::default(),
            "Headings and lists are block kinds".to_string(),
        ),
        (
            block_list::NUMBERED,
            BlockAttrs::default(),
            "The toolbar acts on the block you edited last".to_string(),
        ),
        (
            block_heading::KIND,
            BlockAttrs::from_number(HEADING_LEVEL, 1),
            "Giấy".to_string(),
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
            BlockAttrs::from_text(block_code::LANGUAGE, "rust"),
            "fn main() {\n    println!(\"xin chào\");\n}".to_string(),
        ),
        (
            block_list::BULLET,
            BlockAttrs::default(),
            "Select text across two blocks: press Shift+Down, then Shift+Right".to_string(),
        ),
        (
            block_list::BULLET,
            BlockAttrs::default(),
            "Enter splits a block, Backspace at the start merges it back".to_string(),
        ),
        (
            block_list::BULLET,
            BlockAttrs::default(),
            "The caret steps over ế, 👨‍👩‍👧‍👦 and 🇻🇳 as one character each".to_string(),
        ),
        (
            block_list::NUMBERED,
            BlockAttrs::default(),
            "Headings and lists are block kinds".to_string(),
        ),
        (
            block_list::NUMBERED,
            BlockAttrs::default(),
            "The toolbar acts on the block you edited last".to_string(),
        ),
        (
            block_heading::KIND,
            BlockAttrs::from_number(HEADING_LEVEL, 1),
            "Giấy".to_string(),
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
            BlockAttrs::from_text(block_code::LANGUAGE, "rust"),
            "fn main() {\n    println!(\"xin chào\");\n}".to_string(),
        ),
        (
            block_list::BULLET,
            BlockAttrs::default(),
            "Select text across two blocks: press Shift+Down, then Shift+Right".to_string(),
        ),
        (
            block_list::BULLET,
            BlockAttrs::default(),
            "Enter splits a block, Backspace at the start merges it back".to_string(),
        ),
        (
            block_list::BULLET,
            BlockAttrs::default(),
            "The caret steps over ế, 👨‍👩‍👧‍👦 and 🇻🇳 as one character each".to_string(),
        ),
        (
            block_list::NUMBERED,
            BlockAttrs::default(),
            "Headings and lists are block kinds".to_string(),
        ),
        (
            block_list::NUMBERED,
            BlockAttrs::default(),
            "The toolbar acts on the block you edited last".to_string(),
        ),
        (
            block_heading::KIND,
            BlockAttrs::from_number(HEADING_LEVEL, 1),
            "Giấy".to_string(),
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
            BlockAttrs::from_text(block_code::LANGUAGE, "rust"),
            "fn main() {\n    println!(\"xin chào\");\n}".to_string(),
        ),
        (
            block_list::BULLET,
            BlockAttrs::default(),
            "Select text across two blocks: press Shift+Down, then Shift+Right".to_string(),
        ),
        (
            block_list::BULLET,
            BlockAttrs::default(),
            "Enter splits a block, Backspace at the start merges it back".to_string(),
        ),
        (
            block_list::BULLET,
            BlockAttrs::default(),
            "The caret steps over ế, 👨‍👩‍👧‍👦 and 🇻🇳 as one character each".to_string(),
        ),
        (
            block_list::NUMBERED,
            BlockAttrs::default(),
            "Headings and lists are block kinds".to_string(),
        ),
        (
            block_list::NUMBERED,
            BlockAttrs::default(),
            "The toolbar acts on the block you edited last".to_string(),
        ),
    ])
}

/// Replace the intro paragraph with a short line that holds one mention.
fn sample_mention(editor: &mut Editor) {
    let Some(id) = editor.document().blocks().get(1).map(Block::id) else {
        return;
    };
    let end = editor.block_len(id).unwrap_or(GraphemeOffset::ZERO);
    let alice = Person { id: "u_alice".to_string(), name: "Alice".to_string() };

    editor.place_caret(Point { block_id: id, index: GraphemeOffset::ZERO }, false);
    editor.place_caret(Point { block_id: id, index: end }, true);
    editor.insert_text("Type ");
    if let Some(index) = editor.replace_range_with_atom_at(
        id,
        GraphemeOffset::new(5)..GraphemeOffset::new(5),
        mention::atom(&alice),
    ) {
        editor.place_caret(Point { block_id: id, index }, false);
    }
    editor.insert_text(" to see a mention chip, or @ to pick one.");
}
