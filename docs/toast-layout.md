# Giới hạn nội dung toast

Cập nhật contract giao diện 2026-12-09; package hiện tại 0.1.6. Workspace `D:/Code/zrust-notify-cpui`. Contract giữ vị trí toast đơn ở đầu là hiện tại và đính chính phần bỏ slot của TOAST-017; bằng chứng triển khai/build bên dưới giữ theo ngày lịch sử.

## Vùng thao tác action trên từng tin — 2026-12-09

Khi hover một tin trong compact hoặc expanded, tin đó phóng chữ lên 1.3x và các nút react/reply hiện với kích thước nghỉ 30×30 logical px, phóng lên 40×40 logical px khi chính nút đó được hover — cùng luật với nút gửi ">", nút huỷ trích dẫn "−" và nút chữ "Thu nhỏ"; nút không scale theo dòng. Hàng action rộng 62 logical px, cao 30 logical px lúc nghỉ, gồm hai nút cách nhau2 px. Reply chỉ hiện khi tin đó cho phép `can_reply`. Compact không dùng overlay: hover (hoặc reaction đang gửi, hoặc picker đang mở) bung riêng tin đó ngay trong flow — hàng hiện đủ nội dung, cột action nằm trong chính hàng đã bung — nên không phần tử nào chồng lên hàng kề; rời chuột thì tin trở lại preview (tối đa 3 dòng). Bấm nút react gửi ngay 👍 mặc định; giữ chuột yên trên chính nút react 500 ms thì picker mở cho tin đó, rời đi sớm hơn thì không mở. Picker bày 6 reaction cơ bản của Zalo (heart, like, haha, wow, cry, angry) bằng glyph thật ở cả hai mode; nút react + picker là một vùng hover chung, rời cả hai quá 300 ms thì picker tự đóng. Reply chọn đúng tin làm quote target, mở rộng và focus composer, giữ draft. Khi action đang gửi, spinner chiếm vùng30×30 logical px; spinner gửi chung phía composer cũng nằm trong hàng cao30 logical px.

Kiểm ngày 2026-12-09: `cargo test` đạt **183/183 pass** (96 library + 87 app, 0 failed; 0 doctests). Test `row_actions_hover_permissions_and_quote_target_preserve_draft` kiểm hover compact/expanded, quyền reply, Like không expand, quote đúng tin, giữ draft, focus TextInput và hit area tối thiểu39.5×39.5 logical px. Các regressions preview/history/scroll vẫn pass.

Đợt sửa luật hover cuối cùng ngày (chốt qua 4 bản render mockup): test trên được cập nhật — dwell trên nút react mở picker cho đúng tin, chọn glyph ❤️ = heart, bấm ☺ gửi like mặc định, hit area nghỉ ~30×30 logical px. Kiểm chứng tại VM: `cargo check --target x86_64-pc-windows-gnu --tests` pass; `cargo test --lib` (host) 96/96 pass; app tests chỉ biên dịch tại VM (target Windows) và chạy đầy đủ ở CI `windows-latest` sau push. Chưa verify GUI Windows thật.

Sai → đúng: overlay 40×40 logical px đặt giữa hàng preview 1 dòng (~20 logical px) tràn ~10 px sang hàng trên/dưới — chồng lấn và vùng bấm lấn hàng kề. Đúng: hover bung riêng tin đó trong flow (tin phóng 1.3x), action nằm trong cột riêng của chính hàng đã bung, nút nghỉ 30×30 / hover 40×40. (Bản ghi cũ "dành thêm 82×40 trong flow làm đổi wrap" thuộc đợt overlay đã bị thay thế.) Điều kiện dừng: action làm expand ngoài ý muốn, sai quote target, mất draft/focus hoặc đổi preview/history cap. Chưa verify GUI Windows/node live, mixed-DPI hoặc Windows GNU/Linux/macOS; không build release hoặc deploy/restart.

Lệnh kiểm riêng regression từ bất kỳ CWD nào:

```powershell
cargo test --manifest-path D:/Code/zalo-toast/Cargo.toml --bin zrust-notify-cpui app::tests::row_actions_hover_permissions_and_quote_target_preserve_draft -- --exact
```

## Sửa vị trí toast đơn khi ẩn Tắt hết — 2026-12-07

Contract hiện tại: Tắt hết vẫn chỉ render khi `cards.len() > 1`, overflow vẫn hiện độc lập. Luôn giữ một slot footer cao `theme.control_height` và khe `6 + 1,5 × control_height + 42` logical px, kể cả khi không có action. Slot rỗng trong suốt và không tạo nút ẩn. Cộng cùng phần chiều cao vào geometry để đáy toast đơn trùng đáy stack khi có nút; vẫn neo cửa sổ vào work-area đã chọn.

Regression pixel/offscreen `single_toast_keeps_the_same_desktop_anchor_when_dismiss_all_is_hidden` fail trước sửa: đáy toast đơn y1026, stack y898, lệch128 logical px với nút32. Sau sửa kiểm 1 → 2 → 1 toast ở nút32/48, đáy desktop không đổi (sai số tối đa1 logical px), slot rỗng alpha0 và nút ẩn khỏi accessibility. Windows MSVC: `cargo test --locked --offline --target-dir target/toast-taskbar --bin zrust-notify-cpui app:: -- --test-threads=1` đạt **54/54 pass**, 0 failed/ignored; `cargo check --locked --offline --target-dir target/toast-taskbar --lib --bins` pass. Đây là renderer offscreen; chưa xác minh desktop GUI/mixed-DPI trực tiếp.

