//! The app root: a toolbar above the block list.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use freya::prelude::*;

use crate::editing::DocumentEditor;
use crate::input::GoalColumn;
use crate::model::{Block, BlockId, BlockKind, Mark};

use super::block::{BlockLayout, BlockView};

/// The app root: a toolbar above the block list.
#[derive(PartialEq)]
pub struct Editor {
    editor: DocumentEditor,
    key: DiffKey,
}

impl Editor {
    /// The view receives the editor, not the document: everything the document
    /// needs doing goes through `DocumentEditor`, which owns it.
    pub fn new(editor: DocumentEditor) -> Self {
        Self {
            editor,
            key: DiffKey::None,
        }
    }
}

impl KeyExt for Editor {
    fn key_mut(&mut self) -> &mut DiffKey {
        &mut self.key
    }
}

impl Component for Editor {
    fn render(&self) -> impl IntoElement {
        let preferred_theme = Platform::get().current_window().preferred_theme;
        let theme = use_init_theme(|| preferred_theme.peek().to_theme());

        use_side_effect(move || {
            let mut theme = theme;
            theme.set(preferred_theme.read().to_theme());
        });

        // The editing state is built once, when the component mounts; the
        // component keeps its own copy so renders stay cheap.
        let editor = use_state(|| self.editor.clone());
        let layouts = use_hook(BlockLayouts::default);
        let goal = use_hook(GoalColumn::default);

        let (text_color, muted_color) = {
            let theme = theme.read();
            (
                theme.color(ColorRole::TextPrimary),
                theme.color(ColorRole::TextSecondary),
            )
        };

        let (block_ids, marks, active_kind) = {
            let state = editor.read();
            (
                state
                    .doc()
                    .blocks()
                    .iter()
                    .map(Block::id)
                    .collect::<Vec<_>>(),
                state.marks_at_selection(),
                state.block_kind_at_caret(),
            )
        };

        let on_paragraph = move |_: Event<PressEventData>| {
            let mut editor = editor;
            let mut state = editor.write();
            state.set_block_kind_at_selection(BlockKind::Paragraph);
            state.refocus();
        };
        let on_heading_1 = move |_: Event<PressEventData>| {
            let mut editor = editor;
            let mut state = editor.write();
            state.set_block_kind_at_selection(BlockKind::Heading(1));
            state.refocus();
        };
        let on_heading_2 = move |_: Event<PressEventData>| {
            let mut editor = editor;
            let mut state = editor.write();
            state.set_block_kind_at_selection(BlockKind::Heading(2));
            state.refocus();
        };
        let on_heading_3 = move |_: Event<PressEventData>| {
            let mut editor = editor;
            let mut state = editor.write();
            state.set_block_kind_at_selection(BlockKind::Heading(3));
            state.refocus();
        };
        let on_bulleted = move |_: Event<PressEventData>| {
            let mut editor = editor;
            let mut state = editor.write();
            state.set_block_kind_at_selection(BlockKind::Bulleted);
            state.refocus();
        };
        let on_numbered = move |_: Event<PressEventData>| {
            let mut editor = editor;
            let mut state = editor.write();
            state.set_block_kind_at_selection(BlockKind::Numbered);
            state.refocus();
        };
        let on_bold = move |_: Event<PressEventData>| {
            let mut editor = editor;
            let mut state = editor.write();
            state.toggle_mark_at_selection(Mark::Bold);
            state.refocus();
        };
        let on_italic = move |_: Event<PressEventData>| {
            let mut editor = editor;
            let mut state = editor.write();
            state.toggle_mark_at_selection(Mark::Italic);
            state.refocus();
        };
        let on_code = move |_: Event<PressEventData>| {
            let mut editor = editor;
            let mut state = editor.write();
            state.toggle_mark_at_selection(Mark::Code);
            state.refocus();
        };
        let on_strikethrough = move |_: Event<PressEventData>| {
            let mut editor = editor;
            let mut state = editor.write();
            state.toggle_mark_at_selection(Mark::Strikethrough);
            state.refocus();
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
                        rect().width(Size::fill()).spacing(2.).children(
                            block_ids.into_iter().map(|id| {
                                BlockView::new(id, editor, layouts.clone(), goal.clone())
                            }),
                        ),
                    ),
            )
            .child(
                label()
                    .color(muted_color)
                    .font_size(12.)
                    .text(hint(active_kind)),
            )
    }

    fn render_key(&self) -> DiffKey {
        self.key.clone().or(self.default_key())
    }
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

/// Every block's layout, keyed by block.
#[derive(Clone, Default)]
pub(super) struct BlockLayouts(Rc<RefCell<HashMap<BlockId, BlockLayout>>>);

impl BlockLayouts {
    pub(super) fn get(&self, id: BlockId) -> Option<BlockLayout> {
        self.0.borrow().get(&id).cloned()
    }

    pub(super) fn set(&self, id: BlockId, layout: BlockLayout) {
        self.0.borrow_mut().insert(id, layout);
    }
}

impl PartialEq for BlockLayouts {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}
