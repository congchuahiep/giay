//! The editor entity for milestone 2: a flat list of blocks.
//!
//! The model in `model.rs` owns the document and all structural edits. This
//! file turns key, mouse and IME events into model calls, then asks GPUI to
//! repaint. Rendering lives in `text_element.rs` and in the block row builder
//! at the bottom of this file.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;

use gpui::{
    Bounds, Context, CursorStyle, ElementInputHandler, EntityInputHandler, FocusHandle, FontWeight,
    KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Render,
    SharedString, UTF16Selection, Window, canvas, colors::Colors, div, point, prelude::*, px,
    rgb_to_hsla, rgba, size,
};

use crate::model::{
    Block, BlockId, BlockKind, Document, Mark, Marks, Position, RichText, Selection, next_grapheme,
    prev_grapheme,
};
use crate::text_element::{RichTextElement, TextLayout, hit_test};
use crate::theme;

pub struct Editor {
    document: Document,
    selection: Selection,
    focus: FocusHandle,
    /// Last frame's geometry for every rendered block. Shared with the block
    /// elements, mouse hit-testing and the platform input handler.
    layouts: Rc<RefCell<HashMap<BlockId, TextLayout>>>,
    /// UTF-8 range currently being composed by the IME, and the block it is in.
    marked: Option<(BlockId, Range<usize>)>,
    /// Marks to apply to the next typed character when the caret is collapsed.
    pending_marks: Option<Marks>,
    dragging: bool,
    /// Horizontal position to keep while moving up or down.
    goal_x: Option<Pixels>,
}

