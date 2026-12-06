# Đặc tả Zrust Notify CPUI

- **Phiên bản package:** 0.1.0, theo [Cargo.toml](Cargo.toml); không bump version cho thay đổi popup/settings này.
- **Cập nhật:** 2026-12-06.
- **Phạm vi:** gom toast theo hội thoại; compact viewport khoảng 5 preview mới nhất, tối đa 3 rendered lines mỗi tin với literal `...` khi cắt; cả hai mode có cap chiều cao/history scrollbar và chỉ dẫn tin cũ; click-to-expand và thay đổi form/lưu credential `.env` có sẵn trong working tree; công cụ ngoài app đo CPU/RAM live trên Windows; không commit/push.

## Kiến trúc và target

| Thành phần | Trách nhiệm / ranh giới |
| --- | --- |
| [src/main.rs](src/main.rs) | Windows chạy app; target khác chỉ có stub và thư viện engine/cards, không có GUI tương đương. |
| [src/engine/mod.rs](src/engine/mod.rs), [http.rs](src/engine/http.rs), [sse.rs](src/engine/sse.rs) | Session zbus/1: validation, preflight manifest, SSE/resume/dedupe, provenance và reply; HTTP/1.1 trên thread thường, không async runtime. |
| [src/engine/state.rs](src/engine/state.rs) | Cursor và FIFO dedupe bền vững; không lưu payload/token. |
| [src/cards.rs](src/cards.rs) | Manager dùng mutex, tối đa 5 thẻ theo thứ tự cũ → mới; sở hữu nháp, idem, trạng thái gửi, deferred completion và overflow đếm thẻ, độc lập UI. |
| [src/app.rs](src/app.rs) | UI CPUI CPU-rendered, main/popup, bus có Waker giữa thread, vòng đời session và draft editor. |
| [src/settings.rs](src/settings.rs) | Parser/load/save 5 key `.env`, không dùng process environment; loader dùng chung cho startup và import từ file picker, lưu cạnh executable. |
| [src/app/toast.rs](src/app/toast.rs) | Preview đo font/Unicode clusters tối đa 3 dòng, snapshot trình diễn, tiến độ entry/exit và geometry; không thay thế Manager giao nhận. |
| [src/tray.rs](src/tray.rs), [src/winutil.rs](src/winutil.rs) | Win32 tray/message-only window, single-instance, vùng làm việc, animation preference và tiện ích Windows. |

CPUI ghim git rev `d16c826fe74e2052f20b3fea3c40a815176b21b3` vì app dùng API chạy nền chưa có trong crates.io 0.1.3. Binary Windows là target UI duy nhất; library chạy được đa nền tảng.

## Công cụ đo tài nguyên ngoài app

`scripts/monitor-resources.ps1` chạy trên Windows PowerShell 5.1/PowerShell Windows, độc lập runtime Rust. Mặc định chọn đúng một process trong hai tên Cargo/deploy; hỗ trợ PID hoặc tên chính xác, lỗi không chạy/trùng tên/quyền đọc trả exit 1. Chỉ theo process đã chọn; target thoát trả exit 0 và không tự bám process thay thế. `-Samples 0` chạy liên tục, số dương giới hạn mẫu; `-IntervalSeconds` mặc định 1 giây, nhận 0,1–3600 giây.

Dữ liệu xuất là object `{Time, PID, CPU_pct, RAM_MiB, Window_s}`. CPU dùng `100 × ΔTotalProcessorTime / ΔStopwatch / Environment.ProcessorCount`, gồm user + kernel và chuẩn hóa theo số logical CPU .NET nhìn thấy; máy kiểm tra có .NET/Windows cùng 4 CPU. RAM là `WorkingSet64 / 1.048.576` MiB, resident gồm trang shared, không phải private memory. `Refresh()` bỏ cache trước mỗi mẫu; thời gian thực gồm cả scheduling/overhead. Không đọc command line/credential, không launch/stop target hoặc đổi app schema, version 0.1.0, dependencies hay platform support.

Lệnh copy-paste và giới hạn processor groups/affinity ở [docs/resource-monitor.md](docs/resource-monitor.md). Kiểm 2026-12-06: `powershell.exe -NoProfile -ExecutionPolicy Bypass -File D:/Code/zrust-notify-cpui/scripts/test-monitor-resources.ps1` đạt **6/6 scoped checks**, không phải Rust tests. Đã sample app PID 15632 đang chạy sẵn: 3 mẫu mặc định, CPU 0,00%, RAM 29,30–29,31 MiB lúc 12:30:34–12:30:36 local; PID/name selection exit 0. Không benchmark workload UI hoặc overhead; chưa đo GPU/I/O, private memory, process con, Linux/macOS hay PowerShell 7. Không thay đổi bằng chứng Rust lịch sử bên dưới.

