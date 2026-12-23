//! Incremental scene transfers (#184).
//!
//! A converted map scene is one GLB of up to 64 MiB. A new map revision
//! usually changes a small part of it, and a dropped connection used to
//! throw away everything already received. Both sides cut the scene into
//! content-defined chunks: a boundary depends only on the 64 bytes before
//! it, so an insertion or deletion moves the boundaries next to the edit
//! and leaves the others where they were.
//!
//! The client offers the digests of the chunks it already holds: the
//! previous scene for the level and any partial download. The server
//! answers with a [`Plan`] that rebuilds the new scene from those chunks
//! and from the bytes it sends. The client still checks the SHA-256 of the
//! whole scene, so a wrong or colliding chunk can fail a join but can
//! never install a scene other than the one the server named.
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};
#[cfg(any(feature = "client", test))]
use std::io;
use std::{collections::HashMap, ops::Range, sync::OnceLock};

/// No boundary is cut before this many bytes...
pub const MIN_CHUNK: usize = 32 * 1024;
/// ...and one is always cut here. Chunks average about 96 KiB.
pub const MAX_CHUNK: usize = 256 * 1024;
/// Most chunk digests a client offers: a full 64 MiB scene of minimum-size chunks.
pub const MAX_HAVE: usize = 2048;
/// Most pieces a plan holds: one per chunk of a 64 MiB scene.
#[cfg(any(feature = "client", test))]
pub const MAX_PIECES: usize = 2048;
/// Largest encoded plan, with room for every piece's tag and length.
#[cfg(feature = "client")]
pub const MAX_PLAN_BYTES: usize = 16 + MAX_PIECES * 6;

pub type Digest = [u8; 16];

pub fn digest(bytes: &[u8]) -> Digest {
    Sha256::digest(bytes)[..16].try_into().unwrap()
}

/// One random 64-bit value per byte, fixed so every build cuts alike.
fn gear() -> &'static [u64; 256] {
    static GEAR: OnceLock<[u64; 256]> = OnceLock::new();
    GEAR.get_or_init(|| {
        let mut state = 0x9e37_79b9_7f4a_7c15u64;
        std::array::from_fn(|_| {
            // SplitMix64.
            state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
            let mut z = state;
            z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
            z ^ (z >> 31)
        })
    })
}

/// Length of the chunk that starts `data`.
fn cut(data: &[u8]) -> usize {
    if data.len() <= MIN_CHUNK {
        return data.len();
    }
    let gear = gear();
    let limit = data.len().min(MAX_CHUNK);
    let mut hash = 0u64;
    for (i, &byte) in data.iter().enumerate().take(limit).skip(MIN_CHUNK - 64) {
        hash = (hash << 1).wrapping_add(gear[byte as usize]);
        // The top 16 bits depend on the last 64 bytes only.
        if i >= MIN_CHUNK && hash >> 48 == 0 {
            return i + 1;
        }
    }
    limit
}

/// The chunks of `data`, in order.
pub fn chunks(data: &[u8]) -> Vec<Range<usize>> {
    let mut out = vec![];
    let mut start = 0;
    while start < data.len() {
        let end = start + cut(&data[start..]);
        out.push(start..end);
        start = end;
    }
    out
}

/// A scene's chunks with their digests. The server builds one per scene, when
/// it loads, so a joining player never makes the tick hash 64 MiB.
pub struct Index {
    chunks: Vec<(Range<usize>, Digest)>,
}
impl Index {
    pub fn new(data: &[u8]) -> Self {
        Self {
            chunks: chunks(data)
                .into_iter()
                .map(|r| {
                    let d = digest(&data[r.clone()]);
                    (r, d)
                })
                .collect(),
        }
    }

    /// The plan that rebuilds `data` from the chunks the client offered, and
    /// the bytes the client lacks, in the order the plan consumes them.
    pub fn plan(&self, data: &[u8], have: &[Digest]) -> (Plan, Vec<u8>) {
        let offered: HashMap<&Digest, u16> = have
            .iter()
            .take(MAX_HAVE)
            .enumerate()
            .map(|(i, d)| (d, i as u16))
            .collect();
        let mut pieces = Vec::with_capacity(self.chunks.len());
        let mut missing = vec![];
        for (range, digest) in &self.chunks {
            match offered.get(digest) {
                Some(&i) => pieces.push(Piece::Have(i)),
                None => {
                    pieces.push(Piece::Send(range.len() as u32));
                    missing.extend_from_slice(&data[range.clone()]);
                }
            }
        }
        let plan = Plan {
            total: data.len() as u32,
            missing: missing.len() as u32,
            pieces,
        };
        (plan, missing)
    }
}

