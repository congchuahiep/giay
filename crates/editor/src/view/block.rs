//! One block: its text, its caret or selection, and the element its plugin draws.

use std::{cell::Cell, rc::Rc};

use freya::clipboard::{Clipboard, DataFormat, DataValue, TransferData};
use freya::elements::paragraph::Paragraph;
use freya::prelude::*;
use keymap::use_hotkey_area;
use theme::{Theme, ThemeColor, use_theme};
use ui_behaviours::{Oversize, RevealAlign, RevealOptions, ScrollPadding, use_scroll_reveal_when};

use super::editor::{EditorEnvironment, RevealOrigin};
use super::hit::nearest_caret_point_in_block_tree;
use super::selection::{HIT_SHELL_PADDING, block_selection_fill_at};
use super::span::run_span;
use crate::editing::{Editor, Point, Transaction};
use crate::input;
use crate::layout::{caret_line, caret_offset_in_paragraph, nearest_caret_offset_in_paragraph};
use crate::model::{
    Block, BlockId, BlockType, GraphemeOffset, Inline, InlineAtom, grapheme_to_utf16,
    len_graphemes, split_at_grapheme,
};
use crate::plugin::{BlockParts, Registry};

/// Space kept clear of the viewport edges when a key moves the caret.
const REVEAL_PADDING: ScrollPadding = ScrollPadding::all(60.);

/// Space kept clear of the viewport edges when a pointer places the caret.
const POINTER_REVEAL_PADDING: ScrollPadding = ScrollPadding::all(0.);

/// Space kept clear of the viewport top when a block scroll request lands.
const SCROLL_REVEAL_PADDING: ScrollPadding = ScrollPadding::new(24., 24.);

/// One block: its text, its caret or selection, and the element its plugin draws.
#[derive(PartialEq)]
pub struct BlockView {
    id: BlockId,
    kind: BlockType,
    editor: State<Editor>,
    environment: EditorEnvironment,
    key: DiffKey,
}

impl BlockView {
    pub(super) fn new(
        id: BlockId,
        kind: BlockType,
        editor: State<Editor>,
        environment: EditorEnvironment,
    ) -> Self {
        Self { id, kind, editor, environment, key: DiffKey::None }
    }
}

impl KeyExt for BlockView {
    fn key_mut(&mut self) -> &mut DiffKey {
        &mut self.key
    }
}

