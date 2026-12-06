# Zrust Notify CPUI — popup tự vẽ, bản Rust (bản so sánh thứ ba)

Biến thể thứ ba của **Zrust Notify**: cùng một engine kết nối zbus/1 và cùng kỷ luật popup tự vẽ như bản Go custom (`zrust-notify-custom`), nhưng viết bằng **Rust + CPUI** (framework UI native render bằng CPU, không GPU, không WebView). Mục đích duy nhất là **chạy song song với hai bản Go trên cùng một máy để so sánh cảm giác dùng thực tế**: độ nhẹ khi chạy nền 24/7, banner/thẻ chồng nhau, gõ trả lời tiếng Việt, và độ mượt của popup.

Engine (`src/engine/`) và state machine thẻ popup (`src/cards.rs`) được **port trung thực từ code Go** (`Core/` và `Popups/popups.go` của bản custom) cùng toàn bộ kịch bản test của chúng: kỷ luật cursor (chỉ commit sau khi xử lý frame thành công), chống trùng FIFO 4096, tiền kiểm tra manifest `zrust-bus-manifest/1`, nhãn media (`[Ảnh]`, `[File] <tên>`, …), gửi trả lời tối đa 4 lần với cùng `idem` khi nội dung không đổi, backoff 1s → 30s và dừng hẳn sau 8 lần rớt liên tiếp, 401/403 dừng và yêu cầu cấu hình lại. Đích trả lời nằm trong các trường riêng của engine trong `Message` — tầng UI không thể giả mạo.

## Khác gì so với hai bản Go

- **Không Windows toast, không WinRT/COM, không AUMID/CLSID** — giống bản Go custom: popup là cửa sổ CPUI không viền, topmost, neo góc dưới-phải vùng làm việc; tối đa **5 thẻ**, thẻ thứ 6 đến thì thẻ cũ nhất bị bỏ và chân stack hiện "+N tin nữa — mở app để xem"; thẻ mới nhất nằm dưới cùng.
- **Layout đo thật, nền trong suốt theo pixel**: CPUI đo nội dung text/xuống dòng/ô trả lời/lỗi gửi sau layout, không ước lượng số dòng. Từng thẻ có nền riêng; khoảng ngoài thẻ và khe hở để lộ desktop. Stack chỉ bị giới hạn bởi vùng làm việc thực (có lề), không còn trần 70% hoặc đuôi trống tối thiểu; nội dung vượt vùng khả dụng được cuộn, footer vẫn ở ngoài vùng cuộn.
- **Animation có reduced motion**: thẻ fade/slide ngang tối đa 12 logical pixel, entry cấu hình **180 ms**, exit **140 ms**. Snapshot exit còn vẽ nhưng không tương tác, cửa sổ chỉ đóng sau thẻ cuối. Khi Windows tắt animation/không đọc được tùy chọn, hoặc theme tắt motion, UI chuyển trạng thái ngay; các thời lượng trên là hằng số thiết kế, không phải số đo độ trễ desktop.
- **Popup hiện mà không cướp focus**: cửa sổ popup mở với `Options::focused(false)` — CPUI ánh xạ xuống `winit::WindowAttributes::with_active(false)` — nên thẻ tới không giật bàn phím khỏi app đang dùng. Bấm vào thẻ thì ô trả lời của thẻ đó được focus. (Bản Go custom gỡ `WS_EX_NOACTIVATE` bằng Win32 sau cú bấm đầu; bản này không có lớp style đó — xem mục chưa kiểm chứng.)
- **Khay hệ thống** là cửa sổ ẩn message-only bằng `windows-sys` trên thread riêng (cùng cách bản Go làm), vì vòng lặp sự kiện thuộc CPUI/winit. Crate `tray-icon` không được dùng: nó cần tự sở hữu vòng lặp sự kiện, không ghép được với runner của CPUI.
- **HTTP client viết tay** (HTTP/1.1 trên `TcpStream`/`rustls`) thay vì `ureq`: để giữ đúng ngữ nghĩa transport của bản Go (không redirect, không proxy từ env, không cookie jar) và quan trọng nhất là **đóng socket để ngắt ngay một SSE đang treo** — tương đương hủy context trong Go. JSON qua `serde_json`; không async runtime, mọi thứ chạy trên thread thường.

## Chạy song song ba bản để so sánh

Ba app **chạy đồng thời được** vì mọi định danh đã tách riêng:

| | Bản native (zrust `apps/notify`) | Bản custom (Go/Gio) | Bản CPUI (repo này) |
| --- | --- | --- | --- |
| Executable | `Zrust.Notify.exe` | `Zrust.NotifyCustom.exe` | `Zrust.NotifyCpui.exe` |
| Thư mục deploy + state | `%LOCALAPPDATA%\ZrustNotify` | `%LOCALAPPDATA%\ZrustNotifyCustom` | `%LOCALAPPDATA%\ZrustNotifyCpui` |
| Mutex single-instance | `Local\ZrustNotify.SingleInstance.v1` | `Local\ZrustNotifyCustom.SingleInstance.v1` | `Local\ZrustNotifyCpui.SingleInstance.v1` |
| Class cửa sổ khay ẩn | `ZrustNotifyWindow.v1` | `ZrustNotifyCustomWindow.v1` | `ZrustNotifyCpuiWindow.v1` |
| Tiêu đề cửa sổ / tooltip khay | "Zrust Notify" | "Zrust Notify Custom" | "Zrust Notify CPUI" |

