//! A trigger binds a trigger string to the `<trigger>word` query before the
//! caret and tracks whether that query is active. It becomes active only when
//! the block's text changes; moving the caret into an existing trigger does
//! not open it again.

use std::{cell::RefCell, ops::Range, rc::Rc};

use editor::{BlockId, Editor, GraphemeOffset, len_graphemes, slice_graphemes};

/// The `<trigger>word` the caret is inside, and the range it covers.
#[derive(Clone, Debug, PartialEq)]
pub struct QueryAtCaret {
    /// Block the query sits in.
    pub block: BlockId,
    /// Grapheme range covering the trigger string and the typed word.
    pub range: Range<GraphemeOffset>,
    /// Text typed after the trigger string.
    pub text: String,
}

impl QueryAtCaret {
    /// The query before the caret when the caret sits inside `<trigger>word`.
    ///
    /// The trigger counts only at the start of the block or after whitespace.
    /// A block that stores its text as written or has no editable text has no
    /// query at all.
    pub fn at(editor: &Editor, trigger: &str) -> Option<Self> {
        if editor.is_verbatim_at_caret() || editor.is_void_at_caret() {
            return None;
        }

        let caret = editor.caret();
        let index = editor.caret_offset_in(caret.block_id)?;
        let text = editor.block_text(caret.block_id)?;
        let before = slice_graphemes(&text, GraphemeOffset::ZERO..index);
        let at = before.rfind(trigger)?;
        let word = &before[at + trigger.len()..];

        if word.chars().any(char::is_whitespace) {
            return None;
        }
        if at > 0 && !before[..at].chars().next_back().is_some_and(char::is_whitespace) {
            return None;
        }

        let start = GraphemeOffset::new(len_graphemes(&before[..at]));
        Some(Self { block: caret.block_id, range: start..index, text: word.to_string() })
    }
}

/// The active state of one trigger string.
#[derive(Clone)]
pub struct TriggerActivation {
    trigger: String,
    state: Rc<RefCell<TriggerState>>,
}

#[derive(Default)]
struct TriggerState {
    active: Option<QueryAtCaret>,
    last_text: Option<(BlockId, String)>,
}

impl TriggerActivation {
    /// A trigger for `trigger` with no active query.
    pub fn new(trigger: impl Into<String>) -> Self {
        Self { trigger: trigger.into(), state: Rc::new(RefCell::new(TriggerState::default())) }
    }
}

impl TriggerActivation {
    /// The active query when it still matches the caret in `editor`.
    pub fn current(&self, editor: &Editor) -> Option<QueryAtCaret> {
        let query = QueryAtCaret::at(editor, &self.trigger)?;
        let state = self.state.borrow();
        (state.active.as_ref() == Some(&query)).then_some(query)
    }

    /// Clear the active query until the caret block's text changes again.
    pub fn dismiss(&self) {
        self.state.borrow_mut().active = None;
    }

    /// Update the activation from the caret block's text and return the active
    /// query, if any.
    pub fn update(&self, editor: &Editor) -> Option<QueryAtCaret> {
        let caret = editor.caret();
        let block_text = editor.block_text(caret.block_id).unwrap_or_default();
        let edited = {
            let mut state = self.state.borrow_mut();
            let edited = state
                .last_text
                .as_ref()
                .is_some_and(|(block, text)| *block == caret.block_id && *text != block_text);
            state.last_text = Some((caret.block_id, block_text));
            edited
        };
        let detected = QueryAtCaret::at(editor, &self.trigger);
        if edited {
            self.state.borrow_mut().active = detected.clone();
        }

        let mut state = self.state.borrow_mut();
        if detected.is_none() || state.active != detected {
            state.active = None;
            return None;
        }
        detected
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use editor::{BlockData, BlockType, Document, Point, Schema};

    const TEXT: BlockType = BlockType::new("text");

    fn editor(text: &str) -> Editor {
        Editor::new(Document::from_blocks([BlockData::from_text(TEXT, text)]), Schema::new(TEXT))
    }

    #[test]
    fn moving_the_caret_into_an_existing_trigger_does_not_activate_it() {
        let mut state = editor("hi @al");
        let block = state.caret().block_id;
        let trigger = TriggerActivation::new("@");
        assert_eq!(trigger.update(&state), None);

        state.place_caret(
            Point { block_id: block, index: GraphemeOffset::new(len_graphemes("hi @al")) },
            false,
        );

        assert_eq!(trigger.update(&state), None);
        assert_eq!(trigger.current(&state), None);
        assert_eq!(QueryAtCaret::at(&state, "@").map(|query| query.text), Some("al".to_string()));
    }

    #[test]
    fn editing_the_text_activates_and_dismissing_keeps_it_closed() {
        let mut state = editor("");
        let trigger = TriggerActivation::new("@");
        assert_eq!(trigger.update(&state), None);

        state.transaction().insert_text_at_selection("@");
        let query = trigger.update(&state).expect("active trigger");
        assert_eq!(query.text, "");

        trigger.dismiss();
        assert_eq!(trigger.update(&state), None);
        assert_eq!(trigger.current(&state), None);

        state.transaction().insert_text_at_selection("a");
        let query = trigger.update(&state).expect("active trigger after edit");
        assert_eq!(query.text, "a");
    }
}
