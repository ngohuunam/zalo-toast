# Changelog

Các thay đổi đáng chú ý được ghi theo [Keep a Changelog](https://keepachangelog.com/en/1.1.0/). Phiên bản package hiện tại vẫn là **0.1.0**; mục Unreleased không phải một bản phát hành mới.

## [Unreleased]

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