impl Component for BlockView {
    fn render(&self) -> impl IntoElement {
        let editor = self.editor;
        let id = self.id;
        let EditorEnvironment { caret_reveal, geometry, goal_column, layouts, plugins, scroll } =
            self.environment.clone();
        let cleanup_layouts = layouts.clone();

        use_drop(move || cleanup_layouts.remove(id));
        let theme = use_theme();
        let a11y_id = use_a11y();
        let focus = use_focus(a11y_id);
        let holder = use_state(ParagraphHolder::default);
        let block_size = use_state(Size2D::zero);
        let applied_focus = use_hook(|| Cell::new(0u64));
        let paragraph_area = use_hook(|| Rc::new(Cell::new(None::<Area>)));
        let paragraph_box = use_hook(|| Rc::new(Cell::new(None::<Area>)));
        let block_area = use_hook(|| Rc::new(Cell::new(None::<Area>)));
        let area = use_hotkey_area();

        let (
            block,
            model_text,
            alt_text,
            caret,
            highlights,
            preedit,
            focus_index,
            is_void,
            is_caret_focused,
            is_block_selected,
            allows_any_children,
            is_nested,
        ) = {
            let state = editor.read();
            let doc = state.document();
            let block = doc.block(id).cloned().unwrap_or_else(|| Block::new(id, self.kind));
            let model_text = block.text();
            let alt_text = block.text_plain();
            let caret =
                state.caret_offset_in(id).map(|offset| grapheme_to_utf16(&model_text, offset));
            let is_block_selected = state.is_block_selected(id);
            let highlights = if is_block_selected {
                None
            } else {
                state.selection_range_in(id).map(|range| {
                    (
                        grapheme_to_utf16(&model_text, range.start),
                        grapheme_to_utf16(&model_text, range.end),
                    )
                })
            };
            let preedit =
                state.preedit_in(id).map(|(offset, composing)| (offset, composing.to_string()));
            let focus = state.caret();
            let focus_index =
                (focus.block_id == id).then(|| grapheme_to_utf16(&model_text, focus.index));
            let is_void = state.is_void(id);
            let is_caret_focused = focus.block_id == id;
            let allows_any_children = state.allows_any_children(id);
            let is_nested = doc.parent_of(id).is_some();

            (
                block,
                model_text,
                alt_text,
                caret,
                highlights,
                preedit,
                focus_index,
                is_void,
                is_caret_focused,
                is_block_selected,
                allows_any_children,
                is_nested,
            )
        };

        use_side_effect(move || {
            let request = editor.read().focus_request();
            let Some((block, seq)) = request else {
                return;
            };
            if block != id || applied_focus.get() == seq {
                return;
            }
            applied_focus.set(seq);
            a11y_id.request_focus();
        });

        let theme = theme.read();
        let text_color = theme.color(ThemeColor::Text);

        layouts.set_holder(id, holder.read().clone());
        if is_caret_focused {
            geometry.remember_holder(id, holder.read().clone());
        }
        let caret = (focus() != Focus::Not).then_some(caret).flatten();

        let trigger = caret_reveal.latest().filter(|key| key.point.block_id == id);
        let reveal_options = RevealOptions::new(match trigger {
            Some(key) => match key.origin {
                RevealOrigin::Keyboard => REVEAL_PADDING,
                RevealOrigin::Pointer => POINTER_REVEAL_PADDING,
            },
            None => REVEAL_PADDING,
        })
        .with_oversize(Oversize::KeepStart);

        let resolve_area = {
            let paragraph_area = paragraph_area.clone();
            let block_area = block_area.clone();
            let text = model_text.clone();
            move || {
                if is_void {
                    return block_area.get();
                }
                let cursor = focus_index?;
                let paragraph_area = paragraph_area.get()?;
                let holder = holder.peek().clone();
                caret_line_area(paragraph_area, &holder, &text, cursor)
            }
        };

        let reveal = use_scroll_reveal_when(scroll, trigger, resolve_area, reveal_options);

        let scroll_request = editor.read().scroll_request();
        let scroll_trigger = scroll_request.and_then(|(block, seq)| (block == id).then_some(seq));
        let scroll_area = {
            let block_area = block_area.clone();
            move || block_area.get()
        };
        let scroll_reveal = use_scroll_reveal_when(
            scroll,
            scroll_trigger,
            scroll_area,
            RevealOptions::new(SCROLL_REVEAL_PADDING)
                .with_align(RevealAlign::Start)
                .with_oversize(Oversize::KeepStart),
        );

        let on_paragraph_sized = {
            let geometry = geometry.clone();
            let layouts = layouts.clone();
            let paragraph_area = paragraph_area.clone();
            let paragraph_box = paragraph_box.clone();
            let reveal = reveal.clone();
            move |event: Event<SizedEventData>| {
                let caret = editor.peek().caret().block_id == id;
                geometry.remember_origin(id, event.visible_area.origin, caret);
                layouts.set_paragraph(id, event.area);
                paragraph_area.set(Some(event.visible_area));
                paragraph_box.set(Some(event.area));
                reveal.refresh();
            }
        };

        let on_block_sized = {
            let block_area = block_area.clone();
            let layouts = layouts.clone();
            let reveal = reveal.clone();
            let scroll_reveal = scroll_reveal.clone();
            let mut block_size = block_size;
            move |event: Event<SizedEventData>| {
                block_area.set(Some(event.area));
                layouts.set_area(id, event.area);
                block_size.set_if_modified(event.area.size);
                if is_void {
                    reveal.refresh();
                }
                scroll_reveal.refresh();
            }
        };

        let on_mouse_down = {
            let text = model_text.clone();
            let goal = goal_column.clone();
            let signal = caret_reveal.clone();
            move |event: Event<MouseEventData>| {
                event.stop_propagation();
                goal.clear();
                let holder = holder.read();
                let index = caret_offset_in_paragraph(
                    &holder,
                    event.element_location.x,
                    event.element_location.y,
                    &text,
                );

                let mut editor = editor;
                {
                    let mut state = editor.write();
                    state.set_dragging(true);
                    state.place_caret(Point { block_id: id, index }, false);
                }
                let point = editor.peek().caret();
                signal.record(point, RevealOrigin::Pointer);
                a11y_id.request_focus();
            }
        };

        let on_block_mouse_down = {
            let goal = goal_column.clone();
            let signal = caret_reveal.clone();
            let layouts = layouts.clone();
            let block_area = block_area.clone();
            let paragraph_box = paragraph_box.clone();
            let text = model_text.clone();
            let last_child = block.children().last().map(Block::id);
            move |event: Event<MouseEventData>| {
                event.stop_propagation();
                goal.clear();

                if allows_any_children {
                    if let Some(last) = last_child {
                        let pointer = event.global_location;
                        let inside_body = block_area.get().is_some_and(|area| {
                            let left = area.origin.x + HIT_SHELL_PADDING;
                            let top = area.origin.y + HIT_SHELL_PADDING;
                            let right = area.origin.x + area.size.width - HIT_SHELL_PADDING;
                            let bottom = area.origin.y + area.size.height - HIT_SHELL_PADDING;
                            let x = pointer.x as f32;
                            let y = pointer.y as f32;
                            x >= left && x <= right && y >= top && y <= bottom
                        });
                        let below_last = layouts.area(last).is_some_and(|area| {
                            pointer.y as f32 > area.origin.y + area.size.height
                        });
                        if inside_body && below_last {
                            let point = {
                                let mut editor_state = editor;
                                fill_blank_bottom(&mut editor_state.write(), last)
                            };
                            if let Some(point) = point {
                                signal.record(point, RevealOrigin::Pointer);
                                return;
                            }
                        }
                    }
                }

                let x = event.global_location.x as f32;
                let y = event.global_location.y as f32;
                let target = if is_void {
                    Point { block_id: id, index: GraphemeOffset::ZERO }
                } else {
                    let target = {
                        let state = editor.read();
                        nearest_caret_point_in_block_tree(&state, &layouts, id, x, y)
                    };
                    target.unwrap_or_else(|| {
                        let index = if let Some(area) = paragraph_box.get() {
                            nearest_caret_offset_in_paragraph(&holder.read(), area, &text, x, y)
                                .map(|(index, _)| index)
                                .unwrap_or(GraphemeOffset::ZERO)
                        } else {
                            GraphemeOffset::ZERO
                        };
                        Point { block_id: id, index }
                    })
                };

                let mut editor = editor;
                {
                    let mut state = editor.write();
                    state.set_dragging(true);
                    state.place_caret(target, false);
                    if target.block_id != id {
                        state.refocus_at_selection();
                    }
                }
                let point = editor.peek().caret();
                signal.record(point, RevealOrigin::Pointer);
                if target.block_id == id {
                    a11y_id.request_focus();
                }
            }
        };

        let on_mouse_move = {
            let text = model_text.clone();
            let goal = goal_column.clone();
            let signal = caret_reveal.clone();
            move |event: Event<MouseEventData>| {
                let mut editor = editor;
                if !editor.peek().dragging() {
                    return;
                }

                goal.clear();
                let holder = holder.read();
                let index = caret_offset_in_paragraph(
                    &holder,
                    event.element_location.x,
                    event.element_location.y,
                    &text,
                );
                let previous = editor.peek().caret();
                editor.write().place_caret(Point { block_id: id, index }, true);
                let point = editor.peek().caret();
                if point != previous {
                    signal.record(point, RevealOrigin::Pointer);
                }
            }
        };

        let on_global_pointer_up = move |_: Event<PointerEventData>| {
            let mut editor = editor;
            editor.write().set_dragging(false);
        };
        let on_block_pointer_up = on_global_pointer_up.clone();

        let on_key_down = {
            let layouts = layouts.clone();
            let goal = goal_column.clone();
            let plugins = plugins.clone();
            let signal = caret_reveal.clone();
            let clipboard = ViewClipboard { editor, plugins: plugins.clone() };
            move |event: Event<KeyboardEventData>| {
                let key = event.key.clone();
                let modifiers = event.modifiers;
                let mut editor = editor;
                let previous = editor.peek().caret();

                let holder = holder.read();
                let paragraph_area = layouts.paragraph(id);
                let neighbour = |block: BlockId| {
                    layouts.holder(block).map(|holder| (holder, layouts.paragraph(block)))
                };
                let handled = {
                    let mut state = editor.write();
                    input::handle_key(
                        &mut state,
                        &key,
                        modifiers,
                        Some(input::CaretInputContext {
                            block: id,
                            paragraph_area,
                            holder: &holder,
                            neighbour: &neighbour,
                            goal: &goal,
                            plugin: Some(&plugins),
                            text_plugin: Some(&plugins),
                        }),
                        &clipboard,
                    )
                };
                if handled {
                    event.stop_propagation();
                    event.prevent_default();
                }
                let focused = editor.peek().caret();
                if focused != previous {
                    signal.record(focused, RevealOrigin::Keyboard);
                }
            }
        };

        let on_ime_preedit = move |event: Event<ImePreeditEventData>| {
            let text = event.data().text.clone();
            let mut editor = editor;
            editor.write().set_preedit(text);
        };

        let mut text = paragraph()
            .holder(holder.read().clone())
            .a11y_id(a11y_id)
            .a11y_focusable(true)
            .a11y_role(AccessibilityRole::MultilineTextInput)
            .a11y_alt(alt_text)
            .width(Size::fill())
            .color(text_color)
            .cursor(CursorIcon::Text)
            .cursor_color(if is_void { Color::TRANSPARENT } else { text_color })
            .highlight_color(theme.color(ThemeColor::BgHighlight))
            .cursor_index(caret)
            .highlights(highlights.map(|range| vec![range]))
            .on_sized(EventHandler::new(on_paragraph_sized).stacked());

        let has_atoms = block.inlines().iter().any(|inline| matches!(inline, Inline::Atom(_)));
        let plugin_spans = if has_atoms { None } else { plugins.spans(&block, &theme) };

        text = match (preedit.as_ref(), plugin_spans) {
            (None, Some(spans)) => text.spans_iter(spans.into_iter()),
            _ => fill(block.inlines(), text, &theme, &plugins, preedit.as_ref()),
        };

        let text = text
            .on_key_down(on_key_down)
            .on_ime_preedit(on_ime_preedit)
            .on_mouse_down(on_mouse_down)
            .on_mouse_move(on_mouse_move)
            .on_global_pointer_up(on_global_pointer_up);

        let children = block
            .children()
            .iter()
            .map(|child| {
                Element::from(BlockView::new(
                    child.id(),
                    child.kind(),
                    editor,
                    self.environment.clone(),
                ))
            })
            .collect::<Vec<Element>>();

        let block_size = block_size();
        let content_size = Size2D::new(
            (block_size.width - HIT_SHELL_PADDING * 2.).max(0.),
            (block_size.height - HIT_SHELL_PADDING * 2.).max(0.),
        );
        let element = plugins.render(BlockParts {
            block: &block,
            state: editor,
            theme: &theme,
            plugins: &plugins,
            text,
            children,
            content_size,
            is_block_selected,
            is_caret_focused,
        });
        let selection_fill = (is_block_selected && !is_void)
            .then(|| {
                block_selection_fill_at(&theme, content_size, HIT_SHELL_PADDING, HIT_SHELL_PADDING)
            })
            .flatten();

        // A nested block pulls its shell out by one horizontal shell padding on
        // each side, so its body aligns with the content of the container that
        // holds it instead of sitting one shell padding further in.
        let shell_inset = if is_nested { -HIT_SHELL_PADDING } else { 0. };

        rect()
            .width(Size::fill())
            .margin(Gaps::new(0., shell_inset, 0., shell_inset))
            .padding(Gaps::new_all(HIT_SHELL_PADDING))
            .cursor(CursorIcon::Text)
            .on_sized(EventHandler::new(on_block_sized).stacked())
            .on_key_down(area.on_key_down())
            .on_mouse_down(on_block_mouse_down)
            .on_global_pointer_up(on_block_pointer_up)
            .child(element)
            .maybe_child(selection_fill)
    }

