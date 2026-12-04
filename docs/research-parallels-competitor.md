# Nghiên cứu: DBox cạnh tranh với Parallels Desktop

Ghi chú: các mục đánh dấu **[chưa xác minh]** là kiến thức của tôi, chưa kiểm chứng bằng nguồn chính thức trong lần tìm này. Nguồn dạng blog của hãng (Parallels, Kyvenza) có thiên vị; cần đối chiếu thêm với tài liệu Apple/Microsoft trước khi quyết định lớn.

## 1. Thực tế cần chấp nhận trước

Có hai loại sản phẩm "chạy Windows trên Mac", và chúng cạnh tranh ở hai sân khác nhau.

| | Máy ảo (VM) | Lớp tương thích (Wine) |
|---|---|---|
| Đại diện | Parallels, VMware Fusion, UTM, VirtualBox | CrossOver, Whisky (đã ngừng), DBox hiện tại, OCua |
| Bên trong có Windows thật | Có (Windows 11 ARM) | Không, Wine dịch lời gọi API |
| Cần giấy phép Windows | Có | Không |
| Độ tương thích | Cao (là Windows thật) | Trung bình, tùy app |
| Game DirectX mới | Hạn chế | Tốt hơn nhờ D3DMetal/DXVK-kiểu |
| Chi phí xây | Rất lớn (hypervisor, driver, GPU, tích hợp) | Vừa (đóng gói, UX, vá tương thích) |

**DBox hiện tại (Wine + Tauri) nằm ở cột Wine.** Nó cạnh tranh với CrossOver, không phải với Parallels. Ảnh landing page "OCua" bạn gửi cũng thuộc cột Wine: "không cần Windows", $29.99 mua một lần, dùng thử 14 ngày, nhắm người dùng Việt (VTCZone, MISA).

## 2. Parallels Desktop: họ thực sự có gì

