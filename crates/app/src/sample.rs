//! The sample bread article and the helpers that assemble it.

use block_heading::LEVEL as HEADING_LEVEL;
use block_list::CHECKED as LIST_CHECKED;
use editor::{
    Block, BlockAttrs, BlockData, Document, Editor, GraphemeOffset, Inline, InlineText, Marks,
    Point, Registry,
};
use mention::Person;

/// The two bread photographs in the sample document.
const BREAD_IMAGE: &str = "https://cdn2.tuoitre.vn/tcdulichtphcm/media/upload/1-2025/images/2025-03-25/1742898108-481231772_122140861622606002_6478007692031959728_n.jpg";
const BAKING_IMAGE: &str = "https://cellphones.com.vn/sforum/wp-content/uploads/2023/08/nuong-banh-mi-bang-lo-vi-song-1.jpg";

/// Builds the sample bread article editor using `registry`.
pub(crate) fn editor(registry: &Registry) -> Editor {
    let mut editor = Editor::new(sample_document(), registry.schema(block_paragraph::KIND));
    sample_quote(&mut editor);
    sample_callout(&mut editor);
    sample_image(&mut editor);
    editor
}

/// A paragraph holding the mention chip in the intro.
fn intro() -> BlockData {
    let bao = Person { id: "u_bao".to_string(), name: "Bảo".to_string() };
    let before = Inline::Text(InlineText::new(
        "Bánh mì Việt Nam là một ví dụ rõ nhất của sự giao thoa ẩm thực: một loại bánh mì Pháp du nhập, được người Việt cải biến để phù hợp nguyên liệu, khí hậu và khẩu vị địa phương. Từ những lò bánh mì đầu tiên thời Pháp thuộc đến những xe bánh mì rực đèn trước cổng trường, mỗi thế hệ lại thêm một cách làm mới, và chính những thay đổi nhỏ đó đã biến món ăn xa lạ thành biểu tượng quen thuộc. Người bạn sành ăn ",
        Marks::default(),
    ));
    let after = Inline::Text(InlineText::new(
        " của tôi thường nói rằng chỉ cần cắn một miếng là có thể nghe được cả tiếng giòn của vỏ bánh, bởi cấu trúc của ổ bánh và cách nướng đã kể gần hết câu chuyện.",
        Marks::default(),
    ));

    BlockData::new(block_paragraph::KIND, vec![before, Inline::Atom(mention::atom(&bao)), after])
}

/// A heading of `level` holding `text`.
fn heading(level: i64, text: &str) -> BlockData {
    BlockData::from_text(block_heading::KIND, text)
        .with_attrs(BlockAttrs::from_number(HEADING_LEVEL, level))
}

/// A paragraph block holding `text`.
fn paragraph(text: &str) -> BlockData {
    BlockData::from_text(block_paragraph::KIND, text)
}

/// A bullet item holding `text`.
fn bullet(text: &str) -> BlockData {
    BlockData::from_text(block_list::BULLET, text)
}

/// A numbered item holding `text`.
fn numbered(text: &str) -> BlockData {
    BlockData::from_text(block_list::NUMBERED, text)
}

/// A task item holding `text` and its checked state.
fn task(text: &str, checked: bool) -> BlockData {
    let block = BlockData::from_text(block_list::TASK, text);
    if checked { block.with_attrs(BlockAttrs::from_flag(LIST_CHECKED, true)) } else { block }
}

/// A quote block holding `text`.
fn quote(text: &str) -> BlockData {
    BlockData::from_text(block_quote::KIND, text)
}

/// A callout block with `text`, an icon and a color name.
fn callout(text: &str, icon: &str, color: &str) -> BlockData {
    BlockData::from_text(block_callout::KIND, text).with_attrs(
        BlockAttrs::from_text(block_callout::ICON, icon).with_text(block_callout::COLOR, color),
    )
}

/// An image block pointing at `src` with its caption visible.
fn image(src: &str) -> BlockData {
    BlockData::new(block_image::KIND, Vec::new()).with_attrs(
        BlockAttrs::from_text(block_image::SRC, src).with_flag(block_image::CAPTION_VISIBLE, true),
    )
}

