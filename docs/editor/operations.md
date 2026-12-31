# Three layers of operations: data, commands and routing

Every operation in the editor belongs to exactly one of the three layers below. Picking the wrong layer is the most common reason string logic, selection logic or key logic ends up mixed together.

| Layer | Lives in | Knows | Edits | Example |
| --- | --- | --- | --- | --- |
| Data | `model` (`Block`, `Document`) | data only | nothing; constructors create new data | `Block::text` |
| Command | `editing` (`Editor` session state, `Transaction` document edits) | selection, preedit, schema | the document and session state | `Transaction::insert_text_at_selection("x")`, `Editor::place_caret(point, false)` |
| Routing | `input` (`keyboard.rs`) | keys, and the layout port when a key needs it | nothing; it only calls commands | `Key::named(Enter)` |

## 1. Data: no mutators

`Block` and `Document` only have read functions and constructors:

```rust
// model/document.rs
pub fn from_blocks(blocks: impl IntoIterator<Item = BlockData>) -> Self;
pub fn block(&self, id: BlockId) -> Option<&Block>;
pub fn blocks(&self) -> &[Block];
```

Their fields are `pub(crate)`, so code in the crate can touch them, but **there is no public `&mut self` method**. Every edit algorithm lives in `editing`:

- `editing/editor.rs` holds the `Editor` state, its read functions, the session-state mutators (`place_caret`, `select_all`, `scroll_to_block`, `set_preedit`, `set_dragging`, `refocus_at_selection`) and `transaction()`.
- `editing/transaction.rs` holds the commands that change `Document` and the block-tree edit helpers: `block_mut`, `insert_blocks_after`, `insert_child`, `take_block`. It marks dirty blocks and normalizes them in `Drop`.
- `editing/normalize.rs` enforces `ChildrenRule` on the dirty parts of the tree.
- `editing/inline.rs` holds the functions for inline lists: `normalize`, `remove_range`, `split_off`, `toggle_mark_range`.

Three properties of the data layer:

- **Reads no hidden state**: it knows no selection, preedit or key.
- **No document edit from outside**: only a `Transaction` may call the edit helpers; `Editor` itself only mutates session state.
- **Constructors create valid data**: importers, JSON and CRDT code use `Document::from_blocks` and `Block::with_text`, with no mutator.

## 2. Command

A command is a user intent, named after what the user wants rather than how it is done. There are three shapes, told apart by the suffix:

```rust
// editing/transaction.rs - document commands

// `_at_selection` suffix: the target is the current selection
pub fn insert_text_at_selection(&mut self, text: &str);
pub fn insert_newline_at_selection(&mut self);
pub fn delete_backward_at_selection(&mut self);
pub fn toggle_mark_at_selection(&mut self, mark: MarkType);
pub fn set_block_kind_at_selection(&mut self, kind: BlockType, attrs: BlockAttrs);

// No suffix: the target comes from the parameters, the same convention as the model layer
pub fn insert_text(&mut self, block: BlockId, index: GraphemeOffset, text: &str);
pub fn remove_range(&mut self, block: BlockId, range: Range<GraphemeOffset>);
pub fn split_block(&mut self, block: BlockId, at: GraphemeOffset, kind: BlockType, attrs: BlockAttrs);
pub fn toggle_mark(&mut self, block: BlockId, range: Range<GraphemeOffset>, mark: MarkType);

// editing/editor.rs - session-state mutators, no transaction needed
pub fn place_caret(&mut self, point: Point, extend: bool);
pub fn select_all(&mut self);
pub fn scroll_to_block(&mut self, block: BlockId);
pub fn set_preedit(&mut self, text: String);
pub fn set_dragging(&mut self, dragging: bool);
pub fn refocus_at_selection(&mut self);

// `_at_path` suffix: takes a Path (model/document.rs)
pub fn block_at_path(&self, path: &Path) -> Option<&Block>;
```

The naming rule applies to methods of `Transaction` commands and `Editor` methods:

- No suffix: the target comes from the parameters (`BlockId`, `GraphemeOffset`, `Point`). This is the convention of the `model` layer too, so `Editor::block_text` and `Document::block` read the same way.
- `_at_selection`: the method reads the current selection (`insert_text_at_selection`, `indent_at_selection`).
- `_at_path`: the parameter is a `Path` (`block_mut_at_path`).
- A name that already says `selection` or `caret` does not repeat the suffix: `delete_selection` is its own object, while `caret_offset_in`, `preedit_in` and `selection_range_in` take a block and read the part of the selection inside it.
- Methods that write session state carry no source suffix: `place_caret`, `select_all`, `set_preedit`, `set_dragging`.

Two terms for two scopes: `range` is a `Range<GraphemeOffset>` inside one block (`remove_range`, `selection_range_in`), `between` is the span between two endpoints (`delete_between`, `block_ids_between`). `across` is not used.

`Document` does not read the selection, so its names describe the read: a read inside one parent carries `_sibling` (`previous_block_sibling`), and a method that takes a `Path` carries `_at_path` (`block_at_path`). `Document` has no `_at` suffix.

A new command method that changes `Document` belongs on `Transaction` and must follow this rule.

Three properties of a document command:

- **Hidden dependency written in the name**: the `_at_selection` shape reads `self.editor.selection` and `self.editor.preedit`, which are not in the parameters.
- **Hidden effects**: it may clear the preedit, call `request_focus` (incrementing `seq`), change `dragging`, and touch several blocks at once.
- **The explicit shape does not move the selection**: it returns the position after the edit; the caller calls `place_caret` if the caret should follow.

Example `delete_backward_at_selection`: it reads the selection; when the selection is not collapsed it calls `delete_between`; when the caret sits in the middle of a block it calls `remove_range`; when the caret sits at the start of a block it calls `merge_block_into_previous` and asks for focus on the block above.

## 3. Routing

Routing is only a mapping table, with no layout logic, and it lives in
`input`; paragraph geometry lives in `layout` and `input` asks it for caret
targets:

```rust
// input/keyboard.rs
pub(crate) fn handle_key(
    editor: &mut Editor,
    key: &Key,
    modifiers: Modifiers,
    layout: Option<CaretInputContext<'_>>,
    clipboard: &dyn ClipboardHost,
) -> bool {
    match key {
        Key::Named(NamedKey::Enter) if !shift => {
            let mut tx = editor.transaction();
            tx.insert_newline_at_selection();
        }
        Key::Named(NamedKey::Backspace) => {
            let mut tx = editor.transaction();
            tx.delete_backward_at_selection();
        }
        Key::Named(NamedKey::ArrowLeft) => editor.place_caret(point, false),
        Key::Character(character) => {
            let mut tx = editor.transaction();
            tx.insert_text_at_selection(character);
        }
        // ...
    }
}
```

`ClipboardHost` is the port that lets `input` call copy, cut and paste
without knowing the real clipboard: `view` implements it with Freya's
`Clipboard` and the `Registry`, tests use an empty host. `CaretInputContext` is the
matching port for measured paragraph layout, so `input` can route vertical
movement through `layout` without importing Freya paragraph types. That way
`view` no longer matches on keys, and routing lives in one place.

`input` does not call `.document()`: it uses read functions and session-state mutators of `Editor` (`block_text`, `block_len`, `next_block`, `previous_block`, `place_caret`), and opens a `Transaction` only for document commands. The checker blocks `.document()` in this layer.

`ArrowUp` and `ArrowDown` are two arms of the same match, not a separate
path: they pass `CaretInputContext` to `layout::caret::vertical_target`, every other
key ignores it.

`CaretInputContext` is `Some` when the key comes from a block whose layout is measured; in tests or before layout finishes it is `None`, and the two vertical keys do nothing.

The caret column is remembered between consecutive `Up`/`Down` presses (goal column), and is cleared only when the caret changes column some other way. The column is measured from the left edge of the editor and stored as `x − width`, so the difference in measured width between two blocks is the indent difference.

One arm calls exactly one command. If an arm is longer than one line, the logic is in the wrong layer.

### Key plugins

A key goes through two plugin levels before the default table: every plugin sees the key first, then the plugin of the caret block:

