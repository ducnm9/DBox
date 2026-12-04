# Báo cáo tìm hiểu: Import kéo-thả (zip/exe) & tạo shortcut sau cài đặt

> Ngày: 2026-12-04 · Bổ sung cho [file-manager-investigation.md](file-manager-investigation.md) và
> [uiux-upgrade-proposal.md](uiux-upgrade-proposal.md).

## 1. Mục tiêu

Làm rõ **hai luồng** và đề xuất nâng cấp:
1. Kéo-thả file `.zip` / `.exe` (và `.msi`, thư mục) vào DBox để **cài/chạy**.
2. Sau khi cài, **shortcut ra desktop** hình thành thế nào.

## 2. Phạm vi đã đọc

`ui/src/main.js` (handleDrop, dropzone), `ui/src-tauri/src/importer.rs` (toàn bộ),
`ui/src-tauri/src/lnk.rs`, `ui/src-tauri/src/main.rs` (`import_drop`, `list_apps`,
`ensure_prefix_isolation`), `scripts/{create-prefix,provision-apps,run-desktop}.sh`.

## 3. Luồng import hiện tại (kéo-thả)

### 3.1 Trình tự
1. `getCurrentWebview().onDragDropEvent` hiện `#dropzone`; khi thả → `handleDrop(paths)`
   ([main.js:604](../../ui/src/main.js)).
2. `handleDrop` → toast "Đang chép…" → `invoke("import_drop", {paths})`
   ([main.js:612](../../ui/src/main.js)).
3. `import_drop` ([main.rs:662](../../ui/src-tauri/src/main.rs)) nhận tối đa **20** mục, gọi
   `importer::import` cho từng mục.
4. `importer::import` ([importer.rs:344](../../ui/src-tauri/src/importer.rs)) **chép vào `drive_c`**
   bằng `cp -c` (nhân bản APFS — tức thì, không tốn thêm dung lượng khi cùng ổ) rồi **phân loại** và
   trả `Imported { kind, dest, win_path, launch, message }`.
5. Về `main.js`: `await refresh()` (vẽ lại desktop → icon mới xuất hiện), rồi với mỗi kết quả có
   `launch`, gọi `open_app` ([main.js:619-626](../../ui/src/main.js)).

### 3.2 Bảng phân loại (`importer::import`)

