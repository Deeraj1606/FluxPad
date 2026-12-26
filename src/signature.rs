//! Local Trackpad Signature Calligraphy Studio.
//! Renders velocity-tapered ink strokes into crisp transparent PNGs saved locally
//! under `%LOCALAPPDATA%\FluxPad\signatures\`, and places both `PNG` (transparency!)
//! and `CF_DIB` fallback onto the Windows clipboard with optional auto `Ctrl+V`.

use crate::core::{settings_dir, Point};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::PathBuf,
};

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum InkColor {
    Black,
    Blue,
    Crimson,
    White,
}

impl InkColor {
    pub const ALL: [Self; 4] = [Self::Black, Self::Blue, Self::Crimson, Self::White];

    pub fn label(self) -> &'static str {
        match self {
            Self::Black => "Obsidian black",
            Self::Blue => "Fountain blue",
            Self::Crimson => "Crimson",
            Self::White => "Pure white",
        }
    }

    pub fn rgb(self) -> [u8; 3] {
        match self {
            Self::Black => [18, 20, 24],
            Self::Blue => [18, 62, 168],
            Self::Crimson => [176, 30, 48],
            Self::White => [248, 250, 252],
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SignatureAsset {
    pub name: String,
    pub strokes: Vec<Vec<Point>>,
    pub color: InkColor,
    pub thickness: f32,
}

pub fn signatures_dir() -> PathBuf {
    settings_dir().join("signatures")
}

fn sanitize_name(name: &str) -> String {
    let clean: String = name
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == '-' || *c == '_' || *c == ' ')
        .collect();
    let trimmed = clean.trim();
    if trimmed.is_empty() {
        "Signature".into()
    } else {
        trimmed.to_string()
    }
}

pub fn png_path(name: &str) -> PathBuf {
    signatures_dir().join(format!("{}.png", sanitize_name(name)))
}

fn json_path(name: &str) -> PathBuf {
    signatures_dir().join(format!("{}.json", sanitize_name(name)))
}

/// Renders strokes onto a transparent RGBA canvas with smooth velocity-tapered ink.
pub fn render_signature_rgba(
    strokes: &[Vec<Point>],
    color: InkColor,
    thickness: f32,
    width: u32,
    height: u32,
) -> Vec<u8> {
    let w = width as usize;
    let h = height as usize;
    let mut alpha = vec![0.0f32; w * h];
    let pad = 22.0f32;

    // Auto-fit bounding box tightly while preserving aspect ratio.
    let mut min_x = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for s in strokes {
        for p in s {
            min_x = min_x.min(p.x);
            max_x = max_x.max(p.x);
            min_y = min_y.min(p.y);
            max_y = max_y.max(p.y);
        }
    }
    if !min_x.is_finite() {
        return vec![0u8; w * h * 4];
    }
    let span_x = (max_x - min_x).max(0.05);
    let span_y = (max_y - min_y).max(0.05);
    let avail_w = (width as f32 - pad * 2.0).max(1.0);
    let avail_h = (height as f32 - pad * 2.0).max(1.0);
    let scale = (avail_w / span_x).min(avail_h / span_y);
    let off_x = (width as f32 - span_x * scale) * 0.5;
    let off_y = (height as f32 - span_y * scale) * 0.5;
    let map = |p: Point| ((p.x - min_x) * scale + off_x, (p.y - min_y) * scale + off_y);

    let mut draw_tapered_seg = |ax: f32, ay: f32, bx: f32, by: f32, r_a: f32, r_b: f32| {
        let r_max = r_a.max(r_b) + 1.5;
        let x0 = (ax.min(bx) - r_max).floor().max(0.0) as usize;
        let y0 = (ay.min(by) - r_max).floor().max(0.0) as usize;
        let x1 = (ax.max(bx) + r_max).ceil().min(w as f32) as usize;
        let y1 = (ay.max(by) + r_max).ceil().min(h as f32) as usize;
        let bax = bx - ax;
        let bay = by - ay;
        let denom = (bax * bax + bay * bay).max(1e-5);
        for y in y0..y1 {
            let py = y as f32 + 0.5;
            for x in x0..x1 {
                let px = x as f32 + 0.5;
                let t = (((px - ax) * bax + (py - ay) * bay) / denom).clamp(0.0, 1.0);
                let dist = (px - (ax + bax * t)).hypot(py - (ay + bay * t));
                let r = r_a + (r_b - r_a) * t;
                let cov = ((0.7 - (dist - r)) / 1.4).clamp(0.0, 1.0);
                let cov = cov * cov * (3.0 - 2.0 * cov);
                let idx = y * w + x;
                if cov > alpha[idx] {
                    alpha[idx] = cov;
                }
            }
        }
    };

    let base_r = thickness.clamp(1.5, 10.0) * 0.9;
    for s in strokes {
        if s.len() < 2 {
            continue;
        }
        let mut prev_r = base_r * 0.72;
        for win in s.windows(2) {
            let (ax, ay) = map(win[0]);
            let (bx, by) = map(win[1]);
            let speed = (bx - ax).hypot(by - ay);
            // Calligraphy taper: slower curve -> slightly fuller stroke, fast tail -> sharper tip.
            let target_r = (base_r * (1.28 - (speed / 28.0).clamp(0.0, 0.72)))
                .clamp(base_r * 0.45, base_r * 1.32);
            let next_r = prev_r * 0.6 + target_r * 0.4;
            draw_tapered_seg(ax, ay, bx, by, prev_r, next_r);
            prev_r = next_r;
        }
    }

    let [cr, cg, cb] = color.rgb();
    let mut out = vec![0u8; w * h * 4];
    for (dst, &a) in out.chunks_exact_mut(4).zip(alpha.iter()) {
        let av = (a * 255.0).round() as u8;
        if av > 0 {
            dst[0] = cr;
            dst[1] = cg;
            dst[2] = cb;
            dst[3] = av;
        }
    }
    out
}

pub fn save_signature(asset: &SignatureAsset) -> Result<PathBuf, String> {
    if asset.strokes.is_empty() {
        return Err("Draw your signature first.".into());
    }
    let dir = signatures_dir();
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let name = sanitize_name(&asset.name);
    let clean = SignatureAsset {
        name: name.clone(),
        ..asset.clone()
    };

    // Save vector JSON
    let json = serde_json::to_string_pretty(&clean).map_err(|e| e.to_string())?;
    fs::write(json_path(&name), json).map_err(|e| e.to_string())?;

    // Save crisp high-res transparent PNG (800 x 300)
    let w = 800u32;
    let h = 300u32;
    let rgba = render_signature_rgba(&clean.strokes, clean.color, clean.thickness * 1.8, w, h);
    let out_png = png_path(&name);
    let file = fs::File::create(&out_png).map_err(|e| e.to_string())?;
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w, h);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut writer = enc.write_header().map_err(|e| e.to_string())?;
    writer.write_image_data(&rgba).map_err(|e| e.to_string())?;
    writer.finish().map_err(|e| e.to_string())?;
    Ok(out_png)
}

