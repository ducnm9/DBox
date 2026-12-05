# Báo cáo: những gì DBox có thể can thiệp vào Wine

Ngày: 2026-12-05. Đối tượng: Wine dựng từ mã nguồn CrossOver 26.2.0 (`wine-11.0`) + DXMT v0.80,
chạy qua Rosetta 2, ổ C: ảo `runtime/prefix-cx`.

## 0. Phương pháp và độ tin cậy

Mọi mục dưới đây được đối chiếu với một trong ba nguồn. Mục nào không có nguồn thì ghi rõ "chưa kiểm chứng".

| Ký hiệu | Nguồn |
|---|---|
| [src] | Đọc mã nguồn trong `dl/cx/crossover-sources-26.2.0.tar.gz` (đường dẫn `dlls/...`) |
| [bin] | `strings` trên binary đang dùng trong `runtime/wine-cx-26.2.0` hoặc DXMT |
| [reg] | Đọc `runtime/prefix-cx/*.reg` và `wine.inf` đang có |

"Liệt kê hết" theo nghĩa đen là không thể: registry của Wine chấp nhận khóa tuỳ ý, và bất kỳ DLL
nào cũng có thể bị thay. Báo cáo này liệt kê hết các **điểm can thiệp mà chính Wine/DXMT đọc**
(đã quét trong mã nguồn), chia theo tầng. Ngoài danh sách này chỉ còn cách sửa mã nguồn (tầng 9).

Tầng can thiệp, từ nhẹ đến nặng:

1. Font và chữ
2. Biến môi trường lúc chạy
3. Registry của ổ C: ảo
4. DLL override (đổi DLL builtin/native)
5. Đồ họa: wined3d và DXMT
6. Driver macOS (`winemac.drv`): bàn phím, chuột, cửa sổ, Retina
7. Hệ thống file: ổ đĩa, thư mục người dùng, cấu trúc prefix
8. Tiến trình: wineserver, msync, CPU, locale
9. Sửa mã nguồn và dựng lại Wine

---

## 1. Font chữ

### 1.1 Wine tìm font ở đâu (thứ tự nạp)

Trong bản dựng này `--without-fontconfig` (xem `scripts/build-wine-cx.sh`), nên cấu hình
fontconfig kiểu Linux không có tác dụng. Font đến từ bốn nguồn [src: `win32u/font.c`
`load_system_fonts`, `win32u/freetype.c` `load_mac_fonts`]:

| # | Nguồn | Đường dẫn thực tế | Ghi chú |
|---|---|---|---|
| 1 | Thư mục Fonts của Windows ảo | `runtime/prefix-cx/drive_c/windows/Fonts` | Hiện **rỗng** [reg]. Thả `.ttf/.otf/.ttc` vào đây là Wine thấy ngay lần chạy wineserver sau. |
| 2 | Thư mục dữ liệu của Wine | `runtime/wine-cx-26.2.0/share/wine/fonts` | Có sẵn `marlett.ttf` và các `.fon` bitmap (Courier, Small Fonts, MS Sans Serif…). Không có font TrueType chữ thường. |
| 3 | Đường dẫn tuỳ chỉnh | `HKCU\Software\Wine\Fonts`, giá trị `Path` (REG_SZ, nhiều thư mục cách nhau bằng `;`) | Cho phép trỏ tới thư mục ngoài prefix, ví dụ thư mục font của DBox. |
| 4 | Toàn bộ font của macOS | `CTFontCollectionCreateFromAvailableFonts` (CoreText): `/System/Library/Fonts`, `/Library/Fonts`, `~/Library/Fonts` | Tự động, không cần cấu hình. Bỏ qua `.pfa/.pfb`. Cài font vào macOS là Wine thấy. |

Hệ quả thực tế: Windows ảo hiện dùng font của máy Mac. Vì vậy các font Windows như Tahoma,
Segoe UI, Arial có thể không tồn tại thật. Wine thay bằng font khác theo các bảng ở 1.2.
Máy này có `/Library/Fonts/Arial Unicode.ttf`.

### 1.2 Thay thế và dự phòng font

