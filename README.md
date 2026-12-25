<p align="center">
  <img src="assets/logo.svg" width="180" alt="YUTEA logo">
</p>

<h1 align="center">YUTEA</h1>

<p align="center"><b>Run Windows games on your Mac.</b><br>
GTA V Legacy · Steam — on macOS 13 Ventura and newer, written in Rust.</p>

<p align="center">
  <a href="#step-by-step-from-zero-to-playing">Get started</a> ·
  <a href="#updating-yutea">Update</a> ·
  <a href="#troubleshooting">Troubleshooting</a>
</p>

---

YUTEA manages **bottles** (separate Windows environments) on top of Wine and the
Mac's game translation layers (DXMT, DXVK, and Apple's D3DMetal where the Wine
supports it). It is tuned for **GTA V Legacy** in story mode and can download
Steam games straight into a folder on your Mac. DirectX 12 games (GTA V Enhanced,
Red Dead Redemption 2) don't run at the moment: see [Step 4](#step-4--directx-12-games-not-supported-at-the-moment).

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
| **CLI** | `yutea setup / gather / list / create / launch / run / kill / env / hud` |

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
| Apple Silicon, macOS 14 Sonoma or newer | ✅ DXMT | ❌ (see Step 4) | ❌ (see Step 4) |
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


### Step 3 — Download and build YUTEA

```bash
git clone https://github.com/utkarsh25bsa10017-coder/YUTEA.git ~/YUTEA-source
cd ~/YUTEA-source
scripts/bundle-macos.sh
rm -rf /Applications/YUTEA.app && mv dist/YUTEA.app /Applications/
```
Use `mv`, not `cp`: a copy left in `dist/` shows up as a second YUTEA in
Launchpad and Spotlight.
Clone into `~/YUTEA-source`, not straight into `~/YUTEA`: that's the folder Steam
downloads your games into.

**Optional: everything in one place.** Put the release files of Wine, DXVK and
DXMT (the ones named in `crates/yutea-core/src/setup.rs`) in a `parts/` folder
before building, and the app carries its own copies: it sets itself up and
repairs itself without downloading them. `yutea gather` then moves the bottles,
Wine and settings into `~/YUTEA/Data`. Quit games, Steam and YUTEA first.

The first build takes a few minutes and ends with **"Built dist/YUTEA.app"**.
If it stops with `error[...]` lines, copy the whole output and report it.

### Step 4 — DirectX 12 games (not supported at the moment)

GTA V **Legacy** (DirectX 11) uses **DXMT** and needs nothing here.

DirectX 12 games (GTA V Enhanced, RDR2) need Apple's **D3DMetal**. It calls a
part of Wine that Wine 11 removed, so it can't run on the Wine YUTEA uses. The
older Game Porting Toolkit Wine has that part, but current Steam crashes in it.
YUTEA only offers D3DMetal when the Wine you choose supports it.

### Step 5 — Open YUTEA (setup is automatic)

Open **YUTEA** from Applications. If macOS says it can't be opened: System
Settings → **Privacy & Security** → scroll down → **Open Anyway**.

On first launch YUTEA sets itself up. The status bar shows what it's doing:
- installs **Rosetta 2** if needed (macOS may ask for your password)
- finds Wine, or downloads *Wine Staging* (about 250 MB)
- downloads **DXVK** and **DXMT**
- creates the `~/YUTEA` game folder and saves the preferences

Wait for **✔ Setting up YUTEA: all components ready**. To see each step, click
**History** in the bottom-right.

### Step 6 — Create a bottle for the game

A **bottle** is a separate Windows install just for your games.

1. Click **＋ New Bottle**.
2. **Name**: e.g. `Rockstar`.
3. **Tuned for**: pick **GTA V (Legacy, DirectX 11)**, or **Steam games (general)**
   for other games. The GTA V Enhanced and Red Dead Redemption 2 profiles need
   DirectX 12, which doesn't work at the moment (Step 4).

   You can use one bottle for several games and switch the profile later in
   **Settings**.
4. Click **Create**.

The status bar at the bottom shows *"Setting up Windows in Rockstar"*. Wait until
it shows **✔ … ready** (usually 1–3 minutes). The dot next to the bottle name
turns solid (●).

### Step 7 — Install Steam

1. Select the bottle, then **⬇ Install Software → Steam**.
2. Wait for **✔ Installing Steam … installed** in the status bar (a few minutes).
3. Go to the **Launchers** tab and press **▶ Launch** on the **Steam** card.
4. Steam updates itself the first time (this can take a while), then shows the
   sign-in window. Sign in with your Steam account and tick **Remember me**.

How YUTEA starts Steam: on the bottle's graphics backend, because games started
by Steam use Steam's Wine, and with a small fix that makes Steam's window draw on
a Mac (`tools/steam-window-fix`). If you change the graphics settings, YUTEA
restarts Steam the next time you launch it, unless a game is running. **Kill
All** asks Steam to close properly before stopping anything. If a crashed Steam
left pieces behind, YUTEA stops the whole bottle and clears Steam's browser
cache, so the next start is clean. Wine's crash dialog is turned off in every
bottle (crashes are still written to the logs), and Steam's "Run Steam when my
computer starts" entry is removed, because YUTEA starts Steam itself.

