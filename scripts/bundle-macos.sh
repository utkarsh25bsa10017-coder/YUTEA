#!/usr/bin/env bash
# Build YUTEA.app into ./dist.
#   scripts/bundle-macos.sh              # for this Mac's CPU
#   UNIVERSAL=1 scripts/bundle-macos.sh  # Apple Silicon + Intel in one app
set -euo pipefail
cd "$(dirname "$0")/.."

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

APP=dist/YUTEA.app
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp packaging/Info.plist "$APP/Contents/Info.plist"
for b in "${BINS[@]}"; do
  cp "$OUT/$b" "$APP/Contents/MacOS/$b"
done

# Ad-hoc signature so macOS runs the app on this Mac.
codesign --force --deep --sign - "$APP"
echo
echo "Built $APP"
echo "Move it to /Applications:  cp -R \"$APP\" /Applications/"
echo "Command-line tool:         $APP/Contents/MacOS/yutea --help"
