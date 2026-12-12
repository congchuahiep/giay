# Glossary

Các khái niệm của dự án

## Editor

- **Caret** - Con trỏ văn bản của người dùng, dùng để di chuyển và chọn văn bản.

- **Selection** - Trạng thái của con trỏ, bao gồm `anchor` và `focus`.
    - **`anchor`/`focus`.** - `anchor` là nơi bắt đầu kéo chọn, `focus` là nơi con trỏ nhấp nháy đang đứng
    - **Highlight** - Con trỏ đang chọn 1 vùng văn bản (tiếng Việt còn gọi là bôi đen), lúc này `focus` != `anchor`
    - **Collapse** - Con trỏ tại 1 vị trí, không có vùng văn bản nào được chọn (ngược lại với Hightlight), lúc này `focus` == `anchor`

- **Block** - Một khối trong document, nó có nhiều dạng khác nhau như: khối văn bản, khối heading, khối code, khối image,... Đối với các Block có chứa văn bản, nó sẽ chứa tập hợp các Inline

- **Id** - `BlockId` là UUID v7 sinh ra khi block được tạo và không đổi suốt đời block. Id không dùng để sắp thứ tự; thứ tự là thứ tự block trong cây.

- **BlockType** - Tên của loại block, ví dụ `paragraph`, `heading`, `list`. Là chuỗi chứ không phải enum, nên thêm một loại block không phải sửa `model`; `Document` không so tên loại nào, `view` so tên để chọn style.

- **Container** - Kind có `BlockRule::is_container`, tức là block chứa được block con bên trong. Con nằm trong `Block::children`, và thứ tự hiển thị là thứ tự trong cây. `quote` là container đầu tiên. Kind không phải container thì `Document::normalize` đưa các con ra ngoài, ngay sau block đó.

- **Path** - Vị trí của một block trong cây: mỗi cấp một chỉ số con, ví dụ `[0, 0]` là block con đầu của block gốc đầu. Hai path so sánh được theo thứ tự tài liệu, vì path của cha đứng trước path của con.

- **Attributes** - Dữ liệu riêng của từng block do loại block quy định, lưu trong `BlockAttrs` với ba dạng giá trị: cờ, số, chuỗi. Heading giữ `level`, list giữ `ordered`. Khóa do loại block đặt, nên một loại mới thêm khóa mà không phải sửa `model`.

- **Verbatim** - Kind lưu text nguyên văn: mọi ký tự trong block là dữ liệu, không phải cấu trúc. Code, math, mermaid, terminal output, YAML frontmatter và verse là verbatim. `BlockRule::is_verbatim` giữ thuộc tính này, nên `Schema` trả lời được câu "block này có nhận inline atom không": block verbatim thì không, vì một `@` trong đó chỉ là ký tự. Luật paste plain text sau này (xem [editor/clipboard.md](editor/clipboard.md)) cũng dùng cùng thuộc tính để không tách block verbatim ở dòng trống.

- **Schema** - Bảng luật của từng loại block, hiện chỉ có một luật: Enter giữ nguyên loại hay mở loại mặc định. Là dữ liệu trong `model`, `Editor` giữ nó, nên `editing` không phải `match` trên tên loại.

- **Block plugin** - Phần của một loại block nằm ngoài `editor`: element mà block được vẽ thành (`BlockPlugin::render`, bọc lấy paragraph mà editor đã gắn caret, selection và handler), luật `Schema` của loại đó (`BlockPlugin::rule`) và phím riêng (`BlockPlugin::on_key`). Mỗi loại một crate trong `crates/plugins`; `Registry` ở tầng `plugin` giữ một danh sách plugin và tra theo `BlockType`, loại không có plugin được vẽ như text trơn.

- **Atom plugin** - Phần của một loại inline atom nằm ngoài `editor`: element mà atom được vẽ thành (`AtomPlugin::render`), và `AtomType` mà nó nhận. Atom plugin cũng là một `Plugin`, nên cùng một plugin có thể vừa cung cấp atom, vừa nhận phím và vẽ overlay của riêng nó (mention làm cả ba).

- **Toolbar** - Crate `crates/toolbar`, thanh nút đặt trên block list. Nó biết các loại block cụ thể để đặt nút, còn tầng `editor` thì không biết loại nào.

- **Key plugin** - Trait `KeyPlugin` ở `input` cho phép plugin của block đang giữ caret xử lý phím trước bảng mặc định; plugin trả `false` thì phím rơi xuống bảng. Trait nằm ở `input` vì `input` không được import tầng trên, còn tầng `plugin` thì implement được nó.

- **Inline** - Một phần tử của block: hoặc `Inline::Text` (một `Run`), hoặc `Inline::Atom`. Block giữ `Vec<Inline>` theo thứ tự hiển thị.

- **Run** - Một Run là một đoạn văn bản trong model kèm các Mark, block gồm nhiều run, và không bao giờ có hai run cạnh nhau cùng marks. Trong code, một run là `InlineText`.

- **Atom** - Nội dung inline không có char riêng: mention, inline equation, footnote. Atom chiếm đúng một grapheme offset, trong `text` nó là `U+FFFC`, và trong `text_plain` nó là text mà người đọc thấy. Trong code, một atom là `InlineAtom`.
    - **Span** - Một đoạn text có style cố định (weight, slant, màu, gạch chân) mà `paragraph()` vẽ. Đổi `InlineText` thành `Span` bằng `run_span`.

    - **Mark** - Định dạng inline cho Run, ví dụ như **bold**, _italic_, <ins>underline</ins>,...

- **Document** - Document là một cấu trúc dữ liệu chứa các Block, là nguồn dữ liệu duy nhất của một lần sửa.

- **Preedit** - Chuỗi mà IME đang soạn dở (khi gõ Telex, bộ gõ đưa chữ nháp cho app), nó chỉ sống trong `Editor::preedit`, và **không bao giờ** vào `Document`

- **Editor** - Nguồn sự thật duy nhất của một phiên sửa: document, một selection, preedit, và cờ yêu cầu focus. Không có state selection riêng cho từng block, mỗi `BlockView` chỉ chiếu selection chung xuống block của mình.

- **Byte / char / grapheme / UTF-16 code unit** - Bốn cách đếm chuỗi ký tự, tham khảo thêm tại [editor/char-unit.md](editor/char-unit.md)

- **Kiến trúc 5 tầng** - `model` / `editing` / `input` / `plugin` / `view` và các luồng dữ liệu giữa chúng, xem [editor/architecture.md](editor/architecture.md)

- **Primitive** - Hàm sửa dữ liệu với đủ tham số, không đọc selection hay phím, mutation chỉ trên chính đối tượng đó và trả về kết quả có nghĩa; ví dụ `Block::toggle_mark(range, mark)` và `Block::insert_text(offset, text) -> GraphemeOffset`. Tương đương Slate: không tách riêng, vì `Transforms` của Slate vừa đọc selection vừa sửa node.

- **Command** - Hàm trên `Editor` biểu diễn một ý định của người dùng; nó đọc `selection`/`preedit`, ghép các primitive, và có thể đổi trạng thái phiên như `preedit` hay `focus_request`; ví dụ `Editor::toggle_mark(mark)`. Tương đương Slate: `Transforms`; tương đương ProseMirror: command.

- **Routing** - Bảng ánh xạ phím sang command trong `handle_key`, không chứa logic; một arm chỉ gọi đúng một command. Tương đương ProseMirror: `keymap`.

- **Ba tầng thao tác** - primitive / command / routing, cách chọn tầng khi thêm hành vi, xem [editor/operations.md](editor/operations.md)

## Freya
