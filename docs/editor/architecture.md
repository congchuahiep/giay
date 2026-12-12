# Năm tầng

| Tầng       | Được dùng                             | Trách nhiệm                                                              | Không được biết                                      |
| ---------- | ------------------------------------- | ------------------------------------------------------------------------ | ---------------------------------------------------- |
| `model/`   | không tầng nào (tầng đáy)             | văn bản là gì, loại block và attrs của nó, và bất biến của dữ liệu       | không biết caret, không biết Freya                   |
| `editing/` | `model`                               | ý định người dùng: selection, preedit, schema của loại block             | không import `input`, `plugin` hay `view`            |
| `input/`   | `editing`, `model`                    | biến input thành lệnh: bảng phím và click                                | không import `plugin` hay `view`                     |
| `plugin/`  | `input`, `editing`, `model`           | hợp đồng plugin: element của block và atom, luật schema, phím và overlay | không import `view`                                  |
| `view/`    | `plugin`, `input`, `editing`, `model` | dựng element Freya và vẽ, giữ sổ paragraph đã đo                       | không sửa document, không đổi đơn vị ngoài chỗ vẽ |

Năm luật này được kiểm bằng `bun run check` (`scripts/check-source.ts`), không phải bằng lời hứa:

- `model` không được nêu `crate::editing`, `crate::input`, `crate::plugin` hay `crate::view`.
- `editing` không được nêu `crate::input`, `crate::plugin` hay `crate::view`.
- `input` không được nêu `crate::plugin` hay `crate::view`, và không được gọi `.document()`: nó chỉ dùng method của `Editor`.
- `plugin` không được nêu `crate::view`.
- `view` không được nêu `Document`; nó nhận `Editor` từ app, đọc dữ liệu qua đó và không sửa gì.

Năm luật này chỉ áp cho code thật, không áp cho module `#[cfg(test)]`: test của `view` phải dựng được document để có fixture.

Workspace chia theo plugin: `crates/editor` giữ năm tầng và các trait `Plugin`, `BlockPlugin`, `AtomPlugin`; mỗi plugin là một crate trong `crates/plugins`; `crates/toolbar` là thanh nút; còn `crates/app` lắp registry, khởi tạo theme rồi mở cửa sổ. Plugin chỉ đi qua API công khai của `editor`, nên một loại block hay một loại atom mới không phải sửa tầng nào.

## Ba tầng dữ liệu: ai sở hữu cái gì

| Tầng | Sở hữu | Chỉ được làm | Không biết |
| --- | --- | --- | --- |
| `Block` | id, nội dung một block: inlines, kind, attrs | hàm đọc và constructor | selection, schema, block khác |
| `Document` | cây block, thứ tự | hàm đọc và constructor | selection, schema, focus |
| `Editor` | Document + selection + schema + preedit + focus | command, cả theo selection lẫn `_at`; giữ mọi thuật toán sửa | layout, element |

Ba luật:

1. `Block` và `Document` không có mutator. Field của chúng là `pub(crate)`, nên chỉ code trong crate chạm được, và chỉ `Editor` dùng. Public của `model` là kiểu dữ liệu, hàm đọc và constructor.
2. Command không hậu tố lấy đích từ selection (`toggle_mark`, `set_block_kind`); command có hậu tố `_at` nhận vị trí tường minh (`toggle_mark_at(block, range, mark)`, `set_block_attrs_at(block, attrs)`). Command `_at` không tự di chuyển selection: nó trả về vị trí sau khi sửa, caller gọi `place_caret_at` nếu muốn caret đi theo.
3. `input` chỉ gọi `Editor` (checker chặn `.document()`). `view` và plugin chỉ đọc, nên đọc qua `.document()` là hợp lệ.

Ba luồng đi xuyên năm tầng, vẽ theo dạng sequence cho dễ đọc.

## 1. Một lần gõ phím

```mermaid
sequenceDiagram
    autonumber
    actor User as Người dùng
    participant Ed as Editor
    participant Doc as Document và Block
    participant View as BlockView
    participant Skia as Freya / Skia

    User->>Ed: gõ một ký tự
    Ed->>Ed: place_caret_at kẹp offset theo grapheme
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
    participant Ed as Editor
    participant Doc as Document và Block
    participant Text as model/text.rs
    participant Skia as Freya / Skia

    Root->>View: mỗi block một BlockView
    View->>Ed: read(), lấy block của mình
    Ed-->>View: caret_offset_at, selection_range_at, preedit_at
    View->>Doc: text và inlines
    Doc-->>View: text và Inline của từng item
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
    participant Ed as Editor
    participant In as input

    User->>View: nhấn chuột trong một block
    View->>In: input::hit_test(holder, x, y)
    In->>Skia: cursor_index_at_point(x, y)
    Skia-->>In: offset UTF-16
    In->>Text: utf16_to_grapheme
    Text-->>In: offset grapheme
    In-->>View: offset grapheme
    View->>Ed: write() rồi place_caret_at(Point, extend)
    Ed->>Ed: clamped_at: kẹp index theo len_graphemes
    Ed-->>View: selection mới, preedit bị xoá
```

Mũi tên nào cũng mang đúng một đơn vị, và chỉ `view` với `input` được đổi đơn vị: xem [char-unit.md](char-unit.md). Ba tầng thao tác bên trong các luồng đó (primitive, command, routing): xem [operations.md](operations.md).
