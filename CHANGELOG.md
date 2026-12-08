# Changelog

Các thay đổi đáng chú ý được ghi theo [Keep a Changelog](https://keepachangelog.com/en/1.1.0/). Phiên bản package hiện tại là **0.1.1** (GitHub Release đầu tiên, 2026-12-08).

## [0.1.1] — 2026-12-08

### CI/CD + CPUI bump (2026-12-08)

- Thêm GitHub Actions: `ci.yml` (cargo test --release trên windows-latest cho push/PR) và `release.yml` (gắn tag `v*`: kiểm tag khớp version, test, build exe, đóng zip `Zrust.NotifyCpui.exe` + README, tạo GitHub Release). Bản 0.1.1 là GitHub Release đầu tiên của app.
- CPUI rev `d16c826f` → `f6a9c89a` (cpui 0.1.4-dev, upstream DEEIX-AI/cpui HEAD, gồm `Ui::take_key`); Cargo.lock tạo lại tương ứng. CI trên baseline mới: lib 60/0, app Windows 22/0 (run 47969187363).


### Windows CI accessibility assertions (2026-12-08, unreleased)

- Fix four app tests to inspect ordinary CPUI text as `Role::Label` with an exact `value()`, while retaining `label()` assertions for controls. CPUI revision `d16c826f` deliberately uses these separate properties; the failing tests queried control labels for message bodies and errors.
- Preserve full body/error assertions, including multiline API_ERROR 119 text and trailing spaces. No rendering, reply permissions, retry behavior, workflow, dependency or version changes.
- Investigation and verification evidence: `docs/CI-ACCESSIBILITY-20261208.md`; original test and changelog backups use `.bak-20261208-cifix`.

### Issue #1 — ACT + FIELDS (2026-12-08 work batch, unreleased)

- ACT: preserve original message/client IDs and trustworthy text quote metadata; add reaction and quoted-reply actions with sending/success/error UI, operation-specific idempotency and explicit uncertain-operation retry. Missing quote IDs/metadata never silently degrade to plain send. The verified `data.response.msgId == "0"` means nondelivery, retains the draft and does not auto-retry; other opaque successful envelopes do not prove delivery.
- FIELDS: request `provide=interaction` without changing subscription filters, replay namespace or Last-Event-ID. Consume connection-local `bus.provide` before envelope validation without acknowledging it; reset grant on reconnect. Only granted envelope-level `extra.interaction.can_reply=false` hides reply editor/Send/quote entry on popup and effective main-window target. Missing/malformed advisory defaults to unknown/open; reactions remain available. No group-role/update_setting/119 cache is maintained by the app.
- Correct error handling: structured `SEND_PREFLIGHT` (group_locked/not_member) and `SEND_BLOCKED` retain the node's exact nonblank `message`. Source inspection establishes normal 119 wrapper as HTTP 502 / API_ERROR / message beginning literal `119 `; compatibility code `119` is supported. These failures retain draft/quote/key, expose an explicit unchanged-operation retry, and do not automatically resend. Exact error text remains visible independently of lifecycle guidance. Unknown/malformed errors retain safe generic fallback; substring-only 119 detection is not used.
- Root cause: old HTTP error parsing discarded `message`/`reason`, replaced policy refusals with generic English and treated API_ERROR 119 as transient 5xx. Ordinary sends could therefore retry a definite rejection. Shared structured parsing now serves both non-2xx and `ok:false` envelopes. Existing ordinary network/timeout retry policy remains unchanged; its tension with ACT-GUIDE's stricter uncertain-send advice is explicitly not resolved by this batch.
- Verification at worker publication: Linux `cargo test --offline` **60 passed, 0 failed** (36 engine + 24 card); installed Windows GNU `cargo check --offline --target x86_64-pc-windows-gnu --tests` passes. Windows-gated app test definitions are compilation coverage only, not execution. ACT baseline tests retained. Backups preserve original files using `.bak-20261208-issue1`; package version/config/dependencies unchanged.
- Limitations: full merged GitHub issue #1 could not be retrieved (gh unauthenticated, anonymous API 404); exact issue-table parity remains NOT_VERIFIED. Synthetic fixtures are not live Zalo evidence. Native Windows runtime/rendering and real node/Zalo E2E remain NOT_VERIFIED. Independent monitor acceptance is separate from worker execution and only the owner declares the whole job complete.
- Durable investigation, concurrency incident/recovery and raw verification records: `/home/hatch/workspace/distributed-harness/jobs/notify-cpui-issue1/results/FIELDS-engine-investigation.md`, `FIELDS-ui-investigation.md`, `FIELDS-engine-fix.md`, `FIELDS-ui-fix.md`, `FIELDS-ui-fix-concurrent-writer.md`, `FIELDS-ui-fix-verification.json`, and `FIELDS-WORKER.result.md`. Concurrent stale contract edits were normalized to the agreed `Interaction { can_reply: Option<bool>, reason: String, basis: String }` / `Message::can_reply()` interface; final integration was rerun rather than trusting intermediate green output.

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
