//! Versioned Postcard frames. TCP establishes the session and carries durable events.
//! Datagram input batches overlap so a single loss doesn't stall the next tick.
use super::{Input, Snapshot, Wire};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{
    io,
    net::{SocketAddr, UdpSocket},
    time::{Duration, Instant},
};

const VERSION: &[u8] = b"FC22";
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
}

#[derive(Serialize, Deserialize)]
pub(super) enum Request {
    Inputs(Batch),
    Chat(String),
    Identify(String),
    /// The client's measured round trip in milliseconds.
    Ping(u16),
}

#[derive(Serialize, Deserialize)]
pub(super) enum Reply {
    Chat(u64, String),
    Challenge(Token),
    Frame(Box<Snapshot>),
    Welcome(super::Level, u8, [u8; 32]),
    Identity(String),
    NamedChat(String, String),
    Scores(Vec<super::Score>),
    Notice(String),
    Match(super::Match),
    Kill(super::Kill),
    /// Command output for the sender's console only.
    Console(String),
    /// Whether this client may use the admin controls.
    Admin(bool),
}

pub(super) struct Route {
    pub key: Token,
    challenge: Token,
    candidate: Option<SocketAddr>,
    pub ready: Option<(SocketAddr, Instant)>,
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
        })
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
        &self,
        udp: Option<&UdpSocket>,
        wire: &mut Wire,
        state: Snapshot,
    ) -> io::Result<&'static str> {
        if let (Some(socket), Some((addr, seen))) = (udp, self.ready)
            && seen.elapsed() < Duration::from_millis(250)
            && state.events.is_empty()
            && state.tick % 16 != 0
        {
            let frame = Reply::Frame(Box::new(state));
            let bytes = encode(&frame)?;
            if bytes.len() <= MTU && socket.send_to(&bytes, addr).is_ok() {
                super::server_metrics::sent(true, bytes.len());
                return wire.flush().map(|_| "udp");
            }
            return wire.send(&frame).map(|_| "tcp_fallback");
        }
        wire.send(&Reply::Frame(Box::new(state))).map(|_| "tcp")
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
    pub log: super::chat::Log,
    pub name: Option<String>,
    pub scores: Vec<super::Score>,
    pub game: Option<super::Match>,
    /// Recent kills for the feed, oldest first, with when each arrived.
    pub kills: Vec<(Instant, super::Kill)>,
    /// Players who are down and when the client learned of it.
    pub downed: Vec<(u64, Instant)>,
    /// Console scrollback: command output, echoed commands and notices.
    pub console: std::collections::VecDeque<String>,
    /// Lines ever added to the console, including ones scrolled out.
    pub printed: u64,
    pub admin: bool,
    /// Joined with a lobby-signed ticket rather than a bare nickname.
    pub lobby: bool,
    /// Set when the server announces an in-place map switch (`"Switching map to <slug>..."`).
    pub map_switching: Option<String>,
}

#[cfg(feature = "client")]
impl Channel {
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
    pub fn welcome(&mut self, wire: &mut Wire) -> io::Result<(super::Level, usize, [u8; 32])> {
        loop {
            match wire.receive::<Reply>(32768)? {
                Some(Reply::Welcome(level, slot, revision)) if (slot as usize) < super::MAX_PLAYERS => {
                    return Ok((level, slot as usize, revision));
                }
                Some(Reply::Welcome(..)) => return Err(io::Error::other("invalid spawn slot")),
                // A full server says so instead of seating the player.
                Some(Reply::Notice(text)) => return Err(io::Error::other(text)),
                Some(_) => {
                    return Err(io::Error::other(
                        "server did not send a map handshake; update the client preview",
                    ));
                }
                None => std::thread::sleep(Duration::from_millis(2)),
            }
        }
    }

    pub fn active(&self) -> bool {
        self.seen
            .is_some_and(|t| t.elapsed() < Duration::from_millis(250))
    }
    pub fn frames(&mut self, wire: &mut Wire) -> io::Result<Vec<Snapshot>> {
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
        while self
            .incoming
            .front()
            .is_some_and(|(due, _, _)| *due <= self.tick)
        {
            match self.incoming.pop_front().unwrap() {
                (_, false, Reply::Chat(id, text)) => {
                    let sender = self
                        .scores
                        .iter()
                        .find(|r| r.id == id)
                        .map(|r| r.name.clone())
                        .unwrap_or_else(|| format!("Guest P{id}"));
                    self.log.push(sender, text);
                }
                (_, false, Reply::NamedChat(name, text)) => self.log.push(name, text),
                (_, false, Reply::Notice(line)) => {
                    if let Some(rest) = line.strip_prefix("Switching map to ") {
                        let slug = rest.trim_end_matches('.').trim();
                        if !slug.is_empty() {
                            self.map_switching = Some(slug.to_owned());
                        }
                    }
                    self.print(&line);
                    self.log.notice(line);
                }
                (_, false, Reply::Console(text)) => self.print(&text),
                (_, false, Reply::Admin(admin)) => self.admin = admin,
                (_, false, Reply::Scores(rows)) => {
                    self.downed = rows
                        .iter()
                        .filter(|row| !row.alive)
                        .map(|row| {
                            let known = self.downed.iter().find(|(id, _)| *id == row.id);
                            (row.id, known.map_or_else(Instant::now, |(_, at)| *at))
                        })
                        .collect();
                    self.scores = rows;
                }
                (_, false, Reply::Match(state)) => {
                    self.game = (state.mode != super::GameMode::Deathmatch).then_some(state);
                }
                (_, false, Reply::Kill(kill)) => {
                    if self.kills.len() == 16 {
                        self.kills.remove(0);
                    }
                    self.kills.push((Instant::now(), kill));
                }
                (_, false, Reply::Identity(name)) => {
                    #[cfg(feature = "client")]
                    super::identity::save_nickname(&name);
                    self.name = Some(name);
                }
                (_, false, Reply::Frame(state)) => {
                    self.key = state.key;
                    frames.push(*state);
                }
                (_, true, Reply::Challenge(token)) => self.proof = token,
                (_, true, Reply::Frame(state))
                    if state.key == self.key && state.events.is_empty() =>
                {
                    self.seen = Some(Instant::now());
                    self.received += 1;
                    frames.push(*state);
                }
                _ => (),
            }
        }
        frames.sort_by_key(|s| s.tick);
        if let Some(e) = tcp_err {
            return Err(e);
        }
        Ok(frames)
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
        if !self.active() || seq % 16 == 0 || pending.len() > 10 {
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
