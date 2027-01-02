//! Demos: one player's own game, played back through the live client.
//!
//! A replay keeps where everyone stood on each tick and draws that. A demo
//! keeps what went into the client instead: the player's input on every tick,
//! where they aimed on every drawn frame, and what the server sent. Playing
//! one runs the same client on the same input, so prediction, sounds, the
//! HUD, the minimap, names and the killcam are the live ones.
//!
//! A file starts with [`MAGIC`], the [`FORMAT`], the network protocol and a
//! [`Header`], followed by the map. Then come [`Chunk`]s of about five
//! seconds. Each opens with the whole session state, so skipping starts at
//! any chunk and a recording cut off by a crash plays up to its last one.
use super::{Input, Level, Match, Score, maps, transport};
use crate::replay::{self, ReplayError, Summary};
use crate::sim::Player;
use bevy::math::{Vec2, vec2};
use flate2::{Compression, read::DeflateDecoder, write::DeflateEncoder};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::fs::File;
use std::io::{self, BufReader, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc;

pub const MAGIC: &[u8; 4] = b"FCDM";
/// Raise this when [`Header`], [`Chunk`] or [`Seat`] changes shape. A change
/// to what the server sends raises the protocol, which is checked as well.
pub const FORMAT: u16 = 1;
pub const EXTENSION: &str = "demo";
/// Ticks in a full chunk: five seconds.
pub const CHUNK_TICKS: usize = 320;
const MAX_HEADER: u32 = 64 * 1024;
const MAX_MAP: u32 = 64 << 20;
const MAX_CHUNK: u32 = 16 << 20;
const MAX_INFLATED: u64 = 64 << 20;
/// A chunk's data length, first tick and tick count.
const PREFIX: u64 = 16;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Header {
    pub about: replay::Header,
    pub level: Level,
    pub slot: u8,
    pub revision: [u8; 32],
}

/// What the player's own screen and controls add to their [`Input`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Seat {
    /// The game has the mouse, rather than a menu.
    pub active: bool,
    /// Standing, crouched or prone, counted from 0.
    pub stance: u8,
    pub semi: bool,
    pub aim: bool,
    pub held: bool,
    pub goggles: bool,
    pub torch: bool,
    /// The flashlight beam's half angle in degrees.
    pub spread: f32,
    /// The binoculars' magnification step.
    pub zoom: u8,
    pub scoreboard: bool,
    /// The key that skips the killcam.
    pub skip: bool,
    /// The mouse buttons, which choose the teammate to watch while down.
    pub clicks: [bool; 2],
    /// A grenade's pin was pulled on this tick.
    pub pin: bool,
}

/// Where the player aimed on one drawn frame.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Look {
    /// In ticks from the start of the chunk.
    pub at: f32,
    /// Yaw and pitch.
    pub aim: Vec2,
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Tick {
    pub input: Input,
    /// Kept where it changed.
    pub seat: Option<Seat>,
    /// Encoded [`super::Snapshot`]s that arrived on this tick.
    pub frames: Vec<Vec<u8>>,
    /// The other messages, as encoded [`transport::Reply`]s.
    pub replies: Vec<Vec<u8>>,
}

/// The session as it stood before a chunk's first tick.
#[derive(Clone, Serialize, Deserialize)]
pub struct Opening {
    pub player: Player,
    pub steps: f32,
    pub seat: Seat,
    /// The number of the last input made.
    pub seq: u64,
    /// Inputs the server had not acknowledged yet.
    pub pending: Vec<Input>,
    pub noclip: bool,
    pub last_event: u64,
    pub last_blast: u64,
    pub frame: Option<Vec<u8>>,
    pub replies: Vec<Vec<u8>>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Chunk {
    pub opening: Opening,
    pub ticks: Vec<Tick>,
    pub looks: Vec<Look>,
}

fn deflate(plain: &[u8]) -> io::Result<Vec<u8>> {
    let mut out = DeflateEncoder::new(vec![], Compression::default());
    out.write_all(plain)?;
    out.finish()
}

/// Files are written on their own thread, so packing never holds up a frame.
struct Writer {
    chunks: Option<mpsc::Sender<(u64, Chunk)>>,
    thread: Option<std::thread::JoinHandle<io::Result<()>>>,
}

impl Writer {
    fn start(file: File, header: &Header, map: Vec<u8>) -> io::Result<Self> {
        let mut out = BufWriter::new(file);
        out.write_all(MAGIC)?;
        out.write_all(&FORMAT.to_le_bytes())?;
        out.write_all(transport::VERSION)?;
        let head = postcard::to_stdvec(header).map_err(io::Error::other)?;
        out.write_all(&(head.len() as u32).to_le_bytes())?;
        out.write_all(&head)?;
        let (chunks, queue) = mpsc::channel::<(u64, Chunk)>();
        let thread = std::thread::spawn(move || {
            let map = deflate(&map)?;
            out.write_all(&(map.len() as u32).to_le_bytes())?;
            out.write_all(&map)?;
            out.flush()?;
            for (first, chunk) in queue {
                let data = deflate(&postcard::to_stdvec(&chunk).map_err(io::Error::other)?)?;
                out.write_all(&(data.len() as u32).to_le_bytes())?;
                out.write_all(&first.to_le_bytes())?;
                out.write_all(&(chunk.ticks.len() as u32).to_le_bytes())?;
                out.write_all(&data)?;
                out.flush()?;
            }
            Ok(())
        });
        Ok(Self {
            chunks: Some(chunks),
            thread: Some(thread),
        })
    }

