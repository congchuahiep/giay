//! A document level editing hook.
//!
//! Freya's `use_editable` drives one `paragraph()`: its caret, its selection and
//! the keys it handles all belong to a single block. A block editor needs the
//! opposite, one caret and one selection over the whole document, so this hook
//! keeps that state next to the document model and hands the view the pieces it
//! needs to render it.

use freya::prelude::*;

use crate::document::{Block, BlockId, BlockKind, Document, Mark, Marks};

/// A position in the document: a block and a character offset inside it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Point {
    pub block: BlockId,
    pub index: usize,
}

/// Where a selection starts (`anchor`) and where the caret is (`focus`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Selection {
    pub anchor: Point,
    pub focus: Point,
}

impl Selection {
    fn caret(point: Point) -> Self {
        Self {
            anchor: point,
            focus: point,
        }
    }

    pub fn collapsed(self) -> bool {
        self.anchor == self.focus
    }
}

/// One step of caret movement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Motion {
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
}

/// The document, the caret and the selection, edited as one unit.
#[derive(Clone, PartialEq)]
pub struct DocumentEditor {
    doc: Document,
    selection: Selection,
    preedit: Option<(Point, String)>,
    dragging: bool,
    focus_request: Option<(BlockId, u64)>,
    seq: u64,
}

impl DocumentEditor {
    fn new(doc: Document) -> Self {
        let first = doc
            .blocks()
            .first()
            .map(Block::id)
            .expect("a document needs at least one block");

        Self {
            doc,
            selection: Selection::caret(Point {
                block: first,
                index: 0,
            }),
            preedit: None,
            dragging: false,
            focus_request: None,
            seq: 0,
        }
    }

    pub fn doc(&self) -> &Document {
        &self.doc
    }

    pub fn caret(&self) -> Point {
        self.selection.focus
    }

    pub fn dragging(&self) -> bool {
        self.dragging
    }

    pub fn focus_request(&self) -> Option<(BlockId, u64)> {
        self.focus_request
    }

    /// Caret position inside `block`, when the caret is there and nothing is
    /// selected.
    pub fn caret_in(&self, block: BlockId) -> Option<usize> {
        match self.selection {
            Selection { .. } if !self.selection.collapsed() => None,
            selection if selection.focus.block == block => Some(selection.focus.index),
            _ => None,
        }
    }

    /// The part of the selection that falls inside `block`.
    pub fn highlight_in(&self, block: BlockId) -> Option<(usize, usize)> {
        if self.selection.collapsed() {
            return None;
        }

        let (start, end) = self.ordered();
        let index = self.doc.index_of(block)?;
        if index < self.doc.index_of(start.block)? || index > self.doc.index_of(end.block)? {
            return None;
        }

        let length = self.doc.block(block)?.len_chars();
        let from = if block == start.block { start.index } else { 0 };
        let to = if block == end.block {
            end.index
        } else {
            length
        };

        (from < to).then_some((from, to))
    }

    /// The composition an input method is showing, when it belongs to `block`.
    pub fn preedit_in(&self, block: BlockId) -> Option<(usize, &str)> {
        self.preedit.as_ref().and_then(|(point, text)| {
            (point.block == block).then_some((point.index, text.as_str()))
        })
    }

    /// Marks shared by the whole selection, for the toolbar buttons.
    pub fn marks_at_selection(&self) -> Marks {
        let (start, end) = self.ordered();
        if start == end {
            return Marks::default();
        }

        let ids = self.block_ids_between(start.block, end.block);
        ids.into_iter()
            .filter_map(|id| {
                let block = self.doc.block(id)?;
                let (from, to) = self.local_range(id, start, end)?;
                Some(block.common_marks(from..to))
            })
            .reduce(Marks::intersect)
            .unwrap_or_default()
    }

    pub fn active_kind(&self) -> Option<BlockKind> {
        self.doc.block(self.caret().block).map(Block::kind)
    }

