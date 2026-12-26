//! Procedural FluxPad brand icon generator (calm Apple-inspired glass squircle + Win32 HICON).

fn rounded_rect_sdf(px: f32, py: f32, cx: f32, cy: f32, hw: f32, hh: f32, r: f32) -> f32 {
    let qx = (px - cx).abs() - hw + r;
    let qy = (py - cy).abs() - hh + r;
    let out = qx.max(0.0).hypot(qy.max(0.0));
    let inside = qx.max(qy).min(0.0);
    out + inside - r
}

fn segment_dist(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let pax = px - ax;
    let pay = py - ay;
    let bax = bx - ax;
    let bay = by - ay;
    let denom = (bax * bax + bay * bay).max(1e-6);
    let h = ((pax * bax + pay * bay) / denom).clamp(0.0, 1.0);
    (pax - bax * h).hypot(pay - bay * h)
}

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t.clamp(0.0, 1.0)
}

fn blend_over(dst: &mut [u8; 4], sr: f32, sg: f32, sb: f32, sa: f32) {
    let sa = sa.clamp(0.0, 1.0);
    let da = dst[3] as f32 / 255.0;
    let out_a = sa + da * (1.0 - sa);
    if out_a <= 1e-5 {
        *dst = [0, 0, 0, 0];
        return;
    }
    let dr = dst[0] as f32 / 255.0;
    let dg = dst[1] as f32 / 255.0;
    let db = dst[2] as f32 / 255.0;
    let r = (sr * sa + dr * da * (1.0 - sa)) / out_a;
    let g = (sg * sa + dg * da * (1.0 - sa)) / out_a;
    let b = (sb * sa + db * da * (1.0 - sa)) / out_a;
    dst[0] = (r.clamp(0.0, 1.0) * 255.0).round() as u8;
    dst[1] = (g.clamp(0.0, 1.0) * 255.0).round() as u8;
    dst[2] = (b.clamp(0.0, 1.0) * 255.0).round() as u8;
    dst[3] = (out_a.clamp(0.0, 1.0) * 255.0).round() as u8;
}

/// Generates an Apple-inspired graphite & blue glass squircle icon of `size x size`.
pub fn generate_rgba(size: u32) -> Vec<u8> {
    let s = size as f32;
    let mut out = vec![0u8; (size * size * 4) as usize];
    for y in 0..size {
        for x in 0..size {
            let u = (x as f32 + 0.5) / s;
            let v = (y as f32 + 0.5) / s;
            let mut px = [0u8; 4];

            // Outer Apple-proportioned squircle.
            let tile_d = rounded_rect_sdf(u, v, 0.5, 0.5, 0.45, 0.45, 0.225);
            let tile_a = (0.5 - tile_d * s).clamp(0.0, 1.0);
            if tile_a > 0.0 {
                // Soft vertical graphite-to-system-blue gradient.
                let br = mix(0.18, 0.07, v);
                let bg = mix(0.46, 0.27, v);
                let bb = mix(0.95, 0.72, v);
                blend_over(&mut px, br, bg, bb, tile_a);

                // Subtle top specular sheen (overhead light).
                let sheen = (1.0 - (u - 0.5).hypot((v - 0.14) * 1.6) / 0.65)
                    .max(0.0)
                    .powf(1.8)
                    * 0.34;
                blend_over(&mut px, 1.0, 1.0, 1.0, sheen * tile_a);

                // Crisp directional inner rim highlight.
                let rim_band = (1.0 - ((tile_d.abs() - 0.012).max(0.0) * s * 0.9)).clamp(0.0, 1.0);
                let dir_light = ((1.0 - v) * 0.8 + (1.0 - u) * 0.2).clamp(0.18, 1.0);
                blend_over(&mut px, 1.0, 1.0, 1.0, rim_band * 0.36 * dir_light * tile_a);

                // Translucent frosted trackpad plate centered inside.
                let pad_d = rounded_rect_sdf(u, v, 0.5, 0.51, 0.285, 0.215, 0.068);
                let pad_fill_a = (0.5 - pad_d * s).clamp(0.0, 1.0);
                blend_over(&mut px, 1.0, 1.0, 1.0, pad_fill_a * 0.16);
                let pad_rim_a = (0.5 - (pad_d.abs() - 0.016) * s).clamp(0.0, 1.0);
                blend_over(&mut px, 1.0, 1.0, 1.0, pad_rim_a * 0.82);

                // Soft gesture wave stroke inside trackpad.
                let d1 = segment_dist(u, v, 0.33, 0.58, 0.45, 0.46);
                let d2 = segment_dist(u, v, 0.45, 0.46, 0.55, 0.59);
                let d3 = segment_dist(u, v, 0.55, 0.59, 0.67, 0.46);
                let wave_d = d1.min(d2).min(d3) - 0.025;
                let wave_a = (0.5 - wave_d * s).clamp(0.0, 1.0);
                blend_over(&mut px, 1.0, 1.0, 1.0, wave_a * 0.96);

                // Clean white contact dot.
                let dot_d = (u - 0.67).hypot(v - 0.46) - 0.044;
                let dot_a = (0.5 - dot_d * s).clamp(0.0, 1.0);
                blend_over(&mut px, 1.0, 1.0, 1.0, dot_a);
            }

            let idx = ((y * size + x) * 4) as usize;
            out[idx..idx + 4].copy_from_slice(&px);
        }
    }
    out
}