| Cơ chế | Vị trí | Tác dụng | Nguồn |
|---|---|---|---|
| FontSubstitutes | `HKLM\Software\Microsoft\Windows NT\CurrentVersion\FontSubstitutes` | Ánh xạ tên font → tên font. Hiện có `MS Shell Dlg`→`Tahoma`, `Helvetica`→`Arial`, `Times`→`Times New Roman`, `Helv`→`MS Sans Serif`, `Tms Rmn`→`Times New Roman`, cùng các biến thể Baltic/CE/CYR/Greek/TUR | [reg] `system.reg:80434` |
| Replacements | `HKCU\Software\Wine\Fonts\Replacements` | Cho một họ font xuất hiện thêm dưới tên khác. Chỉ có tác dụng nếu font thật tên đó **không** tồn tại | [src] `font.c:956` |
| FontLink (SystemLink) | `HKLM\Software\Microsoft\Windows NT\CurrentVersion\FontLink\SystemLink` | Danh sách font dự phòng theo ký tự (CJK, Việt, biểu tượng). Wine tự sinh mặc định từ bảng `system_link_*` (Segoe UI, Malgun Gothic, MS Gothic, YaHei, Segoe UI Symbol…) khi file đó có trong Fonts | [src] `font.c:1675-1900`, [bin] |
| FontMapper | `HKLM\...\CurrentVersion\FontMapper` | Khóa tồn tại nhưng rỗng; Wine không đọc giá trị cụ thể ở mục này (chưa kiểm chứng ngoài mã đã quét) | [reg] |
| Fonts (danh sách đăng ký) | `HKLM\...\CurrentVersion\Fonts` | Wine ghi vào khi nạp; ứng dụng cài font bằng `AddFontResource` hoặc ghi khóa này | [src] `font.c:6620+` |
| External Fonts | `HKCU\Software\Wine\Fonts\External Fonts` | Wine tự quản lý các font ngoài prefix; không nên sửa tay | [src] `font.c:6675` |

### 1.3 Hiển thị chữ (khử răng cưa, DPI, gamma)

Đọc từ `HKCU\Control Panel\Desktop` [src: `font.c:4818-4845`]:

| Giá trị | Ý nghĩa |
|---|---|
| `FontSmoothing` | Khác 0 là bật khử răng cưa |
| `FontSmoothingType` | `2` = ClearType (subpixel); khác = thang xám |
| `FontSmoothingOrientation` | `0` = BGR, `1` = RGB (chỉ có tác dụng với ClearType) |
| `FontSmoothingGamma` | 1000 đến 2200, mặc định 1400 |
| `LogPixels` | DPI (96 = 100%, 120 = 125%, 144 = 150%, 192 = 200%) |

Giá trị khác:

- `HKCU\Software\Wine\Fonts\LogPixels` (DWORD): Wine ghi DPI hiện tại vào đây; `Codepages` cũng do Wine ghi [src: `font.c:3131-3158`]. Không nên sửa tay.
- `HKLM\System\CurrentControlSet\Hardware Profiles\Current\Software\Fonts\LogPixels` = `0x60` (96) mặc định [reg: `wine.inf:518`]. Đây là DPI "mặc định hệ thống".
- `HKCU\Software\Wine\Fonts\AntialiasFakeBoldOrItalic` (`y`/`Y`/`t`/`T`/`1`): khử răng cưa cả chữ đậm/nghiêng giả [src: `font.c:4811`].
- `HKCU\Software\Wine\Mac Driver\RetinaMode=y`: độ phân giải gấp đôi, ảnh hưởng DPI và độ nét chữ (xem mục 6).

### 1.4 Cách làm cụ thể (ví dụ)

