//! A themed card container for devtool sections.

use freya::{prelude::*, torin::prelude::Length};

/// A bordered panel with a title row, optional meta text, and body children.
#[derive(PartialEq)]
pub(crate) struct Card {
    title: String,
    meta: Option<String>,
    layout: LayoutData,
    children: Vec<Element>,
    key: DiffKey,
}

impl Card {
    /// A card titled `title` with no meta text or children.
    pub(crate) fn new(title: impl Into<String>) -> Self {
        let mut layout = LayoutData::default();
        layout.layout.width = Size::fill();
        layout.layout.direction = Direction::Vertical;
        layout.layout.spacing = Length::new(4.);
        layout.layout.padding = Gaps::new_all(8.);
        Self { title: title.into(), meta: None, layout, children: Vec::new(), key: DiffKey::None }
    }

    /// Returns a copy with `meta` in the muted right side of the title row.
    pub(crate) fn with_meta(mut self, meta: impl Into<String>) -> Self {
        self.meta = Some(meta.into());
        self
    }
}

impl ChildrenExt for Card {
    fn children_mut(&mut self) -> &mut Vec<Element> {
        &mut self.children
    }
}

impl ContainerExt for Card {}

impl ContainerWithContentExt for Card {}

impl KeyExt for Card {
    fn key_mut(&mut self) -> &mut DiffKey {
        &mut self.key
    }
}

impl LayoutExt for Card {
    fn layout_mut(&mut self) -> &mut LayoutData {
        &mut self.layout
    }
}

impl Component for Card {
    fn render(&self) -> impl IntoElement {
        let theme = use_theme();
        let (surface, border, text, muted) = {
            let theme = theme.read();
            (
                theme.color(ColorRole::SurfaceSecondary),
                theme.color(ColorRole::Border),
                theme.color(ColorRole::TextPrimary),
                theme.color(ColorRole::TextSecondary),
            )
        };

        rect()
            .layout(self.layout.clone())
            .corner_radius(8.)
            .background(surface)
            .border(Border::new().fill(border).width(1.).alignment(BorderAlignment::Outer))
            .color(text)
            .child(
                rect()
                    .horizontal()
                    .width(Size::fill())
                    .content(Content::Flex)
                    .spacing(8.)
                    .child(
                        label()
                            .width(Size::flex(1.))
                            .font_size(14.)
                            .font_weight(FontWeight::BOLD)
                            .text(self.title.clone()),
                    )
                    .maybe_child(
                        self.meta.as_ref().map(|meta| label().color(muted).text(meta.clone())),
                    ),
            )
            .children(self.children.clone())
            .into_element()
    }

    fn render_key(&self) -> DiffKey {
        self.key.clone().or(self.default_key())
    }
}

#[cfg(test)]
mod tests {
    use freya_testing::prelude::*;

    use super::*;

    fn card_app() -> impl IntoElement {
        use_init_theme(|| theme::theme_for(PreferredTheme::Light));

        rect().expanded().child(
            Card::new("Title")
                .width(Size::px(140.))
                .height(Size::px(90.))
                .position(Position::new_absolute().left(10.).top(20.))
                .padding(Gaps::new_all(4.))
                .child(label().text("Body")),
        )
    }

    #[test]
    fn layout_methods_override_defaults() {
        let mut runner = launch_test(card_app);
        runner.sync_and_update();

        let area = runner
            .find(|node, element| {
                Rect::try_downcast(element)?;
                let area = node.layout().area;
                ((area.size.width - 140.).abs() < 0.01
                    && (area.size.height - 90.).abs() < 0.01
                    && (area.origin.x - 10.).abs() < 0.01
                    && (area.origin.y - 20.).abs() < 0.01)
                    .then_some(area)
            })
            .expect("card area");

        assert_eq!(area.size.width, 140.);
        assert_eq!(area.size.height, 90.);
    }
}
