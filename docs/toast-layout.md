# Giới hạn nội dung toast

Cập nhật 2026-12-07; package 0.1.0. Workspace `D:/Code/zrust-notify-cpui`. Agent ZCode, ref `zcode/20261207-100038`. Bằng chứng triển khai/build bên dưới giữ theo ngày lịch sử.

## Kiểm mới trước commit monitor/startup/version — 2026-12-07

Windows MSVC: **51/51 scoped tests pass** = app/offscreen + helpers **38** + winutil **3** + settings **9** + engine SSE streaming **1**, không failed/ignored. Execution theo Cargo lần lượt **18,70/0,05/0,23/0,20 giây**; `cargo check` exit0 (**1,29 giây** theo Cargo), `cargo fmt --check` exit0. Nhóm app kiểm startup hidden/config/error/tray policy, đúng epoch/SSE notice một lần, chuyển màn hình giữ thẻ/nháp/editor/expand, clearance/version và regressions toast; Win32 kiểm enumeration/work-area/cycle/fallback và post tới message-only window. Settings roundtrip gồm monitor; regression streaming kiểm luồng SSE/resume hiện dùng `STATUS_CONNECTED` chung.

Lệnh PowerShell từ bất kỳ CWD nào, dùng debug output có sẵn, không deploy/launch:

```powershell
cargo test --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --locked --offline --target-dir D:/Code/zrust-notify-cpui/target/settings-final --bin zrust-notify-cpui app:: -- --test-threads=1
cargo test --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --locked --offline --target-dir D:/Code/zrust-notify-cpui/target/settings-final --bin zrust-notify-cpui winutil::tests -- --test-threads=1
cargo test --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --locked --offline --target-dir D:/Code/zrust-notify-cpui/target/settings-final --lib settings::tests
cargo test --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --locked --offline --target-dir D:/Code/zrust-notify-cpui/target/settings-final --lib engine::tests::streaming_invalid_unknown_self_backlog_and_restart -- --exact
cargo check --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --locked --offline --target-dir D:/Code/zrust-notify-cpui/target/settings-final --bin zrust-notify-cpui
cargo fmt --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --check
git -C D:/Code/zrust-notify-cpui diff --check
```

**Sai → đúng:** số **89/89** dưới mục triển khai chọn màn hình/tự kết nối là bằng chứng trước lần chuẩn bị commit này; số mới là **51/51** theo các filter trên. App/helpers là **38**, Win32 là **3**, tổng binary **41**; không gọi cả41 là app tests. `tray.rs` chưa có module test riêng: filter `tray::` ra 0 tests không phải pass. Test message-only posting không chứng minh balloon/menu hoạt động live. Nếu post thành công nhưng `Shell_NotifyIconW(NIM_MODIFY)` thất bại sau đó, tray chỉ ghi status line; form vẫn ẩn, người dùng cần mở app để xem lỗi balloon. Kết nối không bị hủy. SPEC đã sửa hai mô tả cũ 5 key thành **6** key `.env`.

**Điều kiện dừng:** fail/0 tests/thiếu regression startup-monitor, source đổi sau kiểm, thiếu key monitor khi roundtrip hoặc mất nháp/thẻ khi chuyển màn hình phải điều tra trước commit. **Chưa làm / chưa verify:** không full suite, các test cards/engine độc lập khác hoặc resource-monitor, không release build lại/deploy/restart app; không đọc credential thật. Windows MSVC đã kiểm; Windows GNU dùng cùng source UI nhưng chưa cross-build, library Linux/macOS chưa chạy. Chưa GUI/tray balloon/menu native, node live, chuyển hai màn hình mixed-DPI, IME/click-through; reaction/quoted reply vẫn chỉ là kế hoạch. Các ghi chú không commit/push trong bằng chứng cũ mô tả thời điểm triển khai trước.

## Nâng tới đường đỏ và hiển thị version — 2026-12-07

Agent ZCode, ref `zcode/sess_aebcef87-560d-4753-b589-7bb1d8349aaa`; package **0.1.0**. Ảnh yêu cầu mới cho thấy cần nâng đáy cụm thêm khoảng **42 px** trên bản đã nâng1,5 lần nút. `popup_ui` dùng `stack_lift = 1.5 × theme.control_height + 42` logical px, cộng cùng giá trị vào gap và content height gửi geometry. Theme nút32: khe stack/footer **96 logical px** (cũ54); nút48: **120 logical px** (cũ78). Nút Tắt hết/padding/footer/neo desktop không đổi; vùng trống alpha0. Các số là hằng số thiết kế ngày2026-12-07, không phải nhận diện input hoặc số đo desktop/DPI thực.

`src/main.rs::APP_TITLE` dùng `concat!("Zrust Notify CPUI v", env!("CARGO_PKG_VERSION"))`; không thêm nơi khai báo số version. Main/popup title, heading form, title khay ẩn, tooltip và dòng đầu menu chuột phải cùng hiển thị **Zrust Notify CPUI v0.1.0**. Dòng menu dùng `MF_GRAYED`/ID105, separator trước các lệnh demo/mở/thoát đang có; không đổi handlers, mutex/class hoặc settings.

Lệnh PowerShell từ bất kỳ CWD nào; output release này tách khỏi process đang chạy tại `target/release`:

```powershell
$env:ZRUST_POPUP_RENDER_DIR = 'D:/Code/zrust-notify-cpui/target/toast-clearance-renders'
cargo test --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --locked --offline --target-dir D:/Code/zrust-notify-cpui/target/settings-final --bin zrust-notify-cpui app:: -- --test-threads=1
cargo build --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --locked --offline --target-dir D:/Code/zrust-notify-cpui/target/settings-final --release --bin zrust-notify-cpui
cargo fmt --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --check
git -C D:/Code/zrust-notify-cpui diff --check
Remove-Item Env:ZRUST_POPUP_RENDER_DIR
```

Windows MSVC **33/33 scoped app/offscreen + helper tests pass**, không failed/ignored; Cargo execution **9,58 giây**, compile **13,77 giây**. Kiểm pixel/accessibility khe96/120, footer vẫn cách đáy popup6 và đáy work-area16 logical px, khoảng trống alpha0; các regression overflow/scroll/compact/reply/draft/animation giữ pass. Heading phải khớp chính xác APP_TITLE và controls form cũ còn đủ. Đã xem `target/toast-clearance-renders/toast-stack-redline-32.png` (**380×238 px**, offscreen scale1), chuyển từ BMP do test tạo. Release MSVC locked/offline **exit0, 19,51 giây** theo Cargo, tại `D:/Code/zrust-notify-cpui/target/settings-final/release/zrust-notify-cpui.exe`, **6.560.768 byte**, timestamp local **2026-12-07 09:08:48 +07:00**, mới hơn ba source main/app/tray. SHA256 `0265abcce7ea9a5dc373ceaf75808c0fea76080f58a64ba578e3f8b34a5f6dd5`. `.env` sẵn cạnh bản mới khớp byte với `target/release/.env` cạnh process đang chạy; chỉ so hash nội bộ, không in credential/hash credential hoặc sửa/copy file.

