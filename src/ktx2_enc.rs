//! Pure-Rust, zero-dependency KTX2 GPU-compressed texture encoder (#128).
//!
//! Encodes RGBA8 images into KTX2 v2.0 containers using **BC3 / DXT5 sRGB**
//! (`VK_FORMAT_BC3_SRGB_BLOCK = 138`, 8 bpp = 4x VRAM compression vs RGBA8)
//! with a full pre-baked mipmap chain (box-filtered for opaque textures,
//! coverage-preserving for alpha-masked foliage). Supported natively on macOS
//! Metal, Windows DX12/Vulkan, and Linux Vulkan via Bevy 0.18 / wgpu.

const KTX2_MAGIC: [u8; 12] = [
    0xAB, 0x4B, 0x54, 0x58, 0x20, 0x32, 0x30, 0xBB, 0x0D, 0x0A, 0x1A, 0x0A,
];
/// `VK_FORMAT_BC3_SRGB_BLOCK` (DXT5 RGBA sRGB, 16 bytes per 4x4 texel block).
pub const VK_FORMAT_BC3_SRGB_BLOCK: u32 = 138;

fn rgb8_to_rgb565(r: u8, g: u8, b: u8) -> u16 {
    (((r as u16) >> 3) << 11) | (((g as u16) >> 2) << 5) | ((b as u16) >> 3)
}

fn rgb565_to_rgb8(c: u16) -> [i32; 3] {
    let r5 = ((c >> 11) & 0x1F) as i32;
    let g6 = ((c >> 5) & 0x3F) as i32;
    let b5 = (c & 0x1F) as i32;
    [
        (r5 << 3) | (r5 >> 2),
        (g6 << 2) | (g6 >> 4),
        (b5 << 3) | (b5 >> 2),
    ]
}

/// Encode a single 4x4 RGBA8 block into 16 bytes of BC3 (DXT5):
/// 8-byte interpolated alpha block + 8-byte BC1 4-color RGB block.
fn encode_bc3_block(block: &[[u8; 4]; 16]) -> [u8; 16] {
    let mut out = [0u8; 16];

    // --- 1. Alpha block (8 bytes: a0, a1, 16 x 3-bit indices) ---
    let mut a_min = 255u8;
    let mut a_max = 0u8;
    for px in block {
        a_min = a_min.min(px[3]);
        a_max = a_max.max(px[3]);
    }
    let (a0, a1) = (a_max, a_min);
    out[0] = a0;
    out[1] = a1;

    let mut a_pal = [0i32; 8];
    a_pal[0] = a0 as i32;
    a_pal[1] = a1 as i32;
    if a0 > a1 {
        for i in 1..7 {
            a_pal[i + 1] = ((7 - i as i32) * a0 as i32 + (i as i32) * a1 as i32) / 7;
        }
    } else {
        for i in 1..5 {
            a_pal[i + 1] = ((5 - i as i32) * a0 as i32 + (i as i32) * a1 as i32) / 5;
        }
        a_pal[6] = 0;
        a_pal[7] = 255;
    }

    let mut a_bits = 0u64;
    for (idx, px) in block.iter().enumerate() {
        let a = px[3] as i32;
        let mut best_i = 0u64;
        let mut best_d = i32::MAX;
        for (pi, &pv) in a_pal.iter().enumerate() {
            let d = (a - pv).abs();
            if d < best_d {
                best_d = d;
                best_i = pi as u64;
            }
        }
        a_bits |= best_i << (idx * 3);
    }
    for i in 0..6 {
        out[2 + i] = ((a_bits >> (i * 8)) & 0xFF) as u8;
    }

    // --- 2. Color block (8 bytes: c0, c1 in RGB565 + 16 x 2-bit indices) ---
    let mut min_c = [255u8; 3];
    let mut max_c = [0u8; 3];
    for px in block {
        for ch in 0..3 {
            min_c[ch] = min_c[ch].min(px[ch]);
            max_c[ch] = max_c[ch].max(px[ch]);
        }
    }
    // Slight inset reduces quantization outlier error on smooth gradients.
    let mut inset = [0u8; 3];
    for ch in 0..3 {
        inset[ch] = (max_c[ch] - min_c[ch]) >> 4;
        min_c[ch] = min_c[ch].saturating_add(inset[ch]);
        max_c[ch] = max_c[ch].saturating_sub(inset[ch]);
    }
    let mut c0 = rgb8_to_rgb565(max_c[0], max_c[1], max_c[2]);
    let mut c1 = rgb8_to_rgb565(min_c[0], min_c[1], min_c[2]);
    if c0 < c1 {
        std::mem::swap(&mut c0, &mut c1);
    }
    out[8] = (c0 & 0xFF) as u8;
    out[9] = (c0 >> 8) as u8;
    out[10] = (c1 & 0xFF) as u8;
    out[11] = (c1 >> 8) as u8;

    let p0 = rgb565_to_rgb8(c0);
    let p1 = rgb565_to_rgb8(c1);
    let c_pal = if c0 > c1 {
        [
            p0,
            p1,
            [
                (2 * p0[0] + p1[0]) / 3,
                (2 * p0[1] + p1[1]) / 3,
                (2 * p0[2] + p1[2]) / 3,
            ],
            [
                (p0[0] + 2 * p1[0]) / 3,
                (p0[1] + 2 * p1[1]) / 3,
                (p0[2] + 2 * p1[2]) / 3,
            ],
        ]
    } else {
        [
            p0,
            p1,
            [
                (p0[0] + p1[0]) / 2,
                (p0[1] + p1[1]) / 2,
                (p0[2] + p1[2]) / 2,
            ],
            [0, 0, 0],
        ]
    };

    let mut c_bits = 0u32;
    for (idx, px) in block.iter().enumerate() {
        let mut best_i = 0u32;
        let mut best_d = i32::MAX;
        for (pi, pv) in c_pal.iter().enumerate() {
            let dr = px[0] as i32 - pv[0];
            let dg = px[1] as i32 - pv[1];
            let db = px[2] as i32 - pv[2];
            let d = dr * dr + dg * dg + db * db;
            if d < best_d {
                best_d = d;
                best_i = pi as u32;
            }
        }
        c_bits |= best_i << (idx * 2);
    }
    out[12..16].copy_from_slice(&c_bits.to_le_bytes());
    out
}

