# Glossary

Các khái niệm xuất hiện trong `crates/freya-wysiwyg`. Mỗi mục: từ → nghĩa một câu → tương đương bên React.

## Bản đồ file

| File                       | Thực thể                                     | Trách nhiệm                                      |
| -------------------------- | -------------------------------------------- | ------------------------------------------------ |
| `src/main.rs`              | `main`, `sample_document`                    | Mở cửa sổ, cấu hình winit, cung cấp document mẫu |
| `src/model/marks.rs`       | `Mark`, `Marks`                              | Định dạng inline: đậm, nghiêng, code, gạch ngang |
| `src/model/block.rs`       | `BlockId`, `BlockKind`, `Run`, `Block`       | Một block và các run bên trong nó                |
| `src/model/document.rs`    | `Document`, `char_to_utf16`, `utf16_to_char` | Danh sách block và các phép sửa xuyên block      |
| `src/editing/selection.rs` | `Point`, `Selection`                         | Caret và vùng chọn                               |
| `src/editing/motion.rs`    | `Motion`                                     | Một bước di chuyển caret                         |
| `src/editing/editor.rs`    | `DocumentEditor`                             | State của editor: document + selection + phím    |
| `src/ui/editor.rs`         | `Editor`                                     | Root: toolbar + danh sách block                  |
| `src/ui/block.rs`          | `BlockView`                                  | Vẽ một block: marker, span, caret, highlight     |
| `src/ui/span.rs`           | `run_span`                                   | Đổi `Run` thành `Span` để paragraph vẽ           |
| `src/ui/hit_test.rs`       | `hit_test`                                   | Đổi toạ độ click thành chỉ số ký tự              |

## Thuật ngữ

**Component (struct).** Một struct có `impl Component`, giữ props và có `render`; dùng khi subtree cần hooks, identity hoặc đăng ký state riêng — như `BlockView` và `Editor`.
Tương đương React: function component có `useState`/`useRef` bên trong.

**Component (hàm).** Một hàm thường trả `impl IntoElement`, không có hooks; dùng cho root hoặc helper không cần state — như `hint`, `sample_document`.
Tương đương React: một hàm trả JSX không gọi hook nào.

**DiffKey / KeyExt.** `DiffKey` là danh tính của element khi Freya so sánh cây cũ với cây mới; `KeyExt` là trait cho phép struct tự khai báo key của mình, và `render_key` trả key đó.
Tương đương React: prop `key`, và quy tắc key theo id chứ không theo vị trí.

**`use_state`.** Hook tạo state cục bộ của component và trả về handle `State<T>` (kiểu `Copy`, truyền vào closure không cần `clone`).
Tương đương React: `useState`.

**`State<T>`.** Handle `Copy` trỏ tới giá trị trong store của Freya; bản thân nó không phải giá trị, nên `Copy` và so sánh theo danh tính.
Tương đương React: cặp `[value, setValue]` gộp làm một, nhưng không có `setValue` riêng.

**`read()`.** Đọc giá trị **và** đăng ký component hiện tại làm subscriber, nên khi giá trị đổi thì component render lại.
Tương đương React: đọc state trong thân component (mọi lần đọc đều khiến component phụ thuộc state đó).

**`peek()`.** Đọc giá trị **không** đăng ký subscriber; dùng trong event handler hoặc khi chỉ cần snapshot.
Tương đương React: đọc từ `ref.current`, không tạo dependency.

**`write()`.** Trả guard cho phép sửa giá trị tại chỗ; sửa xong guard thả ra thì mọi subscriber được báo.
Tương đương React: gọi `setState`, nhưng sửa trực tiếp chứ không qua hàm setter.

**Subscription.** Việc một component đã `read()` một state; chỉ những component đã đọc mới render lại khi state đó đổi, không phải cả cây.
Tương đương React: quan hệ component ↔ context/store mà nó đọc, chỉ khác là Freya không render lại từ root.

**Holder.** `ParagraphHolder` là một ô chia sẻ: truyền nó vào `paragraph()` bằng `.holder(holder.read().clone())`, sau khi layout xong Freya ghi `SkParagraph` đã đo vào ô đó, và ta đọc lại bằng `holder.read().0.borrow()` để hỏi “toạ độ này ứng với ký tự nào” qua `cursor_index_at_point(x, y)`.
Tương đương React: `ref` — `.holder(holder.read().clone())` như `ref={ref}`, `holder.read().0.borrow()` như `ref.current`, `cursor_index_at_point(x, y)` như `caretRangeFromPoint(x, y)`.

**`Span`.** Một đoạn text có style cố định (weight, slant, màu, gạch chân) mà `paragraph()` vẽ; đổi `Run` thành `Span` bằng `run_span`.
Tương đương React: một `<span style={...}>`.

**`Run`.** Một đoạn text trong model kèm `Marks`; block gồm nhiều run, và không bao giờ có hai run cạnh nhau cùng marks.
Tương đương React: một phần tử trong mảng `children` đã được chuẩn hoá.

**`Marks`.** Tập định dạng inline (bool cho từng loại) gắn lên từng ký tự của một run; `Mark` là một loại đơn lẻ để bật/tắt.
Tương đương React: object `style`/`fontWeight` của một đoạn text.

**Tạo editing state.** Ở `ui/editor.rs`, state được tạo bằng `use_state(move || DocumentEditor::new(document))`; closure chỉ chạy một lần, lúc component mount.
Tương đương React: `useState(() => new EditorModel(doc))`.

## Chưa ghi ở đây

`preedit` (composition của IME), `anchor`/`focus` của selection, và khác biệt giữa char index và UTF-16 index nằm trong `src/editing/` và `src/model/document.rs`; sẽ bổ sung khi đọc tới hai file đó.
