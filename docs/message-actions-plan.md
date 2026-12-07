# Kế hoạch reaction và reply/quote từng tin trên toast

- **Ngày ghi nhận:** 2026-12-07.
- **Package hiện tại:** 0.1.0; tài liệu này không nâng version, đổi giao thức hay schema runtime.
- **Workspace:** `D:/Code/zrust-notify-cpui`.
- **Trạng thái:** kế hoạch phát triển dựa trên khảo sát source; cả reaction và quoted reply **chưa được triển khai**. Các ô checklist bên dưới chưa phải bằng chứng hoàn thành.
- **Agent:** ZCode · Session Ref: `zcode/sess_d799eede-76c8-4bb5-9116-de9c8331f9ab`.

## 1. Mục tiêu và phạm vi

Bổ sung hai action cho **một tin nhận được cụ thể** trong thẻ popup:

1. **Reaction:** chọn tin rồi chọn một reaction được backend hỗ trợ.
2. **Reply/quote:** chọn tin gốc, hiện quote trong composer rồi gửi nội dung mới kèm liên kết quote của nền tảng chat.

Áp dụng cùng cách chọn tin cho toast một tin và toast gom nhiều tin. Toast chỉ gom theo hội thoại; không phải target của reaction hay quote. Mỗi request xử lý một tin đích, không ngầm thao tác toàn bộ lịch sử.

Phân biệt ba hành vi:

| Hành vi | Ý nghĩa |
| --- | --- |
| Gửi thường | Gửi text vào hội thoại, không tham chiếu một tin gốc; đây là reply hiện có trong app. |
| Reply/quote | Gửi text mới kèm dữ liệu/reference tin gốc theo contract backend; không chỉ ghép một đoạn trích vào text. |
| Reaction | Thao tác riêng lên tin gốc; không gửi qua composer hoặc dùng lifecycle thành công của reply. |

MVP đề xuất: sáu reaction cơ bản tương ứng Like/Heart/Haha/Wow/Cry/Angry nếu backend xác nhận hỗ trợ; quoted reply cho **tin nguồn text**. Icon trình bày không phải giá trị wire: adapter phải ánh xạ đúng mã của backend. Chưa đưa vào MVP: quote nhiều tin trong một lần gửi, quote media/poll/todo, reaction tùy ý, toggle/gỡ reaction, bộ đếm reaction đồng bộ, forward, tự động mention người gửi, lịch sử chat bền vững hoặc dependency mới.

## 2. Nền tảng hiện có và ranh giới bằng chứng

| Đã xác minh trong repo | Nơi đọc và hệ quả |
| --- | --- |
| Client là zbus/1 HTTP/SSE; không có Telegram SDK hoặc Zalo SDK trực tiếp | [Cargo.toml](../Cargo.toml), [engine](../src/engine/mod.rs). Không áp API Telegram vào luồng hiện tại. |
| GUI native chỉ có Windows; Linux/macOS có library/stub, Linux cross-build tạo binary Windows GNU | [main.rs](../src/main.rs), [build scripts](../scripts/build-cross.sh), [SPEC](../SPEC.md). |
| `Card.messages: Arc<Vec<Message>>` giữ toàn bộ arrivals trong đời thẻ; `Card.message` là tin mới nhất | [cards.rs](../src/cards.rs). Chọn được tin cũ; không cần thay cơ chế gom thẻ. Không lấy `Card.message` làm target action đã chọn. |
| UI render từng entry nhưng click body chỉ expand/focus composer | [app.rs](../src/app.rs). Chưa có chọn tin/action reaction/quote chip. |
| `send_reply` POST `v1/accounts/{account}/send` với text, idem và `group` hoặc `to` | [engine/mod.rs](../src/engine/mod.rs). Chưa truyền ID tin gốc/quote; HTTP thành công chỉ cho biết node nhận yêu cầu. |
| Preflight kiểm format/envelope/cursor/verdict, chưa có parser capability cho hai action | [engine/mod.rs](../src/engine/mod.rs). Cách báo hỗ trợ mới phải được chốt với node, không tự đặt tên field rồi coi là contract. |
| Reply hiện có retry/lifecycle theo text, số tin và draft | [cards.rs](../src/cards.rs), [cards tests](../src/cards/tests.rs). Phải mở rộng điều kiện khi thêm quote target. |
| Không có auto-dismiss timer; chỉ idle fade và các thao tác dismiss/clear/cap/send | [toast layout](toast-layout.md). Không thêm timer hoặc cơ chế pin chỉ để chống một auto-dismiss không tồn tại. |