    /// Change the kind of every block the selection touches.
    pub fn set_kind(&mut self, kind: BlockKind) {
        for id in self.block_ids_between(self.ordered().0.block, self.ordered().1.block) {
            self.doc.set_kind(id, kind);
        }
    }

    pub fn set_dragging(&mut self, dragging: bool) {
        self.dragging = dragging;
    }

    pub fn set_preedit(&mut self, text: String) {
        self.preedit = if text.is_empty() {
            None
        } else {
            Some((self.selection.focus, text))
        };
    }

    /// Ask for keyboard focus back on the caret block, after a toolbar press.
    pub fn refocus(&mut self) {
        let block = self.selection.focus.block;
        self.request_focus(block);
    }

    /// Put the caret at `point`. Extending keeps the other end of the selection.
    pub fn place_caret(&mut self, point: Point, extend: bool) {
        let point = self.clamped(point);
        if extend {
            self.selection.focus = point;
        } else {
            self.selection = Selection::caret(point);
        }
        self.preedit = None;
    }

    /// Move the caret one step, optionally extending the selection.
    pub fn move_caret(&mut self, motion: Motion, extend: bool) {
        if let Some(target) = self.target_for(motion) {
            self.place_caret(target, extend);
        }
    }

    pub fn select_all(&mut self) {
        let Some(first) = self.doc.blocks().first() else {
            return;
        };
        let Some(last) = self.doc.blocks().last() else {
            return;
        };

        self.selection = Selection {
            anchor: Point {
                block: first.id(),
                index: 0,
            },
            focus: Point {
                block: last.id(),
                index: last.len_chars(),
            },
        };
    }

    /// Insert text at the caret, replacing the selection.
    pub fn insert_text(&mut self, text: &str) {
        self.delete_selection();

        let caret = self.selection.focus;
        let Some(block) = self.doc.block_mut(caret.block) else {
            return;
        };
        block.insert_text(caret.index, text);

        self.selection = Selection::caret(Point {
            block: caret.block,
            index: caret.index + text.chars().count(),
        });
        self.preedit = None;
    }

    /// Split the caret block, or leave the heading or list the caret is in when
    /// the block is empty.
    pub fn insert_newline(&mut self) {
        self.delete_selection();

        let caret = self.selection.focus;
        let Some(block) = self.doc.block(caret.block) else {
            return;
        };

        if block.is_empty() && block.kind() != BlockKind::Paragraph {
            self.doc.set_kind(caret.block, BlockKind::Paragraph);
            return;
        }

        if let Some(created) = self.doc.split(caret.block, caret.index) {
            self.selection = Selection::caret(Point {
                block: created,
                index: 0,
            });
            self.request_focus(created);
        }
    }

    /// Delete the selection, or the character before the caret, or merge the
    /// caret block into the one above it.
    pub fn delete_backward(&mut self) {
        if self.delete_selection() {
            return;
        }

        let caret = self.selection.focus;
        if caret.index > 0 {
            if let Some(block) = self.doc.block_mut(caret.block) {
                block.remove_range(caret.index - 1..caret.index);
            }
            self.selection = Selection::caret(Point {
                block: caret.block,
                index: caret.index - 1,
            });
            return;
        }

        if let Some((previous, index)) = self.doc.merge_with_previous(caret.block) {
            self.selection = Selection::caret(Point {
                block: previous,
                index,
            });
            self.request_focus(previous);
        }
    }

    /// Delete the selection, or the character after the caret, or merge the next
    /// block into this one.
    pub fn delete_forward(&mut self) {
        if self.delete_selection() {
            return;
        }

        let caret = self.selection.focus;
        let Some(block) = self.doc.block(caret.block) else {
            return;
        };
        let length = block.len_chars();

        if caret.index < length {
            if let Some(block) = self.doc.block_mut(caret.block) {
                block.remove_range(caret.index..caret.index + 1);
            }
            return;
        }

        if let Some(next) = self.doc.next_id(caret.block) {
            self.doc.delete_range((caret.block, length), (next, 0));
        }
    }

