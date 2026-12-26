//! Display components for the image block.

use editor::{
    BlockAttrs, BlockId, Editor, GraphemeOffset, Key, NamedKey, Point, block_selection_overlay,
};
use freya::components::{
    Asset, AssetAge, AssetCacher, AssetConfiguration, DecodeMode, DecodeSize, ImageSource, Url,
    use_asset,
};
use freya::elements::image::{ImageHandle, SamplingMode};
use freya::engine::prelude::{BlendMode, Paint, SkRect, color_filters};
use freya::prelude::*;
use ui_behaviours::{Popup, use_popup};

use crate::image::{
    ALIGN, Dialogs, ImageAlignment, PLACEHOLDER_HEIGHT, PLACEHOLDER_WIDTH, ResizeDrag, ResizeEdge,
    SRC, WIDTH, auto_width, caption_visible, clamp_width, resized_width, toggle_caption,
    width_from_attrs, width_steps, width_text,
};

/// The width of the right-edge resize handle, in pixels.
const RESIZE_HANDLE_WIDTH: f32 = 8.;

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
        let popup_open = popup.is_open();
        let align_open = align_popup.is_open();
        let theme = use_theme();
        let dialogs = self.dialogs.clone();
        let block_id = self.block_id;
        use_drop({
            let dialogs = dialogs.clone();
            move || {
                dialogs.borrow_mut().remove(&block_id);
            }
        });
        use_side_effect_with_deps(&popup, move |popup| {
            dialogs.borrow_mut().insert(block_id, *popup);
        });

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
        let on_open_url = EventHandler::new(move |event: Event<PressEventData>| {
            event.stop_propagation();
            popup.open();
        });

        let theme = theme.read();
        let selection_color = theme.color(ColorRole::TextHighlight);
        let surface = theme.color(ColorRole::SurfaceSecondary);
        let border = theme.color(ColorRole::Border);
        let muted = theme.color(ColorRole::TextSecondary);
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
                    .child(ImageAlignmentMenu {
                        editor: self.editor,
                        block_id: self.block_id,
                        popup: align_popup,
                        attrs: attrs.clone(),
                        align,
                        bounds,
                    })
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

        let root = rect()
            .width(Size::fill())
            .vertical()
            .spacing(4.)
            .child(rect().width(Size::fill()).height(Size::px(0.)).child(self.text.clone()))
            .child(
                rect()
                    .width(Size::fill())
                    .horizontal()
                    .main_align(align.main_align())
                    .child(figure),
            )
            .maybe_child(popup_open.then(|| ImageUrlDialog {
                editor: self.editor,
                block_id: self.block_id,
                popup,
                src: src.clone(),
                bounds,
            }));

        if let Some(drag) = drag {
            let cursor = match drag.edge {
                ResizeEdge::Left => CursorIcon::WResize,
                ResizeEdge::Right => CursorIcon::EResize,
            };
            root.on_capture_global_pointer_move(on_resize_move)
                .on_capture_global_pointer_up(on_resize_up)
                .maybe_child(Some(
                    rect()
                        .position(Position::new_global().left(0.).top(0.))
                        .width(Size::window_percent(100.))
                        .height(Size::window_percent(100.))
                        .layer(Layer::OverlayLevel(3))
                        .cursor(cursor),
                ))
        } else {
            root
        }
    }

    fn render_key(&self) -> DiffKey {
        self.key.clone().or(self.default_key())
    }
}

/// The alignment trigger and its popup panel inside the image hover controls.
#[derive(PartialEq)]
struct ImageAlignmentMenu {
    editor: State<Editor>,
    block_id: BlockId,
    popup: Popup,
    attrs: BlockAttrs,
    align: ImageAlignment,
    bounds: Area,
}