**Chưa xác định backend zbus thực tế:** chưa có source/revision/version hoặc bằng chứng endpoint reaction/quoted reply đang phục vụ app. Khảo sát repo lân cận chưa tìm được implementation tương ứng bộ route zbus này.

### Nguồn upstream chỉ dùng để đối chiếu

Các đường dẫn ngoài repo sau là nguồn nghiên cứu, **không phải dependency hay contract backend đã xác nhận**:

- `D:/Code/zalo-debug/.refs/zca-js/package.json`: bản tham chiếu khai báo `zca-js` 2.2.0, là thư viện Zalo không chính thức.
- `D:/Code/zalo-debug/.refs/zca-js/src/apis/addReaction.ts`: `addReaction(icon, dest)` nhận `msgId`, `cliMsgId`, `threadId`, loại user/group; chọn service reaction riêng cho user/group.
- `D:/Code/zalo-debug/.refs/zca-js/src/models/Reaction.ts`: enum reaction có mã riêng; không gửi thẳng emoji hiển thị rồi giả định đúng.
- `D:/Code/zalo-debug/.refs/zca-js/src/apis/sendMessage.ts`: `SendMessageQuote` nhận metadata tin nguồn; nhánh quote tạo các trường `qmsg*` và dùng đường `/quote`. Implementation từ chối `group.poll` và một số content object loại `webchat`.
- `D:/Code/zalo-debug/.refs/zca-js/src/models/Message.ts`: phân biệt metadata tin hiện tại với nested quote.
- Đã đối chiếu `sendMessage.ts` trên upstream `RFS-ADRENO/zca-js`, revision `7d514b9c1b761521d5763a391858efe64b291430` trong khảo sát ngày 2026-12-07. Revision này không chứng minh node đang dùng thư viện đó.
- Repo riêng `D:/Code/zalo-debug/zalo-web-control` có `/v1/react` và route quoted reply khác nhau giữa JavaScript (`/v1/send/reply`) và Rust (`/v1/reply`); chưa có bằng chứng đó là zbus node của CPUI. Các fallback thiếu `cliMsgId`/owner trong implementation liền kề không phải bằng chứng chúng luôn quote/react đúng tin.

Không dùng trực tiếp route hoặc schema của repo bên cạnh để nối CPUI trước khi hoàn thành bước contract bên dưới.

## 3. Yêu cầu hành vi trên toast

Đây là **phương án phát triển đề xuất**, không phải UI hiện tại hoặc xác nhận đã nghiệm thu.

| Tình huống | Reaction | Reply/quote |
| --- | --- | --- |
| Toast một tin | Bấm nút reaction của entry duy nhất, rồi chọn icon. | Bấm nút **Trả lời** của entry duy nhất để hiện quote và focus editor. Nhập trực tiếp không chọn quote vẫn gửi thường. |
| Toast nhiều tin | Nút riêng trên từng entry; highlight và hiển thị sender/snippet tin đã chọn bên cạnh palette. | Nút **Trả lời** riêng trên từng entry; quote chip cho biết sender/snippet và có nút bỏ quote. |
| Compact/expanded | Action gắn với entry ở cả hai mode; mở rộng khi cần chỗ cho palette. Tin cũ vẫn chọn được qua history scroll. | Bấm action ở compact sẽ mở rộng, đặt quote rồi focus editor; không chọn lại latest khi expand. |
| Tin mới đến | Append history, giữ target và vị trí đọc của người đang thao tác. | Giữ target, text và focus; không tự đổi quote dù thẻ chuyển từ một tin thành nhiều tin. |
| Bỏ/đổi target | Đóng palette không sửa draft hoặc quote composer. | Bỏ quote giữ text; chọn tin khác đổi chip nhưng giữ text. Không tự quote latest. |
| Thành công | Báo kết quả tại đúng entry, giữ card/history/draft và quote đang soạn. | Single không có tin/thao tác mới có thể giữ cách dismiss hiện có. Grouped quote đề xuất giữ history; chỉ clear text/quote đã gửi nếu composer chưa thay đổi. |
| Lỗi hoặc thiếu metadata/hỗ trợ | Không gửi nhầm sang tin khác; nêu lý do action không khả dụng hoặc lỗi tại target. | Giữ nháp và quote; không âm thầm hạ thành gửi thường. Người dùng chủ động bỏ quote nếu muốn gửi thường. |

