//! The editor surface: a toolbar plus one editable view per block.
//!
//! Freya drives one `paragraph()` at a time, which matches the block model: every
//! block owns its own editable text, and this module keeps those texts and the
//! document in step. The document is the source of truth; the text editors are
//! views of it.

use std::cell::Cell;

use freya::prelude::*;
use freya::text_edit::{
    EditableConfig, EditableEvent, EditorLine, RopeEditor, TextEditor, UseEditable, use_editable,
};

use crate::document::{
    Block, BlockId, BlockKind, Document, Mark, Marks, Run, char_to_utf16, utf16_to_char,
};

/// Where the caret should be placed, and in which block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct CaretRequest {
    block: BlockId,
    /// Caret position, in characters.
    caret: usize,
    /// Makes every request distinct, so asking for the same caret twice still
    /// takes effect (for example when the toolbar takes focus away and back).
    seq: u64,
}

/// The block the toolbar acts on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ActiveBlock {
    block: BlockId,
    /// Caret position, in characters.
    caret: usize,
    /// Selection range, in characters. `(caret, caret)` when nothing is selected.
    selection: (usize, usize),
}

/// The editing session: the document plus where the caret should go next.
#[derive(Clone, PartialEq)]
struct EditorState {
    doc: Document,
    caret: Option<CaretRequest>,
    active: Option<ActiveBlock>,
    seq: u64,
}

impl EditorState {
    fn new(doc: Document) -> Self {
        let active = doc.blocks().first().map(|block| ActiveBlock {
            block: block.id(),
            caret: 0,
            selection: (0, 0),
        });

        Self {
            doc,
            caret: None,
            active,
            seq: 0,
        }
    }

    fn set_text(&mut self, id: BlockId, text: &str) {
        if let Some(block) = self.doc.block_mut(id) {
            block.replace_text(text);
        }
    }

    fn activate(&mut self, block: BlockId, caret: usize, selection: (usize, usize)) {
        self.active = Some(ActiveBlock {
            block,
            caret,
            selection,
        });
    }

    fn request_caret(&mut self, block: BlockId, caret: usize) {
        self.seq += 1;
        self.caret = Some(CaretRequest {
            block,
            caret,
            seq: self.seq,
        });
    }

    /// Put the caret back in the block the toolbar just acted on.
    fn refocus_active(&mut self) {
        if let Some(active) = self.active {
            self.request_caret(active.block, active.caret);
        }
    }

    /// Split a block at a character offset, or leave the list or heading the
    /// caret was in when the block is empty.
    fn split(&mut self, id: BlockId, at: usize) {
        let Some(block) = self.doc.block(id) else {
            return;
        };

        if block.is_empty() && block.kind() != BlockKind::Paragraph {
            self.doc.set_kind(id, BlockKind::Paragraph);
            self.request_caret(id, 0);
            return;
        }

        if let Some(created) = self.doc.split(id, at) {
            self.request_caret(created, 0);
        }
    }

    fn merge_with_previous(&mut self, id: BlockId) {
        if let Some((previous, caret)) = self.doc.merge_with_previous(id) {
            self.request_caret(previous, caret);
        }
    }

    fn focus_previous(&mut self, id: BlockId) {
        let Some(previous) = self.doc.previous_id(id) else {
            return;
        };
        let caret = self.doc.block(previous).map(Block::len_chars).unwrap_or(0);
        self.request_caret(previous, caret);
    }

    fn focus_next(&mut self, id: BlockId) {
        let Some(next) = self.doc.next_id(id) else {
            return;
        };
        self.request_caret(next, 0);
    }

    fn set_kind(&mut self, kind: BlockKind) {
        let Some(active) = self.active else {
            return;
        };
        self.doc.set_kind(active.block, kind);
    }

    fn toggle_mark(&mut self, mark: Mark) {
        let Some(active) = self.active else {
            return;
        };
        let Some(block) = self.doc.block_mut(active.block) else {
            return;
        };
        block.toggle_mark(active.selection.0..active.selection.1, mark);
    }