impl Editor {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let document = sample_document();
        let selection = Selection::caret(document.last_position());
        Self {
            document,
            selection,
            focus: cx.focus_handle(),
            layouts: Rc::new(RefCell::new(HashMap::new())),
            marked: None,
            pending_marks: None,
            dragging: false,
            goal_x: None,
        }
    }

    pub fn focus_handle(&self) -> FocusHandle {
        self.focus.clone()
    }

    fn notify(&self, cx: &mut Context<Self>) {
        cx.notify();
    }

    fn head_block(&self) -> Option<&Block> {
        self.document.block(self.selection.head.block)
    }

    fn layout_for(&self, id: BlockId) -> Option<TextLayout> {
        self.layouts.borrow().get(&id).cloned()
    }

    fn clamp_position(&self, position: Position) -> Position {
        let Some(block) = self.document.block(position.block) else {
            return self.document.first_position();
        };
        Position::new(block.id, block.text.clamp_offset(position.offset))
    }

    fn set_caret(&mut self, position: Position, cx: &mut Context<Self>) {
        self.selection = Selection::caret(self.clamp_position(position));
        self.pending_marks = None;
        self.marked = None;
        self.goal_x = None;
        self.notify(cx);
    }

    fn set_caret_from_point(
        &mut self,
        position: gpui::Point<Pixels>,
        extend: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(position) = hit_test(&self.layouts.borrow(), position) else {
            return;
        };
        let position = self.clamp_position(position);
        if extend {
            self.selection.head = position;
        } else {
            self.selection = Selection::caret(position);
        }
        self.pending_marks = None;
        self.marked = None;
        self.goal_x = None;
        self.notify(cx);
    }

    fn apply_replace_in_block(
        &mut self,
        block_id: BlockId,
        range: Range<usize>,
        replacement: &str,
        marks: Option<Marks>,
    ) -> Range<usize> {
        let Some(block) = self.document.block_mut(block_id) else {
            return range.start..range.start;
        };
        let start = block.text.clamp_offset(range.start);
        let end = block.text.clamp_offset(range.end).max(start);
        let marks = marks.unwrap_or_else(|| block.text.marks_at(start));
        let mut insert = RichText::default();
        insert.push(replacement, marks);
        block.text.replace(start..end, &insert);
        start..start + replacement.len()
    }

    fn delete_selection(&mut self, cx: &mut Context<Self>) {
        let caret = self.document.delete_selection(&self.selection);
        self.selection = Selection::caret(caret);
        self.pending_marks = None;
        self.marked = None;
        self.goal_x = None;
        self.notify(cx);
    }

    /// Apply a Markdown-like block shortcut after text has been inserted.
    ///
    /// This must run on every text insertion path: normal typing goes through
    /// `replace_text_in_range`, IME composition through
    /// `replace_and_mark_text_in_range`, and `insert_text` is used by commands
    /// such as Tab.
    fn maybe_apply_input_rule(
        &mut self,
        block_id: BlockId,
        inserted_end: usize,
        inserted: &str,
    ) -> bool {
        if inserted.ends_with(' ') && self.document.apply_input_rule(block_id, inserted_end) {
            self.selection = Selection::caret(Position::new(block_id, 0));
            self.marked = None;
            true
        } else {
            false
        }
    }

    fn insert_text(&mut self, value: &str, cx: &mut Context<Self>) {
        if !self.selection.is_collapsed() {
            let caret = self.document.delete_selection(&self.selection);
            self.selection = Selection::caret(caret);
        }

        let block_id = self.selection.head.block;
        let offset = self.selection.head.offset;
        let marks = self.pending_marks.take();
        let inserted = self.apply_replace_in_block(block_id, offset..offset, value, marks);
        self.selection = Selection::caret(Position::new(block_id, inserted.end));
        self.maybe_apply_input_rule(block_id, inserted.end, value);

        self.marked = None;
        self.goal_x = None;
        self.notify(cx);
    }

    fn backspace(&mut self, cx: &mut Context<Self>) {
        if !self.selection.is_collapsed() {
            self.delete_selection(cx);
            return;
        }

        let block_id = self.selection.head.block;
        let offset = self.selection.head.offset;
        let Some(block) = self.document.block(block_id) else {
            return;
        };
        let kind = block.kind;
        let previous = if offset > 0 {
            Some(prev_grapheme(&block.text.text, offset))
        } else {
            None
        };

        if let Some(previous) = previous {
            let inserted = self.apply_replace_in_block(block_id, previous..offset, "", None);
            self.selection = Selection::caret(Position::new(block_id, inserted.start));
        } else if kind != BlockKind::Paragraph {
            self.document.set_kind(block_id, BlockKind::Paragraph);
            self.selection = Selection::caret(Position::new(block_id, 0));
        } else if let Some(position) = self.document.merge_with_previous(block_id) {
            self.selection = Selection::caret(position);
        } else {
            return;
        }

        self.pending_marks = None;
        self.marked = None;
        self.goal_x = None;
        self.notify(cx);
    }

    fn delete_forward(&mut self, cx: &mut Context<Self>) {
        if !self.selection.is_collapsed() {
            self.delete_selection(cx);
            return;
        }

        let block_id = self.selection.head.block;
        let offset = self.selection.head.offset;
        let Some(block) = self.document.block(block_id) else {
            return;
        };
        let len = block.text.len();

        if offset < len {
            let next = next_grapheme(&block.text.text, offset);
            let inserted = self.apply_replace_in_block(block_id, offset..next, "", None);
            self.selection = Selection::caret(Position::new(block_id, inserted.start));
        } else if let Some(position) = self.document.merge_next(block_id) {
            self.selection = Selection::caret(position);
        } else {
            return;
        }

        self.pending_marks = None;
        self.marked = None;
        self.goal_x = None;
        self.notify(cx);
    }

    fn enter(&mut self, cx: &mut Context<Self>) {
        if !self.selection.is_collapsed() {
            let caret = self.document.delete_selection(&self.selection);
            self.selection = Selection::caret(caret);
        }

        let block_id = self.selection.head.block;
        let offset = self.selection.head.offset;
        let Some(block) = self.document.block(block_id) else {
            return;
        };
        let kind = block.kind;
        let empty = block.text.is_empty();

        if kind.is_list() && empty {
            self.document.set_kind(block_id, BlockKind::Paragraph);
            self.selection = Selection::caret(Position::new(block_id, 0));
            self.pending_marks = None;
            self.marked = None;
            self.goal_x = None;
            self.notify(cx);
            return;
        }

        if kind.is_heading() && empty {
            self.document.set_kind(block_id, BlockKind::Paragraph);
            self.selection = Selection::caret(Position::new(block_id, 0));
            self.pending_marks = None;
            self.marked = None;
            self.goal_x = None;
            self.notify(cx);
            return;
        }

        let new_kind = if kind.is_heading() {
            BlockKind::Paragraph
        } else if kind.is_list() {
            kind
        } else {
            BlockKind::Paragraph
        };

        if let Some(new_id) = self.document.split_block(block_id, offset, new_kind) {
            self.selection = Selection::caret(Position::new(new_id, 0));
        }

        self.pending_marks = None;
        self.marked = None;
        self.goal_x = None;
        self.notify(cx);
    }

    fn move_horizontal(&mut self, direction: i32, extend: bool, cx: &mut Context<Self>) {
        if !extend && !self.selection.is_collapsed() {
            let (start, end) = self.document.normalize_selection(&self.selection);
            self.selection = Selection::caret(if direction < 0 { start } else { end });
            self.pending_marks = None;
            self.marked = None;
            self.goal_x = None;
            self.notify(cx);
            return;
        }

        let head = self.selection.head;
        let Some(block) = self.document.block(head.block) else {
            return;
        };
        let len = block.text.len();
        let index = self.document.index_of(head.block).unwrap_or(0);

        let next = if direction < 0 {
            if head.offset > 0 {
                Some(Position::new(
                    head.block,
                    prev_grapheme(&block.text.text, head.offset),
                ))
            } else if index > 0 {
                let previous = &self.document.blocks[index - 1];
                Some(Position::new(previous.id, previous.text.len()))
            } else {
                None
            }
        } else if head.offset < len {
            Some(Position::new(
                head.block,
                next_grapheme(&block.text.text, head.offset),
            ))
        } else if index + 1 < self.document.blocks.len() {
            Some(Position::new(self.document.blocks[index + 1].id, 0))
        } else {
            None
        };

        let Some(next) = next else {
            return;
        };
        if extend {
            self.selection.head = next;
        } else {
            self.selection = Selection::caret(next);
        }
        self.pending_marks = None;
        self.marked = None;
        self.goal_x = None;
        self.notify(cx);
    }

    fn move_vertical(&mut self, direction: i32, extend: bool, cx: &mut Context<Self>) {
        let head = self.selection.head;
        let Some(layout) = self.layout_for(head.block) else {
            return;
        };
        let Some(position) = layout
            .shaped
            .visual_position_for_byte_index(head.offset.min(layout.text_len), layout.line_height)
        else {
            return;
        };
        let line_index = (f32::from(position.y) / f32::from(layout.line_height)).floor() as usize;
        let line_count = layout.shaped.line_count();
        let x = self.goal_x.unwrap_or(position.x);
        let index = self.document.index_of(head.block).unwrap_or(0);

        let target = if direction < 0 && line_index == 0 {
            if index > 0 {
                let previous = &self.document.blocks[index - 1];
                if let Some(previous_layout) = self.layout_for(previous.id) {
                    let y = px(f32::from(previous_layout.line_height)
                        * previous_layout.shaped.line_count().saturating_sub(1) as f32);
                    let offset = previous_layout
                        .shaped
                        .closest_byte_index_for_pixel_point(
                            point(x, y),
                            previous_layout.line_height,
                        )
                        .unwrap_or_else(|offset| offset)
                        .min(previous_layout.text_len);
                    Position::new(previous.id, offset)
                } else {
                    Position::new(previous.id, previous.text.len())
                }
            } else {
                self.document.first_position()
            }
        } else if direction > 0 && line_index + 1 >= line_count {
            if index + 1 < self.document.blocks.len() {
                let next = &self.document.blocks[index + 1];
                if let Some(next_layout) = self.layout_for(next.id) {
                    let offset = next_layout
                        .shaped
                        .closest_byte_index_for_pixel_point(
                            point(x, px(0.0)),
                            next_layout.line_height,
                        )
                        .unwrap_or_else(|offset| offset)
                        .min(next_layout.text_len);
                    Position::new(next.id, offset)
                } else {
                    Position::new(next.id, 0)
                }
            } else {
                self.document.last_position()
            }
        } else {
            let y = position.y + px(f32::from(layout.line_height) * direction as f32);
            let offset = layout
                .shaped
                .closest_byte_index_for_pixel_point(point(x, y), layout.line_height)
                .unwrap_or_else(|offset| offset)
                .min(layout.text_len);
            Position::new(head.block, offset)
        };

        if extend {
            self.selection.head = target;
        } else {
            self.selection = Selection::caret(target);
        }
        self.pending_marks = None;
        self.marked = None;
        self.goal_x = Some(x);
        self.notify(cx);
    }

    fn move_home_end(&mut self, to_end: bool, extend: bool, cx: &mut Context<Self>) {
        let head = self.selection.head;
        let Some(block) = self.document.block(head.block) else {
            return;
        };
        let position = Position::new(head.block, if to_end { block.text.len() } else { 0 });
        if extend {
            self.selection.head = position;
        } else {
            self.selection = Selection::caret(position);
        }
        self.pending_marks = None;
        self.marked = None;
        self.goal_x = None;
        self.notify(cx);
    }

    fn select_all(&mut self, cx: &mut Context<Self>) {
        self.selection = Selection {
            anchor: self.document.first_position(),
            head: self.document.last_position(),
        };
        self.pending_marks = None;
        self.marked = None;
        self.goal_x = None;
        self.notify(cx);
    }

    fn toggle_mark(&mut self, mark: Mark, cx: &mut Context<Self>) {
        if self.selection.is_collapsed() {
            let head = self.selection.head;
            let mut marks = self.pending_marks.unwrap_or_else(|| {
                self.head_block()
                    .map(|block| block.text.marks_at(head.offset))
                    .unwrap_or_default()
            });
            marks.toggle(mark);
            self.pending_marks = Some(marks);
        } else {
            self.document
                .toggle_mark_in_selection(&self.selection, mark);
            self.pending_marks = None;
        }
        self.goal_x = None;
        self.notify(cx);
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, _window: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        let secondary = event.keystroke.modifiers.secondary();
        let shift = event.keystroke.modifiers.shift;

        if secondary && key.eq_ignore_ascii_case("b") {
            self.toggle_mark(Mark::Bold, cx);
            cx.stop_propagation();
            return;
        }
        if secondary && key.eq_ignore_ascii_case("i") {
            self.toggle_mark(Mark::Italic, cx);
            cx.stop_propagation();
            return;
        }
        if secondary && key.eq_ignore_ascii_case("u") {
            self.toggle_mark(Mark::Underline, cx);
            cx.stop_propagation();
            return;
        }
        if secondary && key.eq_ignore_ascii_case("a") {
            self.select_all(cx);
            cx.stop_propagation();
            return;
        }

        match key {
            "backspace" => {
                self.backspace(cx);
                cx.stop_propagation();
            }
            "delete" => {
                self.delete_forward(cx);
                cx.stop_propagation();
            }
            "enter" => {
                self.enter(cx);
                cx.stop_propagation();
            }
            "tab" => {
                self.insert_text("  ", cx);
                cx.stop_propagation();
            }
            "left" => {
                self.move_horizontal(-1, shift, cx);
                cx.stop_propagation();
            }
            "right" => {
                self.move_horizontal(1, shift, cx);
                cx.stop_propagation();
            }
            "up" => {
                self.move_vertical(-1, shift, cx);
                cx.stop_propagation();
            }
            "down" => {
                self.move_vertical(1, shift, cx);
                cx.stop_propagation();
            }
            "home" => {
                self.move_home_end(false, shift, cx);
                cx.stop_propagation();
            }
            "end" => {
                self.move_home_end(true, shift, cx);
                cx.stop_propagation();
            }
            "escape" => {
                self.set_caret(self.selection.head, cx);
                cx.stop_propagation();
            }
            _ => {}
        }
    }

    fn on_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if event.button != MouseButton::Left {
            return;
        }
        window.focus(&self.focus, cx);
        self.dragging = true;
        self.set_caret_from_point(event.position, false, cx);
    }

    fn on_mouse_move(
        &mut self,
        event: &MouseMoveEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.dragging || event.pressed_button != Some(MouseButton::Left) {
            return;
        }
        self.set_caret_from_point(event.position, true, cx);
    }

    fn on_mouse_up(
        &mut self,
        _event: &MouseUpEvent,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) {
        self.dragging = false;
    }
}

