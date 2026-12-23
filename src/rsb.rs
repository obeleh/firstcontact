//! Red Storm Entertainment `.rsb` bitmap decoder and zero-dependency PNG
//! encoder for `fc-map-convert` (Issue #56).
//!
//! Supports uncompressed GR1 `.rsb` bitmaps (RGB565, ARGB4444, ARGB1555,
//! BGR888, BGRA8888) across versions 1–6 and writes standard RGBA8 PNG files
//! without adding external crate dependencies.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RsbImage {
    pub version: u32,
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl RsbImage {
    /// Average RGB across opaque pixels (`alpha >= 128`), or all pixels if
    /// fully transparent. Useful for picking a matching First Contact surface
    /// tint when a texture is present alongside a `.map` file.
    pub fn average_rgb(&self) -> [u8; 3] {
        let mut r_sum: u64 = 0;
        let mut g_sum: u64 = 0;
        let mut b_sum: u64 = 0;
        let mut count: u64 = 0;
        for px in self.rgba.chunks_exact(4) {
            if px[3] >= 128 {
                r_sum += u64::from(px[0]);
                g_sum += u64::from(px[1]);
                b_sum += u64::from(px[2]);
                count += 1;
            }
        }
        if count == 0 {
            for px in self.rgba.chunks_exact(4) {
                r_sum += u64::from(px[0]);
                g_sum += u64::from(px[1]);
                b_sum += u64::from(px[2]);
                count += 1;
            }
        }
        if count == 0 {
            return [128, 128, 128];
        }
        [
            (r_sum / count) as u8,
            (g_sum / count) as u8,
            (b_sum / count) as u8,
        ]
    }

    pub fn to_png_bytes(&self) -> Vec<u8> {
        encode_png_rgba(self.width, self.height, &self.rgba)
    }

    /// Sample RGB at wrapped `(u, v)` in linear `[0..1]` space (for baking macro
    /// ground colors into `COLOR_0` when pairing with a repeating detail texture).
    pub fn sample_rgb_linear(&self, u: f32, v: f32) -> [f32; 3] {
        let u = u.rem_euclid(1.0);
        let v = v.rem_euclid(1.0);
        let x = ((u * self.width as f32).floor() as u32).min(self.width.saturating_sub(1));
        let y = ((v * self.height as f32).floor() as u32).min(self.height.saturating_sub(1));
        let idx = ((y * self.width + x) * 4) as usize;
        let to_lin = |c: u8| {
            let s = f32::from(c) / 255.0;
            s.powf(2.2)
        };
        [
            to_lin(self.rgba[idx]),
            to_lin(self.rgba[idx + 1]),
            to_lin(self.rgba[idx + 2]),
        ]
    }

    /// Encode a grayscale detail texture brightened to match DirectX `MODULATE2X`
    /// so `macro_color * detail` preserves natural daylight brightness and crisp
    /// grass/soil micro-detail.
    pub fn to_modulate2x_png_bytes(&self) -> Vec<u8> {
        let mut boosted = Vec::with_capacity(self.rgba.len());
        for px in self.rgba.chunks_exact(4) {
            for &c in &px[..3] {
                let v = ((f32::from(c) / 255.0) * 1.85).clamp(0., 1.);
                boosted.push((v * 255.0).round() as u8);
            }
            boosted.push(px[3]);
        }
        encode_png_rgba(self.width, self.height, &boosted)
    }
}

