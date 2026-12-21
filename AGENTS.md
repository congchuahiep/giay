Luôn áp dụng các luật sau:

- Không dùng em dash `—`, dùng `-` hoặc dấu phẩy.
- Doc comment và comment tiếng Anh.
- Doc comment mô tả chính thứ nó đứng trước: là gì, mang gì, ràng buộc nào là tính chất của dữ liệu. Không mô tả theo "ai dùng nó" hay "nó tồn tại để phục vụ hàm nào". Viết `width the text was laid out with`, không viết `width that vertical movement reads`. Ngắn, không kể chuyện, không nói tới tính năng tương lai.
- Trong `ui_behaviours`: mỗi behavior là hook `use_*` trả handle với cấu hình mặc định. Mọi tuỳ chọn optional đặt bằng method `with_<name>` trên handle, trả bản copy đã chỉnh, không gọi hook, không cấp phát, không mutate state dùng chung. Input bắt buộc vẫn là tham số của `use_*`; dữ liệu cho từng thao tác vẫn là tham số hoặc struct riêng.
- Trong một type: mỗi nhóm visibility một `impl` block riêng, theo thứ tự constructor, `pub`, `pub(crate)`, `pub(super)`, private; alphabet trong từng block.
- Chạy `bun run check` trước khi commit. Script `scripts/check-source.ts` kiểm luật `impl` trên toàn workspace và chiều phụ thuộc giữa năm tầng trong crate `editor`.
- Mỗi clone chạy một lần `git config core.hooksPath .githooks` để hook `pre-commit` tự chạy `cargo fmt --check`, `cargo test --workspace` và `bun run check`.