Quy tắc tương tác bắt buộc:

- Một request chỉ có một target. Hai tin giống nội dung vẫn được phân biệt bằng định danh, không bằng text hoặc row index.
- Nếu tin được bấm vốn chứa quote, reply gắn với **tin được bấm**, không tự lần về tin được trích dẫn bên trong.
- Quote chip và palette đặt ngoài history scroll; giữ các giới hạn layout hiện tại trong [toast-layout.md](toast-layout.md). Phép đo preview phải tính chiều rộng còn lại sau khi thêm action controls, không cắt `Message` gốc.
- Child action không được vô tình kích hoạt gửi composer hoặc click body lần hai. Nút có accessible name, dùng được bằng bàn phím và không chỉ xuất hiện khi hover.
- Arrival không lấy focus. Khi người dùng chủ động mở action, focus đến đúng control; Enter của palette không submit composer. Không submit khi Enter đang xác nhận IME composition.
- Mở action giữ card rõ bằng trạng thái tương tác/expanded sẵn có; không thay idle fade, animation hoặc thêm busy repaint. Collapse phải giữ quote/draft; đóng palette khi collapse nếu không còn chỗ hiển thị.

## 4. Dữ liệu đầu vào cần bảo toàn

### 4.1. Target chung cho cả hai tính năng

| Dữ liệu | Yêu cầu |
| --- | --- |
| Account và session/namespace/route provenance | Lấy từ message đã được engine kiểm tra; không tin trường target tùy ý từ UI. |
| Conversation ID và loại user/group | Bất biến theo operation; cùng ID dạng chữ nhưng khác account hoặc user/group không phải cùng target. |
| Message ID (`msgId`) | Định danh tin được chọn, giữ dưới dạng ID không mất độ chính xác. Không lấy latest lúc worker chạy. |
| `cliMsgId` hoặc reference tương đương được backend bảo đảm resolve | CPUI chưa giữ. Bắt buộc nếu adapter thực tế cần; chưa biết node có phát field hoặc có cache để resolve. Không tự thay bằng `msgId`. |
| Card/operation/session identity | Dùng để bỏ completion cũ khi card bị xóa, reconnect hoặc card khác được tạo. Không để result cũ tác động vào session mới. |

`Message` hiện có các trường public và provenance riêng của account/route; khi thêm action theo ID tin, cần ràng buộc cả message reference với nguồn đã kiểm tra. Dùng metadata có kiểu và kiểm tra tại trust boundary hoặc opaque reference do node cấp; không coi ID do presentation sửa được là nguồn có thẩm quyền.

### 4.2. Reaction

- Target như trên; reaction thuộc allowlist mà node đã xác nhận.
- Operation/idempotency key cùng quy tắc scope, duplicate, timeout và retry đã thỏa thuận với node.
- Phân biệt add/change/remove trước khi thêm UI tương ứng. MVP chỉ gửi action được contract xác định; không suy toggle từ việc bấm icon lần hai.
- SSE hiện subscribe `types=message`; chưa có luồng reaction updates. Không dùng thành công của POST để khẳng định tổng reaction, trạng thái trên các thiết bị khác hoặc khả năng gỡ đã đồng bộ.

### 4.3. Quote theo schema tham chiếu `zca-js`

| Trường nguồn | Consumer CPUI hiện tại | Điều cần làm nếu backend yêu cầu trường đó |
| --- | --- | --- |
| `msgId` | Giữ từ `payload.msg.msgId`. | Dùng ID tin được chọn. |
| `cliMsgId` | Không giữ. | Node resolve từ reference có bảo đảm, hoặc giữ từ SSE. |
| `uidFrom` | Không giữ UID riêng; sender ưu tiên `dName`, UID chỉ là fallback display. | Giữ UID riêng hoặc để node resolve; không dùng display name làm owner. |
| `content` | String còn nguyên; object bị rút thành caption/nhãn media. | Dùng content gốc hợp lệ, không dùng preview/body render. MVP giới hạn tin text có đủ dữ liệu. |
| `msgType` | Dùng suy nhãn media, không giữ trong DTO. | Giữ loại nguồn và kiểm tra loại hỗ trợ. Không mặc định mọi tin là text. |
| `ts` | `Message.timestamp` lấy từ envelope `env.ts`; không đọc timestamp gốc `payload.msg.ts`. | Xác minh nguồn, kiểu và đơn vị timestamp; không dùng giờ display thay timestamp quote. |
| `propertyExt` | Không giữ. | Giữ giá trị/absence hợp lệ mà adapter cần, không bịa object mặc định. |
| `ttl` | Không giữ. | Giữ/resolve theo contract; không giả định bằng 0 nếu chưa xác nhận. |

