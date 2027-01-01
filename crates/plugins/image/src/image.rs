//! An image block stored as a URL, with one caption child block.

use editor::{
    Block, BlockAttrs, BlockData, BlockId, BlockParts, BlockPlugin, BlockRule, BlockType,
    ChildrenRule, Editor, GraphemeOffset, HtmlElement, Plugin, Point,
};
use freya::prelude::*;

use crate::image_caption::IMAGE_CAPTION;
use crate::view::ImageBlockView;

/// The kind of an image block.
pub const KIND: BlockType = BlockType::new("image");

/// The attribute an image block stores its URL in.
pub const SRC: &str = "src";

/// The attribute an image block stores whether its caption is shown in.
pub const CAPTION_VISIBLE: &str = "caption_visible";

/// The attribute an image block stores its width step in.
pub const WIDTH: &str = "width";

/// The attribute an image block stores its horizontal alignment in.
pub const ALIGN: &str = "align";

/// The attribute the image HTML element carries to mark itself.
const DATA_IMAGE: &str = "data-plugin-image";

/// The attribute the image HTML element carries for caption visibility.
const DATA_CAPTION_VISIBLE: &str = "data-caption-visible";

/// The attribute the image HTML element carries for its width step.
const DATA_WIDTH: &str = "data-width";

/// The attribute the image HTML element carries for its alignment.
const DATA_ALIGN: &str = "data-align";

/// The fallback width step used when every larger step exceeds the comfort height.
const FALLBACK_WIDTH: f32 = 50.;

/// The minimum width an image grows to when auto width is computed.
const MIN_AUTO_WIDTH: f32 = 100.;

/// The step between width choices above `MIN_AUTO_WIDTH`.
const WIDTH_STEP: f32 = 100.;

/// The height threshold used only to choose the initial image width.
const MAX_COMFORTABLE_HEIGHT: f32 = 500.;

/// The width of the placeholder before an image has a measured aspect ratio.
pub(super) const PLACEHOLDER_WIDTH: f32 = 360.;

/// The height of the placeholder before an image has a measured aspect ratio.
pub(super) const PLACEHOLDER_HEIGHT: f32 = 160.;

/// Where an image figure sits horizontally in the content column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ImageAlignment {
    Left,
    Center,
    Right,
}

impl ImageAlignment {
    pub(super) fn from_attrs(attrs: &BlockAttrs) -> Self {
        attrs.text(ALIGN).and_then(Self::parse).unwrap_or(Self::Center)
    }
}

impl ImageAlignment {
    pub(super) fn as_str(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Center => "center",
            Self::Right => "right",
        }
    }

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Left => "Left",
            Self::Center => "Center",
            Self::Right => "Right",
        }
    }

    pub(super) fn main_align(self) -> Alignment {
        match self {
            Self::Left => Alignment::Start,
            Self::Center => Alignment::Center,
            Self::Right => Alignment::End,
        }
    }

    pub(super) fn parse(value: &str) -> Option<Self> {
        match value {
            "left" => Some(Self::Left),
            "center" => Some(Self::Center),
            "right" => Some(Self::Right),
            _ => None,
        }
    }
}

/// Which edge of an image frame a resize handle sits on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ResizeEdge {
    Left,
    Right,
}

/// The in-progress pointer drag of a resize handle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct ResizeDrag {
    /// The edge whose handle started the drag.
    pub(super) edge: ResizeEdge,
    /// Pointer x in window coordinates when the drag started.
    pub(super) start_x: f32,
    /// Frame width when the drag started.
    pub(super) start_width: f32,
    /// Snapped frame width currently shown while dragging.
    pub(super) current_width: f32,
}

/// The width choices up to `available_width`: 50, then 100, 200, 300, ...
pub(super) fn width_steps(available_width: f32) -> Vec<f32> {
    let mut steps = vec![FALLBACK_WIDTH];
    let mut width = MIN_AUTO_WIDTH;
    while width <= available_width {
        steps.push(width);
        width += WIDTH_STEP;
    }
    steps
}

/// Parse a stored width step, accepting only `50` and multiples of `100` above it.
fn parse_width_text(text: &str) -> Option<f32> {
    let value: u32 = text.parse().ok()?;
    (value == 50 || (value >= 100 && value % 100 == 0)).then_some(value as f32)
}

/// Parse the `width` attribute when it holds a valid step.
pub(super) fn width_from_attrs(attrs: &BlockAttrs) -> Option<f32> {
    attrs.text(WIDTH).and_then(parse_width_text)
}

/// Format a width step for storage in the `width` attribute.
pub(super) fn width_text(width: f32) -> String {
    (width.round() as u32).to_string()
}

/// Choose the initial width from the natural size and available column width.
pub(super) fn auto_width(natural_width: f32, natural_height: f32, available_width: f32) -> f32 {
    if natural_width <= 0. || natural_height <= 0. {
        return FALLBACK_WIDTH;
    }

    let limit = available_width.min(natural_width.max(MIN_AUTO_WIDTH));
    let aspect = natural_width / natural_height;
    let mut chosen = None;
    for step in width_steps(available_width) {
        if step > limit + 0.001 {
            continue;
        }
        if step / aspect <= MAX_COMFORTABLE_HEIGHT + 0.001 {
            chosen = Some(step);
        }
    }

    chosen.unwrap_or(FALLBACK_WIDTH)
}

/// Snap `raw_width` to the closest width step.
fn snap_width(raw_width: f32, steps: &[f32]) -> f32 {
    steps
        .iter()
        .copied()
        .min_by(|left, right| {
            (left - raw_width)
                .abs()
                .total_cmp(&(right - raw_width).abs())
                .then_with(|| left.total_cmp(right))
        })
        .unwrap_or(FALLBACK_WIDTH)
}

/// Compute the snapped width after dragging `edge` from `start_x` to `pointer_x`.
pub(super) fn resized_width(
    edge: ResizeEdge,
    start_width: f32,
    start_x: f32,
    pointer_x: f32,
    steps: &[f32],
) -> f32 {
    let delta = pointer_x - start_x;
    let raw = match edge {
        ResizeEdge::Left => start_width - delta,
        ResizeEdge::Right => start_width + delta,
    };
    snap_width(raw.max(FALLBACK_WIDTH), steps)
}

/// Keep an explicit width within the available column, using the largest step that fits.
pub(super) fn clamp_width(width: f32, available_width: f32) -> f32 {
    if available_width <= 0. || width <= available_width {
        return width;
    }
    width_steps(available_width)
        .into_iter()
        .filter(|step| *step <= available_width)
        .max_by(f32::total_cmp)
        .unwrap_or(FALLBACK_WIDTH)
}

/// An image stored as a URL, with one caption child block.
pub struct Image;

impl Image {
    /// Creates the image plugin.
    pub fn new() -> Self {
        Self
    }
}

impl Default for Image {
    fn default() -> Self {
        Self::new()
    }
}

impl Plugin for Image {
    fn block_at(&self) -> Option<&dyn BlockPlugin> {
        Some(self)
    }
}

impl BlockPlugin for Image {
    fn from_html(&self, element: &HtmlElement) -> Option<BlockData> {
        let is_image = element.tag == "img"
            || (element.tag == "figure"
                && (element.attrs.contains_key(DATA_IMAGE) || element.attrs.contains_key(SRC)));
        if !is_image {
            return None;
        }

        let mut attrs = BlockAttrs::default();
        if let Some(src) = element.attrs.get(SRC) {
            attrs = attrs.with_text(SRC, src.clone());
        }
        if element.attrs.get(DATA_CAPTION_VISIBLE).is_some_and(|value| value == "true") {
            attrs = attrs.with_flag(CAPTION_VISIBLE, true);
        }
        if let Some(width) = element.attrs.get(DATA_WIDTH).and_then(|value| parse_width_text(value))
        {
            attrs = attrs.with_text(WIDTH, width_text(width));
        }
        if let Some(align) =
            element.attrs.get(DATA_ALIGN).and_then(|value| ImageAlignment::parse(value))
        {
            attrs = attrs.with_text(ALIGN, align.as_str());
        }
        Some(BlockData::new(KIND, Vec::new()).with_attrs(attrs))
    }

