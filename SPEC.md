# Đặc tả Zrust Notify CPUI

- **Phiên bản package:** 0.1.0, theo [Cargo.toml](Cargo.toml); không bump version cho thay đổi popup này.
- **Cập nhật:** 2026-12-06.
- **Phạm vi:** snapshot popup được commit; không mô tả các thay đổi settings độc lập chưa commit trong working tree.

## Kiến trúc và target

| Thành phần | Trách nhiệm / ranh giới |
| --- | --- |
| [src/main.rs](src/main.rs) | Windows chạy app; target khác chỉ có stub và thư viện engine/cards, không có GUI tương đương. |
| [src/engine/mod.rs](src/engine/mod.rs), [http.rs](src/engine/http.rs), [sse.rs](src/engine/sse.rs) | Session zbus/1: validation, preflight manifest, SSE/resume/dedupe, provenance và reply; HTTP/1.1 trên thread thường, không async runtime. |
| [src/engine/state.rs](src/engine/state.rs) | Cursor và FIFO dedupe bền vững; không lưu payload/token. |
| [src/cards.rs](src/cards.rs) | Manager dùng mutex, tối đa 5 thẻ theo thứ tự cũ → mới; sở hữu nháp, idem, trạng thái gửi và overflow, độc lập UI. |
| [src/app.rs](src/app.rs) | UI CPUI CPU-rendered, main/popup, bus có Waker giữa thread, vòng đời session và draft editor. |
| [src/app/toast.rs](src/app/toast.rs) | Snapshot trình diễn, tiến độ entry/exit và geometry; không thay thế Manager giao nhận. |
| [src/tray.rs](src/tray.rs), [src/winutil.rs](src/winutil.rs) | Win32 tray/message-only window, single-instance, vùng làm việc, animation preference và tiện ích Windows. |

CPUI ghim git rev `d16c826fe74e2052f20b3fea3c40a815176b21b3` vì app dùng API chạy nền chưa có trong crates.io 0.1.3. Binary Windows là target UI duy nhất; library chạy được đa nền tảng.

## Luồng xử lý

1. Main form nhận node/token/bộ lọc; `Session::new` kiểm cấu hình, preflight kiểm manifest trước SSE. Token bị xóa khỏi form sau khi tạo session; chỉ ở RAM trong snapshot này.
2. Thread engine gửi `AppMsg::Arrived(message, ack)` qua bus; UI thêm thẻ vào Manager rồi ack thành công. Engine chỉ commit cursor sau khi callback giao nhận thành công. Status session có epoch để bỏ kết quả kết nối cũ.
3. Manager thêm thẻ, bỏ thẻ cũ nhất nếu vượt 5 và tăng overflow. UI đồng bộ `ToastStack` từ snapshot Manager; thẻ mới nhất ở dưới. Popup không viền/topmost, `focused(false)`, `transparent(true)`.
4. CPUI đo chiều cao content thực (text wrap/xuống dòng/editor/lỗi), cộng footer và padding; kích thước được ổn định qua các frame. Footer ở ngoài vùng cuộn; stack tự cuộn về cuối. Geometry dùng vùng làm việc Win32 chia theo scale: rộng tối đa 380 logical pixel, lề tối đa 10 mỗi cạnh; chiều cao chỉ bị chặn bởi vùng khả dụng, không còn trần 70% hoặc min 120. Nếu truy vấn vùng làm việc thất bại, bỏ qua cập nhật geometry.
5. Mỗi thẻ fade/slide ngang tối đa 12 logical pixel: entry 180 ms, exit 140 ms (hằng số cấu hình, không phải benchmark độ trễ thực). Khi xóa khỏi Manager, snapshot exit vẫn vẽ nhưng bị disabled; popup đóng sau khi không còn snapshot. Khi Windows tắt animation/đọc setting lỗi, hoặc `Theme.motion = 0`, UI dùng trạng thái cuối không chờ animation.
6. Reply dùng đích gắn với Message của engine; cùng nội dung retry giữ idem, sửa nội dung tạo operation mới. Thành công xóa thẻ; thất bại giữ nháp và thông báo lỗi. Demo hoàn tất cục bộ, không gửi mạng. HTTP thành công chỉ nghĩa là node nhận yêu cầu, chưa chứng minh người nhận nhận tin.
7. **Tắt hết** gọi `Manager::clear`: xóa thẻ/nháp/overflow nhưng không đặt `closed`, tin đến sau vẫn được nhận. Editor được dọn sau khi snapshot exit hết. Đóng popup bằng close request xóa cả Manager và presentation stack để không mở lại thẻ cũ. Disconnect cũng clear; shutdown đóng session.

## Schema trạng thái

### RAM

