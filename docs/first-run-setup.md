# Báo cáo: màn hình "Thiết lập lần đầu" và đề xuất thiết lập tự động

Ngày: 2026-12-04. Trạng thái: đã triển khai (mục 4); các điểm chưa làm nằm ở mục 6.

## 1. Hiện trạng

Khi chưa có Wine hoặc chưa có ổ C: ảo, DBox hiện khung "Thiết lập lần đầu" với ba nút:

| Nút | Việc nó làm | Script |
|---|---|---|
| 1 · Cài Wine | Tải Wine Staging (~230 MB) vào `runtime/wine-staging` | `scripts/setup-wine.sh` |
| 2 · Tạo ổ C: ảo | Tạo wineprefix, gỡ ổ Z:, cài DXMT, đặt registry | `scripts/create-prefix.sh` |
| 3 · Cài app mặc định | Tải và cài Firefox | `scripts/provision-apps.sh` |

Khung này được viết cho giai đoạn dev. Bản phát hành đã kèm Wine trong
`DBox.app/Contents/Resources/runtime/wine-cx-<phiên bản>`, nên người dùng cuối không cần cài Wine.

## 2. Mỗi bước có cần không

| Bước | Cần với người dùng cuối? | Nhận xét |
|---|---|---|
| 1 · Cài Wine | Không | Chỉ dành cho bản dev. Người dùng bấm nhầm sẽ tải Wine Staging vô ích. |
| 2 · Tạo ổ C: ảo | Có, nhưng nên tự chạy | Bắt buộc trước khi chạy app, mất khoảng một phút. Không có lý do bắt bấm tay. |
| 3 · Cài app mặc định | Không bắt buộc | Chỉ tải Firefox. Nên là lựa chọn tùy ý. |

## 3. Lỗi quan sát được trên giao diện