/// The full bread article sample, with 50 blocks once captions exist.
fn sample_document() -> Document {
    Document::from_blocks([
        heading(1, "Bánh mì Việt Nam: vỏ giòn, ruột mềm và cả một bề dày văn hoá"),
        BlockData::new(block_toc::KIND, Vec::new()),
        intro(),
        image(BREAD_IMAGE),
        heading(2, "Từ ổ bánh mì Pháp đến biểu tượng Việt"),
        paragraph(
            "Bánh mì theo chân người Pháp vào Việt Nam từ thế kỷ XIX, nhưng nó không giữ nguyên hình dáng của chiếc baguette Pháp. Sự thay đổi bắt đầu từ những điều kiện rất thực tế: lò nướng nhỏ hơn, nguyên liệu khác đi và khẩu vị người ăn cũng khác.",
        ),
        paragraph(
            "Chiếc baguette Pháp vốn dài, vỏ dày và ruột đặc, phù hợp với cách ăn kèm bơ và phô mai. Khi vào bếp Việt, người thợ làm bánh nhỏ hơn, dùng ít bột hơn và điều chỉnh tỷ lệ nước để bánh chín nhanh trong lò củi. Kết quả là vỏ bánh mỏng và giòn hơn, còn ruột trở nên xốp nhẹ, đủ chỗ để kẹp nhiều loại nhân. Nhờ những thay đổi đó, bánh mì không còn là món ăn của một nền ẩm thực riêng lẻ mà dần hòa vào nhịp sống đường phố Việt Nam.",
        ),
        quote(
            "Một ổ bánh mì ngon trước hết phải nghe được bằng tai ở lớp vỏ, rồi mới cảm nhận được sự cân bằng ở phần nhân.",
        ),
        bullet(
            "Vỏ bánh mỏng, giòn và có màu vàng nâu; khi gõ nhẹ vào mặt bánh, tiếng vang rõ cho thấy bánh đã nướng đủ khô.",
        ),
        paragraph(
            "Phần ruột bên trong cần mềm, xốp và nhẹ. Nếu ruột quá đặc hoặc quá ướt, nhân sẽ bị chìm và chiếc bánh mất đi cảm giác cân bằng giữa vỏ và nhân.",
        ),
        bullet(
            "Bánh mì Sài Gòn thường được làm thành ổ nhỏ để vừa tay cầm, với lớp vỏ giòn và phần nhân phong phú gồm pate, thịt nguội, chả lụa, trứng và rau dưa.",
        ),
        bullet(
            "Bánh mì Hội An cũng nổi tiếng với ổ bánh nhỏ, vỏ giòn đặc trưng và cách kẹp nhân gọn gàng, vừa đủ để thực khách cảm nhận trọn vẹn từng lớp hương vị.",
        ),
        BlockData::new(block_divider::KIND, Vec::new()),
        heading(2, "Nguyên liệu và công thức cơ bản"),
        paragraph(
            "Bánh mì không đòi hỏi nhiều nguyên liệu, nhưng chỉ cần lệch tỷ lệ hoặc nhào sai cách là kết cấu sẽ thay đổi rõ rệt. Vì vậy, hiểu vai trò của từng thành phần quan trọng hơn việc nhớ một công thức cố định.",
        ),
        numbered(
            "Bột mì: chọn loại có hàm lượng protein vừa phải để bột đủ dai; nếu protein quá cao, bánh dễ trở nên cứng và khó nướng chín đều.",
        ),
        numbered(
            "Nước: chiếm khoảng 60 đến 65 phần trăm khối lượng bột, nhưng có thể thay đổi tùy loại bột và thời tiết vì nước quyết định độ ẩm của khối bột.",
        ),
        numbered(
            "Men nở: men tươi hoặc men khô với lượng vừa đủ giúp bột nở chậm và đều; men quá nhiều sẽ làm bánh có mùi chua và dễ xẹp.",
        ),
        numbered(
            "Muối: không chỉ tạo vị mà còn làm chặt cấu trúc gluten, nhờ đó bột giữ được hình dạng trong lúc ủ.",
        ),
        numbered(
            "Đường: một lượng nhỏ giúp men lên men hiệu quả và tạo màu vàng nâu cho vỏ bánh khi nướng.",
        ),
        callout(
            "Bí quyết làm bánh mì nằm ở sự cân bằng: bột đủ dai, nước đủ ẩm và thời gian ủ đủ dài.",
            "💡",
            "blue",
        ),
        paragraph(
            "Không nên nhào bột quá lâu chỉ để rút ngắn thời gian; thời gian ủ mới là bước quyết định gluten được sắp xếp đều hay không. Nếu bột quá khô, bánh sẽ dễ nứt; nếu quá ướt, bánh khó tạo hình và ruột dễ bị bết. Người làm bánh có kinh nghiệm thường đánh giá độ ẩm bằng cảm giác tay thay vì chỉ nhìn con số.",
        ),
        paragraph(
            "Tỷ lệ nước trong công thức không phải con số cố định vì bột mới xay hút ẩm khác với bột để lâu, và thời tiết nóng ẩm cũng làm khối bột nhão hơn. Vì vậy, nên điều chỉnh nước từ từ và quan sát kết cấu bột sau khi nhào: bột cần mịn, đàn hồi, không dính tay nhưng vẫn giữ cảm giác ẩm. Với bánh mì Việt Nam, khối bột thường ẩm hơn bánh mì Pháp truyền thống một chút, nhờ đó ruột bánh mềm và nhẹ hơn rõ rệt.",
        ),
        BlockData::from_text(
            block_code::KIND,
            "fn main() {\n    println!(\"Xin chào, bánh mì Việt Nam!\");\n}",
        )
        .with_attrs(BlockAttrs::from_text(block_code::LANGUAGE, "rust")),
        BlockData::new(block_divider::KIND, Vec::new()),
        heading(2, "Nhào, ủ và tạo hình"),
        paragraph(
            "Sau khi trộn, bột cần được nhào đến khi đủ dai, rồi nghỉ ở nơi ấm để men tạo ra hơi và làm bột nở. Đây là giai đoạn quyết định độ xốp của ruột bánh.",
        ),
        task("Cân nguyên liệu theo tỷ lệ đã chọn để kiểm soát độ ẩm của khối bột.", true),
        task("Nhào bột khoảng 8 đến 10 phút đến khi mặt bột mịn và không còn dính tay.", false),
        task("Ủ bột lần đầu khoảng 45 đến 60 phút ở nơi ấm để men làm việc ổn định.", false),
        task("Tạo hình ổ bánh và ủ lần hai khoảng 30 phút trước khi nướng.", false),
        paragraph(
            "Trong lúc ủ, gluten dần được hình thành và giữ khí do men tạo ra. Nếu ủ đủ lâu, bánh nở đều, ruột nhẹ và vỏ căng mịn; nếu ủ quá ngắn, bánh sẽ đặc và nặng, còn nếu ủ quá lâu, bột có thể bị chua hoặc xẹp sau khi nướng. Vì thời gian chỉ là gợi ý, nên quan sát mức nở của khối bột và điều chỉnh theo nhiệt độ phòng cũng như độ hoạt động của men.",
        ),
        paragraph(
            "Khi tạo hình, nên vuốt mặt bột căng nhẹ để khi nướng vỏ bánh căng đẹp và không bị rách. Đặt bánh lên khay có lót giấy nến hoặc vải, giữ khoảng cách giữa các ổ để chúng nở mà không dính vào nhau.",
        ),
        BlockData::new(block_divider::KIND, Vec::new()),
        heading(2, "Nướng bánh"),
        paragraph(
            "Nhiệt độ cao và hơi nước ảnh hưởng trực tiếp đến cấu trúc vỏ bánh, nên hai yếu tố này cần được kiểm soát ngay từ khi cho bánh vào lò.",
        ),
        bullet(
            "Làm nóng lò ở nhiệt độ cao trước khi cho bánh vào, khoảng 230 đến 250 độ C, để vỏ bánh bắt đầu đông cứng ngay khi gặp nhiệt.",
        ),
        bullet(
            "Xịt nước vào lò hoặc khay ngay khi cho bánh vào; hơi nước giúp tinh bột trên bề mặt bánh ẩm trở lại, nhờ đó vỏ bánh phồng và bóng hơn.",
        ),
        bullet(
            "Nướng đến khi vỏ vàng nâu đều và gõ nhẹ nghe tiếng rỗng, giòn; nếu vỏ còn nhạt hoặc tiếng đục thì bánh chưa chín hẳn.",
        ),
        image(BAKING_IMAGE),
        paragraph(
            "Khi bánh vừa ra khỏi lò, vỏ còn cứng và hơi nước bên trong đang bốc ra. Vì vậy, cần để bánh nghỉ vài phút trên giá cho hơi thoát hết; nếu đem cất ngay, hơi nước sẽ làm vỏ bánh mềm lại. Một ổ bánh đạt chuẩn phải tạo tiếng giòn ngay khi cắn miếng đầu tiên, sau đó mới đến vị béo của pate, vị mặn của thịt và vị chua nhẹ của rau dưa.",
        ),
        BlockData::new(block_divider::KIND, Vec::new()),
        heading(2, "Nhân bánh và cách thưởng thức"),
        paragraph(
            "Bánh mì Việt Nam đa dạng vì phần nhân thay đổi theo vùng, theo mùa và theo sở thích, nhưng cách sắp xếp nhân vẫn tuân theo một nguyên tắc chung: cân bằng độ ẩm, đạm và vị chua.",
        ),
        bullet(
            "Pate, bơ hoặc mayonnaise được phết mỏng để nhân bám vào ruột bánh và giữ độ ẩm cho món ăn.",
        ),
        bullet(
            "Thịt nguội, chả lụa, thịt nướng, cá hộp hoặc trứng ốp la tạo phần đạm đậm đà, quyết định hương vị chính của ổ bánh.",
        ),
        bullet(
            "Rau dưa, ngò rí, dưa leo, ớt và một chút nước tương hoặc nước mắm giúp món ăn thêm tươi mát và cân bằng vị.",
        ),
        paragraph(
            "Vì vậy, bánh mì chưa bao giờ là một món ăn cố định. Từ xe đẩy bình dân đến nhà hàng, từ bữa sáng vội vã đến món quà mang về, mỗi ổ bánh đều mang cá tính riêng của người làm và vùng đất. Chính sự linh hoạt đó đã biến một chiếc bánh du nhập thành biểu tượng rất Việt Nam.",
        ),
    ])
}

