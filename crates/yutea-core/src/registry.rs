//! Wine registry settings YUTEA manages (mouse, Retina mode, DPI).

use crate::bottle::BottleConfig;

fn yn(b: bool) -> &'static str {
    if b { "y" } else { "n" }
}

/// A REGEDIT4 file with the bottle's managed settings.
pub fn reg_file(c: &BottleConfig) -> String {
    let dpi: u32 = if c.high_resolution { 192 } else { 96 };
    format!(
        "REGEDIT4\r\n\r\n\
[HKEY_CURRENT_USER\\Software\\Wine\\Mac Driver]\r\n\
\"RetinaMode\"=\"{retina}\"\r\n\
\"CaptureDisplaysForFullscreen\"=\"{capture}\"\r\n\
\"UsePreciseScrolling\"=\"{precise}\"\r\n\
\"LeftCommandIsCtrl\"=\"{lcmd}\"\r\n\
\"RightCommandIsCtrl\"=\"{rcmd}\"\r\n\r\n\
[HKEY_CURRENT_USER\\Software\\Wine\\DirectInput]\r\n\
\"MouseWarpOverride\"=\"{warp}\"\r\n\r\n\
[HKEY_CURRENT_USER\\Control Panel\\Desktop]\r\n\
\"LogPixels\"=dword:{dpi:08x}\r\n",
        retina = yn(c.high_resolution),
        capture = yn(c.mouse.capture_displays_for_fullscreen),
        precise = yn(c.mouse.precise_scrolling),
        lcmd = yn(c.mouse.left_command_is_ctrl),
        rcmd = yn(c.mouse.right_command_is_ctrl),
        warp = c.mouse.warp_override.wine_id(),
    )
}

/// Everything that must be pushed into Wine for the config to take effect.
/// Stored after applying so launches only re-apply when something changed.
pub fn signature(c: &BottleConfig) -> String {
    format!("{}\n{}", c.windows_version.wine_id(), reg_file(c))
}
