# Kiến trúc 3 tầng

| Tầng | Được dùng | Không được biết |
| --- | --- | --- |
| `model/` | không tầng nào (tầng đáy) | Không biết caret, không biết Freya |
| `editing/` | `model` | Không import gì từ `ui/` |
| `ui/` | `editing`, và `model` để đọc dữ liệu (`Block`, `Run`, `Marks`) | Không nhận `Document`, chỉ đổi đơn vị grapheme sang UTF-16 |

Ba luật này được kiểm bằng `bun run check` (`scripts/check-source.ts`), không phải bằng lời hứa:

- `model` không được nêu `crate::editing` hay `crate::ui`.
- `editing` không được nêu `crate::ui`.
- `ui` không được nêu `Document`; nó nhận `DocumentEditor` từ `main`, và mọi thay đổi document phải đi qua đó.

Ba luồng đi xuyên ba tầng, vẽ theo dạng sequence cho dễ đọc.

## 1. Một lần gõ phím

```mermaid
sequenceDiagram
    autonumber
    actor User as Người dùng
    participant Ed as DocumentEditor
    participant Doc as Document và Block
    participant View as BlockView
    participant Skia as Freya / Skia

    User->>Ed: gõ một ký tự
    Ed->>Ed: place_caret kẹp offset theo grapheme
    Ed->>Doc: insert_text ở offset grapheme
    Doc->>Doc: đổi sang byte để chèn, sang char để gắn Marks
    Doc-->>Ed: offset mới sau khi chèn
    Ed-->>View: state đổi, seq tăng
    View->>View: grapheme_to_utf16 cho caret và highlight
    View->>Skia: paragraph() với offset UTF-16
    Skia-->>User: khung hình mới
```

## 2. Một khung hình được vẽ

```mermaid
sequenceDiagram
    autonumber
    participant Root as Editor
    participant View as BlockView
    participant Ed as DocumentEditor
    participant Doc as Document và Block
    participant Text as model/text.rs
    participant Skia as Freya / Skia

    Root->>View: mỗi block một BlockView
    View->>Ed: read(), lấy block của mình
    Ed-->>View: caret_offset_in, selection_range_in, preedit_in
    View->>Doc: plain_text và runs
    Doc-->>View: text và Marks của từng Run
    View->>Text: grapheme_to_utf16
    Text-->>View: offset UTF-16
    View->>Skia: paragraph() kèm holder
    Skia-->>View: SkParagraph được đo, ghi vào holder
    View-->>Root: element
```

## 3. Một cú click

```mermaid
sequenceDiagram
    autonumber
    actor User as Người dùng
    participant View as BlockView
    participant Skia as Freya / Skia
    participant Text as model/text.rs
    participant Ed as DocumentEditor

    User->>View: nhấn chuột trong một block
    View->>Skia: holder.read() rồi cursor_index_at_point(x, y)
    Skia-->>View: offset UTF-16
    View->>Text: utf16_to_grapheme
    Text-->>View: offset grapheme
    View->>Ed: write() rồi place_caret(Point, extend)
    Ed->>Ed: clamped: kẹp index theo len_graphemes
    Ed-->>View: selection mới, preedit bị xoá
```

Mũi tên nào cũng mang đúng một đơn vị, và chỉ `ui/` được đổi đơn vị: xem [char-unit.md](char-unit.md). Ba tầng thao tác bên trong các luồng đó (primitive, command, routing): xem [operations.md](operations.md).