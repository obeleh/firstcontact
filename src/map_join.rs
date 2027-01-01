//! TCP-only pre-game phase. Keep downloads out of the roster and simulation.
use super::Wire;
#[cfg(feature = "client")]
use super::scene_delta::Plan;
use super::scene_delta::{self, Digest, Index};
use crate::map_art;
use serde::{Deserialize, Serialize};
use std::{
    io,
    time::{Duration, Instant},
};

pub(super) const MAX_BYTES: usize = crate::sim::maps::MAX_LAYOUT_BYTES;
const BLOCK: usize = 24 * 1024;
const DEADLINE: Duration = Duration::from_secs(30);
/// How long a client that has the map may take to build it and ask to
/// spawn. It holds no seat in the world meanwhile, so be generous.
pub(super) const LOADING_DEADLINE: Duration = Duration::from_secs(180);
/// A client building its world can block its main thread, and with it its
/// network traffic, for many seconds. Tolerate that much silence while it
/// loads, instead of the usual stall limit.
pub(super) const LOADING_SILENCE: Duration = Duration::from_secs(90);

#[derive(Serialize, Deserialize)]
enum Request {
    Download,
    Ready([u8; 32]),
    Asset(u8),
    SceneReady([u8; 32]),
    /// The scene, rebuilt from these chunks the client already holds (#184).
    Scene(Vec<Digest>),
}
/// The largest request: a scene request offering every chunk it may.
const MAX_REQUEST: usize = 16 + scene_delta::MAX_HAVE * 17;

#[derive(Serialize, Deserialize)]
struct Chunk {
    total: u32,
    data: Vec<u8>,
}

/// Only keep an old revision alive while a client is still reading it.
/// Shared art is unchanged across maps.
pub(super) struct PreviousMap {
    pub bytes: std::sync::Arc<[u8]>,
    pub revision: [u8; 32],
    pub scene: Option<(Vec<u8>, Index)>,
}

pub(super) struct Joining {
    pub wire: Wire,
    pub slot: usize,
    pub returning: Option<super::Session>,
    pub previous: Option<std::sync::Arc<PreviousMap>>,
    awaiting_ack: Option<super::Level>,
    started: Instant,
    offset: Option<usize>,
    asset: Option<usize>,
    /// The scene bytes the client lacks, sent in place of a whole asset.
    missing: Option<Vec<u8>>,
    requested: [bool; map_art::SCENE_ID + 1],
    /// When the client confirmed the map and began building its world. It
    /// spawns once it sends `Spawn`.
    loading: Option<Instant>,
    /// A name and admin grant the client proved while it was loading.
    pub identity: Option<(String, bool)>,
}
impl Joining {
    pub fn new(wire: Wire, slot: usize) -> Self {
        Self {
            wire,
            slot,
            returning: None,
            previous: None,
            awaiting_ack: None,
            started: Instant::now(),
            offset: None,
            asset: None,
            missing: None,
            requested: [false; map_art::SCENE_ID + 1],
            loading: None,
            identity: None,
        }
    }

    /// The name this joining player holds or has proved, if any.
    pub fn name(&self) -> Option<&str> {
        self.returning
            .as_ref()
            .and_then(|s| s.name.as_deref())
            .or(self.identity.as_ref().map(|(name, _)| name.as_str()))
    }

    pub fn switch(mut self, slug: &str, level: super::Level) -> io::Result<Self> {
        self.wire
            .send(&super::transport::Reply::SwitchMap(slug.into()))?;
        Ok(Self {
            returning: self.returning,
            identity: self.identity,
            awaiting_ack: Some(level),
            ..Self::new(self.wire, self.slot)
        })
    }

