# Clipboard: bốn dạng, một thứ tự ưu tiên

Một lần copy ghi nhiều dạng cùng lúc. Một lần paste đọc theo đúng thứ tự ưu tiên dưới đây, dạng đầu tiên đọc được và parse được thì thắng:

1. **JSON**, schema của chính app.
2. **HTML**.
3. **Markdown**.
4. **Plain text**.

Thứ tự này là hợp đồng, không phải chi tiết cài đặt: nó quyết định cái gì được coi là "đầy đủ nhất" khi nhiều nguồn cùng có mặt.

> Trạng thái: JSON trong HTML, HTML và plain text đã có, cùng parser HTML cho các tag phổ biến. Markdown và slot MIME riêng chưa có.

## Giới hạn của Freya hôm nay

`freya_core::data_transfer::DataFormat` là enum đóng:

```rust
pub enum DataFormat {
    Files, Text, Html, Rtf, Image, Audio,
}
```

Mỗi variant map sang một `TypeHint` của winit, và `TypeHint` cũng là enum đóng với đúng sáu variant đó. Không có MIME tuỳ biến, không có `text/markdown`. Đọc một dạng không có mặt thì `Clipboard::get` trả `Err(UnsupportedFormat)` ngay, không chờ timeout, nên chuỗi đọc tuần tự là rẻ.

Hệ quả: hôm nay chỉ có **hai slot text** là `text/html` và `text/plain`. JSON và Markdown chưa có slot riêng.

| | Hôm nay | Khi Freya mở custom MIME |
| --- | --- | --- |
| Copy ghi | `text/html` = markup + JSON trong attribute; `text/plain` = plain text | thêm slot JSON và slot `text/markdown` |
| Paste đọc | JSON trong HTML, rồi HTML, rồi plain text | JSON, rồi HTML, rồi Markdown, rồi plain text |

Khi có MIME riêng, `text/html` **vẫn được ghi**, vì nó phục vụ paste sang Word, Notion, trình duyệt. JSON chuyển sang slot riêng chứ không thay HTML.

## JSON là canonical, HTML là phong bì

Document format là JSON, dùng cho cả ba việc: lưu database, mang lossless qua clipboard, và import/export file. HTML chỉ là chỗ chứa:

```html
<div data-wysiwyg="{\"v\":1,\"blocks\":[...]}">
  <h1>...</h1>
  <p>...</p>
</div>
```

Bỏ JSON khỏi HTML thì paste nội bộ mất `lang` của code block, mất checklist checked, mất marks. Đó là lý do JSON phải nằm trong HTML ngay từ đầu, không phải đợi tới khi có MIME.

### Hình dạng envelope

```json
{
  "v": 1,
  "blocks": [
    {
      "id": "3f8a1c",
      "kind": "code",
      "attrs": { "lang": "rust" },
      "content": [
        { "text": "fn main() {}", "marks": [] },
        { "text": "ngon", "marks": [{ "type": "bold" }] }
      ]
    }
  ]
}
```

Năm quy ước:

- `attrs` biểu diễn **native**: `bool`, `number`, `string`, đúng ba shape của `AttrValue`.
- `marks` là mảng object có `type`, để sau này `link` mang thêm `href`, `color` mang thêm giá trị.
- `content` là mảng item, chừa sẵn nhánh `atom` cho inline node (mention, inline equation). Bản hiện tại chỉ ghi và đọc item `text`; gặp `atom` thì từ chối cả envelope để caller rơi xuống dạng thấp hơn.
- `v` là version. Version lạ thì từ chối, không đoán.
- `children` là mảng block con, cùng shape với một phần tử của `blocks`. Block không có con thì bỏ hẳn khóa, và khi đọc thì thiếu khóa nghĩa là không có con.

`id` có trên wire, nhưng paste phải **sinh id mới**: copy rồi paste trong cùng document sẽ trùng id nếu dùng lại.

### Codec tách khỏi carrier

Bốn hàm độc lập, không hàm nào biết tới clipboard:

```rust
Document -> String              // json
&str     -> Result<Document>    // json
Document -> String              // html, markup + attribute chứa json
Document -> String              // plain text, blank line giữa block
```

Carrier chỉ là chỗ nhét chuỗi. Hôm nay `TransferData::text(html).with(DataFormat::Html, ...)`, sau này thêm slot JSON. Codec viết một lần, sống cho cả database và clipboard.

## Ranh giới block khi đọc plain text

Plain text không có cấu trúc, nên luật phải suy ra từ chính text:

- một `\n` là **soft break trong cùng block**;
- một dòng trống, tức `\n\n`, là **block mới**.

Đối xứng với nó, plain text khi copy nối các block bằng `\n\n`. Nối bằng một `\n` sẽ làm hai paragraph copy ra paste lại thành một block.

Ngoại lệ duy nhất là block **verbatim**, tức block lưu source text như code, math, mermaid, terminal output, YAML frontmatter, verse. Với các kind này, `\n\n` là dữ liệu chứ không phải cấu trúc, nên toàn bộ text được chèn nguyên vào block, không tách. `BlockRule::is_verbatim` giữ thuộc tính đó; nó không nói gì về việc block được vẽ ra sao.

Ở mức Markdown, luật này không cần: fence ba dấu backtick đã là ranh giới rõ ràng, parser giữ nguyên nội dung trong fence thành một block.

## Markdown

Đọc markdown không cần MIME, vì nó là cách diễn giải chuỗi trong `text/plain`; nhưng ghi markdown ra slot riêng thì cần `text/markdown`. Vì vậy:

- **Hôm nay**: không đoán. Text có `# `, `- `, `> ` từ app khác dán vào sẽ thành text thô. Đoán theo nội dung sẽ biến một câu bình thường bắt đầu bằng `- ` thành list.
- **Sau này**: đọc `text/markdown` trước `text/plain`, không phải đoán.

## Việc chưa làm

- Slot JSON và `text/markdown` (chờ Freya mở `DataFormat`).
- Parser HTML đầy đủ: hôm nay chỉ đọc `h1`-`h6`, `p`, `div`, `blockquote`, `li`, `pre`, `br`, `strong`/`b`, `em`/`i`, `code`, `s`/`del`. Chỉ `blockquote` được lồng: một element block mở bên trong nó thành block con, còn mở bên trong một element block khác thì đóng element đó lại, nên `<div><p>a</p></div>` vẫn ra hai block như trước.
- Parser và writer Markdown.
