//! The app root: a toolbar above the block list.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use freya::prelude::*;

use crate::editing::DocumentEditor;
use crate::input::GoalColumn;
use crate::model::{Block, BlockAttrs, BlockId, BlockType, HEADING_LEVEL, LIST_ORDERED, Mark};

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

        let block_buttons = [
            ("¶", BlockType::paragraph(), BlockAttrs::default()),
            ("H1", BlockType::heading(), heading_attrs(1)),
            ("H2", BlockType::heading(), heading_attrs(2)),
            ("H3", BlockType::heading(), heading_attrs(3)),
            ("•", BlockType::list(), BlockAttrs::default()),
            (
                "1.",
                BlockType::list(),
                BlockAttrs::default().with_flag(LIST_ORDERED, true),
            ),
        ];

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
                    .children(block_buttons.into_iter().map(|(text, kind, attrs)| {
                        let mut editor = editor;
                        Button::new()
                            .on_press(move |_: Event<PressEventData>| {
                                let mut state = editor.write();
                                state.set_block_kind_at_selection(kind, attrs.clone());
                                state.refocus();
                            })
                            .child(text)
                    }))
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

fn hint(active_kind: Option<BlockType>) -> String {
    let kind = active_kind.map(BlockType::name).unwrap_or("no block");

    format!(
        "{kind} · Shift+arrows select across blocks · Ctrl+B/I/E marks · Ctrl+A all · Enter splits · Backspace at the start merges"
    )
}

/// The attributes a heading of `level` carries.
fn heading_attrs(level: i64) -> BlockAttrs {
    BlockAttrs::default().with_number(HEADING_LEVEL, level)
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
