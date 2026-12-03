//! The editor surface: a toolbar plus one block view per block.
//!
//! The caret, the selection and the keys live in [`crate::document_editor`], one
//! set for the whole document. Each block only renders its own slice of that
//! state: its texts, the caret when it is there, and the highlighted range.

use std::cell::Cell;

use freya::elements::paragraph::ParagraphCursorExt;
use freya::prelude::*;

use crate::document::{
    Block, BlockId, BlockKind, Document, Mark, Run, char_to_utf16, utf16_to_char,
};
use crate::document_editor::{DocumentEditorHandle, Point, use_document_editor};

/// One block: its marker, its styled runs, and the caret or selection inside it.
#[derive(PartialEq)]
struct BlockView {
    id: BlockId,
    editor: DocumentEditorHandle,
    key: DiffKey,
}

impl BlockView {
    fn new(id: BlockId, editor: DocumentEditorHandle) -> Self {
        Self {
            id,
            editor,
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

        let (block, number, caret, highlights, preedit) = editor.with(|state| {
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
            let caret = state.caret_in(id).map(|index| char_to_utf16(&text, index));
            let highlights = state
                .highlight_in(id)
                .map(|(from, to)| (char_to_utf16(&text, from), char_to_utf16(&text, to)));
            let preedit = state
                .preedit_in(id)
                .map(|(index, composing)| (char_to_utf16(&text, index), composing.to_string()));

            (block, number, caret, highlights, preedit)
        });

        use_side_effect(move || {
            let request = editor.with(|state| state.focus_request());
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
        let caret = (focus() != Focus::Not).then_some(caret).flatten();
        let has_preedit = preedit.is_some();

        let on_mouse_down = {
            let text = model_text.clone();
            move |event: Event<MouseEventData>| {
                let index = hit_test(
                    &holder,
                    event.element_location.x,
                    event.element_location.y,
                    &text,
                );

                editor.edit(|state| {
                    state.set_dragging(true);
                    state.place_caret(Point { block: id, index }, false);
                });
                a11y_id.request_focus();
            }
        };

        let on_mouse_move = {
            let text = model_text.clone();
            move |event: Event<MouseEventData>| {
                if !editor.with(|state| state.dragging()) {
                    return;
                }

                let index = hit_test(
                    &holder,
                    event.element_location.x,
                    event.element_location.y,
                    &text,
                );
                editor.edit(|state| state.place_caret(Point { block: id, index }, true));
            }
        };

        let on_global_pointer_up = move |_: Event<PointerEventData>| {
            editor.edit(|state| state.set_dragging(false));
        };

        let on_key_down = move |event: Event<KeyboardEventData>| {
            event.stop_propagation();
            event.prevent_default();

            let key = event.key.clone();
            let modifiers = event.modifiers;
            editor.edit(|state| {
                state.handle_key(&key, modifiers);
            });
        };

        let on_ime_preedit = move |event: Event<ImePreeditEventData>| {
            let text = event.data().text.clone();
            editor.edit(|state| state.set_preedit(text));
        };

        let element = rect()
            .horizontal()
            .width(Size::fill())
            .content(Content::Flex)
            .cross_align(Alignment::Start)
            .padding(Gaps::new(2., 0., 2., 0.))
            .maybe_child(marker.map(|marker| {
                rect()
                    .width(Size::px(28.))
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

/// Turn a click inside the paragraph into a character offset.
fn hit_test(holder: &State<ParagraphHolder>, x: f64, y: f64, text: &str) -> usize {
    let holder = holder.read();
    let holder = holder.0.borrow();
    let Some(inner) = holder.as_ref() else {
        return 0;
    };

    let index = inner
        .paragraph
        .cursor_index_at_point((x * inner.scale_factor, y * inner.scale_factor));

    utf16_to_char(text, index)
}

/// Style one run of text with the marks it carries.
fn run_span(run: &Run, code_color: Color) -> Span<'static> {
    let mut span = Span::new(run.text.clone());
    if run.marks.bold {
        span = span.font_weight(FontWeight::BOLD);
    }
    if run.marks.italic {
        span = span.font_slant(FontSlant::Italic);
    }
    if run.marks.code {
        span = span.color(code_color);
    }
    if run.marks.strikethrough {
        span = span.text_decoration(TextDecoration::LineThrough);
    }
    span
}

/// The app root: a toolbar above the block list.
pub fn editor() -> impl IntoElement {
    let preferred_theme = Platform::get().current_window().preferred_theme;
    let theme = use_init_theme(|| preferred_theme.peek().to_theme());

    use_side_effect(move || {
        let mut theme = theme;
        theme.set(preferred_theme.read().to_theme());
    });

    let editor = use_document_editor(sample_document);

    let (text_color, muted_color) = {
        let theme = theme.read();
        (
            theme.color(ColorRole::TextPrimary),
            theme.color(ColorRole::TextSecondary),
        )
    };

    let (block_ids, marks, active_kind) = editor.with(|state| {
        (
            state
                .doc()
                .blocks()
                .iter()
                .map(Block::id)
                .collect::<Vec<_>>(),
            state.marks_at_selection(),
            state.active_kind(),
        )
    });

    let on_paragraph = move |_: Event<PressEventData>| {
        editor.edit(|state| {
            state.set_kind(BlockKind::Paragraph);
            state.refocus();
        });
    };
    let on_heading_1 = move |_: Event<PressEventData>| {
        editor.edit(|state| {
            state.set_kind(BlockKind::Heading(1));
            state.refocus();
        });
    };
    let on_heading_2 = move |_: Event<PressEventData>| {
        editor.edit(|state| {
            state.set_kind(BlockKind::Heading(2));
            state.refocus();
        });
    };
    let on_heading_3 = move |_: Event<PressEventData>| {
        editor.edit(|state| {
            state.set_kind(BlockKind::Heading(3));
            state.refocus();
        });
    };
    let on_bulleted = move |_: Event<PressEventData>| {
        editor.edit(|state| {
            state.set_kind(BlockKind::Bulleted);
            state.refocus();
        });
    };
    let on_numbered = move |_: Event<PressEventData>| {
        editor.edit(|state| {
            state.set_kind(BlockKind::Numbered);
            state.refocus();
        });
    };
    let on_bold = move |_: Event<PressEventData>| {
        editor.edit(|state| {
            state.toggle_mark(Mark::Bold);
            state.refocus();
        });
    };
    let on_italic = move |_: Event<PressEventData>| {
        editor.edit(|state| {
            state.toggle_mark(Mark::Italic);
            state.refocus();
        });
    };
    let on_code = move |_: Event<PressEventData>| {
        editor.edit(|state| {
            state.toggle_mark(Mark::Code);
            state.refocus();
        });
    };
    let on_strikethrough = move |_: Event<PressEventData>| {
        editor.edit(|state| {
            state.toggle_mark(Mark::Strikethrough);
            state.refocus();
        });
    };

    rect()
        .expanded()
        .background(Color::TRANSPARENT)
        .color(text_color)
        .content(Content::Flex)
        .padding(Gaps::new_all(24.))
        .spacing(12.)
        .child(
            rect()
                .horizontal()
                .width(Size::fill())
                .spacing(6.)
                .child(Button::new().on_press(on_paragraph).child("¶"))
                .child(Button::new().on_press(on_heading_1).child("H1"))
                .child(Button::new().on_press(on_heading_2).child("H2"))
                .child(Button::new().on_press(on_heading_3).child("H3"))
                .child(Button::new().on_press(on_bulleted).child("•"))
                .child(Button::new().on_press(on_numbered).child("1."))
                .child(
                    Button::new().on_press(on_bold).child(
                        label()
                            .font_weight(if marks.bold {
                                FontWeight::BOLD
                            } else {
                                FontWeight::NORMAL
                            })
                            .text("B"),
                    ),
                )
                .child(
                    Button::new().on_press(on_italic).child(
                        label()
                            .font_slant(if marks.italic {
                                FontSlant::Italic
                            } else {
                                FontSlant::Upright
                            })
                            .text("I"),
                    ),
                )
                .child(
                    Button::new().on_press(on_code).child(
                        label()
                            .color(if marks.code { muted_color } else { text_color })
                            .text("</>"),
                    ),
                )
                .child(
                    Button::new().on_press(on_strikethrough).child(
                        label()
                            .text_decoration(if marks.strikethrough {
                                TextDecoration::LineThrough
                            } else {
                                TextDecoration::None
                            })
                            .text("S"),
                    ),
                ),
        )
        .child(
            ScrollView::new()
                .width(Size::fill())
                .height(Size::flex(1.))
                .child(
                    rect()
                        .width(Size::fill())
                        .spacing(2.)
                        .children(block_ids.into_iter().map(|id| BlockView::new(id, editor))),
                ),
        )
        .child(
            label()
                .color(muted_color)
                .font_size(12.)
                .text(hint(active_kind)),
        )
}

fn hint(active_kind: Option<BlockKind>) -> String {
    let kind = match active_kind {
        Some(BlockKind::Paragraph) => "paragraph",
        Some(BlockKind::Heading(1)) => "heading 1",
        Some(BlockKind::Heading(2)) => "heading 2",
        Some(BlockKind::Heading(3)) => "heading 3",
        Some(BlockKind::Heading(_)) => "heading",
        Some(BlockKind::Bulleted) => "bulleted list",
        Some(BlockKind::Numbered) => "numbered list",
        None => "no block",
    };

    format!(
        "{kind} · Shift+arrows select across blocks · Ctrl+B/I/E marks · Ctrl+A all · Enter splits · Backspace at the start merges"
    )
}

fn sample_document() -> Document {
    Document::from_blocks([
        (BlockKind::Heading(1), "Freya WYSIWYG".to_string()),
        (
            BlockKind::Paragraph,
            "A block based editor built with Freya. Every line is its own block, and inline formatting lives on runs inside the block.".to_string(),
        ),
        (BlockKind::Heading(2), "Try it".to_string()),
        (
            BlockKind::Bulleted,
            "Select text across two blocks: press Shift+Down, then Shift+Right".to_string(),
        ),
        (
            BlockKind::Bulleted,
            "Enter splits a block, Backspace at the start merges it back".to_string(),
        ),
        (
            BlockKind::Numbered,
            "Headings and lists are block kinds".to_string(),
        ),
        (
            BlockKind::Numbered,
            "The toolbar acts on the block you edited last".to_string(),
        ),
    ])
}