pub fn list_signatures() -> Vec<SignatureAsset> {
    let dir = signatures_dir();
    let Ok(entries) = fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let p = entry.path();
        if p.extension().and_then(|s| s.to_str()) == Some("json") {
            if let Ok(raw) = fs::read_to_string(&p) {
                if let Ok(asset) = serde_json::from_str::<SignatureAsset>(&raw) {
                    out.push(asset);
                }
            }
        }
    }
    out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    out
}

pub fn delete_signature(name: &str) {
    let _ = fs::remove_file(json_path(name));
    let _ = fs::remove_file(png_path(name));
}

/// Copies a saved signature's transparent PNG (`PNG` clipboard format) AND `CF_DIB` fallback
/// to the Windows clipboard, optionally firing `Ctrl+V` into the active app!
pub fn paste_signature(name: &str, auto_paste: bool) -> Result<String, String> {
    let path = png_path(name);
    let png_bytes = fs::read(&path).map_err(|_| format!("Signature \"{name}\" not found."))?;
    put_png_on_clipboard(&png_bytes)?;
    if auto_paste {
        std::thread::sleep(std::time::Duration::from_millis(80));
        let _ = crate::win_actions::send_hotkey("Ctrl+V");
        Ok(format!("Pasted signature \"{name}\""))
    } else {
        Ok(format!("Copied signature \"{name}\" (PNG)"))
    }
}

