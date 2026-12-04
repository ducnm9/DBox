# Wine build từ mã nguồn CrossOver + DXMT (DirectX 10/11)

## Vì sao

Wine Staging (bản Gcenx đang dùng) không chạy được game Direct3D 11 trên Mac: macOS chỉ có
OpenGL 4.1 nên Wine chỉ đạt feature level 9_3. DXMT ([3Shain/dxmt](https://github.com/3Shain/dxmt))
dịch Direct3D 10/11 sang Metal, nhưng cần các hàm của `winemac.drv` mà chỉ bản Wine của CrossOver
xuất ra ("Wine has no exported symbols needed by DXMT"). CodeWeavers công bố mã nguồn CrossOver
theo LGPL, nên tự build được.

## Build

```bash
brew install mingw-w64 bison freetype gnutls sdl2 vulkan-headers
scripts/build-wine-cx.sh 26.2.0          # ~30-60 phút lần đầu; log: log/build-wine-cx.log
scripts/install-dxmt.sh runtime/wine-cx-26.2.0 runtime/prefix-cx   # (create-prefix.sh tự làm khi DBOX_BACKEND=cx)
```

Kết quả: `runtime/wine-cx-26.2.0` (`wine-11.0`, `macdrv_functions` xuất ra), Gecko 2.47.4 và
Mono 10.4.1 kèm theo. Chọn trong DBox: Start menu > **Đổi sang CrossOver** (ổ C: ảo riêng
`runtime/prefix-cx`). Dòng lệnh: `DBOX_BACKEND=cx`.

Công thức dựa trên [srimanachanta/winecx-dist](https://github.com/srimanachanta/winecx-dist) và
[sowoky/osxEQL](https://github.com/sowoky/osxEQL), với các điểm khác:

| Vấn đề gặp khi build | Cách xử lý trong `build-wine-cx.sh` |
|---|---|
| Không có Homebrew bản Intel (cài cần sudo) | Thư viện x86_64 lấy từ bản Wine Staging đã cài; header từ Homebrew ARM (chỉ đúng các thư mục cần, vì vài header ARM phụ thuộc kiến trúc) |
| `/usr/bin/clang` biên dịch ra arm64 dù chạy qua `arch -x86_64` | `CC="clang -arch x86_64"` |
| `--with-opengl` đòi EGL (không có trên Mac) | Không truyền cờ đó; OpenGL qua CGL của `winemac.drv` vẫn được build (D3D9 cần) |
| configure ghi tên thư viện là cả dòng `libfreetype.dylib (compatibility version …)` khiến Wine không nạp được freetype/gnutls khi chạy | Đặt tên cài đặt `@rpath/<file có phiên bản>` cho mọi thư viện trước configure (macro `WINE_CHECK_SONAME` cần có `/` trước tên) |
| Công cụ build `sfnt2fon` không nạp được freetype; `DYLD_*` bị macOS xoá khi chạy `arch`/`make` (SIP) | Symlink thư viện vào thư mục build (dyld tìm trong thư mục hiện tại) |
| Tạo ổ C: ảo hiện hộp thoại "Wine Mono Installer" | Kèm Gecko/Mono đúng phiên bản yêu cầu (`dlls/appwiz.cpl/addons.c`) |

## Kết quả đo (M1 Max, macOS 27.2.1, `tests/dx/dxtest.c`)

| Ca | Wine Staging 11.21 | CrossOver 26.2.0 + DXMT v0.80 |
|---|---|---|
| D3D11 64-bit (cửa sổ / toàn màn hình / không viền) | không chạy (9_3, crash) | **chạy, feature level 11_0**, ~120 fps (giới hạn 120 Hz màn hình) |
| D3D11 32-bit | không chạy | **chạy, 11_0**, ~120 fps |
| GPU game thấy | "NVIDIA GeForce 6800" (giả) | **Apple M1 Max** (D3D11), "GeForce 8800 GTX" (D3D9) |
| D3D9 64-bit, 20000 tam giác | 420 fps | **616-635 fps** |
| D3D9 32-bit, 5000 tam giác | 55 fps; 4 lần: crash, đạt, treo, treo | **ổn định 6/6**, nhưng chỉ 15 fps |
| D3D9 32-bit, 20000 tam giác | luôn treo | đạt, 4 fps |
| Bộ thử tương thích (`tests/compat/apps.tsv`) | 8/11 đạt | **9/11 đạt** (2 ca lỗi cố ý) |

D3D9 32-bit trên bản CrossOver: fps giảm tỉ lệ với số tam giác ở cả bản x87 lẫn SSE2, tức là chậm
ở việc chuyển dữ liệu vẽ 32 sang 64-bit qua OpenGL, không phải ở x87. Ảnh hưởng với game thật
chưa đo (game thật thường gửi ít dữ liệu mỗi khung hơn bài thử này; ở 200 tam giác vẫn 339 fps).

## Garena / FC Online (4/12/2026)

- Bộ cài `GarenaPC_FCOVN_32837_Installer_20261104.zip` (27,7 GB): thả vào DBox, giải nén 26 GB
  trong 52 giây, trình cài "Cài đặt FC ONLINE" mở sau 13,7 giây, cài được Garena.
- **Khung nội dung của Garena đen xì**: Garena nhúng trình duyệt CEF (`gxxcef.exe`), CEF vẽ bằng
  GPU ở tiến trình riêng rồi chia sẻ texture sang tiến trình hiển thị, việc này không chạy trên
  Wine/macOS. Chạy với `--disable-gpu --disable-gpu-compositing` thì hiện đủ nội dung. DBox tự
  thêm hai cờ này cho mọi .exe có `libcef.dll` trong thư mục (`importer::compat_args`).
- Trình cài chỉ tạo shortcut trong Start Menu; DBox giờ hiện cả shortcut Start Menu trên desktop
  (đọc .lnk để chạy thẳng file .exe đích, `lnk.rs`).
- Chưa thử: vào trận FC Online (anti-cheat ACE).

## Giới hạn đã biết

- **Chạy .exe nằm ngoài mọi ổ đĩa ảo làm Wine CrossOver crash** (SIGSEGV, mã 139). DBox chép file
  được thả vào ổ C: ảo nên người dùng không gặp; bộ thử tự chép vào `C:\dbox-tests\`. DBox báo lỗi
  này là `wine_crash`.
- DirectX 12 chưa có (DXMT chỉ có 10/11).
- Chưa thử game thật (FC Online, Garena, VTC…).
- Mỗi bộ chạy một ổ C: ảo riêng: app cài ở bộ này không thấy ở bộ kia.

## Giấy phép

- Wine (mã nguồn CrossOver): LGPL 2.1. Phát hành bản build phải kèm mã nguồn tương ứng: mã nguồn
  CrossOver không sửa (`crossover-sources-26.2.0.tar.gz` từ media.codeweavers.com) + script build
  này.
- DXMT v0.80: MIT (bản cuối trước khi chuyển sang LGPL).
- Thư viện x86_64 (freetype, gnutls, SDL2…) lấy từ bản Wine Staging của Gcenx: giấy phép riêng của
  từng thư viện (FreeType FTL/GPL, GnuTLS LGPL, SDL zlib…), cần liệt kê khi phát hành.
- Không dùng D3DMetal của Apple (chỉ phi thương mại).
