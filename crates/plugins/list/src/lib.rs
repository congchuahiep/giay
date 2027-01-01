//! The list block kinds: bullets, numbers and checkboxes.

mod bullet;
mod html;
mod layout;
mod markers;
mod numbered;
mod task;

pub use bullet::{BULLET, Bullet};
pub use markers::ListMarkers;
pub use numbered::{NUMBERED, Numbered};
pub use task::{CHECKED, TASK, Task};

#[cfg(test)]
mod tests {
    use editor::{
        BlockData, BlockPlugin, BlockType, Document, Editor, EditorView, Plugin, Registry,
    };
    use freya::elements::paragraph::Paragraph;
    use freya::prelude::*;
    use freya_testing::prelude::*;
    use theme::{Theme, ThemeMode};

    use crate::{BULLET, Bullet, NUMBERED, Numbered, TASK, Task};

    const TEXT: BlockType = BlockType::new("test_text");

    struct TextBlock;

    impl Plugin for TextBlock {
        fn block_at(&self) -> Option<&dyn BlockPlugin> {
            Some(self)
        }
    }

    impl BlockPlugin for TextBlock {
        fn kind(&self) -> BlockType {
            TEXT
        }
    }

    fn paragraph_area(runner: &TestingRunner, text: &str) -> Area {
        runner
            .find(|node, element| {
                Paragraph::try_downcast(element)
                    .filter(|paragraph| {
                        paragraph.spans.iter().map(|span| span.text.as_ref()).collect::<String>()
                            == text
                    })
                    .map(|_| node.layout().area)
            })
            .unwrap_or_else(|| panic!("paragraph {text}"))
    }

    #[test]
    fn paragraphs_and_list_items_share_one_row_height() {
        let registry = Registry::new(vec![
            Box::new(TextBlock),
            Box::new(Bullet),
            Box::new(Numbered),
            Box::new(Task),
        ]);
        let editor = Editor::new(
            Document::from_blocks([
                BlockData::from_text(TEXT, "paragraph"),
                BlockData::from_text(BULLET, "bullet"),
                BlockData::from_text(NUMBERED, "numbered"),
                BlockData::from_text(TASK, "task"),
            ]),
            registry.schema(TEXT),
        );
        let registry_clone = registry.clone();
        let (mut runner, _) = TestingRunner::new(
            move || {
                let editor = use_consume::<State<Editor>>();
                let registry = registry_clone.clone();
                rect().expanded().child(EditorView::new(editor, registry))
            },
            (360., 300.).into(),
            move |runner| {
                runner.provide_root_context(|| State::create(Theme::new(ThemeMode::Light, &[])));
                runner.provide_root_context(move || State::create(editor.clone()));
            },
            1.,
        );
        for _ in 0..4 {
            runner.sync_and_update();
        }

        let texts = ["paragraph", "bullet", "numbered", "task"];
        let areas: Vec<_> = texts.iter().map(|text| paragraph_area(&runner, text)).collect();
        for area in &areas {
            assert!(
                (area.size.height - 24.).abs() < 1.,
                "paragraph height was {}",
                area.size.height
            );
        }
        for pair in areas.windows(2) {
            let step = pair[1].origin.y - pair[0].origin.y;
            assert!((step - 32.).abs() < 1., "row step was {step}");
        }
    }

    #[test]
    fn task_checkbox_keeps_a_pointer_cursor_inside_the_text_shell() {
        let registry = Registry::new(vec![Box::new(Task)]);
        let editor = Editor::new(
            Document::from_blocks([BlockData::from_text(TASK, "task")]),
            registry.schema(TEXT),
        );
        let (mut runner, _) = TestingRunner::new(
            move || {
                let editor = use_consume::<State<Editor>>();
                let registry = Registry::new(vec![Box::new(Task)]);
                rect().expanded().child(EditorView::new(editor, registry))
            },
            (360., 300.).into(),
            move |runner| {
                runner.provide_root_context(|| State::create(Theme::new(ThemeMode::Light, &[])));
                runner.provide_root_context(move || State::create(editor.clone()));
            },
            1.,
        );
        for _ in 0..4 {
            runner.sync_and_update();
        }
        let task = paragraph_area(&runner, "task");
        let checkbox =
            (f64::from(task.origin.x - 14.), f64::from(task.origin.y + task.size.height / 2.));

        runner.move_cursor_to(checkbox);
        for _ in 0..2 {
            runner.sync_and_update();
        }
        assert_eq!(runner.cursor_icon(), CursorIcon::Pointer);

        runner.move_cursor_to((2., f64::from(task.origin.y + task.size.height / 2.)));
        for _ in 0..2 {
            runner.sync_and_update();
        }
        assert_eq!(runner.cursor_icon(), CursorIcon::Text);
    }
}
