#!/usr/bin/env bash
# Download the open-source pieces YUTEA runs on. Apple's Game Porting Toolkit
# (D3DMetal) needs an Apple ID, so that one is a manual download.
set -euo pipefail
DEST="${1:-$HOME/Downloads/YUTEA-components}"
mkdir -p "$DEST"

echo "==> Wine (CrossOver's open-source Wine, built by Gcenx)"
if ! command -v brew >/dev/null; then
  echo "Homebrew is required: https://brew.sh"; exit 1
fi
brew install --cask --no-quarantine gcenx/wine/wine-crossover || true

latest_asset() { # repo, regex
  curl -fsSL "https://api.github.com/repos/$1/releases/latest" \
    | grep -Eo '"browser_download_url": *"[^"]+"' | cut -d'"' -f4 | grep -E "$2" | head -1
}

fetch() { # name, repo, regex
  local url; url="$(latest_asset "$2" "$3")"
  if [[ -z "$url" ]]; then echo "Could not find a $1 release, download it from github.com/$2"; return; fi
  echo "==> $1: $url"
  mkdir -p "$DEST/$1"
  curl -fL "$url" -o "$DEST/$1/archive"
  tar -xf "$DEST/$1/archive" -C "$DEST/$1" && rm "$DEST/$1/archive"
}

fetch dxvk Gcenx/DXVK-macOS '\.tar\.(gz|xz)$'
fetch dxmt 3Shain/dxmt '\.tar\.(gz|xz)$'

xattr -dr com.apple.quarantine "$DEST" 2>/dev/null || true
cat <<MSG

Done. Now open YUTEA > Components:
  * Wine runtime: press Auto-detect
  * DXVK / DXMT:  "Import a copy..." and pick folders inside $DEST
  * D3DMetal:     download "Game Porting Toolkit" from https://developer.apple.com/games/
                  open the .dmg, then press Auto-detect (Apple Silicon + macOS 14+ only)
MSG