**Sai → đúng:** lần đầu32/33 pass, exit101 vì assertion version mới đọc `node.value()`; heading CPUI dùng `node.label()`, xác nhận trong source dependency. Người dùng duyệt sửa riêng property này; giữ so sánh chính xác APP_TITLE, không hạ/xóa/skip kiểm tra. Chạy lại đủ33 pass. Fmt check đầu exit1 do xuống dòng import mới trong tray; sửa format, không đổi hành vi.

**Điều kiện dừng:** fail/0 tests, footer lệch anchor, khe khác96/120 tại hai theme trên, khoảng trống có nền, heading thiếu version hoặc menu làm mất lệnh cũ phải điều tra. **Chưa làm / chưa verify:** không restart/launch/deploy app, commit/push hoặc full suite; chưa quan sát GUI/menu Windows native, DPI/multi-monitor/click-through, node live. Windows MSVC đã build/test; Windows GNU dùng cùng GUI source nhưng chưa có target để cross-build; Linux/macOS chỉ stub/library không đổi và không chạy lại. Không thay engine/cards/settings/resource-monitor, schema hoặc dependency; không chạy tests độc lập của các module này. Đóng bản cũ bằng menu Thoát trước khi mở executable mới vì single-instance sẽ chuyển tiếp về process cũ. Các mục bên dưới là bằng chứng lịch sử trước revision nâng42px/version này.

## Chọn màn hình và tự kết nối ẩn — 2026-12-07

Agent ZCode, ref `zcode/sess_1233c965-7c2b-48e1-bf1b-982548a7a5e0`; package **0.1.0**. Popup không còn chỉ neo màn hình chính: `winutil::monitors()` enumerate `EnumDisplayMonitors`/`GetMonitorInfoW`, lưu `szDevice` + `rcWork` + primary; form và menu khay có **Chuyển màn hình thông báo** cycle qua màn hình kế. `NotifyApp.monitor` giữ chuỗi rỗng = primary; tên đã lưu không còn (hot-unplug) fallback primary mà không xoá giá trị trên đĩa. Geometry và history cap đều dùng work-area màn hình chọn; đổi vị trí gọi `request_repaint` để layout/scale tính lại. Thẻ, nháp, editor, trạng thái expand và `entered` không đổi khi chuyển. Lựa chọn chỉ ghi đĩa qua **Lưu .env** vào key thứ sáu `ZRUST_NOTIFY_MONITOR`; file cũ thiếu key vẫn hợp lệ.

Startup đọc `.env` cạnh executable; nếu không `--demo`, node URL và token khác rỗng (IDs optional), app arm đúng một lần auto-connect và **không mở cửa sổ chính** khi tray sẵn sàng. `preflight`/`run` chạy nền như nút Kết nối. Chỉ status `engine::STATUS_CONNECTED` — phát sau khi HTTP 200 và content-type `text/event-stream` hợp lệ — của đúng epoch startup mới gửi **một** balloon `NIF_INFO`/`NIIF_INFO` qua `NIM_MODIFY`; nhấp balloon mở cửa sổ chính. Reconnect, manual connect, epoch cũ và lần gọi lặp không phát lại. Cấu hình validate lỗi hoặc tray không sẵn sàng mở form; phiên startup kết thúc lỗi cũng mở form và giữ thông báo lỗi. File thiếu/parse lỗi/thiếu node hoặc token không tự kết nối và không dùng credential cũ còn trong form. `--tray` không có credentials vẫn ẩn như trước.

Lệnh PowerShell từ bất kỳ CWD nào; build release vào output riêng vì executable đang chạy khóa `target/settings-final/release`:

```powershell
cargo test --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --locked --offline --target-dir D:/Code/zrust-notify-cpui/target/settings-final --bin zrust-notify-cpui -- --test-threads=1
cargo test --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --locked --offline --target-dir D:/Code/zrust-notify-cpui/target/settings-final --lib settings::tests
cargo test --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --locked --offline --target-dir D:/Code/zrust-notify-cpui/target/settings-final --lib engine::tests
cargo test --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --locked --offline --target-dir D:/Code/zrust-notify-cpui/target/settings-final --lib cards::tests
cargo check --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --locked --offline --target-dir D:/Code/zrust-notify-cpui/target/settings-final --bin zrust-notify-cpui
cargo build --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --locked --offline --release --target-dir D:/Code/zrust-notify-cpui/target/monitor-autoconnect --bin zrust-notify-cpui
cargo fmt --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --check
git -C D:/Code/zrust-notify-cpui diff --check
```

Kiểm **2026-12-07, Windows MSVC: 89/89 scoped Rust tests pass** = app/offscreen + winutil **41**, settings **9**, engine **18**, cards **21**; không failed/ignored. App tests kiểm 5 tổ hợp node/token, file thiếu/lỗi, demo offline, tray lỗi/`--tray`, config lỗi mở form, session startup lỗi/stale/manual, notice đúng epoch/SSE một lần, và giữ thẻ/nháp/editor/expand/entry khi chuyển màn hình. Winutil tests enumerate màn hình thật (device không rỗng, work-area dương, đúng một primary, `work_area(device)` khớp), cycle/fallback không dùng index cũ, và post tới message-only window rồi `PeekMessageW` nhận đúng. `cargo check` exit0 **4,50 giây**; `cargo fmt --check` và `git diff --check` pass. Release locked/offline **exit0, 9 phút 59 giây** (target sạch); artifact `D:/Code/zrust-notify-cpui/target/monitor-autoconnect/release/zrust-notify-cpui.exe`, **6.573.056 byte**, timestamp **2026-12-07 09:52:16 +07:00**, SHA256 `b27bb53ee7a671871a4716853674bf1a9e2b1997d260882ba7cdc8efc5b445db`.

**Sai → đúng:** build đầu vào `target/settings-final/release` exit101 `failed to remove ...zrust-notify-cpui.exe: Access is denied. (os error 5)` vì executable cũ đang chạy giữ file; không kill app, build lại vào `target/monitor-autoconnect` và thành công. Fmt check đầu exit1 vì hai đoạn test/điều kiện mới; chạy `cargo fmt`, sau đó check pass, không đổi hành vi/assertion. Không hạ/xóa/skip test nào.