fn read_u32(bytes: &[u8], off: usize) -> Result<u32, String> {
    let slice = bytes
        .get(off..off + 4)
        .ok_or_else(|| format!("RSB truncated at offset {off}"))?;
    Ok(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn expand_bits(val: u32, bits: u32) -> u8 {
    match bits {
        0 => 255,
        1 => {
            if val != 0 {
                255
            } else {
                0
            }
        }
        4 => ((val & 0xF) * 17) as u8,
        5 => (((val & 0x1F) * 255 + 15) / 31) as u8,
        6 => (((val & 0x3F) * 255 + 31) / 63) as u8,
        8 => (val & 0xFF) as u8,
        _ => {
            let max = (1u32 << bits) - 1;
            (((val & max) * 255 + max / 2) / max) as u8
        }
    }
}

pub fn parse_rsb(bytes: &[u8]) -> Result<RsbImage, String> {
    if bytes.len() < 28 {
        return Err(format!(
            "RSB file too small ({} bytes, expected >= 28)",
            bytes.len()
        ));
    }
    let version = read_u32(bytes, 0)?;
    let width = read_u32(bytes, 4)?;
    let height = read_u32(bytes, 8)?;
    let r_bits = read_u32(bytes, 12)?;
    let g_bits = read_u32(bytes, 16)?;
    let b_bits = read_u32(bytes, 20)?;
    let a_bits = read_u32(bytes, 24)?;

    if width == 0 || height == 0 || width > 4096 || height > 4096 {
        return Err(format!(
            "invalid RSB dimensions {width}x{height} (version {version})"
        ));
    }
    let total_bits = r_bits + g_bits + b_bits + a_bits;
    if total_bits == 0 || total_bits % 8 != 0 || total_bits > 32 {
        return Err(format!(
            "unsupported RSB pixel layout ({r_bits},{g_bits},{b_bits},{a_bits}) in version {version}"
        ));
    }
    let bpp = (total_bits / 8) as usize;
    let pixel_count = (width as usize)
        .checked_mul(height as usize)
        .ok_or_else(|| "RSB dimension overflow".to_owned())?;
    let data_bytes = pixel_count
        .checked_mul(bpp)
        .ok_or_else(|| "RSB pixel byte overflow".to_owned())?;
    let pixels = bytes.get(28..28 + data_bytes).ok_or_else(|| {
        format!(
            "RSB pixel data truncated (need {} bytes, file has {})",
            28 + data_bytes,
            bytes.len()
        )
    })?;

    let mut rgba = Vec::with_capacity(pixel_count * 4);
    match (r_bits, g_bits, b_bits, a_bits) {
        (5, 6, 5, 0) => {
            for px in pixels.chunks_exact(2) {
                let v = u16::from_le_bytes([px[0], px[1]]) as u32;
                let r = expand_bits(v >> 11, 5);
                let g = expand_bits(v >> 5, 6);
                let b = expand_bits(v, 5);
                rgba.extend_from_slice(&[r, g, b, 255]);
            }
        }
        (4, 4, 4, 4) => {
            for px in pixels.chunks_exact(2) {
                let v = u16::from_le_bytes([px[0], px[1]]) as u32;
                let a = expand_bits(v >> 12, 4);
                let r = expand_bits(v >> 8, 4);
                let g = expand_bits(v >> 4, 4);
                let b = expand_bits(v, 4);
                rgba.extend_from_slice(&[r, g, b, a]);
            }
        }
        (5, 5, 5, 1) => {
            for px in pixels.chunks_exact(2) {
                let v = u16::from_le_bytes([px[0], px[1]]) as u32;
                let a = expand_bits(v >> 15, 1);
                let r = expand_bits(v >> 10, 5);
                let g = expand_bits(v >> 5, 5);
                let b = expand_bits(v, 5);
                rgba.extend_from_slice(&[r, g, b, a]);
            }
        }
        (8, 8, 8, 0) => {
            for px in pixels.chunks_exact(3) {
                rgba.extend_from_slice(&[px[2], px[1], px[0], 255]);
            }
        }
        (8, 8, 8, 8) => {
            for px in pixels.chunks_exact(4) {
                rgba.extend_from_slice(&[px[2], px[1], px[0], px[3]]);
            }
        }
        other => {
            return Err(format!(
                "unsupported RSB channel bit depths {other:?} in version {version}"
            ));
        }
    }

    Ok(RsbImage {
        version,
        width,
        height,
        rgba,
    })
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            if crc & 1 != 0 {
                crc = (crc >> 1) ^ 0xEDB8_8320;
            } else {
                crc >>= 1;
            }
        }
    }
    !crc
}

fn adler32(data: &[u8]) -> u32 {
    let mut a: u32 = 1;
    let mut b: u32 = 0;
    for &byte in data {
        a = (a + u32::from(byte)) % 65521;
        b = (b + a) % 65521;
    }
    (b << 16) | a
}

fn write_png_chunk(out: &mut Vec<u8>, kind: &[u8; 4], payload: &[u8]) {
    out.extend_from_slice(&(payload.len() as u32).to_be_bytes());
    let crc_start = out.len();
    out.extend_from_slice(kind);
    out.extend_from_slice(payload);
    let crc = crc32(&out[crc_start..]);
    out.extend_from_slice(&crc.to_be_bytes());
}