Release Windows MSVC: `cargo build --release --locked --offline --target-dir target/settings-final` pass (14,89 giây theo Cargo), executable `D:/Code/zrust-notify-cpui/target/settings-final/release/zrust-notify-cpui.exe`, 6.579.712 byte, timestamp 2026-12-07 22:54:26 +07:00. `cargo fmt --check` pass. Chưa deploy/restart process đang chạy ở `dist`; cần thoát bản cũ rồi mở executable mới để nhận sửa.

Quy tắc bỏ footer/gap/clearance khi nút ẩn của TOAST-017 bên dưới đã bị thay thế bởi yêu cầu giữ vị trí này. Các kết quả cũ giữ làm lịch sử.

## TOAST-017 — work-area và footer theo thẻ live — 2026-12-07 (lịch sử phần bỏ slot trống)

Agent **ZCode**, ref `zcode/sess_4e369311-ad14-4d9b-9109-b6fe85fe43f7`; package **0.1.0**. Đây là contract hiện tại; bằng chứng bên dưới giữ nguyên theo từng revision lịch sử. Kiểm TOAST-017 ngày 2026-12-07 trên Windows MSVC được ghi dưới đây.

**Đính chính hiện tại:** neo popup vào **work-area màn hình đã chọn** để tránh vùng taskbar/đồng hồ. Cả `popup_options` trước `open_window` lẫn `layout_popup_window` sau đo layout đều lấy `winutil::work_area`, không dùng `monitor_bounds`/`rcMonitor`. Với work-area physical `(left,top,right,bottom)` và scale `s`, `x=right/s-width`, `y=bottom/s-height`; right/bottom exclusive, không trừ1. Width tối đa380 logical px, height clamp1..work-area height/scale. Không lề ngoài; padding trong6 logical px. Bootstrap size/position, DPI hệ thống rồi scale thực và readiness feedback trước reveal vẫn áp dụng; history cap tiếp tục theo work-area màn hình chọn. Monitor không còn thì fallback primary theo lựa chọn sẵn có. Không suy frame0 mixed-DPI hoặc taskbar live từ geometry/offscreen.

**Tắt hết và footer:** số đếm là `cards.len()` từ snapshot Manager gồm các thẻ hội thoại live. Một thẻ chứa nhiều tin vẫn chỉ là một thẻ; snapshot đã rời Manager và còn vẽ exit không được tính. Tắt hết chỉ render khi `cards.len() > 1`. Footer render khi `cards.len() > 1 || overflow > 0`; overflow mở form vẫn hiện độc lập dù nút ẩn. Không footer thì không dành chiều cao footer, gap hoặc clearance cho stack. Có footer (kể cả overflow-only) thì giữ khe `6 + 1,5 × control_height + 42` logical px: nút32 cho96, nút48 cho120; cộng cùng phần nâng `1,5 × control_height + 42` vào content height, giữ khoảng trống alpha0. Nút ẩn trả hovered=false qua nhánh `bulk_hover(..., false, ...)` sẵn có, nên leave/grace2 giây và restore tiếp tục bình thường; không giữ pause kẹt hoặc tạo đường reset timer mới. Manager rỗng vẫn dùng đường giải phóng pause hiện có.

**Đã nói sai → contract mới:** “neo toàn màn hình/`rcMonitor`, tính cả taskbar” của TOAST-016 và “luôn có nút Tắt hết/footer/clearance” trước đây đã **bị thay thế**. Chỉ initial placement trước frame native đầu và cơ chế readiness của các revision đó còn áp dụng. Các con số53/53, bounds/work-area đo thật và release artifact cũ dưới đây là bằng chứng lịch sử, không xác nhận TOAST-017.

Lệnh tái lập kiểm TOAST-017 từ bất kỳ CWD nào trong PowerShell:

```powershell
cargo test --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --locked --offline --target-dir D:/Code/zrust-notify-cpui/target/toast-taskbar --bin zrust-notify-cpui app:: -- --test-threads=1
cargo test --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --locked --offline --target-dir D:/Code/zrust-notify-cpui/target/toast-taskbar --bin zrust-notify-cpui winutil::tests -- --test-threads=1 --nocapture
cargo check --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --locked --offline --target-dir D:/Code/zrust-notify-cpui/target/toast-taskbar --lib --bins
cargo fmt --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --check
git -C D:/Code/zrust-notify-cpui diff --check
```

**Kết quả kiểm TOAST-017, 2026-12-07, Windows MSVC:** `app::` chạy **53/53 pass**, 0 failed/ignored (**11,39 giây** test execution theo Cargo ở lần chạy cuối sau khi thêm case overflow-only). Regression bao gồm một thẻ/nhóm nhiều tin/2 hội thoại, giảm từ2 còn1 khi toast cũ vẫn trong exit, nút ẩn nhả bulk-hover và khôi phục clock, không giữ đuôi trống khi nút ẩn, overflow-only vẫn hiện link nhưng ẩn nút, overflow footer và clearance khi footer có mặt. `winutil::tests` chạy **3/3 pass**, 0 failed/ignored (**0,01 giây**); native enumeration thấy DISPLAY1 work-area `(0,0,1920,1032)` và DISPLAY2 `(0,1080,1920,2112)` physical px. Geometry tests áp dụng đúng work-area ở các scale1/1,25/1,5/2 và cả tọa độ âm; đây là kiểm logic/offscreen, không xác nhận HWND popup trên desktop thật.