/// Converts RGBA signature PNG bytes into a white-backed bottom-up 32-bit `CF_DIB` payload
/// so legacy apps that ignore the `"PNG"` clipboard format still paste cleanly.
fn png_to_cf_dib(png_bytes: &[u8]) -> Option<Vec<u8>> {
    let decoder = png::Decoder::new(std::io::Cursor::new(png_bytes));
    let mut reader = decoder.read_info().ok()?;
    let mut buf = vec![0u8; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buf).ok()?;
    let w = info.width as usize;
    let h = info.height as usize;
    if w == 0 || h == 0 || info.color_type != png::ColorType::Rgba {
        return None;
    }
    let header_len = 40usize;
    let mut dib = vec![0u8; header_len + w * h * 4];
    dib[0..4].copy_from_slice(&40u32.to_le_bytes()); // biSize
    dib[4..8].copy_from_slice(&(w as i32).to_le_bytes()); // biWidth
    dib[8..12].copy_from_slice(&(h as i32).to_le_bytes()); // biHeight (positive = bottom-up)
    dib[12..14].copy_from_slice(&1u16.to_le_bytes()); // biPlanes
    dib[14..16].copy_from_slice(&32u16.to_le_bytes()); // biBitCount
    // Composite RGBA over crisp white for legacy non-alpha targets.
    let stride = w * 4;
    for y in 0..h {
        let src_row = (h - 1 - y) * stride;
        let dst_row = header_len + y * stride;
        for x in 0..w {
            let s = src_row + x * 4;
            let d = dst_row + x * 4;
            let a = buf[s + 3] as f32 / 255.0;
            let inv = 1.0 - a;
            let r = (buf[s] as f32 * a + 255.0 * inv).round().clamp(0.0, 255.0) as u8;
            let g = (buf[s + 1] as f32 * a + 255.0 * inv).round().clamp(0.0, 255.0) as u8;
            let b = (buf[s + 2] as f32 * a + 255.0 * inv).round().clamp(0.0, 255.0) as u8;
            dib[d] = b;
            dib[d + 1] = g;
            dib[d + 2] = r;
            dib[d + 3] = 255;
        }
    }
    Some(dib)
}

fn put_png_on_clipboard(png_bytes: &[u8]) -> Result<(), String> {
    #[link(name = "user32")]
    extern "system" {
        fn OpenClipboard(hwnd: isize) -> i32;
        fn EmptyClipboard() -> i32;
        fn CloseClipboard() -> i32;
        fn SetClipboardData(fmt: u32, mem: isize) -> isize;
        fn RegisterClipboardFormatW(name: *const u16) -> u32;
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GlobalAlloc(flags: u32, bytes: usize) -> isize;
        fn GlobalLock(mem: isize) -> *mut u8;
        fn GlobalUnlock(mem: isize) -> i32;
        fn GlobalFree(mem: isize) -> isize;
    }
    let set_bytes = |fmt: u32, data: &[u8]| unsafe {
        if fmt == 0 || data.is_empty() {
            return;
        }
        let h = GlobalAlloc(0x0002, data.len());
        if h != 0 {
            let p = GlobalLock(h);
            if !p.is_null() {
                std::ptr::copy_nonoverlapping(data.as_ptr(), p, data.len());
                GlobalUnlock(h);
                if SetClipboardData(fmt, h) == 0 {
                    GlobalFree(h);
                }
            } else {
                GlobalFree(h);
            }
        }
    };
    unsafe {
        let mut opened = false;
        for _ in 0..6 {
            if OpenClipboard(0) != 0 {
                opened = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        if !opened {
            return Err("Could not open clipboard (busy in another app).".into());
        }
        EmptyClipboard();
        let fmt_name: Vec<u16> = "PNG\0".encode_utf16().collect();
        let png_fmt = RegisterClipboardFormatW(fmt_name.as_ptr());
        set_bytes(png_fmt, png_bytes);
        if let Some(dib) = png_to_cf_dib(png_bytes) {
            set_bytes(8, &dib); // CF_DIB fallback
        }
        CloseClipboard();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signature_render_and_cf_dib_fallback() {
        let strokes = vec![vec![
            Point { x: 0.1, y: 0.5 },
            Point { x: 0.5, y: 0.2 },
            Point { x: 0.9, y: 0.6 },
        ]];
        let rgba = render_signature_rgba(&strokes, InkColor::Blue, 3.0, 120, 60);
        assert_eq!(rgba.len(), 120 * 60 * 4);
        assert!(rgba.chunks_exact(4).any(|p| p[3] > 0), "expected ink pixels");

        let mut png_bytes = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut png_bytes, 120, 60);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            let mut w = enc.write_header().unwrap();
            w.write_image_data(&rgba).unwrap();
            w.finish().unwrap();
        }
        let dib = png_to_cf_dib(&png_bytes).expect("CF_DIB should decode");
        assert_eq!(dib.len(), 40 + 120 * 60 * 4);
        assert_eq!(u32::from_le_bytes([dib[0], dib[1], dib[2], dib[3]]), 40);
        // Transparent background pixel composited onto crisp white!
        assert_eq!(&dib[40..44], &[255, 255, 255, 255]);
    }
}
