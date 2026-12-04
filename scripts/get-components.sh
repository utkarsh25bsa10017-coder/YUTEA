#!/usr/bin/env bash
# Download the open-source pieces YUTEA runs on. Apple's Game Porting Toolkit
# (D3DMetal) needs an Apple ID, so that one is a manual download.
set -euo pipefail
DEST="${1:-$HOME/Downloads/YUTEA-components}"
mkdir -p "$DEST"

latest_asset() { # repo, regex
  curl -fsSL "https://api.github.com/repos/$1/releases/latest" \
    | grep -Eo '"browser_download_url": *"[^"]+"' | cut -d'"' -f4 \
    | grep -E "$2" | { if [[ "${DXMT:-0}" == 1 ]]; then cat; else grep -v builtin; fi; } | head -1 || true
}

fetch() { # name, repo, regex
  local url; url="$(latest_asset "$2" "$3")"
  if [[ -z "$url" ]]; then echo "Could not find a $1 release, download it from github.com/$2"; return; fi
  echo "==> $1: $url"
  rm -rf "$DEST/$1"
  mkdir -p "$DEST/$1"
  curl -fL "$url" -o "$DEST/$1/archive"
  tar -xf "$DEST/$1/archive" -C "$DEST/$1" && rm "$DEST/$1/archive"
}

echo "==> Wine (CrossOver's open-source Wine, built by Gcenx)"
WINE_APP=""
for d in "/Applications/Wine Crossover.app" "$HOME/Applications/Wine Crossover.app"; do
  if [[ -d "$d" ]]; then WINE_APP="$d"; fi
done
if [[ -z "$WINE_APP" ]] && command -v brew >/dev/null \
   && brew install --cask gcenx/wine/wine-crossover; then
  WINE_APP="/Applications/Wine Crossover.app"
fi
if [[ -z "$WINE_APP" || ! -d "$WINE_APP" ]]; then
  echo "Homebrew install didn't work; downloading Wine Crossover from GitHub instead."
  url="$(latest_asset Gcenx/winecx 'wine-crossover.*\.tar\.xz$')"
  if [[ -z "$url" ]]; then
    echo "Could not find it. Download 'Wine Crossover' manually from github.com/Gcenx/winecx/releases"
  else
    mkdir -p "$HOME/Applications"
    curl -fL "$url" -o "$DEST/wine.tar.xz"
    tar -xf "$DEST/wine.tar.xz" -C "$HOME/Applications" && rm "$DEST/wine.tar.xz"
    WINE_APP="$HOME/Applications/Wine Crossover.app"
  fi
fi
if [[ -d "$WINE_APP" ]]; then
  # Homebrew dropped --no-quarantine; clear the flag so macOS lets Wine run.
  xattr -dr com.apple.quarantine "$WINE_APP" 2>/dev/null || true
  echo "Wine: $WINE_APP"
fi

fetch dxvk Gcenx/DXVK-macOS '\.tar\.(gz|xz)$'
DXMT=1 fetch dxmt 3Shain/dxmt '\.tar\.(gz|xz)$'

xattr -dr com.apple.quarantine "$DEST" 2>/dev/null || true
cat <<MSG

Done. Now open YUTEA > Components:
  * Wine runtime: press Auto-detect
  * DXVK / DXMT:  "Import a copy..." and pick folders inside $DEST
  * D3DMetal:     download "Game Porting Toolkit" from https://developer.apple.com/games/
                  open the .dmg, then press Auto-detect (Apple Silicon + macOS 14+ only)
MSG