impl EntityInputHandler for Editor {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        adjusted_range: &mut Option<Range<usize>>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<String> {
        let block = self.head_block()?;
        let text = &block.text.text;
        let start = block
            .text
            .clamp_offset(gpui::utf16_to_utf8_offset(text, range.start));
        let end = block
            .text
            .clamp_offset(gpui::utf16_to_utf8_offset(text, range.end))
            .max(start);
        *adjusted_range =
            Some(gpui::utf8_to_utf16_offset(text, start)..gpui::utf8_to_utf16_offset(text, end));
        Some(text[start..end].to_string())
    }

    fn selected_text_range(
        &mut self,
        _ignore_disabled_input: bool,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let block = self.head_block()?;
        let text = &block.text.text;
        let (start, end) = if self.selection.anchor.block == self.selection.head.block {
            let (start, end) = self.document.normalize_selection(&self.selection);
            (start.offset, end.offset)
        } else {
            (self.selection.head.offset, self.selection.head.offset)
        };
        Some(UTF16Selection {
            range: gpui::utf8_to_utf16_offset(text, block.text.clamp_offset(start))
                ..gpui::utf8_to_utf16_offset(text, block.text.clamp_offset(end)),
            reversed: self.selection.head.offset < self.selection.anchor.offset,
        })
    }

