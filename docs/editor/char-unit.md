# Byte, char, grapheme, UTF-16: mỗi đơn vị thuộc về ai

Một đơn vị không phải thuộc tính của văn bản, mà là **hợp đồng ở một biên**: ai được sinh ra con số đó, và ai được đọc nó. Repo này có đúng bốn chủ sở hữu, mỗi chủ cần một đơn vị vì một lý do riêng.

| Đơn vị   | Chủ sở hữu                           | Vì sao chủ đó cần                                                      | Code đại diện                                  |
| -------- | ------------------------------------ | ---------------------------------------------------------------------- | ---------------------------------------------- |
| grapheme | `editing/` và public API của `Block` | caret chỉ dừng ở ranh giới mà mắt người thấy | `editor.insert_text_at(block, caret.index, "ế") -> Option<GraphemeOffset>` |
| char     | `model/`, bên trong `Block`          | `Marks` phải gắn lên một thứ đếm được và ghép lại được thành `String`  | `piece.text.chars()`                           |
| byte     | `model/`, bên trong `Block`          | API cắt chuỗi của Rust (`insert_str`, `replace_range`) nhận byte index | `grapheme_to_byte(&plain, index)`              |
| UTF-16   | `view/` và `input/`                   | `SkParagraph` của Skia đánh địa chỉ text bằng UTF-16                   | `grapheme_to_utf16(&text, offset)`             |

## 1. Grapheme: đơn vị tương tác

Grapheme là thứ người đọc thấy là một ký tự: một chữ cái, một chữ cái kèm dấu, một emoji ghép từ nhiều code point, một lá cờ. Đây là tầng cấp cao nhất, mọi offset mà tầng `editing` sử dụng đều là grapheme.

```rust
// model/text.rs - offset có kiểu riêng, nên không lẫn với byte/char/UTF-16
pub struct GraphemeOffset(usize);

// editing/selection.rs
pub struct Point {
    pub block: BlockId,
    pub index: GraphemeOffset, // grapheme, không phải char và không phải UTF-16
}

// editing/editor.rs - mỗi block tự chiếu selection chung xuống block của mình
pub fn caret_offset_in(&self, block: BlockId) -> Option<GraphemeOffset> { /* grapheme */ }
pub fn selection_range_in(&self, block: BlockId) -> Option<Range<GraphemeOffset>> { /* grapheme */ }
```

`GraphemeOffset` là newtype chứ không phải alias, nên compiler chặn được việc truyền nhầm một `usize` đến từ byte, char hay UTF-16. Độ dài cũng là offset: `len_graphemes()` trả về offset ngay sau grapheme cuối, nên `Point::index` luôn so sánh được với nó.

`Block` chỉ trả grapheme ở các hàm đọc; việc chèn nằm trong `Editor` và trả lại vị trí sau khi chèn thay vì để caller tự cộng:

```rust
// editing/editor.rs
pub fn insert_text_at(
    &mut self,
    block: BlockId,
    index: GraphemeOffset,
    text: &str,
) -> Option<GraphemeOffset> {
    let target = self.block_mut(block)?;
    let marks = target.marks_before_offset(index);
    let mut tail = Self::split_off(&mut target.inlines, index);
    let caret = GraphemeOffset::new(len_graphemes(&format!("{}{text}", target.text())));
    target.inlines.push(Inline::Text(InlineText::new(text, marks)));
    target.inlines.append(&mut tail);
    Self::normalize(&mut target.inlines);

    Some(caret)
}
```

Một atom cũng là một grapheme: `Inline::Atom` chiếm đúng một offset, dù nội dung nó chứa dài bao nhiêu, vì trong text mà offset đếm trên đó nó là ký tự `U+FFFC` (`ATOM_PLACEHOLDER`).