## Luồng xử lý

1. Startup nạp `.env` cạnh executable vào main form nhưng không tự kết nối. Nút **Nạp .env** dùng CPUI `FileDialog::open_file` + `Ui::file_dialog_result` để chọn file có sẵn; loader/parser `settings::load` dùng chung với startup và chỉ apply toàn bộ khi thành công. Hủy/không chọn/file thiếu/lỗi giữ nguyên form. **Lưu .env** vẫn ghi cạnh executable, không đổi đích lưu theo file import. `Session::new` kiểm node/token/bộ lọc, preflight kiểm manifest trước SSE. Token giữ masked trong form để có thể lưu/reconnect; chỉ ghi đĩa khi explicit Lưu .env.
2. Thread engine gửi `AppMsg::Arrived(message, ack)` qua bus; UI thêm thẻ vào Manager rồi ack thành công. Engine chỉ commit cursor sau khi callback giao nhận thành công. Status session có epoch để bỏ kết quả kết nối cũ.
3. Manager tìm thẻ theo account + conversation ID + is_group, cùng namespace/route provenance của engine; không dùng sender/tên hiển thị. Tin cùng hội thoại append Message vào `messages: Arc<Vec<Message>>` theo thứ tự nhận (không sắp theo timestamp), đồng thời cập nhật `message` mới nhất cho reply provenance, tăng message_count và giữ ID/vị trí/nháp/trạng thái gửi/idem; không tăng overflow hoặc restart entry animation. Nhóm đổi người gửi vẫn gom; demo/ID thiếu hoặc provenance khác không gom. Chỉ hội thoại mới thêm thẻ, bỏ thẻ cũ nhất nếu vượt 5 và tăng overflow (số thẻ/hội thoại bị cap bỏ, không phải số tin). UI đồng bộ `ToastStack` từ snapshot Manager; thẻ mới nhất được tạo ở dưới. Popup không viền/topmost, `focused(false)`, `transparent(true)`. Cả compact và expanded đều giữ danh sách `messages` cũ → mới. Compact render từng entry tối đa 3 dòng sau wrap (kể cả sender prefix của nhóm), literal `...` cuối dòng thứ ba khi còn nội dung, không thêm dấu vào tin ngắn; ẩn input/Gửi/Thu gọn. Preview đo chiều rộng thật bằng FontSystem của CPUI, cắt tại shaped cluster và không sửa Message gốc; native line_clamp(3) giữ giới hạn layout. Click thân card mở input + focus vào frame kế tiếp, Thu gọn giữ nháp/lịch sử. Cả hai mode dùng chung nested history scroll có stick_to_end, hard cap=min(240 logical px, 30% chiều cao work-area/scale), fallback 240 khi không đọc được work-area. Compact còn lấy min với tổng chiều cao layout đo thật của 5 preview cuối và 4 gap 6 logical px; chỉ cập nhật phép đo khi mọi entry cuối đã có response rect hợp lệ, giữ trần hard cap trong lúc chờ layout. Entry dùng keyed container vì plain Text không có retained response rect; click entry/content được route về expand, các control ngoài history vẫn riêng. Compact ban đầu ở cuối history, giữ mọi entry để cuộn lên; khi nhiều hơn 5 tin hiện nhãn +N tin cũ hơn — cuộn lên (N là số tin trước 5 preview cuối). Khi <=5 tin hoặc expanded mà nội dung vượt cap, hiện chỉ dẫn cuộn chung. Scrollbar native xuất hiện khi overflow và hover/cuộn; cue còn hiện khi idle. Danh sách ngắn giữ chiều cao tự nhiên; text wrap/desktop thấp có thể khiến ít hơn 5 preview thấy đủ. Header/cue/composer nằm ngoài history scroll; outer stack/footer và geometry vẫn dùng layout thực. Cả compact và expanded cuộn trong history trước; gesture mới tại biên có thể chuyển tới outer stack theo CPUI. Thẻ một tin áp dụng cùng quy tắc. Response của card tách khỏi child controls. Composer có key riêng ổn định khi sender/time/count đổi. Không có auto-dismiss timer.
4. CPUI đo chiều cao content thực (text wrap/xuống dòng/editor/lỗi), cộng footer và padding; kích thước được ổn định qua các frame. Footer ở ngoài vùng cuộn; stack tự cuộn về cuối. Geometry dùng vùng làm việc Win32 chia theo scale: rộng tối đa 380 logical pixel, lề tối đa 10 mỗi cạnh; chiều cao chỉ bị chặn bởi vùng khả dụng, không còn trần 70% hoặc min 120. Nếu truy vấn vùng làm việc thất bại, bỏ qua cập nhật geometry.
5. Mỗi thẻ fade/slide ngang tối đa 12 logical pixel: entry 180 ms, exit 140 ms (hằng số cấu hình, không phải benchmark độ trễ thực). Khi xóa khỏi Manager, snapshot exit vẫn vẽ nhưng bị disabled; popup đóng sau khi không còn snapshot. Khi Windows tắt animation/đọc setting lỗi, hoặc `Theme.motion = 0`, UI dùng trạng thái cuối không chờ animation.
6. Reply dùng đích gắn với Message mới nhất của engine; cùng nội dung retry sau lỗi giữ idem, sửa nội dung tạo operation mới. begin_send snapshot Message/text/idem và message_count/draft. Trong Sending không gửi lần hai; incoming vẫn cập nhật thẻ. Ở app, send thành công chỉ đánh dấu `completion_pending`; UI flush editor buffer vào Manager rồi mới gọi `resolve_completion`, nên nháp sửa trong cùng frame không bị xóa. Khi resolve, thẻ chỉ bị xóa nếu count và draft chưa đổi từ lúc bắt đầu; ngược lại giữ tin/nháp, về Idle, xóa idem cũ để lần gửi tiếp là operation mới. Direct manager users không defer vẫn xử lý ngay. Thất bại giữ tin mới nhất, nháp và thông báo lỗi. Demo hoàn tất cục bộ, không gửi mạng. HTTP thành công chỉ nghĩa là node nhận yêu cầu, chưa chứng minh người nhận nhận tin.
7. **Tắt hết** gọi `Manager::clear`: xóa thẻ/nháp/overflow nhưng không đặt `closed`, tin đến sau vẫn được nhận. Editor được dọn sau khi snapshot exit hết. Đóng popup bằng close request xóa cả Manager và presentation stack để không mở lại thẻ cũ. Disconnect cũng clear; shutdown đóng session.