`cargo check --lib --bins` exit0 (**1,38 giây** theo Cargo), `cargo fmt --check` và `git diff --check` exit0. Chỉ target `x86_64-pc-windows-msvc` có cài. Không chạy release build, deploy, launch/restart app, GNU cross-build hoặc Linux/macOS library/stub tests. **Chưa xác minh live** vị trí popup với taskbar/đồng hồ, z-order shell hoặc mixed-DPI; việc enum monitor thật chỉ xác nhận dữ liệu work-area đầu vào. Không full suite, commit hoặc push.

**Đã nói sai → đúng / lỗi test trung gian:** lần đầu regression exit-snapshot kỳ vọng exit animation trong lúc bulk-hover đang pause; behavior hiện có loại removal khỏi presentation khi pause, nên tách thành test “nút ẩn khi snapshot exit còn tồn tại” và test hover-release riêng. Lần đầu test hover-release chưa di chuyển pointer vào nút nên `restore_at` vẫn mang thời điểm cũ; harness nay lấy accessibility bounds, hover nút thật qua CPUI rồi mới giảm count. Một lệnh exploratory `winutil::tests` lọc trong `--lib` chạy0 tests và không được tính; lệnh đúng dùng `--bin zrust-notify-cpui`, chạy đủ3 tests. Các lần exact harness fail này đã được sửa và final runs ở trên pass; không hạ/xóa/skip assertions.

**Matrix đã kiểm:** một thẻ một tin; một thẻ nhiều tin; hai hội thoại live; từ hai xuống một live khi exit snapshot còn vẽ; bulk-hover được giải phóng khi nút ẩn; overflow-only với1 live vẫn hiện link và ẩn nút; không footer không giữ đuôi; có footer giữ khe96/120; initial Options và layout đo thật neo work-area ở các scale/tọa độ âm. Chưa kiểm live taskbar/đồng hồ hoặc mixed-DPI nhiều màn hình.

**Chưa làm / chưa verify:** không chạy release build, deploy/launch/restart app, GNU cross-build hoặc Linux/macOS library/stub. Chưa xác minh live z-order với taskbar/đồng hồ, popup trên hai màn hình DPI khác nhau, IME/click-through hoặc node live. Đã đọc `docs/resource-monitor.md`, giữ nguyên vì không đổi bộ đo/counters/CLI hoặc benchmark; đã đọc `docs/message-actions-plan.md`, giữ nguyên vì không triển khai reaction/quote hoặc đổi backend/action contract, kế hoạch đã dẫn tới layout hiện hành ở tài liệu này.

## Neo cửa sổ vào mép toàn màn hình ngay khi tạo — 2026-12-07

**LỊCH SỬ — TOAST-016: phần neo full-screen/rcMonitor đã bị TOAST-017 thay thế bằng work-area; không dùng quy tắc taskbar hoặc luôn có footer dưới đây cho hiện tại. Kết quả đo/test/build giữ nguyên làm bằng chứng của revision cũ.**

Agent ZCode, ref `zcode/sess_326d20c0-c9cb-4da4-a699-3ccb9bc36f55`; package **0.1.0**. Mục này thay quy tắc work-area/lề10 của geometry ở các mục lịch sử bên dưới.

**Yêu cầu và đường sửa:** mép phải/dưới của cửa sổ toast trùng biên toàn màn hình đã chọn, gồm phần taskbar/system tray. `winutil::Monitor.bounds` lấy `GetMonitorInfoW.rcMonitor`, còn `work_area`/`rcWork` giữ riêng cho history cap. `toast::geometry` bỏ lề ngoài10 logical px; `(x+width)*scale=right`, `(y+height)*scale=bottom`. RECT dùng right/bottom exclusive: không trừ thêm1 để tìm pixel cuối, nếu trừ sẽ hở1 physical px. Width=min(380 logical px, screen width/scale), height=ceil(content height) clamp1..screen height/scale. Nội dung vượt chiều cao vẫn cuộn. Padding root6 logical px, clearance `6+1,5×button_height+42`, reply/history/timers không đổi; footer cũng theo điểm neo mới nên không giữ vị trí work-area cũ.

`popup_options(bounds, scale)` truyền `.size(...)` và `.position(...)` ngay trước `AppControl::open_window`, dùng height bootstrap240 logical px đã clamp. CPUI ghim rev `d16c826` nhận position theo logical px và tạo HWND hidden trước frame đầu; `Ui::set_window_position` riêng lẻ là quá trễ vì View::frame present/show trước apply frame output. Windows layered presenter giữ nguyên native position khi present. Scale bootstrap lấy `GetDpiForSystem()/96`, fallback1 khi API trả0; chỉ bật feature `Win32_UI_HiDpi` của windows-sys0.59 đã có, không thêm crate/đổi lockfile. Cửa sổ vẫn chờ native feedback để reveal theo cơ chế TOAST-015, sau đó geometry đo thật dùng `Ui::scale_factor()`.

**Giới hạn DPI/taskbar:** AppControl không có getter scale; CPUI pin không có initial physical-position/native pre-show hook. winit0.30.13 tạo HWND với CW_USEDEFAULT, lấy DPI của HWND đó rồi chuyển tọa độ logical ban đầu, nên DPI hệ thống chỉ là bootstrap best-effort; không bảo đảm native frame0 đúng tuyệt đối khi mixed-DPI. Readiness gate giữ nội dung alpha0 tới khi window position/size thật khớp trong1 physical px. `rcMonitor` cho phép cửa sổ chồng vùng taskbar, không chứng minh thứ tự z-order so với taskbar hay shell khác. Không sửa CPUI cache hoặc thêm hook/thread/delay.

