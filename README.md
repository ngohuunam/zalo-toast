# Zrust Notify CPUI — popup tự vẽ, bản Rust (bản so sánh thứ ba)

Biến thể thứ ba của **Zrust Notify**: cùng một engine kết nối zbus/1 và cùng kỷ luật popup tự vẽ như bản Go custom (`zrust-notify-custom`), nhưng viết bằng **Rust + CPUI** (framework UI native render bằng CPU, không GPU, không WebView). Mục đích duy nhất là **chạy song song với hai bản Go trên cùng một máy để so sánh cảm giác dùng thực tế**: độ nhẹ khi chạy nền 24/7, banner/thẻ chồng nhau, gõ trả lời tiếng Việt, và độ mượt của popup.

Engine (`src/engine/`) và state machine thẻ popup (`src/cards.rs`) được **port trung thực từ code Go** (`Core/` và `Popups/popups.go` của bản custom) cùng toàn bộ kịch bản test của chúng: kỷ luật cursor (chỉ commit sau khi xử lý frame thành công), chống trùng FIFO 4096, tiền kiểm tra manifest `zrust-bus-manifest/1`, nhãn media (`[Ảnh]`, `[File] <tên>`, …), gửi trả lời tối đa 4 lần với cùng `idem` khi nội dung không đổi, backoff 1s → 30s và dừng hẳn sau 8 lần rớt liên tiếp, 401/403 dừng và yêu cầu cấu hình lại. Đích trả lời nằm trong các trường riêng của engine trong `Message` — tầng UI không thể giả mạo.

## Khác gì so với hai bản Go

- **Không Windows toast, không WinRT/COM, không AUMID/CLSID** — giống bản Go custom: popup là cửa sổ CPUI không viền, topmost, neo góc dưới-phải vùng làm việc; tối đa **5 thẻ hội thoại**, hội thoại thứ 6 đến thì thẻ cũ nhất bị bỏ và chân stack hiện "+N thẻ ngoài stack — mở app" (N là số thẻ/hội thoại bị cap bỏ, không phải số tin; chỉ mở form, không có history); thẻ mới nhất nằm dưới cùng.
- **Gom theo hội thoại, mặc định thu gọn**: tin cùng account + Conversation ID + loại user/group cập nhật một thẻ đang có, kể cả nhóm đổi người gửi; không gom theo tên hiển thị. Giữ vị trí/ID, nháp, focus và trạng thái mở rộng. Thẻ lưu đủ từng tin theo thứ tự nhận trong RAM. **Thu gọn** ban đầu hiện khoảng **5 tin mới nhất** trong vùng cuộn riêng, theo đúng thứ tự nhận; nhãn **+N tin cũ hơn — cuộn lên** báo các tin trước 5 preview cuối. Cuộn lên để xem đầy đủ các tin cũ; scrollbar native xuất hiện khi hover/cuộn, còn nhãn chỉ dẫn vẫn hiện khi idle. Mỗi tin tối đa **3 dòng đã wrap**, gồm tên người gửi của tin nhóm; nếu còn nội dung, dòng thứ ba kết thúc bằng **`...`**. Tin ngắn không thêm dấu cắt. Ô soạn và nút **Gửi/Thu gọn** được ẩn. Bấm thân thẻ để **mở rộng**: toàn bộ nội dung gốc nằm trong vùng lịch sử có scrollbar khi overflow, cao tối đa **240 logical px hoặc 30% chiều cao vùng làm việc** (lấy số nhỏ hơn); ô reply ở ngoài vùng cuộn này để còn chỗ cho toast khác. **Thu gọn** giữ nháp và lịch sử gốc. Cả hai mode dùng chung history scroll với trần **min(240 logical px, 30% logical work-area height)**; compact còn giới hạn theo chiều cao đo thật của 5 preview cuối, nên tin wrap/desktop thấp có thể hiện ít hơn 5 tin. Danh sách ngắn giữ chiều cao tự nhiên; không cắt dữ liệu Manager. Demo/ID thiếu không gom. Không có auto-dismiss timer. Chi tiết kiểm tra tại [docs/toast-layout.md](docs/toast-layout.md).
- **Tên người gửi và @mention dễ nhận diện**: tiêu đề thẻ in đậm; mỗi tin nhóm có tên người gửi in đậm bằng màu chữ chính. Mention in đậm màu xanh ngọc với nền nhấn nhẹ ở cả compact/expanded, không tạo thêm link hoặc đổi thao tác bấm thẻ. Metadata `payload.msg.mentions` giữ trọn tên nhiều từ và được chuyển từ UTF-16 sang byte UTF-8 an toàn; nếu node không gửi metadata, UI chỉ nhận diện phần `@tên` liền nhau, tránh địa chỉ email. Chưa xác minh node live có giữ metadata này; chi tiết/giới hạn tại [docs/toast-layout.md](docs/toast-layout.md).
- **Toast tự mờ khi không tương tác**: tin mới hoặc tin tiếp theo cùng hội thoại giữ thẻ rõ bình thường **7 giây**, sau đó nền còn **10% opacity**, chữ/nội dung còn **50% opacity**. Hover bất kỳ vùng nào trong thẻ khôi phục độ rõ; thẻ thu gọn tính lại **2 giây** từ lúc hết hover rồi mờ. Bấm mở rộng luôn giữ rõ dù chuột đã ra ngoài; Thu gọn giữ nháp và áp dụng lại quy tắc hover/2 giây. Timer riêng từng thẻ, vẫn hoạt động khi tắt animation và chỉ làm mờ, không xóa thẻ. Chi tiết và kiểm chứng tại [docs/toast-layout.md](docs/toast-layout.md).
- **Layout đo thật, nền trong suốt theo pixel**: CPUI đo nội dung text/xuống dòng/ô trả lời/lỗi gửi sau layout, không ước lượng số dòng. Từng thẻ có nền riêng; khoảng ngoài thẻ và khe hở để lộ desktop. Stack chỉ bị giới hạn bởi vùng làm việc thực (có lề), không còn trần 70% hoặc đuôi trống tối thiểu; nội dung vượt vùng khả dụng được cuộn, footer vẫn ở ngoài vùng cuộn. Nút **Tắt hết** giữ nguyên vị trí; riêng cụm toast nâng thêm **42 logical px so với bản nâng 1,5 lần chiều cao nút**, theo đường đỏ trong ảnh yêu cầu ngày 2026-12-07. Khe tới hàng nút là `6 + 1,5 × chiều cao nút + 42` logical px (theme mặc định nút 32 logical px: khe **96 logical px**, trước đó 54).
- **Animation có reduced motion**: thẻ fade/slide ngang tối đa 12 logical pixel, entry cấu hình **180 ms**, exit **140 ms**. Chuyển rõ ↔ mờ cũng có fade hai chiều: **180 ms** giữa hai mức cuối, đổi hướng từ opacity đang hiển thị khi hover/tin mới. Mở rộng ↔ thu gọn nội suy chiều cao đo thật, gồm cả vị trí toast kế tiếp và kích thước popup; mốc **180 ms cho thay đổi 200 logical px**, quãng ngắn hơn kết thúc sớm hơn. Snapshot exit còn vẽ nhưng không tương tác, cửa sổ chỉ đóng sau thẻ cuối. Khi Windows tắt animation/không đọc được tùy chọn, hoặc theme tắt motion, UI chuyển trạng thái ngay; các thời lượng trên là hằng số thiết kế, không phải số đo độ trễ desktop.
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
| Tiêu đề cửa sổ / tooltip khay | "Zrust Notify" | "Zrust Notify Custom" | "Zrust Notify CPUI v0.1.0" (tooltip thêm hướng dẫn nhấp đúp) |