- `Card`: `id: u64`, `message: Message`, `draft: String`, `idem: String`, `status: Idle | Sending | Failed`, `err: String`, `demo: bool`, `attempted_text: String` (nội bộ).
- `Manager`: danh sách thẻ, `next_id`, `idem_seq`, `overflow: usize`, `closed: bool`. `clear` đặt danh sách rỗng/overflow 0; `close` còn chặn add về sau.
- `Toast`: `card: Card`, `entered: Instant`, `exit: Option<(Instant, f32)>`; `ToastStack.items` có thể tạm chứa snapshot thẻ đã rời Manager trong 140 ms exit. Instant/progress không ghi đĩa.
- Form, 12 tin gần nhất, ô trả lời tin gần nhất và editor popup chỉ ở RAM; không có lịch sử chat bền vững.

### Replay state trên đĩa

Thư mục `%LOCALAPPDATA%\ZrustNotifyCpui\state` (fallback temp nếu không có LOCALAPPDATA). JSON version **2**, khác với package version **0.1.0**:

```json
{
  "version": 2,
  "cursor": "<opaque cursor>",
  "seen": {"<64-hex SHA-256 key>": {}},
  "order": ["<64-hex SHA-256 key>"]
}
```

`order` là FIFO, khớp tập `seen`, tối đa 4096 phần tử; file đọc tối đa 2 MiB. State v1 được di trú bằng thứ tự key xác định và giữ cursor. State lỗi, cursor không hợp lệ/chứa token hoặc order không khớp bị từ chối, không âm thầm coi là rỗng. Ghi file tạm cùng thư mục, sync rồi rename thay thế. Không lưu token, nội dung chat hoặc nháp. Thay đổi popup không đổi schema này.

## Bug Fix Matrix

| Vấn đề cũ | Giải pháp trong snapshot này | Bằng chứng tự động |
| --- | --- | --- |
| Ước lượng dòng, trần 70% và min 120 gây clipping/đuôi trống | Đo layout thực; giới hạn theo desktop/scale | Hai thẻ có nội dung/nút; xuống dòng; geometry desktop nhỏ/scale 2 |
| Popup thành khối nền đen ngoài thẻ | Window alpha trong suốt, nền từng card | Pixel alpha ngoài card = 0, vùng card vẫn có alpha/nội dung |
| Overflow/footer có thể bị khuất | Footer ngoài scroll, viewport bounded và content intrinsic | Nhãn +1 và Tắt hết nằm trong viewport 380×360 |
| Thẻ biến mất ngay / cửa sổ đóng trước exit | Presentation snapshot tách khỏi delivery, disabled khi exit | Test transition thuần + UI giữ frame exit rồi đóng |
| Không có dismiss-all rõ ràng | Nút Tắt hết dùng clear, không close Manager | Xóa nháp/overflow rồi nhận demo mới được |
| Chuyển động không theo accessibility | Windows animation preference + theme motion; lỗi đọc thì tắt | Test reduced motion không chờ event/timeout |

## Kiểm tra và giới hạn bằng chứng

Chạy tại repo root (ví dụ `D:\Code\zrust-notify-cpui`):

```powershell
cargo test --locked --offline --bin zrust-notify-cpui
cargo fmt --check
python C:\Users\ngohu\.agent-rules\check_docs_sync.py
```

- **2026-12-06:** snapshot popup trước các sửa đổi settings độc lập đã chạy `cargo test --locked --offline`: **37 pass = 29 library + 8 Windows UI**, format pass. Trước commit kiểm lại **8/8 Windows UI** và format trên snapshot chính xác của staged tree trong `target/`; không dùng working tree có sửa đổi đồng thời làm bằng chứng cho commit này.
- Các test UI dùng renderer CPUI offscreen và accessibility tree, không chạy desktop GUI. Test UI last-card exit trở về sớm nếu Windows tắt animation; test transition thuần vẫn luôn kiểm entry/exit/reduced motion.
- Cross-build release GNU, kích thước/hash exe và 29 test trong README là bằng chứng VM **lịch sử**, không phải build/release mới. Không cài dependency, deploy hay chạy GUI trong lần kiểm này.
- Chưa kiểm trực tiếp transparency/compositing, focus/IME Unikey, animation cảm nhận, fullscreen, multi-monitor/DPI, tray/single-instance hoặc TLS với node thật. API work-area hiện không phải lựa chọn monitor theo từng cửa sổ; test geometry giả lập không chứng minh multi-monitor ngoài đời.
- Nếu test fail/0 test hoặc blob staged khác snapshot đã review thì dừng commit và điều tra; không sửa test/hook để đi tiếp. Các thay đổi working tree độc lập phải giữ nguyên, không đưa lẫn vào commit popup.