Lệnh PowerShell từ bất kỳ CWD nào; không deploy/launch app:

```powershell
cargo test --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --locked --offline --target-dir D:/Code/zrust-notify-cpui/target/settings-final --bin zrust-notify-cpui app:: -- --test-threads=1
cargo test --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --locked --offline --target-dir D:/Code/zrust-notify-cpui/target/settings-final --bin zrust-notify-cpui winutil::tests -- --test-threads=1 --nocapture
cargo check --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --locked --offline --target-dir D:/Code/zrust-notify-cpui/target/settings-final --lib --bins
cargo build --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --locked --offline --target-dir D:/Code/zrust-notify-cpui/target/settings-final --release --lib --bin zrust-notify-cpui
cargo fmt --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --check
git -C D:/Code/zrust-notify-cpui diff --check
```

**Bằng chứng 2026-12-07, Windows MSVC:** regression mới `geometry_anchors_to_the_last_screen_pixel_at_every_scale` fail trước sửa, exit101, vì mép phải còn hụt10 logical px. Sau sửa **53/53 scoped tests pass** = app/offscreen/helpers **50** (**11,44 giây** execution theo Cargo) + winutil **3** (**0,02 giây**),0 failed/ignored. Bao phủ initial options trước mở, geometry DPI100/125/150/200%, negative-origin, màn hình nhỏ và content quá cao; các regression readiness/reopen/pixel/focus/draft/clearance/monitor cũ pass. Native enumeration thật báo DISPLAY1 bounds `(0,0,1920,1080)`, work-area `(0,0,1920,1032)` và DISPLAY2 bounds `(0,1080,1920,2160)`, work-area `(0,1080,1920,2112)` physical px. Chênh48 physical px là số đo môi trường này, không hard-code vào app. `cargo check --lib --bins` exit0 (**26,55 giây** theo Cargo).

Release Windows MSVC locked/offline library+binary **exit0, 1 phút36 giây** theo Cargo ngày2026-12-07; executable `D:/Code/zrust-notify-cpui/target/settings-final/release/zrust-notify-cpui.exe`. Chưa deploy hoặc thay process đang chạy; dùng menu **Thoát** bản cũ trước khi mở artifact mới và kiểm `.env` cạnh executable. Không copy/đọc credential.

**Sai → đúng:** chỉ dùng alpha0 hoặc `Ui::set_window_position` không đặt native frame đầu; cần initial Options position. `rcWork` trừ taskbar và lề10 không khớp mép toàn màn hình; dùng `rcMonitor`, bỏ lề ngoài nhưng giữ padding trong6. Không tuyên bố frame0 mixed-DPI được bảo đảm bằng GetDpiForSystem hoặc coi offscreen là kiểm desktop.

**Điều kiện dừng:** fail/0 tests, initial options thiếu position, mép phải/dưới lệch bounds, readiness reveal trước feedback, mất draft hoặc history cap bị đổi sang full bounds phải điều tra. **Chưa làm / chưa verify:** chưa GUI/compositor/taskbar stacking, hai màn hình mixed-DPI live, node/IME hoặc full suite/core tests độc lập không đổi. Chỉ target `x86_64-pc-windows-msvc` được cài; Windows GNU dùng chung source GUI nhưng chưa build, Linux/macOS chỉ library/stub chưa kiểm lại. Không deploy/restart/launch/đọc credential, stage/commit/push. `docs/resource-monitor.md` và `docs/message-actions-plan.md` không đổi vì không sửa bộ đo hoặc triển khai reaction/quote. Các mục dưới là lịch sử.

## Chặn nhá sai vị trí khi mở popup — 2026-12-07

Agent ZCode, ref `zcode/sess_7d869a54-a150-4907-ad99-efc07e9a98ae`; package **0.1.0**.

**Nguyên nhân:** `popup_options` tạo cửa sổ ở vị trí mặc định của hệ thống. CPUI ghim rev `d16c826` tạo HWND ẩn nhưng `View::frame` gọi draw/present rồi show trước khi áp dụng `FrameOutput.window_position/window_size`. Trong app, geometry còn đợi response rect từ layout. Vì vậy cả card và footer có thể được paint ở vị trí mặc định trước khi di chuyển xuống góc màn hình. Đây không phải animation slide ngang12 logical px của card.

**Đường sửa:** `NotifyApp.popup_ready` bắt đầu false ở mỗi lần mở popup và reset khi stack rỗng/close. Root column gồm stack **và footer Tắt hết** có opacity0 trong lúc vẫn render/đo layout; cửa sổ bắt đầu click-through và giữ như vậy khi chờ. Chỉ mở opacity1 và trả tương tác khi `Ui::window_position` cùng `Ui::window_size` thực khớp geometry đã yêu cầu, sai số tối đa **1 physical px** (`1 / scale` logical px). Một layout pass khác trong cùng frame không đủ xác nhận. Sau lần hiện đầu, latch giữ true để arrival/expand/height animation không làm cả stack nhấp nháy. Không hard-code tọa độ hoặc thêm delay/thread/dependency. Không đọc được work-area hoặc host không báo vị trí thì giữ fallback cũ; không để cửa sổ vô hình vô hạn vì thiếu thông tin geometry.

GUI ứng dụng chỉ có Windows, source chung cho MSVC/GNU; Linux/macOS là library/stub, không có cửa sổ toast riêng cần vá. Không sửa CPUI checkout/cache hoặc nâng dependency. Geometry âm/DPI và chọn monitor dùng đường sẵn có.

