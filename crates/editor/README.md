# editor

A small block based WYSIWYG editor built with [Freya](https://docs.rs/freya).
This crate is the library; the demo window lives in `crates/app`, the formatting
toolbar in `crates/toolbar`, and one crate per plugin in `crates/plugins`.

```sh
cargo run -p app
```

## How it is put together

Five layers, and the dependencies only point one way:

- `model`: what the text is. A document is an ordered list of blocks, a block
owns a list of inlines, and an inline is either an `InlineText` (a piece of text
plus the marks that apply to it) or an `InlineAtom` (content with no characters
of its own, such as a mention, which still takes exactly one grapheme offset). A
block also carries a kind, a name such as `paragraph`, `heading` or `list`,
and the attributes that kind reads, such as a heading's level. Every edit goes
through the block, which keeps the invariant that two neighbouring runs never
carry the same marks.
- `editing`: what the user means. `Editor` owns the document, one
selection, the input method composition and the schema, and turns keys into
commands that compose the model primitives.
- `input`: how input becomes a command. The key map lives here, a click becomes
a grapheme offset, and the arrow keys become a visual line.
- `plugin`: what a plugin adds to the editor. One `Plugin` may provide a block
kind (`BlockPlugin`), an inline atom kind (`AtomPlugin`), or both, and it may
claim keys and draw an overlay of its own. `Registry` holds one list of plugins
and answers by kind, so a plugin that provides neither is behaviour only.
- `view`: how to draw. Each block renders its own runs, the caret when it is on
that block, and the part of the shared selection that falls inside it; the
measured paragraph of every block is kept here, because only this layer measures
it.

The model never talks to the GUI, so every editing rule has a unit test:
`cargo test -p editor`.

Mutators of `Block` and `Document` are `pub(crate)`: outside this crate, the only
way to change a document is `Editor`. The public surface of `model` is
the data types, their readers and their constructors, so a decoder or a CRDT
layer can build a document without going through the editing session.

Carets and selections count graphemes, because a caret only stops between what
a reader sees as one character. Freya measures text in UTF-16 code units, so
`view` converts at that boundary; `src/model/text.rs` is the only place that
knows all four units: byte, char, grapheme and UTF-16.

## Block kinds

A kind is a name rather than an enum, so a kind can be added without touching
`model`. Everything a kind needs from the editor is data: `BlockAttrs` carries
what the kind reads, `Schema` carries what the editor must do for it. There are
two rules in `Schema`: whether Enter continues the kind, which is why a list
keeps going and a heading starts a paragraph, and whether the kind stores its
text as written (`is_verbatim`), which is why a code block keeps newlines and
takes no inline atoms.

The plugin contract lives in `plugin`: `BlockPlugin` draws the element a block
is, around the text element the editor builds with the caret, the selection and
the input handlers already on it; `AtomPlugin` draws one inline atom. Both give
the kind's schema rule and the keys they claim before the default key table.
Each plugin implements it in its own crate under `crates/plugins`, and `Registry`
maps a `BlockType` or an `AtomType` to its plugin; a kind no plugin claims is
drawn as plain text. The default kind is the caller's choice, because
`Registry::schema` and `Document::new` both take it.

## What the editor does

| Input | Result |
| --- | --- |
| `Enter` | splits the block at the caret; a heading becomes a paragraph, a list continues, a code block keeps the newline inside |
| `Enter` on an empty heading or list item | turns it back into a paragraph instead of splitting |
| `Tab` in a code block | writes one indent instead of moving focus |
| `Backspace` at the start of a block | merges the block into the one above, caret at the join |
| `Backspace` / `Delete` with a selection | deletes the selection, across blocks too |
| `Up` / `Down` | moves by one visual line, inside the block or into the neighbour, keeping the column |
| `Ctrl` + `Left` / `Right` | moves to the start or the end of the previous or next word, across blocks |
| `Shift` + arrows / `Home` / `End` | extends the selection, across blocks |
| Mouse click and drag | places the caret, drags a selection across blocks |
| `Ctrl+B` / `Ctrl+I` / `Ctrl+E` | toggles bold / italic / code over the selection |
| `Ctrl+A` | selects the whole document |
| `@` in a block | opens the mention list; picking one replaces the query with an atom |
| Toolbar (`crates/toolbar`) | changes the block kind and toggles marks on the selected blocks |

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
2. **Compositions.** While an input method is composing, `Editor` keeps
the composing text in its own `preedit` field instead of inserting it into the
document, and the view renders it underlined. Because the document never holds a
half-typed composition, a key handled mid-composition cannot delete the wrong
text.

## Known limits

- No nested lists, images, tables or links yet.
- Syntax highlighting covers Rust and TypeScript: a code block whose `language` is anything else draws plain monospace text.
- No undo yet. The editing layer owns every change, so the next step is a
  document level undo stack rather than per-block text editor history.
- Copy, cut and paste are not wired: the clipboard API in Freya 0.6 is async and
  needs a `spawn` per operation.
- No double-click word selection and no auto-scroll while dragging outside the
  viewport.
- Nothing is persisted, the document lives in memory and starts from a sample.