    fn html(&self, block: &Block, inner: &str) -> String {
        let src = block.attrs().text(SRC).unwrap_or("");
        let caption_visible = caption_visible(block);
        let width = width_from_attrs(block.attrs())
            .map(|width| format!(" {DATA_WIDTH}=\"{}\"", width_text(width)))
            .unwrap_or_default();
        let align = block
            .attrs()
            .text(ALIGN)
            .and_then(ImageAlignment::parse)
            .map(|align| format!(" {DATA_ALIGN}=\"{}\"", align.as_str()))
            .unwrap_or_default();
        format!(
            "<figure {DATA_IMAGE}=\"\" {DATA_CAPTION_VISIBLE}=\"{caption_visible}\"{width}{align}><img src=\"{}\">{inner}</figure>",
            escape_attribute(src)
        )
    }

    fn kind(&self) -> BlockType {
        KIND
    }

    fn render(&self, parts: BlockParts<'_>) -> Element {
        ImageBlockView::new(
            parts.block.id(),
            parts.state,
            Element::from(parts.text),
            parts.children,
            parts.content_size.width,
            parts.is_block_selected,
            parts.is_caret_focused,
        )
        .into_element()
    }

    fn rule(&self) -> BlockRule {
        BlockRule {
            children: ChildrenRule::Single(IMAGE_CAPTION),
            is_void: true,
            ..BlockRule::default()
        }
    }
}

/// Whether `block` shows its caption.
pub(crate) fn caption_visible(block: &Block) -> bool {
    block.attrs().flag(CAPTION_VISIBLE).unwrap_or(false)
}

/// Focuses the caption child of `image` and makes it visible.
pub(crate) fn show_caption(editor: &mut Editor, image: BlockId) -> bool {
    let Some(block) = editor.document().block(image) else {
        return false;
    };
    let Some(caption) = block.children().first() else {
        return false;
    };
    let caption_id = caption.id();
    let end = caption.len_graphemes();
    let attrs = block.attrs().clone().with_flag(CAPTION_VISIBLE, true);
    {
        let mut tx = editor.transaction();
        tx.set_block_attrs(image, attrs);
    }
    editor.place_caret(Point { block_id: caption_id, index: end }, false);
    editor.refocus_at_selection();
    true
}

/// Hides the caption of `image`, moving the caret out of it when it is there.
pub(crate) fn hide_caption(editor: &mut Editor, image: BlockId) -> bool {
    let Some(block) = editor.document().block(image) else {
        return false;
    };
    let caption_id = block.children().first().map(Block::id);
    let attrs = block.attrs().clone().with_flag(CAPTION_VISIBLE, false);
    {
        let mut tx = editor.transaction();
        tx.set_block_attrs(image, attrs);
    }
    if caption_id == Some(editor.caret().block_id) {
        editor.place_caret(Point { block_id: image, index: GraphemeOffset::ZERO }, false);
    }
    editor.refocus_at_selection();
    true
}

/// Shows or hides the caption of `image` from its current visibility.
pub(crate) fn toggle_caption(editor: &mut Editor, image: BlockId) -> bool {
    let Some(block) = editor.document().block(image) else {
        return false;
    };
    if caption_visible(block) { hide_caption(editor, image) } else { show_caption(editor, image) }
}

