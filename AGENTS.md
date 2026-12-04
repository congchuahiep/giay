Luôn áp dụng các luật sau:

- Không dùng em dash `—`, dùng `-` hoặc dấu phẩy.
- Doc comment và comment tiếng Anh.
- Trong một type: mỗi nhóm visibility một `impl` block riêng, theo thứ tự constructor, `pub`, `pub(crate)`, `pub(super)`, private; alphabet trong từng block.
- Chạy `bun run check` trước khi commit. Script `scripts/check-source.ts` kiểm luật `impl` và chiều phụ thuộc giữa ba tầng.