pub fn window_icon() -> eframe::egui::IconData {
    let size = 64u32;
    eframe::egui::IconData {
        rgba: generate_rgba(size),
        width: size,
        height: size,
    }
}

/// Creates a Win32 HICON (for the system tray) from the procedural icon.
pub unsafe fn create_tray_hicon(size: u32) -> isize {
    #[repr(C)]
    struct BitmapInfoHeader {
        bi_size: u32,
        bi_width: i32,
        bi_height: i32,
        bi_planes: u16,
        bi_bit_count: u16,
        bi_compression: u32,
        bi_size_image: u32,
        bi_xpels: i32,
        bi_ypels: i32,
        bi_clr_used: u32,
        bi_clr_important: u32,
    }
    #[repr(C)]
    struct IconInfo {
        f_icon: i32,
        x_hotspot: u32,
        y_hotspot: u32,
        hbm_mask: isize,
        hbm_color: isize,
    }
    #[link(name = "gdi32")]
    extern "system" {
        fn CreateDIBSection(
            hdc: isize,
            pbmi: *const BitmapInfoHeader,
            usage: u32,
            ppv_bits: *mut *mut u8,
            h_section: isize,
            offset: u32,
        ) -> isize;
        fn CreateBitmap(w: i32, h: i32, planes: u32, bpp: u32, bits: *const u8) -> isize;
        fn DeleteObject(obj: isize) -> i32;
    }
    #[link(name = "user32")]
    extern "system" {
        fn CreateIconIndirect(info: *const IconInfo) -> isize;
    }

    let rgba = generate_rgba(size);
    let bih = BitmapInfoHeader {
        bi_size: std::mem::size_of::<BitmapInfoHeader>() as u32,
        bi_width: size as i32,
        bi_height: -(size as i32),
        bi_planes: 1,
        bi_bit_count: 32,
        bi_compression: 0,
        bi_size_image: 0,
        bi_xpels: 0,
        bi_ypels: 0,
        bi_clr_used: 0,
        bi_clr_important: 0,
    };
    let mut bits: *mut u8 = std::ptr::null_mut();
    let hbm_color = CreateDIBSection(0, &bih, 0, &mut bits, 0, 0);
    if hbm_color == 0 || bits.is_null() {
        return 0;
    }
    let dst = std::slice::from_raw_parts_mut(bits, (size * size * 4) as usize);
    for (d, s) in dst.chunks_exact_mut(4).zip(rgba.chunks_exact(4)) {
        d[0] = s[2];
        d[1] = s[1];
        d[2] = s[0];
        d[3] = s[3];
    }
    let mask_stride = (((size + 31) / 32) * 4) as usize;
    let mask = vec![0u8; mask_stride * size as usize];
    let hbm_mask = CreateBitmap(size as i32, size as i32, 1, 1, mask.as_ptr());
    let info = IconInfo {
        f_icon: 1,
        x_hotspot: 0,
        y_hotspot: 0,
        hbm_mask,
        hbm_color,
    };
    let hicon = CreateIconIndirect(&info);
    if hbm_mask != 0 {
        DeleteObject(hbm_mask);
    }
    DeleteObject(hbm_color);
    hicon
}
