# Đo tài nguyên live trên Windows

Cập nhật 2026-12-06. Công cụ ngoài app: `scripts/monitor-resources.ps1`, dùng Windows PowerShell 5.1 có sẵn hoặc PowerShell trên Windows; không cài dependency và không đổi executable/runtime. GUI repo chỉ có Windows; Linux cross-build và library đa nền tảng không đồng nghĩa công cụ này chạy trên Linux/macOS.

## Chạy

Mở PowerShell riêng khi app đang chạy. Có thể copy nguyên lệnh tuyệt đối, không cần chuyển working directory:

```powershell
# Live mỗi khoảng 1 giây; Ctrl+C để dừng riêng monitor.
powershell.exe -NoProfile -ExecutionPolicy Bypass -File D:/Code/zrust-notify-cpui/scripts/monitor-resources.ps1

# Chọn PID hiện tại từ danh sách chỉ gồm tên/PID, rồi thay số 15632 bên dưới.
Get-Process -Name zrust-notify-cpui,Zrust.NotifyCpui -ErrorAction SilentlyContinue | Select-Object Id,ProcessName
powershell.exe -NoProfile -ExecutionPolicy Bypass -File D:/Code/zrust-notify-cpui/scripts/monitor-resources.ps1 -ProcessId 15632

# Tên chính xác, có hoặc không có .exe; không hỗ trợ wildcard.
powershell.exe -NoProfile -ExecutionPolicy Bypass -File D:/Code/zrust-notify-cpui/scripts/monitor-resources.ps1 -ProcessName Zrust.NotifyCpui

# Kiểm nhanh hữu hạn: 3 mẫu, khoảng nghỉ yêu cầu 0,5 giây.
powershell.exe -NoProfile -ExecutionPolicy Bypass -File D:/Code/zrust-notify-cpui/scripts/monitor-resources.ps1 -IntervalSeconds 0.5 -Samples 3
```

`-ExecutionPolicy Bypass` chỉ áp dụng cho process PowerShell được mở bởi lệnh, không sửa execution policy của máy. Không cần build/deploy/restart app. Không đọc `.env`, command line, token hoặc nội dung chat.

Mặc định tìm cả `zrust-notify-cpui` (Cargo) và `Zrust.NotifyCpui` (bản deploy). Không có process: báo tên đang tìm và exit 1. Có nhiều process: liệt kê tên/PID và exit 1, yêu cầu `-ProcessId`, không tự chọn một bản. Chọn PID tường minh có thể đo chương trình Windows khác. Nếu không đủ quyền đọc counters, báo lỗi và exit 1. Không tự nâng quyền.

`-Samples 0` (mặc định) chạy liên tục; số nguyên dương lấy đúng số mẫu nếu target còn sống. `-IntervalSeconds` nhận 0,1–3600 giây, mặc định 1. Khi target thoát trong lúc theo dõi, monitor báo dừng và exit 0, có thể chưa đủ số mẫu yêu cầu; không tự bám process mới cùng tên hoặc cùng PID. Monitor không khởi chạy, dừng, restart hay thay đổi priority của target.

## Định nghĩa số đo

Mỗi dòng dữ liệu là một PowerShell object; host console có thể trình bày theo danh sách. Các trường:

| Trường | Định nghĩa |
| --- | --- |
| `Time` | Giờ local lúc xuất mẫu, `HH:mm:ss`; không phải timestamp benchmark độ trễ UI. |
| `PID` | PID duy nhất được chọn lúc bắt đầu. |
| `CPU_pct` | `100 × ΔTotalProcessorTime.TotalSeconds / ΔStopwatch.Elapsed.TotalSeconds / Environment.ProcessorCount`, làm tròn 2 chữ số; cộng CPU user + kernel trên các thread của process. |
| `RAM_MiB` | `WorkingSet64 / 1.048.576`, làm tròn 2 chữ số; số trang resident trong RAM, gồm cả trang dùng chung. Không phải private bytes, bộ nhớ heap hoặc tổng RAM toàn PC. |
| `Window_s` | Thời gian thực giữa hai lần lấy CPU, giây, làm tròn 3 chữ số; bao gồm scheduling/formatting/overhead, không giả định đúng bằng khoảng nghỉ yêu cầu. |

Có `Refresh()` trước mỗi lần đọc để bỏ cache counters. Mẫu đầu xuất sau khoảng nghỉ đầu tiên; CPU là delta của cửa sổ đo, không phải CPU tích lũy từ lúc app khởi động. Mỗi lần chỉ đọc một process rồi ngủ; không có polling UI hay scan toàn bộ process ở mỗi mẫu.

CPU chia cho số logical CPU do .NET nhìn thấy, được in trong banner. Trên máy kiểm tra ngày 2026-12-06, cả `.NET Environment.ProcessorCount` và Windows `Win32_ComputerSystem.NumberOfLogicalProcessors` đều bằng **4**: một logical CPU chạy kín tương đương khoảng **25%** tổng công suất CPU của máy này. Máy có affinity/processor groups hoặc giới hạn CPU khác cần đối chiếu mẫu số trước khi so với tổng PC. `0,00%` là delta trong cửa sổ sau làm tròn/độ phân giải counter, không chứng minh app không bao giờ dùng CPU. Working set có trang shared nên không cộng trực tiếp số này giữa nhiều process để ra tổng RAM thật.

## Kiểm chứng và điều kiện dừng

