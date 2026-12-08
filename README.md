# Zalo Toast

[![CI](https://github.com/ngohuunam/zalo-toast/actions/workflows/ci.yml/badge.svg)](https://github.com/ngohuunam/zalo-toast/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/ngohuunam/zalo-toast)](https://github.com/ngohuunam/zalo-toast/releases)

**Thông báo Zalo dạng toast cho desktop Windows** — nhận tin nhắn Zalo theo thời gian thực từ một node [zrust](https://github.com/ngohuunam) qua giao thức zbus/1, hiển thị thành thẻ popup gọn ở góc màn hình, trả lời / react / trích dẫn ngay trên thẻ mà không cần mở ứng dụng Zalo.

Zalo Toast viết bằng **Rust** trên framework UI native [CPUI](https://github.com/DEEIX-AI/cpui) (render bằng CPU, không WebView, không GPU), thiết kế để chạy nền 24/7: nhẹ, không cướp focus khi tin đến, và mọi thao tác gửi đều có trạng thái rõ ràng.

## Tính năng

- **Toast thời gian thực**: thẻ popup neo góc dưới-phải vùng làm việc, tối đa 5 thẻ + bộ đếm tràn, nền trong suốt theo pixel, không cướp focus khi tin đến.
- **Trả lời ngay trên thẻ**: ô soạn thảo trong thẻ, Enter để gửi, đích trả lời luôn là đúng tài khoản / hội thoại của tin nguồn.
- **React & trích dẫn (quote)**: thả cảm xúc bằng bộ chọn icon (17 biểu tượng Zalo), trả lời kèm trích dẫn tin gốc có chip xem trước và nút hủy.
- **Tôn trọng trạng thái hội thoại**: khi node báo `can_reply = false` (nhóm bị khóa gửi, bị chặn), thẻ tự ẩn ô trả lời thay vì để gửi rồi lỗi; lỗi 119 từ Zalo được hiển thị nguyên văn kèm nút thử lại, bản nháp luôn được giữ.
- **Phân biệt lỗi gửi thật**: phản hồi `msgId = "0"` được xử lý là *không giao được* — không báo thành công giả, không xóa nháp.
- **Khay hệ thống**: chạy nền ở system tray, cửa sổ chính liệt kê 12 tin gần nhất, có chế độ `--demo` (không chạm mạng) và `--tray` (khởi động ẩn).
- **Tự cập nhật** (từ bản 0.1.2): app tự kiểm tra bản mới trên GitHub Releases lúc khởi động và mỗi 6 giờ, tải về, **kiểm tra SHA-256** rồi mới thay thế và khởi động lại; sai lệch hash hoặc tải lỗi thì giữ nguyên bản đang chạy.
- **Riêng tư theo thiết kế**: token nhà vận hành chỉ giữ trong RAM (không ghi đĩa, phải nhập lại mỗi lần khởi động); app chỉ lưu cursor đọc tin và hash chống trùng.

## Thông số & benchmark

Số liệu đo trên bản phát hành **v0.1.1** (build bằng GitHub Actions, `windows-latest`) và trên desktop Windows thực tế:

| Thông số | Giá trị |
| --- | --- |
| Kích thước executable | **7.006.208 byte (~6,7 MiB)** |
| Kích thước gói release (.zip) | **3.156.168 byte (~3,0 MiB)** |
| RAM khi chạy nền (idle) | **28–30 MB** |
| CPU khi idle | **~0%** |
| Bộ test tự động | **82 test pass, 0 fail** (60 library + 22 app/UI) trên Windows CI |
| Thẻ toast đồng thời | 5 thẻ + bộ đếm tràn, cuộn khi vượt vùng làm việc |
| Animation thẻ | vào 180 ms / ra 140 ms (tôn trọng reduced-motion của Windows) |
| Kết nối | SSE thời gian thực; tự nối lại với backoff 1s → 30s, dừng sau 8 lần rớt liên tiếp |
| Gửi trả lời | tối đa 4 lần thử với cùng khóa idempotency khi nội dung không đổi |

## Yêu cầu backend

Zalo Toast là app hiển thị — nó không tự nói chuyện với Zalo. Backend bắt buộc:

- **Một node [zrust](https://github.com/ngohuunam) đang chạy, phiên bản ≥ 0.22.4** (bản đầu tiên có đủ endpoint react/quote và cơ chế `provide`/`extra.interaction` cho trạng thái `can_reply`; node cũ hơn app vẫn chạy nhưng thẻ không tự ẩn ô trả lời khi hội thoại bị khóa/chặn).
- Node phục vụ **HTTP + SSE theo giao thức zbus/1**, có manifest `zrust-bus-manifest/1` để app tiền kiểm tra trước khi mở luồng sự kiện.
- **Ít nhất một tài khoản Zalo đã đăng nhập trên node** — app nghe tin của tài khoản đó.
- **Operator token** cấp cho app với đúng 3 capability: `data.read`, `data.events`, `zalo.act`.
- **Đường mạng** từ máy chạy app tới địa chỉ node (LAN, Tailscale, hoặc HTTPS; HTTP chỉ nên dùng trong mạng nội bộ tin cậy).
- Riêng tính năng tự cập nhật cần máy có internet tới `github.com` (API kiểm tra bản mới + tải asset phát hành).

## Cài đặt

1. Tải bản mới nhất tại [Releases](https://github.com/ngohuunam/zalo-toast/releases) và giải nén.
2. Chạy `ZaloToast.exe` (bản ≤ 0.1.1 tên `Zrust.NotifyCpui.exe`).

> **Lưu ý integrity của Windows:** hãy chạy app từ ổ **C:** (ví dụ để trong `%LOCALAPPDATA%\ZaloToast\`). Executable chạy từ ổ đĩa khác có thể bị Windows cấp mức integrity Low và bị từ chối biểu tượng khay hệ thống.

## Cách dùng

1. Nhập **địa chỉ node** zrust và **token nhà vận hành** (cần các quyền `data.read`, `data.events`, `zalo.act`), điền Account ID / Conversation ID nếu muốn lọc, nhấn **Kết nối**. App kiểm tra manifest của node trước khi mở luồng sự kiện.
2. Tin đến sẽ bật thẻ ở góc dưới-phải. Bấm vào thẻ để trả lời, react hoặc trích dẫn ngay tại chỗ. HTTP thành công nghĩa là node đã nhận yêu cầu gửi — không đồng nghĩa tin đã giao tận người nhận.
3. Đóng cửa sổ để ẩn vào khay; nhấp đúp biểu tượng khay để mở lại; chuột phải → **Thoát** để dừng hẳn.

## Kiến trúc

- `src/engine/` — engine kết nối zbus/1: HTTP client viết tay (HTTP/1.1 trên `TcpStream` + `rustls`, không redirect/proxy/cookie ngoài ý muốn, đóng socket để hủy ngay một SSE đang treo), kỷ luật cursor (chỉ commit sau khi xử lý frame thành công), chống trùng FIFO 4096, tiền kiểm tra manifest `zrust-bus-manifest/1`.
- `src/cards.rs` — state machine của thẻ toast, tách khỏi tầng UI.
- `src/app.rs`, `src/cards/` — giao diện CPUI: cửa sổ popup không viền topmost tự vẽ, khay hệ thống bằng `windows-sys`, bố cục đo từ layout thật (không ước lượng số dòng).
- `src/update.rs` — mô-đun tự cập nhật (0.1.2+): kiểm tra Releases API, so sánh semver, tải + kiểm SHA-256, thay exe an toàn và khởi động lại.

## Build từ mã nguồn

Trên Windows, tại thư mục này:

```powershell
# Build + test + deploy bản chạy được sang %LOCALAPPDATA%
./scripts/build.ps1 -Test
```

CI chạy `cargo test --release` trên `windows-latest` cho mọi push; release được tạo tự động khi đẩy tag `v*` (kèm kiểm tra tag khớp version trong `Cargo.toml`).

Phụ thuộc CPUI là git dependency ghim theo rev trên nhánh chính của upstream [DEEIX-AI/cpui](https://github.com/DEEIX-AI/cpui) (repo này bám HEAD upstream, không fork).

## Changelog

- **0.1.2** *(sắp phát hành)* — tự cập nhật từ GitHub Releases: kiểm tra lúc khởi động và mỗi 6 giờ, tải `ZaloToast.exe`, kiểm SHA-256 trước khi thay thế và khởi động lại.
- **0.1.1** — 2026-12-08 — react bằng bộ chọn icon và trả lời trích dẫn (quote); thẻ tôn trọng `can_reply` từ node (nhóm khóa / bị chặn), lỗi 119 hiển thị nguyên văn kèm thử lại; CI/CD bằng GitHub Actions và GitHub Release đầu tiên.
- **0.1.0** — 2026-12-06 — bản CPUI đầu tiên: toast tự vẽ không cướp focus, trả lời ngay trên thẻ, khay hệ thống, engine zbus/1 với kỷ luật cursor + chống trùng.

Chi tiết đầy đủ từng thay đổi: [CHANGELOG.md](CHANGELOG.md).

## Giới hạn hiện tại

- Thẻ toast chỉ hiển thị nhãn chữ cho media (`[Ảnh]`, `[File] <tên>`); xem ảnh/file mở rộng ngay trong thẻ đang được phát triển.
- Thẻ và bản nháp chỉ ở RAM: tắt app là mất.
- Chưa tích hợp Notification Center / Focus Assist của Windows; chưa có chữ ký số cho executable.
- Chưa tự khởi động cùng Windows.

Tài liệu chi tiết: [SPEC.md](SPEC.md) · [CHANGELOG.md](CHANGELOG.md)