    /// Toggle a mark over the selection.
    pub fn toggle_mark(&mut self, mark: Mark) {
        let (start, end) = self.ordered();
        if start == end {
            return;
        }

        for id in self.block_ids_between(start.block, end.block) {
            let Some((from, to)) = self.local_range(id, start, end) else {
                continue;
            };
            if let Some(block) = self.doc.block_mut(id) {
                block.toggle_mark(from..to, mark);
            }
        }
    }

    /// Handle one key press. Returns whether the editor used it.
    pub fn handle_key(&mut self, key: &Key, modifiers: Modifiers) -> bool {
        let shift = modifiers.contains(Modifiers::SHIFT);
        let command = modifiers.contains(Modifiers::CONTROL) || modifiers.contains(Modifiers::META);

        match key {
            Key::Named(NamedKey::Enter) if !shift => self.insert_newline(),
            Key::Named(NamedKey::Backspace) => self.delete_backward(),
            Key::Named(NamedKey::Delete) => self.delete_forward(),
            Key::Named(NamedKey::ArrowLeft) => self.move_caret(Motion::Left, shift),
            Key::Named(NamedKey::ArrowRight) => self.move_caret(Motion::Right, shift),
            Key::Named(NamedKey::ArrowUp) => self.move_caret(Motion::Up, shift),
            Key::Named(NamedKey::ArrowDown) => self.move_caret(Motion::Down, shift),
            Key::Named(NamedKey::Home) => self.move_caret(Motion::Home, shift),
            Key::Named(NamedKey::End) => self.move_caret(Motion::End, shift),
            Key::Named(NamedKey::Escape) => self.selection = Selection::caret(self.selection.focus),
            Key::Character(character) if command => {
                return self.handle_command(character);
            }
            Key::Character(character) => self.insert_text(character),
            _ => return false,
        }

        true
    }

    fn handle_command(&mut self, character: &str) -> bool {
        match character.to_ascii_lowercase().as_str() {
            "a" => self.select_all(),
            "b" => self.toggle_mark(Mark::Bold),
            "i" => self.toggle_mark(Mark::Italic),
            "e" => self.toggle_mark(Mark::Code),
            _ => return false,
        }

        true
    }

    /// Remove the selected text, if any.
    fn delete_selection(&mut self) -> bool {
        if self.selection.collapsed() {
            return false;
        }

        let (start, end) = self.ordered();
        let Some((block, index)) = self
            .doc
            .delete_range((start.block, start.index), (end.block, end.index))
        else {
            return false;
        };

        self.selection = Selection::caret(Point { block, index });
        true
    }

    fn ordered(&self) -> (Point, Point) {
        let (start, end) = self.doc.sorted(
            (self.selection.anchor.block, self.selection.anchor.index),
            (self.selection.focus.block, self.selection.focus.index),
        );

        (
            Point {
                block: start.0,
                index: start.1,
            },
            Point {
                block: end.0,
                index: end.1,
            },
        )
    }

    fn block_ids_between(&self, start: BlockId, end: BlockId) -> Vec<BlockId> {
        let (Some(start_index), Some(end_index)) =
            (self.doc.index_of(start), self.doc.index_of(end))
        else {
            return Vec::new();
        };

        self.doc.blocks()[start_index..=end_index]
            .iter()
            .map(Block::id)
            .collect()
    }

    fn local_range(&self, block: BlockId, start: Point, end: Point) -> Option<(usize, usize)> {
        let length = self.doc.block(block)?.len_chars();
        let from = if block == start.block { start.index } else { 0 };
        let to = if block == end.block {
            end.index
        } else {
            length
        };
        (from < to).then_some((from, to))
    }