```bash
W=runtime/wine-cx-26.2.0/bin/wine; export WINEPREFIX=$PWD/runtime/prefix-cx

# Thêm thư mục font riêng
$W reg add 'HKCU\Software\Wine\Fonts' /v Path /d 'C:\dbox-fonts' /f   # DBox không có Z:, dùng đường dẫn trong C:

# Bật ClearType RGB
$W reg add 'HKCU\Control Panel\Desktop' /v FontSmoothing /d 2 /f
$W reg add 'HKCU\Control Panel\Desktop' /v FontSmoothingType /t REG_DWORD /d 2 /f
$W reg add 'HKCU\Control Panel\Desktop' /v FontSmoothingOrientation /t REG_DWORD /d 1 /f

# Thay Tahoma cho MS Shell Dlg bằng font khác đã cài
$W reg add 'HKLM\Software\Microsoft\Windows NT\CurrentVersion\FontSubstitutes' \
   /v 'MS Shell Dlg' /d 'Arial' /f
```

Lưu ý: DBox cô lập ổ C: (không có `Z:`), nên `Path` phải dùng đường dẫn trong ổ C:
(ví dụ `C:\dbox-fonts`). Cần khởi động lại wineserver (`wineserver -k`) để Wine nạp lại font.

### 1.5 Với tiếng Việt

- UniKey và Firefox dùng font theo họ Windows (Segoe UI, Tahoma, Arial). Nếu thiếu, Wine dùng
  FontSubstitutes rồi font macOS. Dấu tiếng Việt cần font có đủ ký tự (Arial Unicode, Arial, Times New Roman của macOS đều có).
- Cách ổn định nhất: đặt font Windows thật (Tahoma, Segoe UI, Arial) vào `C:\windows\Fonts`.
  **Giấy phép:** các font này của Microsoft, không phân phối kèm DBox được. Dùng font mở
  (Noto Sans, Liberation, Carlito, Open Sans) và ánh xạ qua FontSubstitutes là hướng hợp pháp.
- Chưa kiểm chứng trên máy này: chưa chạy thử hiển thị tiếng Việt có/không có font bổ sung.

---

## 2. Biến môi trường

Đã tìm thấy trong `ntdll.so`, `win32u`, `winemac.so`, `wined3d.dll` [src][bin]:

| Biến | Tác dụng | DBox hiện dùng? |
|---|---|---|
| `WINEPREFIX` | Chọn ổ C: ảo | Có (`config.sh`) |
| `WINEDEBUG` | Kênh log, ví dụ `err+all,fixme-all`, `+font`, `+relay`, `+seh`, `-all` | Có, mặc định `err+all,fixme-all` |
| `WINEDLLOVERRIDES` | Ghi đè DLL builtin/native (mục 4) | Có (tắt `winemenubuilder.exe`) |
| `WINE_D3D_CONFIG` | Cấu hình wined3d, ưu tiên hơn registry (mục 5) | Chuyển tiếp nếu có |
| `WINEMSYNC` | `1` bật đồng bộ Mach-port của CrossOver. wineserver và mọi client phải cùng giá trị | Tắt (không có tác dụng với FC Online) |
| `WINEARCH` | `win64` / `win32`, chỉ áp dụng khi tạo prefix | Có (`create-prefix.sh`) |
| `WINEUSERLOCALE` | Ghi đè locale của user (ví dụ `vi-VN`, `ja-JP`) | Không |
| `WINEUSERNAME` | Tên user Windows | Không |
| `WINEHOMEDIR` | Thư mục home Windows | Không |
| `WINEDLLPATH` | Thư mục DLL bổ sung | Không |
| `WINESERVER`, `WINESERVERSOCKET` | Chọn binary / socket của wineserver | Không |
| `WINEWOW6432BPREFIXMODE` | Chế độ prefix WoW64 | Không |
| `WINENCPU` | Số CPU Wine báo cho app (giảm nếu app tạo quá nhiều luồng) | Không |
| `WINE_LARGE_ADDRESS_AWARE` | Bật/tắt LAA cho exe 32-bit | Không |
| `WINE_SIMULATE_WRITECOPY` | Mô phỏng write-copy cho một số bộ bảo vệ | Không |
| `WINE_WAIT_CHILD_PIPE`, `..._IGNORE` | Cơ chế chờ tiến trình con | Nội bộ |
| `WINEPRELOADRESERVE` | Vùng địa chỉ giữ chỗ lúc nạp | Nội bộ |
| `WINELOADER`, `WINELOADERNOEXEC`, `WINEPRELOADERAPPNAME` | Nội bộ loader | Không nên đặt |
| `CX_ROOT` | Gốc CrossOver (icon, một số đường dẫn trong `winemac.drv`) | Không |
| `CX_ACTIVE_GRAPHICS_BACKEND` | Chọn backend đồ họa trong `win32u/d3dkmt.c` | Không (chưa rõ giá trị hợp lệ) |
| `CX_FWD_COMPAT_GL_CTX` | Bật forward-compatible OpenGL context (`winemac.drv/opengl.c`) | Không |
| `CX_ALT_LOADER_SOCKET` | Socket loader phụ của CrossOver | Không |
| `DYLD_LIBRARY_PATH` | Đường dẫn thư viện macOS (SIP có thể xoá khi qua `arch`/`make`) | Qua launcher |
| `DXMT_*` | Xem mục 5.3 | Không |
| `MVK_CONFIG_LOG_LEVEL` và các `MVK_CONFIG_*` | MoltenVK (chỉ dùng khi renderer Vulkan) | `MVK_CONFIG_LOG_LEVEL=1` |

