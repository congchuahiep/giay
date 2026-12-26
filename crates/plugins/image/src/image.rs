//! An image block stored as a URL, with one caption child block.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use editor::{
    Block, BlockAttrs, BlockData, BlockId, BlockParts, BlockPlugin, BlockRule, BlockType,
    ChildrenRule, Editor, GraphemeOffset, HtmlElement, Key, Modifiers, NamedKey, Plugin, Point,
    block_selection_overlay,
};
use freya::components::{
    Asset, AssetAge, AssetCacher, AssetConfiguration, DecodeMode, DecodeSize, ImageSource, Url,
    use_asset,
};
use freya::elements::image::{ImageHandle, SamplingMode};
use freya::engine::prelude::{BlendMode, Paint, SkRect, color_filters};
use freya::prelude::*;
use ui_behaviours::{Popup, use_popup};

use crate::image_caption::IMAGE_CAPTION;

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
const PLACEHOLDER_WIDTH: f32 = 360.;

/// The height of the placeholder before an image has a measured aspect ratio.
const PLACEHOLDER_HEIGHT: f32 = 160.;

/// The width of the right-edge resize handle, in pixels.
const RESIZE_HANDLE_WIDTH: f32 = 8.;

/// The URL dialogs mounted by the image blocks of one editor.
type Dialogs = Rc<RefCell<HashMap<BlockId, Popup>>>;

/// Where an image figure sits horizontally in the content column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ImageAlignment {
    Left,
    Center,
    Right,
}

impl ImageAlignment {
    fn from_attrs(attrs: &BlockAttrs) -> Self {
        attrs.text(ALIGN).and_then(Self::parse).unwrap_or(Self::Center)
    }
}