**Điều kiện dừng:** 0 tests, thiếu các regression startup/monitor, auto-connect chạy khi thiếu node/token, notice lặp ở reconnect hoặc phát trước SSE, chuyển màn hình làm mất thẻ/nháp, hoặc fallback không về primary đều phải điều tra. **Chưa làm / chưa verify:** không deploy/restart app, không copy `.env`, không commit/push; chưa quan sát balloon/menu native, chuyển giữa hai màn hình DPI khác nhau, click-through hoặc node live; Windows GNU/Linux/macOS chưa chạy. Người dùng cần **Thoát** bản cũ rồi mở executable mới, đặt `.env` cạnh nó để dùng auto-connect. Package/dependency/schema replay/target support không đổi. `docs/resource-monitor.md` giữ nguyên vì bộ đo process ngoài app không chạm monitor/popup.

## Khoảng trống dưới cụm toast

Thiết kế **2026-12-07**, package **0.1.0**, ref `zcode/sess_2359737d-c6e7-4c83-befe-e5c19119d747`: `src/app.rs::popup_ui` chỉ tăng gap giữa outer stack scroll và footer từ 6 lên `6 + 1,5 × ui.theme().control_height` logical px. Nút Tắt hết dùng chính control height này của CPUI; không thêm option/dependency/state đo riêng. Cộng cùng `stack_lift` vào content height gửi cho `layout_popup_window`, giữ nguyên `toast::geometry` neo dưới-phải, padding6 và footer controls. Vì vậy stack đi lên thêm48 logical px với nút32, hoặc72 với nút48; khe tổng54/78 logical px. Khoảng trống giữ alpha0. Các số là hằng số thiết kế, không phải benchmark hoặc bảo đảm phù hợp mọi input app khác.

Lệnh PowerShell từ bất kỳ CWD nào; debug output không đè release đang chạy, không dùng build script có deploy mặc định:

```powershell
$env:ZRUST_POPUP_RENDER_DIR = 'D:/Code/zrust-notify-cpui/target/toast-clearance-renders'
cargo test --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --locked --offline --target-dir D:/Code/zrust-notify-cpui/target/settings-final --bin zrust-notify-cpui app:: -- --test-threads=1
cargo build --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --locked --offline --target-dir D:/Code/zrust-notify-cpui/target/settings-final --bin zrust-notify-cpui
cargo fmt --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --check
git -C D:/Code/zrust-notify-cpui diff --check
Remove-Item Env:ZRUST_POPUP_RENDER_DIR
```

Kiểm **2026-12-07, Windows MSVC: 33/33 scoped app/offscreen + helper tests pass**, không failed/ignored; Cargo execution **10,17 giây**, compile15,01 giây. Debug build trước đó exit0 (**24,78 giây** theo Cargo), artifact `D:/Code/zrust-notify-cpui/target/settings-final/debug/zrust-notify-cpui.exe`; final format check exit0. Regression mới kiểm actual button bounds32/48, footer bottom cách đáy popup6 và work-area16 logical px, khe stack/footer54/78 qua pixel surface và vùng trống alpha0; overflow/scroll/dismiss/reply/history/animation regressions đều pass. Đã xem ảnh offscreen `target/toast-clearance-renders/toast-stack-clearance-32.png`, chuyển từ BMP do test tạo.

**Lỗi đã gặp → xử lý:** lần đầu32/33 pass, exit101: `compact_single_long_message_clamps_and_close_does_not_expand` còn assert toàn popup <200 logical px, không tính phần nâng mới. Người dùng đã cho phép cập nhật riêng assertion: trừ `1,5 × chiều cao nút` đo từ accessibility trước khi so với cùng ngưỡng200; giữ nguyên preview <70 logical px, literal ba dòng/dots, original và click-close assertions. Chạy lại đủ33 pass; không skip/xfail/xóa tests. Fmt check đầu exit1 do format test mới, đã chạy formatter rồi final check pass.

**Điều kiện dừng:** test fail/0 tests, footer dịch vị trí, khe không tăng đúng1,5 lần nút, vùng trống có nền hoặc overflow footer bị khuất phải điều tra. **Chưa làm / chưa verify:** không full suite hoặc release build lại/deploy/restart app; GUI native/DPI/multi-monitor và click-through tới input phía sau chưa kiểm. Computer Use không thấy cửa sổ top-level của process đang chạy tại lúc quan sát, không coi đó là kiểm chứng GUI. Chỉ có target Windows MSVC được cài/build; Windows GNU dùng cùng source GUI nhưng chưa cross-build; Linux/macOS chỉ stub/library không đổi, không chạy lại hoặc cài target. `docs/resource-monitor.md` giữ nguyên vì công cụ đo process không đổi và không có benchmark mới. Các thay đổi docs/kế hoạch message actions của phiên khác được giữ nguyên; không stage/commit/push.

### Release giữ credential — 2026-12-07

Bổ sung sau lần kiểm33 tests ở trên: `cargo build` release Windows MSVC **exit0**, Cargo báo **41,59 giây**. Artifact `D:/Code/zrust-notify-cpui/target/release/zrust-notify-cpui.exe`, **6.558.208 byte**, timestamp local **2026-12-07 08:48:42 +07:00**, mới hơn `src/app.rs`; kiểm sau build không còn cargo/rustc/link. Không dùng build script deploy mặc định hoặc đè executable đang chạy tại `target/settings-final/release`.

Đã giữ nguyên `D:/Code/zrust-notify-cpui/target/settings-final/release/.env` và dùng `System.IO.File.Copy(source, destination, false)` tạo `D:/Code/zrust-notify-cpui/target/release/.env` khi đích chưa tồn tại. Hash SHA256 hai file khớp cả trước/sau build; không đọc/in giá trị credential hoặc ghi hash vào docs. Hai file bị Git ignore. `settings::path_for_executable` nạp `.env` cạnh executable, nên bản mới có sẵn credential đã lưu; startup ở thời điểm build đó vẫn không tự kết nối; mục chọn màn hình/tự kết nối phía trên là hành vi mới.

Lệnh PowerShell từ bất kỳ CWD nào; chỉ chạy khi executable đích không đang chạy. Nếu đích bị khóa, chọn output khác và giữ `.env` tương ứng; không tự kill app:

```powershell
cargo build --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --locked --offline --release --target-dir D:/Code/zrust-notify-cpui/target --bin zrust-notify-cpui
$sourceEnv = 'D:/Code/zrust-notify-cpui/target/settings-final/release/.env'
$releaseEnv = 'D:/Code/zrust-notify-cpui/target/release/.env'
if (-not (Test-Path -LiteralPath $releaseEnv)) { [System.IO.File]::Copy($sourceEnv, $releaseEnv, $false) }
if ((Get-FileHash -LiteralPath $sourceEnv).Hash -ne (Get-FileHash -LiteralPath $releaseEnv).Hash) { throw 'Hai file .env khác nhau; giữ cả hai, không ghi đè.' }
```

