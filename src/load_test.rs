//! Multiplayer load generator (#159). Joins N independent networked clients
//! to a server, optionally through a relay that adds latency, jitter and UDP
//! loss, and makes each one move, fire bursts, reload, die and respawn.
//! `scripts/load_test.py` pairs it with a server and reads the server's
//! metrics file. Run `first-contact --load-test --help` for the options.

use crate::net::{Client, Input};
use crate::sim::{Player, Range};
use bevy::math::Vec2;
use std::collections::BinaryHeap;
use std::io::{self, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

const DT: Duration = Duration::from_nanos(1_000_000_000 / 64);
/// A loop iteration this far behind schedule counts as the generator falling behind.
const BEHIND: Duration = Duration::from_millis(5);
/// A correction larger than this counts as a visible snap.
const SNAP_M: f32 = 0.05;
/// A jump larger than this is the server placing the player (join, match
/// start), not a prediction error.
const PLACED_M: f32 = 2.;

const USAGE: &str = "usage: first-contact --load-test <host:port> [--clients N] [--seconds S] \
[--latency MS] [--jitter MS] [--loss PERCENT] [--seed N]";

/// Network conditions the relay applies, one way each, in both directions.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Impairment {
    /// Added round-trip time; each direction gets half.
    pub latency_ms: u64,
    /// Extra random delay per UDP datagram, up to this much, one way.
    pub jitter_ms: u64,
    /// Chance in [0, 1] that a UDP datagram is dropped, per direction.
    pub loss: f32,
}

impl Impairment {
    pub fn is_clean(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Clone, Debug)]
pub struct Options {
    pub address: String,
    pub clients: usize,
    pub seconds: f32,
    pub impairment: Impairment,
    pub seed: u64,
}

/// What one generated player saw.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ClientReport {
    pub updates: u64,
    /// Loop iterations that started more than `BEHIND` late.
    pub behind: u64,
    pub max_behind_ms: f32,
    /// Movement corrections larger than `SNAP_M` while alive.
    pub snaps: u64,
    /// Jumps larger than `PLACED_M`: the server moved the player.
    pub placements: u64,
    pub max_correction_m: f32,
    pub fire_ticks: u64,
    pub deaths: u64,
    pub respawns: u64,
    /// Snapshots rebuilt from deltas, and deltas dropped (baseline gone or check failed).
    pub deltas: u64,
    pub delta_misses: u64,
    pub error: Option<String>,
}