    fn marked_text_range(
        &self,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Range<usize>> {
        let (block_id, range) = self.marked.as_ref()?;
        if *block_id != self.selection.head.block {
            return None;
        }
        let block = self.document.block(*block_id)?;
        Some(
            gpui::utf8_to_utf16_offset(&block.text.text, block.text.clamp_offset(range.start))
                ..gpui::utf8_to_utf16_offset(&block.text.text, block.text.clamp_offset(range.end)),
        )
    }

    fn unmark_text(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        self.marked = None;
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.selection.is_collapsed() {
            let caret = self.document.delete_selection(&self.selection);
            self.selection = Selection::caret(caret);
        }

        let block_id = self.selection.head.block;
        let Some(block) = self.document.block(block_id) else {
            return;
        };
        let source = block.text.text.clone();
        let range = match range {
            Some(range) => {
                gpui::utf16_to_utf8_offset(&source, range.start)
                    ..gpui::utf16_to_utf8_offset(&source, range.end)
            }
            None => self.selection.head.offset..self.selection.head.offset,
        };
        let inserted = self.apply_replace_in_block(block_id, range, text, None);
        self.selection = Selection::caret(Position::new(block_id, inserted.end));
        self.maybe_apply_input_rule(block_id, inserted.end, text);
        self.marked = None;
        self.goal_x = None;
        cx.notify();
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        new_text: &str,
        new_selected_range: Option<Range<usize>>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.selection.is_collapsed() {
            let caret = self.document.delete_selection(&self.selection);
            self.selection = Selection::caret(caret);
        }

        let block_id = self.selection.head.block;
        let Some(block) = self.document.block(block_id) else {
            return;
        };
        let source = block.text.text.clone();
        let range = match range {
            Some(range) => {
                gpui::utf16_to_utf8_offset(&source, range.start)
                    ..gpui::utf16_to_utf8_offset(&source, range.end)
            }
            None => self.selection.head.offset..self.selection.head.offset,
        };
        let inserted = self.apply_replace_in_block(block_id, range, new_text, None);
        self.marked = (!new_text.is_empty()).then(|| (block_id, inserted.clone()));

        if let Some(selected) = new_selected_range {
            let start = inserted.start + gpui::utf16_to_utf8_offset(new_text, selected.start);
            let end = inserted.start + gpui::utf16_to_utf8_offset(new_text, selected.end);
            self.selection = Selection {
                anchor: Position::new(block_id, start.min(end)),
                head: Position::new(block_id, start.max(end)),
            };
        } else {
            self.selection = Selection::caret(Position::new(block_id, inserted.end));
        }

        self.maybe_apply_input_rule(block_id, inserted.end, new_text);
        self.goal_x = None;
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        element_bounds: Bounds<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let block_id = self.selection.head.block;
        let Some(block) = self.document.block(block_id) else {
            return Some(element_bounds);
        };
        let Some(layout) = self.layout_for(block_id) else {
            return Some(element_bounds);
        };
        let start = block.text.clamp_offset(gpui::utf16_to_utf8_offset(
            &block.text.text,
            range_utf16.start,
        ));
        let position = layout
            .shaped
            .visual_position_for_byte_index(start.min(layout.text_len), layout.line_height)?;
        Some(Bounds::new(
            point(layout.origin.x + position.x, layout.origin.y + position.y),
            size(px(2.0), layout.line_height),
        ))
    }

    fn character_index_for_point(
        &mut self,
        position: gpui::Point<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        let hit = hit_test(&self.layouts.borrow(), position)?;
        let block = self.document.block(hit.block)?;
        if hit.block != self.selection.head.block {
            return Some(0);
        }
        Some(gpui::utf8_to_utf16_offset(
            &block.text.text,
            block.text.clamp_offset(hit.offset),
        ))
    }

    fn text_length_utf16(
        &mut self,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        let block = self.head_block()?;
        Some(gpui::utf8_to_utf16_offset(
            &block.text.text,
            block.text.len(),
        ))
    }

    fn set_selected_text_range(
        &mut self,
        range_utf16: Range<usize>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let block_id = self.selection.head.block;
        let Some(block) = self.document.block(block_id) else {
            return;
        };
        let start = block.text.clamp_offset(gpui::utf16_to_utf8_offset(
            &block.text.text,
            range_utf16.start,
        ));
        let end = block
            .text
            .clamp_offset(gpui::utf16_to_utf8_offset(
                &block.text.text,
                range_utf16.end,
            ))
            .max(start);
        self.selection = Selection {
            anchor: Position::new(block_id, start),
            head: Position::new(block_id, end),
        };
        self.pending_marks = None;
        self.marked = None;
        self.goal_x = None;
        cx.notify();
    }
}

impl Render for Editor {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = Colors::for_appearance(window);
        let text_color = rgb_to_hsla(colors.text);
        let placeholder_color = rgb_to_hsla(colors.disabled);
        let selection_color = rgb_to_hsla(rgba(0x3b82f640));
        let caret_color = text_color;