Lệnh kiểm đúng phạm vi, không chạy Rust suite:

```powershell
powershell.exe -NoProfile -ExecutionPolicy Bypass -File D:/Code/zrust-notify-cpui/scripts/test-monitor-resources.ps1
git -C D:/Code/zrust-notify-cpui diff --check
```

**Revision chuẩn bị commit ngày 2026-12-06: 6/6 scoped checks pass, exit0.** Windows PowerShell **5.1.26100.9818**, **4 logical CPU**. Người dùng cho phép sửa riêng measurement boundaries của harness, giữ tolerance **0,15 s** và mọi assertions hiện có. `scripts/monitor-resources.ps1` giữ nguyên công thức, tham số, output và runtime behavior.

Harness dùng AST của monitor để tìm statement ngay sau baseline CPU/time đầu (`sampleCount`) và sau cặp CPU/time mỗi sample (`workingSetBytes`); không hard-code số dòng. Process-local breakpoints đọc `TotalProcessorTime` từ Process object riêng của worker sau `Refresh()`, cùng `Stopwatch.GetTimestamp()` độc lập. Không lấy reference từ CPU_pct hoặc counter variables của monitor. Counter reference đầu/cuối chỉ bao sample interval; startup/teardown của invocation không còn bị cộng vào. Harness giữ kiểm normalization/ba rows/CPU/RAM và cleanup; thêm assert đủ ba boundary observations và chênh lệch giữa tổng Window_s với reference monotonic elapsed dưới **0,15 s**. Breakpoints và workers đều được dọn trong `finally`. Nếu monitor refactor các boundary statements, không tìm được AST/reference hoặc test fail/0 checks thì dừng và sửa observer tương ứng, không nới tolerance.

Lần chạy correction: CPU tái dựng **0,562631 s**, raw-counter reference **0,562500 s**, lệch **0,000131 s**; monitor/reference elapsed **1,016/0,966 s**. Negative control chỉ nhân reported CPU_pct lên bốn lần trong process test, giữ reference counter: regression fail đúng CPU normalization assertion, child exit1 như mong đợi. Wrapper đầu kiểm thông báo nguyên chuỗi bị fail do PowerShell wrap dòng; wrapper chuẩn hóa whitespace sau đó xác nhận negative control, exit0. Đây là kiểm độc lập của harness, không cộng thành check thứ bảy hoặc Rust test.

**Đã nói sai → đúng, lỗi attempt 1:** hai lần chạy nguyên vẹn và hai diagnostics trước correction exit1 vì test so outer CPU delta với sample delta. CPU tái dựng **0,640745 s**, counter đúng biên mẫu **0,640625 s** (lệch **0,000120 s**), nhưng outer delta **0,796875 s** gồm thêm **0,156250 s** CPU ngoài sample. Không đổi công thức monitor để bù phần đó. Kết quả fail được giữ là lịch sử; blocker đã xử lý bằng correction harness và đủ sáu checks pass. Không hạ/xóa/skip assertion, không chạm app đang chạy.

**Bằng chứng lịch sử của đợt triển khai monitor, 2026-12-06**, Windows PowerShell **5.1.26100.9818**, **4 logical CPU**: **6/6 scoped checks pass**, exit 0. Kiểm parser cả hai script; worker PowerShell cấp phát/chạm 32 MiB và chạy CPU, lấy 3 mẫu theo PID và đối chiếu CPU delta tái dựng với counter thật; tên không chạy/PID không tồn tại/tên trùng đều exit 1 như mong đợi; worker tự thoát làm monitor dừng sớm exit 0. Worker do test tạo được dọn trong `finally`, không dùng hoặc dừng app thật. Test fail/0 checks hoặc monitor không dừng khi worker thoát là điều kiện dừng để điều tra, không coi là pass.

Đã đo app **đang chạy sẵn** `zrust-notify-cpui`, PID **15632**, ngày **2026-12-06**, giờ local **12:30:34–12:30:36**: ba mẫu mặc định ghi **CPU 0,00%**, **RAM 29,30–29,31 MiB**, cửa sổ thực **1,031–1,292 giây**. Các lệnh chọn cùng app bằng PID (2 mẫu, interval yêu cầu 0,2 giây) và tên `zrust-notify-cpui.exe` (1 mẫu) cũng exit 0. Đây là snapshot của executable đang chạy, không khẳng định đó là source mới nhất hoặc workload benchmark; không tương tác UI/ép nhận tin trong lúc đo.

## Chưa làm / chưa verify

- Không đo GPU, disk/network I/O, process con, private RAM, threads/handles; không thêm biểu đồ/CSV logger hoặc UI trong app.
- Chưa kiểm PowerShell 7, Ctrl+C thủ công trên terminal tương tác, tên mặc định của bản deploy `Zrust.NotifyCpui.exe` bằng một process deploy thực, hoặc lỗi access-denied thực. Bản Cargo đang chạy đã được đo qua cả mặc định, tên và PID.
- Chưa benchmark overhead của monitor, tải popup/nhận tin/reply, thời gian chạy dài, máy trên 64 logical CPU/processor groups/affinity, Linux/macOS; không có tuyên bố cross-platform hoặc số đo hiệu năng UI mới.
- Không chạy/build lại Rust, không deploy hoặc restart app. Các kết quả Rust cũ trong README/SPEC giữ nguyên và không được cộng với 6 check của script.