Vì sao không dùng char cho caret: `👨‍👩‍👧‍👦` là 7 char, nên bấm `←` một lần từ cuối cụm sẽ đặt caret vào giữa chuỗi ZWJ; Backspace sau đó xoá đúng một người trong gia đình. Với grapheme, cả cụm là một bước, và `toggle_mark` trên cụm đó bật đậm cho toàn bộ.

## 2. char: đơn vị mà marks gắn lên

`Block` giữ `Vec<Inline>`: `Inline::Text(InlineText)` là `String` + `Marks`, còn `Inline::Atom(InlineAtom)` là nội dung không có char riêng. Sửa ở giữa một run không bung text ra thành danh sách `(char, Marks)`: block cắt danh sách inline tại grapheme offset, và phép cắt đi xuống byte chỉ còn bên trong `model/text.rs`.

```rust
// editing/inline.rs
impl Editor {
    pub(super) fn split_off(inlines: &mut Vec<Inline>, index: GraphemeOffset) -> Vec<Inline> {
        // cắt đúng một text inline tại biên grapheme, phần đuôi trả về cho người gọi
    }

    pub(super) fn toggle_mark_range(
        inlines: &mut Vec<Inline>,
        range: Range<GraphemeOffset>,
        mark: Mark,
    ) {
        let mut tail = Self::split_off(inlines, range.end);
        let mut middle = Self::split_off(inlines, range.start);
        // mọi char trong các text inline ở giữa nhận mark; atom không có char nên bỏ qua
        inlines.append(&mut middle);
        inlines.append(&mut tail);
        Self::normalize(inlines);
    }
}
```

Vì sao vẫn là char: mark gắn lên code point, nên `ế` dạng tổ hợp vẫn là 3 char, và bật mark trên grapheme đó nghĩa là cả 3 char nhận mark. Khác trước ở chỗ không cần danh sách cell trung gian: cắt tại biên grapheme đã bảo đảm mọi char của một grapheme nằm trong cùng một run, nên đổi marks của run là đổi cho cả grapheme.

Atom không có char, nên nó không mang mark và `common_marks` bỏ qua nó: bật đam trên `a[atom]b` chỉ đổi marks của `a` và `b`.

## 3. byte: đơn vị của bộ nhớ

`String` của Rust lưu UTF-8, và các API cắt chuỗi nhận byte index. Vì vậy mọi chỗ chèn/xoá đều đổi grapheme -> byte trước khi chạm vào `String`:

```rust
// editing/inline.rs
impl Editor {
    pub(super) fn remove_range(inlines: &mut Vec<Inline>, range: Range<GraphemeOffset>) {
        let mut tail = Self::split_off(inlines, range.end);
        Self::split_off(inlines, range.start);
        inlines.append(&mut tail);
        Self::normalize(inlines);
    }
}
```

Byte không liên quan gì tới database: nó là đơn vị _trong bộ nhớ_, và bây giờ chỉ `model/text.rs` chạm tới nó, trong `split_at_grapheme` và `slice_graphemes` (đưa sai byte sẽ panic vì cắt vào giữa một code point UTF-8).

## 4. UTF-16: đơn vị của engine vẽ

Freya dùng `SkParagraph` của Skia, engine được viết cho Flutter, nên nó đánh địa chỉ text bằng UTF-16 code unit (Dart string là UTF-16). Đây không phải lựa chọn của Freya mà là của engine, thấy rõ trong source Freya: `measured_cursor_rect` cộng dồn `grapheme.encode_utf16().count()` để dựng range cho `get_rects_for_range`, còn `cursor_index_at_point` trả `.position` từ Skia.

Chỉ `view` và `input` chạm tới UTF-16, và chỉ để vẽ hoặc để nhận input:

```rust
// view/block.rs: vẽ caret, highlight, preedit
let text = block.text();
let caret = state.caret_offset_in(id).map(|offset| grapheme_to_utf16(&text, offset));
let highlights = state.selection_range_in(id).map(|range| {
    (grapheme_to_utf16(&text, range.start), grapheme_to_utf16(&text, range.end))
});

// input/pointer.rs: click thành offset
utf16_to_grapheme(text, inner.paragraph.cursor_index_at_point((x, y)))
```