```rust
// plugin/registry.rs
impl KeyPlugin for Registry {
    fn on_key(&self, editor: &mut Editor, key: &Key, modifiers: Modifiers) -> bool {
        if self.0.iter().any(|plugin| Plugin::on_key(plugin.as_ref(), editor, key, modifiers)) {
            return true;
        }

        match editor.block_kind_at_caret().and_then(|kind| self.block_plugin(kind)) {
            Some(plugin) => BlockPlugin::on_key(plugin, editor, key, modifiers),
            None => false,
        }
    }
}
```

- **Fixed order**: plugins first, default table after.
- **The two levels handle different keys**: `Plugin::on_key` is plugin behaviour (mention catches Enter while its menu is open); `BlockPlugin::on_key` runs only when the caret is in that exact kind (Tab inside a code block).
- **The trait lives in `input`**: `input` must be able to call it, and `input` may not import upper layers; `Registry` implements `KeyPlugin`.
- **No layout, no plugin**: with `layout = None` the default table runs as before.

### Text rules

After a typed `Key::Character` is inserted, `input::handle_key` asks the `TextPlugin` port. `Registry` implements the port: it skips the caret block when it is `is_verbatim` or `is_void`, then calls `Plugin::on_text(editor, text)` for the plugins in registration order and stops at the first one that returns `true`. A text rule edits through the normal editing commands, such as `Transaction::set_block_kind`, `Transaction::remove_range` and `Editor::place_caret`, so the plugin reads as the concrete change it makes. Rules such as turning `# ` into a heading live in a plugin, not in `input`; the app configures which block kinds a rule accepts.

## Choosing a layer when adding behaviour

| Want to add | Put it in |
| --- | --- |
| A combination of existing commands (Enter, Backspace, Ctrl+E) | a new command on `Transaction` |
| A session-only command (move caret, select all, scroll, preedit) | a method on `Editor` |
| A new inline edit (formatted paste, replace a range with an atom) | a free function in `editing/inline.rs`, then a command that takes a `BlockId` on `Transaction` |
| Copy, cut, paste | the codec in `plugin/clipboard.rs`; `view` reads and writes the clipboard |
| A new key for existing behaviour | one more arm in `handle_key` |
| A key specific to one block kind (Tab in a table, Enter in a code block) | that kind's `BlockPlugin::on_key`, in its crate under `crates/plugins` |
| A rule that turns text just typed into another block (Markdown input rule) | a `Plugin::on_text` implementation in the plugin crate; the app configures the allowed block kinds |
| A new block kind (quote, code, table) | a crate under `crates/plugins`: a new `BlockType` plus its attrs keys, `BlockPlugin` (`render`, `rule`, `on_key`, `html`, `from_html`), `Plugin::block`, then register it in the app's `Registry` |
| A new inline atom kind (mention, equation) | a crate under `crates/plugins`: a new `AtomType`, `AtomPlugin` (`render`), `Plugin::atom`, then register it in the app's `Registry` |
| A new inline mark kind (bold, highlight) | a crate under `crates/plugins`: a new `MarkType`, `MarkPlugin` (`kinds`, `style`, `html_tags`), `Plugin::mark`, then register it in the app's `Registry` |
| A plugin keymap action (toggle mark, open picker) | `Plugin::use_hotkeys`, called by `EditorView` during render, registers the plugin's actions with `keymap::use_hotkey` |
| Behaviour and UI next to a plugin (menu on `@`, slash menu) | `Plugin::on_key` for the key, `Plugin::overlay` for the popup; the overlay receives `&CaretSelection` for the caret rect and the plugin draws and positions its own element |
| A new toolbar button | `crates/toolbar` |

## The same intent in two shapes

```rust
// The target is the current selection
Transaction::toggle_mark_at_selection(MarkType::new("bold"))

// The target is an explicit parameter
Transaction::toggle_mark(block, range, MarkType::new("bold"))
```

The same "toggle a mark" meaning, differing in who decides the range: the selection or the caller. The `_at_selection` suffix is the only signal; no `_at_selection` method takes an extra `BlockId`, and no explicit method reads the selection by itself.