Lệnh PowerShell từ bất kỳ CWD nào; không deploy/launch app:

```powershell
cargo test --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --locked --offline --target-dir D:/Code/zrust-notify-cpui/target/settings-final --bin zrust-notify-cpui app:: -- --test-threads=1
cargo test --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --locked --offline --target-dir D:/Code/zrust-notify-cpui/target/settings-final --bin zrust-notify-cpui winutil::tests -- --test-threads=1
cargo check --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --locked --offline --target-dir D:/Code/zrust-notify-cpui/target/settings-final --lib --bins
cargo build --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --locked --offline --target-dir D:/Code/zrust-notify-cpui/target/settings-final --release --lib --bin zrust-notify-cpui
cargo fmt --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --check
git -C D:/Code/zrust-notify-cpui diff --check
```

**Bằng chứng trước/sau:** regression `first_popup_paint_waits_for_native_position_and_size` fail trước sửa, **frame0/scale1 có pixel khác alpha0**, exit101. Sau sửa, **51/51 scoped tests pass** ngày2026-12-07 trên Windows MSVC = app/offscreen/helpers **48** (**8,60 giây** execution theo Cargo) + winutil **3** (**0,01 giây**), không failed/ignored. Hai test mới giữ feedback vị trí trễ qua nhiều frame, kiểm mọi pixel alpha0 trước xác nhận cả size lẫn position, bật tương tác sau reveal, scale1/1,25/2 và motion bật/tắt; mở lại sau hết stack hoặc close vẫn staging và giữ nháp. Arrival sau reveal vẫn có pixels. Các regression cũ giữ reply/focus/nháp/history/fade/height/scroll/footer/monitor và geometry negative-origin. Đây là feedback mô phỏng quanh CPU renderer thật, **không phải quan sát HWND/compositor live** hoặc thử hai màn hình mixed-DPI thật.

`cargo check --lib --bins` exit0 (**3,26 giây**), fmt/whitespace pass. Release locked/offline library+binary **exit0, 20,26 giây** theo Cargo; artifact `D:/Code/zrust-notify-cpui/target/settings-final/release/zrust-notify-cpui.exe`, **6.579.712 byte**, timestamp **2026-12-07 18:35:59 +07:00**, SHA256 `db0794425187afcb06bd43e589de18e4887670f116a21dea62361f96c6f6796c`. Executable đang chạy ở `dist` được giữ nguyên; muốn dùng bản mới, thoát app cũ rồi mở artifact mới và kiểm `.env` cạnh executable. Không đọc/copy credential.

**Sai → đúng / lỗi trung gian:** đặt `.disabled(true)` lên root làm CPUI không đăng ký interactive response rect cần cho phép đo, popup_size giữ0; bỏ disabled và dùng native click-through trong staging, giữ opacity0 và toàn bộ assertions. Lần app run đầu sau đó **47/48 pass**: fixture mới set draft trong Manager sau khi UI đã có editor buffer rỗng, nên UI flush buffer đúng thiết kế. Chuyển việc chuẩn bị draft lên trước frame đầu để kiểm bảo toàn nháp đã tồn tại, giữ nguyên assertion và chạy lại đủ48 pass; không sửa logic draft hoặc hạ/xóa/skip test.

**Điều kiện dừng:** 0 tests/fail, pixel xuất hiện trước native feedback, chỉ position đúng nhưng size cũ đã hiện, không reveal sau khi feedback khớp, click-through không tắt hoặc popup mở lại dùng readiness cũ đều phải điều tra. **Chưa làm / chưa verify:** không full suite hoặc tests độc lập engine/cards/settings/resource-monitor, không GUI Windows thật/IME/node live hoặc mixed-DPI nhiều màn hình; chỉ cài target `x86_64-pc-windows-msvc`, chưa build GNU/Linux/macOS. Không deploy/restart app, stage/commit/push. `docs/resource-monitor.md` và kế hoạch message actions giữ nguyên vì không đổi bộ đo hay reaction/quote; package/dependency/schema đĩa không đổi. Các mục dưới là lịch sử trước sửa nhá frame đầu.

## Chặn delivery lặp trong toast đang mở — 2026-12-07

`src/cards.rs::Manager::add_inner` nay kiểm `message_id` khác rỗng trong toàn bộ history của card đã khớp đầy đủ `Message::same_conversation` (account/conversation/user-group/namespace/private route). Nếu đã có, trả lại card ID ngay dưới mutex, không append/clone history, đổi latest message/reply provenance, tăng count/overflow hoặc phát `on_change`. Vì count không đổi nên ToastStack không reset entry/dim deadline; draft/send/idem/error cũng không bị sửa. Không thêm state/dependency hoặc đổi schema trên đĩa. Guard tồn tại trong đời thẻ active; sau dismiss/clear/cap/send completion thì history thẻ đó không còn làm dedupe. Engine vẫn chịu trách nhiệm replay state lâu dài.

Tin cùng text nhưng ID khác là hai tin thật và phải giữ cả hai; ID rỗng không dùng để dedupe theo text. Nhóm đổi sender vẫn gom đúng hội thoại; account/loại nhóm/conversation/provenance khác vẫn cách ly. GUI duy nhất là Windows, gồm native MSVC và Windows GNU từ `scripts/build-cross.sh`; Linux/macOS chỉ có core library/stub. Sửa ở Manager chung, không có renderer/adapter riêng khác cần vá.