        self.layouts.borrow_mut().clear();

        let mut ordered_number = 0usize;
        let mut rows = Vec::new();

        for block in &self.document.blocks {
            let marker = match block.kind {
                BlockKind::Ordered => {
                    ordered_number += 1;
                    Some(format!("{ordered_number}."))
                }
                BlockKind::Bullet => {
                    ordered_number = 0;
                    Some("•".to_string())
                }
                _ => {
                    ordered_number = 0;
                    None
                }
            };
            let style = block_style(block.kind);
            let selection = self
                .document
                .selection_range_in_block(block.id, &self.selection);
            let caret = (self.selection.is_collapsed() && self.selection.head.block == block.id)
                .then_some(self.selection.head.offset);
            let marked = self
                .marked
                .as_ref()
                .filter(|(id, _)| *id == block.id)
                .map(|(_, range)| range.clone());
            let placeholder = if self.document.blocks.len() == 1 && block.text.is_empty() {
                SharedString::from("Bắt đầu gõ ở đây…")
            } else {
                SharedString::default()
            };

            let element = RichTextElement {
                block_id: block.id,
                text: block.text.clone(),
                selection,
                marked,
                caret,
                layout_slot: self.layouts.clone(),
                font_size: px(style.font_size),
                line_height: px(style.line_height),
                base_weight: style.weight,
                text_color,
                selection_color,
                caret_color,
                placeholder,
                placeholder_color,
            };

            let marker = marker
                .map(|marker| div().text_color(colors.disabled).child(marker))
                .unwrap_or_else(|| div());

            rows.push(
                div()
                    .flex()
                    .items_start()
                    .gap(px(8.0))
                    .pt(px(style.top))
                    .pb(px(style.bottom))
                    .child(
                        div()
                            .w(px(26.0))
                            .h(px(style.line_height))
                            .flex()
                            .items_center()
                            .justify_end()
                            .child(marker),
                    )
                    .child(div().flex_1().min_w_0().child(element))
                    .into_any_element(),
            );
        }

