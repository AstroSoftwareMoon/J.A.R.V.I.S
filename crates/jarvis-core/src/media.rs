//! Image helpers: load/downscale attachments and capture the screen.

use crate::llm::ImageData;
use crate::util;
use anyhow::{bail, Context, Result};
use base64::Engine;
use std::path::Path;
use std::time::Duration;

/// Longest side sent to vision models (Claude recommends ≤ 1568 px).
pub const MAX_SIDE: u32 = 1568;

/// Downscale and re-encode as JPEG so the payload stays small.
pub fn prepare_image(bytes: &[u8]) -> Result<ImageData> {
    let img = image::load_from_memory(bytes).context("unsupported image format")?;
    let img = if img.width() > MAX_SIDE || img.height() > MAX_SIDE {
        img.resize(MAX_SIDE, MAX_SIDE, image::imageops::FilterType::Triangle)
    } else {
        img
    };
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 85).encode_image(&img.to_rgb8())?;
    Ok(ImageData { media_type: "image/jpeg".into(), data: base64::engine::general_purpose::STANDARD.encode(out) })
}

pub fn load_image_file(path: &Path) -> Result<ImageData> {
    let bytes = std::fs::read(path).with_context(|| format!("reading {}", path.display()))?;
    prepare_image(&bytes)
}

pub fn decode(image: &ImageData) -> Vec<u8> {
    base64::engine::general_purpose::STANDARD.decode(&image.data).unwrap_or_default()
}

pub fn is_image_path(p: &Path) -> bool {
    matches!(
        p.extension().and_then(|e| e.to_str()).map(|e| e.to_lowercase()).as_deref(),
        Some("png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp")
    )
}

/// Capture the whole screen using the best tool available on this OS.
pub async fn capture_screen() -> Result<ImageData> {
    let path = std::env::temp_dir().join(format!("jarvis-screen-{}.png", std::process::id()));
    let p = path.to_string_lossy().to_string();
    let _ = std::fs::remove_file(&path);
    let t = Duration::from_secs(20);

    if cfg!(target_os = "macos") {
        util::run("screencapture", &["-x", "-t", "png", &p], None, t).await?;
    } else if cfg!(windows) {
        let script = format!(
            "Add-Type -AssemblyName System.Windows.Forms,System.Drawing; \
             $b=[System.Windows.Forms.SystemInformation]::VirtualScreen; \
             $bmp=New-Object System.Drawing.Bitmap $b.Width,$b.Height; \
             $g=[System.Drawing.Graphics]::FromImage($bmp); \
             $g.CopyFromScreen($b.Left,$b.Top,0,0,$bmp.Size); \
             $bmp.Save({}, [System.Drawing.Imaging.ImageFormat]::Png)",
            util::ps_quote(&p)
        );
        util::run("powershell", &["-NoProfile", "-Command", &script], None, t).await?;
    } else {
        let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some();
        let candidates: Vec<(&str, Vec<&str>)> = vec![
            ("grim", vec![p.as_str()]),
            ("gnome-screenshot", vec!["-f", p.as_str()]),
            ("spectacle", vec!["-b", "-n", "-o", p.as_str()]),
            ("scrot", vec!["-o", p.as_str()]),
            ("maim", vec![p.as_str()]),
            ("import", vec!["-window", "root", p.as_str()]),
        ];
        let mut done = false;
        for (prog, args) in candidates {
            if prog == "grim" && !wayland {
                continue;
            }
            if !util::which(prog) {
                continue;
            }
            if util::run(prog, &args, None, t).await.map(|o| o.success()).unwrap_or(false) && path.exists() {
                done = true;
                break;
            }
        }
        if !done {
            bail!("no screenshot tool found — install one of: grim (Wayland), gnome-screenshot, spectacle, scrot, maim or imagemagick");
        }
    }
    if !path.exists() {
        bail!("screenshot failed (no file produced)");
    }
    let img = load_image_file(&path);
    let _ = std::fs::remove_file(&path);
    img
}