impl Component for ImageAlignmentMenu {
    fn render(&self) -> impl IntoElement {
        let theme = use_theme();
        let theme = theme.read();
        let surface = theme.color(ColorRole::SurfaceSecondary);
        let border = theme.color(ColorRole::Border);
        let text_color = theme.color(ColorRole::TextPrimary);
        let popup = self.popup;
        let editor = self.editor;
        let block_id = self.block_id;
        let attrs = self.attrs.clone();
        let align = self.align;

        let trigger = popup.trigger(
            rect()
                .cursor(CursorIcon::Pointer)
                .padding(Gaps::new(4., 8., 4., 8.))
                .corner_radius(6.)
                .background(surface)
                .color(text_color)
                .on_press(move |event: Event<PressEventData>| {
                    event.stop_propagation();
                    popup.toggle();
                })
                .child(label().font_size(12.).text("Align")),
        );
        let panel = popup.panel(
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
                .on_global_key_down(move |event: Event<KeyboardEventData>| {
                    if popup.is_open() && popup.on_key(&event.key) {
                        event.stop_propagation();
                        event.prevent_default();
                    }
                })
                .children(
                    [ImageAlignment::Left, ImageAlignment::Center, ImageAlignment::Right].map(
                        |option| {
                            let next_attrs = attrs.clone().with_text(ALIGN, option.as_str());
                            let selected = option == align;
                            rect()
                                .width(Size::fill())
                                .padding(Gaps::new(6., 10., 6., 10.))
                                .corner_radius(6.)
                                .cursor(CursorIcon::Pointer)
                                .background(if selected {
                                    theme.color(ColorRole::TextHighlight)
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
            self.bounds,
        );

        rect().child(trigger).maybe_child(panel)
    }
}

/// The modal dialog that changes an image URL.
#[derive(PartialEq)]
struct ImageUrlDialog {
    editor: State<Editor>,
    block_id: BlockId,
    popup: Popup,
    src: Option<String>,
    bounds: Area,
}

impl Component for ImageUrlDialog {
    fn render(&self) -> impl IntoElement {
        let theme = use_theme();
        let theme = theme.read();
        let surface = theme.color(ColorRole::SurfaceSecondary);
        let border = theme.color(ColorRole::Border);
        let text_color = theme.color(ColorRole::TextPrimary);
        let error_color = theme.color(ColorRole::Error);
        let popup = self.popup;
        let editor = self.editor;
        let block_id = self.block_id;
        let bounds = self.bounds;

        let draft = use_state(|| self.src.clone().unwrap_or_default());
        let error = use_state(|| None::<String>);
        let mut draft_effect = draft;
        let mut error_effect = error;
        use_side_effect_with_deps(&self.src.clone(), move |src| {
            draft_effect.set_if_modified(src.clone().unwrap_or_default());
            error_effect.set_if_modified(None);
        });

        let on_submit = {
            let error = error;
            EventHandler::new(move |value: String| {
                commit_url(editor, block_id, popup, &value, error);
            })
        };
        let on_save = {
            let draft = draft;
            let error = error;
            EventHandler::new(move |event: Event<PressEventData>| {
                event.stop_propagation();
                let value = draft.peek().clone();
                commit_url(editor, block_id, popup, &value, error);
            })
        };
        let on_cancel = {
            let error = error;
            EventHandler::new(move |event: Event<PressEventData>| {
                event.stop_propagation();
                close_dialog(editor, popup, error);
            })
        };
        let on_escape = {
            let error = error;
            EventHandler::new(move |event: Event<KeyboardEventData>| {
                if event.key == Key::Named(NamedKey::Escape) && popup.is_open() {
                    event.stop_propagation();
                    event.prevent_default();
                    close_dialog(editor, popup, error);
                }
            })
        };

        let panel = popup.panel(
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
                    error
                        .read()
                        .clone()
                        .map(|message| label().font_size(12.).color(error_color).text(message)),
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
        );

        match panel {
            Some(panel) => Element::from(panel),
            None => Element::from(rect()),
        }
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