Nested quote của tin nguồn không được giữ hiện tại. Không cần hiển thị chuỗi quote lồng nhau trong MVP; việc quote media hoặc bảo toàn metadata phức tạp phải được xác định riêng trước khi mở hỗ trợ loại tin đó.

Ưu tiên contract nhỏ nhất có đủ dữ liệu: nếu node có cache/reference tin gốc với lifetime đã rõ, client gửi reference; nếu không, SSE cần thêm các trường metadata có kiểu cần thiết. Không bắt client gửi `qmsg*` nội bộ của một SDK chưa được xác nhận và không giữ toàn bộ raw payload chỉ để dự phòng.

Thiếu metadata action không được làm mất tin đang nhận: vẫn hiển thị message, giữ kỷ luật ack/cursor/dedupe; chỉ báo target không hỗ trợ action tương ứng.

## 5. Đầu vào cần có trước khi nối mạng thật

| Đầu vào cần xác nhận | Bằng chứng tối thiểu / đầu ra của bước contract |
| --- | --- |
| Backend đang phục vụ CPUI | Repo/path, revision hoặc version, adapter thực tế và người/phần code sở hữu contract. Chưa biết là blocker, không dùng repo liền kề thay thế. |
| Reaction và quoted reply API | Method/path thực, schema request/response, required/optional fields, user/group routing, loại tin/reaction được hỗ trợ. Tài liệu này chưa đặt tên endpoint mới. |
| Availability và quyền | Cách node báo hỗ trợ; account/platform/loại tin nào được dùng. Token hiện cần `data.read`, `data.events`, `zalo.act`, nhưng phải xác minh quyền cụ thể cho hai action. Không thêm cấu hình người dùng chỉ để lách việc thiếu capability. |
| Dữ liệu tin nhận | Fixtures synthetic hoặc đã khử định danh cho direct/group/text; mô tả rõ `msgId`, `cliMsgId`, UID, `content`, `msgType`, `ts`, `ttl`, `propertyExt`, field vắng/sai kiểu. Không commit cookie/token, UID thật hoặc nội dung chat thật. |
| Cách resolve nguồn | Node resolve hay client cung cấp metadata; scope account/thread, lifetime reference/cache, message bị thu hồi/sửa/hết TTL và behavior sau reconnect. |
| Success/error | Node đã nhận, adapter đã gửi hay nền tảng đã xác nhận; mã unsupported/invalid target/permission/expired/rate limit và lỗi retry được. Không gọi trạng thái node-accepted là delivered. |
| Idempotency và kết quả chưa rõ | Scope/lifetime key, cùng key khác body, duplicate, timeout sau POST, phân biệt từ chối chắc chắn với chưa biết đã gửi hay chưa. |
| Môi trường nghiệm thu | Bộ fixtures và môi trường kiểm thử có quyền, account direct/group cùng toolchain Windows sẵn có; GUI/live checks cần được ghi bằng chứng riêng, không suy ra từ offscreen. |

**Gate:** chưa có contract và target đủ tin cậy thì chưa bật action gửi thật. Có thể kiểm UI/state bằng fixture synthetic, nhưng không coi demo thành công là đã có backend hỗ trợ. Không dùng credential thật để tìm contract.

## 6. Trở ngại kỹ thuật và cách xử lý

