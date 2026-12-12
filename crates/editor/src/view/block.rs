//! One block: its text, its caret or selection, and the element its plugin draws.

use std::cell::Cell;

use freya::clipboard::{Clipboard, DataFormat, DataValue, TransferData};
use freya::elements::paragraph::Paragraph;
use freya::prelude::*;

use super::editor::BlockLayouts;
use super::span::run_span;
use crate::editing::{Editor, Point};
use crate::input::{self, GoalColumn};
use crate::model::{
    Block, BlockId, BlockType, GraphemeOffset, Inline, InlineAtom, grapheme_to_utf16,
    len_graphemes, split_at_grapheme,
};
use crate::plugin::{BlockParts, Registry};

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
    editor: State<Editor>,
    layouts: BlockLayouts,
    goal_column: GoalColumn,
    plugins: Registry,
    key: DiffKey,
}

impl BlockView {
    pub(super) fn new(
        id: BlockId,
        kind: BlockType,
        editor: State<Editor>,
        layouts: BlockLayouts,
        goal_column: GoalColumn,
        plugins: Registry,
    ) -> Self {
        Self { id, kind, editor, layouts, goal_column, plugins, key: DiffKey::None }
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

        let (block, model_text, alt_text, caret, highlights, preedit) = {
            let state = editor.read();
            let doc = state.document();
            let block = doc.block(id).cloned().unwrap_or_else(|| Block::new(id, self.kind));
            let model_text = block.text();
            let alt_text = block.text_plain();
            let caret =
                state.caret_offset_at(id).map(|offset| grapheme_to_utf16(&model_text, offset));
            let highlights = state.selection_range_at(id).map(|range| {
                (
                    grapheme_to_utf16(&model_text, range.start),
                    grapheme_to_utf16(&model_text, range.end),
                )
            });
            let preedit =
                state.preedit_at(id).map(|(offset, composing)| (offset, composing.to_string()));

            (block, model_text, alt_text, caret, highlights, preedit)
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
        let text_color = theme.color(ColorRole::TextPrimary);

        let width = holder
            .read()
            .0
            .borrow()
            .as_ref()
            .map(|inner| inner.paragraph.max_width())
            .unwrap_or(0.0);
        self.layouts.set(id, BlockLayout { holder: holder.read().clone(), width });
        let caret = (focus() != Focus::Not).then_some(caret).flatten();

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
                    state.place_caret_at(Point { block_id: id, index }, false);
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
                editor.write().place_caret_at(Point { block_id: id, index }, true);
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
            let clipboard = ViewClipboard { editor, plugins: plugins.clone() };
            move |event: Event<KeyboardEventData>| {
                event.stop_propagation();
                event.prevent_default();

                let key = event.key.clone();
                let modifiers = event.modifiers;
                let mut editor = editor;

                let holder = holder.read();
                let neighbour =
                    |block: BlockId| layouts.get(block).map(|layout| (layout.holder, layout.width));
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
                    &clipboard,
                );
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
            .cursor_color(text_color)
            .highlight_color(theme.color(ColorRole::TextHighlight))
            .cursor_index(caret)
            .highlights(highlights.map(|range| vec![range]));

        let has_atoms = block.inlines().iter().any(|inline| matches!(inline, Inline::Atom(_)));
        let plugin_spans = if has_atoms { None } else { self.plugins.spans(&block, &theme) };

        text = match (preedit.as_ref(), plugin_spans) {
            (None, Some(spans)) => text.spans_iter(spans.into_iter()),
            _ => fill(block.inlines(), text, &theme, &self.plugins, preedit.as_ref()),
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
                    self.layouts.clone(),
                    self.goal_column.clone(),
                    self.plugins.clone(),
                ))
            })
            .collect::<Vec<Element>>();

        self.plugins.render(BlockParts {
            block: &block,
            state: editor,
            theme: &theme,
            text,
            children,
        })
    }

    fn render_key(&self) -> DiffKey {
        // A v7 id starts with a timestamp, so the diff key takes the random
        // half.
        self.key.clone().or(DiffKey::U64(self.id.get().as_u64_pair().1))
    }
}

/// Add the block's content to `paragraph`: one span per text run, one child per
/// atom, and the composition where the input method is showing it.
fn fill(
    inlines: &[Inline],
    mut paragraph: Paragraph,
    theme: &Theme,
    plugins: &Registry,
    preedit: Option<&(GraphemeOffset, String)>,
) -> Paragraph {
    let code_color = theme.color(ColorRole::SurfacePrimary);
    let atom_background = theme.color(ColorRole::SurfaceSecondary);
    let atom_color = theme.color(ColorRole::TextPrimary);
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
                            .span(run_span(before, inline.marks, code_color))
                            .span(composing_span(composing))
                            .span(run_span(after, inline.marks, code_color));
                        pending = None;
                    }
                    _ => {
                        paragraph = paragraph.span(run_span(&inline.text, inline.marks, code_color))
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

    fn cut(&self, editor: &mut Editor) {
        let data = self.plugins.copy(editor);
        editor.delete_selection();
        self.write(data);
    }

    fn paste(&self) {
        let plugins = self.plugins.clone();
        let mut editor = self.editor;

        spawn_global(async move {
            if let Ok(DataValue::Text(html)) = Clipboard::get(DataFormat::Html).await {
                let mut state = editor.write();
                plugins.paste(&mut state, &html);
                return;
            }
            if let Ok(text) = Clipboard::get_text().await {
                let mut state = editor.write();
                plugins.paste_plain(&mut state, &text);
            }
        });
    }
}
