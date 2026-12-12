# Hai tầng thao tác: dữ liệu và command

Mọi thao tác trong editor thuộc đúng một trong ba tầng dưới đây. Chọn sai tầng là lý do phổ biến nhất khiến logic chuỗi, logic selection hoặc logic phím trộn vào nhau.

| Tầng | Nằm ở | Biết gì | Sửa gì | Ví dụ |
| --- | --- | --- | --- | --- |
| Data | `model` (`Block`, `Document`) | chỉ dữ liệu | không sửa; constructor tạo dữ liệu mới | `Block::text` |
| Command | `editing` (`Editor`) | selection, preedit, schema | document và trạng thái phiên | `Editor::insert_text` |
| Routing | `input` (`keyboard.rs`) | phím, và layout khi phím cần | không sửa gì, chỉ gọi command | `Key::named(Enter)` |

## 1. Data: không có mutator

`Block` và `Document` chỉ có hàm đọc và constructor:

```rust
// model/document.rs
pub fn from_blocks(blocks: impl IntoIterator<Item = BlockData>) -> Self;
pub fn block_at(&self, id: BlockId) -> Option<&Block>;
pub fn blocks(&self) -> &[Block];
```

Field của chúng là `pub(crate)`, nên code trong crate chạm được, nhưng **không có method `&mut self` nào**. Mọi thuật toán sửa nằm trong `editing`:

- `editing/editor.rs` giữ các command và các helper sửa cây block: `block_mut`, `insert_block_at`, `insert_child`, `normalize_tree`, `take_block`.
- `editing/inline.rs` giữ các phương thức tĩnh của `Editor` cho danh sách inline: `normalize`, `split_off`, `remove_range`, `toggle_mark_range`.

Ba tính chất của tầng dữ liệu:

- **Không đọc trạng thái ẩn**: không biết selection, preedit hay phím.
- **Không sửa tại chỗ từ bên ngoài**: chỉ `Editor` có quyền gọi các helper sửa.
- **Constructor tạo dữ liệu hợp lệ**: importer/JSON/CRDT dùng `Document::from_blocks` và `Block::with_text`, không cần mutator.

## 2. Command

Một command là một ý định của người dùng, đặt tên theo việc người ta muốn chứ không theo cách làm. Có ba dạng, phân biệt bằng hậu tố:

```rust
// editing/editor.rs

// Không hậu tố: tác động tại selection hiện tại
pub fn insert_text(&mut self, text: &str);
pub fn insert_newline(&mut self);
pub fn delete_backward(&mut self);
pub fn toggle_mark(&mut self, mark: Mark);
pub fn set_block_kind(&mut self, kind: BlockType, attrs: BlockAttrs);

// Có hậu tố _at: nhận vị trí tường minh
pub fn insert_text_at(&mut self, block: BlockId, index: GraphemeOffset, text: &str);
pub fn remove_range_at(&mut self, block: BlockId, range: Range<GraphemeOffset>);
pub fn split_block_at(&mut self, block: BlockId, at: GraphemeOffset, kind: BlockType, attrs: BlockAttrs);
pub fn toggle_mark_at(&mut self, block: BlockId, range: Range<GraphemeOffset>, mark: Mark);

// Có hậu tố _at_path: nhận Path (model/document.rs)
pub fn block_at_path(&self, path: &Path) -> Option<&Block>;
```

Quy tắc hậu tố áp cho method của `Editor`:

- Không hậu tố: block được xác định từ selection hiện tại (`indent`, `insert_text`, `blocks_at_selection`).
- `_at`: tham số vào có `BlockId` hoặc `GraphemeOffset` (`delete_block_at`, `block_text_at`, `next_block_at`).
- `_at_path`: tham số vào là `Path` (`block_mut_at_path`).

`Document` không đọc selection, nên tên của nó mô tả phép đọc: đọc chỉ trong một cha mang `_sibling` (`previous_block_sibling`), và method nhận `Path` mang `_at_path` (`block_at_path`).

Method mới của `Editor` phải theo quy tắc này.

Ba tính chất của command:

- **Phụ thuộc ẩn ở dạng không hậu tố**: nó đọc `self.selection` và `self.preedit`, thứ không có trong tham số.
- **Hiệu ứng ẩn**: nó có thể xoá preedit, gọi `request_focus_at` (tăng `seq`), đổi `dragging`, và chạm nhiều block cùng lúc.
- **Dạng `_at` không di chuyển selection**: nó trả về vị trí sau khi sửa; caller gọi `place_caret_at` nếu muốn caret đi theo.

Ví dụ `delete_backward`: đọc selection, nếu selection không thu gọn thì gọi `delete_across_blocks_at`; nếu caret đứng giữa block thì gọi `remove_range_at`; nếu caret đứng đầu block thì gọi `merge_block_into_previous_at` và xin focus cho block trên.