**Bằng chứng trước/sau:** hai exact regressions mới ở Manager và UI đều fail trước sửa source (exit101, count3 thay vì2). Sau guard, **70/70 scoped tests pass** trên Windows MSVC ngày2026-12-07: cards **23** (**0,06 giây** execution theo Cargo), app/offscreen/helpers **46** (**6,44 giây**), engine streaming/restart **1** (**0,08 giây**); không failed/ignored. `cargo check --lib --bins` exit0 (**3,19 giây**). Baseline và các lần exact render lại không cộng thêm vào70. Fixtures cũ mô phỏng tin mới nhưng reuse ID được cấp ID mới, giữ nguyên mọi assertions về count/history/nháp/idem/timer, không hạ/xóa/skip test.

- Manager regression replay cả tin mới nhất lẫn tin cũ sau một arrival khác; giữ nguyên Arc/history/latest/draft/Sending/idem/overflow, không phát change callback, send success không bị replay giữ card lại. Tám thread giao cùng ID chỉ nhận một entry; hai ID khác hoặc hai ID rỗng cùng text vẫn được giữ.
- UI regression giữ cùng một CPUI Context qua ảnh → text ba dòng → replay text/ảnh/text khi toast đang hiện. Cả compact/expanded có đúng2 entries và một cụm text; giữ focus/draft/expanded/entered/dim deadline và toàn bộ pixels/kích thước. Một ID mới cùng body được thêm thành entry thứ3. Đã xem ảnh offscreen `target/toast-replay-renders/live-replay-compact.png` và `live-replay-expanded.png`: header2 tin, một ảnh và một cụm ba dòng; expanded giữ composer/nháp. Đây là renderer offscreen, không phải test GUI desktop.

Lệnh PowerShell từ bất kỳ CWD nào, dùng output hiện có; không deploy/launch app:

```powershell
cargo test --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --locked --offline --target-dir D:/Code/zrust-notify-cpui/target/settings-final --lib cards::tests -- --test-threads=1
cargo test --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --locked --offline --target-dir D:/Code/zrust-notify-cpui/target/settings-final --bin zrust-notify-cpui app:: -- --test-threads=1
cargo test --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --locked --offline --target-dir D:/Code/zrust-notify-cpui/target/settings-final --lib engine::tests::streaming_invalid_unknown_self_backlog_and_restart -- --exact
cargo check --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --locked --offline --target-dir D:/Code/zrust-notify-cpui/target/settings-final --lib --bins
cargo build --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --locked --offline --target-dir D:/Code/zrust-notify-cpui/target/settings-final --release --lib --bin zrust-notify-cpui
cargo fmt --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --check
git -C D:/Code/zrust-notify-cpui diff --check
# Tạo lại BMP bằng exact regression; biến chỉ bật xuất ảnh offscreen.
$env:ZRUST_POPUP_RENDER_DIR = 'D:/Code/zrust-notify-cpui/target/toast-replay-renders'
cargo test --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --locked --offline --target-dir D:/Code/zrust-notify-cpui/target/settings-final --bin zrust-notify-cpui app::tests::live_multiline_message_replays_paint_one_group_in_compact_and_expanded_toasts -- --exact --test-threads=1
Remove-Item Env:ZRUST_POPUP_RENDER_DIR
```

Release Windows MSVC locked/offline **exit0, 18,61 giây** theo Cargo, gồm library và binary; executable `D:/Code/zrust-notify-cpui/target/settings-final/release/zrust-notify-cpui.exe`, **6.579.712 byte**, timestamp local **2026-12-07 14:32:23 +07:00**, mới hơn source `src/cards.rs`. SHA256 `0bc515cfe6a3fba1ed0a7860743eb0610a5cc2a357dc01b026e65f6dd2b10575`. Final `cargo fmt --check` và `git diff --check` pass. Không deploy/restart/launch hoặc copy/đọc `.env`. Muốn áp dụng vào app đang chạy, dùng menu **Thoát** rồi mở executable mới; kiểm cấu hình cạnh executable vì loader không đọc từ CWD. Nếu executable bị khóa khi rebuild, dùng output khác, không tự kill app hoặc ghi đè credential.

**Sai → đúng / giới hạn kết luận:** ảnh báo lỗi có header4 tin và ba entry text lặp; đó là dấu hiệu count/history, chưa phải bằng chứng CPUI paint lặp một entry. Source và regression chứng minh Manager trước vá chấp nhận lại cùng identity. SSE vốn serial và đã dedupe account/conversation/msgId trong một Session; không đổi parser/cursor/ack. Chưa có payload/IDs live để khẳng định đường phát sinh delivery trong ảnh. Hai ID khác nhau cùng text không bị xóa chỉ vì trông giống nhau. Queued `AppMsg::Arrived` cũ chưa có epoch, nên session replacement vẫn là tuyến delivery cũ tiềm năng; thay đổi này chỉ chặn replay cùng ID trong thẻ, không mở rộng sửa vòng đời session.

**Điều kiện dừng:** 0 tests/fail, thiếu regression mới, replay làm tăng count/thay latest/reset deadline/mất nháp hoặc pixel khác, hai ID thật bị nuốt, provenance bị trộn hoặc build fail đều phải điều tra. **Chưa làm / chưa verify:** không full suite/settings/resource-monitor độc lập, GUI Windows thật/compositing/IME/DPI, node live hoặc trigger chính xác của ảnh. Chỉ cài `x86_64-pc-windows-msvc`; GNU/Linux/macOS chưa build/test hoặc cài thêm target, không suy cross-build từ test core trên MSVC. Không stage/commit/push. `docs/resource-monitor.md` và kế hoạch message actions giữ nguyên vì không đổi công cụ đo hoặc triển khai reaction/quote; package vẫn0.1.0. Các mục dưới là lịch sử trước guard này.

