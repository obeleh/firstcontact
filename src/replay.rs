//! Match recordings (#255): a client writes what it sees each tick to a
//! `.replay` file, and plays it back with pause, speed and seeking.
//!
//! A file starts with [`MAGIC`], the format version and a [`Header`]. Then
//! come chunks of up to [`CHUNK_FRAMES`] frames, about five seconds each.
//! Every frame holds the whole visible state, so each chunk plays on its
//! own: seeking reads one chunk, never the ones before it. Each chunk is a
//! 24-byte prefix (data length, first tick, last tick, frame count) and the
//! deflated postcard of its frames. A recording cut off by a crash plays up
//! to its last whole chunk.
use crate::net::{Event, GameMode, GrenadeCue, Kill, Match, Phase, Pose, Score, Site};
use crate::sim::{DT, Smoke};
use bevy::math::Vec3;
use flate2::{Compression, read::DeflateDecoder, write::DeflateEncoder};
use serde::{Deserialize, Serialize};
use std::fmt;
use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

/// The first bytes of every replay file.
pub const MAGIC: &[u8; 4] = b"FCRP";
/// The replay format this game writes and reads. Raise it whenever
/// [`Header`] or [`Frame`] changes shape, including the types a frame holds
/// ([`Pose`], [`Event`], [`Kill`], [`Match`], [`Score`], [`Smoke`]): postcard
/// is not self-describing, so an old file would otherwise read as damaged.
/// Format 2: [`Match`] carries freeze time (#257). Format 3: [`Pose`]
/// carries pitch (#252). Format 4: [`Pose`] carries health (#267).
/// Format 5: [`Event`] carries the shooter's rifle (#240).
/// Format 6: [`Score`] carries the scoreboard's stats (#284).
/// Format 7: [`Match`] carries the objective's state (#255).
/// Format 8: [`Pose`] carries the rounds in the held weapon (#341).
/// Format 9: [`Match`] carries the team capturing the zone (#329).
/// Format 10: [`Pose`] carries recoil for the replayed crosshair (#415).
/// Format 11: each frame carries the glass panes' states (#366).
/// Format 12: [`Score`] carries the selected rifle finish (#152).
/// Format 13: [`Pose`] carries aiming down the sights, and each frame its
/// grenade sounds and blasts (#496).
/// Format 14: [`Pose`] carries its speed in fixed bytes and its id as a
/// zigzag varint, so snapshot deltas stay small (#160).
pub const FORMAT: u16 = 14;
/// The file name extension, without the dot.
pub const EXTENSION: &str = "replay";
/// The name a recording gives its map: the slug with a capital, as in
/// `"Embassy"` or `"Aurora"`, never the wire slot a custom map shares (#746).
pub fn map_name(slug: &str) -> String {
    let mut chars = slug.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(chars).collect()
    })
}

/// Where the map of a recording made on a custom map is kept (#746).
pub fn map_path(replay: &Path) -> PathBuf {
    replay.with_extension("map.json")
}

/// Frames in a full chunk: five seconds at 64 ticks a second.
pub const CHUNK_FRAMES: usize = 320;
/// Playback speeds, slowest first.
pub const SPEEDS: [f32; 5] = [0.25, 0.5, 1., 2., 4.];
/// Larger headers and chunks are refused as damaged, before allocating.
const MAX_HEADER: u32 = 64 * 1024;
const MAX_CHUNK: u32 = 16 << 20;
const MAX_INFLATED: u64 = 64 << 20;
const PREFIX: u64 = 24;

/// What a recording is of.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Header {
    /// The game version that recorded it.
    pub game_version: String,
    pub map: String,
    pub mode: GameMode,
    /// When recording started, in seconds since 1970 (UTC).
    pub started: u64,
    /// The recording player's id.
    pub me: u64,
}

/// Stored after the format-13 frame vector so earlier recordings still load.
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct WorldState {
    pub environment: Option<crate::weather::Environment>,
    pub sensors: Vec<Vec3>,
}

/// One tick as the recording player saw it.
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Frame {
    pub tick: u64,
    #[serde(skip)]
    pub world: WorldState,
    /// Every soldier, the recording player included.
    pub poses: Vec<Pose>,
    /// Shots fired and landed this tick.
    pub events: Vec<Event>,
    /// Lives that ended this tick.
    pub kills: Vec<Kill>,
    pub grenades: Vec<Vec3>,
    /// Grenade throws, bounces and smoke ignitions heard this tick (#496).
    pub cues: Vec<GrenadeCue>,
    /// Grenades that went off this tick (#496).
    pub blasts: Vec<Vec3>,
    pub smokes: Vec<Smoke>,
    /// How far open each door stands, out of 255.
    pub doors: Vec<u8>,
    /// Each glass pane's state, two bits a pane (#366).
    pub panes: Vec<u8>,
    pub game: Option<Match>,
    /// The scoreboard. A file keeps it on the first frame of each chunk and
    /// where it changed; [`Playback::scores`] finds the one in force.
    pub scores: Option<Vec<Score>>,
}

