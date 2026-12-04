# Đánh giá DBox: DirectX và tính năng/giao diện (4/12/2026)

> **Cập nhật:** D3D11 đã chạy được với bộ chạy Wine build từ mã nguồn CrossOver + DXMT
> (xem [wine-crossover.md](wine-crossover.md)). Ổ Z: đã được gỡ; thả file .exe vào DBox đã có.

Máy thử: Apple M1 Max, macOS 27.2.1, Wine Staging 11.21 (bản Gcenx, x86_64 qua Rosetta 2).
Chương trình thử: `tests/dx/dxtest.c` (tự viết, xem `tests/dx/build.sh`, `tests/dx/run-matrix.sh`).
Nó vẽ nhiều tam giác xoay, đo fps mỗi giây, tự thoát. Số fps là để so sánh tương đối giữa các
cấu hình, không phải để dự đoán fps của một game cụ thể.

## 1. DirectX

### Kết quả (Wine dựng D3D qua OpenGL, mặc định)

| Chương trình | API | Chế độ | Kết quả |
|---|---|---|---|
| 64-bit, 5000 tam giác | D3D9 | cửa sổ | 948 fps |
| 64-bit, 5000 tam giác | D3D9 | toàn màn hình độc quyền | 817 fps |
| 64-bit, 5000 tam giác | D3D9 | toàn màn hình không viền | 703 fps |
| 64-bit, 2000 tam giác | D3D9 | cửa sổ | 1108 fps |
| 32-bit SSE2, 2000 tam giác | D3D9 | cửa sổ | 302 fps |
| 32-bit x87 (mặc định), 2000 tam giác | D3D9 | cửa sổ | 134 fps |
| 32-bit, 5000 tam giác | D3D9 | cửa sổ | 55 fps khi chạy được; 4 lần thử: crash, đạt, treo, treo |
| 32-bit, 20000 tam giác | D3D9 | cửa sổ | luôn treo |
| 64-bit | D3D11 | mọi chế độ | **không chạy**: chỉ có feature level 9_3, shader 4.0 không tạo được, treo |

Đường Vulkan của Wine (`WINE_D3D_CONFIG=renderer=vulkan`, qua MoltenVK) còn kém hơn:
D3D9 64-bit chỉ 117 fps, D3D9 32-bit treo cả 4 lần, D3D11 vẫn chỉ 9_3 và treo.

### Kết luận

1. **D3D9 64-bit chạy tốt**, cả cửa sổ lẫn toàn màn hình.
2. **Chương trình 32-bit chậm và không ổn định.** Đây là vấn đề lớn nhất cho game cũ (phần lớn
   game online Việt và Pikachu là 32-bit).
   - Chậm hơn 64-bit khoảng 3,7 lần ngay cả khi dùng SSE2: mỗi lời gọi DirectX phải đi qua lớp
     chuyển 32 sang 64-bit (WoW64) của Wine.
   - Lệnh số thực x87 (mặc định của trình biên dịch 32-bit cũ) chậm thêm hơn 2 lần: Rosetta 2
     giả lập x87 chậm.
   - Crash/treo ngẫu nhiên khi dữ liệu vẽ lớn. Đã kiểm chứng: lỗi xảy ra cả khi DBox tắt, nên do
     Wine, không phải DBox. Giả thuyết (chưa kiểm chứng): bộ nhớ đồ hoạ OpenGL nằm ngoài vùng
     4 GB mà mã 32-bit dùng được.
3. **D3D11 không chạy được với Wine thuần trên Mac.** macOS chỉ có OpenGL 4.1, nên Wine chỉ cho
   feature level 9_3; game D3D11 cần 10_0/11_0 trở lên. Muốn D3D11 phải có lớp D3D11 sang Metal.
4. **Game thấy GPU là "NVIDIA GeForce 6800"** (card đời 2004): Wine không nhận ra hãng "Apple"
   trong OpenGL nên báo tên giả. Game kiểm tra GPU tối thiểu có thể từ chối chạy. Đường Vulkan
   báo đúng "Apple M1 Max".

### Lựa chọn cho D3D11

