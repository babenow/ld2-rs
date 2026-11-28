#!/usr/bin/env bash
# MACOS_BUNDLE: собрать ld2.app (release) из уже собранного бинаря.
#
# Зачем: на macOS голый `ld2-gpui` из терминала — не приложение: нет
# Dock-иконки, CFBundleIdentifier и Launch Services (двойной клик из
# Finder не работает). .app-bundle решает это; на Windows аналог —
# подсистема windows (см. `windows_subsystem` в src/main.rs).
#
# Использование (после `cargo build --release -p ld2-client`):
#   scripts/package-macos.sh                 # → target/release/bundle/osx/ld2.app
#   APP=ld2.app scripts/package-macos.sh     # свой путь (так делает CI)
#   BIN=universal-ld2-gpui scripts/package-macos.sh   # universal (lipo)
#   VER=1.2.3 scripts/package-macos.sh       # переопределить версию
#
# Это fallback без сторонних инструментов; при установленном cargo-bundle
# тот же результат даёт `cargo bundle --release --bin ld2-gpui` (метаданные
# — `[package.metadata.bundle]` в crates/ld2-client/Cargo.toml).
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"

APP="${APP:-target/release/bundle/osx/ld2.app}"
BIN="${BIN:-target/release/ld2-gpui}"
ICON="crates/ld2-client/assets/icons/icon.icns"
BUNDLE_ID="ru.ld2.client"

if [ ! -f "$BIN" ]; then
    echo "нет $BIN — сначала: cargo build --release -p ld2-client" >&2
    exit 1
fi
if [ ! -f "$ICON" ]; then
    echo "нет $ICON — сгенерировать: scripts/make-icons.sh (на macOS)" >&2
    exit 1
fi

# Версия — workspace.package (первый `version =` в корневом Cargo.toml).
if [ -z "${VER:-}" ]; then
    VER="$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -n 1)"
fi
if [ -z "$VER" ]; then
    echo "не удалось определить версию (задайте VER=…)" >&2
    exit 1
fi

rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp "$BIN" "$APP/Contents/MacOS/ld2-gpui"
chmod +x "$APP/Contents/MacOS/ld2-gpui"
cp "$ICON" "$APP/Contents/Resources/icon.icns"

cat > "$APP/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleDevelopmentRegion</key><string>ru</string>
  <key>CFBundleExecutable</key><string>ld2-gpui</string>
  <key>CFBundleIconFile</key><string>icon</string>
  <key>CFBundleIdentifier</key><string>${BUNDLE_ID}</string>
  <key>CFBundleInfoDictionaryVersion</key><string>6.0</string>
  <key>CFBundleName</key><string>ld2</string>
  <key>CFBundleDisplayName</key><string>Likedimion</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>${VER}</string>
  <key>CFBundleVersion</key><string>${VER}</string>
  <key>LSApplicationCategoryType</key><string>public.app-category.role-playing-games</string>
  <key>LSMinimumSystemVersion</key><string>12.0</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSPrincipalClass</key><string>NSApplication</string>
</dict>
</plist>
EOF

# ad-hoc подпись: без неё Gatekeeper ругается сильнее; для публичного
# релиза нужен Developer ID + notarization (секреты CI, §12).
if command -v codesign >/dev/null 2>&1; then
    codesign --force --sign - "$APP" >/dev/null 2>&1 || \
        echo "codesign (ad-hoc) не удался — bundle всё равно собран" >&2
fi

echo "готово: $APP (v$VER)"
