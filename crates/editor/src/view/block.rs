//! One block: its marker, its styled runs, and the caret or selection inside it.

use std::cell::Cell;

use freya::prelude::*;

use super::editor::BlockLayouts;
use crate::editing::{DocumentEditor, Point};
use crate::input::{self, GoalColumn};
use crate::model::{
    Block, BlockId, BlockType, HEADING_LEVEL, LIST_ORDERED, grapheme_to_utf16, split_at_grapheme,
};

use super::span::run_span;

/// The horizontal space one indent level takes. A list marker is drawn inside it.
const INDENT_WIDTH: f32 = 28.0;

/// The font size, the weight and the marker a block is drawn with.
struct BlockStyle {
    font_size: f32,
    is_heading: bool,
    marker: Option<String>,
}

/// The style a block is drawn with; `number` is its place in an ordered list.
fn block_style(block: &Block, number: usize) -> BlockStyle {
    let kind = block.kind();
    let attrs = block.attrs();

    if kind == BlockType::heading() {
        let font_size = match attrs.number(HEADING_LEVEL).unwrap_or(1) {
            1 => 30.0,
            2 => 24.0,
            3 => 19.0,
            _ => 16.0,
        };
        return BlockStyle {
            font_size,
            is_heading: true,
            marker: None,
        };
    }

    if kind == BlockType::list() {
        let ordered = attrs.flag(LIST_ORDERED).unwrap_or(false);
        let marker = if ordered {
            format!("{number}.")
        } else {
            "•".to_string()
        };
        return BlockStyle {
            font_size: 16.0,
            is_heading: false,
            marker: Some(marker),
        };
    }

    BlockStyle {
        font_size: 16.0,
        is_heading: false,
        marker: None,
    }
}

/// A block's measured paragraph, and the width its text was laid out with.
#[derive(Clone)]
pub(super) struct BlockLayout {
    /// The paragraph this block left in its holder after layout.
    pub holder: ParagraphHolder,

    /// The width the block's text was laid out with, in pixels.
    ///
    /// Text that starts further right gets less width, so the difference between
    /// two blocks' widths is the difference between where their text starts.
    /// That holds while text is pushed right by taking width away from the
    /// paragraph, as a sibling marker does.
    pub width: f32,
}

/// One block: its marker, its styled runs, and the caret or selection inside it.
#[derive(PartialEq)]
pub struct BlockView {
    id: BlockId,
    editor: State<DocumentEditor>,
    layouts: BlockLayouts,
    goal_column: GoalColumn,
    key: DiffKey,
}

