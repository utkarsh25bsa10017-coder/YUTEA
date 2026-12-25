#!/usr/bin/env bash
# Build YUTEA.app into ./dist.
#   scripts/bundle-macos.sh              # for this Mac's CPU
#   UNIVERSAL=1 scripts/bundle-macos.sh  # Apple Silicon + Intel in one app
set -euo pipefail
cd "$(dirname "$0")/.."

if ! xcode-select -p >/dev/null 2>&1; then
  echo "Xcode Command Line Tools are missing. Run:  xcode-select --install"
  exit 1
fi
if ! command -v cargo >/dev/null && [[ -f "$HOME/.cargo/env" ]]; then
  source "$HOME/.cargo/env"
fi
if ! command -v cargo >/dev/null; then
  echo "Rust is not installed. Install it, then run this script again:"
  echo "  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y"
  echo "  source \"\$HOME/.cargo/env\""
  exit 1
fi

export MACOSX_DEPLOYMENT_TARGET=13.0
BINS=(yutea-app yutea)

if [[ "${UNIVERSAL:-0}" == "1" ]]; then
  rustup target add aarch64-apple-darwin x86_64-apple-darwin
  for t in aarch64-apple-darwin x86_64-apple-darwin; do
    cargo build --release --target "$t" -p yutea-app -p yutea-cli
  done
  OUT=target/universal
  mkdir -p "$OUT"
  for b in "${BINS[@]}"; do
    lipo -create -output "$OUT/$b" \
      "target/aarch64-apple-darwin/release/$b" "target/x86_64-apple-darwin/release/$b"
  done
else
  cargo build --release -p yutea-app -p yutea-cli
  OUT=target/release
fi

echo "==> App icon"
ICONSET=target/AppIcon.iconset
rm -rf "$ICONSET" target/AppIcon.icns
HAVE_ICON=0
if cargo run --quiet --release -p yutea-icon -- assets/logo.svg "$ICONSET" \
   && iconutil -c icns "$ICONSET" -o target/AppIcon.icns; then
  HAVE_ICON=1
else
  echo "   (couldn't make the icon; the app still works)"
fi

APP=dist/YUTEA.app
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp packaging/Info.plist "$APP/Contents/Info.plist"
for b in "${BINS[@]}"; do
  cp "$OUT/$b" "$APP/Contents/MacOS/$b"
done

if [[ "$HAVE_ICON" == 1 ]]; then
  cp target/AppIcon.icns "$APP/Contents/Resources/AppIcon.icns"
fi

# Release files of Wine, DXVK and DXMT, named as on GitHub. With them inside,
# the app sets itself up and repairs itself without downloading anything.
if compgen -G "parts/*.tar.*" >/dev/null; then
  mkdir -p "$APP/Contents/Resources/Parts"
  cp -c parts/*.tar.* "$APP/Contents/Resources/Parts/" 2>/dev/null \
    || cp parts/*.tar.* "$APP/Contents/Resources/Parts/"
  echo "==> Built-in parts: $(ls "$APP/Contents/Resources/Parts" | wc -l | tr -d ' ')"
fi

# Ad-hoc signature so macOS runs the app on this Mac.
codesign --force --deep --sign - "$APP"
echo
echo "Built $APP"
echo "Move it to /Applications:  rm -rf /Applications/YUTEA.app && mv \"$APP\" /Applications/"
echo "Command-line tool:         /Applications/YUTEA.app/Contents/MacOS/yutea --help"
