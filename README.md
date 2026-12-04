# YUTEA

Run Windows games and apps on your Mac, written in Rust.

YUTEA manages **bottles** (separate Windows environments) on top of Wine and the
Mac's game translation layers (Apple D3DMetal, DXMT, DXVK). It is tuned for
**GTA V** and **Red Dead Redemption 2** and can download Steam games straight into
a folder on your Mac.

> YUTEA is an independent project. It is not affiliated with CodeWeavers or
> CrossOver and contains none of their code. It uses the open-source Wine that
> CrossOver is based on, plus components you download yourself.

## Features

| Area | What you get |
|---|---|
| **Bottles** | Create, rename, duplicate (instant APFS clone), export/import archives, delete to Trash |
| **Launchers** | One card per game/app with a big **Launch** button, right-click menus, edit/delete |
| **Run Command** | Run any `.exe` / `.msi` / `.bat`, **Browse** the C: drive, **Save Command as a Launcher** (optionally as a real Mac app in `~/Applications/YUTEA Launchers`) |
| **Settings** | Game profile, Windows version, graphics backend, MSync/ESync, High Resolution Mode, MetalFX for DLSS, AVX for Rosetta, mouse and keyboard |
| **Advanced Settings** | Environment variables, DLL overrides, WINEDEBUG, DXVK HUD, a live preview of Wine's environment, and a **raw config editor** for `yutea-bottle.toml` |
| **Graphics backends** | Auto, D3DMetal, DXMT, DXVK, WineD3D, each checked against your Mac and macOS version |
| **Drives** | Map any Mac folder to a drive letter with **Browse…**. **X:** = `~/YUTEA`, so Steam can install games on your Mac's disk |
| **Bottle Actions** | Open C: drive, Run Command, Install Steam, Simulate Reboot, Kill All, Re-apply settings, Rename, Duplicate, Export, Delete |
| **Control Panel** | Wine Configuration, Task Manager, Registry Editor, Control Panel, Game Controllers, Internet Settings, Add/Remove Programs, Command Prompt, File Explorer, Notepad |
| **Performance HUD** | Toolbar toggle + global shortcut (default **⌃⌥H**). Shows an always-on-top, click-through overlay (CPU, GPU, RAM, swap, running programs) and turns on Apple's Metal HUD in games for **FPS** and frame times |
| **External mouse** | One-click "external mouse" preset (forced pointer warp for mouse-look, notched wheel scrolling). The mouse "back" button returns to Launchers |
| **CLI** | `yutea list / launch / run / kill / env / hud` |

## Requirements

- macOS **13 Ventura or newer** (Apple Silicon or Intel)
- On Apple Silicon: Rosetta 2 (`softwareupdate --install-rosetta --agree-to-license`)
- Rust (https://rustup.rs) and Xcode Command Line Tools (`xcode-select --install`) to build

What runs where:

| Backend | macOS | Mac | DirectX |
|---|---|---|---|
| D3DMetal | 14 Sonoma+ | Apple Silicon | 11, 12 |
| DXMT | 14 Sonoma+ | any | 10, 11 |
| DXVK | 13 Ventura+ | any | 9, 10, 11 |
| WineD3D | 13 Ventura+ | any | 9, 10, 11 (slow) |

So **GTA V Enhanced and RDR2 (DirectX 12) need Apple Silicon + macOS 14+**.
GTA V Legacy (DirectX 11) also runs on Ventura and Intel Macs through DXVK.

## Build

Install the build tools once:

```bash
xcode-select --install                                        # Apple's compiler tools
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y   # Rust
source "$HOME/.cargo/env"
```

Then:

```bash
git clone https://github.com/utkarsh25bsa10017-coder/YUTEA.git
cd YUTEA
scripts/bundle-macos.sh                 # builds dist/YUTEA.app for this Mac
# or: UNIVERSAL=1 scripts/bundle-macos.sh   (Apple Silicon + Intel)
cp -R dist/YUTEA.app /Applications/
```

For development: `cargo run -p yutea-app`.

## First-time setup

1. **Get the components:**
   ```bash
   scripts/get-components.sh
   ```
   This installs Wine (CrossOver's open-source Wine, built by Gcenx) with Homebrew
   and downloads DXVK and DXMT to `~/Downloads/YUTEA-components`.
2. **D3DMetal** (Apple Silicon, macOS 14+): download *Game Porting Toolkit* from
   https://developer.apple.com/games/ (free Apple ID) and open the `.dmg`.
3. Open YUTEA → **⚙ Components**:
   - Wine runtime → **Auto-detect**
   - D3DMetal → **Auto-detect** (copies it out of the mounted disk image)
   - DXVK / DXMT → **Import a copy…** and pick the extracted folders

## Playing GTA V / RDR2

1. **＋ New Bottle** → name it, *Tuned for*: **GTA V (Legacy)**, **GTA V Enhanced** or **Red Dead Redemption 2**.
2. **⬇ Install Software → Steam**, then launch **Steam** from Launchers and sign in.
3. In Steam: **Settings → Storage → Add Drive**. You get two choices:
   - **C:** inside the bottle
   - **X:** the `~/YUTEA` folder on your Mac

   Pick X: to keep games on your Mac's disk, where they're easy to find and are
   kept if you delete the bottle. You can also press **Add X: to Steam's library
   list** on the Drives page (quit Steam first).
4. Install the game, then use the profile's launcher card (**GTA V**, **Red Dead
   Redemption 2**…), which starts it through Steam.
5. RDR2: in-game set **Graphics API → DirectX 12**. GTA V Legacy: DirectX 11.

Press **⌃⌥H** (or the 📊 HUD button) to show the performance HUD. Games launched
while it's on also show FPS (Apple's Metal HUD).

