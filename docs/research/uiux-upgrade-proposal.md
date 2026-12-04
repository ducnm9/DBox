# Đề xuất nâng cấp UI/UX — trọng tâm: File Manager trong app

> Ngày: 2026-12-04 · Phạm vi: `ui/` (webview + Rust). Mockup tương tác: xem mục 8.

## 1. Hiện trạng

DBox vẽ một "desktop Windows trong khung Mac". Cần phân biệt hai lớp:

- **Lớp webview (HTML/JS, `ui/src`)** — desktop, icon, taskbar, Start menu, các hộp thoại. Đây là
  thứ ta toàn quyền thiết kế.
- **Cửa sổ Wine** — là **cửa sổ macOS thật**, do `dock.rs` "nhận nuôi" (Accessibility API) và kéo
  vào trong khung. DBox không vẽ được nội dung bên trong chúng.

Các overlay HTML (Start menu, hộp thoại thoát, bảng thiết lập, menu chuột phải) báo cho `dock.rs`
qua `set_overlay(true)` để cửa sổ Wine **không nổi đè lên** khi đang mở — xem `main.js` (danh sách
`overlays`) và `dock.rs:165`. **Đây chính là cơ chế để một "cửa sổ app trong app" bằng HTML sống
chung với cửa sổ Wine.**

### Việc truy cập file hiện nay — 3 đường, không nhất quán

| Lối vào | Hành vi hiện tại | Vấn đề |
|---|---|---|
| Desktop **"My Computer"** | Chạy `winefile` (File Manager của Wine) | Giao diện Win 3.1, lạc tông, chữ nhỏ, không tiếng Việt |
| Desktop **"Ổ C:"** | `open_c_drive` → mở **Finder** của macOS | Phá vỡ ảo giác "trong app"; lộ cả hệ thống file Mac |
| **Thả thư mục** vào DBox | `importer.rs:328` tạo launch `winefile <path>` | Lại bật winefile |
| Start menu **"File Manager"** | `winefile` | — |

Hệ quả: người dùng không có cách **native, nhất quán** để xem/đi lại trong ổ C: ảo ngay trong
DBox. Mỗi đường lại cho một trải nghiệm khác nhau, và hai trong số đó (winefile, Finder) đều không
thuộc "thế giới DBox".

## 2. Vấn đề UX tổng thể (ngoài file)

1. **Không có hệ cửa sổ HTML trong app.** Mọi "app nội bộ" (sẽ cần: File Manager, Cài đặt, Control
   Panel rút gọn) hiện phải mượn cửa sổ Wine hoặc Finder. Cần một khung cửa sổ HTML dùng lại được.
2. **Icon pha trộn** — vừa SVG tự vẽ (`SVG.computer/folder/bin`) vừa emoji (`EMOJI`). Thiếu một bộ
   icon thống nhất.
3. **Không có design token.** Màu (`#2563eb`, `#1a2740`, các `rgba(...)`) rải rác trong
   `styles.css`; đổi tông/nền tối sau này sẽ khó. Nên gom về `:root` CSS variables.
4. **Trạng thái rỗng / phản hồi** còn mỏng: Recycle Bin chỉ toast "trống"; nhiều thao tác thiếu
   trạng thái chọn, menu chuột phải cho file.
5. **Khám phá chức năng**: các builtin (regedit, taskmgr, control…) nằm lẫn trong desktop + Start,
   không phân nhóm "App của tôi" vs "Công cụ Windows".

## 3. Đề xuất, theo thứ tự ưu tiên

- **A. File Manager trong app** *(trọng tâm yêu cầu — mục 4, 5)*. Thay cả 3 đường ở mục 1 bằng một
  trình duyệt file HTML, dạng list/grid như Explorer, cuộn trong khung DBox.
- **B. Khung cửa sổ HTML dùng lại được** *(mục 5.3)*. File Manager là "khách hàng" đầu tiên; sau này
  Cài đặt/Control Panel dùng lại.
- **C. Design system nhẹ** — token màu/space/radius ở `:root`, một bộ icon SVG thống nhất (gồm icon
  theo loại file). Làm dần, không chặn A.
- **D. Đánh bóng**: menu chuột phải cho file/desktop, trạng thái rỗng, Recycle Bin thật (thùng rác
  trong ổ C: ảo), phân nhóm Start menu.

## 4. File Manager — thiết kế

Mục tiêu: cảm giác **Windows Explorer hiện đại**, tiếng Việt, mở **tức thì** (không khởi động Wine),
và **chỉ thấy ổ C: ảo** — không bao giờ lộ file Mac.

### Bố cục (xem mockup)
- **Thanh công cụ**: Lùi / Tiến / Lên · **breadcrumb** (Máy tính › Ổ C: › …) · ô **Tìm** trong thư
  mục · chuyển **List ↔ Grid**.
- **Sidebar**: *Truy cập nhanh* (Desktop, Tải xuống, Tài liệu, Hình ảnh — trỏ vào
  `users/<user>/…`) và *Máy tính này* (Ổ C: kèm thanh dung lượng).
- **Vùng chính**: cột **Tên · Ngày sửa · Loại · Kích thước**, bấm tiêu đề để **sắp xếp**; hoặc lưới
  icon lớn. Thư mục xếp trước tệp.
- **Status bar**: số mục / thông tin mục đang chọn + dung lượng ổ C:.