        let blocks = div().flex().flex_col().w_full().children(rows);

        let entity = cx.entity();
        let focus = self.focus.clone();
        let input_canvas = canvas(
            |_, _, _| {},
            move |bounds, _, window, cx| {
                window.handle_input(&focus, ElementInputHandler::new(bounds, entity.clone()), cx);
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full();

        let editor_area = div()
            .relative()
            .w_full()
            .track_focus(&self.focus)
            .cursor(CursorStyle::IBeam)
            .on_key_down(cx.listener(Self::on_key_down))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .child(input_canvas)
            .child(blocks);

        let head = self.selection.head;
        let kind = self
            .document
            .block(head.block)
            .map(|block| block_kind_label(block.kind))
            .unwrap_or_else(|| "?".to_string());
        let selected = self.document.selected_text(&self.selection).chars().count();
        let marks = self
            .pending_marks
            .or_else(|| {
                self.head_block()
                    .map(|block| block.text.marks_at(head.offset))
            })
            .unwrap_or_default();
        let status = format!(
            "{} block · {} · offset {} · chọn {} ký tự · B:{} I:{} U:{}",
            self.document.blocks.len(),
            kind,
            head.offset,
            selected,
            marks.bold,
            marks.italic,
            marks.underline
        );

        div()
            .id("page")
            .size_full()
            .bg(colors.background)
            .text_color(colors.text)
            .font_family(".SystemUIFont")
            .flex()
            .justify_center()
            .overflow_y_scroll()
            .p_8()
            .child(
                div()
                    .w_full()
                    .max_w(px(theme::PAGE_MAX_WIDTH))
                    .flex()
                    .flex_col()
                    .gap_4()
                    .child(
                        div()
                            .text_2xl()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("GPUI WYSIWYG — Milestone 2"),
                    )
                    .child(div().text_sm().text_color(colors.disabled).child(
                        "Enter tách block, Backspace gộp block. Gõ `# `, `## `, `- ` hoặc `1. ` ở đầu paragraph để đổi kiểu. Bôi đen nhiều block rồi thử Ctrl+B/I/U.",
                    ))
                    .child(
                        div()
                            .bg(colors.container)
                            .border_1()
                            .border_color(colors.border)
                            .rounded_lg()
                            .p_6()
                            .min_h(px(theme::EDITOR_MIN_HEIGHT))
                            .child(editor_area),
                    )
                    .child(div().text_sm().text_color(colors.disabled).child(status)),
            )
    }
}

struct BlockStyle {
    font_size: f32,
    line_height: f32,
    weight: FontWeight,
    top: f32,
    bottom: f32,
}

fn block_style(kind: BlockKind) -> BlockStyle {
    match kind {
        BlockKind::Heading { level: 1 } => BlockStyle {
            font_size: 30.0,
            line_height: 40.0,
            weight: FontWeight::SEMIBOLD,
            top: 18.0,
            bottom: 8.0,
        },
        BlockKind::Heading { level: 2 } => BlockStyle {
            font_size: 24.0,
            line_height: 32.0,
            weight: FontWeight::SEMIBOLD,
            top: 14.0,
            bottom: 6.0,
        },
        BlockKind::Heading { .. } => BlockStyle {
            font_size: 19.0,
            line_height: 28.0,
            weight: FontWeight::SEMIBOLD,
            top: 10.0,
            bottom: 4.0,
        },
        BlockKind::Paragraph => BlockStyle {
            font_size: theme::FONT_SIZE,
            line_height: theme::LINE_HEIGHT,
            weight: FontWeight::NORMAL,
            top: 0.0,
            bottom: 8.0,
        },
        BlockKind::Bullet | BlockKind::Ordered => BlockStyle {
            font_size: theme::FONT_SIZE,
            line_height: theme::LINE_HEIGHT,
            weight: FontWeight::NORMAL,
            top: 0.0,
            bottom: 4.0,
        },
    }
}

fn block_kind_label(kind: BlockKind) -> String {
    match kind {
        BlockKind::Paragraph => "paragraph".to_string(),
        BlockKind::Heading { level } => format!("heading {level}"),
        BlockKind::Bullet => "bullet".to_string(),
        BlockKind::Ordered => "ordered".to_string(),
    }
}

fn sample_document() -> Document {
    Document {
        blocks: vec![
            Block::heading(1, "GPUI WYSIWYG"),
            Block::paragraph("Milestone 2: block model với paragraph, heading và list."),
            Block::bullet("Enter để tách block, Backspace để gộp block."),
            Block::bullet("Gõ `# `, `## `, `- ` hoặc `1. ` ở đầu paragraph để đổi kiểu."),
            Block::ordered("Bôi đen nhiều block rồi thử Ctrl+B / Ctrl+I / Ctrl+U."),
            Block::ordered("Click hoặc kéo chuột để đặt caret và selection."),
            Block::paragraph("Đây là block cuối. Thử xóa hết để xem placeholder."),
        ],
    }
}