/// A small deterministic generator so runs repeat with the same seed.
#[derive(Clone, Copy)]
pub struct Rng(u64);
impl Rng {
    pub fn new(seed: u64) -> Self {
        Self(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }
    pub fn next_u64(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    /// Uniform in [0, 1).
    pub fn unit(&mut self) -> f32 {
        (self.next_u64() >> 40) as f32 / (1u64 << 24) as f32
    }
}

/// The input a generated player sends on `tick`: strafing patterns that
/// change every two seconds, aim at the nearest live player, a 6-tick burst
/// every 48 ticks, a reload every 7 seconds and a respawn when down.
pub fn behave(
    index: usize,
    tick: u64,
    rng: &mut Rng,
    me: &Player,
    others: &[(bevy::math::Vec3, bool)],
) -> Input {
    let phase = tick + index as u64 * 7;
    if tick.is_multiple_of(128) {
        // Re-roll the strafing direction every two seconds.
        rng.next_u64();
    }
    let angle = (rng.0 >> 40) as f32 / (1u64 << 24) as f32 * std::f32::consts::TAU;
    let nearest = others
        .iter()
        .filter(|(_, alive)| *alive)
        .map(|(feet, _)| *feet - me.feet)
        .filter(|to| to.length_squared() > 0.01)
        .min_by(|a, b| a.length_squared().total_cmp(&b.length_squared()));
    let yaw = match nearest {
        Some(to) => (-to.x).atan2(-to.z),
        None => tick as f32 * 0.02 + index as f32,
    };
    Input {
        respawn: me.health.hp == 0,
        movement: Vec2::from_angle(angle),
        yaw,
        jog: phase % 256 < 128,
        fire: phase % 48 < 6,
        reload: phase % 448 == 300,
        ..Default::default()
    }
}

fn player(index: usize, address: &str, opts: &Options, stop: &AtomicBool) -> ClientReport {
    let mut report = ClientReport::default();
    let mut client = match Client::with_latency(address, 0) {
        Ok(client) => client,
        Err(e) => {
            report.error = Some(format!("join: {e}"));
            return report;
        }
    };
    let (mut map, mut me): (Range, Player) = client.world();
    let mut rng = Rng::new(opts.seed ^ (index as u64 + 1));
    let start = Instant::now();
    let mut next = start;
    let mut tick = 0u64;
    let mut was_alive = true;
    while !stop.load(Ordering::Relaxed) && start.elapsed().as_secs_f32() < opts.seconds {
        let now = Instant::now();
        if now > next + BEHIND {
            report.behind += 1;
            report.max_behind_ms = report.max_behind_ms.max((now - next).as_secs_f32() * 1000.);
        }
        let others: Vec<_> = client.others.iter().map(|p| (p.feet, p.alive())).collect();
        let input = behave(index, tick, &mut rng, &me, &others);
        report.fire_ticks += u64::from(input.fire);
        // Every 15 s, offset per player, choose a death so respawns happen even when nobody hits.
        if tick > 0 && (tick + index as u64 * 61).is_multiple_of(64 * 15) && me.health.hp > 0 {
            client.say("/kill".into());
        }
        if let Err(e) = client.update(input, &mut me, &mut map) {
            report.error = Some(format!("update: {e}"));
            break;
        }
        report.updates += 1;
        let alive = me.health.hp > 0;
        // Deaths and respawns move the player on purpose; only count prediction errors.
        if was_alive && alive {
            if client.correction > PLACED_M {
                report.placements += 1;
            } else {
                report.snaps += u64::from(client.correction > SNAP_M);
                report.max_correction_m = report.max_correction_m.max(client.correction);
            }
        }
        if was_alive && !alive {
            report.deaths += 1;
        } else if !was_alive && alive {
            report.respawns += 1;
        }
        was_alive = alive;
        tick += 1;
        next += DT;
        if next < Instant::now() - Duration::from_millis(250) {
            // Far behind: resynchronise rather than burst to catch up.
            next = Instant::now();
        }
        std::thread::sleep(next.saturating_duration_since(Instant::now()));
    }
    (report.deltas, report.delta_misses) = client.snapshot_deltas();
    report
}

/// Run the generator and return one report per client.
pub fn run(opts: &Options) -> io::Result<Vec<ClientReport>> {
    let server: SocketAddr = opts
        .address
        .parse()
        .map_err(|e| io::Error::other(format!("address {}: {e}", opts.address)))?;
    let address = if opts.impairment.is_clean() {
        server.to_string()
    } else {
        relay(server, opts.impairment, opts.seed)?.to_string()
    };
    let stop = Arc::new(AtomicBool::new(false));
    let handles: Vec<_> = (0..opts.clients)
        .map(|index| {
            // Stagger joins so map transfers do not all start in one tick.
            std::thread::sleep(Duration::from_millis(50));
            let (address, opts, stop) = (address.clone(), opts.clone(), stop.clone());
            std::thread::Builder::new()
                .name(format!("load-{index}"))
                .spawn(move || player(index, &address, &opts, &stop))
        })
        .collect::<io::Result<_>>()?;
    let reports = handles
        .into_iter()
        .map(|h| {
            h.join().unwrap_or_else(|_| ClientReport {
                error: Some("client thread panicked".into()),
                ..Default::default()
            })
        })
        .collect();
    stop.store(true, Ordering::Relaxed);
    Ok(reports)
}

/// One JSON object summarising a run, for `scripts/load_test.py`.
pub fn summary(opts: &Options, reports: &[ClientReport], seconds: f32) -> String {
    let sum = |f: fn(&ClientReport) -> u64| reports.iter().map(f).sum::<u64>();
    let max = |f: fn(&ClientReport) -> f32| reports.iter().map(f).fold(0., f32::max);
    let errors: Vec<_> = reports.iter().filter_map(|r| r.error.clone()).collect();
    serde_json::json!({
        "clients": opts.clients,
        "seconds": seconds,
        "latency_ms": opts.impairment.latency_ms,
        "jitter_ms": opts.impairment.jitter_ms,
        "loss": opts.impairment.loss,
        "updates": sum(|r| r.updates),
        "behind": sum(|r| r.behind),
        "max_behind_ms": max(|r| r.max_behind_ms),
        "snaps": sum(|r| r.snaps),
        "placements": sum(|r| r.placements),
        "max_correction_m": max(|r| r.max_correction_m),
        "fire_ticks": sum(|r| r.fire_ticks),
        "deaths": sum(|r| r.deaths),
        "respawns": sum(|r| r.respawns),
        "deltas": sum(|r| r.deltas),
        "delta_misses": sum(|r| r.delta_misses),
        "relayed_udp": RELAYED.load(Ordering::Relaxed),
        "dropped_udp": DROPPED.load(Ordering::Relaxed),
        "errors": errors,
    })
    .to_string()
}

pub fn parse(args: &[String]) -> Result<Options, String> {
    let mut opts = Options {
        address: String::new(),
        clients: 20,
        seconds: 30.,
        impairment: Impairment::default(),
        seed: 1,
    };
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        let mut value = |name: &str| {
            it.next()
                .ok_or_else(|| format!("{name} needs a value\n{USAGE}"))
                .cloned()
        };
        let bad = |name: &str| format!("invalid {name}\n{USAGE}");
        match arg.as_str() {
            "--clients" => {
                opts.clients = value("--clients")?
                    .parse()
                    .ok()
                    .filter(|n| (1..=crate::net::MAX_PLAYERS).contains(n))
                    .ok_or_else(|| bad("--clients (1-20)"))?
            }
            "--seconds" => {
                opts.seconds = value("--seconds")?
                    .parse()
                    .ok()
                    .filter(|s: &f32| s.is_finite() && *s > 0.)
                    .ok_or_else(|| bad("--seconds"))?
            }
            "--latency" => {
                opts.impairment.latency_ms =
                    value("--latency")?.parse().map_err(|_| bad("--latency"))?
            }
            "--jitter" => {
                opts.impairment.jitter_ms =
                    value("--jitter")?.parse().map_err(|_| bad("--jitter"))?
            }
            "--loss" => {
                opts.impairment.loss = value("--loss")?
                    .parse::<f32>()
                    .ok()
                    .filter(|p| (0. ..=100.).contains(p))
                    .ok_or_else(|| bad("--loss (0-100)"))?
                    / 100.
            }
            "--seed" => opts.seed = value("--seed")?.parse().map_err(|_| bad("--seed"))?,
            "--help" | "-h" => return Err(USAGE.into()),
            a if opts.address.is_empty() && !a.starts_with('-') => opts.address = a.to_owned(),
            a => return Err(format!("unknown argument {a}\n{USAGE}")),
        }
    }
    if opts.address.is_empty() {
        return Err(USAGE.into());
    }
    Ok(opts)
}

/// `first-contact --load-test ...`: prints progress to stderr and one JSON
/// summary line to stdout.
pub fn main(args: &[String]) -> io::Result<()> {
    let opts = parse(args).map_err(io::Error::other)?;
    eprintln!(
        "load test: {} clients for {} s against {} ({:?})",
        opts.clients, opts.seconds, opts.address, opts.impairment
    );
    let start = Instant::now();
    let reports = run(&opts)?;
    println!(
        "{}",
        summary(&opts, &reports, start.elapsed().as_secs_f32())
    );
    Ok(())
}

// --- Impairment relay ---------------------------------------------------

/// A datagram or TCP chunk waiting for its delivery time.
struct Due {
    at: Instant,
    order: u64,
    send: Box<dyn FnOnce() + Send>,
}
impl PartialEq for Due {
    fn eq(&self, other: &Self) -> bool {
        (self.at, self.order) == (other.at, other.order)
    }
}
impl Eq for Due {}
impl PartialOrd for Due {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for Due {
    // BinaryHeap is a max-heap; the earliest delivery must come out first.
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        (other.at, other.order).cmp(&(self.at, self.order))
    }
}

/// Runs scheduled sends at their delivery times.
fn scheduler() -> mpsc::Sender<(Instant, Box<dyn FnOnce() + Send>)> {
    let (tx, rx) = mpsc::channel::<(Instant, Box<dyn FnOnce() + Send>)>();
    std::thread::spawn(move || {
        let mut heap = BinaryHeap::new();
        let mut order = 0;
        loop {
            let wait = heap
                .peek()
                .map(|d: &Due| d.at.saturating_duration_since(Instant::now()))
                .unwrap_or(Duration::from_secs(1));
            match rx.recv_timeout(wait) {
                Ok((at, send)) => {
                    order += 1;
                    heap.push(Due { at, order, send });
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) if heap.is_empty() => return,
                Err(mpsc::RecvTimeoutError::Disconnected) => {}
            }
            while heap.peek().is_some_and(|d| d.at <= Instant::now()) {
                (heap.pop().unwrap().send)();
            }
        }
    });
    tx
}

/// UDP datagrams the relay delivered to clients and dropped, both ways.
static RELAYED: AtomicU64 = AtomicU64::new(0);
static DROPPED: AtomicU64 = AtomicU64::new(0);

/// Decides each UDP datagram's fate: dropped (`None`) or delayed.
#[derive(Clone)]
pub struct Shaper {
    imp: Impairment,
    rng: Rng,
}
impl Shaper {
    pub fn new(imp: Impairment, seed: u64) -> Self {
        Self {
            imp,
            rng: Rng::new(seed),
        }
    }
    pub fn datagram(&mut self) -> Option<Duration> {
        if self.rng.unit() < self.imp.loss {
            DROPPED.fetch_add(1, Ordering::Relaxed);
            return None;
        }
        let jitter = (self.rng.unit() * self.imp.jitter_ms as f32) as u64;
        Some(Duration::from_millis(self.imp.latency_ms / 2 + jitter))
    }
}

/// Start a relay in front of `server` and return its address. TCP streams
/// get half the latency each way, in order. UDP datagrams also get jitter
/// (so they may reorder) and loss.
pub fn relay(server: SocketAddr, imp: Impairment, seed: u64) -> io::Result<SocketAddr> {
    // The client sends UDP to the address it joined over TCP, so both share a port.
    let (listener, udp) = (0..32)
        .find_map(|_| {
            let listener = TcpListener::bind("127.0.0.1:0").ok()?;
            let udp = UdpSocket::bind(listener.local_addr().ok()?).ok()?;
            Some((listener, udp))
        })
        .ok_or_else(|| io::Error::other("no free relay port"))?;
    let addr = listener.local_addr()?;
    let schedule = scheduler();
    let one_way = Duration::from_millis(imp.latency_ms / 2);
    {
        let schedule = schedule.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let Ok(upstream) = TcpStream::connect(server) else {
                    continue;
                };
                let _ = (stream.set_nodelay(true), upstream.set_nodelay(true));
                for (from, to) in [
                    (stream.try_clone(), upstream.try_clone()),
                    (upstream.try_clone(), stream.try_clone()),
                ] {
                    let (Ok(from), Ok(to)) = (from, to) else {
                        continue;
                    };
                    pump(from, to, one_way, schedule.clone());
                }
            }
        });
    }
    let udp = Arc::new(udp);
    std::thread::spawn(move || {
        let mut shaper = Shaper::new(imp, seed);
        let mut upstreams = std::collections::HashMap::<SocketAddr, Arc<UdpSocket>>::new();
        let mut buf = [0u8; 2048];
        while let Ok((n, client)) = udp.recv_from(&mut buf) {
            let up = match upstreams.get(&client) {
                Some(up) => up.clone(),
                None => {
                    let Ok(up) = UdpSocket::bind("127.0.0.1:0") else {
                        continue;
                    };
                    if up.connect(server).is_err() {
                        continue;
                    }
                    let up = Arc::new(up);
                    // Server to client.
                    let (back, down, schedule) = (udp.clone(), up.clone(), schedule.clone());
                    let mut shaper = Shaper::new(imp, seed ^ 0xD0_0D);
                    std::thread::spawn(move || {
                        let mut buf = [0u8; 2048];
                        while let Ok(n) = down.recv(&mut buf) {
                            if let Some(delay) = shaper.datagram() {
                                let (back, data) = (back.clone(), buf[..n].to_vec());
                                let send = Box::new(move || {
                                    if back.send_to(&data, client).is_ok() {
                                        RELAYED.fetch_add(1, Ordering::Relaxed);
                                    }
                                });
                                if schedule.send((Instant::now() + delay, send)).is_err() {
                                    return;
                                }
                            }
                        }
                    });
                    upstreams.insert(client, up.clone());
                    up
                }
            };
            // Client to server.
            if let Some(delay) = shaper.datagram() {
                let data = buf[..n].to_vec();
                let send = Box::new(move || {
                    let _ = up.send(&data);
                });
                let _ = schedule.send((Instant::now() + delay, send));
            }
        }
    });
    Ok(addr)
}

