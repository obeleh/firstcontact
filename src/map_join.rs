//! TCP-only pre-game phase. Keep downloads out of the roster and simulation.
use super::Wire;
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
}
impl Joining {
    pub fn new(wire: Wire, slot: usize) -> Self {
        Self {
            wire,
            slot,
            started: Instant::now(),
            offset: None,
        }
    }

    // One bounded chunk per tick, with backpressure for slow receivers.
    pub fn advance(&mut self, bytes: &[u8], revision: [u8; 32]) -> io::Result<bool> {
        if self.started.elapsed() > DEADLINE {
            return Err(io::Error::other("map join timed out"));
        }
        self.wire.flush()?;
        if !self.wire.output.is_empty() {
            return Ok(false);
        }
        if let Some(offset) = self.offset
            && offset < bytes.len()
        {
            let end = (offset + BLOCK).min(bytes.len());
            self.wire.send(&Chunk {
                total: bytes.len() as u32,
                data: bytes[offset..end].to_vec(),
            })?;
            self.offset = Some(end);
            return Ok(false);
        }
        match self.wire.receive::<Request>(64)? {
            None => Ok(false),
            Some(Request::Download) if self.offset.is_none() => {
                self.offset = Some(0);
                println!("sending map ({} bytes) to slot {}", bytes.len(), self.slot);
                Ok(false)
            }
            Some(Request::Ready(hash)) if hash == revision => Ok(true),
            _ => Err(io::Error::other("invalid map join request")),
        }
    }
}

#[cfg(feature = "client")]
fn download(wire: &mut Wire, mut progress: impl FnMut(usize)) -> io::Result<Vec<u8>> {
    wire.send(&Request::Download)?;
    let start = Instant::now();
    let mut bytes = Vec::new();
    let mut expected = None;
    loop {
        if start.elapsed() > DEADLINE {
            return Err(io::Error::other("map transfer timed out"));
        }
        wire.flush()?;
        let Some(chunk) = wire.receive::<Chunk>(BLOCK + 32)? else {
            std::thread::sleep(Duration::from_millis(2));
            continue;
        };
        let total = chunk.total as usize;
        if total == 0
            || total > MAX_BYTES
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
    progress: impl FnMut(usize),
) -> io::Result<crate::sim::maps::MapFile> {
    use super::map_cache;
    let file = match map_cache::find(level, revision)? {
        Some(file) => file,
        None => {
            println!("Downloading {level:?} map from server...");
            download(wire,progress).and_then(|bytes|map_cache::accept(level,revision,&bytes))
                .map_err(|e|io::Error::other(format!("{level:?} map revision mismatch. Download failed ({e}). Retry or reinstall the matching preview.")))?
        }
    };
    wire.send(&Request::Ready(revision))?;
    Ok(file)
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
    fn only_a_matching_ready_message_admits_a_player() {
        let (server, mut client) = pair();
        let mut join = Joining::new(server, 0);
        client.send(&Request::Ready([1; 32])).unwrap();
        let deadline = Instant::now() + Duration::from_secs(1);
        loop {
            match join.advance(&[1, 2], [0; 32]) {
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
            assert!(download(&mut client, |_| panic!("invalid block accepted")).is_err());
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
            fs::create_dir("assets/maps").unwrap();
            fs::write(&file, include_bytes!("../assets/maps/embassy.map.json")).unwrap();
            level.revision().unwrap();
            fs::remove_file(&file).unwrap();
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let address = listener.local_addr().unwrap().to_string();
            std::thread::spawn(move || crate::net::serve(listener, level, &[]).unwrap());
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
                let mut progress = 0;
                let mut client = crate::net::Client::join(&address, 0, |p| progress = p).unwrap();
                assert_eq!(progress, if expected { 100 } else { 0 });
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
                    let path = fs::read_dir("cache")
                        .unwrap()
                        .next()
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