`text()` chứ không phải `text_plain()`: đó là text mà `SkParagraph` đánh địa chỉ, trong đó mỗi atom là đúng một `U+FFFC`, cùng ký tự Freya chèn cho một inline child. Dùng `text_plain()` ở đây sẽ lệch offset ngay khi block có atom.

`cursor_index_at_point` có thể trả offset rơi vào giữa một grapheme (giữa cặp surrogate, hoặc giữa chữ và dấu), nên `utf16_to_grapheme` kẹp về đầu grapheme chứa offset đó; đó là lý do hàm này tồn tại chứ không phải chỉ là phép chia.

## Quy tắc khi viết code mới

Câu hỏi duy nhất cần tự hỏi: **tôi đang ở tầng nào?**

- Viết trong `editing/`, hoặc gọi public API của `Block`/`Editor` → **grapheme**, tức `GraphemeOffset` chứ không phải `usize`.
- Viết trong `Block` hoặc `model/text.rs` → bạn đang _cài đặt_ phép đổi đơn vị, làm việc với **char** và **byte**.
- Viết trong `view/` hoặc `input/` → đổi sang **UTF-16** trước khi gọi Freya, và dùng `text()` chứ không phải `text_plain()`.
- Viết chỗ hiển thị hoặc copy → `text_plain()`, nơi atom hiện ra bằng text của nó.

Dấu hiệu rò rỉ tầng: `.chars()`, `.len()` trên `String`, hay `encode_utf16` xuất hiện **ngoài** `model/`.

## Phụ lục: các con số từ đâu ra

Unicode gán cho mỗi ký tự một con số, gọi là **code point**, viết `U+XXXX`. Chiều dài khi lưu và khi đo là hệ quả của con số đó:

| Code point       | UTF-8  | UTF-16                     | Ví dụ                                  |
| ---------------- | ------ | -------------------------- | -------------------------------------- |
| U+0000–U+007F    | 1 byte | 1 unit                     | `a` = U+0061, `Z` = U+005A             |
| U+0080–U+07FF    | 2 byte | 1 unit                     | `à` = U+00E0, dấu sắc rời `◌́` = U+0301 |
| U+0800–U+FFFF    | 3 byte | 1 unit                     | `ế` dựng sẵn = U+1EBF, ZWJ = U+200D    |
| U+10000–U+10FFFF | 4 byte | **2 unit** (cặp surrogate) | `👨` = U+1F468, `🇻` = U+1F1FB          |

Grapheme không tính từ độ dài byte mà từ **quy tắc ghép** (UAX #29): dấu phụ đi liền chữ gốc thuộc về nó, ZWJ nối nhiều emoji thành một hình, hai regional indicator thành một lá cờ.

- `ế` dạng tổ hợp = `e` (1 byte) + `◌̂` (2 byte) + `◌́` (2 byte) = **5 byte**, 3 char, 3 UTF-16 unit, **1 grapheme**.
- `👨‍👩‍👧‍👦` = 4 emoji × (4 byte, 2 unit) + 3 ZWJ × (3 byte, 1 unit) = **25 byte**, 7 char, 11 UTF-16 unit, **1 grapheme**.
- `🇻🇳` = 2 regional indicator × (4 byte, 2 unit) = **8 byte**, 2 char, 4 UTF-16 unit, **1 grapheme**.
- `a` = 1 byte, 1 char, 1 unit, 1 grapheme.

Không cần tính tay: `"ế".len()` (byte), `"ế".chars().count()` (char), `"ế".encode_utf16().count()` (UTF-16), `"ế".graphemes(true).count()` (grapheme, cần `use unicode_segmentation::UnicodeSegmentation`).