    fn target_for(&self, motion: Motion) -> Option<Point> {
        let caret = self.selection.focus;
        let length = self.doc.block(caret.block)?.len_chars();
        let index_in = |block: BlockId| {
            self.doc
                .block(block)
                .map(|block| caret.index.min(block.len_chars()))
                .unwrap_or(0)
        };

        match motion {
            Motion::Left if caret.index > 0 => Some(Point {
                block: caret.block,
                index: caret.index - 1,
            }),
            Motion::Left => self.doc.previous_id(caret.block).map(|block| Point {
                block,
                index: self.doc.block(block).map(Block::len_chars).unwrap_or(0),
            }),
            Motion::Right if caret.index < length => Some(Point {
                block: caret.block,
                index: caret.index + 1,
            }),
            Motion::Right => self
                .doc
                .next_id(caret.block)
                .map(|block| Point { block, index: 0 }),
            Motion::Up => self.doc.previous_id(caret.block).map(|block| Point {
                block,
                index: index_in(block),
            }),
            Motion::Down => self.doc.next_id(caret.block).map(|block| Point {
                block,
                index: index_in(block),
            }),
            Motion::Home => Some(Point {
                block: caret.block,
                index: 0,
            }),
            Motion::End => Some(Point {
                block: caret.block,
                index: length,
            }),
        }
    }

    fn clamped(&self, point: Point) -> Point {
        let index = self
            .doc
            .block(point.block)
            .map(|block| point.index.min(block.len_chars()))
            .unwrap_or(0);

        Point {
            block: point.block,
            index,
        }
    }

    fn request_focus(&mut self, block: BlockId) {
        self.seq += 1;
        self.focus_request = Some((block, self.seq));
    }
}

/// Shared handle to a [`DocumentEditor`].
#[derive(Clone, Copy, PartialEq)]
pub struct DocumentEditorHandle {
    state: State<DocumentEditor>,
}

impl DocumentEditorHandle {
    /// Read the editor, subscribing the caller to its changes.
    pub fn with<R>(&self, read: impl FnOnce(&DocumentEditor) -> R) -> R {
        read(&self.state.read())
    }

    /// Change the editor from an event handler.
    pub fn edit(&self, change: impl FnOnce(&mut DocumentEditor)) {
        let mut state = self.state;
        change(&mut state.write());
    }
}

/// Create the document, caret and selection state of a block editor.
pub fn use_document_editor(init: impl FnOnce() -> Document) -> DocumentEditorHandle {
    let state = use_state(move || DocumentEditor::new(init()));

    DocumentEditorHandle { state }
}
#[cfg(test)]
mod tests {
    use super::*;

    fn editor(blocks: &[(BlockKind, &str)]) -> DocumentEditor {
        DocumentEditor::new(Document::from_blocks(
            blocks.iter().map(|(kind, text)| (*kind, text.to_string())),
        ))
    }

    fn ids(editor: &DocumentEditor) -> Vec<BlockId> {
        editor.doc().blocks().iter().map(Block::id).collect()
    }

    fn text_of(editor: &DocumentEditor, id: BlockId) -> String {
        editor.doc().block(id).unwrap().plain_text()
    }

    #[test]
    fn typing_lands_at_the_caret_and_moves_it() {
        let mut editor = editor(&[(BlockKind::Paragraph, "hello")]);
        let id = ids(&editor)[0];
        editor.place_caret(
            Point {
                block: id,
                index: 2,
            },
            false,
        );

        editor.insert_text("XY");

        assert_eq!(text_of(&editor, id), "heXYllo");
        assert_eq!(
            editor.caret(),
            Point {
                block: id,
                index: 4
            }
        );
    }

    #[test]
    fn shift_down_extends_the_selection_into_the_next_block() {
        let mut editor = editor(&[(BlockKind::Paragraph, "one"), (BlockKind::Paragraph, "two")]);
        let ids = ids(&editor);
        editor.place_caret(
            Point {
                block: ids[0],
                index: 1,
            },
            false,
        );

        editor.move_caret(Motion::Down, true);

        assert_eq!(editor.highlight_in(ids[0]), Some((1, 3)));
        assert_eq!(editor.highlight_in(ids[1]), Some((0, 1)));
    }