    /// Marks shared by the whole selection of the active block, so the toolbar
    /// can show which formats are on.
    fn marks_at_active(&self) -> Marks {
        let Some(active) = self.active else {
            return Marks::default();
        };
        self.doc
            .block(active.block)
            .map(|block| block.common_marks(active.selection.0..active.selection.1))
            .unwrap_or_default()
    }

    fn active_kind(&self) -> Option<BlockKind> {
        let active = self.active?;
        self.doc.block(active.block).map(Block::kind)
    }
}

/// Mutate the session state from an event handler.
///
/// `State::write` needs a mutable binding, and event handlers are shared
/// closures, so the copy is made locally instead of mutating a captured value.
fn update(state: State<EditorState>, apply: impl FnOnce(&mut EditorState)) {
    let mut state = state;
    apply(&mut state.write());
}

/// Copy what the block's text editor now holds back into the document.
fn sync_block(state: State<EditorState>, id: BlockId, editable: UseEditable) {
    let (text, caret, selection) = {
        let editor = editable.editor().read();
        let text = editor.committed_text();
        let caret = utf16_to_char(&text, editor.cursor_pos());
        let selection = editor
            .get_selection()
            .map(|(from, to)| (utf16_to_char(&text, from), utf16_to_char(&text, to)))
            .unwrap_or((caret, caret));
        (text, caret, selection)
    };

    update(state, |editor_state| {
        editor_state.set_text(id, &text);
        editor_state.activate(id, caret, selection);
    });

    trace(format!("sync text={text:?} caret={caret}"));
}

/// Turn the IME's in-progress composition into ordinary text.
///
/// Freya tracks a composition as a slice of the text. Any key the IME lets
/// through while that slice exists edits the text the slice still points at:
/// a Backspace removes the composed characters but leaves the slice behind, and
/// ending the composition then deletes whatever has moved into its place. That
/// is how a Vietnamese tone mark ends up removing the character before it, so
/// the composition is committed before the key is handled.
fn commit_preedit(editor: &mut RopeEditor) {
    if !editor.has_preedit() {
        return;
    }

    let (_, preedit, _) = editor.preedit_text_segments();
    editor.clear_preedit();
    if preedit.is_empty() {
        return;
    }

    let length = preedit.encode_utf16().count();
    let start = editor.cursor_pos();
    editor.insert(&preedit, start);
    editor.move_cursor_to(start + length);
}

/// Append a line to `%TEMP%/freya-wysiwyg-trace.log` when `FREYA_WYSIWYG_TRACE`
/// is set, so an input method problem can be diagnosed from a real session.
fn trace(message: String) {
    if std::env::var_os("FREYA_WYSIWYG_TRACE").is_none() {
        return;
    }

    use std::io::Write;

    let path = std::env::temp_dir().join("freya-wysiwyg-trace.log");
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let _ = writeln!(file, "{message}");
    }
}

/// One block: its marker, its styled runs, and the editable text over them.
#[derive(PartialEq)]
struct BlockView {
    id: BlockId,
    state: State<EditorState>,
    key: DiffKey,
}

