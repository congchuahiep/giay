# Byte, char, grapheme, UTF-16: mỗi đơn vị thuộc về ai

Một đơn vị không phải thuộc tính của văn bản, mà là **hợp đồng ở một biên**: ai được sinh ra con số đó, và ai được đọc nó. Repo này có đúng bốn chủ sở hữu, mỗi chủ cần một đơn vị vì một lý do riêng.

| Đơn vị   | Chủ sở hữu                           | Vì sao chủ đó cần                                                      | Code đại diện                                  |
| -------- | ------------------------------------ | ---------------------------------------------------------------------- | ---------------------------------------------- |
| grapheme | `editing/` và public API của `Block` | caret chỉ dừng ở ranh giới mà mắt người thấy | `block.insert_text(caret.index, "ế") -> GraphemeOffset` |
| char     | `model/`, bên trong `Block`          | `Marks` phải gắn lên một thứ đếm được và ghép lại được thành `String`  | `char_cells() -> Vec<(char, Marks)>`           |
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

`Block` cũng nhận/trả grapheme ở mọi hàm public, kể cả `insert_text`, nó trả lại vị trí sau khi chèn thay vì để editor tự cộng:

```rust
// model/block.rs
pub fn insert_text(&mut self, index: usize, text: &str) -> usize {
    let mut plain = self.plain_text();
    let byte = grapheme_to_byte(&plain, index);
    plain.insert_str(byte, text);
    self.replace_text(&plain);

    len_graphemes(&plain[..byte + text.len()])
}
```

Vì sao không dùng char cho caret: `👨‍👩‍👧‍👦` là 7 char, nên bấm `←` một lần từ cuối cụm sẽ đặt caret vào giữa chuỗi ZWJ; Backspace sau đó xoá đúng một người trong gia đình. Với grapheme, cả cụm là một bước, và `toggle_mark` trên cụm đó bật đậm cho toàn bộ.

## 2. char: đơn vị lưu trữ marks

`Block` giữ `Vec<Run>`, mỗi `Run` là `String` + `Marks`. Khi phải sửa ở giữa run, block bung text ra thành danh sách `(char, Marks)`, và đổi offset grapheme thành offset char ngay tại cửa vào:

```rust
// model/block.rs
pub(crate) fn char_cells(&self) -> Vec<(char, Marks)> {
    self.runs.iter().flat_map(|run| run.text.chars().map(|char| (char, run.marks))).collect()
}

/// Các char mà một grapheme range phủ lên.
fn char_range(&self, range: Range<usize>) -> Range<usize> {
    let text = self.plain_text();
    let start = grapheme_to_char(&text, range.start);
    let end = grapheme_to_char(&text, range.end).max(start);
    start..end
}

// bật một mark trên một grapheme: mọi char bên trong grapheme đó đều nhận mark
pub fn toggle_mark(&mut self, range: Range<usize>, mark: Mark) {
    let range = self.char_range(range);
    let mut cells = self.char_cells();
    let enabled = !cells[range.clone()].iter().all(|(_, marks)| marks.has(mark));
    for (_, marks) in &mut cells[range] {
        *marks = marks.with(mark, enabled);
    }
    self.set_char_cells(cells);
}
```

Vì sao là char: `str::chars()` vừa đếm được, vừa ghép lại được thành `String` (`String::push(char)`), nên nó là đơn vị lưu trữ rẻ nhất. `unicode-segmentation` chỉ trả về `&str` mượn, muốn lưu mỗi grapheme thành một cell thì phải cắt và cấp phát từng mảnh, mà không được thêm gì: mark không bao giờ cần khác nhau _bên trong_ một grapheme.

Hệ quả: bật đậm trên `ế` dạng tổ hợp sẽ tạo 3 cell `e`, `◌̂`, `◌́` cùng marks, và `set_char_cells` gộp chúng lại thành đúng một `Run`, bất biến "không có hai run cạnh nhau cùng marks" được giữ nhờ bước gộp này.

## 3. byte: đơn vị của bộ nhớ

`String` của Rust lưu UTF-8, và các API cắt chuỗi nhận byte index. Vì vậy mọi chỗ chèn/xoá đều đổi grapheme -> byte trước khi chạm vào `String`:

```rust
// model/block.rs
pub fn remove_range(&mut self, range: Range<usize>) {
    let plain = self.plain_text();
    let start = grapheme_to_byte(&plain, range.start);
    let end = grapheme_to_byte(&plain, range.end);
    if start >= end {
        return;
    }

    let mut rest = plain;
    rest.replace_range(start..end, ""); // String cắt theo byte
    self.replace_text(&rest);
}
```

Byte không liên quan gì tới database: nó là đơn vị _trong bộ nhớ_, và lý do phải đổi là vì `replace_range`/`insert_str` nhận byte index (đưa sai sẽ panic vì cắt vào giữa một code point UTF-8).

## 4. UTF-16: đơn vị của engine vẽ

Freya dùng `SkParagraph` của Skia, engine được viết cho Flutter, nên nó đánh địa chỉ text bằng UTF-16 code unit (Dart string là UTF-16). Đây không phải lựa chọn của Freya mà là của engine, thấy rõ trong source Freya: `measured_cursor_rect` cộng dồn `grapheme.encode_utf16().count()` để dựng range cho `get_rects_for_range`, còn `cursor_index_at_point` trả `.position` từ Skia.

Chỉ `view` và `input` chạm tới UTF-16, và chỉ để vẽ hoặc để nhận input:

```rust
// view/block.rs: vẽ caret, highlight, preedit
let text = block.plain_text();
let caret = state.caret_offset_in(id).map(|offset| grapheme_to_utf16(&text, offset));
let highlights = state.selection_range_in(id).map(|range| {
    (grapheme_to_utf16(&text, range.start), grapheme_to_utf16(&text, range.end))
});

// input/pointer.rs: click thành offset
utf16_to_grapheme(text, inner.paragraph.cursor_index_at_point((x, y)))
```

`cursor_index_at_point` có thể trả offset rơi vào giữa một grapheme (giữa cặp surrogate, hoặc giữa chữ và dấu), nên `utf16_to_grapheme` kẹp về đầu grapheme chứa offset đó; đó là lý do hàm này tồn tại chứ không phải chỉ là phép chia.

## Quy tắc khi viết code mới

Câu hỏi duy nhất cần tự hỏi: **tôi đang ở tầng nào?**

- Viết trong `editing/`, hoặc gọi public API của `Block`/`DocumentEditor` → **grapheme**, tức `GraphemeOffset` chứ không phải `usize`.
- Viết trong `Block` hoặc `model/text.rs` → bạn đang _cài đặt_ phép đổi đơn vị, làm việc với **char** và **byte**.
- Viết trong `view/` hoặc `input/` → đổi sang **UTF-16** trước khi gọi Freya.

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
