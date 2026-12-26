use block_callout::Callout;
use block_code::Code;
use block_divider::Divider;
use block_heading::{Heading, LEVEL as HEADING_LEVEL};
use block_image::{Image, ImageCaption};
use block_list::{Bullet, CHECKED as LIST_CHECKED, Numbered, Task};
use block_paragraph::Paragraph;
use block_quote::Quote;
use block_toc::Toc;
use editor::{
    Block, BlockAttrs, BlockData, Document, Editor, EditorView, GraphemeOffset, Point, Registry,
};
use editor_devtool::{PerformancePlugin, PerformanceProbe, use_devtool_window};
use freya::{
    prelude::*,
    winit::platform::windows::{BackdropType, WindowExtWindows},
};
use mention::{Mention, Person};
use theme::use_window_theme;
use toolbar::Toolbar;

fn main() {
    let performance = PerformanceProbe::new();
    launch(
        LaunchConfig::new().with_plugin(PerformancePlugin::new(performance.clone())).with_window({
            let performance = performance.clone();
            WindowConfig::new(move || {
                let registry = registry();
                let mut editor =
                    Editor::new(sample_document(), registry.schema(block_paragraph::KIND));
                sample_mention(&mut editor);
                sample_quote(&mut editor);
                sample_callout(&mut editor);
                sample_image(&mut editor);

                App { editor, registry, performance: performance.clone(), key: DiffKey::None }
            })
            .with_title("Giấy")
            .with_transparency(true)
            .with_background(Color::TRANSPARENT)
            .with_window_handle(|window| {
                window.set_system_backdrop(BackdropType::MainWindow);
            })
            .with_size(900., 700.)
        }),
    )
}

/// The window: the toolbar above the block list.
#[derive(PartialEq)]
struct App {
    editor: Editor,
    registry: Registry,
    performance: PerformanceProbe,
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

        // The editing state is built once, when the window mounts; the toolbar,
        // the block list and the devtool window share it.
        let editor = use_hook(|| State::create_global(self.editor.clone()));
        let devtool = use_devtool_window(editor, self.performance.clone());
        let theme = theme.read();
        let text_color = theme.color(ColorRole::TextPrimary);

