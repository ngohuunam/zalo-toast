# Giới hạn nội dung toast

Cập nhật 2026-12-06; package 0.1.0. Workspace `D:/Code/zrust-notify-cpui`. Agent ZCode, ref `zcode/toast-scroll-20261206`. Các bằng chứng toast-clamp cũ bên dưới giữ dưới nhãn lịch sử.

## Quy tắc và đường sửa

- UI native chỉ chạy trên Windows (`src/main.rs`, dependency CPUI dưới `cfg(windows)`). Library engine/cards/settings dùng chung đa nền tảng; script Linux cross-build cũng tạo binary Windows GNU, không có GUI Linux/macOS riêng.
- `NotifyApp::popup_ui` gọi `card_ui` cho mọi thẻ. Cả hai mode render mọi entry theo receive order trong cùng nested history scroll; không dùng `skip`/`take` để bỏ entries. Compact ban đầu ở cuối, viewport đo bằng tổng chiều cao thực của 5 preview cuối và gaps 6 logical px (hằng số thiết kế 2026-12-06), còn min với hard cap bên dưới. Mỗi entry tối đa 3 rendered lines, gồm sender prefix của nhóm. Tin còn phần tiếp theo kết thúc dòng thứ ba bằng literal `...`; tin vừa đủ không có dấu cắt.
- `src/app/toast.rs::compact_body` dùng cùng `FontSystem`, font size theme và `Ui::available_width` với label; đo wraps/newline, cắt tại shaped Unicode cluster và chừa chiều rộng dots. Preview có explicit wraps; label còn native `line_clamp(3)` để ràng buộc layout. Không cắt `Message.text`, `Card.messages` hoặc latest reply provenance. Không dùng ước lượng số ký tự và không thêm dependency.
- Expanded render đầy đủ từng body. Cả hai mode có hard cap `min(240 logical px, 0.30 × logical work-area height)`, fallback 240 logical px nếu Win32 work-area không có; compact còn min với phép đo 5 preview cuối. Đây là hằng số thiết kế ngày 2026-12-06, không phải số đo hiệu năng. Work-area physical được chia cho scale; không lấy chiều cao popup hiện tại làm mẫu số vì sẽ tạo vòng lặp shrink khi đo popup. Tin wrap dài hoặc desktop thấp có thể làm ít hơn 5 preview thấy đủ; danh sách ngắn giữ chiều cao tự nhiên.
- `Toast.compact_history_height` lưu phép đo presentation qua frame; chỉ cập nhật khi 5 entry cuối (hoặc tất cả nếu ít hơn 5) có chiều cao dương. Đo keyed entry container: plain Text/scroll response không có retained rect phù hợp trong CPUI revision này. Route click entry/content về expand để vùng đo không nuốt cú bấm body; close/reply vẫn ngoài vùng đó.
- History scroll dùng `stick_to_end`; CPUI hiện scrollbar native khi overflow và hover/cuộn (auto-hide theo dependency). Nhãn idle `+N tin cũ hơn — cuộn lên` báo số entries trước 5 preview cuối; khi <=5 entry hoặc expanded mà full extent vượt cap, dùng cue cuộn chung. Không cần hover mới biết có nội dung cũ. Header/cue/composer không nằm trong history scroll. Outer stack vẫn cuộn và footer nằm ngoài outer scroll; geometry popup đo chiều cao card đã cap thay vì toàn bộ body.
- CPUI route wheel tới nested scroll có chỗ theo hướng gesture; wheel gesture đang diễn ra giữ target cũ, gesture mới tại biên có thể chuyển sang outer scroll. Không tự thêm xử lý wheel hoặc thay dependency. Close/Gửi/Thu gọn vẫn dùng child routing cũ; app không có action copy/open-chat riêng trong body trước thay đổi này.
- Manager vẫn giữ đầy đủ lịch sử trong RAM đến khi card rời Manager. Thay đổi chỉ presentation; reply/draft/focus/idem/dismiss giữ hành vi sẵn có, không thêm persistence hoặc giới hạn số tin.

## Kiểm tra đúng phạm vi

Chạy từ repo root `D:/Code/zrust-notify-cpui` hoặc dùng nguyên lệnh tuyệt đối sau trên PowerShell. Không deploy/launch app, không dùng build script có deploy mặc định:

```powershell
cargo test --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --locked --offline --target-dir D:/Code/zrust-notify-cpui/target/settings-final --bin zrust-notify-cpui app::tests -- --nocapture
cargo test --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --locked --offline --target-dir D:/Code/zrust-notify-cpui/target/settings-final --lib cards::tests
cargo test --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --locked --offline --target-dir D:/Code/zrust-notify-cpui/target/settings-final --lib engine::tests::exact_reply_routing_idempotency_and_provenance
cargo check --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --locked --offline --target-dir D:/Code/zrust-notify-cpui/target/settings-final --bin zrust-notify-cpui
cargo build --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --locked --offline --release --target-dir D:/Code/zrust-notify-cpui/target/toast-scroll --bin zrust-notify-cpui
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