    // Up to two bounded chunks per tick, with backpressure for slow receivers.
    pub fn advance(
        &mut self,
        bytes: &[u8],
        revision: [u8; 32],
        art: &[Option<Vec<u8>>],
        scene: Option<&(Vec<u8>, Index)>,
        tickets: &mut super::identity::Tickets,
    ) -> io::Result<bool> {
        let (bytes, revision, scene) = match &self.previous {
            Some(old) => (old.bytes.as_ref(), old.revision, old.scene.as_ref()),
            None => (bytes, revision, scene),
        };
        if let Some(since) = self.loading {
            return self.await_spawn(since, tickets);
        }
        // Full art sets can exceed 30 seconds. Keep the shorter layout-only deadline.
        let limit = if self.asset.is_some() {
            Duration::from_secs(180)
        } else {
            DEADLINE
        };
        if self.started.elapsed() > limit {
            return Err(io::Error::other("map join timed out"));
        }
        self.wire.flush()?;
        if !self.wire.output.is_empty() {
            return Ok(false);
        }
        // Gameplay requests can cross SwitchMap in flight. Only the ordered
        // TCP acknowledgement moves this stream into the download protocol.
        if let Some(level) = self.awaiting_ack {
            for _ in 0..16 {
                match self.wire.receive::<super::transport::Request>(32768)? {
                    Some(super::transport::Request::MapAck) => {
                        self.awaiting_ack = None;
                        self.wire.send(&super::transport::Reply::Welcome(
                            level,
                            self.slot as u8,
                            revision,
                        ))?;
                        break;
                    }
                    // An initial join can send Identify immediately after Ready.
                    // Redeem it before a second download can expire the ticket.
                    Some(super::transport::Request::Identify(ticket)) => {
                        if let Some(session) = &mut self.returning
                            && session.name.is_none()
                        {
                            let (name, admin) = super::identify(&ticket, tickets)?;
                            session.name = Some(name);
                            session.admin |= admin;
                        }
                    }
                    Some(_) => continue,
                    None => break,
                }
            }
            return Ok(false);
        }
        let payload = match (&self.missing, self.asset) {
            (Some(missing), _) => missing.as_slice(),
            (None, Some(map_art::SCENE_ID)) => scene
                .map(|(data, _)| data.as_slice())
                .ok_or_else(|| io::Error::other("missing server scene"))?,
            (None, Some(i)) => art
                .get(i)
                .and_then(Option::as_deref)
                .ok_or_else(|| io::Error::other("missing server asset"))?,
            (None, None) => bytes,
        };
        if let Some(mut offset) = self.offset
            && offset < payload.len()
        {
            for _ in 0..2 {
                let end = (offset + BLOCK).min(payload.len());
                self.wire.send(&Chunk {
                    total: payload.len() as u32,
                    data: payload[offset..end].to_vec(),
                })?;
                offset = end;
                if offset == payload.len() || !self.wire.output.is_empty() {
                    break;
                }
            }
            self.offset = Some(offset);
            self.wire.last_read = Instant::now();
            return Ok(false);
        }
        match self.wire.receive::<Request>(MAX_REQUEST)? {
            None => Ok(false),
            Some(Request::Download) if self.offset.is_none() => {
                self.offset = Some(0);
                println!("sending map ({} bytes) to slot {}", bytes.len(), self.slot);
                Ok(false)
            }
            Some(Request::Asset(id)) => {
                let i = id as usize;
                if i >= self.requested.len() || self.requested[i] {
                    return Err(io::Error::other("invalid or duplicate asset request"));
                }
                self.requested[i] = true;
                self.asset = Some(i);
                self.offset = Some(0);
                Ok(false)
            }
            Some(Request::Scene(have)) => {
                let Some((data, index)) = scene else {
                    return Err(io::Error::other("no scene to send"));
                };
                if self.requested[map_art::SCENE_ID] || have.len() > scene_delta::MAX_HAVE {
                    return Err(io::Error::other("invalid or duplicate scene request"));
                }
                self.requested[map_art::SCENE_ID] = true;
                let (plan, missing) = index.plan(data, &have);
                println!(
                    "sending scene to slot {}: {} of {} bytes, the rest reused",
                    self.slot,
                    missing.len(),
                    data.len()
                );
                self.wire.send(&plan)?;
                self.asset = Some(map_art::SCENE_ID);
                self.missing = Some(missing);
                self.offset = Some(0);
                Ok(false)
            }
            Some(Request::Ready(hash)) if hash == revision && scene.is_none() => {
                self.start_loading();
                Ok(false)
            }
            Some(Request::SceneReady(hash)) if hash == revision && scene.is_some() => {
                self.start_loading();
                Ok(false)
            }
            _ => Err(io::Error::other("invalid map join request")),
        }
    }