        rect()
            .expanded()
            .max_height(Size::Fill)
            .background(Color::TRANSPARENT)
            .color(text_color)
            .on_global_key_down(devtool.on_global_key_down())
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
                    .child(
                        rect().width(Size::fill()).height(Size::flex(1.)).child(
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
        Box::new(Toc),
        Box::new(Callout::new()),
        Box::new(Bullet),
        Box::new(Numbered),
        Box::new(Task),
        Box::new(Code),
        Box::new(Divider),
        Box::new(Image::new()),
        Box::new(ImageCaption),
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

/// One section of the sample document, repeated to fill the scroll view.
fn section() -> Vec<BlockData> {
    vec![
        heading(1, "Giấy"),
        BlockData::from_text(
            block_paragraph::KIND,
            "A block based editor built with Freya. Every line is its own block, and inline formatting lives on runs inside the block.",
        ),
        BlockData::from_text(
            block_quote::KIND,
            "A quote keeps a bar on its left, and Enter starts the paragraph under it.",
        ),
        BlockData::from_text(
            block_list::BULLET,
            "Tab moves a block into the quote above it, Shift+Tab moves it out",
        ),
        BlockData::from_text(
            block_paragraph::KIND,
            "A quote holds any block, and Enter on its empty last line leaves it",
        ),
        BlockData::from_text(
            block_callout::KIND,
            "A callout keeps its icon and its color, and holds the blocks under it",
        )
        .with_attrs(
            BlockAttrs::from_text(block_callout::ICON, "💡")
                .with_text(block_callout::COLOR, "blue"),
        ),
        BlockData::from_text(
            block_paragraph::KIND,
            "Pick the icon on the left and the color on the right; Tab moves a line inside",
        ),
        BlockData::new(block_divider::KIND, Vec::new()),
        heading(2, "Try it"),
        BlockData::from_text(block_code::KIND, "fn main() {\n    println!(\"xin chào\");\n}")
            .with_attrs(BlockAttrs::from_text(block_code::LANGUAGE, "rust")),
        BlockData::from_text(
            block_list::BULLET,
            "Select text across two blocks: press Shift+Down, then Shift+Right",
        ),
        BlockData::from_text(
            block_list::BULLET,
            "Enter splits a block, Backspace at the start merges it back",
        ),
        BlockData::from_text(
            block_list::BULLET,
            "The caret steps over ế, 👨‍👩‍👧‍👦 and 🇻🇳 as one character each",
        ),
        BlockData::from_text(block_list::TASK, "Click a checkbox to toggle it")
            .with_attrs(BlockAttrs::from_flag(LIST_CHECKED, true)),
        BlockData::from_text(block_list::TASK, "Enter starts the next item unchecked"),
        BlockData::from_text(block_list::NUMBERED, "Headings and lists are block kinds"),
        BlockData::from_text(block_list::NUMBERED, "The toolbar acts on the block you edited last"),
    ]
}

/// A heading of `level` holding `text`.
fn heading(level: i64, text: &str) -> BlockData {
    BlockData::from_text(block_heading::KIND, text)
        .with_attrs(BlockAttrs::from_number(HEADING_LEVEL, level))
}

fn sample_document() -> Document {
    let mut blocks = Vec::new();
    for _ in 0..5 {
        blocks.extend(section());
    }
    blocks.insert(2, BlockData::new(block_toc::KIND, Vec::new()));
    blocks.insert(
        3,
        BlockData::new(block_image::KIND, Vec::new()).with_attrs(
            BlockAttrs::from_text(block_image::SRC, "https://picsum.photos/640/360")
                .with_flag(block_image::CAPTION_VISIBLE, true),
        ),
    );

    Document::from_blocks(blocks)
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
    let index = {
        let mut tx = editor.transaction();
        tx.insert_text_at_selection("Type ");
        tx.replace_range_with_atom(
            id,
            GraphemeOffset::new(5)..GraphemeOffset::new(5),
            mention::atom(&alice),
        )
    };
    if let Some(index) = index {
        editor.place_caret(Point { block_id: id, index }, false);
    }
    let mut tx = editor.transaction();
    tx.insert_text_at_selection(" to see a mention chip, or @ to pick one.");
}

/// Move the block under the first callout into it, so the sample shows the
/// blocks a callout holds.
fn sample_callout(editor: &mut Editor) {
    let Some(index) =
        editor.document().blocks().iter().position(|block| block.kind() == block_callout::KIND)
    else {
        return;
    };
    let Some(child) = editor.document().blocks().get(index + 1).map(Block::id) else {
        return;
    };

    editor.place_caret(Point { block_id: child, index: GraphemeOffset::ZERO }, false);
    let mut tx = editor.transaction();
    tx.indent_at_selection();
}

/// Move the two blocks under the first quote into it, so the sample shows a
/// container.
fn sample_quote(editor: &mut Editor) {
    let Some(index) =
        editor.document().blocks().iter().position(|block| block.kind() == block_quote::KIND)
    else {
        return;
    };
    let Some(first) = editor.document().blocks().get(index + 1).map(Block::id) else {
        return;
    };
    let Some(second) = editor.document().blocks().get(index + 2).map(Block::id) else {
        return;
    };

    editor.place_caret(Point { block_id: first, index: GraphemeOffset::ZERO }, false);
    {
        let mut tx = editor.transaction();
        tx.indent_at_selection();
    }
    editor.place_caret(Point { block_id: second, index: GraphemeOffset::ZERO }, false);
    let mut tx = editor.transaction();
    tx.indent_at_selection();
}

/// Fill the caption child of the sample image.
fn sample_image(editor: &mut Editor) {
    let Some(caption) = editor
        .document()
        .blocks()
        .iter()
        .find(|block| block.kind() == block_image::KIND)
        .and_then(|image| image.children().first())
        .map(Block::id)
    else {
        return;
    };
    editor.place_caret(Point { block_id: caption, index: GraphemeOffset::ZERO }, false);
    let mut tx = editor.transaction();
    tx.insert_text_at_selection("Ảnh minh họa");
}
