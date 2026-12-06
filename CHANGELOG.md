# Changelog

Các thay đổi đáng chú ý được ghi theo [Keep a Changelog](https://keepachangelog.com/en/1.1.0/). Phiên bản package hiện tại vẫn là **0.1.0**; mục Unreleased không phải một bản phát hành mới.

## [Unreleased]

> Agent: **ZCode** · Session Ref: `20261206-145649` (prepare-commit, run `a3393ab5-cf47-461b-8f6f-a58d4d5a4b8b`)

### Docs / Tests — chuẩn bị commit toàn bộ thay đổi settings/toast/monitor

- `README.md`, `SPEC.md`: thêm đợt kiểm chứng chung cho source đang chuẩn bị commit, tách các số test/build cũ thành bằng chứng lịch sử; bổ sung module settings và CFG-004 cho import qua file picker. `src/app.rs` dùng picker native để chọn `.env` bất kỳ, hủy/lỗi giữ form và Lưu vẫn về cạnh executable; đây là phần source có sẵn được đưa cùng settings/grouped toast/monitor vào đợt chuẩn bị này, không viết lại source.
- Đã chạy cả hai lệnh khảo sát `git ls-files` theo global rules: tài liệu tracked gồm `CHANGELOG.md`, `README.md`, `SPEC.md`; đọc thêm toàn bộ untracked `docs/resource-monitor.md`, `docs/toast-layout.md`. `docs/resource-monitor.md` ghi correction CPU measurement boundaries, kết quả 6/6 mới và giữ lỗi attempt 1 dưới nhãn lịch sử. `docs/toast-layout.md` giữ nguyên vì hành vi/commands/giới hạn vẫn khớp source; kết quả Rust chạy chung mới ghi tại README/SPEC và mục này. Bảo toàn bằng chứng lịch sử, không đưa `artifacts/` bị ignore vào commit.
- Đã đối chiếu `.gitignore`, `.env.example`, toàn bộ source/test thay đổi và các callers, hai build scripts cùng manifest: GUI/tray chỉ Windows MSVC/GNU, library engine/cards/settings dùng chung; máy hiện chỉ cài Windows MSVC. Mẫu `.env.example` chỉ có loopback, token/IDs rỗng và HTTP `false`; không đọc credential thật. Cargo.toml/Cargo.lock và docs cùng package **0.1.0**, không thay dependency/protocol/replay schema nên các phần đó giữ nguyên.
- Kiểm 2026-12-06: **54/54 scoped Rust tests pass** = settings 9 + cards 21 + engine reply routing/provenance 1 + app/offscreen 23; `cargo check` và `cargo fmt --check` exit0. Không dùng số test/build lịch sử thay cho lần kiểm source này; không full suite, release/deploy/launch hoặc cài target.
- **Lỗi attempt 1, đã xử lý trong revision:** hai lần nguyên vẹn PowerShell monitor tests và hai diagnostics exit1 tại CPU assertion sau syntax pass. Counter đúng biên sample 0,640625 s so outer interval 0,796875 s xác nhận thêm 0,156250 s CPU ngoài mẫu, không phải monitor sai normalization; blocker ban đầu được báo trước khi có ngoại lệ người dùng duyệt sửa harness.

### Fixed / Tests — revision measurement boundaries của harness monitor

- `scripts/test-monitor-resources.ps1`: theo ngoại lệ explicit của người dùng, sửa riêng reference interval: dùng AST tìm statement ngay sau baseline đầu và mỗi cặp sample CPU/time, process-local breakpoints lấy CPU từ Process object riêng và monotonic Stopwatch timestamps. Không dựng reference từ CPU_pct hoặc counter variables của monitor. Giữ tolerance **0,15 s** và toàn bộ normalization/row-count/CPU/RAM/cleanup assertions; thêm kiểm đủ ba reference samples/elapsed windows, dọn breakpoint trong `finally`. Không sửa `scripts/monitor-resources.ps1`, công thức, tham số hoặc output.
- 2026-12-06, Windows PowerShell 5.1.26100.9818, 4 logical CPU: **6/6 scoped checks pass, exit0**; CPU tái dựng **0,562631 s**, reference **0,562500 s**, lệch **0,000131 s**; monitor/reference windows **1,016/0,966 s**. Negative control nhân CPU_pct lên bốn lần bị raw-counter assertion từ chối, child exit1 như mong đợi; wrapper đầu nhận diện sai thông báo vì PowerShell wrap dòng, sửa riêng wrapper chuẩn hóa whitespace rồi xác minh exit0. Không sửa/xóa/skip assertion để làm xanh.
- `README.md`, `SPEC.md`, `docs/resource-monitor.md`: thay blocker hiện tại bằng correction/evidence 6/6 và giữ lỗi attempt 1 dưới nhãn lịch sử. Rust source không đổi nên evidence scoped **54/54** trong cùng session vẫn áp dụng, không chạy lại checks Rust không bị ảnh hưởng. Giữ Agent-Ref `zcode/20261206-145649`, không stage/commit/push trong revision chuẩn bị này.

> Agent: **ZCode** · Session Ref: `zcode/toast-scroll-20261206` (giới hạn toast nhiều tin chưa đọc, 2026-12-06)

### Fixed — viewport toast nhiều tin

- `src/app.rs`: compact dùng cùng nested history scroll với expanded; đo chiều cao thực 5 preview cuối cộng gaps 6 logical px, min với trần có sẵn `min(240 logical px, 30% logical work-area height)`. Ban đầu ở cuối history; scrollbar native hiện khi hover/cuộn, cue +N tin cũ hơn — cuộn lên vẫn có khi idle. Mọi entries được render/giữ lại để cuộn xem, danh sách ngắn giữ chiều cao tự nhiên. Header/cue/composer nằm ngoài history; popup geometry/outer stack/footer giữ layout đo thật.
- `src/app/toast.rs`: thêm `compact_history_height` chỉ cho presentation qua frame, không đổi Manager/schema giao nhận. `src/app.rs` dùng keyed entry container để đo vì Text response không giữ rect, route click entry/content về expand để giữ body interaction, không đổi close/reply/nháp/focus/animation.

### Tests — toast-scroll

- `src/app/tests.rs`: thêm 2 regressions cho 23 tin ban đầu thấy đúng 5 preview mới nhất, idle cue +18, pixel scrollbar khi hover, cuộn tin đầu/cuối, tin mới không tăng size và giữ đủ history; 23 preview nhiều dòng giữ hard cap/next-toast. Wheel regression expanded dùng bounds history thay offset composer cũ vì có cue mới; assertions về scroll/size/next toast/draft giữ nguyên.
- 2026-12-06 Windows MSVC: **45/45 scoped pass = app/offscreen 23 + cards 21 + engine routing/provenance 1**, final runs exit0, không failed/ignored. Trước sửa exact regression failed1/exit101 (thiếu cue); lần compile đầu lỗi borrow snapshot qua frame được sửa trong harness. App runs trung gian 16/23 rồi 21/23 phát hiện measurement/click routing và cue sai khi scroll response rect rỗng. Exact isolating run failed1/exit101 `five=252, now=252`; sửa root cause, không hạ/xóa/skip assertions. Chi tiết/lệnh có thể chạy ở `docs/toast-layout.md`.
- `cargo check` exit0 (1,54 giây theo Cargo), `cargo fmt --check` và `git diff --check` exit0. Release đầu dùng `target/grouped-toast-history` exit101 vì executable đang chạy khóa file (`Access is denied`, os error5); chuyển sang output riêng `target/toast-scroll`, không kill/restart app. Release mới exit0 sau 4 phút 57 giây, artifact `target/toast-scroll/release/zrust-notify-cpui.exe` **6.486.016 byte**, SHA256 `a2601d4f70eb20d87af7c153791a5ee33ff5d8e002e2daec8cacac05ba4c0000`; 0 cargo/rustc/link sau build. GUI live chưa verify; Windows GNU cross-build và library Linux/macOS chưa chạy vì máy chỉ có target MSVC; không full suite hoặc cài dependency.

### Docs — toast-scroll

- `README.md`, `SPEC.md`, `docs/toast-layout.md`: đồng bộ viewport 5 tin/cap hai mode/cue/scrollbar auto-hide, thêm TOAST-006, RAM presentation field, lệnh/checks và giới hạn live/target; giữ nguyên bằng chứng toast-clamp/settings/resource-monitor có sẵn dưới nhãn lịch sử tương ứng.
- Khảo sát `git ls-files` toàn bộ docs tracked chỉ có README/SPEC/CHANGELOG; đã đọc untracked `docs/toast-layout.md` và `docs/resource-monitor.md`. Resource-monitor giữ nguyên vì chỉ đo process ngoài app, không mô tả layout toast. Version vẫn 0.1.0 ở Cargo/docs; protocol/replay/credential schema, dependencies, build scripts/target support và toàn bộ baseline source ngoài scope sửa toast không đổi. Không commit/push/deploy/launch app.

> Agent: **ZCode** · Session Ref: `zcode/20261206-toast-clamp` (giới hạn tin dài, 2026-12-06)

### Fixed / Tests — revision attempt 3, shaped soft-wrap boundary

- `src/app/toast.rs`: word-wrap fallback chỉ cắt sau khoảng trắng nếu offset đó có trong shaped cluster boundaries (`ends`); trước đây `rfind(' ') + 1` có thể cắt giữa space và dấu tổ hợp, rồi trim mất space.
- `src/app/tests.rs`: thêm fixture `format!("a \u{0301}{}", "x".repeat(200))` vào regression font/render ở widths 120/348 logical px. Assert giữ nguyên cặp space+mark, không có mark rời đầu dòng; giữ pixel assertions dòng3/dots. Red-before-fix exact test: 1 failed, exit101, preview thực `a\n\u{301}xxx...`; sau sửa app/offscreen **21/21 pass**, exit0, không failed/ignored. Cards21/engine1 không chạy lại trong revision này vì không chạm; **43/43 bên dưới là bằng chứng attempt trước**, không cộng thành số tests mới.
- 2026-12-06 Windows MSVC: fmt/check/release exit0; Cargo check 1,52 giây, release incremental 20,50 giây. Artifact hiện tại `D:/Code/zrust-notify-cpui/target/grouped-toast-history/release/zrust-notify-cpui.exe`, **6.476.288 byte**, SHA256 `6120dc3bbedb1f957aab4cf64bcf01934283cc50bf4e56335ea063b9a061c381`; 0 cargo/rustc/link sau build. Không full suite, GUI thật/cross-target, deploy/launch hoặc commit/push. README/SPEC/doc layout được đồng bộ; ref giữ `zcode/20261206-toast-clamp`.

Các mục giới hạn tin dài tiếp theo ghi bằng chứng trước revision attempt 3; artifact/hash mới ở trên thay thế artifact cũ tại cùng đường dẫn.

### Fixed — giới hạn chiều cao tin trong toast

- `src/app/toast.rs`, `src/app.rs`: compact mỗi tin tối đa 3 dòng đã wrap, tính cả sender của nhóm; preview đo đúng FontSystem/width, giữ shaped Unicode cluster và chừa chỗ cho literal `...` ở cuối dòng thứ ba. Tin vừa đủ không thêm dấu cắt; Message/history gốc không bị sửa. Không thêm dependency hoặc option.
- `src/app.rs`: expanded render full history trong native nested scroll cao tối đa `min(240 logical px, 30% logical work-area height)`, fallback 240 khi không lấy được work-area. Scrollbar hiện khi overflow/hover/cuộn theo CPUI; composer ở ngoài vùng cap để còn chỗ cho toast khác. Outer stack/footer/geometry, reply routing, focus/draft/animation và lifecycle vẫn giữ.

### Tests — giới hạn tin dài

- `src/app/tests.rs`: cập nhật expectation compact cũ theo yêu cầu 3 dòng; thêm wrapped paragraph/long word/newline, nhiều entry nhóm, tiếng Việt/CJK/emoji ZWJ/dấu tổ hợp. So pixel CPUI có/không clamp và bỏ dots để chứng minh `...` được paint trên rendered line3, không chỉ có trong accessibility text. Expanded full body scroll top/bottom giữ popup measurement, next toast/composer, history và nháp.
- 2026-12-06 Windows MSVC: **43/43 scoped pass = 21 app/offscreen + 21 cards + 1 engine reply routing/provenance**, final runs không failed/ignored. Hai app runs trung gian 19/21 và 20/21: sửa harness prefix sau `Alice:` khi wrap, settle resize và bắt đầu wheel gesture mới thay gesture compact đang bám outer stack; không bỏ/hạ/skip assertion hoặc coverage. Không full suite, không interactive GUI/cross-target.

- `cargo fmt --check`, `git diff --check`, `cargo check` và release build MSVC offline/locked exit0. Cargo check 1 phút 55 giây, release incremental 12,17 giây; artifact `target/grouped-toast-history/release/zrust-notify-cpui.exe` **6.469.120 byte**, SHA256 `68ab90855ffd7302a15682344707f40f7efc15da7fca600def565a2bcc4590c7`. Build process đã kết thúc (0 cargo/rustc/link); không deploy/launch hoặc sửa executable đang chạy.

### Docs — giới hạn tin dài

- `README.md`, `SPEC.md`, `docs/toast-layout.md`: đồng bộ hành vi compact/expanded, height cap, Bug Fix Matrix TOAST-005, lệnh kiểm đúng phạm vi, bằng chứng có ngày và giới hạn GUI/target. Mô tả compact full body/no clamp cũ giữ dưới nhãn lịch sử, không còn là behavior hiện tại.
- Khảo sát tracked docs: README/SPEC/CHANGELOG; untracked doc có sẵn `docs/resource-monitor.md` được đọc và giữ nguyên vì chỉ mô tả bộ đo process ngoài app, không mô tả toast layout. Giữ mọi thay đổi settings/resource monitor có trước. Package 0.1.0, replay/credential schema, engine protocol, platform support, build scripts và dependencies không đổi nên các phần đó không sửa.

> Agent: **ZCode** · Session Ref: `895e96eb-4531-453a-aee2-6f09771235fe/implement` (live resource monitor, 2026-12-06)

### Added — bộ đo CPU/RAM live ngoài app

- `scripts/monitor-resources.ps1`: bộ đo Windows PowerShell không dependency; chọn đúng một tên Cargo/deploy hoặc PID, hiển thị CPU user+kernel theo delta thời gian thực/Stopwatch chia logical CPU và RAM Working Set MiB. `Refresh()` mỗi mẫu, mặc định nghỉ 1 giây, có finite samples; tên/PID không chạy hoặc tên trùng báo exit 1, target thoát thì dừng exit 0, không tự restart/bám app mới. Không đọc/in command line hoặc credential và không thay runtime Rust.

### Tests — live resource monitor

- `scripts/test-monitor-resources.ps1`: **6/6 scoped checks pass** ngày 2026-12-06, Windows PowerShell 5.1, 4 logical CPU; parser, worker CPU/RAM có cấp phát/chạm 32 MiB và 3 mẫu hữu hạn bằng PID, đối chiếu CPU delta, tên/PID không chạy, tên trùng và target tự thoát. Worker do test tạo được dọn, app thật giữ nguyên. Không chạy full Rust suite.
- Sample trực tiếp app đang chạy `zrust-notify-cpui` PID 15632 lúc 12:30:34–12:30:36 local: 3 mẫu mặc định ghi CPU 0,00%, RAM 29,30–29,31 MiB, cửa sổ thực 1,031–1,292 giây; chọn PID (2 mẫu) và tên có `.exe` (1 mẫu) exit 0. Đây không phải benchmark workload hoặc chứng minh executable khớp source hiện tại.

### Docs — live resource monitor

- `docs/resource-monitor.md`, `README.md`, `SPEC.md`: lệnh tuyệt đối có thể chạy ngay, định nghĩa/đơn vị/số logical CPU, chọn process, exit behavior, kiểm chứng có ngày và phần chưa verify. Khảo sát tracked docs hiện có chỉ README/SPEC/CHANGELOG; bảo toàn toàn bộ thay đổi/bằng chứng popup/settings sẵn có. Package version vẫn 0.1.0; không đổi protocol, replay/credential schema, target/build scripts hoặc dependencies nên các phần đặc tả tương ứng giữ nguyên. Không thay số Rust tests cũ bằng 6 check script. Chưa đo GPU/I/O/private RAM hoặc benchmark overhead, không tuyên bố Linux/macOS/PowerShell 7 đã kiểm.

> Agent: **ZCode** · Session Ref: `c4123c50-27d4-4344-abda-5ac8ebec96e4/implement` (retained toast history, 2026-12-06)

### Fixed — giữ đủ tin trong toast đã gom

- `src/cards.rs`: giữ `messages: Arc<Vec<Message>>` chứa từng arrival theo receive order trong đời thẻ; `message` mới nhất vẫn là reply provenance. Không thay grouping key, không giới hạn/cắt ngầm lịch sử; cap 5 vẫn chỉ tính thẻ/hội thoại. Snapshot dùng chung Arc thay clone sâu; mỗi tin mới copy-on-write Vec một lần khi snapshot cũ còn sống.
- `src/app.rs`: compact và expanded đều vẽ đầy đủ từng tin cũ → mới, không clamp; compact chỉ ẩn text input/nút Trả lời/Gửi/Thu gọn, expanded thêm lại input và focus. Lịch sử dài scroll trong stack. Giữ draft/focus, vị trí/ID/animation, lifecycle gửi và isolation sẵn có.
- `src/app.rs`: nhãn overflow đổi thành "+N thẻ ngoài stack — mở app"; N là số thẻ/hội thoại bị cap bỏ, không phải số tin.
- `src/cards.rs`, `src/app.rs`: send thành công ở app được defer (`completion_pending`) tới khi UI flush editor buffer vào Manager rồi `resolve_completion`; nháp sửa trong cùng frame không bị xóa. New-arrival safety và retry idem giữ nguyên; direct Manager/demo vẫn xử lý ngay.

### Tests — retained toast history

- `src/cards/tests.rs`: regression 512 arrivals không mất/thay thế hoặc sắp theo timestamp, isolation từng route/provenance, giữ history qua send race/failure/retry, group sender order, Arc snapshot sharing và snapshot independence.
- `src/app/tests.rs`: compact thấy text thật tin 1+tin 2 đúng thứ tự/bounds, không clamp, không placeholder/Gửi/Trả lời/Thu gọn; single body 100 dòng đủ; expanded có input và giữ lịch sử; collapse/reopen giữ nháp; group Alice/Bob focus/nháp; scroll 40 tin cả compact/expanded; nhãn footer đếm thẻ; deferred completion giữ draft UI trong cùng frame. Sửa helper settle và biên viewport của test harness, không hạ assertion.
- 2026-12-06, Windows MSVC: **41/41 scoped pass = 21 cards + 19 app/offscreen + 1 engine routing/provenance**; `cargo fmt --check`, `git diff --check` pass. App run đầu revision 17/19 do header/tin cuối ngoài viewport cố định trong test long/single; sửa harness rồi rerun 19/19. Không xóa/hạ/skip tests, không chạy full suite.
- Release offline/locked: `target/grouped-toast-history/release/zrust-notify-cpui.exe` **6,449,152 byte**, SHA256 `a3301a18cbc8ca67d71a09fa4d93d2323b4c4d9ef44a851272a637ab5892b9ef`, cargo báo 16,43 giây incremental, exit0. Command cũ vào `target/grouped-toast` exit101 Access denied vì executable cũ đang chạy; không kill/launch, không deploy, output riêng. Process cargo/rustc/link của build mới đã kết thúc. Artifact 6,446,592 byte hash `d01c...` là trước revision compact ẩn input.

### Docs — retained toast history

- `README.md`, `SPEC.md`: sửa mô tả compact 2 dòng/preview cũ, cập nhật schema RAM `Arc`, semantics overflow thẻ, compact full-list không input, deferred completion, real per-frame/copy cost, rendering/scroll và Bug Fix Matrix TOAST-002/TOAST-004. Khảo sát tracked docs chỉ có README/SPEC/CHANGELOG; giữ nguyên phần settings/picker và bằng chứng lịch sử riêng. Package vẫn 0.1.0; replay state/protocol/platform support/build scripts không đổi.

> Agent: **ZCode** · Session Ref: `c99f5b0b-a8ff-40f1-8b5c-da4a42afc49e/implement` (grouped compact toast, 2026-12-06)

### Fixed — grouped compact toast

- `src/cards.rs`, `src/engine/mod.rs`: gom thẻ đang có theo account + conversation ID + user/group và session/route provenance, không dựa sender/tên hiển thị. Giữ card ID/vị trí/nháp/idem/trạng thái gửi; cập nhật Message mới nhất và số arrivals; demo/ID thiếu không gom, không tăng overflow cho update.
- `src/cards.rs`: callback gửi thành công chỉ xóa thẻ nếu không có tin/nháp mới trong flight; nếu có thì giữ về Idle và bỏ idem cũ để thao tác gửi tiếp có key mới. Lỗi vẫn giữ nháp/retry idem. Không thêm auto-dismiss (repo không có timer đó).
- `src/app.rs`, `src/app/toast.rs`: bản grouped compact đầu tiên dùng preview tối đa 2 dòng; click thẻ/Trả lời mở composer và focus, Thu gọn giữ nháp. Hành vi compact này đã được mục retained toast history phía trên thay bằng hiển thị đầy đủ mọi tin và chỉ ẩn input. Stable composer key giữ focus khi sender/time/count đổi; close/reply/collapse dùng child event routing sẵn của CPUI, không mở chat bên ngoài. Giữ animation/geometry/reduced motion hiện có.

### Tests — grouped compact toast

- `src/cards/tests.rs`: thêm grouping/isolation (account, conversation, user/group, session provenance), demo/ID thiếu, giữ nháp/failed idem và cap, cùng callback race tin/nháp mới trong flight. Fixture cũ dùng conversation riêng theo ID để tiếp tục kiểm thứ tự/cap của các hội thoại độc lập.
- `src/app/tests.rs`: compact controls/height, click body, expanded typing/focus qua group sender/time/count update, collapse/reopen giữ nháp, đóng và gửi không bubble/mở window khác, Enter + async failure giữ draft. Giữ các test popup/settings sẵn có, cập nhật expectation compact.
- 2026-12-06: **34/34 scoped pass = 18 cards + 15 app/offscreen + 1 engine routing/provenance**, không failed/ignored trong final runs; `cargo fmt --check` pass. Các test mới ban đầu phát hiện lỗi lookup text accessibility (value), expectation cleanup editor và giả định callback synchronous; đã sửa harness theo API/lifecycle thực rồi rerun. Không full suite, không thêm skip/xfail.

- Release MSVC offline/locked ngày 2026-12-06: exit0, cargo báo 6 phút 21 giây; `target/grouped-toast/release/zrust-notify-cpui.exe` **6,440,448 byte**, SHA256 `23492c168ea23989ec38c6ee343bec19eb0e51d1220431f6349674027e5a2afd`. Không deploy/launch/cài dependency; process build đã kết thúc, `git diff --check` pass.

### Docs — grouped compact toast

- `README.md`, `SPEC.md`: đồng bộ thao tác compact/grouping/reply race, RAM schema, Bug Fix Matrix, lệnh scoped/check limitations; bằng chứng recovery settings cũ giữ riêng. Khảo sát tracked docs chỉ có bộ ba README/SPEC/CHANGELOG, không có docs tracked khác cần đổi; không sửa instructions/config/build scripts, dependency, package 0.1.0 hoặc replay schema.

> Agent: **ZCode** · Session Ref: `7ca11918-01b1-4002-98e0-2ef7c2cfbeae` (settings, 2026-12-06)

### Changed — form và credential

- `src/app.rs`: bỏ vùng history 12 tin/inline reply và state/caller thừa; status còn cạnh form. Giữ popup reply, tray và phần popup kế thừa; sửa nhãn overflow không còn hứa có history. Form có Lưu/Nạp .env, đường dẫn và cảnh báo plaintext; token giữ masked để lưu sau kết nối.
- `src/settings.rs`, `src/lib.rs`, `.env.example`: tự nạp `.env` cạnh executable vào form khi startup, không auto-connect; lưu đủ node/token/IDs rỗng/HTTP. Parser UTF-8 hỗ trợ quote/escape/comments/export, không nội suy hoặc mutate environment. Lưu giữ biến/dòng ngoài app, reject file hỏng trước khi ghi, dùng temp cùng thư mục và rename.
- `.gitignore`: bỏ qua `.env`, `.env.*` và file tạm, giữ `.env.example` track được; không tạo/đọc/in credential thật.
- `src/settings/tests.rs`, `src/app/tests.rs`: thêm persistence và form/offscreen regressions không dùng node thật; test file thiếu/hỏng, escaping, bảo toàn biến ngoài app, lỗi filesystem và không auto-connect.
- `README.md`, `SPEC.md`: đồng bộ thao tác lưu/nạp, đường dẫn/keys/escaping, trust boundaries và giới hạn kiểm chứng. Giữ nội dung popup đã có. Không đổi Cargo version 0.1.0, dependency, giao thức hay replay schema; không có tracked docs khác bị ảnh hưởng theo khảo sát.

### Tests — recovery settings, 2026-12-06

> Agent: **ZCode** · Session Ref: `80462985-23b5-4cd6-a980-fc239f47107e/recover`

- `README.md`, `SPEC.md`: sửa nhầm evidence 8 test cũ thành historical, ghi kết quả fresh-source **32/32 scoped pass = 11 app + 9 settings + 12 cards**, format và ignore checks pass. Manifest đúng workspace; source fingerprint không đổi qua kiểm tra. Không hạ/xóa/skip test; không chạy full suite.
- Release Windows MSVC offline/locked build thành công ở `D:/Code/zrust-notify-cpui/target/settings-final/release/zrust-notify-cpui.exe`, **6,443,520 byte**, SHA256 `ce222aaa7f73ec25f87efa79b08626032a9fb0e23026c692dfed6d6b5be16f79`. Script cũ không chọn output riêng và output thường đang khóa, nên dùng cargo target-dir riêng; không launch/deploy/kill app hoặc chạm release cũ.
- Recovery không sửa source, dependency hoặc index/HEAD; chỉ đồng bộ ba docs đã có. GUI thật, TLS/node thật, Linux/macOS runtime và GNU cross-build chưa kiểm lại. Không xác định được nguyên nhân lịch sử của 8-test run; fresh listing/execution xác nhận source hiện tại có đủ 11.


> Agent: **DeepSeek Harness** · Session Ref: `8e9a64d1-a497-475c-8191-5149560b57fa`

### Fixed

- [src/app.rs](src/app.rs): đo chiều cao nội dung từ layout CPUI (kể cả xuống dòng, ô nhập và lỗi gửi), giữ footer ngoài vùng cuộn; thay ước lượng ký tự, trần 70% desktop và chiều cao tối thiểu 120 bằng giới hạn vùng làm việc thực để tránh cắt thẻ hoặc đuôi trống.
- [src/app.rs](src/app.rs): cửa sổ popup dùng nền trong suốt theo pixel; từng thẻ có nền riêng để khoảng ngoài thẻ/khe hở không thành một khối nền đen.
- [src/app/toast.rs](src/app/toast.rs): tách snapshot trình diễn khỏi trạng thái giao nhận; thẻ đã dismiss/gửi thành công còn vẽ được trong exit nhưng không còn tương tác, và cửa sổ chỉ đóng sau thẻ cuối cùng.

### Added

- [src/app.rs](src/app.rs): nút **Tắt hết** xóa thẻ, nháp và bộ đếm tràn hiện tại mà không khóa thông báo đến sau; đóng cửa sổ popup cũng xóa stack để không mở lại thẻ cũ.
- [src/app/toast.rs](src/app/toast.rs): fade/slide ngang 12 logical pixel, entry cấu hình **180 ms**, exit **140 ms**; geometry neo dưới-phải, rộng tối đa 380 logical pixel, chừa tối đa 10 logical pixel mỗi cạnh và cuộn khi nội dung vượt vùng làm việc.
- [src/winutil.rs](src/winutil.rs): đọc `SPI_GETCLIENTAREAANIMATION`; tắt chuyển động khi Windows tắt animation hoặc không đọc được tùy chọn. Tầng UI còn tôn trọng `Theme.motion = 0`.

### Tests

- [src/app/tests.rs](src/app/tests.rs): thêm **8 test Windows UI/offscreen** cho hai thẻ đều có nội dung/nút, footer khi overflow, alpha nền, geometry ở scale khác nhau, xuống dòng thật, Tắt hết/nhận tin mới, transition/reduced motion và đóng cửa sổ sau exit.
- Ngày **2026-12-06**: snapshot popup đã được kiểm tra bằng `cargo test --locked --offline`: **37 test pass** (29 library + 8 Windows UI), cùng `cargo fmt --check` pass trước khi xuất hiện các thay đổi settings độc lập trong working tree. Không coi lần cross-build VM cũ là build của thay đổi này.
- Trước commit, kiểm lại **8/8** bằng `cargo test --locked --offline --bin zrust-notify-cpui` và format trên snapshot chính xác của index trong `target/`, tránh lấy kết quả từ working tree đang được sửa đồng thời. Test offscreen không chứng minh hành vi cửa sổ Windows thực; một test UI exit trở về sớm nếu Windows tắt animation, còn test transition thuần luôn kiểm cả hai chế độ.

### Docs

- [README.md](README.md): thay mô tả chiều cao ước lượng bằng layout đo thật, bổ sung transparency/animation/Tắt hết và phân biệt 37 test hiện tại với 29 test/cross-build lịch sử.
- [SPEC.md](SPEC.md): tạo đặc tả 0.1.0 về kiến trúc, luồng xử lý, schema state, ma trận sửa lỗi và giới hạn kiểm chứng. Khảo sát tracked docs trước thay đổi chỉ có README; không có tài liệu tracked khác cần đồng bộ. Artifacts bị ignore là bằng chứng lịch sử, không cập nhật hoặc đưa vào commit.
- Không đổi phiên bản/dependency, giao thức engine hay schema replay state trong commit popup này.