fn encode_bc3_level(rgba: &[u8], width: u32, height: u32) -> Vec<u8> {
    let bw = width.div_ceil(4);
    let bh = height.div_ceil(4);
    let mut out = Vec::with_capacity((bw * bh * 16) as usize);
    for by in 0..bh {
        for bx in 0..bw {
            let mut block = [[0u8; 4]; 16];
            for ly in 0..4 {
                let sy = (by * 4 + ly).min(height - 1);
                for lx in 0..4 {
                    let sx = (bx * 4 + lx).min(width - 1);
                    let i = ((sy * width + sx) * 4) as usize;
                    block[(ly * 4 + lx) as usize] =
                        [rgba[i], rgba[i + 1], rgba[i + 2], rgba[i + 3]];
                }
            }
            out.extend_from_slice(&encode_bc3_block(&block));
        }
    }
    out
}

fn downsample_2x(rgba: &[u8], w: u32, h: u32, alpha_mask: bool) -> (Vec<u8>, u32, u32) {
    let nw = (w / 2).max(1);
    let nh = (h / 2).max(1);
    let mut next = Vec::with_capacity((nw * nh * 4) as usize);
    for y in 0..nh {
        let sy0 = (y * 2).min(h - 1);
        let sy1 = (y * 2 + 1).min(h - 1);
        for x in 0..nw {
            let sx0 = (x * 2).min(w - 1);
            let sx1 = (x * 2 + 1).min(w - 1);
            let coords = [(sx0, sy0), (sx1, sy0), (sx0, sy1), (sx1, sy1)];
            let mut r_sum = 0u32;
            let mut g_sum = 0u32;
            let mut b_sum = 0u32;
            let mut a_sum = 0u32;
            let mut w_sum = 0u32;
            for (sx, sy) in coords {
                let i = ((sy * w + sx) * 4) as usize;
                let a = rgba[i + 3] as u32;
                a_sum += a;
                let weight = if alpha_mask && a > 0 { a } else { 1 };
                r_sum += rgba[i] as u32 * weight;
                g_sum += rgba[i + 1] as u32 * weight;
                b_sum += rgba[i + 2] as u32 * weight;
                w_sum += weight;
            }
            let denom = w_sum.max(1);
            next.push((r_sum / denom).min(255) as u8);
            next.push((g_sum / denom).min(255) as u8);
            next.push((b_sum / denom).min(255) as u8);
            let avg_a = ((a_sum + 2) / 4).min(255) as u8;
            // Mild coverage lift for alpha-masked foliage mip levels.
            let out_a = if alpha_mask && avg_a > 24 {
                ((avg_a as f32 * 1.12).min(255.0)) as u8
            } else {
                avg_a
            };
            next.push(out_a);
        }
    }
    (next, nw, nh)
}