    fn render_key(&self) -> DiffKey {
        // A v7 id starts with a timestamp, so the diff key takes the random
        // half.
        self.key.clone().or(DiffKey::U64(self.id.get().as_u64_pair().1))
    }
}

/// Focuses the last block when it is an empty default block, or inserts a new
/// default paragraph after it, then places the caret at offset zero.
pub(super) fn fill_blank_bottom(editor: &mut Editor, last: BlockId) -> Option<Point> {
    let focus_last = {
        let block = editor.document().block(last)?;
        block.kind() == editor.default_kind() && block.inlines().is_empty()
    };
    let point = if focus_last {
        Point { block_id: last, index: GraphemeOffset::ZERO }
    } else {
        let block = Block::new(BlockId::new(), editor.default_kind());
        let id = block.id();
        editor.transaction().insert_blocks_after(last, [block]);
        Point { block_id: id, index: GraphemeOffset::ZERO }
    };
    editor.place_caret(point, false);
    editor.refocus_at_selection();
    editor.set_dragging(false);
    Some(point)
}

/// The window area of the visual line holding `cursor_index` inside
/// `paragraph_area`.
fn caret_line_area(
    paragraph_area: Area,
    holder: &ParagraphHolder,
    text: &str,
    cursor_index: usize,
) -> Option<Area> {
    let holder = holder.0.borrow();
    let inner = holder.as_ref()?;
    let line = caret_line(&inner.paragraph, text, cursor_index)?;
    let scale = inner.scale_factor as f32;
    if scale <= 0. {
        return None;
    }
    let x = paragraph_area.origin.x + inner.padding.left() / scale + line.left / scale;
    let y = paragraph_area.origin.y + inner.padding.top() / scale + line.top / scale;
    let width = (line.width / scale).max(0.);
    let height = (line.height / scale).max(0.);
    Some(Area::new((x, y).into(), (width, height).into()))
}