Cả ba dùng **chung một địa chỉ node và một operator token** (token cần `data.read` + `data.events` + `zalo.act`, scope theo tài khoản được nghe). Mỗi app giữ cursor và state riêng trong thư mục của mình, nên cùng một tin nhắn sẽ hiện ở cả ba bản — đó là chủ đích để so sánh; đừng ngạc nhiên khi nhận thông báo trùng trong lúc thử.

**Quan trọng về integrity:** trên máy này, Windows chỉ cấp integrity Medium cho tiến trình khởi chạy từ **ổ C:**; executable trên ổ `D:` chạy ở mức **Low** và ở mức đó Windows từ chối thêm biểu tượng khay. Vì vậy `scripts/build.ps1` tự copy bản chạy được sang `%LOCALAPPDATA%\ZrustNotifyCpui\Zrust.NotifyCpui.exe` — **hãy chạy bản đó**. Bản này không đăng ký COM/AUMID nên khay là bề mặt duy nhất còn cần Medium.

## Cách dùng

1. Nhập địa chỉ node + token, điền Account ID / Conversation ID nếu muốn lọc, nhấn **Kết nối** (app kiểm tra manifest node trước khi mở SSE, như hai bản Go).
2. Tin đến sẽ bật thẻ popup thu gọn ở góc dưới-phải; tin tiếp theo cùng hội thoại cập nhật thẻ đó, không tăng overflow. Thẻ thu gọn ban đầu hiện khoảng 5 preview mới nhất, tối đa 3 dòng mỗi tin; dấu `...` báo phần text còn lại, còn nhãn tin cũ/scrollbar báo lịch sử phía trên. Cuộn lên trong thân thẻ để xem các tin cũ; bấm nội dung để đọc đủ text trong vùng cuộn có giới hạn chiều cao, mở input và focus ô nhập, nhấn **Enter** hoặc **Gửi**. Nút đóng/Gửi/Thu gọn không kích hoạt thao tác bấm thẻ hay mở chat bên ngoài. Đích trả lời luôn là đúng tài khoản/hội thoại của tin nguồn. HTTP thành công nghĩa là node đã nhận yêu cầu, không xác nhận đã giao tận người nhận. Nếu có tin mới trong lúc gửi, thẻ và lịch sử vẫn giữ; nếu nháp trong editor khác bản đã gửi (kể cả sửa trong cùng frame), UI ghi buffer đó vào Manager trước khi đánh giá kết quả gửi, nên thẻ giữ lại về Idle, nháp được bảo toàn và lần gửi tiếp dùng idem mới. Thẻ chỉ tự xóa khi send thành công, không có tin mới và nháp vẫn đúng như bản đã gửi.
3. Nút **Thử thông báo** (trong cửa sổ hoặc menu khay) tạo một thẻ demo; reply demo hoàn tất cục bộ, không gửi lên mạng. Nút **Tắt hết** ở chân popup xóa các thẻ, nháp và bộ đếm tràn hiện tại, nhưng thông báo đến sau vẫn hoạt động. Đóng cửa sổ popup cũng xóa stack, không mở lại thẻ cũ.
4. Cửa sổ chính chỉ còn form kết nối, lưu/nạp `.env`, chọn màn hình thông báo, status và các nút demo/khay; **không còn danh sách tin gần đây hoặc ô trả lời inline**. Trả lời trực tiếp trên popup như trước.
5. **Chuyển màn hình thông báo:** bấm nút trong form hoặc menu chuột phải khay → **Chuyển màn hình thông báo**. Với hai màn hình, mỗi lần bấm chuyển sang màn hình còn lại; thẻ, nháp và trạng thái mở rộng đang có được giữ nguyên. Popup đang hiện và tin đến sau đều dùng màn hình mới. Bấm **Lưu .env** để nhớ lựa chọn; màn hình đã chọn bị ngắt thì app quay về màn hình chính. Lựa chọn nằm trong key `ZRUST_NOTIFY_MONITOR` (rỗng = màn hình chính).
6. Đóng cửa sổ / **Ẩn vào khay** để chạy nền; nhấp đúp biểu tượng khay để mở lại; menu chuột phải → **Thoát** để dừng. Dòng đầu menu khay hiển thị **Zrust Notify CPUI v0.1.0** ở trạng thái chỉ đọc; cùng version có trên heading form, tiêu đề cửa sổ và tooltip khay. Version lấy từ `Cargo.toml` qua `CARGO_PKG_VERSION`, không khai báo số riêng trong UI. Chạy với `--demo` mở cửa sổ chính kèm một thẻ demo, không chạm mạng. Chạy với `--tray` khởi động ẩn ở khay.

