#!/usr/bin/env bash
# Update YUTEA: get the latest code, rebuild, replace /Applications/YUTEA.app.
# Bottles, settings and games are stored outside the app and are not touched.
set -euo pipefail
cd "$(dirname "$0")/.."

echo "==> Quitting YUTEA"
osascript -e 'quit app "YUTEA"' >/dev/null 2>&1 || true

echo "==> Getting the latest code"
# Local edits are kept, not set aside: they can hold fixes the app needs.
git pull --ff-only --autostash
if [[ -n "$(git ls-files --unmerged)" ]]; then
  echo "Your local edits clash with the update. YUTEA was left as it was."
  exit 1
fi

echo "==> Building (this can take a few minutes)"
scripts/bundle-macos.sh

echo "==> Installing to /Applications"
rm -rf /Applications/YUTEA.app
# Move, not copy: a second YUTEA.app left in dist/ shows up in Launchpad
# and Spotlight as a duplicate.
mv dist/YUTEA.app /Applications/
touch /Applications/YUTEA.app   # make Finder and the Dock pick up a new icon

# Any other copy of the YUTEA app (an old build, a copy in Downloads...) goes
# to the Trash. Launcher apps in ~/Applications/YUTEA Launchers have their
# own bundle ids and are kept.
TRASH="$HOME/.Trash/YUTEA-old-copies-$(date +%Y%m%d-%H%M%S)"
while IFS= read -r app; do
  [[ -z "$app" || "$app" == /Applications/YUTEA.app || "$app" == "$HOME/.Trash"* ]] && continue
  [[ -d "$app" ]] || continue
  mkdir -p "$TRASH"
  mv "$app" "$TRASH/" && echo "   moved an extra copy to the Trash: $app"
done < <(mdfind "kMDItemCFBundleIdentifier == 'app.yutea.YUTEA'" 2>/dev/null)
open /Applications/YUTEA.app
echo "==> YUTEA is up to date: $(git log -1 --format='%h %s')"
