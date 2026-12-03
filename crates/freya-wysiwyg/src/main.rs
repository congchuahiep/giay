mod document;
mod document_editor;
mod editor;

use freya::{
    prelude::*,
    winit::platform::windows::{BackdropType, WindowExtWindows},
};

fn main() {
    launch(
        LaunchConfig::new().with_window(
            WindowConfig::new(editor::editor)
                .with_title("Freya WYSIWYG")
                .with_transparency(true)
                .with_background(Color::TRANSPARENT)
                .with_window_handle(|window| {
                    window.set_system_backdrop(BackdropType::MainWindow);
                })
                .with_size(900., 700.),
        ),
    )
}
