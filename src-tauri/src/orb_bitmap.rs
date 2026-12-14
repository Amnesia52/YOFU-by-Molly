//! Orb из исходника 1024px, уменьшенный Lanczos и с предмноженной альфой
//! (UpdateLayeredWindow иначе даёт ступеньки и тёмную кайму).

const SRC_PNG: &[u8] = include_bytes!("../icons/molly-source.png");

/// size×size, BGRA top-down, альфа предмножена.
pub fn render_orb_bgra(size: u32) -> Vec<u8> {
    let src = image::load_from_memory(SRC_PNG).expect("molly orb png");
    let margin = (size / 14).max(6);
    let inner = size.saturating_sub(margin * 2).max(1);
    let fitted = src.resize(inner, inner, image::imageops::FilterType::Lanczos3);
    let rgba = fitted.to_rgba8();
    let (fw, fh) = rgba.dimensions();
    let ox = (size as i32 - fw as i32) / 2;
    let oy = (size as i32 - fh as i32) / 2;
    let mut out = vec![0u8; (size as usize) * (size as usize) * 4];

    let shadow = (size as i32 / 28).max(2);
    stamp(&mut out, size, &rgba, ox, oy + shadow, shadow_pixel);
    stamp(&mut out, size, &rgba, ox, oy, sprite_pixel);
    out
}

fn shadow_pixel(px: &image::Rgba<u8>) -> Option<(u8, u8, u8, u8)> {
    let a = px[3];
    if a < 12 {
        return None;
    }
    let sa = (u16::from(a) * 70 / 255) as u8;
    Some((0, 0, 0, sa))
}

fn sprite_pixel(px: &image::Rgba<u8>) -> Option<(u8, u8, u8, u8)> {
    if px[3] == 0 {
        return None;
    }
    Some((px[0], px[1], px[2], px[3]))
}

fn stamp(
    out: &mut [u8],
    size: u32,
    rgba: &image::RgbaImage,
    ox: i32,
    oy: i32,
    map: fn(&image::Rgba<u8>) -> Option<(u8, u8, u8, u8)>,
) {
    let (fw, fh) = rgba.dimensions();
    for y in 0..fh {
        for x in 0..fw {
            let Some((sr, sg, sb, sa)) = map(rgba.get_pixel(x, y)) else {
                continue;
            };
            let dx = x as i32 + ox;
            let dy = y as i32 + oy;
            if dx < 0 || dy < 0 || dx >= size as i32 || dy >= size as i32 {
                continue;
            }
            let i = ((dy as u32 * size + dx as u32) * 4) as usize;
            over(&mut out[i..i + 4], sr, sg, sb, sa);
        }
    }
}

/// Src-over в предмноженном BGRA.
fn over(dst: &mut [u8], sr: u8, sg: u8, sb: u8, sa: u8) {
    let sa_u = u16::from(sa);
    let inv = 255 - sa_u;
    let srp = u16::from(sr) * sa_u / 255;
    let sgp = u16::from(sg) * sa_u / 255;
    let sbp = u16::from(sb) * sa_u / 255;
    dst[0] = (sbp + u16::from(dst[0]) * inv / 255) as u8;
    dst[1] = (sgp + u16::from(dst[1]) * inv / 255) as u8;
    dst[2] = (srp + u16::from(dst[2]) * inv / 255) as u8;
    dst[3] = (sa_u + u16::from(dst[3]) * inv / 255) as u8;
}