## Schema trạng thái

### RAM

- `Card`: `id: u64`, `message: Message` mới nhất cho reply provenance, `messages: Arc<Vec<Message>>` chứa đầy đủ từng arrival theo thứ tự nhận, `message_count: u64` (saturating, số arrivals trong đời thẻ), `draft: String`, `idem: String`, `status: Idle | Sending | Failed`, `err: String`, `demo: bool`; nội bộ `attempted_text: String`, `attempted_draft: String`, `sending_count: u64`, `completion_pending: bool`. Không có giới hạn số tin bên trong thẻ đang active hoặc cắt ngầm nội dung; chỉ đời thẻ kết thúc mới bỏ lịch sử. Snapshot/toast frame clone metadata card và Message mới nhất, còn `Arc` lịch sử được chia sẻ (không clone toàn bộ lịch sử); tin mới dùng copy-on-write và có thể clone cả Vec một lần khi snapshot cũ còn sống. Nội dung chỉ ở RAM, tăng RAM và tổng chi phí copy theo lượng tin giữ lại.
- `Manager`: danh sách thẻ, `next_id`, `idem_seq`, `overflow: usize` (số thẻ/hội thoại bị cap bỏ), `closed: bool`, và `defer_completion` cho app. `clear` đặt danh sách rỗng/overflow 0; `close` còn chặn add về sau.
- `Toast`: `card: Card`, `entered: Instant`, `exit: Option<(Instant, f32)>`, `expanded: bool`, `focus_editor: bool` (focus one-shot khi user mở reply), `compact_history_height: f32` (tổng chiều cao layout 5 preview cuối và gaps; 0 khi chưa đo, không phải dữ liệu giao nhận); `ToastStack.items` có thể tạm chứa snapshot thẻ đã rời Manager trong 140 ms exit. Instant/progress không ghi đĩa.
- Form và editor popup ở RAM; history 12 tin và inline reply đã bỏ cả UI/state/caller. Không có lịch sử chat bền vững. Footer overflow chỉ báo số thẻ ngoài stack và cho mở form, không hứa có history.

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

### Credential `.env` tách khỏi replay state

