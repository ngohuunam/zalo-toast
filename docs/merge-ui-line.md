# Merge UI line — 0.1.2 (2026-12-08)

## Nguồn và phạm vi

- Main snapshot: `a1551bb005de838fa8d1e0e3ff85d42231a424fe`.
- UI snapshot: `1d145e79f220`; merge-base: `b8bc684315111f7316ba72a3d911fe1a8729f47e`.
- Snapshots đóng băng tại job `zalo-toast-merge-ui/snapshots/{base,ours,theirs}`; SETUP dựng lịch sử Git tổng hợp, không phải clone đầy đủ lịch sử upstream.
- Atom DOCS chỉ sửa README, CHANGELOG, Cargo.toml/Cargo.lock và tài liệu này; source thuộc atom khác. Không push/tag/release, không đọc credential hay truy cập cây gốc bị cấm.

## Quyết định documentation

README giữ bố cục main (giới thiệu, tính năng, thông số, backend, cài đặt/cách dùng, kiến trúc, build, changelog và giới hạn), đưa các tính năng UI vào đúng mục thay vì chép nguyên nhật ký test dài của nhánh UI.

Các điểm lệch đã xử lý trong README:

1. Cửa sổ chính không còn danh sách 12 tin gần nhất của main, nhưng cây merge giữ trả lời inline/trích dẫn từ Issue #1 cùng form/settings/status. Popup vẫn có reply/react/quote. Mô tả DOCS ban đầu nói bỏ cả reply inline là sai; FINISH-FIX đã đồng bộ README theo source và contract test hiện có.
2. Main nói token chỉ RAM và phải nhập mỗi lần: UI có lưu/nạp `.env` tùy chọn. Token chỉ ghi khi Lưu, file plaintext cạnh executable; startup đủ node/token tự kết nối ẩn, không phải chỉ tự điền form.
3. Main mô tả auto-update 0.1.2 và `src/update.rs`: brief quy định không thuộc release này. README/entry mới ghi 0.1.2 là merge UI, auto-update dời 0.1.3, không tuyên bố đã triển khai.
4. Main gọi executable `ZaloToast.exe`: script build hiện đóng/deploy `Zrust.NotifyCpui.exe`; README dùng tên có evidence từ `scripts/build.ps1`, Cargo binary vẫn là `zrust-notify-cpui.exe`.
5. UI README có nhiều lớp footer contract: TOAST-017 bỏ slot là lịch sử, revision sau giữ slot footer alpha0 kể cả toast đơn. README mới dùng revision cuối; Tắt hết vẫn chỉ hiện khi hơn một thẻ live.
6. `docs/message-actions-plan.md` và các đoạn trong SPEC/UI docs nói reaction/quote chưa triển khai là kế hoạch trước merge, không phủ định Issue #1 đã triển khai ở main. Atom này không được sửa SPEC hoặc docs kế hoạch; README và entry merge đánh dấu mốc lịch sử, người tích hợp cần đối chiếu contract/tests hiện tại trước dùng các đoạn cũ làm nguồn chuẩn.

CHANGELOG giữ nguyên toàn bộ phần từ heading `[0.1.1]` trở xuống, bao gồm lịch sử hai phía. Entry `[0.1.2] — 2026-12-08` bổ sung phạm vi merge và cảnh báo không suy nghiệm thu source từ docs. Các câu “chưa triển khai”/version cũ trong lịch sử được giữ đúng thời điểm, không sửa lại quá khứ.

## Số liệu và mức chứng cứ

- Executable/zip/idle RAM/CPU/82 tests của v0.1.1 giữ nguyên từ README main và dán nhãn lịch sử; atom không đo lại hay độc lập xác nhận Windows CI cũ.
- Số đo bổ sung chỉ lấy từ `docs/resource-monitor.md`: 2026-12-06, PowerShell 5.1, bốn logical CPU, ba mẫu CPU 0,00%, Working Set 29,30–29,31 MiB, Window_s 1,031–1,292. Snapshot idle của app đang chạy, không chứng minh binary khớp source mới hoặc hiệu năng workload.
- 6 scoped script checks độc lập Rust suite. Các số test trong toast-layout/CHANGELOG là lịch sử từng lần, không cộng lại thành tổng test merge.
- 5 thẻ, preview 3 dòng/~5 tin, cap lịch sử min(240 logical px, 30% work-area), 7/2 giây, opacity 10%/50% và animation 180/140 ms là giới hạn/hằng số thiết kế được nhánh UI ghi, không phải benchmark độ trễ native.
- GUI/compositor, tray balloon, IME, mixed-DPI, live node/Zalo và metadata mention cần nghiệm thu riêng; source tích hợp còn đang được các atom khác xử lý lúc atom DOCS làm việc.