    fn start_loading(&mut self) {
        self.loading = Some(Instant::now());
        self.wire.patience = LOADING_SILENCE;
    }

    /// The client has the map and is building its world. It stays out of
    /// the simulation until it asks to spawn (#183).
    fn await_spawn(
        &mut self,
        since: Instant,
        tickets: &mut super::identity::Tickets,
    ) -> io::Result<bool> {
        if since.elapsed() > LOADING_DEADLINE {
            return Err(io::Error::other("map loading timed out"));
        }
        for _ in 0..16 {
            match self.wire.receive::<super::transport::Request>(32768)? {
                Some(super::transport::Request::Spawn) => {
                    self.wire.patience = super::STALL;
                    return Ok(true);
                }
                // The name the client asked for while it loads, redeemed now
                // so a lobby ticket cannot expire before the spawn.
                Some(super::transport::Request::Identify(ticket)) => {
                    let named = self.returning.as_ref().is_some_and(|s| s.name.is_some());
                    if !named && self.identity.is_none() {
                        self.identity = Some(super::identify(&ticket, tickets)?);
                    }
                }
                // Inputs, pings and chat mean nothing before the spawn.
                Some(_) => continue,
                None => break,
            }
        }
        Ok(false)
    }
}

/// The stage a join has reached (#183).
#[cfg(feature = "client")]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Stage {
    #[default]
    Connecting,
    /// Hashing the bundled or cached map and assets.
    Checking,
    Downloading,
    /// Checking downloaded bytes against the announced digests.
    Verifying,
    /// Everything is verified; the world is being built.
    Loading,
}

/// How far a join has got: its stage, and how much of the map and its
/// assets has arrived, in percent.
#[cfg(feature = "client")]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Progress {
    pub stage: Stage,
    pub percent: usize,
}

#[cfg(feature = "client")]
impl Progress {
    pub fn label(self) -> String {
        match self.stage {
            Stage::Connecting => "connecting".into(),
            Stage::Checking => "checking cached map".into(),
            Stage::Downloading => format!("downloading map and assets {}%", self.percent),
            Stage::Verifying => format!("verifying download {}%", self.percent),
            Stage::Loading => "loading".into(),
        }
    }
}

#[cfg(feature = "client")]
fn download(
    wire: &mut Wire,
    request: Request,
    limit: usize,
    progress: impl FnMut(usize),
) -> io::Result<Vec<u8>> {
    // An art file must arrive at exactly its listed size.
    let exact = matches!(request, Request::Asset(id) if (id as usize) < map_art::SCENE_ID);
    wire.send(&request)?;
    let mut bytes = Vec::new();
    receive(wire, limit, exact, DEADLINE, progress, |data| {
        bytes.extend_from_slice(data);
        Ok(())
    })?;
    Ok(bytes)
}

/// Reads one chunked transfer of at most `limit` bytes, or exactly `limit`
/// when `exact`, handing each block to `sink`.
#[cfg(feature = "client")]
fn receive(
    wire: &mut Wire,
    limit: usize,
    exact: bool,
    deadline: Duration,
    mut progress: impl FnMut(usize),
    mut sink: impl FnMut(&[u8]) -> io::Result<()>,
) -> io::Result<()> {
    let start = Instant::now();
    let mut received = 0;
    let mut expected = None;
    loop {
        if start.elapsed() > deadline {
            return Err(io::Error::other("map transfer timed out"));
        }
        wire.flush()?;
        let Some(chunk) = wire.receive::<Chunk>(BLOCK + 32)? else {
            std::thread::sleep(Duration::from_millis(2));
            continue;
        };
        let total = chunk.total as usize;
        if total == 0
            || total > limit
            || (exact && total != limit)
            || *expected.get_or_insert(total) != total
            || chunk.data.len() != (total - received).min(BLOCK)
        {
            return Err(io::Error::other("invalid map transfer length"));
        }
        received += chunk.data.len();
        sink(&chunk.data)?;
        progress(100 * received / total);
        if received == total {
            return Ok(());
        }
    }
}

#[cfg(feature = "client")]
const SCENE_DEADLINE: Duration = Duration::from_secs(120);

