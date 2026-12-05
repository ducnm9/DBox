# Tối ưu hiệu năng FC Online trên DBox: RAM, GPU, nâng cấp

Ngày: 2026-12-05. Máy: Apple M1 Max (8 nhân hiệu năng + 2 nhân tiết kiệm, GPU 32 nhân), 64 GB RAM,
màn hình 3456x2234 Retina, 120 Hz. Wine CrossOver 26.2.0 + DXMT v0.80.

## 1. Kết luận ngắn

- **RAM không phải giới hạn.** Game là 64-bit (`fczf.exe`: PE32+ x86-64, có cờ Large Address Aware), nên nó dùng được toàn bộ RAM của máy. Nó chỉ dùng khoảng 4,2 GB vì nó chỉ cần chừng đó. Không có thiết lập nào "cấp thêm RAM" cho Wine, và cấp thêm cũng không làm game nhanh hơn.
- **GPU Apple đang được dùng.** D3D11 đi qua DXMT vào Metal trên GPU M1 Max. GPU chạy nhẹ vì game đang để cấu hình thấp nhất ở 1280x720, và vì phần lớn thời gian nằm ở CPU (Rosetta và tầng dịch).
- Muốn dùng GPU nhiều hơn thì phải **tăng tải đồ họa**: tăng độ phân giải, chất lượng, MSAA hoặc MetalFX. Thêm RAM hay thêm cấu hình Wine không có tác dụng này.

## 2. Số đo (tiến trình game pid 84833, `vmmap --summary`, `ps`)

| Mục | Giá trị |
|---|---|
| Physical footprint | 4,2 GB (đỉnh 4,4 GB) |
| Bộ nhớ đồ hoạ Metal (`IOAccelerator (graphics)`) | 431 MB ảo, 257 MB dirty |
| Luồng | 79, có luồng `dxmt-encode-thr` và luồng Metal trong `winemetal.so` |
| RAM trống toàn máy | 81% |
| Cache shader DXMT | `$(getconf DARWIN_USER_CACHE_DIR)dxmt/fczf.exe/shaders_320.db` khoảng 4,3 MB (có ghi lúc 18:38), cache PSO Metal `com.apple.metal/` có ghi lúc 18:28 |

Cấu hình game hiện tại (`mojitodata/customoptions.ini`):
`SCREEN_WIDTH=1280`, `SCREEN_HEIGHT=720`, `RENDERINGQUALITY=0`, `MULTISAMPLE=0`, `GLOW=0`,
`IRIDESCENT=0`, `FRAMELIMIT=0`, `REFRESH_RATE=120000`, `AUDIO_DISABLE_CROWD=1`.

## 3. Vì sao GPU "không được dùng hết"

Đường đi của một khung hình:

```
fczf.exe (x86-64) → Rosetta 2 dịch sang ARM → Wine (ntdll, win32u) → DXMT d3d11.dll
  → dịch lệnh và shader D3D11 sang Metal (trên CPU) → GPU M1 Max
```

- Mọi phần trên CPU (code game, Wine, DXMT) đều chạy qua Rosetta. Đây là chỗ chậm nhất. Code dịch sang ARM bởi Rosetta chậm hơn code ARM gốc, và game không có bản ARM.
- GPU chỉ nhận phần vẽ. Ở 1280x720 với chất lượng 0, phần vẽ rất nhẹ so với một GPU 32 nhân. GPU chờ CPU nên trông như "không dùng".
- Cache shader đang hoạt động. Dòng log `Failed to set Metal cache path, fallback to system default` chỉ áp dụng cho cache PSO của Metal (API riêng của Apple). Nguồn: `src/dxmt/dxmt_context.cpp` tại DXMT v0.80. Cache shader của chính DXMT vẫn ghi bình thường (xem bảng ở mục 2).

## 4. Những gì tối ưu được

Thứ tự: thử từ trên xuống. Chưa có mục nào được đo trên FC Online.

