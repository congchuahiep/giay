//! The block list: one scrolling element per block.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use freya::prelude::*;

use crate::editing::Editor;
use crate::input::GoalColumn;
use crate::model::BlockId;
use crate::plugin::Registry;

use super::block::{BlockLayout, BlockView};

/// The block list: one scrolling element per block.
#[derive(PartialEq)]
pub struct EditorView {
    editor: State<Editor>,
    registry: Registry,
    layout: LayoutData,
    key: DiffKey,
}

impl EditorView {
    /// The block list for `editor`, drawing each block with the plugin the
    /// registry holds for its kind.
    pub fn new(editor: State<Editor>, registry: Registry) -> Self {
        let layout = LayoutData::default();

        Self { editor, registry, layout, key: DiffKey::None }
    }
}

impl KeyExt for EditorView {
    fn key_mut(&mut self) -> &mut DiffKey {
        &mut self.key
    }
}

impl LayoutExt for EditorView {
    fn layout_mut(&mut self) -> &mut LayoutData {
        &mut self.layout
    }
}

impl ContainerExt for EditorView {}

impl Component for EditorView {
    fn render(&self) -> impl IntoElement {
        let editor = self.editor;
        let layouts = use_hook(BlockLayouts::default);
        let goal = use_hook(GoalColumn::default);
        let plugins = use_hook(|| self.registry.clone());

        let blocks = {
            let state = editor.read();
            state
                .document()
                .blocks()
                .iter()
                .map(|block| (block.id(), block.kind()))
                .collect::<Vec<_>>()
        };

        rect().layout(self.layout.clone()).width(Size::fill()).spacing(2.).children(
            blocks.into_iter().map(|(id, kind)| {
                BlockView::new(id, kind, editor, layouts.clone(), goal.clone(), plugins.clone())
            }),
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