/// Add the block's content to `paragraph`: one span per text run, one
/// child per atom, and the composition where the input method is showing it.
fn fill(
    inlines: &[Inline],
    mut paragraph: Paragraph,
    theme: &Theme,
    plugins: &Registry,
    preedit: Option<&(GraphemeOffset, String)>,
) -> Paragraph {
    let atom_background = theme.color(ThemeColor::BgHover);
    let atom_color = theme.color(ThemeColor::Text);
    let mut taken = 0;
    let mut pending = preedit;

    for inline in inlines {
        if pending.is_some_and(|(offset, _)| offset.get() == taken) {
            if let Some((_, composing)) = pending {
                paragraph = paragraph.span(composing_span(composing));
                pending = None;
            }
        }

        match inline {
            Inline::Text(inline) => {
                let len = len_graphemes(&inline.text);
                match pending {
                    Some((offset, composing))
                        if offset.get() > taken && offset.get() < taken + len =>
                    {
                        let (before, after) = split_at_grapheme(
                            &inline.text,
                            GraphemeOffset::new(offset.get() - taken),
                        );
                        paragraph = paragraph
                            .span(run_span(before, &inline.marks, theme, plugins))
                            .span(composing_span(composing))
                            .span(run_span(after, &inline.marks, theme, plugins));
                        pending = None;
                    }
                    _ => {
                        paragraph =
                            paragraph.span(run_span(&inline.text, &inline.marks, theme, plugins))
                    }
                }
                taken += len;
            }
            Inline::Atom(atom) => {
                paragraph = match plugins.atom(atom, theme) {
                    Some(element) => paragraph.child(element),
                    None => paragraph.child(atom_chip(atom, atom_background, atom_color)),
                };
                taken += 1;
            }
        }
    }

    if let Some((_, composing)) = pending {
        paragraph = paragraph.span(composing_span(composing));
    }

    paragraph
}