    #[test]
    fn backspace_at_the_start_merges_into_the_block_above() {
        let mut editor = editor(&[(BlockKind::Paragraph, "one"), (BlockKind::Paragraph, "two")]);
        let ids = ids(&editor);
        editor.place_caret(
            Point {
                block: ids[1],
                index: 0,
            },
            false,
        );

        editor.delete_backward();

        assert_eq!(editor.doc().blocks().len(), 1);
        assert_eq!(text_of(&editor, ids[0]), "onetwo");
        assert_eq!(
            editor.caret(),
            Point {
                block: ids[0],
                index: 3
            }
        );
    }

    #[test]
    fn deleting_a_selection_across_blocks_removes_it() {
        let mut editor = editor(&[
            (BlockKind::Paragraph, "one"),
            (BlockKind::Paragraph, "two"),
            (BlockKind::Paragraph, "three"),
        ]);
        let ids = ids(&editor);
        editor.place_caret(
            Point {
                block: ids[0],
                index: 1,
            },
            false,
        );
        editor.place_caret(
            Point {
                block: ids[2],
                index: 2,
            },
            true,
        );

        editor.delete_backward();

        assert_eq!(editor.doc().blocks().len(), 1);
        assert_eq!(text_of(&editor, ids[0]), "oree");
        assert_eq!(editor.caret().index, 1);
    }

    #[test]
    fn enter_splits_the_block_and_asks_for_focus() {
        let mut editor = editor(&[(BlockKind::Heading(2), "hello")]);
        let id = ids(&editor)[0];
        editor.place_caret(
            Point {
                block: id,
                index: 2,
            },
            false,
        );

        editor.insert_newline();

        let ids = ids(&editor);
        assert_eq!(ids.len(), 2);
        assert_eq!(text_of(&editor, ids[0]), "he");
        assert_eq!(text_of(&editor, ids[1]), "llo");
        assert_eq!(
            editor.doc().block(ids[1]).unwrap().kind(),
            BlockKind::Paragraph
        );
        assert_eq!(
            editor.caret(),
            Point {
                block: ids[1],
                index: 0
            }
        );
        assert!(editor.focus_request().is_some());
    }

    #[test]
    fn enter_on_an_empty_list_item_leaves_the_list() {
        let mut editor = editor(&[(BlockKind::Bulleted, "")]);
        let id = ids(&editor)[0];

        editor.insert_newline();

        assert_eq!(editor.doc().blocks().len(), 1);
        assert_eq!(editor.doc().block(id).unwrap().kind(), BlockKind::Paragraph);
    }

    #[test]
    fn a_mark_only_covers_the_selection() {
        let mut editor = editor(&[(BlockKind::Paragraph, "abcdef")]);
        let id = ids(&editor)[0];
        editor.place_caret(
            Point {
                block: id,
                index: 2,
            },
            false,
        );
        editor.place_caret(
            Point {
                block: id,
                index: 4,
            },
            true,
        );

        editor.toggle_mark(Mark::Bold);

        let runs = editor.doc().block(id).unwrap().runs();
        assert_eq!(runs.len(), 3);
        assert_eq!(runs[0].text, "ab");
        assert!(runs[1].marks.bold);
        assert_eq!(runs[1].text, "cd");
        assert_eq!(runs[2].text, "ef");
    }

    #[test]
    fn typing_replaces_the_selection() {
        let mut editor = editor(&[(BlockKind::Paragraph, "hello world")]);
        let id = ids(&editor)[0];
        editor.place_caret(
            Point {
                block: id,
                index: 6,
            },
            false,
        );
        editor.place_caret(
            Point {
                block: id,
                index: 11,
            },
            true,
        );

        editor.insert_text("there");

        assert_eq!(text_of(&editor, id), "hello there");
    }
}