### Step 8 — Make Steam download to your Mac's YUTEA folder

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

### Step 9 — Install the game

1. In Steam: **Library** → your game → **Install**.
2. In the install window, choose **X:** as the location.
3. Wait for the download to finish. It's over 100 GB, so it can take hours.

### Step 10 — Play

1. In YUTEA, go to **Launchers** and press **▶ Play** on the game card. Steam's
   own **Play** button works too, but for GTA V add `-nobattleye` to the game's
   launch options in Steam first (YUTEA's card already does).
2. The first time, the **Rockstar Games Launcher** installs and asks you to
   sign in with a Rockstar account (free). After that the game starts.
3. Set the graphics options below, then restart the game once.

### Step 11 — Performance HUD (optional)

- Press **⌃⌥H** (Control + Option + H), or click **📊 HUD** in the toolbar.
- A small overlay appears in the corner with CPU, GPU, RAM and the running game.
- Games **launched while the HUD is on** also show Apple's FPS counter inside the game.
- Change the shortcut or corner in **⚙ Components → Performance HUD**.

### Step 12 — Put the game in your Dock (optional)

On the game card, click **⋯ → Create Mac app in ~/Applications**. Open
`~/Applications/YUTEA Launchers` in Finder and drag the app to your Dock. Clicking
it starts the game without opening YUTEA.

## Updating YUTEA

```bash
cd ~/YUTEA-source
scripts/update.sh
```

`scripts/update.sh` quits YUTEA, pulls the latest code, rebuilds and replaces
`/Applications/YUTEA.app`, then opens it. It also moves any other copy of the
YUTEA app to the Trash, so only one YUTEA is left. Your bottles, settings and
games are not touched.

## Recommended in-game settings

| Game | Setting | Value |
|---|---|---|
| GTA V Legacy | Graphics → DirectX Version | **DirectX 11** |
| GTA V Legacy | Graphics → Screen Type | **Fullscreen**, or **Windowed Borderless** to keep YUTEA's overlay visible |
| GTA V Legacy | Graphics → VSync | **Off**. "Half" limits the game to 30 FPS on a 60 Hz screen |
| All | Resolution | Start at **1280×800** with Normal settings, then raise it while watching the FPS HUD |

For an **external mouse**: bottle **Settings → 🖱 Use external mouse settings**
(game profiles turn this on already). If the camera spins or jumps, try **Mouse
warp → Enable** instead of Force.

## Troubleshooting

Most problems show up in the bottle's **Logs** tab. Open the newest log first.

| Problem | Fix |
|---|---|
| `cargo: command not found` | Step 2 again, then `source "$HOME/.cargo/env"` |
| Build stops with `error[E…]` | Copy the full output and report it |
| Setup failed / Wine not found | Check your internet connection, then **⚙ Components → ⟳ Set up everything automatically**. Details are in **History**. Manual alternative: `brew install --cask gcenx/wine/wine-staging`, then Wine runtime → Auto-detect |
| D3DMetal is greyed out | Expected: it can't run on the Wine YUTEA uses. GTA V Legacy doesn't need it (see Step 4) |
| Wine says "bad CPU type" | Install Rosetta 2 (Step 2) |
| Steam window is black or blank | Wait a minute on the first start. Otherwise **⏹ Kill All**, then launch the **Steam** card again. Always start Steam from YUTEA: it installs the fix that makes the window draw |
| Two "wine" apps are running | Normal: one is Steam, the other is the part of Steam that draws its window. Both close with **Quit** |
| Steam or the Wine debugger won't close / Steam keeps reopening | **⏹ Kill All**. It stops every program in the bottle, whichever Wine started it |
| Game doesn't start | **⏹ Kill All**, launch again. Then try another backend in **Settings → Graphics backend** (DXMT ↔ DXVK) |
| "Unable to launch game, please try reinstalling the game" (Rockstar launcher) | DXMT is older than 0.81. Quit every game and Steam, then open YUTEA: it updates DXMT |
| Game was working, now crashes after changing settings | **Bottle Actions → Re-apply Settings**, then **Rebuild graphics runtimes** |
| Low FPS | Lower the resolution, keep High Resolution Mode **off**, close other apps. Watch GPU % in the HUD |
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

After `yutea gather` the first three are in `~/YUTEA/Data`, and
`~/Library/Application Support/YUTEA` is a link to it. Keep the link: bottles
remember some files by that path.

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
yutea create Games --profile gta5-legacy --steam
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
tools/yutea-icon    renders assets/logo.svg into the macOS app icon
tools/steam-window-fix  makes Steam's window draw on the Mac (small Windows DLL)
tools/metal-window  lets DXMT draw into windows of a normal Wine build (Mac library)
assets/logo.svg     the logo
docs/               a home page, ready for GitHub Pages (not switched on)
scripts/            bundle-macos.sh, update.sh
```
