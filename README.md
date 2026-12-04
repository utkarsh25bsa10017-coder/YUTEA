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

## Contents

- [Step-by-step: from zero to playing](#step-by-step-from-zero-to-playing)
- [Updating YUTEA](#updating-yutea)
- [Recommended in-game settings](#recommended-in-game-settings)
- [Troubleshooting](#troubleshooting)
- [Limits](#limits)
- [Where things live](#where-things-live) · [Bottle config file](#bottle-config-file) · [Command line](#command-line)

## Step-by-step: from zero to playing

Do the steps in order. Commands go in the **Terminal** app
(Applications → Utilities → Terminal). Paste one block at a time and press Return.

### Step 1 — Check your Mac

Apple menu  → **About This Mac**. Note the **Chip** (Apple M1/M2/M3/M4… or Intel)
and the **macOS** version.

| Your Mac | GTA V Legacy (DX11) | GTA V Enhanced (DX12) | RDR2 (DX12) |
|---|---|---|---|
| Apple Silicon, macOS 14 Sonoma or newer | ✅ D3DMetal | ✅ D3DMetal | ✅ D3DMetal |
| Apple Silicon, macOS 13 Ventura | ✅ DXVK | ❌ | ❌ |
| Intel Mac, macOS 13+ | ⚠️ DXVK (needs a strong GPU) | ❌ | ❌ |

DirectX 12 games need Apple's D3DMetal, which only runs on Apple Silicon with
macOS 14 or newer. Also check you have enough **free disk space**: each game
needs well over 100 GB.

### Step 2 — Install the tools (one time)

```bash
xcode-select --install
```
A window pops up. Click **Install** and wait. If it says the tools are already
installed, that's fine.

On **Apple Silicon** only, install Rosetta 2, which Wine needs:
```bash
softwareupdate --install-rosetta --agree-to-license
```

Install Rust (the language YUTEA is written in):
```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y
source "$HOME/.cargo/env"
```
Check it worked: `cargo --version` should print a version number.

You also need **Homebrew** (https://brew.sh). Check with `brew --version`. If it's
missing, install it with the command on brew.sh.

### Step 3 — Download YUTEA and its components

```bash
cd ~
git clone https://github.com/utkarsh25bsa10017-coder/YUTEA.git
cd YUTEA
scripts/get-components.sh
```
Already cloned it before? Run `cd ~/YUTEA && git pull` instead of the clone line.

The script:
- installs **Wine** into Applications: *Game Porting Toolkit.app* on macOS 14+
  (Apple's game-tuned Wine, built on CrossOver's open-source Wine), or
  *Wine Stable.app* on Ventura
- downloads **DXVK** and **DXMT** into `~/Downloads/YUTEA-components`

It ends with **"Done. Now open YUTEA > Components"**.

### Step 4 — Get D3DMetal (Apple Silicon + macOS 14+ only)

1. Go to https://developer.apple.com/games/ and sign in with your Apple ID (free).
2. Download **Game Porting Toolkit** (a `.dmg` file).
3. Double-click the `.dmg` so it opens in Finder. **Leave it open** until Step 6.

### Step 5 — Build and install the app

```bash
cd ~/YUTEA
scripts/bundle-macos.sh
cp -R dist/YUTEA.app /Applications/
```
The first build takes a few minutes. It ends with **"Built dist/YUTEA.app"**.
If it stops with `error[...]` lines, copy the whole output into an issue or chat
so it can be fixed.

Open **YUTEA** from Applications. If macOS says it can't be opened: System
Settings → **Privacy & Security** → scroll down → **Open Anyway**.

### Step 6 — Connect the components

YUTEA opens the **⚙ Components** window on first launch (it's also in the
top-right of the toolbar).

| Component | What to click | Should show |
|---|---|---|
| Wine runtime | **Auto-detect** | ✔ Ready |
| D3DMetal (Game Porting Toolkit) | **Auto-detect** (with the `.dmg` still open) | ✔ Ready |
| DXVK for macOS | **Import a copy…** → pick `Downloads/YUTEA-components/dxvk` | ✔ Ready |
| DXMT | **Import a copy…** → pick `Downloads/YUTEA-components/dxmt` | ✔ Ready |

On Ventura or an Intel Mac, D3DMetal and DXMT can't be used. Just set up Wine and
DXVK. Once D3DMetal shows ✔ Ready you can eject the `.dmg`.

### Step 7 — Create a bottle for the game

A **bottle** is a separate Windows install just for your games.

1. Click **＋ New Bottle**.
2. **Name**: e.g. `Rockstar`.
3. **Tuned for**: pick your game:
   - **GTA V (Legacy, DirectX 11)**, the classic version
   - **GTA V Enhanced (DirectX 12)**, the newer version with better graphics
   - **Red Dead Redemption 2**

   You can use one bottle for several games and switch the profile later in
   **Settings**.
4. Click **Create**.

The status bar at the bottom shows *"Setting up Windows in Rockstar"*. Wait until
it shows **✔ … ready** (usually 1–3 minutes). The dot next to the bottle name
turns solid (●).

### Step 8 — Install Steam

1. Select the bottle, then **⬇ Install Software → Steam**.
2. Wait for **✔ Installing Steam … installed** in the status bar (a few minutes).
3. Go to the **Launchers** tab and press **▶ Launch** on the **Steam** card.
4. Steam updates itself the first time (this can take a while), then shows the
   sign-in window. Sign in with your Steam account.

### Step 9 — Make Steam download to your Mac's YUTEA folder

Every bottle has two drives Steam can install to:
- **C:** inside the bottle
- **X:** the `YUTEA` folder in your Mac's home folder (`~/YUTEA`). Easy to find
  in Finder, and **kept even if you delete the bottle**.

To use X:
1. In Steam: **Steam menu → Settings → Storage**.
2. Click the drive drop-down → **Add Drive** → choose **X:** → **Add**.
3. On the new X: drive, click **⋯ → Make Default**.

(Alternative: quit Steam, then in YUTEA open the **Drives** tab and press **Add X:
to Steam's library list**.)

Want a different Mac folder, e.g. an external SSD? **Drives** tab → **Browse…** next
to X: → pick the folder → **Check access to all drives**. If macOS refuses,
press **Open Full Disk Access settings** and allow YUTEA.

### Step 10 — Install the game

1. In Steam: **Library** → your game → **Install**.
2. In the install window, choose **X:** as the location.
3. Wait for the download to finish. It's over 100 GB, so it can take hours.

### Step 11 — Play

1. In YUTEA, go to **Launchers** and press **▶ Launch** on the game card
   (**GTA V**, **GTA V Enhanced** or **Red Dead Redemption 2**). The card starts
   the game through Steam, so Steam opens first.
2. The first time, the **Rockstar Games Launcher** installs and asks you to
   sign in with a Rockstar account (free). After that the game starts.
3. Set the graphics options below, then restart the game once.

### Step 12 — Performance HUD (optional)

- Press **⌃⌥H** (Control + Option + H), or click **📊 HUD** in the toolbar.
- A small overlay appears in the corner with CPU, GPU, RAM and the running game.
- Games **launched while the HUD is on** also show Apple's FPS counter inside the game.
- Change the shortcut or corner in **⚙ Components → Performance HUD**.

### Step 13 — Put the game in your Dock (optional)

On the game card, click **⋯ → Create Mac app in ~/Applications**. Open
`~/Applications/YUTEA Launchers` in Finder and drag the app to your Dock. Clicking
it starts the game without opening YUTEA.

## Updating YUTEA

```bash
cd ~/YUTEA
git pull
scripts/update.sh
```

`scripts/update.sh` quits YUTEA, pulls the latest code, rebuilds and replaces
`/Applications/YUTEA.app`, then opens it. Your bottles, settings and games are
not touched. (After this first time, just `cd ~/YUTEA && scripts/update.sh`.)

## Recommended in-game settings

| Game | Setting | Value |
|---|---|---|
| GTA V Legacy | Graphics → DirectX Version | **DirectX 11** |
| GTA V Legacy / Enhanced | Graphics → Screen Type | **Windowed Borderless** (keeps the HUD visible, faster to Cmd-Tab) |
| GTA V Enhanced | Graphics → DLSS | On, if available (YUTEA maps it to MetalFX) |
| RDR2 | Graphics → Advanced → Graphics API | **DirectX 12** (Vulkan doesn't work with D3DMetal) |
| RDR2 | Display → Screen Type | **Windowed Borderless** |
| All | Resolution | Start at **1080p** with a Low/Medium preset, then raise it while watching the FPS HUD |

For an **external mouse**: bottle **Settings → 🖱 Use external mouse settings**
(game profiles turn this on already). If the camera spins or jumps, try **Mouse
warp → Enable** instead of Force.

## Troubleshooting

Most problems show up in the bottle's **Logs** tab. Open the newest log first.

| Problem | Fix |
|---|---|
| `cargo: command not found` | Step 2 again, then `source "$HOME/.cargo/env"` |
| Build stops with `error[E…]` | Copy the full output and report it |
| "No Wine runtime is set up" / Wine not found | Install it: `brew install --cask gcenx/wine/game-porting-toolkit` (macOS 14+) or `brew install --cask gcenx/wine/wine-stable` (Ventura), then ⚙ Components → Wine runtime → Auto-detect |
| D3DMetal is greyed out | The reason is shown in the list: needs Apple Silicon, macOS 14+, and the Game Porting Toolkit imported |
| Wine says "bad CPU type" | Install Rosetta 2 (Step 2) |
| Steam window is black or blank | Wait a minute on the first start. Otherwise **⏹ Kill All**, then launch Steam again |
| Game doesn't start | **⏹ Kill All**, launch again. Then try another backend in **Settings → Graphics backend** (D3DMetal ↔ DXMT/DXVK for DX11 games) |
| Game was working, now crashes after changing settings | **Bottle Actions → Re-apply Settings**, then **Rebuild graphics runtimes** |
| Low FPS | Lower the resolution, keep High Resolution Mode **off**, keep MSync **on**, close other apps. Watch GPU % in the HUD |
| Steam can't see drive X: | **Drives** tab: make sure X: is listed, press **Check access to all drives**, restart Steam |
| HUD shortcut does nothing | Another app may use the same keys. Set a different one in ⚙ Components (e.g. `alt+F12`) |
| Everything is stuck | **⏹ Kill All** in the toolbar. As a last resort, delete the bottle (Bottle Actions → Delete). Games on X: are kept |

## Limits

- **GTA Online and Red Dead Online don't work.** Their anti-cheat (BattlEye)
  blocks Wine on every Mac tool, including CrossOver. Story mode works.
- **DirectX 12 needs Apple Silicon + macOS 14+.** On Ventura and Intel Macs only
  GTA V Legacy (DirectX 11) can run.
- The FPS counter is Apple's Metal HUD. It turns on when a game starts, so
  toggling the HUD affects games started afterwards. The system overlay toggles
  instantly.
- The overlay shows over windowed and borderless games. With *Capture display in
  fullscreen* on, macOS hides it, so that option is off by default.
- Performance depends mostly on your chip. M1/M2 base chips: GTA V at 1080p
  low–medium. Pro/Max chips: higher settings.

### Backend reference

| Backend | macOS | Mac | DirectX |
|---|---|---|---|
| D3DMetal | 14 Sonoma+ | Apple Silicon | 11, 12 |
| DXMT | 14 Sonoma+ | any | 10, 11 |
| DXVK | 13 Ventura+ | any | 9, 10, 11 |
| WineD3D | 13 Ventura+ | any | 9, 10, 11 (slow) |

For development: `cargo run -p yutea-app`. For an app that runs on both Apple
Silicon and Intel: `UNIVERSAL=1 scripts/bundle-macos.sh`.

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
