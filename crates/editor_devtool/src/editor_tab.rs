//! The editor state tab of the devtool window.

use editor::Editor;
use freya::prelude::*;

use crate::{json_viewer::JsonViewer, ui::Card};

/// The tab showing the editor state and document JSON.
#[derive(PartialEq)]
pub(super) struct EditorTab {
    editor: State<Editor>,
    key: DiffKey,
}

impl EditorTab {
    /// The editor state tab observing `editor`.
    pub(super) fn new(editor: State<Editor>) -> Self {
        Self { editor, key: DiffKey::None }
    }
}

impl KeyExt for EditorTab {
    fn key_mut(&mut self) -> &mut DiffKey {
        &mut self.key
    }
}

impl Component for EditorTab {
    fn render(&self) -> impl IntoElement {
        let (start_text, end_text, focus_text, preedit_text) = {
            let state = self.editor.read();
            let (start, end) = state.get_selection_points();
            let caret = state.caret();
            let start_text = format!("start: {} @ {}", start.block_id.get(), start.index.get());
            let end_text = format!("end: {} @ {}", end.block_id.get(), end.index.get());
            let focus_text = match state.focus_request() {
                Some((block, seq)) => format!("{} (seq {seq})", block.get()),
                None => "None".to_string(),
            };
            let preedit_text = match state.preedit_in(caret.block_id) {
                Some((offset, text)) => format!("offset {}: {text:?}", offset.get()),
                None => "None".to_string(),
            };

            (start_text, end_text, focus_text, preedit_text)
        };

        rect()
            .width(Size::fill())
            .height(Size::flex(1.))
            .vertical()
            .spacing(10.)
            .child(
                Card::new("Selection")
                    .child(label().width(Size::fill()).text(start_text))
                    .child(label().width(Size::fill()).text(end_text)),
            )
            .child(Card::new("Focus request").child(label().width(Size::fill()).text(focus_text)))
            .child(
                Card::new("Preedit (IME composition)")
                    .child(label().width(Size::fill()).text(preedit_text)),
            )
            .child(
                Card::new("Document JSON").height(Size::flex(1.)).child(
                    rect()
                        .width(Size::fill())
                        .height(Size::flex(1.))
                        .child(JsonViewer::new(self.editor)),
                ),
            )
    }

    fn render_key(&self) -> DiffKey {
        self.key.clone().or(self.default_key())
    }
}
