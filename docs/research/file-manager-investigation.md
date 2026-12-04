# Báo cáo tìm hiểu: Quản lý file trong app & UI/UX DBox

> Ngày: 2026-12-04 · Người thực hiện: khảo sát mã nguồn `ui/`, `scripts/`, `docs/`.
> Kết quả dẫn tới: [uiux-upgrade-proposal.md](uiux-upgrade-proposal.md) (đề xuất + lộ trình) và
> mockup tương tác "Tệp — DBox Explorer".

## 1. Mục tiêu

Trả lời: hiện DBox cho người dùng truy cập file/thư mục (nhất là ổ C: ảo) **như thế nào**, vì sao
cần thay, và **có khả thi không** khi dựng một File Manager "native" dạng list file/folder chạy
**trong chính app** (app-in-app) thay cho việc bật winefile của Wine.

## 2. Phạm vi đã đọc

| Tệp | Để hiểu |
|---|---|
| `README.md`, `docs/architecture.md` | Mô hình tổng thể, hệ cửa sổ, cấu hình Wine |
| `ui/index.html`, `ui/src/main.js`, `ui/src/styles.css` | Toàn bộ giao diện webview, lối vào file hiện tại |
| `ui/src-tauri/src/main.rs` | Lệnh Tauri: `open_c_drive`, `list_apps`, `open_app`/`start_app`, `prefix_dir` |
| `ui/src-tauri/src/dock.rs` | Nhận nuôi cửa sổ Wine, `set_overlay`, z-order |
| `ui/src-tauri/src/importer.rs` | Icon desktop, `to_windows/from_windows`, compat, folder-drop |
| `ui/src-tauri/src/paths.rs` | Vị trí ổ C: ảo theo chế độ dev/release |
| `scripts/run-desktop.sh` | Cách một target được chạy qua Wine |

## 3. Phát hiện chính

### 3.1 Kiến trúc hai lớp
- **Webview HTML/JS** (`ui/src`): desktop, icon, taskbar, Start menu, hộp thoại — ta toàn quyền.
- **Cửa sổ Wine**: là **cửa sổ macOS thật**, do `dock.rs` nhận nuôi qua Accessibility API và kéo vào
  khung DBox. DBox **không vẽ được** nội dung bên trong (xem `docs/architecture.md` §Window
  management).

### 3.2 Cơ chế overlay — mấu chốt cho "app trong app"
Các lớp phủ HTML hiện tại (`#startmenu`, `#quit`, `#setup`, `#ctxmenu`) được gom trong mảng
`overlays` tại [main.js:379](../../ui/src/main.js); khi bất kỳ cái nào mở, `main.js` gọi
`set_overlay(true)` để `dock.rs` **không nâng cửa sổ Wine đè lên** ([dock.rs:165](../../ui/src-tauri/src/dock.rs)).
→ **Kết luận quan trọng:** một "cửa sổ File Manager" bằng HTML hoàn toàn khả thi — chỉ cần là một
overlay nữa trong cùng cơ chế này.

### 3.3 Hiện trạng truy cập file — 3 đường, không nhất quán

| Lối vào | Code | Hành vi | Vấn đề |
|---|---|---|---|
| Desktop "My Computer" | [main.js:329](../../ui/src/main.js) → builtin `winefile` [main.rs:275](../../ui/src-tauri/src/main.rs) | Chạy **winefile** (cửa sổ Wine) | Giao diện Win 3.1, không tiếng Việt, lạc tông |
| Desktop "Ổ C:" | [main.js:331](../../ui/src/main.js) → `open_c_drive` [main.rs:967](../../ui/src-tauri/src/main.rs) | `open <drive_c>` mở **Finder** | Lộ hệ thống file Mac, phá ảo giác "trong app" |
| Thả thư mục vào DBox | [importer.rs:328](../../ui/src-tauri/src/importer.rs) | Tạo launch `winefile <winpath>` | Lại bật winefile |
| Start menu "File Manager" | [main.rs:275](../../ui/src-tauri/src/main.rs) | winefile | — |

`run-desktop.sh` mặc định cũng là `winefile` khi không có target.

### 3.4 Mô hình ổ C: ảo
- Đường dẫn: `prefix_dir().join("drive_c")`; `prefix_dir` ([main.rs:198](../../ui/src-tauri/src/main.rs))
  tự chọn `prefix-cx` hay `prefix` theo bộ chạy (CrossOver/Staging). `paths.rs` quyết định nằm ở
  repo (dev) hay `~/Library/Application Support/DBox/runtime` (release).
- **Cô lập**: Wine bỏ ổ `Z:` (không map đĩa Mac). Các thư mục người dùng (Desktop, Documents,
  Downloads, Music, Pictures, Videos) là **thư mục thật** trong `drive_c/users/<user>/`, DBox tự tạo
  nếu thiếu ([main.rs:708](../../ui/src-tauri/src/main.rs)). → File Manager chỉ cần quét trong
  `drive_c` là đủ, và **không được** ra ngoài vùng này.

### 3.5 Cách mở/chạy một mục
- `open_app` → `start_app` ([main.rs:553](../../ui/src-tauri/src/main.rs)) chạy
  `scripts/run-desktop.sh <target>` qua Wine, **tự thêm compat rule** (tắt GPU cho app CEF, dùng VC++
  runtime đi kèm) qua `importer::compat_args`.
- `.lnk` phân giải bằng `lnk.rs`; `importer::{to_windows, from_windows}` đổi qua lại đường dẫn
  Unix ↔ Windows. → File Manager **tái dùng được toàn bộ** số này: mở .exe/.lnk chỉ là gọi lại
  `open_app`.

### 3.6 Icon & theming
- Icon pha trộn: SVG tự vẽ (`SVG.computer/folder/bin`) + emoji (`EMOJI`) trong `main.js`.
- Màu hardcode rải rác trong `styles.css` (chưa có CSS variables) → khó đổi tông/nền tối về sau.

## 4. Ràng buộc & cơ hội

**Cơ hội**
- Overlay + `set_overlay` đã sẵn → cửa sổ HTML sống chung cửa sổ Wine không xung đột.
- `list_apps`/`importer::desktop_items` đã quét thư mục và đoán icon → có mẫu để viết `list_dir`.
- `open_app` + compat + `lnk.rs` tái dùng trọn vẹn cho hành vi "mở file".

**Ràng buộc / rủi ro**
- Phải **canonicalize và chặn ra ngoài `drive_c`** (theo khuôn mẫu kiểm đường dẫn của `open_log`).
- Thư mục lớn (`Windows/System32`) cần phân trang / virtualized để không khựng.
- Giữ "Mở trong Finder" (`open_c_drive`) làm đường lui cho ca ngoại lệ.
- `prefix_dir()` đổi theo backend → không hardcode đường dẫn ổ C:.

## 5. Kết luận

Dựng File Manager "native" trong app là **khả thi và rủi ro thấp**: tận dụng đúng cơ chế overlay có
sẵn, và tái dùng gần như toàn bộ logic mở/chạy file. Việc chính là viết lệnh Rust `list_dir` (đọc
thư mục trong `drive_c`) + một cửa sổ overlay HTML, rồi gộp 3 lối vào rời rạc hiện nay về một chỗ,
bỏ winefile/Finder khỏi luồng duyệt file thông thường.

Thiết kế chi tiết, lệnh Rust cần thêm và lộ trình P1–P3: xem
[uiux-upgrade-proposal.md](uiux-upgrade-proposal.md).
