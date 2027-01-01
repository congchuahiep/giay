use block_callout::Callout;
use block_code::Code;
use block_divider::Divider;
use block_heading::Heading;
use block_image::{Image, ImageCaption};
use block_list::{Bullet, ListMarkers, Numbered, Task};
use block_paragraph::Paragraph;
use block_quote::Quote;
use block_toc::Toc;
use editor::{Editor, EditorView, Registry};
use editor_devtool::{PerformancePlugin, PerformanceProbe, use_devtool_window};
use freya::{
    prelude::*,
    winit::platform::windows::{BackdropType, WindowExtWindows},
};
use keymap::{HotkeyConfig, use_hotkey_area};
use kubai_icons_freya::{KubaiIconsConfig, use_init_kubai_icons};
use mark::{Markdown, TextMarks};
use mention::{Mention, Person};
use slash_command::SlashCommand;
use theme::ThemeColor;
use theme_palette::use_window_theme;
use toolbar::Toolbar;

mod sample;
mod slash_commands;
mod theme_palette;

fn main() {
    let performance = PerformanceProbe::new();
    launch(
        LaunchConfig::new().with_plugin(PerformancePlugin::new(performance.clone())).with_window({
            let performance = performance.clone();
            WindowConfig::new(move || {
                let registry = registry();
                let editor = sample::editor(&registry);

                App { editor, registry, performance: performance.clone(), key: DiffKey::None }
            })
            .with_title("Giấy")
            .with_transparency(true)
            .with_background(Color::TRANSPARENT)
            .with_window_handle(|window| {
                window.set_system_backdrop(BackdropType::MainWindow);
            })
            .with_size(900., 700.)
        }),
    )
}

/// The window: the toolbar above the block list.
#[derive(PartialEq)]
struct App {
    editor: Editor,
    registry: Registry,
    performance: PerformanceProbe,
    key: DiffKey,
}

impl KeyExt for App {
    fn key_mut(&mut self) -> &mut DiffKey {
        &mut self.key
    }
}

impl Component for App {
    fn render(&self) -> impl IntoElement {
        let theme = use_window_theme();
        let mut icons = use_init_kubai_icons(KubaiIconsConfig::new());

        // The hotkey config is shared by every hotkey area in the window; the
        // global area handles actions that no inner area consumed.
        let _ = use_provide_context(HotkeyConfig::new);
        let global_hotkeys = use_hotkey_area();

        // The editing state is built once, when the window mounts; the toolbar,
        // the block list and the devtool window share it.
        let editor = use_hook(|| State::create_global(self.editor.clone()));
        let _ = use_devtool_window(editor, self.performance.clone(), theme_palette::theme_for);
        let theme = theme.read();
        let text_color = theme.color(ThemeColor::Text);
        let icon_config = KubaiIconsConfig::new().color(text_color).size(18.);
        let icons_changed = *icons.read() != icon_config;
        if icons_changed {
            *icons.write() = icon_config;
        }

        let on_global_key_down = global_hotkeys.on_global_key_down();

        rect()
            .expanded()
            .max_height(Size::Fill)
            .background(Color::TRANSPARENT)
            .color(text_color)
            .on_global_key_down(on_global_key_down)
            .padding(5.)
            .child(
                rect()
                    .background(theme.color(ThemeColor::BgSurface))
                    .rounded()
                    .border(
                        Border::new()
                            .fill(theme.color(ThemeColor::Border))
                            .width(1.)
                            .alignment(BorderAlignment::Outer),
                    )
                    .overflow(Overflow::Clip)
                    .content(Content::Flex)
                    .child(
                        rect()
                            .position(Position::new_absolute().bottom(16.))
                            .layer(Layer::Overlay)
                            .width(Size::fill())
                            .horizontal()
                            .main_align(Alignment::Center)
                            .child(Toolbar::new(editor)),
                    )
                    .child(
                        rect().width(Size::fill()).height(Size::flex(1.)).child(
                            EditorView::new(editor, self.registry.clone())
                                .padding(24.)
                                .margin(Gaps::new(0., 0., 88., 0.)),
                        ),
                    ),
            )
    }
}

/// The plugins the editor runs with.
fn registry() -> Registry {
    Registry::new(vec![
        Box::new(Paragraph),
        Box::new(Heading::new().with_kinds_convertible_to_heading([
            block_paragraph::KIND,
            block_list::BULLET,
            block_list::NUMBERED,
            block_list::TASK,
        ])),
        Box::new(ListMarkers::new().with_kinds_convertible_to_list([block_paragraph::KIND])),
        Box::new(Quote::new().with_kinds_convertible_to_quote([block_paragraph::KIND])),
        Box::new(Toc),
        Box::new(Callout::new()),
        Box::new(Bullet),
        Box::new(Numbered),
        Box::new(Task),
        Box::new(Code::new().with_kinds_convertible_to_code([block_paragraph::KIND])),
        Box::new(Divider::new().with_kinds_convertible_to_divider([block_paragraph::KIND])),
        Box::new(Image::new()),
        Box::new(ImageCaption),
        Box::new(Mention::new(people())),
        Box::new(SlashCommand::new().with_items(slash_commands::items())),
        Box::new(TextMarks),
        Box::new(Markdown),
    ])
}

/// The people the demo can mention.
fn people() -> Vec<Person> {
    vec![
        Person { id: "u_alice".to_string(), name: "Alice".to_string() },
        Person { id: "u_bao".to_string(), name: "Bảo".to_string() },
        Person { id: "u_chi".to_string(), name: "Chi".to_string() },
        Person { id: "u_dung".to_string(), name: "Dũng".to_string() },
    ]
}