`src/settings.rs` là module library đa nền tảng, không thêm dependency hoặc mutate/read process environment. Startup và **Lưu .env** dùng `current_exe().parent()/.env`, không tìm ở CWD/thư mục cha. Không có executable path thì không fallback. Bản deploy: `%LOCALAPPDATA%\ZrustNotifyCpui\.env`; bản dist: `D:/Code/zrust-notify-cpui/dist/.env`.
**Nạp .env** là explicit import: hộp chọn file native của CPUI (không filter extension để chọn được dotfile), kết quả đưa nguyên đường dẫn vào cùng `settings::load`. Hủy/không có kết quả giữ form; file không đọc được hoặc sai cú pháp fail toàn bộ trước khi apply. Import không tự lưu/ghi đè; nút **Lưu .env** sau đó mới ghi về đường dẫn cạnh executable.

| Key | Mặc định nếu thiếu trong file hợp lệ |
| --- | --- |
| `ZRUST_NOTIFY_NODE_URL` | `http://127.0.0.1:8790` |
| `ZRUST_NOTIFY_TOKEN` | chuỗi rỗng |
| `ZRUST_NOTIFY_ACCOUNT_ID` | chuỗi rỗng (theo quyền token) |
| `ZRUST_NOTIFY_CONVERSATION_ID` | chuỗi rỗng (theo quyền token) |
| `ZRUST_NOTIFY_TRUST_PRIVATE_HTTP` | `false`; chỉ chấp nhận `true`/`false` |

- UTF-8, BOM, CRLF/LF, `export KEY=...`, whitespace quanh `=`, comments. Key trùng: dòng cuối thắng khi nạp. Unquoted: `#` mở comment nếu đứng đầu/sau whitespace; single quotes literal; double quotes hỗ trợ `\\`, `\"`, `\$`, `\n`, `\r`, `\t`. Sau quote chỉ có whitespace/comment. Không multiline literal, interpolation hoặc shell evaluation.
- File thiếu không tạo file và giữ form. Lỗi đọc/UTF-8/cú pháp key app không apply một phần. Validation endpoint/token vẫn thuộc Session::new; lưu không thực hiện request.
- Lưu validate file cũ, giữ nguyên các dòng ngoài 5 key app (thêm newline cuối nếu thiếu), gom key app trùng, xuất double-quoted có escape. File tạm create_new cùng thư mục, sync_all rồi rename thay thế đích. Lỗi giữ file cũ, dọn temp best-effort.
- Settings không derive Debug; lỗi chỉ dùng thông báo cố định, không chứa giá trị/OS error. Tests dùng synthetic values trong temp riêng, không đọc/in file thật; không có environment-variable race.
- Token **plaintext**, không mã hóa. Unix tạo file mode 0600; Windows ACL kế thừa thư mục cá nhân. `.env`/`.env.*` bị Git ignore; `.env.example` track được. Không quản lý ACL Windows riêng, không chống người đã có quyền đọc thư mục, không khóa/merge concurrent writes: chỉ một writer, không edit file từ app khác lúc lưu.

## Bug Fix Matrix

