# Dynamic Island — Windows 10 | Hướng dẫn phát triển và sử dụng

Overlay Rust native, độc lập với SplitPair. Mở EXE hoặc shortcut **Dynamic Island** nếu đã tạo. Không WebView2/Electron, không cần mạng. Tùy chọn tự chạy khi đăng nhập bằng shortcut Startup của Windows.

Icon Desktop và khay hệ thống dùng chung `assets/dynamic-island-light.ico`. EXE standalone có icon nhúng; nếu dùng shortcut custom thì cả shortcut và tray có thể đọc file ICO này.

## Compact và Live Activities

- Khi phát media: ảnh bìa nhỏ bo góc, tiêu đề dài cuộn ngang mượt (42 px logic/giây, tối đa khoảng 60 FPS khi cần) (đứng yên khi vừa vùng), tiến độ, 5 thanh equalizer trang trí ở 8 FPS (không phân tích âm thanh thực), dừng khi không phát, đang Pomodoro, bị ẩn hoặc fullscreen.
- Khi rảnh: đồng hồ 24h và biểu tượng pin, cập nhật đúng phút; không chạy frame liên tục.
- Pomodoro chạy: đồng hồ đếm ngược và thanh tiến độ.
- Giao diện expanded dùng gradient nhẹ theo accent album, cover hiển thị 64 px với ảnh nguồn tối đa 256×256 px, hover cho điều khiển và hiệu ứng đổi nội dung 320 ms; animation co giãn quintic.
- Popup riêng cho âm lượng/mute, cắm sạc, USB vào/rút, chuyển thiết bị âm thanh mặc định. USB dùng RegisterDeviceNotification + WM_DEVICECHANGE; thiết bị đầu ra dùng IMMNotificationClient. Tai nghe chỉ báo khi Windows chuyển đầu ra; jack analog không tạo endpoint mới có thể không phát sự kiện.
- Không đọc tên tệp USB, không ghi âm, không dùng polling thiết bị, không thêm dependency ngoài Windows API hiện có.

- Kéo thả bằng chuột trái trên pill hoặc vùng trống trong panel (không kéo từ nút/slider); vị trí được lưu khi thả. Tray → **Reset position** trả về vị trí cấu hình ban đầu.

## Năm panel

Thanh tab chỉ dùng icon: nốt nhạc (Media), đồng hồ bấm giờ (Pomodoro), biểu đồ (System), lưới (Apps), lịch có dấu tick (Today). Tab đang chọn có nền sáng và gạch accent. Đổi tab: fade nhẹ kết hợp trượt ngang 20 px theo hướng, 240 ms, timer 16 ms chỉ trong chuyển cảnh; nền và thanh icon đứng yên. Nút trong nội dung chỉ nhận tương tác sau khi hiệu ứng kết thúc; thanh tab luôn hoạt động.

**Media**
- Tên bài/video, nghệ sĩ, ảnh bìa crop chính giữa 1:1, giải mã tối đa 256×256 px (không upscale nguồn), nội suy chất lượng cao, icon Prev / Play–Pause / Next.
- Click hoặc kéo thanh tiến trình để tua khi Windows media session hỗ trợ. Nếu không hỗ trợ, chỉ hiển thị tiến trình.
- Màu accent tự lấy từ ảnh bìa; ảnh xám/không có ảnh dùng màu cấu hình.
- Tự mở rộng khi bắt đầu phát hoặc chuyển sang media có tiêu đề mới; tự thu lại sau khoảng 3,2 giây. Pause/Play hoặc tua cùng nội dung không mở lại. Tray → **Auto-expand new media** bật/tắt ngay và lưu `auto_expand_media=true/false` trong config.ini. Phụ thuộc tiêu đề và ứng dụng nguồn do Windows media session công bố.

**Pomodoro**
- Pomodoro có panel riêng với countdown lớn và điều khiển thời lượng độc lập. Âm lượng chuyển sang Media → biểu tượng loa ở góc phải, có slider, mute/unmute và HUD khi Windows đổi master volume.
- Pomodoro Focus 25 phút / Break 5 phút, Start/Pause/Reset, tự chuyển giai đoạn khi hết giờ và chờ Start. Nút −/+ thay đổi từng phút (Ctrl + click: 5 phút), Focus 1–120 phút, Break 1–60 phút. Pause trước khi chỉnh; đổi thời lượng giai đoạn hiện tại đặt lại đồng hồ giai đoạn đó, đổi giai đoạn khác giữ nguyên đồng hồ. Tự lưu config.ini, không restart.

**System**
- CPU toàn hệ thống tính từ chênh lệch GetSystemTimes, lịch sử tối đa 24 mẫu.
- RAM vật lý đã dùng/tổng, ổ hệ thống C: và ổ chứa EXE (E:), dung lượng trống và phần trăm đang dùng.
- Chỉ lấy mẫu 1 giây khi panel System đang mở và hiện; cập nhật ổ đĩa mỗi 5 giây trong panel. Khi thu nhỏ, ẩn hoặc chuyển tab, dừng timer. CPU hiện -- cho đến mẫu thứ hai.

**Apps**
- 4 vị trí mặc định: Chrome, VS Code, Explorer và SplitPair (tùy chọn; tự nhập đường dẫn trong launcher.ini).
- Click để chạy chương trình; SplitPair đang chạy thì báo ready, không mở instance thứ hai. Sau đó dùng hotkey Ctrl+Alt+T của SplitPair. Không sửa project SplitPair và không tự gửi phím.
- Edit trong Apps hoặc tray → Edit launcher shortcuts, sửa launcher.ini rồi restart. Hỗ trợ tối đa 4 dòng dạng tên=đường dẫn tuyệt đối tới .exe hoặc .lnk, không thêm tham số.
- Chỉ chạy khi bạn click; không tự mở ứng dụng.

