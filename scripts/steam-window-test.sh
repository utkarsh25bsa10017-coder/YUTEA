#!/usr/bin/env bash
# Steam opens but its window stays dark? This tries one startup fix at a time
# in a YUTEA bottle and asks you after each one whether the Steam sign-in
# screen is visible. It stops at the first one that works and leaves that
# Steam open.
#   scripts/steam-window-test.sh            # bottle "rockstar"
#   scripts/steam-window-test.sh mybottle
set -uo pipefail
Y="$HOME/Library/Application Support/YUTEA"
BOTTLE="${1:-rockstar}"
export WINEPREFIX="$Y/Bottles/$BOTTLE"
ROOT=$(sed -n 's/^wine_root = "\(.*\)"$/\1/p' "$Y/settings.toml")
WINE=$(ls "$ROOT/bin/wine64" "$ROOT/bin/wine" 2>/dev/null | head -1)
STEAM='C:\Program Files (x86)\Steam\steam.exe'
RESULTS="$HOME/Desktop/steam-window-test.txt"

[[ -d "$WINEPREFIX" ]] || { echo "No bottle at $WINEPREFIX"; exit 1; }
[[ -x "$WINE" ]] || { echo "No Wine found at $ROOT (open YUTEA once first)"; exit 1; }

stop_all() {
  "$ROOT/bin/wineserver" -k >/dev/null 2>&1
  killall -9 wineserver wine64-preloader wine-preloader wine64 wine >/dev/null 2>&1
  pkill -9 -f '\.exe' >/dev/null 2>&1
  sleep 3
}

BASIC=(-cef-disable-gpu -cef-disable-gpu-compositing)
NAMES=(A B C D E F)
DESCS=(
  "basic software drawing"
  "no extra options"
  "basic + no Direct3D 11 + GPU work in the main process"
  "everything in one process"
  "basic, inside a Wine virtual desktop"
  "no extra options, inside a Wine virtual desktop"
)

run_test() {
  case "$1" in
    A) "$WINE" "$STEAM" "${BASIC[@]}" ;;
    B) "$WINE" "$STEAM" ;;
    C) "$WINE" "$STEAM" "${BASIC[@]}" -cef-disable-d3d11 -cef-in-process-gpu ;;
    D) "$WINE" "$STEAM" -cef-single-process -cef-disable-gpu ;;
    E) "$WINE" explorer /desktop=Steam,1280x800 "$STEAM" "${BASIC[@]}" ;;
    F) "$WINE" explorer /desktop=Steam,1280x800 "$STEAM" ;;
  esac
}

echo "Wine:   $ROOT"
echo "Bottle: $WINEPREFIX"
echo "Steam test $(date)" > "$RESULTS"
osascript -e 'quit app "YUTEA"' >/dev/null 2>&1
stop_all
for i in "${!NAMES[@]}"; do
  n=${NAMES[$i]}
  echo
  echo "=== Test $n: ${DESCS[$i]}"
  echo "    Starting Steam... wait until its window appears (up to 2 minutes)."
  run_test "$n" </dev/null >"$WINEPREFIX/.yutea/steam-test-$n.log" 2>&1 &
  read -r -p "    Can you SEE the sign-in screen (not just a dark window)? (y/n) " a < /dev/tty
  echo "Test $n (${DESCS[$i]}): $a" >> "$RESULTS"
  if [[ "$a" == y* || "$a" == Y* ]]; then
    echo
    echo "Test $n works. Steam is left open: you can sign in now."
    echo "Tell Claude: \"Test $n worked\"."
    exit 0
  fi
  stop_all
done
echo
echo "None of the tests showed the sign-in screen. Send Claude the file $RESULTS"
