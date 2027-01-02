//! Versioned Postcard frames. TCP establishes the session and carries durable events.
//! Datagram input batches overlap so a single loss doesn't stall the next tick.
#[cfg(feature = "client")]
use super::game_log::{self, Tag};
use super::{Input, Snapshot, Wire, delta};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{
    collections::VecDeque,
    io,
    net::{SocketAddr, UdpSocket},
    time::{Duration, Instant},
};

pub(super) const VERSION: &[u8] = b"FC87";
/// Most map slugs a client keeps from one map list.
pub(super) const MAX_MAPS: usize = 256;
/// Largest snapshot sent as one datagram; bigger ones go over TCP.
pub(super) const MTU: usize = 1200;
type Token = [u8; 16];

pub(super) fn encode(item: &impl Serialize) -> io::Result<Vec<u8>> {
    let mut bytes = VERSION.to_vec();
    bytes.extend(postcard::to_stdvec(item).map_err(io::Error::other)?);
    Ok(bytes)
}
pub(super) fn decode<T: DeserializeOwned>(bytes: &[u8]) -> io::Result<T> {
    let payload = bytes
        .strip_prefix(VERSION)
        .ok_or_else(|| io::Error::other("range protocol mismatch"))?;
    let (value, rest) = postcard::take_from_bytes(payload).map_err(io::Error::other)?;
    if !rest.is_empty() {
        return Err(io::Error::other("trailing bytes"));
    }
    Ok(value)
}

#[derive(Serialize, Deserialize)]
pub(super) struct Batch {
    pub key: Token,
    pub proof: Token,
    pub inputs: Vec<Input>,
    /// The newest snapshot tick the client decoded, the server's delta baseline.
    pub seen: u64,
}

/// A snapshot sent as a patch against one the client acknowledged (#160).
#[derive(Serialize, Deserialize)]
pub(super) struct Delta {
    /// The session key in the clear, so a forged datagram cannot borrow it from the baseline.
    pub key: Token,
    /// Tick of the baseline snapshot.
    pub base: u64,
    /// FNV-1a of the rebuilt snapshot bytes.
    pub check: u32,
    pub patch: Vec<u8>,
}

/// Snapshots the server keeps as possible baselines, about one second.
const BASELINES: usize = 64;
/// Shot traces a client keeps (#163).
#[cfg(feature = "client")]
const TRACES: usize = 8;

pub(super) fn fnv(bytes: &[u8]) -> u32 {
    bytes.iter().fold(0x811c_9dc5, |h, &b| {
        (h ^ u32::from(b)).wrapping_mul(0x0100_0193)
    })
}

#[derive(Serialize, Deserialize)]
pub(super) enum Request {
    Inputs(Batch),
    Chat(String),
    Identify(String),
    /// The client's measured round trip in milliseconds.
    Ping(u16),
    /// Ask for the server's map list again, as when the lobby opens (#204).
    Maps,
    Edit(super::editing::Request),
    Movement(super::kill_view::Clip),
    /// Proof of knowing a private game's password or join code.
    Unlock([u8; 32]),
    MapAck,
    /// The client has built the map and is ready to enter the world. Until
    /// then the server keeps it out of the simulation (#183).
    Spawn,
}

#[derive(Serialize, Deserialize)]
pub(super) enum Reply {
    Chat(u64, String),
    Challenge(Token),
    Frame(Box<Snapshot>),
    SwitchMap(String),
    Welcome(super::Level, u8, [u8; 32]),
    Identity(String),
    NamedChat(String, String),
    Scores(Vec<super::Score>),
    Notice(String),
    Match(super::Match),
    Kill(super::Kill),
    /// A snapshot patched against an acknowledged baseline.
    Delta(Box<Delta>),
    /// Command output for the sender's console only.
    Console(String),
    /// Whether this client may use the admin controls.
    Admin {
        granted: bool,
        password_verified: bool,
    },
    /// Every map slug the server can switch to, bundled and uploaded, and the current one (#204).
    Maps(Vec<String>, String),
    /// Why one of this admin's shots hit or missed (#163).
    Trace(Box<super::shot_trace::ShotTrace>),
    Iff(super::Iff),
    /// Which enemies the minimap shows.
    EnemyMap(super::radar::EnemyMap),
    /// The tuning in force, and whether this player's ammunition is endless.
    Tuning(crate::sim::tuning::Tuning, bool),
    Grenade(super::GrenadeCue),
    FatalLauncher(u64, crate::sim::GrenadeBlast),
    Supplies(Vec<super::Supplies>),
    /// Every glass pane's state, two bits a pane, whenever one changes (#366).
    Panes(crate::sim::glass::PaneStates),
    /// The admin's time of day and weather, and the sun's bearing, whenever
    /// one changes (#491).
    Environment(crate::weather::Environment, Option<u16>),
    /// The binocular marks this player and their team see, whenever they
    /// change (#680). Kept out of the snapshot, which has no room left.
    Marks(Vec<bevy::math::Vec3>),
    /// Every spinner's state, when a shot, a body or a new round changes it
    /// in a way the client cannot foresee (#851).
    Spins(crate::sim::spinners::SpinStates),
    /// A private game asks for proof over this nonce before any map.
    Locked(super::hosting::Nonce),
    /// The password or join code was wrong.
    Refused(String),
    Editing(bool),
    EditDenied(String),
    /// A live edit: the new revision, the change, its editor and how it
    /// moved the shared timeline (`editing::NEW_STEP`, 1, -1 or `DELETE_STEP`).
    Edited([u8; 32], Vec<u8>, u64, i8),
    Capture(u64),
    Movement(u64, super::kill_view::Clip),
    /// The admin's respawn rule, and how many times this player may still
    /// come back in the running round or match; `None` for no limit.
    Respawns(super::respawns::Respawns, Option<u8>),
}

