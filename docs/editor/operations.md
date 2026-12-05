# Ba tầng thao tác: primitive, command, routing

Mọi thao tác trong editor thuộc đúng một trong ba tầng dưới đây. Chọn sai tầng là lý do phổ biến nhất khiến logic chuỗi, logic selection hoặc logic phím trộn vào nhau.

| Tầng | Nằm ở | Biết gì | Sửa gì | Ví dụ |
| --- | --- | --- | --- | --- |
| Primitive | `model` (`Block`, `Document`) | chỉ tham số truyền vào | đúng một đối tượng | `Block::insert_text` |
| Command | `editing` (`DocumentEditor`) | selection, preedit | document qua primitive, và trạng thái phiên | `DocumentEditor::insert_text` |
| Routing | `input` (`keyboard.rs`) | phím, và layout khi phím cần | không sửa gì, chỉ gọi command | `Key::Named(Enter)` |

## 1. Primitive

Một primitive sửa dữ liệu với **mọi thứ nó cần đều nằm trong tham số**:

```rust
// model/block.rs
pub fn insert_text(&mut self, index: GraphemeOffset, text: &str) -> GraphemeOffset;
pub fn remove_range(&mut self, range: Range<GraphemeOffset>);
pub fn toggle_mark(&mut self, range: Range<GraphemeOffset>, mark: Mark);
pub fn text_range(&self, range: Range<GraphemeOffset>) -> String;
pub fn split_at_grapheme(&mut self, index: GraphemeOffset) -> Vec<(char, Marks)>;
```

Ba tính chất của tầng này:

- **Không đọc trạng thái ẩn**: không biết selection, preedit hay phím. Muốn bật đậm cho nửa đầu câu, bạn phải tự truyền range, primitive không tự suy ra từ caret.
- **Mutation chỉ trên `self`**, và trả về đủ kết quả để người gọi không phải đoán: `insert_text` trả offset sau khi chèn vì nó là nơi duy nhất biết text rơi vào đâu.
- **Giữ bất biến của dữ liệu**: run được gộp lại, marks được kế thừa, grapheme được đổi sang char/byte đúng chỗ. Đó là lý do primitive nằm trong `model`, cạnh `runs` private.

Ngoại lệ có state, cần biết: `Document::split` lấy id mới từ `next_id`. Đó là state duy nhất ngoài text, và nó thuộc về `Document` chứ không phải phiên sửa.

Primitive **không** phải hàm thuần theo nghĩa hàm số: nó nhận `&mut self` và sửa dữ liệu. Nó *tường minh*: đầu vào là tham số, hiệu ứng nằm trên chính đối tượng đó, đầu ra là kiểu có nghĩa.

## 2. Command

Một command là một ý định của người dùng, đặt tên theo việc người ta muốn chứ không theo cách làm:

```rust
// editing/editor.rs
pub fn insert_text(&mut self, text: &str);      // "gõ chữ này"
pub fn insert_newline(&mut self);               // "ngắt dòng"
pub fn delete_backward(&mut self);              // "xoá lùi"
pub fn toggle_mark(&mut self, mark: Mark);      // "bật/tắt đậm cho vùng đang chọn"
pub fn select_all(&mut self);
```

Khác primitive ở ba điểm, và đây là câu trả lời cho câu "nó có side effect không":

- **Phụ thuộc ẩn**: nó đọc `self.selection` và `self.preedit`, thứ không có trong tham số.
- **Hiệu ứng ẩn**: nó có thể xoá preedit, gọi `request_focus` (tăng `seq`), đổi `dragging`, và chạm nhiều block cùng lúc.
- **Chỉ ghép primitive**: command không tự cắt chuỗi hay tự gộp run. Nếu một command phải làm việc đó, tức là thiếu primitive.
- **Chỉ mở visibility khi cần**: command là `pub` khi ngoài crate gọi (toolbar gọi `toggle_mark_at_selection`, `set_block_kind_at_selection`, `refocus`; plugin gọi `insert_text` qua `on_key`), là `pub(crate)` khi chỉ `input` gọi (`insert_newline`, `delete_backward`, `delete_forward`, `select_all`), còn lại private. Nhờ vậy không có đường nào sửa document mà bỏ qua bảng phím.

Ví dụ `delete_backward`: đọc selection, nếu selection không thu gọn thì xoá vùng chọn, nếu caret đứng giữa block thì gọi `Block::remove_range`, nếu caret đứng đầu block thì gọi `Document::merge_with_previous` và xin focus cho block trên.

## 3. Routing

Routing chỉ là bảng ánh xạ, không có logic, và nó sống ở `input` vì chỉ ở đó có cả bảng phím lẫn layout:

```rust
// input/keyboard.rs
pub(crate) fn handle_key(
    editor: &mut DocumentEditor,
    key: &Key,
    modifiers: Modifiers,
    layout: Option<CaretLayout<'_>>,
) -> bool {
    match key {
        Key::Named(NamedKey::Enter) if !shift => editor.insert_newline(),
        Key::Named(NamedKey::Backspace) => editor.delete_backward(),
        Key::Character(character) => editor.insert_text(character),
        // ...
    }
}
```

