# Bắt log và gỡ lỗi trong DBox

## Tóm tắt

| Lớp | Làm gì | Mã nguồn |
|---|---|---|
| 1. Log từng lần chạy app | Mỗi lần mở app một file log, có bối cảnh ở đầu file | `ui/src-tauri/src/apprun.rs` |
| 2. Theo dõi app | Biết khi nào có cửa sổ, thoát, crash, không chạy được, không mở cửa sổ | `apprun.rs` |
| 3. Nhận diện lỗi đã biết | Đọc log, đổi dòng lỗi của Wine thành thông báo tiếng Việt; bộ thử tương thích | `apprun.rs` (`match_line`), `compat.rs` |
| 4. Chẩn đoán và báo cáo | Chạy app với log chi tiết; xuất báo cáo lỗi (zip, đã xoá thông tin cá nhân) | `apprun.rs` (`diag_preset`), `report.rs` |
| 5. Log của DBox | `dbox.log` có mức độ, tự xoay vòng; lỗi JavaScript của giao diện cũng ghi vào | `dlog.rs` |
| + Tiến trình mồ côi | Phát hiện app Windows còn cửa sổ nhưng đã mất wineserver | `orphan.rs` |

## Log ở đâu

| File | Nội dung |
|---|---|
| `~/Library/Logs/DBox/dbox.log` | Log của DBox: mở/đóng app, kết quả từng lần chạy, thoát DBox, tiến trình mồ côi, lỗi giao diện. Xoay vòng ở 2 MB (`dbox.1.log`, `dbox.2.log`). |
| `~/Library/Logs/DBox/apps/<app>-<thời gian>.log` | Mỗi lần mở app một file. Giữ 20 file gần nhất, tối đa 5 MB mỗi file (100 MB ở chế độ chẩn đoán). |
| `~/Library/Logs/DBox/apps/<app>-chandoan-<thời gian>.log` | Lần chạy ở chế độ chẩn đoán. |
| `~/Library/Logs/DBox/apps/<app>-<thời gian>.sample.txt` | Ngăn xếp của app (lệnh `sample`), tự chụp khi app chạy 30 giây mà chưa có cửa sổ. |
| `~/Downloads/DBox-bao-cao-<thời gian>.zip` | Báo cáo lỗi (xem dưới). |
| `log/run-*.log` (trong repo) | Chỉ khi chạy `scripts/run-desktop.sh` bằng tay. |

Mức log của DBox: mặc định `info`. `DBOX_LOG=debug` bật log chi tiết, gồm vị trí từng cửa sổ Windows
(`dock.rs`, trước đây ghi ra `/tmp/dbox-dock.log`).

## Trong giao diện

- **Thông báo trên taskbar** khi app crash, không chạy được hoặc không mở cửa sổ, kèm nút **Xem log**
  (mở bằng Console) và **Báo cáo** (xuất báo cáo cho đúng lần chạy đó).
- **Tiến trình mồ côi**: thông báo "… không còn phản hồi (Wine đã dừng giữa chừng)" với nút
  **Đóng chúng**.
- **Chuột phải vào icon app** > *Mở ở chế độ chẩn đoán*: chọn nhóm log chi tiết (bảng dưới).
- **Start menu** > **Báo cáo lỗi**: xuất báo cáo với 5 lần chạy gần nhất.

## Đọc một file log app

```
# DBox: Game thử 32-bit
# thời gian   : 2026-12-04 10:21:02 +0700
# lệnh        : /…/tests/crash/crashtest32.exe segv
# macOS       : 27.2.1 (26B131), Apple M1 Max
# Wine        : wine-11.21 (Staging) (…/bin/wine)
# exe         : x86, DLL đồ hoạ: (không import trực tiếp)      <- 32/64-bit, DirectX nó dùng
# imports     : kernel32.dll …                                 <- DLL nó cần khi khởi động
# WINEDEBUG   : err+all,fixme-all                              <- biến môi trường Wine thật sự dùng
# MVK_CONFIG_LOG_LEVEL: 1
# ----------------------------------------------------------------------
[DBox] lưu ý: App 32-bit: chạy chậm hơn bản 64-bit …           <- suy ra từ file .exe trước khi chạy
[DBox] có cửa sổ sau 1.0 giây                                    <- thời gian khởi động
wine: Unhandled page fault on write access to 00000000 …        <- đầu ra thật của Wine
[DBox] phát hiện: App bị crash (…)                              <- DBox nhận ra lỗi đã biết
[DBox] kết thúc sau 7 giây, mã thoát Some(5), trạng thái Some(Crashed)
```