/// One chunk of the new scene: a chunk the client offered, or the next
/// bytes the server sends.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Piece {
    Have(u16),
    Send(u32),
}

/// How to rebuild the scene: its length, how many bytes follow, and its chunks.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct Plan {
    pub total: u32,
    pub missing: u32,
    pub pieces: Vec<Piece>,
}

/// The chunks a client holds, so it can offer their digests and copy them out.
#[cfg(any(feature = "client", test))]
#[derive(Default)]
pub struct Store {
    chunks: Vec<(usize, Range<usize>)>,
    sources: Vec<Vec<u8>>,
}
#[cfg(any(feature = "client", test))]
impl Store {
    /// Offer every chunk of `bytes` that is not already offered.
    pub fn add(&mut self, bytes: Vec<u8>, offered: &mut Vec<Digest>) {
        let source = self.sources.len();
        for range in chunks(&bytes) {
            if offered.len() == MAX_HAVE {
                break;
            }
            let d = digest(&bytes[range.clone()]);
            if !offered.contains(&d) {
                offered.push(d);
                self.chunks.push((source, range));
            }
        }
        self.sources.push(bytes);
    }

    fn chunk(&self, i: u16) -> Option<&[u8]> {
        let (source, range) = self.chunks.get(i as usize)?;
        Some(&self.sources[*source][range.clone()])
    }

    /// Bytes the plan takes from this store rather than the wire.
    pub fn reused(&self, plan: &Plan) -> usize {
        plan.pieces
            .iter()
            .filter_map(|p| match p {
                Piece::Have(i) => self.chunk(*i).map(<[u8]>::len),
                Piece::Send(_) => None,
            })
            .sum()
    }
}

/// Rebuilds a scene in order as its missing bytes arrive.
#[cfg(any(feature = "client", test))]
pub struct Assembly {
    plan: Plan,
    next: usize,
    pending: Vec<u8>,
    received: usize,
    pub out: Vec<u8>,
}
#[cfg(any(feature = "client", test))]
impl Assembly {
    /// Accepts a plan only if its pieces add up and stay within `limit`.
    pub fn new(plan: Plan, store: &Store, limit: usize) -> io::Result<Self> {
        let bad = || io::Error::other("invalid scene plan");
        if plan.pieces.len() > MAX_PIECES || plan.total as usize > limit {
            return Err(bad());
        }
        let (mut total, mut missing) = (0usize, 0usize);
        for piece in &plan.pieces {
            let len = match *piece {
                Piece::Have(i) => store.chunk(i).ok_or_else(bad)?.len(),
                Piece::Send(n) if (1..=MAX_CHUNK as u32).contains(&n) => {
                    missing += n as usize;
                    n as usize
                }
                Piece::Send(_) => return Err(bad()),
            };
            total += len;
        }
        if total != plan.total as usize || missing != plan.missing as usize {
            return Err(bad());
        }
        Ok(Self {
            out: Vec::with_capacity(total),
            plan,
            next: 0,
            pending: vec![],
            received: 0,
        })
    }

    /// Takes the next bytes from the wire and extends `out` as far as it can.
    pub fn push(&mut self, store: &Store, bytes: &[u8]) -> io::Result<()> {
        self.received += bytes.len();
        if self.received > self.plan.missing as usize {
            return Err(io::Error::other("scene bytes beyond the plan"));
        }
        self.pending.extend_from_slice(bytes);
        let mut used = 0;
        while let Some(&piece) = self.plan.pieces.get(self.next) {
            match piece {
                Piece::Have(i) => self.out.extend_from_slice(store.chunk(i).unwrap()),
                Piece::Send(n) => {
                    let n = n as usize;
                    if self.pending.len() - used < n {
                        break;
                    }
                    self.out.extend_from_slice(&self.pending[used..used + n]);
                    used += n;
                }
            }
            self.next += 1;
        }
        self.pending.drain(..used);
        Ok(())
    }

    #[cfg(feature = "client")]
    pub fn missing(&self) -> usize {
        self.plan.missing as usize
    }

