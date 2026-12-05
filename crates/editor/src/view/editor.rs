//! The block list: one scrolling element per block.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use freya::prelude::*;

use crate::editing::DocumentEditor;
use crate::input::GoalColumn;
use crate::model::BlockId;
use crate::plugin::Registry;

use super::block::{BlockLayout, BlockView};

/// The block list: one scrolling element per block.
#[derive(PartialEq)]
pub struct Editor {
    editor: State<DocumentEditor>,
    registry: Registry,
    key: DiffKey,
}

impl Editor {
    /// The block list for `editor`, drawing each block with the plugin the
    /// registry holds for its kind.
    pub fn new(editor: State<DocumentEditor>, registry: Registry) -> Self {
        Self {
            editor,
            registry,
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
        let editor = self.editor;
        let layouts = use_hook(BlockLayouts::default);
        let goal = use_hook(GoalColumn::default);
        let plugins = use_hook(|| self.registry.clone());

        let blocks = {
            let state = editor.read();
            state
                .doc()
                .blocks()
                .iter()
                .map(|block| (block.id(), block.kind()))
                .collect::<Vec<_>>()
        };

        ScrollView::new()
            .width(Size::fill())
            .height(Size::flex(1.))
            .child(
                rect()
                    .width(Size::fill())
                    .spacing(2.)
                    .children(blocks.into_iter().map(|(id, kind)| {
                        BlockView::new(
                            id,
                            kind,
                            editor,
                            layouts.clone(),
                            goal.clone(),
                            plugins.clone(),
                        )
                    })),
            )
    }

    fn render_key(&self) -> DiffKey {
        self.key.clone().or(self.default_key())
    }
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