/// Downloads scene `name`, reusing every chunk of the level's previous scene
/// and of an interrupted download that is still correct (#184). What arrives
/// is kept in `<name>.part` under `dir`, so a dropped connection resumes.
#[cfg(feature = "client")]
fn download_scene(
    wire: &mut Wire,
    name: &str,
    dir: Option<&std::path::Path>,
    progress: impl FnMut(usize),
) -> io::Result<Vec<u8>> {
    use std::io::Write;
    let part = dir.map(|d| d.join(format!("{name}.part")));
    let mut sources: Vec<_> = part.iter().cloned().collect();
    if let Some(entries) = dir.and_then(|d| std::fs::read_dir(d).ok()) {
        for entry in entries.flatten() {
            if let Some(old) = entry.file_name().to_str()
                && old != name
                && map_art::scene_name(old)
            {
                sources.push(entry.path());
            }
        }
    }
    let mut store = scene_delta::Store::default();
    let mut offered = vec![];
    for path in sources {
        if std::fs::symlink_metadata(&path)
            .is_ok_and(|m| m.is_file() && m.len() <= map_art::SCENE_LIMIT as u64)
            && let Ok(bytes) = std::fs::read(&path)
        {
            store.add(bytes, &mut offered);
        }
    }
    wire.send(&Request::Scene(offered))?;
    let start = Instant::now();
    let plan = loop {
        if start.elapsed() > SCENE_DEADLINE {
            return Err(io::Error::other("map transfer timed out"));
        }
        wire.flush()?;
        match wire.receive::<Plan>(scene_delta::MAX_PLAN_BYTES)? {
            Some(plan) => break plan,
            None => std::thread::sleep(Duration::from_millis(2)),
        }
    };
    let reused = store.reused(&plan);
    let mut assembly = scene_delta::Assembly::new(plan, &store, map_art::SCENE_LIMIT)?;
    // The old partial file is already in `store`; rewrite it as the new
    // scene grows. Without a writable cache the transfer still completes.
    let mut file = part.as_ref().and_then(|p| std::fs::File::create(p).ok());
    let mut written = 0;
    let mut keep = |out: &[u8]| {
        if let Some(f) = &mut file
            && f.write_all(&out[written..]).is_err()
        {
            file = None;
        }
        written = out.len();
    };
    assembly.push(&store, &[])?;
    keep(&assembly.out);
    let missing = assembly.missing();
    if missing > 0 {
        receive(wire, missing, true, SCENE_DEADLINE, progress, |data| {
            assembly.push(&store, data)?;
            keep(&assembly.out);
            Ok(())
        })?;
    }
    if !assembly.done() {
        return Err(io::Error::other("incomplete scene transfer"));
    }
    println!(
        "Scene: reused {reused} of {} bytes, downloaded {missing}",
        assembly.out.len()
    );
    Ok(assembly.out)
}