**Điều kiện dừng:** build fail, không có artifact mới hoặc `.env` khác nhau thì điều tra; không ghi đè credential để cho qua. **Chưa làm / chưa verify:** không restart/launch/deploy app; người dùng cần đóng bản cũ trước khi mở executable mới vì single-instance sẽ chuyển tiếp tới process cũ. Không kiểm GUI/input/DPI thật hoặc GNU; source không đổi từ app33 pass nên không chạy tests lại trong đợt build. Không đổi version0.1.0/dependency/schema, commit/push hoặc nội dung kế hoạch message actions. Các ghi chú “chưa release” ở bằng chứng triển khai trước mô tả thời điểm đó; mục này là kết quả build mới.

## Kế hoạch action từng tin — chưa triển khai

[Kế hoạch reaction và reply/quote](message-actions-plan.md) ghi hành vi dự kiến cho toast một/nhiều tin, per-entry controls, palette/quote chip ngoài history scroll và các gate dữ liệu/contract/retry/completion. Chưa thay đổi layout, click body, reply hoặc bằng chứng kiểm chứng hiện có bên dưới; đây không phải tính năng đã chạy. App hiện không có auto-dismiss timer, nên action mới cần giữ đúng idle fade/focus chứ không thêm cơ chế pin chống timer không tồn tại.

## Kiểm chứng chung trước commit, 2026-12-07

Windows MSVC: **71/71 scoped Rust tests pass** = app/offscreen + helpers **32** + engine **18** + cards **21**; không failed/ignored. Execution theo Cargo lần lượt **7,89 giây**, **0,69 giây**, **0,03 giây**. `cargo check` exit0 (**0,65 giây** theo Cargo), `cargo fmt --check` exit0. Đây là lần chạy mới trên source chuẩn bị commit, gồm sender/mention, idle fade và height animation; không cộng các kết quả lịch sử thành số tests mới.

Lệnh PowerShell từ bất kỳ CWD nào, dùng output riêng hiện có và không deploy/launch:

```powershell
cargo test --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --locked --offline --target-dir D:/Code/zrust-notify-cpui/target/settings-final --bin zrust-notify-cpui app:: -- --test-threads=1
cargo test --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --locked --offline --target-dir D:/Code/zrust-notify-cpui/target/settings-final --lib engine::tests
cargo test --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --locked --offline --target-dir D:/Code/zrust-notify-cpui/target/settings-final --lib cards::tests
cargo check --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --locked --offline --target-dir D:/Code/zrust-notify-cpui/target/settings-final --bin zrust-notify-cpui
cargo fmt --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --check
git -C D:/Code/zrust-notify-cpui diff --check
```

Đã chạy regression `incoming_mentions_preserve_multiword_names_and_validate_utf16_boundaries`, helper fallback và pixel/style/preview regressions trong nhóm app; các kiểm tra history/reply/draft/focus/scroll/fade/height/reduced motion cũng pass. Kết quả **65/65** trong README/SPEC là đợt sender/mention trước khi thêm sáu idle/animation regressions; **71/71** là số mới cho commit này.

**Điều kiện dừng:** 0 tests, thiếu các regression liên quan, test/check/format fail hoặc source thay đổi sau kiểm tra phải điều tra trước commit. **Chưa làm / chưa verify:** không full suite, settings/resource-monitor độc lập hoặc release build lại; không deploy/restart app. GUI/native resize/DPI/IME và node live/metadata, Windows GNU cross-build, library Linux/macOS chưa kiểm. Các ghi chú không commit/push trong bằng chứng cũ mô tả thời điểm triển khai trước, không giới hạn yêu cầu commit/push hiện tại.

## Quy tắc và đường sửa

- UI native chỉ chạy trên Windows (`src/main.rs`, dependency CPUI dưới `cfg(windows)`). Library engine/cards/settings dùng chung đa nền tảng; script Linux cross-build cũng tạo binary Windows GNU, không có GUI Linux/macOS riêng.
- `NotifyApp::popup_ui` gọi `card_ui` cho mọi thẻ. Cả hai mode render mọi entry theo receive order trong cùng nested history scroll; không dùng `skip`/`take` để bỏ entries. Compact ban đầu ở cuối, viewport đo bằng tổng chiều cao thực của 5 preview cuối và gaps 6 logical px (hằng số thiết kế 2026-12-06), còn min với hard cap bên dưới. Mỗi entry tối đa 3 rendered lines, gồm sender prefix của nhóm. Tin còn phần tiếp theo kết thúc dòng thứ ba bằng literal `...`; tin vừa đủ không có dấu cắt.
- `src/app/toast.rs::MessageBody::compact` dùng cùng `FontSystem`, font size theme và `Ui::available_width` với rich-text label; đo từng span bằng đúng font thường/đậm, cắt tại shaped Unicode cluster và chừa chiều rộng dots. `append` chuyển sender/mention spans qua explicit wraps/cuts; dots giữ font thường và không nằm trong highlight. Label còn native `line_clamp(3)` để ràng buộc layout. Không cắt `Message.text`, `Card.messages` hoặc latest reply provenance. Không dùng ước lượng số ký tự và không thêm dependency.
- Expanded render đầy đủ từng body. Cả hai mode có hard cap `min(240 logical px, 0.30 × logical work-area height)`, fallback 240 logical px nếu Win32 work-area không có; compact còn min với phép đo 5 preview cuối. Đây là hằng số thiết kế ngày 2026-12-06, không phải số đo hiệu năng. Work-area physical được chia cho scale; không lấy chiều cao popup hiện tại làm mẫu số vì sẽ tạo vòng lặp shrink khi đo popup. Tin wrap dài hoặc desktop thấp có thể làm ít hơn 5 preview thấy đủ; danh sách ngắn giữ chiều cao tự nhiên.
- `Toast.compact_history_height` lưu phép đo presentation qua frame; chỉ cập nhật khi 5 entry cuối (hoặc tất cả nếu ít hơn 5) có chiều cao dương. Đo keyed entry container: plain Text/scroll response không có retained rect phù hợp trong CPUI revision này. Route click entry/content về expand để vùng đo không nuốt cú bấm body; close/reply vẫn ngoài vùng đó.
- History scroll dùng `stick_to_end`; CPUI hiện scrollbar native khi overflow và hover/cuộn (auto-hide theo dependency). Nhãn idle `+N tin cũ hơn — cuộn lên` báo số entries trước 5 preview cuối; khi <=5 entry hoặc expanded mà full extent vượt cap, dùng cue cuộn chung. Không cần hover mới biết có nội dung cũ. Header/cue/composer không nằm trong history scroll. Outer stack vẫn cuộn và footer nằm ngoài outer scroll; geometry popup đo chiều cao card đã cap thay vì toàn bộ body.
- CPUI route wheel tới nested scroll có chỗ theo hướng gesture; wheel gesture đang diễn ra giữ target cũ, gesture mới tại biên có thể chuyển sang outer scroll. Không tự thêm xử lý wheel hoặc thay dependency. Close/Gửi/Thu gọn vẫn dùng child routing cũ; app không có action copy/open-chat riêng trong body trước thay đổi này.
- Manager vẫn giữ đầy đủ lịch sử trong RAM đến khi card rời Manager. Thay đổi chỉ presentation; reply/draft/focus/idem/dismiss giữ hành vi sẵn có, không thêm persistence hoặc giới hạn số tin.