#[cfg(feature = "client")]
impl Reply {
    /// Whether a demo keeps this message. Snapshots are kept separately.
    /// Console output may hold addresses, and the rest set up the connection.
    fn in_demo(&self) -> bool {
        !matches!(
            self,
            Self::Frame(_)
                | Self::Delta(_)
                | Self::Console(_)
                | Self::Challenge(_)
                | Self::Welcome(..)
                | Self::Locked(_)
                | Self::Refused(_)
                | Self::SwitchMap(_)
                | Self::Maps(..)
                | Self::Editing(_)
                | Self::EditDenied(_)
                | Self::Edited(..)
                | Self::Capture(_)
        )
    }
}

pub(super) struct Route {
    pub key: Token,
    challenge: Token,
    candidate: Option<SocketAddr>,
    pub ready: Option<(SocketAddr, Instant)>,
    /// Snapshot bodies sent from the acknowledged one on, oldest first.
    sent: VecDeque<(u64, Vec<u8>)>,
    /// The newest snapshot tick the client confirmed it decoded.
    seen: u64,
    deltas: bool,
}
impl Route {
    pub fn new() -> io::Result<Self> {
        let mut key = [0; 16];
        getrandom::fill(&mut key).map_err(|_| io::Error::other("no session entropy"))?;
        Ok(Self {
            key,
            challenge: [0; 16],
            candidate: None,
            ready: None,
            sent: VecDeque::new(),
            seen: 0,
            // FC_SNAPSHOT_DELTAS=off sends every snapshot whole, to compare or roll back.
            deltas: std::env::var_os("FC_SNAPSHOT_DELTAS").is_none_or(|v| v != "off"),
        })
    }

    /// Record the client's newest decoded snapshot. Ticks this route never sent are ignored.
    pub fn acknowledge(&mut self, seen: u64) {
        if seen > self.seen && self.sent.iter().any(|(tick, _)| *tick == seen) {
            self.seen = seen;
            self.sent.retain(|(tick, _)| *tick >= seen);
        }
    }

    /// The frame for `state`: a patch against the acknowledged snapshot when
    /// that is clearly smaller, else the whole snapshot.
    fn frame(&mut self, state: Snapshot) -> io::Result<(Vec<u8>, bool)> {
        if !self.deltas {
            return Ok((encode(&Reply::Frame(Box::new(state)))?, false));
        }
        let body = postcard::to_stdvec(&state).map_err(io::Error::other)?;
        let base = self.sent.iter().find(|(tick, _)| *tick == self.seen);
        let patched = match base {
            Some((base, old)) => {
                let patch = delta::encode(old, &body);
                // A delta also carries the key, baseline tick and check.
                (patch.len() + 32 < body.len()).then(|| Delta {
                    key: state.key,
                    base: *base,
                    check: fnv(&body),
                    patch,
                })
            }
            None => None,
        };
        let tick = state.tick;
        let bytes = match patched {
            Some(d) => (encode(&Reply::Delta(Box::new(d)))?, true),
            None => (encode(&Reply::Frame(Box::new(state)))?, false),
        };
        if self.sent.len() == BASELINES {
            self.sent.pop_front();
        }
        self.sent.push_back((tick, body));
        Ok(bytes)
    }

