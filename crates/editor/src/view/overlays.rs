//! The elements the plugins draw over the block list.

use freya::prelude::*;

use crate::editing::Editor;
use crate::plugin::Registry;

/// The overlays the plugins draw, and the anchor they position themselves
/// against.
///
/// The anchor is a zero-height strip at the bottom of the editor, so it gives
/// the overlays a parent to position against without covering the blocks.
#[derive(PartialEq)]
pub struct PluginOverlays {
    editor: State<Editor>,
    registry: Registry,
}

impl PluginOverlays {
    pub fn new(editor: State<Editor>, registry: Registry) -> Self {
        Self { editor, registry }
    }
}

impl Component for PluginOverlays {
    fn render(&self) -> impl IntoElement {
        let theme = use_theme();
        let theme = theme.read();
        let overlays = self.registry.overlays(self.editor, &theme);

        rect()
            .position(Position::new_absolute().bottom(0.))
            .width(Size::fill())
            .height(Size::px(0.))
            .layer(Layer::Overlay)
            .children(overlays)
    }
}