    pub fn done(&self) -> bool {
        self.next == self.plan.pieces.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Deterministic bytes that look like compressed data, without long repeats.
    fn noise(len: usize, seed: u64) -> Vec<u8> {
        let mut s = seed;
        (0..len)
            .map(|_| {
                s ^= s << 13;
                s ^= s >> 7;
                s ^= s << 17;
                s as u8
            })
            .collect()
    }

    fn transfer(old: &[Vec<u8>], new: &[u8], wire_block: usize) -> (Vec<u8>, usize, usize) {
        let mut store = Store::default();
        let mut offered = vec![];
        for source in old {
            store.add(source.clone(), &mut offered);
        }
        let index = Index::new(new);
        let (plan, missing) = index.plan(new, &offered);
        let mut assembly = Assembly::new(plan.clone(), &store, 64 << 20).unwrap();
        if missing.is_empty() {
            assembly.push(&store, &[]).unwrap();
        }
        for block in missing.chunks(wire_block) {
            assembly.push(&store, block).unwrap();
        }
        assert!(assembly.done());
        (assembly.out, missing.len(), store.reused(&plan))
    }

    #[test]
    fn chunks_cover_the_data_within_their_bounds() {
        let data = noise(5 << 20, 1);
        let chunks = chunks(&data);
        assert_eq!(chunks.first().unwrap().start, 0);
        assert_eq!(chunks.last().unwrap().end, data.len());
        assert!(chunks.windows(2).all(|w| w[0].end == w[1].start));
        let (last, body) = chunks.split_last().unwrap();
        assert!(last.len() <= MAX_CHUNK);
        assert!(
            body.iter()
                .all(|c| (MIN_CHUNK..=MAX_CHUNK).contains(&c.len()))
        );
        // Content-defined cuts, not a fixed size: the lengths vary.
        let average = data.len() / chunks.len();
        assert!((64 << 10..160 << 10).contains(&average), "{average}");
        assert!(chunks.iter().any(|c| c.len() != chunks[0].len()));
    }

    #[test]
    fn a_revision_with_an_insertion_transfers_only_the_chunks_around_it() {
        let old = noise(8 << 20, 2);
        let mut new = old.clone();
        // An edit in the middle that shifts every later byte.
        new.splice(3_000_000..3_000_100, noise(1234, 3));
        let (out, sent, reused) = transfer(std::slice::from_ref(&old), &new, 24 * 1024);
        assert_eq!(out, new);
        assert!(sent < 3 * MAX_CHUNK, "sent {sent} of {}", new.len());
        assert_eq!(sent + reused, new.len());
    }

    #[test]
    fn a_partial_download_resumes_where_it_stopped() {
        let new = noise(6 << 20, 4);
        let prefix = new[..2_500_000].to_vec();
        let (out, sent, _) = transfer(&[prefix], &new, 24 * 1024);
        assert_eq!(out, new);
        // Only the rest, plus the last chunk the prefix cut short.
        assert!(sent <= new.len() - 2_500_000 + MAX_CHUNK, "{sent}");
    }

    #[test]
    fn without_old_chunks_everything_is_sent_and_identical_scenes_send_nothing() {
        let new = noise(3 << 20, 5);
        let (out, sent, _) = transfer(&[], &new, 24 * 1024);
        assert_eq!((out.as_slice(), sent), (new.as_slice(), new.len()));
        let (out, sent, reused) = transfer(std::slice::from_ref(&new), &new, 24 * 1024);
        assert_eq!((out, sent, reused), (new.clone(), 0, new.len()));
    }

    #[test]
    fn plans_that_do_not_add_up_are_refused() {
        let new = noise(1 << 20, 6);
        let mut store = Store::default();
        let mut offered = vec![];
        store.add(new.clone(), &mut offered);
        let (plan, _) = Index::new(&new).plan(&new, &offered);
        let bad = |plan: Plan| Assembly::new(plan, &store, 64 << 20).is_err();
        assert!(!bad(plan.clone()));
        assert!(bad(Plan {
            total: plan.total + 1,
            ..plan.clone()
        }));
        assert!(bad(Plan {
            pieces: vec![Piece::Have(offered.len() as u16)],
            ..plan.clone()
        }));
        assert!(bad(Plan {
            total: 0,
            missing: 0,
            pieces: vec![Piece::Send(0)],
        }));
        assert!(bad(Plan {
            total: (MAX_CHUNK + 1) as u32,
            missing: (MAX_CHUNK + 1) as u32,
            pieces: vec![Piece::Send((MAX_CHUNK + 1) as u32)],
        }));
        assert!(Assembly::new(plan.clone(), &store, plan.total as usize - 1).is_err());
        // More wire bytes than the plan asked for.
        let mut assembly = Assembly::new(
            Plan {
                total: 10,
                missing: 10,
                pieces: vec![Piece::Send(10)],
            },
            &store,
            64 << 20,
        )
        .unwrap();
        assert!(assembly.push(&store, &[0; 11]).is_err());
    }
}