    pub fn accept(&mut self, socket: &UdpSocket, from: SocketAddr, batch: &Batch) -> bool {
        if batch.key != self.key {
            return false;
        }
        if self.candidate != Some(from) {
            if getrandom::fill(&mut self.challenge).is_err() {
                return false;
            }
            self.candidate = Some(from);
        }
        if batch.proof != self.challenge {
            if let Ok(bytes) = encode(&Reply::Challenge(self.challenge)) {
                let _ = socket.send_to(&bytes, from);
            }
            return false;
        }
        self.ready = Some((from, Instant::now()));
        true
    }

    pub fn is_udp(&self) -> bool {
        self.ready
            .is_some_and(|(_, seen)| seen.elapsed() < Duration::from_secs(2))
    }

    pub fn send(
        &mut self,
        udp: Option<&UdpSocket>,
        wire: &mut Wire,
        state: Snapshot,
    ) -> io::Result<&'static str> {
        use super::server_metrics::{Route as Path, sent, snapshot};
        let udp_ok = state.events.is_empty() && !state.tick.is_multiple_of(16);
        let (bytes, patched) = self.frame(state)?;
        if patched {
            super::server_metrics::delta();
        }
        if let (Some(socket), Some((addr, seen))) = (udp, self.ready)
            && seen.elapsed() < Duration::from_millis(250)
            && udp_ok
        {
            if bytes.len() <= MTU && socket.send_to(&bytes, addr).is_ok() {
                sent(true, bytes.len());
                snapshot(Path::Udp, bytes.len());
                return wire.flush().map(|_| "udp");
            }
            snapshot(Path::TcpFallback, bytes.len());
            return wire.send_encoded(bytes).map(|_| "tcp_fallback");
        }
        snapshot(Path::Tcp, bytes.len());
        wire.send_encoded(bytes).map(|_| "tcp")
    }
}

pub(super) fn bind(addr: SocketAddr) -> io::Result<UdpSocket> {
    let socket = UdpSocket::bind(addr)?;
    socket.set_nonblocking(true)?;
    Ok(socket)
}

#[cfg(feature = "client")]
#[derive(Default)]
pub(super) struct Channel {
    pub recorder: super::kill_view::Recorder,
    pub movements: Vec<(u64, super::kill_view::Clip)>,
    tick: u64,
    up: u64,
    down: u64,
    incoming: std::collections::VecDeque<(u64, bool, Reply)>,
    outgoing: std::collections::VecDeque<(u64, Request)>,
    datagrams: std::collections::VecDeque<(u64, Vec<u8>)>,
    socket: Option<UdpSocket>,
    key: Token,
    proof: Token,
    seen: Option<Instant>,
    pub received: u64,
    /// Recent decoded snapshot bodies, the baselines deltas patch.
    history: VecDeque<(u64, Vec<u8>)>,
    /// The newest snapshot tick decoded; every input batch acknowledges it.
    pub latest: u64,
    /// Delta frames rebuilt, and ones dropped because the baseline was gone or the check failed.
    pub deltas: u64,
    pub delta_misses: u64,
    pub log: super::chat::Log,
    pub name: Option<String>,
    pub supplies: Vec<super::Supplies>,
    /// Binocular marks from the latest [`Reply::Marks`] (#680).
    pub marks: Vec<bevy::math::Vec3>,
    pub scores: Vec<super::Score>,
    pub game: Option<super::Match>,
    /// Seconds left on a timed deathmatch when the server last said (#360).
    pub deathmatch_clock: Option<u32>,
    /// Recent kills for the feed, oldest first, with when each arrived.
    pub kills: Vec<(Instant, super::Kill)>,
    /// One-shot sounds received since the last client step.
    pub cues: Vec<super::GrenadeCue>,
    pub fatal_launcher: Option<(u64, crate::sim::GrenadeBlast)>,
    /// Traces of this admin's latest shots, oldest first (#163).
    pub traces: VecDeque<super::shot_trace::ShotTrace>,
    /// Players who are down and when the client learned of it.
    pub downed: Vec<(u64, Instant)>,
    /// Console scrollback: command output, echoed commands and notices.
    pub console: std::collections::VecDeque<String>,
    /// Lines ever added to the console, including ones scrolled out.
    pub printed: u64,
    pub admin: bool,
    pub editing: bool,
    pub edits: Vec<([u8; 32], Vec<u8>, u64, i8)>,
    /// Editor and timeline step of each applied edit, for the F7 history.
    pub landed: Vec<(u64, i8)>,
    pub edit_error: Option<String>,
    pub save_result: Option<String>,
    pub password_verified: bool,
    pub iff: Option<super::Iff>,
    pub enemy_map: super::radar::EnemyMap,
    pub respawns: super::respawns::Respawns,
    pub respawns_left: Option<u8>,
    pub tuning: crate::sim::tuning::Tuning,
    pub endless: bool,
    /// The glass panes' states the server last sent (#366).
    pub panes: Option<crate::sim::glass::PaneStates>,
    /// The spinners' states the server last sent and the client has not
    /// yet applied (#851).
    pub spins: Option<crate::sim::spinners::SpinStates>,
    /// The time of day and weather the server last sent (#491).
    pub environment: crate::weather::Environment,
    /// Joined with a lobby-signed ticket rather than a bare nickname.
    pub lobby: bool,
    /// On a lobby connection, the registered lobby name the server first
    /// confirmed. A `/name` override lasts only for this connection (#327).
    pub(super) lobby_name: Option<String>,
    /// Set when the server announces an in-place map switch.
    pub map_switching: Option<String>,
    /// The server's switchable maps and its current one, once it has said (#204).
    pub maps: Option<(Vec<String>, String)>,
    /// The match state as last sent, for a demo's opening.
    state: Option<super::Match>,
    /// While a demo is recorded, this update's messages.
    pub kept: Option<Vec<Vec<u8>>>,
    /// The time in the demo being played.
    pub clock: Option<Instant>,
    /// The match state last printed to stdout (#287).
    logged: Option<super::game_log::Headline>,
}