/// Minimal valid KTX2 Data Format Descriptor (DFD) for `VK_FORMAT_BC3_SRGB_BLOCK`.
fn build_bc3_srgb_dfd() -> Vec<u8> {
    // 1 basic descriptor block (24 bytes) + 2 sample descriptors (16 bytes each) = 56 bytes + 4-byte totalSize = 60 bytes.
    let mut dfd = Vec::with_capacity(60);
    let total_size: u32 = 60;
    dfd.extend_from_slice(&total_size.to_le_bytes());
    // Basic DFD header (24 bytes): vendorId=0, descriptorType=0, versionNumber=2, descriptorBlockSize=56
    dfd.extend_from_slice(&0u32.to_le_bytes()); // vendorId (17b) | descriptorType (15b)
    dfd.extend_from_slice(&((56u32 << 16) | 2u32).to_le_bytes()); // versionNumber=2 | descriptorBlockSize=56
    // colorModel=130 (BC3), colorPrimaries=1 (BT709), transferFunction=2 (sRGB), flags=0
    dfd.extend_from_slice(&[130, 1, 2, 0]);
    // texelBlockDimension0..3 = (4-1, 4-1, 1-1, 1-1)
    dfd.extend_from_slice(&[3, 3, 0, 0]);
    // bytesPlane0..7 = [16, 0, 0, 0, 0, 0, 0, 0]
    dfd.extend_from_slice(&[16, 0, 0, 0, 0, 0, 0, 0]);
    // Sample 0: color (bitOffset=64, bitLength=63, channelType=0 color)
    dfd.extend_from_slice(&64u16.to_le_bytes());
    dfd.push(63);
    dfd.push(0);
    dfd.extend_from_slice(&[0, 0, 0, 0]);
    dfd.extend_from_slice(&0u32.to_le_bytes());
    dfd.extend_from_slice(&u32::MAX.to_le_bytes());
    // Sample 1: alpha (bitOffset=0, bitLength=63, channelType=15 alpha)
    dfd.extend_from_slice(&0u16.to_le_bytes());
    dfd.push(63);
    dfd.push(15);
    dfd.extend_from_slice(&[0, 0, 0, 0]);
    dfd.extend_from_slice(&0u32.to_le_bytes());
    dfd.extend_from_slice(&u32::MAX.to_le_bytes());
    dfd
}