### Limits (please read)

- **GTA Online and Red Dead Online don't work.** Their anti-cheat (BattlEye)
  blocks Wine on every Mac tool, including CrossOver. Story mode works.
- The FPS counter is Apple's Metal HUD. It turns on at launch, so toggling the HUD
  affects games started afterwards. The system overlay toggles instantly.
- The overlay stays on top of windowed and borderless games. With *Capture display
  in fullscreen* on, macOS hides it, so that option is off by default.
- Performance depends mostly on your chip. M1/M2 base chips: GTA V at 1080p
  low–medium. Pro/Max chips: higher settings.

## Where things live

| Path | What |
|---|---|
| `~/Library/Application Support/YUTEA/Bottles/<name>` | Bottles (each is a Wine prefix + `yutea-bottle.toml`) |
| `~/Library/Application Support/YUTEA/Components` | Imported D3DMetal / DXVK / DXMT |
| `~/Library/Application Support/YUTEA/Runtimes` | Per-backend Wine copies (APFS clones) |
| `~/YUTEA` | Game library, drive **X:** |
| `~/Applications/YUTEA Launchers` | Mac apps created from launchers |

Set `YUTEA_HOME` to keep app data somewhere else.

## Bottle config file

Every setting is in `yutea-bottle.toml` inside the bottle and can be edited in
**Advanced Settings → Edit config file** or any text editor:

```toml
name = "Games"
windows_version = "win10"
profile = "rdr2"
msync = true
esync = false
high_resolution = false
debug_channels = "-all"

[graphics]
backend = "auto"        # auto | d3dmetal | dxmt | dxvk | wined3d
fps_hud = false
metalfx = true
advertise_avx = true
dxvk_hud = ""

[mouse]
warp_override = "force"  # enable | disable | force
precise_scrolling = false
capture_displays_for_fullscreen = false
left_command_is_ctrl = false
right_command_is_ctrl = false

[env]
# DXVK_ASYNC = "1"

[dll_overrides]
# dinput8 = "n,b"

[[drives]]
letter = "x"
path = "/Users/you/YUTEA"
label = "YUTEA (Mac)"

[[launchers]]
id = "18c3f..."
name = "Red Dead Redemption 2"
command = 'C:\Program Files (x86)\Steam\steam.exe'
args = "-applaunch 1174180"
```

## Command line

The app bundle contains `yutea` (`/Applications/YUTEA.app/Contents/MacOS/yutea`):

```bash
yutea list
yutea launch --bottle Games --launcher "Red Dead Redemption 2"
yutea run --bottle Games winecfg
yutea kill --bottle Games
yutea env --bottle Games
yutea hud on
```

## Project layout

```
crates/yutea-core   bottles, runtimes, backends, drives, Steam, profiles (no GUI)
crates/yutea-app    the Mac app (egui), HUD overlay, global shortcut
crates/yutea-cli    the `yutea` command
scripts/            bundle-macos.sh, get-components.sh
```