### Lưu/nạp credential `.env`

- Nhập form rồi bấm **Lưu .env** trước hoặc sau kết nối. File luôn ở **cạnh executable thực đang chạy**, không theo working directory: bản deploy dùng `%LOCALAPPDATA%\ZrustNotifyCpui\.env`; bản `dist` dùng `D:\Code\zrust-notify-cpui\dist\.env`. Đường dẫn cụ thể hiện trên form. Có thể copy `.env.example` cạnh executable rồi đổi tên thành `.env`.
- Startup tự nạp file cạnh executable. Nếu `.env` có địa chỉ node và token, app **tự kết nối ẩn**: không mở cửa sổ chính; sau khi luồng SSE nhận tin mở được, app gửi **một thông báo system tray** xác nhận thành công. Account ID/Conversation ID vẫn được để trống. File thiếu, thiếu node/token, cấu hình lỗi hoặc kết nối ban đầu thất bại sẽ mở form để xử lý; khay bị từ chối thì luôn mở form. Chạy `--demo` không tự kết nối; `--tray` vẫn ẩn khi không có đủ credentials. **Nạp .env** mở hộp chọn file native để chọn `.env` có sẵn ở bất kỳ thư mục nào (không lọc extension, nên chọn được dotfile `.env`). Hủy/không chọn file giữ nguyên form; file thiếu, lỗi đọc/UTF-8 hoặc cú pháp báo lỗi không kèm credential và không nạp một phần.
- **Lưu .env** vẫn ghi vào đường dẫn cạnh executable đang hiện trên form, **không ghi đè file vừa chọn để nạp**; gồm token, hai ID, lựa chọn HTTP và màn hình. Muốn dùng file vừa chọn ở lần mở app sau, bấm Lưu .env. Nạp/lưu không đổi session đang kết nối; bấm **Kết nối** để áp dụng cấu hình mới.
- Token vẫn được che và giữ trong RAM sau kết nối để có thể lưu/reconnect. Chỉ bấm **Lưu .env** mới ghi ra đĩa; token trong file là **plaintext, không mã hóa**. Dùng thư mục cá nhân có quyền truy cập phù hợp, không chia sẻ/in nội dung file. Unix tạo file mode `0600`; Windows dùng ACL kế thừa của thư mục đích.
- Sáu key là `ZRUST_NOTIFY_NODE_URL`, `ZRUST_NOTIFY_TOKEN`, `ZRUST_NOTIFY_ACCOUNT_ID`, `ZRUST_NOTIFY_CONVERSATION_ID`, `ZRUST_NOTIFY_TRUST_PRIVATE_HTTP` (`true`/`false`), `ZRUST_NOTIFY_MONITOR` (tên thiết bị như `\\.\DISPLAY2`; rỗng = màn hình chính). Dùng UTF-8/quoted strings; không nội suy `$VAR` hay nạp từ process environment. Quy tắc đầy đủ xem [SPEC.md](SPEC.md).
- Lưu giữ nguyên dòng/biến ngoài sáu key app (thêm newline nếu dòng cuối chưa có); key app trùng được gom về một giá trị. File hỏng ở key app, UTF-8 sai hoặc lỗi quyền sẽ báo lỗi không kèm credential, không nạp một phần/ghi đè. File thiếu giữ form hiện tại. Không sửa file đồng thời từ app khác.
- Git bỏ qua `.env` và `.env.*` kể cả file tạm; `.env.example` không chứa credential vẫn được track. Ignore chỉ bảo vệ trong repo này, không ngăn backup hoặc app khác đọc file.

Cursor mờ và hash chống trùng vẫn ở `%LOCALAPPDATA%\ZrustNotifyCpui\state`, tách khỏi `.env`; không lưu nội dung chat hoặc bản nháp ra đĩa.

## Đo CPU/RAM live trên Windows

Khi app đang chạy, mở PowerShell riêng và chạy bộ đo ngoài app (không cần build/restart):

