//! One block: its text, its caret or selection, and the element its plugin draws.

use std::cell::Cell;

use freya::prelude::*;

use super::editor::BlockLayouts;
use super::span::run_span;
use crate::editing::{DocumentEditor, Point};
use crate::input::{self, GoalColumn};
use crate::model::{Block, BlockId, BlockType, grapheme_to_utf16, split_at_grapheme};
use crate::plugin::{BlockChrome, Registry};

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

/// One block: its text, its caret or selection, and the element its plugin draws.
#[derive(PartialEq)]
pub struct BlockView {
    id: BlockId,
    kind: BlockType,
    editor: State<DocumentEditor>,
    layouts: BlockLayouts,
    goal_column: GoalColumn,
    plugins: Registry,
    key: DiffKey,
}

impl BlockView {
    pub(super) fn new(
        id: BlockId,
        kind: BlockType,
        editor: State<DocumentEditor>,
        layouts: BlockLayouts,
        goal_column: GoalColumn,
        plugins: Registry,
    ) -> Self {
        Self {
            id,
            kind,
            editor,
            layouts,
            goal_column,
            plugins,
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

        let (block, model_text, caret, highlights, preedit) = {
            let state = editor.read();
            let doc = state.doc();
            let block = doc
                .block(id)
                .cloned()
                .unwrap_or_else(|| Block::new(id, self.kind));
            let model_text = block.plain_text();
            let caret = state
                .caret_offset_in(id)
                .map(|offset| grapheme_to_utf16(&model_text, offset));
            let highlights = state.selection_range_in(id).map(|range| {
                (
                    grapheme_to_utf16(&model_text, range.start),
                    grapheme_to_utf16(&model_text, range.end),
                )
            });
            let preedit = state
                .preedit_in(id)
                .map(|(offset, composing)| (offset, composing.to_string()));

            (block, model_text, caret, highlights, preedit)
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
        let code_color = theme.color(ColorRole::SurfacePrimary);
        let text_color = theme.color(ColorRole::TextPrimary);
        // A translucent selection so the text under it stays readable.
        let highlight_color = (code_color.r(), code_color.g(), code_color.b(), 96);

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
            let plugins = self.plugins.clone();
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
                        plugin: Some(&plugins),
                    }),
                );
            }
        };

        let on_ime_preedit = move |event: Event<ImePreeditEventData>| {
            let text = event.data().text.clone();
            let mut editor = editor;
            editor.write().set_preedit(text);
        };

        let text = paragraph()
            .holder(holder.read().clone())
            .a11y_id(a11y_id)
            .a11y_focusable(true)
            .a11y_role(AccessibilityRole::MultilineTextInput)
            .a11y_alt(model_text.clone())
            .width(Size::fill())
            .color(text_color)
            .cursor(CursorIcon::Text)
            .cursor_color(text_color)
            .highlight_color(highlight_color)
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
                element.spans_iter(
                    block
                        .runs()
                        .iter()
                        .map(|run| run_span(&run.text, run.marks, code_color)),
                )
            })
            .on_key_down(on_key_down)
            .on_ime_preedit(on_ime_preedit)
            .on_mouse_down(on_mouse_down)
            .on_mouse_move(on_mouse_move)
            .on_global_pointer_up(on_global_pointer_up);

        let state = editor.read();
        self.plugins.render(BlockChrome {
            block: &block,
            editor: &state,
            theme: &theme,
            text,
        })
    }

    fn render_key(&self) -> DiffKey {
        self.key.clone().or(self.default_key())
    }
}