## Độ mờ khi toast không tương tác

Hằng số thiết kế ngày **2026-12-07**, package **0.1.0**, ref `zcode/sess_b9da015f-de3d-4824-8314-922f64fddfc8`:

- `src/app/toast.rs`: `ARRIVAL_BRIGHT = 7 giây`, `LEAVE_BRIGHT = 2 giây`. `Toast.dim_at: Option<Instant>` là presentation deadline riêng từng thẻ. `ToastStack::sync` đặt deadline lúc tạo thẻ hoặc khi `message_count` đổi vì tin mới cùng hội thoại; cập nhật draft/send-state và snapshot bình thường không kéo dài timer hoặc restart entry animation.
- `Toast::interact`: hover trên thẻ/kể cả child control hoặc expanded đặt deadline `None` và giữ rõ. Compact hết hover đặt deadline một lần `now + 2 giây`; hover lại hủy deadline. Collapse giữ nháp/lịch sử và áp dụng cùng quy tắc: còn hover thì rõ, ra ngoài bắt đầu 2 giây. Expanded rõ dù chuột đã rời thẻ.
- `NotifyApp::card_ui`: hết hạn giữ opacity chữ/nội dung **0,5**, surface/border/shadow **0,1** so với theme. CPUI nhân opacity container vào cả surface và children, nên surface alpha nhân **0,2** trước container opacity **0,5**. Không đặt opacity cả card bằng 0,1: làm vậy sẽ khiến chữ còn 10% thay vì 50%. Shadow giữ nguyên alpha theme trước khi nhân; không thay màu/đo chiều cao/click routing. Footer ngoài card không đổi.
- Dùng `Ui::request_repaint_after` cho deadline, không repaint liên tục trong 7/2 giây và không tạo thread/timer riêng. Hover/expand đổi presentation rồi request frame để paint rõ. Timer không phụ thuộc Windows/theme motion; entry/exit vẫn nhân progress riêng. Chỉ mờ, không auto-dismiss và không thay Manager hoặc message/reply/nháp/schema.

Lệnh tái lập trên PowerShell từ bất kỳ CWD nào, không deploy/launch app:

```powershell
cargo test --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --locked --offline --target-dir D:/Code/zrust-notify-cpui/target/settings-final --bin zrust-notify-cpui app:: -- --test-threads=1 --nocapture
cargo check --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --locked --offline --target-dir D:/Code/zrust-notify-cpui/target/settings-final --bin zrust-notify-cpui
cargo build --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --locked --offline --target-dir D:/Code/zrust-notify-cpui/target/settings-final --release --bin zrust-notify-cpui
cargo fmt --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --check
git -C D:/Code/zrust-notify-cpui diff --check
```

Kiểm ngày **2026-12-07**, Windows MSVC: **29/29 app/offscreen + helper tests pass**, không failed/ignored, **4,51 giây** execution theo Cargo; không phải full suite. Ba regression mới kiểm boundary trước/đúng 7 giây và 2 giây, hover re-entry, expanded/collapse, deadline riêng từng card và incoming reset cả motion bật/tắt mà giữ entry/draft. Pixel regression kiểm alpha surface trong **25–27/255** quanh 10% làm tròn, glyph title composited lên nền trong **138–142/255** quanh 55% (50% chữ trên nền 10% thành 55% alpha tổng), ngoài card alpha0; hover nút đóng khôi phục cả card, click mở reply, rời expanded vẫn rõ, collapse giữ nháp và lịch timer. Các test cuộn/focus/reply/history/sender/mention cũ vẫn pass.

Check/release/final format và whitespace ngày **2026-12-07** đều exit0. Cargo báo check **1,97 giây**, release incremental **12,04 giây**; đây là thời gian build, không phải benchmark runtime. Artifact `D:/Code/zrust-notify-cpui/target/settings-final/release/zrust-notify-cpui.exe`, **6.539.776 byte**, SHA256 `ef28b5ce3443658c9c9fea1619714d5769dbfe6814fbb015cf2c84dcbbeddc55`; truy vấn sau build có **0** cargo/rustc/link. App đang chạy từ output `target/toast-scroll` cũ, chưa nhận thay đổi này; không kill/restart hoặc deploy. Fmt check đầu exit1 vì layout test mới, `cargo fmt` chỉ đổi file test và final check pass; không sửa hành vi/assertions để qua check.

**Đã nói sai → đúng:** lệnh Cargo đầu dùng output mặc định `target/debug` chỉ liệt kê **8 test cũ**, không có regression mới; exit0 đó không chứng minh source hiện tại. Chạy lại với manifest tuyệt đối và `target/settings-final` compile package từ `D:/Code/zrust-notify-cpui`, thực thi đủ **29** test, có tên cả ba regression mới. Chưa xác định nguyên nhân stale output; không dùng 8-test run làm evidence và không hạ/xóa/skip assertion.

**Điều kiện dừng:** 0 tests, thiếu ba regression mới trong output, deadline bị lùi ở mỗi frame, hover child không khôi phục, expanded tự mờ hoặc surface/text cùng bị opacity10% đều cần điều tra. **Chưa verify:** hover/rời cửa sổ/compositing và timer trên desktop Windows thật, DPI/multi-monitor, Windows GNU cross-build và library Linux/macOS; không suy kết quả live từ offscreen hoặc cài thêm target/dependency. Không deploy/restart app, commit/push hoặc benchmark CPU/RAM trong thay đổi này.

## Chuyển tiếp độ mờ và chiều cao

Hằng số thiết kế ngày **2026-12-07**, package **0.1.0**, ref `zcode/sess_7bd6d3a6-bd0c-4f54-b7db-6cffe3df08e8`:

- `NotifyApp::popup_ui` truyền điều kiện motion kết hợp Windows/theme vào `card_ui`. Timer 7/2 giây không đổi. Trong key card ổn định, `Ui::animate_with("dim", target, Motion::new(0.18))` nội suy target 0/1; full fade rõ ↔ mờ là **180 ms**, easing mặc định EaseOut. Hover/expanded/incoming chuyển từ giá trị đang vẽ; đảo chiều sớm có quãng ngắn và thời lượng ngắn hơn. Native animator tự request repaint tới khi xong; idle chờ deadline bằng `request_repaint_after`, không thêm thread hoặc state tiến độ tự quản.
- Container opacity = `progress × (1 - 0.5 × dim)`; surface/border/shadow alpha nhân `(1 - 0.9 × dim) / (1 - 0.5 × dim)`. Khi entry progress=1, effective surface nội suy 1 → 0,1, content 1 → 0,5; tại dim=1 vẫn là hệ số surface 0,2 trước container0,5. Fade không restart entry/exit, không đổi deadline/Manager/nháp.
- Chiều cao dùng **3 lớp có mặt ở mọi mode**: decorated card `p(0)/gap(0)` → viewport column `w_fill/h(shown)/overflow_hidden` → intrinsic inner column `w_fill/p(10)/gap(6)`, chứa nguyên header/history/composer cũ. Clip chỉ ở viewport, không ở decorated card để giữ shadow ngoài viền. Inner không `h_fill`, vẫn đo đủ natural height dù bị clip. Trước phép đo dương đầu, viewport fit tự nhiên và chưa clip; không khởi tạo height0 rồi tự thu gọn thẻ.
- `Toast.content_height` giữ inner response height dương gần nhất; chỉ đổi khi lệch >0,5 logical px và request repaint để stack/native window bắt kịp. Response là layout pass trước (có thể pass trước ngay trong cùng frame); không suy height từ số dòng. Animator key `height` nhận `content_height / 200` rồi nhân kết quả với200, cùng Motion0,18. Đây là mốc **180 ms cho thay đổi 200 logical px**, tương đương **0,9 ms/logical px**; thay đổi100px mất90ms, không cố định180ms cho mọi lần mở/thu. Giữ scale200 cố định để retarget/reverse/nội dung mới liên tục. Native scalar không tự clamp target vào0..1. Stack layout và geometry đo viewport đang nội suy nên toast kế tiếp/cửa sổ đi theo chiều cao trung gian.
- Windows tắt animation/đọc setting lỗi hoặc theme motion0: fade và height snap về target, vẫn giữ timer và opacity cuối. Không đợi transition event. History cap, cuộn, keys history/entry/reply, draft/focus/send/dismiss không đổi; không thêm dependency/option, không đổi engine/cards/settings/protocol/schema đĩa hoặc target support.

Lệnh tái lập từ bất kỳ CWD nào trong PowerShell, dùng output riêng hiện có; không launch/deploy:

```powershell
cargo test --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --locked --offline --target-dir D:/Code/zrust-notify-cpui/target/settings-final --bin zrust-notify-cpui app:: -- --test-threads=1
cargo check --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --locked --offline --target-dir D:/Code/zrust-notify-cpui/target/settings-final --bin zrust-notify-cpui
cargo build --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --locked --offline --target-dir D:/Code/zrust-notify-cpui/target/settings-final --release --bin zrust-notify-cpui
cargo fmt --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --check
git -C D:/Code/zrust-notify-cpui diff --check
```

Kiểm ngày **2026-12-07**, Windows MSVC: **32/32 scoped app/offscreen + helper tests pass**, không failed/ignored; execution **9,49 giây** theo Cargo, không phải full suite. Ba regression mới dùng `Context.input.time = Some(std::time::Instant)` và frame16ms, không sleep/chờ timer thật, không skip theo Windows preference:

- Pixel surface đi qua mức trung gian khi hết7s/2s, hover child đảo chiều trước khi mờ xong; leave giữ đúng2s, incoming cùng hội thoại fade về rõ và không reset entered. Kiểm endpoints/busy repaint dừng sau fade; old regression vẫn kiểm alpha glyph và nền riêng ở mức cuối.
- Height expand/collapse qua mức trung gian, đổi hướng trước khi mở xong, về đúng chiều cao target/compact; bounds toast kế tiếp đổi tương ứng và về đúng displacement. Long full history vẫn nằm trong cap; incoming lúc expanded đã settle giữ focus/nháp, hai message originals còn nguyên. Harness gọi renderer card thật nhưng không đi qua `popup_ui`/native resize/outer scroll.
- Windows motion flag false và theme motion0 đều snap fade/height qua các layout passes cùng một fake timestamp; không cần thời gian trôi và không repaint sau settle. Các regression cũ về entry/exit/reduced motion, history/scroll/reply/focus/sender/mention vẫn pass trong nhóm32.

Check/release ngày **2026-12-07** exit0, Cargo báo **5,14 giây** / **40,00 giây** (thời gian build, không phải benchmark UI); final `cargo fmt --check` và `git diff --check` cũng exit0. Artifact `D:/Code/zrust-notify-cpui/target/settings-final/release/zrust-notify-cpui.exe`, **6.556.672 byte**, SHA256 `188eef5e95fdd542d52cfd331bcc12a4fb8389e8687686f656e3d4afd37f5dff`; sau build có **0** cargo/rustc/link. Giữ app đang chạy nguyên trạng, không deploy/restart.

**Đã nói sai → đúng / lỗi đã gặp:** CPUI scalar duration là `motion.seconds × abs(target-from)`, không phải cố định theo Motion: animate thẳng150px với0,18 sẽ mất27giây. Vì vậy dùng fixed normalization200, không lấy endpoints đang đổi làm mẫu số. Trong harness mới, assertion displacement ban đầu trừ f32 khỏi accessibility bound f64 nên compile exit101; sửa bằng `f64::from` ở đúng assertion, giữ ngưỡng/assertions và chạy lại toàn bộ32 tests thành công. Không hạ/xóa/skip tests.

**Điều kiện dừng:** 0 tests/thiếu ba regression mới, opacity/height nhảy ngay khi motion bật, collapse về0, shadow bị cắt vì clip outer card, retarget bật lại từ endpoint, nháp/focus mất hoặc repaint không dừng sau settle cần điều tra. **Chưa làm / chưa verify:** cảm giác animation/compositing/hover và native resize trên desktop Windows thật, DPI/multi-monitor, outer-stack/history scrolling trong lúc transition, tắt motion giữa transition, IME/Unikey và load CPU/RAM. Chỉ target Windows MSVC được cài/build; GNU dùng cùng source GUI nhưng chưa cross-build, library Linux/macOS không đổi nên không chạy lại. `docs/resource-monitor.md` giữ nguyên vì chỉ mô tả bộ đo process ngoài app, không có số benchmark animation mới. Không full suite, commit/push, deploy/launch hoặc cài target/dependency.