| Mã | Trở ngại | Hướng xử lý và điều kiện vượt qua |
| --- | --- | --- |
| MA-01 | Chưa xác định node/contract thật | Chốt các đầu vào mục 5, có request/response fixtures và bằng chứng adapter; chưa xong thì dừng phần tích hợp thật. |
| MA-02 | Mất `cliMsgId` và metadata quote trong parser | Bổ sung DTO/parser có kiểu hoặc reference resolve ở node; kiểm fixture đầy đủ/thiếu/sai kiểu mà không drop message. |
| MA-03 | `Card.message` luôn đổi theo arrival | Chụp target từ entry được chọn và giữ bất biến trong operation; không lookup latest/row index khi worker chạy. |
| MA-04 | Retry hiện có thể lấy latest Message với cùng idem nếu text không đổi | Đường quoted reply phải đóng băng destination + text + quote. Retry cùng operation giữ nguyên body/key; đổi ý định tạo operation mới. Regression đang mô tả latest nằm trong `src/cards/tests.rs`; cập nhật kỳ vọng cho quote, bảo toàn hành vi gửi thường hợp lệ. |
| MA-05 | Completion chỉ xét count/draft, chưa biết quote selection | Bổ sung composer revision hoặc so mode/target snapshot; flush cả editor và lựa chọn trước resolve. Result cũ không xóa target mới dù text/count không đổi. |
| MA-06 | Success của reply có thể xóa card hoặc giữ lại draft đã gửi khi có incoming | Reaction có lifecycle riêng, không gọi `send_succeeded`. Với quote giữ card, chỉ clear phần text/quote đúng snapshot đã gửi nếu người dùng chưa sửa; tránh để lần Gửi tiếp gửi trùng bản cũ bằng key mới. Gửi thường giữ chính sách hiện tại. |
| MA-07 | Clear/dismiss/cap/reconnect trong lúc HTTP đang chạy | Completion mang operation và session identity; bỏ result stale, không phục hồi card/draft đã xóa. Hủy/bỏ UI không chứng minh request ngoài mạng chưa thực hiện. |
| MA-08 | Palette/chip bị history scroll hoặc animated viewport cắt; nested click/Enter sai đích | Dùng layout/child controls sẵn có, đo chiều rộng/chiều cao thật; kiểm compact/expanded/transition/keyboard/IME. Không đổi CPUI chỉ để giải quyết bố cục nhỏ. |
| MA-09 | Không có authoritative reaction updates; HTTP success/timeout dễ bị diễn giải sai | Chỉ hiện trạng thái được contract bảo đảm. Chưa có idempotency/error semantics thì không tự retry mù reaction/quote khi outcome không rõ; không dựng counter/toggle giả. |
| MA-10 | Lịch sử RAM unbounded và Arc copy-on-write có sẵn | Chỉ giữ metadata/reference cần thiết, tránh clone raw payload mỗi frame. Dùng lại snapshot/Arc; không thêm persistence, history cap hoặc framework action ngoài phạm vi. Chưa có benchmark mới. |

Không tự áp dụng số lần retry của gửi text hiện tại cho action mới trước khi xác minh semantics node. Nếu timeout sau POST có thể đã thực hiện, giữ đúng operation và báo kết quả chưa rõ theo contract; không mint key mới chỉ để thử lại.

## 7. Thứ tự triển khai và sản phẩm mỗi bước

### P0 — Chốt contract và fixtures

- [ ] Xác định backend/revision/adapter và hoàn thành mục 5.
- [ ] Chốt schema, availability/quyền, metadata/reference, semantics success/error/idem.
- [ ] Có fixtures direct/group, thiếu ID, unsupported và timeout/duplicate.
- [ ] Cập nhật chính tài liệu này và SPEC với contract đã xác minh; đánh dấu rõ endpoint nào là thật.

**Điều kiện ra:** có thể viết adapter và test request chính xác mà không đoán field/route. Nếu chưa đạt, ghi blocker MA-01/MA-02 và chỉ tiến hành UI/state synthetic độc lập với phần bị chặn.

### P1 — Target, metadata và state an toàn dùng chung

- [ ] Bảo toàn metadata/reference trong engine, không đổi ack/cursor vì action thiếu dữ liệu.
- [ ] Chọn đúng entry bằng identity ổn định và provenance; snapshot theo operation.
- [ ] Tách trạng thái reaction khỏi composer; quote composer có mode/target và cơ chế phát hiện revision.
- [ ] Giữ đúng body/key khi retry; xử lý stale completion, incoming, dismiss và reconnect.
- [ ] Có unit tests ở parser/engine/cards trước khi bật tích hợp UI.

Dùng lại model/message/worker/bus sẵn có. Chỉ thêm phần state cần cho hai action, không dựng hệ plugin hoặc abstraction tổng quát.

### P2 — Reaction từng tin

- [ ] Thêm nút trên entry, highlight/snippet và palette cơ bản theo allowlist thật.
- [ ] Worker gửi request theo contract, UI có pending/success/error đúng target; chống submit lặp khi đang gửi.
- [ ] Thành công/lỗi không xóa card/history/draft/quote đang soạn; retry không đổi target.
- [ ] Capability/metadata thiếu được giải thích tại action, không fallback sang tin khác.