Cả ba dùng **chung một địa chỉ node và một operator token** (token cần `data.read` + `data.events` + `zalo.act`, scope theo tài khoản được nghe). Mỗi app giữ cursor và state riêng trong thư mục của mình, nên cùng một tin nhắn sẽ hiện ở cả ba bản — đó là chủ đích để so sánh; đừng ngạc nhiên khi nhận thông báo trùng trong lúc thử.

**Quan trọng về integrity:** trên máy này, Windows chỉ cấp integrity Medium cho tiến trình khởi chạy từ **ổ C:**; executable trên ổ `D:` chạy ở mức **Low** và ở mức đó Windows từ chối thêm biểu tượng khay. Vì vậy `scripts/build.ps1` tự copy bản chạy được sang `%LOCALAPPDATA%\ZrustNotifyCpui\Zrust.NotifyCpui.exe` — **hãy chạy bản đó**. Bản này không đăng ký COM/AUMID nên khay là bề mặt duy nhất còn cần Medium.

## Cách dùng

1. Nhập địa chỉ node + token, điền Account ID / Conversation ID nếu muốn lọc, nhấn **Kết nối** (app kiểm tra manifest node trước khi mở SSE, như hai bản Go).
2. Tin đến sẽ bật thẻ popup ở góc dưới-phải. Bấm vào thẻ để gõ trả lời ngay trong thẻ, nhấn **Enter** hoặc nút **Gửi**. Đích trả lời luôn là đúng tài khoản/hội thoại của tin nguồn. HTTP thành công nghĩa là node đã nhận yêu cầu, không xác nhận đã giao tận người nhận.
3. Nút **Thử thông báo** (trong cửa sổ hoặc menu khay) tạo một thẻ demo; reply demo hoàn tất cục bộ, không gửi lên mạng. Nút **Tắt hết** ở chân popup xóa các thẻ, nháp và bộ đếm tràn hiện tại, nhưng thông báo đến sau vẫn hoạt động. Đóng cửa sổ popup cũng xóa stack, không mở lại thẻ cũ.
4. Cửa sổ chính có danh sách 12 tin gần nhất (chỉ trong RAM) và ô **Trả lời tin gần nhất** (Enter để gửi; gửi lỗi thì bản nháp được khôi phục vào ô và `idem` được giữ nguyên nếu nội dung không đổi).
5. Đóng cửa sổ / **Ẩn vào khay** để chạy nền; nhấp đúp biểu tượng khay để mở lại; menu chuột phải → **Thoát** để dừng. Chạy với `--demo` mở cửa sổ chính kèm một thẻ demo, không chạm mạng. Chạy với `--tray` khởi động ẩn ở khay.

Token chỉ ở RAM và ô nhập bị xóa sau khi tạo kết nối; khởi động lại phải nhập lại token. App lưu cursor mờ và hash chống trùng trong `%LOCALAPPDATA%\ZrustNotifyCpui\state`; không lưu token, nội dung chat hay bản nháp ra đĩa.

## Giới hạn của bản này (0.1.0, nói thẳng)

- **Chưa có thumbnail ảnh trong thẻ** — tin media hiện nhãn chữ do engine suy ra, giống hai bản Go. Vẽ ảnh thật là việc của vòng sau.
- **Thẻ chỉ ở RAM**: tắt app là mất thẻ và nháp chưa gửi.
- **Không tích hợp Notification Center / Focus Assist / Do Not Disturb**, không hiện trên màn hình khóa Windows hay desktop bảo mật (UAC).
- **Chiều cao đo từ layout cần vài frame để ổn định**; nội dung vượt vùng làm việc phải cuộn. Geometry dùng vùng làm việc do Win32 cung cấp, chưa có chọn monitor theo cửa sổ; kiểm tra offscreen không chứng minh hành vi multi-monitor/DPI thực.
- Chưa có tự chạy cùng Windows; build chưa được ký số.

## Build và kiểm tra

Trên Windows (tại thư mục này):

```powershell
# Build + test + tự deploy bản chạy được sang %LOCALAPPDATA%\ZrustNotifyCpui
./scripts/build.ps1 -Test
# Chạy bản đã deploy (Medium integrity, có khay)
& "$env:LOCALAPPDATA\ZrustNotifyCpui\Zrust.NotifyCpui.exe"
# Chạy ẩn ở khay / mở kèm thẻ demo
& "$env:LOCALAPPDATA\ZrustNotifyCpui\Zrust.NotifyCpui.exe" --tray
& "$env:LOCALAPPDATA\ZrustNotifyCpui\Zrust.NotifyCpui.exe" --demo
```

Đường cross-build trên VM Linux đã dùng **trước thay đổi popup này** (không chạy lại trong lần kiểm 2026-12-06):

```bash
./scripts/build-cross.sh   # cargo test (Linux) + build release x86_64-pc-windows-gnu
```