/// Why a replay cannot be played.
#[derive(Debug)]
pub enum ReplayError {
    Io(io::Error),
    /// The file is not a replay at all.
    NotAReplay,
    /// A game with another replay format recorded it.
    Format(u16),
    /// The file is damaged.
    Broken(&'static str),
    /// A demo plays only on the version that recorded it.
    OtherVersion,
}

impl fmt::Display for ReplayError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "cannot read the file: {e}"),
            Self::NotAReplay => write!(f, "not a First Contact replay"),
            Self::Format(found) if *found < FORMAT => write!(
                f,
                "recorded by an older game (replay format {found}); this version plays format {FORMAT}"
            ),
            Self::Format(found) => write!(
                f,
                "recorded by a newer game (replay format {found}); update to play it"
            ),
            Self::Broken(why) => write!(f, "damaged replay: {why}"),
            Self::OtherVersion => write!(
                f,
                "another version of the game recorded this demo, and only that version can play it"
            ),
        }
    }
}

impl std::error::Error for ReplayError {}

impl From<io::Error> for ReplayError {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}

/// The file name a recording gets:
/// `YYYYMMDD_HH-MM-SS_<GameVersion>_<GameMode>_<MapName>.replay`, in UTC.
pub fn file_name(header: &Header) -> String {
    let stem = file_stem(
        header.started,
        &header.game_version,
        &format!("{:?}", header.mode),
        &header.map,
    );
    format!("{stem}.{EXTENSION}")
}

/// `YYYYMMDD_HH-MM-SS_<GameVersion>_<GameMode>_<MapName>`, in UTC. The names
/// of recordings and screenshots share it.
pub fn file_stem(seconds: u64, version: &str, mode: &str, map: &str) -> String {
    let (y, mo, d, h, mi, s) = utc(seconds);
    format!(
        "{y:04}{mo:02}{d:02}_{h:02}-{mi:02}-{s:02}_{}_{}_{}",
        clean(version),
        clean(mode),
        clean(map)
    )
}

/// Creates a new file in `dir`, and the folder if needed. A second file of
/// the same name gets a numbered one.
pub fn create_numbered(dir: &Path, stem: &str, extension: &str) -> io::Result<(File, PathBuf)> {
    fs::create_dir_all(dir)?;
    let mut n = 1;
    loop {
        let path = if n == 1 {
            dir.join(format!("{stem}.{extension}"))
        } else {
            dir.join(format!("{stem}-{n}.{extension}"))
        };
        match File::options().write(true).create_new(true).open(&path) {
            Ok(file) => return Ok((file, path)),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists && n < 100 => n += 1,
            Err(e) => return Err(e),
        }
    }
}

/// Keeps letters, digits, dots and dashes, so a name is safe in a path.
fn clean(part: &str) -> String {
    let kept: String = part
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '.' || c == '-' {
                c
            } else {
                '-'
            }
        })
        .collect();
    if kept.is_empty() {
        "unknown".into()
    } else {
        kept
    }
}

/// Year, month, day, hour, minute and second of a Unix time, in UTC.
pub fn utc(secs: u64) -> (i64, u32, u32, u64, u64, u64) {
    let days = (secs / 86_400) as i64;
    let rest = secs % 86_400;
    // Howard Hinnant's days-to-civil algorithm.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month, day, rest / 3600, rest / 60 % 60, rest % 60)
}

/// Writes a recording as it happens.
pub struct Recorder {
    out: BufWriter<File>,
    path: PathBuf,
    header: Header,
    chunk: Vec<Frame>,
    /// The scoreboard as last recorded.
    scores: Option<Vec<Score>>,
    /// The last tick recorded.
    last: Option<u64>,
}

