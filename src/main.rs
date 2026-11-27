mod editor;
mod model;
mod text_element;
mod theme;

use gpui::{App, AppContext, Bounds, QuitMode, WindowBounds, WindowOptions, px, size};

use crate::editor::Editor;

fn main() {
    gpui_platform::application()
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run(run);
}

fn run(cx: &mut App) {
    let bounds = Bounds::centered(None, size(px(960.0), px(760.0)), cx);
    cx.open_window(
        WindowOptions::default().window_bounds(WindowBounds::Windowed(bounds)),
        |window, cx| {
            let editor = cx.new(Editor::new);
            let focus = editor.read(cx).focus_handle();
            window.focus(&focus, cx);
            editor
        },
    )
    .unwrap();
    cx.activate(true);
}