Cách DBox gắn biến: `apprun.rs` (khoảng dòng 522-555) dựng danh sách `env` rồi gọi `cmd.env`.
Biến dành riêng cho từng app có thể truyền qua `extra_env`.

---

## 3. Registry

Tệp: `runtime/prefix-cx/{system,user,userdef}.reg`. Sửa bằng `wine reg add/delete`,
`wine regedit file.reg`, hoặc sửa tay khi wineserver **đã tắt**. `importer.rs` đã dùng cách
`.reg` để ghi `AppDefaults`.

### 3.1 Khóa `HKCU\Software\Wine` mà Wine đọc [src]

| Khóa | Giá trị | Tác dụng |
|---|---|---|
| `Software\Wine` | `Version` | Phiên bản Windows báo cho app (mặc định của DBox: `win10`) |
| `Software\Wine\AppDefaults\<exe>` | mọi khóa con dưới đây | Ghi đè **theo từng exe**, áp dụng dù ai khởi chạy |
| `...\<exe>\DllOverrides` | `<dll>` = `native,builtin` v.v. | Đã dùng cho VC++ runtime (mục 4) |
| `...\<exe>\Direct3D` | như mục 5 | wined3d theo app |
| `...\<exe>\Mac Driver` | như mục 6 | driver macOS theo app |
| `Software\Wine\DllOverrides` | `<dll>` | DLL override toàn prefix |
| `Software\Wine\Direct3D` | mục 5.1 | wined3d toàn prefix |
| `Software\Wine\Mac Driver` | mục 6 | driver macOS toàn prefix |
| `Software\Wine\Explorer` | `Desktop` | Tên desktop ảo (DBox xoá khóa này) |
| `Software\Wine\Explorer\Desktops` | `<tên>` = `1280x720` | Kích thước desktop ảo (không dùng được trên `winemac.drv`) |
| `Software\Wine\X11 Driver` | `EmulateModeset` | Giả lập đổi độ phân giải (DBox: `y`). Tên khóa là di sản X11, nhưng `win32u` đọc cho mọi driver |
| `Software\Wine\WineDbg` | `ShowCrashDialog` (DWORD) | DBox đặt `0` |
| `Software\Wine\Debug` | `RelayInclude`, `RelayExclude`… | Lọc log relay |
| `Software\Wine\Fonts` | `Path`, `Replacements`, `AntialiasFakeBoldOrItalic` | Mục 1 |
| `Software\Wine\Drivers` | `Graphics`, `Audio` | Chọn driver (chưa kiểm chứng trong bản này; `winemac.drv` mặc định) |

### 3.2 Các khóa Windows chuẩn có tác dụng

