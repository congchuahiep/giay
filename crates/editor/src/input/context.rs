//! The contracts input receives from the view and plugin layers.

use freya::prelude::*;

use crate::editing::{Editor, Transaction};
use crate::layout::{GoalColumn, Neighbour};
use crate::model::BlockId;

/// What a block kind does with a key before the default table sees it.
pub(crate) trait KeyPlugin {
    /// Whether the plugin handled the key. `false` lets the key reach the default table.
    fn on_key(&self, editor: &mut Editor, key: &Key, modifiers: Modifiers) -> bool;
}

/// What a plugin does with typed text after the character was inserted.
pub(crate) trait TextPlugin {
    /// Whether the plugin handled `text` typed into the caret block.
    fn on_text(&self, editor: &mut Editor, text: &str) -> bool;
}

/// Where the caret is, as far as the layout dependent keys need to know.
pub(crate) struct CaretInputContext<'a> {
    pub block: BlockId,
    pub paragraph_area: Option<Area>,
    pub holder: &'a ParagraphHolder,
    pub neighbour: &'a Neighbour<'a>,
    pub goal: &'a GoalColumn,
    pub plugin: Option<&'a dyn KeyPlugin>,
    pub text_plugin: Option<&'a dyn TextPlugin>,
}

/// The clipboard a key handler writes to and reads from.
pub(crate) trait ClipboardHost {
    fn copy(&self, editor: &Editor);
    fn cut(&self, tx: &mut Transaction<'_>);
    fn paste(&self);
}
