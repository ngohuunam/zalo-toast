# Kế hoạch reaction, reply/quote và tương tác thích nghi trên toast

- **Ngày ghi nhận ban đầu:** 2026-12-07; **điều chỉnh:** 2026-12-08 theo [issue #1](https://github.com/ngohuunam/zrust-notify-cpui/issues/1), gồm cập nhật cuối lúc 20:15 ngày 2026-12-07 (UTC+7).
- **Package hiện tại theo kế hoạch gốc:** 0.1.0; lần điều chỉnh này chỉ sửa tài liệu, không nâng version hoặc đổi schema/runtime.
- **Workspace:** `D:/Code/zrust-notify-cpui`.
- **Trạng thái:** kế hoạch triển khai phía app; checklist chưa phải bằng chứng hoàn thành source, GUI hoặc kiểm thử live.
- **Nguồn có thẩm quyền cho phạm vi và hành vi:** thân issue #1 đã hợp nhất. Các comment cũ về tự theo dõi state nhóm, endpoint state hoặc `hints` chỉ là lịch sử và đã bị thay thế.

## 1. Mục tiêu và phạm vi

Triển khai đủ năm yêu cầu của issue:

1. **Nền dữ liệu:** bảo toàn `msg_id`, `cli_msg_id` và UID người gửi tin gốc theo góc nhìn tài khoản node; giữ metadata cần cho quote từ payload nguồn.
2. **Reaction:** chọn một tin trên thẻ, mở bảng 17 icon, gửi qua HTTP và hiện trạng thái đang gửi/thành công/lỗi tại đúng tin.
3. **Reply/quote:** chọn tin gốc, hiện chip trích dẫn có nút huỷ, gửi text mới kèm `quote` qua đường `send_reply` hiện có.
4. **Tương tác thích nghi:** đăng ký trường phân phối `interaction`, đọc xác nhận `bus.provide` và tín hiệu `extra.interaction` để quyết định dựng ô reply.
5. **Lỗi 119:** giữ nháp, hiện nguyên văn lỗi đồng bộ từ lượt gửi và cho gửi lại, không tự tiền kiểm hoặc cache trạng thái bị chặn phía app.

Áp dụng cùng cách chọn tin cho toast một tin và toast gom nhiều tin đã có. Toast chỉ gom theo hội thoại; mỗi request reaction/quote xử lý **một tin đích**, không ngầm thao tác cả lịch sử hoặc tự chọn latest.

| Hành vi | Ý nghĩa |
| --- | --- |
| Gửi thường | Gửi text vào hội thoại, không tham chiếu tin gốc; tiếp tục dùng được khi không chọn quote. |
| Reply/quote | Gửi text mới kèm cấu trúc `quote` của node; không ghép preview vào text để giả quote. |
| Reaction | Action riêng lên tin gốc; không gửi qua composer hoặc dùng lifecycle thành công của reply. |

Phạm vi reaction là đủ **17 icon** của ACT-GUIDE §3.2, thay đề xuất MVP sáu icon trong kế hoạch cũ. Quote dùng schema HTTP trong issue; loại nguồn và kiểu dữ liệu cụ thể đối chiếu ACT-GUIDE §4, không tự áp giới hạn chỉ text như một yêu cầu đã được owner chốt. Triển khai/kiểm thử text trước; nguồn khác phải có metadata hợp lệ và được contract hỗ trợ, nếu chưa hỗ trợ phải báo rõ tại action và ghi phần còn thiếu trong nghiệm thu.

**Ngoài phạm vi theo issue:** thumbnail, autostart Windows, phát triển thêm cơ chế gom thẻ theo hội thoại, lưu ngữ cảnh reply qua khởi động lại (cold-start reply). Dùng lại thẻ gom hiện có để kiểm action từng tin. Không thêm toggle/gỡ reaction, counter đồng bộ, quote nhiều tin, forward, tự mention, lịch sử chat bền vững, dependency hoặc framework action tổng quát nếu không có yêu cầu riêng.

## 2. Nguồn contract và ranh giới bằng chứng

### 2.1. Phía node đã sẵn sàng theo issue

- React và reply/quote qua HTTP có từ **zrust 0.22.3**. Nguồn chi tiết: `docs/ACT-GUIDE.md` trong repo zrust, §3 (react), §3.2 (17 icon), §4 (quote).
- Cơ chế trường phân phối có trong **zrust 0.22.4**, đã release ngày 2026-12-07. Theo cập nhật issue, cả VM canary và InstaBox tài khoản chính đang chạy bản này và đã kiểm chứng SHA binary; có thể kiểm thử live end-to-end ngay.
- Nguồn delivery contract: `docs/ZBUS.md` §7.10, `docs/API.md` mục `GET /v1/events`, `docs/DELIVERY-FIELDS.md` trong repo zrust.
- Operator `notify-app` trên node tài khoản chính có caps **`data.read`, `data.events`, `zalo.act`**, phạm vi một tài khoản; issue xác nhận đủ quyền, không cần xin thêm.

Đây là trạng thái được issue báo cáo, không phải kết quả kiểm node độc lập trong lần sửa tài liệu này. Bỏ blocker cũ “chưa xác định backend/endpoint”. P0 còn việc đọc các mục contract gốc để chốt kiểu dữ liệu, response và fixtures; không nghiên cứu SDK hay repo lân cận để đoán route.

### 2.2. Nền app từ khảo sát của kế hoạch gốc

Các ghi nhận sau là khảo sát ngày 2026-12-07, cần rà lại đúng vùng source khi triển khai, không phải bằng chứng tính năng mới đã có:

| Nền hiện có | Hệ quả cho triển khai |
| --- | --- |
| Client là zbus/1 HTTP/SSE; [engine](../src/engine/mod.rs), [manifest](../Cargo.toml) | Gọi contract HTTP của zrust; không tích hợp Zalo/Telegram SDK vào app. |
| GUI native trên Windows; [entry](../src/main.rs), [cross-build](../scripts/build-cross.sh), [SPEC](../SPEC.md) | Windows MSVC/GNU dùng GUI source chung; Linux/macOS có library/stub. |
| `Card.messages: Arc<Vec<Message>>` giữ arrivals; `Card.message` là latest trong [cards](../src/cards.rs) | Chọn được tin cũ, không cần đổi cơ chế gom; latest không được thay target đã chọn. |
| [UI](../src/app.rs) chưa có action từng entry hoặc quote chip theo khảo sát gốc | Bổ sung controls, focus và layout, không thay framework CPUI. |
| `send_reply` gửi text + idem + `group` hoặc `to` trong [engine](../src/engine/mod.rs) | Mở rộng body có `quote`; thêm đường `/react` riêng. |
| [SSE parser](../src/engine/sse.rs) và model chưa bảo toàn đủ metadata cho action | Giữ ID/UID/metadata gốc; không lấy dữ liệu preview để dựng request. |
| Retry/completion đang dựa text/count/draft trong [cards](../src/cards.rs), [tests](../src/cards/tests.rs) | Thêm snapshot operation và composer revision cho quote. |
| Không có auto-dismiss timer; xem [toast layout](toast-layout.md) | Giữ idle fade/animation, không thêm pin hoặc timer để giải quyết vấn đề không tồn tại. |

Không dùng route `/v1/react`, `/v1/reply`, `/v1/send/reply` của repo lân cận, các trường `qmsg*` hoặc schema nội bộ `zca-js` làm contract CPUI. Không cần giữ toàn bộ raw payload hay `propertyExt` chỉ vì SDK tham chiếu có chúng; giữ các trường schema zrust thực sự yêu cầu.

## 3. Contract HTTP và dữ liệu action

### 3.1. Target và metadata chung

| Dữ liệu | Quy tắc |
| --- | --- |
| Account, session/namespace/route provenance | Lấy từ nguồn engine đã kiểm tra; UI không tự thay account hoặc destination. |
| Conversation ID và loại user/group | Bất biến theo operation; cùng chuỗi ID ở account/type khác vẫn là target khác. |
| `msg_id`, `cli_msg_id` | Giữ từ payload tin gốc theo mapping contract; giữ ID chính xác, không thay ID này bằng ID kia hoặc bằng row index. Cả hai bắt buộc cho react/quote. |
| `owner_uid` | UID người gửi tin gốc theo góc nhìn tài khoản node; không dùng display name, UID của nested quote hoặc UID tự suy từ hội thoại. |
| `msg_type`, `ts`, `content`, `ttl` | Bảo toàn dữ liệu nguồn cần cho quote; đối chiếu kiểu/đơn vị/absence theo ACT-GUIDE §4. Không dùng timestamp envelope/UI hay preview làm giá trị thay thế chưa được contract cho phép. |
| Card/operation/session identity | Completion cũ không được tác động card/session mới, kể cả trùng destination hoặc text. |

Parser phải giữ riêng dữ liệu action với chuỗi hiển thị: caption/nhãn media rút gọn không thay được `content` gốc. Quote của một tin vốn chứa quote phải tham chiếu **tin được bấm**, không lần về tin tổ tiên.

Thiếu/sai metadata action không làm mất message: vẫn hiển thị tin và giữ kỷ luật ack/cursor/dedupe; chỉ action tương ứng không khả dụng với lý do rõ. Không âm thầm hạ quoted reply thành gửi thường.

### 3.2. Reaction

- **Method/path:** `POST /v1/accounts/{id}/react`, Bearer token operator.
- **Body:** đúng **một** đích trong `group_name` / `to_name` / `group` / `to`, cùng `msg_id`, `cli_msg_id`, `icon`; tuỳ chọn `rtype`, `source`, `idem`.
- Ưu tiên route ID `group` hoặc `to` đã có provenance từ tin đang chọn. Không gửi đồng thời tên và ID đích.
- UI dùng tên wire được node hỗ trợ; emoji/icon hiển thị chỉ là presentation. Allowlist đầy đủ:

```text
heart, like, haha, wow, cry, angry, kiss, joy, dislike,
rose, ok, love, sad, cool, bomb, thanks, pray
```

- Contract cũng cho mã thô kèm `rtype`; bảng chọn đợt này dùng 17 tên chuẩn, không cần UI nhập mã tự do.
- Dù `idem` là trường tuỳ chọn ở API, app cấp key cho operation như đường send hiện có. Retry cùng thao tác giữ nguyên destination + hai ID + icon + các trường body + key. Chọn icon/target khác tạo operation mới.
- Node dedupe theo bản ghi **đã settled thành công**. Kiểm response bình thường và deduped; lỗi chưa settled thành công không được biến thành trạng thái cấm retry vĩnh viễn.
- Lifecycle reaction riêng: pending/success/error tại đúng entry; chống submit lặp khi pending, cho retry khi lỗi. Không gọi `send_succeeded`, không xóa card/history/draft/quote.
- SSE đang nhận message không phải nguồn reaction counter có thẩm quyền. HTTP success không chứng minh counter đã đồng bộ hay tin đã được đọc; không suy toggle/gỡ reaction từ lần bấm lặp.

### 3.3. Reply/quote

Mở rộng `send_reply` đang dùng **`POST /v1/accounts/{id}/send`**, Bearer token operator. Giữ text, đúng một destination và `idem` theo đường gửi thường; thêm `quote` khi composer đã chọn tin:

```text
quote = {msg_id, cli_msg_id, owner_uid, msg_type, ts, content, ttl}
```

- Đây là cấu trúc theo ACT-GUIDE §4, không phải body `qmsg*` của SDK. Đọc guide để chốt kiểu JSON, đơn vị timestamp, loại nội dung được hỗ trợ và quy tắc trường tuỳ chọn trước khi viết serializer.
- Node trả **400** nếu thiếu `msg_id` hoặc `cli_msg_id`. App kiểm trước khi gửi quote, giữ nháp/chip và báo thiếu metadata; tuyệt đối không bỏ `quote` rồi gửi thường.
- Chỉ người dùng chủ động bỏ quote mới chuyển sang gửi thường. Bỏ/đổi quote giữ text.
- Operation chụp account + destination + text + toàn bộ quote + idem. Retry sau incoming/collapse giữ cùng request; không lookup latest khi worker chạy.
- Composer revision gồm text và quote selection/mode. Completion chỉ clear phần đã gửi khi revision còn khớp; không xoá quote mới dù text/count không đổi. Grouped quote success giữ history và clear đúng snapshot chưa bị sửa; single không có thay đổi mới có thể giữ chính sách dismiss hiện có.

## 4. Trường phân phối `interaction` và lỗi gửi

### 4.1. Đăng ký và parse SSE

- Khi nối `GET /v1/events`, thêm query **`provide=interaction`** (tham số `provide` là danh sách CSV), giữ các filter/cursor/route đang có.
- Mỗi kết nối nhận **đúng một** frame điều khiển dạng `{"type":"bus.provide","granted":[...],"unknown":[...]}` ngay sau khi nối; frame **không có `id:` SSE**.
- Parse control frame trước nhánh message: không dựng toast, không ack như tin, không làm hỏng resume cursor hoặc dedupe. Xử lý được frame không có SSE ID dù message path hiện yêu cầu ID.
- Lưu kết quả đăng ký ở phạm vi kết nối; reconnect phải đọc lại xác nhận, không dùng granted của phiên trước. `bus.provide` xác nhận trường phân phối, không phải capability/cấp quyền react/quote.
- Nếu `interaction` không nằm trong `granted`, hành vi như hiện nay: mọi thẻ mở reply. Node cũ không cấp trường cũng cần fallback này, không chặn toàn bộ stream.

Khi được cấp, frame message có thể mang trường **ở cấp envelope**:

```json
{"extra":{"interaction":{"can_reply":false,"reason":"group_locked","basis":"group_state"}}}
```

| Dữ liệu | Hành vi app |
| --- | --- |
| `interaction` được granted và message có `can_reply=false` | Decision A: không dựng react, reply, picker hoặc composer của chính tin đó, áp dụng cả gửi thường và quote. |
| Không có `extra`/`interaction`, không có dấu false hợp lệ, hoặc `can_reply=true` | Fail-open nếu conversation chưa có false trong cache phiên; unknown không xoá false đã biết. |
| `interaction` không được granted | Bỏ tín hiệu này cho quyết định reply và giữ hành vi hiện tại. |
| `reason`: `group_locked`, `not_member`, `counterpart_blocked` | Dùng hiển thị/gỡ lỗi; không tự suy vai hoặc trạng thái hội thoại từ chuỗi lý do. |
| `basis`: `group_state`, `send_error` | Chỉ phục vụ hiển thị/gỡ lỗi; không đổi hành vi dựa trên basis. |

Đây là dữ liệu **phân phối theo subscription**, không phải payload tin chuẩn hay state nhóm tự suy phía client. CR-B: false hợp lệ từ node áp cho mọi entry hiện có và tương lai của đúng conversation (account + conversation + kind + namespace/route); không lan sang conversation/account/node khác. Không đổi target hoặc vứt draft đang soạn khi có incoming. Chi tiết chuyển layout khi thẻ đang có draft cần được kiểm GUI, bảo toàn text/chip ngay cả khi ô reply tạm không dựng.

**Không tự suy state nhóm:** không theo dõi `update_setting`, không suy role, không học/cache lỗi 119, không persist group lock, không thêm API group-state hay vòng đồng bộ. Ngoại lệ CR-B chỉ cache false advisory do node phân phối trong phiên; không tạo true. Không gọi API tiền kiểm phía app. `extra` chỉ là advisory hiển thị; preflight lúc gửi của node vẫn có thẩm quyền.

CR-A giữ đường replay **cùng identity tin** với advisory boolean hợp lệ đã granted. CR-B bổ sung cache false theo conversation trước bước dedupe; false từ tin tiếp theo cũng cập nhật tin cold-first và mọi bản sao target. Không thay nội dung, tăng count hoặc reset timer cho metadata replay, không xoá draft hay hồi sinh card đã dismiss. Unknown không xoá false. Cache giữ qua dismiss/cap/Tắt hết (`dismiss_all_except_sending`), xoá bởi `Manager.clear` khi disconnect/session-ended hoặc user đóng cửa sổ popup, và `close`; không persist. Giữ false đến hết phiên vì contract node hiện chỉ phát false, không có tín hiệu mở lại đáng tin: nếu quyền mở lại trong cùng phiên, app vẫn ẩn đến khi kết nối lại. Chưa từng có false vẫn fail-open, kể cả tin khoá duy nhất cold-miss. Expand/history chỉ đọc snapshot, không có API refresh; tất cả advisory đi qua cùng cache `Manager.add`.

### 4.2. Lỗi 119 và ranh giới với advisory

- Chưa có dấu từ node thì nhập/gửi 1-1 như bình thường, kể cả đầu kia thực tế đã chặn. App không biết trước và không tự khoá composer dựa trên một lượt gửi lỗi.
- Khi gửi thật, Zalo từ chối **đồng bộ ngay tại lượt gửi** bằng mã **119**: **“Xin lỗi! Hiện tại tôi không muốn nhận tin nhắn.”** Node bọc thành **502 `API_ERROR`** với nguyên văn câu đó.
- Không chờ SSE lỗi hoặc self-echo để kết luận: theo thí nghiệm ghi trong issue, tin không giao, không self-echo và không có frame về hai phía.
- Thẻ giữ text đã gõ và quote nếu có, hiện nguyên văn lỗi, có nút **Gửi lại**. Retry dùng cùng operation/idem nếu ý định chưa đổi; không cache lỗi 119, nên sau khi được gỡ chặn, retry phải có thể đi được.
- Node chỉ học `counterpart_blocked` sau lượt gửi 119 của thread và có thể đóng `can_reply=false` lên các frame sau. App chỉ cache khi nhận false từ node theo §4.1, không học từ lỗi gửi. Draft/operation giữ nguyên dù composer tạm ẩn.
- Mô tả bong bóng lỗi/dấu chấm than trên client Zalo chính thức trong issue là tin cộng đồng chưa kiểm chứng; không dùng làm bằng chứng nghiệm thu GUI. Thiết kế app dựa trên hành vi API đã ghi nhận.

### 4.3. Ánh xạ lỗi trên thẻ

| Đáp node | Cách hiện và retry |
| --- | --- |
| 403 `SEND_PREFLIGHT` / `group_locked` | Hiện nguyên văn `message`; giữ nháp/quote. Không cache nhóm khoá phía app. |
| 403 `SEND_PREFLIGHT` / `not_member` | Hiện nguyên văn `message`; giữ nháp/quote. Không suy hoặc persist membership. |
| 403 `SEND_BLOCKED` | Hiện nguyên văn `message` do Guard policy; không tự sửa policy. |
| 502 `API_ERROR` chứa mã 119 | Hiện nguyên văn câu 119, giữ nháp/quote và nút Gửi lại; không tiền kiểm hoặc cache chặn. |
| Lỗi mạng / timeout | Báo chưa rõ kết quả, giữ operation; retry cùng body/idem như send hiện có. Không mint key mới chỉ vì timeout. |
| 400 do quote thiếu ID hoặc metadata không hợp lệ | Giữ draft/chip và hiện lỗi; sửa dữ liệu/đổi ý định trước khi tạo request mới, không fallback gửi thường. |

Không thay nguyên văn `message` bằng lời giải thích chung làm mất nguyên nhân. Phân loại lỗi từ response contract, không dò một sự kiện 119 giả trong SSE. Response success/deduped chỉ được diễn giải ở mức contract đảm bảo, không gọi là người nhận đã nhận/đọc.

## 5. Yêu cầu hành vi và vòng đời UI

| Tình huống | Reaction | Reply/quote |
| --- | --- | --- |
| Toast một/nhiều tin | Nút riêng trên entry, mở palette 17 icon, highlight sender/snippet đúng tin. | Nút Trả lời riêng chọn tin, hiện quote chip và focus editor khi advisory cho phép; nhập trực tiếp không chọn quote vẫn gửi thường. |
| Compact/expanded/history scroll | Action chọn được tin cũ; mở rộng khi cần chỗ. | Mở rộng giữ target; chip có nút huỷ dễ thấy, đặt ngoài history scroll. |
| Tin mới đến, single → grouped | Giữ target, trạng thái operation và vị trí đọc. | Giữ target/text/focus; không tự quote latest hoặc lấy advisory tin mới làm state thread. |
| Bỏ/đổi target | Đóng palette không đổi composer. | Bỏ/đổi quote giữ text; ý định khác tạo operation mới khi gửi. |
| Thành công/lỗi | Pending/success/error tại entry; không clear card/draft/quote. | Chỉ clear snapshot gửi thành công chưa bị sửa; lỗi giữ nháp/quote và retry theo §4. |
| Thiếu metadata | Giải thích action không khả dụng, không đổi sang tin khác. | Giữ message và draft, không gửi quote thiếu ID hoặc âm thầm gửi thường. |
| Advisory `can_reply=false` hợp lệ | Decision A: không dựng react/picker của mọi entry cùng conversation đã có false. | Không dựng reply/composer; giữ dữ liệu đang soạn, cache chỉ trong phiên theo §4.1. |
| Dismiss/Tắt hết/cap/reconnect trong flight | Bỏ completion stale, không làm sống lại card. | Bỏ completion stale; không xoá/khôi phục draft hoặc selection của session mới. |

Quy tắc layout/input:

- Nút có accessible name, dùng được bằng bàn phím, không chỉ xuất hiện khi hover. Child action không kích hoạt click body hoặc submit composer lần hai.
- Arrival không lấy focus. Mở action chủ động mới chuyển focus; Enter/Escape của palette đúng control, Enter xác nhận IME không gửi composer.
- Chip/palette ngoài history scroll, đo preview theo chiều rộng còn lại sau controls; không cắt `Message` gốc. Giữ các giới hạn trong [toast layout](toast-layout.md).
- Collapse giữ quote/draft; palette có thể đóng khi không đủ chỗ. Dùng trạng thái tương tác/expanded để giữ rõ, không đổi idle fade/animation hoặc thêm busy repaint.
- Request đã ra mạng có thể đã thực hiện dù card đóng; đóng UI không phải bằng chứng hủy action trên node.

## 6. Rủi ro kỹ thuật và hướng xử lý

| Mã | Rủi ro | Cách xử lý |
| --- | --- | --- |
| MA-01 | Kế hoạch cũ còn coi backend là chưa biết | Dùng zrust 0.22.4 và contract issue; đọc guide gốc để chốt serializer/response, không mở lại khảo sát SDK/route lân cận. |
| MA-02 | Parser bỏ ID/UID/metadata quote hoặc dùng dữ liệu display | DTO có kiểu, mapping nguồn rõ, fixture đầy đủ/thiếu/sai kiểu; thiếu action data không drop message. |
| MA-03 | Latest đổi theo arrival | Snapshot target từ entry và provenance, không lookup latest/row index trong worker. |
| MA-04 | Retry cùng text nhưng đổi target/quote/icon | Đóng băng toàn body + key của operation; đổi ý định tạo operation mới. Bảo toàn gửi thường hợp lệ. |
| MA-05 | Completion chỉ xét count/draft | Composer revision gồm text + mode/quote; flush editor và selection trước resolve. Completion cũ không clear lựa chọn mới. |
| MA-06 | Reply success xóa card/draft ngoài ý định | Reaction lifecycle riêng; grouped quote giữ history, clear đúng snapshot chưa sửa; không để draft đã gửi sẵn cho lần gửi trùng vô ý. |
| MA-07 | Completion/arrival từ session cũ | Ràng buộc epoch/session/operation và card identity; kiểm dismiss/cap/reconnect không trộn phiên. |
| MA-08 | Chip/palette bị cắt hoặc sai Enter/IME | Đo layout thật, kiểm compact/expanded/scroll/animation và keyboard; không đổi framework. |
| MA-09 | Hiểu sai success/timeout/deduped | Test response theo contract; node dedupe sau settled success, retry giữ body/key; không dựng counter/toggle giả. |
| MA-10 | Tăng RAM vì raw payload và copy-on-write | Giữ metadata tối thiểu, tái dùng snapshot/Arc; không thêm persistence/history cap/framework. Chưa có benchmark mới. |
| MA-11 | Control không có SSE ID bị bỏ hoặc làm lệch cursor | Parse `bus.provide` riêng, xác nhận một lần mỗi kết nối, không ack/cursor/toast như message; reset granted khi reconnect. |
| MA-12 | Biến advisory/lỗi 119 thành state nhóm phía app | Chỉ đọc dấu của từng frame và lưu trạng thái UI của operation; không theo dõi nhóm, cache lỗi hoặc tiền kiểm. Thiếu dấu vẫn mở reply. |

## 7. Thứ tự triển khai và đầu ra

### P0 — Đồng bộ contract đã có và tạo fixtures

- [x] Đối chiếu kế hoạch với thân issue #1: version node, endpoint, 17 icon, quyền, quote, delivery fields và lỗi 119. Dấu hoàn thành này chỉ xác nhận cập nhật tài liệu từ issue.
- [ ] Đọc ACT-GUIDE §3/§4 và delivery docs trong repo zrust; ghi revision/version nguồn, kiểu JSON/mapping metadata, success/error/deduped và chi tiết idem cần cho serializer/tests.
- [ ] Tạo fixtures synthetic/khử định danh: direct/group, đủ/thiếu/sai ID/UID/quote fields, response success/deduped/403/400/119/timeout, `bus.provide` và `extra.interaction`.
- [ ] Cập nhật [SPEC](../SPEC.md) khi triển khai contract phía app; không thêm capability handshake cho react/quote do app tự nghĩ ra.

**Điều kiện ra:** viết request/parser test đúng contract mà không đoán kiểu/route. Node đã sẵn sàng theo issue; P0 là chuẩn bị tích hợp app, không chờ node release hoặc xin thêm quyền. Không commit token/cookie, UID thật hoặc nội dung chat thật vào fixtures.

### P1 — Metadata, subscription và state dùng chung

- [ ] Giữ hai ID, owner UID và metadata quote hợp lệ trong model/parser; kiểm provenance và không đổi ack/cursor/dedupe vì action thiếu dữ liệu.
- [ ] Thêm `provide=interaction`; parse control không có ID, granted/unknown và reset theo kết nối; fallback khi không được cấp.
- [ ] Giữ advisory theo frame, quyết định reply theo §4, không tạo group-state/cache lỗi.
- [ ] Có selection identity, operation snapshot, composer revision, stale completion guard và retry bất biến.
- [ ] Unit tests parser/engine/cards cho các quy tắc này trước tích hợp UI gửi thật.

### P2 — Reaction từng tin

- [ ] Engine gửi `POST /v1/accounts/{id}/react`, đúng một destination, đủ ID, icon và idem; test request shape và response deduped.
- [ ] Nút trên từng entry, palette đủ 17 icon, highlight/snippet và keyboard/focus đúng target.
- [ ] Pending/success/error và retry riêng, chống submit lặp; không clear card/history/draft/quote hoặc đổi target sau incoming.
- [ ] Thiếu metadata báo tại action; không tự hạn chế reaction chỉ vì advisory reply là false.

### P3 — Reply/quote và xử lý lỗi gửi

- [ ] Nút Trả lời chọn tin và focus editor, chip xem trước có nút huỷ; bỏ/đổi quote không mất text.
- [ ] Mở rộng `send_reply` với `quote` đủ schema; gửi thường vẫn dùng được khi không chọn quote. Test đường dẫn/body/đích và deduped.
- [ ] Thiếu hai ID chặn request quote với lỗi rõ; không bỏ quote hoặc tự chọn latest.
- [ ] Không dựng ô reply khi tín hiệu false hợp lệ; thiếu dấu/không được granted thì mở như hiện nay. Giữ draft qua thay đổi layout/incoming.
- [ ] Hiện nguyên văn lỗi preflight/Guard/119; 119 giữ draft/quote và Gửi lại, không tiền kiểm hoặc cache lỗi. Retry giữ operation/key, thử được sau khi gỡ chặn.
- [ ] Kiểm completion sau đổi quote/text, incoming/single → grouped, collapse và reconnect; chỉ clear đúng composer đã gửi thành công.

### P4 — Kiểm chứng và đồng bộ tài liệu

- [ ] Hoàn thành matrix mục 8, ghi số tests/platform thực chạy và phần chưa verify; giữ regressions gửi thường.
- [ ] GUI Windows thật: direct/group, chọn tin cũ, palette/chip, keyboard/IME/layout; xác nhận reaction/quote đúng tin trên chat gốc.
- [ ] Live end-to-end trên node 0.22.4 trong môi trường thử được phép: grant/fallback, nhóm khoá/not_member, Guard, 119 rồi gỡ chặn/gửi lại; ghi riêng những ca chưa có điều kiện tái hiện.
- [ ] Đồng bộ [README](../README.md), [SPEC](../SPEC.md), [CHANGELOG](../CHANGELOG.md), kế hoạch này và [toast layout](toast-layout.md) theo hành vi/evidence thực.
- [ ] Không ghi app hoàn thành chỉ từ issue báo node đã release hoặc từ demo/offscreen. Deploy/restart/commit/push là thao tác riêng theo yêu cầu người dùng.

## 8. Vùng code và matrix nghiệm thu

| Vùng | Công việc dự kiến |
| --- | --- |
| [Engine](../src/engine/mod.rs) | Metadata/provenance, request react và send-kèm-quote, error/response/deduped, đăng ký provide và vòng đời kết nối. |
| [SSE](../src/engine/sse.rs) | Control `bus.provide`, envelope `extra.interaction`, metadata nguồn; giữ message/cursor/dedupe khi action data thiếu. |
| [Cards](../src/cards.rs) | Selection/snapshot, trạng thái reaction riêng, quote revision, advisory UI, retry/completion/dismiss. |
| [App](../src/app.rs), [toast](../src/app/toast.rs) | Controls từng entry, palette/chip, conditional reply, lỗi/Gửi lại, flush editor/selection, focus/input/bounds/scroll. |
| [Engine tests](../src/engine/tests.rs), [cards tests](../src/cards/tests.rs), [app tests](../src/app/tests.rs) | Request/fixtures/control/cursor, state races, fallback/119, offscreen/keyboard regressions. |

Không mở rộng settings, replay state trên đĩa, tray, monitor hoặc thay HTTP transport chỉ để làm các action này. Giữ app nhẹ; state nhóm và quyết định preflight thuộc node.

### Matrix nghiệm thu tối thiểu

| Ca | Kết quả phải đạt |
| --- | --- |
| React direct/group với đủ 17 icon | Đúng route/account, đúng một destination, hai ID gốc, wire icon đúng; pending/success/error rõ tại entry. |
| Send thường và send kèm quote | Đúng `/send`, text/idem/đích; quote đúng bảy trường theo guide; bỏ quote mới gửi thường. |
| Response success và deduped của hai action | Xử lý đúng receipt; retry không gửi lại bằng key mới hoặc diễn giải thành counter/delivered. |
| Thiếu `msg_id`/`cli_msg_id`, UID/metadata sai | Không gửi action sai; quote thiếu ID không ra request, message vẫn hiện/ack; draft/chip còn. |
| Nhiều tin: chọn tin đầu rồi nhận tin mới | Target vẫn là tin đầu; giữ lịch sử, draft, focus và vị trí đọc. |
| Trùng text, đổi sender, ID giống ở account/type khác | Không nhập nhằng hoặc gộp sai provenance. |
| Bỏ/đổi quote trong lúc có draft hoặc in-flight | Text còn; operation mới khi đổi ý định; completion cũ không clear selection mới dù text/count giống. |
| Retry sau incoming/timeout | Cùng body/key/target/icon/quote của operation; không lookup latest, không mint idem mới vì chưa rõ kết quả. |
| Grouped quote success, single → grouped trong flight | Giữ history; clear đúng snapshot chưa sửa, không để gửi trùng vô ý bằng key mới. |
| Reaction trong lúc soạn quote | Không submit reply, không thay/clear draft/quote hoặc dismiss card. |
| URL SSE đang có filter/cursor | Thêm `provide=interaction` đúng query, giữ nguyên filter/resume. |
| `bus.provide` có granted/unknown, không có SSE ID | Parse control, không toast/ack/đổi cursor; nhận message tiếp bình thường. |
| Granted + false với từng reason/basis | Không dựng reply cho tin đó; basis không đổi quyết định, không cấm react theo suy luận. |
| Không có extra, true hoặc interaction không granted | Reply hoạt động như hiện nay; không suy thiếu dữ kiện = bị cấm. |
| Reconnect, thẻ gom có advisory khác nhau | Grant theo kết nối mới; không lấy advisory một tin thành state mọi tin/thread hoặc làm mất draft. |
| 403 preflight group_locked/not_member, 403 SEND_BLOCKED | Hiện nguyên văn message, giữ draft; không cache/suy vai/theo dõi group events. |
| 502 API_ERROR mã 119 lần đầu | Composer trước đó mở bình thường; giữ text/quote, hiện nguyên văn câu 119 và Gửi lại; không chờ SSE lỗi. |
| Gỡ chặn rồi retry thao tác lỗi 119 | Cùng ý định/body/idem vẫn gửi được; không app-side precheck/cache chặn. |
| Frame sau mang counterpart_blocked từ node | Tiêu thụ advisory theo grant; không tự sửa tin cũ hoặc xoá draft/lối retry thao tác lỗi. |
| Dismiss/Tắt hết/cap/disconnect/reconnect in-flight | Result stale bị bỏ; card không sống lại, session mới không bị tác động. |
| Tin nguồn có nested quote/loại nội dung khác text | Target là tin được bấm; theo loại/metadata guide hỗ trợ, không lấy preview hoặc bịa default để gửi. |
| Compact/expanded/scroll/fade/animation/reduced motion | Nút/chip/palette không bị cắt, không mất dữ liệu/focus, không busy-loop. |
| Keyboard/IME/accessibility | Tab/focus/name đúng; Enter/Escape đúng control, xác nhận IME không vô tình gửi. |
| Demo/offscreen và live | Demo synthetic không chạm mạng; evidence GUI/node thật được ghi riêng. |

### Lệnh dành cho giai đoạn triển khai — chưa chạy trong lần sửa kế hoạch

PowerShell từ bất kỳ CWD nào. Chạy khi source/tests tương ứng đã có; xác nhận regressions mới được compile, không dùng số pass lịch sử làm nghiệm thu:

```powershell
cargo test --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --locked --offline --target-dir D:/Code/zrust-notify-cpui/target/settings-final --lib engine::tests -- --list
cargo test --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --locked --offline --target-dir D:/Code/zrust-notify-cpui/target/settings-final --lib cards::tests -- --list
cargo test --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --locked --offline --target-dir D:/Code/zrust-notify-cpui/target/settings-final --bin zrust-notify-cpui app:: -- --list

cargo test --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --locked --offline --target-dir D:/Code/zrust-notify-cpui/target/settings-final --lib engine::tests
cargo test --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --locked --offline --target-dir D:/Code/zrust-notify-cpui/target/settings-final --lib cards::tests
cargo test --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --locked --offline --target-dir D:/Code/zrust-notify-cpui/target/settings-final --bin zrust-notify-cpui app:: -- --test-threads=1
cargo check --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --locked --offline --target-dir D:/Code/zrust-notify-cpui/target/settings-final --bin zrust-notify-cpui
cargo fmt --manifest-path D:/Code/zrust-notify-cpui/Cargo.toml --check
git -C D:/Code/zrust-notify-cpui diff --check
```

Windows MSVC cần unit/offscreen và GUI desktop thật. Windows GNU dùng chung GUI source nhưng phải build/check riêng khi có toolchain; core engine/cards cần kiểm filter liên quan trên Linux/macOS khi có môi trường. Không tự cài toolchain hoặc suy kết quả nền tảng khác từ MSVC; không chạy script build có deploy mặc định. Tests fail/0 tests, thiếu regression hoặc lỗi target/build phải điều tra, không xóa/hạ/skip test.

## 9. Điều chỉnh so với kế hoạch ban đầu và trạng thái tiếp tục

| Nhận định/đề xuất cũ | Kế hoạch sau đối chiếu issue |
| --- | --- |
| Chưa xác định backend/endpoint, chờ contract | zrust 0.22.4 đã live theo issue; route/quyền đã rõ, P0 đọc guide chi tiết và tạo fixtures. |
| MVP sáu reaction nếu backend xác nhận | Bảng chọn đủ 17 tên icon chuẩn, `/react` với cả hai ID và idem bất biến. |
| Quote theo SDK tham chiếu hoặc node resolve reference | `/send` có `quote = {msg_id, cli_msg_id, owner_uid, msg_type, ts, content, ttl}` theo ACT-GUIDE; bảo toàn metadata từ tin nguồn. |
| Mặc định chỉ quote text là phạm vi cuối | Text là ca triển khai/kiểm đầu tiên; loại khác theo contract thật, phần chưa hỗ trợ ghi rõ thay vì tự thu hẹp issue. |
| Chưa có kế hoạch provide/advisory | Khai báo provide, parse control không ID, fallback khi không granted; false hợp lệ mới ẩn reply. |
| Theo dõi nhóm/học lỗi để khóa reply trong các comment issue cũ đã bị thay thế | Cấm tự duy trì state nhóm hoặc cache 119; chỉ tiêu thụ advisory của node. |
| Kế hoạch cũ chưa có xử lý riêng lỗi 119 | 119 là lỗi đồng bộ của lượt gửi, giữ draft và cho retry; không chờ SSE/self-echo. |

**Chưa làm trong lần điều chỉnh này:** chưa đọc trực tiếp các guide gốc trong repo zrust, chưa sửa source/UI, chưa gọi API action thật, chưa kiểm node độc lập, chưa chạy Rust tests/build/benchmark hoặc GUI/live. Chỉ sửa kế hoạch và kiểm diff/whitespace/liên kết cục bộ; không đọc credential, deploy/restart, commit/push hoặc thay package/dependency/schema.

**Bước tiếp theo:** thực hiện P0 bằng các tài liệu contract zrust đã được issue chỉ định và fixtures synthetic, rồi P1 → P2 → P3 → P4. Không còn chờ node release; tiêu chí hoàn thành phía app là request đúng tin, UI/state đúng, xử lý provide/119 đúng và có bằng chứng kiểm thử thực tế tương ứng.