/// Encode RGBA8 pixels into a standard uncompressed (zlib-stored) PNG file.
pub fn encode_png_rgba(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    let row_bytes = (width as usize) * 4;
    let mut raw = Vec::with_capacity((row_bytes + 1) * (height as usize));
    for row in rgba.chunks_exact(row_bytes).take(height as usize) {
        raw.push(0); // Filter type 0 (None)
        raw.extend_from_slice(row);
    }

    // Wrap raw scanlines in a valid zlib stream using uncompressed DEFLATE blocks.
    let mut zlib = Vec::with_capacity(raw.len() + (raw.len() / 65535 + 1) * 5 + 6);
    zlib.extend_from_slice(&[0x78, 0x01]); // CMF=8 (deflate), FLG=1 (fastest, valid check)
    let mut offset = 0;
    while offset < raw.len() {
        let chunk_len = (raw.len() - offset).min(65535);
        let is_final = offset + chunk_len == raw.len();
        zlib.push(u8::from(is_final));
        let len16 = chunk_len as u16;
        zlib.extend_from_slice(&len16.to_le_bytes());
        zlib.extend_from_slice(&(!len16).to_le_bytes());
        zlib.extend_from_slice(&raw[offset..offset + chunk_len]);
        offset += chunk_len;
    }
    if raw.is_empty() {
        zlib.extend_from_slice(&[0x01, 0x00, 0x00, 0xFF, 0xFF]);
    }
    zlib.extend_from_slice(&adler32(&raw).to_be_bytes());

    let mut out = Vec::with_capacity(zlib.len() + 64);
    out.extend_from_slice(b"\x89PNG\r\n\x1a\n");

    let mut ihdr = [0u8; 13];
    ihdr[0..4].copy_from_slice(&width.to_be_bytes());
    ihdr[4..8].copy_from_slice(&height.to_be_bytes());
    ihdr[8] = 8; // bit depth
    ihdr[9] = 6; // color type RGBA
    ihdr[10] = 0;
    ihdr[11] = 0;
    ihdr[12] = 0;
    write_png_chunk(&mut out, b"IHDR", &ihdr);
    write_png_chunk(&mut out, b"IDAT", &zlib);
    write_png_chunk(&mut out, b"IEND", &[]);
    out
}

#[cfg(test)]
pub fn build_synthetic_rsb_rgb565(width: u32, height: u32, rgb: [u8; 3]) -> Vec<u8> {
    let mut out = Vec::new();
    for v in [6u32, width, height, 5, 6, 5, 0] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    let r5 = (u16::from(rgb[0]) >> 3) & 0x1F;
    let g6 = (u16::from(rgb[1]) >> 2) & 0x3F;
    let b5 = (u16::from(rgb[2]) >> 3) & 0x1F;
    let pixel = (r5 << 11) | (g6 << 5) | b5;
    for _ in 0..(width * height) {
        out.extend_from_slice(&pixel.to_le_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_rgb565_and_argb4444_rsb_and_encodes_valid_png() {
        let rsb_bytes = build_synthetic_rsb_rgb565(4, 2, [200, 120, 64]);
        let img = parse_rsb(&rsb_bytes).expect("parse synthetic RGB565 RSB");
        assert_eq!((img.width, img.height), (4, 2));
        let avg = img.average_rgb();
        assert!((avg[0] as i32 - 200).abs() <= 8);
        assert!((avg[1] as i32 - 120).abs() <= 8);
        assert!((avg[2] as i32 - 64).abs() <= 8);

        let png = img.to_png_bytes();
        assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));
        assert!(png.ends_with(b"IEND\xaeB`\x82"));

        // ARGB4444 with 50% alpha
        let mut a4 = Vec::new();
        for v in [5u32, 2, 2, 4, 4, 4, 4] {
            a4.extend_from_slice(&v.to_le_bytes());
        }
        // A=0x8, R=0xF, G=0x0, B=0x4 -> 0x8F04
        for _ in 0..4 {
            a4.extend_from_slice(&0x8F04u16.to_le_bytes());
        }
        let img4 = parse_rsb(&a4).expect("parse ARGB4444 RSB");
        assert_eq!(&img4.rgba[0..4], &[255, 0, 68, 136]);
    }
}