| Vấn đề cũ | Giải pháp trong snapshot này | Bằng chứng tự động |
| --- | --- | --- |
| Ước lượng dòng, trần 70% và min 120 gây clipping/đuôi trống | Đo layout thực; giới hạn theo desktop/scale | Hai thẻ có nội dung/nút; xuống dòng; geometry desktop nhỏ/scale 2 |
| Popup thành khối nền đen ngoài thẻ | Window alpha trong suốt, nền từng card | Pixel alpha ngoài card = 0, vùng card vẫn có alpha/nội dung |
| Overflow/footer có thể bị khuất | Footer ngoài scroll, viewport bounded và content intrinsic | Nhãn +1 và Tắt hết nằm trong viewport 380×360 |
| Thẻ biến mất ngay / cửa sổ đóng trước exit | Presentation snapshot tách khỏi delivery, disabled khi exit | Test transition thuần + UI giữ frame exit rồi đóng |
| Không có dismiss-all rõ ràng | Nút Tắt hết dùng clear, không close Manager | Xóa nháp/overflow rồi nhận demo mới được |
| Chuyển động không theo accessibility | Windows animation preference + theme motion; lỗi đọc thì tắt | Test reduced motion không chờ event/timeout |
| TOAST-001: tin liên tiếp tạo nhiều thẻ cho một hội thoại | Gom bằng account/conversation/user-group + provenance, thay Message mới nhất và giữ ID/vị trí/nháp | Direct/group khác sender; account/type/conversation/session isolation; cập nhật khi đủ 5 không tăng overflow |
| TOAST-002: composer luôn chiếm chỗ | Compact ẩn input; click thân card mở composer có key ổn định; Thu gọn giữ nháp; giới hạn nội dung theo TOAST-005 | Offscreen tin 1+tin 2 đúng thứ tự, không placeholder/Gửi khi compact; expanded có input, focus/typing qua incoming update, Thu gọn/reopen và Enter |
| TOAST-003: reply cũ có thể xóa tin/nháp đến trong lúc gửi | So count/draft snapshot trước khi xóa; giữ card về Idle và mint idem mới | Async callback bị chặn tới khi tin mới đến; draft edits trong flight; failure/retry regressions |
| TOAST-004: tin 2 thay thế tin 1 trong toast đã gom | Giữ mọi arrival trong `messages` theo receive order; compact preview từng tin, expanded vẽ đủ body; sender riêng cho group; snapshot dùng Arc thay clone sâu | 512 arrivals giữ đủ; tin 1/tin 2 có bounds/thứ tự đúng; group Alice/Bob/focus; collapse/reopen; scroll 40 entries, tin đầu dài 80 dòng chỉ cắt preview |
| TOAST-005: một tin quá dài đẩy toast khác khỏi stack | Compact mỗi tin tối đa 3 rendered lines, literal `...` khi cắt; expanded full history trong nested scroll max_h=min(240 logical px, 30% logical work-area height), composer ở ngoài | Pixel test dots đúng dòng3 và không bị native clamp giấu; wrap/long word/newline/Unicode, soft-wrap giữ shaped boundary của space+combining mark; full original trong Manager; scroll expanded giữ popup size/next toast/reply, full history + nháp vẫn nguyên |
| TOAST-006: nhiều tin chưa đọc kéo dài toast compact tới hết màn hình | Shared nested history scroll cả hai mode; compact đo 5 preview cuối, min với hard cap 240 logical px/30% work-area; cue tin cũ và scrollbar native, không cắt entries | 23 tin ban đầu thấy đúng 5 mới nhất; cue +18/pixel scrollbar khi hover; cuộn đầu/cuối và incoming giữ size; 23 tin wrap không đẩy toast kế tiếp; app23/cards21/engine1 pass |
| UI-001: vùng history/inline reply không cần thiết | Bỏ UI/state/caller nhưng giữ popup replies/tray | Offscreen form có controls cần thiết, không có inline reply; popup regression |
| CFG-001: token mất khi restart | Nạp startup, Lưu/Nạp explicit, giữ token masked | Roundtrip đủ 5 fields, IDs rỗng, HTTP true/false, không tự kết nối |
| CFG-002: ghi đè biến ngoài app/file hỏng | Giữ dòng ngoài app, reject lỗi trước khi thay file | CRLF, duplicate keys, comments, UTF-8 sai và filesystem errors |
| CFG-003: ký tự đặc biệt mất dữ liệu | Escape/parse quoted strings không interpolation | Roundtrip quote, backslash, dollar, hash, Unicode và whitespace |
| CFG-004: Nạp cần chọn file `.env` khác đường startup/save | Native file picker không lọc extension; import atomic vào form, giữ đường lưu cạnh executable và không tự kết nối | Offscreen phát dialog, hủy/file thiếu/hỏng/UTF-8 sai giữ form; file Unicode hợp lệ nạp đủ 5 fields, không auto-save/reconnect; Lưu không ghi đè file import |

## Kiểm tra và giới hạn bằng chứng

**Chuẩn bị commit chung, 2026-12-06, Windows MSVC:** source hiện tại đạt **54/54 scoped Rust tests** = settings 9 + cards 21 + engine reply routing/provenance 1 + app/offscreen 23, không failed/ignored; `cargo check` và `cargo fmt --check` exit0. Commands tuyệt đối ở README mục Đã kiểm chứng. Đây là evidence attempt 1 trong cùng session; revision harness không đổi Rust source/package 0.1.0/dependency nên không chạy lại checks Rust không bị ảnh hưởng.

**Revision harness monitor, 2026-12-06:** lệnh `powershell.exe -NoProfile -NonInteractive -ExecutionPolicy Bypass -File D:/Code/zrust-notify-cpui/scripts/test-monitor-resources.ps1` đạt **6/6 scoped checks, exit0**. Theo ngoại lệ người dùng duyệt, chỉ harness đổi reference interval: AST tìm statement ngay sau baseline CPU/time đầu và sau mỗi sample CPU/time; process-local breakpoints đọc counter từ Process object riêng và Stopwatch timestamps độc lập, dọn trong `finally`. Reference không dùng CPU_pct/counter variables của monitor; giữ tolerance **0,15 s** và tất cả assertions normalization/row-count/CPU/RAM/cleanup, thêm check elapsed windows và đủ ba reference samples. CPU tái dựng **0,562631 s**, reference **0,562500 s** (lệch **0,000131 s**); monitor/reference windows **1,016/0,966 s**. Negative control chỉ nhân CPU_pct trong process test lên bốn lần: CPU assertion vẫn bắt được lỗi, exit1 như mong đợi; không sửa source monitor, tham số hoặc output.