#[cfg(feature = "client")]
pub(super) fn prepare(
    wire: &mut Wire,
    level: crate::sim::Level,
    revision: [u8; 32],
    report: impl FnMut(Progress),
) -> io::Result<crate::sim::maps::MapFile> {
    use super::map_cache;
    let mut r = Reporter {
        report,
        now: Progress::default(),
    };
    r.stage(Stage::Checking);
    let local = map_cache::find(level, revision)?;
    let downloaded = local.is_none();
    let mut file = match local {
        Some(file) => file,
        None => {
            println!("Downloading {level:?} map from server...");
            r.stage(Stage::Downloading);
            download(wire, Request::Download, MAX_BYTES, |n| r.percent(n / 2))
                .and_then(|bytes| {
                    r.stage(Stage::Verifying);
                    map_cache::accept(level, revision, &bytes)
                })
                .map_err(|e|io::Error::other(format!("{level:?} map revision mismatch. Download failed ({e}). Retry or reinstall the matching preview.")))?
        }
    };
    let dir = map_cache::cache_dir().map(|p| p.join("art"));
    let mut missing = Vec::new();
    let scene_name = file.visual_scene.clone();
    let scene = scene_name.as_deref();
    if scene.is_some_and(|name| !map_art::scene_name(name)) {
        return Err(io::Error::other(
            "Server scene needs a verified map package",
        ));
    }
    let end = if scene.is_some() { 60 } else { 100 };
    for (i, &(name, _, _)) in map_art::FILES.iter().enumerate() {
        if !map_art::required(&file, level, i)
            || map_art::installed(name)
            || map_art::read(std::path::Path::new("assets"), i).is_some()
        {
            continue;
        }
        if let Some(bytes) = dir.as_deref().and_then(|d| map_art::read(d, i)) {
            map_art::install(i, bytes);
        } else {
            missing.push(i);
        }
    }
    let total: usize = missing.iter().map(|&i| map_art::FILES[i].1).sum();
    let mut done = 0;
    let base = if downloaded { 50 } else { 0 };
    for i in missing {
        let (name, size, _) = map_art::FILES[i];
        println!("Downloading {name} ({size} bytes)");
        r.stage(Stage::Downloading);
        let bytes = download(wire, Request::Asset(i as u8), size, |n| {
            r.percent(base + ((end - base) * (done + size * n / 100)) / total)
        })
        .map_err(|e| {
            io::Error::other(format!(
                "Cannot download {name}: {e}. Update the game assets or use a compatible server."
            ))
        })?;
        r.stage(Stage::Verifying);
        if !map_art::valid(i, &bytes) {
            return Err(io::Error::other(format!("Invalid asset digest for {name}")));
        }
        if let Some(dir) = &dir {
            let _ = std::fs::create_dir_all(dir)
                .and_then(|_| map_cache::write_atomic(&dir.join(name), &bytes));
        }
        map_art::install(i, bytes);
        done += size;
    }
    if let Some(name) = scene {
        if !map_art::installed(name) {
            let cache = dir
                .as_ref()
                .map(|root| root.join(crate::sim::maps::id(level)));
            let bytes = if let Ok(bytes) = map_art::read_scene(std::path::Path::new("assets"), name)
            {
                bytes
            } else if let Some(bytes) = cache
                .as_ref()
                .and_then(|d| map_art::read_scene(d, name).ok())
            {
                bytes
            } else {
                println!("Downloading map scene for verification");
                r.stage(Stage::Downloading);
                let bytes = download_scene(wire, name, cache.as_deref(), |n| {
                    r.percent(end + (100 - end) * n / 100)
                })?;
                r.stage(Stage::Verifying);
                if !map_art::valid_scene(name, &bytes) {
                    if let Some(dir) = &cache {
                        let _ = std::fs::remove_file(dir.join(format!("{name}.part")));
                    }
                    return Err(io::Error::other(
                        "Invalid scene digest or external GLB resources",
                    ));
                }
                if let Some(dir) = cache
                    && std::fs::create_dir_all(&dir)
                        .and_then(|_| map_cache::write_atomic(&dir.join(name), &bytes))
                        .is_ok()
                    && let Ok(entries) = std::fs::read_dir(&dir)
                {
                    for entry in entries.flatten() {
                        // Older scenes, and every partial download, this one's included.
                        if let Some(old) = entry.file_name().to_str()
                            && old != name
                            && map_art::scene_name(old.strip_suffix(".part").unwrap_or(old))
                        {
                            let _ = std::fs::remove_file(entry.path());
                        }
                    }
                }
                bytes
            };
            map_art::install_scene(name, bytes);
        }
        // Older packages get their collision materials from the scene, as
        // the server does when it loads the package (#228).
        map_art::with_scene(name, |glb| {
            crate::sim::map_repair::repair_legacy_collision(&mut file, glb)
        });
        wire.send(&Request::SceneReady(revision))?;
    } else {
        wire.send(&Request::Ready(revision))?;
    }
    if downloaded || total > 0 || scene.is_some() {
        r.now.percent = 100;
    }
    r.stage(Stage::Loading);
    Ok(file)
}

#[cfg(feature = "client")]
struct Reporter<F: FnMut(Progress)> {
    report: F,
    now: Progress,
}

#[cfg(feature = "client")]
impl<F: FnMut(Progress)> Reporter<F> {
    fn stage(&mut self, stage: Stage) {
        self.now.stage = stage;
        (self.report)(self.now);
    }
    fn percent(&mut self, percent: usize) {
        self.now.percent = percent;
        (self.report)(self.now);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::{TcpListener, TcpStream};
    fn pair() -> (Wire, Wire) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let receiver = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        (
            Wire::new(listener.accept().unwrap().0).unwrap(),
            Wire::new(receiver).unwrap(),
        )
    }