#[cfg(feature = "client")]
impl Channel {
    /// Now, or the time in the demo being played.
    pub fn now(&self) -> Instant {
        self.clock.unwrap_or_else(Instant::now)
    }
    pub fn since(&self, then: Instant) -> Duration {
        self.now().saturating_duration_since(then)
    }
    /// Sets the time in a demo.
    pub fn set_clock(&mut self, now: Instant) {
        self.clock = Some(now);
        self.log.clock = Some(now);
    }
    /// The newest snapshot, without the connection's key.
    pub fn newest(&self) -> Option<Vec<u8>> {
        let (_, body) = self.history.iter().max_by_key(|(tick, _)| *tick)?;
        let mut state: Snapshot = postcard::from_bytes(body).ok()?;
        state.key = Token::default();
        postcard::to_stdvec(&state).ok()
    }
    /// Messages that bring a new session to where this one stands.
    pub fn standing(&self, map: &crate::sim::Range) -> Vec<Vec<u8>> {
        let mut replies = vec![
            Reply::Admin {
                granted: self.admin,
                password_verified: false,
            },
            Reply::Scores(self.scores.clone()),
            Reply::EnemyMap(self.enemy_map),
            Reply::Respawns(self.respawns, self.respawns_left),
            Reply::Tuning(self.tuning, self.endless),
            Reply::Supplies(self.supplies.clone()),
            Reply::Marks(self.marks.clone()),
            Reply::Panes(map.pane_states()),
            Reply::Spins(map.spin_states()),
            Reply::Environment(self.environment, self.environment.sun),
        ];
        replies.extend(self.name.clone().map(Reply::Identity));
        replies.extend(self.state.map(Reply::Match));
        replies.extend(self.iff.map(Reply::Iff));
        replies
            .iter()
            .filter_map(|r| postcard::to_stdvec(r).ok())
            .collect()
    }
    /// Takes in a demo's messages for one tick as if they had just arrived.
    pub fn play(&mut self, tick: super::demo::Tick) -> io::Result<Vec<Snapshot>> {
        self.cues.clear();
        self.tick += 1;
        for bytes in &tick.replies {
            let reply = postcard::from_bytes(bytes).map_err(io::Error::other)?;
            self.incoming.push_back((self.tick, false, reply));
        }
        let mut frames = self.take_due();
        for bytes in &tick.frames {
            frames.push(postcard::from_bytes(bytes).map_err(io::Error::other)?);
        }
        Ok(frames)
    }
    pub fn print(&mut self, text: &str) {
        for line in text.lines() {
            if self.console.len() == 200 {
                self.console.pop_front();
            }
            self.console.push_back(line.to_owned());
            self.printed += 1;
        }
    }
    pub fn open(addr: SocketAddr, latency_ms: u64) -> Self {
        let socket = bind(
            if addr.is_ipv4() {
                "0.0.0.0:0"
            } else {
                "[::]:0"
            }
            .parse()
            .unwrap(),
        )
        .ok()
        .filter(|s| s.connect(addr).is_ok());
        // Quantize once at the fixed 64 Hz rate. Wall-clock sleeps would stall the renderer.
        let ticks = (latency_ms * 64 + 500) / 1000;
        Self {
            up: ticks / 2,
            down: ticks - ticks / 2,
            socket,
            ..Self::default()
        }
    }
    // FC07 requires Welcome as the first message so the client can validate
    // the shared map revision before any gameplay state arrives.
    /// Waits for the map handshake, answering a private game with `secret`.
    /// Without the right one the error is a `PermissionDenied`.
    pub fn welcome(
        &mut self,
        wire: &mut Wire,
        secret: Option<&str>,
    ) -> io::Result<(super::Level, usize, [u8; 32])> {
        let denied = |text| io::Error::new(io::ErrorKind::PermissionDenied, text);
        loop {
            wire.flush()?;
            match wire.receive::<Reply>(32768)? {
                Some(Reply::Welcome(level, slot, revision))
                    if (slot as usize) < super::MAX_PLAYERS =>
                {
                    return Ok((level, slot as usize, revision));
                }
                Some(Reply::Welcome(..)) => return Err(io::Error::other("invalid spawn slot")),
                // A full server says so instead of seating the player.
                Some(Reply::Notice(text)) => return Err(io::Error::other(text)),
                Some(Reply::Locked(nonce)) => {
                    let secret =
                        secret.ok_or_else(|| denied("This server needs a password.".to_owned()))?;
                    wire.send(&Request::Unlock(super::hosting::answer(secret, &nonce)))?;
                }
                Some(Reply::Refused(text)) => return Err(denied(text)),
                Some(_) => {
                    return Err(io::Error::other(
                        "server did not send a map handshake; update the client preview",
                    ));
                }
                None => std::thread::sleep(Duration::from_millis(2)),
            }
        }
    }

