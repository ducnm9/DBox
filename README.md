# DBox

Một app kiểu **"Windows Lite" chạy trong macOS** (Apple Silicon): mở app là có môi trường Windows bên trong để chạy app và game Windows — giống app trong video demo chạy Pikachu Kawai 2003 trên Mac. Hỗ trợ chuột, bàn phím, internet, tay cầm (pair qua macOS). Đóng gói lại thành `.app` để chia sẻ.

Bên dưới là **Wine ở chế độ virtual desktop**: dựng một màn hình Windows ảo (ổ C:, desktop, trình quản lý file), cài và chạy `.exe` như Windows thật. Game/app **không có anti-cheat** chạy tốt. Xem phần [FC Online](#fc-online) cho trường hợp có anti-cheat.

## Kiến trúc
- **Engine** (`scripts/*.sh`): lo Wine, ổ C: ảo, cài app, chạy `.exe`. Dùng được độc lập.
- **UI** (`ui/`, Tauri = Rust + web): app DBox có giao diện, gọi xuống engine. Màn hình
  chính là lưới app (bấm để chạy/cài), nút mở desktop Windows, bước thiết lập, trạng thái.

## Yêu cầu
- Mac Apple Silicon (M1–M4), macOS 14+
- Rosetta 2: `softwareupdate --install-rosetta --agree-to-license`
- Homebrew, Xcode command line tools (cho backend GPTK)
- Cho UI: Rust + Node (đã có). Tauri CLI cài kèm `npm install`.

## Chạy app DBox (UI)
```bash
cd ui
npm install              # lần đầu
npm run tauri dev        # mở app DBox để phát triển
npm run tauri build      # xuất DBox.app + .dmg trong ui/src-tauri/target/release/bundle
```
Đổi icon: thay `ui/app-icon.png` rồi `npm run tauri icon app-icon.png`.

## Cài nhanh
```bash
cd ~/Sites/macOS_win

# 1) Kiểm tra máy
bash scripts/check-deps.sh

# 2) Cài Wine runtime (tải nặng, chạy 1 lần). Mặc định GPTK (có D3DMetal).
bash scripts/setup-wine.sh

# 3) Tạo ổ C: ảo
bash scripts/create-prefix.sh

# 4) Mở desktop Windows ảo
bash scripts/run-desktop.sh

# 5) Đóng gói thành .app
bash scripts/build-app.sh
open dist/DBox.app
```

## Cách dùng
- `run-desktop.sh` — mở nguyên desktop Windows ảo.
- `run-desktop.sh winefile` — mở trình quản lý file Windows (như trong video).
- `run-desktop.sh "/đường/dẫn/game.exe"` — chạy thẳng một app `.exe` trong desktop.

Cài app Windows: chép installer vào `dl/`, rồi
`run-desktop.sh "dl/Setup.exe"`. File cài vào ổ C: tại `runtime/prefix/drive_c`.

### App có sẵn
```bash
bash scripts/provision-apps.sh builtins   # Notepad, WordPad, File Manager, cmd... (không cần mạng)
bash scripts/provision-apps.sh            # builtins + Firefox
bash scripts/provision-apps.sh all        # thêm 7-Zip, Notepad++, Unikey
bash scripts/provision-apps.sh notepadpp  # cài 1 app theo key
```
Danh mục app miễn phí ở `apps/catalog.tsv` — tự sửa URL/thêm app. Shortcut hiện trên
desktop Windows của DBox. (Chỉ liệt kê phần mềm free; không kèm app bản quyền.)

## Cấu hình
Đặt biến môi trường trước khi chạy script:
| Biến | Mặc định | Ý nghĩa |
|---|---|---|
| `WINE_BACKEND` | `gptk` | `gptk` (D3DMetal) hoặc `wine-cx` (nhẹ, game cũ) |
| `WIN_DESKTOP_RES` | `1280x800` | kích thước desktop ảo |
| `WIN_VERSION` | `win10` | phiên bản Windows giả lập |
| `APP_NAME` | `DBox` | tên app/bundle |

## Cấu trúc
```
scripts/
  config.sh         # biến dùng chung + helper
  check-deps.sh     # kiểm tra điều kiện
  setup-wine.sh     # cài Wine (GPTK / wine-crossover)
  create-prefix.sh  # tạo ổ C: ảo + bật desktop mode
  run-desktop.sh    # mở desktop / winefile / chạy .exe
  build-app.sh      # xuất .app bundle
runtime/            # (gitignore) ổ C: ảo
dl/                 # (gitignore) installer tải về
log/                # (gitignore) log chạy
dist/               # (gitignore) .app xuất ra
```

## FC Online
FC Online dùng anti-cheat **Anti-Cheat Expert (ACE)** và launcher đóng gói **Themida**.
Tham khảo repo Linux [`caoanhhao/fconline-linux`](https://github.com/caoanhhao/fconline-linux):
ở đó game + anti-cheat chạy **nguyên vẹn** dưới GE-Proton11 (Wine 11 Staging), **không** vá/bypass anti-cheat — chỉ xử lý tương thích (WebView2 109, DXVK, override dll, bắt lại dòng lệnh launcher).

Khi port sang macOS, ba thứ khác biệt:
- **Không có Proton** → dùng GPTK/CrossOver; có thể cần Wine mới (11) để qua được lớp Themida.
- **Không có Vulkan gốc** → DXVK đổi sang **D3DMetal**.
- **Không có `/proc`** → trick "bắt dòng lệnh launcher" đổi sang `sysctl KERN_PROCARGS2`.

**Rủi ro thành thật:** lớp Themida + ACE có thể vẫn chặn trên Wine-macOS dù chạy được trên Proton-Linux, vì Wine trên Mac khác Wine trên Linux. Chỉ thử mới biết. Dự án **không** tìm cách vô hiệu hoá hay qua mặt anti-cheat; nếu ACE chặn, ta chuyển FC Online sang chạy trên một Windows thật (máy ảo/stream).

## Giới hạn
- Chỉ hỗ trợ app/game Windows mà Wine chạy được.
- Game có anti-cheat kernel-level thường không chạy — đó là giới hạn của Wine, không phải của dự án này.