    /// False once the file can no longer be written.
    fn send(&self, first: u64, chunk: Chunk) -> bool {
        self.chunks
            .as_ref()
            .is_some_and(|out| out.send((first, chunk)).is_ok())
    }

    fn finish(&mut self) -> io::Result<()> {
        self.chunks = None;
        self.thread.take().map_or(Ok(()), |thread| {
            thread
                .join()
                .unwrap_or_else(|_| Err(io::Error::other("the writer stopped")))
        })
    }
}

/// Writes a demo as it is played.
pub struct Recorder {
    path: PathBuf,
    writer: Writer,
    chunk: Option<Chunk>,
    /// A full chunk waiting for the next drawn frame, so that aim runs on
    /// smoothly across the join.
    full: Option<Chunk>,
    /// Ticks recorded before `chunk`.
    first: u64,
    /// The player's own state for the coming tick.
    seat: Seat,
    kept: Option<Seat>,
}

impl Recorder {
    pub fn create(dir: &Path, header: Header, map: Vec<u8>) -> io::Result<Self> {
        let about = &header.about;
        let stem = replay::file_stem(
            about.started,
            &about.game_version,
            &format!("{:?}", about.mode),
            &about.map,
        );
        let (file, path) = replay::create_numbered(dir, &stem, EXTENSION)?;
        Ok(Self {
            path,
            writer: Writer::start(file, &header, map)?,
            chunk: None,
            full: None,
            first: 0,
            seat: Seat::default(),
            kept: None,
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn sit(&mut self, seat: Seat) {
        self.seat = seat;
    }

    pub fn seat(&self) -> Seat {
        self.seat
    }

    /// Whether the next tick starts a chunk and needs an [`Opening`].
    pub fn wants_opening(&self) -> bool {
        self.chunk
            .as_ref()
            .is_none_or(|c| c.ticks.len() >= CHUNK_TICKS)
    }

    pub fn open(&mut self, opening: Opening) -> io::Result<()> {
        self.flush_full()?;
        let mut looks = vec![];
        if let Some(chunk) = self.chunk.take() {
            // Frames drawn since its last tick belong to the new chunk, which
            // also needs the one before them to turn from.
            let end = chunk.ticks.len() as f32;
            let from = chunk.looks.partition_point(|l| l.at < end);
            looks = chunk.looks[from.saturating_sub(1)..]
                .iter()
                .map(|l| Look {
                    at: l.at - end,
                    ..*l
                })
                .collect();
            self.full = Some(chunk);
        }
        // The first tick of every chunk states it again.
        self.kept = None;
        self.chunk = Some(Chunk {
            opening,
            ticks: Vec::with_capacity(CHUNK_TICKS),
            looks,
        });
        Ok(())
    }

    pub fn tick(&mut self, mut tick: Tick) {
        let Some(chunk) = &mut self.chunk else {
            return;
        };
        if self.kept != Some(self.seat) {
            tick.seat = Some(self.seat);
            self.kept = tick.seat;
        }
        chunk.ticks.push(tick);
    }

    /// Notes the aim on a drawn frame, `overstep` of a tick past the last one.
    pub fn look(&mut self, overstep: f32, aim: Vec2) -> io::Result<()> {
        let Some(chunk) = &mut self.chunk else {
            return Ok(());
        };
        let at = chunk.ticks.len() as f32 + overstep;
        chunk.looks.push(Look { at, aim });
        if let Some(full) = &mut self.full {
            let at = at + full.ticks.len() as f32;
            full.looks.push(Look { at, aim });
        }
        self.flush_full()
    }

    fn flush_full(&mut self) -> io::Result<()> {
        let Some(full) = self.full.take() else {
            return Ok(());
        };
        let first = self.first;
        self.first += full.ticks.len() as u64;
        if self.writer.send(first, full) {
            return Ok(());
        }
        // The thread ended early; say why.
        self.writer.finish()?;
        Err(io::Error::other("the file could not be written"))
    }

    fn end(&mut self) -> io::Result<()> {
        let mut result = self.flush_full();
        self.full = self.chunk.take().filter(|c| !c.ticks.is_empty());
        if result.is_ok() {
            result = self.flush_full();
        }
        result.and(self.writer.finish())
    }

    /// Writes the last ticks and closes the file.
    pub fn finish(mut self) -> io::Result<PathBuf> {
        self.end()?;
        Ok(std::mem::take(&mut self.path))
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        let _ = self.end();
    }
}

#[derive(Clone, Copy, Debug)]
struct Place {
    offset: u64,
    len: u32,
    first: u64,
    ticks: u32,
}

/// A demo opened for playing.
pub struct Demo {
    file: BufReader<File>,
    pub header: Header,
    map: (u64, u32),
    chunks: Vec<Place>,
    loaded: Option<(usize, Chunk)>,
}

fn number<const N: usize>(file: &mut impl Read) -> Result<[u8; N], ReplayError> {
    let mut bytes = [0; N];
    file.read_exact(&mut bytes)
        .map_err(|_| ReplayError::Broken("cut-off file"))?;
    Ok(bytes)
}

fn inflate(packed: &[u8]) -> Result<Vec<u8>, ReplayError> {
    let mut plain = vec![];
    DeflateDecoder::new(packed)
        .take(MAX_INFLATED + 1)
        .read_to_end(&mut plain)
        .map_err(|_| ReplayError::Broken("unreadable data"))?;
    if plain.len() as u64 > MAX_INFLATED {
        return Err(ReplayError::Broken("oversized data"));
    }
    Ok(plain)
}

fn unpack<T: DeserializeOwned>(packed: &[u8]) -> Result<T, ReplayError> {
    postcard::from_bytes(&inflate(packed)?).map_err(|_| ReplayError::Broken("unreadable data"))
}

impl Demo {
    pub fn open(path: &Path) -> Result<Self, ReplayError> {
        let mut file = BufReader::new(File::open(path)?);
        let size = file.get_ref().metadata()?.len();
        if number::<4>(&mut file).ok().as_ref() != Some(MAGIC) {
            return Err(ReplayError::NotAReplay);
        }
        let format = u16::from_le_bytes(number(&mut file)?);
        let protocol: [u8; transport::VERSION.len()] = number(&mut file)?;
        if format != FORMAT || protocol != *transport::VERSION {
            return Err(ReplayError::OtherVersion);
        }
        let len = u32::from_le_bytes(number(&mut file)?);
        if len > MAX_HEADER {
            return Err(ReplayError::Broken("oversized header"));
        }
        let mut head = vec![0; len as usize];
        file.read_exact(&mut head)
            .map_err(|_| ReplayError::Broken("cut-off header"))?;
        let header: Header =
            postcard::from_bytes(&head).map_err(|_| ReplayError::Broken("unreadable header"))?;
        let map_len = u32::from_le_bytes(number(&mut file)?);
        let map = (file.stream_position()?, map_len);
        let mut offset = map.0 + u64::from(map_len);
        if map_len > MAX_MAP || offset > size {
            return Err(ReplayError::Broken("cut-off map"));
        }
        let mut chunks: Vec<Place> = vec![];
        while offset + PREFIX <= size {
            file.seek(SeekFrom::Start(offset))?;
            let len = u32::from_le_bytes(number(&mut file)?);
            let first = u64::from_le_bytes(number(&mut file)?);
            let ticks = u32::from_le_bytes(number(&mut file)?);
            offset += PREFIX;
            if offset + u64::from(len) > size {
                break;
            }
            let expected = chunks.last().map_or(0, |c| c.first + u64::from(c.ticks));
            if len > MAX_CHUNK || ticks == 0 || first != expected {
                return Err(ReplayError::Broken("bad chunk index"));
            }
            chunks.push(Place {
                offset,
                len,
                first,
                ticks,
            });
            offset += u64::from(len);
        }
        if chunks.is_empty() {
            return Err(ReplayError::Broken("no recorded ticks"));
        }
        Ok(Self {
            file,
            header,
            map,
            chunks,
            loaded: None,
        })
    }

    fn read(&mut self, offset: u64, len: u32) -> Result<Vec<u8>, ReplayError> {
        self.file.seek(SeekFrom::Start(offset))?;
        let mut data = vec![0; len as usize];
        self.file
            .read_exact(&mut data)
            .map_err(|_| ReplayError::Broken("cut-off data"))?;
        Ok(data)
    }

    /// The map as the player had it.
    pub fn map(&mut self) -> Result<maps::MapFile, ReplayError> {
        let packed = self.read(self.map.0, self.map.1)?;
        serde_json::from_slice(&inflate(&packed)?)
            .map_err(|_| ReplayError::Broken("unreadable map"))
    }

    /// How many ticks it holds.
    pub fn len(&self) -> u64 {
        self.chunks
            .last()
            .map_or(0, |c| c.first + u64::from(c.ticks))
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The chunk holding `tick`, or the last one past the end.
    pub fn index(&self, tick: u64) -> usize {
        self.chunks
            .partition_point(|c| c.first <= tick)
            .saturating_sub(1)
    }

    /// Chunk `index` and the tick it starts on.
    pub fn chunk(&mut self, index: usize) -> Result<(u64, &Chunk), ReplayError> {
        let place = *self
            .chunks
            .get(index)
            .ok_or(ReplayError::Broken("missing chunk"))?;
        if self.loaded.as_ref().is_none_or(|(i, _)| *i != index) {
            let packed = self.read(place.offset, place.len)?;
            let chunk: Chunk = unpack(&packed)?;
            if chunk.ticks.len() != place.ticks as usize {
                return Err(ReplayError::Broken("bad tick count"));
            }
            self.loaded = Some((index, chunk));
        }
        let (_, chunk) = self.loaded.as_ref().expect("just loaded");
        Ok((place.first, chunk))
    }

    pub fn tick(&mut self, tick: u64) -> Result<Option<Tick>, ReplayError> {
        if tick >= self.len() {
            return Ok(None);
        }
        let (first, chunk) = self.chunk(self.index(tick))?;
        Ok(chunk.ticks.get((tick - first) as usize).cloned())
    }

    /// The player's own state for `tick`, if it changed there.
    pub fn seat(&mut self, tick: u64) -> Option<Seat> {
        let (first, chunk) = self.chunk(self.index(tick)).ok()?;
        chunk.ticks.get(tick.checked_sub(first)? as usize)?.seat
    }

    /// Where the player aimed `at` ticks from the start.
    pub fn look(&mut self, at: f64) -> Option<Vec2> {
        let (first, chunk) = self.chunk(self.index(at as u64)).ok()?;
        between(&chunk.looks, (at - first as f64) as f32)
    }
}

/// The aim between the two drawn frames around `at`. A jump, as on a
/// respawn, is cut rather than swept.
fn between(looks: &[Look], at: f32) -> Option<Vec2> {
    use std::f32::consts::{PI, TAU};
    let next = looks.partition_point(|l| l.at <= at);
    let Some(a) = next.checked_sub(1).map(|i| looks[i]) else {
        return looks.first().map(|l| l.aim);
    };
    let Some(b) = looks.get(next) else {
        return Some(a.aim);
    };
    let turn = vec2(
        (b.aim.x - a.aim.x + PI).rem_euclid(TAU) - PI,
        b.aim.y - a.aim.y,
    );
    if turn.length() > 1. {
        return Some(a.aim);
    }
    Some(a.aim + turn * ((at - a.at) / (b.at - a.at)).clamp(0., 1.))
}

/// What the Replays menu shows about a demo. Reads its last chunk only.
pub fn summary(path: &Path) -> Result<Summary, ReplayError> {
    let mut demo = Demo::open(path)?;
    let (header, ticks) = (demo.header.about.clone(), demo.len());
    let (_, chunk) = demo.chunk(demo.chunks.len() - 1)?;
    let replies = (chunk.opening.replies.iter()).chain(chunk.ticks.iter().flat_map(|t| &t.replies));
    let (mut scores, mut game): (Vec<Score>, Option<Match>) = (vec![], None);
    for bytes in replies {
        match postcard::from_bytes(bytes) {
            Ok(transport::Reply::Scores(rows)) => scores = rows,
            Ok(transport::Reply::Match(state)) => game = Some(state),
            _ => (),
        }
    }
    let mode = game.map_or(header.mode, |g| g.mode);
    Ok(Summary {
        header,
        mode,
        duration: ticks as f32 * super::DT,
        team_score: game
            .filter(|g| g.mode != super::GameMode::Deathmatch)
            .map(|g| g.score),
        scores,
    })
}

/// The demos in `dir`, newest first.
pub fn list(dir: &Path) -> Vec<(PathBuf, Result<Summary, ReplayError>)> {
    replay::files(dir, EXTENSION)
        .into_iter()
        .map(|path| {
            let summary = summary(&path);
            (path, summary)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aim_runs_between_drawn_frames_the_short_way_and_cuts_on_a_respawn() {
        let look = |at, yaw| Look {
            at,
            aim: vec2(yaw, 0.1),
        };
        let looks = [look(-0.5, 3.1), look(0.5, -3.1), look(1.5, 0.)];
        let middle = between(&looks, 0.).unwrap();
        assert!((middle.x - std::f32::consts::PI).abs() < 0.01, "{middle}");
        assert_eq!(between(&looks, 1.).unwrap().x, -3.1, "a jump is cut");
        assert_eq!(between(&looks, 9.).unwrap().x, 0., "the last one holds");
        assert_eq!(between(&looks, -2.).unwrap().x, 3.1);
        assert!(between(&[], 0.).is_none());
    }
}