Dòng bắt đầu bằng `[DBox]` do DBox ghi; còn lại là đầu ra của Wine và app.

## Trạng thái của một lần chạy

| Trạng thái | Nghĩa |
|---|---|
| `starting` | Đang chạy, chưa có cửa sổ |
| `running` | Đã có cửa sổ |
| `no_window` | Chạy quá 30 giây mà chưa có cửa sổ (treo, hoặc chạy ngầm). Tự chụp ngăn xếp. |
| `exited` | Thoát. Nếu đã có cửa sổ mà tự thoát với mã lỗi thì vẫn có phát hiện `exit_code`. |
| `crashed` | Crash, hoặc gọi hàm Windows mà Wine chưa có |
| `failed` | Thiếu DLL / .NET, ổ C: ảo hỏng, hoặc thoát với mã lỗi trước khi có cửa sổ |

Khi DBox tự đóng app (thoát DBox, bộ thử), mã thoát không được coi là lỗi (`closed_by_dbox`).

## Lỗi DBox nhận ra được

Mỗi mẫu lấy từ dòng log thật hoặc từ mã nguồn Wine 11.21, có test (`nhan_dien_loi_tu_log_that`).

| Loại | Dấu hiệu | Thông báo |
|---|---|---|
| `missing_api` | `unimplemented function KERNEL32.dll.X` | App gọi hàm Windows X mà Wine chưa có |
| `missing_dll` | `import_dll Library X.dll (…) not found` | App cần X.dll; gợi ý Visual C++ / .NET / DirectX runtime theo tên |
| `missing_mono` | `Wine Mono is not installed` (`dlls/mscoree/metahost.c`) | App .NET, chưa cài Wine Mono |
| `broken_prefix` | `wine: could not load kernel32.dll` (`dlls/ntdll/loader.c`) | Ổ C: ảo hỏng |
| `load_fail` | `err:module:… could not load X, status …` | DLL có nhưng không nạp được |
| `crash` | `Unhandled page fault` / `Unhandled exception` / `Unhandled stack overflow` / `err:seh:… unable to dispatch exception` | App bị crash |
| `wine_diag` | `err:winediag:…` (kênh Wine dành cho cảnh báo cấu hình) | Wine cảnh báo: … |
| `exit_code` | Mã thoát khác 0 | App thoát với mã lỗi N |
| `wine_crash` | Tiến trình Wine bị dừng bằng tín hiệu (SIGSEGV…), trừ khi DBox tự đóng | Wine bị dừng đột ngột |
| `no_window` | 30 giây chưa có cửa sổ | Có thể treo hoặc chạy ngầm |
| `dx11` | File .exe import `d3d10/11.dll` khi bộ chạy là Wine Staging, hoặc `d3d12.dll` | Chưa hỗ trợ; gợi ý đổi sang bộ chạy CrossOver + DXMT |
| `arch32` | File .exe 32-bit | Chậm hơn, D3D9 có thể không ổn định |

**Thêm một lỗi mới:** lấy nguyên văn dòng log Wine, thêm một nhánh trong `match_line`
(`apprun.rs`), thêm dòng đó vào test `nhan_dien_loi_tu_log_that`, và thêm loại vào `ORDER` trong
`ui/src/main.js` nếu cần ưu tiên khi hiển thị.

## Chế độ chẩn đoán

| Nhóm | WINEDEBUG | Khi nào dùng |
|---|---|---|
| Crash / không mở được | `err+all,fixme-all,+seh,+loaddll,+module` | App crash, không mở, thiếu DLL |
| Đồ hoạ (DirectX) | `err+all,fixme-all,+d3d,+dxgi,+d3d9,+d3d11,+opengl` | Màn hình đen, lỗi hình, game không vào |
| Âm thanh | `err+all,fixme-all,+dsound,+mmdevapi,+winmm,+coreaudio` | Không có tiếng |
| Mạng | `err+all,fixme-all,+winsock,+winhttp,+wininet,+secur32,+crypt` | Không đăng nhập/kết nối được |

Chỉ áp dụng cho một lần chạy. Log rất lớn (giới hạn 100 MB).

## Báo cáo lỗi (zip)

`system.txt` (macOS, chip, RAM, Rosetta, Wine, ổ C: ảo, ổ đĩa ảo, các khoá registry liên quan),
`runs.json` (các lần chạy gần đây), `windows.json` (cửa sổ đang mở), `apps/` (log + ngăn xếp),
`dbox.log`. Trước khi nén: thư mục nhà thành `~`, tên người dùng thành `<user>` (cả trong tên file).

