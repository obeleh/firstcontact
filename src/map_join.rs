//! TCP-only pre-game phase. Keep downloads out of the roster and simulation.
use super::Wire;
use crate::map_art;
use serde::{Deserialize, Serialize};
use std::{
    io,
    time::{Duration, Instant},
};

pub(super) const MAX_BYTES: usize = 8 * 1024 * 1024;
const BLOCK: usize = 24 * 1024;
const DEADLINE: Duration = Duration::from_secs(30);

#[derive(Serialize, Deserialize)]
enum Request {
    Download,
    Ready([u8; 32]),
    Asset(u8),
    SceneReady([u8; 32]),
}

#[derive(Serialize, Deserialize)]
struct Chunk {
    total: u32,
    data: Vec<u8>,
}

pub(super) struct Joining {
    pub wire: Wire,
    pub slot: usize,
    started: Instant,
    offset: Option<usize>,
    asset: Option<usize>,
    requested: [bool; map_art::SCENE_ID + 1],
}
impl Joining {
    pub fn new(wire: Wire, slot: usize) -> Self {
        Self {
            wire,
            slot,
            started: Instant::now(),
            offset: None,
            asset: None,
            requested: [false; map_art::SCENE_ID + 1],
        }
    }

    // Up to two bounded chunks per tick, with backpressure for slow receivers.
    pub fn advance(
        &mut self,
        bytes: &[u8],
        revision: [u8; 32],
        art: &[Option<Vec<u8>>],
    ) -> io::Result<bool> {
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
        let payload = match self.asset {
            Some(i) => art
                .get(i)
                .and_then(Option::as_deref)
                .ok_or_else(|| io::Error::other("missing server asset"))?,
            None => bytes,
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
        match self.wire.receive::<Request>(64)? {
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
            Some(Request::Ready(hash))
                if hash == revision && art.get(map_art::SCENE_ID).is_none_or(Option::is_none) =>
            {
                Ok(true)
            }
            Some(Request::SceneReady(hash))
                if hash == revision && art.get(map_art::SCENE_ID).is_some_and(Option::is_some) =>
            {
                Ok(true)
            }
            _ => Err(io::Error::other("invalid map join request")),
        }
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
    mut progress: impl FnMut(usize),
) -> io::Result<Vec<u8>> {
    wire.send(&request)?;
    let scene = matches!(request, Request::Asset(id) if id as usize == map_art::SCENE_ID);
    let start = Instant::now();
    let mut bytes = Vec::new();
    let mut expected = None;
    loop {
        if start.elapsed()
            > (if scene {
                Duration::from_secs(120)
            } else {
                DEADLINE
            })
        {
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
            || (!scene && matches!(request, Request::Asset(_)) && total != limit)
            || *expected.get_or_insert(total) != total
            || chunk.data.len() != (total - bytes.len()).min(BLOCK)
        {
            return Err(io::Error::other("invalid map transfer length"));
        }
        bytes.extend(chunk.data);
        progress(100 * bytes.len() / total);
        if bytes.len() == total {
            return Ok(bytes);
        }
    }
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
    let file = match local {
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
    let scene = file.visual_scene.as_deref();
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
            let bytes = if let Some(bytes) = cache
                .as_ref()
                .and_then(|d| map_art::read_scene(d, name).ok())
            {
                bytes
            } else {
                println!("Downloading map scene for verification");
                r.stage(Stage::Downloading);
                let bytes = download(
                    wire,
                    Request::Asset(map_art::SCENE_ID as u8),
                    map_art::SCENE_LIMIT,
                    |n| r.percent(end + (100 - end) * n / 100),
                )?;
                r.stage(Stage::Verifying);
                if !map_art::valid_scene(name, &bytes) {
                    return Err(io::Error::other(
                        "Invalid scene digest or external GLB resources",
                    ));
                }
                if let Some(dir) = cache {
                    if std::fs::create_dir_all(&dir)
                        .and_then(|_| map_cache::write_atomic(&dir.join(name), &bytes))
                        .is_ok()
                        && let Ok(entries) = std::fs::read_dir(&dir)
                    {
                        for entry in entries.flatten() {
                            if let Some(old) = entry.file_name().to_str()
                                && old != name
                                && map_art::scene_name(old)
                            {
                                let _ = std::fs::remove_file(entry.path());
                            }
                        }
                    }
                }
                bytes
            };
            map_art::install_scene(name, bytes);
        }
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
            join.requested[0] = true;
            client.send(&Request::Asset(id)).unwrap();
            let deadline = Instant::now() + Duration::from_secs(1);
            loop {
                match join.advance(&[], [0; 32], &[]) {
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
        client.send(&Request::Ready([1; 32])).unwrap();
        let deadline = Instant::now() + Duration::from_secs(1);
        loop {
            match join.advance(&[1, 2], [0; 32], &[]) {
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
            let art =
                map_art::preload(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets"));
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
                crate::net::serve_with_art(listener, level, &[], crate::net::GameMode::Deathmatch, art).unwrap()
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
                let mut client = crate::net::Client::join(&address, 0, |p| seen.push(p)).unwrap();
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