impl ImageAlignment {
    fn as_str(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Center => "center",
            Self::Right => "right",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Left => "Left",
            Self::Center => "Center",
            Self::Right => "Right",
        }
    }

    fn main_align(self) -> Alignment {
        match self {
            Self::Left => Alignment::Start,
            Self::Center => Alignment::Center,
            Self::Right => Alignment::End,
        }
    }

    fn parse(value: &str) -> Option<Self> {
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
enum ResizeEdge {
    Left,
    Right,
}

/// The in-progress pointer drag of a resize handle.
#[derive(Clone, Copy, Debug, PartialEq)]
struct ResizeDrag {
    /// The edge whose handle started the drag.
    edge: ResizeEdge,
    /// Pointer x in window coordinates when the drag started.
    start_x: f32,
    /// Frame width when the drag started.
    start_width: f32,
    /// Snapped frame width currently shown while dragging.
    current_width: f32,
}

/// The width choices up to `available_width`: 50, then 100, 200, 300, ...
fn width_steps(available_width: f32) -> Vec<f32> {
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
fn width_from_attrs(attrs: &BlockAttrs) -> Option<f32> {
    attrs.text(WIDTH).and_then(parse_width_text)
}

/// Format a width step for storage in the `width` attribute.
fn width_text(width: f32) -> String {
    (width.round() as u32).to_string()
}

/// Choose the initial width from the natural size and available column width.
fn auto_width(natural_width: f32, natural_height: f32, available_width: f32) -> f32 {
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
fn resized_width(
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
fn clamp_width(width: f32, available_width: f32) -> f32 {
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
pub struct Image {
    dialogs: Dialogs,
}

impl Image {
    /// Creates the image plugin with a fresh map of URL dialog handles.
    pub fn new() -> Self {
        Self { dialogs: Rc::new(RefCell::new(HashMap::new())) }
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

    fn on_key(&self, editor: &mut Editor, key: &Key, modifiers: Modifiers) -> bool {
        let Key::Named(NamedKey::Enter) = key else {
            return false;
        };
        let image = editor.caret().block_id;

        if modifiers.contains(Modifiers::SHIFT) {
            show_caption(editor, image);
            return true;
        }

        if modifiers.contains(Modifiers::CONTROL) || modifiers.contains(Modifiers::META) {
            let popup = self.dialogs.borrow().get(&image).copied();
            if let Some(popup) = popup {
                popup.open();
                return true;
            }
        }

        false
    }

    fn render(&self, parts: BlockParts<'_>) -> Element {
        ImageBlockView::new(
            parts.block.id(),
            parts.state,
            Element::from(parts.text),
            parts.children,
            parts.block_size.width,
            parts.is_block_selected,
            parts.is_selection_focused,
            self.dialogs.clone(),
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

/// The image block component: the viewer, the caption child, hover controls
/// and the URL dialog.
#[derive(PartialEq)]
pub(crate) struct ImageBlockView {
    block_id: BlockId,
    editor: State<Editor>,
    text: Element,
    children: Vec<Element>,
    available_width: f32,
    is_block_selected: bool,
    is_selection_focused: bool,
    dialogs: Dialogs,
    key: DiffKey,
}

impl ImageBlockView {
    pub(crate) fn new(
        block_id: BlockId,
        editor: State<Editor>,
        text: Element,
        children: Vec<Element>,
        available_width: f32,
        is_block_selected: bool,
        is_selection_focused: bool,
        dialogs: Dialogs,
    ) -> Self {
        Self {
            block_id,
            editor,
            text,
            children,
            available_width,
            is_block_selected,
            is_selection_focused,
            dialogs,
            key: DiffKey::None,
        }
    }
}

impl KeyExt for ImageBlockView {
    fn key_mut(&mut self) -> &mut DiffKey {
        &mut self.key
    }
}

impl Component for ImageBlockView {
    fn render(&self) -> impl IntoElement {
        let hovering = use_state(|| false);
        let natural = use_state(|| None::<Size2D>);
        let resizing = use_state(|| None::<ResizeDrag>);
        let popup = use_popup();
        let align_popup = use_popup();
        let root_size = *Platform::get().current_window().root_size.read();
        let popup = popup
            .with_anchor(Area::new(
                (root_size.width / 2. - 180., root_size.height / 2. - 80.).into(),
                Size2D::new(0., 0.),
            ))
            .with_backdrop(Color::from_argb(104, 0, 0, 0))
            .with_lock_scroll(true);
        let (src, caption_visible, attrs) = {
            let state = self.editor.read();
            let block = state.document().block(self.block_id);
            let src = block.and_then(|block| block.attrs().text(SRC).map(str::to_string));
            let caption_visible = block.is_some_and(caption_visible);
            let attrs = block.map(|block| block.attrs().clone()).unwrap_or_default();
            (src, caption_visible, attrs)
        };
        let explicit_width = width_from_attrs(&attrs);
        let align = ImageAlignment::from_attrs(&attrs);
        let draft = use_state(|| src.clone().unwrap_or_default());
        let error = use_state(|| None::<String>);
        let popup_open = popup.is_open();
        let align_open = align_popup.is_open();

        let mut draft = draft;
        let mut error = error;
        use_side_effect_with_deps(
            &(popup_open, src.clone()),
            move |(open, src): &(bool, Option<String>)| {
                if *open {
                    draft.set_if_modified(src.clone().unwrap_or_default());
                    error.set_if_modified(None);
                }
            },
        );
        let theme = use_theme();
        let dialogs = self.dialogs.clone();
        let block_id = self.block_id;
        use_drop(move || {
            dialogs.borrow_mut().remove(&block_id);
        });

        self.dialogs.borrow_mut().insert(self.block_id, popup);

        let on_pointer_enter = {
            let mut hovering = hovering;
            move |_: Event<PointerEventData>| hovering.set_if_modified(true)
        };
        let on_pointer_leave = {
            let mut hovering = hovering;
            move |_: Event<PointerEventData>| hovering.set_if_modified(false)
        };
        let on_image_down = {
            let editor = self.editor;
            let block_id = self.block_id;
            EventHandler::new(move |event: Event<PointerEventData>| {
                event.stop_propagation();
                let mut editor = editor;
                let mut state = editor.write();
                state.place_caret(Point { block_id, index: GraphemeOffset::ZERO }, false);
                state.refocus_at_selection();
            })
        };
        let on_toggle_caption = {
            let editor = self.editor;
            let block_id = self.block_id;
            EventHandler::new(move |event: Event<PressEventData>| {
                event.stop_propagation();
                let mut editor = editor;
                let mut state = editor.write();
                toggle_caption(&mut state, block_id);
            })
        };
        let on_open_url = {
            let popup = popup;
            let current = src.clone().unwrap_or_default();
            let mut draft = draft;
            let mut error = error;
            EventHandler::new(move |event: Event<PressEventData>| {
                event.stop_propagation();
                draft.set_if_modified(current.clone());
                error.set_if_modified(None);
                popup.open();
            })
        };
        let on_submit = {
            let editor = self.editor;
            let block_id = self.block_id;
            let popup = popup;
            let error = error;
            EventHandler::new(move |value: String| {
                commit_url(editor, block_id, popup, &value, error);
            })
        };
        let on_save = {
            let editor = self.editor;
            let block_id = self.block_id;
            let popup = popup;
            let draft = draft;
            let error = error;
            EventHandler::new(move |event: Event<PressEventData>| {
                event.stop_propagation();
                let value = draft.peek().clone();
                commit_url(editor, block_id, popup, &value, error);
            })
        };
        let on_cancel = {
            let editor = self.editor;
            let popup = popup;
            let error = error;
            EventHandler::new(move |event: Event<PressEventData>| {
                event.stop_propagation();
                close_dialog(editor, popup, error);
            })
        };
        let on_escape = {
            let editor = self.editor;
            let popup = popup;
            let error = error;
            EventHandler::new(move |event: Event<KeyboardEventData>| {
                if event.key == Key::Named(NamedKey::Escape) && popup.is_open() {
                    event.stop_propagation();
                    event.prevent_default();
                    close_dialog(editor, popup, error);
                }
            })
        };

        let theme = theme.read();
        let selection_color = theme.color(ColorRole::TextHighlight);
        let surface = theme.color(ColorRole::SurfaceSecondary);
        let border = theme.color(ColorRole::Border);
        let muted = theme.color(ColorRole::TextSecondary);
        let text_color = theme.color(ColorRole::TextPrimary);
        let error_color = theme.color(ColorRole::Error);
        let bounds = Popup::window_bounds(root_size);
        let parsed = src.as_deref().and_then(|value| Url::parse(value).ok());
        let hovered = hovering();
        let natural_size = natural();
        let drag = resizing();
        let available_width =
            if self.available_width > 0. { self.available_width } else { root_size.width };
        let (base_width, base_height) = match (parsed.as_ref(), natural_size) {
            (Some(_), Some(size)) if size.width > 0. && size.height > 0. => {
                let width = match explicit_width {
                    Some(width) => clamp_width(width, available_width),
                    None => auto_width(size.width, size.height, available_width),
                };
                let height = width * size.height / size.width;
                (width, height)
            }
            _ => (PLACEHOLDER_WIDTH, PLACEHOLDER_HEIGHT),
        };
        let (frame_width, frame_height) = if let Some(drag) = drag {
            let width = drag.current_width;
            let height = natural_size
                .filter(|size| size.width > 0. && size.height > 0.)
                .map(|size| width * size.height / size.width)
                .unwrap_or(base_height);
            (width, height)
        } else {
            (base_width, base_height)
        };
        let frame_size = Size2D::new(frame_width, frame_height);
        let can_resize = parsed.is_some() && natural_size.is_some();
        let controls_visible = hovered || drag.is_some() || align_open;

        let resize_down = move |edge: ResizeEdge| {
            let mut resizing = resizing;
            move |event: Event<PointerEventData>| {
                if !event.is_primary() {
                    return;
                }
                event.stop_propagation();
                let start_x = event.global_location().x as f32;
                resizing.set_if_modified(Some(ResizeDrag {
                    edge,
                    start_x,
                    start_width: frame_width,
                    current_width: frame_width,
                }));
            }
        };
        let on_resize_left_down = resize_down(ResizeEdge::Left);
        let on_resize_right_down = resize_down(ResizeEdge::Right);
        let on_resize_move = {
            let mut resizing = resizing;
            let steps = width_steps(available_width);
            move |event: Event<PointerEventData>| {
                let Some(mut drag) = *resizing.peek() else {
                    return;
                };
                let pointer_x = event.global_location().x as f32;
                let snapped =
                    resized_width(drag.edge, drag.start_width, drag.start_x, pointer_x, &steps);
                if (snapped - drag.current_width).abs() > f32::EPSILON {
                    drag.current_width = snapped;
                    resizing.set_if_modified(Some(drag));
                }
            }
        };
        let on_resize_up = {
            let editor = self.editor;
            let block_id = self.block_id;
            let mut resizing = resizing;
            move |_: Event<PointerEventData>| {
                let Some(drag) = *resizing.peek() else {
                    return;
                };
                resizing.set_if_modified(None);
                if (drag.current_width - drag.start_width).abs() < 0.5 {
                    return;
                }
                let mut editor = editor;
                let mut state = editor.write();
                let Some(attrs) = state.document().block(block_id).map(|block| {
                    block.attrs().clone().with_text(WIDTH, width_text(drag.current_width))
                }) else {
                    return;
                };
                let mut tx = state.transaction();
                tx.set_block_attrs(block_id, attrs);
            }
        };

        let align_button = align_popup.trigger(
            rect()
                .cursor(CursorIcon::Pointer)
                .padding(Gaps::new(4., 8., 4., 8.))
                .corner_radius(6.)
                .background(surface)
                .color(text_color)
                .on_press(move |event: Event<PressEventData>| {
                    event.stop_propagation();
                    align_popup.toggle();
                })
                .child(label().font_size(12.).text("Align")),
        );

        let align_panel = align_popup.panel(
            rect()
                .width(Size::px(120.))
                .padding(6.)
                .vertical()
                .spacing(2.)
                .background(surface)
                .corner_radius(10.)
                .border(Border::new().fill(border).width(1.))
                .color(text_color)
                .on_press(|event: Event<PressEventData>| event.stop_propagation())
                .on_global_key_down({
                    let popup = align_popup;
                    move |event: Event<KeyboardEventData>| {
                        if popup.is_open() && popup.on_key(&event.key) {
                            event.stop_propagation();
                            event.prevent_default();
                        }
                    }
                })
                .children(
                    [ImageAlignment::Left, ImageAlignment::Center, ImageAlignment::Right].map(
                        |option| {
                            let next_attrs = attrs.clone().with_text(ALIGN, option.as_str());
                            let editor = self.editor;
                            let block_id = self.block_id;
                            let popup = align_popup;
                            let selected = option == align;
                            rect()
                                .width(Size::fill())
                                .padding(Gaps::new(6., 10., 6., 10.))
                                .corner_radius(6.)
                                .cursor(CursorIcon::Pointer)
                                .background(if selected {
                                    theme.color(ColorRole::Active)
                                } else {
                                    Color::TRANSPARENT
                                })
                                .on_press(move |event: Event<PressEventData>| {
                                    event.stop_propagation();
                                    let mut editor = editor;
                                    {
                                        let mut state = editor.write();
                                        if state.document().block(block_id).is_some() {
                                            let mut tx = state.transaction();
                                            tx.set_block_attrs(block_id, next_attrs.clone());
                                        }
                                    }
                                    popup.close();
                                })
                                .child(label().font_size(13.).text(option.label()))
                        },
                    ),
                ),
            bounds,
        );

        let frame = rect()
            .width(Size::fill())
            .height(Size::px(frame_height))
            .on_pointer_enter(on_pointer_enter)
            .on_pointer_leave(on_pointer_leave)
            .on_pointer_down(on_image_down)
            .child(match parsed {
                Some(url) => ImageContent {
                    source: ImageSource::from(url),
                    natural,
                    width: frame_width,
                    height: frame_height,
                    selected: self.is_block_selected,
                    selection_color,
                    surface,
                    muted,
                    error_color,
                }
                .into_element(),
                None => placeholder_image(
                    self.is_block_selected,
                    selection_color,
                    surface,
                    border,
                    muted,
                ),
            })
            .maybe_child(controls_visible.then(|| {
                rect()
                    .position(Position::new_absolute().top(0.).left(0.))
                    .width(Size::px(frame_width))
                    .padding(Gaps::new_all(8.))
                    .horizontal()
                    .main_align(Alignment::End)
                    .spacing(6.)
                    .layer(Layer::Relative(1))
                    .child(align_button)
                    .child(Button::new().compact().on_press(on_toggle_caption.clone()).child(
                        label().font_size(12.).text(if caption_visible {
                            "Hide caption"
                        } else {
                            "Show caption"
                        }),
                    ))
                    .child(
                        Button::new()
                            .compact()
                            .on_press(on_open_url.clone())
                            .child(label().font_size(12.).text("Change")),
                    )
            }))
            .maybe_child((controls_visible && can_resize).then(|| {
                resize_handle(
                    ResizeEdge::Left,
                    frame_height,
                    theme.color(ColorRole::Primary),
                    EventHandler::new(on_resize_left_down),
                )
            }))
            .maybe_child((controls_visible && can_resize).then(|| {
                resize_handle(
                    ResizeEdge::Right,
                    frame_height,
                    theme.color(ColorRole::Primary),
                    EventHandler::new(on_resize_right_down),
                )
            }))
            .maybe_child(block_selection_overlay(
                &theme,
                frame_size,
                false,
                self.is_selection_focused,
            ));

        let figure = rect()
            .width(Size::px(frame_width))
            .vertical()
            .spacing(4.)
            .child(frame)
            .children(if caption_visible { self.children.clone() } else { Vec::new() });

        rect()
            .width(Size::fill())
            .vertical()
            .spacing(4.)
            .on_capture_global_pointer_move(on_resize_move)
            .on_capture_global_pointer_up(on_resize_up)
            .child(rect().width(Size::fill()).height(Size::px(0.)).child(self.text.clone()))
            .child(
                rect()
                    .width(Size::fill())
                    .horizontal()
                    .main_align(align.main_align())
                    .child(figure),
            )
            .maybe_child(
                popup.panel(
                    rect()
                        .width(Size::px(360.))
                        .padding(Gaps::new_all(16.))
                        .vertical()
                        .spacing(10.)
                        .background(surface)
                        .corner_radius(12.)
                        .border(Border::new().fill(border).width(1.))
                        .color(text_color)
                        .on_press(|event: Event<PressEventData>| event.stop_propagation())
                        .on_global_key_down(on_escape)
                        .child(label().font_size(14.).text("Image URL"))
                        .child(
                            Input::new(draft)
                                .placeholder("https://...")
                                .width(Size::fill())
                                .auto_focus(true)
                                .on_submit(on_submit),
                        )
                        .maybe_child(
                            error.read().clone().map(|message| {
                                label().font_size(12.).color(error_color).text(message)
                            }),
                        )
                        .child(
                            rect()
                                .width(Size::fill())
                                .horizontal()
                                .main_align(Alignment::End)
                                .spacing(8.)
                                .child(Button::new().compact().on_press(on_cancel).child("Cancel"))
                                .child(Button::new().compact().on_press(on_save).child("Save")),
                        ),
                    bounds,
                ),
            )
            .maybe_child(align_panel)
    }

    fn render_key(&self) -> DiffKey {
        self.key.clone().or(self.default_key())
    }
}

/// Closes the URL dialog and returns keyboard focus to the editor caret block.
fn close_dialog(editor: State<Editor>, popup: Popup, mut error: State<Option<String>>) {
    error.set_if_modified(None);
    popup.close();
    let mut editor = editor;
    let mut state = editor.write();
    state.refocus_at_selection();
}

/// Writes `value` to the image URL attrs when it parses as an absolute URL.
fn commit_url(
    editor: State<Editor>,
    block_id: BlockId,
    popup: Popup,
    value: &str,
    mut error: State<Option<String>>,
) {
    let value = value.trim();
    if value.is_empty() {
        error.set_if_modified(Some("URL cannot be empty".to_string()));
        return;
    }
    if Url::parse(value).is_err() {
        error.set_if_modified(Some("Invalid URL".to_string()));
        return;
    }

    let attrs = {
        let state = editor.read();
        state
            .document()
            .block(block_id)
            .map(|block| block.attrs().clone().with_text(SRC, value).without(WIDTH))
    };
    if let Some(attrs) = attrs {
        let mut editor = editor;
        let mut state = editor.write();
        {
            let mut tx = state.transaction();
            tx.set_block_attrs(block_id, attrs);
        }
        state.refocus_at_selection();
    }
    error.set_if_modified(None);
    popup.close();
}

/// The placeholder shown when an image block has no valid URL.
fn placeholder_image(
    selected: bool,
    selection_color: Color,
    surface: Color,
    border: Color,
    muted: Color,
) -> Element {
    rect()
        .width(Size::px(360.))
        .height(Size::px(160.))
        .center()
        .background(surface)
        .corner_radius(8.)
        .border(Border::new().fill(border).width(1.))
        .child(label().font_size(13.).color(muted).text("Image has no valid URL"))
        .maybe_child(selected.then(|| {
            rect()
                .position(Position::new_absolute().top(0.).left(0.))
                .width(Size::px(360.))
                .height(Size::px(160.))
                .corner_radius(8.)
                .background(selection_color)
        }))
        .into_element()
}

/// One resize handle on the left or right edge of the image frame.
fn resize_handle(
    edge: ResizeEdge,
    frame_height: f32,
    badge: Color,
    on_pointer_down: EventHandler<Event<PointerEventData>>,
) -> Element {
    let position = match edge {
        ResizeEdge::Left => Position::new_absolute().top(0.).left(0.),
        ResizeEdge::Right => Position::new_absolute().top(0.).right(0.),
    };
    let cursor = match edge {
        ResizeEdge::Left => CursorIcon::WResize,
        ResizeEdge::Right => CursorIcon::EResize,
    };
    rect()
        .position(position)
        .width(Size::px(RESIZE_HANDLE_WIDTH))
        .height(Size::px(frame_height))
        .cursor(cursor)
        .layer(Layer::Relative(2))
        .center()
        .on_pointer_down(on_pointer_down)
        .child(
            rect()
                .width(Size::px(2.))
                .height(Size::px((frame_height * 0.35).clamp(24., 80.)))
                .corner_radius(1.)
                .background(badge)
                .interactive(false),
        )
        .into_element()
}

/// Loads an image URL and draws the selection fill over its visible pixels while
/// the block is selected as a whole.
#[derive(PartialEq)]
struct ImageContent {
    source: ImageSource,
    natural: State<Option<Size2D>>,
    width: f32,
    height: f32,
    selected: bool,
    selection_color: Color,
    surface: Color,
    muted: Color,
    error_color: Color,
}

impl Component for ImageContent {
    fn render(&self) -> impl IntoElement {
        let size = use_state(Size2D::zero);
        let sampling_mode = SamplingMode::default();
        let asset_config = AssetConfiguration::new(
            (&self.source, None::<DecodeSize>, &sampling_mode),
            AssetAge::default(),
        );
        use_asset(&asset_config);
        let cached = match AssetCacher::get().read_asset(&asset_config) {
            Some(Asset::Cached(asset)) => asset.downcast_ref::<ImageHandle>().cloned(),
            _ => None,
        };
        let natural_size = cached
            .as_ref()
            .map(|handle| Size2D::new(handle.image.width() as f32, handle.image.height() as f32));
        let mut natural = self.natural;
        use_side_effect_with_deps(&natural_size, move |natural_size| {
            natural.set_if_modified(*natural_size);
        });
        let on_sized = {
            let mut size = size;
            move |event: Event<SizedEventData>| {
                size.set_if_modified(event.area.size);
            }
        };
        let content_size = size();
        let viewer_opacity = if self.selected && cached.is_some() { 0.0 } else { 1.0 };
        let wash = self.selection_color;

        rect()
            .width(Size::px(self.width))
            .height(Size::px(self.height))
            .on_sized(EventHandler::new(on_sized))
            .child(
                ImageViewer::new(self.source.clone())
                    .decode_mode(DecodeMode::Source)
                    .width(Size::px(self.width))
                    .height(Size::px(self.height))
                    .aspect_ratio(AspectRatio::None)
                    .a11y_alt("Image")
                    .opacity(viewer_opacity)
                    .loading_placeholder(
                        rect()
                            .width(Size::px(self.width))
                            .height(Size::px(self.height))
                            .center()
                            .background(self.surface)
                            .child(
                                label().font_size(13.).color(self.muted).text("Loading image..."),
                            )
                            .into_element(),
                    )
                    .error_renderer({
                        let error_color = self.error_color;
                        let surface = self.surface;
                        let width = self.width;
                        let height = self.height;
                        move |message: String| {
                            rect()
                                .width(Size::px(width))
                                .height(Size::px(height))
                                .center()
                                .background(surface)
                                .child(
                                    label()
                                        .font_size(13.)
                                        .color(error_color)
                                        .text(format!("Could not load image: {message}")),
                                )
                                .into_element()
                        }
                    }),
            )
            .maybe_child((self.selected && content_size.width > 0.).then(|| {
                let cached = cached.clone();
                let wash_rect = wash;
                rect()
                    .position(Position::new_absolute().top(0.).left(0.))
                    .width(Size::px(content_size.width))
                    .height(Size::px(content_size.height))
                    .background(RenderCallback::new(move |context| {
                        let RenderTarget::Background { canvas, .. } = &context.target else {
                            return;
                        };
                        let rect =
                            SkRect::from_xywh(0., 0., context.size.width, context.size.height);
                        if let Some(handle) = &cached {
                            let Some(filter) = color_filters::blend(wash_rect, BlendMode::SrcATop)
                            else {
                                return;
                            };
                            let mut paint = Paint::default();
                            paint.set_anti_alias(true);
                            paint.set_color_filter(filter);
                            canvas.draw_image_rect_with_sampling_options(
                                &handle.image,
                                None,
                                rect,
                                SamplingMode::default().sampling_options(),
                                &paint,
                            );
                        } else {
                            let mut paint = Paint::default();
                            paint.set_anti_alias(true);
                            paint.set_color(wash_rect);
                            canvas.draw_rect(rect, &paint);
                        }
                    }))
            }))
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
        Editor, EditorView, GraphemeOffset, Key, Mark, Marks, Modifiers, NamedKey, Point, Registry,
    };
    use freya::components::Theme;
    use freya::elements::image::Image as FreyaImage;
    use freya::elements::paragraph::Paragraph;
    use freya::engine::prelude::SkImage;
    use freya_testing::prelude::*;

    use super::*;
    use crate::image_caption::{IMAGE_CAPTION, ImageCaption};

    /// The kind the editor falls back to.
    const TEXT: BlockType = BlockType::new("text");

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

    fn registry() -> Registry {
        Registry::new(vec![Box::new(Image::new()), Box::new(ImageCaption)])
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
        let image_block = Image::new();
        editor.place_caret(point(image, 0), false);

        assert!(key(&mut editor, &image_block, Key::Named(NamedKey::Enter), Modifiers::SHIFT));

        let block = editor.document().block(image).unwrap();
        assert_eq!(block.children().len(), 1);
        assert_eq!(block.children()[0].id(), caption);
        assert!(caption_visible(block));
        assert_eq!(editor.caret(), point(caption, 5));

        editor.place_caret(point(image, 0), false);
        assert!(key(&mut editor, &image_block, Key::Named(NamedKey::Enter), Modifiers::SHIFT));
        assert_eq!(editor.document().block(image).unwrap().children().len(), 1);
        assert_eq!(editor.caret(), point(caption, 5));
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
        editor.transaction().toggle_mark(caption, at(0)..at(2), Mark::Bold);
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
        assert_eq!(promoted.common_marks(at(0)..at(2)), Marks::default().with(Mark::Bold, true));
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
        editor.transaction().toggle_mark(after, at(0)..at(5), Mark::Italic);
        editor.place_caret(point(caption, 2), false);

        assert!(!key(&mut editor, &ImageCaption, Key::Named(NamedKey::Delete), Modifiers::empty()));
        editor.transaction().delete_forward_at_selection();

        assert_eq!(editor.document().parent_of(caption), Some(image));
        let block = editor.document().block(caption).unwrap();
        assert_eq!(block.text_plain(), "hiafter");
        assert_eq!(block.common_marks(at(2)..at(7)), Marks::default().with(Mark::Italic, true));
        assert_eq!(editor.document().blocks().len(), 2);
    }

    #[test]
    fn enter_in_a_caption_creates_a_paragraph_after_the_image() {
        let (mut editor, image, caption) = image_editor(None, Some("hello"));
        editor.transaction().toggle_mark(caption, at(0)..at(5), Mark::Bold);
        editor.place_caret(point(caption, 2), false);

        assert!(key(&mut editor, &ImageCaption, Key::Named(NamedKey::Enter), Modifiers::empty()));

        assert_eq!(editor.document().block(image).unwrap().children().len(), 1);
        assert_eq!(editor.document().block(caption).unwrap().text_plain(), "he");
        let top = editor.document().blocks();
        let created = top[2].id();
        assert_eq!(top[2].kind(), TEXT);
        assert_eq!(top[2].text_plain(), "llo");
        assert_eq!(top[2].common_marks(at(0)..at(3)), Marks::default().with(Mark::Bold, true));
        assert_eq!(editor.caret(), point(created, 0));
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
        editor.transaction().toggle_mark(caption, at(0)..at(3), Mark::Bold);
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
            Marks::default().with(Mark::Bold, true)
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
                    let state = State::create(light_theme());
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

    fn sync(runner: &mut TestingRunner) {
        for _ in 0..4 {
            runner.sync_and_update();
        }
    }

    fn snapshot(runner: &mut TestingRunner) -> SkImage {
        runner.sync_and_update();
        SkImage::from_encoded(runner.render())
            .and_then(|image| image.make_raster_image(None, None))
            .unwrap()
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
    fn a_focused_placeholder_gets_a_ring_while_a_selected_range_gets_the_fill() {
        let (editor, _, _) = image_editor(None, None);
        let (mut runner, mut state, theme) = launch_with_theme(editor);
        let highlight = theme.read().color(ColorRole::TextHighlight);
        let primary = theme.read().color(ColorRole::Primary);
        let placeholder = label_area(&runner, "Image has no valid URL").expect("image placeholder");
        assert!(colored_rect_area(&runner, highlight).is_none());
        assert!(focus_ring_area(&runner, primary).is_none());

        runner.click_cursor(center(placeholder));
        sync(&mut runner);
        assert!(colored_rect_area(&runner, highlight).is_none());
        let ring = focus_ring_area(&runner, primary).expect("image focus ring");
        assert_eq!(ring.size, Size2D::new(360., 160.));
        assert!(ring.origin.x + ring.size.width < 500.);

        let before = paragraph_area(&runner, "before").expect("before paragraph");
        runner.click_cursor(center(before));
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

        runner.move_cursor(center(placeholder));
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
        let primary = theme.read().color(ColorRole::Primary);

        let mut image_area = None;
        for _ in 0..40 {
            runner.poll(Duration::from_millis(10), Duration::from_millis(50));
            runner.sync_and_update();
            if let Some(area) = runner
                .find(|node, element| FreyaImage::try_downcast(element).map(|_| node.layout().area))
            {
                image_area = Some(area);
                break;
            }
        }
        let image_area = image_area.expect("loaded image");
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
        assert!((ring.size.width - image_area.size.width).abs() < 1.);
        assert!((ring.size.height - image_area.size.height).abs() < 1.);

        let after = state.read().document().blocks()[2].id();
        {
            let mut editor = state.write();
            editor.place_caret(point(image, 0), false);
            editor.place_caret(point(after, 0), true);
        }
        sync(&mut runner);
        let wash = callback_rect_area(&runner).expect("selected image fill");
        assert!((wash.size.width - image_area.size.width).abs() < 1.);
        assert!((wash.size.height - image_area.size.height).abs() < 1.);
        assert!(focus_ring_area(&runner, primary).is_none());
    }

    #[test]
    fn a_selected_image_washes_only_its_visible_pixels() {
        let port = serve_png_once(WASH_PNG);
        let src = format!("http://127.0.0.1:{port}/wash.png");
        let (editor, image, _) = image_editor(Some(&src), None);
        let (mut runner, mut state, _) = launch_with_theme(editor);

        let mut image_area = None;
        for _ in 0..40 {
            runner.poll(Duration::from_millis(10), Duration::from_millis(50));
            runner.sync_and_update();
            if let Some(area) = runner
                .find(|node, element| FreyaImage::try_downcast(element).map(|_| node.layout().area))
            {
                image_area = Some(area);
                break;
            }
        }
        let area = image_area.expect("loaded image");
        assert_eq!(area.size, Size2D::new(100., 50.));
        let left = ((area.origin.x + 20.).round() as i32, (area.origin.y + 25.).round() as i32);
        let right = ((area.origin.x + 80.).round() as i32, (area.origin.y + 25.).round() as i32);
        sync(&mut runner);
        let before = snapshot(&mut runner);
        let before_left = before.peek_pixels().unwrap().get_color(left);
        let before_right = before.peek_pixels().unwrap().get_color(right);
        assert!(before_left.r() > 240 && before_left.g() < 20 && before_left.b() < 20);
        assert!(before_right.r() > 240 && before_right.g() > 240 && before_right.b() > 240);

        let after_block = state.read().document().blocks()[2].id();
        {
            let mut editor = state.write();
            editor.place_caret(point(image, 0), false);
            editor.place_caret(point(after_block, 0), true);
        }
        sync(&mut runner);
        let after = snapshot(&mut runner);
        let after_left = after.peek_pixels().unwrap().get_color(left);
        let after_right = after.peek_pixels().unwrap().get_color(right);
        assert!(after_left.r() < before_left.r() - 30);
        assert!(after_left.g() > before_left.g() + 20);
        assert!(after_left.b() > before_left.b() + 30);
        assert_eq!(after_right.r(), before_right.r());
        assert_eq!(after_right.g(), before_right.g());
        assert_eq!(after_right.b(), before_right.b());
    }

    #[test]
    fn arrow_keys_move_between_an_image_and_its_caption() {
        let (editor, image, caption) = image_editor(None, Some("cap"));
        let (mut runner, state) = launch(editor);

        let before = paragraph_area(&runner, "before").expect("before paragraph");
        runner.click_cursor(center(before));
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
    fn arrow_keys_skip_a_hidden_caption() {
        let (mut editor, image, caption) = image_editor(None, Some("cap"));
        hide_caption(&mut editor, image);
        let after = editor.document().blocks()[2].id();
        let (mut runner, state) = launch(editor);
        assert!(paragraph_area(&runner, "cap").is_none());

        let before = paragraph_area(&runner, "before").expect("before paragraph");
        runner.click_cursor(center(before));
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

        runner.move_cursor(center(placeholder));
        sync(&mut runner);
        assert!(label_area(&runner, "Change").is_some());
        let show = label_area(&runner, "Show caption").expect("show caption button");
        runner.click_cursor(center(show));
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
        runner.move_cursor(center(placeholder));
        sync(&mut runner);
        let hide = label_area(&runner, "Hide caption").expect("hide caption button");
        runner.click_cursor(center(hide));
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
        runner.move_cursor(center(placeholder));
        sync(&mut runner);
        let button = label_area(&runner, "Change").expect("change url button");
        runner.click_cursor(center(button));
        sync(&mut runner);
        assert!(label_area(&runner, "Image URL").is_some());

        let save = label_area(&runner, "Save").expect("save button");
        runner.click_cursor(center(save));
        sync(&mut runner);
        assert!(label_area(&runner, "URL cannot be empty").is_some());
        assert_eq!(state.peek().document().block(image).unwrap().attrs().text(SRC), None);

        let input = paragraph_area(&runner, "https://...").expect("url input");
        runner.click_cursor(center(input));
        sync(&mut runner);
        runner.write_text("http://127.0.0.1:1/image.png");
        sync(&mut runner);
        let save = label_area(&runner, "Save").expect("save button");
        runner.click_cursor(center(save));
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
        runner.click_cursor(center(placeholder));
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
    fn shift_enter_on_a_focused_image_shows_its_caption() {
        let (editor, image, _) = image_editor(None, None);
        let (mut runner, state) = launch(editor);
        let placeholder = label_area(&runner, "Image has no valid URL").expect("image placeholder");
        runner.click_cursor(center(placeholder));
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
        let (editor, _, _) = image_editor(None, None);
        let (mut runner, _) = launch(editor);
        let placeholder = label_area(&runner, "Image has no valid URL").expect("image placeholder");
        runner.move_cursor(center(placeholder));
        sync(&mut runner);
        let button = label_area(&runner, "Change").expect("change url button");
        runner.click_cursor(center(button));
        sync(&mut runner);
        assert!(label_area(&runner, "Image URL").is_some());

        runner.press_key(Key::Named(NamedKey::Escape));
        sync(&mut runner);

        assert!(label_area(&runner, "Image URL").is_none());
    }

    #[test]
    fn alignment_defaults_to_center_and_the_popup_aligns_the_figure() {
        let (editor, image, _) = image_editor(None, None);
        let (mut runner, state) = launch(editor);
        let placeholder = label_area(&runner, "Image has no valid URL").expect("image placeholder");
        assert_eq!(state.peek().document().block(image).unwrap().attrs().text(ALIGN), None);
        let centered_origin = placeholder.origin.x;

        runner.move_cursor(center(placeholder));
        sync(&mut runner);
        let button = label_area(&runner, "Align").expect("align button");
        runner.click_cursor(center(button));
        sync(&mut runner);
        assert!(label_area(&runner, "Left").is_some());
        assert!(label_area(&runner, "Center").is_some());
        assert!(label_area(&runner, "Right").is_some());

        let left = label_area(&runner, "Left").expect("left option");
        runner.click_cursor(center(left));
        sync(&mut runner);
        assert_eq!(state.peek().document().block(image).unwrap().attrs().text(ALIGN), Some("left"));
        let left_origin =
            label_area(&runner, "Image has no valid URL").expect("image placeholder").origin.x;
        let left_shift = centered_origin - left_origin;
        assert!((left_shift - 70.).abs() < 2., "left shift was {left_shift}");

        let placeholder = label_area(&runner, "Image has no valid URL").expect("image placeholder");
        runner.move_cursor(center(placeholder));
        sync(&mut runner);
        let button = label_area(&runner, "Align").expect("align button");
        runner.click_cursor(center(button));
        sync(&mut runner);
        let middle = label_area(&runner, "Center").expect("center option");
        runner.click_cursor(center(middle));
        sync(&mut runner);
        assert_eq!(
            state.peek().document().block(image).unwrap().attrs().text(ALIGN),
            Some("center")
        );
        let centered =
            label_area(&runner, "Image has no valid URL").expect("image placeholder").origin.x;
        assert!((centered - centered_origin).abs() < 2., "center origin was {centered}");

        let placeholder = label_area(&runner, "Image has no valid URL").expect("image placeholder");
        runner.move_cursor(center(placeholder));
        sync(&mut runner);
        let button = label_area(&runner, "Align").expect("align button");
        runner.click_cursor(center(button));
        sync(&mut runner);
        let right = label_area(&runner, "Right").expect("right option");
        runner.click_cursor(center(right));
        sync(&mut runner);
        assert_eq!(
            state.peek().document().block(image).unwrap().attrs().text(ALIGN),
            Some("right")
        );
        let right_origin =
            label_area(&runner, "Image has no valid URL").expect("image placeholder").origin.x;
        let right_shift = right_origin - centered_origin;
        assert!((right_shift - 70.).abs() < 2., "right shift was {right_shift}");
    }

    #[test]
    fn dragging_either_edge_snaps_width_and_keeps_aspect_ratio() {
        let port = serve_png_once(WASH_PNG);
        let src = format!("http://127.0.0.1:{port}/wash.png");
        let (editor, image, _) = image_editor(Some(&src), None);
        let (mut runner, state, _) = launch_with_theme(editor);

        let mut image_area = None;
        for _ in 0..40 {
            runner.poll(Duration::from_millis(10), Duration::from_millis(50));
            runner.sync_and_update();
            if let Some(area) = runner
                .find(|node, element| FreyaImage::try_downcast(element).map(|_| node.layout().area))
            {
                image_area = Some(area);
                break;
            }
        }
        let area = image_area.expect("loaded image");
        assert_eq!(area.size, Size2D::new(100., 50.));

        let y = (area.origin.y + area.size.height / 2.) as f64;
        let handle_x = (area.origin.x + area.size.width - 2.) as f64;
        runner.move_cursor((handle_x, y));
        sync(&mut runner);
        runner.press_cursor((handle_x, y));
        sync(&mut runner);
        runner.move_cursor((handle_x + 95., y));
        sync(&mut runner);
        runner.release_cursor((handle_x + 95., y));
        sync(&mut runner);

        assert_eq!(state.peek().document().block(image).unwrap().attrs().text(WIDTH), Some("200"));
        let resized = runner
            .find(|node, element| FreyaImage::try_downcast(element).map(|_| node.layout().area))
            .expect("resized image");
        assert_eq!(resized.size, Size2D::new(200., 100.));

        let y = (resized.origin.y + resized.size.height / 2.) as f64;
        let left_handle_x = (resized.origin.x + 2.) as f64;
        runner.move_cursor((left_handle_x, y));
        sync(&mut runner);
        runner.press_cursor((left_handle_x, y));
        sync(&mut runner);
        runner.move_cursor((left_handle_x - 95., y));
        sync(&mut runner);
        runner.release_cursor((left_handle_x - 95., y));
        sync(&mut runner);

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
        runner.click_cursor(center(placeholder));
        sync(&mut runner);
        runner.send_event(PlatformEvent::Keyboard {
            name: KeyboardEventName::KeyDown,
            key: Key::Named(NamedKey::Enter),
            code: Code::Unidentified,
            modifiers: Modifiers::CONTROL,
        });
        sync(&mut runner);
        let input = paragraph_area(&runner, "https://...").expect("url input");
        runner.click_cursor(center(input));
        sync(&mut runner);
        runner.write_text("http://127.0.0.1:1/image.png");
        sync(&mut runner);
        let save = label_area(&runner, "Save").expect("save button");
        runner.click_cursor(center(save));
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
