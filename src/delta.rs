//! Lossless byte deltas for snapshots (#160).
//!
//! A patch describes `current` relative to a `base` that both sides hold.
//! XOR of the two is mostly zero when little changed, so the patch stores only
//! its non-zero bytes behind two levels of bitmasks:
//!
//! ```text
//! varint  len(current)
//! [u8]    top mask: one bit per 8-byte group that differs, ceil(groups / 8) bytes
//! for each differing group, in order:
//!   u8    group mask: one bit per differing byte
//!   [u8]  the XOR of each differing byte
//! ```
//!
//! `base` is read as if padded with zeros to `current`'s length. Applying the
//! patch rebuilds `current` exactly, so a delta frame decodes to the same
//! snapshot a full frame would.

/// The largest snapshot a patch may describe.
#[cfg(any(test, feature = "client"))]
pub const MAX_LEN: usize = 64 * 1024;

fn at(bytes: &[u8], i: usize) -> u8 {
    bytes.get(i).copied().unwrap_or(0)
}

pub fn encode(base: &[u8], current: &[u8]) -> Vec<u8> {
    let groups = current.len().div_ceil(8);
    let mut out = Vec::with_capacity(16 + groups.div_ceil(8) + current.len() / 4);
    let mut len = current.len();
    loop {
        let byte = (len & 0x7f) as u8;
        len >>= 7;
        if len == 0 {
            out.push(byte);
            break;
        }
        out.push(byte | 0x80);
    }
    let top = out.len();
    out.resize(top + groups.div_ceil(8), 0);
    for g in 0..groups {
        let start = g * 8;
        let end = (start + 8).min(current.len());
        if base.get(start..end) == Some(&current[start..end]) {
            continue;
        }
        let mask = (start..end).fold(0u8, |m, i| {
            m | (u8::from(current[i] != at(base, i)) << (i - start))
        });
        if mask == 0 {
            continue;
        }
        out[top + g / 8] |= 1 << (g % 8);
        out.push(mask);
        out.extend(
            (start..end)
                .filter(|i| mask & (1 << (i - start)) != 0)
                .map(|i| current[i] ^ at(base, i)),
        );
    }
    out
}

#[cfg(any(test, feature = "client"))]
pub fn apply(base: &[u8], patch: &[u8]) -> Result<Vec<u8>, &'static str> {
    let mut pos = 0;
    let mut len = 0usize;
    for shift in (0..).step_by(7) {
        let byte = *patch.get(pos).ok_or("truncated length")?;
        pos += 1;
        if shift > 14 {
            return Err("length too long");
        }
        len |= usize::from(byte & 0x7f) << shift;
        if byte & 0x80 == 0 {
            break;
        }
    }
    if len > MAX_LEN {
        return Err("length too long");
    }
    let groups = len.div_ceil(8);
    let top = patch
        .get(pos..pos + groups.div_ceil(8))
        .ok_or("truncated mask")?;
    pos += top.len();
    let mut out = Vec::with_capacity(len);
    out.extend_from_slice(&base[..len.min(base.len())]);
    out.resize(len, 0);
    for g in 0..groups {
        if top[g / 8] & (1 << (g % 8)) == 0 {
            continue;
        }
        let mask = *patch.get(pos).ok_or("truncated group")?;
        pos += 1;
        let start = g * 8;
        for bit in 0..8 {
            if mask & (1 << bit) == 0 {
                continue;
            }
            let byte = out.get_mut(start + bit).ok_or("mask past the end")?;
            *byte ^= *patch.get(pos).ok_or("truncated bytes")?;
            pos += 1;
        }
    }
    if pos != patch.len() {
        return Err("trailing bytes");
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn round_trip(base: &[u8], current: &[u8]) -> usize {
        let patch = encode(base, current);
        assert_eq!(
            apply(base, &patch).as_deref(),
            Ok(current),
            "{base:?} -> {current:?}"
        );
        patch.len()
    }

    #[test]
    fn patches_rebuild_the_current_bytes_exactly() {
        let base: Vec<u8> = (0..=255).cycle().take(900).collect();
        let mut current = base.clone();
        assert_eq!(
            round_trip(&base, &current),
            2 + 15,
            "unchanged: length and top mask only"
        );
        current[0] ^= 1;
        current[899] = 0;
        current[450..454].copy_from_slice(&1.5f32.to_le_bytes());
        assert!(round_trip(&base, &current) < 30);
        // Growth, shrinkage and an empty base or current all work.
        round_trip(&base, &current[..13]);
        round_trip(&base[..10], &current);
        round_trip(&[], &current);
        round_trip(&base, &[]);
        // Same-seed random edits stay exact.
        let mut x = 0x2545_f491_4f6c_dd1du64;
        for _ in 0..200 {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            let i = (x % current.len() as u64) as usize;
            current[i] = (x >> 32) as u8;
            round_trip(&base, &current);
        }
    }

    #[test]
    fn malformed_patches_are_rejected_without_panicking() {
        let base = [7u8; 40];
        let patch = encode(&base, &[1u8; 40]);
        for cut in 0..patch.len() {
            assert!(apply(&base, &patch[..cut]).is_err(), "cut at {cut}");
        }
        let mut long = patch.clone();
        long.push(0);
        assert_eq!(apply(&base, &long), Err("trailing bytes"));
        assert_eq!(
            apply(&base, &[0xff, 0xff, 0xff, 0x7f]),
            Err("length too long")
        );
        // A group mask that reaches past the end of a 3-byte current.
        assert_eq!(
            apply(&base, &[3, 1, 0xff, 1, 2, 3, 4]),
            Err("mask past the end")
        );
    }
}