Toolchain cross nằm hoàn toàn trong `~/workspace/tools/`: rustup/cargo tại `~/workspace/tools/cargo`, target `x86_64-pc-windows-gnu`, linker/CC là **llvm-mingw** tại `~/workspace/tools/llvm-mingw` (khai báo trong `.cargo/config.toml` của repo). Không cài package hệ thống nào.

**Phụ thuộc CPUI — đường đã dùng:** dependency là **git dependency ghim ở rev `d16c826fe74e2052f20b3fea3c40a815176b21b3`** (nhánh dev của DEEIX-AI/cpui sau v0.1.3), KHÔNG phải crates.io `cpui = "0.1"`. Lý do: bản crates.io 0.1.3 **không có** `run_in_background`, `App::update` và `AppControl` — toàn bộ mô hình chạy nền ở khay mà app này cần; các API đó chỉ có ở nhánh dev (chính là bản nguồn đã review tại `~/workspace/cpui-review`). Khi CPUI phát hành bản crates.io mới có đủ API, nên chuyển dependency về crates.io.

## Đã kiểm chứng / chưa kiểm chứng

**Bằng chứng hiện tại — 2026-12-06, snapshot popup trên Windows:**

- `cargo test --locked --offline`: **37/37 test pass** (**29 library + 8 Windows UI**) trước các thay đổi settings độc lập trong working tree; `cargo fmt --check` pass. Trước commit kiểm lại **8/8 Windows UI** bằng `cargo test --locked --offline --bin zrust-notify-cpui` và format trên snapshot chính xác của staged tree trong `target/`, không lấy kết quả từ working tree đang được sửa đồng thời.
- 8 test mới dùng **CPUI offscreen + accessibility tree**: hai thẻ/nút đều được vẽ, footer khi overflow, alpha nền, geometry/scale, xuống dòng thật, Tắt hết/nhận tin mới, transition/reduced motion, và cửa sổ giữ thẻ cuối trong exit. Test UI last-card exit trở về sớm nếu Windows tắt animation; test transition thuần luôn kiểm cả motion/reduced motion. Đây không phải xác nhận GUI desktop trực tiếp.
- Không deploy, cài dependency hay tạo release mới. Kiến trúc/schema/ma trận sửa lỗi nằm trong [SPEC.md](SPEC.md), thay đổi trong [CHANGELOG.md](CHANGELOG.md).

Kiểm tra liên quan từ repo root khi working tree ổn định:

```powershell
cargo test --locked --offline --bin zrust-notify-cpui
cargo fmt --check
```

**Bằng chứng lịch sử — VM Linux, trước thay đổi popup (không đại diện build mới):**

- `cargo test`: **29/29 test pass** — engine (17: validation URL & token, preflight & các lỗi hợp đồng, degraded được cache + giữ prefix, 401/403/redirect không retry, streaming SSE từng mảnh 7 byte + dedupe + resume bằng cursor, callback lỗi thì frame được phát lại, biến thể xuống dòng SSE, `resync` dừng mà không nhảy cursor, định tuyến trả lời + idem + provenance, retry mạng cùng body, backoff & reset sau 60s ổn định, hủy stream đang treo, namespace state & file hỏng, cửa sổ dedupe 4096 & di trú state v1, cursor chứa token thì không ghi đĩa, frame quá cỡ, **11 ca nhãn media**) và thẻ popup (**12 test** port từ `popups_test.go`: thứ tự & id, trần 5 thẻ + bộ đếm tràn, dismiss, nháp sống sót, kỷ luật idem, gửi qua callback, lỗi giữ thẻ + nháp, demo không chạm mạng, clear/close, sự kiện on-change).
- `cargo build --release --target x86_64-pc-windows-gnu` thành công: exe **13,282,304** byte (~12.7 MiB; hai bản Go: 10,846,720 và 10,895,360 byte), sha256 **4253cf60e596bd7564af655280daa8a351da1283a749ec02a23db9a5376caba4**.
- `cargo fmt --check` sạch.

**Chưa kiểm chứng (cần desktop Windows thật):**

- Toàn bộ cảm giác dùng thật: popup nổi trên app fullscreen, không cướp focus khi thẻ tới, bấm vào thẻ rồi gõ ngay được, chồng 5 thẻ, khay + menu + nhấp đúp, single-instance chuyển tiếp.
- **Gõ tiếng Việt Unikey/IME trong ô trả lời CPUI** — CPUI đi qua giao diện IME của hệ điều hành theo thiết kế của framework, nhưng chưa xác nhận trực tiếp trong GUI Windows cho snapshot này.
- **Đường TLS thật**: HTTP client viết tay đã được test kỹ qua HTTP cục bộ (kể cả SSE chunked); nhánh rustls của nó mới chỉ biên dịch, chưa từng bắt tay TLS với node thật (hai bản Go dùng TLS của Go stdlib).
- Transparency/compositing và animation trên desktop thật; layout sau resize trên nhiều màn hình / scale khác 100%. Các con số 180/140 ms đã có test state machine, chưa đo độ mượt hoặc thời gian trình diễn thực.
