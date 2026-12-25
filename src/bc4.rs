//! BC3 alpha and each channel of BC5 use this same unsigned BC4 block.
pub(super) fn encode(block: &[[u8; 4]; 16], channel: usize) -> [u8; 8] {
    let mut out = [0; 8];
    // --- 1. Alpha block (8 bytes: a0, a1, 16 x 3-bit indices) ---
    let mut a_min = 255u8;
    let mut a_max = 0u8;
    for px in block {
        a_min = a_min.min(px[channel]);
        a_max = a_max.max(px[channel]);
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
        let a = px[channel] as i32;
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

    out
}
