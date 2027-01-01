<div align="center">

# 🐾 Cat Cursor Pet

**English** | [Tiếng Việt](README.vi.md)

[![Windows](https://img.shields.io/badge/Windows-10%20%7C%2011-0078D6?style=flat-square&logo=windows&logoColor=white)](https://github.com/thanhphu3495-hub/cat-Desktop-pet/releases/latest)
[![macOS](https://img.shields.io/badge/macOS-Apple%20Silicon%20M1--M4-000000?style=flat-square&logo=apple&logoColor=white)](https://github.com/thanhphu3495-hub/cat-Desktop-pet/releases/latest)
[![Rust](https://img.shields.io/badge/Rust-Native%20~1.4MB-DEA584?style=flat-square&logo=rust&logoColor=black)](#build-from-source)

[![License](https://img.shields.io/github/license/thanhphu3495-hub/cat-Desktop-pet?style=flat-square&color=22c55e)](LICENSE)
[![Release](https://img.shields.io/github/v/release/thanhphu3495-hub/cat-Desktop-pet?style=flat-square&color=3b82f6)](https://github.com/thanhphu3495-hub/cat-Desktop-pet/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/thanhphu3495-hub/cat-Desktop-pet/total?style=flat-square&color=16a34a)](https://github.com/thanhphu3495-hub/cat-Desktop-pet/releases)
[![Build](https://img.shields.io/github/actions/workflow/status/GOG1071/cat-cursor-linux-focus/release.yml?style=flat-square&label=build)](https://github.com/GOG1071/cat-cursor-linux-focus/actions)

</div>

<p align="center">
  <img src="docs/demo.gif" alt="Cat Cursor Pet — Live 3D Review Demo" width="760" />
  <br />
  <sub><em>100% code-rendered from the real 3D engine — <a href="docs/CatCursorPet_Review.mp4">Watch 1280×720 HD MP4 with real cat SFX</a></em></sub>
</p>

| The original 12 cats | Quick Control Panel |
| :---: | :---: |
| <img src="docs/preview.png" alt="12 Procedural 3D Cats" width="560" /> | <img src="docs/panel.png" alt="Quick Control Panel" width="230" /> |

**Cat Cursor Pet** is an ultra-lightweight **Rust Native** (~1.4 MB) procedural 3D desktop companion for **Windows 10/11** and **macOS Apple Silicon (M1–M4)**. A lively 3D cat follows your cursor seamlessly across multiple monitors, stretches out to carry files & folders with you on top of OS drag previews, plays with a 3D physics yarn ball without clicking through to windows underneath, and stays completely out of your way while you work.

---

## 🐈 Many cats, one app

<p align="center">
  <img src="docs/multi-cats.gif" alt="8 cats roaming one 4K screen, with live resource use" width="760" />
</p>

Eight cats roaming one 4K screen. All cats share one overlay, so each extra cat costs little. The numbers in the corner were sampled every second during a 30-second recording and cover the whole app (main process, overlay helper and its web view):

| CPU | RAM | GPU | VRAM |
| :---: | :---: | :---: | :---: |
| ~85% of one core | ~830 MB | ~4% | ~595 MB |

<details>
<summary>Test machine and conditions</summary>

| | |
| :--- | :--- |
| **CPU** | Intel Core i5-14600KF (14 cores, 20 threads) |
| **GPU** | NVIDIA GeForce RTX 4070 SUPER 12 GB, driver 620.85 |
| **RAM** | 64 GB |
| **OS** | Omarchy (Arch Linux), kernel 7.3, Hyprland 0.57 on Wayland |
| **Libraries** | WebKitGTK 6.0 2.54, GTK 4.24 |
| **App** | Cat Cursor Pet 2.1.1, Linux build with the GTK4 overlay |
| **Screen** | the cats ran on a 3840×2160 160 Hz monitor; a second 5120×2160 120 Hz monitor was connected but had no cats |
| **Settings** | 8 cats, all on Roam, size 160%, frame rate capped at 60 fps, renderer OpenGL, sound off |
| **During the test** | the cats roamed and met each other on their own, with no mouse input; a screen recorder (gpu-screen-recorder) was running, and its own use is not in the numbers |
| **How it was measured** | CPU from `/proc` for every process of the app, RAM as PSS (shared memory counted once), GPU and VRAM per process from `nvidia-smi pmon` |

CPU is a share of one core: 85% is about 4% of this 20-thread CPU. RAM was measured after the app had run for about 10 minutes. Results on other machines, desktops and screen sizes will differ; the overlay redraws the whole screen, so a smaller screen costs less.

</details>

Lower the frame rate in the panel (30 fps) to roughly halve the CPU use.

## 🤝 Cats meet each other

<p align="center">
  <img src="docs/cat-greeting.gif" alt="Two cats greet each other with a meow and a nuzzle, while a third lies down next to a sleeping cat" width="600" />
</p>

Cats on **Roam** notice each other. Now and then one walks over to another and they:

- **Greet**: nose to nose, a meow, then a nuzzle with hearts (or a quick groom).
- **Play-fight**: face off and swat in turns.
- **Chase**: one runs, the other gives chase.
- **Pounce**: one crouches, wiggles and leaps at the other.
- **Steal the yarn**: one swats away the ball another cat is going for.
- **Nap together**: a sleepy cat lies down next to one that is already asleep.

They also walk around each other instead of through each other, and the yarn balls bump into each other. In the clip above, the galaxy cat and the calico greet, and the Siamese curls up beside the sleeping kitsune.

## 🧘 More ways to sit and stretch

<p align="center">
  <img src="docs/new-poses.png" alt="The five ways to sit and the four stretches, each from several angles" width="760" />
</p>

Each time a cat sits down it picks one of five ways to sit:

- **Classic**: the original sit.
- **Tall and alert**: chest up, ears forward, looking one way, then the other.
- **Loaf**: legs tucked out of sight, tail wrapped round, a slow blink.
- **Lazy hip-sit**: slumped on one hip, a hind leg out in front.
- **Curious head tilt**: tilts its head one way, then the other.

A held stretch (the wake-up stretch on Roam, or `Ctrl + 4`) is now one of four: the front stretch, a tall tail-up **back arch**, a **hind-leg stretch** that pushes each back leg out in turn, or a **yawn**.

Resting cats can face either side of the screen, with the pose mirrored so the face still shows. They keep facing the same way while they sit, groom or nuzzle, and stand up first when they want to turn.

## 🆕 10 new cats

<p align="center">
  <img src="docs/new-cats.png" alt="The 10 new cats: Siamese, Maine Coon, Russian Blue, Tortoiseshell, Sakura Fold, Aurora Galaxy, Golden Kitsune, Ginger Tuxedo, Silver Tabby, Chocolate" width="760" />
</p>

| Cat | Look |
| :--- | :--- |
| **Siamese** | cream with a dark face, ears and tail tip, blue eyes |
| **Maine Coon** | big brown tabby with a chest ruff and a fluffy tail |
| **Russian Blue** | blue grey with green eyes |
| **Tortoiseshell** | dark brown with orange and gold patches |
| **Sakura Fold** | lilac white with folded ears and a fluffy tail |
| **Aurora Galaxy** | dark teal with a green and purple nebula |
| **Golden Kitsune** | gold twin-tailed fox cat |
| **Ginger Tuxedo** | orange with a white bib and paws |
| **Silver Tabby** | light grey with dark stripes |
| **Chocolate** | chubby solid brown with round ears |

Pick them in the panel under **3D breeds** and **Classic coats**, or cycle with `Ctrl + 6`.

---

## ⬇️ Download

Download the latest pre-built binaries directly from **[Releases](https://github.com/GOG1071/cat-cursor-linux-focus/releases/latest)**:

| Platform | Package | Size | Quick Start |
| :--- | :--- | :---: | :--- |
| **Windows 10 / 11 (x64)** | [`CatCursorPet-Windows-x64.zip`](https://github.com/GOG1071/cat-cursor-linux-focus/releases/latest) | **~800 KB** | Extract → double-click **`CatCursorPet.exe`** (zero runtime install needed) |
| **macOS Apple Silicon (M1–M4)** | [`CatCursorPet-macOS-M4.dmg`](https://github.com/GOG1071/cat-cursor-linux-focus/releases/latest) | **~2 MB** | Open `.dmg` → drag **`CatCursorPet.app`** into **Applications** |
| **Ubuntu 24.04+ / Debian-based (x64)** | [`cat-cursor-pet_*_amd64.deb`](https://github.com/GOG1071/cat-cursor-linux-focus/releases/latest) | **~2 MB** | `sudo apt install ./cat-cursor-pet_*_amd64.deb` → open **Cat Cursor Pet** from the app launcher |
| **Arch / Omarchy (x64)** | [`cat-cursor-pet-*.pkg.tar.zst`](https://github.com/GOG1071/cat-cursor-linux-focus/releases/latest) | **~2 MB** | `sudo pacman -U cat-cursor-pet-*.pkg.tar.zst` → open **Cat Cursor Pet** from the app launcher |

> 🐧 **Linux:** the packages also install a rule that lets the desktop user read mice; log out and back in once so the cat reacts to clicks and scrolling. Cursor following works on Hyprland, KDE Plasma (Wayland) and X11; on other Wayland desktops such as GNOME the cat roams on its own.

> 💡 **First run on macOS (M1–M4):**
> 1. Right-click `CatCursorPet.app` → **Open** (or *System Settings → Privacy & Security → Open Anyway*).
> 2. Grant **Accessibility** permission once (*System Settings → Privacy & Security → Accessibility → CatCursorPet*) to enable global clicks, trackpad rolling, Finder drag stretch, yarn click-blocking, and `Ctrl + 1..9` hotkeys.

### 🔄 Updating

Open the control panel and press **Check for updates**; if a newer version exists, **Update to vX** installs it and restarts the cat, with no browser needed. Linux packages are installed through `pkexec` (a normal password prompt), Windows and macOS replace the app in place, and a source checkout runs `git pull --ff-only` + `cargo build --release` (it refuses if the work tree has uncommitted changes).

---

## 📱 Android

The cats also walk on top of your other apps on an Android phone (Android 8.0 or newer, arm64 or x86_64). Same Rust cat engine, same coats and sounds as the desktop pet.

**Install.** Release APKs (`CatCursorPet-Android-<version>.apk`) are not attached to releases yet. Until they are, build the debug APK from a clone and install it with `adb install`:

```bash
# needs the Android SDK (ANDROID_HOME), NDK from android/gradle.properties, rust 1.100.1 + cargo-ndk
bash android/ci/build-debug.sh        # -> android/app/build/outputs/apk/debug/app-debug.apk
adb install -r android/app/build/outputs/apk/debug/app-debug.apk
```

**Two permissions.**
1. **Display over other apps**: open *Cat Cursor Pet*, tap **Allow**, switch it on in Android's page and go back. Without it **Start cats** stays disabled.
2. **Notifications** (Android 13+): asked on the first **Start cats**. The "Cats are out" notification holds **Play**, **Hide**/**Show** and **Stop**; without it you stop the cats from the app.

**Use it.** Tap **Start cats** and leave the app; the cat roams over the home screen and every app. Touches outside a cat's or a yarn ball's box go to the app below. Tap a cat to make it react, long-press to make it purr, drag the yarn ball and the cat chases it, long-press the ball to toss it.

**Play mode** (**Play** in the notification, or a double tap on a cat): an invisible layer covers the screen and the cats follow your finger anywhere; the app below gets no touches. It ends on the **Stop playing** chip or after 8 s without a touch.

**What Android does not allow.** An app never sees touches made in other apps, so outside play mode the cats follow your finger only during a drag that starts on a cat or the yarn ball. The cats do not come back after the phone restarts or Android closes the app: tap **Start cats** again. Android shows one cat (extra cats are off until the render cost is re-measured), and the desktop-only settings (renderer, monitor, hotkeys, cursor offset, VRM pet, click ripples, toasts) are not there. Google Play publishing is not part of this build.

---

## ✨ Features

- **Ultra-Light Rust Native Host (~1.4 MB, ~20 MB RAM)**: Embeds the full 3D engine, MP3 sound effects, 12 tray icons, and native Win32 / CoreGraphics input hooks into a single lightweight binary — **zero cursor stutter** even on 1000Hz gaming mice.
- **22 Procedural 3D Cats** with depth-tested 3D neck-wrapped collars & gravity-anchored bells that stay locked across every turn and curled sleep pose:
  - **6 Custom 3D-Morphed Breeds**: *Twin-Tail Kitsune* (tall fox ears + independent twin fluffy tails), *Scottish Fold Mochi* (drooping folded ears + back sakura blossom), *Bobtail Calico* (Japanese pom-pom bobtail), *Fluffy Ragdoll* (3D chest ruff + sapphire eyes), *Chubby Shorthair* (round plush cheeks & thick tail), and *Starlight Galaxy* (long spirit ears + crescent moon & nebula).
  - **6 Classic Coats**: *Black, Orange Tabby, Snow White, Smoke Grey, Cream, and Tuxedo*.
  - **10 new cats**: *Siamese, Maine Coon, Russian Blue, Tortoiseshell, Sakura Fold, Aurora Galaxy, Golden Kitsune, Ginger Tuxedo, Silver Tabby and Chocolate* (see [10 new cats](#-10-new-cats)).
- **Interactive File / Folder Dragging**: Hold left-click to drag any file, folder, or window — the cat stretches its front paws right onto it while automatically elevating above OS drag previews (`SysDragImage` on Windows / `CGScreenSaverWindowLevel` on macOS).
- **Non-Pass-Through 3D Yarn Ball**: Left-click & drag the yarn ball directly without accidentally clicking apps underneath (clicks on the yarn hitbox are swallowed natively at the OS hook level); right-click the yarn to kick it playfully.
- **Seamless Multi-Monitor & Anti-Flicker**: Walks freely across multi-monitor setups (and macOS Spaces / fullscreen apps), passes all scrolls & scrollbar drags cleanly, and locks `sRGB` to prevent Windows 11 HDR/MPO brightness flicker.
- **Quick Control Panel**: Click the cat icon in your Windows System Tray or macOS Menu Bar to switch breeds, resize (`65%–200%`), toggle sounds, spawn `+1 Extra Cat`, or enable Launch at Startup.

---

## 🎮 Sandbox and Story

**Sandbox** is the app as it always was. **Story** adds needs (food, water, sleep, happiness), cash and gems that fall from the
sky, a shop and rare breeding. Switch in the quick panel. Story mode: Linux native renderer only for now. Rules and balance: [docs/story-mode.md](docs/story-mode.md).

---

## ⌨️ Global Hotkeys (`Ctrl + 1..9`)

| Hotkey | Action | Hotkey | Action |
| :---: | :--- | :---: | :--- |
| **`Ctrl + 1`** | **Meow!** (with comic bubble) | **`Ctrl + 6`** | Cycle through all 22 cats |
| **`Ctrl + 2`** | Purr & spin with floating hearts | **`Ctrl + 7`** | Switch mode (*Follow / Free Roam / Sleep*) |
| **`Ctrl + 3`** | Dizzy spin-fall | **`Ctrl + 8`** | Toggle forehead **Loading** spinner |
| **`Ctrl + 4`** | Long stretch | **`Ctrl + 9`** | Hide / Show cat |
| **`Ctrl + 5`** | Toss a fresh yarn ball | *(Optional)* | Switchable to `Ctrl + Alt + 1..9` in QuickPanel |

---

## 🛠️ Build from Source

```bash
# Windows 10 / 11 (x64)
cd rust
cargo build --release

# macOS Apple Silicon (M1–M4) — builds signed CatCursorPet.app & CatCursorPet-macOS-M4.dmg
sh BUILD_MACBOOK_M4.command
```

### 🐧 Linux (Wayland + X11)

```bash
# Arch / Omarchy
sudo pacman -S --needed webkit2gtk-4.1 gtk3 gtk-layer-shell webkitgtk-6.0 gtk4 gtk4-layer-shell libayatana-appindicator gst-plugins-good libpulse
# ...or build and install it as a package from this clone: cd packaging/linux && makepkg -si
# Debian / Ubuntu 24.04
sudo apt install libwebkit2gtk-4.1-dev libgtk-3-dev libgtk-layer-shell-dev libwebkitgtk-6.0-dev libgtk-4-dev libgtk4-layer-shell-dev libayatana-appindicator3-dev libx11-dev gstreamer1.0-plugins-good pulseaudio-utils
# Ubuntu 24.04 has no libgtk4-layer-shell-dev: drop it there and run packaging/linux/build-deb.sh, which builds it and makes a .deb

cd rust && cargo build --release      # builds CatCursorPet, CatCursorPetOverlay and CatCursorPetNative
./target/release/CatCursorPet          # --show-panel opens the control panel (also when already running)
```

- **Overlay process (Wayland)**: by default the cat is drawn by `CatCursorPetNative`, a helper that paints it itself over `wlr-layer-shell` with no web view, so there is no `WebKitWebProcess` behind the overlay (the control panel still has its own web view). The app starts it from its own folder (keep all three binaries together). It needs the Vulkan loader at runtime (`vulkan-icd-loader` on Arch, `libvulkan1` on Debian/Ubuntu). If the native helper cannot start or stops, the app logs the exit code, then restarts the overlay once with `CatCursorPetOverlay` (GTK4 + WebKit 6) for the rest of the session, then with the GTK3 overlay; each step shows a toast and is never silent. A VRM pet, and X11 or GNOME (GTK3 overlay), do not use the native helper. **Frame rate** and **Renderer** (Native / OpenGL / Vulkan / Software / GTK3, applied at once) are in the control panel; OpenGL, Vulkan and Software choose the GTK4 + WebKit helper's GSK renderer. The CPU, RAM and GPU table above was measured with the WebKit helper (GTK4 + WebKit 6) and is not yet re-measured for the native one.

- **Wayland**: the cat is a `wlr-layer-shell` overlay surface (namespace `cat-cursor-pet`); the control panel is a normal floating window you can drag by its header. Wayland gives apps no global cursor, so cursor following uses the **Hyprland** IPC socket, or on **KDE Plasma** a small KWin script the app loads (it reports the cursor over D-Bus and is removed on quit); on other Wayland compositors (GNOME, …) the cat roams on its own. In "All monitors" mode the cat hops to whichever monitor the cursor is on.
- **X11**: one always-on-top window spans every monitor; cursor and mouse buttons come from `XQueryPointer`, so drag-stretch works too.
- **Yarn ball**: the overlay only takes clicks on the yarn, so you can grab it (left) or kick it (right) directly. Clicks everywhere else go to the apps underneath.
- **Hotkeys**: Wayland has no global key grabs, so bind `CatCursorPet --action N` in your compositor (`1`–`9` = the `Ctrl + 1..9` actions, `0` = quit). `CatCursorPet --show-panel` opens the control panel, closes it if it has focus, and starts the app if it is not running:

  ```ini
  # hyprland.conf
  bind = SUPER ALT, 1, exec, CatCursorPet --action 1
  bind = SUPER ALT, 5, exec, CatCursorPet --action 5
  bind = SUPER ALT, C, exec, CatCursorPet --show-panel
  ```

  On Hyprland the control panel has an **Add Super+Alt+C shortcut to Hyprland** button that writes this binding for you (Omarchy's `bindings.lua` or `hyprland.conf`, with a backup, skipping it if the keys are taken) and reloads Hyprland.
- The tray icon (StatusNotifierItem) opens a menu with **Open panel**; settings and `vrm/` live in `~/.local/share/CatCursorPet/`, and *Launch at startup* writes `~/.config/autostart/cat-cursor-pet.desktop`.
- **Clicks & scroll on Wayland**: no compositor exposes global mouse buttons, so the app reads mice from `/dev/input` (mice only, never keyboards). Give the logged-in user access to mouse devices once:

  ```bash
  echo 'SUBSYSTEM=="input", KERNEL=="event*", ENV{ID_INPUT_MOUSE}=="1", TAG+="uaccess"' | sudo tee /etc/udev/rules.d/70-cat-cursor-pet-mouse.rules
  sudo udevadm control --reload && sudo udevadm trigger --subsystem-match=input
  ```
  Without it the cat still follows the cursor, but only reacts to clicks on the yarn ball.
- **Roam mode** stays on the monitor it is on; only *Follow* hops between monitors with the cursor.

---

## ⭐ Star History

[![Star History Chart](https://api.star-history.com/svg?repos=thanhphu3495-hub/cat-Desktop-pet&type=Date)](https://star-history.com/#thanhphu3495-hub/cat-Desktop-pet&Date)

## 📄 License

Cat Cursor Pet is open source under the [MIT License](LICENSE).

## VRM crawler pet (experimental)

Drop any `.vrm` model into `data/vrm/` (next to the exe), open the quick panel and pick **Pet type -> VRM (4-leg crawl)** plus the model. The character crawls on all fours after your cursor with a procedural trot gait - no animation files needed. Models are never bundled; you supply your own.

