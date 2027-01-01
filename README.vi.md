<div align="center">

# Dynamic Island Rust

[English](README.md) · **Tiếng Việt**

**Tiện ích desktop native, gọn nhẹ dành cho Windows 10.**

Điều khiển media · Pomodoro · Giám sát hệ thống · Lịch công việc · Bluetooth

[![Rust](https://img.shields.io/badge/Rust-native-orange?logo=rust)](https://www.rust-lang.org/)
[![Windows](https://img.shields.io/badge/Windows-10%20x64-0078D4?logo=windows)](https://www.microsoft.com/windows)
[![License: MIT](https://img.shields.io/badge/License-MIT-green.svg)](LICENSE)
[![Release](https://img.shields.io/github/v/release/VanChien11-02/dynamic-island-rust)](https://github.com/VanChien11-02/dynamic-island-rust/releases/latest)
[![CI](https://github.com/VanChien11-02/dynamic-island-rust/actions/workflows/ci.yml/badge.svg)](https://github.com/VanChien11-02/dynamic-island-rust/actions/workflows/ci.yml)

[Tải cho Windows](https://github.com/VanChien11-02/dynamic-island-rust/releases/latest) · [Tính năng](#tính-năng) · [Biên dịch từ mã nguồn](#biên-dịch-từ-mã-nguồn)

</div>

Dynamic Island Rust là một tiện ích nổi lấy cảm hứng từ Dynamic Island, được xây dựng từ đầu bằng Rust và API Win32. Khi không sử dụng, tiện ích thu gọn; khi rê chuột vào, giao diện mở rộng để tập hợp các công cụ hữu ích vào một vị trí trên màn hình mà không gây vướng víu hoặc cần trình duyệt nhúng nặng.

## Demo

![Video launch Dynamic Island trong 20 giây](images/demo.gif)

[Xem hoặc tải video MP4](images/demo.mp4).

Video launch minh họa bản phát hành v0.7.2. Ảnh giao diện bên dưới phản ánh nhánh phát triển hiện tại với gradient theo ảnh bìa, Pomodoro dạng mặt đồng hồ, bốn tab chính và tab Bluetooth theo ngữ cảnh; biên dịch từ mã nguồn để thử các thay đổi chưa phát hành. Video sử dụng media, công việc, sự kiện lịch và số liệu hệ thống minh họa; không chứa dữ liệu desktop cá nhân.

## Tính năng

| Tính năng | Mô tả |
| --- | --- |
| **Media** | Ảnh bìa vuông, nền gradient theo màu ảnh bìa ở cả chế độ thu gọn và mở rộng, tiêu đề thu gọn đứng yên với dấu ba chấm, chỉ cuộn tiêu đề dài khi mở Media, điều khiển phát nhạc, tua nếu phiên phát media trên Windows hỗ trợ và điều chỉnh âm lượng. |
| **Pomodoro** | Mặt đồng hồ tròn, vòng tiến trình thời gian còn lại, vạch chia, số phút:giây, màu riêng cho Focus/Break và nút phát/tạm dừng, đặt lại. Tùy chỉnh thời lượng, đếm ngược ở chế độ thu gọn và thông báo hoàn thành. |
| **Hệ thống** | Theo dõi CPU, RAM và dung lượng ổ đĩa; chỉ lấy mẫu khi tab này đang mở. |
| **Lịch hôm nay** | Xem lịch theo ngày, quản lý công việc cục bộ, đặt ngày và giờ nhắc tùy chọn, xóa trực tiếp công việc đã hoàn thành hoặc hoàn tác, tích hợp Windows Calendar ở chế độ chỉ đọc khi hệ thống hỗ trợ. |
| **Bluetooth** | Tab chỉ xuất hiện khi có thiết bị kết nối; hiển thị tên và phần trăm pin nếu Windows cung cấp. Có nút làm mới, tự cập nhật mỗi 30 giây chỉ khi tab đang mở. |
| **Trải nghiệm desktop** | Kéo thả để đổi vị trí, đặt lại vị trí, ghim giao diện mở rộng, tự ẩn khi ở chế độ toàn màn hình và dùng khay hệ thống để hiện/ẩn hoặc thoát. |

Ở chế độ thu gọn, tiện ích hiển thị media, bộ đếm Pomodoro hoặc đồng hồ. Khi bắt đầu phát hoặc chuyển sang nội dung media mới, Island tự mở rộng trong chốc lát; tạm dừng rồi phát tiếp cùng nội dung không làm mở rộng. Bật/tắt **Auto-expand new media** trong khay hệ thống; tùy chọn được lưu. Bốn tab chính dạng biểu tượng (và Bluetooth khi kết nối) có hiệu ứng trượt và mờ ngắn khi chuyển đổi; nút điều khiển được bảo vệ cho đến khi hiệu ứng kết thúc. Các thay đổi về nguồn điện, USB, kết nối/ngắt Bluetooth (kèm tên thiết bị nếu có), âm lượng và thiết bị âm thanh đầu ra mặc định có thể kích hoạt thông báo tạm thời.

## Ảnh giao diện

| Media | Pomodoro |
| :---: | :---: |
| ![Trình điều khiển media](images/preview-expanded.png) | ![Bộ đếm tập trung](images/preview-tools.png) |
| **Giám sát hệ thống** | **Lịch hôm nay** |
| ![Giám sát hệ thống](images/preview-system.png) | ![Lịch hôm nay](images/preview-today.png) |
| **Media thu gọn** | **Thêm công việc** |
| ![Media thu gọn](images/preview-compact.png) | ![Biểu mẫu thêm công việc](images/preview-task-form.png) |

| Bluetooth theo ngữ cảnh | Nền màu cam theo ảnh bìa |
| :---: | :---: |
| ![Bluetooth và mức pin thiết bị](images/preview-bluetooth.png) | ![Gradient màu cam khi mở Media](images/preview-expanded-warm.png) |
| **Gradient thu gọn** | **Pomodoro tạm dừng** |
| ![Gradient màu cam thu gọn](images/preview-compact-warm.png) | ![Đồng hồ tạm dừng và chỉnh thời lượng](images/preview-tools-edit.png) |

[Xem form công việc cả ngày](images/preview-task-form-all-day.png).

## Bắt đầu nhanh

1. Tải **dynamic-island.exe** tại [bản phát hành mới nhất](https://github.com/VanChien11-02/dynamic-island-rust/releases/latest).
2. Lưu tệp vào thư mục tùy chọn và chạy trực tiếp trên Windows 10 x64. Không cần cài đặt, Electron, WebView2 hoặc quyền quản trị viên.
3. Rê chuột để mở rộng. Nhấp vào vùng trống để ghim hoặc bỏ ghim, kéo thả để đổi vị trí và nhấp vào các biểu tượng điều hướng để chuyển tab.
4. Mở menu biểu tượng trong khay hệ thống để hiện/ẩn, đặt lại vị trí, chỉnh sửa cấu hình hoặc thoát.
5. Tùy chọn: thêm lối tắt đến tệp EXE vào thư mục Windows `shell:startup` để chạy sau khi đăng nhập. Tính năng này không được bật tự động trên các máy khác.

### Mở lần đầu và cảnh báo SmartScreen

Tệp EXE phát hành chưa được ký số. Windows có thể hiển thị **Windows protected your PC** với tệp mới tải chưa có uy tín; đây là cảnh báo SmartScreen, không tự nó chứng minh tệp là mã độc hay lỗi tương thích Windows 11. Tự khởi động là tùy chọn riêng, không liên quan đến cảnh báo.

Chỉ tải từ GitHub Releases chính thức. Trong thư mục chứa EXE, so sánh mã bên dưới với tệp `SHA256SUMS.txt` của cùng bản phát hành:

```powershell
Get-FileHash .\dynamic-island.exe -Algorithm SHA256
```

Quét tệp bằng Microsoft Defender. Chỉ khi mã khớp, kết quả quét sạch và bạn tin tưởng nguồn tải, chọn **More info → Run anyway** nếu Windows cho phép. Không tắt SmartScreen hay Defender. Xem [hướng dẫn SmartScreen của Microsoft](https://learn.microsoft.com/vi-vn/windows/apps/package-and-deploy/smartscreen-reputation). Bạn cũng có thể tự biên dịch từ mã nguồn.

Khi đổi phiên bản, hãy thoát Island đang chạy qua menu khay hệ thống, rồi mở EXE muốn thử; mở lần thứ hai thường chỉ hiện lại phiên bản đang chạy. Các bản dùng chung dữ liệu ở `%LOCALAPPDATA%\DynamicIsland`.

## Biên dịch từ mã nguồn

Yêu cầu: Windows, bộ công cụ Rust stable, Cargo và trình liên kết tương thích với Windows (MSVC Build Tools hoặc GNU/MinGW-w64). Tệp EXE phát hành được biên dịch cho `x86_64-pc-windows-gnu`; `windres` nhúng biểu tượng Explorer khi có sẵn.

```powershell
git clone https://github.com/VanChien11-02/dynamic-island-rust.git
cd dynamic-island-rust
cargo build --locked --release
.\target\release\dynamic-island.exe
```

Kiểm tra trong quá trình phát triển:

```powershell
cargo fmt --all -- --check
cargo test --locked
cargo run --locked -- --check
cargo run --locked -- --preview
```

Bài kiểm tra native sử dụng dữ liệu công việc và cấu hình kiểm thử riêng biệt; lệnh preview tạo các ví dụ minh họa trong thư mục `images/`.

## Kiến trúc

- **Win32 native:** cửa sổ layered, kết xuất alpha và bố cục nhận biết DPI.
- **Tiny-skia + fontdue:** giao diện vector tùy chỉnh và cơ chế dự phòng font liên kết của Windows, không dùng webview.
- **Windows APIs:** phiên phát media (GSMTC), Core Audio, thông báo pin/thiết bị (Bluetooth Classic và BLE), thuộc tính pin Bluetooth được Windows lưu, số liệu hệ thống và đọc sự kiện lịch.
- **Hướng sự kiện:** sử dụng vòng lặp thông điệp Windows; bộ hẹn giờ hiệu ứng và lấy mẫu chỉ chạy khi cần thiết.
- **Dữ liệu cục bộ:** công việc, cấu hình và vị trí lưu tại `%LOCALAPPDATA%\DynamicIsland`, không được Git theo dõi.

Đọc [hướng dẫn phát triển và sử dụng chi tiết (tiếng Việt)](docs/DEVELOPMENT.md) để tìm hiểu cấu hình, lối tắt, giới hạn và quy trình kiểm thử. Xem [CHANGELOG](docs/CHANGELOG.md) để theo dõi những thay đổi của các phiên bản.

## Hiệu năng

Nhánh phát triển hiện tại dùng timer 125 ms khi phát media thu gọn, kể cả tiêu đề dài; chỉ cuộn khi mở Media. Đây là thay đổi tần suất vẽ lại, chưa phải số đo CPU/RAM mới.

Đo trên **v0.7.1 (release)**, Windows 10 Pro (build 19045), Intel Core i5-6300U (2 nhân / 4 luồng), RAM 16 GiB.

| Trạng thái | Thời gian đo | RAM working set TB | Private bytes TB | CPU TB |
| --- | ---: | ---: | ---: | ---: |
| Ứng dụng thật, quan sát khi chạy | 20,37 giây | 39,27 MiB | 23,55 MiB | 0,134% |
| Giả lập thu gọn, rảnh | 15,23 giây | 29,13 MiB | 22,46 MiB | 0,000% |
| Giả lập Media mở rộng, cuộn tiêu đề dài | 15,20 giây | 29,66 MiB | 22,93 MiB | 9,457% |

CPU tính theo tổng 4 luồng xử lý; working set là bộ nhớ đang nằm trong RAM, còn private bytes là vùng nhớ riêng đã cấp phát cho tiến trình. Hai bài đo giả lập dùng renderer và timer thật trên cửa sổ ẩn, không gồm tích hợp hệ thống và phần dựng hình hiển thị của Windows. Mẫu ứng dụng thật là quan sát khi chạy, không khẳng định đó là trạng thái rảnh có kiểm soát. CPU 0,000% nghĩa là không đo được mức tăng CPU trong khoảng đó, không phải lúc nào cũng bằng 0. Cuộn tiêu đề dài với yêu cầu vẽ lại mỗi 16 ms tốn CPU hơn đáng kể.

Có thể chạy lại [script đo hiệu năng](scripts/measure-performance.ps1) và đọc [phương pháp đo, số liệu chi tiết](docs/PERFORMANCE.md). Kết quả phụ thuộc vào máy, DPI và tác vụ.

## Quyền riêng tư và giới hạn

- Đồng bộ Windows Calendar chỉ thực hiện khi người dùng chủ động bật và ở chế độ chỉ đọc. Tiện ích đọc tiêu đề, thời gian và trạng thái cả ngày của sự kiện khi hệ điều hành cho phép. Công việc cục bộ vẫn hoạt động ngoại tuyến và không sửa dữ liệu Windows Calendar.
- Khả năng tua phụ thuộc vào phiên phát media đang hoạt động trên Windows. Các thanh equalizer nhỏ chỉ để trang trí, không thu âm hoặc phân tích phổ âm thanh.
- Lời nhắc hoạt động khi tiện ích đang chạy. Thông báo thiết bị phụ thuộc vào các sự kiện Windows cung cấp. Pin Bluetooth lấy từ thuộc tính Windows/driver của thiết bị đang kết nối; không đọc được thì hiển thị `--%`, không ước lượng. Không quét Bluetooth chủ động hay cập nhật pin liên tục ở nền.
- Windows 10 x64 là nền tảng đã được kiểm thử. Các phiên bản Windows khác chưa được xác nhận tương thích.

## Giấy phép

Mã nguồn của dự án được phát hành theo giấy phép [MIT](LICENSE). Các thư viện phụ thuộc của bên thứ ba tuân theo giấy phép riêng tương ứng. Đây là dự án độc lập lấy cảm hứng từ Dynamic Island, không liên kết với Apple hay Microsoft.