| Khóa | Tác dụng |
|---|---|
| `HKCU\Control Panel\Desktop` | Font smoothing, `LogPixels`, wallpaper, `ScreenSaveActive` |
| `HKCU\Control Panel\Colors`, `HKCU\Control Panel\Desktop\WindowMetrics` | Màu hệ thống, kích thước thanh tiêu đề, font menu/tiêu đề, `AppliedDPI` |
| `HKCU\Control Panel\International` | Định dạng ngày giờ, tiền, số, locale |
| `HKCU\Control Panel\Keyboard`, `Mouse` | Tốc độ lặp phím, tốc độ chuột, double-click |
| `HKLM\Software\Microsoft\Windows NT\CurrentVersion` | `ProductName`, `CurrentBuildNumber`, `RegisteredOwner`; app đọc để nhận diện bản Windows |
| `HKLM\System\CurrentControlSet\Control\Nls` | Code page |
| `HKLM\Software\Microsoft\Windows\CurrentVersion\Run` | Chương trình tự chạy |
| `HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\Shell Folders` | Đường dẫn thư mục người dùng |

Mọi giá trị app tự đọc (licence, cấu hình) cũng nằm ở đây và có thể điền sẵn.

---

## 4. DLL override

Ba chỗ đặt, ưu tiên từ cao đến thấp (kèm `AppDefaults` cao hơn bản toàn cục):

1. `WINEDLLOVERRIDES="dll1,dll2=n,b;dll3=d"` (theo từng lần chạy).
2. `HKCU\Software\Wine\AppDefaults\<exe>\DllOverrides` (theo exe, bền vững).
3. `HKCU\Software\Wine\DllOverrides` (toàn prefix).

Giá trị: `n` native, `b` builtin, `n,b` native trước, `b,n` builtin trước, rỗng hoặc `d` tắt DLL.

Danh sách DLL builtin sẵn có: **765 file** trong `lib/wine/x86_64-windows` và bản i386.
Các nhóm đáng chú ý cho can thiệp:

- Đồ họa: `d3d8/9/10/10_1/10core/11`, `dxgi`, `wined3d`, `d3d12*` (có file nhưng không chạy thật), `d3dx9_24…43`, `d3dx10_*`, `d3dx11_*`, `d3dcompiler_33…47`.
- Runtime: `msvcrt`, `ucrtbase`, `msvcp*`, `vcruntime140` (DBox dùng bản đi kèm app qua override).
- Mạng, bảo mật: `ws2_32`, `crypt32`, `secur32`, `bcrypt`, `winhttp`, `wininet`.
- Giao diện: `comctl32`, `uxtheme`, `gdi32`, `user32`, `win32u`, `dwrite`.
- Driver macOS: `winemac.drv`, `winemetal.dll`.

DBox đã dùng: tắt `winemenubuilder.exe`; `native,builtin` cho `vcruntime140`, `msvcp140`,
`concrt140`, `vcruntime140_1` theo exe (`importer.rs:150`). Ghi nhận trong `user.reg`:
`fclauncher.exe`, `fczf.exe`, `firefox.exe`, `crashreporter.exe`, … [reg].

Thay DLL bằng bản native: chép vào `C:\windows\system32` (64-bit) hoặc `syswow64` (32-bit) rồi
đặt override `native`. Thường dùng cho runtime VC++, .NET, codec. Chỉ nên dùng DLL có giấy phép
cho phép.

---

## 5. Đồ họa

### 5.1 wined3d (Direct3D 8/9 và đường dự phòng) [src: `wined3d/wined3d_main.c`]

Đặt trong `HKCU\Software\Wine\Direct3D` (hoặc `AppDefaults\<exe>\Direct3D`), hoặc
`WINE_D3D_CONFIG=khóa=giá_trị,khóa=giá_trị` (ưu tiên cao nhất).