## Hover Tắt hết và pause-resume — 2026-12-07

Hành vi hiện tại trong `src/app/toast.rs` và `src/app.rs`, package **0.1.0**:

- Hover đúng nút **Tắt hết** làm mọi toast hiện rõ bình thường. `ToastStack.paused_at` giữ presentation clock; deadline riêng và phase fade/height/entry/exit đang chạy không trôi. Chỉ phủ opacity/progress hiển thị, không thay Card/draft/history/send state hoặc retarget fade gốc về sáng.
- Rời nút đặt `restore_at = now + 2 giây`, vẫn giữ rõ và giữ phase cũ trong grace. Đúng hạn khôi phục từng toast bằng cách dịch entered/exit/dim_at và last của transition theo thời gian pause. Toast đã mờ lại mờ; toast đang countdown hoặc giữa transition tiếp tục phần còn lại; expanded vẫn expanded/rõ. Hover lại trong grace hủy restore, giữ phase snapshot ban đầu.
- Tin mới và tin gom vào hội thoại đang có vẫn cập nhật Manager/Toast Card thật. `pending_bright` giữ **7 giây** trong hover; bắt đầu đếm ngay khi rời nút, nên **2 giây grace nằm trong 7 giây** và khi khôi phục còn **5 giây** nếu không re-enter. Re-enter giữ phần còn lại, không reset về7. Tin mới tới trong grace tính7 giây từ arrival. Thẻ mới trong hover hiện đầy đủ, không chạy lại entry sau restore.
- Khi pause, thẻ bị dismiss/completion/cap mới loại khỏi presentation ngay; chỉ những exit đã bắt đầu trước pause được giữ phase. Regression bơm **50 hội thoại mới** vào stack có **5 active + 1 exit cũ**: Manager luôn5, presentation luôn6, sau restore/exit còn5; không tích lũy snapshot bị đóng băng. Tắt hết vẫn clear nháp/overflow, không close Manager; snapshot rỗng giải phóng pause và cho exit cuối kết thúc. Close popup reset toàn ToastStack để thông báo tương lai không nhận state cũ.
- CPUI ở git rev ghim chỉ cho animate_with, không có API pause native animator. `Toast.dim`/`height` nay giữ scalar `Transition { from, to, progress, shown, last }`, dùng **cpui::Easing::EaseOut** và cùng mốc **180 ms/full opacity range**, **180 ms/200 logical px height**. Không đổi layout/geometry/footer/history cap, dependencies hoặc schema đĩa. `measure_height` retarget ngay lúc nhận intrinsic measurement; trước phép đo đầu vẫn fit tự nhiên. Chỉ request repaint trong transition đang chạy/không pause; grace/deadline dùng request_repaint_after. Button hover animation CPUI vẫn hoạt động bình thường.

Kiểm cuối ngày **2026-12-07**, Windows MSVC: **45/45 scoped app/offscreen + helpers pass**, **0 failed/ignored**, **10,90 giây** execution, **13,11 giây** compile theo Cargo. Bảy regression mới: mixed deadlines/expanded; phase fade/height/entry/exit; arrivals/gom/grace/re-entry/draft; bounded snapshots khi vượt cap; pixel toàn stack + idle wake; popup close/reset; retarget sau idle. Các assertion cũ về reply/completion/focus/history/scroll/reduced motion/clearance giữ nguyên và pass. `cargo check` exit0 (**1,96 giây**), fmt/whitespace pass. Không cộng số này với các bằng chứng lịch sử.

Lệnh PowerShell từ bất kỳ CWD nào, dùng output debug sẵn có; không deploy/launch:

```powershell
cargo test --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --locked --offline --target-dir D:/Code/zrust-notify-cpui/target/settings-final --bin zrust-notify-cpui app:: -- --test-threads=1
cargo check --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --locked --offline --target-dir D:/Code/zrust-notify-cpui/target/settings-final --bin zrust-notify-cpui
cargo fmt --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --check
git -C D:/Code/zrust-notify-cpui diff --check
```

**Sai → đúng / lỗi đã gặp:** chỉ clone Toast hoặc đổi target animator gốc về sáng không giữ phase fade/height. Transition mới phải reset last=now khi retarget, tránh cộng cả quãng idle trước deadline vào fade180ms; regression nhảy trực tiếp từ frame đã ổn định tới deadline7s, incoming/height sau idle giữ mức trung gian. Chiều cao phải retarget ngay ở lúc nhận phép đo: dời sang frame render sau làm target đo lại liên tục reset progress về0; lần app run trung gian **42/44 pass** đã bắt lỗi này, sửa source rồi **44/44**, cuối cùng thêm regression overflow thành **45/45**. Pixel harness ban đầu borrow snapshot qua lần render tiếp gây E0502; giữ bản sao pixel độc lập để so. Harness native button hover không được lặp cùng timestamp để chờ animation kết thúc: CPUI advance bằng frame delta có clamp, nên cho clock chạy từng16ms trước kiểm idle; giữ nguyên assertion không busy-loop, không hạ/xóa/skip test.