impl BlockView {
    fn new(id: BlockId, state: State<EditorState>) -> Self {
        Self {
            id,
            state,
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
        let state = self.state;
        let id = self.id;

        let theme = use_theme();
        let a11y_id = use_a11y();
        let focus = use_focus(a11y_id);
        let holder = use_state(ParagraphHolder::default);
        let is_dragging = use_state(|| false);
        let applied_caret = use_hook(|| Cell::new(0u64));

        let (block, number) = {
            let snapshot = state.read();
            let block = snapshot
                .doc
                .block(id)
                .cloned()
                .unwrap_or_else(|| Block::new(id, BlockKind::Paragraph));
            let number = snapshot
                .doc
                .index_of(id)
                .map(|index| snapshot.doc.ordered_number(index))
                .unwrap_or(1);
            (block, number)
        };

        let mut editable = use_editable(|| block.plain_text(), EditableConfig::new);

        // The model owns the text, so push it back into the editor whenever they
        // disagree. This also covers edits the editor cannot see, like a block
        // being merged into the one above it.
        let model_text = block.plain_text();
        if model_text != editable.editor().read().committed_text() {
            let mut editor = editable.editor_mut().write();
            editor.clear_preedit();
            editor.set(&model_text);
            editor.clear_selection();
        }

        use_side_effect(move || {
            let Some(request) = state.read().caret else {
                return;
            };
            if request.block != id || applied_caret.get() == request.seq {
                return;
            }
            applied_caret.set(request.seq);

            let text = state
                .read()
                .doc
                .block(id)
                .map(Block::plain_text)
                .unwrap_or_default();

            let mut editable = editable;
            let mut editor = editable.editor_mut().write();
            editor.clear_selection();
            editor.move_cursor_to(char_to_utf16(&text, request.caret));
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

        let on_focus_press = move |event: Event<FocusPressEventData>| {
            event.stop_propagation();
            event.prevent_default();

            let mut editable = editable;
            editable.process_event(EditableEvent::Down {
                location: event.element_location(),
                editor_line: EditorLine::SingleParagraph,
                holder: &holder.read(),
            });

            let mut is_dragging = is_dragging;
            is_dragging.set(true);
            a11y_id.request_focus();
            sync_block(state, id, editable);
        };

        let on_mouse_move = move |event: Event<MouseEventData>| {
            if !a11y_id.is_focused() || !*is_dragging.read() {
                return;
            }

            let mut editable = editable;
            editable.process_event(EditableEvent::Move {
                location: event.element_location,
                editor_line: EditorLine::SingleParagraph,
                holder: &holder.read(),
            });
            sync_block(state, id, editable);
        };

        let on_global_pointer_up = move |_: Event<PointerEventData>| {
            let mut editable = editable;
            editable.process_event(EditableEvent::Release);

            let mut is_dragging = is_dragging;
            is_dragging.set(false);
            sync_block(state, id, editable);
        };

        let on_key_up = move |event: Event<KeyboardEventData>| {
            let mut editable = editable;
            editable.process_event(EditableEvent::KeyUp { key: &event.key });
        };

        let on_ime_preedit = move |event: Event<ImePreeditEventData>| {
            let mut editable = editable;
            let mut editor = editable.editor_mut().write();
            if event.data().text.is_empty() {
                editor.clear_preedit();
            } else {
                editor.set_preedit(&event.data().text);
            }
            trace(format!(
                "ime.preedit {:?} text={:?} caret={}",
                event.data().text,
                editor.rope().to_string(),
                editor.cursor_pos()
            ));
        };

        let on_key_down = move |event: Event<KeyboardEventData>| {
            event.stop_propagation();
            event.prevent_default();

            let mut editable = editable;
            let key = event.key.clone();
            let modifiers = event.modifiers;
            let command =
                modifiers.contains(Modifiers::CONTROL) || modifiers.contains(Modifiers::META);

            // The IME may let keys through while it is composing. Every one of
            // them edits text the composition still points at, so turn the
            // composition into normal text before handling the key.
            if editable.editor().peek().has_preedit() {
                {
                    let mut editor = editable.editor_mut().write();
                    commit_preedit(&mut editor);
                }
                sync_block(state, id, editable);
            }

            trace(format!(
                "key {:?} mods={:?} text={:?} caret={}",
                key,
                modifiers,
                editable.editor().peek().rope().to_string(),
                editable.editor().peek().cursor_pos()
            ));

            if command {
                if let Key::Character(character) = &key {
                    let mark = match character.to_ascii_lowercase().as_str() {
                        "b" => Some(Mark::Bold),
                        "i" => Some(Mark::Italic),
                        "e" => Some(Mark::Code),
                        _ => None,
                    };
                    if let Some(mark) = mark {
                        update(state, |editor_state| editor_state.toggle_mark(mark));
                        return;
                    }
                }
            }

            match &key {
                Key::Named(NamedKey::Enter) if !modifiers.contains(Modifiers::SHIFT) => {
                    let caret = {
                        let mut editor = editable.editor_mut().write();
                        if let Some((from, to)) = editor.get_selection() {
                            editor.remove(from..to);
                            editor.clear_selection();
                            editor.move_cursor_to(from);
                        }
                        editor.cursor_pos()
                    };
                    let text = editable.editor().read().committed_text();
                    let caret = utf16_to_char(&text, caret);

                    update(state, |editor_state| {
                        editor_state.set_text(id, &text);
                        editor_state.split(id, caret);
                    });
                    return;
                }
                Key::Named(NamedKey::Backspace) => {
                    let (at_start, selected) = {
                        let editor = editable.editor().read();
                        (editor.cursor_pos() == 0, editor.has_any_selection())
                    };
                    if at_start && !selected {
                        update(state, |editor_state| editor_state.merge_with_previous(id));
                        return;
                    }
                }
                Key::Named(NamedKey::ArrowUp) => {
                    let (at_start, selected) = {
                        let editor = editable.editor().read();
                        (editor.cursor_pos() == 0, editor.has_any_selection())
                    };
                    if at_start && !selected {
                        update(state, |editor_state| editor_state.focus_previous(id));
                        return;
                    }
                }
                Key::Named(NamedKey::ArrowDown) => {
                    let (at_end, selected) = {
                        let editor = editable.editor().read();
                        (
                            editor.cursor_pos() == editor.len_utf16_cu(),
                            editor.has_any_selection(),
                        )
                    };
                    if at_end && !selected {
                        update(state, |editor_state| editor_state.focus_next(id));
                        return;
                    }
                }
                _ => {}
            }

            editable.process_event(EditableEvent::KeyDown {
                key: &key,
                modifiers,
                editor_line: Some(EditorLine::SingleParagraph),
                holder: Some(&holder.read()),
            });
            sync_block(state, id, editable);
        };

        let (cursor_index, highlights) = if focus() != Focus::Not {
            let editor = editable.editor().read();
            (
                Some(editor.cursor_pos()),
                editor
                    .get_visible_selection(EditorLine::SingleParagraph)
                    .map(|selection| vec![selection]),
            )
        } else {
            (None, None)
        };

        let preedit = {
            let editor = editable.editor().read();
            editor.has_preedit().then(|| editor.preedit_text_segments())
        };
        let has_preedit = preedit.is_some();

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
                    .maybe(is_heading, |element| element.font_weight(FontWeight::BOLD))
                    .cursor_index(cursor_index)
                    // The caret follows the theme, so it stays visible on light
                    // and dark backgrounds alike.
                    .cursor_color(text_color)
                    .highlight_color(highlight_color)
                    .highlights(highlights)
                    .maybe(has_preedit, |element| {
                        let (before, composing, after) = preedit.unwrap();
                        element
                            .span(before)
                            .span(Span::new(composing).text_decoration(TextDecoration::Underline))
                            .span(after)
                    })
                    .maybe(!has_preedit, |element| {
                        element.spans_iter(block.runs().iter().map(|run| run_span(run, code_color)))
                    })
                    .on_key_down(on_key_down)
                    .on_key_up(on_key_up)
                    .on_ime_preedit(on_ime_preedit)
                    .on_focus_press(on_focus_press)
                    .on_mouse_move(on_mouse_move)
                    .on_global_pointer_up(on_global_pointer_up),
            );

        element
    }

    fn render_key(&self) -> DiffKey {
        self.key.clone().or(self.default_key())
    }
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

    let state = use_state(|| EditorState::new(sample_document()));

    let (text_color, muted_color) = {
        let theme = theme.read();
        (
            theme.color(ColorRole::TextPrimary),
            theme.color(ColorRole::TextSecondary),
        )
    };

    let (block_ids, marks, active_kind) = {
        let snapshot = state.read();
        (
            snapshot
                .doc
                .blocks()
                .iter()
                .map(Block::id)
                .collect::<Vec<_>>(),
            snapshot.marks_at_active(),
            snapshot.active_kind(),
        )
    };

    let on_paragraph = move |_: Event<PressEventData>| {
        update(state, |editor_state| {
            editor_state.set_kind(BlockKind::Paragraph)
        });
        update(state, EditorState::refocus_active);
    };
    let on_heading_1 = move |_: Event<PressEventData>| {
        update(state, |editor_state| {
            editor_state.set_kind(BlockKind::Heading(1))
        });
        update(state, EditorState::refocus_active);
    };
    let on_heading_2 = move |_: Event<PressEventData>| {
        update(state, |editor_state| {
            editor_state.set_kind(BlockKind::Heading(2))
        });
        update(state, EditorState::refocus_active);
    };
    let on_heading_3 = move |_: Event<PressEventData>| {
        update(state, |editor_state| {
            editor_state.set_kind(BlockKind::Heading(3))
        });
        update(state, EditorState::refocus_active);
    };
    let on_bulleted = move |_: Event<PressEventData>| {
        update(state, |editor_state| {
            editor_state.set_kind(BlockKind::Bulleted)
        });
        update(state, EditorState::refocus_active);
    };
    let on_numbered = move |_: Event<PressEventData>| {
        update(state, |editor_state| {
            editor_state.set_kind(BlockKind::Numbered)
        });
        update(state, EditorState::refocus_active);
    };
    let on_bold = move |_: Event<PressEventData>| {
        update(state, |editor_state| editor_state.toggle_mark(Mark::Bold));
        update(state, EditorState::refocus_active);
    };
    let on_italic = move |_: Event<PressEventData>| {
        update(state, |editor_state| editor_state.toggle_mark(Mark::Italic));
        update(state, EditorState::refocus_active);
    };
    let on_code = move |_: Event<PressEventData>| {
        update(state, |editor_state| editor_state.toggle_mark(Mark::Code));
        update(state, EditorState::refocus_active);
    };
    let on_strikethrough = move |_: Event<PressEventData>| {
        update(state, |editor_state| {
            editor_state.toggle_mark(Mark::Strikethrough)
        });
        update(state, EditorState::refocus_active);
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
                        .children(block_ids.into_iter().map(|id| BlockView::new(id, state))),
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
        "{kind} · Ctrl+B bold · Ctrl+I italic · Ctrl+E code · Enter splits · Backspace at the start merges"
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
            "Select text, then press Ctrl+B, Ctrl+I or Ctrl+E".to_string(),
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

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use freya::text_edit::{EditorHistory, TextSelection};

    use super::*;

    fn editor(text: &str) -> RopeEditor {
        RopeEditor::new(
            text.to_string(),
            TextSelection::new_cursor(text.chars().count()),
            4,
            EditorHistory::new(Duration::from_millis(10)),
        )
    }

    fn press(editor: &mut RopeEditor, key: Key) {
        editor.process_key(
            &key,
            &Modifiers::default(),
            Some(EditorLine::SingleParagraph),
            None,
            true,
            true,
            true,
        );
    }

    #[test]
    fn committing_a_composition_keeps_its_text() {
        let mut editor = editor("vie");
        editor.set_preedit("ê");

        commit_preedit(&mut editor);

        assert!(!editor.has_preedit());
        assert_eq!(editor.rope().to_string(), "vieê");
        assert_eq!(editor.cursor_pos(), 4);
    }

    #[test]
    fn leaving_a_composition_open_loses_the_next_character() {
        // Documents the Freya behaviour the editor works around: once a
        // Backspace lands inside a composition, ending the composition deletes
        // whatever moved into the composition's slot.
        let mut editor = editor("vie");
        editor.set_preedit("ê");
        press(&mut editor, Key::Named(NamedKey::Backspace));
        press(&mut editor, Key::Character("ệ".to_string()));
        let before_commit = editor.rope().to_string();

        editor.clear_preedit();

        assert_eq!(before_commit, "vieệ");
        assert_eq!(editor.rope().to_string(), "vie");
    }

    #[test]
    fn committing_first_keeps_the_character_the_ime_committed() {
        let mut editor = editor("vie");
        editor.set_preedit("ê");
        commit_preedit(&mut editor);

        press(&mut editor, Key::Named(NamedKey::Backspace));
        press(&mut editor, Key::Character("ệ".to_string()));

        assert_eq!(editor.rope().to_string(), "vieệ");
    }
}