/// Copy a TCP stream with a fixed delay, preserving order.
fn pump(
    mut from: TcpStream,
    to: TcpStream,
    delay: Duration,
    schedule: mpsc::Sender<(Instant, Box<dyn FnOnce() + Send>)>,
) {
    let to = Arc::new(std::sync::Mutex::new(to));
    std::thread::spawn(move || {
        let mut buf = [0u8; 16384];
        loop {
            let n = match from.read(&mut buf) {
                Ok(0) | Err(_) => {
                    let to = to.clone();
                    let close = Box::new(move || {
                        let _ = to.lock().unwrap().shutdown(std::net::Shutdown::Write);
                    });
                    let _ = schedule.send((Instant::now() + delay, close));
                    return;
                }
                Ok(n) => n,
            };
            let (to, data) = (to.clone(), buf[..n].to_vec());
            let send = Box::new(move || {
                let _ = to.lock().unwrap().write_all(&data);
            });
            // Equal delays and the scheduler's arrival order keep the stream in order.
            if schedule.send((Instant::now() + delay, send)).is_err() {
                return;
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shaper_drops_and_delays_within_its_bounds_and_repeats_by_seed() {
        let imp = Impairment {
            latency_ms: 60,
            jitter_ms: 20,
            loss: 0.05,
        };
        let fates: Vec<_> = {
            let mut s = Shaper::new(imp, 7);
            (0..20_000).map(|_| s.datagram()).collect()
        };
        let lost = fates.iter().filter(|f| f.is_none()).count() as f32 / fates.len() as f32;
        assert!((0.04..0.06).contains(&lost), "loss {lost}");
        for d in fates.iter().flatten() {
            assert!((30..50).contains(&d.as_millis()), "{d:?}");
        }
        let mut again = Shaper::new(imp, 7);
        assert!(
            fates.iter().all(|f| *f == again.datagram()),
            "same seed, same fates"
        );
        let mut clean = Shaper::new(Impairment::default(), 7);
        assert!((0..1000).all(|_| clean.datagram() == Some(Duration::ZERO)));
    }

    #[test]
    fn options_parse_with_defaults_and_reject_bad_values() {
        let args = |s: &str| s.split_whitespace().map(String::from).collect::<Vec<_>>();
        let o = parse(&args("127.0.0.1:4762")).unwrap();
        assert_eq!(
            (o.clients, o.seconds, o.impairment),
            (20, 30., Impairment::default())
        );
        let o = parse(&args(
            "127.0.0.1:1 --clients 10 --seconds 5 --latency 120 --jitter 15 --loss 2",
        ))
        .unwrap();
        assert_eq!(o.clients, 10);
        assert_eq!(
            o.impairment,
            Impairment {
                latency_ms: 120,
                jitter_ms: 15,
                loss: 0.02
            }
        );
        for bad in [
            "",
            "a:1 --clients 21",
            "a:1 --clients 0",
            "a:1 --loss 101",
            "a:1 --seconds -1",
            "a:1 --bogus 1",
        ] {
            assert!(parse(&args(bad)).is_err(), "{bad}");
        }
    }

    #[test]
    fn behaviour_aims_at_the_nearest_live_player_fires_bursts_and_respawns() {
        let mut rng = Rng::new(3);
        let me = Player::default();
        let others = [
            (bevy::math::Vec3::new(0., 0., -10.), true),
            (bevy::math::Vec3::new(3., 0., 0.), false),
            (bevy::math::Vec3::new(20., 0., 0.), true),
        ];
        let input = behave(0, 1, &mut rng, &me, &others);
        // Facing -Z is yaw 0 in the game's convention.
        assert!(input.yaw.abs() < 1e-5, "{}", input.yaw);
        let fired = (0..480)
            .filter(|&t| behave(0, t, &mut rng, &me, &others).fire)
            .count();
        assert_eq!(fired, 60, "6 of every 48 ticks");
        let mut down = Player::default();
        down.health.hp = 0;
        assert!(behave(0, 5, &mut rng, &down, &others).respawn);
    }

    #[test]
    fn players_join_through_an_impaired_relay_and_play() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        std::thread::spawn(move || {
            let _ = crate::net::serve(
                listener,
                crate::sim::Level::Range,
                &[],
                crate::net::GameMode::Deathmatch,
            );
        });
        let opts = Options {
            address: addr,
            clients: 2,
            seconds: 3.,
            impairment: Impairment {
                latency_ms: 40,
                jitter_ms: 10,
                loss: 0.02,
            },
            seed: 1,
        };
        let reports = run(&opts).unwrap();
        for r in &reports {
            assert_eq!(r.error, None);
            assert!(r.updates > 150, "{r:?}");
            assert!(r.fire_ticks > 0, "{r:?}");
            // Lossy, reordering links still converge on deltas; a miss costs one frame.
            assert!(r.deltas > r.updates / 2, "{r:?}");
            assert!(r.delta_misses * 20 < r.deltas, "{r:?}");
        }
        let summary: serde_json::Value =
            serde_json::from_str(&summary(&opts, &reports, 3.)).unwrap();
        assert_eq!(summary["clients"], 2);
        assert_eq!(summary["errors"].as_array().unwrap().len(), 0);
        assert!(
            summary["relayed_udp"].as_u64().unwrap() > 100,
            "snapshots arrive over UDP: {summary}"
        );
    }
}