### P3 — Reply/quote tin text

- [ ] Nút Trả lời chọn tin, mở rộng card và focus composer; quote chip bỏ/đổi được mà không mất text.
- [ ] Gửi thường vẫn dùng được; không tự quote latest cho toast một tin hoặc nhiều tin.
- [ ] Tạo native quoted request theo contract; không ghép preview thành nội dung thay cho quote.
- [ ] Giữ target qua incoming/single → grouped/collapse; xử lý success theo mục 3 và MA-05/MA-06.
- [ ] Tin thiếu metadata/loại không hỗ trợ không được gửi quote; giữ nháp và báo lý do.

### P4 — Kiểm chứng và đồng bộ tài liệu

- [ ] Hoàn thành matrix mục 8, ghi số test/platform thực chạy và phần chưa verify.
- [ ] Kiểm GUI Windows có quyền với direct/group/text; xác nhận quote/reaction hiện trên **đúng tin** trong ứng dụng chat gốc.
- [ ] Đồng bộ README, SPEC, CHANGELOG, tài liệu này và toast-layout nếu thay đổi hành vi/layout.
- [ ] Chỉ ghi tính năng đã hỗ trợ sau bằng chứng end-to-end; deploy/restart/commit/push là các thao tác riêng theo yêu cầu người dùng.

## 8. Vùng code và kiểm thử phải chạm tới

| Vùng | Công việc dự kiến |
| --- | --- |
| `src/engine/mod.rs` | DTO/provenance target, adapter/request/response và availability theo contract. |
| `src/engine/sse.rs` | Đọc metadata/reference gốc; không thay display text bằng preview; thiếu action data không làm mất tin. |
| `src/cards.rs` | Selection/operation snapshots, reaction status riêng, quote composer revision, retry và completion/clear lifecycle. |
| `src/app.rs`, `src/app/toast.rs` | Per-entry controls, palette/quote chip, editor/selection flush, focus/keyboard, bounds/scroll/animation. Chỉ đổi file thực sự cần. |
| `src/engine/tests.rs`, `src/cards/tests.rs`, `src/app/tests.rs` | Fixtures/request/provenance, state races và UI/offscreen/keyboard regressions. |
| README/SPEC/CHANGELOG, `docs/toast-layout.md`, tài liệu này | Đồng bộ status/contract/hành vi và evidence thực sau triển khai. |

Không có lý do đổi `settings`, replay state trên đĩa, tray, monitor hay HTTP transport trong bước lập kế hoạch; chỉ mở phạm vi nếu contract thật chứng minh cần.

### Matrix nghiệm thu tối thiểu

| Ca | Kết quả phải đạt |
| --- | --- |
| Một tin: reaction và quote | Đúng account/hội thoại/tin; quote có thể bỏ để gửi thường. |
| Nhiều tin: chọn tin đầu rồi nhận tin mới | Reaction/quote vẫn gắn tin đầu, lịch sử và draft được giữ. |
| Tin trùng text, group đổi sender, IDs giống ở account/type khác | Không nhập nhằng target hoặc gộp sai route. |
| Chuyển target/bỏ quote khi đang có draft | Text không mất; target mới tạo operation mới khi gửi. |
| Retry sau incoming | Cùng body/key của operation cũ; không đổi sang latest. |
| Đổi quote nhưng text/count giữ nguyên trong lúc gửi | Completion cũ không clear selection/draft mới. |
| Grouped quote success và single → grouped trong flight | History còn; chỉ clear composer đã gửi nếu chưa bị sửa, không để text/quote đã gửi sẵn cho lần gửi lặp vô ý. |
| Reaction trong khi có draft/quote | Không submit reply, không xóa hay thay draft/quote. |
| Timeout outcome chưa rõ, duplicate, lỗi quyền/unsupported/target hết hiệu lực | Đúng error/idem policy, không retry mù hoặc fallback gửi thường. |
| Thiếu/sai metadata, media không hỗ trợ | Message vẫn nhận/ack bình thường; action bị chặn với lý do phù hợp. |
| Dismiss/Tắt hết/cap/disconnect/reconnect trong flight | Result cũ bị bỏ, card không sống lại, session mới không bị tác động. |
| Tin nguồn có quote lồng | Target là tin được bấm, không nhảy về ancestor. |
| Compact/expanded/scroll/idle fade/height animation/reduced motion | Nút/chip/palette không bị cắt; dữ liệu/nháp/focus không mất, không busy-loop. |
| Bàn phím/IME/accessibility | Tab/focus/action name hợp lệ; Enter/Escape đúng control; xác nhận IME không vô tình gửi. |
| Demo/offscreen | Synthetic, không chạm mạng; không dùng kết quả này làm bằng chứng node live. |