impl Recorder {
    /// Starts a new file in `dir`, creating the folder if needed. A second
    /// recording started in the same second gets a numbered name.
    pub fn create(dir: &Path, header: Header) -> io::Result<Self> {
        let name = file_name(&header);
        let stem = name.trim_end_matches(&format!(".{EXTENSION}"));
        let (file, path) = create_numbered(dir, stem, EXTENSION)?;
        let mut out = BufWriter::new(file);
        out.write_all(MAGIC)?;
        out.write_all(&FORMAT.to_le_bytes())?;
        let head = postcard::to_stdvec(&header).map_err(io::Error::other)?;
        out.write_all(&(head.len() as u32).to_le_bytes())?;
        out.write_all(&head)?;
        out.flush()?;
        Ok(Self {
            out,
            path,
            header,
            chunk: Vec::with_capacity(CHUNK_FRAMES),
            scores: None,
            last: None,
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn header(&self) -> &Header {
        &self.header
    }

    /// Adds a tick. Its scoreboard is kept only on a chunk's first frame
    /// or where it changed.
    pub fn record(&mut self, mut frame: Frame) -> io::Result<()> {
        if self.last.is_some_and(|last| frame.tick <= last) {
            // The connection showed no new server tick.
            return Ok(());
        }
        self.last = Some(frame.tick);
        let scores = frame.scores.take().or_else(|| self.scores.clone());
        if self.chunk.is_empty() || scores != self.scores {
            frame.scores.clone_from(&scores);
        }
        self.scores = scores;
        self.chunk.push(frame);
        if self.chunk.len() >= CHUNK_FRAMES {
            self.flush_chunk()?;
        }
        Ok(())
    }

    fn flush_chunk(&mut self) -> io::Result<()> {
        let (Some(first), Some(last)) = (self.chunk.first(), self.chunk.last()) else {
            return Ok(());
        };
        let (first, last) = (first.tick, last.tick);
        let mut plain = postcard::to_stdvec(&self.chunk).map_err(io::Error::other)?;
        let world: Vec<_> = self.chunk.iter().map(|f| &f.world).collect();
        plain.extend(postcard::to_stdvec(&world).map_err(io::Error::other)?);
        // The sun's bearings follow only when an admin has turned it.
        let sun = |f: &Frame| f.world.environment.and_then(|e| e.sun);
        let suns: Vec<Option<u16>> = self.chunk.iter().map(sun).collect();
        if suns.iter().any(Option::is_some) {
            plain.extend(postcard::to_stdvec(&suns).map_err(io::Error::other)?);
        }
        let mut deflate = DeflateEncoder::new(vec![], Compression::default());
        deflate.write_all(&plain)?;
        let data = deflate.finish()?;
        self.out.write_all(&(data.len() as u32).to_le_bytes())?;
        self.out.write_all(&first.to_le_bytes())?;
        self.out.write_all(&last.to_le_bytes())?;
        self.out
            .write_all(&(self.chunk.len() as u32).to_le_bytes())?;
        self.out.write_all(&data)?;
        self.out.flush()?;
        self.chunk.clear();
        Ok(())
    }

    /// Writes the last frames and closes the file.
    pub fn finish(mut self) -> io::Result<PathBuf> {
        self.flush_chunk()?;
        Ok(self.path.clone())
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        let _ = self.flush_chunk();
    }
}

#[derive(Clone, Copy, Debug)]
struct Chunk {
    offset: u64,
    len: u32,
    first: u64,
    last: u64,
    frames: u32,
}

/// A replay file opened for reading.
pub struct Replay {
    file: BufReader<File>,
    pub header: Header,
    chunks: Vec<Chunk>,
}

impl Replay {
    pub fn open(path: &Path) -> Result<Self, ReplayError> {
        let mut file = BufReader::new(File::open(path)?);
        let size = file.get_ref().metadata()?.len();
        let mut magic = [0; 4];
        if file.read_exact(&mut magic).is_err() || &magic != MAGIC {
            return Err(ReplayError::NotAReplay);
        }
        let format = u16::from_le_bytes(read_array(&mut file)?);
        if format != FORMAT {
            return Err(ReplayError::Format(format));
        }
        let len = u32::from_le_bytes(read_array(&mut file)?);
        if len > MAX_HEADER {
            return Err(ReplayError::Broken("oversized header"));
        }
        let mut head = vec![0; len as usize];
        file.read_exact(&mut head)
            .map_err(|_| ReplayError::Broken("cut-off header"))?;
        let header: Header =
            postcard::from_bytes(&head).map_err(|_| ReplayError::Broken("unreadable header"))?;
        let mut chunks = vec![];
        let mut offset = 4 + 2 + 4 + u64::from(len);
        // Index the chunks from their prefixes. A cut-off last chunk, from a
        // crash mid-write, is left out.
        while offset + PREFIX <= size {
            file.seek(SeekFrom::Start(offset))?;
            let mut prefix = [0; PREFIX as usize];
            file.read_exact(&mut prefix)?;
            let len = u32::from_le_bytes(prefix[0..4].try_into().unwrap());
            let first = u64::from_le_bytes(prefix[4..12].try_into().unwrap());
            let last = u64::from_le_bytes(prefix[12..20].try_into().unwrap());
            let frames = u32::from_le_bytes(prefix[20..24].try_into().unwrap());
            let data = offset + PREFIX;
            if data + u64::from(len) > size {
                break;
            }
            let after = chunks.last().is_none_or(|c: &Chunk| first > c.last);
            if len > MAX_CHUNK || frames == 0 || last < first || !after {
                return Err(ReplayError::Broken("bad chunk index"));
            }
            chunks.push(Chunk {
                offset: data,
                len,
                first,
                last,
                frames,
            });
            offset = data + u64::from(len);
        }
        if chunks.is_empty() {
            return Err(ReplayError::Broken("no recorded ticks"));
        }
        Ok(Self {
            file,
            header,
            chunks,
        })
    }

    /// The first and last recorded server ticks.
    pub fn ticks(&self) -> (u64, u64) {
        (
            self.chunks[0].first,
            self.chunks[self.chunks.len() - 1].last,
        )
    }

    /// Seconds from the first recorded tick to the last.
    pub fn duration(&self) -> f32 {
        let (first, last) = self.ticks();
        (last - first) as f32 * DT
    }

    pub fn chunk_count(&self) -> usize {
        self.chunks.len()
    }

    /// Reads chunk `i`'s frames.
    fn chunk(&mut self, i: usize) -> Result<Vec<Frame>, ReplayError> {
        let c = self.chunks[i];
        self.file.seek(SeekFrom::Start(c.offset))?;
        let mut data = vec![0; c.len as usize];
        self.file.read_exact(&mut data)?;
        let mut plain = vec![];
        DeflateDecoder::new(&data[..])
            .take(MAX_INFLATED + 1)
            .read_to_end(&mut plain)
            .map_err(|_| ReplayError::Broken("bad compressed data"))?;
        if plain.len() as u64 > MAX_INFLATED {
            return Err(ReplayError::Broken("oversized chunk"));
        }
        let (mut frames, tail): (Vec<Frame>, _) = postcard::take_from_bytes(&plain)
            .map_err(|_| ReplayError::Broken("unreadable ticks"))?;
        if !tail.is_empty() {
            let (world, tail): (Vec<WorldState>, _) = postcard::take_from_bytes(tail)
                .map_err(|_| ReplayError::Broken("unreadable world state"))?;
            if world.len() != frames.len() {
                return Err(ReplayError::Broken("world state does not match ticks"));
            }
            for (frame, state) in frames.iter_mut().zip(world) {
                frame.world = state;
            }
            if !tail.is_empty() {
                let suns: Vec<Option<u16>> = postcard::from_bytes(tail)
                    .map_err(|_| ReplayError::Broken("unreadable sun directions"))?;
                if suns.len() != frames.len() {
                    return Err(ReplayError::Broken("sun directions do not match ticks"));
                }
                for (frame, sun) in frames.iter_mut().zip(suns) {
                    if let Some(env) = &mut frame.world.environment {
                        env.sun = sun;
                    }
                }
            }
        }
        let ticks_match = frames.first().map(|f| f.tick) == Some(c.first)
            && frames.last().map(|f| f.tick) == Some(c.last)
            && frames.len() == c.frames as usize
            && frames.windows(2).all(|w| w[0].tick < w[1].tick);
        if !ticks_match {
            return Err(ReplayError::Broken("ticks do not match the index"));
        }
        Ok(frames)
    }

    /// The chunk that holds `tick`, or the nearest one before it.
    fn chunk_at(&self, tick: u64) -> usize {
        self.chunks
            .partition_point(|c| c.first <= tick)
            .saturating_sub(1)
    }
}

fn read_array<const N: usize>(file: &mut impl Read) -> Result<[u8; N], ReplayError> {
    let mut bytes = [0; N];
    file.read_exact(&mut bytes)
        .map_err(|_| ReplayError::Broken("cut-off header"))?;
    Ok(bytes)
}

/// A moment worth jumping to on the timeline.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Marker {
    /// Seconds from the start of the recording.
    pub time: f32,
    pub kind: MarkerKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MarkerKind {
    /// The recording player killed someone.
    Kill,
    /// The recording player died.
    Death,
    /// A round went live.
    RoundStart,
    /// The match ended.
    MatchOver,
    /// The attackers planted the bomb.
    BombPlanted,
    /// The defenders defused it.
    BombDefused,
    /// The bomb went off.
    BombDestroyed,
    /// A team took the smoke zone.
    ZoneCaptured,
}

/// A soldier's time on the ground.
pub struct Fall {
    pub death: u64,
    /// When they were up again, or how far the search went.
    pub up: u64,
    pub kill: Option<Kill>,
}

/// A replay being watched: the playhead, its speed and whether it moves.
pub struct Playback {
    replay: Replay,
    /// Seconds from the start of the recording.
    time: f32,
    /// Seconds before the playhead that everything is read from, for a
    /// killcam. The timeline stays at the playhead.
    pub lag: f32,
    speed: usize,
    pub paused: bool,
    loaded: Option<(usize, Vec<Frame>)>,
    next: Option<(usize, Vec<Frame>)>,
    markers: Option<Vec<Marker>>,
}

impl Playback {
    /// Starts at the beginning, playing at normal speed.
    pub fn new(replay: Replay) -> Self {
        Self {
            replay,
            time: 0.,
            lag: 0.,
            speed: 2,
            paused: false,
            loaded: None,
            next: None,
            markers: None,
        }
    }

    pub fn header(&self) -> &Header {
        &self.replay.header
    }

    pub fn first_tick(&self) -> u64 {
        self.replay.ticks().0
    }

    pub fn duration(&self) -> f32 {
        self.replay.duration()
    }

    pub fn time(&self) -> f32 {
        self.time
    }

    pub fn speed(&self) -> f32 {
        SPEEDS[self.speed]
    }

    /// Plays at `speed`, if it is one of [`SPEEDS`].
    pub fn set_speed(&mut self, speed: f32) -> bool {
        match SPEEDS.iter().position(|&s| s == speed) {
            Some(i) => {
                self.speed = i;
                true
            }
            None => false,
        }
    }

    /// Steps to the next faster speed, stopping at the fastest.
    pub fn faster(&mut self) {
        self.speed = (self.speed + 1).min(SPEEDS.len() - 1);
    }

    /// Steps to the next slower speed, stopping at the slowest.
    pub fn slower(&mut self) {
        self.speed = self.speed.saturating_sub(1);
    }

    /// Pauses or plays. Playing from the end starts again from the start.
    pub fn toggle_pause(&mut self) {
        if self.paused && self.time >= self.duration() {
            self.time = 0.;
        }
        self.paused = !self.paused;
    }

    /// Moves the playhead on by `dt` seconds of real time, at the chosen
    /// speed. It pauses at the end.
    pub fn advance(&mut self, dt: f32) {
        if self.paused {
            return;
        }
        self.time = (self.time + dt * self.speed()).min(self.duration());
        if self.time >= self.duration() {
            self.paused = true;
        }
    }

    /// Jumps to `time` seconds from the start, clamped to the recording.
    pub fn seek(&mut self, time: f32) {
        self.time = time.clamp(0., self.duration());
    }

    /// Ticks from the start of the recording to the moment being read.
    fn read_at(&self) -> f32 {
        (self.time - self.lag).max(0.) / DT
    }

    /// The server tick being read: the one under the playhead, less the lag.
    pub fn tick(&self) -> u64 {
        self.replay.ticks().0 + self.read_at().floor() as u64
    }

    fn load(&mut self, tick: u64) -> Result<&[Frame], ReplayError> {
        let i = self.replay.chunk_at(tick);
        if self.loaded.as_ref().is_none_or(|(at, _)| *at != i) {
            self.loaded = if self.next.as_ref().is_some_and(|(at, _)| *at == i) {
                self.next.take()
            } else {
                Some((i, self.replay.chunk(i)?))
            };
        }
        Ok(&self.loaded.as_ref().unwrap().1)
    }

    /// Sample at render time. Keep discrete events on their recorded ticks and
    /// hold across stalls longer than 125 ms instead of inventing movement.
    pub fn sample_poses(&mut self) -> Result<Vec<Pose>, ReplayError> {
        let tick = self.tick();
        let fraction = self.read_at().fract();
        self.load(tick)?;
        let (chunk, frames) = self.loaded.as_ref().unwrap();
        let i = frames.partition_point(|f| f.tick <= tick).saturating_sub(1);
        let a = &frames[i];
        let b = if let Some(b) = frames.get(i + 1) {
            b
        } else {
            let next = chunk + 1;
            if self
                .replay
                .chunks
                .get(next)
                .is_none_or(|c| c.first - a.tick > 8)
            {
                return Ok(a.poses.clone());
            }
            if self.next.as_ref().is_none_or(|(at, _)| *at != next) {
                self.next = Some((next, self.replay.chunk(next)?));
            }
            &self.next.as_ref().unwrap().1[0]
        };
        let gap = b.tick - a.tick;
        if gap > 8 {
            return Ok(a.poses.clone());
        }
        let weight = ((tick - a.tick) as f32 + fraction) / gap as f32;
        Ok(crate::rewind::blend(&a.poses, &b.poses, weight))
    }

    /// The frame under the playhead: the last recorded at or before it.
    pub fn frame(&mut self) -> Result<&Frame, ReplayError> {
        let tick = self.tick();
        let frames = self.load(tick)?;
        let i = frames.partition_point(|f| f.tick <= tick).saturating_sub(1);
        Ok(&frames[i])
    }

    /// Every frame after tick `after` up to the playhead, oldest first, for
    /// the shots fired since the last look.
    pub fn frames_since(&mut self, after: u64) -> Result<Vec<Frame>, ReplayError> {
        self.frames_between(after, self.tick())
    }

    /// Every frame after tick `after`, up to and including tick `upto`.
    fn frames_between(&mut self, after: u64, upto: u64) -> Result<Vec<Frame>, ReplayError> {
        let mut found = vec![];
        let mut at = after.saturating_add(1);
        while at <= upto {
            let chunk = self.replay.chunk_at(at);
            let frames = self.load(at)?;
            found.extend(
                frames
                    .iter()
                    .filter(|f| f.tick >= at && f.tick <= upto)
                    .cloned(),
            );
            // The next chunk starts after this one's last tick.
            match self.replay.chunks.get(chunk + 1) {
                Some(next) => at = next.first,
                None => break,
            }
        }
        Ok(found)
    }

    /// How soldier `id`, who is down under the playhead, got there. `back`
    /// and `ahead` are how many ticks to search each way.
    pub fn fall(&mut self, id: u64, back: u64, ahead: u64) -> Result<Option<Fall>, ReplayError> {
        let now = self.tick();
        let alive = |f: &Frame| f.poses.iter().any(|p| p.id == id && p.alive());
        let past = self.frames_between(now.saturating_sub(back + 1), now)?;
        let Some(last) = past.iter().rposition(alive) else {
            return Ok(None);
        };
        let Some(death) = past.get(last + 1).map(|f| f.tick) else {
            return Ok(None);
        };
        // The report can come a moment after the soldier drops.
        let kill = past[last..]
            .iter()
            .flat_map(|f| &f.kills)
            .find(|k| k.victim.id == id)
            .cloned();
        let up = self
            .frames_between(now, now + ahead)?
            .iter()
            .find(|f| alive(f))
            .map_or(now + ahead, |f| f.tick);
        Ok(Some(Fall { death, up, kill }))
    }

    /// The scoreboard as it stood under the playhead.
    pub fn scores(&mut self) -> Result<&[Score], ReplayError> {
        let tick = self.tick();
        let frames = self.load(tick)?;
        let at = frames.partition_point(|f| f.tick <= tick);
        Ok(frames[..at]
            .iter()
            .rev()
            .find_map(|f| f.scores.as_deref())
            .unwrap_or_default())
    }

    /// Kills, deaths, round starts, bomb plants, defuses and detonations,
    /// zone captures and the match's end, in order. Read
    /// through the whole file once, then kept.
    pub fn markers(&mut self) -> Result<&[Marker], ReplayError> {
        if self.markers.is_none() {
            let me = self.replay.header.me;
            let first = self.replay.ticks().0;
            let mut markers = vec![];
            let mut phase = None;
            let mut site = Site::Open;
            for i in 0..self.replay.chunk_count() {
                for frame in self.replay.chunk(i)? {
                    let time = (frame.tick - first) as f32 * DT;
                    for kill in &frame.kills {
                        if kill
                            .killer
                            .as_ref()
                            .is_some_and(|k| k.id == me && kill.victim.id != me)
                        {
                            markers.push(Marker {
                                time,
                                kind: MarkerKind::Kill,
                            });
                        }
                        if kill.victim.id == me {
                            markers.push(Marker {
                                time,
                                kind: MarkerKind::Death,
                            });
                        }
                    }
                    let now = frame.game.map(|g| g.phase);
                    if now != phase && phase.is_some() {
                        match now {
                            Some(Phase::Live) => markers.push(Marker {
                                time,
                                kind: MarkerKind::RoundStart,
                            }),
                            Some(Phase::Over(_)) => markers.push(Marker {
                                time,
                                kind: MarkerKind::MatchOver,
                            }),
                            _ => {}
                        }
                    }
                    if now.is_some() {
                        phase = now;
                    }
                    let at_site = frame.game.map_or(site, |g| g.site);
                    if at_site != site {
                        let kind = match at_site {
                            Site::Open => None,
                            Site::Planted => Some(MarkerKind::BombPlanted),
                            Site::Defused => Some(MarkerKind::BombDefused),
                            Site::Destroyed => Some(MarkerKind::BombDestroyed),
                            Site::Captured(_) => Some(MarkerKind::ZoneCaptured),
                        };
                        markers.extend(kind.map(|kind| Marker { time, kind }));
                        site = at_site;
                    }
                }
            }
            self.markers = Some(markers);
        }
        Ok(self.markers.as_deref().unwrap())
    }
}

/// A saved recording as the replay list shows it.
#[derive(Clone, Debug)]
pub struct Summary {
    pub header: Header,
    /// The mode the match ended in.
    pub mode: GameMode,
    pub duration: f32,
    /// The final team score, in modes with teams.
    pub team_score: Option<[i32; 2]>,
    /// The final scoreboard.
    pub scores: Vec<Score>,
}

/// Reads what a replay list shows about one file: its header and its last
/// chunk only.
pub fn summary(path: &Path) -> Result<Summary, ReplayError> {
    let mut replay = Replay::open(path)?;
    let last = replay.chunk(replay.chunk_count() - 1)?;
    let game = last.iter().rev().find_map(|f| f.game);
    let scores = last
        .iter()
        .rev()
        .find_map(|f| f.scores.clone())
        .unwrap_or_default();
    let mode = game.map_or(replay.header.mode, |g| g.mode);
    Ok(Summary {
        mode,
        duration: replay.duration(),
        team_score: game
            .filter(|_| mode != GameMode::Deathmatch)
            .map(|g| g.score),
        scores,
        header: replay.header,
    })
}

/// The files in `dir` with this extension, newest first.
pub fn files(dir: &Path, extension: &str) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(dir) else {
        return vec![];
    };
    let mut paths: Vec<PathBuf> = entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == extension))
        .collect();
    // Names start with the time recorded, so they sort by age.
    paths.sort_by(|a, b| b.file_name().cmp(&a.file_name()));
    paths
}