```powershell
powershell.exe -NoProfile -ExecutionPolicy Bypass -File D:/Code/zrust-notify-cpui/scripts/monitor-resources.ps1
# Nếu có nhiều bản chạy: chọn PID; lấy hữu hạn 5 mẫu để kiểm nhanh.
powershell.exe -NoProfile -ExecutionPolicy Bypass -File D:/Code/zrust-notify-cpui/scripts/monitor-resources.ps1 -ProcessId 15632 -Samples 5
```

Thay `15632` bằng PID hiện tại. Mặc định nhận cả tên Cargo `zrust-notify-cpui` và bản deploy `Zrust.NotifyCpui`; tên trùng yêu cầu chọn PID. Mỗi khoảng 1 giây hiện CPU theo delta thời gian thực, chia cho số logical CPU, và RAM Working Set MiB (resident, gồm trang shared). Ctrl+C dừng monitor; target thoát thì monitor cũng dừng, không restart app. [Hướng dẫn/định nghĩa/kiểm chứng](docs/resource-monitor.md) có cách chọn tên, đổi chu kỳ và kiểm tra lỗi.

2026-12-06: **6/6 scoped checks của script pass**, độc lập các Rust tests bên dưới. App đang chạy PID 15632 lúc 12:30:34–12:30:36 ghi 3 mẫu **CPU 0,00%, RAM 29,30–29,31 MiB** trên máy 4 logical CPU; đây là snapshot không tương tác UI, không phải benchmark workload. Chưa đo GPU/I/O hoặc overhead monitor.

## Giới hạn của bản này (0.1.0, nói thẳng)

- **Chưa có thumbnail ảnh trong thẻ** — tin media hiện nhãn chữ do engine suy ra, giống hai bản Go. Vẽ ảnh thật là việc của vòng sau.
- **Thẻ chỉ ở RAM, lịch sử không có trần**: giữ đủ mọi tin trong đời thẻ; RAM tăng theo số tin/nội dung. Lịch sử là `Arc<Vec<Message>>` copy-on-write, nên snapshot/toast mỗi frame chỉ clone metadata và Message mới nhất của từng card, không clone toàn bộ lịch sử; chi phí O(số card), không O(số tin đã giữ). Chi phí clone lớn xảy ra một lần khi tin mới đến nếu snapshot/UI còn giữ bản trước, tức tổng công copy tăng theo bình phương độ dài lịch sử của thẻ active. Compact chỉ cắt phần trình bày mỗi tin thành tối đa 3 dòng, giới hạn viewport khoảng 5 preview cuối và ẩn input; cuộn vẫn đọc được mọi entry, dữ liệu tin không bị cắt. Dismiss, gửi thành công khi không có tin/nháp mới, Tắt hết, disconnect, vượt cap 5 hội thoại hoặc tắt app sẽ bỏ lịch sử và nháp của thẻ.
- **Không tích hợp Notification Center / Focus Assist / Do Not Disturb**, không hiện trên màn hình khóa Windows hay desktop bảo mật (UAC).
- **Chiều cao đo từ layout cần vài frame để ổn định**; nội dung vượt vùng làm việc phải cuộn. Geometry dùng vùng làm việc của màn hình đang chọn (`EnumDisplayMonitors`/`GetMonitorInfoW`), không chọn màn hình theo từng cửa sổ; kiểm tra offscreen không chứng minh vị trí/DPI thực khi chuyển giữa hai màn hình khác scale.
- Chưa có tự chạy cùng Windows; build chưa được ký số.

## Kế hoạch phát triển chưa triển khai

[Reaction và reply/quote từng tin](docs/message-actions-plan.md) ghi kế hoạch cho toast một tin và toast gom nhiều tin, dữ liệu đầu vào còn thiếu, contract zbus cần xác minh, các trở ngại về target/retry/completion và matrix nghiệm thu. Hiện app chỉ gửi text vào hội thoại; chưa có reaction hoặc quoted reply. Kế hoạch bắt đầu bằng xác minh backend/metadata, không coi API ở repo tham chiếu là contract node đang chạy.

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