## Version và Cargo offline

- Package `0.1.1` → `0.1.2`; CPUI giữ đúng `ba175f0fcb75f94c045a3ac5a3b1d82173d5220f`, feature UI `Win32_UI_HiDpi` giữ lại.
- Toolchain dùng `RUSTUP_HOME=/home/hatch/workspace/tools/rustup`, `CARGO_HOME=/home/hatch/workspace/tools/cargo`, PATH có Cargo bin.
- `cargo metadata --offline --format-version 1 --no-deps` thành công nhưng không tự ghi lại lockfile; không dùng nó làm bằng chứng lock đã đồng bộ.
- `cargo metadata --offline --format-version 1` ghi lại package root trong lockfile thành 0.1.2, sau đó fail vì cache thiếu `accesskit_ios v0.2.2`. Đây là yêu cầu dependency cho mọi platform, không phải lỗi source hoặc test merge. Không tải mạng/đổi dependency để che lỗi.
- Kiểm lại thành công: `cargo metadata --offline --locked --filter-platform x86_64-unknown-linux-gnu --format-version 1` exit 0. Diff lockfile chỉ thay một dòng version package root; không nâng CPUI/dependency. Lệnh metadata không compile source đang conflict và không phải test/build.

## Kiểm tra tài liệu thực hiện trong atom DOCS

- Parse TOML xác nhận manifest và package root trong lockfile cùng 0.1.2; CPUI pin không đổi. Diff lockfile đúng một dòng version root.
- README không còn conflict markers; CHANGELOG có đúng một heading 0.1.2. So sánh byte với CHANGELOG trong index merge xác nhận toàn bộ lịch sử từ `[0.1.1]` trở xuống không đổi.
- `git diff --check` cho các file thuộc atom exit 0.
- Lần parse lockfile đầu của harness thất bại vì helper read_file mặc định chỉ trả 2000 dòng; đọc tiếp từ dòng 2001 rồi parse thành công. Không sửa lockfile để chữa lỗi đọc của harness. Bài học: metadata offline toàn platform có thể đòi crate target khác; dùng `--filter-platform` để kiểm resolution target cần thiết mà không compile source đang merge.

## Bàn giao

Atom tích hợp chịu trách nhiệm resolve code/tests, chạy suite offline + Windows GNU check và CI theo brief. Không lấy metadata/docs checks làm thay nghiệm thu đó. Các file còn unmerged trong source là công việc song song, không được atom DOCS tự checkout/stage/commit. README đã bỏ conflict markers nhưng parent cần đưa vào index khi chốt merge.

## FINISH-FIX — audit A1/A2 và CI branch trigger

- A1: `card_ui` từng đọc `card.reply_accepted`, nhưng `Card` không có field đó; `reply_accepted` là method riêng của `Manager`. Không thêm boolean/guard suy đoán vào model để che lỗi API.
- Lifecycle thực: production tạo `Manager::with_actions` và bật deferred completion. Callback ACT thành công giữ `Sending` + `completion_pending`; UI lưu editor bằng `set_draft` trước `resolve_completion`. Manager chuyển sang `Succeeded`, giữ thẻ/history/reactions và chỉ clear draft khi `draft_revision == attempted_revision`. Sửa đi rồi về vẫn tăng revision và giữ nháp. Legacy constructor vẫn có quy tắc remove/retain riêng; FINISH-FIX không đổi cards.rs.
- Sửa tại cuối `card_ui`: sau persist/resolve và thao tác send, đọc snapshot manager hiện hành; chỉ khi thẻ đó `Succeeded` và draft đã rỗng mới clear editor. Không clear đầu frame theo snapshot cũ, tránh xóa buffer chưa persist hoặc nạp lại nháp đã gửi vào manager ở frame sau. Demo hoàn tất đồng bộ trong `send` cũng được reconcile ở cùng điểm. Không đổi `set_draft`/revision hay behavior legacy.
- A2: README và mục quyết định documentation ở trên ghi đúng inline reply/quote được giữ; history 12 tin mới là phần bị bỏ.
- Preflight phát hiện CI chỉ lọc push `[main, "feat/**"]`, vì vậy push `merge/ui-line` không tự chạy CI. Thêm **đúng** `"merge/ui-line"` vào danh sách push branches, không mở wildcard merge, không thêm dispatch, không đổi PR/Windows job hay workflow release. Đây là trigger cho kiểm thử branch tích hợp, không phải merge main/tag/release.
- Phạm vi leaf chỉ sửa source/docs/workflow; không stage/commit/push, không chạy test/build hoặc truy cập cây `/home/hatch/workspace/zrust-notify-cpui`. CPUI pin giữ nguyên `ba175f0fcb75f94c045a3ac5a3b1d82173d5220f`. Nghiệm thu runtime, scoped tests (đặc biệt ACT deferred với buffer UI thật), Windows check và CI còn thuộc leaf được phép tiếp theo.