**Lỗi attempt 1 đã xử lý:** hai lần nguyên vẹn và hai diagnostics trước correction exit1 vì test so outer interval **0,796875 s** với sample counter **0,640625 s**, gồm thêm **0,156250 s** CPU ngoài sample. Không hạ/xóa/skip assertions hoặc bù CPU ngoài sample vào công thức monitor. Chi tiết/lệnh/điều kiện dừng tại [docs/resource-monitor.md](docs/resource-monitor.md). Chưa chạy lại release/full suite/GUI/TLS/GNU/Linux/macOS. Workers test và breakpoints tạm được dọn, không dừng app đang chạy.

**Toast-scroll, 2026-12-06, Windows MSVC:** **45/45 scoped pass = app/offscreen 23 + cards 21 + engine routing/provenance 1**, final runs không failed/ignored; check/fmt/whitespace exit0. Thêm 2 UI regressions cho viewport 5 tin mới nhất, idle cue, scrollbar pixel khi hover, wheel đầu/cuối, incoming không tăng size, wrapped history và toast kế tiếp; các regression composer/focus/nháp/expanded vẫn pass. Red-before-fix exact test failed1/exit101 vì thiếu cue. App runs trung gian 16/23 rồi 21/23 phát hiện plain Text response rect rỗng, container đo nhận click riêng và cue làm vị trí wheel cố định cũ trỏ ra ngoài history; sửa source bằng keyed entry container/click routing, so extent với cap thật, harness wheel dùng bounds history. Exact size check giữ nguyên để bắt cue sai ở danh sách 5 tin; không hạ/xóa/skip assertions. Release output cũ `target/grouped-toast-history` exit101 do executable đang chạy khóa file; output riêng `target/toast-scroll` exit0, 4 phút 57 giây, artifact 6.486.016 byte, 0 cargo/rustc/link sau build. Lệnh/SHA256 và release evidence tại [docs/toast-layout.md](docs/toast-layout.md). GUI Windows thật, scrollbar drag, IME/focus desktop, DPI/multi-monitor, GNU cross-build và library Linux/macOS chưa verify; không full suite/deploy/launch hoặc đổi schema/Manager/protocol/version 0.1.0.

**Revision attempt 3 — shaped soft-wrap boundary, 2026-12-06, Windows MSVC:** 21/21 app/offscreen pass, không failed/ignored. `rfind(' ') + 1` trước đây không luôn là shaped boundary: space có combining mark có thể bị tách rồi trim mất. `compact_body` nay kiểm membership trong `ends` trước khi thay measured cutoff. Regression fixture `format!("a \u{0301}{}", "x".repeat(200))` ở 120/348 logical px phải giữ nguyên space+mark và không bắt đầu dòng bằng mark rời; vẫn chạy pixel tests literal dots đúng dòng3. Red-before-fix exact test chạy 1, failed1 exit101; sau sửa app21 pass. Không chạy lại cards21/engine1 vì không chạm; 43/43 phía dưới là evidence attempt trước. Fmt/check/release exit0; check 1,52 giây, release incremental 20,50 giây. Artifact mới tại `D:/Code/zrust-notify-cpui/target/grouped-toast-history/release/zrust-notify-cpui.exe`, **6.476.288 byte**, SHA256 `6120dc3bbedb1f957aab4cf64bcf01934283cc50bf4e56335ea063b9a061c381`; 0 cargo/rustc/link. Không full suite hoặc GUI/cross-target; không đổi schema/height cap/Manager/reply semantics.

**Attempt trước revision 3 — giới hạn tin dài, 2026-12-06, Windows MSVC:** 43/43 scoped pass = app/offscreen 21 + cards 21 + engine routing/provenance 1. Kiểm preview đo font ở 120/348 logical px với tiếng Việt, CJK, emoji ZWJ, dấu tổ hợp, long word và newline; chỉ thêm `...` khi cắt. Renderer pixel test so native clamp với không clamp và bỏ dots: dots nằm trên rendered line3, hai dòng đầu không đổi. Expanded giữ full body, scroll top/bottom không đổi popup size/next toast/composer; dữ liệu và draft giữ qua collapse. App runs trung gian 19/21 và 20/21 do lookup `Alice: ` không nhận wrap sau `:` và gesture cũ bám outer stack; harness dùng prefix đúng, settle resize và bắt đầu wheel gesture mới. Không hạ/xóa/skip assertions, không full suite. Lệnh và các phần chưa verify ở [docs/toast-layout.md](docs/toast-layout.md); GUI Windows thật, GNU cross-build và Linux/macOS runtime chưa kiểm trong task này.