    /// The server confirmed `name`. Returns whether to save it as the name
    /// for the next session: a guest's every name, but on a lobby connection
    /// only the lobby name, not a `/name` override (#327).
    fn identified(&mut self, name: String) -> bool {
        let lobby_name = self.lobby && self.lobby_name.is_none();
        if lobby_name {
            self.lobby_name = Some(name.clone());
        }
        self.name = Some(name);
        !self.lobby || lobby_name
    }
    /// The name to identify with when reconnecting: the lobby name on a
    /// lobby connection, else the current one.
    pub fn rejoin_name(&self) -> Option<&str> {
        self.lobby_name.as_deref().or(self.name.as_deref())
    }
    pub fn active(&self) -> bool {
        self.seen
            .is_some_and(|t| t.elapsed() < Duration::from_millis(250))
    }
    pub fn frames(&mut self, wire: &mut Wire) -> io::Result<Vec<Snapshot>> {
        self.cues.clear();
        self.tick += 1;
        let mut frames = vec![];
        let mut tcp_err = None;
        for _ in 0..64 {
            match wire.receive::<Reply>(32768) {
                Ok(Some(reply)) => self
                    .incoming
                    .push_back((self.tick + self.down, false, reply)),
                Ok(None) => break,
                Err(e) => {
                    tcp_err = Some(e);
                    break;
                }
            }
        }
        if let Some(socket) = &self.socket {
            let mut buf = [0; MTU + 1];
            for _ in 0..64 {
                let Ok(n) = socket.recv(&mut buf) else { break };
                if n <= MTU
                    && let Ok(reply) = decode(&buf[..n])
                {
                    self.incoming
                        .push_back((self.tick + self.down, true, reply));
                }
            }
        }
        frames.extend(self.take_due());
        frames.sort_by_key(|s: &Snapshot| s.tick);
        if let Some(e) = tcp_err {
            return Err(e);
        }
        Ok(frames)
    }