/// `text` with the characters an HTML attribute value reads as markup replaced.
fn escape_attribute(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::rc::Rc;
    use std::thread;
    use std::time::Duration;

    use editor::{
        Block, BlockAttrs, BlockData, BlockId, BlockPlugin, BlockType, ChildrenRule, Document,
        Editor, EditorView, GraphemeOffset, Key, MarkPlugin, MarkType, Marks, Modifiers, NamedKey,
        Plugin, Point, Registry,
    };
    use freya::elements::image::Image as FreyaImage;
    use freya::elements::paragraph::Paragraph;
    use freya_testing::prelude::*;
    use theme::{Theme, ThemeColor, ThemeMode};

    use super::*;
    use crate::image_caption::{IMAGE_CAPTION, ImageCaption};

    fn test_theme() -> Theme {
        Theme::new(
            ThemeMode::Light,
            &[
                (ThemeColor::BgHighlight, Color::from_rgb(40, 80, 120)),
                (ThemeColor::Focus, Color::from_rgb(35, 131, 226)),
                (ThemeColor::Text, Color::from_rgb(30, 30, 30)),
            ],
        )
    }

    /// The kind the editor falls back to.
    const TEXT: BlockType = BlockType::new("text");

    const BOLD: MarkType = MarkType::new("bold");
    const ITALIC: MarkType = MarkType::new("italic");

    /// One red pixel as an encoded PNG.
    const PIXEL_PNG: &[u8] = &[
        137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 6,
        0, 0, 0, 31, 21, 196, 137, 0, 0, 0, 1, 115, 82, 71, 66, 0, 174, 206, 28, 233, 0, 0, 0, 4,
        103, 65, 77, 65, 0, 0, 177, 143, 11, 252, 97, 5, 0, 0, 0, 9, 112, 72, 89, 115, 0, 0, 14,
        195, 0, 0, 14, 195, 1, 199, 111, 168, 100, 0, 0, 0, 13, 73, 68, 65, 84, 24, 87, 99, 248,
        207, 192, 240, 3, 1, 0, 5, 0, 1, 255, 166, 92, 155, 93, 0, 0, 0, 0, 73, 69, 78, 68, 174,
        66, 96, 130,
    ];

    /// A 40x20 PNG with an opaque red left half and a transparent right half.
    const WASH_PNG: &[u8] = &[
        137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 40, 0, 0, 0, 20, 8,
        6, 0, 0, 0, 255, 70, 127, 187, 0, 0, 0, 1, 115, 82, 71, 66, 0, 174, 206, 28, 233, 0, 0, 0,
        4, 103, 65, 77, 65, 0, 0, 177, 143, 11, 252, 97, 5, 0, 0, 0, 9, 112, 72, 89, 115, 0, 0, 14,
        195, 0, 0, 14, 195, 1, 199, 111, 168, 100, 0, 0, 0, 106, 73, 68, 65, 84, 72, 75, 173, 205,
        177, 13, 0, 48, 16, 131, 64, 239, 191, 244, 167, 167, 189, 32, 209, 194, 110, 187, 159,
        238, 55, 29, 168, 237, 51, 29, 168, 237, 51, 29, 168, 237, 51, 29, 168, 237, 51, 29, 168,
        237, 51, 29, 168, 237, 51, 29, 168, 237, 51, 29, 168, 237, 51, 29, 168, 237, 51, 29, 168,
        237, 51, 29, 168, 237, 51, 29, 168, 237, 51, 29, 168, 237, 51, 29, 168, 237, 51, 29, 168,
        237, 51, 29, 168, 237, 51, 29, 168, 237, 51, 29, 168, 237, 51, 29, 168, 237, 51, 29, 168,
        237, 51, 29, 168, 237, 51, 29, 168, 237, 43, 15, 85, 83, 29, 14, 108, 153, 65, 171, 0, 0,
        0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
    ];

    struct TestMarks;

    impl Plugin for TestMarks {
        fn mark(&self) -> Option<&dyn MarkPlugin> {
            Some(self)
        }
    }

    impl MarkPlugin for TestMarks {
        fn kinds(&self) -> &'static [MarkType] {
            &[BOLD]
        }

        fn style(&self, _kind: MarkType, span: Span<'static>, _theme: &Theme) -> Span<'static> {
            span
        }

        fn html_tags(&self, kind: MarkType) -> &'static [&'static str] {
            if kind == BOLD { &["strong", "b"] } else { &[] }
        }
    }

    fn registry() -> Registry {
        Registry::new(vec![Box::new(Image::new()), Box::new(ImageCaption), Box::new(TestMarks)])
    }

    fn at(index: usize) -> GraphemeOffset {
        GraphemeOffset::new(index)
    }

    fn point(block_id: BlockId, index: usize) -> Point {
        Point { block_id, index: at(index) }
    }

    /// An editor with `before`, an image block, and `after`. A `Some` caption is
    /// visible and holds the given text; `None` leaves the caption hidden and
    /// empty.
    fn image_editor(src: Option<&str>, caption: Option<&str>) -> (Editor, BlockId, BlockId) {
        let mut attrs = src.map(|src| BlockAttrs::from_text(SRC, src)).unwrap_or_default();
        if caption.is_some() {
            attrs = attrs.with_flag(CAPTION_VISIBLE, true);
        }
        let mut editor = Editor::new(
            Document::from_blocks([
                BlockData::from_text(TEXT, "before"),
                BlockData::new(KIND, Vec::new()).with_attrs(attrs),
                BlockData::from_text(TEXT, "after"),
            ]),
            registry().schema(TEXT),
        );
        let image = editor.document().blocks()[1].id();
        let caption_id = editor.document().block(image).unwrap().children()[0].id();
        if let Some(text) = caption {
            if !text.is_empty() {
                editor.place_caret(point(caption_id, 0), false);
                editor.transaction().insert_text_at_selection(text);
            }
        }

        (editor, image, caption_id)
    }

    fn hide_caption(editor: &mut Editor, image: BlockId) {
        let attrs = editor
            .document()
            .block(image)
            .unwrap()
            .attrs()
            .clone()
            .with_flag(CAPTION_VISIBLE, false);
        editor.transaction().set_block_attrs(image, attrs);
    }

    fn key(editor: &mut Editor, block: &dyn BlockPlugin, key: Key, modifiers: Modifiers) -> bool {
        BlockPlugin::on_key(block, editor, &key, modifiers)
    }

    #[test]
    fn width_steps_use_fifty_and_then_multiples_of_one_hundred() {
        assert_eq!(width_steps(450.), vec![50., 100., 200., 300., 400.]);
        assert_eq!(width_steps(50.), vec![50.]);
        assert_eq!(width_steps(800.), vec![50., 100., 200., 300., 400., 500., 600., 700., 800.]);
    }

    #[test]
    fn auto_width_keeps_height_comfortable_and_never_upscales_small_images() {
        assert_eq!(auto_width(64., 64., 800.), 100.);
        assert_eq!(auto_width(150., 150., 800.), 100.);
        assert_eq!(auto_width(900., 1600., 800.), 200.);
        assert_eq!(auto_width(1600., 900., 600.), 600.);
        assert_eq!(auto_width(1000., 1000., 800.), 500.);
        assert_eq!(auto_width(1000., 750., 1000.), 600.);
        assert_eq!(auto_width(1000., 10000., 800.), 50.);
        assert_eq!(auto_width(64., 640., 800.), 50.);
    }

    #[test]
    fn resize_snaps_to_the_nearest_width_step() {
        let steps = width_steps(450.);
        assert_eq!(snap_width(30., &steps), 50.);
        assert_eq!(snap_width(140., &steps), 100.);
        assert_eq!(snap_width(160., &steps), 200.);
        assert_eq!(snap_width(999., &steps), 400.);
        assert_eq!(clamp_width(500., 450.), 400.);
        assert_eq!(clamp_width(300., 450.), 300.);
        assert_eq!(resized_width(ResizeEdge::Right, 100., 200., 295., &steps), 200.);
        assert_eq!(resized_width(ResizeEdge::Left, 100., 300., 205., &steps), 200.);
    }

    #[test]
    fn an_image_is_a_void_container_with_one_caption_child() {
        let rule = Image::new().rule();

        assert!(rule.is_void);
        assert!(!rule.is_continuation);
        assert_eq!(rule.children, ChildrenRule::Single(IMAGE_CAPTION));
        assert_eq!(ImageCaption.rule(), Default::default());

        let editor = Editor::new(
            Document::from_blocks([BlockData::new(KIND, Vec::new())]),
            registry().schema(TEXT),
        );
        let children = editor.document().blocks()[0].children();
        assert_eq!(children.len(), 1);
        assert_eq!(children[0].kind(), IMAGE_CAPTION);
        assert!(!caption_visible(&editor.document().blocks()[0]));
    }

    #[test]
    fn a_paragraph_under_an_image_does_not_indent_into_it() {
        let mut editor = Editor::new(
            Document::from_blocks([
                BlockData::new(KIND, Vec::new()),
                BlockData::from_text(TEXT, "paragraph"),
            ]),
            registry().schema(TEXT),
        );
        let paragraph = editor.document().blocks()[1].id();
        editor.place_caret(point(paragraph, 0), false);

        editor.transaction().indent_at_selection();

        assert_eq!(editor.document().parent_of(paragraph), None);
        assert_eq!(editor.document().blocks()[0].children().len(), 1);
    }

    #[test]
    fn an_image_does_not_indent_a_second_caption() {
        let (mut editor, image, caption) = image_editor(None, Some("first"));
        let second = BlockId::new();
        editor.transaction().insert_blocks_after(image, [Block::new(second, IMAGE_CAPTION)]);
        editor.place_caret(point(second, 0), false);

        editor.transaction().indent_at_selection();

        assert_eq!(editor.document().parent_of(caption), Some(image));
        assert_eq!(editor.document().parent_of(second), None);
        assert_eq!(editor.document().block(image).unwrap().children().len(), 1);
    }

    #[test]
    fn shift_enter_shows_and_focuses_the_single_caption() {
        let (mut editor, image, caption) = image_editor(None, Some("hello"));
        hide_caption(&mut editor, image);
        let (mut runner, state) = launch(editor);
        let placeholder = label_area(&runner, "Image has no valid URL").expect("image placeholder");
        runner.click_at(center(placeholder));
        sync(&mut runner);

        let press_shift_enter = |runner: &mut TestingRunner| {
            runner.send_event(PlatformEvent::Keyboard {
                name: KeyboardEventName::KeyDown,
                key: Key::Named(NamedKey::Enter),
                code: Code::Unidentified,
                modifiers: Modifiers::SHIFT,
            });
            sync(runner);
        };

        press_shift_enter(&mut runner);

        {
            let peek = state.peek();
            let block = peek.document().block(image).unwrap();
            assert_eq!(block.children().len(), 1);
            assert_eq!(block.children()[0].id(), caption);
            assert!(caption_visible(block));
            assert_eq!(peek.caret(), point(caption, 5));
        }

        let placeholder = label_area(&runner, "Image has no valid URL").expect("image placeholder");
        runner.click_at(center(placeholder));
        sync(&mut runner);
        press_shift_enter(&mut runner);
        assert_eq!(state.peek().document().block(image).unwrap().children().len(), 1);
        assert_eq!(state.peek().caret(), point(caption, 5));
    }

    #[test]
    fn enter_on_an_image_starts_a_paragraph_after_it() {
        let (mut editor, image, _) = image_editor(None, None);
        editor.place_caret(point(image, 0), false);

        assert!(!key(&mut editor, &Image::new(), Key::Named(NamedKey::Enter), Modifiers::empty()));
        editor.transaction().insert_newline_at_selection();

        let top = editor.document().blocks();
        assert_eq!(top.len(), 4);
        assert_eq!(top[1].id(), image);
        assert_eq!(top[2].kind(), TEXT);
        assert_eq!(editor.caret().block_id, top[2].id());
    }

    #[test]
    fn backspace_at_the_start_of_a_caption_promotes_it_and_removes_the_image() {
        let (mut editor, image, caption) =
            image_editor(Some("https://example.com/a.png"), Some("hello"));
        editor.transaction().toggle_mark(caption, at(0)..at(2), BOLD);
        editor.place_caret(point(caption, 0), false);

        assert!(key(
            &mut editor,
            &ImageCaption,
            Key::Named(NamedKey::Backspace),
            Modifiers::empty()
        ));

        assert!(editor.document().block(image).is_none());
        assert_eq!(editor.document().parent_of(caption), None);
        let promoted = editor.document().block(caption).unwrap();
        assert_eq!(promoted.kind(), TEXT);
        assert_eq!(promoted.text_plain(), "hello");
        assert_eq!(promoted.common_marks(at(0)..at(2)), Marks::default().with(BOLD, true));
        assert_eq!(editor.caret(), point(caption, 0));
    }

    #[test]
    fn backspace_with_a_selection_only_deletes_the_selection() {
        let (mut editor, image, caption) = image_editor(None, Some("hello"));
        editor.place_caret(point(caption, 4), true);
        editor.place_caret(point(caption, 1), false);
        editor.place_caret(point(caption, 4), true);
        assert!(!key(
            &mut editor,
            &ImageCaption,
            Key::Named(NamedKey::Backspace),
            Modifiers::empty()
        ));
        editor.transaction().delete_backward_at_selection();

        assert_eq!(editor.document().parent_of(caption), Some(image));
        assert_eq!(editor.document().block(caption).unwrap().text_plain(), "ho");
    }

    #[test]
    fn backspace_on_an_image_deletes_the_image_and_its_caption() {
        let (mut editor, image, caption) = image_editor(None, Some("hello"));
        editor.place_caret(point(image, 0), false);

        assert!(!key(
            &mut editor,
            &Image::new(),
            Key::Named(NamedKey::Backspace),
            Modifiers::empty()
        ));
        editor.transaction().delete_backward_at_selection();

        assert!(editor.document().block(image).is_none());
        assert!(editor.document().block(caption).is_none());
    }

    #[test]
    fn delete_at_the_end_of_a_caption_pulls_the_next_block_into_it() {
        let (mut editor, image, caption) = image_editor(None, Some("hi"));
        let after = editor.document().blocks()[2].id();
        editor.transaction().toggle_mark(after, at(0)..at(5), ITALIC);
        editor.place_caret(point(caption, 2), false);

        assert!(!key(&mut editor, &ImageCaption, Key::Named(NamedKey::Delete), Modifiers::empty()));
        editor.transaction().delete_forward_at_selection();

        assert_eq!(editor.document().parent_of(caption), Some(image));
        let block = editor.document().block(caption).unwrap();
        assert_eq!(block.text_plain(), "hiafter");
        assert_eq!(block.common_marks(at(2)..at(7)), Marks::default().with(ITALIC, true));
        assert_eq!(editor.document().blocks().len(), 2);
    }

    #[test]
    fn enter_in_a_caption_creates_a_paragraph_after_the_image() {
        let (mut editor, image, caption) = image_editor(None, Some("hello"));
        editor.transaction().toggle_mark(caption, at(0)..at(5), BOLD);
        editor.place_caret(point(caption, 2), false);

        assert!(key(&mut editor, &ImageCaption, Key::Named(NamedKey::Enter), Modifiers::empty()));

        assert_eq!(editor.document().block(image).unwrap().children().len(), 1);
        assert_eq!(editor.document().block(caption).unwrap().text_plain(), "he");
        let top = editor.document().blocks();
        let created = top[2].id();
        assert_eq!(top[2].kind(), TEXT);
        assert_eq!(top[2].text_plain(), "llo");
        assert_eq!(top[2].common_marks(at(0)..at(3)), Marks::default().with(BOLD, true));
        assert_eq!(editor.caret(), point(created, 0));
    }

    #[test]
    fn enter_in_a_nested_caption_keeps_the_paragraph_in_the_container() {
        let container = BlockType::new("container");
        let mut schema = registry().schema(TEXT);
        schema.insert(
            container,
            editor::BlockRule { children: ChildrenRule::Any, ..editor::BlockRule::default() },
        );
        let mut editor = Editor::new(
            Document::from_blocks([
                BlockData::new(container, Vec::new()),
                BlockData::new(KIND, Vec::new()),
                BlockData::from_text(TEXT, "after"),
            ]),
            schema,
        );
        let image = editor.document().blocks()[1].id();
        editor.place_caret(point(image, 0), false);
        {
            let mut tx = editor.transaction();
            tx.indent_at_selection();
        }
        let parent = editor.document().blocks()[0].id();
        assert_eq!(editor.document().parent_of(image), Some(parent));
        let caption = editor.document().block(image).unwrap().children()[0].id();
        editor.place_caret(point(caption, 0), false);
        {
            let mut tx = editor.transaction();
            tx.insert_text_at_selection("hello");
        }
        editor.place_caret(point(caption, 2), false);

        assert!(key(&mut editor, &ImageCaption, Key::Named(NamedKey::Enter), Modifiers::empty()));

        let created = editor.caret().block_id;
        assert_eq!(editor.document().block(image).unwrap().children().len(), 1);
        assert_eq!(editor.document().parent_of(image), Some(parent));
        assert_eq!(editor.document().parent_of(created), Some(parent));
        assert_eq!(editor.document().block(created).unwrap().text_plain(), "llo");
    }

    #[test]
    fn enter_in_a_caption_replaces_its_selection_before_splitting() {
        let (mut editor, image, caption) = image_editor(None, Some("hello"));
        editor.place_caret(point(caption, 4), false);
        editor.place_caret(point(caption, 1), false);
        editor.place_caret(point(caption, 4), true);

        assert!(key(&mut editor, &ImageCaption, Key::Named(NamedKey::Enter), Modifiers::empty()));

        assert_eq!(editor.document().block(image).unwrap().children().len(), 1);
        assert_eq!(editor.document().block(caption).unwrap().text_plain(), "h");
        assert_eq!(editor.document().blocks()[2].text_plain(), "o");
    }

    #[test]
    fn the_caption_html_round_trips_with_its_marks() {
        let (mut editor, image, caption) =
            image_editor(Some("https://example.com/a.png"), Some("cap"));
        editor.transaction().toggle_mark(caption, at(0)..at(3), BOLD);
        editor.place_caret(point(image, 0), false);
        editor.place_caret(point(caption, 3), true);

        let registry = registry();
        let (_, html) = registry.copy(&editor).unwrap();
        assert!(html.contains(
            "<figure data-plugin-image=\"\" data-caption-visible=\"true\"><img src=\"https://example.com/a.png\"><figcaption><strong>cap</strong></figcaption></figure>"
        ));

        let mut pasted = Editor::new(
            Document::from_blocks([BlockData::from_text(TEXT, "")]),
            registry.schema(TEXT),
        );
        {
            let mut tx = pasted.transaction();
            registry.paste(&mut tx, &html);
        }

        let pasted = pasted.document().blocks()[0].clone();
        assert_eq!(pasted.kind(), KIND);
        assert_eq!(pasted.attrs().text(SRC), Some("https://example.com/a.png"));
        assert!(caption_visible(&pasted));
        assert_eq!(pasted.children().len(), 1);
        assert_eq!(pasted.children()[0].kind(), IMAGE_CAPTION);
        assert_eq!(pasted.children()[0].text_plain(), "cap");
        assert_eq!(
            pasted.children()[0].common_marks(at(0)..at(3)),
            Marks::default().with(BOLD, true)
        );
    }

    #[test]
    fn width_and_alignment_round_trip_through_copy_and_html() {
        let (mut editor, image, caption) =
            image_editor(Some("https://example.com/a.png"), Some("cap"));
        {
            let attrs = editor
                .document()
                .block(image)
                .unwrap()
                .attrs()
                .clone()
                .with_text(WIDTH, "200")
                .with_text(ALIGN, "center");
            editor.transaction().set_block_attrs(image, attrs);
        }
        editor.place_caret(point(image, 0), false);
        editor.place_caret(point(caption, 3), true);

        let registry = registry();
        let (_, html) = registry.copy(&editor).unwrap();
        assert!(html.contains("data-width=\"200\""));
        assert!(html.contains("data-align=\"center\""));

        let mut pasted = Editor::new(
            Document::from_blocks([BlockData::from_text(TEXT, "")]),
            registry.schema(TEXT),
        );
        {
            let mut tx = pasted.transaction();
            registry.paste(&mut tx, &html);
        }
        let block = &pasted.document().blocks()[0];
        assert_eq!(block.attrs().text(WIDTH), Some("200"));
        assert_eq!(block.attrs().text(ALIGN), Some("center"));

        let mut raw = Editor::new(
            Document::from_blocks([BlockData::from_text(TEXT, "")]),
            registry.schema(TEXT),
        );
        {
            let mut tx = raw.transaction();
            registry.paste(
                &mut tx,
                "<figure data-plugin-image=\"\" data-caption-visible=\"false\" data-width=\"300\" data-align=\"right\"><img src=\"https://example.com/b.png\"></figure>",
            );
        }
        let block = &raw.document().blocks()[0];
        assert_eq!(block.attrs().text(WIDTH), Some("300"));
        assert_eq!(block.attrs().text(ALIGN), Some("right"));
    }

    #[test]
    fn raw_figure_and_img_html_paste_as_images() {
        let registry = registry();
        let mut editor = Editor::new(
            Document::from_blocks([BlockData::from_text(TEXT, "")]),
            registry.schema(TEXT),
        );
        {
            let mut tx = editor.transaction();
            registry.paste(
                &mut tx,
                "<figure><img src=\"https://example.com/a.png?x=1&amp;y=2\"><figcaption>cap</figcaption></figure>",
            );
        }

        let block = &editor.document().blocks()[0];
        assert_eq!(block.kind(), KIND);
        assert_eq!(block.attrs().text(SRC), Some("https://example.com/a.png?x=1&y=2"));
        assert_eq!(block.children().len(), 1);
        assert_eq!(block.children()[0].kind(), IMAGE_CAPTION);
        assert_eq!(block.children()[0].text_plain(), "cap");
        assert!(!caption_visible(block));

        let mut standalone = Editor::new(
            Document::from_blocks([BlockData::from_text(TEXT, "")]),
            registry.schema(TEXT),
        );
        {
            let mut tx = standalone.transaction();
            registry.paste(&mut tx, "<img src=\"https://example.com/b.png\">");
        }
        let block = &standalone.document().blocks()[0];
        assert_eq!(block.kind(), KIND);
        assert_eq!(block.attrs().text(SRC), Some("https://example.com/b.png"));
        assert_eq!(block.children().len(), 1);
        assert_eq!(block.children()[0].kind(), IMAGE_CAPTION);
        assert_eq!(block.children()[0].text_plain(), "");
        assert!(!caption_visible(block));
    }

    #[test]
    fn image_html_escapes_its_src_attribute() {
        let (editor, image, _) = image_editor(Some("https://example.com/a.png?x=1&y=\"2\""), None);
        let block = editor.document().block(image).unwrap();

        let html = Image::new().html(block, "");

        assert_eq!(
            html,
            "<figure data-plugin-image=\"\" data-caption-visible=\"false\"><img src=\"https://example.com/a.png?x=1&amp;y=&quot;2&quot;\"></figure>"
        );
    }

    fn launch_with_theme(editor: Editor) -> (TestingRunner, State<Editor>, State<Theme>) {
        let handle: Rc<RefCell<Option<State<Editor>>>> = Rc::new(RefCell::new(None));
        let state_handle = handle.clone();
        let theme_handle: Rc<RefCell<Option<State<Theme>>>> = Rc::new(RefCell::new(None));
        let theme_state = theme_handle.clone();
        let registry = registry();
        let mut runner = TestingRunner::new(
            move || {
                let editor = use_consume::<State<Editor>>();
                let registry = registry.clone();
                rect().expanded().child(EditorView::new(editor, registry))
            },
            (500., 400.).into(),
            move |runner| {
                runner.provide_root_context(|| {
                    let state = State::create(test_theme());
                    *theme_state.borrow_mut() = Some(state);
                    state
                });
                runner.provide_root_context(move || {
                    let state = State::create(editor.clone());
                    *state_handle.borrow_mut() = Some(state);
                    state
                });
            },
            1.,
        )
        .0;
        for _ in 0..4 {
            runner.sync_and_update();
        }
        let state = *handle.borrow().as_ref().expect("editor state");
        let theme = *theme_handle.borrow().as_ref().expect("theme state");
        (runner, state, theme)
    }

    fn launch(editor: Editor) -> (TestingRunner, State<Editor>) {
        let (runner, state, _) = launch_with_theme(editor);
        (runner, state)
    }

    fn label_area(runner: &TestingRunner, text: &str) -> Option<Area> {
        runner.find(|node, element| {
            Label::try_downcast(element)
                .filter(|label| label.text.as_ref() == text)
                .map(|_| node.layout().area)
        })
    }

    fn paragraph_area(runner: &TestingRunner, text: &str) -> Option<Area> {
        runner.find(|node, element| {
            Paragraph::try_downcast(element)
                .filter(|paragraph| {
                    paragraph.spans.iter().map(|span| span.text.as_ref()).collect::<String>()
                        == text
                })
                .map(|_| node.layout().area)
        })
    }

    fn center(area: Area) -> (f64, f64) {
        (
            (area.origin.x + area.size.width / 2.) as f64,
            (area.origin.y + area.size.height / 2.) as f64,
        )
    }

    fn wait_for_loaded_image(runner: &mut TestingRunner) -> Area {
        for _ in 0..200 {
            runner.poll(Duration::from_millis(10), Duration::from_millis(50));
            runner.sync_and_update();
            let found = runner.find(|node, element| {
                FreyaImage::try_downcast(element)
                    .filter(|_| (node.layout().area.size.width - 100.).abs() < 1.)
                    .map(|_| node.layout().area)
            });
            if let Some(area) = found {
                return area;
            }
        }
        panic!("loaded image");
    }

    fn sync(runner: &mut TestingRunner) {
        for _ in 0..4 {
            runner.sync_and_update();
        }
    }

    fn colored_rect_area(runner: &TestingRunner, color: Color) -> Option<Area> {
        runner.find(|node, element| {
            Rect::try_downcast(element)
                .filter(|rect| rect.style.background.as_color() == Some(color))
                .map(|_| node.layout().area)
        })
    }

    fn callback_rect_area(runner: &TestingRunner) -> Option<Area> {
        runner.find(|node, element| {
            Rect::try_downcast(element)
                .filter(|rect| matches!(rect.style.background, Fill::Callback(_)))
                .map(|_| node.layout().area)
        })
    }

    fn focus_ring_area(runner: &TestingRunner, color: Color) -> Option<Area> {
        runner.find(|node, element| {
            Rect::try_downcast(element)
                .filter(|rect| {
                    rect.style
                        .borders
                        .iter()
                        .any(|border| border.fill == color && border.width.top == 2.)
                })
                .map(|_| node.layout().area)
        })
    }

    fn assert_inside(inner: Area, outer: Area) {
        assert!(inner.origin.x >= outer.origin.x - 0.5, "{inner:?} outside {outer:?}");
        assert!(inner.origin.y >= outer.origin.y - 0.5, "{inner:?} outside {outer:?}");
        assert!(
            inner.origin.x + inner.size.width <= outer.origin.x + outer.size.width + 0.5,
            "{inner:?} outside {outer:?}"
        );
        assert!(
            inner.origin.y + inner.size.height <= outer.origin.y + outer.size.height + 0.5,
            "{inner:?} outside {outer:?}"
        );
    }

    #[test]
    fn an_image_focus_ring_excludes_its_caption() {
        let (editor, image, _) = image_editor(None, Some("cap"));
        let (mut runner, mut state, theme) = launch_with_theme(editor);
        let primary = theme.read().color(ThemeColor::Focus);
        let placeholder = runner
            .find(|node, element| {
                Rect::try_downcast(element)
                    .filter(|_| node.layout().area.size == Size2D::new(360., 160.))
                    .map(|_| node.layout().area)
            })
            .expect("placeholder box");
        let caption = paragraph_area(&runner, "cap").expect("caption");

        {
            let mut editor = state.write();
            editor.place_caret(point(image, 0), false);
            editor.refocus_at_selection();
        }
        sync(&mut runner);
        let ring = focus_ring_area(&runner, primary).expect("image focus ring");
        assert_eq!(
            ring.size,
            Size2D::new(placeholder.size.width + 4., placeholder.size.height + 4.)
        );
        assert!((ring.origin.x - (placeholder.origin.x - 2.)).abs() < 0.5);
        assert!((ring.origin.y - (placeholder.origin.y - 2.)).abs() < 0.5);
        assert!(ring.origin.y + ring.size.height <= caption.origin.y + 1.);
    }

    #[test]
    fn a_focused_placeholder_gets_a_ring_while_a_selected_range_gets_the_fill() {
        let (editor, _, _) = image_editor(None, None);
        let (mut runner, mut state, theme) = launch_with_theme(editor);
        let highlight = theme.read().color(ThemeColor::BgHighlight);
        let primary = theme.read().color(ThemeColor::Focus);
        let placeholder = label_area(&runner, "Image has no valid URL").expect("image placeholder");
        assert!(colored_rect_area(&runner, highlight).is_none());
        assert!(focus_ring_area(&runner, primary).is_none());

        runner.click_at(center(placeholder));
        sync(&mut runner);
        assert!(colored_rect_area(&runner, highlight).is_none());
        let ring = focus_ring_area(&runner, primary).expect("image focus ring");
        assert_eq!(ring.size, Size2D::new(364., 164.));
        let radius = runner.find(|_, element| {
            Rect::try_downcast(element)
                .filter(|rect| {
                    rect.style
                        .borders
                        .iter()
                        .any(|border| border.fill == primary && border.width.top == 2.)
                })
                .map(|rect| rect.style.corner_radius.top_left())
        });
        assert_eq!(radius, Some(2.));
        assert!(ring.origin.x + ring.size.width < 500.);

        let before = paragraph_area(&runner, "before").expect("before paragraph");
        runner.click_at(center(before));
        sync(&mut runner);
        assert_ne!(state.read().caret().block_id, state.read().document().blocks()[1].id());
        assert!(colored_rect_area(&runner, highlight).is_none());
        assert!(focus_ring_area(&runner, primary).is_none());

        let image_id = state.read().document().blocks()[1].id();
        let after_id = state.read().document().blocks()[2].id();
        {
            let mut editor = state.write();
            editor.place_caret(point(image_id, 0), false);
            editor.place_caret(point(after_id, 0), true);
        }
        sync(&mut runner);
        let wash = colored_rect_area(&runner, highlight).expect("image fill inside a range");
        assert_eq!(wash.size, Size2D::new(360., 160.));
        assert!(focus_ring_area(&runner, primary).is_none());

        runner.move_cursor_to(center(placeholder));
        sync(&mut runner);
        let show = label_area(&runner, "Show caption").expect("caption toggle");
        let change = label_area(&runner, "Change").expect("change url");
        assert_inside(show, wash);
        assert_inside(change, wash);

        {
            let mut editor = state.write();
            editor.place_caret(point(image_id, 0), false);
            editor.refocus_at_selection();
        }
        sync(&mut runner);
        assert!(colored_rect_area(&runner, highlight).is_none());
        assert!(focus_ring_area(&runner, primary).is_some());
    }

    #[test]
    fn a_focused_loaded_image_gets_a_ring_while_a_selected_range_gets_the_fill() {
        let port = serve_png_once(PIXEL_PNG);
        let src = format!("http://127.0.0.1:{port}/pixel.png");
        let (editor, image, _) = image_editor(Some(&src), None);
        let (mut runner, mut state, theme) = launch_with_theme(editor);
        let primary = theme.read().color(ThemeColor::Focus);
        let highlight = theme.read().color(ThemeColor::BgHighlight);

        let image_area = wait_for_loaded_image(&mut runner);
        let surface = runner
            .find(|node, element| {
                Rect::try_downcast(element)
                    .filter(|rect| {
                        rect.effect.as_ref().is_some_and(|effect| effect.overflow == Overflow::Clip)
                            && node.layout().area.size == image_area.size
                    })
                    .map(|_| node.layout().area)
            })
            .expect("clipped image surface");
        assert_eq!(surface.size, image_area.size);
        assert_eq!(surface.origin, image_area.origin);
        assert!(callback_rect_area(&runner).is_none());
        assert!(focus_ring_area(&runner, primary).is_none());

        {
            let mut editor = state.write();
            editor.place_caret(point(image, 0), false);
            editor.refocus_at_selection();
        }
        sync(&mut runner);
        assert!(callback_rect_area(&runner).is_none());
        let ring = focus_ring_area(&runner, primary).expect("image focus ring");
        assert!((ring.size.width - image_area.size.width - 4.).abs() < 1.);
        assert!((ring.size.height - image_area.size.height - 4.).abs() < 1.);

        let after = state.read().document().blocks()[2].id();
        {
            let mut editor = state.write();
            editor.place_caret(point(image, 0), false);
            editor.place_caret(point(after, 0), true);
        }
        sync(&mut runner);
        assert!(callback_rect_area(&runner).is_none());
        let fill = colored_rect_area(&runner, highlight).expect("selected image fill");
        assert!((fill.size.width - image_area.size.width).abs() < 1.);
        assert!((fill.size.height - image_area.size.height).abs() < 1.);
        assert!(focus_ring_area(&runner, primary).is_none());
    }

    #[test]
    fn a_selected_image_uses_a_rectangular_fill() {
        let port = serve_png_once(WASH_PNG);
        let src = format!("http://127.0.0.1:{port}/wash.png");
        let (editor, image, _) = image_editor(Some(&src), None);
        let (mut runner, mut state, theme) = launch_with_theme(editor);
        let highlight = theme.read().color(ThemeColor::BgHighlight);

        let area = wait_for_loaded_image(&mut runner);
        assert_eq!(area.size, Size2D::new(100., 50.));
        assert!(callback_rect_area(&runner).is_none());
        assert!(colored_rect_area(&runner, highlight).is_none());

        let after_block = state.read().document().blocks()[2].id();
        {
            let mut editor = state.write();
            editor.place_caret(point(image, 0), false);
            editor.place_caret(point(after_block, 0), true);
        }
        sync(&mut runner);
        assert!(callback_rect_area(&runner).is_none());
        let fill = colored_rect_area(&runner, highlight).expect("selected image fill");
        assert!((fill.size.width - area.size.width).abs() < 1.);
        assert!((fill.size.height - area.size.height).abs() < 1.);
        assert!((fill.origin.x - area.origin.x).abs() < 1.);
        assert!((fill.origin.y - area.origin.y).abs() < 1.);
    }

    #[test]
    fn arrow_keys_move_between_an_image_and_its_caption() {
        let (editor, image, caption) = image_editor(None, Some("cap"));
        let (mut runner, state) = launch(editor);

        let before = paragraph_area(&runner, "before").expect("before paragraph");
        runner.click_at(center(before));
        sync(&mut runner);
        runner.press_key(Key::Named(NamedKey::ArrowDown));
        sync(&mut runner);
        assert_eq!(state.peek().caret().block_id, image);

        runner.press_key(Key::Named(NamedKey::ArrowDown));
        sync(&mut runner);
        assert_eq!(state.peek().caret().block_id, caption);

        runner.press_key(Key::Named(NamedKey::ArrowUp));
        sync(&mut runner);
        assert_eq!(state.peek().caret().block_id, image);
    }

    #[test]
    fn vertical_movement_through_an_aligned_caption_keeps_the_window_column() {
        for align in ["left", "center", "right"] {
            let attrs = BlockAttrs::default()
                .with_flag(CAPTION_VISIBLE, true)
                .with_text(WIDTH, "200")
                .with_text(ALIGN, align);
            let mut editor = Editor::new(
                Document::from_blocks([
                    BlockData::from_text(TEXT, "before"),
                    BlockData::new(KIND, Vec::new()).with_attrs(attrs),
                    BlockData::from_text(TEXT, &"x".repeat(45)),
                ]),
                registry().schema(TEXT),
            );
            let image = editor.document().blocks()[1].id();
            let caption = editor.document().block(image).unwrap().children()[0].id();
            editor.place_caret(point(caption, 0), false);
            editor.transaction().insert_text_at_selection("caption text");
            let after = editor.document().blocks()[2].id();
            let (mut runner, state) = launch(editor);

            let caption_area = paragraph_area(&runner, "caption text").expect("caption paragraph");
            let after_area = paragraph_area(&runner, &"x".repeat(45)).expect("after paragraph");
            assert!(after_area.size.height < 40., "after paragraph wrapped");
            let x = caption_area.origin.x + 30.;
            runner.click_at((x as f64, center(after_area).1));
            sync(&mut runner);
            assert_eq!(state.peek().caret().block_id, after);
            assert!(state.peek().caret().index > at(0), "{align}: click missed the line");

            runner.press_key(Key::Named(NamedKey::ArrowUp));
            sync(&mut runner);
            let caret = state.peek().caret();
            assert_eq!(caret.block_id, caption, "{align}: did not land on the caption");
            assert!(caret.index > at(0), "{align}: caption caret landed at the start");

            runner.press_key(Key::Named(NamedKey::ArrowDown));
            sync(&mut runner);
            let back = state.peek().caret();
            assert_eq!(back.block_id, after, "{align}: did not return to the paragraph");
            assert!(back.index > at(0), "{align}: return caret landed at the start");
        }
    }

    #[test]
    fn arrow_keys_skip_a_hidden_caption() {
        let (mut editor, image, caption) = image_editor(None, Some("cap"));
        hide_caption(&mut editor, image);
        let after = editor.document().blocks()[2].id();
        let (mut runner, state) = launch(editor);
        assert!(paragraph_area(&runner, "cap").is_none());

        let before = paragraph_area(&runner, "before").expect("before paragraph");
        runner.click_at(center(before));
        sync(&mut runner);
        runner.press_key(Key::Named(NamedKey::ArrowDown));
        sync(&mut runner);
        assert_eq!(state.peek().caret().block_id, image);

        runner.press_key(Key::Named(NamedKey::ArrowDown));
        sync(&mut runner);
        assert_eq!(state.peek().caret().block_id, after);
        assert_ne!(state.peek().caret().block_id, caption);

        runner.press_key(Key::Named(NamedKey::ArrowUp));
        sync(&mut runner);
        assert_eq!(state.peek().caret().block_id, image);

        runner.press_key(Key::Named(NamedKey::ArrowRight));
        sync(&mut runner);
        assert_eq!(state.peek().caret().block_id, after);
    }

    #[test]
    fn hovering_an_image_toggles_its_caption_and_shows_change() {
        let (mut editor, image, caption) = image_editor(None, Some("cap"));
        hide_caption(&mut editor, image);
        let (mut runner, state) = launch(editor);
        let placeholder = label_area(&runner, "Image has no valid URL").expect("image placeholder");
        assert!(paragraph_area(&runner, "cap").is_none());
        assert!(label_area(&runner, "Show caption").is_none());
        assert!(label_area(&runner, "Change").is_none());

        runner.move_cursor_to(center(placeholder));
        sync(&mut runner);
        assert!(label_area(&runner, "Change").is_some());
        let show = label_area(&runner, "Show caption").expect("show caption button");
        runner.click_at(center(show));
        sync(&mut runner);

        let (visible, children) = {
            let state = state.peek();
            let block = state.document().block(image).unwrap();
            (caption_visible(block), block.children().to_vec())
        };
        assert!(visible);
        assert_eq!(children.len(), 1);
        assert_eq!(children[0].id(), caption);
        assert_eq!(state.peek().caret(), point(caption, 3));
        assert!(paragraph_area(&runner, "cap").is_some());

        let placeholder = label_area(&runner, "Image has no valid URL").expect("image placeholder");
        runner.move_cursor_to(center(placeholder));
        sync(&mut runner);
        let hide = label_area(&runner, "Hide caption").expect("hide caption button");
        runner.click_at(center(hide));
        sync(&mut runner);

        let (visible, after) = {
            let state = state.peek();
            let visible = caption_visible(state.document().block(image).unwrap());
            (visible, state.document().blocks()[2].id())
        };
        assert!(!visible);
        assert_eq!(state.peek().caret().block_id, image);
        assert!(paragraph_area(&runner, "cap").is_none());

        runner.press_key(Key::Named(NamedKey::ArrowDown));
        sync(&mut runner);
        assert_eq!(state.peek().caret().block_id, after);
    }

    #[test]
    fn the_url_dialog_rejects_an_empty_url_and_saves_a_valid_one() {
        let (editor, image, _) = image_editor(None, None);
        let (mut runner, state) = launch(editor);
        let placeholder = label_area(&runner, "Image has no valid URL").expect("image placeholder");
        runner.move_cursor_to(center(placeholder));
        sync(&mut runner);
        let button = label_area(&runner, "Change").expect("change url button");
        runner.click_at(center(button));
        sync(&mut runner);
        assert!(label_area(&runner, "Image URL").is_some());

        let save = label_area(&runner, "Save").expect("save button");
        runner.click_at(center(save));
        sync(&mut runner);
        assert!(label_area(&runner, "URL cannot be empty").is_some());
        assert_eq!(state.peek().document().block(image).unwrap().attrs().text(SRC), None);

        let input = paragraph_area(&runner, "https://...").expect("url input");
        runner.click_at(center(input));
        sync(&mut runner);
        runner.write_text("http://127.0.0.1:1/image.png");
        sync(&mut runner);
        let save = label_area(&runner, "Save").expect("save button");
        runner.click_at(center(save));
        sync(&mut runner);

        assert!(label_area(&runner, "Image URL").is_none());
        assert_eq!(
            state.peek().document().block(image).unwrap().attrs().text(SRC),
            Some("http://127.0.0.1:1/image.png")
        );
    }

    #[test]
    fn control_enter_on_a_focused_image_opens_the_url_dialog() {
        let (editor, image, _) = image_editor(None, None);
        let (mut runner, state) = launch(editor);
        let placeholder = label_area(&runner, "Image has no valid URL").expect("image placeholder");
        runner.click_at(center(placeholder));
        sync(&mut runner);
        assert_eq!(state.peek().caret().block_id, image);

        runner.send_event(PlatformEvent::Keyboard {
            name: KeyboardEventName::KeyDown,
            key: Key::Named(NamedKey::Enter),
            code: Code::Unidentified,
            modifiers: Modifiers::CONTROL,
        });
        sync(&mut runner);

        assert!(label_area(&runner, "Image URL").is_some());
    }

    #[test]
    fn alt_enter_on_a_focused_image_opens_the_alignment_popup() {
        let (editor, image, _) = image_editor(None, None);
        let (mut runner, state) = launch(editor);
        let placeholder = label_area(&runner, "Image has no valid URL").expect("image placeholder");
        runner.click_at(center(placeholder));
        sync(&mut runner);
        assert_eq!(state.peek().caret().block_id, image);

        runner.send_event(PlatformEvent::Keyboard {
            name: KeyboardEventName::KeyDown,
            key: Key::Named(NamedKey::Enter),
            code: Code::Unidentified,
            modifiers: Modifiers::ALT,
        });
        sync(&mut runner);
        assert!(label_area(&runner, "Left").is_some());

        runner.press_key(Key::Named(NamedKey::ArrowDown));
        sync(&mut runner);
        runner.press_key(Key::Named(NamedKey::Enter));
        sync(&mut runner);
        assert_eq!(
            state.peek().document().block(image).unwrap().attrs().text(ALIGN),
            Some("right")
        );
    }

    #[test]
    fn shift_enter_on_a_focused_image_shows_its_caption() {
        let (editor, image, _) = image_editor(None, None);
        let (mut runner, state) = launch(editor);
        let placeholder = label_area(&runner, "Image has no valid URL").expect("image placeholder");
        runner.click_at(center(placeholder));
        sync(&mut runner);

        runner.send_event(PlatformEvent::Keyboard {
            name: KeyboardEventName::KeyDown,
            key: Key::Named(NamedKey::Enter),
            code: Code::Unidentified,
            modifiers: Modifiers::SHIFT,
        });
        sync(&mut runner);

        let (visible, children) = {
            let state = state.peek();
            let block = state.document().block(image).unwrap();
            (caption_visible(block), block.children().to_vec())
        };
        assert_eq!(children.len(), 1);
        assert_eq!(children[0].kind(), IMAGE_CAPTION);
        assert!(visible);
        assert_eq!(state.peek().caret().block_id, children[0].id());
        assert!(label_area(&runner, "Add caption").is_some());
    }

    #[test]
    fn escape_closes_the_url_dialog() {
        let (editor, image, _) = image_editor(None, None);
        let (mut runner, state) = launch(editor);
        let before = paragraph_area(&runner, "before").expect("before paragraph");
        runner.click_at(center(before));
        sync(&mut runner);
        let placeholder = label_area(&runner, "Image has no valid URL").expect("image placeholder");
        runner.move_cursor_to(center(placeholder));
        sync(&mut runner);
        let button = label_area(&runner, "Change").expect("change url button");
        runner.click_at(center(button));
        sync(&mut runner);
        assert!(label_area(&runner, "Image URL").is_some());

        runner.press_key(Key::Named(NamedKey::Escape));
        sync(&mut runner);
        assert!(label_area(&runner, "Image URL").is_none());

        runner.press_key(Key::Named(NamedKey::ArrowDown));
        sync(&mut runner);
        assert_eq!(state.peek().caret().block_id, image);
    }

    #[test]
    fn alignment_defaults_to_center_and_the_popup_aligns_the_figure() {
        let (editor, image, _) = image_editor(None, None);
        let (mut runner, state) = launch(editor);
        let placeholder = label_area(&runner, "Image has no valid URL").expect("image placeholder");
        assert_eq!(state.peek().document().block(image).unwrap().attrs().text(ALIGN), None);
        let centered_origin = placeholder.origin.x;

        runner.move_cursor_to(center(placeholder));
        sync(&mut runner);
        let button = label_area(&runner, "Align").expect("align button");
        runner.click_at(center(button));
        sync(&mut runner);
        assert!(label_area(&runner, "Left").is_some());
        assert!(label_area(&runner, "Center").is_some());
        assert!(label_area(&runner, "Right").is_some());

        let left = label_area(&runner, "Left").expect("left option");
        runner.click_at(center(left));
        sync(&mut runner);
        assert_eq!(state.peek().document().block(image).unwrap().attrs().text(ALIGN), Some("left"));
        let left_origin =
            label_area(&runner, "Image has no valid URL").expect("image placeholder").origin.x;
        let left_shift = centered_origin - left_origin;
        assert!((left_shift - 66.).abs() < 2., "left shift was {left_shift}");

        let placeholder = label_area(&runner, "Image has no valid URL").expect("image placeholder");
        runner.move_cursor_to(center(placeholder));
        sync(&mut runner);
        let button = label_area(&runner, "Align").expect("align button");
        runner.click_at(center(button));
        sync(&mut runner);
        let middle = label_area(&runner, "Center").expect("center option");
        runner.click_at(center(middle));
        sync(&mut runner);
        assert_eq!(
            state.peek().document().block(image).unwrap().attrs().text(ALIGN),
            Some("center")
        );
        let centered =
            label_area(&runner, "Image has no valid URL").expect("image placeholder").origin.x;
        assert!((centered - centered_origin).abs() < 2., "center origin was {centered}");

        let placeholder = label_area(&runner, "Image has no valid URL").expect("image placeholder");
        runner.move_cursor_to(center(placeholder));
        sync(&mut runner);
        let button = label_area(&runner, "Align").expect("align button");
        runner.click_at(center(button));
        sync(&mut runner);
        let right = label_area(&runner, "Right").expect("right option");
        runner.click_at(center(right));
        sync(&mut runner);
        assert_eq!(
            state.peek().document().block(image).unwrap().attrs().text(ALIGN),
            Some("right")
        );
        let right_origin =
            label_area(&runner, "Image has no valid URL").expect("image placeholder").origin.x;
        let right_shift = right_origin - centered_origin;
        assert!((right_shift - 66.).abs() < 2., "right shift was {right_shift}");
    }

    #[test]
    fn the_alignment_popup_moves_with_arrows_without_moving_the_editor_caret() {
        let (editor, image, _) = image_editor(None, None);
        let (mut runner, state) = launch(editor);
        let before = paragraph_area(&runner, "before").expect("before paragraph");
        runner.click_at(center(before));
        sync(&mut runner);
        let caret_before = state.peek().caret();
        assert_ne!(caret_before.block_id, image);

        let placeholder = label_area(&runner, "Image has no valid URL").expect("image placeholder");
        runner.move_cursor_to(center(placeholder));
        sync(&mut runner);
        let button = label_area(&runner, "Align").expect("align button");
        runner.click_at(center(button));
        sync(&mut runner);
        assert!(label_area(&runner, "Left").is_some());
        assert!(label_area(&runner, "Center").is_some());
        assert!(label_area(&runner, "Right").is_some());

        runner.press_key(Key::Named(NamedKey::ArrowDown));
        sync(&mut runner);
        assert_eq!(state.peek().caret(), caret_before);
        assert_eq!(state.peek().document().block(image).unwrap().attrs().text(ALIGN), None);

        runner.press_key(Key::Named(NamedKey::Enter));
        sync(&mut runner);
        assert_eq!(
            state.peek().document().block(image).unwrap().attrs().text(ALIGN),
            Some("right")
        );
        assert!(label_area(&runner, "Right").is_none());
        assert_eq!(state.peek().caret(), caret_before);

        runner.press_key(Key::Named(NamedKey::ArrowDown));
        sync(&mut runner);
        assert_eq!(state.peek().caret().block_id, image);
    }

    #[test]
    fn escape_closes_the_alignment_popup_and_returns_focus_to_the_editor() {
        let (editor, image, _) = image_editor(None, None);
        let (mut runner, state) = launch(editor);
        let before = paragraph_area(&runner, "before").expect("before paragraph");
        runner.click_at(center(before));
        sync(&mut runner);
        let placeholder = label_area(&runner, "Image has no valid URL").expect("image placeholder");
        runner.move_cursor_to(center(placeholder));
        sync(&mut runner);
        let button = label_area(&runner, "Align").expect("align button");
        runner.click_at(center(button));
        sync(&mut runner);
        assert!(label_area(&runner, "Left").is_some());

        runner.press_key(Key::Named(NamedKey::Escape));
        sync(&mut runner);
        assert!(label_area(&runner, "Left").is_none());

        runner.press_key(Key::Named(NamedKey::ArrowDown));
        sync(&mut runner);
        assert_eq!(state.peek().caret().block_id, image);
    }

    #[test]
    fn dragging_either_edge_snaps_width_and_keeps_aspect_ratio() {
        let port = serve_png_once(WASH_PNG);
        let src = format!("http://127.0.0.1:{port}/wash.png");
        let (editor, image, _) = image_editor(Some(&src), None);
        let (mut runner, state, _) = launch_with_theme(editor);

        let area = wait_for_loaded_image(&mut runner);
        assert_eq!(area.size, Size2D::new(100., 50.));

        let y = (area.origin.y + area.size.height / 2.) as f64;
        let handle_x = (area.origin.x + area.size.width - 2.) as f64;
        runner.move_cursor_to((handle_x, y));
        sync(&mut runner);
        runner.press_at((handle_x, y));
        sync(&mut runner);
        runner.move_cursor_to((handle_x + 95., y));
        sync(&mut runner);
        assert_eq!(runner.cursor_icon(), CursorIcon::EResize);
        runner.release_at((handle_x + 95., y));
        sync(&mut runner);
        assert_ne!(runner.cursor_icon(), CursorIcon::EResize);

        assert_eq!(state.peek().document().block(image).unwrap().attrs().text(WIDTH), Some("200"));
        let resized = runner
            .find(|node, element| FreyaImage::try_downcast(element).map(|_| node.layout().area))
            .expect("resized image");
        assert_eq!(resized.size, Size2D::new(200., 100.));

        let y = (resized.origin.y + resized.size.height / 2.) as f64;
        let left_handle_x = (resized.origin.x + 2.) as f64;
        runner.move_cursor_to((left_handle_x, y));
        sync(&mut runner);
        runner.press_at((left_handle_x, y));
        sync(&mut runner);
        runner.move_cursor_to((left_handle_x - 95., y));
        sync(&mut runner);
        assert_eq!(runner.cursor_icon(), CursorIcon::WResize);
        runner.release_at((left_handle_x - 95., y));
        sync(&mut runner);
        assert_ne!(runner.cursor_icon(), CursorIcon::WResize);

        assert_eq!(state.peek().document().block(image).unwrap().attrs().text(WIDTH), Some("300"));
        let resized = runner
            .find(|node, element| FreyaImage::try_downcast(element).map(|_| node.layout().area))
            .expect("left-resized image");
        assert_eq!(resized.size, Size2D::new(300., 150.));
    }

    #[test]
    fn changing_the_url_resets_width_and_keeps_alignment() {
        let (mut editor, image, _) = image_editor(None, None);
        {
            let attrs = editor
                .document()
                .block(image)
                .unwrap()
                .attrs()
                .clone()
                .with_text(WIDTH, "200")
                .with_text(ALIGN, "center");
            editor.transaction().set_block_attrs(image, attrs);
        }
        let (mut runner, state) = launch(editor);
        let placeholder = label_area(&runner, "Image has no valid URL").expect("image placeholder");
        runner.click_at(center(placeholder));
        sync(&mut runner);
        runner.send_event(PlatformEvent::Keyboard {
            name: KeyboardEventName::KeyDown,
            key: Key::Named(NamedKey::Enter),
            code: Code::Unidentified,
            modifiers: Modifiers::CONTROL,
        });
        sync(&mut runner);
        let input = paragraph_area(&runner, "https://...").expect("url input");
        runner.click_at(center(input));
        sync(&mut runner);
        runner.write_text("http://127.0.0.1:1/image.png");
        sync(&mut runner);
        let save = label_area(&runner, "Save").expect("save button");
        runner.click_at(center(save));
        sync(&mut runner);

        let attrs = state.peek().document().block(image).unwrap().attrs().clone();
        assert_eq!(attrs.text(SRC), Some("http://127.0.0.1:1/image.png"));
        assert_eq!(attrs.text(WIDTH), None);
        assert_eq!(attrs.text(ALIGN), Some("center"));
    }

    fn serve_png_once(bytes: &'static [u8]) -> u16 {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let mut buffer = [0u8; 1024];
                let _ = stream.read(&mut buffer);
                let header = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    bytes.len()
                );
                let _ = stream.write_all(header.as_bytes());
                let _ = stream.write_all(bytes);
                let _ = stream.flush();
            }
        });
        port
    }

    #[test]
    fn a_remote_image_url_loads_into_an_image_element() {
        let port = serve_png_once(PIXEL_PNG);
        let src = format!("http://127.0.0.1:{port}/pixel.png");
        let (editor, _, _) = image_editor(Some(&src), None);
        let (mut runner, _) = launch(editor);

        let mut loaded = false;
        for _ in 0..40 {
            runner.poll(Duration::from_millis(10), Duration::from_millis(50));
            runner.sync_and_update();
            if runner.find(|_, element| FreyaImage::try_downcast(element).map(|_| ())).is_some() {
                loaded = true;
                break;
            }
        }

        assert!(loaded, "the remote PNG never rendered an image element");
    }
}
