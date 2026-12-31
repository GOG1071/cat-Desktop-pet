<div align="center">

# 🐾 Cat Cursor Pet

[English](README.md) | **Tiếng Việt**

[![Windows](https://img.shields.io/badge/Windows-10%20%7C%2011-0078D6?style=flat-square&logo=windows&logoColor=white)](https://github.com/thanhphu3495-hub/cat-Desktop-pet/releases/latest)
[![macOS](https://img.shields.io/badge/macOS-Apple%20Silicon%20M1--M4-000000?style=flat-square&logo=apple&logoColor=white)](https://github.com/thanhphu3495-hub/cat-Desktop-pet/releases/latest)
[![Rust](https://img.shields.io/badge/Rust-Native%20~1.4MB-DEA584?style=flat-square&logo=rust&logoColor=black)](#t%E1%BB%B1-bi%C3%AAn-d%E1%BB%8Bch-t%E1%BB%AB-m%C3%A3-ngu%E1%BB%93n)

[![License](https://img.shields.io/github/license/thanhphu3495-hub/cat-Desktop-pet?style=flat-square&color=22c55e)](LICENSE)
[![Release](https://img.shields.io/github/v/release/thanhphu3495-hub/cat-Desktop-pet?style=flat-square&color=3b82f6)](https://github.com/thanhphu3495-hub/cat-Desktop-pet/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/thanhphu3495-hub/cat-Desktop-pet/total?style=flat-square&color=16a34a)](https://github.com/thanhphu3495-hub/cat-Desktop-pet/releases)

</div>

<p align="center">
  <img src="docs/demo.gif" alt="Cat Cursor Pet — Video Review 3D" width="760" />
  <br />
  <sub><em>Render 100% bằng code từ engine 3D thật — <a href="docs/CatCursorPet_Review.mp4">Xem bản MP4 HD 1280×720 có tiếng mèo thật</a></em></sub>
</p>

| 12 Bé Mèo 3D (6 Dáng Mới + 6 Màu Gốc) | Bảng Điều Khiển Nhanh (QuickPanel) |
| :---: | :---: |
| <img src="docs/preview.png" alt="12 bé mèo 3D" width="560" /> | <img src="docs/panel.png" alt="QuickPanel" width="230" /> |

**Cat Cursor Pet** là chú mèo 3D tương tác siêu nhẹ viết bằng **Rust Native (~1.4 MB, ~20 MB RAM)** cho **Windows 10/11** và **macOS Apple Silicon (M1–M4)**.

## ⬇️ Tải về & Cài đặt

Tải bản cài đặt mới nhất tại **[Releases](https://github.com/thanhphu3495-hub/cat-Desktop-pet/releases/latest)**:

| Nền tảng | File tải về | Dung lượng | Hướng dẫn mở |
| :--- | :--- | :---: | :--- |
| **Windows 10 / 11 (x64)** | [`CatCursorPet-Windows-x64.zip`](https://github.com/thanhphu3495-hub/cat-Desktop-pet/releases/latest) | **~800 KB** | Giải nén → bấm đúp **`CatCursorPet.exe`** |
| **macOS Apple Silicon (M1–M4)** | [`CatCursorPet-macOS-M4.dmg`](https://github.com/thanhphu3495-hub/cat-Desktop-pet/releases/latest) | **~2 MB** | Mở `.dmg` → kéo **`CatCursorPet.app`** vào **Applications** |

## 📱 Android

Bé mèo cũng đi trên các ứng dụng khác của điện thoại Android (Android 8.0 trở lên, arm64 hoặc x86_64). Cùng bộ máy mèo Rust, cùng bộ lông và âm thanh như bản máy tính.

**Cài đặt.** Chưa có APK đính kèm trong bản phát hành (`CatCursorPet-Android-<version>.apk`). Hiện tại hãy tự build APK debug từ bản clone rồi cài bằng `adb install`:

```bash
# cần Android SDK (ANDROID_HOME), NDK trong android/gradle.properties, rust 1.100.1 + cargo-ndk
bash android/ci/build-debug.sh        # -> android/app/build/outputs/apk/debug/app-debug.apk
adb install -r android/app/build/outputs/apk/debug/app-debug.apk
```

**Hai quyền.**
1. **Hiển thị trên các ứng dụng khác**: mở *Cat Cursor Pet*, bấm **Allow**, bật công tắc trong trang của Android rồi quay lại. Chưa bật thì nút **Start cats** bị khóa.
2. **Thông báo** (Android 13+): hỏi ở lần **Start cats** đầu tiên. Thông báo "Cats are out" có **Play**, **Hide**/**Show** và **Stop**; không có thông báo thì bạn dừng mèo ngay trong ứng dụng.

**Dùng.** Bấm **Start cats** rồi thoát ứng dụng; mèo đi trên màn hình chính và mọi ứng dụng. Chạm ngoài khung của mèo hoặc cuộn len thì ứng dụng bên dưới nhận chạm như bình thường. Chạm mèo để nó phản ứng, nhấn giữ để nó gừ, kéo cuộn len để mèo đuổi theo, nhấn giữ cuộn len để ném.

**Chế độ Play** (**Play** trong thông báo, hoặc chạm đúp vào mèo): một lớp trong suốt phủ màn hình, mèo chạy theo ngón tay ở mọi nơi; ứng dụng bên dưới không nhận chạm. Kết thúc khi bấm **Stop playing** hoặc sau 8 giây không chạm.

**Android không cho phép.** Một ứng dụng không bao giờ thấy chạm xảy ra trong ứng dụng khác, nên ngoài chế độ Play mèo chỉ theo ngón tay khi bạn kéo bắt đầu từ mèo hoặc cuộn len. Mèo không tự quay lại sau khi khởi động lại máy hoặc khi Android đóng ứng dụng: bấm **Start cats** lần nữa. Android hiện một bé mèo (mèo phụ tắt cho tới khi đo lại chi phí vẽ), và các cài đặt chỉ có trên máy tính (renderer, màn hình, phím tắt, độ lệch con trỏ, pet VRM, gợn sóng khi click, toast) không có. Chưa đăng lên Google Play.

---

## ⌨️ Phím tắt toàn cục (`Ctrl + 1..9`)

`1` Meow! · `2` Gừ thả tim · `3` Chóng mặt · `4` Vươn vai · `5` Ném cuộn len · `6` Đổi 12 bé mèo · `7` Đổi chế độ (Theo chuột / Tự đi / Ngủ Zzz) · `8` Loading · `9` Ẩn/Hiện bé mèo.

## 🐧 Linux (Wayland)

Mặc định, trên Wayland (wlroots, KDE) bé mèo được vẽ bởi `CatCursorPetNative`, một tiến trình tự vẽ, không có web view (cần `vulkan-icd-loader` trên Arch hoặc `libvulkan1` trên Debian/Ubuntu). Nếu tiến trình này không khởi động được hoặc bị dừng, app ghi log mã thoát rồi tự chuyển sang `CatCursorPetOverlay` (GTK4 + WebKit 6), sau đó sang overlay GTK3, và luôn hiện thông báo. Mục **Renderer** trong panel: Native / OpenGL / Vulkan / Software / GTK3. Bảng CPU ở bản tiếng Anh đo bằng bản WebKit, chưa đo lại cho bản native.

## 📄 License

[MIT License](LICENSE)

## Pet VRM bò bốn chân (thử nghiệm)

Bỏ file `.vrm` vào `data/vrm/` (cạnh file exe), mở panel nhanh rồi chọn **Loại pet -> VRM bò 4 chân** và model. Nhân vật sẽ bò bằng bốn chân đuổi theo con trỏ với dáng đi thủ tục, không cần file animation. App không kèm sẵn model nào, anh tự thêm model của mình.