    /// Applies every message due by now and returns the snapshots.
    fn take_due(&mut self) -> Vec<Snapshot> {
        let mut frames = vec![];
        while self
            .incoming
            .front()
            .is_some_and(|(due, _, _)| *due <= self.tick)
        {
            let next = self.incoming.pop_front().unwrap();
            if let Some(kept) = &mut self.kept
                && next.2.in_demo()
                && let Ok(bytes) = postcard::to_stdvec(&next.2)
            {
                kept.push(bytes);
            }
            match next {
                (_, false, Reply::Editing(enabled)) => self.editing = enabled,
                (_, false, Reply::Edited(rev, data, editor, step)) => {
                    self.edits.push((rev, data, editor, step))
                }
                (_, false, Reply::EditDenied(reason)) => self.edit_error = Some(reason),
                (_, false, Reply::Chat(id, text)) => {
                    let sender = self
                        .scores
                        .iter()
                        .find(|r| r.id == id)
                        .map(|r| r.name.clone())
                        .unwrap_or_else(|| format!("Guest P{id}"));
                    game_log::emit(Tag::Chat, &game_log::chat(&sender, &text));
                    self.log.push(sender, text);
                }
                (_, false, Reply::NamedChat(name, text)) => {
                    game_log::emit(Tag::Chat, &game_log::chat(&name, &text));
                    self.log.push(name, text);
                }
                (_, false, Reply::SwitchMap(slug)) => self.map_switching = Some(slug),
                (_, false, Reply::Notice(line)) => {
                    if line.starts_with("Server save") {
                        self.save_result = Some(line.clone());
                    }
                    game_log::emit(Tag::Server, &line);
                    self.print(&line);
                    self.log.notice(line);
                }
                (_, false, Reply::Console(text)) => self.print(&text),
                (_, false, Reply::Iff(mode)) => self.iff = Some(mode),
                (_, false, Reply::EnemyMap(mode)) => self.enemy_map = mode,
                (_, false, Reply::Respawns(rule, left)) => {
                    (self.respawns, self.respawns_left) = (rule, left);
                }
                (_, false, Reply::Tuning(tuning, endless)) => {
                    (self.tuning, self.endless) = (tuning, endless);
                }
                (
                    _,
                    false,
                    Reply::Admin {
                        granted,
                        password_verified,
                    },
                ) => {
                    self.admin = granted;
                    self.password_verified = password_verified;
                }
                (_, false, Reply::Maps(mut slugs, current)) => {
                    slugs.truncate(MAX_MAPS);
                    self.maps = Some((slugs, current));
                }
                (_, false, Reply::FatalLauncher(tick, blast)) => {
                    self.fatal_launcher = Some((tick, blast))
                }
                (_, false, Reply::Grenade(event)) => self.cues.push(event),
                (_, false, Reply::Trace(trace)) => {
                    if self.traces.len() == TRACES {
                        self.traces.pop_front();
                    }
                    self.traces.push_back(*trace);
                }
                (_, false, Reply::Supplies(rows)) => self.supplies = rows,
                (_, false, Reply::Marks(marks)) => self.marks = marks,
                (_, false, Reply::Panes(states)) => self.panes = Some(states),
                (_, false, Reply::Spins(states)) => self.spins = Some(states),
                (_, false, Reply::Environment(env, sun)) => {
                    self.environment = crate::weather::Environment { sun, ..env };
                }
                (_, false, Reply::Scores(rows)) => {
                    let now = self.now();
                    self.downed = rows
                        .iter()
                        .filter(|row| !row.alive)
                        .map(|row| {
                            let known = self.downed.iter().find(|(id, _)| *id == row.id);
                            (row.id, known.map_or(now, |(_, at)| *at))
                        })
                        .collect();
                    self.scores = rows;
                }
                (_, false, Reply::Match(state)) => {
                    self.state = Some(state);
                    if let Some(text) = game_log::match_change(self.logged, &state) {
                        game_log::emit(Tag::Match, &text);
                    }
                    self.logged = Some(game_log::headline(&state));
                    let deathmatch = state.mode == super::GameMode::Deathmatch;
                    self.deathmatch_clock =
                        (deathmatch && state.seconds > 0).then_some(state.seconds);
                    self.game = (!deathmatch).then_some(state);
                }
                (_, false, Reply::Capture(tick)) => self.recorder.request(tick),
                (_, false, Reply::Movement(id, clip)) => self.movements.push((id, clip)),
                (_, false, Reply::Kill(kill)) => {
                    game_log::emit(Tag::Kill, &game_log::kill(&kill));
                    if self.kills.len() == 16 {
                        self.kills.remove(0);
                    }
                    self.kills.push((self.now(), kill));
                }
                (_, false, Reply::Identity(name)) => {
                    // A demo must not change the name this player uses.
                    if self.identified(name) && self.clock.is_none() {
                        super::identity::save_nickname(self.name.as_deref().unwrap_or_default());
                    }
                }
                (_, false, Reply::Frame(state)) => {
                    self.key = state.key;
                    self.remember(&state, None);
                    frames.push(*state);
                }
                (_, true, Reply::Challenge(token)) => self.proof = token,
                (_, true, Reply::Frame(state))
                    if state.key == self.key && state.events.is_empty() =>
                {
                    self.seen = Some(Instant::now());
                    self.received += 1;
                    self.remember(&state, None);
                    frames.push(*state);
                }
                (_, udp, Reply::Delta(patch)) if !udp || patch.key == self.key => {
                    match self.rebuild(&patch) {
                        Some(state) if !udp || state.events.is_empty() => {
                            if udp {
                                self.seen = Some(Instant::now());
                                self.received += 1;
                            } else {
                                self.key = state.key;
                            }
                            self.deltas += 1;
                            frames.push(state);
                        }
                        _ => self.delta_misses += 1,
                    }
                }
                _ => (),
            }
        }
        frames
    }
    /// Keep a decoded snapshot as a baseline and acknowledge it.
    fn remember(&mut self, state: &Snapshot, body: Option<Vec<u8>>) {
        let Some(body) = body.or_else(|| postcard::to_stdvec(state).ok()) else {
            return;
        };
        if self.history.len() == 2 * BASELINES {
            self.history.pop_front();
        }
        self.history.push_back((state.tick, body));
        self.latest = self.latest.max(state.tick);
    }