| # | Việc | Cách làm | Kỳ vọng |
|---|---|---|---|
| 1 | Tăng tải lên GPU | Trong game: 1920x1080, `RENDERINGQUALITY` cao hơn, bật `MULTISAMPLE`, `GLOW` | Hình đẹp hơn, GPU làm việc nhiều hơn, FPS gần như không giảm nếu game đang nghẽn ở CPU |
| 2 | Chữ và hình nét trên màn Retina | `HKCU\Software\Wine\Mac Driver\RetinaMode=y` | Cửa sổ 1280x720 hiện tại được macOS phóng to nên mờ. RetinaMode cho Wine vẽ đúng pixel thật. Cần thử với DBox vì nó đổi DPI cho cả prefix |
| 3 | Upscale bằng GPU | `DXMT_METALFX_SPATIAL_SWAPCHAIN=1`, `DXMT_CONFIG="d3d11.metalSpatialUpscaleFactor=1.5;"` | Game vẽ ở độ phân giải thấp, MetalFX phóng lên. Đẩy việc sang GPU, giảm việc cho CPU |
| 4 | Nhịp khung hình đều | `DXMT_CONFIG="d3d11.preferredMaxFrameRate=60;"` (phải là ước số của 120: 30/40/60/120) | Do Metal điều phối nên khung hình đều hơn, giảm giật và giảm nóng máy. Nên đặt cùng `FRAMELIMIT` trong game |
| 5 | Ít giật lần đầu vào trận | Giữ cache shader (không xoá thư mục ở mục 2). DBox có thể đặt `DXMT_SHADER_CACHE_PATH` cố định trong `~/Library/Application Support/DBox` | Thư mục cache mặc định nằm trong `/var/folders/.../C/`, macOS có thể dọn. Đường dẫn cố định giữ cache qua các lần |
| 6 | Âm thanh | Giữ `AUDIO_DISABLE_CROWD=1` nếu CPU nặng | Bớt việc trộn âm trên CPU |
| 7 | Đồng bộ (msync) | `WINEMSYNC=1` | Đã thử, không khác biệt với FC Online (docs/wine-runtime.md). Không đề xuất |

Không có tác dụng hoặc không làm được:

- **Cấp thêm RAM / VRAM.** DXMT báo VRAM theo `MTLDevice.recommendedMaxWorkingSetSize`, tức theo bộ nhớ hợp nhất của máy. Không có giới hạn nhân tạo nào để mở.
- `Direct3D\VideoMemorySize` chỉ áp dụng cho wined3d (D3D9), không áp dụng cho DXMT.
- **Chạy game bằng ARM gốc.** Game chỉ có bản x86-64, nên bắt buộc đi qua Rosetta.
- **D3DMetal của Apple (GPTK).** Giấy phép không cho phân phối thương mại (docs/wine-runtime.md).

## 5. Nâng cấp thành phần

| Thành phần | Hiện tại | Mới hơn | Ghi chú |
|---|---|---|---|
| DXMT | v0.80 | v0.80 là bản phát hành mới nhất. Bản dựng dev có ở GitHub Actions. Nhóm DXMT có kế hoạch ra v0.81 (sửa lỗi) và v1.0 | Từ sau v0.80 DXMT đổi giấy phép từ MIT sang **LGPL**. LGPL vẫn cho đóng gói kèm DLL nếu công bố mã nguồn DXMT, giống cách DBox đang làm với Wine. Cần xem lại `docs/research/market-and-licensing.md` trước khi đổi |
| Wine | CrossOver 26.2.0 (wine-11.0) | Theo dõi `media.codeweavers.com/pub/crossover/source/` | Bản mới có thể sửa lỗi treo và đồng bộ. Mỗi lần nâng phải dựng lại (`build-wine-cx.sh`) và chạy lại bộ test `tests/compat` |
| Bản dựng DXMT debug | không | `-Ddxmt_debug=1` | Hiện Metal HUD và cờ lỗi tương thích (docs/COMPATIBILITY_FLAG.md của DXMT). Hữu ích để điều tra lỗi vỡ texture và treo |

Đề xuất nâng cấp: dựng thử DXMT từ nhánh chính hoặc artifact của Actions vào một bản copy
runtime riêng (`runtime/wine-cx-26.2.0-dxmtdev`). Chạy FC Online đủ một trận và so với v0.80
về lỗi treo, lỗi vỡ hình và FPS. Không thay bản đang dùng cho tới khi bản mới chạy ổn.

## 6. Cách đo trước và sau

Không có số đo thì không biết thay đổi nào có ích. Nên đo theo cách sau:

- FPS và thời gian GPU: bật `MTL_HUD_ENABLED=1` (Metal Performance HUD của macOS) khi chạy game.
- CPU theo luồng: `top -pid <pid> -stats pid,cpu,th` hoặc Activity Monitor.
- GPU: Activity Monitor › Window › GPU History, hoặc `sudo powermetrics --samplers gpu_power -i 1000`.
- Mỗi lần chỉ đổi một thứ. Đo trong cùng một cảnh, ví dụ 2 phút đầu trận đấu với máy.

Nếu CPU một luồng gần 100% trong khi GPU dưới 50%, game nghẽn ở CPU. Khi đó tăng đồ hoạ
gần như không giảm FPS.

## 7. Điểm chưa kiểm chứng

- Chưa đo FPS hay mức dùng GPU khi đang chơi. Mọi kỳ vọng ở mục 4 mới là suy luận.
- `RetinaMode=y` chưa thử với DBox (cách DBox đặt cửa sổ vào khung, và giao diện Garena).
- Ngày tạo của pid 84833 (`ps` báo 2026-12-04 15:40) mâu thuẫn với cache được ghi hôm nay. Chưa rõ đây là tiến trình của phiên hôm nay hay phiên cũ.
