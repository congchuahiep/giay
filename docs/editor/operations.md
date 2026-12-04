# Ba tầng thao tác: primitive, command, routing

Mọi thao tác trong editor thuộc đúng một trong ba tầng dưới đây. Chọn sai tầng là lý do phổ biến nhất khiến logic chuỗi, logic selection hoặc logic phím trộn vào nhau.

| Tầng | Nằm ở | Biết gì | Sửa gì | Ví dụ |
| --- | --- | --- | --- | --- |
| Primitive | `model` (`Block`, `Document`) | chỉ tham số truyền vào | đúng một đối tượng | `Block::insert_text` |
| Command | `editing` (`DocumentEditor`) | selection, preedit | document qua primitive, và trạng thái phiên | `DocumentEditor::insert_text` |
| Routing | `editing` (`handle_key`) | phím | không sửa gì, chỉ gọi command | `Key::Named(Enter)` |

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
- **Chỉ `pub` khi `ui` gọi thẳng**: toolbar gọi `toggle_mark`, `set_kind`, `refocus` nên ba hàm đó `pub`; các command còn lại là private vì chỉ `handle_key` gọi. Nhờ vậy không có đường nào sửa document mà bỏ qua bảng phím.

Ví dụ `delete_backward`: đọc selection, nếu selection không thu gọn thì xoá vùng chọn, nếu caret đứng giữa block thì gọi `Block::remove_range`, nếu caret đứng đầu block thì gọi `Document::merge_with_previous` và xin focus cho block trên.

## 3. Routing

Routing chỉ là bảng ánh xạ, không có logic:

```rust
// editing/editor.rs
pub fn handle_key(&mut self, key: &Key, modifiers: Modifiers) -> bool {
    match key {
        Key::Named(NamedKey::Enter) if !shift => self.insert_newline(),
        Key::Named(NamedKey::Backspace) => self.delete_backward(),
        Key::Character(character) => self.insert_text(character),
        // ...
    }
}
```

Một arm chỉ được gọi đúng một command. Nếu một arm dài hơn một dòng, logic đang bị đặt sai tầng.

Đây cũng là chỗ cắm rule về sau (markdown input rule, Tab indent, phím tắt của plugin): danh sách `fn(&mut DocumentEditor, &Key, Modifiers) -> bool` ở mức module, thử trước rồi mới tới bảng mặc định. Chưa dựng vì chưa có rule thứ hai.

## Chọn tầng khi thêm hành vi

| Muốn thêm | Đặt ở |
| --- | --- |
| Tổ hợp của primitive đã có (Enter, Backspace, Ctrl+B, chọn tất cả) | command mới trong `DocumentEditor` |
| Phép biến đổi text mà primitive chưa có (paste có định dạng, chèn atom) | primitive mới trong `Block`, có test ở tầng model, rồi command gọi nó |
| Phím mới cho hành vi đã có | thêm một arm vào `handle_key` |

## Cặp trùng tên: `toggle_mark` hai tầng

```rust
// Primitive: biết đúng range, không biết caret
Block::toggle_mark(range, Mark::Bold)

// Command: tự lấy selection và chia theo block, rồi gọi primitive
DocumentEditor::toggle_mark(Mark::Bold)
```

Trùng tên là cố ý: cùng một ý nghĩa "bật/tắt mark", khác nhau ở chỗ ai quyết định range. Nếu chỗ gọi nhầm tầng, compiler không báo, nhưng khác biệt nằm ở tham số: một bên cần range, một bên thì không.