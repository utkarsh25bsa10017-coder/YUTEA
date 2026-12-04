#!/usr/bin/env bash
# Update YUTEA: get the latest code, rebuild, replace /Applications/YUTEA.app.
# Bottles, settings and games are stored outside the app and are not touched.
set -euo pipefail
cd "$(dirname "$0")/.."

echo "==> Quitting YUTEA"
osascript -e 'quit app "YUTEA"' >/dev/null 2>&1 || true

echo "==> Getting the latest code"
if ! git diff --quiet || ! git diff --cached --quiet; then
  git stash push -m "local changes before update" >/dev/null
  echo "   (your local edits were saved with git stash)"
fi
git pull --ff-only

echo "==> Building (this can take a few minutes)"
scripts/bundle-macos.sh

echo "==> Installing to /Applications"
rm -rf /Applications/YUTEA.app
cp -R dist/YUTEA.app /Applications/
touch /Applications/YUTEA.app   # make Finder and the Dock pick up a new icon
open /Applications/YUTEA.app
echo "==> YUTEA is up to date: $(git log -1 --format='%h %s')"