### Lệnh cho giai đoạn triển khai — chưa chạy trong task viết kế hoạch

PowerShell từ bất kỳ CWD nào. Chỉ chạy sau khi có source/tests tương ứng; các module dưới đây trực tiếp liên quan, không phải full suite. Số test hiện được ghi ở tài liệu cũ là lịch sử, không phải kết quả cho hai tính năng mới.

```powershell
# Liệt kê trước để xác nhận các regression mới thực sự được compile.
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

Windows MSVC cần unit/offscreen và GUI desktop thật; Windows GNU dùng cùng GUI source nhưng phải build/check khi toolchain có sẵn. Library engine/cards dùng chung nên cần kiểm các filter liên quan trên Linux/macOS khi có môi trường; GUI không tồn tại ở các target đó. Không tự cài toolchain, không coi kết quả MSVC là bằng chứng GNU/Linux/macOS, không chạy script build có deploy mặc định. Test fail, 0 tests, thiếu regression mới hoặc target/build lỗi là điều kiện dừng để điều tra; không xóa/hạ/skip test.

## 9. Đã nói sai hoặc dễ hiểu sai → thông tin đúng

- **Áp API Telegram cho repo này → sai.** Luồng hiện tại là Zalo qua zbus/1; không có Telegram SDK trong client.
- **Toast chỉ giữ tin mới nhất → sai.** Latest nằm ở `Card.message`, toàn bộ arrivals nằm ở `Card.messages` trong đời thẻ.
- **Reply hiện có là quote một tin → sai.** Payload hiện tại gửi text theo hội thoại, chưa có quote.
- **Có `msgId` là đủ cho mọi adapter → chưa có bằng chứng.** API tham chiếu cần `cliMsgId`; quote còn cần metadata gốc hoặc node resolve tương đương.
- **Lấy sender display/preview/timestamp UI dựng quote → sai.** UID có thể đã mất, object content bị rút gọn và `env.ts` chưa được chứng minh bằng timestamp tin gốc.
- **Dùng `/v1/react` hoặc reply route repo bên cạnh là xong → sai.** Chưa xác lập được đó là backend zbus của CPUI.
- **Cùng text thì có thể đổi quote mà giữ idem → sai khi payload quote thay đổi.** Key gắn với ý định/request bất biến; không chỉ text.
- **HTTP success là giao thành công; timeout là chưa gửi → chưa có căn cứ.** Phải theo receipt/error/idempotency contract thật.
- **Cần pin để chống auto-dismiss timer → sai với source hiện tại.** App có idle fade, không có auto-dismiss timer; tương tác action dùng cơ chế giữ rõ sẵn có.

## 10. Chưa làm / chưa verify và điều kiện tiếp tục

- Chưa triển khai source/UI/endpoint/capability cho hai action; mọi checklist P0–P4 còn mở.
- Chưa xác định backend đang chạy, SDK/version của nó, reaction/quote contract hoặc việc zbus SSE phát đầy đủ metadata.
- Chưa gọi API action thật, chưa dùng real-message fixtures/credential, chưa kiểm reaction/quote hiển thị trên chat gốc.
- Chưa chạy tests/build/benchmark cho tính năng mới; không lấy các số pass lịch sử trong README/SPEC làm nghiệm thu.
- Chưa kiểm GUI/IME/Unikey/DPI/multi-monitor, Windows GNU hoặc library Linux/macOS cho hai tính năng này.
- Task 2026-12-07 chỉ ghi kế hoạch và liên kết tài liệu; không đổi package 0.1.0, dependency, runtime/schema, deploy/restart hoặc commit/push. Bỏ qua Rust tests/build vì chỉ thay Markdown; kiểm tài liệu bằng diff/whitespace và liên kết cục bộ.

**Bước tiếp theo:** bắt đầu P0 với source/revision và contract thực của zbus node; không nối request đoán vào tài khoản thật. Sau P0, thực hiện P1 → P2 → P3 và các kiểm chứng tương ứng trong P4.