    #[test]
    fn rejects_unknown_and_repeated_asset_requests() {
        for id in [u8::MAX, 0] {
            let (server, mut client) = pair();
            let mut join = Joining::new(server, 0);
            let mut tickets = super::super::identity::Tickets::from_env();
            join.requested[0] = true;
            client.send(&Request::Asset(id)).unwrap();
            let deadline = Instant::now() + Duration::from_secs(1);
            loop {
                match join.advance(&[], [0; 32], &[], None, &mut tickets) {
                    Ok(false) if Instant::now() < deadline => {
                        std::thread::sleep(Duration::from_millis(1))
                    }
                    Err(err) => {
                        assert_eq!(err.to_string(), "invalid or duplicate asset request");
                        break;
                    }
                    result => panic!("expected asset rejection, got {result:?}"),
                }
            }
        }
    }

    #[test]
    fn only_a_matching_ready_message_admits_a_player() {
        let (server, mut client) = pair();
        let mut join = Joining::new(server, 0);
        let mut tickets = super::super::identity::Tickets::from_env();
        client.send(&Request::Ready([1; 32])).unwrap();
        let deadline = Instant::now() + Duration::from_secs(1);
        loop {
            match join.advance(&[1, 2], [0; 32], &[], None, &mut tickets) {
                Ok(false) if Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(1))
                }
                Err(err) => {
                    assert_eq!(err.to_string(), "invalid map join request");
                    break;
                }
                result => panic!("expected rejection of wrong revision, got {result:?}"),
            }
        }
    }

    /// Advances `join` until it settles on a result or a second passes.
    fn settle(
        join: &mut Joining,
        tickets: &mut super::super::identity::Tickets,
    ) -> io::Result<bool> {
        let deadline = Instant::now() + Duration::from_secs(1);
        loop {
            match join.advance(&[1, 2], [0; 32], &[], None, tickets) {
                Ok(false) if Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(1))
                }
                result => return result,
            }
        }
    }

    #[test]
    fn a_loading_player_may_fall_silent_and_spawns_only_when_it_asks() {
        use super::super::transport::Request as Game;
        let (server, mut client) = pair();
        let mut join = Joining::new(server, 0);
        let mut tickets = super::super::identity::Tickets::from_env();
        client.send(&Request::Ready([0; 32])).unwrap();
        // Confirming the map is not yet a spawn.
        assert!(!settle(&mut join, &mut tickets).unwrap());
        assert!(join.loading.is_some());
        // A main thread busy building the map sends nothing for far longer
        // than the stall limit.
        join.wire.last_read = Instant::now() - Duration::from_secs(30);
        assert!(
            !join
                .advance(&[1, 2], [0; 32], &[], None, &mut tickets)
                .unwrap()
        );
        // Input and chat before the spawn are dropped; a name is kept.
        client.send(&Game::Chat("hello".into())).unwrap();
        client.send(&Game::Identify("name:Finch".into())).unwrap();
        client.send(&Game::Spawn).unwrap();
        assert!(settle(&mut join, &mut tickets).unwrap());
        assert_eq!(join.name(), Some("Finch"));
        assert_eq!(join.wire.patience, super::super::STALL);
    }

    #[test]
    fn a_player_that_never_finishes_loading_is_let_go() {
        let (server, mut client) = pair();
        let mut join = Joining::new(server, 0);
        let mut tickets = super::super::identity::Tickets::from_env();
        client.send(&Request::Ready([0; 32])).unwrap();
        assert!(!settle(&mut join, &mut tickets).unwrap());
        join.loading = Some(Instant::now() - LOADING_DEADLINE - Duration::from_secs(1));
        let err = join
            .advance(&[1, 2], [0; 32], &[], None, &mut tickets)
            .unwrap_err();
        assert_eq!(err.to_string(), "map loading timed out");
    }

    /// Serves `scene` to one `download_scene` call, as `cache` holds it, and
    /// returns the scene the client rebuilt and the bytes the server sent.
    #[cfg(feature = "client")]
    fn serve_scene(scene: &[u8], cache: &std::path::Path) -> (Vec<u8>, usize) {
        let (server, mut client) = pair();
        let data = scene.to_vec();
        let server = std::thread::spawn(move || {
            let index = Index::new(&data);
            let scene = (data, index);
            let mut join = Joining::new(server, 0);
            let mut tickets = super::super::identity::Tickets::from_env();
            // Serve until the client hangs up.
            while join
                .advance(&[], [0; 32], &[], Some(&scene), &mut tickets)
                .is_ok()
            {
                std::thread::sleep(Duration::from_millis(1));
            }
            join.missing.map_or(0, |m| m.len())
        });
        let name = format!("fc-{:x}.glb", <sha2::Sha256 as sha2::Digest>::digest(scene));
        let rebuilt = download_scene(&mut client, &name, Some(cache), |_| {}).unwrap();
        drop(client);
        (rebuilt, server.join().unwrap())
    }

    #[cfg(feature = "client")]
    #[test]
    fn a_new_scene_revision_sends_only_changed_chunks_and_a_dropped_one_resumes() {
        use sha2::Digest as _;
        use std::fs;
        let noise = |len: usize, mut s: u64| -> Vec<u8> {
            (0..len)
                .map(|_| {
                    s ^= s << 13;
                    s ^= s >> 7;
                    s ^= s << 17;
                    s as u8
                })
                .collect()
        };
        let cache = std::env::temp_dir().join(format!("fc-delta-{}", getrandom::u64().unwrap()));
        fs::create_dir(&cache).unwrap();
        let old = noise(4 << 20, 1);
        let mut new = old.clone();
        new.splice(1_500_000..1_500_000, noise(777, 2));
        let scene = |bytes: &[u8]| format!("fc-{:x}.glb", sha2::Sha256::digest(bytes));
        // Nothing cached: the whole scene travels, and lands in the partial file.
        let (rebuilt, sent) = serve_scene(&old, &cache);
        assert_eq!((rebuilt.as_slice(), sent), (old.as_slice(), old.len()));
        assert_eq!(
            fs::read(cache.join(format!("{}.part", scene(&old)))).unwrap(),
            old
        );
        // The level's previous scene is cached: only the edited chunks travel.
        fs::remove_file(cache.join(format!("{}.part", scene(&old)))).unwrap();
        fs::write(cache.join(scene(&old)), &old).unwrap();
        let (rebuilt, sent) = serve_scene(&new, &cache);
        assert_eq!(rebuilt, new);
        assert!(
            sent < 3 * scene_delta::MAX_CHUNK,
            "sent {sent} of {}",
            new.len()
        );
        // An interrupted download: only the part never received travels.
        fs::remove_file(cache.join(scene(&old))).unwrap();
        let part = cache.join(format!("{}.part", scene(&new)));
        fs::write(&part, &new[..3_000_000]).unwrap();
        let (rebuilt, sent) = serve_scene(&new, &cache);
        assert_eq!(rebuilt, new);
        assert!(
            sent <= new.len() - 3_000_000 + scene_delta::MAX_CHUNK,
            "{sent}"
        );
        assert_eq!(fs::read(&part).unwrap(), new);
        fs::remove_dir_all(cache).unwrap();
    }

    #[cfg(feature = "client")]
    #[test]
    fn refuse_oversized_and_truncated_blocks() {
        for total in [MAX_BYTES + 1, 200] {
            let (mut server, mut client) = pair();
            server
                .send(&Chunk {
                    total: total as u32,
                    data: vec![0; 100],
                })
                .unwrap();
            assert!(
                download(&mut client, Request::Download, MAX_BYTES, |_| panic!(
                    "invalid block accepted"
                ))
                .is_err()
            );
        }
    }

    #[cfg(feature = "client")]
    #[test]
    fn join_without_installed_maps_then_reuse_verified_download() {
        use crate::sim::Level;
        use std::{fs, process::Command};
        // Isolate both the cwd and cache from the developer's installed maps.
        if std::env::var_os("FC_MAP_TEST_CHILD").is_some() {
            // Prime the immutable server snapshot before removing the isolated
            // copy. The client must use the wire, never the server's cache.
            let level = Level::Embassy;
            let file = crate::sim::maps::path(level);
            fs::create_dir("assets").unwrap();
            // The cache file has the expected length but the wrong digest.
            fs::create_dir_all("cache/art").unwrap();
            fs::write(
                "cache/art/sky.jpg",
                vec![0; include_bytes!("../assets/sky.jpg").len()],
            )
            .unwrap();
            fs::create_dir("assets/maps").unwrap();
            fs::write(&file, include_bytes!("../assets/maps/embassy.map.json")).unwrap();
            level.revision().unwrap();
            fs::remove_file(&file).unwrap();
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let address = listener.local_addr().unwrap().to_string();
            let art = map_art::preload(
                &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets"),
            );
            for (i, &(name, _, _)) in map_art::FILES.iter().enumerate() {
                if name != "sky.jpg" && name != "grass.glb" {
                    fs::write(
                        std::path::Path::new("assets").join(name),
                        art[i].as_ref().unwrap(),
                    )
                    .unwrap();
                }
            }
            std::thread::spawn(move || {
                crate::net::serve_with_art(
                    listener,
                    level,
                    &[],
                    crate::net::GameMode::Deathmatch,
                    art,
                    &[],
                )
                .unwrap()
            });
            let original = include_bytes!("../assets/maps/embassy.map.json");
            let mut stale = original.to_vec();
            stale.push(b' ');
            for (i, expected) in [true, false, true, false].into_iter().enumerate() {
                if i == 2 {
                    fs::write(&file, &stale).unwrap();
                }
                if i == 3 {
                    assert_eq!(fs::read(&file).unwrap(), stale);
                    fs::write(&file, original).unwrap();
                    fs::remove_dir_all("cache").unwrap();
                }
                let mut seen = Vec::<Progress>::new();
                let mut client =
                    crate::net::Client::join(&address, 0, None, |p| seen.push(p)).unwrap();
                let last = *seen.last().unwrap();
                assert_eq!(last.percent, if expected { 100 } else { 0 });
                // #183: each join reports its stages in order, and a
                // download's share only grows.
                let stages: Vec<Stage> = seen.iter().map(|p| p.stage).collect();
                assert_eq!(stages[..2], [Stage::Connecting, Stage::Checking]);
                assert_eq!(last.stage, Stage::Loading);
                assert_eq!(stages.contains(&Stage::Downloading), expected, "{stages:?}");
                assert_eq!(stages.contains(&Stage::Verifying), expected);
                assert!(
                    seen.windows(2).all(|w| w[1].percent >= w[0].percent),
                    "{seen:?}"
                );
                let (mut map, mut player) = client.world();
                assert_eq!(map.3, Level::Embassy);
                assert!(!map.0.is_empty());
                assert_eq!(
                    map.5.decorations,
                    crate::sim::maps::fixture(Level::Embassy).decorations
                );
                assert_eq!(
                    map.5.lights,
                    crate::sim::maps::fixture(Level::Embassy).lights
                );
                for _ in 0..128 {
                    client
                        .update(Default::default(), &mut player, &mut map)
                        .unwrap();
                    if client.udp() && client.id != 0 {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(16));
                }
                assert!(client.udp() && client.id != 0);
                if i == 1 {
                    assert!(!file.exists());
                    assert!(map_art::installed("grass.glb"));
                    assert_eq!(map_art::path("sky.jpg"), "mapart://sky.jpg");
                    assert_eq!(
                        fs::read("cache/art/sky.jpg").unwrap(),
                        include_bytes!("../assets/sky.jpg").as_slice()
                    );
                    let path = fs::read_dir("cache")
                        .unwrap()
                        .find(|f| f.as_ref().unwrap().path().is_file())
                        .unwrap()
                        .unwrap()
                        .path();
                    fs::write(path, b"interrupted").unwrap();
                }
            }
            assert_eq!(fs::read(&file).unwrap(), original.as_slice());
            return;
        }
        let tmp = std::env::temp_dir().join(format!("fc-join-{}", getrandom::u64().unwrap()));
        fs::create_dir(&tmp).unwrap();
        let status = Command::new(std::env::current_exe().unwrap())
            .current_dir(&tmp)
            .env("FC_MAP_TEST_CHILD", "1")
            .env("FIRST_CONTACT_MAP_CACHE", "cache")
            .args([
                "join_without_installed_maps_then_reuse_verified_download",
                "--nocapture",
            ])
            .status();
        fs::remove_dir_all(tmp).unwrap();
        assert!(status.unwrap().success());
    }
}
