//! Desktop shell: opens one window and mounts the editor on a sample document.

use gpui::{App, AppContext, Bounds, QuitMode, WindowBounds, WindowOptions, px, size};

use wysiwyg_editor::{Block, Document, Editor};

fn main() {
    gpui_platform::application()
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run(run);
}

fn run(cx: &mut App) {
    let document = sample_document();
    let bounds = Bounds::centered(None, size(px(960.0), px(760.0)), cx);
    cx.open_window(
        WindowOptions::default().window_bounds(WindowBounds::Windowed(bounds)),
        move |window, cx| {
            let editor = cx.new(|cx| Editor::new(document, cx));
            let focus = editor.read(cx).focus_handle();
            window.focus(&focus, cx);
            editor
        },
    )
    .unwrap();
    cx.activate(true);
}

/// The content this demo opens with. Keeping it here means the editor crate has
/// no built-in document and the app decides what to load.
fn sample_document() -> Document {
    Document {
        blocks: vec![
            Block::heading(1, "GPUI WYSIWYG"),
            Block::paragraph("Milestone 2: block model với paragraph, heading và list."),
            Block::bullet("Enter để tách block, Backspace để gộp block."),
            Block::bullet("Gõ `# `, `## `, `- ` hoặc `1. ` ở đầu paragraph để đổi kiểu."),
            Block::ordered("Bôi đen nhiều block rồi thử Ctrl+B / Ctrl+I / Ctrl+U."),
            Block::ordered("Click hoặc kéo chuột để đặt caret và selection."),
            Block::paragraph("Đây là block cuối. Thử xóa hết để xem placeholder."),
        ],
    }
}