/// Move the block under the first callout into it, so the sample shows the
/// blocks a callout holds.
fn sample_callout(editor: &mut Editor) {
    let Some(index) =
        editor.document().blocks().iter().position(|block| block.kind() == block_callout::KIND)
    else {
        return;
    };
    let Some(child) = editor.document().blocks().get(index + 1).map(Block::id) else {
        return;
    };

    editor.place_caret(Point { block_id: child, index: GraphemeOffset::ZERO }, false);
    let mut tx = editor.transaction();
    tx.indent_at_selection();
}

/// Move the two blocks under the first quote into it, so the sample shows a
/// container.
fn sample_quote(editor: &mut Editor) {
    let Some(index) =
        editor.document().blocks().iter().position(|block| block.kind() == block_quote::KIND)
    else {
        return;
    };
    let Some(first) = editor.document().blocks().get(index + 1).map(Block::id) else {
        return;
    };
    let Some(second) = editor.document().blocks().get(index + 2).map(Block::id) else {
        return;
    };

    editor.place_caret(Point { block_id: first, index: GraphemeOffset::ZERO }, false);
    {
        let mut tx = editor.transaction();
        tx.indent_at_selection();
    }
    editor.place_caret(Point { block_id: second, index: GraphemeOffset::ZERO }, false);
    let mut tx = editor.transaction();
    tx.indent_at_selection();
}

/// Fill the caption child of each sample image.
fn sample_image(editor: &mut Editor) {
    const CAPTIONS: [&str; 2] = [
        "Bánh mì Việt Nam với vỏ bánh vàng giòn và phần nhân đầy đặn.",
        "Bánh mì nướng trong lò đến khi vỏ chuyển màu vàng nâu.",
    ];
    let captions = editor
        .document()
        .blocks()
        .iter()
        .filter(|block| block.kind() == block_image::KIND)
        .filter_map(|image| image.children().first().map(Block::id))
        .collect::<Vec<_>>();

    for (caption, text) in captions.into_iter().zip(CAPTIONS) {
        editor.place_caret(Point { block_id: caption, index: GraphemeOffset::ZERO }, false);
        let mut tx = editor.transaction();
        tx.insert_text_at_selection(text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sample_document_has_fifty_blocks() {
        let editor = editor(&crate::registry());

        assert_eq!(editor.document().block_ids().len(), 50);
    }
}