## 3. Routing

Routing chỉ là bảng ánh xạ, không có logic, và nó sống ở `input` vì chỉ ở đó có cả bảng phím lẫn layout:

```rust
// input/keyboard.rs
pub(crate) fn handle_key(
    editor: &mut Editor,
    key: &Key,
    modifiers: Modifiers,
    layout: Option<CaretLayout<'_>>,
    clipboard: &dyn ClipboardHost,
) -> bool {
    match key {
        Key::Named(NamedKey::Enter) if !shift => editor.insert_newline(),
        Key::Named(NamedKey::Backspace) => editor.delete_backward(),
        Key::Character(character) => editor.insert_text(character),
        // ...
    }
}
```

`ClipboardHost` là cổng để `input` gọi copy, cut, paste mà không biết clipboard thật: `view` implement nó bằng `Clipboard` của Freya và `Registry`, test dùng một host rỗng. Nhờ vậy `view` không còn `match` trên phím, và routing chỉ nằm ở một chỗ.

`input` không gọi `.document()`: nó chỉ dùng các hàm đọc và command của `Editor` (`block_text_at`, `block_len_at`, `next_block_at`, `previous_block_at`). Checker chặn `.document()` trong tầng này.

`ArrowUp` và `ArrowDown` là hai arm trong cùng match đó, không phải một đường riêng: chúng dùng `CaretLayout` để tính dòng, các phím khác bỏ qua nó.

`CaretLayout` là `Some` khi phím đến từ một block đã đo layout; trong test hoặc khi layout chưa xong thì là `None`, và hai phím dọc không làm gì.

Cột của caret được nhớ giữa các lần nhấn `Up`/`Down` liên tiếp (goal column), và chỉ bị xoá khi caret đổi cột bằng cách khác. Cột được đo từ mép trái của editor và lưu dưới dạng `x − width`, nên hiệu bề rộng đo được giữa hai block chính là hiệu indent.

Một arm chỉ được gọi đúng một command. Nếu một arm dài hơn một dòng, logic đang bị đặt sai tầng.

### Plugin bắt phím

Phím đi qua hai mức plugin trước khi tới bảng mặc định: mọi plugin nhận phím trước, rồi tới plugin của block đang giữ caret:

```rust
// plugin/mod.rs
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

- **Thứ tự cố định**: plugin trước, bảng mặc định sau.
- **Hai mức là hai loại phím khác nhau**: `Plugin::on_key` là hành vi của plugin (mention bắt Enter khi menu mở); `BlockPlugin::on_key` chỉ chạy khi caret ở đúng kind đó (Tab trong code block).
- **Trait nằm ở `input`**: `input` phải gọi được nó, mà `input` không được import tầng trên; `Registry` implement `KeyPlugin`.
- **Không có layout thì không có plugin**: `layout = None` thì bảng mặc định chạy như cũ.

## Chọn tầng khi thêm hành vi

| Muốn thêm | Đặt ở |
| --- | --- |
| Tổ hợp command đã có (Enter, Backspace, Ctrl+B, chọn tất cả) | command mới trong `Editor` |
| Phép sửa inline mới (paste có định dạng, thay range bằng atom) | phương thức tĩnh trong `editing/inline.rs`, rồi command `_at` trong `Editor` |
| Copy, cut, paste | codec trong `plugin/clipboard.rs`; `view` đọc và ghi clipboard |
| Phím mới cho hành vi đã có | thêm một arm vào `handle_key` |
| Phím riêng của một loại block (Tab trong table, Enter trong code block) | `BlockPlugin::on_key` của loại đó, trong crate của nó ở `crates/plugins` |
| Loại block mới (quote, code, table) | một crate trong `crates/plugins`: `BlockType` mới cộng các khóa attrs, `BlockPlugin` (`render`, `rule`, `on_key`, `html`, `from_html`), `Plugin::block`, rồi đăng ký trong `Registry` của `app` |
| Loại inline atom mới (mention, equation) | một crate trong `crates/plugins`: `AtomType` mới, `AtomPlugin` (`render`), `Plugin::atom`, rồi đăng ký trong `Registry` của `app` |
| Hành vi và UI đi kèm plugin (menu khi gõ `@`, slash menu) | `Plugin::on_key` cho phím, `Plugin::overlay` cho popup; plugin tự vẽ và tự đặt vị trí element của nó |
| Nút mới trên toolbar | `crates/toolbar` |

## Cặp `_at` của cùng một ý định

```rust
// Tại selection
Editor::toggle_mark(Mark::Bold)

// Tại vị trí tường minh
Editor::toggle_mark_at(block, range, Mark::Bold)
```

Cùng một ý nghĩa "bật/tắt mark", khác nhau ở chỗ ai quyết định range: selection hay caller. Hậu tố `_at` là dấu hiệu duy nhất; không có method `_at` nào tự đọc selection.
