# Changelog

Các thay đổi đáng chú ý được ghi theo [Keep a Changelog](https://keepachangelog.com/en/1.1.0/). Phiên bản package hiện tại là **0.1.49** theo Cargo.toml. Các mục 0.1.14–0.1.23 được backfill ngày 2026-12-13 từ tag/commit release thật và diff giữa các tag (trước đó CHANGELOG bị bỏ quên từ 0.1.13 — lỗi quy trình, đã thêm luật chặn release thiếu CHANGELOG). Các kết quả kiểm thử/build bên dưới thuộc đúng đợt lịch sử được ghi, không phải nghiệm thu mới của cây merge.

## [Unreleased]

## [0.1.49] — 2026-12-29

### Sửa nhãn cuộc gọi lọt chuỗi nội bộ `sendBubbleMessage` (v0.1.49)

- **Gốc rễ:** `media_label` (`src/engine/sse.rs`) trả `content.title` raw trước fallback; payload `chat.recommended` mang `title=sendBubbleMessage`, `action=recommened.calltime|recommened.misscall`, `description`, `params` nên thẻ Toast, cửa sổ chat live/seed và preview Danh bạ hiện chuỗi nội bộ; record cũ ở `/v1/history` (text/quote) và node Danh bạ cũng còn raw.
- **Sửa:** thêm nhánh `chat.recommended` trước raw-title: calltime + duration >0 → `Cuộc gọi · {d} giây` (1..59), ≥60 → `Cuộc gọi · {m} phút {ss:02} giây`; thiếu/0/lỗi → `Cuộc gọi` (nhãn cơ sở từ `description`, không dùng title); misscall → `Cuộc gọi nhỡ`; action lạ → `Cuộc gọi`. Helper dùng chung `guard_legacy_call_text` thay khớp chính xác `sendBubbleMessage` → `Cuộc gọi` (không đổi chuỗi con) ở SSE, history text/quote, contacts node `last_message.text`/legacy `last_text`; giữ nguyên record zrust mới và title `share.file`/`chat.ecard`. Không sửa zrust, không đổi schema/layout/token/version.
- **Kiểm chứng:** test đỏ trước sửa (`results/cl2b-red.log`, 3 test EXIT=101 đúng assert raw) → xanh đích (`results/cl2b-green.log`, 7/7 test chọn lọc EXIT=0). Text-only, không thêm icon (mockup cl1; glyph ☎ thiếu font bundled). Render thật cl3b 4 trạng thái (duration 15 giây/không duration/misscall/record cũ) owner duyệt 2026-12-29 06:26+07; full `toast_headless` 262 pass/4 fail pre-existing/5 ignored, 0 regression mới. **NOT_VERIFIED:** GUI Windows thật + cuộc gọi thật.

## [0.1.48] — 2026-12-26

### Không fade khi composer mở/đang nhập, chờ 7 giây sau khi đóng (v0.1.48)

- **Gốc rễ:** `Toast::interact` chỉ nhận `hovered`; composer mở, editor focus, đang gõ và draft không được truyền vào đường tương tác (`src/app/toast.rs:697-703`, call site `src/app.rs:5899`), nên hết deadline là cả thẻ + composer mờ 10%/50% dù draft còn giữ width.
- **Sửa tối thiểu:** truyền `composer_engaged = composer_open || editor_focused || typing` vào `Toast::interact(hovered, composer_engaged, now)`; engaged ⇒ `dim_at=None` (không mờ/không shrink); rời composer/focus/typing arm `now+7 giây` một lần; rời hover thuần vẫn giữ `now+2 giây` như cũ. Không đổi layout/màu/token/opacity 10%–50%/fade 180ms, không đổi `width_dim`. Draft còn một mình sau khi đóng composer vẫn fade sau 7 giây.
- **Test:** `headless_reply_composer_open_typing_never_fades` (`src/app/headless_tests.rs`) đỏ đúng assert trước sửa (`open composer must cancel the fade deadline`, EXIT=101) và xanh sau sửa: composer mở/đang gõ giữ alpha 255, đóng arm ~7s rồi fade alpha ~25, hover restore 255; các test `idle_popup_paints_separate_surface_and_text_opacity_and_hover_restores_it` và `headless_composer_enter_sends_demo_and_clears_draft` vẫn xanh. Render fc3 4 trạng thái alpha 255/255/26/26 owner duyệt 2026-12-26 10:12+07; GUI Windows thật NOT_VERIFIED.

## [0.1.47] — 2026-12-23

### Hiển thị host + version zrust trong Kết nối (v0.1.47)

- Reconnecting/stream-silent dùng chấm amber `#f5c46b` thay xám; nhãn trạng thái giữ nguyên. Contrast token amber/card `#1f1f23` là 10.16:1 theo WCAG sRGB.
- Host dài được đo bằng font CPUI hiện hành và ellipsis theo toàn bộ bề rộng dòng metadata còn lại sau chấm/khoảng cách; chỉ host bị rút, suffix version/trạng thái được giữ nguyên; tooltip vẫn đủ chuỗi host đã lọc.
- Version nguồn, invalidation phiên, không thêm request, test CPUI/Windows GUI giới hạn tiếp tục như mục thv2. Render board results/thv3-render-board-2400.png owner duyệt 2026-12-23 11:47+07; GUI Windows thật NOT_VERIFIED.

- Thêm một dòng metadata chỉ đọc dưới trạng thái kết nối trong form CPUI: host:port lấy từ địa chỉ node đang cấu hình (ẩn scheme, userinfo, path, query/fragment; giữ IPv6 có ngoặc) và version lấy từ trường chuỗi `data.node.version` của phản hồi manifest `GET /v1/bus/status` vốn đã poll định kỳ; không phát request mới và không lẫn với version Zalo Toast.
- Đổi địa chỉ cấu hình làm mất metadata phiên/version cũ; reply chỉ nhận khi trùng epoch hiện tại. Khi mất nối/đang nối lại ẩn version cũ; host cũ trả lời thành công nhưng thiếu version hiện “host cũ, chưa báo version”, không chặn kết nối. Host dài được rút gọn một dòng, giữ hậu tố trạng thái/version; tooltip dùng host an toàn đầy đủ. GUI Windows thật, DPI và hover/focus native NOT_VERIFIED.

## [0.1.46] — 2026-12-22

### Sửa lọc tự bật sau update — mặc định TẮT + chọn hội thoại tường minh (v0.1.46)

- **Gốc rễ:** `.env` legacy `ZRUST_NOTIFY_TOAST_FILTER` bị "vũ trang" (`from_legacy` giữ `enabled=true`/promote `@pin:`) và click dòng Danh bạ (`select_contact`) gọi `ToastFilter::for_contact` (`enabled=true`) rồi ghi `.env`; update chỉ đổi `.exe` nên state cũ sống lại mỗi lần mở.
- **Sửa tối thiểu:** giữ `FILTER_SCHEMA_VERSION = 2` + migration disarm an toàn; click thân dòng vẫn no-op với filter. Thêm nút CPUI riêng **Lọc hội thoại** trên mỗi dòng gần đây (`src/contacts_cpui.rs`) → `Action::SelectForFilter` → `AppMsg::ContactFilterSelected` → `select_contact_filter` (`src/app.rs`) gọi `Contact::filter()` / `ToastFilter::for_contact`, tick exact-selector, hiện chip + Xoá và persist ngay; checkbox thủ công vẫn giữ đường persist. Nút Xoá xoá cả `.env` filter và `toast-filters.json` qua `ImagePrefs::clear`.
- **UI/test:** test CPUI thật press/release xác nhận thân dòng phát `Select`, affordance riêng phát `SelectForFilter`; app test theo đường chọn riêng persist + restart. Test suite/verification của w2 và các kiểm tra w3 nằm trong `results/tfd-w3-test.log`; 4 fail `toast_headless` tái hiện trên pristine HEAD 72e2333 (xem `results/tfd-w2-baseline.log`) và không tính regression. Render thật `results/tfd-render-2400.png` (2400px, cập nhật từ CPUI) owner duyệt 2026-12-22 11:25+07; patch regenerated trong results. **GUI Windows thật: NOT_VERIFIED**.

## [0.1.45] — 2026-12-21

### Sửa 4 lỗi chatwindow theo gốc rễ w1/w2 (v0.1.45)

- **Tải ảnh/file trong nhóm khóa:** giữ nguyên handler click+href đã xanh; chip tải (`src/chatwindow_cpui.rs`) có hover `#214B44`, press `#28685D`, focus ring teal, disabled `#1F2023/#9AA2AB` khi thiếu liên kết, loading `Đang tải…` khóa click lặp (host map `FileDownloadState` → `ChatVm::with_media_downloads` + repaint 100ms), lỗi `Thử lại`; icon tải vector (mũi tên xuống khay) thay glyph `⬇`.
- **Hover/focus/press toàn bộ nút cửa sổ chat:** canvas chat gọi `.track_pointer()` để CPUI xin frame khi con trỏ đi giữa các hit rect; Tab/Shift+Tab đi vòng qua các nút theo thứ tự thị giác + Enter/Space kích hoạt; focus ring teal 2px cho header/menu delete/confirm/retry/retry-send/cancel-quote/Gửi/chip; press state cho menu delete/confirm/retry/cancel/send; không đổi geometry/hit rect.
- **Icon Thu về toast:** thay glyph `⌄` (`src/chatwindow_cpui.rs`) bằng vector chevron + khay toast viewBox 24×24, nét 1.75px round cap/join, căn giữa quang học (bbox nét 1x 8×6 tại tâm ~(491.5,31.5) trong cell 24 tại (480,20)), giữ hit rect 132×32 và label x+26.
- **Trạng thái kết nối trung thực:** `NotifyApp::status_live_connected()` và `chat_ui_at` đọc `ConnectionTracker::stream_link()` structured thay vì `self.status` dùng chung; `AppMsg::StatusLine` (tải file/phím tắt) không còn đè link; reconnect về `STATUS_CONNECTED` cập nhật cửa sổ đang mở; không tạo SSE/client_id thứ hai. Test đỏ w1/w2 → xanh; w1 hover test sửa lỗi chỉ số pixel (`*4` trên `Vec<u32>`) không nới assertion.
- **Kiểm chứng/render/docs:** `results/tdh-w3-test.log` ghi 7 lệnh, 47/47 test đạt (mỗi lệnh EXIT=0); render thật `results/tdh-render-2400.png` (production `ChatWindowView::ui`, 2400×1380: đã nối + mất nối, button default/hover/focus/press/disabled, chip states, icon phóng 5×); owner duyệt render 2026-12-21 17:04+07; **GUI Windows thật: NOT_VERIFIED**.

## [0.1.44] — 2026-12-21

### Sửa chấm tray kẹt vàng + tooltip chứa trạng thái và version (v0.1.44)

- **Chấm tray theo 4 trạng thái thật:** `ConnectionTracker::apply_status`/`resolve` (`src/conn_status.rs`) không còn biến cảnh báo không chặn/degraded thành vàng khi luồng đang live — `STATUS_CONNECTED` (kể cả có tiền tố cảnh báo) + health không down → XANH `ConnState::Connected`; VÀNG = đang nối/reconnecting/luồng im lặng/health down/login chờ; ĐỎ = failed/needs_login/lỗi login; XÁM = tắt/ngắt sạch. `degraded` giữ làm cờ thông tin cho banner/Chi tiết, không quyết định màu tray. Icon và tooltip vẫn cập nhật runtime ở mỗi lần state đổi qua `DesktopTray::set_connection_state` → `Tray::set_icon` + `Tray::set_tooltip`.
- **Tooltip có chữ trạng thái + version:** `conn_status::tray_tooltip` và `tray::merged_tooltip` trả `Zalo Toast v… · <nhãn>` (Đã nối/Đang nối/Mất nối/Tắt), không chỉ màu/version.
- **Test:** 5 test đỏ của ttd-w1 chuyển xanh (`conn_status::tests::{tray_state_mapping_and_tooltip_follow_current_connection, tray_state_mapping_reaches_green_without_warning_and_red_after_failure, live_connected_with_nonblocking_warning_stays_green}`, `tray::tests::{tray_connection_icon_matches_each_conn_state, tray_tooltip_shows_state_words_and_version_for_every_state}`), thêm test chuyển trạng thái xám→vàng→xanh→vàng→xanh→đỏ→xám; toàn bộ lib 361/361, bin 18/18, các suite tích hợp xanh (4 test toast_headless fail sẵn ở baseline HEAD Linux không liên quan tray). Render thật `results/ttd-render-2400.png` (2400×760) từ code icon production + nhãn + tooltip; owner duyệt render ngày 2026-12-21 14:01+07; **GUI Windows thật: NOT_VERIFIED**.
- **Docs:** SPEC.md (mapping tray 4 trạng thái + tooltip) và README.md cập nhật.

## [0.1.43] — 2026-12-21

### Sửa vòng đời SSE — đóng/update FIN, client_id/generation và reader không chặn UI (v0.1.43)

- **Đóng/update chủ động ngắt SSE:** `NotifyApp::shutdown_session` (`src/app.rs`) được gọi trên mọi đường thoát (đóng cửa sổ khi không tray, Thoát tray, update/restart, ngắt thủ công, đổi account/node). `Session::close` (`src/engine/mod.rs`) đặt cờ intentional-close một lần, hủy reader, `shutdown(Shutdown::Both)` mọi socket để node thấy FIN ngay, idempotent khi gọi lặp; app chờ reader tối đa 2 giây. Sau đóng chủ động watchdog/backoff bị chặn nên không reconnect; callback mang epoch cũ bị bỏ nên reader cũ không ghi trạng thái/UI. Test thật bằng TCP server: `intentional_close_and_update_send_fin_within_two_seconds_and_never_reconnect` (`src/app/tests.rs`) xác nhận FIN ≤2s, không reconnect, đóng hai lần không panic/treo, đường update/restart cũng đóng trước khi quit.
- **Định danh client bền theo máy+account:** `settings::client_id_for` (`src/settings.rs`) lưu seed 256-bit không chứa secret tại `.toast-client-id` cạnh `.env` (bền qua restart/update) và sinh `client_id = toast-<sha256(seed + account)>`; `Session::receive` gửi header `X-Client-Id` trên mọi subscribe `GET /v1/events` cùng `Authorization`, `account`, `Last-Event-ID` hiện có. Trước khi mở stream mới app đóng stream cũ trước và tăng epoch/generation; chỉ generation hiện hành ghi UI/status. Test `client_id_is_persistent_per_machine_account_and_old_stream_closes_before_new_generation` xác nhận id bền qua restart giả lập, khác account khác id, stream cũ nhận FIN trước khi stream mới mở, epoch cũ bị bỏ. Phía node (zrust) nhận cùng `X-Client-Id` + `account` sẽ thay subscriber cũ; khác id/account không bị đóng. Single-instance hiện có (`com.deeix.zalo-toast`) chặn instance thứ hai mở stream.
- **Reader không chặn vô hạn theo UI ACK (giữ từ w2b):** hàng đợi arrival giới hạn 64 + ACK timeout 2 giây; tràn/timeout đếm và log, frame không commit cursor, vào reconnect backoff hiện có; test UI-stall đỏ→xanh `ui_ack_stall_does_not_block_reader_reconnect_after_socket_close` và `ui_arrival_queue_overflow_is_bounded_and_counted`.
- **Phân biệt trạng thái luồng trên cửa sổ chat (tsw-w3c):** `conn_status::StreamLink` + `ConnectionTracker::stream_link()` map đúng chuỗi engine hiện có: `STATUS_CONNECTED` (kể cả degraded prefix) → `đã nối`, `STATUS_STREAM_SILENT` → `im lặng`, `STATUS_RECONNECTING` → `nối lại`, còn lại `mất nối`; `ChatVm` thêm trường `link` (builder `with_link_state`) và `NotifyApp::chat_ui_at` (`src/app.rs`) truyền trạng thái từ `status_live_connected()`/engine status. Header hiển thị nhãn chữ rõ (không chỉ chấm màu) và banner vàng hiện có đổi câu theo trạng thái (`Luồng im lặng — chưa có dữ liệu từ node…` vs `Đang kết nối lại node — thử lại theo backoff…`); giữ nguyên layout/kích thước (header 64, banner 36, giữa im lặng/đang nối lại thân danh sách 0 px khác, không reflow). Test `chatwindow::tests::tsw_w3c_chat_vm_distinguishes_connected_silent_reconnecting` + pixel test `b2_render_proof` (đỏ trước khi painter dùng `vm.link`, xanh sau; 3 tile khác pixel bên trong UI), render headless `results/tsw-render-2400-v2.png`.
- **Docs:** SPEC thêm mục “Vòng đời SSE, đóng chủ động và định danh client” + trạng thái cửa sổ chat; README cập nhật bảng Kết nối + mục vòng đời/định danh. Không đổi layout. Render `results/tsw-render-2400-v2.png` owner duyệt 2026-12-21 11:27+07. **GUI Windows thật (đóng/update thật) và node thay thế stream: NOT_VERIFIED** — kiểm bằng fake TCP server phía client; phần thay thế subscriber phía node thuộc job zrust.

## [0.1.42] — 2026-12-21

### Sửa 3 lỗi chatwindow & bộ lọc (v0.1.42)

- **Composer nhận click/focus/gõ:** thêm hit-test `Hit::FocusComposer` cho ô nhập + state `composer_focused` (blur khi click ngoài/Esc); chỉ nhận text/Backspace/Enter khi focus; viền focus teal 2px đạt contrast ≥3:1 trên nền tối (giữ nguyên layout/token mockup).
- **Seed RAM vào cửa sổ chat:** tin toast luôn vào `ChatHistory` + `chat_last_msg` trước nhánh cửa sổ; mở cửa sổ seed ngay tin RAM của hội thoại (`ChatHistory::seed_ram`, khử trùng theo `msg_id`/`cli_msg_id`) trước khi fetch bù `/v1/history`. Fetch lỗi/rỗng giữ nguyên tin seed, lỗi hiện dải lỗi + Thử lại, đang tải có tin hiện pill `Đang tải lịch sử…`, `Chưa có tin nhắn` chỉ khi thật sự rỗng.
- **Xoá bộ lọc xoá hẳn trạng thái đã lưu:** `clear_selected` tắt `enabled` + xoá selector/account/conversation/keyword; nút `Xoá` gọi `set_filter` + `save_toast_preferences` ngay trong frame thao tác; restart nạp `.env` không tự bật lọc, chỉ bật khi owner chọn hội thoại.
- **Test/docs:** `tests/tcf_w1_regression.rs` (3/3 xanh, bỏ `#[ignore]`/BLOCKED, thay bằng roundtrip persist/restart executable) + `tests/tcf_w2_regression.rs` (composer focus/type, RAM seed khi history lỗi/rỗng, filter clear qua restart) + unit test `chat_history::seed_ram_survives_history_error_and_empty_page`; render thật `results/tcf-render-2400.png`. **GUI Windows thật: NOT_VERIFIED.** Render `results/tcf-render-2400.png` owner duyệt 2026-12-21 10:13+07.

## [0.1.41] — 2026-12-20

### Chatwindow — nút phóng toast, cửa sổ chat đầy đủ và lưu local opt-in (v0.1.41)

- **Nút phóng trên thẻ toast (SPEC §1):** nút ghost 22×22, icon vector expand 16×16 trong `src/chatwindow_cpui.rs` (`draw_expand_button`/`draw_expand_icon`), đặt giữa ghim và × cạnh các nút hiện có, tooltip `"Mở cửa sổ chat"`, hover/pressed/focus overlay, mờ theo thẻ faded (alpha 0.42), không giãn thẻ/không wrap header; click thẻ vẫn = đọc, reply/react giữ nguyên; nút phóng là đường riêng (`AppMsg::ChatExpand`).
- **Sửa tràn header thẻ hẹp (fix-b):** ở bề rộng hẹp (< `NARROW_IMAGE_WIDTH` 240 px, thẻ 190 px) header ẩn nhãn đếm/giờ để nút phóng mới không đẩy × tràn mép phải; bề rộng thường (380 px) giữ nguyên bố cục đã duyệt (ghim → phóng → ×); cập nhật test `img_c_two_message_long_title_header` (kỳ vọng cũ 4 → 5 rect, thứ tự ghim → phóng → ×) và hồi quy `toggleui_k_compact_images_keep_sender_and_cue_on_one_line` (pin/expand/× trong mép, không chồng).
- **Cửa sổ chat CPUI riêng 720×860 (SPEC §2):** `ChatWindowView` (`src/chatwindow_cpui.rs`) + cửa sổ `chat-…` resize được (`min_size` 480×520, không `skip_taskbar`, tiêu đề = tên hội thoại), nhớ vị trí/kích thước theo monitor (`settings::ZRUST_NOTIFY_CHAT_POSITIONS`, clamp work area); header avatar+tên, chấm nối (`đã nối`/`mất nối`), icon khóa khi `can_reply=false`, nút menu `⋮`, `Lưu local: BẬT/TẮT`, `Thu về toast`, `✕ Tắt`; mỗi `(account, conv)` tối đa 1 cửa sổ (bấm phóng lại focus cửa sổ cũ), nhiều hội thoại mở song song, hội thoại đang mở cửa sổ thì tin SSE vào thẳng cửa sổ không nhảy toast; Thu về toast (nút/Esc/Alt+F4) giữ RAM + draft, mở lại không tải lại; Tắt hẳn `ChatHistory::remove` xoá RAM.
- **Lịch sử trong RAM (SPEC §2–§3):** thêm `src/chat_history.rs` (`ChatHistory`, `ConversationHistory`, `HistoryMessage`, `Quote`, `HistoryMedia`, `HistoryStatus`, `HistoryError`, `HISTORY_PAGE_LIMIT = 100`) và `Session::fetch_history` gọi `GET /v1/history?account=&thread=<conv_id>&limit=100[&before=ts]` qua `request_json`/token/session hiện có; dedupe `msg_id` (rỗng thì `cli_msg_id`), merge history + SSE giữ quote SSE khi bản history không quote; trạng thái Idle/Loading/Loaded/Error + retry đúng thao tác lỗi; exhausted khi trang < limit hoặc 0 tin mới; một request in-flight/hội thoại (gọi trùng no-op, 0 HTTP), lỗi HTTP/404/500/mạng giữ nguyên RAM đã có, không bịa dữ liệu. Giao diện: mở tải 100 tin ở đuôi, cuộn lên tải thêm 100/lần giữ vị trí scroll, tin SSE mới chèn cuối không nhảy scroll + badge `"tin mới ↓"`, phân cách ngày (`Hôm nay`/`Hôm qua`/`dd/mm/yyyy`, giờ VN), gom tin cùng người gửi (≤5 phút).
- **Composer thật (SPEC §2):** `ComposerState`/`composer_enter`/`composer_push_text`/`composer_backspace` trong `src/chatwindow.rs` — Enter gửi (trim, rỗng không gửi), Shift+Enter xuống dòng, draft sync từ `ChatHistory::snapshot().draft` khi mở lại và mỗi lần gõ phát `Action::DraftChanged` để host `set_draft` (giữ khi thu về toast/mất nối); gửi qua `Session::send_reply` / `send_reply_quoted` / `send_reply_quoted_with_mention` trong thread nền với `cli_msg_id` + `idem` ổn định (`stable_idem`); Sending → Failed viền đỏ, `"Gửi lỗi: … — giữ draft"`, nút Gửi lại cùng idem, không xếp hàng âm thầm.
- **Hover react/reply-quote, quote, ảnh/file, khóa:** hover tin hiện pill [❤ react] [↶ reply-quote]; react mở picker 6 icon ngang phía trên action row, `picker_slots` kẹp cửa sổ, slot rời nhau (không chồng); reply đặt lane `"Đang trả lời <tên>: <trích>"` + [× Hủy]; quote từ SSE vẽ trong bong bóng. Ảnh: placeholder `[Ảnh] bấm xem lớn · ⬇ tải` + chip `⬇ tải`, bấm xem lớn qua `image_viewer`; tệp: `[Tệp] <tên> · ⬇ tải`, tải mọi loại qua `file_dl`; thiếu href báo `"Ảnh/Tệp thiếu liên kết — không tải được"`, không crash. Khóa `can_reply=false`: composer ẩn + dòng `"Hội thoại bị khóa — chỉ xem lịch sử và tải file"` + icon khóa header, vẫn xem lịch sử + tải file. Ngày/giờ/định dạng giữ nguyên như trên; hover/focus/pressed/disabled, contrast ≥4.5:1.
- **Lưu local opt-in — mặc định RAM-only (SPEC §4):** `src/chat_persist.rs` (`ChatStore`, `SaveLocalToggles`, `StoredStats`, `DisableChoice`) + `ZRUST_NOTIFY_CHAT_SAVE_LOCAL` trong `src/settings.rs` (JSON `{"enabled":["account\u001fconv"]}`, nhớ qua restart/update); tooltip `"Lưu dạng văn bản trên máy này — không cloud/telemetry"`. Toggle TẮT: không tạo thư mục/file/cache đĩa nào. Bật: ghi `%APPDATA%\zalo-toast\chat\<account>\<conv_id>.jsonl` ngoài thư mục cài (`ChatStore::default_root`; `ZTOAST_CHAT_DIR` chỉ override test/headless), append tin đã tải + tin mới SSE khử trùng `msg_id`/`cli_msg_id`, append dòng trọn vẹn + `sync_data`; vượt trần **5.000 tin/hội thoại** cắt cũ nhất bằng rewrite atomic (temp cùng thư mục + fsync + rename); dòng dở/cuối hỏng bị bỏ qua khi đọc, lần append sau tự rewrite sửa file; chỉ lưu metadata + `href`/`thumb` (không bytes ảnh/file); quyền user-only (0600 file + 0700 thư mục Unix, `%APPDATA%` per-user Windows). Mở lại khi bật: `ChatHistory::preload` đọc file hiện ngay (offline xem được) rồi `open()` fetch bù khử trùng; Tắt hẳn khi bật giữ file, RAM-only mất RAM. Tắt toggle khi còn dữ liệu hỏi `"Xóa luôn dữ liệu đã lưu? [Xóa] [Giữ lại]"` (`Action::ConfirmDelete(bool)`, `DisableChoice::{Delete,Keep}`); menu `⋮` hiện `"Đã lưu: N tin · X KB/MB"` hoặc `"Chưa có dữ liệu đã lưu"` + nút `"Xóa dữ liệu đã lưu"` (disabled khi 0 tin).
- **Cắt nội dung vào viewport danh sách:** painter không có scissor nên `ChatWindowView` tự cắt bong bóng/tin gửi đi/dòng trạng thái/nút Gửi lại/chip tải vào đúng viewport list (góc bị cắt làm phẳng) và không vẽ picker tràn lên header — sửa lỗi bong bóng cuộn mép trên đè header ở cửa sổ thấp; test pixel `d_long_list_is_clipped_to_viewport_not_over_header`.
- **Kiểm chứng:** `cargo test --offline --lib chatwindow` 16/16, `chat_history::` 6/6, `chat_persist::` 8/8; `cargo check --offline --target x86_64-pc-windows-gnu --all-targets` EXIT=0 (log `results/d-tests.log`); render thật headless `results/chatwindow-render-2400.png` (2400×2600, production painter `ChatWindowView::ui` + `draw_toast_card_preview`/`draw_expand_button`): toast nút phóng 5 trạng thái, cửa sổ 720×860 đầy đủ (header/list/composer, hover react/reply + picker, quote, ảnh/file, link), lưu local BẬT/TẮT + menu, hộp hỏi xóa, loading/rỗng/lỗi/mất nối/khóa; đối chiếu mockup `results/chatwindow-mockup-2400.png`. **GUI Windows thật NOT_VERIFIED**; Windows ACL user-only kế thừa `%APPDATA%` chưa kiểm bằng GUI thật; thumbnail ảnh thật dùng placeholder chữ + chip tải (Painter không có lệnh bitmap). Render `results/chatwindow-render-2400.png` owner duyệt 2026-12-20 17:11+07.

## [0.1.40] — 2026-12-19

### Contacts cache TTL 7 phút (cache-b, 2026-12-19)

- **Danh bạ không tải lại khi thu gọn/mở lại trong 7 phút:** `Directory` (`src/contacts.rs`) thêm `last_success_ms` đặt trong `apply_page` (cả Loaded lẫn Empty, qua `apply_page_at(..., wall_now_ms())`), hằng `CONTACTS_STALE_TTL_MS = 420_000` (7 phút), `is_stale(now, ttl)`, `refreshing()`. Mở lại panel còn tươi (< 7 phút) = **0 fetch**, giữ nguyên list/scroll/query/unread/pin/filter; collapse không xóa gì. Hết TTL → refresh nền qua `start_reload_first_page` (giữ rows, `apply_page` dedupe), dải 38px hiện "Đang làm mới…", lỗi giữ rows + dải "Lỗi làm mới · Thử lại". ISSUE-1: chỉ `start_load` khi 0 rows/chưa từng tải; `loaded_any() && Failed` giữ rows, không blank. Retry tường minh và nút footer "Tải lại" (rect 242,686,40×22, chỉ khi đã loaded, không reflow) luôn fetch bất kể TTL (nút → reload trang đầu giữ rows; `AppMsg::ContactsReloadFirstPage`). SSE `observe` giữ nguyên. Test mới `src/app/contacts_cache_tests.rs` (đếm HTTP thật bằng TcpListener cục bộ + `bind_session`, 6 ca a–f) và cập nhật `contacts_b2a_tests.rs:162-165`. Mockup/spec: `results/cache-b-mockup-spec.md` (contrast MUTED/BG 9.09:1, strip 10.06:1, nút 9.48:1). Render cache-c 2400px owner duyệt 2026-12-19 20:31+07; **GUI Windows thật: NOT_VERIFIED**.

## [0.1.39] — 2026-12-19

### PINEMPTY A — ẩn hẳn khu ĐÃ GHIM khi trống (merge-a, gộp 3 delta, 2026-12-19)

- **Cây gộp 3 delta (merge-a):** gộp bub-b (bubble persist sau kéo) + PAGE-A (fallback danh bạ/footer/dải lỗi) + PINEMPTY A trên base `6424439`; CHANGELOG/SPEC gộp giữ đủ cả hai mục nguồn, không bump version.
- **Khu ĐÃ GHIM trống (owner chọn phương án A, mockup `pin-a-mockup-2400.png` sha `5deae022`):** trong `src/contacts_cpui.rs`, khi `view.pinned` rỗng thì ẩn HẲN section ĐÃ GHIM (không header/chevron/gap, section = 0px) và GẦN ĐÂY dâng ngay dưới search: header Gần đây 264→129, row top 294→169, viewport recent cao 386→511 chạm footer y=680. Khi có ghim: giữ nguyên card 2 cột `154×65` tại y=173 (`take(2)`, bước 164), header 264, recent top 294/viewport 386; không thêm row 1 cột 76px/collapse/persist/skeleton. Dải lỗi page-a vẫn dành riêng: có hàng+lỗi viewport kết thúc 642, dải 646..676, footer 680 (không đè hàng); trạng thái rỗng+lỗi dời theo geometry mới (copy abs 349, nút Thử lại abs 377). Hit-rect/scroll clamp/scrollbar theo `viewport_h` mới và cắt hit-rect theo viewport (sửa nit F2 page-c).
- **Kiểm chứng:** test mới `pin_empty_hides_pinned_section_and_recent_rises_under_search`, `pin_present_keeps_two_column_card_geometry`, `pin_empty_with_error_band_keeps_band_clear_of_rows`; hồi quy `bub_b_` 4/4, `contacts::` 23/23, `engine::tests::fetch_conversations` 2/2, `page_a_render` 6/6, `contacts_b2a_tests` 7/7, `drag_b` 4/4, tất cả EXIT=0; `cargo check --offline --target x86_64-pc-windows-gnu --all-targets` EXIT=0. Log: `results/merge-a-tests.log`, `results/merge-a-check-windows.log`. Render gộp 2400: `results/merge-a-render-2400.png` (2400×1240, 230055 bytes, sha256 `2c024f93e6a68ac5467078ba7130669cea524e0ea563a5641184ed6b802145ac`) 4 khung thật từ `tests/merge_a_render.rs` (pinned rỗng A, có ghim 2 cột, row+lỗi band, loaded 4 row); pixel diff row viewport 169..642 giữa loaded và row+lỗi = 0 px, gap 642..646 nền, band 646..676. **GUI Windows thật: NOT_VERIFIED.**

### PAGE-A — Danh bạ: fallback route cũ, footer trung thực, dải lỗi không đè hàng (2026-12-19)

- **Fallback tự chữa (client chịu node unfit):** `Session::fetch_conversations` (`src/engine/mod.rs`) vẫn gọi route mới `GET /v1/accounts/{account}/conversations?limit=100&cursor=…` trước; khi route này trả HTTP 404/501, client tự gọi route cũ `GET /v1/conversations?account={account}` và map `data.conversations[]` (`conv_id`, `is_group`, `title`→name, `last_text/last_ts`→last_message) qua `NodePage::parse_legacy` (`src/contacts.rs`) về cùng model `NodePage` (`can_reply`/`avatar_url`/`unread_count` = `None`, không bịa; `next_cursor = None` vì route cũ một trang). Trang fallback đi đúng đường `apply_page` (dedupe theo khóa, SSE thắng khi trùng, không toast), SSE `recent` vẫn giữ giới hạn 256. Cả hai route cùng 404/501 → lỗi `404` vẫn nổi lên `EndpointMissing` như cũ. Hồi quy node 18/12 thiếu route mới: node 127.0.0.1:8790 trả 404 cho route mới, route cũ trả 200 `data.conversations` 1156 dòng — việc khôi phục endpoint trên node không thuộc atom này.
- **Footer trung thực khi đã có hàng:** `Directory::load_status_line` khi `Failed(_)` và đang hiện hàng trả `"{n} hội thoại — chưa tải đủ · Thử lại"` thay vì `"Node chưa có danh bạ…"`; 0 hàng + 404 vẫn giữ `"Node chưa có danh bạ — bấm Thử lại để tải lại"`; đang tải `"Đang tải danh bạ…"`, hết trang `Loaded` → rỗng, trống thật `"Danh bạ trống"`.
- **Dải lỗi không đè hàng:** panel Danh bạ (`src/contacts_cpui.rs`) dành dải riêng `BAND_H = 38` dưới vùng cuộn (`BODY_TOP 294`, `BODY_H 386`, viewport co còn 348 khi có dải: `body_height`/`band_rect`), dải lỗi "Lỗi tải trang" + Thử lại nằm y 646..676 trên đường phân cách footer 680; viewport hàng kết thúc 642, scrollbar co theo `scrollbar_offset_for`. Khi có hàng + đang tải thêm cũng dùng dải này. Nút Thử lại của trạng thái rỗng+lỗi dời xuống y 208 (điểm bấm 502) để không chồng lên câu "Không tải được danh bạ".
- **Kiểm chứng:** `cargo test --offline --lib contacts::` 23/23 EXIT=0; `engine::tests::fetch_conversations` 2/2 (gồm fallback 404/501 + cả hai route 404) EXIT=0; `cargo test --offline --test page_a_render` 3/3 EXIT=0 (assert hình học dải + pixel: vùng hàng 294..642 giống hệt nhau giữa "9 hàng + lỗi" và "9 hàng loaded", 0 px khác; >1000 px dải tại 646..676); `cargo check --target x86_64-pc-windows-gnu --all-targets` EXIT=0. Render thật: `results/page-a-render-error-with-rows.png`, `results/page-a-render-empty-error.png`, `results/page-a-render-loaded.png`. Log: `results/page-a-tests.log`, `results/page-a-tests-page-a-render.log`, `results/page-a-check-windows.log`. **GUI Windows thật: NOT_VERIFIED.**

### Fixed — bubble Danh bạ giữ đúng vị trí đã kéo (bub-b)

- **Bubble persist sau kéo:** CPUI 0.4.0 ép `input.down=false` ngay sau khi post OS drag bất đồng bộ (`view.rs:663-667`), nên `BubbleView` trước đây phát `dropped` giữa vòng move native với `window_position` cũ/đầu-kéo → `contacts-state.json` lưu vị trí mặc định; click mở → thu gọn và restart khôi phục sai chỗ. Nay `BubbleView` theo dõi `window_position()` sau `drag_window`, bỏ qua `down=false` giả, chỉ phát dropped khi vị trí ổn định `DRAG_SETTLE_MS=200ms` (và khác vị trí đầu kéo; vị trí đổi tiếp thì ghi lại), chốt vị trí cuối khi press mới ngay sau thả; host đọc `dropped_at()` (fallback `ui.window_position()`) rồi clamp/persist như cũ. Click <4px vẫn mở panel, không persist; không đổi layout/màu/token/schema/version.
- **Kiểm chứng:** test `bub_b_*` trong `src/contacts_bubble.rs` + `src/app/contacts_b2a_tests.rs` (contract CPUI forced-down-false với vị trí cũ → không drop, vị trí đích → persist đúng; chuỗi host kéo→click mở→thu gọn; restart restore + enable toggle giữ vị trí; click <4px; click ngay sau thả chốt vị trí cuối) — trước khi sửa 3/4 FAIL (`results/bub-b-test-before.log`, host lưu nhầm `(0,498)`), sau khi sửa 4/4 pass (`results/bub-b-test.log`). Render thật bằng `tests/bub_b_render.rs`: `results/bub-b-render-{1-bubble-dragged,2-panel-open,3-bubble-collapsed}.png` (2560×1440, bubble tọa độ logical `(700,300)` = physical `(1400,600)`, panel `(0,0)`). GUI Windows thật chưa chạy (NOT_VERIFIED).

## [0.1.38] — 2026-12-18

### Kiểm chứng gộp cây lock-b/lock-c/unfit + render gộp 2400 (merge-b2)

- **Test tuần tự (Linux, CARGO_INCREMENTAL=0, -j2, từng suite, log `results/merge-b2-cargo-test.log`):** `cargo test --offline --lib` 317 passed/0 failed EXIT=0; `cargo test --offline --test toast_headless` 237 passed/0 failed/3 ignored EXIT=0 (3 ignored là harness render gated sẵn có: faded_a/linkdown_a/react_c); harness gated chạy thật `lock_b_render` 1/1, `drag_b_render` 1/1, `lock_c_render_states` 1/1 (kèm `unfit_c_` 5/5), `contacts_cpui_render` 1/1, `pinfilter_model` 18/18 — tất cả EXIT=0. `cargo check --offline --target x86_64-pc-windows-gnu --all-targets -j2` EXIT=0 (`results/merge-b2-windows-gnu.log`).
- **Sửa gốc tối thiểu do gộp:** `src/app/img_c_tests.rs` `img_c_two_message_long_title_header` dùng fixture khoá nhóm; lock-c thêm 16+4 logical px icon khoá lấy từ ngân sách title nên title dài còn 104.0 px (trước ngưỡng >104.0). Ngưỡng đổi thành `124.0 - toast_lock::ICON_SIZE - ICON_GAP` kèm comment; không nới hành vi UI.
- **Render gộp thật:** `results/merge-b2-render-2400.png` (2400×2462, 791,660 bytes, sha256 `fb127e052d0429c36d171743929003c480ec8e50586d24ad63904c14bfa1a76c`): (A) lock-c 3×3 NORMAL/COMPACT/FADED × nhóm khoá amber/1-1 vòng gạch chéo đỏ nhạt/đối chứng + tooltip `tooltip_seen=true` + crop header phóng to; (B) bubble persist tại vị trí đã kéo `BUBBLE_POSITION=820,420`, `ENABLE_TRAY_CHECKED=true`, panel mở lại từ state + drag-b panel-open + 4 trạng thái bubble; (C) board unfit 3 cột với banner warning (chỉ `Ẩn chi tiết`, không nút đóng) + tray vàng. Nguồn là harness production cây gộp (`lock_c_render_states`, `lock_b_render_persist_states`, `drag_b_render_harness`, `unfit_c_*`); phần ghép bằng Pillow chỉ là khung/chú giải/crop, đã ghi rõ. **GUI Windows thật: NOT_VERIFIED.** Đã bump 0.1.38 ở rel-b.

### Xử lý node unfit từ client — bản tổng hợp

- **Phân loại từng kiểm tra:** `Blocking` dừng kết nối (lỗi `envelope_supported`, tên check lạ chứa `envelope`/`auth`/`contract`, manifest sai format/contracts, verdict lạ, HTTP 401/403); `Warning` vẫn kết nối nhận/gửi tin (`satellite_in_sync` mọi mức lệch, `promote_backlog`, `log_size`, `guard_log_active`, `cursor_valid`, `envelope_supported` warn và check lạ còn lại theo hướng fail-open có ghi nhận); `Info` chỉ hiện trong panel Chi tiết (`account_live`, `auth_mode`, `legacy_break_glass`). Nhiều cảnh báo gộp mục nặng nhất + `(và N mục nữa)`, danh sách đầy đủ giữ nguyên detail gốc của node.
- **Tự hồi phục:** khi đang kết nối và còn cảnh báo, ứng dụng tự poll lại manifest mỗi 60s qua đúng đường preflight, không mở SSE mới; hết cảnh báo tự về `Đã kết nối tới luồng tin của node.` (banner mất, khay xanh), cảnh báo đổi mục cập nhật tại chỗ không nháy, chuyển sang chặn thật thì đóng SSE và vào trạng thái chặn. Poll lỗi mạng 1–2 lần giữ nguyên hiển thị, lần thứ 3 mới coi mất node.
- **Chặn thật tự thử lại:** backoff 5s → 15s → 30s → 60s trần có jitter; auth 401/403 thử lại cố định 60s và đọc lại `.env` mỗi lần (token đổi → nạp lại và nối lại ngay); nút Kết nối thử ngay và reset backoff.
- **Giao diện:** banner vàng một dòng ellipsis trong thẻ Kết nối (tooltip đầy đủ, nút `Chi tiết`/`Ẩn chi tiết`, **không có nút đóng tay**, liên hệ màu hổ phách `#b57a1f`/`#3a2a0a` đạt contrast 4.51:1/3.81:1, chữ 12.44:1) + panel Chi tiết từng mục (`Kiểm lúc`, nhóm Cảnh báo/Thông tin thêm, badge chữ, detail gốc, `Kiểm lại ngay`, trạng thái loading/error/empty/disabled, Esc/Đóng) + footer Danh bạ gọn + **khay 4 màu**: xanh fit+live, vàng khi có cảnh báo kể cả live hoặc đang kết nối, đỏ khi chặn thật/cần quét QR, xám khi tắt; tooltip khay chỉ version. Banner tự mất khi hết cảnh báo.
- **Kiểm chứng:** 124 test đạt (engine 111, conn_status 8, UI 5), 0 failed, EXIT 0 — log thô `results/unfit-d-cargo-test.log`; render thật `results/unfit-d-render-2400.png` (2400×1600, gồm banner cảnh báo + panel Chi tiết + 3 trạng thái thật và chú giải khay 4 màu ghép từ icon production) cùng các ảnh trạng thái riêng `results/unfit-cfix-render-{warning,fit,blocking,long-warning,contacts-warning}.png`; đã tự nhìn so mockup, không cắt/đè, contrast đạt. Chi tiết hành vi: `SPEC.md` mục “Xử lý node unfit từ client — trạng thái cuối” và `README.md` mục “Khi node báo vệ tinh lệch hoặc unfit”. **GUI Windows thật: NOT_VERIFIED** — chờ duyệt render trước khi phát hành.

### Banner cảnh báo + Chi tiết từng check + tray vàng khi live (unfit-c)

- **Banner vàng trong thẻ Kết nối:** khi đang live và node có cảnh báo không chặn, app hiện banner vàng (icon cảnh báo + chữ, không chỉ màu) một dòng ellipsis chiều cao cố định — câu gọn `Đã kết nối — vẫn nhận tin. Cảnh báo: <tên cảnh báo nặng nhất> (và N mục nữa)`, tooltip câu đầy đủ, nội dung đầy đủ ở panel Chi tiết; nút `Chi tiết`/`Ẩn chi tiết` không bị đẩy/cắt; viền hổ phách `#b57a1f` đạt 4.51:1 trên nền card `#1f1f23` (4.56:1 trên `#1e1e22`, ≥3:1 non-text), chữ `#fef3c7` 12.44:1 trên nền banner; **không có nút đóng banner** (owner 2026-12-18) — banner chỉ tự biến mất khi node hết cảnh báo. Dòng trạng thái kết nối vẫn là câu `Đã kết nối tới luồng tin của node.` để không lặp lại toàn bộ cảnh báo.
- **Panel Chi tiết từng check:** nút `Chi tiết`/`Ẩn chi tiết` mở panel ngay dưới banner: thời điểm kiểm (`Kiểm lúc HH:MM:SS`), nhóm `Cảnh báo (N)` và `Thông tin thêm (M)`, mỗi mục có tên Việt + mã check gốc, trạng thái chữ (`LỖI`/`CẢNH BÁO`/`THÔNG TIN`), detail gốc nguyên văn, vệ tinh/tài khoản; các mục Info (`account_live`, `auth_mode`, `legacy_break_glass`) chỉ ở đây, không lên banner. `Esc` hoặc `Đóng` đóng panel; panel giữ danh sách cũ khi kiểm lại lỗi và có trạng thái rỗng `Mọi mục kiểm tra đều đạt — không có cảnh báo.` khi hết cảnh báo.
- **Kiểm lại ngay:** nút gọi `Session::recheck_now()` trên thread phụ — fetch lại đúng `GET /v1/bus/status` ngay lập tức, cập nhật cache/snapshot + cảnh báo, **không mở SSE thứ hai**; nút loading/disabled khi đang kiểm, lỗi hiện `Kiểm lại thất bại: …` và giữ kết quả tốt trước đó; thành công xoá lỗi + cập nhật banner/panel tại chỗ (không nháy).
- **Tray vàng kể cả khi live:** `ConnectionTracker` giữ `degraded` cho mọi tiền tố cảnh báo (degraded hoặc unfit-vệ-tinh) và `resolve()` trả vàng (`ConnState::Connecting`) khi link còn live nhưng có cảnh báo — sửa quyết định S3 cũ (degraded chỉ thông tin, live xanh). Hết cảnh báo (status connected trơn hoặc snapshot mới) trở lại xanh; chặn thật đỏ, tắt xám. Tooltip tray vẫn chỉ `Zalo Toast v…`.
- **Danh bạ:** footer panel thêm dòng cảnh báo gọn (icon cảnh báo vector + chữ) khi có cảnh báo node, thay dòng đồng bộ màu xanh; hết cảnh báo trở lại dòng đồng bộ.
- **Kiểm chứng:** `cargo test --offline --lib engine::` + `conn_status::`, `cargo test --offline --test toast_headless unfit_c_` (5 passed) + test cũ `settings_render_unfit_b_statuses`; render thật bằng harness headless: `results/unfit-cfix-render-warning.png` (banner 1 dòng + Chi tiết mở + tray vàng), `results/unfit-cfix-render-fit.png` (không banner + tray xanh), `results/unfit-cfix-render-blocking.png` (chặn + tray đỏ), `results/unfit-cfix-render-board-2400.png` (2400px), `results/unfit-cfix-render-long-warning.png` (cảnh báo tên dài → ellipsis 1 dòng). Đã tự nhìn các ảnh, đối chiếu mockup `results/unfitclient-mockup-2400.png`: banner vàng 1 dòng có count, viền rõ, panel đủ từng mục, tray 4 màu đúng, không cắt/tràn; khác mockup có chủ đích: panel dùng danh sách có nhóm + detail gốc thay vì 5 dòng OK rút gọn, trạng thái chặn giữ câu lỗi chữ thay vì banner đỏ mới. **GUI Windows thật: NOT_VERIFIED.**

### Engine tự kiểm lại manifest 60s + backoff chặn-thật + tự xanh (unfit-b)

- **Poll manifest 60s khi đang nối và có cảnh báo (SPEC §5):** watchdog của luồng SSE gọi lại đúng đường preflight (`fetch_outcome`, `GET /v1/bus/status`) mỗi `WARNING_POLL_INTERVAL` = 60s, KHÔNG mở SSE mới. Hết cảnh báo → cập nhật cache + trạng thái về `STATUS_CONNECTED` (tự xanh, banner/Chi tiết atom UI sau đọc), ghi đúng 1 dòng log (`warning_cleared_log`, mặc định stderr, có hook `log_fn` để test bắt). Cảnh báo đổi mục → phát lại trạng thái `cảnh báo mới + STATUS_CONNECTED` tại chỗ, không nháy (cùng warning thì không phát gì). Manifest chuyển sang mục Blocking → đóng SSE, về trạng thái chặn + backoff; Blocking → Warning/Info/fit → preflight lại rồi nối lại.
- **Chặn thật tự thử lại (SPEC §5):** lỗi chặn (UNFIT do Blocking, INCOMPATIBLE, PROTOCOL, HTTP 401/403 trên `/v1/events`, content-type sai) không còn kết thúc phiên: phát đúng câu lỗi tiếng Việt làm trạng thái rồi thử lại theo `blocked_backoff` = 5s → 15s → 30s → 60s trần (`BLOCKED_BACKOFF_SECS`), jitter thêm tối đa 25% và chặn trên sau jitter ở 60s; auth 401/403 (`UNAUTHORIZED`/`FORBIDDEN`) thử lại cố định `AUTH_BACKOFF_SECS` = 60s và đọc lại `.env` mỗi lần thử (`Options` → `Session::set_env_path`): token trong `.env` đổi → phiên kết thúc bằng `CONFIG_CHANGED`, app nạp lại `.env` và kết nối lại ngay; token chưa đổi → chờ 60s thử tiếp. Nút Kết nối bấm tay vẫn tạo phiên mới, thử ngay và reset backoff (đường hiện có). Lỗi dispatch/frame của app (DELIVERY, RESYNC_REQUIRED…) vẫn kết thúc phiên như cũ.
- **Poll lỗi mạng tạm:** 1–2 lần poll lỗi liên tiếp giữ nguyên trạng thái hiển thị cũ (không phát status, không nhấp nháy); lần thứ 3 (`POLL_FAILURE_LIMIT`) mới coi mất node và đi đường `STATUS_RECONNECTING`/LinkDown hiện có. Poll không tạo thread riêng, không nhân đôi khi reconnect/bấm tay (watchdog duy nhất của phiên), dừng khi ngắt kết nối/tắt app (`cancel_run`/`close`), không busy-loop (chỉ chạy khi có cảnh báo, chờ đủ nhịp 60s).
- **Nhịp/backoff hàm thuần test được:** `blocked_backoff(attempt, auth)`, `is_auth_error(&Error)`, `warning_cleared_log(verdict)` + hằng `WARNING_POLL_INTERVAL`, `POLL_FAILURE_LIMIT`, `BLOCKED_BACKOFF_SECS`, `AUTH_BACKOFF_SECS` (`src/engine/mod.rs`); fixture test dùng `warning_poll_interval` nhỏ (15ms) nên không ngủ thật 60s. Fixture `PollNode` (SSE giữ mở bằng keepalive, manifest đổi được/503 được) kiểm: unfit-vệ-tinh → fit tự xanh với đúng 1 kết nối SSE; warning → envelope fail đóng SSE + backoff 5s; poll fail 1–2 giữ trạng thái, lần 3 LinkDown; backoff 5/15/30/60 trần + jitter và auth 60s cố định; đọc lại `.env`. Kiểm chứng: `cargo test --offline --lib engine::` → 110 passed, 0 failed, EXIT 0 (`results/unfit-b-cargo-test.log`). **GUI Windows thật: NOT_VERIFIED.**

### Engine phân loại fitness Blocking/Warning/Info từng check (unfit-a)

- Preflight trả outcome cấu trúc `PreflightOutcome { verdict, issues, warning }`; mỗi `FitnessIssue` giữ nguyên `check`, `status` gốc, `detail` gốc của node, `satellite`/`account` nếu có và `name_vi`. `preflight()` cũ vẫn trả verdict để caller hiện có tiếp tục biên dịch; `preflight_outcome()` trả cấu trúc đầy đủ.
- **Blocking (dừng, lỗi `UNFIT` nêu mục Blocking):** `envelope_supported` fail; check lạ mà tên chứa `envelope`/`auth`/`contract`; format/contracts lệch, verdict lạ, HTTP 401/403 giữ nguyên chặn như trước.
- **Warning (warn lẫn fail, vẫn nối SSE):** `satellite_in_sync` mọi mức lag, `promote_backlog`, `log_size`, `guard_log_active`, `cursor_valid` (ưu tiên mục nặng hơn khi gộp), `envelope_supported` warn, và mọi check lạ còn lại (fail-open có ghi nhận trong `issues`).
- **Info (chỉ Chi tiết, không banner):** `account_live` (health/QR xử lý riêng), `auth_mode`, `legacy_break_glass`.
- Verdict `unfit`/`degraded` không có mục Blocking → vẫn mở SSE nhận/gửi tin; cảnh báo gộp thành mục nặng nhất + `(và N mục nữa)` (đếm thật, không bịa số), danh sách đầy đủ giữ nguyên detail gốc trong `issues`. Info-only không kèm cảnh báo. Verdict `degraded` có warn thuần vẫn giữ nguyên định dạng nhóm cũ (DEGRADED-A).
- Kiểm chứng: `cargo test --offline --lib engine::` → 105 passed, 0 failed, EXIT 0 (`results/unfit-a-cargo-test.log`). **GUI Windows thật: NOT_VERIFIED.**


### lock-c — icon khoá/chặn trên header thẻ + tooltip lý do + probe 1-1

- **Icon trạng thái (mockup lock-a đã duyệt):** chỉ khi `interaction.can_reply == Some(false)` (advisory tường minh; `None`/`Some(true)` fail-open giữ nguyên, không icon). Nhóm (`is_group`) = ổ khoá vector amber `#fbbf24`; 1-1 = vòng gạch chéo vector đỏ nhạt `#fca5a5`; 16×16 logical, stroke 1.6, nét/đầu/góc round, vẽ bằng CPUI `canvas`+`Painter` anti-aliased (không emoji/raster). Icon là con đầu hàng header trước tên, ô 16 + khe 4 = 20 logical lấy từ ngân sách title truncate (`w_fill`); header/thẻ vẫn cao 40 logical, không wrap, không đẩy nút; faded mờ cùng opacity thẻ 0.5; hover ô tô nền `#2e2e33` bo tròn 8, không focus/không phải nút, bấm icon không mở composer.
- **Tooltip (CPUI built-in, không cửa sổ mới):** dùng `ui.tooltip_with(...).delay(250ms)` — float layer overlay của CPUI (Side::Bottom, theme dark tooltip `#f4f4f5`/`#18181b`), không tham gia layout/không đổi chiều cao thẻ, Esc đóng. Map `interaction.reason`: `group_locked` → "Nhóm đã tắt chat — không thể trả lời"; `counterpart_blocked` → "Đã chặn — không thể trả lời"; `not_member` → "Nhóm không cho trả lời"; reason rỗng/lạ fallback theo `is_group` (nhóm: câu nhóm tắt chat; 1-1: câu đã chặn).
- **Probe 1-1:** caller recovery `card_ui` bỏ lọc `m.is_group` — probe `interaction-state` chạy cho cả group (`{"group":id}`) và 1-1 (`{"to":id}`) khi `can_reply.is_none()`, giữ cache 5 giây + cờ pending (không probe bão); đã có advisory (`Some(true)`/`Some(false)`) thì không probe lại. Không đổi hành vi ẩn reply/composer/react hiện có.
- **Kiểm chứng:** `cargo test --offline --lib -- toast_lock::` → 3 passed; 0 failed; EXIT=0 (`results/lock-c-cargo-test.log`); `cargo check --offline --target x86_64-pc-windows-gnu --all-targets` → EXIT=0 (`results/lock-c-windows-gnu.log`). Render thật production `card_ui` offscreen @2x: `results/lock-c-render-2400.png` (normal/compact/faded × group/1-1/đối chứng không icon), `results/lock-c-render-tooltip.png` (hover ô icon + tooltip CPUI hiện đúng câu), harness trong `src/app/headless_tests.rs` gated `LOCK_C_RENDER_DIR`; đã tự xem. **GUI Windows thật: NOT_VERIFIED.** Đã bump 0.1.38 ở rel-b.

### lock-b — sửa gốc persist vị trí bubble + enable + trạng thái panel/bubble qua restart/update

- **Gốc bug (theo trace lock-a):** lúc thả bubble `persist_bubble_position` ghi `ZRUST_NOTIFY_BUBBLE_POSITIONS` theo device thật của monitor chứa bubble (vd `\\.\DISPLAY1`), nhưng lúc thu gọn/khởi động `bubble_options` lại tra `positions.get(&self.monitor)` với `self.monitor = settings.monitor` (mặc định `""` = primary, hoặc monitor toast khác) → `None` → rơi về mặc định left-dock; panel/bubble mode không được persist (`Transition.persist` chỉ có bool closed, Open/Collapse `None`) nên restart luôn về bubble, không mở lại panel.
- **File persist bền ngoài thư mục cài:** thêm `src/contacts_persist.rs` (lib) ghi atomic tmp + `sync_all` + rename vào `%APPDATA%\zalo-toast\contacts-state.json` (giá trị: `contacts_closed`, `mode` = `closed|bubble|panel`, `bubble_positions` theo device, `last_bubble` = `{device,x,y}` lần kéo gần nhất). Thiếu file → migrate giá trị cũ đọc từ `.env` (`ZRUST_NOTIFY_CONTACTS_CLOSED` + `ZRUST_NOTIFY_BUBBLE_POSITIONS`) rồi ghi file mới; file hỏng/không đọc được → mặc định an toàn (bubble bật, không crash); `.env` vẫn được mirror `CONTACTS_CLOSED`/`BUBBLE_POSITIONS` để tương thích bản cũ.
- **Khôi phục đúng vị trí:** `resolve_bubble_position` ưu tiên `last_bubble` (device + x/y) rồi map theo monitor; clamp 44×44 trong work area logical của đúng monitor chứa bubble (physical→logical theo DPI scale), monitor đã tháo/vị trí ngoài màn hình → kéo vào vùng thấy được của monitor fallback (selected → primary → first), không mất cửa sổ. Collapse/Esc/rời 1s dùng đúng vị trí đã kéo, không phụ thuộc `self.monitor`.
- **Enable + panel/bubble state:** `contacts_panel_state` thêm `PersistMode {Closed, Bubble, Panel}` + `Transition.persist_mode`; `startup()` khôi phục Panel → `Effect::Open` (load danh bạ, `focus:false` không cướp focus), Bubble → `Effect::ShowBubble` tại vị trí đã kéo, Closed → không mở gì; tray ✓ khôi phục đúng theo enable đã lưu. Click bubble → persist `panel`; Thu gọn/Esc/rời chuột 1s → persist `bubble` (vẫn ✓); × / tắt tray → persist `closed` (mất ✓). Panel đặt theo work area monitor chọn như cũ (trace không có vị trí/kích thước panel riêng để lưu).
- **Kiểm chứng:** `cargo test --lib -- contacts_persist:: contacts_panel_state::` → 21 passed; 0 failed; EXIT=0 (log thô `results/lock-b-cargo-test.log`); `cargo check --target x86_64-pc-windows-gnu --all-targets` → EXIT=0 (log `results/lock-b-windows-gnu.log`). Render thật CPUI offscreen: `results/lock-b-render-bubble.png` (bubble 44×44 tại vị trí đã kéo (820,420) sau collapse) + `results/lock-b-render-panel.png` (panel 360×720 khôi phục ở startup từ mode `panel`), harness `tests/lock_b_render.rs`, đã tự xem. **GUI Windows thật: NOT_VERIFIED.** Đã bump 0.1.38 ở rel-b.

## [0.1.37] — 2026-12-18

### toast-a — chốt lại pin CPUI v0.4.0 theo tag trên cây đầy đủ (HEAD 63ff841)

- **CPUI pin**: `cpui`, `cpui-desktop`, `cpui-test` đổi rev từ commit `e8edd7a956eecd9c3a9337678973c05d7eb5bd41` sang tag object `2408bff99dac84a2f11037e82a58c8ae691e8533` (tag `v0.4.0`, peeled commit `e8edd7a9` — cùng cây, cùng version 0.4.0); `Cargo.lock` cập nhật source của 5 package (`cpui`, `cpui-desktop`, `cpui-icons`, `cpui-render`, `cpui-test`), không thêm/bớt crate. Không bump version app trong đợt cách ly (bump 0.1.37 thực hiện ở bước release). `cpui-desktop` đã có sẵn (windows target dep + dev-dep) nên không thêm dep mới. `Ui::progress` chỉ gọi với `None` literal (`src/app.rs:482`, `:2924`) nên không cần sửa #413.
- **Ghi chú #468 (Wayland SingleInstance wire break)**: cây này đã dùng `cpui_desktop::SingleInstance` (`src/app.rs:5285`, `acquire("com.deeix.zalo-toast")`) — không còn mutex tự viết trong `winutil.rs`/`app.rs`; không có call site `activation_token`/`focus_window_with_token`. Thông điệp bàn giao launch đổi giữa bản cũ/mới trên Wayland nên khi nâng cấp: dừng tiến trình cũ rồi mở bản mới. GUI hỗ trợ duy nhất là Windows; Linux chỉ dùng cho lib/test.
- **Inventory giai đoạn B**: `src/tray.rs` đã là adapter native `cpui_desktop::{Tray, TrayMenu, TrayEvent, TrayItem}` (`:10`, `:34-46`, `:173-205`); còn lại `src/tray_balloon.rs` (177 dòng, `Shell_NotifyIconW` + `NIF_INFO` cho balloon khởi động — API cpui-desktop pinned chưa có balloon/HWND). `src/winutil.rs` (397 dòng) giữ glue monitor/work_area/DPI/integrity/`downloads_dir`/`reveal_in_explorer`/`cursor_pos`/`post_to_window` (chỉ test gọi) — CPUI chưa có native tương đương.
- **Kiểm chứng (2026-12-18, VM Linux, CARGO_TARGET_DIR=`~/work/.cargo-targets/zalo-toast`)**: `cargo build --all-targets` EXIT 0 (9m16s, log `toast-a-cargo-build.log`); `cargo test` → lib 289/0, bin 16/0, contacts_cpui_render 1/0, drag_b_render 16/0, pinfilter_model 18/0, toast_headless 224 pass/7 fail/3 ignored (EXIT 101). Phân loại 7 fail bằng A/B trên cây pristine HEAD (chính rev e8edd7a): 3 fail tất định ở cả hai cây (`expanded_long_history_scrolls_inside_cap_without_displacing_next_toast_or_reply`, `popup_accessibility_omits_reply_controls_only_for_explicit_false`, `popup_picker_exposes_only_the_six_basic_reactions`) = fail cũ có sẵn ở HEAD trên Linux; 4 còn lại (`dismiss_all_visibility_tracks_live_conversation_count`, `react_b_all_six_reactions_clickable_on_grouped_card`, `row_actions_picker_keeps_selected_identity_across_new_arrival_and_reacts_to_it`, `single_toast_keeps_the_same_desktop_anchor_when_dismiss_all_is_hidden`) flaky theo tải/thời điểm, pass/fail lẫn lộn ở cả cây mới và cây baseline. Không sửa test/code. Render gate: chạy đường offscreen thật — `drag_b_render` 16/16 (10 PNG), popup states qua `ZRUST_POPUP_RENDER_DIR` (file-b 8 trạng thái, bulk hover, overflow, idle-dimmed, degraded, changelog, traycrash error), 3 harness `#[ignore]` (linkdown, faded, react_c) đều PASS; 34 PNG lưu tại `results/toast-a-render-*.png`. **GUI Windows thật: NOT_VERIFIED**.

### toast-b — giai đoạn B: startup balloon → `cpui-notify` native; dọn dead code `winutil`

- **Bảng parity (CPUI v0.4.0, tag `2408bff` = peeled `e8edd7a`, nguồn cargo git checkout `cpui-40a5fc79a1e6445b/e8edd7a`)**:
  - `cpui-desktop` `Tray` **không** có balloon/HWND: `Tray` chỉ có `new/set_icon/set_tooltip/set_menu/wake_with/events` (`crates/cpui-desktop/src/tray.rs:119-252`), field private (`tray.rs:119-124`), không có accessor HWND; backend Windows dùng `uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP` (`tray/platform/windows.rs:288-295`), grep `NIF_INFO|NIN_BALLOON|szInfo` trong `cpui-desktop/src` = **0**.
  - **NHƯNG** repo CPUI v0.4.0 có crate native **`cpui-notify` 0.4.0** (cùng workspace `Cargo.toml:7`, `crates/cpui-notify`): `Notifications::new(app_name, waker)` :141, `send(key, Notification)` :182, `remove` :202, `clear` :222, `clicked()` :246, `Notification::new(title).body(...).show_in_front(bool)` :342; Windows backend = WinRT `ToastNotificationManager` (`platform/windows.rs:57-79`) + đăng ký AppUserModelId `HKCU\Software\Classes\AppUserModelId\<id>` (:165-196); click báo qua `clicked()` + `Waker`. Cùng mục đích (thông báo hệ thống có title/body, biết click để mở app) → **đã chuyển**.
  - `Ui::monitors()`/`window_monitor()`/`window_position()`/`set_window_position()` (`crates/cpui/src/window.rs:300/322/339/365`, `Monitor{bounds,work_area,scale,primary}` :85-95) là **logical px, chỉ trong frame, không có device id**; `Ui::pointer()` (`ui.rs:618`) logical + chỉ cập nhật khi hover đổi; `Ui::scale_factor()` (`ui.rs:1164`) theo window trong frame. `winutil` cần **physical px + tên device lưu `.env` + gọi từ tray poll/thread ngoài frame** → `monitors/selected_monitor/next_monitor/work_area/system_scale_factor/cursor_pos` **giữ glue**.
  - `Date`/`Time` CPUI (`crates/cpui/src/date.rs:22,262`) chỉ tạo từ hour/minute hoặc `Date::today()`; không có timestamp Unix-ms → local `HH:MM` (grep `FileTimeToLocal` = 0; `winutil::local_hhmm` giữ). Không có API native cho `animations_enabled` (grep `CLIENTAREAANIMATION|reduced_motion` = 0 → giữ), `integrity_rid` (`TokenIntegrity|OpenProcessToken` = 0 → giữ), `downloads_dir` (`KnownFolder|FOLDERID_Downloads` = 0 → giữ), `reveal_in_explorer` (`explorer` = 0 → giữ), `wide` (helper nội bộ CPUI, không public → xóa cùng dead code).
- **Đã chuyển (diff)**: thêm `cpui-notify` (git rev `2408bff`, cùng tag với `cpui`/`cpui-desktop`) vào `[target.'cfg(windows)'.dependencies]` (`Cargo.toml:37`) + `Cargo.lock` (chỉ thêm `cpui-notify` + `block2 0.6.2`; `accesskit_consumer`/`accesskit_macos` pin lại bản cũ); `src/tray.rs:35-38` static `NOTIFICATIONS` (OnceLock), `:143-190` `init_notifications(waker)` / `notify_connected()` (send key `startup-connected`, title `APP_TITLE`, body `CONNECTED_NOTIFICATION_TEXT`, `show_in_front(true)` vì balloon cũ luôn hiện) / `take_notification_clicks()` (click → `remove(key)`); bỏ `BALLOON_BUS`, `mod balloon`, `src/tray_balloon.rs` (177 dòng Win32 `Shell_NotifyIconW` + icon khay tạm thứ hai) → xóa, backup `src/tray_balloon.rs.bak-pre-toast-b`; `src/app.rs:1989-1996` `App::update` gọi `init_notifications(app.waker())` + push `AppMsg::TrayOpen` khi có click (cfg(windows)); interface `tray::notify_connected() -> bool` giữ nguyên, failure vẫn rơi vào status line + mở cửa sổ chính như cũ.
- **Đã xóa dead code `winutil`**: `post_to_window()` + test `posts_to_message_only_windows_used_by_the_tray` + `wide()` — grep toàn `src/`+`tests/` trước sửa: chỉ `src/winutil.rs:387` (test của chính nó) gọi `post_to_window`; `wide` chỉ `tray_balloon.rs:61,79` + `winutil.rs:41,363`; SecondInstance đã native `cpui_desktop::SingleInstance` (`src/app.rs:5285`). Các import Win32 không còn dùng (`FindWindowExW/FindWindowW/PostMessageW/HWND_MESSAGE`) bỏ theo.
- **Kiểm chứng (VM Linux, CARGO_TARGET_DIR=`~/work/.cargo-targets/zalo-toast`, 2026-12-18)**: `cargo build --offline --all-targets` EXIT 0 (23.89s); `cargo test --offline` EXIT 101 — lib 289/0, bin 16/0, contacts_cpui_render 1/0, drag_b_render 16/0, pinfilter_model 18/0, toast_headless 227 pass/4 fail/3 ignored (đúng 3 fail tất định + 1 flaky đã phân loại ở toast-a, không fail mới); `cargo check --offline --target x86_64-pc-windows-gnu --all-targets` lần 1 EXIT 101 vì PATH thiếu `x86_64-w64-mingw32-gcc` (build script `ring`); PATH thêm llvm-mingw đã có sẵn trên máy (`~/workspace/tools/llvm-mingw/bin`, không cài gì) → lần 2 EXIT 101 **lỗi thật trong code mới**: `crate::APP_TITLE` cần prefix trong `tray.rs` (2 chỗ); sửa xong lần 3 **EXIT 0** (8.49s, chỉ warning có sẵn) → nhánh `#[cfg(windows)]` mới (cpui-notify) type-check được; render gate 15 PNG `results/toast-b-render-*.png` **byte-identical (SHA256)** 15/15 so `toast-a-render-*` tương ứng. **GUI Windows thật (toast hiện/click/Action Center/AppUserModelId): NOT_VERIFIED.**

## [0.1.36] — 2026-12-18

### drag-b — CPUI 0.4.0 + bubble kéo được + tooltip cửa sổ riêng + tray 4 màu

- **CPUI bump**: `cpui`, `cpui-desktop`, `cpui-test` pin `rev = e8edd7a956eecd9c3a9337678973c05d7eb5bd41` (tag `v0.4.0`, 2026-12-17) + `Cargo.lock` cập nhật 5 package lên 0.4.0 (không thêm crate). Đã bump version app 0.1.35 → 0.1.36 ở rel-b (release v0.1.36).
- **Taskbar (S5)**: thêm `Options::skip_taskbar(true)` cho bubble, panel Danh bạ, image viewer, changelog, tooltip bubble; popup giữ sẵn; Main giữ mặc định `false`.
- **Bubble kéo bằng CPUI**: `BubbleView` gọi `ui.drag_window()` khi pressed (CPUI tự chờ ngưỡng click 4 logical px, tự bỏ release khi kéo → click thường mở panel, kéo không mở), reset press khi bắt đầu kéo, cursor `Grab`/`Grabbing` qua `ui.set_cursor`, frame Dragging `0x19191c`/viền teal α0.75/icon teal. Sau khi thả: đọc `ui.window_position()` + `window_monitor().work_area`, clamp 44×44 vào 4 biên (monitor âm, work area nhỏ hơn 44, mọi DPI), `set_window_position` nếu lệch, ghi một lần `ZRUST_NOTIFY_BUBBLE_POSITIONS` (logical, map theo device monitor; 12→13 key, `.env` hỏng không ghi đè). Thu gọn/Esc/rời 1s/restart mở lại bubble đúng vị trí đã kéo.
- **Tooltip bubble (S2 chốt)**: bỏ `ui.tooltip` trong 44×44; cửa sổ CPUI riêng `contacts-bubble-tip` (transparent/click_through/focused(false)/skip_taskbar/decorations(false)/always_on_top/resizable(false)), delay 400ms, tự tính vị trí theo 4 biên clamp không đè bubble/không cắt, ẩn khi press/drag/leave/Esc/panel mở.
- **Tray (S3 chốt)**: tooltip chỉ `APP_TITLE` (vd `Zalo Toast v0.1.36`; hiện `0.1.36`); 4 màu: xanh live (degraded chỉ thông tin, không ép vàng), vàng connecting/retry/health down, đỏ failed/needs_login, xám off; `set_icon` khi state đổi; thêm cờ `ConnectionTracker.degraded`.
- **Slide**: `Style::offset` → `container(...).translate(slide_x, 0)` (CPUI 0.4.0), giữ 240ms ease-out-cubic/opacity.
- **Kiểm chứng**: `cargo test --offline` (lib 289 pass; bin 224 pass/7 fail thuộc bộ headless popup layout sau bump 0.4.0 — xem results/drag-b.result.md), `cargo check --offline --target x86_64-pc-windows-gnu --all-targets` EXIT 0. Render thật offscreen CPUI `results/drag-b-render-2400.png`. **GUI Windows thật: NOT_VERIFIED**.
- **drag-e — Sửa gốc đo width preview khớp CPUI 0.4.0 (2 test text ZWJ emoji xanh)**: gốc là `MessageBody` (`src/app/toast.rs`) đo cả prefix bằng `FontSystem::measure` (whole-slice), trong khi CPUI 0.4.0 `wrap_lines`/`rich_text` đo theo từng break-unit UAX #14 (ICU `LineSegmenter::new_for_non_complex_scripts`) rồi cộng lại; `measure` không cộng tính với emoji ZWJ 👩‍💻 trong slice có chữ Latin (whole 92.06 vs tổng unit 108.86 cho `"Tiếng Việt 👩‍💻 e\u{301} "`), nên preview app tạo bị CPUI wrap/clamp phá (test 1: dòng 3 lọt 120 theo whole nhưng vượt theo unit; test 2: 345.50 ≤ 348 theo run nhưng CPUI rich_text 365.23 cần ≥365). Sửa: thêm dependency trực tiếp `icu_segmenter` (pin cùng version/features CPUI dùng: `default-features = false, features = ["compiled_data"]`) và đổi `MessageBody::width` sang cộng width từng unit đo riêng như CPUI (`measured`, kèm `joint` cho dấu full-width squeezable); phần cắt `...` đo bằng `dotted_width` trên chính slice + `"..."`. Không nới/xóa/`#[ignore]` assertion nào, không đổi UI khác. `cargo test --offline --test toast_headless -- --exact app::tests::compact_previews_measure_wrapped_unicode_per_message_and_only_mark_cuts` và `...idle_one_line_preview_preserves_unicode_and_normal_three_line_mode`: 2/2 pass (log `results/drag-e-cargo-test.log`). Còn fail sau drag-e: `toggleui_k_compact_images_keep_sender_and_cue_on_one_line` + 4 test còn lại (`dismiss_all_hover…`, `first_popup_paint_waits…`, `headless_rule21…`, `traycrash_tray_open_panel…`). Render `results/drag-b-render-2400.png` giữ nguyên SHA256 `99932e72d763cfdbde29fa42d5f7e6e4437229f78abd5df4de3a82cb6a8e1c47` (bộ frame drag-b không vẽ `MessageBody`). **GUI Windows thật: NOT_VERIFIED**.
- **drag-f — Sửa gốc header toast tràn 2px ở width 190 (test toggleui_k xanh)**: số đo thật ở popup width 190: card p(6) + cột nội dung p(10) → row header chỉ còn 158px (x 16..174); các con tối thiểu là title truncate (CPUI `wrap_leaf` min = width ellipsis `…` bold 12px = 12px, đo bằng `FontSystem::measure`) + `17 tin` 36 + `12:00` 36 + 4 nút 20px = 80 + 6 gap × 1px = 6 → tổng 170px, vượt 12px nên ✕ ở (166,26)-(186,46), x1=186 > card right 184 (lố 2px quá `width-6`). CPUI 0.3.0↔0.4.0 không đổi thuật toán layout/row/button, chỉ thêm transform/pairs/bidi/focus; lỗi là ngân sách chiều rộng header app ở chế độ tight (< `NARROW_IMAGE_WIDTH` 240). Sửa trong `src/app.rs`: `header_metadata` bỏ phần cộng thêm `+1.0` sau `.ceil()` (ceil đã dư sub-pixel; bớt 2px cho 2 nhãn), giữ nguyên assertion. Kết quả đích: `cargo test --offline --test toast_headless -- --exact app::tests::toggleui_k_compact_images_keep_sender_and_cue_on_one_line` → 1 passed; 0 failed; 233 filtered out; 0.34s (log `results/drag-f-cargo-test.log`), ✕ right=184 ≤ 190-6. Không nới/xóa/`#[ignore]` assertion. Render trạng thái thật `results/drag-f-render-190.png` (và 196/208) đã tự xem: ✕ nằm gọn trong thẻ; `results/drag-b-render-2400.png` giữ SHA256 `99932e72d763cfdbde29fa42d5f7e6e4437229f78abd5df4de3a82cb6a8e1c47` (harness drag-b chỉ vẽ bubble/panel, không vẽ header toast). **Còn fail 4 test**: `dismiss_all_hover…`, `first_popup_paint_waits…`, `headless_rule21…`, `traycrash_tray_open_panel…`. **GUI Windows thật: NOT_VERIFIED**.
- **drag-g — Sửa gốc test `dismiss_all_hover…` kẹt width 380 thay vì 190 lúc dim (1 test xanh)**: gốc là harness headless thiếu opt-in work area: `winutil::work_area("")` của shim trả `None` trừ khi `monitor == "offscreen"` (`tests/toast_headless.rs`), còn helper Windows thật fallback `selected_monitor` về primary; test viết cho app test Windows (`monitor=""` → primary) nên khi chạy offscreen không opt-in như `settle()`, `layout_popup_window` short-circuit (`popup_ready=true`, không gọi `set_window_size`), `popup_size` giữ `(0,0)`, `popup_dim()` đạt 1.0 nhưng target vẫn 380×600 → `assert_eq!(dim_width, 190)` fail (đo thật: area=None, dim=1.000, win=380×600). CPUI 0.3.0↔0.4.0 không đổi `Ui::window_size()` (`renderer.logical_size()`) hay `finish_output.window_size = resize_window.take()`; 0.4.0 chỉ đổi redraw/present/partial paint/text nên không phải regression hover/animation/waker/paint (test xanh cả `motion=false/true`, gồm `bulk hover must sleep` và `wake.1.is_some()`). Sửa đúng gốc ở harness (không nới/xóa/`#[ignore]` assertion nào, không đổi code app/UI): thêm opt-in `#[cfg(not(windows))] app.app.monitor = winutil::OFFSCREEN_MONITOR.into();` trong test giống `settle()`, giữ nguyên mọi assertion. Kết quả đích: `cargo test --offline --test toast_headless -- --exact app::tests::dismiss_all_hover_paints_every_toast_bright_then_restores_and_does_not_busy_loop` → 1 passed; 0 failed; 233 filtered out; 0.44s (log `results/drag-g-cargo-test.log`). Render: không đổi hiển thị, giữ `results/drag-b-render-2400.png` SHA256 `99932e72d763cfdbde29fa42d5f7e6e4437229f78abd5df4de3a82cb6a8e1c47`. **Còn fail 3 test**: `first_popup_paint_waits_for_native_position_and_size`, `headless_rule21_inline_thumbnail_adds_only_decoded_slot`, `traycrash_tray_open_panel_repeated_opens_never_panic_or_leak`. **GUI Windows thật: NOT_VERIFIED**.
- **drag-h — Sửa gốc test `first_popup_paint_waits…` fail `click_through` frame 0 (1 test xanh)**: fail nguyên gốc `src/app/tests.rs:2656` `assert_eq!(output.click_through, Some(true))` left `Some(false)` right `Some(true)` (frame 0, scale 1.0). Gốc là cùng lỗ hổng harness headless như drag-g: `popup()` tạo app với `monitor = ""`, shim `winutil::work_area("")` chỉ trả `Some` khi `device == "offscreen"` (`tests/toast_headless.rs`), nên `layout_popup_window` short-circuit (`Some(bounds) = None` → `popup_ready = true`, không gọi `set_window_size`), `popup_size` giữ `(0,0)`, `ui.set_click_through(!ready)` thành `false` ngay frame 0; bản thân test còn gọi `winutil::work_area(...).unwrap()` (dòng 2689) và đòi `popup_size > 0`, tức viết cho Windows thật nơi `work_area("")` fallback primary (`selected_monitor`). CPUI 0.3.0 (`596e633`) ↔ 0.4.0 (`e8edd7a`): `Ui::window_size()` vẫn `renderer.logical_size()`, `finish_output.window_size = resize_window.take()`, `MAX_PASSES = 4` như nhau (`context.rs:58` vs `:60`); 0.4.0 chỉ đổi redraw/present/partial paint/text/transform/focus nên không phải regression đường native position/size/click-through, không cần API CPUI mới và không tự chế gì trong code app (`src/app.rs` drag-h delta = 0). Sửa đúng gốc ở harness: thêm opt-in `#[cfg(not(windows))] { app.0.monitor = winutil::OFFSCREEN_MONITOR.into(); }` trong test (7 dòng kèm comment) giống `settle()`/drag-g; không nới/xóa/`#[ignore]` assertion nào. Kết quả đích: `cargo test --offline --test toast_headless -- --exact app::tests::first_popup_paint_waits_for_native_position_and_size` → 1 passed; 0 failed; 233 filtered out; 0.18s; EXIT=0 (log `results/drag-h-cargo-test.log` SHA256 `c8fa2f9092c928ba132d3b03048c82cdc4719f759e1473913db9d062ead9db11`). Render: không đổi hiển thị, giữ `results/drag-b-render-2400.png` SHA256 `99932e72d763cfdbde29fa42d5f7e6e4437229f78abd5df4de3a82cb6a8e1c47`. **Còn fail 2 test**: `headless_rule21_inline_thumbnail_adds_only_decoded_slot`, `traycrash_tray_open_panel_repeated_opens_never_panic_or_leak`. **GUI Windows thật: NOT_VERIFIED**.
- **drag-i — Sửa gốc assertion cũ test `headless_rule21_inline_thumbnail_adds_only_decoded_slot` (1 test xanh)**: fail nguyên gốc `src/app/headless_tests.rs:366` `assert!((h.app.height - before - 56.0).abs() < 0.1)` — đo thật: trước khi giải mã `height=22.0` (arrow `↓` 22×22 tại y=0, chưa có Image), sau khi chèn bitmap 2×1 đã giải mã 4 frame: frame0 22.0, frame1–3 `height=56.0` (delta 34, không phải 78), nút `↓` mất, ảnh `Rect { x: 94, y: 0, w: 112, h: 56 }`. Gốc là assertion lỗi thời: `0cc2bda` (14/12 17:16 +07) viết cho hành vi cũ “placeholder 22 + chèn thêm slot 56 = 78”; `e1b943d` (15/12 00:39 +07, owner duyệt render, CHANGELOG: “Ảnh thu nhỏ thay cả `[Ảnh]` và nút tải sau khi tải thủ công hoặc tự tải”) đổi `image_row` trả sớm với cột ảnh `.h(56.0)` thay hàng `[Ảnh] ↓` 22px, nhưng test headless không được cập nhật (test anh em `img_c_native_bitmap_replaces_placeholder_with_thumbnail` trong cùng binary đã assert đúng `app.height == 56.0` và pass). Không phải regression CPUI 0.4.0 (cao 22/56 do app khai báo `.h(MESSAGE_LINE_HEIGHT)`/`.h(56.0)`; `src/app.rs` `image_row` giữ nguyên so HEAD, drag-i delta app = 0; không cần API CPUI mới, không tự chế). Sửa đúng gốc: chỉ cập nhật assertion trong test đích sang hợp đồng đã được owner duyệt kèm bằng chứng (chiều cao thẻ 56.0 = thay hàng 22px; nút `↓` không còn: `find(Button, "↓").is_none()`; ảnh cao đúng 56.0 bắt đầu tại y của hàng cũ `image.y == arrow.y`; bitmap 2×1 không đổi slot) — không nới/xóa/`#[ignore]` kiểm tra nào, không đổi code app/UI/harness, giữ tên test cho kế nhiệm. Kết quả đích: `cargo test --offline --test toast_headless -- --exact app::tests::headless_rule21_inline_thumbnail_adds_only_decoded_slot` → 1 passed; 0 failed; 233 filtered out; EXIT=0 (log `results/drag-i-cargo-test.log`). Render: không đổi hiển thị, giữ `results/drag-b-render-2400.png` SHA256 `99932e72d763cfdbde29fa42d5f7e6e4437229f78abd5df4de3a82cb6a8e1c47`. **Còn fail 1 test**: `traycrash_tray_open_panel_repeated_opens_never_panic_or_leak`. **GUI Windows thật: NOT_VERIFIED**.

- **drag-j — Sửa gốc test `traycrash_tray_open_panel_repeated_opens_never_panic_or_leak` (7/7 test baseline đã xanh từng test đích; toàn suite chưa chạy)**: fail nguyên gốc `src/app/tests.rs:1647` `assert_eq!(dir.search("").len(), 1)` left `0` right `1` (repro `results/drag-j-repro.log` SHA256 `0fa90e020d09e54f83f931fff685abc02a76dc309d8d9c88379496a3e0e949c0`, `0 passed; 1 failed; 233 filtered out; EXIT=101`). Gốc là lỗi code app (không phải CPUI 0.4.0): `load_contacts_directory_inner` nhánh không có session (`src/app.rs`) gọi `start_load` — vốn `self.node_rows.clear()` (`src/contacts.rs:545`) — rồi `fail_load(NotConnected)` mà không hề fetch, nên mỗi lần mở panel khi chưa kết nối xóa sạch node rows đã seed; `load_contacts_directory_inner` + `start_load` giống hệt từ `6fc917d` (commit đổi test từ mở panel `open_full` sang gọi `load_contacts_directory()` 10 lần), test không liên quan CPUI (chỉ chạy `Directory` state + `AppMsg::LoadContacts`, không render/window/panel CPUI; CPUI 0.3.0↔0.4.0 chỉ đổi partial redraw/present/text/transform/focus/IME + API tray-resident). Sửa đúng gốc trong code app, giữ nguyên assertion/test: nhánh no-session dùng `dir.start_reload_first_page(generation, &self.account)` (giữ node rows, vẫn `begin` → `fail_load(NotConnected)`) thay `start_load`, khớp hợp đồng `fail_load` "already-loaded rows are kept" và nhánh retry no-session; không nới/xóa/`#[ignore]` kiểm tra nào, không sửa `tests.rs`. Kết quả đích: `cargo test --offline --test toast_headless -- --exact app::tests::traycrash_tray_open_panel_repeated_opens_never_panic_or_leak` → `1 passed; 0 failed; 0 ignored; 233 filtered out; EXIT=0` (log `results/drag-j-cargo-test.log` SHA256 `ccffbd3ba5189240d85c144f200faebcbcfb76a15bc97a8d88f3c258f6148ffc`). Không đổi hiển thị/UI → giữ `results/drag-b-render-2400.png` SHA256 `99932e72d763cfdbde29fa42d5f7e6e4437229f78abd5df4de3a82cb6a8e1c47`. **GUI Windows thật: NOT_VERIFIED**.
- **drag-k — Kiểm chứng toàn suite + windows-gnu (KHÔNG sửa code)**: `cargo test --offline` (log thô `results/drag-k-cargo-test.log` SHA256 `74c06113c6cde0cd7706efbe48f2e3d39a024c4eb350c7898afb24c914c846bc`) → **EXIT=0, 571 passed; 0 failed; 3 ignored** — lib 289 pass/0 fail; main bin 16/0; `contacts_cpui_render` 1/0; `drag_b_render` 16/0; `pinfilter_model` 18/0; `toast_headless` 231 pass/0 fail/3 ignored; doc-tests 0. `cargo check --offline --target x86_64-pc-windows-gnu --all-targets` (log thô `results/drag-k-windows-check.log` SHA256 `cbea5188556146a4a41120b432df9bfd3c1dbf56a4333b11315c56bbb47dd868`) → **EXIT=0**, 0 error (chỉ warning cũ), `Finished dev profile ... in 3.51s`. Không đổi hiển thị/UI → giữ `results/drag-b-render-2400.png` SHA256 `99932e72d763cfdbde29fa42d5f7e6e4437229f78abd5df4de3a82cb6a8e1c47`. **GUI Windows thật: NOT_VERIFIED**.

## [0.1.35] — 2026-12-17

### bubble Danh bạ vuông 44×44 + react picker zone/grace/frame5 + nút tải file đính kèm

Gộp một mục cho bản v0.1.35 (Cargo.toml 0.1.35): ba phần Added (file-b) / Changed (bubble show-d) / Fixed (react-b + react-c). **GUI Windows thật: NOT_VERIFIED**.

#### Added — nút tải file đính kèm (file-b)

- **Mọi file đính kèm có href**: engine thêm `Attachment { href, title }` + `Message.attachment`, `parse_attachment` cạnh `parse_media` (src/engine/sse.rs). Nhận `share.file` mọi đuôi (PDF, doc/docx, xls/xlsx, zip/rar, video, audio, file không đuôi), `chat.video`/`chat.voice`/`chat.ecard`/object lạ có href, và `media.kind` file/document/attachment/video/voice/audio. Loại trừ ảnh/gif (giữ đúng 1 nút ảnh, không 2 nút), link, sticker, poll, location, text; href rỗng/thiếu = None (NOT_WIRED, không nút). `size`/`mime` không có trong payload nên không bịa; text row giữ nguyên `[File] <title>`.
- **Nút ↓ 22×22 trong hàng file** (src/app.rs `file_row`): cao bằng dòng text, cạnh row, trước cột action (actions_w=62) hoặc sát lề phải khi nhóm khoá; reserve luôn trừ `22+4+actions_w` nên hover/loading/saved/failed/compact/expanded không giãn row/card/reflow. Rect nút loại khỏi body-click (không toggle đọc/composer/picker); chuột phải no-op; locked group vẫn tải được, react/reply/picker vẫn ẩn; không auto-load, không toggle tự tải ảnh cho file.
- **Trạng thái**: Idle `↓` tooltip "Tải <tên>" → Loading `…` (tooltip "Đang tải … xx%" chỉ khi có Content-Length, bấm lại no-op, disabled) → Saved `✓` tooltip "Đã lưu: <đường dẫn đầy đủ>", bấm lại mở Explorer `/select` chọn file (không chạy file; file mất → về Idle) → Failed `!` tooltip "Tải lỗi: <lý do>. Bấm để thử lại." (lỗi tiếng Việt rõ: hết hạn/HTTP n/cap/timeout/ghi đĩa).
- **Module `src/file_dl.rs`** (thuần thư viện, test Linux): sanitize tên (bỏ path/ổ đĩa, ký tự cấm, tên thiết bị → `_`, ≤120 ký tự giữ đuôi, fallback `tai-lieu`), trùng tên `create_new` `stem (1).ext` … 999, ghi `.part` rồi rename sang đích; đích Downloads qua `FOLDERID_Downloads` (`winutil::downloads_dir`, fallback `%USERPROFILE%\\Downloads`, lỗi rõ, không fallback thư mục cài); fetch HTTPS-only anonymous (không Authorization/Bearer/cookie), validate từng redirect ≤5 hop, cap 100 MiB (Content-Length + stream), connect 10s/tổng 60s, hủy theo card đóng/owner đổi xóa `.part`, tối đa 2 worker, không cache RAM. `FileDownloads` map theo `(account, conversation, message_id, href)`, không serialize.
- Kiểm chứng: `cargo test --lib` 287 pass/0 fail (gồm file_dl 9 + engine attachment 2), `cargo test --test toast_headless file_b_` 6 pass/0 fail, `cargo check --target x86_64-pc-windows-gnu --all-targets` EXIT0; render thật `results/file-b-render-2400.png` (đã tự nhìn: đủ loại PDF/doc/xls/zip/rar/video/audio/không đuôi + idle/hover/loading/saved/failed/locked/compact/expanded, không chồng chữ/cắt nút). **GUI Windows thật: NOT_VERIFIED**; đã commit và bump 0.1.35 ở rel-b, chưa push/tag/release.

#### Changed — Bubble Danh bạ vuông 44×44 (phương án A, show-d; thay mục show-b edge-hover/ticker poll mép — bỏ phụ thuộc edge-hover, watcher không dùng để mở panel)

- **Bubble Danh bạ** (`src/contacts_bubble.rs`, cửa sổ CPUI riêng `contacts-bubble`, 44×44 logical, bo góc r=8, **không tròn**, cùng palette panel: nghỉ nền `0x1c1e20`/viền trắng α0.125/icon danh bạ `0xb3bec7`; hover nền `0x1d3631`/viền teal α0.4/icon `0x79f1d9`, press `0x19191c`; hover/press animation CPUI; tooltip "Danh bạ — bấm để mở"). Vị trí mép trái `x=work.left`, giữa dọc `y=work.top+(work.h−44)/2`, clamp trong work area; physical→logical theo system DPI (monitor âm đúng).
- **State machine** (`src/contacts_panel_state.rs`): `Effect::ShowBubble` (tray bật từ Closed **và** startup persist bật → bubble hiện ngay, panel không mở/nhảy, không load); `Effect::Open` (bấm bubble → panel slide-in 240ms + LoadContacts, bubble ẩn); `Effect::Collapse` (nút **Thu gọn** mới trên header cạnh × — chữ "Thu gọn" + glyph ⌄; Esc; rời chuột 1s → panel ẩn dần, bubble hiện lại, ✓ giữ, không persist; rê lại <1s hủy hẹn thu); `Effect::Close` (× / tắt tray → đóng panel + bubble, ✓ mất, persist closed restart).
- **Bỏ phụ thuộc edge-hover để mở:** watcher poll mép 8px đã gỡ khỏi `run()`; `edge_hover()` còn là no-op; không còn thread ticker mở panel. `src/contacts_edge_watch.rs` giữ file (không dùng để mở panel).
- Kiểm chứng: contacts_panel_state 8/8, contacts_bubble 3/3, toast_headless contacts_b2 9/9 (b2a 6 + b2b 2 + cpui 1), tray 7/7; `cargo check --target x86_64-pc-windows-gnu --all-targets` EXIT0; `cargo build` Windows GNU EXIT0. Render thật từ code CPUI offscreen: `results/show-d-render-2400.png` (đối chiếu mockup A cạnh nhau). **GUI Windows thật: NOT_VERIFIED**.

#### Fixed — picker reaction bấm được thật: vùng hover gộp + grace 300 ms + frame 5 (react-b + react-c)

- Gốc: vùng hover/hit của picker chỉ gồm 6 cell rời (không có vỏ panel 200×30, khe 4 px giữa cell hay cầu nối), và nhánh `entered_other_row` xóa `picker_target` tức thì khi con trỏ rời nút react đi vào khe 4 px — khe này nằm trọn trong rect hàng tin kế (pitch 26 px) — nên bỏ qua grace 300 ms; kèm `action_overlay_rects` bị remove khi `!row_hovered`.
- Sửa: vùng hover gộp = rect nút react thật ∪ vỏ panel picker 200×30 (kể cả 5 khe 4 px giữa 6 cell) ∪ cầu nối (dải nối giữa cạnh gần nhất của nút và vỏ, phủ khe 4 px + chồng 2 px mỗi phía, x = [picker.x, react.right]; picker lật trên tương tự); `picker_pointer_owner` và `zone_hovered` cùng dùng `picker_zone_contains`; retained `react_button_rects`/`picker_panel_rects` không mất khi action overlay bị remove; mọi đường rời zone (kể cả sang hàng khác) đi qua một grace 300 ms với `request_repaint_after`, vào lại zone hủy hẹn; picker đóng khi chọn reaction, bấm lại nút react, hoặc rời zone quá grace. Thêm guard `can_reply` trong `Manager::react_message` (`src/cards.rs`). Giữ dwell 500 ms, grace 300 ms, PICKER_WIDTH 200/HEIGHT 30/GAP 4/SAFE_INSET 8; overlay không reflow, không che header, locked ẩn, react không mở composer.
- Test: unit geometry zone (tâm nút, gap, 4 góc vỏ, khe giữa cell, biên 1 px ngoài, lật trên/dưới); state hover nhóm nhiều tin theo từng bước qua gap/hàng kế/vỏ/cell + bấm ❤️ đúng tin, không composer/expand; rời zone <300 ms còn / >300 ms đóng / vào lại hủy hẹn / vào hàng khác không đóng tức thì; đủ 6 reaction; locked ẩn + guard `react_message`; overlay không reflow; lật trên gần đáy. Render `results/react-b-render-2400.png` từ renderer thật; **GUI Windows thật NOT_VERIFIED**. Không release riêng; gộp duyệt v0.1.35 cùng bubble panel.
- Fix frame 5 (react-c): khi picker reaction đang mở — kể cả trong grace 300 ms — chỉ hàng sở hữu picker (hàng neo) mới được vẽ nút hover react/reply; mọi hàng khác (kể cả hàng đang hover text như hàng 2 trong frame 5) không vẽ hover action buttons/rects, nên không còn hai lớp icon chồng dưới cell 5–6 (`src/app.rs`, `hover_actions_suppressed`). Hết grace/picker đóng thì nút hover của hàng đang hover hiện lại. Vỏ panel picker là nền ĐỤC `theme.secondary.alpha(1.0)` phủ kín 200×30 kể cả mép và khe giữa 6 cell. Test mới `react_c_frame5_picker_grace_hides_other_row_hover_actions_then_restores` (`src/app/tests.rs`); render `results/react-c-render-2400.png` từ renderer thật; **GUI Windows thật NOT_VERIFIED**.
- Fix ổn định test Release (run 50042514878 đỏ `row_actions_hover_permissions_and_quote_target_preserve_draft` dòng 985 "only hovered row exposes ☺" left 0/right 1): sau cú click ☺ gửi reaction mặc định `like` bất đồng bộ, test chờ reaction rời trạng thái Sending trước khi kiểm nút hover của hàng (trước đó runner chậm thấy spinner thay vì ☺/↶). Chỉ sửa test, không nới assert, không đổi hành vi UI (picker mở vẫn ẩn nút hàng khác, hover thường chỉ hàng hover hiện ☺). **GUI Windows thật NOT_VERIFIED**.

## [0.1.34] — 2026-12-17

#### Added — chấm icon thể hiện trạng thái kết nối (icon-b)

- Bốn biến thể icon cùng artwork icon-a, chỉ đổi màu chấm: `zalo-toast-green.ico` (XANH = đã nối/up/live), `zalo-toast-yellow.ico` (VÀNG = đang nối/reconnecting/degraded), `zalo-toast-red.ico` (ĐỎ = mất nối/linkdown/auth denied/lỗi kết nối), `zalo-toast-gray.ico` (XÁM = tắt/chưa chạy/chưa cấu hình); mỗi file đủ 7 cỡ 16/24/32/48/64/128/256. `zalo-toast.ico` làm resource exe tĩnh = bản XÁM (chưa chạy = tắt).
- `src/conn_status.rs` (thư viện, test Linux): map mọi trạng thái thật (`engine::STATUS_CONNECTED/CONNECTING/RECONNECTING/STREAM_SILENT` + tiền tố degraded, `HealthUpdate.state` up/down/needs_login, `LoginUpdate.phase`, phiên dừng có lỗi/ngắt sạch, khởi động chưa có trạng thái) → 4 màu, tooltip giữ thông tin cũ + nhãn ngắn Đã nối/Đang nối/Mất nối/Tắt. `src/tray.rs` đổi icon + tooltip mỗi lần trạng thái đổi qua `Tray::set_icon`; `src/app.rs` cập nhật tracker ở connect/disconnect/status/health/login/session end.

#### Added — gắn biểu tượng khay hiện có vào file exe (icon-a)

- `src/assets/zalo-toast.ico` sinh lại từ `src/assets/generate_icon.py` với 7 cỡ 16/24/32/48/64/128/256 (giữ nguyên byte các cỡ cũ 16/32/48/256, không đổi artwork); runtime `src/app_icon.rs` (`ICO_BYTES`/`parse_ico`) vẫn đọc bình thường, test `app_icon` xanh.
- `build.rs` + `embed-resource` (chỉ khi target Windows) nhúng chính file `.ico` đó thành resource PE `RT_GROUP_ICON`/`RT_ICON` cho cả CI Windows MSVC lẫn cross `x86_64-pc-windows-gnu`; gỡ `src/pe_icon.rs` + `src/assets/pe_icon.s` (cơ chế global_asm chỉ chạy windows-gnu). Không thêm version-info/tính năng khác, không bump version.

#### Changed — Tray "Danh bạ" = công tắc chạy nền panel + rê mép unhide, rời chuột 1s hide (tray-a, addendum owner 07:44)

- Menu chuột phải mục **Danh bạ** là công tắc BẬT/TẮT chạy nền panel: ✓ = đang chạy nền (kể cả khi panel đang ẩn), không ✓ = tắt hẳn; nhãn giữ **Danh bạ** (không đổi theo ẩn/hiện), bấm đảo bật/tắt và lưu bền qua restart (`ZRUST_NOTIFY_CONTACTS_CLOSED`). Mục nằm ngay dưới **Mở Zalo Toast**, thứ tự còn lại giữ nguyên.
- Khi chạy nền (✓): panel mặc định **ẩn**; rê chuột vào mép trái màn hình (vùng dock cạnh panel) → unhide, panel trượt hiện (`Effect::Show`, `winutil::cursor_pos` + `AppMsg::ContactsEdgeHover`). Rời chuột khỏi panel đúng **1 giây** → hide (vẫn chạy nền, giữ ✓, không ghi persist); rê lại vào panel trong <1s → hủy hẹn ẩn. Rê mép lại → unhide lại.
- Khi tắt chạy nền (không ✓): panel ẩn hẳn, rê mép không hiện, không hẹn giờ; chỉ bật lại từ tray. Nút **×** trong panel = tắt chạy nền (bỏ ✓, persist closed), nhất quán với tắt từ tray. **Esc** khi đang hiện = ẩn ngay nhưng vẫn chạy nền (✓ giữ, rê mép hiện lại).
- Tooltip khay ghi rõ: `Zalo Toast — nhấp mở app · chuột phải: Danh bạ (bật/tắt chạy nền · rê mép trái để hiện)`; biến thể thông báo bật/tắt giữ trạng thái bật/tắt + `Ctrl+Shift+M` và vẫn giữ đường chuột phải/chạy nền. Left-click vẫn mở app chính (`TrayOpen`).
- Kiểm chứng: test menu Debug 2 trạng thái ✓/không ✓ (`src/tray.rs`), tooltip (`src/tray_text.rs`), `PanelState` đủ bật→ẩn→mép unhide, tắt→mép không hiện, ×→tắt persist, hide giữ ✓ (`src/contacts_panel_state.rs`), adapter b2a: tray bật→✓+chạy nền, tắt→mất ✓, mép hover→unhide, rời panel 1s→hide, rê lại <1s hủy ẩn, ×→tắt nền, Esc ẩn giữ ✓, restart khớp ✓ (`src/app/contacts_b2a_tests.rs`); b2b slide xanh. Render trình duyệt `results/tray-a-render-2400.png` (menu 2 trạng thái + sơ đồ mép hover unhide + timeline 1s hide; render từ dữ liệu thật, không phải screenshot Windows). GUI Windows thật NOT_VERIFIED.

#### Fixed — cửa sổ chính cao hơn + nhớ vị trí theo monitor (WINPOS-A)

- Lệnh owner 2026-12-17 07:28: cửa sổ chính 720×920 trước đây không đặt vị trí nên hệ thống đặt thấp, đáy bị taskbar che. Nay `winpos::default_geometry` đặt mặc định cao: đỉnh cách work-area top 24 logical px, ngang căn giữa work area monitor đang chọn, đáy (kể cả title bar ước 32 px) ≤ work-area bottom − 16; work area thấp/hẹp thì thu chiều cao/rộng vừa trong sàn `min_size` 430×500, work area nhỏ hơn sàn thì ưu tiên nằm trọn trong work area.
- Nhớ vị trí trước khi đóng: ghi `.env` theo monitor (`ZRUST_NOTIFY_WINDOW_POSITIONS` = JSON map device → x/y/w/h logical, `ZRUST_NOTIFY_WINDOW_MONITOR` = monitor cửa sổ lần cuối) lúc đóng cửa sổ chính (`close_requested` MAIN) và khi Thoát từ tray. Khôi phục ở mọi chỗ mở `Window::MAIN`, kẹp hoàn toàn trong work area monitor đó (4 phía, monitor tọa độ âm, work area đổi/co lại, vị trí lưu ngoài màn hình); monitor không còn thì về mặc định cao trên monitor hiện hành. `main_ui` đọc `Ui::window_position`/`window_monitor` mỗi khung để kẹp lại theo work area logical thật của CPUI và cập nhật vị trí lưu; CPUI pin không có sự kiện move cho app nên không có debounce (chỉ ghi lúc đóng/Thoát). JSON hỏng: `load` báo lỗi, không áp dụng một phần, `save` từ chối ghi đè; file cũ thiếu khóa vẫn nạp mặc định rỗng.
- Kiểm chứng: `cargo test --lib winpos` (5 test) + `settings::` (13 test) xanh; `cargo check --target x86_64-pc-windows-gnu --all-targets` EXIT0; `cargo build --release --target x86_64-pc-windows-gnu` EXIT0 (`results/winpos-a-build.log`); render `results/winpos-a-render-2400.png` đã tự nhìn. GUI Windows thật NOT_VERIFIED.

## [0.1.33] — 2026-12-17

### Added — Panel Danh bạ CPUI thay vỏ Win32

- Panel **Danh bạ** là cửa sổ CPUI thật (named window `contacts-cpui`, 360×720, nền tối, không viền, topmost theo work-area) theo mock-b: header Danh bạ + badge + nút lọc + ×, tìm kiếm, mục Đã ghim dạng thẻ ghim, mục Gần đây dạng danh sách, footer trạng thái. Nút/bề mặt chạy qua đường dữ liệu và handler thật: ghim/bỏ ghim 2 chiều, lọc chưa đọc 2 chiều, tự tải ảnh 2 chiều, tìm kiếm lọc cả hai mục, click dòng chọn hội thoại, Thử lại khi lỗi (body rỗng lỗi và dải lỗi tải trang kế, giữ danh sách đã có).
- **× tắt hẳn:** đóng ngay, ghi `ZRUST_NOTIFY_CONTACTS_CLOSED` vào `.env` để restart không tự mở lại, bỏ ✓ trên tray; không còn dải 4 px/chạm mép. **Tray "Danh bạ" toggle ✓ hai chiều** (đóng/mở phản ánh đúng trên menu khay và persist khi đóng hẳn). **Hide tạm** bằng Esc hoặc rời chuột: chỉ ẩn, giữ ✓, không ghi persist; mở lại qua tray.
- Trượt mở/đóng **240 ms ease-out-cubic** trên `transform + opacity` (`src/contacts_slide.rs` + host), không reflow/không đổi cửa sổ; scrollbar overlay không đẩy hàng (`src/contacts_cpui.rs`).
- Đã gỡ module Win32 `src/contacts_panel.rs`; `contacts_click`/`contacts_dock` giữ lại là pure library. Pin CPUI app giữ nguyên `596e6337e59a7ea6415586b788eb15c9e8e5bb05`.

### Changed

- Dữ liệu panel dùng `Directory` + node pages/SSE như cũ; không đổi endpoint, schema hay đường gửi. Presence chấm xanh trên avatar **NOT_WIRED** (Directory không có presence); hover-reopen sau hide tạm chưa có cơ chế CPUI; **GUI Windows thật NOT_VERIFIED**.

### Kiểm chứng (đợt impl-c1, trước khi chỉnh docs)

- 31 test đích đạt EXIT0: b1 3 + b2a 3 + b2b 3 + lib `contacts_` 22 (`results/impl-c1-b1-tests.log`, `impl-c1-b2a-tests.log`, `impl-c1-b2b-tests.log`, `impl-c1-lib-tests.log`).
- Render thật trùng byte bản đã duyệt so với mock-b: `impl-c1-panel-360.png` = `impl-b2a-panel-360.png`, `impl-c1-scroll-360.png` = `impl-b2a-scroll-360.png`, `impl-c1-hover-360.png` = `impl-a-fix2-hover-360.png` (0 pixel khác, trừ chấm presence NOT_WIRED).
- `cargo check --target x86_64-pc-windows-gnu --all-targets` EXIT0 (`results/impl-c1-windows-check.log`).


## [0.1.32] — 2026-12-16

### Fixed — nút Danh bạ bấm được thật (ghim/lọc/tự tải/Thử lại/thân hàng)

- Ca thật 2026-12-16 14:44: mọi nút panel Danh bạ bấm không phản ứng. Gốc: `zone_at` kiểm `LB_GETITEMRECT == 0` trong khi thành công trả TRUE, lỗi −1 nên mọi click return im lặng; Thử lại bị chặn khi chưa cursor/endpoint; freshness gate so generation sai epoch làm trang danh bạ bị drop. Nay vùng bấm icon/thân hàng riêng, Thử lại tải trang đầu giữ dòng đang hiện (chưa kết nối hiện `Failed(NotConnected)`), endpoint conversations đã deploy canary (1.155 hội thoại thật). Kiểm chứng: Q3 6/6, lib 243/243, windows-gnu exit 0, render trạng thái bấm đã tự nhìn. Hit-test Windows thật NOT_VERIFIED.

## [0.1.31] — 2026-12-16

### Fixed — thẻ "Không kết nối được tới node" không còn kẹt khi đường nối đã hồi phục (LINKDOWN-A)

- Ca thật 2026-12-16 14:06 (v0.1.30): thẻ hệ thống LinkDown vẫn hiện trên chồng toast trong khi tin vẫn vào bình thường lúc 14:05/14:06. Nguyên nhân gốc ở phía app: (1) engine ghép cảnh báo `degraded` (verdict preflight được cache suốt phiên) phía trước `STATUS_CONNECTED`, còn app so khớp chuỗi bằng nhau tuyệt đối nên mọi lần nối lại trên node degraded đều bị bỏ qua và ô link không bao giờ được xoá; (2) health `up` chỉ xử lý ô health, không đụng ô link; (3) tin vào (`deliver_message`) không xoá alert link và `AppMsg::Arrived` không mang epoch. Nay app khớp đuôi `STATUS_CONNECTED` (kể cả dạng đã ghép cảnh báo), health `up` xoá thêm ô link, tin vào trên epoch hiện hành xoá ô link trước khi hiện thẻ (tin của phiên cũ vẫn ack nhưng không xoá alert của phiên mới nhờ epoch gắn vào `Arrived`), và tin lấy qua InteractionState trên epoch hiện hành cũng xoá. Không dùng timeout mù.
- Kiểm chứng: test hồi quy mới `linkdown_clears_on_degraded_connected_and_health_up` (fail trên code cũ đúng assert degraded → pass sau sửa; gồm cả nhánh tin vào + epoch cũ) cùng các test kề (`session_end_and_reconnect_drive_link_alerts`, `repeated_reconnecting_keeps_the_first_start_and_the_snooze`, health, 3 caller của `deliver_message`) xanh; render tươi 2 trạng thái qua renderer thật (`results/linkdown-a-render-linkdown.png` có thẻ lỗi, `results/linkdown-a-render-connected.png` không còn thẻ) đã tự nhìn; `cargo check --target x86_64-pc-windows-gnu --all-targets` exit 0. GUI Windows thật NOT_VERIFIED.


## Unreleased — atom-click-c3

| click-c3 | worker `atom-click-c3` (worker đang làm) — contacts panel B (contacts-g): mục "Đã ghim" nổi trên cùng các thẻ ghim bên nhau với thẻ cao 120px; contacts-h tên neo y+48 và tin cuối neo y+68 kèm hàng icon neo đáy y+86 nên tin cuối đọc trọn và tách hẳn trên hàng icon ở mọi độ dài; mục "Gần đây" dạng danh sách dưới; ô tìm kiếm trên cùng lọc cả hai mục. Cuộn tới cuối Gần đây tự tải trang kế qua cursor (trang đầu nạp khi mở panel), có dòng "Đang tải thêm…"; lỗi tải trang kế chỉ hiện dải "Chưa tải hết danh bạ" + nút Thử lại, không xóa danh sách đã có. Hàng: avatar tròn (ảnh `avatar_url` khi tải được, thiếu/lỗi → chữ cái đầu trên nền màu xác định theo khóa), tên 1 dòng ellipsis, tin cuối 1 dòng ellipsis, giờ, badge chưa đọc, khóa vàng khi `can_reply=false`; ba icon ghim/lọc/tự tải ngay trên hàng (sáng = bật, mờ = tắt, hover hiện tooltip) bấm bật/tắt tại chỗ không mở thẻ; bấm thân hàng mới mở thẻ/lịch sử. Bỏ checkbox "Bấm dòng để bật/tắt lọc". Trạng thái rỗng: đang tải lần đầu, trống thật (hướng dẫn kiểm tra kết nối/tài khoản), lỗi tải phân biệt 404-chưa-deploy với lỗi khác kèm nút Thử lại. Nạp danh sách không phát toast.
Contract bấm Danh bạ (click-b/click-c3): mỗi icon ghim / lọc / tự tải và thân hàng là một vùng bấm riêng — click vào icon đổi đúng tùy chọn đó, click thân hàng mới chọn dòng (mở thẻ/lịch sử). Click icon không phát sự kiện chọn dòng phụ. **Thử lại** khi đã có dòng SSE nhưng chưa có con trỏ (trang đầu chưa bao giờ nạp thành công): tải lại trang đầu và giữ các dòng đang hiện — không xóa danh sách, không phát lại chọn dòng, `is_loading` phải hiện, không im lặng; khi chưa kết nối node, Thử lại trên danh bạ rỗng ghi trạng thái `Failed(NotConnected)` rõ ràng, không treo "Đang tải…". Kiểm chứng: test `clickb_*` (6/6) chạy headless Linux qua `cargo test --test toast_headless`; GUI Windows thật chưa kiểm chứng (NOT_VERIFIED).
M1 (dead button): icon ghim/lọc/tự tải trước đây không bịa đổi state; fix — mỗi icon là vùng bấm tương ứng, state flag của từng icon flip ở next render; retry không session ghi `Failed(NotConnected)` ngay thay vì deadlock loading; rows on-screen + no cursor giữ row và báo failure thay vì no-op. M2 (generation tag): `load_contacts_directory`/`load_next_contacts_page` echo `contacts_generation()` (recorded by directory) instead of `self.epoch`, so a session bound after start_load cannot cause a fresh page to be dropped by `apply_contacts_page`. M3 (debug lock poisoning): debug!() call hoạt động trong try→else block without holding the contacts mutex open (no deadlock with UI repaint); the mutex is never held across a eprintln!/log statement. Full lib regression 243/243 ok; windows-gnu check EXIT_WINCHECK=0; Q3 run26 `cargo test --test toast_headless clickb`: result ok. 6 passed, 0 failed, EXIT=0.

## [0.1.30] — 2026-12-16

### Fixed — test CI Windows đỏ vì hàng nút Cập nhật thành 3 nút (MERGE0130-B)

- CI Windows run 49736365895 (code gộp degraded+traycrash+changelog) fail cả 2 attempt ở bước test release. Nguyên nhân trên Linux tái hiện được: test cũ `settings_render_filterui_g_fullwidth` (`src/app/tests.rs`) vẫn khẳng định nhóm 2 nút "Kiểm tra cập nhật"/"Cập nhật" trải >480px tới mép phải >650, trong khi delta changelog thêm nút thứ ba "Nhật ký thay đổi" vào cùng hàng `w_fill` — 2 nút đầu chỉ còn x0=28..x1=468. Đây là regression của delta gộp (base d7bda4ba chạy test này xanh), không phải nới assertion: nhóm nay gồm cả 3 nút và vẫn giữ nguyên ngưỡng >480/>650 (ý định "hàng nút trải hết chiều rộng" không đổi, chỉ đúng theo bố cục 3 nút thật). Đồng thời test mới `settings_render_changelog_a_button_and_panel` tìm nút "Cập nhật" bằng node đầu tiên cao ≥28px — dưới Segoe UI Windows, heading 18px cùng nhãn có thể cao tới ngưỡng đó và bị nhầm thành nút; nay chọn node rộng nhất như các test settings khác (không phụ thuộc metric font). Không đổi hành vi UI, không bump version.
- Kiểm chứng: full `cargo test --release` trên Linux — lib 231 passed, pinfilter 18 passed, headless 180 passed + 6 fail có sẵn trên base d7bda4ba (đã tách bằng worktree base: `compact_previews_measure_wrapped_unicode`, `dismiss_all_hover_paints`, `expanded_long_history_scrolls`, `first_popup_paint_waits`, `headless_rule21_inline_thumbnail`, `idle_one_line_preview` — fail cả trên base, không thuộc delta gộp) + `settings_render_filterui_g_fullwidth` là lỗi delta duy nhất, đã sửa; không còn fail delta nào. `cargo check --target x86_64-pc-windows-gnu --all-targets` exit 0. GUI Windows thật NOT_VERIFIED.

### Fixed — mở Danh bạ từ system tray không còn tắt chương trình (TRAYCRASH-A)

- Ca thật 2026-12-16 (v0.1.29, Windows thật): chọn **Danh bạ** ở menu khay → chương trình tắt hẳn. Đường đi: `src/tray.rs` `app_message(Menu("contacts"))` → `AppMsg::Contacts` → `src/app.rs` `NotifyApp::update` gọi `contacts_panel::Panel::open_full` (spawn thread Win32 riêng chạy `Window::create/show/run`) + `AppMsg::LoadContacts` tải nền. Ba lỗi trên đúng đường này: (1) `open_full` tạo kênh `(ready, _started)` rồi drop `_started` ngay; worker `show()` xong gọi `ready.send(())` thất bại → `return Ok(())` hủy cửa sổ vừa tạo — panel không bao giờ mở được, lần mở sau đua với pump đã chết. (2) `Window::create` lưu `&mut ui` (địa chỉ stack) vào `GWLP_USERDATA` rồi trả `ui` theo giá trị; sau khi move, wndproc deref con trỏ treo (use-after-move → crash ở lần vẽ đầu). (3) `show()/tick()/refresh()` dùng `?` đẩy mọi lỗi Win32 ra khỏi worker, và avatar được fetch đồng bộ ngay trên luồng vẽ (treo tới 5s/dòng, đọc không giới hạn). Nay: `open_full` giữ receiver và chờ worker báo đã show (timeout 5 giây, lỗi được đưa lên dòng trạng thái "Không mở được cửa sổ danh bạ: …", app sống); `Window` sống trong `Box` nên `GWLP_USERDATA` trỏ vào vùng heap ổn định suốt đời cửa sổ; lỗi tick/refresh thoáng qua được log và thử lại thay vì giết thread; avatar tải nền có giới hạn 8MB/4M pixel, lần vẽ đầu hiện chữ cái đầu; join worker có chặn 5 giây. Chưa kết nối mà mở panel: ghi `Failed(NotConnected)` để panel hiện "Chưa kết nối node" kèm Thử lại thay vì quay "Đang tải…" vô hạn. Endpoint 404/chưa deploy giữ nguyên trạng thái lỗi đã có.
- Kiểm chứng: 4 test replay đúng `AppMsg` của tray (chưa kết nối / endpoint 404 giữ dòng SSE / rỗng thật / có dữ liệu + avatar lỗi, mở lặp 10 lần không panic) + 1 test render trong `src/app/tests.rs` (filter `traycrash` 5/5, contacts cũ lib 23/23 + headless 2/2, degraded 1/1, exit 0, `results/traycrash-a-tests.log`); render tươi `results/traycrash-a-render-panel.png` qua `tests/toast_headless.rs` (`traycrash_render_panel_endpoint_missing_error_state`, đã tự nhìn — dòng "Node chưa có danh bạ — mở lại panel để thử lại" đọc trọn, không cắt/tràn); `cargo check --target x86_64-pc-windows-gnu --all-targets` exit 0 (`results/traycrash-a-windows-gnu.log`). GUI Windows thật NOT_VERIFIED (owner mở lại từ tray sau release).

### Fixed — cảnh báo degraded ghép mẫu lỗi ĐÚNG NHÓM (DEGRADED-A)

- Ca thật 2026-12-16: 19 `failed` là lỗi tải CDN (`SIZE_MISMATCH` / HTTP 400 / HTTP 404 / transport) nhưng cảnh báo degraded hiện mẫu `TOO_LARGE` của nhóm 6 `buffered` — sai nhóm, gây hiểu lầm nguyên nhân. Nay `degraded_warning` liệt kê warn theo nhóm suy từ chính trường của từng mục (`group`/`category`/`kind`/`bucket` nếu có, else token `failed`/`buffered` duy nhất trong `detail`, else trong `check`): `failed` trước, `buffered` sau, nhóm khác theo thứ tự xuất hiện; mỗi nhóm kèm count + mẫu `detail` riêng đầu tiên của chính nhóm đó. Nhóm không mẫu riêng chỉ hiện count kèm "chưa có mẫu riêng" (không bịa/mượn mẫu). Warn không suy được nhóm giữ nguyên văn wording cũ (warn đầu + số còn lại), không nuốt/suy diễn. Verdict `degraded` vẫn kết nối, câu cảnh báo vẫn ghép vào Đang kết nối/Đã kết nối và kết thúc bằng dấu chấm; `unfit`/`INCOMPATIBLE` không đổi.
- Kiểm chứng: test mới `degraded_groups_failed_cdn_and_buffered_samples_separately` (assert nguyên văn ca 19 failed CDN + 6 buffered TOO_LARGE, failed đi với `SIZE_MISMATCH`, buffered đi với `TOO_LARGE`, `TOO_LARGE` không là mẫu của failed) + `degraded_group_without_own_sample_shows_count_only` + `degraded_without_group_keeps_original_wording_verbatim` + test cũ `degraded_warn_stays_visible_in_statuses_and_events_flow` cùng filter `degraded` 5/5, `unfit` 3/3, `unknown_verdict` 1/1 xanh exit 0 trên Linux (`results/degraded-a-tests.log`); render tươi `results/degraded-a-render-degraded.png` qua `tests/toast_headless.rs` (`settings_render_degraded_a_grouped_status`, 1 passed, đã tự nhìn — chữ Việt trọn, tách nhóm rõ, bố cục 1 cột nguyên vẹn, không cần sửa wrap); `cargo check --target x86_64-pc-windows-gnu --all-targets` exit 0 (`results/degraded-a-windows-gnu.log`). GUI Windows thật + endpoint zrust thật NOT_VERIFIED.

### Added — Nhật ký thay đổi trong app (CHANGELOG-A)

- `CHANGELOG.md` ở gốc repo được nhúng vào binary bằng `include_str!` (module `src/changelog.rs`, parse mục `[Unreleased]`/`[x.y.z]`, bỏ ký hiệu markdown `**`/backtick/link giữ chữ, giữ bullet/heading con, chữ Việt nguyên dấu). Nút "Nhật ký thay đổi" cùng hàng với Kiểm tra cập nhật/Cập nhật trong thẻ Cập nhật của Cài đặt và mục cùng tên trong menu khay mở panel riêng cuộn được, có nút ×/Esc đóng; mục phiên bản hiện tại nổi bật nhãn "Phiên bản hiện tại" và tự cuộn tới mục đó khi mở (`Ui::scroll_into_view` của CPUI). Sau cập nhật, lần khởi động đầu tiên tự hiện panel đúng 1 lần: version đã xem lưu bền trong `.env` cạnh exe (`ZRUST_NOTIFY_CHANGELOG_SEEN_VERSION`, ghi ngay khi tự hiện; lỗi ghi không crash/kẹt vòng trong phiên). Không bump version (giữ 0.1.29). GUI Windows thật + endpoint thật NOT_VERIFIED.

## [0.1.29] — 2026-12-16

### Fixed — lỗi unfit bus hiện check fail cụ thể bằng tiếng Việt

- Trước đây cửa sổ cài đặt hiện nguyên câu tiếng Anh chung chung "The node reports an unfit bus…" khi node trả verdict `unfit`, không nói check nào fail. Nay preflight đọc mảng `fitness[]` trong manifest: lỗi `UNFIT` tiếng Việt nêu cụ thể từng mục fail (nhãn tiếng Việt + mã check gốc như `satellite_in_sync`, vệ tinh/tài khoản nếu có, `detail` nguyên văn — mức lag nằm trong detail), tối đa 3 mục + đếm phần còn lại; thiếu `fitness[]` thì câu chung tiếng Việt nêu rõ node không kèm chi tiết. Verdict lạ (`INCOMPATIBLE`) cũng đã Việt hoá kèm verdict gốc.
- `degraded`: vẫn kết nối như cũ; manifest có mục `warn` thì câu cảnh báo nêu warn đầu tiên + số còn lại và được ghép vào trạng thái kết nối nên hiện thật, không bị "Đang kết nối…"/"Đã kết nối…" ghi đè mất. Không warn: giữ nguyên câu "Node báo tình trạng luồng tin đang suy giảm." Dòng trạng thái cửa sổ cài đặt nay wrap toàn hàng thay vì truncate để chữ dài đọc trọn.
- Kiểm chứng: 5 test engine mới (unfit fail/warn/cap 3/thiếu fitness/verdict lạ/cat trạng thái degraded) + 2 test cũ liên quan đều xanh trên Linux; `cargo check --target x86_64-pc-windows-gnu --all-targets` exit 0. Render cài đặt với status unfit/degraded: test `settings_render_unfit_b_statuses` chạy qua harness headless Linux `tests/toast_headless.rs` (`ZRUST_POPUP_RENDER_DIR`, 1 passed) sinh 2 PNG tươi `results/unfit-b-render-unfit.png`/`results/unfit-b-render-degraded.png`, đã tự nhìn — chữ Việt trọn, status wrap trong thẻ Kết nối không cắt/tràn, câu degraded nay kết thúc bằng dấu chấm trước trạng thái kết nối (`…lag 120 bytes. Đã kết nối tới luồng tin của node.`); GUI Windows thật + endpoint zrust thật vẫn NOT_VERIFIED. (unfit-a trước đó khai BLOCKED vì tưởng test chỉ thuộc bin Windows không chạy được trên Linux — sửa ở unfit-b.)

## [0.1.28] — 2026-12-16

### Changed — filterui-g

### Changed — lấp khoảng trống chết nửa phải các thẻ Cài đặt (filterui-g)

- Lệnh owner 2026-12-15 23:51 (screenshot khoanh đỏ 3 vùng trống nửa phải thẻ Kết nối/Cập nhật/Hiển thị): "mấy chỗ trống này chừa cho ai??? sao ko đẩy btn, input lên". Giữ 1 cột dọc 720px + input ghép 2 ô/hàng của filterui-f, KHÔNG chia cửa sổ 2 cột; đẩy nút/input/trạng thái dàn hết bề rộng thẻ và gộp các control liên quan lên cùng hàng: thẻ Lọc — checkbox Lọc thông báo trái, "N tin bị lọc" đẩy mép phải cùng hàng (spacer); thẻ Kết nối — checkbox Cho phép HTTP riêng trái + Lưu .env/Nạp .env dàn phần còn lại cùng hàng, Kết nối/Ngắt kết nối/Quét QR (+Đóng panel QR khi có) một hàng 3 nút w_fill, dòng trạng thái/.env trọn hàng truncate+tooltip; thẻ Cập nhật — Kiểm tra cập nhật/Cập nhật 2 nút w_fill dàn ngang; thẻ Hiển thị — Chuyển màn hình thông báo/Thử thông báo/Ẩn vào khay một hàng 3 nút w_fill (trước là 2 hàng ngắn lệch trái).
- Thẻ co ôm nội dung: đo cùng cách scan hàng pixel (alpha>0 và max RGB>0) trên canvas 720x1600 — filterui-c đóng băng 1327px (hàng 21–1347), filterui-f 971px bật/933px tắt (hàng 19–989/19–951), filterui-g 843px bật/805px tắt (hàng 19–861/19–823); giảm thêm 128px so f cùng bề ngang. Cửa sổ thật thu từ 720x1050 xuống **720x920** (tối thiểu 430x500, cuộn khi thu nhỏ): ~880px nội dung gồm padding chứa trọn ở mặc định gồm cả thẻ Danh bạ khi có dữ liệu headroom; giữ rộng 720px vì nội dung thật (input dài + hàng 3 nút) cần bề ngang này, thu hẹp nữa sẽ cắt nhãn nút 3 hàng. Render tươi `results/filterui-g-render-filter-on.png`/`filterui-g-render-filter-off.png` (canvas 720x1600 như mốc f/c để đo cùng cách); save_render guard nay chỉ cho phép `filterui-g-*`, PNG c/d/e/f không đổi sha256.

### filterui-f

### Changed — cửa sổ Cài đặt 1 cột dọc, input ghép 2 ô/hàng (filterui-f)

- Đính chính owner: gỡ bố cục chia cửa sổ 2 cột 1040px của filterui-d/e; cửa sổ về **1 cột dọc** 720px như baseline filterui-c, các mục xếp dọc (Danh bạ + Lọc thông báo + Kết nối + Cập nhật + Hiển thị). "2 cột" chỉ là ghép cặp ô input ngắn 2 ô trên một hàng: thẻ Lọc ghép **Từ khóa + Tài khoản**, thẻ Kết nối ghép **Account ID + Conversation ID**; ô dài (địa chỉ node, Bearer token) và ô **Hội thoại/nhóm** chiếm trọn hàng.
- Chiều cao cửa sổ 1050px (tối thiểu 430×500, cuộn khi thu nhỏ): đo cùng cách scan hàng có nội dung trên canvas 720×1600, nội dung filterui-c đóng băng 1327px (hàng 21–1347); bố cục f nội dung 971px khi lọc bật (hàng 19–989) / 933px khi lọc tắt (hàng 19–951) — cửa sổ 720×1050 chứa trọn không cần cuộn ở kích thước mặc định.
- Nhãn ngắn + tooltip/placeholder như filterui-d/e giữ nguyên (bỏ đoạn giải thích dài, dòng CPUI/Rust native). Không đổi chức năng/logic: mọi control cũ còn đủ (chip tên/nhóm/ID/account/Xoá, legacy @pin, 3 ô lọc, Lưu/Nạp .env, Kết nối/Ngắt, Kiểm tra/Cập nhật, Chuyển màn hình/Thử thông báo/Ẩn vào khay).

### filterui-d

### Changed — cửa sổ Cài đặt 2 cột, bớt text thừa (filterui-d)

- Cửa sổ cài đặt chia 2 cột (rộng 1040px, tối thiểu 720px): cột trái **Kết nối** (địa chỉ node, Bearer token, Account ID, Conversation ID, Cho phép HTTP riêng, Lưu .env/Nạp .env, Kết nối/Ngắt kết nối, Quét QR); cột phải **Danh bạ + Lọc thông báo + Cập nhật + Hiển thị**. Cửa sổ đổi từ 720×680 sang 1040×680; ở bề ngang 1040px, 2 cột chứa trọn nội dung trong chiều cao cửa sổ 680px không cần cuộn (đo cùng cách scan hàng có nội dung: baseline 1 cột đóng băng 1327px trên canvas 720×1600; sau đổi 2 cột 633px khi lọc bật / 586px khi lọc tắt trên canvas 1040×680).
- Bỏ các đoạn giải thích dài trong thân cửa sổ (giải thích AND của bộ lọc, các dòng .env/token, dòng CPUI/Rust native, dòng đóng cửa sổ chạy nền); chi tiết chuyển thành tooltip (hover chuột) hoặc placeholder trong ô nhập. Nhãn rút gọn: "Từ khóa", "Hội thoại/nhóm", "Tài khoản", "Bearer token", "Cho phép HTTP riêng", "Quét QR". Dòng trạng thái kết nối tiếng Việt và dòng "N tin bị lọc" giữ nguyên dạng ngắn.
- Không đổi chức năng/logic: mọi control cũ còn đủ (chip tên/nhóm/ID/account/Xoá, legacy @pin, 3 ô lọc, Lưu/Nạp .env, Kết nối/Ngắt, Kiểm tra/Cập nhật, Chuyển màn hình/Thử thông báo/Ẩn vào khay).

### filterui-c

### Fixed — chip hội thoại đọc được + câu im lặng tiếng Việt (filterui-c)

- Chip bộ chọn hội thoại ở cửa sổ cài đặt giờ hiện tên hội thoại làm chính khi đã chọn từ **Danh bạ** (lưu riêng trong trường `selected_name`, không vào ô **Từ khóa**), ID làm phụ và nhãn `nhóm`/`cá nhân`: "Chỉ hội thoại: <tên> (nhóm · ID <ID> — <account>)". Chọn từ danh bạ giữ tên; lưu/nạp `.env` giữ tên cùng bộ chọn. `.env` cũ dạng `@pin:` (không có tên) nạp thành chip hiện ID chính + nhãn nhóm/cá nhân. Bấm **Xoá** xoá cả tên và nhãn.
- Câu trạng thái "The event stream went silent — reconnecting." Việt hoá thành "Luồng sự kiện đã im lặng — app đang kết nối lại." Cùng họ trạng thái luồng tin còn lại cũng sang tiếng Việt: "Đang kết nối tới luồng tin của node…", "Đã kết nối tới luồng tin của node.", "Kết nối bị gián đoạn — app đang kết nối lại…", "Node báo tình trạng luồng tin đang suy giảm." Cơ chế reconnect giữ nguyên.

### filterui-b

### Fixed — ô lọc rò mã @pin (filterui-b)

- Chọn một dòng hội thoại trong **Danh bạ** không còn ghi mã `@pin:` vào ô **Từ khóa**; từ khóa do user nhập giữ nguyên. Cửa sổ cài đặt hiện chip "Chỉ hội thoại" kèm nút **Xoá**; bấm **Xoá** để trở về lọc theo chuỗi con.
- `.env` cũ có `@pin:` trong ô từ khóa được nạp thành bộ chọn hội thoại (ô từ khóa trống), khớp chính xác giữ nguyên; lưu lại không ghi `@pin:` vào trường từ khóa.
- Dòng trạng thái node (probe) viết bằng tiếng Việt, nêu rõ app đang làm gì: "Trạng thái node chưa khớp luồng sự kiện — app đang tự đồng bộ lại.", "…vẫn chưa khớp; app đã thử đồng bộ lại — dòng kết nối có thể chưa cập nhật.", "Kiểm tra trạng thái node đang lỗi — app vẫn đang kết nối, nhưng chưa xác nhận được khớp." Khi khớp lại: "Trạng thái node đã khớp lại với luồng sự kiện."
- Nhãn ô lọc ngắn hơn: "Từ khóa (khớp chuỗi con, không phân biệt hoa/thường)", "Cuộc trò chuyện / nhóm — ID hoặc tên", "Tài khoản Zalo (để trống = mọi tài khoản)".
- Hành vi lọc (AND các chiều, substring không phân biệt hoa/thường, khớp bất kỳ tin trong thẻ) không đổi ngoài việc tách bộ chọn hội thoại khỏi trường từ khóa.

### Danh bạ B + thẻ mờ

### Added — danh bạ toàn bộ từ node (contacts-f)

- Mở panel **Danh bạ** nay nạp toàn bộ hội thoại từ node (`GET /v1/accounts/{account}/conversations?limit=100&cursor=…`, phân trang qua `next_cursor`), không chỉ các hội thoại đã có tin trong phiên. Danh sách node không còn bị giới hạn 256; giới hạn này chỉ còn cho phần chỉ-quan-sát-từ-SSE.
- Tin SSE mới vẫn cập nhật hội thoại trùng khóa tại chỗ (tin cuối, số chưa đọc, đưa lên đầu) và hàng chỉ có ở SSE vẫn hiện; nạp trang không phát toast.
- Panel hiện dòng trạng thái tối thiểu khi danh sách rỗng (đang tải / node chưa có endpoint / lỗi mạng / danh bạ trống) thay vì một "Danh bạ (0)" câm lặng; mở lại panel để thử lại. Endpoint thật và GUI Windows chưa được kiểm chứng trên máy thật (NOT_VERIFIED) — endpoint zrust đang triển khai song song, code đúng hợp đồng và test bằng mock/fixture trong nội bộ.

### Added — panel Danh bạ bố cục B (contacts-g)

- Panel Danh bạ theo mockup B: thẻ "Đã ghim" cạnh nhau trên cùng, danh sách "Gần đây" bên dưới, ô tìm kiếm lọc cả hai mục; cuộn tới cuối tự tải trang kế kèm chỉ báo đang tải, lỗi trang kế không xóa danh sách và có nút Thử lại.
- Mỗi hàng có avatar tròn (ảnh khi có, chữ cái đầu khi thiếu/lỗi tải), tên/tin cuối ellipsis 1 dòng, giờ, số chưa đọc, khóa khi không trả lời được; icon ghim/lọc/tự tải trên hàng bật/tắt tại chỗ (tooltip khi rê chuột), bỏ checkbox "Bấm dòng để bật/tắt lọc".
- Trạng thái trống/lỗi rõ ràng theo mockup rỗng (404 chưa deploy phân biệt lỗi khác) kèm nút Thử lại. GUI Windows thật và endpoint thật trên node vẫn NOT_VERIFIED.

### Fixed — thẻ ghim không còn chồng tin cuối với hàng icon (contacts-h)

- Thẻ ghim cao 120px (`PIN_CARD_HEIGHT`), tên neo y+48, tin cuối neo y+68, hàng icon neo đáy y+86: tin cuối (font 11px, kết thúc ~y+79) tách hẳn trên hàng icon ở mọi độ dài — trước đây tin cuối neo y+74 trùng hàng icon y+74 nên bị che cắt phần dưới glyph khi tin đủ dài. Không đổi hành vi khác; kèm test bất biến hình học `pin_card_preview_never_overlaps_icon_row`.

### Fixed — nút/icon trên thẻ mờ theo thẻ (faded-a)

- Thẻ toast đã mờ (chưa hover, thu nhỏ sau 7 giây) trước đây vẫn giữ nút tải ảnh nền đặc đen/teal chói trên nền thẻ nhạt (owner báo 2026-12-15 09:44 +07 "toast mờ nhưng btn mà ko hợp ui"). Nay thẻ mờ thì nút tải ảnh và icon tiêu đề đang bật (ghim/lọc/tự tải) chuyển sang dạng ghost không nền đặc, chỉ còn glyph nhạt cùng tông thẻ nhờ opacity của chính thẻ; hover thẻ hoặc mở rộng thì khôi phục đầy đủ nền như trước. Kích thước nút 22×22, tooltip và mọi hành vi khác giữ nguyên. GUI Windows thật NOT_VERIFIED.

## [0.1.27] — 2026-12-15

### Fixed

- Thẻ hẹp dành thêm chỗ cho tên người gửi ảnh, giữ `[Ảnh] ↓` trên cùng dòng và rút gọn dòng báo tin cũ. Bốn nút tiêu đề vẫn nằm trong thẻ.
- Khi rê chuột lên X, chỉ nút X sáng lên và không hiện chú thích.
- Nút tải ảnh dùng biểu tượng mũi tên xuống khay trên cả thẻ thường và thẻ hẹp.
- Ảnh thu nhỏ thay cả `[Ảnh]` và nút tải sau khi tải thủ công hoặc tự tải. Khi tải lỗi, nút vẫn cho phép thử lại.

## [0.1.26] — 2026-12-14

### Added

- Bấm chuông trên thẻ hoặc trong **Danh bạ** để bật/tắt lọc popup mới, kể cả với nhóm khóa. Trong bảng mở từ khay, chọn **Bấm dòng để bật/tắt lọc** rồi bấm dòng hội thoại. Thẻ đã ghim đang hiện vẫn nhận tin tại chỗ. Ứng dụng lưu lựa chọn theo tài khoản và hội thoại vào `toast-filters.json` cạnh `.env`.

### Changed

- Ba nút ghim, lọc và tự tải ảnh trên tiêu đề chỉ hiện biểu tượng. Tên hội thoại dài được rút gọn để số tin và giờ vẫn nằm trên cùng một dòng.

### Fixed

- Khôi phục dòng `Tên người gửi: [Ảnh]` với nút **↓** ngay bên cạnh, cao bằng dòng chữ và không chiếm chỗ trên tiêu đề. Bấm trái để tải một ảnh, bấm phải để bật hoặc tắt tự tải cho hội thoại. Trạng thái tải và lỗi hiện trên cùng dòng. Bấm lại để thử lại khi gặp lỗi.
- Tách vùng bấm **↓** và **Trả lời** để tránh mở nhầm ô trả lời khi tên người gửi dài.
- Giữ ảnh chưa tải có chú thích trên một dòng khi thẻ thu gọn được đặt ở chế độ xem trước một dòng. Mở rộng thẻ để xem chú thích.

## [0.1.25] — 2026-12-14

### Added — Tự tải ảnh theo hội thoại (imgbudget-c)

- **Tự tải ảnh** mặc định tắt. Nút **Tự tải ảnh** chỉ hiện khi lịch sử trên thẻ có ít nhất một tin nhắn chứa nội dung đa phương tiện. Bấm **Tải** để tải một ảnh mà không bật tự tải. Bật ngay trên thẻ để tải các ảnh còn thiếu, kể cả trong nhóm khóa. Tắt để hủy các lượt tải đang chờ của riêng hội thoại đó.
- Ứng dụng tự lưu lựa chọn theo tài khoản và hội thoại vào `image-prefs.json` cạnh `.env`. Nếu tệp hỏng, ứng dụng báo lỗi và tắt tự tải.

### Changed — Tắt hết (imgbudget-b)

- **Tắt hết** hủy các yêu cầu tải ảnh đang chờ của thẻ bị tắt và bỏ qua kết quả về muộn của lượt tải dở, không lưu vào cache. Thẻ đang gửi và ảnh của chúng, cảnh báo, ảnh đã lưu theo giới hạn 32 MiB và cửa sổ xem ảnh đang mở đều được giữ nguyên. Ảnh trong tin mới tuân theo tùy chọn của từng hội thoại.

### Changed — bộ nhớ ảnh (imgbudget-a)

- Ảnh giải mã và bitmap dùng chung cache 32 MiB theo LRU, giữ ảnh đang hiển thị. Thumbnail trên thẻ tối đa 768 px cạnh dài, giữ tỉ lệ và vị trí. Viewer vẫn dùng ảnh gốc, chỉ giữ ảnh vượt trần trong lúc xem.

### Added — danh bạ (contacts-a)

- Thêm **Danh bạ** vào menu khay hệ thống. Bảng ở cạnh trái tự thu khi chuột rời, hiện lại khi chạm dải mỏng và thu ngay bằng **Esc**. Tìm trong tối đa 256 hội thoại gần nhất từ node trong phiên theo tên, ID, tài khoản, loại cá nhân/nhóm hoặc trạng thái khóa trả lời khi có. Chưa xác định được endpoint danh bạ đầy đủ hay trường ảnh đại diện.
- Chọn một dòng để lọc toast chính xác theo tài khoản, ID hội thoại và loại cá nhân/nhóm. Mã `@pin:` thay từ khóa cũ và được lưu cùng bộ lọc vào `.env`. Xóa mã để lọc thủ công theo chuỗi con. Bỏ chọn **Lọc thông báo** để tắt.

### Fixed — danh bạ (contacts-b)

- Khi SSE cá nhân không có tên hội thoại (`thread.name` bằng ID), danh bạ hiển thị và tìm được theo `sender`; tên hội thoại thực không bị thay thế.
- Giữ trạng thái khóa đã biết khi hội thoại rời giới hạn 256 dòng rồi quay lại mà thiếu `can_reply`. Chỉ `can_reply=true` rõ ràng mở khóa; nhóm khóa vẫn không có tương tác.
- Bảng danh bạ trượt bằng cách dịch nội dung trong layout cố định bị clip theo cửa sổ, không co ô tìm kiếm/danh sách. Giữ dock trái full-height work area, dải mở lại, không lấy focus, Esc ẩn ngay và không tràn màn hình kế bên.
- Giới hạn giữ nguyên: tối đa 256 hội thoại gần nhất từ luồng tin trong phiên; chưa có endpoint danh bạ đầy đủ hoặc trường avatar được xác nhận.

### Added — ghim hội thoại và lọc toast (pinfilter-a)

- Contract ghim/bỏ ghim bằng nút trên header card, lưu trạng thái qua settings `.env`: card ghim đứng trước card thường, không tự shrink sau 7 giây, không bị cap stack 5 đẩy đi; tin mới cùng hội thoại cập nhật card ghim thay vì tạo bản sao. Bỏ ghim trở lại quy tắc thông thường; không lưu history/nháp qua restart.
- Contract bộ lọc hiển thị có công tắc và điều kiện từ khóa/conversation-nhóm/account, lưu bền `.env`. Các chiều kết hợp AND, chiều rỗng không hạn chế; keyword trên từng tin lịch sử, conversation/nhóm trên ID hoặc tên, account trên ID dùng substring không phân biệt hoa/thường. Chỉ hàng khớp hiện và đếm tin bị ẩn; không có công tắc riêng direct/group. Không thay subscription hoặc quyền backend.
- Tin không khớp được giữ trong phiên, ẩn khỏi card và có số đếm tin bị lọc riêng với overflow; tắt lọc khôi phục trong cap năm card thường, phần dư giữ trong RAM và trở lại khi có chỗ hoặc thu hẹp lọc. Ghim không vượt lọc, không mất ghim khi bị ẩn. Alert sức khỏe không chịu bộ lọc tin nhắn.
- Giữ luật toast 18–22: ghim trên header, overlay action/picker trong body, không che header, không reflow hoặc reserved lane; nhóm khóa không react/reply/composer. Không đổi viewer một bề mặt.
- **Giới hạn:** các mục pinfilter-a mô tả semantics dự kiến, không phải bằng chứng implementation đã pass. Đợt docs không chạy code/tests/build; Linux/headless/cross-check không chứng minh Windows UX. Còn chờ nghiệm thu Windows thật về header/timer/stack, lọc–đếm–khôi phục, restart và overlay/locked/DPI. Chi tiết tại SPEC và README; không bump version hoặc release trong đợt này.


**Kết quả pinfilter-c trên Linux.** Cả 36 kiểm thử đều đạt, gồm `locked` 5/5 (luật 22), luật 18–21 4/4, model/persistence 14/14, renderer/pin-timer/preferences 4/4 và settings 9/9. Lệnh `cargo check --offline --target x86_64-pc-windows-gnu -j 1 --all-targets` trả về mã 0. Trước khi sửa, `rd_a_locked_message_remains_readable_and_unknown_remains_replyable` dừng ở assertion `popup_size` vì môi trường headless thiếu vùng làm việc. Sau khi `settle` dùng vùng làm việc mô phỏng, các assertion giữ nguyên và đều đạt, kể cả kiểm tra tin bị khóa vẫn đọc được và tin có trạng thái `unknown` vẫn trả lời được. Baseline được monitor thu sau khi worker bắt đầu (2026-12-13T02:39:14.552541+00:00), không phải pristine/pre-pinfilter; bằng chứng này không đủ chứng minh lỗi tồn tại trước pinfilter hoặc loại trừ regression pinfilter. Bộ đếm là số tin lịch sử bị lọc (kể cả trong card còn tin khớp), không phải số thẻ ẩn; snapshot chỉ hiện hàng khớp. Tắt lọc khôi phục trong cap 5 card thường (card ghim không tính vào cap); phần dư giữ trong RAM và tính vào overflow, trở lại khi có chỗ hoặc thu hẹp lọc, không tạm vượt cap. Ghim/lọc tự lưu chỉ preferences, không tự ghi credential đang sửa trên form. Xem `results/pinfilter-c.evidence.log` trong workspace của job. Windows UX thật vẫn chờ owner nghiệm thu.

## [0.1.24] — 2026-12-13

### Fixed — trình xem ảnh một bề mặt (imgview-a)

- Bỏ floating panel/header/nút đóng lồng; chỉ còn title bar và nút đóng OS. Ảnh fit, giữ tỉ lệ và căn giữa theo content viewport cả khi resize; cửa sổ mở theo tỉ lệ ảnh, trần 85% work area và 1100×800 logical px thay cho 900×700 cố định.
- Esc hoặc nhấn vùng ngoài ảnh đóng viewer. Kéo URL trực tiếp từ ảnh qua `drag_out`, không còn hàng nút xuất liên kết riêng; không đóng khi thả sau thao tác kéo.
- Bổ sung regression hình học portable và renderer headless: tâm/fit, không card/header/nút lồng; Windows UX thật còn chờ owner nghiệm thu.

## [0.1.23] — 2026-12-12

### Fixed — nhóm khóa hết cold-miss can_reply + CPUI 0.3.0 (tag `v0.1.23`, commit `048d6031`)

- **can_reply chủ động hỏi node:** tin đầu của kết nối mới trong nhóm khóa không còn fail-open chờ advisory bất đồng bộ — client hỏi `POST /v1/accounts/{id}/interaction-state` (zrust 0.27.0) khi advisory chưa biết; `can_reply=false` ẩn react/reply và đóng composer đang mở. Regression: hai tin lạnh trong nhóm khóa, hover tin đầu không có nút/composer.
- **CPUI 0.3.0:** tray + single-instance qua `cpui-desktop` (thay Win32 tự viết; balloon giữ đường Win32 tối thiểu vì crate chưa có API balloon/badge), phím tắt toàn cục Ctrl+Shift+Space / Ctrl+Shift+M (mute), tooltip 320px, progress cho media/updater, xem ảnh floating panel (Esc đóng), steps cho QR login, kéo-thả file/text vào composer, font inheritance. Headless test `cpui-test` cho các luật overlay/can_reply/composer.
- Giới hạn ghi rõ: nghiệm thu Windows thật vẫn của chủ sở hữu; commit message release bản này và 0.1.22 bị tái dùng nguyên văn của 0.1.21 (lỗi quy trình, nội dung mục này lấy từ diff tag).

## [0.1.22] — 2026-12-12

### Added — load ảnh trong toast, luật 21 (tag `v0.1.22`, commit `6ac49ad9`)

- Thumbnail ảnh trong card: chiều cao trần, giữ chỗ theo tỉ lệ khung hình nên tải xong không reflow, lazy load, cache phiên, placeholder + trạng thái lỗi rõ ràng không vỡ layout.
- Click ảnh xem lớn trong card, Esc đóng; thu nhỏ sau 7 giây về một dòng mô tả. Nhóm khóa xem ảnh được nhưng không react/reply.
- Ảnh lấy trực tiếp từ CDN Zalo qua `media.href` (https, không gửi Bearer tới CDN, trần 8MB).

## [0.1.21] — 2026-12-12

### Fixed — overlay không vẽ lên header, luật 18/19/20 (tag `v0.1.21`, commit `d5dbdb9c`)

- Cụm nút hover + picker reaction clip/clamp/flip trong BODY của card dưới header, không bao giờ giao header; tin bị header che thì ẩn nút/picker (luật 18).
- Card ngắn một dòng: picker chồng text trong body tạm thời như tooltip, không giãn card (luật 19).
- History mở rộng mở ở đuôi tin mới nhất (luật 20); hover chuyển nút theo hàng dưới con trỏ; hàng fulltext khổng lồ giữ nút trong body.
- CI xanh lib 151 + app 137.

## [0.1.20] — 2026-12-11

### Changed — tách đọc/trả lời + composer thanh gọn, luật 16/17 (tag `v0.1.20`, commit `d40a0de3`)

- Click thân tin mở rộng đọc tại chỗ (toàn văn, cuộn trong card, easing), không mở composer; chỉ nút reply overlay mới mở composer. Esc/click ngoài đóng composer trước, gấp đọc sau.
- Composer thiết kế lại thành footer thanh gọn 2 dòng dưới history: quote chip một dòng có nút hủy, input + nút gửi cùng hàng cùng chiều cao, tin gốc hiện phía trên không reflow, trượt+mờ khi mở/đóng, input tối đa 3 dòng rồi cuộn trong.
- CI xanh lib 151 + app 130; nghiệm thu hình ảnh Windows chờ chủ sở hữu.

## [0.1.19] — 2026-12-11

### Fixed — updater retry khi body treo (tag `v0.1.19`, commit `7df446ab`)

- Kiểm tra cập nhật có thể chết `read/body TimedOut` khi body treo hoặc bị cắt: thêm một lần retry có giới hạn trên kết nối mới cho lỗi transient TimedOut/UnexpectedEof, lỗi kèm telemetry framing/nhận/thiếu/thời gian, kiểm deadline trong lúc tải, ngân sách toàn thao tác 120 giây.
- Nguyên nhân gốc trên đường mạng của chủ sở hữu vẫn chưa xác nhận — ghi rõ, không kết luận.

## [0.1.18] — 2026-12-11

### Fixed — advisory can_reply tươi cho nhóm khóa (tag `v0.1.18`, commit `2dfda58c`)

- Card nhóm khóa có thể giữ nút react/reply vì advisory `can_reply` bị ghim vào envelope lúc tin đến: tin đầu cold-miss fail-open vĩnh viễn. Nay replay có advisory tường minh cập nhật card đang hiển thị, manager cache advisory theo hội thoại cho card hiện tại và tương lai (chưa biết vẫn fail-open — giới hạn này đóng ở 0.1.23).
- CI xanh lib 130 + app 119.

## [0.1.17] — 2026-12-11

### Fixed — picker căn giữa icon + hàng tin gọn (tag `v0.1.17`, commit `01becabf`)

- Icon picker reaction căn giữa trong ô đều 30px (spacing picker-local 0 + căn giữa hai trục; padding nút Medium của CPUI từng bóp nội dung còn 2px). Picker clamp vào giao card∩viewport và lật theo rect hàng đầy đủ nên không che dòng tin đang hover.
- Nhịp hàng tin 40px → 26px (line-height 22px ở font 17, gap 4).
- CI xanh engine 121 + app 116.

## [0.1.16] — 2026-12-11

### Changed — overlay nổi toàn bộ + reply mention + updater rõ lỗi (tag `v0.1.16`, commit `65a95bb6`)

- Nút react/reply khi hover, picker reaction và composer reply là overlay nổi thuần: không tăng chiều cao hàng, không reflow text, neo dòng đầu, easing, clamp/flip viewport.
- Reply nhóm kèm quote và mention chủ tin. Lỗi updater nêu đúng GitHub và giai đoạn hỏng thay vì đổ cho node; status/redirect xử lý trước body.
- Viewport history đo qua flow wrapper (scroll rect CPUI không đăng ký).
- CI xanh engine 121 + app 108.

## [0.1.15] — 2026-12-11

### Fixed — reconnect vô hạn + khoảng cách dòng + can_reply client (tag `v0.1.15`, commit `adb499d3`)

- Vòng reconnect client từng hữu hạn (MAX_RECONNECTS=8): mất link quá 8 lần thử là chết hẳn tới khi nối tay. Nay reconnect vô hạn có backoff; thăm dò 60 giây hồi sinh được worker đã chết.
- Nhịp hàng tin 46px (lane hành động 40px + gap 6px, hồi quy đợt HF) được rút gọn.
- Phía client xử lý advisory `can_reply=false` của nhóm khóa (ẩn react/reply/composer) thay vì fail-open như trước.

## [0.1.14] — 2026-12-10

### Fixed — chiều cao card/hover jitter, kèm probe chẩn đoán (tag `v0.1.14`, commit `ad619b46`)

- Đợt HF sửa hover jitter: nút react/reply hiện khi hover không còn làm card nhảy chiều cao giật cục, chuyển động kích thước có easing, neo dòng đầu.
- Tag đặt trên commit probe chẩn đoán `card_height` (đo 274.63px so với kỳ vọng 257.5px, +17.13px) dùng hook `cfg(test)` in số layout/animation trung gian trên CI Windows; không đổi logic production, assertion giữ nguyên. Ghi rõ để không hiểu nhầm bản này là bản sửa cuối của `card_height`.

## [0.1.13] — 2026-12-10

### Added — client tự kiểm, không chỉ đợi tín hiệu từ bus (lệnh của chủ sở hữu 2026-12-10)

- **Công tắc người chết trên luồng SSE:** node gửi keepalive mỗi ~15s, nên engine nay đặt hạn im lặng 45 giây cho luồng sự kiện — 45s không có bất cứ dữ kiện nào là kết luận kết nối đã chết lặng (socket nửa mở, peer treo), tự xé và nối lại ngay thay vì chờ TCP phát hiện (trước đây hạn đọc là 24 giờ). Trạng thái status có dòng riêng "stream went silent".
- **Thăm dò đối chiếu sự thật gốc:** mỗi 60 giây khi đang stream, engine đọc lại khối `connection` trong manifest trạng thái của node và đối chiếu với health cuối cùng bus đã giao: lệch nhau (node báo down/needs_login mới hơn, hoặc app chưa nhận được health nào mà node đang down) thì ép resubscribe để snapshot phát lại đồng bộ app — tối đa 2 lần ép liên tiếp nếu vẫn không hội tụ, tránh churn. Thăm dò hỏng chỉ ghi status, không dựng alert: luồng sự kiện mới là thẩm quyền về trạng thái link, HTTP chết thì luồng cũng chết theo.

### Fixed — ba rủi ro đã dự đoán trong thiết kế alert (làm hết theo lệnh 2026-12-10)

- **Alert bị chồng thẻ đẩy khuất:** alert nay ghim phía TRÊN vùng cuộn của chồng thẻ thay vì nằm trong cột cuộn — chồng thẻ đầy 5 thẻ không còn đẩy alert ra khỏi tầm nhìn; chiều cao alert đo riêng và cộng vào kích thước cửa sổ như trước.
- **Snooze hết hạn khi app chỉ nằm ở tray:** thêm luồng ticker theo lịch thức của Manager — snooze vừa hết hạn là chọc bus ngay, cửa sổ popup tự mở lại nếu điều kiện lỗi còn đó (trước đây chỉ có đồng hồ repaint khi popup đang mở mới bắt được mốc này).
- **Reconnect lặp lại phá snooze + đặt lại mốc bắt đầu:** `STATUS_RECONNECTING` về theo từng vòng thử lại của CÙNG một đợt mất link từng chế `since` mới mỗi lần, khiến Manager coi là đợt mới (mất snooze, đồng hồ tính lại từ đầu). Nay app tái dùng `since` đã ghi trong ô alert link cho cùng tài khoản; Manager có thêm `slot_alert` để đọc ô thô. Test hồi quy ở cả hai lớp.

## [0.1.12] — 2026-12-10

### Added — quét lại QR đăng nhập ngay từ client (lệnh của chủ sở hữu 2026-12-10)

- Cửa sổ chính (nhóm Kết nối) có nút **"Quét QR đăng nhập lại"**: bấm là node khởi phiên đăng nhập QR trong serve (route mới `POST /v1/accounts/{id}/login-qr`, năng lực `account.login` phía node), tiến trình về qua bus bằng event `login_progress` và panel QR hiện ngay trong cửa sổ chính — ảnh QR đi trong phong bì sự kiện, đếm ngược 100s, hết hạn thì mã mới thay tại chỗ, các pha quét/xác nhận/thành công/thất bại đều có dòng trạng thái riêng. Không gửi ảnh qua chat, không đường file (đúng hướng QR-LOGIN-SPEED §2A đã chốt phía node từ 2026-12-01).
- Engine đăng ký thêm type `login_progress` (namespace state đổi theo — app tự bắt đầu vùng nhớ phát lại mới), thêm `Session::start_login`/`login_state` và callback `on_login`; đăng nhập xong thì listener của node tự nhận phiên mới, health `up` về theo đường sẵn có.

### Fixed — hover alert hết chớp giật + sửa chữ "không kết nối từ" (chủ sở hữu báo 2026-12-10)

- **Chớp giật khi hover:** lần nở chi tiết làm cửa sổ đổi chiều cao, tín hiệu hover thô nhấp nháy theo, alert phóng to/thu nhỏ liên tục. Thêm trễ thời gian hai chiều: hover liên tục 120ms mới nở, rời liên tục 400ms mới thu (kèm `request_repaint_after` canh đúng mốc) — nhấp nháy bị hấp thụ hết.
- **Chữ:** chi tiết hover và dòng trạng thái cửa sổ chính đổi "mất từ"/"MẤT KẾT NỐI từ" thành "không kết nối từ"/"KHÔNG KẾT NỐI từ" theo đúng chữ chủ sở hữu; "Tổng thời gian mất" thành "Tổng thời gian không kết nối". Câu nghỉ một câu "Mất kết nối Zalo" giữ nguyên như đã chốt.

## [0.1.11] — 2026-12-10

### Fixed/Changed — alert: hover mở chi tiết + hết bị bóp chiều ngang (lệnh của chủ sở hữu 2026-12-10)

- **Chiều ngang:** cửa sổ popup lấy bề rộng từ độ mờ (dim) của chồng thẻ — chồng rỗng (chỉ có alert, không có thẻ tin) cho dim 1.0 nên cửa sổ co còn 190px, bóp alert lại đúng như ảnh chủ sở hữu chụp. Nay hễ có alert hiển thị thì `popup_dim()` ép 0: alert luôn đủ 380px như các toast khác, không bao giờ bị dim.
- **Hover mở chi tiết:** alert ở trạng thái nghỉ vẫn đúng một câu; rê chuột vào thì nở tại chỗ xuống dưới (nút ✕ không xê dịch) hiện đủ thông tin — tài khoản, mất từ HH:MM, đã bao lâu, lần thử, lỗi cuối (bẻ dòng) cho health; node URL + hướng xử lý cho họ link; tổng thời gian mất cho thông báo hồi phục. Hover theo luật đã chốt của app (rect ±30px dọc) để lần nở không tự làm rớt hover. Có test cho luật ép bề rộng.

## [0.1.10] — 2026-12-10

### Added — gói alert đầy đủ theo thiết kế chốt 2026-12-10 (không còn vá từng ca)

- Chủ sở hữu chốt nguyên tắc: tính hết các ca lỗi và thiết kế trước một lượt. Gói này bổ sung họ alert **link (app↔node)** còn thiếu và luật ưu tiên giữa các alert:
- `src/cards.rs`: Manager giữ hai ô alert — health (Down/NeedsLogin/Recovered) và link (LinkDown/AuthDenied) — hiển thị theo độ ưu tiên AuthDenied > LinkDown > NeedsLogin > Down > Recovered; snooze tác động lên alert đang hiển thị. `AlertKind` thêm `LinkDown`/`AuthDenied` + `priority()`/`is_link()`.
- `src/app.rs`: engine thêm hằng `STATUS_RECONNECTING`; stream rớt vào vòng reconnect → alert "Không kết nối được tới node" (có heartbeat như Down); stream chạy lại → xoá ô link; phiên kết thúc có lỗi → 401/403 dựng alert đỏ "Node từ chối đăng nhập", lỗi khác dựng LinkDown; kết thúc sạch không dựng gì. Hai câu mới cũng theo luật một-câu-tĩnh, chi tiết ở cửa sổ chính.
- Phía node (zrust, bản chưa phát hành): listener chết cứng được serve phát thay health `down` tổng hợp (`listener_stale`) — app không cần thay đổi, alert "Mất kết nối Zalo" hiện như thường.
- Kiểm chứng: lib test 101/101 tại chỗ (thêm test ưu tiên/snooze-đúng-ô và test phiên cho alert link), `cargo check --target x86_64-pc-windows-gnu --all-targets` sạch; hình thức thật trên Windows do chủ sở hữu nghiệm thu.

## [0.1.9] — 2026-12-10

### Changed — alert health rút gọn thành một câu + nhịp heartbeat (lệnh của chủ sở hữu 2026-12-10)

- Chủ sở hữu xem bản 0.1.8 thật trên Windows và chốt: bản alert chi tiết (tài khoản, giờ mất, đồng hồ chạy, số lần thử, lỗi cuối kèm URL tràn, hai nút) là "xấu" và "ghi gì lắm thế" — toast lỗi chỉ cần **một câu ngắn gọn**.
- `src/app.rs`: `alert_ui` giờ là một hàng duy nhất — biểu tượng mức độ + đúng một câu ("Mất kết nối Zalo" / "Phiên Zalo đã hết hạn" / "Đã kết nối lại Zalo") + nút ✕ (snooze 15 phút với alert lỗi, tắt với thông báo hồi phục). Bỏ toàn bộ khối chi tiết, hàng nút "Mở ứng dụng"/"Để sau", đồng hồ elapsed và nhịp repaint 20 giây của nó. Chi tiết (tài khoản, từ HH:MM, lỗi cuối) vẫn ở dòng trạng thái trong nhóm Kết nối của cửa sổ chính. Logic Manager (alert độc lập, snooze giữ qua refresh, hồi phục tự hết hạn) không đổi.
- Theo gợi ý của chủ sở hữu, riêng alert **Mất kết nối Zalo** có animation **heartbeat**: biểu tượng ⚠ và viền pulse theo chu kỳ 1,2 giây hai nhịp (mạnh–nhẹ–nghỉ) qua `heartbeat_alpha` — nghĩa "vẫn đang thử lại"; alert phiên hết hạn (trạng thái cuối) và thông báo hồi phục đứng yên. Có test cho envelope nhịp.

## [0.1.8] — 2026-12-09

### Changed — health chuyển từ "thẻ hệ thống" sang alert lỗi riêng (lệnh của chủ sở hữu 2026-12-09)

- Chủ sở hữu chốt: mất kết nối Zalo là một **lỗi**, phải có UI toast alert/error riêng — không bọc thành thẻ tin nhắn giả trong chồng thẻ tin như 0.1.7.
- `src/cards.rs`: bỏ hẳn cơ chế thẻ hệ thống (`Card.system`, `show_system`/`clear_system`); thêm ô **alert độc lập** trong Manager (`Alert {account, kind, since, attempt, last_error, downtime_ms, snoozed_until_ms, expires_ms}`, `AlertKind::{Down, NeedsLogin, Recovered}`) — không phải card, không tính vào quota MAX_CARDS, không bị luồng tin đẩy văng, lệnh Tắt hết không đụng tới. `set_alert` làm mới tại chỗ cho cùng một đợt mất kết nối và giữ nguyên snooze đang chạy; `snooze_alert` ẩn 15 phút; `alert(now)` tự thu hồi thông báo hồi phục đã hết hạn.
- `src/app.rs`: khối alert vẽ ghim trên cùng chồng toast bằng surface thẻ nhưng viền/màu theo mức độ (warning cho Down, danger cho NeedsLogin, success cho Recovered), có đồng hồ thời gian mất chạy trực tiếp, số lần node thử lại, lỗi cuối; nút của alert là nút xử lý lỗi — "Mở ứng dụng" và "Để sau" (✕ trên alert lỗi = Để sau; ✕ trên thông báo hồi phục = tắt). `up` sau một đợt down thay alert lỗi bằng thông báo hồi phục xanh "ĐÃ KẾT NỐI LẠI" kèm tổng thời gian mất, tự tắt sau 8 giây. Dòng trạng thái trong nhóm Kết nối giữ nguyên. Cửa sổ popup mở cả khi chỉ có alert mà không có thẻ tin nào.
- Kiểm chứng: lib test 100/100 (3 test alert mới thay test thẻ hệ thống), `cargo check --target x86_64-pc-windows-gnu --all-targets` sạch; hình thức thật trên Windows do chủ sở hữu nghiệm thu.

## [0.1.7] — 2026-12-09

### Added — app tiêu thụ tín hiệu sức khỏe kết nối của node (CONNECTION-HEALTH)

- Bối cảnh: 2026-12-09 node huunam mất kết nối Zalo ~80 phút (listener rơi vào vòng lặp reconnect/decode_error) mà app vẫn báo "đã kết nối" — vì đường app↔node không đứt, còn sức khỏe kết nối Zalo của tài khoản thì không hệ thống nào phát. Chủ sở hữu chốt nguyên tắc: thằng giữ kết nối tự phát tín hiệu, không watchdog. Phía node (zrust) đã phát event bus `health` khi chuyển trạng thái; đợt này là phía app tiêu thụ.
- `src/engine`: subscription đổi `types=message` → `types=message,health` (namespace state đổi theo, phiên bản state cũ tự bị bỏ); `handle_frame` dispatch event `health` sang callback mới `HealthUpdate {account, state, since, attempt, last_error, downtime_ms}` thay vì bỏ qua như mọi event không phải `message` trước đây; payload health hỏng thì bỏ qua nhưng vẫn acknowledge như các lớp frame khác. `Session::run` nhận thêm `on_health: Option<…>` theo đúng khuôn `on_status`.
- `src/cards.rs`: thêm loại thẻ hệ thống (`Card.system`) — `Manager::show_system` (một thẻ duy nhất, gọi lại thì làm mới nội dung), `clear_system`; thẻ hệ thống không gộp hội thoại, và lệnh tắt hết giữ lại thẻ hệ thống cùng thẻ đang gửi (nó thuộc trạng thái node, không thuộc luồng tin người dùng đang dọn).
- `src/app.rs`: `AppMsg::Health` theo epoch; `down` → hiện thẻ hệ thống "Mất kết nối Zalo từ HH:MM…" bền tới khi hồi phục + dòng trạng thái tài khoản trong nhóm Kết nối ("Zalo (huunam): MẤT KẾT NỐI từ …"); `up` → gỡ thẻ, dòng trạng thái về "đã kết nối". Thẻ hệ thống không có nút react/reply và không có composer. Ngắt kết nối/dừng phiên thì xoá trạng thái health (đường app↔node đã có tín hiệu riêng của nó).
- Test mới: engine `health_frames_dispatch_to_health_callback_not_message` (down/up parse đúng, payload hỏng bị bỏ qua), cards `system_card_is_single_refreshed_by_reshow_kept_by_bulk_dismiss_and_cleared`, app `health_down_raises_system_card_and_up_clears_it` (kèm epoch cũ bị bỏ qua). Kiểm chứng tại chỗ: `cargo check --all-targets` cho đích windows-gnu sạch; test chạy thật trên CI Windows sau khi push (chưa push — chờ lệnh chủ sở hữu).
- Kiểm chứng CI: run 48327855118 trên commit `fad7daca` — 95 test thư viện đạt, 3 test engine fail vì kỳ vọng cũ chưa cập nhật theo subscription mới (hai assert query `types` còn chờ `"message"` thay vì `"message,health"`; test di trú state v1→v2 đặt file ở namespace cũ). Sửa đúng 3 kỳ vọng đó ở commit `1e4529eb` (hành vi di trú định dạng giữ nguyên; namespace mới là chủ đích của đợt này); run 48329002108 XANH: thư viện 98 đạt, app 90 đạt, 0 fail.
- Bổ sung cùng đợt (H2): trạng thái `needs_login` — node phát khi phiên Zalo chết hẳn (bị server từ chối / bị phiên khác chiếm chỗ), khác `down` (đang tự nối lại). Engine chấp nhận state này trong frame `health`; app hiện cùng thẻ hệ thống nhưng nội dung "Phiên Zalo đã hết hạn — cần đăng nhập lại trên node" và dòng trạng thái trong nhóm Kết nối hiện "PHIÊN ĐÃ HẾT HẠN — cần đăng nhập lại trên node". Hai test health ở trên được mở rộng cho `needs_login` (dispatch ở engine; thẻ + dòng trạng thái ở app).

## [0.1.6] — 2026-12-09

### Changed — bỏ phóng chữ khi hover tin (chỉ hiện nút action)

- `src/app.rs`: bỏ hẳn zoom 1.3x của dòng tin đang hover — chủ sở hữu phản hồi 2026-12-09 là phóng to trông xấu và giật (đổi cỡ tức thì, không animation). Hover một tin giờ chỉ bung tin đó tại chỗ và hiện cột nút react/reply; toàn bộ cơ chế ổn định hover của đợt 0.1.5 (hover đã commit có biên ±30 px, đóng băng khi nhấn, dwell trên nút react, click thân tin ở tầng app) giữ nguyên.
- `src/app/tests.rs`: thêm test hồi quy `media_rows_expose_react_and_reply_on_hover` — tin dạng nhãn media (`[Ảnh]`, `[File] …`) trong toast gộp và trong toast chỉ có một tin đều phải hiện ☺/↶ khi hover như tin text. Test này đã chạy xanh trên CI trước cả thay đổi này (run 48299524109 trên branch chẩn đoán), chứng tỏ đường render vốn áp cho mọi loại tin; giữ lại làm chốt chặn hồi quy. Hiệu chuẩn lại một assert chiều cao trong `compact_lists_every_message_without_inputs_and_expand_adds_them`: mức tăng tối thiểu khi mở rộng thẻ hạ từ +40 xuống +20 px, vì biên +40 cũ ngầm dựa vào hàng tin được click đang phóng 1.3x (nay đã bỏ) — phần tăng còn lại là hàng composer, và test vẫn khẳng định riêng sự hiện diện của nút ">" và "Thu nhỏ".

## [0.1.5] — 2026-12-09

> Agent: **Muse** · 2026-12-09 — thiết kế chủ sở hữu chốt qua 4 bản render mockup trong ngày (dòng hover phóng 1.3x; nút nghỉ 30×30, hover 40×40; bấm ☺ = 👍 mặc định; composer dùng icon). Mục này thay thế hành vi của hai mục Codex bên dưới (nút 40×40 tĩnh, overlay compact).

### Changed — luật hover mới cho toast: dòng phóng 1.3x, nút nghỉ 30 / hover 40, bấm react = 👍

- `src/app.rs`: bỏ hẳn overlay compact. Hover một tin trong toast compact (hoặc tin đang gửi reaction / đang mở picker) sẽ bung riêng tin đó ngay trong flow — hiện đủ nội dung, cột action riêng và picker khi mở — nên không còn phần tử nào vẽ chồng lên hàng kề. Tin đang được tương tác **phóng chữ lên 1.3x**; các nút action giữ cỡ cố định của chúng, không scale theo dòng. Reply giữ nguyên (chỉ hiện khi `can_reply`, đúng quote target, mở composer, giữ draft).
- `src/app.rs`: mọi control nhỏ của toast dùng chung một luật cỡ: **nghỉ 30×30 logical px, hover phóng 40×40** (trạng thái hover của frame trước quyết định cỡ frame này; đổi trạng thái thì repaint ngay). Áp cho react/reply trên tin, nút gửi ">", nút huỷ trích dẫn "−" và nút chữ "Thu nhỏ"; hàng action hai nút rộng 62 logical px lúc nghỉ; spinner tại hàng tin và spinner gửi chung dùng khung 30×30.
- `src/app.rs`: nút react có hai hành vi tách bạch — **bấm luôn thì gửi ngay reaction mặc định 👍 (like)**, không mở picker, không mở ô nhập; **giữ hover trên chính nút react 500 ms** thì picker mới mở cho đúng tin đó (dwell tính trên nút, không còn tính trên cả hàng tin). Picker và nút react là một vùng hover chung: rời khỏi cả hai quá 300 ms thì picker tự đóng, vào lại trong hạn thì timer đóng reset; chọn một icon thì gửi icon đó và đóng; bấm lại nút react khi picker đang mở cũng gửi 👍 và đóng.
- `src/cards.rs` + `src/app.rs`: picker chỉ còn **6 reaction cơ bản của Zalo** — heart, like, haha, wow, cry, angry, đúng thứ tự thanh react của Zalo (phần còn lại nằm sau nút + và phải trả phí, theo ảnh chủ sở hữu gửi 2026-12-09) — và hiển thị bằng **glyph icon thật** (❤️ 👍 😆 😮 😢 😡, thêm `reaction_glyph` trong `src/cards.rs`) thay cho chữ tên icon. Thêm hằng `REACTION_PICKER_ICONS`; tập 17 tên `REACTION_ICONS` giữ nguyên ở đường gửi/validate.
- `src/app.rs`: vùng composer bỏ hết nút chữ — nút gửi thành **icon ">" primary nằm cuối hàng của chính ô input** (Enter trong ô vẫn gửi như cũ; trạng thái gửi lại sau lỗi vẫn là nút này, kèm dòng lỗi như cũ), nút thu gọn thành **nút chữ "Thu nhỏ" ở header thẻ, kế bên nút ✕**, và huỷ trích dẫn thành **icon "−"** nằm cuối dòng chip trích dẫn.
- `src/app.rs`: click vào nút react hoặc icon trong picker không rò sang đường click của hàng/nội dung (đường này bung cả thẻ và focus ô nhập) — react không bao giờ mở ô nhập text; chỉ reply mới mở composer.
- `src/app/tests.rs`: cập nhật theo thiết kế mới — `row_actions_hover_permissions_and_quote_target_preserve_draft` (dwell mở picker, chọn glyph ❤️ = heart, bấm ☺ gửi like mặc định, bounds nút nghỉ ~30×30, react không focus composer), test dwell đổi thành `hover_dwell_on_react_button_opens_picker_without_click`, `popup_picker_exposes_only_the_six_basic_reactions` khẳng định picker bày đúng 6 glyph và không bày tên icon nào, các test gửi/thu gọn/huỷ trích dẫn dùng nhãn mới (">", "Thu nhỏ", "−").
- `README.md`, `SPEC.md`, `docs/toast-layout.md`: đồng bộ mô tả mới; các mục Codex bên dưới giữ vai trò lịch sử của đợt 40×40/overlay.
- Hai sửa đúng đắn bắt được nhờ CI Windows ngay ở lần push đầu của luật hover: (1) bộ đếm dwell mở picker và grace period tự đóng picker chạy theo **thời gian thực** (`now`) — trước đây chúng dùng đồng hồ trình diễn của stack, đồng hồ này **đứng yên** đúng lúc stack được highlight (tức đúng lúc người dùng đang dwell trên nút react) nên dwell không bao giờ tích đủ 500 ms và picker không mở được; (2) trạng thái bung/phóng của dòng được **đóng băng trong suốt cú nhấn chuột** theo snapshot trước khi nhấn — CPUI chỉ hoàn tất click khi press và release rơi trên cùng một widget, mà dòng tự bung/zoom giữa hai frame sẽ tráo widget dưới con trỏ, nuốt mất click vào thân tin (bấm vào tin không mở được thẻ, kéo theo các test gõ chữ vào composer fail); trạng thái đóng băng được chốt bằng state riêng thay vì đọc thẳng cờ input, vì một frame render nhiều pass và cờ cạnh (`pressed`/`released`) chỉ sống ở pass đầu, còn cặp press/release trần (driver offscreen, một số đường platform) không hề bật `down`. Hai test cuộn lịch sử dài được chỉnh tương ứng với thiết kế mới: dời con trỏ ra khỏi vùng tin trước khi đo hình học preview (con trỏ đậu trên tin nào thì tin đó bung theo luật hover — hành vi đúng của thiết kế, không phải lỗi). Vòng sửa tiếp theo từ cùng đợt CI: (3) hover của các nút grow (react/reply/gửi/huỷ trích dẫn) được tính bằng **vị trí con trỏ so với hình chữ nhật giữ lại của nút** — cùng phép thử hình học mà hàng tin dùng — thay cho widget "hot" của CPUI, vì hot nhấp nháy mất một frame đúng lúc nút phóng to và layout xung quanh dịch chuyển, làm timer dwell bị reset liên tục (bằng chứng probe: `control_hover` về false ngay frame sau khi backdate, picker không bao giờ mở ở thẻ nhiều tin); (4) click vào thân tin được nhận diện thêm ở **tầng app** từ hình học hàng giữ lại (press và release lệch nhau tối đa 6 px trên cùng một hàng, ngoài vùng action khi hàng đang mở thì bung thẻ) — đường click của CPUI đua với animation chiều cao/cuộn của stack nên sau khi thu gọn một lần, cú click thân tin thứ hai bị nuốt hẳn; đường CPUI cũ giữ nguyên làm trigger thứ hai, cả hai cùng chỉ đặt một cờ `expanded`; phép khớp hàng của đường app chịu lệch dọc 28 px vì hình chữ nhật giữ lại luôn trễ một frame so với layout đang easing. (5) Các pass đo (measure pass) của CPUI trả hình chữ nhật **bằng 0** cho nút — bản sửa (3) đọc hình chữ nhật nên phải bỏ qua rect rỗng, không ghi đè trạng thái hover (probe vòng 3 cho thấy rect (0,0,0,0) ở các pass đo là một nguồn nhấp nháy của dwell); (6) dwell chịu được nhấp nháy hover ngắn: nút đã phóng to cộng với việc stack ghim lại đáy làm nút trượt khỏi con trỏ đang đứng yên một hai frame (probe vòng 3 thấy hình chữ nhật của nút nhảy ±25 px giữa các pass) — mất hover dưới 150 ms mà con trỏ vẫn trên hàng tin thì timer dwell không reset, chỉ mất hẳn hoặc rời khỏi hàng mới reset; (7) việc bung thẻ của đường click tầng app được áp **cuối frame** thay vì ngay khi nhận release — áp ngay trong frame sẽ tráo layout giữa press và release của chính các nút header, làm nút ✕ mất click và hết đóng được thẻ (test `compact_single_long_message_clamps_and_close_does_not_expand` bắt được ở vòng CI thứ tư); (8) trạng thái mở-do-hover của hàng tin có độ trễ tắt 150 ms: probe vòng 5 cho thấy vòng lặp dao động gốc — stack ghim đáy trượt hàng đang mở khỏi con trỏ đúng một frame (đáy hàng đáp trúng y của con trỏ), hàng đóng lại, stack co, hàng mở lại — nên chỉ mất hẳn quá 150 ms mới đóng hàng, và dwell cũng chỉ reset khi mất hover quá 150 ms (bản trước reset ngay khi con trỏ rời hàng trong một frame dao động, giết dwell ở đúng frame quyết định); (9) phép thử hover của các nút grow mang biên dọc ±30 px: probe vòng 6 cho thấy timer dwell sống sót nguyên vẹn nhưng trạng thái hover của nút vẫn đọc false ở mọi pass sau khi nút phóng to — việc ghim đáy trượt nút ±25 px giữa các pass và liên tục đáp cạnh nút trúng y của con trỏ đang đứng yên, nên phép thử khớp tuyệt đối nhấp nháy ngay cả khi con trỏ không hề di chuyển; các nút xếp ngang nhau nên biên dọc không lan sang nút bên cạnh; (10) gốc rễ cuối cùng, tìm thấy ở probe vòng 7: hàng tin tự tính hover trực tiếp mỗi pass và dùng tín hiệu nhấp nháy đó cho **mọi** quyết định — mở hàng, vẽ nút, xoá trạng thái hover của nút — trong khi hover đã commit kèm độ trễ (8) lại không được hàng tin dùng tới; ở các pass con trỏ trượt khỏi hình chữ nhật giữ lại, nút react **không được vẽ** và trạng thái hover bị ghi false, nên dwell không bao giờ đọc được hover ổn định. Nay hover của hàng = hover trực tiếp **hoặc** hover đã commit, một tín hiệu ổn định duy nhất cho cả mở hàng, nút bấm và dwell; (11) độ trễ tắt theo thời gian ở (8) bị thay bằng chính phép thử đó nhưng có biên: hover đã commit chỉ tính khi con trỏ còn nằm trong hình chữ nhật của hàng nới ±30 px theo chiều dọc — bản giữ-theo-thời-gian làm hai test hình học lịch sử đỏ vì hàng cứ mở suốt 150 ms qua các frame cuộn/trả con trỏ về None, còn phép thử có biên thì đóng hàng ngay khi con trỏ thật sự rời đi mà vẫn bắc cầu qua dao động ±25 px. Test `row_actions…` cũng chờ reaction ❤️ hạ cánh (hàng hiện spinner thay nút trong lúc gửi) rồi mới bấm ☺, và hover lại đúng hàng của tin đã react trước cú bấm đó — sau khi picker đóng, con trỏ đang đậu trên glyph picker lại nằm trên hàng kế tiếp và mở nút ☺ của hàng đó; bước này trước nay bị assert dwell che mất, chưa từng chạy tới.

> Agent: **Codex (DeepSeek Harness)** · Session Ref: `codex/20261209-122940`

### Changed — action trên tin ở toast thu gọn

- `src/app.rs`: hiển thị react/reply khi hover từng tin trong toast compact bằng overlay, không thu hẹp preview hoặc đổi wrapping/chiều cao hàng. React ở compact chọn Like ngay và giữ toast thu gọn; reply chỉ hiện khi `can_reply`, chọn đúng tin làm quote target và mở composer. Toast expanded vẫn mở bộ chọn đủ 17 reaction; action trong lúc gửi giữ spinner.
- `src/app/tests.rs`: kiểm quyền reply theo từng tin, Like không mở rộng toast, quote đúng tin, giữ draft và focus vào TextInput sau reply.
- `README.md`, `SPEC.md`, `docs/toast-layout.md`: đồng bộ hành vi compact, giới hạn layout và bằng chứng kiểm mới. `cargo test`: 96 library + 87 app tests pass (183 tổng, 0 fail; 0 doctests).
- Không đổi API/backend, schema, package version/dependencies, CI, release, monitor hoặc geometry cửa sổ. `docs/resource-monitor.md` và `docs/AUTO-UPDATE.md` giữ nguyên vì công thức đo và luồng cập nhật không đổi; `docs/merge-ui-line.md` là hồ sơ lịch sử merge không mô tả hành vi compact hiện tại; `docs/message-actions-plan.md` giữ vai trò kế hoạch lịch sử đã được README đánh dấu là superseded. Các tài liệu còn lại đã rà soát, không mô tả layout/action compact bị sửa.

### Changed — tăng vùng thao tác action trên từng tin

- `src/app.rs`: tăng nút react/reply khi hover từ 20×20 lên 40×40 logical px, tăng vùng action hàng tin lên 82×40 logical px và tăng cỡ chữ icon; spinner tại hàng tin và trạng thái gửi chung cũng dùng vùng 40×40 logical px để dễ nhận biết/thao tác. Giữ nguyên điều kiện hover, quote target, hành vi gửi và contract backend.
- `src/app/tests.rs`: cập nhật kiểm tra bounds của nút hàng tin từ giới hạn tối đa 20.5×20.5 lên tối thiểu 39.5×39.5 logical px.
- `README.md`, `SPEC.md`, `docs/toast-layout.md`: ghi kích thước điều khiển mới; đồng bộ version package trong header SPEC với Cargo.toml. README tiếp tục ghi bản mới nhất trên GitHub Releases là 0.1.3; thay đổi này chưa tạo release.
- Không đổi endpoint, schema, layout cửa sổ/geometry hay feature contract; vì vậy `docs/merge-ui-line.md`, `docs/message-actions-plan.md` và các tài liệu backend/monitor/release khác giữ nguyên sau khi rà soát.

## [0.1.4] — 2026-12-09

### Changed — dọn dẹp cửa sổ chính và toast (đợt REORG)

- **Cửa sổ chính gọn lại:** bỏ form reply cũ trong cửa sổ chính (reply chỉ còn trên toast); chia ba nhóm Kết nối / Cập nhật / Hiển thị; đổi tên app thành "Zalo Toast v…" (tray: "Mở Zalo Toast"); icon tray dùng logo app thay icon stock Windows; sửa chuỗi lỗi integrity về đường dẫn `%LOCALAPPDATA%\ZaloToast\ZaloToast.exe`.
- **Luồng cập nhật thủ công:** kiểm tra chỉ báo cáo, không tải/cài nền; cài đặt chỉ khi người dùng bấm "Cập nhật"; bỏ kiểm tra định kỳ 6 giờ; lúc khởi động chỉ kiểm tra báo cáo.
- **Toast:** chiều rộng chuẩn 380px, khi mờ chờ thu còn 190px, hover/tin mới khôi phục; nút "Tắt hết" làm sáng toàn bộ toast khi hover.
- **React/reply theo từng tin:** trong toast gộp đã mở, mỗi tin có nút react và reply riêng; reply đặt đúng tin làm quote target; gửi dùng đủ 7 trường quote của tin đó.
- **Trạng thái gửi bằng icon loading:** thay chữ trạng thái bằng icon loading tại chỗ thao tác; khi gửi, toast thu nhỏ và hiện spinner; gửi lỗi mở lại toast giữ nguyên draft, quote target và lỗi nguyên văn (119 / NOT_DELIVERED); bulk "Tắt hết" bỏ qua thẻ đang gửi.

### CI/CD

- Bump package version to 0.1.4.

## [0.1.3] — 2026-12-08

### Added

- **Tự cập nhật từ GitHub Releases:** app kiểm tra bản mới lúc khởi động và mỗi 6 giờ tại repo `ngohuunam/zalo-toast`, tải `ZaloToast.exe`, kiểm tra SHA-256 rồi mới thay thế executable và khởi động lại; sai hash hoặc tải lỗi thì giữ nguyên bản đang chạy. (Module cập nhật thuộc cùng đợt 0.1.3; luồng phát hành và checksum chưa được kiểm thử trên Windows thật.)

### CI/CD

- Bump package version to 0.1.3; extend the Windows release workflow: gói ZIP đổi tên thành `ZaloToast-v0.1.3-windows-x86_64.zip` chứa `ZaloToast.exe`, đồng thời đính kèm asset exe trần `ZaloToast.exe` và sidecar `ZaloToast.exe.sha256` (định dạng `<hex><hai dấu cách><tên file>`) — các asset mà luồng tự cập nhật tải về.

## [0.1.2] — 2026-12-08

### Added / Changed — hợp nhất UI line và main

- CI1 follow-up: chuyển picker `.env` sang CPUI `file_dialog_outcome` tại pin ba175f0 để xử lý Cancelled và Unavailable rõ ràng, giữ form/status khi chưa có event và không nạp nhiều đường dẫn. Giữ assertion hủy; thêm unavailable/no-event/multiple-selection regression. Sửa test reply demo theo ACT contract giữ card/history, clear editor và không mở/focus/đóng cửa sổ; không đổi production reply lifecycle. Windows GNU `cargo check --offline --target x86_64-pc-windows-gnu --tests` pass; Windows runtime tests còn chờ CI.
- Hợp nhất settings `.env`: load/save cạnh executable, import bằng file picker, sáu key gồm lựa chọn màn hình, token plaintext chỉ ghi khi bấm Lưu; giữ biến ngoài app và báo lỗi không lộ credential.
- Grouped toasts theo account/conversation/user-group/provenance, giữ đủ lịch sử trong RAM, compact preview ba dòng và viewport cuộn khoảng năm tin; bảo toàn nháp/tin mới qua completion cùng frame, chặn replay cùng message ID trong thẻ đang mở.
- Bổ sung highlight sender/@mention, animation/fade/height theo reduced motion, hover Tắt hết pause/resume, sửa work-area/readiness và slot footer giữ vị trí toast đơn. Chọn màn hình từ form/khay; tự kết nối ẩn từ `.env` và thông báo khay một lần khi SSE mở.
- Giữ bộ tính năng main: 17 reactions, quoted reply, `provide=interaction`/`can_reply`, giữ nháp/quote khi lỗi 119/SEND_PREFLIGHT/SEND_BLOCKED, và nhận diện `msgId = "0"` là nondelivery. Source được hợp nhất bởi các atom riêng; nghiệm thu tích hợp không suy từ changelog.
- Giữ scripts/docs resource monitor. README lấy cấu trúc main làm gốc, bỏ mô tả history 12 tin/token chỉ RAM không còn đúng; số đo và test cũ được gắn nhãn lịch sử, số đo UI dẫn về tài liệu gốc.
- Package 0.1.1 → **0.1.2**, Cargo.lock đồng bộ bằng Cargo offline; CPUI giữ nguyên rev `ba175f0fcb75f94c045a3ac5a3b1d82173d5220f`, giữ feature `Win32_UI_HiDpi` của UI line.
- **Không có tự cập nhật trong release scope 0.1.2**: kế hoạch đó dời sang **0.1.3**, không triển khai/nghiệm thu ở job này. README không còn hứa auto-update hoặc module update có sẵn.
- Sửa đồng bộ editor sau ACT deferred completion: bỏ truy cập field `Card.reply_accepted` không tồn tại; đọc trạng thái manager sau khi lưu buffer và resolve, chỉ xóa editor khi completion thành công đã xóa nháp revision không đổi. Giữ lịch sử/reactions, nháp sửa kể cả sửa đi rồi về và demo hoàn tất tức thì. README ghi đúng reply inline/trích dẫn của main vẫn được giữ, chỉ bỏ danh sách 12 tin.
- CI push thêm đúng nhánh `merge/ui-line`: bộ lọc cũ chỉ có main/feat nên push nhánh tích hợp không kích hoạt kiểm thử. Giữ nguyên trigger main/feat/PR và job Windows; không sửa workflow release, không tag/phát hành.
- Bằng chứng, các mô tả docs cũ bị thay thế và giới hạn xác minh: `docs/merge-ui-line.md`. Giữ nguyên toàn bộ lịch sử hai phía từ 0.1.1 bên dưới; “chưa triển khai reaction/quote” trong các mục UI cũ chỉ đúng tại thời điểm ghi.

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

### Docs — đồng bộ kế hoạch message actions với issue #1 (2026-12-08)

> Agent: **Codex** · Session Ref: `codex/20261208-0031`

- `docs/message-actions-plan.md`: đối chiếu phạm vi với issue #1, ghi contract node zrust 0.22.4 theo báo cáo của issue, đủ 17 reaction, quote qua `/send`, đăng ký `provide=interaction`, control `bus.provide`, advisory từng tin và lỗi đồng bộ 119. Bổ sung quy tắc giữ target/body/idem, nháp/quote và matrix nghiệm thu; không tự duy trì state nhóm hoặc cache chặn phía app.
- `README.md`, `SPEC.md`: đồng bộ tóm tắt kế hoạch, thay nhận định backend/endpoint còn chưa biết bằng bước đọc guide gốc và chuẩn bị fixtures. Các tính năng vẫn chưa triển khai; không đổi source, runtime/schema, dependency hoặc package 0.1.0. `docs/toast-layout.md` giữ nguyên vì giới hạn layout hiện hành và liên kết kế hoạch vẫn đúng; `docs/resource-monitor.md` giữ nguyên vì không đổi bộ đo hoặc benchmark.
- Chỉ thay đổi Markdown; không chạy Rust tests/build hoặc kiểm GUI/node live. Kết quả kiểm thử cũ giữ nguyên dưới dạng bằng chứng lịch sử.

### Fixed — giữ vị trí toast đơn khi Tắt hết ẩn (2026-12-07)

- Luôn dành slot footer cao `theme.control_height` và clearance như khi có nút để đáy toast đơn trùng đáy stack nhiều thẻ. Slot rỗng trong suốt; Tắt hết vẫn chỉ render cho hơn một thẻ live và overflow độc lập. Thay thế phần bỏ footer/gap/clearance của TOAST-017 bên dưới.
- Regression trước sửa lệch128 logical px với nút32; sau sửa kiểm 1 → 2 → 1 thẻ ở nút32/48, vị trí desktop ổn định, slot rỗng alpha0 và không có nút ẩn. Windows MSVC app/offscreen **54/54 pass**, compile check pass; chưa kiểm desktop GUI/mixed-DPI trực tiếp.

### Lịch sử — TOAST-017

> Agent: **ZCode** · Session Ref: `zcode/sess_4e369311-ad14-4d9b-9109-b6fe85fe43f7` (TOAST-017, work-area và footer theo thẻ live, 2026-12-07)

### Fixed — TOAST-017: tránh đồng hồ taskbar, chỉ hiện Tắt hết cho nhiều thẻ live

- Contract sửa lỗi ở `src/app.rs`: Tắt hết chỉ hiện khi `cards.len() > 1` thẻ hội thoại live từ Manager; số tin trong một thẻ và snapshot đang exit không được tính. Footer render khi có hơn một thẻ live **hoặc** `overflow > 0`; overflow vẫn hiện độc lập khi nút ẩn. Không footer thì không dành chiều cao footer, gap hoặc clearance; khi có footer giữ khe `6 + 1,5 × control_height + 42` logical px. Nút ẩn đi qua nhánh `bulk_hover(..., false, ...)` sẵn có để giải phóng hover/pause theo leave/grace, không để pause kẹt.
- Initial Options placement và layout đo thật ở `src/app.rs` cùng dùng `winutil::work_area` của màn hình chọn, thay `monitor_bounds`/`rcMonitor`, để không che taskbar/đồng hồ. Giữ padding trong 6 logical px, không lề ngoài; readiness, scale thực và history cap tiếp tục áp dụng. Quy tắc full-screen/`rcMonitor` của TOAST-016 và quy tắc Tắt hết luôn hiện trước đây đã bị **thay thế**; bằng chứng cũ bên dưới là lịch sử.

### Docs and Tests — contract TOAST-017 và kiểm mới

- Đã khảo sát toàn bộ sáu tài liệu tracked bằng `git ls-files` và đọc nội dung: `README.md`, `SPEC.md` (TOAST-017), `docs/toast-layout.md`, `CHANGELOG.md` được đồng bộ; giữ mọi chỉnh sửa chưa commit và số đo/kết quả lịch sử. Đã đọc `docs/resource-monitor.md`, giữ nguyên vì không đổi công thức/counters/CLI bộ đo và không có benchmark mới. Đã đọc `docs/message-actions-plan.md`, giữ nguyên vì không triển khai reaction/quote hoặc đổi contract/backend/action; kế hoạch dẫn tới toast-layout cho giới hạn layout hiện hành.
- Kiểm ngày 2026-12-07 trên Windows MSVC: app/offscreen **53/53 pass**, winutil **3/3 pass**; `cargo check --lib --bins`, `cargo fmt --check` và `git diff --check` exit0. Cargo app test 11,39 giây (lần chạy cuối), winutil 0,01 giây, check1,38 giây. Regression và test fixture fail trung gian đã ghi tại `docs/toast-layout.md`; các lần fail là harness setup, final runs pass.

### Lịch sử — TOAST-016 và các revision trước

> Agent: **ZCode** · Session Ref: `zcode/sess_326d20c0-c9cb-4da4-a699-3ccb9bc36f55` (neo mép toàn màn hình từ lúc tạo cửa sổ, 2026-12-07)

### Fixed — đặt cửa sổ toast trước frame đầu, tính cả taskbar

- `src/app.rs`: `popup_options` nhận bounds/scale và truyền size/position bootstrap vào Options trước open_window; không chờ frame output sau present/show. Vẫn chờ feedback native để reveal và dùng scale cửa sổ thật khi đo layout. `src/winutil.rs` giữ riêng `Monitor.bounds` từ rcMonitor và work-area từ rcWork; `GetDpiForSystem()/96` là bootstrap, fallback1 khi trả0. `Cargo.toml` chỉ bật thêm feature Win32_UI_HiDpi của windows-sys sẵn có, không thêm crate hoặc đổi lockfile.
- `src/app/toast.rs`: geometry neo mép phải/dưới của cửa sổ vào toàn màn hình đã chọn, gồm system tray/taskbar, bỏ lề ngoài10 logical px; width/height clamp theo full bounds. Padding trong6 logical px, clearance stack/footer và history cap dùng work-area giữ nguyên. Footer theo điểm neo màn hình mới. CPUI chỉ nhận logical initial position nên mixed-DPI vẫn cần readiness/hiệu chỉnh, chưa bảo đảm native frame0 đúng tuyệt đối.

### Tests / Build — full bounds và initial options

- `src/app/tests.rs`: regression sát mép fail trước vá (exit101); sau vá bao phủ creation options, scale100/125/150/200%, negative-origin, tiny/oversized, readiness/reopen/clearance/focus/draft cũ. `src/winutil.rs`: kiểm bounds chứa work-area, monitor selection/fallback và scale bootstrap. Windows MSVC **53/53 scoped pass** = app/offscreen/helpers **50** (**11,44 giây**) + winutil **3** (**0,02 giây**),0 failed/ignored. Enumeration native: primary1920×1080 physical px, work-area cao1032; monitor thứ hai bounds `(0,1080,1920,2160)`, work-area bottom2112. Không hard-code48 physical px taskbar.
- `cargo check --lib --bins` exit0 (**26,55 giây**). Release Windows MSVC locked/offline library+binary **exit0, 1 phút36 giây** theo Cargo; executable `target/settings-final/release/zrust-notify-cpui.exe`. Không deploy/restart app đang chạy hoặc đọc/copy credential.

### Docs — quy tắc điểm neo và giới hạn xác minh

- Đã khảo sát toàn bộ tài liệu tracked và callers; cập nhật `README.md`, `SPEC.md` (TOAST-016), `docs/toast-layout.md` với contract mới, lệnh tái lập,53/53 và sai→đúng/giới hạn DPI. `docs/resource-monitor.md` giữ nguyên vì không đổi công cụ đo; `docs/message-actions-plan.md` giữ nguyên vì không triển khai reaction/quote. Package/docs vẫn0.1.0, CPUI pin và schema đĩa không đổi.
- Windows MSVC/GNU dùng chung source GUI; chỉ MSVC được cài/build/test, chưa GNU/Linux/macOS (library/stub). Chưa GUI/compositor/taskbar stacking/mixed-DPI live hoặc node thật; không full suite/core tests độc lập không đổi, stage/commit/push. Các mục sau là lịch sử.

> Agent: **ZCode** · Session Ref: `zcode/sess_7d869a54-a150-4907-ad99-efc07e9a98ae` (chặn nhá sai vị trí khi mở toast, 2026-12-07)

### Fixed — chờ native placement trước khi hiện toast đầu

- `src/app.rs`: thêm readiness riêng cho mỗi lần mở popup. CPUI ghim draw/show trước khi áp dụng yêu cầu move/resize; giữ root gồm cả stack và Tắt hết alpha0 cho tới khi vị trí/kích thước native khớp yêu cầu trong1 physical px. Trong staging cửa sổ click-through nhưng layout vẫn đo bình thường; reveal trả tương tác, không lấy số layout pass hoặc delay cố định làm xác nhận. Reset khi mở/đóng/stack rỗng; sau reveal không ẩn lại khi arrival/height animation. Host thiếu thông tin geometry giữ fallback cũ. Không sửa cache/dependency CPUI.

### Tests / Build — first paint và mở lại popup

- `src/app/tests.rs`: hai regressions kiểm pixel alpha0 khi native feedback trễ, chỉ move chưa resize, reveal/tương tác, scale1/1,25/2, motion bật/tắt; mở lại sau clear/close giữ staging và nháp, arrival sau reveal không làm ẩn stack. Exact first-paint regression fail trước vá ở frame0, exit101. Final Windows MSVC **51/51 scoped pass** = app/offscreen/helpers **48** (**8,60 giây**) + winutil **3** (**0,01 giây**),0 failed/ignored. `cargo check --lib --bins` exit0 (**3,26 giây**); fmt/whitespace pass. Lỗi measurement do disabled root và fixture draft được ghi tại `docs/toast-layout.md`, giữ nguyên assertions.
- Release Windows MSVC locked/offline library+binary **exit0,20,26 giây** theo Cargo, artifact `D:/Code/zrust-notify-cpui/target/settings-final/release/zrust-notify-cpui.exe`, **6.579.712 byte**, timestamp **2026-12-07 18:35:59 +07:00**. App chạy ở `dist` giữ nguyên, không deploy/restart hoặc đọc/copy credential.

### Docs — vòng đời hiển thị đầu và phạm vi xác minh

- `README.md`, `SPEC.md`, `docs/toast-layout.md`: đồng bộ hành vi chờ native geometry, RAM readiness, TOAST-015, lệnh tái lập, kết quả51/51 và giới hạn. Đã rà danh sách tài liệu tracked; `docs/resource-monitor.md` giữ nguyên vì không đổi bộ đo/benchmark, `docs/message-actions-plan.md` giữ nguyên vì không triển khai reaction/quote. Package vẫn0.1.0, không đổi target support/protocol/schema đĩa/build scripts/dependencies.
- GUI Windows MSVC/GNU dùng chung đường sửa; Linux/macOS chỉ library/stub. Chỉ MSVC được cài/build/test; chưa GNU/Linux/macOS hoặc GUI/compositor/mixed-DPI Windows thật/node live. Không full suite, test độc lập core không đổi, stage/commit/push.

> Agent: **ZCode** · Session Ref: `zcode/sess_54bb2209-9cd9-4d02-b9d2-cf002e938e31` (chặn tin lặp trong toast đang mở, 2026-12-07)

### Fixed — mỗi message ID chỉ thêm một lần vào thẻ đang mở

- `src/cards.rs::Manager::add_inner`: trong thẻ đã khớp đầy đủ account/conversation/user-group/namespace/route, bỏ qua `message_id` khác rỗng đã có ở bất kỳ vị trí nào trong history. Trả lại card ID trước mọi mutation/callback; không tăng count, append history, thay latest reply provenance hoặc reset nháp/send state/timer. Cùng nội dung nhưng ID khác vẫn giữ đủ; ID rỗng không dùng để dedupe. Guard ở core dùng chung cho mọi target, không sửa renderer hoặc thêm dependency/state bền vững.

### Tests — tái hiện replay khi toast đang hiện

- `src/cards/tests.rs`: thêm regression replay sau tin mới hơn, giữ Arc/history/latest/draft/status/idem và không phát on_change; tám thread giao cùng ID chỉ tạo một entry, cùng text khác ID và ID rỗng vẫn nhận. `src/app/tests.rs`: giữ một CPUI Context qua từng lần tin ảnh → text ba dòng → replay xen kẽ; compact/expanded kiểm count/history/accessibility/pixel, focus, nháp, entry time và dim deadline. Fixtures mô phỏng tin mới thật được cấp ID khác; giữ nguyên assertions cũ.
- Cả regression Manager và UI đều fail trước vá (count **3**, kỳ vọng **2**, exit101). Sau vá, Windows MSVC ngày2026-12-07: **70/70 scoped tests pass** = cards **23** + app/offscreen/helpers **46** + engine streaming/restart **1**, không failed/ignored; execution theo Cargo **0,06/6,44/0,08 giây**. `cargo check --lib --bins` exit0 (**3,19 giây**); final fmt/whitespace checks pass. Không dùng các lần baseline hoặc exact run trùng để cộng số tests.

### Build — bản release có guard chống lặp

- Windows MSVC locked/offline `cargo build --release --lib --bin zrust-notify-cpui` **exit0, 18,61 giây** theo Cargo, ngày2026-12-07. Artifact `D:/Code/zrust-notify-cpui/target/settings-final/release/zrust-notify-cpui.exe`, **6.579.712 byte**. Đã xem ảnh render compact/expanded ở `target/toast-replay-renders`; đúng2 tin (ảnh + một text ba dòng), expanded giữ composer/nháp. Không deploy/launch/restart hoặc đọc/copy credential.

### Docs — phạm vi và giới hạn chống trùng

- Đã khảo sát tài liệu tracked bằng git; cập nhật `README.md`, `SPEC.md`, `docs/toast-layout.md` với hành vi, TOAST-014, lệnh kiểm và bằng chứng trước/sau. `docs/resource-monitor.md` không đổi vì không sửa bộ đo process hoặc benchmark; `docs/message-actions-plan.md` không đổi vì reaction/quote chưa triển khai. Package/lockfile/docs vẫn **0.1.0**, không đổi giao thức, replay/credential schema, build scripts hoặc target support.
- Không có payload/ID live của ảnh lỗi để kết luận trigger cụ thể. SSE đã chống trùng trong một Session; guard mới bảo vệ thẻ active khi một delivery được đưa lại tới Manager. Không chặn hai message ID khác nhau chỉ vì text giống nhau; không mở rộng sang stale-session epoch hoặc dedupe sau khi thẻ bị xóa. Không đọc credential, deploy/restart app, stage/commit/push hoặc chạy full suite. GNU/Linux/macOS chưa build/test ở môi trường này, chỉ cài target Windows MSVC; library core dùng chung, GUI chỉ Windows.

> Agent: **ZCode** · Session Ref: `zcode/sess_a49bf814-112c-4a49-b1bf-986e0642a622` (hover Tắt hết và pause/resume toast, 2026-12-07)

### Added — hover Tắt hết để xem rõ toàn stack

- `src/app.rs`: đọc hovered/clicked từ response của đúng nút Tắt hết; hover hiển thị rõ toàn stack, rời nút hẹn khôi phục sau2 giây, hover lại hủy hẹn. Thêm `popup_ui_at` để test toàn popup bằng clock giả, giữ layout/geometry/scroll/footer như cũ. Close popup reset cả bulk-pause state, clear vẫn nhận được thông báo tương lai; UI tiếp tục flush nháp trước deferred completion.
- `src/app/toast.rs`: ToastStack giữ paused_at/restore_at; đóng băng countdown và phase entry/exit/fade/height cũ tới lúc khôi phục, dịch timestamps theo thời gian pause. Pending arrivals gồm cả tin gom giữ7 giây trong hover, bắt đầu đếm ngay leave và trừ2 giây grace khi restore; re-enter giữ remaining, tin mới trong grace tính từ arrival. Đồng bộ Card thật thay vì restore Card snapshot để giữ incoming/history/draft/send state.

### Fixed — giữ continuity và giới hạn snapshot khi pause

- `src/app/toast.rs`, `src/app.rs::card_ui`: scalar Transition thuộc Toast thay native animator không có API pause; vẫn dùng cpui::Easing::EaseOut,180ms/full fade range và180ms/200logical px height, cùng reduced-motion. Retarget reset clock để không cộng idle vào transition mới; measure_height retarget ngay lúc có phép đo intrinsic để chiều cao không bị reset/đứng yên do layout liên tiếp. Request repaint chỉ khi cần, deadline/grace dùng timed wake.
- Khi bulk pause, removals/completion/cap mới loại thẻ presentation ngay; giữ phase các exit đã chạy trước pause. Tránh tích lũy vô hạn frozen snapshots lúc nhiều hội thoại mới tới. Snapshot Manager rỗng giải phóng pause để Tắt hết/disconnect không giữ cửa sổ mở.

### Tests — pause/resume và hồi quy toast

- `src/app/tests.rs`: thêm7 regressions cho mixed deadlines/expanded, phase fade/height/entry/exit, new/grouped/grace arrivals + re-entry + drafts,50 arrivals vượt cap, pixel alpha toàn stack/idle wake, close/reset và idle retarget. Giữ nguyên các assertion cũ, không hạ/xóa/skip tests. Harness copy pixels trước render tiếp và cho native hover animation tiến theo clock từng16ms; lỗi compile E0502 và lần42/44 được ghi cụ thể trong docs/toast-layout.md.
- Kiểm cuối2026-12-07 Windows MSVC: **45/45 scoped app/offscreen + helper tests pass**,0 failed/ignored; compile **13,11 giây**, execution **10,90 giây** theo Cargo. `cargo check` exit0 **1,96 giây**; `cargo fmt --check`/`git diff --check` pass. Không full suite, release build/deploy/restart hoặc GUI/node live. Windows GNU cùng source GUI chưa cross-build; Linux/macOS chỉ library/stub không đổi và không chạy lại.

### Docs — đồng bộ hành vi và giới hạn kiểm chứng

- Đã khảo sát danh sách tracked bằng git; cập nhật `README.md`, `SPEC.md`, `docs/toast-layout.md` với semantics7/2 giây, model/schema RAM, TOAST-012/013, commands tuyệt đối, lỗi trước/sau và bằng chứng45/45. Giữ kết quả/build cũ dưới dạng lịch sử. `docs/resource-monitor.md` không đổi vì công cụ đo process/benchmark không đổi; `docs/message-actions-plan.md` giữ nguyên vì reaction/quote/backend không thuộc phạm vi. Không có tài liệu tracked khác bị ảnh hưởng; không đổi hướng dẫn agent/build/target support.
- Package/lockfile/docs vẫn **0.1.0**, UI lấy Cargo làm nguồn version duy nhất; không thêm dependency, đổi schema credential/replay hoặc chạm credential thật. Không stage/commit/push.

> Agent: **ZCode** · Session Ref: `zcode/20261207-100038` (kiểm chứng và commit monitor/startup/version, 2026-12-07)

### Docs — đồng bộ trước commit

- Đã chạy cả hai lệnh khảo sát `git ls-files` theo global rules: tài liệu tracked gồm `CHANGELOG.md`, `README.md`, `SPEC.md`, `docs/toast-layout.md`, `docs/resource-monitor.md`; đọc thêm và đưa `docs/message-actions-plan.md` vào commit cùng các liên kết đã có. Kế hoạch reaction/quote vẫn chưa triển khai, không có endpoint hoặc schema action mới.
- `README.md`, `SPEC.md`, `docs/toast-layout.md` ghi kết quả kiểm mới cho toàn bộ diff monitor/startup/version/clearance; giữ số 89/89 và release artifact của đợt triển khai trước làm bằng chứng lịch sử. `SPEC.md` sửa hai mô tả còn ghi 5 key thành 6 key `.env`, phân biệt app 38 với winutil 3. Các thay đổi hành vi/source và lý do đã ghi chi tiết trong các mục chọn màn hình, tự kết nối ẩn và nâng toast bên dưới.
- `docs/resource-monitor.md` giữ nguyên vì bộ đo process, API/commands và benchmark không đổi; kế hoạch message actions giữ nguyên nội dung vì không triển khai reaction/quote. Cargo.toml/Cargo.lock/docs cùng package **0.1.0**, UI lấy version từ Cargo; không đổi dependency, schema replay, build scripts, target support hoặc quy ước agent nên các phần đó không cần sửa.

### Tests — kiểm mới đúng phạm vi trước commit

- 2026-12-07, Windows MSVC: **51/51 scoped tests pass** = app/offscreen + helpers **38**, winutil **3**, settings **9**, engine SSE streaming **1**; không failed/ignored. Execution theo Cargo lần lượt **18,70/0,05/0,23/0,20 giây**. Bao phủ startup epoch/SSE notice/error/tray policy, màn hình/work-area/message-only window, bảo toàn toast/draft/editor, clearance/version và roundtrip monitor trong 6 field settings. `cargo check` exit0 (**1,29 giây** theo Cargo); `cargo fmt --check` exit0. Lệnh tái lập tại `docs/toast-layout.md`.
- Không chạy full suite, các test cards/engine khác hoặc resource-monitor vì không đổi phần tương ứng; không lấy 89/89 lịch sử làm số test mới. Không build release lại, deploy/restart hoặc đọc credential thật. Windows MSVC đã kiểm; Windows GNU dùng cùng GUI source nhưng chưa cross-build, library Linux/macOS chưa chạy. GUI/tray balloon native, chuyển giữa hai màn hình khác DPI, node live và IME/click-through chưa verify.

> Agent: **ZCode** · Session Ref: `zcode/sess_1233c965-7c2b-48e1-bf1b-982548a7a5e0` (chọn màn hình + tự kết nối ẩn, 2026-12-07)

### Added — chọn màn hình thông báo

- `src/winutil.rs`: thêm `Monitor { device, work_area, primary }`, `monitors()` dùng `EnumDisplayMonitors` + `GetMonitorInfoW/MONITORINFOEXW`, `selected_monitor`/`next_monitor`/`work_area(device)`; fallback primary khi tên đã lưu biến mất, không giữ `HMONITOR` qua hot-plug. `post_to_window` tìm message-only window bằng `FindWindowExW(HWND_MESSAGE)` trước `FindWindowW` để balloon khay hoạt động.
- `src/app.rs`, `src/tray.rs`: form và menu khay có **Chuyển màn hình thông báo** (`ID106`, disable khi <2 màn hình), cycle giữ nguyên thẻ/nháp/editor/expand. Geometry popup và history cap dùng work-area của màn hình chọn; đổi vị trí request repaint để tính lại scale. `NotifyApp.monitor` lưu vào `.env` chỉ khi bấm **Lưu .env**.

### Added — tự kết nối ẩn từ `.env`

- `src/settings.rs`, `.env.example`: thêm key thứ sáu `ZRUST_NOTIFY_MONITOR` vào parser/load/save; file cũ không có key vẫn hợp lệ, save ghi giá trị rỗng nếu chưa chọn.
- `src/app.rs`: startup chỉ arm auto-connect khi đọc `.env` thành công, không `--demo`, node URL và token không rỗng (IDs optional); `start()` gọi `connect()` một lần và giữ cửa sổ chính ẩn khi tray sẵn sàng. Cấu hình validate lỗi, tray lỗi hoặc phiên startup kết thúc lỗi sẽ mở form. Chỉ epoch startup và status `STATUS_CONNECTED` (status 200 + content-type SSE hợp lệ) mới gửi **một** balloon system tray; reconnect/manual/stale không phát lại.
- `src/engine/mod.rs`: `STATUS_CONNECTED` thành hằng chung để app so khớp không qua literal. `src/tray.rs`: `MSG_CONNECTED`, `NIF_INFO`/`NIIF_INFO`/`NIM_MODIFY`, nhấp balloon mở cửa sổ chính; lỗi balloon trả `StatusLine` không làm hỏng kết nối.

### Tests — chọn màn hình + tự kết nối

- `src/app/tests.rs`: thêm 5 regressions — startup arm/skip qua 5 tổ hợp node/token, file thiếu/lỗi không dùng form cũ, demo không auto, tray lỗi/`--tray` policy, config lỗi mở form; notice chờ đúng epoch/SSE và chỉ một lần; session startup lỗi/stale/manual không mở form; chuyển màn hình giữ thẻ/nháp/editor/expand/entry; form có nút màn hình. `src/winutil.rs` tests enumerate màn hình thật, kiểm work-area/primary/cycle/fallback và post message-only window.
- `src/settings/tests.rs`: roundtrip đủ 6 field gồm monitor.
- 2026-12-07 Windows MSVC: **89/89 scoped pass** = app+winutil 41, settings 9, engine 18, cards 21; không failed/ignored. `cargo check` exit0 4,50 giây; `cargo fmt --check`/`git diff --check` pass.

### Build — release chọn màn hình + tự kết nối

- Windows MSVC `cargo build --locked --offline --release` exit0, **9 phút 59 giây** trên target sạch; artifact `D:/Code/zrust-notify-cpui/target/monitor-autoconnect/release/zrust-notify-cpui.exe`, **6.573.056 byte**, timestamp **2026-12-07 09:52:16 +07:00**, SHA256 `b27bb53ee7a671871a4716853674bf1a9e2b1997d260882ba7cdc8efc5b445db`. `target/settings-final/release` bị executable đang chạy khóa (os error 5) nên dùng output riêng, không kill app. **Chưa deploy/restart**; cần Thoát bản cũ, copy `.env` cạnh executable mới rồi mở. Chưa kiểm tray balloon/hai màn hình DPI khác/node live/GNU/Linux/macOS; không full suite. Package vẫn 0.1.0.

### Docs — đồng bộ chọn màn hình + tự kết nối

- `README.md`, `SPEC.md`, `docs/toast-layout.md`, `.env.example`: mô tả nút/menu chuyển màn hình, key `ZRUST_NOTIFY_MONITOR`, startup auto-connect ẩn + balloon, fallback primary, evidence 89/89 và artifact; giữ bằng chứng cũ dưới nhãn lịch sử. Đã khảo sát `git ls-files` tài liệu tracked: `docs/resource-monitor.md` không đổi vì bộ đo process không chạm monitor/popup; `docs/message-actions-plan.md` chưa track và giữ nguyên vì reaction/quote không nằm trong thay đổi này. Không đổi dependency, schema replay, build script hoặc target support; không commit/push.

> Agent: **ZCode** · Session Ref: `zcode/sess_aebcef87-560d-4753-b589-7bb1d8349aaa` (nâng tới đường đỏ + version, 2026-12-07)

### Fixed — nâng đáy cụm toast theo ảnh

- `src/app.rs::popup_ui`: cộng42 logical px vào phần nâng1,5 lần chiều cao nút có sẵn; khe `6 + 1,5 × control_height + 42` thành96 logical px ở theme nút32,120 ở nút48. Cộng cùng phần nâng vào popup height; giữ nguyên nút Tắt hết/footer/neo desktop/alpha0 và cấu trúc cuộn, không thêm option hoặc dependency. Đây là mốc thiết kế theo ảnh, chưa chứng minh vị trí trên desktop/DPI thật.

### Added — version trong app và menu khay

- `src/main.rs::APP_TITLE`: lấy `CARGO_PKG_VERSION` từ Cargo.toml, hiện0.1.0; dùng chung cho title main/popup, heading form, title khay ẩn, tooltip và dòng đầu menu chuột phải (`src/app.rs`, `src/tray.rs`). Dòng version chỉ đọc `MF_GRAYED`/ID105 rồi separator; giữ demo/mở/thoát và các command IDs cũ. Không bump package, đổi single-instance identity hoặc thêm version khai báo riêng.

### Tests / Build — nâng tới đường đỏ + version

- `src/app/tests.rs`: kiểm khe96/120 logical px ở nút32/48, footer giữ desktop anchor và khoảng trống alpha0; assertion compact vẫn giữ ngưỡng200 sau trừ đúng clearance theo thiết kế mới. Form kiểm heading chính xác APP_TITLE và đủ controls cũ. Lần đầu32/33 pass, exit101 vì assertion mới đọc nhầm heading value; source CPUI dùng label, người dùng duyệt sửa riêng property này, giữ exact comparison. Chạy lại **33/33 app/offscreen + helper tests pass**, không failed/ignored, Windows MSVC2026-12-07; execution **9,58 giây**, compile **13,77 giây** theo Cargo. Đã xem ảnh render offscreen scale1; không hạ/xóa/skip kiểm tra.
- Release Windows MSVC locked/offline **exit0, 19,51 giây** theo Cargo; artifact `target/settings-final/release/zrust-notify-cpui.exe`, **6.560.768 byte**, mới hơn source, SHA256 `0265abcce7ea9a5dc373ceaf75808c0fea76080f58a64ba578e3f8b34a5f6dd5`. Output tách khỏi process đang chạy tại `target/release`; `.env` sẵn ở hai output byte-identical, không sửa/copy credential. Format/whitespace checks pass sau sửa xuống dòng import. Không full suite hoặc deploy/restart/launch app; chưa kiểm GUI/menu native/DPI/multi-monitor/click-through. GNU dùng cùng source UI chưa cross-build; Linux/macOS library/stub và module engine/cards/settings không đổi, không chạy lại tests độc lập.

### Docs — đồng bộ revision nâng42px/version

- `README.md`, `SPEC.md`, `docs/toast-layout.md`: cập nhật công thức96/120, Cargo version chung, TOAST-010/UI-002, commands, correction assertion, artifact và giới hạn kiểm chứng; giữ bằng chứng cũ dưới nhãn lịch sử. Đã khảo sát tài liệu tracked và kế hoạch message actions có sẵn: `docs/resource-monitor.md` không đổi vì công cụ đo process/benchmark không đổi; `docs/message-actions-plan.md` giữ nguyên vì reaction/quote/backend không nằm trong thay đổi này. Package/lock/docs cùng0.1.0; dependencies, schema, build scripts, targets và quy ước agent không đổi. Không stage/commit/push.

> Agent: **ZCode** · Session Ref: `zcode/sess_2359737d-c6e7-4c83-befe-e5c19119d747` (nâng riêng cụm toast, 2026-12-07)

### Fixed — chừa khoảng nhập dưới cụm toast

- `src/app.rs::popup_ui`: nâng riêng stack thêm1,5 lần chiều cao nút Tắt hết (`Theme.control_height`, mặc định32 logical px → nâng48); gap cũ6 thành54 logical px. Cộng đúng phần nâng vào popup height, giữ nguyên geometry neo dưới-phải, footer/nút/padding và nội dung/các thẻ. Vùng trống giữ trong suốt; không thêm option/dependency hoặc đổi engine/cards/settings/schema/version0.1.0.
- `src/app/tests.rs`: thêm regression actual button height32/48 logical px, footer giữ nguyên anchor desktop, clearance54/78 và pixel alpha0. Lần đầu32/33 pass, test clamp cũ fail vì giới hạn toàn popup <200 bỏ sót clearance mới; theo ngoại lệ người dùng duyệt, chỉ trừ khoảng trống mới đo từ button bounds trước so cùng ngưỡng200, giữ mọi kiểm tra preview<70/ba dòng/original/close. Final **33/33 app/offscreen + helper tests pass**, không failed/ignored, Windows MSVC2026-12-07, Cargo execution10,17 giây. Debug build exit0 (24,78 giây); final format check exit0, đã xem ảnh render offscreen. Không full suite, release/deploy/restart hoặc GUI native/DPI/click-through thật; Windows GNU dùng cùng source chưa cross-build, Linux/macOS library không đổi.
- `README.md`, `SPEC.md`, `docs/toast-layout.md`: đồng bộ clearance/TOAST-010, lệnh tái lập, lỗi cũ/ngoại lệ test và kết quả mới; giữ evidence lịch sử. Đã khảo sát tài liệu tracked; `docs/resource-monitor.md` không đổi vì chỉ mô tả bộ đo process ngoài app, không có benchmark mới. `docs/message-actions-plan.md` và các liên kết/kế hoạch đang được phiên khác viết giữ nguyên vì không đổi action/backend; không đổi build/target support, dependencies, schema hoặc quy ước agent. Không stage/commit/push.

### Build — release bản sửa và giữ credential

- Bổ sung theo yêu cầu người dùng, 2026-12-07: `cargo build --locked --offline --release --target-dir D:/Code/zrust-notify-cpui/target --bin zrust-notify-cpui` exit0, Windows MSVC, **41,59 giây** theo Cargo. Artifact `target/release/zrust-notify-cpui.exe`, **6.558.208 byte**, mới hơn source; sau build không còn cargo/rustc/link.
- Giữ nguyên `.env` cạnh process đang chạy ở `target/settings-final/release`, sao chép không ghi đè sang cạnh executable mới trong `target/release`; SHA256 khớp trước/sau build, cả hai bị Git ignore, không hiển thị credential. `README.md`, `SPEC.md`, `docs/toast-layout.md` cập nhật đường chạy/lệnh/bằng chứng và phân biệt với thời điểm chưa release bên trên. Không đổi source từ lần33 tests pass nên không chạy lại tests; không restart/deploy/launch app, đổi package0.1.0/schema/dependency, commit/push hoặc sửa tài liệu resource-monitor/message-actions độc lập.

> Agent: **ZCode** · Session Ref: `zcode/sess_d799eede-76c8-4bb5-9116-de9c8331f9ab` (kế hoạch message actions, 2026-12-07)

### Docs — kế hoạch reaction và reply/quote từng tin

- Thêm `docs/message-actions-plan.md`: lưu kết quả nghiên cứu và kế hoạch P0–P4 cho reaction/quoted reply trên toast một tin và nhiều tin; phân biệt gửi text hiện có với quote, quy định chọn đúng entry, target/payload bất biến, retry/idem và completion bảo toàn nháp/lựa chọn mới. Ghi yêu cầu backend/revision/contract/fixtures, dữ liệu `cliMsgId` và metadata quote đang thiếu, blockers MA-01–MA-10, acceptance matrix, lệnh kiểm đúng phạm vi, đính chính hiểu sai và phần chưa verify. Nguồn zca-js/repo bên cạnh chỉ là tham chiếu, chưa xác nhận backend zbus thực tế.
- `README.md`, `SPEC.md`, `docs/toast-layout.md`: thêm liên kết và ghi rõ hai tính năng chưa triển khai; giữ nguyên đặc tả runtime và bằng chứng tests lịch sử. `docs/resource-monitor.md` không đổi vì kế hoạch không thay công cụ đo process hay cung cấp benchmark mới. Không đổi source, dependency, package 0.1.0, replay/credential schema, target support hoặc hướng dẫn build hiện hành.
- Thay đổi chỉ Markdown: bỏ qua tests/build theo quy tắc docs-only; kiểm diff/whitespace và liên kết cục bộ. Chưa gọi API reaction/quote, kiểm GUI/live hoặc triển khai source; không deploy/restart app, stage/commit/push.

> Agent: **ZCode** · Session Ref: `zcode/20261207-074530` (commit sender/mention + toast animation, 2026-12-07)

### Fixed — tên người gửi và metadata @mention

- `src/engine/mod.rs`, `src/engine/sse.rs`: thêm span mention byte UTF-8 trong `Message`, đọc optional `payload.msg.mentions` theo offset UTF-16 và bỏ metadata sai kiểu/biên surrogate/trùng/chồng nhau mà không mất tin. Không đổi reply provenance, cursor, giao thức hoặc schema replay trên đĩa.
- `src/app.rs`, `src/app/toast.rs`: in đậm tiêu đề/người gửi nhóm; mention in đậm màu accent với nền nhẹ trong compact/expanded. `MessageBody` đo font thường/đậm và giữ span qua wrap/cắt 3 dòng để không che literal `...`; thiếu metadata dùng fallback token `@tên`, không nhận email/URL. Giữ body click, history, nháp và focus.

### Tests — kiểm chứng chung trước commit

- 2026-12-07, Windows MSVC: **71/71 scoped Rust tests pass** = app/offscreen + helper **32** + engine **18** + cards **21**; không failed/ignored. Thời gian execution theo Cargo lần lượt **7,89 giây**, **0,69 giây**, **0,03 giây**. Có regression metadata UTF-16/malformed, sender/mention pixel/wrap, fade hai chiều, height/reversal/reduced motion và các kiểm tra history/reply/draft. `cargo check` exit0 (**0,65 giây** theo Cargo); `cargo fmt --check` exit0. Lệnh tuyệt đối tại `docs/toast-layout.md`; đây là lần chạy mới cho toàn bộ source chuẩn bị commit, không cộng kết quả lịch sử.
- Không chạy full suite, settings hoặc script resource-monitor vì không đổi module/caller tương ứng; không build release lại/deploy/restart app. Windows GNU dùng cùng source UI nhưng chưa cross-build; library Linux/macOS, GUI Windows thật, node live/metadata và IME/DPI chưa verify.

### Docs — rà soát và đồng bộ trước commit

- Đã khảo sát bằng cả hai lệnh `git ls-files` theo global rules và đọc đủ `CHANGELOG.md`, `README.md`, `SPEC.md`, `docs/toast-layout.md`, `docs/resource-monitor.md`. Bốn tài liệu đầu đồng bộ hành vi sender/mention, opacity/height và kết quả mới **71/71**; các bằng chứng cũ giữ theo ngày, bao gồm ghi chú chưa commit/push ở thời điểm triển khai trước.
- `docs/resource-monitor.md` giữ nguyên vì chỉ mô tả bộ đo process ngoài app, không liên quan parser mention hoặc trình bày toast và không có benchmark CPU/RAM mới. Manifest/lockfile/docs cùng package **0.1.0**; không đổi dependency, build scripts, target support, credential/replay schema hoặc quy ước agent, nên các phần tài liệu đó giữ nguyên. Repo không có README/SPEC thay thế, tài liệu API/deploy hay instructions tracked khác cần cập nhật.

> Agent: **ZCode** · Session Ref: `zcode/sess_7bd6d3a6-bd0c-4f54-b7db-6cffe3df08e8` (toast fade/height animation, 2026-12-07)

### Fixed — chuyển tiếp độ mờ và chiều cao toast

- `src/app.rs`: dùng native keyed `Ui::animate_with` cho fade rõ ↔ mờ thay vì đổi opacity tức thời; 180 ms giữa hai endpoints, retarget từ giá trị đang vẽ khi hover/expanded/incoming. Nội suy riêng effective surface100%→10% và content100%→50%, giữ entry/exit progress và timer7/2 giây. Truyền điều kiện motion chung từ popup xuống card, motion tắt thì snap.
- `src/app.rs`, `src/app/toast.rs`: thêm phép đo presentation `Toast.content_height`; outer card giữ decoration/shadow, viewport riêng clip theo animated height, inner giữ intrinsic measure/padding/body/history/composer. Native scalar dùng normalization200 cố định: mốc180 ms/200 logical px, quãng ngắn kết thúc sớm; reverse/nội dung mới retarget liên tục. Stack layout/popup geometry theo chiều cao trung gian; giữ history cap, reply/draft/focus/keys và reduced motion, không thêm progress state/dependency/option.

### Tests — toast fade/height animation

- `src/app/tests.rs`: thêm3 regression clock giả16 ms/offscreen: fade qua pixel alpha trung gian, hover child đảo chiều trước khi mờ xong, leave đúng2 giây và incoming khôi phục; height expand/collapse/reversal, displacement toast kế tiếp, giữ nháp/focus/history; Windows motion flag false và theme motion0 snap không chờ thời gian, repaint dừng sau settle. Các test cũ vẫn kiểm deadlines/endpoints alpha/entry/exit/scroll/reply.
- 2026-12-07 Windows MSVC: **32/32 scoped app/offscreen + helper tests pass**, không failed/ignored, execution **9,49 giây**; không full suite. Ba test mới đã pass riêng. Assertion displacement bổ sung từng compile exit101 do trừ f32 khỏi f64; sửa `f64::from` tại assertion, giữ nguyên kiểm tra/ngưỡng rồi chạy lại cả32 pass.
- `cargo check` / release MSVC offline/locked exit0, **5,14 giây** / **40,00 giây** theo Cargo (thời gian build, không phải benchmark runtime); final format/whitespace checks exit0. Artifact `D:/Code/zrust-notify-cpui/target/settings-final/release/zrust-notify-cpui.exe`, **6.556.672 byte**, SHA256 `188eef5e95fdd542d52cfd331bcc12a4fb8389e8687686f656e3d4afd37f5dff`; sau build0 cargo/rustc/link. Chưa GUI Windows/native resize/DPI thật, scrolling hoặc tắt motion giữa transition; GNU cross-build/library Linux/macOS chưa chạy lại. Không deploy/launch/restart app.

### Docs — toast fade/height animation

- Khảo sát docs tracked bằng `git ls-files`: `CHANGELOG.md`, `README.md`, `SPEC.md`, `docs/toast-layout.md`, `docs/resource-monitor.md`. `README.md`, `SPEC.md`, `docs/toast-layout.md` đồng bộ fade hai chiều, height measurement/normalization, schema RAM, TOAST-009, lệnh tuyệt đối, evidence/điều kiện dừng và giới hạn chưa verify; giữ bằng chứng cũ theo ngày. `docs/resource-monitor.md` không đổi vì chỉ mô tả bộ đo process ngoài app, không mô tả animation/timer/layout, không có benchmark CPU/RAM mới.
- Package vẫn0.1.0; không đổi engine/cards/settings/protocol/schema đĩa/build scripts/target support/dependencies nên giữ docs các phần đó và không chạy lại tests module độc lập. Không commit/push; source engine/mention và thay đổi working tree có trước được giữ nguyên.

> Agent: **ZCode** · Session Ref: `zcode/sess_b9da015f-de3d-4824-8314-922f64fddfc8` (toast idle opacity, 2026-12-07)

### Added — toast tự mờ khi không tương tác

- `src/app/toast.rs`: thêm `Toast.dim_at`, `ARRIVAL_BRIGHT` 7 giây và `LEAVE_BRIGHT` 2 giây. Thẻ mới hoặc incoming cùng hội thoại đặt lại 7 giây; hover/expanded giữ rõ, compact hết hover tính 2 giây một lần. Snapshot/draft/send-state không reset deadline; giữ entry animation và Manager/history/nháp.
- `src/app.rs`: đến hạn giảm surface/border/shadow còn 10% opacity và text/content còn 50%; tách hệ số surface khỏi container để CPUI không nhân chữ xuống sai mức. Hover kể cả child control hoặc click mở rộng khôi phục độ rõ; collapse áp dụng lại hover/leave. Lên lịch `request_repaint_after` tại deadline thay vì repaint liên tục hoặc tạo thread riêng; hoạt động độc lập reduced motion, không auto-dismiss.

### Tests — toast idle opacity

- `src/app/tests.rs`: thêm 3 regression kiểm boundary 7/2 giây, hover lại hủy deadline, expanded/collapse, incoming reset riêng từng card cả motion bật/tắt và giữ entry/draft. Offscreen/pixel kiểm nền quanh 10%, chữ 50% composited lên nền, hover nút đóng khôi phục card, mở rộng/rời chuột vẫn rõ, reply giữ nháp, collapse bật lại timer và idle không busy-loop. Các regressions history/scroll/focus/reply/sender/mention có sẵn vẫn pass.
- 2026-12-07 Windows MSVC: **29/29 scoped app/offscreen + helper tests pass**, không failed/ignored, execution **4,51 giây**. Output mặc định đầu chỉ chạy 8 test cũ nên không dùng làm evidence; lệnh có manifest tuyệt đối và `target/settings-final` compile package từ repo hiện tại và thực thi đủ 29 test, gồm ba regression mới. Chưa xác định nguyên nhân stale output; không hạ/xóa/skip tests. Fmt check đầu exit1 vì layout code test mới; `cargo fmt` chỉ sửa file test, final format/whitespace checks exit0.
- `cargo check` và release build cùng manifest/output explicit đều exit0, Cargo báo **1,97 giây** / **12,04 giây**. Artifact `D:/Code/zrust-notify-cpui/target/settings-final/release/zrust-notify-cpui.exe`, **6.539.776 byte**, SHA256 `ef28b5ce3443658c9c9fea1619714d5769dbfe6814fbb015cf2c84dcbbeddc55`; 0 cargo/rustc/link sau build. Không deploy/launch/restart app đang chạy, full suite, GNU cross-build hoặc library Linux/macOS.

### Docs — toast idle opacity

- `README.md`, `SPEC.md`, `docs/toast-layout.md`: đồng bộ hành vi 7/2 giây, opacity nền/chữ, schema RAM `dim_at`, TOAST-008, lệnh manifest tuyệt đối và evidence/điều kiện dừng/giới hạn live; giữ các bằng chứng lịch sử theo ngày. `docs/resource-monitor.md` giữ nguyên vì chỉ mô tả bộ đo process ngoài app, không mô tả opacity/timer; engine/cards/settings/resource-monitor không đổi nên không chạy lại tests độc lập của chúng. Package vẫn 0.1.0, không thay dependency/protocol/replay/credential schema/target support hoặc commit/push.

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
