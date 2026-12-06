#!/usr/bin/env bash
# Steam opens but its window stays dark? This tries one startup fix at a time
# in a YUTEA bottle and asks you after each one whether the Steam sign-in
# screen is visible. It stops at the first one that works and leaves that
# Steam open.
#   scripts/steam-window-test.sh            # bottle "rockstar"
#   scripts/steam-window-test.sh mybottle
#   scripts/steam-window-test.sh --narrow   # test A works: find out which of
#                                           # YUTEA's launch settings breaks it
set -uo pipefail
Y="$HOME/Library/Application Support/YUTEA"
MODE=find
if [[ "${1:-}" == "--narrow" ]]; then MODE=narrow; shift; fi
BOTTLE="${1:-rockstar}"
export WINEPREFIX="$Y/Bottles/$BOTTLE"
ROOT=$(sed -n 's/^wine_root = "\(.*\)"$/\1/p' "$Y/settings.toml")
WINE=$(ls "$ROOT/bin/wine64" "$ROOT/bin/wine" 2>/dev/null | head -1)
STEAM='C:\Program Files (x86)\Steam\steam.exe'
RESULTS="$HOME/Desktop/steam-window-test.txt"

[[ -d "$WINEPREFIX" ]] || { echo "No bottle at $WINEPREFIX"; exit 1; }
[[ -x "$WINE" ]] || { echo "No Wine found at $ROOT (open YUTEA once first)"; exit 1; }

stop_all() {
  # Close Steam properly first: a forced quit leaves a browser cache behind
  # that can keep Steam's window dark on the next start (YUTEA does the same).
  if pgrep -if 'steam(webhelper)?\.exe' >/dev/null; then
    "$WINE" "$STEAM" -shutdown >/dev/null 2>&1 &
    local ask=$!
    for _ in $(seq 15); do
      sleep 2
      kill -0 "$ask" 2>/dev/null && continue
      pgrep -if 'steam(webhelper)?\.exe' >/dev/null || break
    done
    kill "$ask" 2>/dev/null
  fi
  "$ROOT/bin/wineserver" -k >/dev/null 2>&1
  killall -9 wineserver wine64-preloader wine-preloader wine64 wine >/dev/null 2>&1
  pkill -9 -f '\.exe' >/dev/null 2>&1
  sleep 3
  rm -rf "$WINEPREFIX"/drive_c/users/*/AppData/Local/Steam/htmlcache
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
if [[ "$MODE" == narrow ]]; then
  NAMES=(G H I)
  DESCS=(
    "test A, with YUTEA's DXMT copy of Wine"
    "test A, with YUTEA's environment settings"
    "test A, with YUTEA's three extra Steam options"
  )
fi
DXMT_WINE="$Y/Runtimes/dxmt/bin/wine"
YUTEA_CLI=/Applications/YUTEA.app/Contents/MacOS/yutea

run_test() {
  case "$1" in
    A) "$WINE" "$STEAM" "${BASIC[@]}" ;;
    B) "$WINE" "$STEAM" ;;
    C) "$WINE" "$STEAM" "${BASIC[@]}" -cef-disable-d3d11 -cef-in-process-gpu ;;
    D) "$WINE" "$STEAM" -cef-single-process -cef-disable-gpu ;;
    E) "$WINE" explorer /desktop=Steam,1280x800 "$STEAM" "${BASIC[@]}" ;;
    F) "$WINE" explorer /desktop=Steam,1280x800 "$STEAM" ;;
    G) if [[ -x "$DXMT_WINE" ]]; then "$DXMT_WINE" "$STEAM" "${BASIC[@]}"
       else echo "(no DXMT copy of Wine at $DXMT_WINE)"; fi ;;
    H) while IFS='=' read -r k v; do [[ -n "$k" ]] && export "$k=$v"; done \
         < <("$YUTEA_CLI" env --bottle "$BOTTLE")
       "$WINE" "$STEAM" "${BASIC[@]}" ;;
    I) "$WINE" "$STEAM" "${BASIC[@]}" -cef-disable-d3d11 -cef-disable-sandbox -no-cef-sandbox ;;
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
  if [[ "$MODE" == find && ( "$a" == y* || "$a" == Y* ) ]]; then
    echo
    echo "Test $n works. Steam is left open: you can sign in now."
    echo "Tell Claude: \"Test $n worked\"."
    exit 0
  fi
  stop_all
done
echo
if [[ "$MODE" == narrow ]]; then
  echo "Done. Starting Steam the way that works (test A), so you can sign in."
  run_test A </dev/null >"$WINEPREFIX/.yutea/steam-test-A.log" 2>&1 &
  echo
  cat "$RESULTS"
  echo
  echo "Send Claude the lines above (also saved in $RESULTS)."
else
  echo "None of the tests showed the sign-in screen. Send Claude the file $RESULTS"
fi