| Lựa chọn | Giấy phép | Trạng thái |
|---|---|---|
| DXMT (D3D11 sang Metal, [3Shain/dxmt](https://github.com/3Shain/dxmt)) | MIT đến v0.80, LGPL sau đó: bán kèm được | Đã thử v0.80: **không chạy với Wine Staging 11.21** ("Wine has no exported symbols needed by DXMT"). Cần Wine build từ mã nguồn CrossOver 24+ (xuất các hàm `macdrv_view_create_metal_view`, `get_win_data`...). |
| DXVK-macOS (D3D10/11 sang Vulkan sang Metal, [Gcenx/DXVK-macOS](https://github.com/Gcenx/DXVK-macOS)) | zlib: bán kèm được | Chưa thử. Bản cũ (dựa trên DXVK 1.10). |
| D3DMetal (Apple GPTK) | Chỉ phi thương mại | Không bán kèm được. Chỉ dùng để thử nội bộ. |

Gcenx không còn phát hành bản Wine CrossOver. Muốn có DXMT phải **tự build Wine từ mã nguồn
CrossOver** (CodeWeavers công bố theo LGPL). Đây là việc lớn tiếp theo nếu muốn chơi game D3D11.

## 2. Tính năng và giao diện

### Đã sửa trong lần đánh giá này

| Lỗi | Nguyên nhân | Sửa |
|---|---|---|
| App mở bằng đường dẫn Unix (mọi app đã cài, game) **không được đưa vào khung** | `dock.rs` chỉ nhận tiến trình có tên dạng `C:\...`; macOS báo tên là đường dẫn Unix | Nhận mọi tên kết thúc bằng `.exe` |
| Cửa sổ không viền (Firefox; launcher Garena/VTC và nhiều game cùng loại) **không được đưa vào khung** | Chúng có vai trò `AXUnknown`, bị lọc như menu/tooltip | Nhận nếu là cửa sổ chính (`AXMain`), đủ lớn, nằm trên màn hình |
| Firefox, Notepad++ hiện như **đã cài** nhưng bấm vào mở File Manager | Có file cài trong `dl/` bị coi là đã cài | Chỉ coi là đã cài khi có `.exe` trong ổ C: |
| Command Prompt **không mở cửa sổ** | `cmd` chạy ngầm, đầu ra vào file log | Dùng `wineconsole` |

### Còn tồn tại, theo mức độ ưu tiên

**Cao**
1. **Ổ Z: trỏ tới `/`**: mọi chương trình Windows đọc/ghi được toàn bộ ổ cứng Mac, và "My Computer"
   (Wine File Manager) mở thẳng vào thư mục Mac. Rủi ro bảo mật và gây rối. Nên bỏ Z:, chỉ chia sẻ
   thư mục người dùng chọn (vd Downloads).
2. **Cài app làm đứng cả DBox.** Lệnh `provision` chạy đồng bộ trên luồng chính: trong lúc cài
   (Firefox mất cả phút) giao diện đứng và cửa sổ Windows không được nâng lên. Cần chạy nền và báo
   tiến độ.
3. **Cửa sổ không viền lớn hơn khung bị tràn ra ngoài** (Firefox 1288x979 trong khung 1280x724):
   Wine không cho đổi cỡ loại cửa sổ này qua Accessibility.
4. **Không có cách cài/chạy file `.exe` của người dùng**: không kéo thả, không hộp chọn file. Đây là
   luồng chính của OCua ("thả file cài đặt lên màn hình... bấm đúp").

**Trung bình**
5. "My Computer" mở Wine File Manager kiểu Windows 3.1, khác hẳn phần còn lại. OCua tự vẽ File
   Explorer kiểu Windows 11.
6. Cài app xong không tạo shortcut trên desktop. Desktop chỉ hiện danh sách cố định.
7. "Ổ C:" mở Finder của Mac (ra ngoài DBox). "Recycle Bin" chỉ hiện thông báo "Thùng rác trống".
8. Không có menu chuột phải, không có ô tìm kiếm trong Start menu, không có nút thoát/tắt trong
   Start menu.
9. Taskbar: nút cửa sổ chỉ có chữ, không có icon app; tên dài như `C:\windows\system32\cmd.exe`.
10. Bấm vào desktop DBox thì khoảng 0,5 s sau quyền kích hoạt chuyển cho app Windows: menu bar
    thường ghi "Wine", Cmd+Q thuộc về app Windows. Thoát DBox phải dùng nút đỏ.

**Thấp (trau chuốt)**
11. Hình mờ bên phải là một khối tròn xám trông như lỗi hiển thị.
12. Icon là emoji (🦊 ⌨ 📝), không đồng bộ, kém chuyên nghiệp.
13. Mỗi app Windows có icon riêng trong Dock và Cmd+Tab.
14. `dock.rs` vẫn ghi log chẩn đoán ra `/tmp/dbox-dock.log`.

### Đã kiểm chứng hoạt động tốt

- Unikey 4.6: chạy, chữ tiếng Việt trong giao diện hiển thị đúng, cửa sổ cố định cỡ được căn giữa.
- Firefox: chạy (sau khi cài), cửa sổ được đưa vào khung sau bản sửa.
- Command Prompt (sau bản sửa), Notepad, File Manager, Minesweeper.
- Start menu mở/đóng, danh sách app, trạng thái "cài".
- Các tính năng cửa sổ đã kiểm thử hôm trước (13/13 phép thử: đặt chỗ, theo khung, giữ trong khung,
  taskbar, thu nhỏ/hiện lại, thoát có kiểm soát). Lưu ý: sau bản sửa cửa sổ không viền hôm nay
  chưa chạy lại bộ 13 phép thử vì máy đang được dùng (bộ thử giả lập chuột).