## Tên người gửi và @mention

- Header dùng chữ đậm. Mỗi entry nhóm vẫn có `sender: text`, nhưng sender dùng font đậm/màu foreground thay vì muted chung với body. Mention dùng font đậm/màu accent với nền accent alpha **0,14** (hằng số thiết kế 2026-12-07). Cả compact và expanded gọi cùng `MessageBody::render`; không thêm action/link/tag widget, nên bấm sender/mention vẫn mở thẻ và focus composer theo đường cũ.
- `src/engine/sse.rs::mention_ranges` đọc optional `payload.msg.mentions`, mỗi phần tử có `pos`/`len` là số nguyên UTF-16. Chuyển sang `Message.mentions` là byte UTF-8 trong original `text`; giữ cả khoảng trắng bên trong tên. Bỏ offset sai kiểu/âm/overflow/out-of-bounds/cắt surrogate pair, span không bắt đầu bằng `@`, trùng hoặc chồng nhau; metadata sai không được drop message hay đổi kỷ luật ack/cursor/reply. Không resolve UID thành tên, không dùng sender `dName` để đoán tên người được tag.
- Khi không có span hợp lệ từ wire, UI nhận diện token `@tên` liền nhau, dừng ở whitespace/dấu câu; email và handle ngay sau `/` trong URL không được highlight. **Giới hạn:** fallback không thể biết toàn bộ tên có khoảng trắng; cần node giữ metadata để highlight cả `@Nguyễn Thị An`. Đây chỉ là nhận diện presentation, không xác nhận một tài khoản thật đã được tag. Không sửa nội dung tin hoặc gửi request lookup.
- Đối chiếu source SDK cục bộ `D:/Code/zalo-debug/.refs/zca-js/src/models/Message.ts`: group message có `mentions[{uid,pos,len,type}]` cạnh `content`; sender Rust `D:/Code/zalo-debug/zalo-web-control/zalo-rs/src/protocol.rs` kiểm bound theo `encode_utf16`. **Chưa verify** zbus producer/node live có giữ trường này, chưa dùng real-message fixtures hoặc đọc credential. Contract parser synthetic được test; không suy kết quả live từ fixture.

Chạy từ repo root `D:/Code/zrust-notify-cpui` hoặc dùng nguyên lệnh tuyệt đối sau trên PowerShell. Không deploy/launch app, không dùng build script có deploy mặc định:

```powershell
cargo test --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --locked --offline --target-dir D:/Code/zrust-notify-cpui/target/settings-final --bin zrust-notify-cpui app:: -- --nocapture
cargo test --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --locked --offline --target-dir D:/Code/zrust-notify-cpui/target/settings-final --lib cards::tests
cargo test --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --locked --offline --target-dir D:/Code/zrust-notify-cpui/target/settings-final --lib engine::tests
cargo check --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --locked --offline --target-dir D:/Code/zrust-notify-cpui/target/settings-final --bin zrust-notify-cpui
cargo build --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --locked --offline --release --target-dir D:/Code/zrust-notify-cpui/target/settings-final --bin zrust-notify-cpui
cargo fmt --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --check
git -C D:/Code/zrust-notify-cpui diff --check
```

Toast-scroll ngày **2026-12-06**, Windows MSVC: **45/45 scoped pass = app/offscreen 23 + cards 21 + engine routing/provenance 1**, final runs exit0, không failed/ignored; không phải full suite. `cargo check` exit0 (1,54 giây theo Cargo), `cargo fmt --check` và `git diff --check` exit0.

- Hai regression mới kiểm card từ 5 lên 23 tin: sau settle viewport thấy chính xác tin 18..22 (zero-based), cue +18 vẫn có khi idle, pixel scrollbar thay đổi ở mép phải khi hover. Cuộn tới tin 0 và tin 22 không đổi popup size; tin thứ 24 tới vẫn ở cuối, giữ đủ 24 entries/overflow0. Case 23 preview 3 dòng có hard cap và giữ toast kế tiếp trong viewport, wheel không dịch toast đó. Các tests có sẵn kiểm full original, expanded cap/top-bottom, next toast/composer, click/Enter/send failure, draft/focus/collapse/reopen vẫn pass.
- Trước sửa source, exact regression mới failed1/exit101 vì thiếu cue; lần đầu compile test còn lỗi borrow `snapshot()` qua mutable frame (exit101), đã copy pixel buffer trong harness. App run đầu sau implementation 16/23: plain Text response rect rỗng làm giữ fallback cap, content container đo giữ click body nên không expand. Sửa keyed entry container/click routing. Run tiếp 21/23: source so với scroll response rect rỗng làm cue sai cho danh sách ngắn; exact isolating run failed1/exit101 với `five=252, now=252`, giữ nguyên assert chỉ cue mới được tăng chiều cao. Sửa so extent với cap; wheel test cũ trỏ vào cue mới thay vì history nên đổi pointer theo bounds body, giữ nguyên assertions scroll/top-bottom/size/next toast. Final app23 pass; không hạ/xóa/skip test.
- GUI Windows là duy nhất. Native MSVC đã chạy checks; Windows GNU là cùng source UI qua `scripts/build-cross.sh` từ Linux, chưa build ở máy này vì chỉ cài `x86_64-pc-windows-msvc`. Các target khác chỉ stub/library; không có GUI khác cần vá và không cài target/dependency.

Lệnh red repro trước sửa source (cùng manifest/target-dir debug):

```powershell
cargo test --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --locked --offline --target-dir D:/Code/zrust-notify-cpui/target/settings-final --bin zrust-notify-cpui app::tests::compact_unread_history_starts_with_five_newest_and_scrolls_without_growing -- --exact --nocapture
```

Release toast-scroll đầu tiên dùng output `target/grouped-toast-history` **exit101**: `failed to remove ...release/zrust-notify-cpui.exe`, `Access is denied (os error 5)` vì executable cũ đang chạy. Không retry cùng output, kill/restart app hoặc deploy đè; chọn `target/toast-scroll` riêng như block lệnh hiện tại. Lệnh đã fail (không dùng lại khi app còn khóa file):

```powershell
cargo build --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --locked --offline --release --target-dir D:/Code/zrust-notify-cpui/target/grouped-toast-history --bin zrust-notify-cpui
```