/// The element an unclaimed atom is drawn as, measured by the paragraph as an
/// inline child.
fn atom_chip(atom: &InlineAtom, background: Color, color: Color) -> impl IntoElement {
    rect()
        .background(background)
        .corner_radius(4.)
        .padding(Gaps::new(1., 4., 1., 4.))
        .color(color)
        .child(atom.text().to_string())
}

/// The span the input method composition is drawn with.
fn composing_span(text: &str) -> Span<'static> {
    Span::new(text.to_string()).text_decoration(TextDecoration::Underline)
}

/// The clipboard a block view hands to the key table.
struct ViewClipboard {
    editor: State<Editor>,
    plugins: Registry,
}

impl ViewClipboard {
    fn write(&self, data: Option<(String, String)>) {
        if let Some((plain, html)) = data {
            Clipboard::set_deferred(
                TransferData::text(plain).with(DataFormat::Html, DataValue::Text(html)),
            );
        }
    }
}

impl input::ClipboardHost for ViewClipboard {
    fn copy(&self, editor: &Editor) {
        self.write(self.plugins.copy(editor));
    }

    fn cut(&self, tx: &mut Transaction<'_>) {
        let data = self.plugins.copy(tx);
        tx.delete_selection();
        self.write(data);
    }

    fn paste(&self) {
        let plugins = self.plugins.clone();
        let mut editor = self.editor;

        spawn_global(async move {
            if let Ok(DataValue::Text(html)) = Clipboard::get(DataFormat::Html).await {
                let mut state = editor.write();
                let mut tx = state.transaction();
                plugins.paste(&mut tx, &html);
                return;
            }
            if let Ok(text) = Clipboard::get_text().await {
                let mut state = editor.write();
                let mut tx = state.transaction();
                plugins.paste_plain(&mut tx, &text);
            }
        });
    }
}
