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

`src/editor.rs` renders that model. Each block gets its own Freya text editor
(`use_editable`) over its own `paragraph()`, which is what makes it a block editor
rather than one big text area: the caret, the selection and the undo history stay
scoped to a block. Two pieces of glue connect the two sides:

- When the text editor reports new text, `Block::replace_text` diffs it against
the runs and applies the same edit to them, so marks survive typing and deleting.
- When the model changes on its own (a merge, a toolbar action), the block pushes
the model text back into the text editor.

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
| `Up` / `Down` at the start or end of a block | moves the caret into the previous or next block |
| `Ctrl+B` / `Ctrl+I` / `Ctrl+E` | toggles bold / italic / code over the selection |
| Toolbar | changes the block kind and toggles marks on the block you edited last |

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
2. **Compositions.** An input method can also compose (`preedit`), which Freya
   keeps as a slice of the block text. Freya ends a composition by removing its
   slice, so a key handled while it is open can delete the wrong text.
   `commit_preedit` turns the composition into ordinary text before any key is
   handled.

When input misbehaves, run with `FREYA_WYSIWYG_TRACE=1` and reproduce it: every
key, composition update and resulting block text is appended to
`%TEMP%/freya-wysiwyg-trace.log`. Run without the variable in normal use.

## Known limits

- No nested lists, images, tables, code blocks or links yet.
- Undo is per block, because it is Freya's text editor undo; there is no
  document level history.
- Selecting text across two blocks is not supported: each block owns its own
  selection, so a drag stops at the block boundary.
- Arrow keys cross block boundaries only when the caret is at the very start or
  end of the text, not on the first or last wrapped visual line.
- Nothing is persisted, the document lives in memory and starts from a sample.