| Khóa | Giá trị | Tác dụng |
|---|---|---|
| `renderer` | `gl` / `vulkan` / `gdi` / `no3d` | Backend. DBox dùng mặc định (GL); `vulkan` chậm hơn và treo D3D9 32-bit (docs/wine-runtime.md) |
| `csmt` | `0x1`/`disabled` | Command stream đa luồng |
| `shader_backend` | `glsl` / `vkd3d`… | Cách dịch shader |
| `MaxVersionGL` | số mã hoá | Giới hạn phiên bản OpenGL |
| `VideoMemorySize` | MB | Báo dung lượng VRAM cho app |
| `VideoPciVendorID`, `VideoPciDeviceID` | hex | Giả mạo GPU (ví dụ để game không từ chối) |
| `WineLogo` | đường dẫn | Logo Wine |
| `SampleCount`, `MultisampleTextures` | số | MSAA |
| `SafeVsConsts`, `CheckFloatConstants`, `strict_shader_math`, `multiply_special`, `cb_access_map_w`, `ffp_hlsl` | | Tuỳ chọn tương thích shader cho game cũ |
| `MaxShaderModel{VS,PS,GS,HS,DS,CS}` | số | Giới hạn Shader Model |

### 5.2 Đường đi của Direct3D

| API | Đi qua | Can thiệp được |
|---|---|---|
| D3D9 (và cũ hơn) | wined3d → OpenGL (CGL) | mục 5.1, thay `d3d9.dll` |
| D3D10/11 | DXMT (`d3d11.dll`, `d3d10core.dll`, `dxgi.dll`, `winemetal.dll`) → Metal | mục 5.3 |
| D3D12 | không hỗ trợ | không |
| Vulkan | `winevulkan` → MoltenVK | `MVK_CONFIG_*` |
| OpenGL | `winemac.drv` + CGL | `OpenGLSurfaceMode`, `CX_FWD_COMPAT_GL_CTX`, `AllowSoftwareRendering` |

Chuyển D3D11 về wined3d (phiên bản "tắt DXMT"): chạy `scripts/install-dxmt.sh` với tham số gỡ
(`install-dxmt.sh:29`). Xem thêm `d3d11.dll.wined3d`, `dxgi.dll.wined3d` có sẵn trong thư mục.

### 5.3 DXMT v0.80 [bin]

Biến môi trường tìm thấy trong binary:

| Biến | Tác dụng (suy ra từ tên; chưa thử từng cái) |
|---|---|
| `DXMT_CONFIG` | Chuỗi cấu hình trực tiếp |
| `DXMT_CONFIG_FILE` | Đường dẫn file `dxmt.conf` |
| `DXMT_LOG_LEVEL`, `DXMT_LOG_PATH` | Mức và nơi ghi log |
| `DXMT_SHADER_CACHE`, `DXMT_SHADER_CACHE_PATH` | Bật và vị trí cache shader |
| `DXMT_USE_DEFAULT_METAL_CACHE` | Dùng cache Metal mặc định của macOS |
| `DXMT_METALFX_SPATIAL_SWAPCHAIN` | Bật upscale MetalFX |
| `DXMT_ENABLE_NVEXT` | Bật phần mở rộng NVAPI giả (có `nvapi64.dll`, `nvngx.dll` đi kèm) |
| `DXMT_CAPTURE_EXECUTABLE`, `DXMT_CAPTURE_FRAME` | Bắt frame cho debug Metal |

Khóa trong `dxmt.conf` (tìm thấy trong binary): `d3d11.preferredMaxFrameRate`,
`d3d11.metalSpatialUpscaleFactor`, `d3d11.sampleNaNToZero`, `d3d11.defuseFma`,
`d3d11.ignoreMapFlagNoWait`, `d3d11.log`. Có thể đặt theo app (`DXMT_CONFIG_FILE`).
Cần đọc tài liệu DXMT để biết cú pháp chính xác: **chưa kiểm chứng**.

---

## 6. Driver macOS (`winemac.drv`) [src: `winemac.drv/macdrv_main.c`]

Đặt trong `HKCU\Software\Wine\Mac Driver` (hoặc `AppDefaults\<exe>\Mac Driver`).
Giá trị `y/Y/t/T/1` là bật, còn lại là tắt. Ghi vào `user.reg` hiện **chưa có khóa nào** [reg].