## FINISH-REGRESSION — production ACT deferred state-machine coverage

- Added three focused regressions in `src/cards/tests.rs`, all using `Manager::with_actions(Some(reply), Some(react))` plus `set_defer_completion(true)` and actual asynchronous reply/reaction callbacks. No production source changed.
- Confirmed callback acknowledgement alone leaves `Sending`, `completion_pending`, draft and idempotency key intact; another send stays blocked. `set_draft` persists the same-frame editor text without resolving completion. Only explicit `resolve_completion` transitions to `Succeeded` and clears the reply key.
- An unchanged revision (including a repeated `set_draft` with identical text) clears the sent draft. A newer draft survives; an edit away and back to identical sent text also survives because its revision differs. Repeated resolution after success cannot erase a subsequent draft.
- Each case retains the card, all three grouped messages in receive order (including an arrival while completion is pending), latest message provenance and prior successful reaction state/icon/error/key. The actual reply callback receives the pre-arrival latest message, sent text and pending idempotency key once.
- Executed only the three new exact tests via `cargo test --offline --lib -- <three exact names> --exact --test-threads=1`: **3 passed, 0 failed, 81 filtered out**, test execution 0.07s; entire bounded Cargo subprocess 4.157s, timeout 180s. Toolchain paths remain those above. Evidence: job `zalo-toast-merge-ui/logs/finish-regression-targeted.log`, `finish-regression-summary.json`, reproducible `finish_regression_bounded.py`.
- Created local branch `merge/ui-line` from frozen merge `e913ce482e7cb26eaff426e94151469b4f3b934b` before the regression commit. No remote, main/tag/release, dependency or CPUI checkout modifications.
- This closes the missing **pure Manager production-constructor/deferred combination** coverage, not actual Windows UI rendering/editor-buffer execution, Issue #1 form runtime acceptance, Windows execution or exact-head remote CI. Those remain separate verification gates; this leaf ran no full suite or Windows build.

## FINISH-CI1-FIX — retained ACT demo and picker API integration

- Frozen CI1 investigation: remote head `f03b1599b73b3584c5d2759b3f3c8544a26a6215`, run `48006390739`, failed two Windows app assertions. Expanded demo used the production `with_actions` manager, which intentionally retains cards/history on success; the UI-line test still expected legacy removal/editor-key deletion. Production reply lifecycle is unchanged. Updated the test to require one retained card with the same id, identical shared history/message count/text, Succeeded, empty draft/key/error, retained empty editor, preserved expansion/popup-open state, and no open/focus/close/hide/quit frame requests on either press or release. `completion_pending` is private to cards; successful lifecycle is asserted through public status, not a new test-only accessor. Existing deferred Manager tests stay unchanged.
- Actual pinned CPUI API was read before editing: `file_dialog_result` filters out Cancelled and Unavailable, so the old cancellation status branch was unreachable on real native Windows cancellation too. `file_dialog_outcome` distinguishes them. Production now loads only `Chosen([path])`, preserves cancellation feedback for Cancelled/unexpected selection count, reports Unavailable with a localized credential-free message, and leaves form/status unchanged on no event or a future non-exhaustive variant. No dependency/pin or settings persistence/reconnect behavior changes.
- Kept the original cancellation assertion, added a prior-status/no-event assertion, explicit Unavailable input regression (form/env path/session/connection/epoch preserved and current token absent from status), and rejected multiple selection. Existing missing/directory/malformed/invalid-UTF8/valid-load/save-path/secret-free assertions remain intact.
- Executed actual Windows GNU `cargo check --offline --target x86_64-pc-windows-gnu --tests` with the job toolchain and a 180-second process bound: final exit 0; log `jobs/zalo-toast-merge-ui/logs/finish-ci1-fix-windows-check-pass.log`. Two intermediate compile failures exposed `load_settings_from` returning bool (discard it in a block) and CPUI's non-exhaustive enum (explicit future-variant fallback); both corrected before the passing check. Intermediate logs retained as `finish-ci1-fix-windows-check.log` and `finish-ci1-fix-windows-check-final.log`. `git diff --check` passed. No full suite or Windows runtime execution; the Windows-gated tests are compiled, not run. Exact-head CI remains a separate publication gate.
- Local-only fix atom: no push/main/tag/release, no external writes, no delegation, no access/modification of `/home/hatch/workspace/zrust-notify-cpui`. CPUI remains `ba175f0fcb75f94c045a3ac5a3b1d82173d5220f`. Exact patch and local commit SHA are published in the atom result.