/// Encode an RGBA8 texture into a GPU-compressed KTX2 v2.0 BC3 sRGB binary with
/// a complete pre-baked mipmap chain (from `width x height` down to `1 x 1`).
pub fn encode_rgba8_to_ktx2_bc3(
    rgba: &[u8],
    width: u32,
    height: u32,
    alpha_mask: bool,
) -> Result<Vec<u8>, String> {
    if width == 0 || height == 0 {
        return Err("cannot encode 0-dimension KTX2 texture".into());
    }
    if rgba.len() != (width as usize) * (height as usize) * 4 {
        return Err("RGBA8 buffer length does not match dimensions".into());
    }

    // Generate full mip chain and BC3-compress each level.
    let mut level_payloads: Vec<Vec<u8>> = Vec::new();
    let mut cur = rgba.to_vec();
    let mut mw = width;
    let mut mh = height;
    loop {
        level_payloads.push(encode_bc3_level(&cur, mw, mh));
        if mw == 1 && mh == 1 {
            break;
        }
        let (next, nw, nh) = downsample_2x(&cur, mw, mh, alpha_mask);
        cur = next;
        mw = nw;
        mh = nh;
    }

    let level_count = level_payloads.len() as u32;
    let dfd = build_bc3_srgb_dfd();
    let header_size = 80usize;
    let level_index_size = level_payloads.len() * 24;
    let dfd_offset = (header_size + level_index_size) as u32;
    let dfd_len = dfd.len() as u32;

    // Align first mip payload to 16 bytes (BC3 block size) per KTX2 spec.
    let mut data_start = (dfd_offset + dfd_len) as usize;
    data_start = (data_start + 15) & !15;

    // KTX2 stores smallest mip first in file body, largest mip last;
    // Level Index entry 0 refers to mip 0 (largest).
    let mut level_offsets = vec![0u64; level_payloads.len()];
    let mut cursor = data_start;
    for i in (0..level_payloads.len()).rev() {
        cursor = (cursor + 15) & !15;
        level_offsets[i] = cursor as u64;
        cursor += level_payloads[i].len();
    }

    let mut out = Vec::with_capacity(cursor);
    // 80-byte KTX2 header
    out.extend_from_slice(&KTX2_MAGIC);
    out.extend_from_slice(&VK_FORMAT_BC3_SRGB_BLOCK.to_le_bytes()); // vkFormat
    out.extend_from_slice(&1u32.to_le_bytes()); // typeSize = 1 for block-compressed
    out.extend_from_slice(&width.to_le_bytes());
    out.extend_from_slice(&height.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes()); // pixelDepth
    out.extend_from_slice(&0u32.to_le_bytes()); // layerCount
    out.extend_from_slice(&1u32.to_le_bytes()); // faceCount
    out.extend_from_slice(&level_count.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes()); // supercompressionScheme = None
    out.extend_from_slice(&dfd_offset.to_le_bytes());
    out.extend_from_slice(&dfd_len.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes()); // kvdByteOffset
    out.extend_from_slice(&0u32.to_le_bytes()); // kvdByteLength
    out.extend_from_slice(&0u64.to_le_bytes()); // sgdByteOffset
    out.extend_from_slice(&0u64.to_le_bytes()); // sgdByteLength
    debug_assert_eq!(out.len(), 80);

    // Level Index (24 bytes per mip level, mip 0..level_count)
    for (i, payload) in level_payloads.iter().enumerate() {
        let len = payload.len() as u64;
        out.extend_from_slice(&level_offsets[i].to_le_bytes());
        out.extend_from_slice(&len.to_le_bytes());
        out.extend_from_slice(&len.to_le_bytes());
    }

    // DFD
    out.extend_from_slice(&dfd);

    // Mip payloads (smallest to largest)
    for i in (0..level_payloads.len()).rev() {
        let target = level_offsets[i] as usize;
        if out.len() < target {
            out.resize(target, 0);
        }
        out.extend_from_slice(&level_payloads[i]);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_valid_ktx2_bc3_with_full_mip_chain_and_4x_vram_savings() {
        let (w, h) = (64u32, 64u32);
        let mut rgba = vec![0u8; (w * h * 4) as usize];
        for y in 0..h {
            for x in 0..w {
                let i = ((y * w + x) * 4) as usize;
                rgba[i] = (x * 4) as u8;
                rgba[i + 1] = (y * 4) as u8;
                rgba[i + 2] = 96;
                rgba[i + 3] = if (x + y) % 3 == 0 { 255 } else { 0 };
            }
        }
        let ktx2_bytes = encode_rgba8_to_ktx2_bc3(&rgba, w, h, true).expect("encode ktx2");
        assert_eq!(&ktx2_bytes[..12], &KTX2_MAGIC);
        let vk_fmt = u32::from_le_bytes(ktx2_bytes[12..16].try_into().unwrap());
        assert_eq!(vk_fmt, VK_FORMAT_BC3_SRGB_BLOCK);
        let level_count = u32::from_le_bytes(ktx2_bytes[40..44].try_into().unwrap());
        assert_eq!(level_count, 7, "64x64 must have 7 mip levels down to 1x1");
        // Raw RGBA8 mip 0 is 16,384 bytes; BC3 mip 0 is 4,096 bytes (4x compression).
        let mip0_len = u64::from_le_bytes(ktx2_bytes[88..96].try_into().unwrap());
        assert_eq!(mip0_len, (w / 4 * h / 4 * 16) as u64);
        assert!(ktx2_bytes.len() < rgba.len() / 2);
    }
}