| Khóa | Tác dụng |
|---|---|
| `RetinaMode` | `y`: độ phân giải gốc (nét, gấp đôi pixel, DPI đổi). Toàn prefix, không theo app |
| `LeftOptionIsAlt`, `RightOptionIsAlt` | Phím Option thành Alt |
| `LeftCommandIsCtrl`, `RightCommandIsCtrl` | Phím Command thành Ctrl (hữu ích với app Windows: Cmd+C/V) |
| `WindowsFloatWhenInactive` | `none`, `all` hoặc `non-fullscreen`: cửa sổ Wine nổi khi app khác đang chạy |
| `CaptureDisplaysForFullscreen` | Chiếm màn hình khi fullscreen |
| `AllowVerticalSync` | Cho phép vsync |
| `AllowSetGamma` | Cho app đổi gamma |
| `EditMenu` | `message` / `key`: cách xử lý menu Edit của macOS |
| `AllowSoftwareRendering` | Cho phép OpenGL phần mềm |
| `AllowImmovableWindows` | Cửa sổ không kéo được |
| `UseConfinementCursorClipping`, `CursorClippingLocksWindows` | Cách giam chuột trong game |
| `UsePreciseScrolling` | Cuộn chính xác (trackpad) |
| `OpenGLSurfaceMode` | `transparent` / `behind`: cách xếp bề mặt GL |
| `EnableAppNap` | Cho macOS App Nap |
| `Mac Driver\Cursors` | Ánh xạ con trỏ tuỳ chỉnh |

Gợi ý ứng dụng cho DBox: `LeftCommandIsCtrl=y` cho thao tác copy/paste kiểu Windows;
`WindowsFloatWhenInactive=none` nếu cửa sổ Wine lấn các app Mac khác (đang xử lý bằng Accessibility API).
Chưa kiểm chứng các khóa này trên DBox.

---

## 7. Hệ thống file và ổ đĩa

| Đối tượng | Vị trí | Can thiệp |
|---|---|---|
| Ổ C: | `runtime/prefix-cx/drive_c` (symlink `dosdevices/c:`) | Sửa trực tiếp bằng Finder/shell; thêm font, DLL, file cấu hình app |
| Ổ khác | `runtime/prefix-cx/dosdevices/` | Hiện có `d:` → `/Volumes/DBox 0.1.0` và `d::` → `/dev/rdisk12s1` (thiết bị thô). Thêm/xoá symlink là thêm/xoá ổ. DBox cố ý **không** có `Z:` |
| Thư mục người dùng | `drive_c/users/crossover/{Desktop,Documents,Downloads,AppData,…}` | Thư mục thật (không link vào home Mac). Tên user cố định `crossover` (CrossOver-style); `WINEUSERNAME` đổi được khi tạo prefix |
| Windows ảo | `drive_c/windows/{system32,syswow64,Fonts,inf,…}` | Thay DLL, thêm font |
| Registry | `*.reg` trong prefix | mục 3 |
| Mono/Gecko | `share/wine/{mono,gecko}` | Thay bản khác (phải đúng phiên bản mà `appwiz.cpl` yêu cầu, xem `wine-runtime.md`) |
| Thông tin cài đặt | `share/wine/wine.inf` | Mẫu dùng khi tạo prefix mới; sửa trước `wineboot --init` để đổi mặc định (FontSubstitutes, DPI, khóa registry…) |
| Wine locale/NLS | `share/wine/nls` | Dữ liệu code page |

Ràng buộc đã biết: chạy `.exe` nằm ngoài mọi ổ ảo làm Wine CrossOver crash (SIGSEGV).
DBox vì thế sao chép file vào C: (docs/wine-runtime.md).

---

## 8. Tiến trình và hệ thống