## Tiến trình mồ côi

Một app Windows là mồ côi khi nó dùng thư mục wineserver của ổ C: ảo DBox
(`/tmp/.wine-<uid>/server-<dev>-<inode>/`, kiểm tra bằng `lsof`) và:
- không còn wineserver nào sống cho ổ C: ảo đó (không dựa vào file `socket`: file này còn lại khi
  server bị tắt cứng), hoặc
- nó khởi động trước wineserver hiện tại (tiến trình Wine không nối lại được với server mới).

DBox kiểm tra mỗi 10 giây. Tiến trình của bản Wine khác (CrossOver…) không bị đụng tới.

## Cấu hình Wine liên quan

- `WINEDEBUG=err+all,fixme-all`: giữ lỗi, bỏ `fixme`. Trước đây mặc định là `err-all` (tắt cả lỗi).
- `MVK_CONFIG_LOG_LEVEL=1`: MoltenVK chỉ báo lỗi (mặc định in ~150 dòng mỗi lần mở app).
- `HKCU\Software\Wine\WineDbg\ShowCrashDialog=0`: khi bật (mặc định), app crash mở hộp thoại winedbg
  và chờ người dùng bấm; ở chế độ rootless hộp thoại không hiện ra nên app trông như treo mãi. DBox
  tự đặt giá trị này khi khởi động; `create-prefix.sh` cũng đặt.
- `HKCU\Software\Wine\AppDefaults\<exe>\DllOverrides`: với mọi .exe có kèm `vcruntime140.dll` trong
  cùng thư mục, DBox đặt các DLL VC++ runtime đi kèm thành `native,builtin` (quét ổ C: lúc khởi động
  và mỗi lần mở app). Lý do: fclauncher.exe của FC Online (Themida) gặp bản builtin của Wine thì
  máy ảo của Themida tính sai con trỏ (nửa cao lệch +1), lỗi truy cập bộ nhớ xảy ra khi Themida đang
  giữ khoá, trình xử lý VEH của nó chờ chính khoá đó: 99% CPU, không cửa sổ. Cách nhận ra: `lldb -p`
  luồng thứ 2 quay ở `lock cmpxchg` + `pause`; `WINEDEBUG=+seh` có `EXCEPTION_ACCESS_VIOLATION` rồi
  `calling handler` không có `returned`. Xảy ra trên mọi Wine macOS đã thử (CX 26.2, 11.0, Staging 11.21).

## Kiểm thử

```bash
bash tests/dx/build.sh && bash tests/crash/build.sh    # chương trình thử (cần brew install mingw-w64)
cd ui/src-tauri
cargo test --bin dbox                          # không cần Wine
cargo test --bin dbox -- --include-ignored     # + chạy thật qua Wine (~11 giây)
DBOX_TEST_KILL_SERVER=1 cargo test --bin dbox -- --ignored tat_mo_coi_that
    # tạo rồi tắt một tiến trình mồ côi. TẮT CỨNG wineserver: mọi app Windows đang mở sẽ chết.

# Bộ thử độ tương thích (~70 giây cho 11 app), một dòng JSON mỗi app:
ui/src-tauri/target/debug/dbox --compat tests/compat/apps.tsv --out /tmp/compat.jsonl
```

Thử giao diện báo lỗi mà không cần bấm chuột (chỉ bản dev):
`DBOX_AUTORUN="Tên|/đường/dẫn/app.exe|tham số;Tên 2|notepad|" npm run tauri dev`

Kết quả bộ thử độ tương thích (4/12/2026): 8 đạt / 11. Ba ca "lỗi" là lỗi mong đợi: D3D11 (chưa hỗ
trợ), crash cố ý, thiếu DLL cố ý.

## Giới hạn đã biết

- winedbg chưa ghi backtrace vào log: chỉ có địa chỉ lỗi, chưa có danh sách hàm lúc crash.
- Lỗi D3D11 không để lại dấu hiệu trong log Wine; DBox chỉ đoán từ việc file .exe import
  `d3d11.dll` (game nạp DirectX động sẽ không được nhận ra).
- Lệnh có sẵn (`notepad`) chạy qua `start.exe`, nên mã thoát là của `start.exe`.
- Báo cáo lỗi chỉ lưu ra máy (chưa gửi lên máy chủ).