- Chạy Windows 11 ARM trong VM, ảo hóa trực tiếp trên CPU Apple Silicon, không dịch lệnh ở tầng host. Phần dịch x86 sang ARM nằm trong Windows (Prism) và là của Microsoft, không phải của app VM. ([Kyvenza, dev.to](https://dev.to/deland/two-translation-layers-and-a-tpm-you-have-to-fake-windows-on-apple-silicon-15of))
- Được Microsoft ủy quyền chạy Windows 11 ARM trên Mac Apple Silicon. ([Parallels](https://www.parallels.com/blogs/parallels-desktop-26-3/)) Vẫn cần giấy phép Windows hợp lệ cho mỗi bản cài. ([Parallels](https://www.parallels.com/products/desktop/microsoft-authorized-solution-windows-11-arm/))
- Tự viết device model nhiều năm (TPM, UEFI, GPU, mạng, chia sẻ file). Đây là rào cản gia nhập thực sự.
- Tích hợp Mac: Coherence (cửa sổ Windows như app Mac), kéo thả, clipboard, thư mục chia sẻ. ([WindowsForum tổng hợp](https://windowsforum.com/news/parallels-desktop-26-enterprise-grade-mac-windows-virtualization-for-2026.402615/))
- Đồ họa: DirectX 11.1 và OpenGL 4.3 trong Windows 11 VM (Parallels 27). ([Parallels](https://www.parallels.com/blogs/windows-11-utm-apple-silicon/))
- Giá: Standard $99.99/năm hoặc $219.99 mua một lần; Pro $119.99/năm; Business $149.99/năm. ([Macworld](https://www.macworld.com/article/668146/parallels-desktop-review.html))
- Giới hạn chính họ thừa nhận: không có nested virtualization, một số game mới không chạy do đồ họa, kiến trúc hoặc anti-cheat, một số app x86/x64 vẫn lỗi. ([Parallels](https://www.parallels.com/blogs/windows-11-utm-apple-silicon/))

## 3. Hai API ảo hóa của Apple

- **Virtualization.framework** (cấp cao): Apple lo device model, boot, GPU paravirtual có Metal. Phù hợp Linux/macOS guest. **Không có TPM ảo**, và một thread Apple Developer Forums nói Windows 11 không được hỗ trợ trong framework này ở macOS Sequoia. ([Apple Forums](https://developer.apple.com/forums/thread/784051), [dev.to](https://dev.to/deland/two-translation-layers-and-a-tpm-you-have-to-fake-windows-on-apple-silicon-15of))
- **Hypervisor.framework** (cấp thấp): chỉ cho vCPU và bộ nhớ, bạn tự viết hoặc dùng QEMU cho thiết bị. ([Apple Forums](https://developer.apple.com/forums/thread/739477))
- Hệ quả: muốn Windows 11 chạy được thì phải đi đường QEMU + Hypervisor.framework + swtpm + EDK2 có Secure Boot key (cách UTM làm), hoặc tự viết device model như Parallels/VMware.
- Apple Silicon không ảo hóa được x86 với tốc độ gần native. Guest x86 phải emulation và chậm hơn nhiều. ([Parallels](https://www.parallels.com/blogs/windows-11-utm-apple-silicon/))

## 4. Đối thủ và áp lực giá

- **VMware Fusion**: miễn phí cho cá nhân, giáo dục và thương mại. ([Parallels so sánh](https://www.parallels.com/blogs/windows-11-utm-apple-silicon/), cần kiểm tra lại điều khoản Broadcom) Cần tài khoản Broadcom để tải. ([ComputingForGeeks](https://computingforgeeks.com/parallels-vs-utm-vs-vmware-fusion/))
- **UTM**: miễn phí, mã nguồn mở, bản 5 beta có DirectX 12 thử nghiệm.
- **VirtualBox**: hỗ trợ Windows 11 ARM guest trên host ARM.
- **CrossOver** (CodeWeavers): lớp Wine thương mại, là "người kế nhiệm" Whisky vốn ngừng phát triển từ tháng 4/2025. ([shattered.io](https://shattered.io/at/windows-spiele-apple-silicon-crossover-2026/), [MacRumors](https://forums.macrumors.com/threads/free-open-source-wine-stack-for-battle-net-diablo-ii-resurrected-steam-on-apple-silicon-post-whisky.2488138/))

Hệ quả: một VM miễn phí chất lượng khá đã tồn tại. Cạnh tranh trực diện bằng "VM rẻ hơn Parallels" khó bán. Chỗ trống nằm ở **trải nghiệm không cần Windows và không cần giấy phép Windows**, đúng lời hứa của OCua.

## 5. Giấy phép: điểm có thể giết sản phẩm thương mại

- **D3DMetal (Apple Game Porting Toolkit)** chỉ cho phân phối lại **phi thương mại** (mục 2A, 2C), và chỉ nguyên khối. ([repo d3dmetal-redistributable](https://github.com/dbc-hbin/d3dmetal-redistributable), [Apple Forums](https://developer.apple.com/forums/thread/856386))
- App Store từ chối bundle chứa framework Apple `com.apple.D3DMetal`. ([Apple Forums](https://developer.apple.com/forums/forums/topics/graphics-and-games-topic/graphics-and-games-game-porting-toolkit))
- Một dự án khác ghi rõ: GPTK cần tải về bằng Apple ID và không được đưa vào repo. ([ferry](https://github.com/sstephen-arch/ferry))
- Hệ quả cho DBox: **bán $ mà bundle D3DMetal là vi phạm giấy phép**. Phương án hợp lệ: (a) người dùng tự tải GPTK, (b) dùng đường đồ họa mã nguồn mở thay thế (DXVK qua MoltenVK, DXMT **[chưa xác minh]**), (c) trả phí cho CodeWeavers.
- Wine là LGPL: bản sửa đổi phải công bố mã nguồn. Nên kiểm tra kỹ nếu fork từ CrossOver sources. **[cần luật sư/đọc kỹ giấy phép]**
- Windows ARM không có đường mua giấy phép lẻ cho người dùng cuối rõ ràng. ([MacHow2](https://machow2.com/activate-windows-arm-vm/)) Làm VM nghĩa là đẩy vấn đề này sang người dùng.

## 6. Rủi ro nền tảng

- Wine trên Apple Silicon chạy app x86_64 qua **Rosetta 2**. Apple đã báo thu hẹp Rosetta trong các bản macOS tương lai **[chưa xác minh, cần đọc thông báo WWDC25]**. Đây là rủi ro sống còn cho mọi sản phẩm lớp Wine.
- Anti-cheat kernel-level (như ACE của FC Online) không chạy trên Wine, và Parallels cũng nêu giới hạn tương tự. Với VM ARM, ACE vẫn có thể chặn.
- App vẽ cửa sổ riêng (như `dock.rs` dùng Accessibility API) cần quyền Accessibility, dễ vỡ qua các bản macOS.

## 7. Ba hướng cho DBox

**A. Lớp Wine cao cấp (lane CrossOver/OCua).** Chi phí vừa, ra thị trường nhanh. Khác biệt: UX tiếng Việt, catalog app Việt đã kiểm thử (MISA, Unikey, VTC, Garena), cài một chạm, cấu hình sẵn từng app. Rủi ro: giấy phép D3DMetal, Rosetta, độ tương thích.

**B. VM thật (lane Parallels).** Cần QEMU+HVF hoặc tự viết hypervisor, TPM, GPU, tích hợp Coherence, driver guest tool. Đội nhỏ khó đuổi kịp Parallels, và VMware/UTM đã miễn phí. Không khuyến nghị làm trước.

**C. Lai: Wine trước, VM làm phương án dự phòng.** Wine cho app nhẹ, VM ARM (đóng gói UTM/QEMU, người dùng tự có giấy phép Windows) cho app Wine không chạy được. Đây là cách duy nhất có thể nói "chạy được hầu hết thứ", nhưng chỉ nên bắt đầu sau khi A đạt chất lượng.

**Khuyến nghị:** làm A trước, đo tỷ lệ app chạy được trên một danh sách app Việt cụ thể, rồi mới quyết định C. Không định vị "đối thủ Parallels" khi chưa có VM; định vị "chạy app Windows không cần Windows" (khác Parallels và khớp với OCua).

## 8. Việc cần làm tiếp để hết "thiếu hiểu biết"

1. Đọc nguyên văn giấy phép GPTK và chính sách Rosetta của Apple.
2. Tải CrossOver bản dùng thử, chạy cùng danh sách app (MISA, Unikey, Garena, FC Online launcher) làm mốc so sánh.
3. Lập bảng tương thích: app, Wine bản nào, DLL override, lỗi gặp.
4. Phỏng vấn 5 đến 10 người dùng Mac ở Việt Nam: họ cần app/game nào, đang dùng cách gì, chịu trả bao nhiêu.
5. Xác nhận pháp lý: LGPL của Wine, redistribution Wine Staging/CrossOver, đăng ký thương hiệu.

## 9. Phân tích video demo OCua (Reels, 21 giây, 1468x954)

Nguồn: khung hình tách mỗi 2 giây (đã xem 5 trong 11 khung) và phiên âm giọng nói. Lời thoại duy nhất: người quay nói đây là demo chơi Pikachu, game họ hay chơi. Đây là suy luận từ hình ảnh, chưa có mã nguồn OCua để xác nhận.

**Những gì thấy**
- OCua là một app Mac có menu "Ocua". Cửa sổ chính chứa một "desktop Windows" với nền xanh, hình cửa sổ và gà trống (phong cách Việt), icon My Computer, Recycle Bin, thanh taskbar kiểu Windows với đồng hồ và khay hệ thống.
- File Explorer vẽ theo kiểu Windows 11 (sidebar Desktop/Downloads/Documents, đường dẫn `C:\users\tuyenhx\Desktop\Game Pikachu co dien\Pikachu`). Tên người dùng `tuyenhx` giống tên tài khoản Mac, có thể prefix dùng chung thư mục Desktop với Mac (suy đoán).
- Bấm đúp `Kawai2003` thì game mở thành **cửa sổ Mac riêng** (đèn đỏ/vàng/xanh của macOS, menu "Kawai2003 / Keyboard", có icon riêng trong Dock). Taskbar của desktop ảo cũng thêm một icon cho game. Đây là chế độ rootless của Wine (winemac.drv), không phải máy ảo có Coherence, vì khung cửa sổ là của Mac.
- Game chạy được: bảng ô Pikachu được ăn dần trong 7 giây (đồng hồ game 00:00:07). Menu game bị lỗi mã hóa ký tự (`ÌCÀ_(G)`), cho thấy vấn đề locale/codepage với game cũ của Trung Quốc/Đài Loan.
- Desktop có sẵn shortcut: TeamViewerQS, UltraViewer, UniKey, Garena, VTCZone, MISA SME 2026, thư mục `Old_Games`.

**Ý nghĩa cho DBox**
- Kiến trúc OCua gần giống DBox: desktop tự vẽ + Wine rootless + theo dõi cửa sổ để đưa lên taskbar/Dock. Khoảng cách nằm ở độ hoàn thiện (shell đẹp, Explorer Windows 11, shortcut app Việt sẵn), không phải ở công nghệ.
- Danh mục app là app cũ, nhẹ, kế toán, remote, game Việt. Không có game 3D nặng, nên không phụ thuộc D3DMetal. Điều này giảm rủi ro giấy phép ở mục 5.
- Điểm kiểm tra bắt buộc cho DBox: lỗi mã hóa ký tự (locale), app 32-bit cũ, tên người dùng/ổ C: khớp với Mac, và tiếng Việt (UniKey) chạy đúng với bàn phím Mac.

## 10. Phân tích hai video demo OCua còn lại (FC Online 53 giây, bản dựng 4 phút 40 giây)

Nguồn: khung hình mỗi 3 giây (đã xem 10 trong 46 khung) và phiên âm giọng nói bằng Whisper (nhiễu, nhiều chỗ nghe sai). Chỗ nào chỉ là suy luận thì ghi rõ.

**Lời của tác giả (đã làm sạch, ý chính)**
- "Cái này không phải là VM. Đây chỉ là một app làm cho giống VM."
- So với Parallels: khi chơi game, Parallels tốn gần 7 GB RAM, OCua tốn ít hơn nhiều. Tác giả cũng nói con số cài đặt khoảng 700 MB (nghe chưa chắc chắn).
- So với CrossOver (tác giả từng dùng): game cũ chạy chậm. Vào màn hình loading của một game mất khoảng 2 phút, có lúc 5 phút, còn OCua khoảng 20 giây. Cảnh game chạy đạt khoảng 60 fps.
- Đang làm để chạy FC Online (FIFA Online). Tác giả nói bản này render chưa tối ưu và vẫn còn lỗi nhỏ.

**Quan sát từ hình**
- Menu bar đổi tên theo cửa sổ đang focus: "Ocua" (desktop), "Wine" (cửa sổ launcher VTC), "Garena". Xác nhận engine là Wine.
- Nút thoát có hộp thoại: "Quit Ocua and close its Windows programs? Running now: mscorsvw.exe (2). Each program is asked to close first, so games and documents can save." Tức là thoát có kiểm soát: liệt kê tiến trình Windows còn chạy, yêu cầu từng chương trình đóng trước, rồi mới thoát.
- Thư mục build của tác giả: `Ocua.app` 18,3 MB, `Ocua-0.1.dmg` 206,8 MB, `engine-install.log` 83 KB, `build-app.log`, `icon.iconset`. App rất nhỏ và có bước cài engine riêng (log `engine-install`), nghĩa là Wine không nằm trong app mà được tải/cài về lần đầu chạy (suy luận).
- Taskbar của desktop ảo hiện icon của từng cửa sổ Windows đang chạy (Ocua, My Computer, rồi VTC launcher, game, Garena...). Mỗi cửa sổ Windows mở ra lại có icon riêng trong Dock Mac.
- Launcher VTC Mobile "Yulgang Origin VTC" (bản 1.3.0, 2025) hiện đúng giao diện, đăng nhập được, sau đó có popup "Security Update" của game. Launcher Garena chạy; game mở toàn màn hình, màn hình loading hiện cảnh báo giới hạn độ tuổi "chơi quá 180 phút một ngày...".
- Chưa thấy khung nào chứng minh trận FC Online chạy được hết (chỉ thấy tới màn hình loading). Cần xem lại video gốc nếu muốn chắc.

**Mô hình sản phẩm suy ra**
1. Cài một file `.dmg` nhỏ.
2. Lần đầu mở, app tự tải và cài engine Wine.
3. App mở một cửa sổ chứa desktop kiểu Windows (nền thương hiệu, My Computer, Recycle Bin, shortcut app).
4. Mỗi app/game Windows mở thành cửa sổ Mac riêng, có icon trong Dock và trong taskbar ảo.
5. Thoát app thì đóng lần lượt các chương trình Windows để không mất dữ liệu.
6. Bán mua một lần $29.99, dùng thử 14 ngày.