Check/build giới hạn tin dài: fmt/diff whitespace, `cargo check` và release offline/locked exit0; check 1 phút 55 giây, release incremental 12,17 giây theo Cargo ngày 2026-12-06. Artifact `D:/Code/zrust-notify-cpui/target/grouped-toast-history/release/zrust-notify-cpui.exe`, **6.469.120 byte**, SHA256 `68ab90855ffd7302a15682344707f40f7efc15da7fca600def565a2bcc4590c7`. Không deploy/launch; 0 process cargo/rustc/link sau build. Artifact retained-history bên dưới là lịch sử.

**Lịch sử trước giới hạn 3 dòng — retained history + compact ẩn input, 2026-12-06, Windows MSVC:** 41/41 scoped pass = cards 21 + app/offscreen 19 + engine routing/provenance 1; fmt/diff whitespace pass. Tests phủ text/bounds/thứ tự tin 1+tin 2 khi compact và expanded, single body 100 dòng không clamp, không input compact, input có khi expanded, collapse/reopen giữ nháp, group sender/focus, 512 arrivals + Arc snapshot sharing, scroll 40 tin ở cả hai mode, completion UI-frame draft race. App run đầu revision 17/19: test long đặt header/tin cuối ngoài viewport 380×360 cố định và ngưỡng kiểm tra cũ; sửa harness bằng cuộn tới control/biên viewport thật, giữ assertion và rerun 19/19. Không thêm skip/xfail, không chạy full suite. Lịch sử unbounded và `Arc` copy-on-write: mỗi tin mới có thể clone Vec một lần nếu snapshot cũ còn sống, tổng chi phí copy tăng theo bình phương độ dài active card; chưa benchmark memory/performance hoặc GUI desktop thật.

**Trước sửa giữ lịch sử — grouped compact toast, 2026-12-06, Windows MSVC:** 34/34 scoped pass = cards 18 + app/offscreen 15 + engine routing/provenance 1; format pass. Commands đầy đủ ở README mục bằng chứng grouped toast. Test Enter chờ callback nền có deadline 2 giây, không giả định synchronous completion. Lần UI mới đầu đã phát hiện lookup text sai (value thay vì label) và kỳ vọng editor tồn tại sau successful dismissal sai; lần Enter đầu phát hiện callback vẫn Sending, đã sửa test chờ completion thực và chạy lại. Không thay/hạ regression expectation hoặc skip. Không chạy full suite; GUI Windows là duy nhất; library Manager/Message dùng chung đa nền tảng, chỉ MSVC có sẵn để chạy/build. Không cài GNU/Linux target. Focus IME/Unikey, multi-monitor/DPI và desktop thật vẫn chưa verify.

Release retained toast history + compact ẩn input MSVC offline/locked ngày 2026-12-06: exit0, cargo báo **16,43 giây** incremental, artifact `D:/Code/zrust-notify-cpui/target/grouped-toast-history/release/zrust-notify-cpui.exe`, **6,449,152 byte**, SHA256 `a3301a18cbc8ca67d71a09fa4d93d2323b4c4d9ef44a851272a637ab5892b9ef`. Command release cũ vào `target/grouped-toast` exit101 `Access is denied (os error 5)` vì executable cũ trong thư mục đó đang chạy; không kill/launch app, dùng output riêng. Không còn process cargo/rustc/link; không deploy, không sửa artifact cũ. Artifact 6,446,592 byte hash `d01c...` là trước revision.

Release grouped toast trước sửa lịch sử ngày 2026-12-06: exit0, **6 phút 21 giây**, `D:/Code/zrust-notify-cpui/target/grouped-toast/release/zrust-notify-cpui.exe`, **6,440,448 byte**, SHA256 `23492c168ea23989ec38c6ee343bec19eb0e51d1220431f6349674027e5a2afd`.

Lệnh recovery settings trước thay đổi grouped toast (PowerShell; cwd `D:/Code/zrust-notify-cpui`, không launch/deploy app, không full suite):