### Hành vi
- **Thư mục** → đi vào (breadcrumb/Up/Back-Forward điều hướng).
- **Tệp `.exe`** → `open_app(target=<unix path>)` — tự áp **compat rule** (CEF, VC++ runtime) sẵn có
  trong `start_app`/`importer::compat_args`.
- **`.lnk`** → phân giải bằng `lnk.rs` rồi `open_app` (đúng như desktop icon đang làm).
- **`.zip`** → giải nén tại chỗ (dùng lại logic importer).
- **Loại khác** → `wine start "<winpath>"` (mở bằng app Windows đã liên kết) — có đường lui.
- **Đường lui**: menu chuột phải "Mở trong Finder" (giữ `open_c_drive` cho mục này), "Sao chép
  đường dẫn", "Thuộc tính".

### Hiển thị thư mục hệ thống
`Windows`, `ProgramData`, `Program Files` hiện bình thường nhưng **làm mờ nhẹ**; thêm công tắc "Hiện
mục ẩn/hệ thống" (mặc định tắt) để người mới không bị ngợp — giống Explorer.

### An toàn (bắt buộc)
- Mọi lệnh **canonicalize** đường dẫn và **từ chối nếu ra ngoài `drive_c`** — theo đúng khuôn mẫu
  `open_log` ở `main.rs` (đã kiểm `canonicalize` nằm trong thư mục cho phép).
- Giai đoạn đọc không ghi gì. Thao tác ghi (P2) chỉ trong `drive_c`.

## 5. Triển khai

### 5.1 Lệnh Rust mới (`main.rs`, dùng `prefix_dir()`)
```
list_dir(win_path: Option<String>) -> Vec<DirEntry>   // None = gốc ổ C:
   DirEntry { name, win_path, is_dir, size, mtime, ext, kind }   // kind: exe|lnk|zip|img|dll|folder|file
open_path(win_path)                                   // dispatch: exe/lnk→open_app, zip→extract, khác→wine start
reveal_in_finder(win_path)                            // đường lui (bọc open_c_drive)
// P2: make_dir, rename, trash (vào drive_c Recycle Bin), copy, move
```
Tái sử dụng: `prefix_dir()`, `importer::{to_windows, from_windows, compat_args, looks_like_installer}`,
`lnk.rs`, `start_app`. Đăng ký vào `invoke_handler` cạnh `open_c_drive`.

### 5.2 Frontend (`ui/src`)
- Thêm phần tử `#filemanager` (overlay) trong `index.html`; **thêm vào mảng `overlays`** trong
  `main.js` để tự `set_overlay` khi mở (cửa sổ Wine không đè lên — đúng cơ chế Start menu dùng).
- Component điều hướng (breadcrumb/back/forward/sort/search/list-grid) — logic như trong mockup,
  chỉ thay dữ liệu giả bằng `invoke("list_dir", …)`.
- Nối lại các lối vào: desktop **"My Computer"** và **"Ổ C:"** mở File Manager; Start **"File
  Manager"** mở File Manager; `importer.rs:328` đổi folder-drop sang **mở File Manager tại thư mục
  đó** thay vì winefile.
- Giữ `winefile` như mục "nâng cao" (ẩn hoặc trong menu công cụ), không xoá hẳn.

### 5.3 Khung cửa sổ HTML (nền cho B)
Tối thiểu: khung có **title bar + kéo di chuyển trong frame + resize + nút đóng**, luôn báo overlay
khi mở. File Manager là phiên bản đầu; về sau Cài đặt/Control Panel tái sử dụng khung này.

## 6. Lộ trình

| Giai đoạn | Nội dung | Kết quả |
|---|---|---|
| **P1 — MVP (đọc)** | `list_dir` + `open_path`, cửa sổ overlay, nối 3 lối vào | Duyệt & mở file ngay trong DBox; bỏ winefile/Finder cho việc duyệt |
| **P2 — thao tác file** | Tạo thư mục, đổi tên, xoá vào thùng rác, kéo-thả nội bộ, thả từ Mac vào thư mục đang mở | Quản lý file đầy đủ, Recycle Bin thật |
| **P3 — hoàn thiện** | Resize/nhiều cửa sổ/tab, thumbnail ảnh, design token + icon thống nhất, phân nhóm Start | Đồng bộ toàn app |

## 7. Rủi ro & cân nhắc
- **Thư mục lớn** (`System32`): phân trang / virtualized list để không khựng.
- **Đường lui Finder**: luôn giữ "Mở trong Finder" cho ca ngoại lệ.
- **Z-order với game fullscreen**: overlay theo đúng quy tắc hiện có; game toàn màn hình vẫn được
  `dock.rs` để yên.
- **Phạm vi file**: tuyệt đối không cho thao tác ra ngoài `drive_c`.
- **i18n**: toàn bộ nhãn tiếng Việt, khớp giọng app.
- **Prefix theo backend**: `prefix_dir()` đã tự trỏ `prefix-cx`/`prefix` theo bộ chạy — File Manager
  bám theo, không hardcode.

## 8. Mockup tương tác
Nguyên mẫu bấm được (điều hướng, breadcrumb, list/grid, tìm, sắp xếp, mở .exe → toast "mở qua
Wine"), dựng đúng cấu trúc `drive_c` thật và đặt trong bối cảnh desktop + taskbar DBox:
**artifact "Tệp — DBox Explorer"** (link ở thẻ trong phiên chat).
