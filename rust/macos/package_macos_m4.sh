#!/usr/bin/env bash
# Build & Package CatCursorPet for macOS Apple Silicon (M1 / M2 / M3 / M4 — aarch64-apple-darwin)
# Produces: dist/CatCursorPet.app AND dist/CatCursorPet-macOS-M4.dmg (~2-3 MB!)
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
RUST_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
ROOT_DIR="$(cd "$RUST_DIR/.." && pwd)"
OUT_DIR="$ROOT_DIR/dist_macos"
APP_BUNDLE="$OUT_DIR/CatCursorPet.app"
DMG_PATH="$OUT_DIR/CatCursorPet-macOS-M4.dmg"

echo "============================================================"
echo "  Cat Cursor Pet — Native macOS Apple Silicon (M4) Builder"
echo "============================================================"

# 1. Auto-install Rust toolchain if missing on target MacBook
if ! command -v cargo >/dev/null 2>&1; then
  echo "[1/5] Installing Rust toolchain (rustup)..."
  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --default-toolchain stable
  source "$HOME/.cargo/env"
fi

rustup target add aarch64-apple-darwin >/dev/null 2>&1 || true

# 2. Compile native ARM64 release binary (optimized for Apple Silicon M4)
echo "[2/5] Compiling native ARM64 (aarch64-apple-darwin) release binary..."
cd "$RUST_DIR"
cargo build --release --target aarch64-apple-darwin

BIN_PATH="$RUST_DIR/target/aarch64-apple-darwin/release/CatCursorPet"
if [ ! -f "$BIN_PATH" ]; then
  BIN_PATH="${CARGO_TARGET_DIR:-$RUST_DIR/target}/aarch64-apple-darwin/release/CatCursorPet"
fi

# 3. Assemble macOS .app bundle
echo "[3/5] Creating CatCursorPet.app bundle..."
rm -rf "$OUT_DIR"
mkdir -p "$APP_BUNDLE/Contents/MacOS" "$APP_BUNDLE/Contents/Resources"
cp "$BIN_PATH" "$APP_BUNDLE/Contents/MacOS/CatCursorPet"
chmod +x "$APP_BUNDLE/Contents/MacOS/CatCursorPet"

# Build AppIcon.icns from our embedded Kitsune icon using built-in macOS sips + iconutil
ICON_SRC="$ROOT_DIR/electron/cat-icon-kitsune.png"
if [ -f "$ICON_SRC" ] && command -v sips >/dev/null 2>&1 && command -v iconutil >/dev/null 2>&1; then
  ICONSET="$OUT_DIR/AppIcon.iconset"
  mkdir -p "$ICONSET"
  for sz in 16 32 64 128 256 512; do
    sips -z $sz $sz "$ICON_SRC" --out "$ICONSET/icon_${sz}x${sz}.png" >/dev/null
    sz2=$((sz * 2))
    sips -z $sz2 $sz2 "$ICON_SRC" --out "$ICONSET/icon_${sz}x${sz}@2x.png" >/dev/null
  done
  iconutil -c icns "$ICONSET" -o "$APP_BUNDLE/Contents/Resources/AppIcon.icns"
  rm -rf "$ICONSET"
fi

# Version from Cargo.toml (2.2.0 -> build 220), so the app never reports a stale version.
APP_VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' "$RUST_DIR/Cargo.toml" | head -1)"
APP_BUILD="${APP_VERSION//./}"
cat > "$APP_BUNDLE/Contents/Info.plist" << EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleDevelopmentRegion</key>
  <string>vi</string>
  <key>CFBundleDisplayName</key>
  <string>Cat Cursor Pet</string>
  <key>CFBundleExecutable</key>
  <string>CatCursorPet</string>
  <key>CFBundleIconFile</key>
  <string>AppIcon</string>
  <key>CFBundleIdentifier</key>
  <string>com.eni.catcursorpet</string>
  <key>CFBundleInfoDictionaryVersion</key>
  <string>6.0</string>
  <key>CFBundleName</key>
  <string>Cat Cursor Pet</string>
  <key>CFBundlePackageType</key>
  <string>APPL</string>
  <key>CFBundleShortVersionString</key>
  <string>${APP_VERSION}</string>
  <key>CFBundleVersion</key>
  <string>${APP_BUILD}</string>
  <key>LSMinimumSystemVersion</key>
  <string>13.0</string>
  <key>LSUIElement</key>
  <true/>
  <key>NSHighResolutionCapable</key>
  <true/>
  <key>NSAppTransportSecurity</key>
  <dict>
    <key>NSAllowsArbitraryLoads</key>
    <true/>
  </dict>
</dict>
</plist>
EOF

# 4. Ad-hoc sign bundle (required on Apple Silicon M1/M2/M3/M4!)
echo "[4/5] Ad-hoc signing ARM64 app bundle..."
codesign --force --deep --sign - "$APP_BUNDLE"

# 5. Create drag-to-Applications .dmg installer
echo "[5/5] Building $DMG_PATH..."
DMG_STAGE="$OUT_DIR/dmg_stage"
mkdir -p "$DMG_STAGE"
cp -R "$APP_BUNDLE" "$DMG_STAGE/"
ln -s /Applications "$DMG_STAGE/Applications"

cat > "$DMG_STAGE/HUONG_DAN_MACBOOK_M4.txt" << 'EOF'
======================================================
  CAT CURSOR PET — MACBOOK APPLE SILICON (M1–M4)
======================================================

1. CAI DAT:
   - Keo "CatCursorPet.app" tha vao thu muc "Applications".
   - Lan dau mo: Chuot phai -> Open (hoac System Settings -> Privacy & Security -> Open Anyway).
   - Cap quyen Accessibility 1 lan duy nhat (System Settings -> Privacy & Security -> Accessibility -> bat CatCursorPet)
     de be meo bat duoc click, keo file, cuon trackpad va phim tat Ctrl+1..9.

2. DIEU KHIEN NHANH:
   - Bam icon chu meo tren thanh Menu Bar goc tren ben phai de chon 12 be meo 3D,
     chinh kich thuoc, bat am thanh, chon da man hinh...
   - Keo tha qua bong len bang chuot trai (khong click nham cua so ben duoi).
   - Nhan giu chuot trai keo file/thu muc: be meo vuon nguoi om keo theo!
   - Phim tat toan cuc: Ctrl + 1..9 (Meow, Gu tim, Chong mat, Vuon vai, Nem len, Doi meo, Doi mode, Loading, An/Hien).
EOF

hdiutil create -volname "Cat Cursor Pet (M4)" -srcfolder "$DMG_STAGE" -ov -format UDZO "$DMG_PATH" >/dev/null
rm -rf "$DMG_STAGE"

echo ""
echo "============================================================"
echo "  DONE! macOS Apple Silicon M4 Build Complete:"
echo "  App : $APP_BUNDLE"
echo "  DMG : $DMG_PATH ($(du -h "$DMG_PATH" | cut -f1))"
echo "============================================================"
