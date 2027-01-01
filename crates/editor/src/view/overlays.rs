//! The elements the plugins draw over the block list.

use freya::prelude::*;
use theme::use_theme;

use crate::editing::Editor;
use crate::plugin::{CaretSelection, Registry};

/// The overlays the plugins draw over the block list.
///
/// The element is a zero-height strip at the bottom of the editor, so it gives
/// the overlays a parent without covering the blocks. Each overlay positions
/// itself with `Position::new_global`, against the geometry it is given.
#[derive(PartialEq)]
pub struct PluginOverlays {
    editor: State<Editor>,
    registry: Registry,
    geometry: CaretSelection,
}

impl PluginOverlays {
    pub fn new(editor: State<Editor>, registry: Registry, geometry: CaretSelection) -> Self {
        Self { editor, registry, geometry }
    }
}

impl Component for PluginOverlays {
    fn render(&self) -> impl IntoElement {
        let theme = use_theme();
        let theme = theme.read();
        let revision = self.geometry.revision();
        let _revision = revision.read();
        let overlays = self.registry.overlays(self.editor, &theme, &self.geometry);

        rect()
            .position(Position::new_absolute().bottom(0.))
            .width(Size::fill())
            .height(Size::px(0.))
            .layer(Layer::Overlay)
            .children(overlays)
    }
}