    /// Rebuild a delta frame against the baseline it names, or `None` when
    /// that baseline is gone or the result fails its check.
    fn rebuild(&mut self, patch: &Delta) -> Option<Snapshot> {
        let base = &self.history.iter().find(|(tick, _)| *tick == patch.base)?.1;
        let body = delta::apply(base, &patch.patch).ok()?;
        if fnv(&body) != patch.check {
            return None;
        }
        let (state, rest) = postcard::take_from_bytes::<Snapshot>(&body).ok()?;
        if !rest.is_empty() || state.key != patch.key {
            return None;
        }
        self.remember(&state, Some(body));
        Some(state)
    }

    pub fn reliable(&mut self, wire: &mut Wire, request: Request) -> io::Result<()> {
        if self.up == 0 {
            return wire.send(&request);
        }
        self.outgoing.push_back((self.tick + self.up, request));
        Ok(())
    }
    pub fn send(
        &mut self,
        wire: &mut Wire,
        pending: &std::collections::VecDeque<(Input, Instant)>,
    ) -> io::Result<()> {
        let seq = pending.back().unwrap().0.seq;
        let mut batch = Batch {
            key: self.key,
            proof: self.proof,
            inputs: pending.iter().rev().take(6).map(|p| p.0).collect(),
            seen: self.latest,
        };
        if let Some(socket) = &self.socket
            && self.key != [0; 16]
        {
            let data = encode(&batch)?;
            if self.up == 0 {
                let _ = socket.send(&data);
            } else {
                self.datagrams.push_back((self.tick + self.up, data));
                while self
                    .datagrams
                    .front()
                    .is_some_and(|(due, _)| *due <= self.tick)
                {
                    let (_, data) = self.datagrams.pop_front().unwrap();
                    let _ = socket.send(&data);
                }
            }
        }
        if !self.active() || seq.is_multiple_of(16) || pending.len() > 10 {
            batch.inputs = pending.iter().take(16).map(|p| p.0).collect();
            self.reliable(wire, Request::Inputs(batch))?;
        }
        while self
            .outgoing
            .front()
            .is_some_and(|(due, _)| *due <= self.tick)
        {
            let (_, request) = self.outgoing.pop_front().unwrap();
            wire.send(&request)?;
        }
        wire.flush()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::net::Pose;
    use bevy::math::Vec3;

    #[test]
    fn a_range_welcome_in_slot_zero_has_the_bytes_the_publish_smoke_test_reads() {
        // .github/workflows/server.yml reads these bytes from a fresh server
        // container. Update it with any change to the order of Reply.
        let bytes = encode(&Reply::Welcome(super::super::Level::Range, 0, [7; 32])).unwrap();
        assert_eq!(&bytes[..VERSION.len()], VERSION);
        assert_eq!(bytes[VERSION.len()..VERSION.len() + 3], [4, 0, 0]);
        assert_eq!(bytes.len(), 39);
    }

    #[cfg(feature = "client")]
    #[test]
    fn a_lobby_name_survives_a_rename_for_the_next_join_but_a_guests_choice_sticks() {
        let mut lobby = Channel {
            lobby: true,
            ..Default::default()
        };
        assert!(lobby.identified("Finch".into()), "the lobby name is saved");
        assert!(!lobby.identified("Rambo".into()), "a /name override is not");
        assert_eq!(
            lobby.name.as_deref(),
            Some("Rambo"),
            "shown this connection"
        );
        assert_eq!(lobby.rejoin_name(), Some("Finch"), "reconnects as Finch");
        assert!(
            !lobby.identified("Finch".into()),
            "renaming back saves nothing"
        );

        let mut guest = Channel::default();
        assert!(guest.identified("Finch".into()));
        assert!(
            guest.identified("Rambo".into()),
            "guests keep their new name"
        );
        assert_eq!(guest.rejoin_name(), Some("Rambo"));
    }

    const KEY: Token = [9; 16];

    /// A 20-player snapshot in which everyone moved with `tick`.
    fn snapshot(tick: u64) -> Snapshot {
        let t = tick as f32 / 64.;
        let player = crate::sim::Player {
            feet: Vec3::new(1. + t, 0., 2.),
            yaw: t,
            ..Default::default()
        };
        Snapshot {
            key: KEY,
            targets: [player.health; 4],
            tick,
            id: 1,
            ack: tick,
            player,
            others: (2..21)
                .map(|id| Pose {
                    stride: t * 1.37,
                    speed: Vec3::new(3.217, 0., -1.111),
                    // Dead or idle players stand still; the rest run.
                    hp: if id % 5 != 0 { 100 } else { 0 },
                    id,
                    feet: Vec3::new(
                        id as f32 + if id % 4 == 0 { 0. } else { t * 3.3 },
                        0.25,
                        -7.5,
                    ),
                    height: 1.737,
                    yaw: id as f32 + t * 0.21,
                    pitch: 0.,
                    lean: -0.123,
                    jumped: false,
                    shuffle: false,
                    reload: 0.333,
                    ammo: 0,
                    recoil: 0.,
                    aiming: false,
                    glasses: false,
                    torch: false,
                    rocket: false,
                    limp: crate::injury::Limp::None,
                    action: Default::default(),
                    pistol: false,
                })
                .collect(),
            events: vec![],
            grenades: vec![],
            blasts: vec![],
            smokes: vec![],
            sensors: vec![],
            ours: 0,
            contacts: vec![],
            doors: vec![],
        }
    }

    fn decoded(bytes: &[u8]) -> Reply {
        decode(bytes).unwrap()
    }

    #[test]
    fn a_decoded_snapshot_encodes_to_the_same_bytes() {
        // The client keeps re-encoded full frames as baselines.
        let body = postcard::to_stdvec(&snapshot(77)).unwrap();
        let again: Snapshot = postcard::from_bytes(&body).unwrap();
        assert_eq!(postcard::to_stdvec(&again).unwrap(), body);
    }

    #[test]
    fn the_server_patches_only_against_an_acknowledged_snapshot_it_still_holds() {
        let mut route = Route::new().unwrap();
        let (first, patched) = route.frame(snapshot(1)).unwrap();
        assert!(!patched, "nothing acknowledged yet");
        route.acknowledge(99);
        assert_eq!(route.seen, 0, "a tick never sent is not a baseline");
        route.acknowledge(1);
        let (second, patched) = route.frame(snapshot(2)).unwrap();
        assert!(patched);
        assert!(
            second.len() * 2 < first.len(),
            "{} vs {}",
            second.len(),
            first.len()
        );
        match decoded(&second) {
            Reply::Delta(d) => assert_eq!((d.key, d.base), (KEY, 1)),
            _ => panic!("expected a delta"),
        }
        // Without new acknowledgements the baseline ages out after a second.
        for tick in 3..3 + BASELINES as u64 {
            route.frame(snapshot(tick)).unwrap();
        }
        assert!(!route.frame(snapshot(100)).unwrap().1, "baseline evicted");
        route.deltas = false;
        route.sent.clear();
        route.acknowledge(100);
        assert!(
            !route.frame(snapshot(101)).unwrap().1,
            "FC_SNAPSHOT_DELTAS=off"
        );
        assert!(route.sent.is_empty());
    }

    #[cfg(feature = "client")]
    #[test]
    fn the_client_rebuilds_deltas_exactly_after_loss_and_reorder() {
        let mut route = Route::new().unwrap();
        let mut channel = Channel::default();
        let Reply::Frame(full) = decoded(&route.frame(snapshot(1)).unwrap().0) else {
            panic!("expected a full frame");
        };
        channel.remember(&full, None);
        assert_eq!(channel.latest, 1);
        route.acknowledge(channel.latest);
        let patches: Vec<_> = (2..6)
            .map(
                |tick| match decoded(&route.frame(snapshot(tick)).unwrap().0) {
                    Reply::Delta(d) => d,
                    _ => panic!("expected a delta"),
                },
            )
            .collect();
        // 2 is lost and 5 arrives before 3: each still patches the acknowledged 1.
        for d in [&patches[3], &patches[1], &patches[2]] {
            let state = channel.rebuild(d).expect("rebuilt");
            let expected = snapshot(state.tick);
            assert_eq!(
                postcard::to_stdvec(&state).unwrap(),
                postcard::to_stdvec(&expected).unwrap(),
                "tick {} converges on the full snapshot",
                state.tick
            );
        }
        assert_eq!(channel.latest, 5);
        // A late joiner has no baseline and drops the delta until a full frame arrives.
        assert!(Channel::default().rebuild(&patches[0]).is_none());
        let mut tampered = Delta {
            key: KEY,
            base: patches[0].base,
            check: patches[0].check,
            patch: patches[0].patch.clone(),
        };
        let last = tampered.patch.len() - 1;
        tampered.patch[last] ^= 0x40;
        assert!(
            channel.rebuild(&tampered).is_none(),
            "the check catches a bad patch"
        );
    }
}