| Đầu vào | Nơi chép đến | Hành vi | `loose` |
|---|---|---|---|
| **Thư mục** | `Desktop\<tên>` | Có trình cài bên trong → chạy; không thì chỉ thành **icon thư mục** (không tự mở) | installer: ✓ |
| **`.msi`** | `Downloads\DBox\` | `msiexec /i <winpath>` | ✓ |
| **`.exe` là trình cài** | `Downloads\DBox\` | Chạy trình cài | ✓ |
| **`.exe` app thường** | `Desktop\` | Thành **icon** + chạy luôn | ✗ |
| **`.zip`** | `Downloads\DBox\<tên>\` | `ditto -x -k` giải nén; rồi `launch_for_dir`: có trình cài→chạy, đúng 1 exe→chạy, nhiều exe→**mở winefile** | tuỳ |
| khác | — | `unsupported`: chỉ báo "chỉ nhận .exe/.msi/.zip/thư mục" | — |

### 3.3 Cơ chế phụ
- **Nhận diện trình cài** `looks_like_installer` ([importer.rs:246](../../ui/src-tauri/src/importer.rs)):
  theo tên (`setup/install/installer/caidat`) **hoặc magic bytes** trong 4 MB đầu —
  `NullsoftInst` (NSIS), `Inno Setup`, `InstallShield`, `7zS.sfx` (Firefox), `.wixburn`…
- **`loose`**: coi cửa sổ của **mọi** tiến trình Windows mới là của lần chạy này — vì trình cài
  (Inno/NSIS) hay mở cửa sổ ở tiến trình con khác tên.
- **`unique()`**: thả lại cùng file → `x (2).exe` (không ghi đè).
- **Giải nén** dùng `ditto` (zip); app catalog dùng `unzip`.

## 4. Tạo shortcut sau cài đặt — cơ chế thật

**DBox không tự tạo `.lnk`.** Chuỗi thực tế:

1. Trình cài Windows (chạy qua Wine) tự tạo `.lnk` trong prefix: `users/<user>/Desktop` và/hoặc
   `…/Start Menu/Programs` — đúng hành vi Windows.
2. `winemenubuilder.exe` **bị tắt** (`WINEDLLOVERRIDES` lúc chạy) → các `.lnk` đó **không** bị
   chuyển thành app Mac trong `~/Applications`; chúng **ở lại trong prefix**. (xem
   `docs/architecture.md` §Wine configuration.)
3. DBox **đọc** chúng để dựng icon desktop:
   - `desktop_items` ([importer.rs:453](../../ui/src-tauri/src/importer.rs)) quét
     `users/<user>/Desktop` + `users/Public/Desktop` lấy `.lnk`/`.exe`/thư mục.
   - `start_menu_items` ([importer.rs:420](../../ui/src-tauri/src/importer.rs)) quét Start Menu của
     ProgramData + AppData, **bỏ** mục `uninstall/readme/help/website/hướng dẫn…`.
   - Kết quả gộp vào `list_apps` ([main.rs:284](../../ui/src-tauri/src/main.rs)); `renderDesktop`
     vẽ icon ([main.js:333](../../ui/src/main.js)). Dedup theo **tên** (kèm chặn "my computer").
4. Khi trình cài thoát, event `app-run` trạng thái `exited` → `refresh()` → quét lại → **icon mới tự
   hiện** ([main.js:548](../../ui/src/main.js)).
5. **Mở `.lnk`**: `lnk_launch` ([importer.rs:408](../../ui/src-tauri/src/importer.rs)) đọc `.lnk`
   bằng `lnk.rs` (parser MS-SHLLINK), phân giải `.exe` thật qua `from_windows`, rồi chạy **thẳng
   `.exe`** (để theo dõi đúng tiến trình + thêm compat). Không đọc được thì `start <lnk>` (loose).
6. **App built-in**: `provision-apps.sh` tạo file **`.bat`** trên Desktop (khác đường với `.lnk`);
   nhưng `desktop_items` chỉ nhận `.lnk/.exe/thư mục` nên `.bat` **không** thành icon — icon built-in
   đến từ hằng `BUILTINS`.

## 5. Vấn đề & hạn chế

### Import
1. **Phản hồi mỏng**: chỉ toast; copy/giải nén lớn (FC Online ~45 GB, hay zip lớn) **không có thanh
   tiến độ, không huỷ được**. APFS clone tức thì nhưng **khác ổ đĩa** hoặc `ditto` thì lâu.
2. **Không xác nhận/ xem trước**: DBox tự quyết "cài/chạy/thêm desktop" và chạy ngay, người dùng
   không được chọn.
3. **Zip nhiều exe → winefile** (`launch_for_dir` → `open_folder`) — đúng lỗi "bật winefile" mà
   đề xuất File Manager muốn bỏ.
4. **Loại hỗ trợ hẹp**: `.7z`, `.rar`, `.iso`, `.cab` không nhận; `.bat/.cmd` không cảnh báo.
5. **Chỉ kéo-thả**: không có nút "Mở file…", không có "Cài từ Downloads".
6. **Giới hạn 20 mục** âm thầm; lỗi hiện bằng toast (thoáng qua, khó đọc lại).

### Shortcut
1. **Không quản lý được icon**: không đổi tên / xoá / ghim / sắp xếp từ UI DBox.
2. **Không dọn shortcut chết**: `.lnk` có đích đã bị xoá vẫn hiện trên desktop; bấm vào rơi về
   `start <lnk>` (loose) và thường lỗi. (Chỉ có dọn *tiến trình* mồ côi trong `orphan.rs`, và dọn
   *ổ đĩa ảo* trong `ensure_prefix_isolation` — không dọn `.lnk`.)
3. **Icon chung chung**: dùng `SVG`/emoji; **chưa trích icon thật** từ `.exe`/`.lnk`.
4. **Start Menu nhiễu**: lọc theo danh sách từ khoá cố định; dedup chỉ theo tên.
5. **Built-in dùng `.bat`**: lệch khỏi mô hình `.lnk`, `.bat` nằm trơ trên Desktop (bị bỏ qua khi
   quét).

## 6. Đề xuất

### 6.1 Import — hộp thoại "Nhập vào DBox"
Thay vì chạy ngay, hiện **một bước xác nhận** (overlay HTML, như hộp thoại thoát):
- Xem trước từng mục: tên, loại đã nhận ra (**Cài đặt / Chạy / Thêm vào desktop / Giải nén**), đích
  trong ổ C:, và dung lượng. Cho **đổi hành động** (vd ép "chỉ giải nén", "cài đặt").
- **Thanh tiến độ + Huỷ** cho chép/giải nén (phát event tiến độ từ Rust như `setup-progress`).
- Loại mới: `.7z/.rar/.iso` → giải nén nếu có 7-Zip trong ổ C: ảo; `.cab`; cảnh báo `.bat/.cmd`.
- Thêm lối vào: **"Mở file…"** (file picker) và **"Cài từ Downloads"** — không chỉ kéo-thả.
- Zip/thư mục nhiều exe → mở bằng **File Manager mới** (đề xuất trước), **không** winefile.

### 6.2 Shortcut — quản lý trên desktop
- **Dọn shortcut chết**: khi quét `desktop_items`, với `.lnk` phân giải được đích, **ẩn** (hoặc đánh
  dấu mờ) mục có đích không tồn tại; thêm lệnh "Dọn shortcut hỏng".
- **Menu chuột phải icon**: Đổi tên · Xoá (xoá `.lnk`/icon, không gỡ app) · Ghim lên taskbar · **Mở
  vị trí tệp** (mở File Manager tại thư mục đích) · Gỡ cài đặt (chạy mục uninstall nếu có).
- **Trích icon thật** từ `.exe`/`.lnk` (đọc group-icon trong PE, hoặc `IconLocation` của `.lnk`) —
  giai đoạn sau; trước mắt icon theo loại đã đủ.
- **Phân nhóm Start menu**: "App của tôi" vs "Công cụ Windows" (các builtin).
- **Chuẩn hoá built-in**: dùng `.lnk` (hoặc để nguyên `BUILTINS`, bỏ `.bat` trên Desktop để không
  rác).

### 6.3 Tích hợp với File Manager (đề xuất trước)
- "Cài đặt" trở thành một hành động thống nhất: thả vào desktop **hoặc** vào một thư mục đang mở
  trong File Manager đều đi qua cùng bước xác nhận (6.1).
- Quản lý shortcut (6.2) dùng chung cửa sổ/menu với File Manager.

## 7. Lộ trình

| GĐ | Nội dung |
|---|---|
| **I1** | Hộp thoại xác nhận import + thanh tiến độ/huỷ; bỏ winefile cho zip-nhiều-exe (dùng File Manager) |
| **I2** | Dọn shortcut chết + menu chuột phải icon (đổi tên/xoá/mở vị trí tệp) |
| **I3** | Mở rộng loại nén (.7z/.rar/.iso), "Mở file…"/"Cài từ Downloads", trích icon thật, phân nhóm Start |

## 8. Rủi ro & cân nhắc
- **Trình cài im lặng vs có giao diện**: nhiều trình cài vẫn cần bấm Next — DBox chỉ khởi chạy, cửa
  sổ Wine do `dock.rs` gắn vào khung; không tự động hoá được bước trong trình cài.
- **Xoá shortcut ≠ gỡ app**: nói rõ trong UI để tránh hiểu nhầm.
- **Copy lớn**: chạy nền + tiến độ; cùng ổ APFS thì clone tức thì, khác ổ phải chép thật (lâu).
- **Phạm vi**: mọi thao tác vẫn chỉ trong `drive_c` (không đụng file Mac).
- **An toàn `.lnk`/đích**: phân giải qua `from_windows` và chặn ra ngoài `drive_c`.
