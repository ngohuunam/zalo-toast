# Zalo Toast

[![CI](https://github.com/ngohuunam/zalo-toast/actions/workflows/ci.yml/badge.svg)](https://github.com/ngohuunam/zalo-toast/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/ngohuunam/zalo-toast)](https://github.com/ngohuunam/zalo-toast/releases)
![Tests](https://img.shields.io/badge/tests-188%2F188%20passing-brightgreen)

**Thông báo Zalo dạng toast cho desktop Windows** — nhận tin nhắn Zalo theo thời gian thực từ một node [zrust](https://github.com/ngohuunam) qua giao thức zbus/1, hiển thị thành thẻ popup gọn ở góc màn hình, trả lời / react / trích dẫn ngay trên thẻ mà không cần mở ứng dụng Zalo.

Zalo Toast viết bằng **Rust** trên framework UI native [CPUI](https://github.com/DEEIX-AI/cpui) (render bằng CPU, không WebView, không GPU), thiết kế để chạy nền 24/7: nhẹ, không cướp focus khi tin đến, và mọi thao tác gửi đều có trạng thái rõ ràng.

## Tính năng

- **Định danh node trong Kết nối (v0.1.47):** dòng chỉ đọc hiển thị host:port từ địa chỉ node đang cấu hình và version zrust `data.node.version` lấy trong manifest poll hiện hữu (`GET /v1/bus/status`, không thêm request). Scheme, thông tin user/password, path, query và fragment không hiển thị; IPv6 giữ ngoặc và port. Đổi địa chỉ, ngắt kết nối hoặc nối lại không giữ version cũ; khi reconnect/silent chấm trạng thái chuyển amber `#f5c46b` (contrast 10.16:1 trên card `#1f1f23`), nhãn giữ nguyên. Host dài ellipsis theo font và bề rộng CPUI thực tế còn lại, giữ nguyên hậu tố version/trạng thái một dòng; tooltip đủ host an toàn. **GUI Windows thật/DPI/tooltip focus NOT_VERIFIED.**
- **Cửa sổ chat từ toast + lưu local opt-in (Chatwindow, v0.1.41):** nút phóng 22×22 (icon expand 16×16, tooltip `"Mở cửa sổ chat"`, hover/focus/pressed/faded, không giãn thẻ; click thẻ vẫn đọc) mở cửa sổ chat CPUI riêng 720×860 resize được, không skip-taskbar, nhớ vị trí/kích thước theo monitor, tiêu đề = tên hội thoại; header avatar+tên/chấm nối/icon khóa khi `can_reply=false`/menu `⋮`/`Lưu local: BẬT|TẮT`/`Thu về toast`/`✕ Tắt`; mỗi hội thoại tối đa 1 cửa sổ, nhiều hội thoại mở song song, hội thoại đang mở cửa sổ thì tin SSE vào thẳng cửa sổ không nhảy toast. Lịch sử trong RAM: mở tải 100 tin gần nhất ở đuôi, cuộn lên tải thêm 100/lần giữ scroll, tin mới SSE chèn cuối không nhảy scroll + badge `"tin mới ↓"`, phân cách ngày, gom người gửi, dedupe `msg_id`/`cli_msg_id`, quote SSE trong bong bóng; loading skeleton 5 dòng/rỗng `"Chưa có tin nhắn"`/lỗi node + Thử lại/mất nối banner vàng; Thu về toast (nút/Esc/Alt+F4) giữ RAM+draft, Tắt hẳn xoá RAM. Composer thật: Enter gửi, Shift+Enter xuống dòng, draft giữ khi thu về toast/mất nối, gửi qua đường send hiện có với `cli_msg_id`+`idem` ổn định, Sending → Failed giữ draft + nút Gửi lại cùng idem, không xếp hàng âm thầm; hover tin hiện react/reply-quote, picker 6 icon ngang kẹp cửa sổ không chồng, lane trích dẫn hủy được; ảnh placeholder bấm xem lớn + tải, file tải mọi loại, thiếu href báo rõ không crash; khóa `can_reply=false` ẩn composer + nêu lý do, vẫn xem/tải. **Lưu local mặc định TẮT (RAM-only, không ghi đĩa):** toggle opt-in từng hội thoại nhớ trong settings (`ZRUST_NOTIFY_CHAT_SAVE_LOCAL`); bật ghi `%APPDATA%\zalo-toast\chat\<account>\<conv_id>.jsonl` ngoài thư mục cài, append tin đã tải + SSE khử trùng `msg_id`, bỏ qua dòng dở cuối file, trần 5.000 tin/hội thoại cắt cũ nhất (rewrite atomic), chỉ metadata + href, file 0600/0700 Unix (`%APPDATA%` per-user Windows); mở lại khi bật đọc file hiện ngay (offline) rồi fetch bù khử trùng; tắt toggle còn dữ liệu hỏi `"Xóa luôn dữ liệu đã lưu? [Xóa] [Giữ lại]"`; menu `⋮` hiện dung lượng/số tin đã lưu + nút `"Xóa dữ liệu đã lưu"`. Render thật headless `results/chatwindow-render-2400.png`, log `results/d-tests.log` (`chatwindow` 16 test, `chat_history` 6, `chat_persist` 8, `cargo check windows-gnu` EXIT=0). **GUI Windows thật: NOT_VERIFIED**; thumbnail ảnh thật hiển thị placeholder chữ + chip tải.
- **Sửa 3 lỗi chatwindow & bộ lọc (v0.1.42):** (1) composer trong cửa sổ chat có hit-test riêng cho ô nhập — click vào ô nhập mới focus và nhận gõ phím/Backspace/Enter, click ra ngoài hoặc Esc bỏ focus; focus ring teal 2px (≥3:1) hiển thị rõ theo token hiện có. (2) Mở cửa sổ chat seed ngay tin RAM của hội thoại (cards/toast + tin cuối, khử trùng `msg_id`/`cli_msg_id`) vào `ChatHistory` trước khi fetch bù `/v1/history`; tin mới luôn vào `ChatHistory` trước nhánh cửa sổ; history lỗi/rỗng giữ nguyên tin seed, có dải lỗi + Thử lại khi lỗi và pill `Đang tải lịch sử…` khi đang tải có tin — không nuốt lỗi thành `Chưa có tin nhắn` thật (chỉ khi Loaded + 0 tin). (3) Nút `Xoá` bộ lọc tắt hẳn `enabled`, xoá selector/account/conversation/keyword và ghi `.env` ngay trong thao tác; mở lại app không tự bật lại lọc, chỉ bật khi owner chọn hội thoại. Bằng chứng: `tests/tcf_w1_regression.rs`, `tests/tcf_w2_regression.rs`, render thật `results/tcf-render-2400.png`; **GUI Windows thật: NOT_VERIFIED**.
- **Sửa 4 lỗi chatwindow theo gốc rễ w1/w2 (v0.1.45):** (a) chip tải ảnh/file trong bubble có đủ hover/press/focus-visible và trạng thái `Đang tải…` (khóa click lặp)/`Thử lại`/disabled thiếu link; click + href vẫn tải đúng cả trong nhóm khóa. (b) Toàn bộ nút cửa sổ chat (Lưu local, Thu về toast, Tắt, menu ⋮, Xóa dữ liệu đã lưu, Xóa/Giữ lại, Thử lại, Gửi lại, Hủy quote, Gửi) có hover/pressed/focus ring theo token mockup, canvas xin repaint khi di chuyển chuột giữa các nút, Tab/Shift+Tab + Enter/Space điều khiển bằng bàn phím, không reflow. (c) Icon `Thu về toast` thay glyph `⌄` bằng vector viewBox 24×24 nét 1.75px (chevron vào khay toast), căn giữa quang học trong ô 24×24, giữ hit rect 132×32. (d) Trạng thái kết nối cửa sổ chat đọc structured `ConnectionTracker::stream_link()` thay vì chuỗi `self.status` dùng chung; thông báo tải/phím tắt không còn làm chat hiện `mất nối` giả, reconnect về `Connected` cập nhật cửa sổ đang mở, không tạo SSE/client_id trùng. Render thật `results/tdh-render-2400.png`, log `results/tdh-w3-test.log`; owner duyệt render 2026-12-21 17:04+07; **GUI Windows thật: NOT_VERIFIED**.
- **Bus unfit/degraded**: cửa sổ cài đặt hiện tiếng Việt nêu cụ thể mục fitness fail/warn từ manifest (tên check, vệ tinh/tài khoản, detail); degraded có warn vẫn kết nối và cảnh báo không bị trạng thái kết nối ghi đè mất. **DEGRADED-A (Unreleased):** cảnh báo degraded liệt kê warn THEO NHÓM (`failed`/`buffered`/nhóm khác) kèm count + mẫu `detail` riêng từng nhóm — không gắn mẫu nhóm này cho nhóm khác; nhóm thiếu mẫu riêng chỉ hiện count "chưa có mẫu riêng"; warn không suy được nhóm giữ nguyên văn cũ. Ca thật 19 failed CDN + 6 buffered `TOO_LARGE` nay hiện đúng nhóm (xem SPEC.md mục DEGRADED-A + `results/degraded-a-render-degraded.png`). **UNFIT-A (Unreleased):** client tự phân loại từng fitness check thành Blocking/Warning/Info — chỉ `envelope_supported` fail, check lạ tên chứa `envelope`/`auth`/`contract`, format/contracts lệch, verdict lạ, HTTP 401/403 chặn; `satellite_in_sync` (mọi mức lag), `promote_backlog`, `log_size`, `guard_log_active`, `cursor_valid`, `envelope_supported` warn và check lạ còn lại chỉ cảnh báo mà VẪN kết nối nhận/gửi tin; `account_live`/`auth_mode`/`legacy_break_glass` chỉ hiện trong Chi tiết. Nhiều cảnh báo gộp mục nặng nhất + `(và N mục nữa)`, danh sách đầy đủ giữ nguyên detail gốc của node. **UNFIT-B (Unreleased):** khi đang nối mà có cảnh báo, engine tự poll lại manifest mỗi 60s qua cùng đường preflight (không mở SSE mới): node hết cảnh báo → tự về trạng thái `Đã kết nối` bình thường + 1 dòng log, cảnh báo đổi mục → cập nhật tại chỗ không nháy, node chuyển sang chặn thật → đóng SSE và về trạng thái chặn; chặn thật tự thử lại theo backoff 5s → 15s → 30s → 60s (jitter, trần 60s), auth 401/403 thử lại 60s và đọc lại `.env` mỗi lần thử (token đổi → app nạp lại `.env` và nối lại ngay); poll lỗi mạng 1–2 lần giữ nguyên trạng thái, lần thứ 3 mới coi mất node (LinkDown); nút Kết nối thử ngay và reset backoff. **UNFIT-C (Unreleased):** banner cảnh báo trong thẻ Kết nối không có nút đóng + panel `Chi tiết` từng check (mã gốc/detail gốc, `Kiểm lại ngay` gọi `recheck_now` ngay không mở SSE mới) + tray vàng kể cả khi live; hết cảnh báo tự xanh/ẩn banner; footer Danh bạ có dòng cảnh báo gọn.

- **Tải mọi file đính kèm (file-b, Unreleased):** mỗi tin có file đính kèm href (PDF, doc/docx, xls/xlsx, zip/rar, video, audio, file lạ/không đuôi) có nút **↓ 22×22** trong hàng giống nút tải ảnh: bấm một lần tải về **Downloads**, hiện `…` (kèm % chỉ khi có Content-Length) → `✓` (tooltip đường dẫn đầy đủ; bấm lại mở Explorer chọn file, không chạy file) hoặc `!` (câu lỗi tiếng Việt rõ, bấm lại thử lại). Không giãn row/card, không reflow, không tự tải; nhóm khoá vẫn tải được (react/reply ẩn); ảnh giữ đúng một nút ảnh. Chặn 100 MiB, timeout 10s/60s, hủy khi thẻ đóng, tối đa 2 tải song song. **GUI Windows thật: NOT_VERIFIED** (mới render offscreen + test).
- **Toast thời gian thực**: popup neo góc dưới-phải vùng làm việc của màn hình đã chọn, tối đa **5 thẻ hội thoại** + bộ đếm thẻ tràn, nền trong suốt theo pixel, không cướp focus khi tin đến.
- **Gom theo hội thoại, giữ lịch sử**: tin cùng tài khoản / Conversation ID / loại user-group và provenance cập nhật một thẻ, không gom theo tên người gửi. Giữ nháp, focus và trạng thái mở rộng; chặn replay cùng message ID khác rỗng trong thẻ đang mở. Thẻ thu gọn mặc định hiện khoảng 5 preview mới nhất, tối đa 3 dòng đã wrap mỗi tin và dấu `...` nếu còn nội dung; cuộn lên xem tin cũ. Mở rộng để đọc đủ và soạn trả lời. Lịch sử ở RAM, không bị cắt theo viewport.
- **Trả lời ngay trên thẻ**: Enter để gửi; đích trả lời luôn là đúng tài khoản / hội thoại của tin nguồn. Tin mới hoặc nháp sửa trong lúc gửi phải được giữ, kể cả buffer editor trong cùng frame hoàn tất gửi.
- **React & trích dẫn (quote)**: thả cảm xúc bằng bộ chọn icon (6 biểu tượng cơ bản của Zalo — phần còn lại Zalo để sau nút + trả phí), trả lời kèm trích dẫn tin gốc có chip xem trước và icon "−" để hủy. Khi rê chuột lên từng tin trong toast compact hoặc expanded, nút react/reply hiện trong cột action riêng của tin — như mọi control nhỏ của toast, chúng nghỉ ở 30px và phóng lên 40px khi hover để dễ bấm; hover ở compact bung riêng tin đó tại chỗ (hiện đủ nội dung, không overlay chồng lên hàng kề) mà không mở rộng cả toast. Bấm nút react thì gửi ngay 👍 mặc định; giữ hover trên nút react 500 ms thì bộ chọn 6 icon mới mở, và tự đóng khi rời khỏi vùng gộp (nút react + cầu nối 8 px + toàn bộ panel picker 200×30, kể cả khe giữa 6 ô) quá 300 ms; chuột đi qua hàng tin khác trong vùng gộp không làm picker tắt. Khi picker đang mở (kể cả trong 300 ms grace), chỉ hàng sở hữu picker được vẽ nút hover react/reply; các hàng khác không vẽ nút hover nên không chồng icon dưới picker, và vỏ picker là nền đục alpha=1 che kín cả mép lẫn khe giữa 6 ô; picker đóng thì nút hover của hàng đang hover hiện lại. Reply chọn đúng tin làm quote target và mở composer; gửi bằng icon ">" cuối hàng ô nhập, thu gọn bằng nút "Thu nhỏ" ở header thẻ. Spinner gửi chiếm khung 30×30 logical px.
- **Tôn trọng trạng thái hội thoại**: khi node cấp advisory `can_reply = false`, thẻ ẩn ô trả lời; lỗi 119, `SEND_PREFLIGHT` và `SEND_BLOCKED` giữ nguyên thông báo không rỗng từ node và cho thử lại rõ ràng, giữ nháp/quote. Không tự cache trạng thái khóa/chặn phía app. Từ lock-c, header thẻ hiện icon khoá/chặn: nhóm bị tắt chat = ổ khoá amber, 1-1 bị chặn = vòng gạch chéo đỏ nhạt (16×16, trước tên, không giãn header/wrap; faded mờ cùng thẻ; chỉ khi `can_reply == false`, thiếu advisory fail-open không icon). Rê chuột lên icon hiện tooltip lý do bằng cơ chế tooltip CPUI sẵn có (overlay, không đổi layout, delay 250 ms): `group_locked` → "Nhóm đã tắt chat — không thể trả lời", `counterpart_blocked` → "Đã chặn — không thể trả lời", `not_member` → "Nhóm không cho trả lời", reason rỗng/lạ fallback theo loại hội thoại. Icon không phải nút, không focus, bấm không mở composer. Khi chưa có advisory, app probe `interaction-state` cho cả nhóm lẫn 1-1 (`{"to":id}`), cache 5 giây, đã có advisory thì không probe lại. **GUI Windows thật: NOT_VERIFIED.**
- **Đăng nhập lại bằng QR ngay trong app**: khi phiên Zalo trên node hết hạn, bấm "Quét QR đăng nhập lại" trong cửa sổ chính — node tạo mã QR và stream thẳng về panel trong app (đếm ngược 100 giây, hết hạn tự thay mã mới), quét bằng điện thoại là node tự nhận phiên mới và nối lại, không cần mở terminal hay lấy file ảnh QR từ node.
- **Báo sức khỏe kết nối Zalo**: app nghe thêm sự kiện `health` của node — khi listener trên node mất kết nối Zalo, app hiện một **alert lỗi riêng** ghim trên chồng toast (không phải thẻ tin nhắn: không tính vào giới hạn 5 thẻ, không bị tin mới đẩy đi, lệnh Tắt hết không gỡ) — chỉ một câu ngắn "Mất kết nối Zalo" (có nhịp pulse kiểu heartbeat trong lúc node đang thử lại) và nút đóng (ẩn 15 phút); chi tiết nằm ở dòng trạng thái tài khoản trong nhóm Kết nối (đổi sang MẤT KẾT NỐI kèm giờ mất và lỗi cuối). Phiên chết hẳn thì alert đỏ "Phiên Zalo đã hết hạn". Node nối lại thì alert lỗi thay bằng thông báo xanh "Đã kết nối lại Zalo", tự tắt sau vài giây. Đường app ↔ node có họ alert riêng cùng khuôn một câu: "Không kết nối được tới node" khi không tới được node (tự gỡ khi nối lại được, khi node báo health `up`, hoặc khi tin mới vào — không kẹt trên tin đang chảy), "Node từ chối đăng nhập" khi node từ chối token — khi nhiều alert cùng sống, alert link/xác thực che alert health theo độ ưu tiên đã chốt trong SPEC.
- **Phân biệt lỗi gửi thật**: phản hồi `msgId = "0"` là *không giao được* — không báo thành công giả, không xóa nháp.
- **Tên người gửi & @mention nổi bật**: tên in đậm, mention màu nhấn trong cả hai chế độ. Metadata mention được chuyển UTF-16 sang UTF-8 an toàn; thiếu metadata dùng fallback `@tên` liền nhau, tránh email. Chưa xác minh metadata qua node live.
- **Animation & tự mờ**: fade/slide, nội suy chiều cao đo thật; tôn trọng reduced motion. Tin mới rõ 7 giây rồi nền còn 10%, nội dung 50%; hover khôi phục; composer đang mở/đang gõ/editor focus cũng giữ cả thẻ rõ và không shrink, đóng composer/mất focus chờ 7 giây rồi mới fade, còn rời hover thuần hoặc thẻ thu gọn chờ 2 giây; draft còn lại một mình không giữ sáng vĩnh viễn; thẻ mở rộng luôn rõ. Không auto-dismiss. Hover **Tắt hết** giữ rõ và pause animation/countdown toàn stack; rời nút có grace 2 giây. Nút chỉ hiện khi có hơn một thẻ live; slot footer trong suốt vẫn được giữ để toast đơn không đổi vị trí.
- **Chọn màn hình thông báo**: chuyển từ form hoặc menu khay, giữ nguyên thẻ/nháp; màn hình đã lưu biến mất thì dùng màn hình chính.
- **Icon khay động theo kết nối (v0.1.44):** chấm màu trên biểu tượng khay phản ánh trạng thái thật: XANH = đã nối (live, kể cả còn cảnh báo không chặn/degraded — cảnh báo chỉ hiện banner/Chi tiết, không ép vàng), VÀNG = đang nối/đang kết nối lại/luồng im lặng/health down/login chờ, ĐỎ = mất nối (linkdown/auth denied/lỗi kết nối/needs_login), XÁM = tắt/chưa cấu hình/đã ngắt. Icon + tooltip đổi runtime mỗi lần trạng thái đổi (không chỉ lúc khởi động); tooltip chứa chữ trạng thái + version (`Zalo Toast v… · Đã nối/Đang nối/Mất nối/Tắt`). Resource exe/shortcut tĩnh dùng biến thể XÁM (chưa chạy = tắt).
- **Khay hệ thống & form cấu hình**: cửa sổ chính giữ kết nối/settings/status và trả lời inline/trích dẫn của main (Issue #1), không còn danh sách 12 tin gần nhất. Popup vẫn hỗ trợ trả lời/react/trích dẫn. `--demo` tạo thẻ thử không chạm mạng; `--tray` khởi động ẩn.
- **Lưu/nạp `.env` tùy chọn**: tự nạp file cạnh executable; đủ node/token thì tự kết nối ẩn và báo một lần qua khay khi SSE mở thành công. Lỗi cấu hình/kết nối ban đầu hoặc khay không sẵn sàng mở form. Token được che trên form nhưng file lưu là **plaintext**; chỉ bấm **Lưu .env** mới ghi token ra đĩa.
- **Đo CPU/RAM ngoài app**: script PowerShell theo PID hoặc tên, không cần build/restart, không đọc credential; xem [resource monitor](docs/resource-monitor.md).

### Panel Danh bạ CPUI — Unreleased (thay vỏ Win32)

**Bubble Danh bạ (show-d, 2026-12-17; persist sửa gốc ở lock-b):** khi chạy nền (Danh bạ ✓) app hiện **bubble vuông 44×44 bo góc r=8** (cùng style panel, không tròn) ở mép trái giữa dọc màn hình hoặc tại vị trí đã kéo — bấm bubble để mở panel (slide-in, không cướp focus; tải danh bạ lần đầu hoặc khi cache quá 7 phút / lỗi, còn tươi thì hiện ngay 0 fetch; bubble ẩn khi panel mở), tooltip "Danh bạ — bấm để mở". Nút **Thu gọn** trên header cạnh × (hoặc Esc / rời chuột 1 giây) thu panel về bubble đúng vị trí đã kéo, vẫn giữ ✓; rê lại trong 1 giây hủy hẹn thu. Vị trí bubble, trạng thái bật/tắt và đang mở panel hay bubble được lưu atomic trong `%APPDATA%\zalo-toast\contacts-state.json` (ngoài thư mục cài, không bị update thay; tự migrate giá trị cũ từ `.env`; file hỏng → mặc định an toàn); khởi động lại khôi phục đúng panel đang mở, bubble tại vị trí đã kéo, hoặc tắt hẳn (✓ khôi phục đúng). Bấm × hoặc tắt tray → tắt hẳn, bubble biến mất, ✓ mất, nhớ qua restart. Đã bỏ hẳn cơ chế rê mép trái để mở panel. **GUI Windows thật: NOT_VERIFIED.**

Panel Danh bạ nay là cửa sổ **CPUI thật** (360×720, nền tối, không viền) thay cho vỏ Win32 cũ; bố cục/hình ảnh theo mock-b. Hành vi người dùng thấy:

- Menu chuột phải mục **Danh bạ** là công tắc bật/tắt **chạy nền** panel: ✓ = đang chạy nền (kể cả khi panel ẩn), không ✓ = tắt hẳn; nhãn luôn là **Danh bạ**, trạng thái lưu qua lần khởi động sau. Mục nằm ngay dưới **Mở Zalo Toast**.
- **Bật Danh bạ từ menu khay → bubble hiện ngay** (không mở panel, không tải danh bạ, ✓ giữ); bấm bubble → panel trượt vào (tải danh bạ nếu lần đầu/quá 7 phút/lỗi), không cướp focus. **Sau khi khởi động lại app**, trạng thái được khôi phục đúng như lúc đóng: đang mở panel → mở lại panel (tải danh bạ, không cướp focus); đang ở bubble → bubble hiện tại vị trí đã kéo; đã tắt → không mở gì; ✓ khay khôi phục đúng. Rời chuột khỏi panel đúng **1 giây** / **Esc** / nút **Thu gọn** → panel thu về bubble tại vị trí đã kéo (✓ vẫn giữ); rê lại trong 1 giây → hủy hẹn ẩn. Bấm **×** trên panel hoặc tắt tray → tắt hẳn (bỏ ✓, nhớ qua khởi động sau).
- Tooltip khay (v0.1.44): `Zalo Toast v0.1.48 · <nhãn trạng thái>` (nhãn Đã nối/Đang nối/Mất nối/Tắt) cho mọi trạng thái và cờ thông báo bật/tắt. Left-click vào icon khay vẫn mở app chính; chỉ chuột phải mới mở menu.
- Panel trượt mở/đóng 240 ms (ease-out-cubic, transform + opacity), tôn trọng cài đặt tắt animation. Thanh cuộn là overlay, không đẩy hàng.
- Trong panel: ghim/bỏ ghim, lọc chưa đọc, tự tải ảnh, tìm kiếm, click thân dòng (chọn hội thoại — không bật lọc thông báo), nút riêng **Lọc hội thoại** (chỉ nút này bật exact-filter toàn cục), **Thử lại** khi lỗi và nút **Tải lại** nhỏ ở footer (khi đã tải xong) hoạt động như mô tả ở mục Danh bạ bên dưới. Mở lại trong 7 phút không tải lại; quá 7 phút làm mới nền giữ danh sách, dải trạng thái hiện "Đang làm mới…" / lỗi "Lỗi làm mới · Thử lại".

Build/run không đổi: vẫn `./scripts/build.ps1 -Test` trên Windows; không thêm lệnh hay cấu hình mới. **GUI Windows thật NOT_VERIFIED**; chấm xanh presence trên avatar là **NOT_WIRED** (Directory không có presence) — điểm khác duy nhất còn lại so với mock-b. Chi tiết contract và giới hạn: [SPEC.md](SPEC.md) mục "Panel Danh bạ CPUI thay vỏ Win32".

### Danh bạ — Unreleased (contacts-g)

Mục danh bạ dạng thẻ ghim/danh sách theo brief contacts-g (bảng đôi, icon trên hàng). Panel B: mục "Đã ghim" nổi trên cùng các thẻ ghim bên nhau (thẻ cao 120px; contacts-h: tên neo y+48, tin cuối neo y+68 và hàng icon neo đáy y+86 nên tin cuối đọc trọn, tách hẳn trên hàng icon ở mọi độ dài), mục "Gần đây" dạng danh sách dưới; ô tìm kiếm trên cùng lọc cả hai mục. Cuộn tới cuối "Gần đây" tự tải trang kế qua cursor (trang đầu nạp khi mở panel); có dòng "Đang tải thêm…". Lỗi tải trang kế chỉ hiện dải "Chưa tải hết danh bạ" + nút Thử lại, không xóa danh sách đã có. Hàng: avatar tròn (ảnh `avatar_url` khi tải được, thiếu/lỗi → chữ cái đầu trên nền màu xác định theo khóa), tên 1 dòng ellipsis, tin cuối 1 dòng ellipsis, giờ, badge chưa đọc, khóa vàng khi `can_reply=false`; ba icon ghim/lọc/tự tải ngay trên hàng (sáng = bật, mờ = tắt, hover hiện tooltip) bấm bật/tắt tại chỗ không mở thẻ; bấm thân hàng mới mở thẻ/lịch sử. Bỏ checkbox "Bấm dòng để bật/tắt lọc". Trạng thái rỗng: đang tải lần đầu, trống thật (hướng dẫn kiểm tra kết nối/tài khoản), lỗi tải phân biệt 404-chưa-deploy với lỗi khác kèm nút Thử lại. Nạp danh sách không phát toast.

#### Contract bấm Danh bạ (click-b/click-c3)

- Mỗi icon ghim / lọc / tự tải và thân hàng là một **vùng bấm riêng**: click vào icon đổi đúng tùy chọn đó, click thân hàng mới chọn dòng (mở thẻ/lịch sử). Click icon **không** phát sự kiện chọn dòng phụ.
- **Thử lại** khi đã có dòng SSE nhưng chưa có con trỏ (trang đầu chưa bao giờ nạp thành công): tải lại **trang đầu** và **giữ các dòng đang hiện** — không xóa danh sách, không phát lại chọn dòng, `is_loading` phải hiện (không im lặng). Khi chưa kết nối node, Thử lại trên danh bạ rỗng ghi trạng thái `Failed(NotConnected)` rõ ràng, không treo "Đang tải…".
- Mở Danh bạ từ khay an toàn ở mọi trạng thái (traycrash-a): chưa kết nối hiện "Chưa kết nối node" kèm Thử lại; node chưa có endpoint hiện "Node chưa có danh bạ"; avatar lỗi/chậm hiện chữ cái đầu thay vì treo bảng. Đóng/mở lặp không rò cửa sổ, app không tắt.

#### Phạm vi kiểm chứng

- **Endpoint backend:** `GET /v1/accounts/{account}/conversations` đã deploy trên canary ISB1, ghi nhận 1155 hội thoại ngày 2026-12-16.
- **Linux/headless:** test `clickb_*` (6) được kiểm chứng qua `cargo test --test toast_headless`; đây là bằng chứng kiểm thử đã có, không phải lần chạy mới của đợt dọn README.
- **GUI Windows thật: NOT_VERIFIED.** Endpoint canary và kiểm thử Linux/headless không thay thế nghiệm thu thao tác trên Windows thật.

### Ghim và lọc toast — Unreleased (pinfilter-a)

**Hành vi dự kiến, chưa nghiệm thu Windows UX:**

- Tiêu đề thẻ nằm trên một dòng. Tên dài được rút gọn để chừa chỗ cho số tin và giờ. Ba nút **Ghim**, **Lọc** và **Tự tải ảnh** chỉ hiện biểu tượng. Rê chuột lên từng nút để xem thao tác.
- Bấm chuông để chặn popup mới của hội thoại. Khi lọc bật, chuông có gạch chéo. Thẻ đã ghim đang hiện vẫn nhận tin tại chỗ. Bấm lại để cho phép popup từ tin mới tiếp theo. Ứng dụng nhớ lựa chọn theo từng tài khoản và hội thoại trong `toast-filters.json` cạnh `.env`.
- Bấm biểu tượng ghim để ghim hoặc bỏ ghim. Card ghim đứng trước card thường, không tự shrink sau 7 giây, không bị đẩy khỏi stack khi đạt 5 thẻ; tin mới cùng hội thoại cập nhật ngay card ghim. Bỏ ghim trở về quy tắc thông thường. Trạng thái ghim được lưu qua settings `.env` và nạp lại sau restart; nội dung/nháp/history vẫn chỉ ở RAM, không được khôi phục chỉ vì ghim.
- Bật **lọc hiển thị** trong settings gọn: từ khóa, conversation/nhóm và account. Các chiều kết hợp **AND**, chiều rỗng không hạn chế; substring không phân biệt hoa/thường. Keyword xét từng tin trong lịch sử, conversation/nhóm xét ID hoặc tên, account xét ID. Chỉ hàng khớp xuất hiện; card hiện khi còn ít nhất một hàng khớp. Không có công tắc riêng direct/group. Đây là lọc cục bộ, khác Account ID / Conversation ID dùng để giới hạn subscription khi kết nối.
- **Mặc định TẮT + chọn hội thoại tường minh (tfd-w3, v0.1.46):** checkbox "Lọc thông báo" mặc định không tick, `0 tin bị lọc`, không có chip/Xoá; click thân dòng Danh bạ chỉ chọn hội thoại, không bật lọc hay ghi `.env`. Mỗi dòng gần đây có nút riêng **Lọc hội thoại**; chỉ bấm nút này mới áp đúng hội thoại bằng `ToastFilter::for_contact`, tick lọc, hiện chip + **Xoá**, và persist schema v2. State cũ (thiếu `version`/schema cũ, kể cả `@pin:` hoặc only-conversation cũ) bị bỏ an toàn khi nạp; ghim vẫn độc lập. Lựa chọn owner bật và checkbox được giữ qua restart/update. Bấm **Xoá** xoá hẳn cả `.env` lẫn `toast-filters.json` để restart không quay lại.
- Tin không khớp bị ẩn nhưng được giữ trong phiên, có số đếm **tin bị lọc** gọn và riêng với bộ đếm overflow. Tắt lọc hiện lại dữ liệu bị ẩn ngay trong giới hạn năm card thường; phần dư giữ trong RAM, hiện qua bộ đếm overflow và trở lại khi có chỗ hoặc thu hẹp lọc. Ghim vẫn chịu bộ lọc hiển thị trong `.env`: card ghim bị ẩn vẫn giữ ghim, khớp lại/tắt lọc thì trở lại trước card thường. Công tắc và điều kiện lọc cũng lưu bền qua `.env`; không lưu payload chat.
- Không đổi luật toast **18–22**: nút ghim thuộc header; action/picker vẫn là overlay trong body, không đè header, không reflow hoặc reserved lane, nhóm khóa không có react/reply/composer. Lọc không che alert sức khỏe toàn cục.

Mục này bổ sung semantics cho bản chưa phát hành, không xác nhận implementation hay test pass. Đợt docs này không chạy tests/build; Linux/headless hoặc cross-check không thay nghiệm thu Windows thật (header/stack/timer/ẩn–khôi phục/số đếm/restart/overlay/nhóm khóa/DPI). Xem [contract và giới hạn](SPEC.md#ghim-và-lọc-toast--unreleased-pinfilter-a). Các mô tả cap 5/timer phía trên là hành vi thường; card ghim là ngoại lệ theo contract mới.


**Kết quả pinfilter-c trên Linux.** Cả 36 kiểm thử đều đạt, gồm `locked` 5/5 (luật 22), luật 18–21 4/4, model/persistence 14/14, renderer/pin-timer/preferences 4/4 và settings 9/9. Lệnh `cargo check --offline --target x86_64-pc-windows-gnu -j 1 --all-targets` trả về mã 0. Trước khi sửa, `rd_a_locked_message_remains_readable_and_unknown_remains_replyable` dừng ở assertion `popup_size` vì môi trường headless thiếu vùng làm việc. Sau khi `settle` dùng vùng làm việc mô phỏng, các assertion giữ nguyên và đều đạt, kể cả kiểm tra tin bị khóa vẫn đọc được và tin có trạng thái `unknown` vẫn trả lời được. Baseline được monitor thu sau khi worker bắt đầu (2026-12-13T02:39:14.552541+00:00), không phải pristine/pre-pinfilter; bằng chứng này không đủ chứng minh lỗi tồn tại trước pinfilter hoặc loại trừ regression pinfilter. Bộ đếm là số tin lịch sử bị lọc (kể cả trong card còn tin khớp), không phải số thẻ ẩn; snapshot chỉ hiện hàng khớp. Tắt lọc khôi phục trong cap 5 card thường (card ghim không tính vào cap); phần dư giữ trong RAM và tính vào overflow, trở lại khi có chỗ hoặc thu hẹp lọc, không tạm vượt cap. Ghim/lọc tự lưu chỉ preferences, không tự ghi credential đang sửa trên form. Xem `results/pinfilter-c.evidence.log` trong workspace của job. Windows UX thật vẫn chờ owner nghiệm thu.

Chi tiết layout, timer, hover và bằng chứng lịch sử: [docs/toast-layout.md](docs/toast-layout.md). Trạng thái hợp nhất và giới hạn xác minh: [docs/merge-ui-line.md](docs/merge-ui-line.md).

## Thông số & benchmark

**Bằng chứng kiểm mới:** CI Windows ngày 2026-12-09 (run 48329002108) đạt **188/188 Rust tests pass** (98 library + 90 app, 0 failed; 0 doctests). Badge phản ánh lần chạy này; không phải kiểm nghiệm GUI desktop hoặc node/Zalo live.

**Bằng chứng lịch sử, không phải benchmark hoặc số test hiện tại.** Số liệu v0.1.1 dưới đây được giữ từ README main (Windows CI/desktop); chưa đo lại sau hợp nhất:

| Thông số | Giá trị lịch sử v0.1.1 |
| --- | --- |
| Kích thước executable | **7.006.208 byte (~6,7 MiB)** |
| Kích thước gói release (.zip) | **3.156.168 byte (~3,0 MiB)** |
| RAM khi chạy nền (idle) | **28–30 MB** |
| CPU khi idle | **~0%** |
| Bộ test tự động | **82 test pass, 0 fail** (60 library + 22 app/UI), số lịch sử v0.1.1 trên Windows CI |

Số đo riêng của nhánh UI, ghi trong [docs/resource-monitor.md](docs/resource-monitor.md), ngày **2026-12-06**, Windows PowerShell 5.1, máy **4 logical CPU**: ba mẫu app đang chạy lúc 12:30:34–12:30:36 cho **CPU 0,00%, RAM Working Set 29,30–29,31 MiB**, cửa sổ đo thực **1,031–1,292 giây**. Đây là snapshot idle, không tương tác UI; không chứng minh binary khớp source merge, không phải workload benchmark. Sáu scoped checks của script là bằng chứng riêng, không cộng vào Rust tests.

| Giới hạn / cấu hình thiết kế | Giá trị |
| --- | --- |
| Thẻ toast đồng thời | 5 thẻ hội thoại + bộ đếm thẻ tràn |
| Viewport lịch sử | tối đa `min(240 logical px, 30% chiều cao work-area)`; compact còn giới hạn theo chiều cao đo thật của 5 preview cuối |
| Animation | vào 180 ms / ra 140 ms; fade 180 ms giữa hai mức cuối; chiều cao 180 ms cho 200 logical px, quãng ngắn kết thúc sớm |
| Kết nối | SSE; keepalive `: ping` ~15s, watchdog im lặng 45s, backoff 1s → 30s lặp lại; đóng/update chủ động gửi FIN ≤2s và không reconnect; header `X-Client-Id` bền theo máy+account |
| Gửi trả lời thông thường | tối đa 4 lần thử cùng khóa idempotency khi nội dung không đổi; lỗi policy/119 hoặc nondelivery không tự retry |

Thời lượng animation là hằng số thiết kế, không phải số đo độ trễ desktop.

## Khi node báo vệ tinh lệch hoặc unfit

Nếu node báo một mục cảnh báo không chặn, ví dụ đồng bộ lưu trữ/vệ tinh bị lệch, ứng dụng **vẫn kết nối và vẫn nhận/gửi tin bình thường**. Cửa sổ chính hiện banner vàng trong thẻ Kết nối kèm nút **Chi tiết** để xem từng mục kiểm tra, mã gốc và chi tiết đầy đủ từ node; biểu tượng khay chuyển vàng kể cả khi đang live. Ứng dụng tự kiểm tra lại manifest mỗi 60 giây khi còn cảnh báo và tự ẩn banner, đưa khay về xanh khi node hết cảnh báo.

- **Bạn không cần làm gì** khi node chỉ có cảnh báo không chặn: không cần bấm Kết nối lại, không cần mở lại ứng dụng, không cần nhờ người trực node. Bạn có thể bấm **Kiểm lại ngay** trong panel Chi tiết để kiểm tra tức thì, hoặc để ứng dụng tự kiểm.
- **Chỉ khi ứng dụng báo chặn thật** (ví dụ luồng tin hỗ trợ envelope bị lỗi, sai token/thiếu quyền 401/403, hoặc node sai định dạng/hợp đồng không nhận diện được) thì kết nối mới dừng; khi đó khay chuyển đỏ, ứng dụng tự thử lại theo backoff 5s → 15s → 30s → 60s. Với lỗi token/quyền, hãy sửa `.env` rồi bấm **Kết nối**; ứng dụng cũng tự đọc lại `.env` khi thử lại.
- Banner cảnh báo **không có nút đóng tay**: khi node hết lỗi, banner tự biến mất và khay về xanh. Không đổi mật khẩu/token định kỳ vì cảnh báo vệ tinh; cảnh báo này không chặn tin nhắn.
- Trạng thái loading/đang kiểm, lỗi kiểm lại, danh sách rỗng và nút bị vô hiệu hóa đều hiển thị rõ trong panel Chi tiết; đóng panel bằng **Đóng** hoặc **Esc**. Render tham chiếu: `results/unfit-d-render-2400.png` (chờ duyệt trước khi phát hành).

## Yêu cầu backend

Zalo Toast là app hiển thị — nó không tự nói chuyện với Zalo. Backend bắt buộc:

- **Một node [zrust](https://github.com/ngohuunam) đang chạy, phiên bản ≥ 0.22.4** để có endpoint react/quote và `provide`/`extra.interaction` cho `can_reply`; node cũ hơn không cung cấp đầy đủ hành vi này.
- **Tín hiệu sức khỏe kết nối** (thẻ "Mất kết nối Zalo" / "Phiên đã hết hạn") cần node có tính năng CONNECTION-HEALTH — bản zrust sau 0.22.4 (đã nghiệm thu trên node thật từ 2026-12-09). Node chưa có tính năng này thì app chạy bình thường, chỉ không hiện các thẻ sức khỏe đó.
- Node phục vụ **HTTP + SSE theo zbus/1**, có manifest `zrust-bus-manifest/1` để tiền kiểm tra.
- **Danh bạ tải toàn bộ** dùng endpoint `GET /v1/accounts/{account}/conversations` trên node zrust. Endpoint đã deploy trên **canary ISB1 (1155 hội thoại, 2026-12-16)**; trạng thái này là bằng chứng backend riêng, **GUI Windows thật vẫn NOT_VERIFIED**. Khi node đang dùng chưa có endpoint, danh bạ chỉ dùng các hội thoại quan sát được từ luồng tin đến trong phiên (xem mục Danh bạ — Unreleased).
- **Ít nhất một tài khoản Zalo đã đăng nhập trên node**.
- **Operator token** có ba capability `data.read`, `data.events`, `zalo.act`.
- **Đường mạng** từ app tới node (LAN, Tailscale hoặc HTTPS; HTTP chỉ dùng trong mạng nội bộ tin cậy).

## Cài đặt

1. Tải bản đã phát hành tại [Releases](https://github.com/ngohuunam/zalo-toast/releases) và giải nén. Bản phát hành mới nhất tại thời điểm tài liệu này là **0.1.48** (khớp `Cargo.toml`); hãy đối chiếu trang Releases để lấy bản mới hơn nếu có.
2. Chạy `ZaloToast.exe`. (Build Cargo trực tiếp tạo file tên `zrust-notify-cpui.exe` — tên package nội bộ; bản phát hành đóng gói sẵn dưới tên `ZaloToast.exe`.)

> Nên đặt app trong thư mục cá nhân trên ổ C:, chẳng hạn `%LOCALAPPDATA%\ZaloToast\`, và bảo vệ quyền truy cập nếu lưu token. Nếu khay bị Windows từ chối, form sẽ mở để xử lý; không mặc định kết luận nguyên nhân là ổ đĩa hay integrity khi chưa kiểm thực tế.

## Cách dùng

1. Cửa sổ cài đặt gồm 1 cột dọc: **Danh bạ/Lọc thông báo/Kết nối/Cập nhật/Hiển thị** xếp dọc; ô nhập ngắn ghép 2 ô trên một hàng (Từ khóa + Tài khoản; Account ID + Conversation ID), ô dài (địa chỉ node, Bearer token) chiếm trọn hàng; hàng nút và trạng thái dàn hết bề rộng thẻ (Kết nối/Ngắt kết nối/Quét QR một hàng; Cập nhật 3 nút dàn ngang (thêm Nhật ký thay đổi); Hiển thị 3 nút một hàng; số tin bị lọc đẩy mép phải cùng hàng checkbox Lọc) nên không còn khoảng trống chết nửa phải; rê chuột lên nhãn/ô sẽ thấy chú thích chi tiết. Nhập **địa chỉ node**, **Bearer token** và Account ID / Conversation ID nếu muốn lọc; nhấn **Kết nối**. App kiểm tra manifest trước khi mở SSE.
2. Tin đến bật thẻ thu gọn; cuộn đọc lịch sử, bấm nội dung để mở rộng, trả lời/react/trích dẫn. **Thu gọn** giữ nháp. HTTP thành công chỉ có nghĩa node nhận yêu cầu, không chứng minh giao tận người nhận.
3. **Thử thông báo** tạo demo cục bộ. **Tắt hết** xóa các thẻ không gửi tin, nháp tương ứng và bộ đếm tràn. Ứng dụng giữ lại cảnh báo và các thẻ đang gửi cùng ảnh của chúng. Với các thẻ bị tắt, ứng dụng hủy ảnh đang chờ tải và bỏ qua kết quả tải về muộn. Ảnh đã lưu vẫn nằm trong cache theo giới hạn 32 MiB. Cửa sổ xem ảnh lớn vẫn mở. Sau khi tắt các thẻ hoặc đóng popup, bạn vẫn nhận được tin mới và ảnh được tải theo tùy chọn của từng hội thoại.
4. **Chuyển màn hình thông báo** trên form hoặc menu khay đổi màn hình mà không xóa thẻ. Bấm **Lưu .env** để nhớ lựa chọn.
5. **Nhật ký thay đổi** (nút cùng hàng Kiểm tra cập nhật/Cập nhật trong thẻ Cập nhật, hoặc mục cùng tên ở menu khay) mở panel xem CHANGELOG nhúng trong binary, cuộn được, đóng bằng ×/Esc; sau cập nhật panel tự hiện đúng 1 lần ở lần khởi động đầu (version đã xem lưu bền trong `.env` cạnh exe).
6. Đóng cửa sổ chính / **Ẩn vào khay** để chạy nền; nhấp đúp biểu tượng khay để mở lại; chuột phải → **Thoát** để dừng hẳn. Version trên form/title/menu lấy từ `CARGO_PKG_VERSION`.

### Tự tải ảnh theo hội thoại

Mặc định, **Tự tải ảnh** tắt. Thẻ chỉ hiện `Tên người gửi: [Ảnh] ↓` và ứng dụng chưa gửi yêu cầu tải ảnh qua mạng. Bấm chuột trái vào **↓** để tải riêng ảnh đó một lần mà vẫn giữ nguyên tùy chọn. Trạng thái tải và lỗi hiện ngay trên dòng tin nhắn. Nếu tải lỗi, bấm lại để thử lại. Khi tải xong, ảnh thu nhỏ thay cả `[Ảnh]` và nút tải, kể cả khi tự tải.

Nút **↓** có hình mũi tên xuống khay trên cả thẻ thường và thẻ hẹp. Khi thẻ đã mờ (chưa hover, thu nhỏ), nút tải và icon tiêu đề đang bật bỏ nền đặc theo thẻ, chỉ còn biểu tượng nhạt; hover thẻ lên thì hiện lại đầy đủ. Khi rê chuột lên X, chỉ nút X sáng lên. Các nút ghim, lọc và tự tải vẫn hiện chú thích.

Trên thẻ hẹp, tên dài được rút gọn để `[Ảnh] ↓` nằm trên cùng dòng. Dòng `+12 tin cũ hơn ↑` cho biết bạn có thể cuộn lên xem 12 tin trước đó.

Nếu thẻ thu gọn chỉ xem trước một dòng, hãy mở rộng thẻ để đọc chú thích của ảnh chưa tải. Trong nhóm cho phép trả lời, bạn vẫn có thể bấm **↓** mà không bấm nhầm **Trả lời**, kể cả khi tên người gửi dài.

Bấm biểu tượng hình ảnh trên tiêu đề hoặc bấm chuột phải vào **↓** để bật hoặc tắt **Tự tải ảnh** cho hội thoại này. Màu nút cho biết trạng thái. Di chuột lên nút để xem trạng thái và hướng dẫn dùng hai nút chuột. Khi bật, ứng dụng tải các ảnh còn thiếu trên thẻ và tự tải khi thẻ hiện lần sau. Khi tắt, ứng dụng hủy các lượt tải đang chờ của riêng hội thoại đó. Cả hai thao tác với ảnh đều dùng được trong nhóm khóa.

Ứng dụng tự lưu ngay lựa chọn cho từng tài khoản và hội thoại vào `image-prefs.json` cạnh `.env`. Khi khởi động lại, ứng dụng khôi phục lựa chọn đã lưu. Nếu tệp hỏng, ứng dụng báo lỗi và tắt tự tải.

### Vòng đời kết nối, đóng/update và định danh client (v0.1.43)

- **Watchdog và reconnect:** node gửi keepalive dạng comment `: ping` khoảng 15 giây/lần; mọi byte đến đều tính là dấu sống và không hiện thành tin. Nếu luồng SSE im lặng quá 45 giây, hoặc EOF/lỗi mạng, app báo trạng thái tương ứng rồi tự kết nối lại với backoff 1 → 2 → 4 → 8 → 16 → 30 giây (lặp lại, trần 30 giây).
- **Đóng/update chủ động:** đóng cửa sổ chính khi không có tray, Thoát từ tray, cài/khởi động lại bản cập nhật, Ngắt kết nối thủ công hoặc đổi account/node đều đóng kết nối SSE trước: reader bị hủy và socket được shutdown hai chiều để node nhận FIN ngay, app chờ reader tối đa 2 giây, gọi đóng nhiều lần an toàn. Sau khi đóng chủ động app không tự reconnect và luồng cũ không thể ghi trạng thái/UI nữa.
- **Định danh máy+account:** app lưu seed ngẫu nhiên không bí mật tại `.toast-client-id` cạnh `.env` (bền qua restart/update, không chứa token), rồi gửi header `X-Client-Id: toast-<sha256 hex>` trên mọi lần subscribe SSE (cùng query `account` hiện có). Cùng máy+account luôn cùng id; đổi account hoặc cài khác có id khác. Phía node dùng `X-Client-Id` + `account` để đóng subscriber cũ khi có stream mới thay thế; stream khác id/account không bị đóng. Instance thứ hai bị chặn bởi single-instance có sẵn nên không mở thêm stream.

### Lưu/nạp credential `.env`

- Startup nạp `.env` **cạnh executable thực đang chạy**, không theo working directory. File thiếu hoặc lỗi mở form; `--demo` không tự kết nối, `--tray` vẫn cho khởi động ẩn khi thiếu credentials.
- **Nạp .env** dùng file picker native chọn file bất kỳ; hủy hoặc lỗi không nạp một phần, không thay session đang chạy. **Lưu .env** luôn ghi cạnh executable, không ghi đè file vừa chọn để nạp. Bấm **Kết nối** để áp dụng cấu hình mới.
- Sáu key: `ZRUST_NOTIFY_NODE_URL`, `ZRUST_NOTIFY_TOKEN`, `ZRUST_NOTIFY_ACCOUNT_ID`, `ZRUST_NOTIFY_CONVERSATION_ID`, `ZRUST_NOTIFY_TRUST_PRIVATE_HTTP`, `ZRUST_NOTIFY_MONITOR` (rỗng = màn hình chính). Dùng UTF-8/quoted strings, không nội suy `$VAR` hoặc đọc process environment; có thể bắt đầu từ [.env.example](.env.example).
- **Vị trí cửa sổ chính (WINPOS-A, Unreleased):** cửa sổ chính mặc định mở cao (cách đỉnh work area 24 px, giữa ngang, đáy không bị taskbar che) và nhớ vị trí theo từng monitor qua hai key phụ `ZRUST_NOTIFY_WINDOW_POSITIONS` (JSON map `\\.\DISPLAYn` → `{x,y,w,h}` logical) và `ZRUST_NOTIFY_WINDOW_MONITOR`. App tự ghi khi đóng cửa sổ chính hoặc Thoát từ tray, khôi phục khi mở lại, kẹp trong work area monitor đó (kể cả monitor tọa độ âm/work area đổi); monitor đã rời thì về mặc định. Không cần nhập tay; JSON hỏng làm `.env` bị từ chối chứ không ghi đè. Chi tiết: [SPEC.md](SPEC.md) mục WINPOS-A.
- Lưu giữ dòng/biến ngoài sáu key, gom key app trùng; file hỏng bị từ chối trước khi ghi. Không sửa file đồng thời từ app khác. Token plaintext: không chia sẻ file; Unix tạo mode `0600`, Windows dùng ACL kế thừa. Git ignore không bảo vệ khỏi backup/app khác.
- Cursor/hash chống trùng ở `%LOCALAPPDATA%\ZrustNotifyCpui\state`, tách khỏi `.env`. Không lưu nội dung chat hoặc bản nháp ra đĩa.

## Kiến trúc

- `src/engine/` — HTTP/1.1 trên `TcpStream` + `rustls`, không redirect/proxy/cookie ngoài ý muốn; đóng socket để hủy SSE. Cursor chỉ commit sau frame xử lý thành công, FIFO chống trùng 4096 và tiền kiểm manifest.
- `src/cards.rs` — state machine của thẻ, grouping/history và actions tách khỏi UI.
- `src/app.rs`, `src/app/toast.rs` — CPUI popup không viền/topmost, layout đo thật; tray `cpui_desktop::Tray` + thông báo khởi động `cpui_notify::Notifications` native (phase B; `winutil.rs` chỉ còn glue Win32 monitor/DPI/cursor/animations/time/integrity/Downloads).
- `src/file_dl.rs` — tải file đính kèm: sanitize tên, đích Downloads (`.part` → rename, trùng tên create_new), fetch HTTPS anonymous cap 100 MiB/redirect ≤5/timeout, state machine Idle/Loading/Saved/Failed, ≤2 worker, cancel; `Message.attachment` do `src/engine/sse.rs::parse_attachment` dựng; `winutil::downloads_dir`/`reveal_in_explorer` mở Explorer `/select`.
- `src/settings.rs` — parser/load/save cấu hình `.env`; `src/winutil.rs` — màn hình/work-area/DPI/cursor/animations/time/integrity/Downloads helpers Win32 (glue; phase B bỏ `post_to_window`/`wide` chết); `src/tray.rs` — tray `cpui_desktop` native + thông báo khởi động `cpui_notify` native (phase B bỏ `src/tray_balloon.rs`).
- `src/assets/zalo-toast.ico` + `build.rs` — resource exe tĩnh dùng biến thể XÁM (7 cỡ 16/24/32/48/64/128/256, sinh từ `src/assets/generate_icon.py`); bốn biến thể `zalo-toast-{green,yellow,red,gray}.ico` được `src/app_icon.rs` nhúng lúc compile cho tray động qua `src/conn_status.rs` (`Tray::set_icon`), còn `zalo-toast.ico` nhúng làm resource PE `RT_GROUP_ICON`/`RT_ICON` qua `embed-resource` (chỉ target Windows) để Explorer/shortcut/taskbar hiển thị icon XÁM khi app chưa chạy; không có version-info.
- `scripts/monitor-resources.ps1` — monitor CPU/RAM độc lập, hướng dẫn tại [docs/resource-monitor.md](docs/resource-monitor.md).

## Build từ mã nguồn

Trên Windows, tại thư mục repo:

```powershell
# Build + test + deploy sang %LOCALAPPDATA%
./scripts/build.ps1 -Test

# Đo bản đang chạy (chọn PID nếu có nhiều process cùng tên)
powershell.exe -NoProfile -ExecutionPolicy Bypass -File ./scripts/monitor-resources.ps1
```

CI chạy `cargo test --release` trên `windows-latest` với Rust toolchain `stable` (workflow `dtolnay/rust-toolchain@stable`); không có file `rust-toolchain` ghim phiên bản cụ thể và `Cargo.toml` không khai báo `rust-version`, nên dùng bản stable hiện hành trên Windows. Workflow release kiểm tag `v*` khớp version trước khi build/phát hành. Đợt merge này không tag hoặc release.

CPUI ghim bất biến tại rev tag **`2408bff99dac84a2f11037e82a58c8ae691e8533`** (`v0.4.0`, peeled commit `e8edd7a9`) của upstream [DEEIX-AI/cpui](https://github.com/DEEIX-AI/cpui); không tự nâng dependency khi merge UI.

## Changelog

- **0.1.3** — 2026-12-08 — tự cập nhật từ GitHub Releases (kiểm tra lúc khởi động và mỗi 6 giờ, xác thực SHA-256 trước khi thay exe) và đổi tên file phát hành sang `ZaloToast.exe` / `ZaloToast-v<version>-windows-x86_64.zip`.
- **0.1.2** — 2026-12-08 — hợp nhất UI line: settings `.env`, grouped toast/history, mention, animation/hover/dedupe, chọn màn hình, tự kết nối ẩn và resource monitor; giữ react/quote/`can_reply`/lỗi 119 của main.
- **0.1.1** — 2026-12-08 — react/quote, trạng thái hội thoại, xử lý lỗi 119 và CI/CD/GitHub Release đầu tiên.
- **0.1.0** — 2026-12-06 — bản CPUI đầu tiên: popup tự vẽ, trả lời trên thẻ, khay và engine zbus/1.

Chi tiết: [CHANGELOG.md](CHANGELOG.md).

## Giới hạn hiện tại

- Ảnh trên thẻ giữ đúng tỉ lệ, cạnh dài tối đa 768 px. Bấm ảnh để xem bản gốc từ `href`. Cache ảnh giải mã và bitmap dùng chung 32 MiB theo LRU. Ảnh gốc lớn hơn 32 MiB chỉ giữ trong lúc xem.
- Thẻ/nháp/history ở RAM và mất khi xóa thẻ hoặc tắt app; history không có trần dữ liệu nên RAM tăng theo nội dung. `Arc<Vec<Message>>` tránh clone sâu mỗi frame nhưng copy-on-write khi nhận tin có thể tốn chi phí với thẻ rất dài.
- Chưa tích hợp Notification Center / Focus Assist / màn hình khóa; chưa ký số hoặc tự khởi động cùng Windows.
- Offscreen tests không chứng minh compositor/taskbar, IME, click-through, balloon khay, mixed-DPI hoặc node/Zalo live. Các số test/build của nhánh UI trong docs là lịch sử có phạm vi riêng, không phải nghiệm thu 0.1.2.
- **Chưa nghiệm thu GUI Windows thật** cho đợt tính năng sắp tới (danh bạ B tải toàn bộ, thẻ mờ theo thẻ, lọc AND + chip hội thoại, cài đặt 1 cột dàn rộng): các mục này đánh dấu *Unreleased* trong tài liệu; render/headless không thay thế kiểm tra trên Windows thật, DPI hỗn hợp và node/Zalo live.
- **Chưa có LICENSE riêng trong repo**: `Cargo.toml` khai báo `Apache-2.0` nhưng chưa có file `LICENSE` — người dùng nên chờ quyết định của chủ sở hữu repo trước khi tái phân phối.
- [Kế hoạch message actions](docs/message-actions-plan.md) là tài liệu lịch sử của nhánh UI trước merge; các đoạn nói reaction/quote “chưa triển khai” không phủ định implementation Issue #1 của main. Xem [ghi chú merge](docs/merge-ui-line.md) trước khi dùng làm contract hiện tại.

Tài liệu chi tiết: [SPEC.md](SPEC.md) · [CHANGELOG.md](CHANGELOG.md)

### drag-b (CPUI 0.4.0, Unreleased) — bubble kéo được, tooltip riêng, tray version-only

Bubble Danh bạ kéo được bằng cửa sổ CPUI (`ui.drag_window()`, click thường mở panel / kéo không mở, cursor Grab/Grabbing); thả chuột tự clamp 44×44 vào work area 4 biên và lưu vị trí theo monitor + `last_bubble {device,x,y}` vào `%APPDATA%\zalo-toast\contacts-state.json` (atomic, ngoài thư mục cài; restart/thu gọn/Esc/rời 1s nhớ đúng vị trí đã kéo, monitor mất → clamp vào màn hình còn lại). Tooltip bubble là cửa sổ CPUI riêng `contacts-bubble-tip` (transparent, click-through, không focus, không taskbar; delay 400ms; clamp 4 biên không đè/cắt; ẩn khi press/drag/leave/Esc/panel mở). Tooltip tray = `Zalo Toast v... · <nhãn trạng thái>` (v0.1.44; trước đó chỉ version-only). Chấm tray 4 màu (v0.1.44): xanh live kể cả còn cảnh báo không chặn, vàng connecting/reconnecting/im lặng/health down, đỏ failed/needs_login/lỗi login, xám off. **UNFIT-C (Unreleased):** banner vàng trong thẻ Kết nối (không nút đóng) + panel Chi tiết từng check (tên Việt + mã gốc + detail gốc + `Kiểm lại ngay`, Esc đóng) + dòng cảnh báo gọn ở footer Danh bạ; node hết cảnh báo tự xoá banner, tray về xanh. Render: `results/unfit-c-render-warning.png`, `...-fit.png`, `...-blocking.png`, `...-board-2400.png`. GUI Windows thật NOT_VERIFIED. Bubble/panel/image viewer/changelog/tooltip ẩn khỏi taskbar (`skip_taskbar(true)`); Main và popup giữ như cũ. Panel slide dùng `Container::translate` của CPUI 0.4.0. **GUI Windows thật NOT_VERIFIED.**