/// Every `.replay` file in `dir`, newest first, with its summary or why it
/// cannot be played.
pub fn list(dir: &Path) -> Vec<(PathBuf, Result<Summary, ReplayError>)> {
    files(dir, EXTENSION)
        .into_iter()
        .map(|p| {
            let summary = summary(&p);
            (p, summary)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::net::{Cause, Fighter};
    use crate::sim::Player;
    use bevy::prelude::default;

    const ME: u64 = 7;
    const START: u64 = 1000;

    fn scratch() -> PathBuf {
        std::env::temp_dir().join(format!("fc-replay-{}", getrandom::u64().unwrap()))
    }

    #[test]
    fn a_recording_names_its_map_by_the_map_not_its_slot() {
        assert_eq!(map_name("aurora"), "Aurora");
        assert_eq!(map_name("embassy"), "Embassy");
        assert_eq!(map_name(""), "");
        assert_eq!(
            map_path(Path::new("r/2026_Aurora.replay")),
            Path::new("r/2026_Aurora.map.json")
        );
    }

    fn header(started: u64) -> Header {
        Header {
            game_version: "0.118.0".into(),
            map: "Range".into(),
            mode: GameMode::Team,
            started,
            me: ME,
        }
    }

    fn fighter(id: u64) -> Fighter {
        Fighter {
            id,
            name: format!("p{id}"),
            team: None,
        }
    }

    fn kill(killer: u64, victim: u64) -> Kill {
        Kill {
            killer: Some(fighter(killer)),
            cause: Cause::Grenade,
            victim: fighter(victim),
        }
    }

    fn scores(kills: i32) -> Vec<Score> {
        vec![Score {
            id: ME,
            kills,
            ..default()
        }]
    }

    /// The frame a client would record on `tick`: the recording player
    /// stands `tick` centimetres along X, the scoreboard counts one kill
    /// from tick 400 on, and the bomb is planted at 200 and defused at 300.
    fn frame(tick: u64) -> Frame {
        let player = Player {
            feet: Vec3::new(tick as f32 * 0.01, 0., 0.),
            ..default()
        };
        let phase = match tick - START {
            0..100 => Phase::Warmup,
            100..650 => Phase::Live,
            _ => Phase::Over(None),
        };
        Frame {
            tick,
            poses: vec![Pose::of(ME, &player)],
            kills: match tick - START {
                400 => vec![kill(ME, 2)],
                500 => vec![kill(3, ME)],
                _ => vec![],
            },
            game: Some(Match {
                phase,
                mode: GameMode::Team,
                score: [1, 0],
                site: match tick - START {
                    200..300 => Site::Planted,
                    300..650 => Site::Defused,
                    _ => Site::Open,
                },
                ..default()
            }),
            world: if tick - START >= 400 {
                WorldState {
                    environment: Some(crate::weather::Environment {
                        time: crate::weather::TimeOfDay::Night,
                        weather: crate::weather::Weather::Rain,
                        // Turned partway, so one chunk stores none.
                        sun: (tick - START >= 550).then_some(210),
                    }),
                    sensors: vec![Vec3::X],
                }
            } else {
                WorldState::default()
            },
            scores: Some(scores(i32::from(tick - START >= 400))),
            ..default()
        }
    }

    /// Records ticks `START..START + ticks` to a new file in `dir`.
    fn record(dir: &Path, started: u64, ticks: u64) -> PathBuf {
        let mut recorder = Recorder::create(dir, header(started)).unwrap();
        for tick in START..START + ticks {
            recorder.record(frame(tick)).unwrap();
            // A repeated tick, as when no new snapshot came, is skipped.
            recorder.record(frame(tick)).unwrap();
        }
        recorder.finish().unwrap()
    }

    fn feet_x(playback: &mut Playback) -> f32 {
        playback.frame().unwrap().poses[0].feet.x
    }

    #[test]
    fn the_frames_since_a_tick_run_across_chunks_up_to_the_playhead() {
        let dir = scratch();
        let path = record(&dir, 1_798_067_973, 700);
        let mut playback = Playback::new(Replay::open(&path).unwrap());
        // 320 ticks to a chunk: from tick 300 to 340 crosses into the second.
        playback.seek(340. * DT);
        let ticks: Vec<u64> = playback
            .frames_since(START + 300)
            .unwrap()
            .iter()
            .map(|f| f.tick)
            .collect();
        assert_eq!(ticks, (START + 301..=START + 340).collect::<Vec<_>>());
        // Nothing new at the same tick, or after a jump back.
        assert!(playback.frames_since(START + 340).unwrap().is_empty());
        assert!(playback.frames_since(START + 600).unwrap().is_empty());
        // The playhead's own chunk stays loaded for the next frame.
        assert!((feet_x(&mut playback) - 13.4).abs() < 0.01);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_recording_plays_back_with_pause_speed_and_seeking() {
        let dir = scratch();
        let path = record(&dir, 1_798_067_973, 700);
        let mut playback = Playback::new(Replay::open(&path).unwrap());
        assert_eq!(playback.replay.chunk_count(), 3);
        assert!((playback.duration() - 699. * DT).abs() < 1e-4);
        assert_eq!(feet_x(&mut playback), 10.);
        playback.advance(1.);
        assert_eq!(playback.tick(), START + 64);
        assert!((feet_x(&mut playback) - 10.64).abs() < 0.01);
        // Paused, the playhead holds.
        playback.toggle_pause();
        playback.advance(1.);
        assert_eq!(playback.tick(), START + 64);
        playback.toggle_pause();
        assert!(playback.set_speed(2.));
        playback.advance(1.);
        assert_eq!(playback.tick(), START + 192);
        assert!(!playback.set_speed(3.), "only the listed speeds");
        for _ in 0..9 {
            playback.faster();
        }
        assert_eq!(playback.speed(), 4.);
        for _ in 0..9 {
            playback.slower();
        }
        assert_eq!(playback.speed(), 0.25);
        // Seeking forward into the third chunk, then back into the first.
        playback.seek(9.);
        assert_eq!(playback.tick(), START + 576);
        assert!((feet_x(&mut playback) - 15.76).abs() < 0.01);
        assert_eq!(playback.scores().unwrap(), scores(1));
        let world = &playback.frame().unwrap().world;
        assert_eq!(world.sensors, [Vec3::X]);
        let env = world.environment.unwrap();
        assert_eq!(env.time, crate::weather::TimeOfDay::Night);
        assert_eq!(env.weather, crate::weather::Weather::Rain);
        assert_eq!(env.sun, Some(210));
        playback.seek(500. * DT);
        let env = playback.frame().unwrap().world.environment.unwrap();
        assert_eq!(env.sun, None);
        playback.seek(0.5);
        assert_eq!(playback.tick(), START + 32);
        assert!((feet_x(&mut playback) - 10.32).abs() < 0.01);
        assert_eq!(playback.scores().unwrap(), scores(0));
        let world = &playback.frame().unwrap().world;
        assert!(world.sensors.is_empty() && world.environment.is_none());
        // It pauses at the end, and plays again from the start.
        playback.set_speed(4.);
        playback.advance(60.);
        assert!(playback.paused);
        assert_eq!(playback.tick(), START + 699);
        playback.toggle_pause();
        assert_eq!(playback.time(), 0.);
        let at = |tick: u64| (tick - START) as f32 * DT;
        assert_eq!(
            playback.markers().unwrap(),
            [
                Marker {
                    time: at(START + 100),
                    kind: MarkerKind::RoundStart
                },
                Marker {
                    time: at(START + 200),
                    kind: MarkerKind::BombPlanted
                },
                Marker {
                    time: at(START + 300),
                    kind: MarkerKind::BombDefused
                },
                Marker {
                    time: at(START + 400),
                    kind: MarkerKind::Kill
                },
                Marker {
                    time: at(START + 500),
                    kind: MarkerKind::Death
                },
                Marker {
                    time: at(START + 650),
                    kind: MarkerKind::MatchOver
                },
            ]
        );
        // The file keeps the scoreboard only where needed: each chunk's
        // first frame and the change at tick 400.
        let mut replay = Replay::open(&path).unwrap();
        let kept: usize = (0..3)
            .map(|i| {
                replay
                    .chunk(i)
                    .unwrap()
                    .iter()
                    .filter(|f| f.scores.is_some())
                    .count()
            })
            .sum();
        assert_eq!(kept, 4);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn smooth_motion_crosses_chunk_boundaries_without_advancing_the_score() {
        let dir = scratch();
        let path = record(&dir, 0, 400);
        let mut playback = Playback::new(Replay::open(&path).unwrap());
        for tick in [319.5, 320.25, 319.25] {
            playback.seek(tick * DT);
            let x = playback.sample_poses().unwrap()[0].feet.x;
            assert!((x - (START as f32 + tick) * 0.01).abs() < 0.0001);
            assert_eq!(playback.frame().unwrap().tick, START + tick as u64);
        }
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_gap_in_the_ticks_shows_the_last_frame_before_it() {
        let dir = scratch();
        let mut recorder = Recorder::create(&dir, header(0)).unwrap();
        for tick in [START, START + 1, START + 40, START + 41] {
            recorder.record(frame(tick)).unwrap();
        }
        let path = recorder.finish().unwrap();
        let mut playback = Playback::new(Replay::open(&path).unwrap());
        playback.seek(0.75 * DT);
        let x = playback.sample_poses().unwrap()[0].feet.x;
        assert!((x - (START as f32 + 0.75) * 0.01).abs() < 0.0001);
        assert_eq!(playback.frame().unwrap().tick, START);
        playback.seek(20. * DT);
        assert_eq!(
            playback.sample_poses().unwrap()[0].feet,
            frame(START + 1).poses[0].feet
        );
        assert_eq!(playback.frame().unwrap().tick, START + 1);
        playback.seek(40. * DT);
        assert_eq!(playback.frame().unwrap().tick, START + 40);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_list_shows_each_match_newest_first_and_explains_files_it_cannot_play() {
        let dir = scratch();
        let older = record(&dir, 1_798_000_000, 400);
        let newer = record(&dir, 1_798_067_973, 700);
        assert_eq!(
            newer.file_name().unwrap(),
            "20261223_23-19-33_0.118.0_Team_Range.replay"
        );
        // A second recording in the same second gets its own file.
        let again = record(&dir, 1_798_067_973, 10);
        assert_eq!(
            again.file_name().unwrap(),
            "20261223_23-19-33_0.118.0_Team_Range-2.replay"
        );
        fs::remove_file(again).unwrap();
        // A crash cut the last chunk short: what came before still plays.
        let cut = dir.join("20200101_00-00-00_x_Team_Range.replay");
        let bytes = fs::read(&newer).unwrap();
        fs::write(&cut, &bytes[..bytes.len() - 10]).unwrap();
        let junk = dir.join("20200101_00-00-01_x_Team_Range.replay");
        fs::write(&junk, b"hello").unwrap();
        let mut old_format = bytes.clone();
        old_format[4..6].copy_from_slice(&0u16.to_le_bytes());
        let old = dir.join("20200101_00-00-02_x_Team_Range.replay");
        fs::write(&old, old_format).unwrap();
        fs::write(dir.join("notes.txt"), b"not a replay").unwrap();

        let list = list(&dir);
        let names: Vec<_> = list.iter().map(|(p, _)| p.clone()).collect();
        assert_eq!(names, [newer.clone(), older, old, junk, cut]);
        let newest = list[0].1.as_ref().unwrap();
        assert_eq!(newest.header.map, "Range");
        assert_eq!(newest.mode, GameMode::Team);
        assert_eq!(newest.team_score, Some([1, 0]));
        assert_eq!(newest.scores, scores(1));
        assert!((newest.duration - 699. * DT).abs() < 1e-4);
        let why = |i: usize| list[i].1.as_ref().unwrap_err().to_string();
        assert!(why(2).contains("older game"), "{}", why(2));
        assert_eq!(why(3), "not a First Contact replay");
        let cut = list[4].1.as_ref().unwrap();
        assert!((cut.duration - 639. * DT).abs() < 1e-4, "two whole chunks");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_damaged_chunk_is_reported_not_trusted() {
        let dir = scratch();
        let path = record(&dir, 0, 10);
        let mut bytes = fs::read(&path).unwrap();
        let end = bytes.len();
        bytes[end - 4..].copy_from_slice(&[0xff; 4]);
        fs::write(&path, bytes).unwrap();
        let mut playback = Playback::new(Replay::open(&path).unwrap());
        assert!(matches!(playback.frame(), Err(ReplayError::Broken(_))));
        fs::remove_dir_all(dir).unwrap();
    }
}