1. **Mã màu ANSI hiện thành chữ rác** (`[1;31m`) trong thông báo lỗi, vì đầu ra của script không được lọc màu.
2. **Cho bấm sai thứ tự.** Bước 3 chạy được khi chưa có ổ C:, kết quả báo "Chưa có prefix. Chạy create-prefix.sh trước".
3. **Chạy đua khi mở app lần đầu** (xem mục #6 trong `docs/review-2026-12-04.md`):
   `ensure_crash_config` trong `main.rs` gọi `wine reg add` khi chưa có ổ C:, khiến Wine tự tạo ổ C: ngầm
   (có Z: trỏ tới `/`, chưa cài DXMT) trong lúc người dùng bấm nút tạo ổ C:.
4. **Không kiểm tra Rosetta** trước khi chạy Wine (mục #14 của báo cáo rà soát).
5. Câu "Đã chạy nền. Xong thì mở Start → Làm mới." buộc người dùng tự theo dõi, không có tiến độ.

## 4. Đề xuất: thiết lập tự động lần đầu

### 4.1 Luồng

1. Mở app, nếu có Wine đi kèm mà chưa có ổ C: ảo thì **tự tạo**, hiện thanh tiến trình
   "Đang chuẩn bị lần đầu…". Không cần nút.
2. Chạy danh sách kiểm tra, mỗi mục một dòng xanh hoặc đỏ kèm hướng dẫn một câu:

   | Kiểm tra | Nếu chưa đạt |
   |---|---|
   | Rosetta 2 | Hiện lệnh `softwareupdate --install-rosetta --agree-to-license` và nút sao chép |
   | Quyền Accessibility | Nút mở Cài đặt hệ thống → Quyền riêng tư & Bảo mật → Accessibility |
   | Dung lượng trống | Báo cần bao nhiêu GB |
   | macOS 28 trở lên | Báo rõ Rosetta không còn hỗ trợ (xem `docs/rosetta.md`) |

3. **Bước "Cài Wine" chỉ hiện ở bản dev**, khi chưa có Wine và không chạy từ `DBox.app`.
4. Sau thiết lập, mời cài app tùy chọn (Firefox, 7-Zip, Notepad++) bằng ô tích. Không bắt buộc.
5. Menu Start có mục **"Tạo lại ổ C:"** cho trường hợp ổ C: bị hỏng.

### 4.2 Thay đổi kỹ thuật dự kiến

| Việc | Vị trí |
|---|---|
| Tự gọi tạo ổ C: khi `wine_installed && !prefix_ready` | `ui/src/main.js` (`refresh`), lệnh `create_prefix` trong `main.rs` |
| Chặn các hàm `ensure_*` khi chưa có `system.reg` | `main.rs` (`ensure_crash_config` và các hàm cùng nhóm) |
| Lệnh `preflight` trả về kết quả kiểm tra Rosetta, Accessibility, dung lượng, phiên bản macOS | `main.rs` (mới) |
| Phát sự kiện tiến độ khi tạo ổ C: | `create_prefix` chạy bằng `spawn_blocking`, phát sự kiện `setup-progress` |
| Lọc mã ANSI khỏi đầu ra script | `run_script` / `spawn_script` trong `main.rs` |
| Chỉ hiện "Cài Wine" ở bản dev | `ui/index.html`, `ui/src/main.js` (dựa vào cờ dev từ `paths::dev_root`) |
| Tuỳ chọn cài app | `ui/index.html`, dùng lại `provision` |

### 4.3 Tiêu chí hoàn thành

- Máy sạch, đã có Rosetta: mở DBox lần đầu, không bấm gì, tự có ổ C: và desktop dùng được sau khoảng một phút.
- Thiếu Rosetta hoặc Accessibility: hiện đúng mục thiếu, kèm cách xử lý, và tự chạy tiếp khi đã đủ.
- Không còn chữ `[1;31m` trong giao diện.
- Mở app lần đầu không tạo ổ C: ngầm ngoài luồng thiết lập.
- Bản dev vẫn có các nút thủ công như hiện nay.

## 5. Phạm vi và rủi ro

- Việc này nên làm cùng mục #6 và #14 của `docs/review-2026-12-04.md` vì cùng chạm `main.rs` và luồng khởi động.
- Tạo ổ C: tự động dùng khoảng một phút CPU ngay khi mở app; cần tiến trình hiển thị rõ để người dùng không tưởng app treo.
- Nếu tạo ổ C: thất bại giữa chừng, cần cách thử lại và dọn thư mục dở (nút "Tạo lại ổ C:").
- Kiểm tra quyền Accessibility không thể tự cấp; luôn cần người dùng thao tác.

## 6. Việc cần quyết định

- Có triển khai luồng tự động này không.
- Có thêm bước "cài app tùy chọn" ngay trong thiết lập, hay tách ra khỏi thiết lập.

## 6. Đã triển khai

| Việc | Kết quả |
|---|---|
| Tự tạo ổ C: ảo | `refresh` trong `main.js` gọi `updateSetup`: có Wine, có Rosetta, chưa có ổ C: thì tự gọi `create_prefix`. Lỗi một lần thì dừng và hiện nút "Thử tạo lại", không lặp vô hạn. |
| Danh sách kiểm tra | Lệnh `preflight` trả Rosetta (`arch -x86_64 true`), Accessibility, dung lượng trống (`df`, mức nên có 5 GB), phiên bản macOS (cảnh báo từ 28). Bảng hiện ✓ / ✕ / ! cho từng mục, kèm lệnh `softwareupdate --install-rosetta` có nút sao chép và nút mở trang Accessibility. |
| Tự chạy tiếp | Khi chưa đủ, bảng kiểm tra lại mỗi 3 giây, nên cài Rosetta hoặc cấp quyền xong là tự đi tiếp, không cần mở lại DBox. |
| Tiến độ | `create_prefix` phát sự kiện `setup-progress`, bảng hiện thanh chạy và dòng "Đang tạo ổ C: ảo". Không chạy chồng hai lần (`PREFIX_BUSY`). |
| Chống tạo ổ C: ngầm | `ensure_crash_config`, `ensure_prefix_isolation`, `ensure_vc_runtime_overrides` bỏ qua khi chưa có `system.reg`. Tạo xong thì `create_prefix` tự chạy lại các bước này. |
| Mã ANSI | `strip_ansi` lọc đầu ra script trước khi gửi lên giao diện (có test). |
| Nút "Cài Wine" | Chỉ hiện ở bản dev (`AppStatus.dev`) khi chưa có Wine. Bản `DBox.app` không hiện. |
| App tuỳ chọn | Sau lần thiết lập đầu hiện ô tích Firefox, 7-Zip, Notepad++ (chỉ app chưa cài). Có nút "Bỏ qua". |
| Tạo lại ổ C: | Nút trong bảng, bấm hai lần để xác nhận. `reset_prefix` từ chối nếu còn chương trình Windows chạy, đổi tên ổ cũ thành `<tên>.old-<giờ>` (không xoá) rồi tạo ổ mới. |
| Tạo ổ C: khi thiếu Mono/Gecko | `create-prefix.sh` tắt `mscoree` và `mshtml` trong lúc khởi tạo nếu runtime không kèm hai add-on, nên không còn hộp thoại ẩn làm `wineboot` đứng chờ. |
| Hộp xin quyền | Không còn tự bật hộp hệ thống mỗi lần mở DBox. Chỉ hiện khi bấm "Cấp quyền…". |

## 7. Chưa làm

- Ký bằng Developer ID để quyền Accessibility không mất mỗi lần cập nhật (mục #13 của báo cáo rà soát).
- Dọn tự động các thư mục `*.old-*` sau "Tạo lại ổ C:". Người dùng tự xoá để lấy lại dung lượng.
- Kiểm thử giao diện tự động. Phần giao diện mới chỉ kiểm bằng build và đọc mã, chưa chạy trên máy sạch.