impl BlockView {
    pub(super) fn new(
        id: BlockId,
        editor: State<DocumentEditor>,
        layouts: BlockLayouts,
        goal_column: GoalColumn,
    ) -> Self {
        Self {
            id,
            editor,
            layouts,
            goal_column,
            key: DiffKey::None,
        }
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

        let theme = use_theme();
        let a11y_id = use_a11y();
        let focus = use_focus(a11y_id);
        let holder = use_state(ParagraphHolder::default);
        let applied_focus = use_hook(|| Cell::new(0u64));

        let (block, number, caret, highlights, preedit) = {
            let state = editor.read();
            let doc = state.doc();
            let block = doc
                .block(id)
                .cloned()
                .unwrap_or_else(|| Block::new(id, BlockType::paragraph()));
            let number = doc
                .index_of(id)
                .map(|index| doc.ordered_number(index))
                .unwrap_or(1);
            let text = block.plain_text();
            let caret = state
                .caret_offset_in(id)
                .map(|offset| grapheme_to_utf16(&text, offset));
            let highlights = state.selection_range_in(id).map(|range| {
                (
                    grapheme_to_utf16(&text, range.start),
                    grapheme_to_utf16(&text, range.end),
                )
            });
            let preedit = state
                .preedit_in(id)
                .map(|(offset, composing)| (offset, composing.to_string()));

            (block, number, caret, highlights, preedit)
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

        let (text_color, muted_color, code_color, highlight_color) = {
            let theme = theme.read();
            let accent = theme.color(ColorRole::Primary);
            (
                theme.color(ColorRole::TextPrimary),
                theme.color(ColorRole::TextSecondary),
                accent,
                // A translucent selection so the text under it stays readable.
                (accent.r(), accent.g(), accent.b(), 96),
            )
        };

        let model_text = block.plain_text();
        let style = block_style(&block, number);
        let font_size = style.font_size;
        let is_heading = style.is_heading;
        let marker = style.marker;
        let width = holder
            .read()
            .0
            .borrow()
            .as_ref()
            .map(|inner| inner.paragraph.max_width())
            .unwrap_or(0.0);
        self.layouts.set(
            id,
            BlockLayout {
                holder: holder.read().clone(),
                width,
            },
        );
        let caret = (focus() != Focus::Not).then_some(caret).flatten();
        let has_preedit = preedit.is_some();

        let on_mouse_down = {
            let text = model_text.clone();
            let goal = self.goal_column.clone();
            move |event: Event<MouseEventData>| {
                goal.clear();
                let index = input::hit_test(
                    &holder,
                    event.element_location.x,
                    event.element_location.y,
                    &text,
                );

                let mut editor = editor;
                {
                    let mut state = editor.write();
                    state.set_dragging(true);
                    state.place_caret(
                        Point {
                            block_id: id,
                            index,
                        },
                        false,
                    );
                }
                a11y_id.request_focus();
            }
        };

        let on_mouse_move = {
            let text = model_text.clone();
            let goal = self.goal_column.clone();
            move |event: Event<MouseEventData>| {
                let mut editor = editor;
                if !editor.read().dragging() {
                    return;
                }

                goal.clear();
                let index = input::hit_test(
                    &holder,
                    event.element_location.x,
                    event.element_location.y,
                    &text,
                );
                editor.write().place_caret(
                    Point {
                        block_id: id,
                        index,
                    },
                    true,
                );
            }
        };

        let on_global_pointer_up = move |_: Event<PointerEventData>| {
            let mut editor = editor;
            editor.write().set_dragging(false);
        };

        let on_key_down = {
            let layouts = self.layouts.clone();
            let goal = self.goal_column.clone();
            move |event: Event<KeyboardEventData>| {
                event.stop_propagation();
                event.prevent_default();

                let key = event.key.clone();
                let modifiers = event.modifiers;
                let mut editor = editor;
                let holder = holder.read();
                let neighbour = |block: BlockId| {
                    layouts
                        .get(block)
                        .map(|layout| (layout.holder, layout.width))
                };
                let mut state = editor.write();
                input::handle_key(
                    &mut state,
                    &key,
                    modifiers,
                    Some(input::CaretLayout {
                        block: id,
                        width,
                        holder: &holder,
                        neighbour: &neighbour,
                        goal: &goal,
                    }),
                );
            }
        };

        let on_ime_preedit = move |event: Event<ImePreeditEventData>| {
            let text = event.data().text.clone();
            let mut editor = editor;
            editor.write().set_preedit(text);
        };

        let element = rect()
            .horizontal()
            .width(Size::fill())
            .content(Content::Flex)
            .cross_align(Alignment::Start)
            .padding(Gaps::new(2., 0., 2., 0.))
            .maybe_child(marker.map(|marker| {
                rect()
                    .width(Size::px(INDENT_WIDTH))
                    .main_align(Alignment::End)
                    .child(label().color(muted_color).font_size(font_size).text(marker))
            }))
            .child(
                paragraph()
                    .holder(holder.read().clone())
                    .a11y_id(a11y_id)
                    .a11y_focusable(true)
                    .a11y_role(AccessibilityRole::MultilineTextInput)
                    .a11y_alt(model_text.clone())
                    .width(Size::flex(1.))
                    .min_height(Size::px(font_size * 1.4))
                    .font_size(font_size)
                    .color(text_color)
                    .cursor(CursorIcon::Text)
                    .cursor_color(text_color)
                    .highlight_color(highlight_color)
                    .maybe(is_heading, |element| element.font_weight(FontWeight::BOLD))
                    .cursor_index(caret)
                    .highlights(highlights.map(|range| vec![range]))
                    .maybe(has_preedit, |element| {
                        let (offset, composing) = preedit.unwrap();
                        let (before, after) = split_at_grapheme(&model_text, offset);
                        element
                            .span(before.to_string())
                            .span(Span::new(composing).text_decoration(TextDecoration::Underline))
                            .span(after.to_string())
                    })
                    .maybe(!has_preedit, |element| {
                        element.spans_iter(block.runs().iter().map(|run| run_span(run, code_color)))
                    })
                    .on_key_down(on_key_down)
                    .on_ime_preedit(on_ime_preedit)
                    .on_mouse_down(on_mouse_down)
                    .on_mouse_move(on_mouse_move)
                    .on_global_pointer_up(on_global_pointer_up),
            );

        element
    }

    fn render_key(&self) -> DiffKey {
        self.key.clone().or(self.default_key())
    }
}