`ArrowUp` và `ArrowDown` là hai arm trong cùng match đó, không phải một đường riêng: chúng dùng `CaretLayout` để tính dòng, các phím khác bỏ qua nó. Nhờ vậy một phím chỉ có một chỗ khai báo, và `view` không phải tách riêng hai phím để chuyển cho tầng khác.

`CaretLayout` là `Some` khi phím đến từ một block đã đo layout; trong test hoặc khi layout chưa xong thì là `None`, và hai phím dọc không làm gì. Nó mang paragraph đã đo của block hiện tại, cùng một hàm tra paragraph của block khác do `view` truyền vào, nên `input` không cần biết sổ layout nằm ở đâu.

Cột của caret được nhớ giữa các lần nhấn `Up`/`Down` liên tiếp (goal column, như CodeMirror và các trình duyệt làm), và chỉ bị xoá khi caret đổi cột bằng cách khác: một phím khác, click chuột, hoặc kéo chuột. Nếu không nhớ cột thì mỗi lần nhảy lại tính lại từ caret vừa đáp, và caret trôi ngang dần.

Cột được đo từ **mép trái của editor**, không phải từ chữ. Mỗi block ghi lại bề rộng mà paragraph của nó được layout; block nào thụt text vào (list marker, hay checkbox sau này) thì paragraph hẹp hơn đúng phần thụt đó. Vì vậy cột lưu dưới dạng `x − width` và được đổi lại thành `column + width` ở block đích: hiệu bề rộng đo được chính là hiệu indent, không có hằng số nào được đoán.

Một arm chỉ được gọi đúng một command. Nếu một arm dài hơn một dòng, logic đang bị đặt sai tầng.

### Plugin bắt phím

Mỗi loại block có một plugin, và plugin của block đang giữ caret được hỏi trước toàn bộ bảng mặc định:

```rust
// input/keyboard.rs
pub(crate) trait KeyPlugin {
    /// Whether the plugin handled the key. `false` lets the key reach the default table.
    fn on_key(&self, editor: &mut DocumentEditor, key: &Key, modifiers: Modifiers) -> bool;
}
```

`CaretLayout` mang thêm `plugin: Option<&dyn KeyPlugin>`, và `handle_key` hỏi nó trước mọi arm:

```rust
let plugin = layout.as_ref().and_then(|layout| layout.plugin);
if plugin.is_some_and(|plugin| plugin.on_key(editor, key, modifiers)) {
    return true;
}
```

Bốn tính chất của cơ chế này:

- **Thứ tự cố định**: plugin trước, bảng mặc định sau. Phím plugin đã xử lý thì không arm nào chạy, nên không có chuyện Tab vừa indent vừa di chuyển caret.
- **Trait nằm ở `input`, không ở `plugin`**: `input` phải gọi được nó, mà `input` không được import tầng trên. `plugin` cầm `Registry`, và `Registry` implement `KeyPlugin` bằng cách tra plugin của `block_kind_at_caret()`.
- **Không có layout thì không có plugin**: `layout = None` (test, hoặc block chưa được đo) thì bảng mặc định chạy như cũ.
- **Plugin dựng sẵn trả `false`**: ba plugin `paragraph`, `heading`, `list` chưa bắt phím nào, nên hành vi hiện tại không đổi. Hai nhánh của cơ chế có test riêng ở `input/keyboard.rs`.

## Chọn tầng khi thêm hành vi

| Muốn thêm | Đặt ở |
| --- | --- |
| Tổ hợp của primitive đã có (Enter, Backspace, Ctrl+B, chọn tất cả) | command mới trong `DocumentEditor` |
| Phép biến đổi text mà primitive chưa có (paste có định dạng, chèn atom) | primitive mới trong `Block`, có test ở tầng model, rồi command gọi nó |
| Phím mới cho hành vi đã có | thêm một arm vào `handle_key` |
| Phím riêng của một loại block (Tab trong table, Enter trong code block) | `on_key` của plugin loại đó, trong crate của nó ở `crates/blocks` |
| Loại block mới (quote, code, table) | một crate trong `crates/blocks`: `BlockType` mới cộng các khóa attrs, `BlockPlugin` (`render`, `rule`, `on_key`), rồi đăng ký nó trong `Registry` của `app` |
| Nút mới trên toolbar | `crates/toolbar`, thanh nút biết các loại cụ thể còn `editor` thì không |

## Cặp trùng tên: `toggle_mark` hai tầng

```rust
// Primitive: biết đúng range, không biết caret
Block::toggle_mark(range, Mark::Bold)

// Command: tự lấy selection và chia theo block, rồi gọi primitive
DocumentEditor::toggle_mark(Mark::Bold)
```

Trùng tên là cố ý: cùng một ý nghĩa "bật/tắt mark", khác nhau ở chỗ ai quyết định range. Nếu chỗ gọi nhầm tầng, compiler không báo, nhưng khác biệt nằm ở tham số: một bên cần range, một bên thì không.