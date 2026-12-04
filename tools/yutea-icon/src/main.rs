//! Renders assets/logo.svg into a macOS .iconset folder (all icon sizes).
//! Used by scripts/bundle-macos.sh, followed by `iconutil -c icns`.
//!
//!   cargo run -p yutea-icon -- assets/logo.svg target/AppIcon.iconset

use resvg::{tiny_skia, usvg};
use std::error::Error;
use std::path::PathBuf;

const SIZES: [(&str, u32); 10] = [
    ("icon_16x16.png", 16),
    ("icon_16x16@2x.png", 32),
    ("icon_32x32.png", 32),
    ("icon_32x32@2x.png", 64),
    ("icon_128x128.png", 128),
    ("icon_128x128@2x.png", 256),
    ("icon_256x256.png", 256),
    ("icon_256x256@2x.png", 512),
    ("icon_512x512.png", 512),
    ("icon_512x512@2x.png", 1024),
];

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1);
    let svg_path = args.next().ok_or("usage: yutea-icon <logo.svg> <out.iconset>")?;
    let out = PathBuf::from(args.next().ok_or("usage: yutea-icon <logo.svg> <out.iconset>")?);
    std::fs::create_dir_all(&out)?;

    let data = std::fs::read(&svg_path)?;
    let tree = usvg::Tree::from_data(&data, &usvg::Options::default())?;
    for (name, size) in SIZES {
        let mut pixmap = tiny_skia::Pixmap::new(size, size).ok_or("invalid icon size")?;
        let scale = size as f32 / tree.size().width();
        resvg::render(&tree, tiny_skia::Transform::from_scale(scale, scale), &mut pixmap.as_mut());
        pixmap.save_png(out.join(name))?;
    }
    println!("Rendered {} icon sizes into {}", SIZES.len(), out.display());
    Ok(())
}