**Kiểm mới trước commit, 2026-12-07, Windows MSVC: 51/51 scoped tests passing** = app/offscreen + helpers **38** + winutil **3** + settings **9** + engine SSE streaming **1**, không failed/ignored; `cargo check` và `cargo fmt --check` exit0. Đây là lần kiểm mới cho source chọn màn hình/tự kết nối ẩn/version/clearance; **89/89 bên dưới là bằng chứng đợt triển khai trước**. [Lệnh và giới hạn](docs/toast-layout.md#kiểm-mới-trước-commit-monitorstartupversion--2026-12-07). Không full suite hoặc build release lại/deploy/restart app; chưa GUI/tray balloon/node live, mixed-DPI hoặc GNU/Linux/macOS. Package vẫn **0.1.0**; reaction/quoted reply vẫn chỉ là kế hoạch.

**Chọn màn hình + tự kết nối ẩn, 2026-12-07, Windows MSVC: 89/89 scoped Rust tests passing** = app/offscreen + winutil **41** + settings **9** + engine **18** + cards **21**; không failed/ignored. App tests kiểm startup chỉ arm khi file `.env` có node+token (IDs được trống), thiếu file/lỗi cú pháp không dùng lại form cũ, `--demo` không tự kết nối, tray lỗi mở form; thông báo thành công chỉ phát một lần sau đúng epoch khi SSE `Connected to the message bus.`, lỗi/stale/manual không kích hoạt lại; chuyển màn hình giữ nguyên thẻ/nháp/expand/editor. Winutil tests enumerate màn hình thật, kiểm work-area/primary/cycle/fallback và gửi message tới message-only window đúng cách tray dùng. `cargo fmt --check`, `cargo check` pass. Release Windows MSVC locked/offline **exit0, 9 phút 59 giây** (build sạch target mới); artifact `D:/Code/zrust-notify-cpui/target/monitor-autoconnect/release/zrust-notify-cpui.exe`, **6.573.056 byte**, timestamp **2026-12-07 09:52:16 +07:00**, SHA256 `b27bb53ee7a671871a4716853674bf1a9e2b1997d260882ba7cdc8efc5b445db`. Output `target/settings-final/release` bị executable đang chạy khóa (os error 5) nên không kill app, dùng output riêng. **Chưa deploy/restart**: đóng bản cũ bằng **Thoát** rồi mở executable mới và copy `.env` cạnh nó để dùng. Chưa kiểm hai màn hình khác DPI thực, thông báo khay native, node live, GNU cross-build/Linux/macOS; không full suite. Package vẫn **0.1.0**. [Lệnh và giới hạn](docs/toast-layout.md#chọn-màn-hình-và-tự-kết-nối-ẩn--2026-12-07).

**Nâng tới đường đỏ + version, 2026-12-07, Windows MSVC: 33/33 scoped app/offscreen + helper tests passing**, không failed/ignored, execution **9,58 giây** theo Cargo. Khe tới footer **96/120 logical px** với nút32/48; footer giữ nguyên anchor desktop, vùng trống alpha0 và heading version đúng Cargo. Release locked/offline **exit0, 19,51 giây**; bản mới **6.560.768 byte** tại `D:/Code/zrust-notify-cpui/target/settings-final/release/zrust-notify-cpui.exe`, mới hơn source. `.env` có sẵn cạnh bản mới byte-identical với cạnh app đang chạy; không sửa/copy credential. Format/whitespace checks pass. Chưa restart/deploy app; dùng menu **Thoát** đóng bản cũ rồi mở executable mới để nhận thay đổi. [Lệnh, correction assertion và giới hạn](docs/toast-layout.md#nâng-tới-đường-đỏ-và-hiển-thị-version--2026-12-07). Chưa kiểm GUI/menu native hoặc DPI/multi-monitor, GNU cross-build và Linux/macOS; không full suite. Package vẫn **0.1.0**; các bằng chứng tiếp theo là lịch sử.

**Lịch sử — release bản sửa toast, 2026-12-07:** Windows MSVC `cargo build --release --locked --offline` exit0, Cargo báo **41,59 giây**; executable mới `D:/Code/zrust-notify-cpui/target/release/zrust-notify-cpui.exe`, **6.558.208 byte**. Đã sao chép nguyên `.env` từ cạnh app đang chạy (`target/settings-final/release/.env`) sang cạnh executable mới; kiểm SHA256 cho kết quả byte-identical, không ghi đè file gốc hoặc hiển thị credential. Cả hai file trong `target/` bị Git ignore. Chưa restart/deploy app; muốn dùng bản sửa cần đóng bản cũ rồi mở executable mới. [Lệnh tái lập/giới hạn](docs/toast-layout.md#release-giữ-credential--2026-12-07). Source không đổi từ lần **33/33** tests bên dưới nên không chạy lại tests trong đợt build này.

**Lịch sử — kiểm tests trước release, nâng riêng cụm toast, 2026-12-07, Windows MSVC: 33/33 scoped app/offscreen + helper tests passing**, không failed/ignored; debug build và format check exit0. Regression kiểm nút cao 32/48 logical px giữ đúng vị trí desktop, khe tăng đúng 1,5 lần chiều cao nút và vùng trống alpha0; đã xem ảnh render offscreen. Test clamp cũ đã được người dùng cho phép trừ riêng khoảng trống mới, giữ ngưỡng 200 logical px và các kiểm tra preview/nội dung/nút đóng. [Lệnh và giới hạn](docs/toast-layout.md#khoảng-trống-dưới-cụm-toast) ghi rõ lần fail trước/sau. Windows GNU dùng cùng source nhưng chưa cross-build; không full suite, release build/deploy/restart app hoặc kiểm GUI/DPI/click-through thật. Package vẫn 0.1.0.

**Lịch sử — kiểm chứng chung trước commit, 2026-12-07, Windows MSVC: 71/71 scoped Rust tests passing** = app/offscreen + helpers **32** + engine **18** + cards **21**, không failed/ignored; `cargo check` và `cargo fmt --check` exit0. Đây là lần chạy mới cho source sender/@mention + idle fade + height animation; các kết quả bên dưới là bằng chứng lịch sử theo từng đợt. [Lệnh tái lập và giới hạn](docs/toast-layout.md) ghi rõ phạm vi. Không full suite; settings/resource-monitor không đổi nên không chạy lại. Chưa kiểm GUI/node live, GNU cross-build hoặc library Linux/macOS; không build release lại/deploy/restart app. Package vẫn **0.1.0**.

**Fade/height animation, 2026-12-07, Windows MSVC: 32/32 scoped app/offscreen + helper tests passing**, không failed/ignored; không phải full suite. Clock giả/pixel kiểm fade hai chiều, hover đảo chiều và incoming khôi phục; layout height mở/thu gọn/đảo chiều và vị trí toast kế tiếp; nháp/focus/history và reduced motion Windows/theme vẫn đúng. Check/release exit0; artifact mới `target/settings-final/release/zrust-notify-cpui.exe` chưa thay app đang chạy. Chi tiết, commands và thời lượng height theo quãng đường tại [docs/toast-layout.md](docs/toast-layout.md). Chưa kiểm desktop/native resize/DPI thật, scrolling hoặc tắt motion giữa transition; GNU cross-build/Linux/macOS chưa chạy lại. Không deploy/restart app, commit/push hoặc thêm dependency. Các bằng chứng bên dưới thuộc các lần kiểm trước.

**Toast idle opacity, 2026-12-07, Windows MSVC: 29/29 scoped app/offscreen + helper tests passing**, không failed/ignored. Có test boundary 7/2 giây, hover vào lại, expanded luôn rõ, incoming reset riêng card nhưng giữ entry/nháp, reduced motion và pixel alpha nền/chữ khác nhau. Lệnh output mặc định chỉ chạy 8 test cũ nên không dùng làm evidence; đã chỉ rõ manifest + `target/settings-final` để compile và chạy đủ 29 test hiện tại. Check, release build, format/whitespace exit0; executable mới tại `target/settings-final/release/zrust-notify-cpui.exe`, app đang chạy vẫn là bản cũ. Chi tiết/lệnh tại [docs/toast-layout.md](docs/toast-layout.md). Chưa desktop GUI thật hoặc Windows GNU/Linux/macOS; không full suite, deploy/restart app hoặc commit/push.

**Sender/@mention, 2026-12-07, Windows MSVC: 65/65 scoped Rust tests passing** = app/offscreen + helpers 26 + engine 18 + cards 21; không failed/ignored, không phải full suite. Ảnh CPUI offscreen compact/expanded đã được xem trực tiếp; pixel tests kiểm màu sender/mention và chữ đậm vẫn giữ literal `...` đúng dòng 3 ở widths 120/348 logical px, cả theme tối/sáng. Engine kiểm tên nhiều từ sau emoji, UTF-16/surrogate boundaries và metadata sai không làm mất tin; history/reply/nháp/focus/scroll regressions pass. Lệnh tái lập và build evidence tại [docs/toast-layout.md](docs/toast-layout.md). Chưa dùng tin/node live hoặc GUI Windows thật; Windows GNU và library Linux/macOS chưa chạy lại, settings/resource-monitor không bị ảnh hưởng nên không kiểm lại. Package vẫn 0.1.0, không deploy/restart app hoặc commit/push.

**Chuẩn bị commit, 2026-12-06, Windows MSVC: 54/54 scoped Rust tests passing** = settings 9 + cards 21 + engine reply routing/provenance 1 + app/offscreen 23; không failed/ignored, compile check và format exit0. Đây là kết quả attempt 1 trong cùng session; revision harness không đổi Rust source nên không chạy lại các Rust tests không bị ảnh hưởng.

**Revision harness monitor, 2026-12-06: 6/6 scoped checks pass, exit0**, độc lập số Rust tests. Đã sửa đúng measurement boundaries theo ngoại lệ người dùng duyệt: reference CPU đọc từ Process object riêng ngay sau baseline đầu và mỗi cặp CPU/time reads của monitor; dùng Stopwatch timestamps độc lập và kiểm hai elapsed windows, không suy reference từ phần trăm đã báo. CPU tái dựng **0,562631 s**, reference **0,562500 s**, lệch **0,000131 s**; monitor/reference windows **1,016/0,966 s**. Giữ ngưỡng **0,15 s** và mọi assertions normalization/row-count/CPU/RAM/cleanup; breakpoint test được tìm bằng AST và dọn trong `finally`, không đổi API/output/công thức monitor. Negative control nhân CPU_pct lên bốn lần bị raw-counter assertion từ chối (exit1 như mong đợi). Chi tiết và lỗi cũ tại [docs/resource-monitor.md](docs/resource-monitor.md).

Đã nói sai → đúng: attempt 1 so outer invocation delta với sample delta nên fail (0,796875 s so counter trong mẫu 0,640625 s, thêm 0,156250 s CPU ngoài mẫu); blocker đó đã được revision harness xử lý, không sửa công thức monitor để bù. Không release/deploy/launch app, full suite hoặc cross-target trong đợt chuẩn bị này.

Đợt chuẩn bị commit chung ngày **2026-12-06** kiểm source settings + grouped toast + scroll và monitor hiện có, dùng các lệnh dưới đây từ repo root `D:/Code/zrust-notify-cpui`. Những đợt kiểm/build tiếp theo trong mục này là bằng chứng lịch sử theo từng thay đổi; không cộng các số đó thành số test mới và không mặc định executable cũ khớp source đang chuẩn bị commit.

```powershell
cargo test --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --locked --offline --target-dir D:/Code/zrust-notify-cpui/target/settings-final --lib settings::tests
cargo test --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --locked --offline --target-dir D:/Code/zrust-notify-cpui/target/settings-final --lib cards::tests
cargo test --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --locked --offline --target-dir D:/Code/zrust-notify-cpui/target/settings-final --lib engine::tests::exact_reply_routing_idempotency_and_provenance
cargo test --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --locked --offline --target-dir D:/Code/zrust-notify-cpui/target/settings-final --bin zrust-notify-cpui app::tests
cargo check --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --locked --offline --target-dir D:/Code/zrust-notify-cpui/target/settings-final --bin zrust-notify-cpui
cargo fmt --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --check
powershell.exe -NoProfile -NonInteractive -ExecutionPolicy Bypass -File D:/Code/zrust-notify-cpui/scripts/test-monitor-resources.ps1
git -C D:/Code/zrust-notify-cpui diff --check
```

Nếu test fail/0 tests hoặc source đổi sau kiểm tra thì dừng commit để điều tra/kiểm lại phần bị ảnh hưởng. Không dùng credential thật để chẩn đoán. Các giới hạn GUI/TLS/cross-target ở cuối mục vẫn áp dụng.

**Bằng chứng toast-scroll, 2026-12-06, Windows MSVC: 45/45 scoped tests passing = app/offscreen 23 + cards 21 + engine reply routing/provenance 1**, không failed/ignored trong final runs. Viewport compact 23 tin ban đầu hiện đúng 5 tin mới nhất; cue +18 vẫn hiện khi idle; pixel check xác nhận scrollbar native paint khi hover. Cuộn về tin đầu/cuối, thêm tin mới không tăng chiều cao, 23 tin wrap không đẩy toast kế tiếp; reply/draft/focus và expanded cap vẫn pass. Hai mode dùng cùng nested history scroll, mọi tin gốc giữ nguyên. Check/fmt/whitespace exit0. Release đầu vào output cũ exit101 do executable đang chạy khóa file; build output riêng `D:/Code/zrust-notify-cpui/target/toast-scroll/release/zrust-notify-cpui.exe` exit0 (**4 phút 57 giây**, **6.486.016 byte**), 0 cargo/rustc/link sau build. Lệnh, SHA256 và chi tiết lỗi trước/sau xem [docs/toast-layout.md](docs/toast-layout.md). Không full suite, deploy/launch hoặc GUI thật; GNU/Linux/macOS chưa chạy lại.

**Bằng chứng lịch sử — revision attempt 3, 2026-12-06, Windows MSVC: 21/21 app/offscreen tests passing**, gồm regression mới cho dấu tổ hợp gắn với khoảng trắng tại widths 120/348 logical px. Exact regression đã fail trước sửa (1 failed, exit101): soft-wrap cắt space khỏi mark làm dòng sau bắt đầu bằng mark rời. Nay fallback chỉ chọn shaped boundary; assert giữ space+mark và pixel assertions dots trên dòng3 đều pass. Cards21/engine1 không chạy lại; 43/43 bên dưới là attempt trước. Fmt/check/release exit0; check 1,52 giây, release incremental 20,50 giây. Artifact hiện tại `D:/Code/zrust-notify-cpui/target/grouped-toast-history/release/zrust-notify-cpui.exe`, **6.476.288 byte**, SHA256 `6120dc3bbedb1f957aab4cf64bcf01934283cc50bf4e56335ea063b9a061c381`; build kết thúc, 0 cargo/rustc/link. Không full suite, deploy/launch hay GUI/cross-target; chi tiết tại [docs/toast-layout.md](docs/toast-layout.md).

**Bằng chứng attempt trước revision 3 — giới hạn tin dài, 2026-12-06, Windows MSVC: 43/43 scoped tests passing = app/offscreen 21 + cards 21 + engine routing/provenance 1.** Preview có wrap/newline, từ dài không có khoảng trắng, tiếng Việt, CJK, emoji ZWJ và dấu tổ hợp; tin vừa 3 dòng không thêm dấu cắt. So sánh pixel CPUI xác nhận `...` được vẽ trên dòng thứ ba, không bị native clamp giấu/thay thế. Expanded giữ full body trong nested scroll; cuộn lên/xuống không dịch toast kế tiếp hoặc composer, giữ full history và nháp/collapse/reopen. Hai app runs trung gian lần lượt 19/21 và 20/21: harness tìm `Alice: ` không nhận wrap ngay sau dấu `:`, và wheel gesture cũ còn bám outer stack; sửa lookup/settle resize/bắt đầu gesture mới, không xóa/hạ/skip assertion. Lệnh chạy và giới hạn tại [docs/toast-layout.md](docs/toast-layout.md). Không full suite hoặc GUI thật; chỉ target Windows MSVC có sẵn, chưa kiểm lại GNU/Linux/macOS.

Thay đổi giới hạn tin dài: `cargo fmt --check`, `git diff --check`, `cargo check` và release build offline/locked đều exit0. Release incremental 12,17 giây, artifact `D:/Code/zrust-notify-cpui/target/grouped-toast-history/release/zrust-notify-cpui.exe`, **6.469.120 byte**, SHA256 `68ab90855ffd7302a15682344707f40f7efc15da7fca600def565a2bcc4590c7`; không deploy/launch. Build process đã kết thúc. Artifact retained-history bên dưới là snapshot cũ, không phải binary clamp hiện tại.

**Bằng chứng lịch sử — retained history trước giới hạn 3 dòng, 2026-12-06, Windows MSVC: 41/41 scoped tests passing = cards 21 + app/offscreen 19 + engine routing/provenance 1; `cargo fmt --check`, `git diff --check` pass.** Các regression kiểm tra 512 arrivals giữ đủ theo receive order và snapshot `Arc` chia sẻ lịch sử; compact thấy text thật tin 1+tin 2, thứ tự/bounds, không clamp, không placeholder/Gửi/Thu gọn; thẻ một tin dài 100 dòng hiện đủ; expanded thêm input và vẫn giữ cả hai tin; collapse/reopen giữ nháp; group Alice/Bob giữ focus/nháp/order; lịch sử 40 tin cuộn được cả compact lẫn expanded; deferred completion giữ nháp UI cùng frame. App run đầu của revision đạt 17/19: phần long/single dùng viewport cố định nên header và tin cuối bị ngoài ngưỡng kiểm tra; sửa harness cuộn tới control và dùng đúng biên viewport, không hạ assertion hay skip; rerun 19/19. Bản 40/40 trước revision là bằng chứng lịch sử.

**Bằng chứng trước sửa giữ lịch sử — grouped compact toast, 2026-12-06, Windows MSVC: 34/34 scoped tests passing = cards 18 + app/offscreen 15 + engine routing/provenance 1; `cargo fmt --check` pass.** Không phải full suite; settings tests độc lập giữ bằng chứng recovery bên dưới. Test Enter chờ callback nền có deadline 2 giây; test offscreen không chứng minh focus/IME trên desktop thật.

Lệnh của thay đổi grouped toast (PowerShell; cwd `D:/Code/zrust-notify-cpui`, không launch/deploy):

```powershell
cargo test --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --locked --offline --target-dir D:/Code/zrust-notify-cpui/target/settings-final --lib cards::tests
cargo test --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --locked --offline --target-dir D:/Code/zrust-notify-cpui/target/settings-final --bin zrust-notify-cpui app::tests
cargo test --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --locked --offline --target-dir D:/Code/zrust-notify-cpui/target/settings-final --lib engine::tests::exact_reply_routing_idempotency_and_provenance
cargo build --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --locked --offline --release --target-dir D:/Code/zrust-notify-cpui/target/grouped-toast-history --bin zrust-notify-cpui
cargo fmt --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --check
git -C D:/Code/zrust-notify-cpui diff --check
```

Release retained toast history + compact ẩn input MSVC offline/locked ngày 2026-12-06: exit0, cargo báo **16,43 giây** incremental trên cùng target-dir, artifact `D:/Code/zrust-notify-cpui/target/grouped-toast-history/release/zrust-notify-cpui.exe`, **6,449,152 byte**, SHA256 `a3301a18cbc8ca67d71a09fa4d93d2323b4c4d9ef44a851272a637ab5892b9ef`. Command release cũ trỏ `target/grouped-toast` exit101 `failed to remove ...zrust-notify-cpui.exe: Access is denied. (os error 5)` vì một executable cũ từ chính thư mục đó đang chạy; không kill/launch lại. Build revision không còn process cargo/rustc/link; không deploy, không sửa release cũ. Bản 6,446,592 byte hash `d01c...` là artifact trước revision.

Release grouped toast trước sửa lịch sử MSVC offline/locked trong **6 phút 21 giây**: `D:/Code/zrust-notify-cpui/target/grouped-toast/release/zrust-notify-cpui.exe`, **6,440,448 byte**, SHA256 `23492c168ea23989ec38c6ee343bec19eb0e51d1220431f6349674027e5a2afd`.

**Bằng chứng trước thay đổi grouped toast — recovery settings 2026-12-06, Windows MSVC: 32/32 scoped tests passing.**

- Working tree ổn định qua fingerprint source trước/sau kiểm tra; HEAD `b8bc684315111f7316ba72a3d911fe1a8729f47e`, index trống. Không reset/index/commit hoặc ghi đè thay đổi có sẵn.
- Build mới vào `target/settings-final` từ manifest/source repo thật: **11/11 app UI** (8 popup + 3 form), **9/9 settings**, **12/12 cards** pass, không fail/ignored; `cargo fmt --check` pass. Đây không phải full suite; engine tests không chạy lại.
- Đã nói sai → đúng: **8 app tests** là snapshot popup cũ, không phải số test của source settings hiện tại. Fresh `--list` liệt kê đủ 11 và execution chạy đủ 11; không có cfg loại bỏ 3 form tests trên Windows. Không đủ evidence để xác định nguyên nhân cache/đường source của lần chạy cũ.
- Release mới build offline/locked thành công ở `D:/Code/zrust-notify-cpui/target/settings-final/release/zrust-notify-cpui.exe`: **6,443,520 byte**, SHA256 `ce222aaa7f73ec25f87efa79b08626032a9fb0e23026c692dfed6d6b5be16f79` (2026-12-06). Không launch/deploy, không chạm output release cũ đang bị khóa. `scripts/build.ps1 -SkipDeploy` không chọn được output riêng nên recovery dùng cargo trực tiếp.
- Ignore checks xác nhận `.env`, `.env.local`, `dist/.env`, file tạm nested bị ignore; `.env.example` không bị ignore. Chỉ đọc tên/ignore rules, không đọc/in credential thật.

Lệnh recovery đúng phạm vi (PowerShell; chạy từ repo root, không launch/deploy):

```powershell
cargo test --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --locked --offline --target-dir D:/Code/zrust-notify-cpui/target/settings-final --bin zrust-notify-cpui app::tests -- --list
cargo test --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --locked --offline --target-dir D:/Code/zrust-notify-cpui/target/settings-final --bin zrust-notify-cpui app::tests
cargo test --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --locked --offline --target-dir D:/Code/zrust-notify-cpui/target/settings-final --lib settings::tests
cargo test --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --locked --offline --target-dir D:/Code/zrust-notify-cpui/target/settings-final --lib cards::tests
cargo build --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --locked --offline --release --target-dir D:/Code/zrust-notify-cpui/target/settings-final --bin zrust-notify-cpui
cargo fmt --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --check
```

**Bằng chứng lịch sử — snapshot popup trước settings, 2026-12-06 (không phải số test/build hiện tại):**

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
