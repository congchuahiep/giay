# freya-wysiwyg

A small block based WYSIWYG editor built with [Freya](https://docs.rs/freya).

```sh
cargo run -p freya-wysiwyg
```

## How it is put together

The editor keeps one source of truth: the document model in `src/document.rs`.
A document is an ordered list of blocks, and a block owns a list of runs. A run is
a piece of text plus the inline marks that apply to it (bold, italic, code,
strikethrough). The plain text of a block is just the concatenation of its runs,
so the text the text editor edits and the text the view draws are always the same
string.

`src/editor.rs` renders that model. `use_editable` drives one paragraph at a
 time, which is the wrong shape for a block editor: the caret, the selection and
 the keys all belong to the whole document. `src/document_editor.rs` is a hook
 that keeps them there (`use_document_editor`), and each block renders its slice
 of that state — its runs, the caret when it is on that block, and the part of
 the selection that falls inside it. Typing, splits, merges, marks and
 arrow/selection movement are all model operations, so they are unit tested
 without a GUI.

The model never talks to the GUI, so every editing rule has a unit test:
`cargo test -p freya-wysiwyg`.

Freya counts caret and selection offsets in UTF-16 code units while the model
counts characters, so indexes crossing that boundary go through `char_to_utf16`
and `utf16_to_char`.

## What the editor does

| Input | Result |
| --- | --- |
| `Enter` | splits the block at the caret; a heading becomes a paragraph, a list continues |
| `Enter` on an empty heading or list item | turns it back into a paragraph instead of splitting |
| `Backspace` at the start of a block | merges the block into the one above, caret at the join |
| `Backspace` / `Delete` with a selection | deletes the selection, across blocks too |
| `Up` / `Down` | moves the caret into the previous or next block |
| `Shift` + arrows / `Home` / `End` | extends the selection, across blocks |
| Mouse click and drag | places the caret, drags a selection across blocks |
| `Ctrl+B` / `Ctrl+I` / `Ctrl+E` | toggles bold / italic / code over the selection |
| `Ctrl+A` | selects the whole document |
| Toolbar | changes the block kind and toggles marks on the selected blocks |

The theme follows the operating system preference, and the caret and selection
colours come from the active theme so they stay visible on light and dark
backgrounds.

## Input methods

Typing Vietnamese needs two separate things to work, and both needed a fix:

1. **Characters the input method inserts.** UniKey, EVKey and the Windows
   Vietnamese layouts rewrite the word by deleting the old characters and
   inserting new ones through `WM_CHAR` behind a `VK_PACKET` key press. winit
   only names that a `Key::Character` when the text is a single grapheme;
   otherwise the key is `Unidentified` and the characters only exist in
   `KeyEvent::text`. `freya-winit` 0.5.4 only looked at the key, so every
   character inserted this way was dropped: typing a tone mark deleted the vowel
   instead of replacing it. Fixed upstream in
   [#2654](https://github.com/freya-rs/freya/pull/2654); this crate uses `freya`
   from git until a release carries it.
2. **Compositions.** While an input method is composing, `use_document_editor`
   keeps the composing text in its own state and renders it underlined instead of
   inserting it into the document. Because the document never holds a half-typed
   composition, a key handled mid-composition cannot delete the wrong text.

When input misbehaves, run with `FREYA_WYSIWYG_TRACE=1` and reproduce it: every
key, composition update and resulting block text is appended to
`%TEMP%/freya-wysiwyg-trace.log`. Run without the variable in normal use.

## Known limits

- No nested lists, images, tables, code blocks or links yet.
- No undo yet. The editing layer owns every change, so the next step is a
  document level undo stack rather than per-block text editor history.
- Copy, cut and paste are not wired: the clipboard API in Freya 0.6 is async and
  needs a `spawn` per operation.
- `Up` / `Down` keep the character offset, not the visual column, and cross a
  block only when the caret is at the start or end of its block's text.
- No word-level movement (`Ctrl+arrows`), no double-click word selection and no
  auto-scroll while dragging outside the viewport.
- Nothing is persisted, the document lives in memory and starts from a sample.
