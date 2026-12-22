//! Versioned Postcard frames. TCP establishes the session and carries durable events.
//! Datagram input batches overlap so a single loss doesn't stall the next tick.
use super::{Input, Snapshot, Wire};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{
    io,
    net::{SocketAddr, UdpSocket},
    time::{Duration, Instant},
};

const VERSION: &[u8] = b"FC02";
const MTU: usize = 1200;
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
}

#[derive(Serialize, Deserialize)]
pub(super) enum Reply {
    Chat(u64, String),
    Challenge(Token),
    Frame(Box<Snapshot>),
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

    pub fn send(
        &self,
        udp: Option<&UdpSocket>,
        wire: &mut Wire,
        state: Snapshot,
    ) -> io::Result<()> {
        if let (Some(socket), Some((addr, seen))) = (udp, self.ready)
            && seen.elapsed() < Duration::from_millis(250)
            && state.events.is_empty()
            && state.tick % 16 != 0
        {
            let frame = Reply::Frame(Box::new(state));
            let bytes = encode(&frame)?;
            if bytes.len() <= MTU && socket.send_to(&bytes, addr).is_ok() {
                return wire.flush();
            }
            return wire.send(&frame);
        }
        wire.send(&Reply::Frame(Box::new(state)))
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
    socket: Option<UdpSocket>,
    key: Token,
    proof: Token,
    seen: Option<Instant>,
    pub received: u64,
    pub log: super::chat::Log,
}

#[cfg(feature = "client")]
impl Channel {
    pub fn open(addr: SocketAddr) -> Self {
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
        Self {
            socket,
            ..Self::default()
        }
    }
    pub fn active(&self) -> bool {
        self.seen
            .is_some_and(|t| t.elapsed() < Duration::from_millis(250))
    }
    pub fn frames(&mut self, wire: &mut Wire) -> io::Result<Vec<Snapshot>> {
        let mut frames = vec![];
        for _ in 0..64 {
            let Some(reply) = wire.receive::<Reply>(32768)? else {
                break;
            };
            match reply {
                Reply::Chat(id, text) => self.log.push(id, text),
                Reply::Challenge(_) => (),
                Reply::Frame(state) => {
                    self.key = state.key;
                    frames.push(*state);
                }
            }
        }
        if let Some(socket) = &self.socket {
            let mut buf = [0; MTU + 1];
            for _ in 0..64 {
                let Ok(n) = socket.recv(&mut buf) else { break };
                match decode(&buf[..n]) {
                    Ok(Reply::Challenge(token)) => self.proof = token,
                    Ok(Reply::Frame(state)) if state.key == self.key && state.events.is_empty() => {
                        self.seen = Some(Instant::now());
                        self.received += 1;
                        frames.push(*state)
                    }
                    _ => (),
                }
            }
        }
        frames.sort_by_key(|s| s.tick);
        Ok(frames)
    }
    pub fn send(
        &self,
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
            let _ = socket.send(&encode(&batch)?);
        }
        if !self.active() || seq % 16 == 0 || pending.len() > 10 {
            batch.inputs = pending.iter().take(16).map(|p| p.0).collect();
            wire.send(&Request::Inputs(batch))
        } else {
            wire.flush()
        }
    }
}