| Điểm | Cách can thiệp |
|---|---|
| wineserver | Tắt/khởi động lại: `wineserver -k` / `-w` (đã dùng trong `create-prefix.sh`). Có `-p` để giữ lâu hơn |
| Đồng bộ | `WINEMSYNC=1` (mọi tiến trình cùng giá trị) |
| Locale/ngôn ngữ | `WINEUSERLOCALE`, `Control Panel\International`. Ảnh hưởng ngôn ngữ giao diện app, định dạng số, code page |
| Số CPU | `WINENCPU` |
| Bộ nhớ | `WINE_LARGE_ADDRESS_AWARE` |
| Windows version | `HKCU\Software\Wine\Version` (cả theo app qua `AppDefaults`). Chưa dùng theo app trong DBox |
| Crash dialog | `WineDbg\ShowCrashDialog` |
| Debug | `WINEDEBUG` (`+timestamp,+pid,+loaddll,+module,+font,+d3d,+heap,+relay,+seh`…), log trong `log/` |
| Tiến trình con/launcher | `winemenubuilder.exe` tắt; có thể tắt thêm (`services.exe`, `explorer.exe`…) bằng override, nhưng chưa kiểm chứng ảnh hưởng đến DBox |

---

## 9. Sửa mã nguồn

Đã có chuỗi dựng đầy đủ (`scripts/build-wine-cx.sh`, 30-60 phút). Những gì chỉ làm được ở tầng này:

- Mặc định đóng cứng (ví dụ danh sách `system_link_*` trong `font.c`, đường nạp font Mac trong `freetype.c`).
- Hành vi `winemac.drv` ngoài các khóa ở mục 6 (quản lý cửa sổ, Dock, menu).
- Sửa `ntdll` (ví dụ cấp phát bộ nhớ trên 4 GB: đã thử, bị loại, xem `fc-online-case-study.md`).
- Bật `--with-fontconfig` hoặc thêm đường nạp font khác. Hiện là `--without-fontconfig`.
- Vá lỗi tương thích (Themida/XIGNCODE3 chưa được giải quyết ở tầng registry).

Ràng buộc: giấy phép LGPL, phải công bố mã nguồn đã sửa nếu phát hành (`THIRD_PARTY_NOTICES.md`).

---

## 10. Đề xuất cho DBox (tuỳ chọn, chưa làm)

Xếp theo giá trị/công sức. Không mục nào đã được thử:

| Ưu tiên | Việc | Cách |
|---|---|---|
| Cao | Chữ tiếng Việt đẹp, đồng nhất trong app Windows | Gói font mở (Noto Sans, Liberation…) vào `C:\windows\Fonts` và FontSubstitutes cho Tahoma/Segoe UI/MS Shell Dlg; bật `FontSmoothing`+ClearType RGB |
| Cao | Phím tắt Windows bằng Cmd | `Mac Driver\LeftCommandIsCtrl=y` (và `Right...`) |
| Trung | DPI/Retina cho chữ nét | `RetinaMode=y` kèm `LogPixels` phù hợp; cần thử độ tương thích với Garena/FC Online |
| Trung | Cấu hình riêng từng game | `AppDefaults\<exe>`: `Version`, `Direct3D`, `Mac Driver` |
| Trung | Log/chẩn đoán font | `WINEDEBUG=+font` cho chế độ chẩn đoán trong `apprun.rs` |
| Thấp | MetalFX / giới hạn FPS DXMT | `DXMT_CONFIG_FILE` + `d3d11.preferredMaxFrameRate` |
| Thấp | Giả GPU (VendorID/DeviceID) | `Direct3D\VideoPciVendorID/DeviceID` cho game đòi GPU cụ thể |

## 11. Điểm cần kiểm chứng thêm

- Hành vi hiển thị Wine khi `C:\windows\Fonts` có font thật so với dùng font macOS (chưa chạy).
- Cú pháp chính xác của `dxmt.conf` và tác dụng từng `DXMT_*`.
- Giá trị hợp lệ của `CX_ACTIVE_GRAPHICS_BACKEND`.
- `HKCU\Software\Wine\Drivers` trong bản CrossOver này.
- `FontMapper`: không thấy mã đọc giá trị trong các file đã quét (`win32u/font.c`).
- Mã nguồn đã quét: `winemac.drv`, `win32u`, `wined3d_main.c`, `ntdll/unix`. Chưa quét các DLL
  khác (`kernelbase`, `ole32`, `shell32`…), nên danh sách khóa registry ở mục 3.2 là mức chuẩn Windows, không phải toàn bộ khóa Wine đọc.
