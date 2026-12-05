//! One block: its marker, its styled runs, and the caret or selection inside it.

use std::cell::Cell;

use freya::prelude::*;

use super::editor::BlockLayouts;
use crate::editing::{DocumentEditor, Point};
use crate::input::{self, GoalColumn};
use crate::model::{Block, BlockId, BlockKind, grapheme_to_utf16};

use super::span::run_span;

/// The width the list marker takes. Only the marker element uses it: vertical
/// movement measures the block instead of assuming this number.
const MARKER_WIDTH: f32 = 28.0;

/// What vertical movement needs from a block: its measured paragraph, and the
/// width the paragraph was laid out with.
#[derive(Clone)]
pub(super) struct BlockLayout {
    /// The paragraph holder (ref) for this block, used for hit testing and layout.
    pub holder: ParagraphHolder,

    /// The width the paragraph was laid out with.
    ///
    /// Vertical movement derives a block's text origin from it: the difference
    /// between two blocks' widths is the difference between where their text
    /// starts, so nothing has to know how wide a list marker is.
    ///
    /// This holds because text is pushed right by taking width away from the
    /// paragraph, the way a marker sibling in a flex row does. A layout that
    /// pushes text with a margin, or places the marker absolutely, would move the
    /// text without changing this width, and vertical movement would drift by
    /// exactly that gap. Change the block layout and this assumption has to be
    /// rechecked.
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
                .unwrap_or_else(|| Block::new(id, BlockKind::Paragraph));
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
            let preedit = state.preedit_in(id).map(|(offset, composing)| {
                (grapheme_to_utf16(&text, offset), composing.to_string())
            });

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
        let font_size = match block.kind() {
            BlockKind::Heading(1) => 30.0,
            BlockKind::Heading(2) => 24.0,
            BlockKind::Heading(3) => 19.0,
            _ => 16.0,
        };
        let is_heading = matches!(block.kind(), BlockKind::Heading(_));
        let marker = match block.kind() {
            BlockKind::Bulleted => Some("•".to_string()),
            BlockKind::Numbered => Some(format!("{number}.")),
            _ => None,
        };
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
                    .width(Size::px(MARKER_WIDTH))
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
                        let (index, composing) = preedit.unwrap();
                        let before: String = model_text.chars().take(index).collect();
                        let after: String = model_text.chars().skip(index).collect();
                        element
                            .span(before)
                            .span(Span::new(composing).text_decoration(TextDecoration::Underline))
                            .span(after)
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