```powershell
cargo test --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --locked --offline --target-dir D:/Code/zrust-notify-cpui/target/settings-final --bin zrust-notify-cpui app::tests -- --list
cargo test --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --locked --offline --target-dir D:/Code/zrust-notify-cpui/target/settings-final --lib settings::tests
cargo test --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --locked --offline --target-dir D:/Code/zrust-notify-cpui/target/settings-final --bin zrust-notify-cpui app::tests
cargo test --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --locked --offline --target-dir D:/Code/zrust-notify-cpui/target/settings-final --lib cards::tests
cargo build --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --locked --offline --release --target-dir D:/Code/zrust-notify-cpui/target/settings-final --bin zrust-notify-cpui
cargo fmt --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --check
git -C D:/Code/zrust-notify-cpui check-ignore --no-index .env .env.local dist/.env src/.env.123.tmp
# Lệnh tiếp theo phải exit1 (example không bị ignore), không phải lỗi cấu hình:
git -C D:/Code/zrust-notify-cpui check-ignore --no-index .env.example
```

**Recovery 2026-12-06:** 32/32 scoped pass = app 11/11 (8 popup + 3 form), settings 9/9, cards 12/12; không failed/ignored. Format/ignore checks pass. Metadata trỏ đúng `D:/Code/zrust-notify-cpui/Cargo.toml`, `src/main.rs` include app trên Windows và app include tests qua cfg(test). Fresh target `settings-final` compile source hiện tại, `--list` và execution đủ 11: số 8 cũ không chứng minh 3 form tests đã chạy. Chưa đủ evidence xác định stale artifact/source path của lần cũ. Fingerprint source trước/sau giống nhau, HEAD `b8bc684315111f7316ba72a3d911fe1a8729f47e`/index trống giữ nguyên; không sửa source trong recovery.

Release alternate MSVC thành công: `D:/Code/zrust-notify-cpui/target/settings-final/release/zrust-notify-cpui.exe`, **6,443,520 byte**, SHA256 `ce222aaa7f73ec25f87efa79b08626032a9fb0e23026c692dfed6d6b5be16f79` (2026-12-06). Script build không hỗ trợ alternate output; không dùng lại output thường bị khóa, không chạm dist/deploy, không kill/launch app. File `.env` nếu chạy artifact này sẽ nằm trong `target/settings-final/release/`, nhưng recovery không launch hoặc tạo credential thật. Chỉ Windows MSVC được build hiện tại; library settings/cards không có nhánh platform bị bỏ khỏi source, Unix mode 0600 chưa chạy trên Unix.

Đã nói sai → đúng: mô tả cũ token chỉ RAM/bị xóa sau kết nối và history 12 tin không còn đúng; `.env` nay lưu explicit còn cửa sổ chính chỉ cấu hình. Chưa verify settings bằng interactive desktop, ACL deploy, Linux/macOS runtime hoặc GNU cross-build; máy này chỉ có target Windows MSVC. Test fail/0 test hoặc build fail là điều kiện dừng, không in `.env` để chẩn đoán.

Chạy tại repo root (ví dụ `D:\Code\zrust-notify-cpui`):

```powershell
cargo test --locked --offline --bin zrust-notify-cpui
cargo fmt --check
python C:\Users\ngohu\.agent-rules\check_docs_sync.py
```

- **Lịch sử popup, 2026-12-06 (không phải số test recovery hiện tại):** snapshot popup trước các sửa đổi settings độc lập đã chạy `cargo test --locked --offline`: **37 pass = 29 library + 8 Windows UI**, format pass. Trước commit kiểm lại **8/8 Windows UI** và format trên snapshot chính xác của staged tree trong `target/`; không dùng working tree có sửa đổi đồng thời làm bằng chứng cho commit này.
- Các test UI dùng renderer CPUI offscreen và accessibility tree, không chạy desktop GUI. Test UI last-card exit trở về sớm nếu Windows tắt animation; test transition thuần vẫn luôn kiểm entry/exit/reduced motion.
- Cross-build release GNU, kích thước/hash exe GNU và 29 test trong README là bằng chứng VM **lịch sử**, không phải release MSVC recovery ở trên. Không cài dependency, deploy hay chạy GUI trong recovery.
- Chưa kiểm trực tiếp transparency/compositing, focus/IME Unikey, animation cảm nhận, fullscreen, multi-monitor/DPI, tray/single-instance hoặc TLS với node thật. API work-area hiện không phải lựa chọn monitor theo từng cửa sổ; test geometry giả lập không chứng minh multi-monitor ngoài đời.
- Nếu test fail/0 test hoặc blob staged khác snapshot đã review thì dừng commit và điều tra; không sửa test/hook để đi tiếp. Các thay đổi working tree độc lập phải giữ nguyên, không đưa lẫn vào commit popup.