Release output riêng `target/toast-scroll` ngày **2026-12-06** đã **exit0**, Cargo báo **4 phút 57 giây** cho fresh target-dir offline/locked (thời gian build, không phải benchmark runtime). Artifact `D:/Code/zrust-notify-cpui/target/toast-scroll/release/zrust-notify-cpui.exe`, **6.486.016 byte**, SHA256 `a2601d4f70eb20d87af7c153791a5ee33ff5d8e002e2daec8cacac05ba4c0000`. Build đã kết thúc; truy vấn `Get-Process -Name cargo,rustc,link` trả **0 process**. Không deploy/launch, kill/restart app hoặc thay executable đang chạy. Bằng chứng mới này không thay artifact/hash lịch sử dưới đây tại output cũ.

### Bằng chứng toast-clamp lịch sử

Revision attempt 3 ngày 2026-12-06, Windows MSVC: **21/21 app/offscreen pass**, exit0, không failed/ignored. Thêm fixture space+combining mark `format!("a \u{0301}{}", "x".repeat(200))` vào matrix 120/348 logical px và assert giữ nguyên cặp space+mark; các pixel assertions dots đúng dòng3 vẫn giữ. Trước sửa fallback `rfind(' ') + 1` cắt giữa shaped cluster; exact test chạy1 fail1 exit101 với preview `a\n\u{301}xxx...`. Sửa tối thiểu: chỉ nhận cutoff sau space khi `ends.binary_search` xác nhận shaped boundary, nếu không giữ measured cutoff ban đầu. Không hạ/xóa/skip assertion. App21 bao gồm cap/scroll/next-toast/reply regressions; cards21 và engine1 không chạy lại, nên không gọi revision này là một run 43 tests.

Lệnh red repro (trước sửa source), dùng cùng cwd và target-dir ở trên:

```powershell
cargo test --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --locked --offline --target-dir D:/Code/zrust-notify-cpui/target/settings-final --bin zrust-notify-cpui app::tests::compact_previews_measure_wrapped_unicode_per_message_and_only_mark_cuts -- --exact --nocapture
```

Sau sửa đã chạy app module bằng lệnh đầu block trên, fmt/check/release exit0; Cargo check 1,52 giây, release incremental 20,50 giây. Artifact mới `D:/Code/zrust-notify-cpui/target/grouped-toast-history/release/zrust-notify-cpui.exe`, **6.476.288 byte**, SHA256 `6120dc3bbedb1f957aab4cf64bcf01934283cc50bf4e56335ea063b9a061c381`. Build kết thúc; truy vấn process thấy 0 cargo/rustc/link. Không deploy/launch/full suite hoặc GUI/cross-target trong revision này. Artifact/hash attempt trước dưới đây là lịch sử tại cùng output path.

Attempt trước revision 3, ngày 2026-12-06, Windows MSVC: **43/43 scoped tests pass** = app/offscreen 21 + cards 21 + engine reply routing/provenance 1, không failed/ignored trong final runs. `cargo fmt --check`, `git diff --check`, `cargo check` và release build trên đều exit 0. Cargo báo check 1 phút 55 giây và release incremental 12,17 giây; không phải benchmark runtime. Artifact `D:/Code/zrust-notify-cpui/target/grouped-toast-history/release/zrust-notify-cpui.exe`, **6.469.120 byte**, SHA256 `68ab90855ffd7302a15682344707f40f7efc15da7fca600def565a2bcc4590c7`. Build đã kết thúc; truy vấn process xác nhận 0 cargo/rustc/link. Không chạy full suite hoặc deploy/launch.

- Preview regression đo widths 120/348 logical px với wrapped paragraph, long word không khoảng trắng, newline, tiếng Việt, CJK, emoji ZWJ và dấu tổ hợp; nhóm có hai entry clamp riêng. Tin ngắn/vừa 3 dòng không thêm dots, Manager giữ full originals.
- Pixel regression render preview với/không native clamp cho kết quả giống nhau; bỏ literal dots chỉ thay pixel dòng thứ ba, hai dòng đầu giữ nguyên. Vì vậy accessibility chứa dots không phải bằng chứng duy nhất.
- Expanded regression giữ full body hơn 100 dòng trong tree, scroll lên/xuống làm di chuyển body nhưng giữ popup size/next toast/Gửi; typing/collapse giữ draft. Test 40 entry kiểm đọc tin đầu/cuối ở cả hai mode; cards test giữ 512 arrivals và Arc snapshot/history.
- Các checks reply/button/Enter/failure/draft-race, header/footer/overflow, alpha, animation/reduced motion, settings form có sẵn vẫn chạy trong scoped modules.

## Đã nói sai và điều kiện dừng

Mô tả cũ “compact chỉ ẩn input, không clamp” là behavior trước toast-clamp; “nhiều entry compact vẫn kéo dài outer stack” là behavior trước toast-scroll. Đúng hiện tại: tối đa 3 rendered lines mỗi entry trong viewport khoảng 5 preview cuối có hard cap; original/history vẫn đầy đủ, cuộn xem được mọi entry. Không dùng plain Text response rect để đo hoặc scroll response rect để suy overflow; trong CPUI pin này chúng có thể rỗng. Keyed entry container và so extent/cap là đường đang được regression kiểm. Không thay bằng cách lấy ba dòng `split('\n')`: đoạn dài không newline vẫn wrap và phải clamp.

Hai app runs trung gian đạt 19/21 rồi 20/21. Harness tìm `Alice: ` sai khi preview wrap ngay sau dấu `:`; fixed viewport chưa xử lý resize và wheel gesture compact vẫn bám outer stack sau expansion. Sửa lookup/settle và bắt đầu gesture mới theo API CPUI, giữ các assertion kiểm history top/bottom, sender count, bounds và original. Không xóa/hạ/skip tests.

Test fail/0 tests, dots không được paint ở dòng3, full Message bị cắt hoặc cuộn history làm dịch composer/next toast là điều kiện dừng để điều tra. Nếu artifact release đang bị process khóa thì chọn output riêng, không tự kill app hoặc deploy đè. Không đọc credential thật để chẩn đoán UI.

## Chưa làm / chưa verify

- Chưa tương tác GUI Windows thật: wheel/drag scrollbar, clipboard, IME/Unikey/focus, transparency, fullscreen, multi-monitor và DPI/text-scale thực. Offscreen/pixel và test geometry không chứng minh toàn bộ desktop behavior.
- Máy chỉ cài `x86_64-pc-windows-msvc`; GNU cross-build và library Linux/macOS chưa chạy lại. Không cài target/dependency, không có GUI thay thế cần vá ở target khác.
- Không benchmark CPU/RAM hoặc tối ưu chi phí shape/đo text của preview mỗi frame; lịch sử RAM vẫn unbounded theo đời thẻ. Bộ đo ngoài app trong `docs/resource-monitor.md` không thay đổi.
- Không deploy, launch/restart app, commit hoặc push trong task này.