**Today (v0.6)**
- Nút + Add mở form native bo góc, nền tối đồng nhất với Island: ô tên công việc, lịch tháng chọn ngày, nút Today/Tomorrow và bộ chọn All day/Set time. Nhập giờ HH:mm trực tiếp, dùng −/+ 15 phút hoặc các mốc 09:00/12:00/18:00. All day không có nhắc theo giờ. Ngày mặc định theo ngày đang xem trong agenda. Enter lưu, Esc đóng. Click tên để sửa; click ô vuông để đánh dấu xong/chưa xong. Việc đã hoàn thành có nút thùng rác xóa trực tiếp, Undo xuất hiện 10 giây. Mũi tên sang trang xem 3 việc tiếp theo.
- Việc chưa làm hôm nay hoặc quá hạn được đếm trong tab Today và badge compact khi rảnh. Lịch ngày mai cũng có thể thêm và quản lý. Tự lưu file cục bộ `%LOCALAPPDATA%\DynamicIsland\todo.tsv`.
- Nhắc việc một lần trong ngày khi Island chạy và có việc cần làm; báo việc có giờ khi tới hạn, kể cả sau khi máy ngủ (lần kiểm tra kế tiếp). Bấm popup để mở Today. Không bật lại Island nếu Hide/fullscreen và không nhắc khi chương trình đã thoát.
- Nút Calendar thử đọc kho lịch Windows qua AppointmentManager AllCalendarsReadOnly, không sửa/xóa lịch và không đọc nội dung mô tả, người tham dự hay vị trí. Windows có thể chặn quyền/phiên đăng nhập; trạng thái unavailable là chưa đọc được, không phải không có lịch. Refresh để thử lại. Nếu thành công, chỉ đọc sự kiện hôm nay, làm mới mỗi 15 phút và khi qua ngày; marker calendar.enabled bật đọc lại khi mở Island. Tray → Disconnect Windows Calendar ngừng tự kết nối; mở Today → Sync để kết nối lại. Today là agenda ngày gộp task và sự kiện lịch theo giờ; mũi tên đổi ngày, Today quay về hôm nay, Sync tải lại ngày đang xem, cuộn chuột hoặc mũi tên dưới để xem các dòng tiếp theo. Khi đọc được lịch, Island báo tổng số sự kiện một lần mỗi ngày và báo khi sự kiện bắt đầu.
- Không có đồng bộ đám mây, không dùng tài khoản hay đăng nhập riêng. Nếu lịch taskbar không mở quyền thì Today/to-do vẫn hoạt động offline.

## Hành vi chung

Hover mở rộng, rời chuột thu nhỏ. Click vùng trống ghim/bỏ ghim. Cảnh báo pin/sạc, media, volume và Pomodoro tự thu sau khoảng 3,2 giây nếu không ghim. Fullscreen trên màn hình chính tự ẩn sau 200 ms xác nhận; bỏ qua Desktop/WorkerW, taskbar, Task View và cửa sổ ẩn. Tự khôi phục lớp trên cùng khi về Desktop, nhưng không tự hiện nếu đã chọn Hide; tray Hide/Show/Exit.
Core Audio tự kết nối lại thiết bị phát mặc định khi Windows báo thay đổi. Tính năng media phụ thuộc các quyền điều khiển mà ứng dụng cung cấp.

## Cấu hình

Tray → Edit config hoặc mở `%LOCALAPPDATA%\DynamicIsland\config.ini`.

```ini
size_percent=100
position=top-center
offset_y=6
animation_ms=230
accent=#4ED5AC
album_accent=true
focus_minutes=25
break_minutes=5
hide_fullscreen=true
```

Đặt album_accent=false nếu muốn luôn dùng màu cố định. size 70–130%, position top-left/top-center/top-right, offset 0–100, animation 100–600 ms, focus 1–120 phút, break 1–60 phút. Lưu rồi Exit và mở lại.

Quick Launcher: `%LOCALAPPDATA%\DynamicIsland\launcher.ini`.

## Build và test

```powershell
cd dynamic-island-rust
cargo fmt --all
cargo test --offline
cargo run --offline -- --check
cargo run --offline -- --check-media
cargo run --offline -- --check-calendar
cargo run --offline -- --preview
cargo build --release --offline
.\target\release\dynamic-island.exe
```

`--check` kiểm tra native overlay/animation, monitor, tray, pin và Core Audio. `--check-media` đọc khả năng media, không điều khiển playback. `--preview` tạo ảnh demo trong images/ của media (ảnh bìa minh họa), đồng hồ/pin, Focus, volume, USB, Tools, System, Apps tại thư mục project.

## Test thực tế

1. Phát YouTube/Spotify và thử thanh tua, icon media, màu ảnh bìa.
2. Mở System, đợi 1 giây để CPU có giá trị và lịch sử; chuyển qua Media hoặc thu nhỏ, timer dừng.
3. Apps: thử mở Chrome, VS Code, Explorer, SplitPair. Không mở trùng SplitPair; Ctrl+Alt+T chia cửa sổ bằng công cụ đó.
4. Thử volume/Pomodoro, cắm/rút USB hoặc đổi thiết bị âm thanh mặc định, F11 fullscreen, click ngoài pill và kiểm tra focus. Bấm Win+D nhiều lần, click vùng trống Desktop và taskbar; Island phải luôn hiện khi không fullscreen, còn Hide thủ công vẫn giữ ẩn.