**Điều kiện dừng:** fail/0 tests/thiếu bảy regression mới, mất nháp/tin hoặc reset timer vì double sync, re-enter restart7, restore trước/sau sai mốc2s, snap fade sau idle, snapshot tăng theo arrivals khi hover lâu, hoặc repaint không dừng sau settle đều cần điều tra. **Chưa làm / chưa verify:** không full suite, release build/deploy/restart, GUI Windows/compositing/IME/resize/DPI hoặc node live; ảnh/pixel chỉ là renderer offscreen, không coi là desktop test. Windows MSVC đã compile/test; Windows GNU dùng chung source GUI nhưng chỉ MSVC được cài nên chưa cross-build; Linux/macOS chỉ library/stub không đổi, không chạy lại hoặc cài thêm target. Engine/cards/settings/resource-monitor độc lập không đổi nên không kiểm lại. Không đọc credential, stage/commit/push hoặc sửa kế hoạch reaction/quote. Các mục native animator và số test/build phía dưới là lịch sử triển khai trước bulk pause.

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

## Tải file đính kèm (file-b, Unreleased — file_dl) — thêm 2026-12-17

Phạm vi: mọi tin có `Message.attachment = Some(Attachment{href,title})` do `src/engine/sse.rs::parse_attachment` dựng (share.file mọi đuôi, chat.video/voice/ecard/object lạ có href, media.kind file/document/attachment/video/voice/audio). Loại trừ ảnh/gif (giữ 1 nút ảnh, không 2 nút), link, sticker, poll, location, text; thiếu href = None/NOT_WIRED không nút. `size`/`mime` không có trong payload → không hiển thị, không bịa.

Hình học (src/app.rs `file_row`): nút 22×22 logical cao bằng dòng text (MESSAGE_LINE_HEIGHT=22), cùng widget mẫu nút tải ảnh (`small().icon(Download).icon_only()`, theme control_height_sm=22; glyph trạng thái `…`/`✓`/`!` cùng 22×22), nằm trong hàng file ngay trước cột action (`actions_w = 62` khi can_reply; locked actions_w=0 → sát lề phải). Reserve luôn trừ `22 + 4 + actions_w` ở mọi trạng thái nên text wrap/row/card_height không đổi khi hover, đổi trạng thái, compact, normal hay đọc mở rộng. Rect nút lưu ở `file_toggle_rects` và bị loại khỏi body-click (không toggle đọc/composer/picker); chuột phải no-op; không auto-load, không toggle "Tự tải ảnh" cho file.

Trạng thái: Idle ↓ "Tải <tên>" → Loading `…` (bấm lại no-op, tooltip "Đang tải <tên>…" + xx% chỉ khi Content-Length) → Saved ✓ "Đã lưu: <đường dẫn đầy đủ>" (bấm lại `explorer.exe /select,"<path>"`, không mở file; file mất → Idle) → Failed ! "Tải lỗi: <lý do>. Bấm để thử lại." (401/403/404/410 → "liên kết hết hạn hoặc không còn truy cập được"; khác → "HTTP n"; quá cap → "File vượt giới hạn 100 MiB"; timeout/mạng → "lỗi mạng hoặc hết thời gian chờ"; ghi đĩa → "Không ghi được file vào Downloads: <os error>"). Locked group (can_reply=false) vẫn có nút tải, react/reply/picker/composer vẫn ẩn.

Lưu file (src/file_dl.rs + winutil): đích `FOLDERID_Downloads` (fallback `%USERPROFILE%\\Downloads`, không fallback thư mục cài/state); sanitize bỏ path/ổ đĩa, control, ký tự `<>:"/\\|?*` → `_`, cắt dấu chấm/khoảng trắng cuối, tên thiết bị (CON/PRN/AUX/NUL/COM1-9/LPT1-9) thêm `_`, ≤120 ký tự giữ đuôi, rỗng/./.. → `tai-lieu`; trùng tên chọn `stem (1).ext`…`stem (999).ext` bằng `OpenOptions::create_new`, ghi `.part` cùng thư mục rồi rename. Fetch HTTPS-only anonymous (không Authorization/Bearer/cookie), `redirects(0)` tự xử lý ≤5 hop validate từng hop (cấm http/userinfo/fragment/whitespace/backslash/URL>8192), cap 100 MiB (Content-Length + stream 64 KiB), connect 10s/tổng 60s, ≤2 worker, không cache RAM; card đóng/owner đổi → cancel, xóa `.part`, không publish Saved muộn.

Bằng chứng: `cargo test --lib` 287 pass/0 fail (file_dl 9 + engine attachment 2), `cargo test --test toast_headless file_b_` 6 pass/0 fail (no-reflow/22×22/loại trừ body-click/right-click/locked/đủ 8 loại + ảnh 1 nút/thiếu href không nút/tooltip + Saved-mất→Idle/render board), `cargo check --target x86_64-pc-windows-gnu --all-targets` EXIT0 (results/file-b-windows-check.log). Render thật `results/file-b-render-2400.png` (2400×2320, 2x offscreen CPUI): idle 2 thẻ đủ PDF/docx/xlsx/zip/rar/mp4/mp3/không đuôi, hover hàng+nút, loading …, saved ✓, failed !, locked, compact dimmed, expanded fulltext — đã tự nhìn: nút 22×22 căn hàng, không chồng chữ/cắt nút; ghi chú còn lại: tên file dài wrap dòng (đuôi có thể xuống dòng), tooltip/% không thể hiện trong ảnh tĩnh, panel compact dimmed rất tối theo hiệu ứng mờ của thẻ. **GUI Windows thật: NOT_VERIFIED**; node live NOT_VERIFIED; chưa bump/commit/push/tag/release (chờ duyệt render gộp v0.1.35).
