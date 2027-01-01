//! A game a player hosts from the menu: its settings, who may join, and how
//! others on the local network find it.
//!
//! The menu starts this same program again with `--host` and hands it the
//! settings as one JSON line on standard input, so a password never shows in
//! the process list. The server ends when that input closes, so it cannot
//! outlive the game that started it.
use super::{
    GameMode, Iff, MAX_FREEZE_SECONDS, MAX_PLAYERS, TEAM_KILLS_MAX, Wire, radar,
    respawns::{self, Respawns},
    transport,
};
use crate::weather::Environment;
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    io,
    net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket},
    time::{Duration, Instant},
};

/// Longest server name and password, in characters.
pub const NAME_LIMIT: usize = 32;
pub const PASSWORD_LIMIT: usize = 32;
const PASSWORD_MIN: usize = 4;
/// Symbols in a join code. It leaves out 0, 1, I and O, which look alike.
const CODE_SYMBOLS: &[u8; 32] = b"23456789ABCDEFGHJKLMNPQRSTUVWXYZ";
pub const CODE_LENGTH: usize = 8;

/// Who may join a hosted game.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Access {
    /// Listed, and open to everyone.
    Public,
    /// Listed, and asks for this password.
    Password(String),
    /// Not listed. A player finds and joins it with this code.
    Invite(String),
}

impl Access {
    /// What a player must know to join.
    fn secret(&self) -> Option<&str> {
        match self {
            Self::Public => None,
            Self::Password(word) | Self::Invite(word) => Some(word),
        }
    }
}

/// The match settings of the admin menu, as a hosted game starts with them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rules {
    pub iff: Iff,
    pub enemy_map: radar::EnemyMap,
    /// Seconds of freeze time at the start of each round.
    pub freeze: u8,
    /// Minutes a deathmatch lasts, `None` for no limit.
    pub time_limit: Option<u32>,
    pub team_minutes: u32,
    pub team_kills: u32,
    pub bots: u8,
    pub bot_skill: u8,
    pub respawns: Respawns,
    pub environment: Environment,
    /// The sun's bearing, on its own because [`Environment::sun`] is left out
    /// when it is saved or sent.
    pub sun: Option<u16>,
}

impl Default for Rules {
    fn default() -> Self {
        let team = super::TeamLimits::default();
        Self {
            iff: Iff::default(),
            enemy_map: radar::EnemyMap::default(),
            freeze: super::FREEZE_SECONDS,
            time_limit: None,
            team_minutes: team.minutes,
            team_kills: team.kills as u32,
            bots: 0,
            bot_skill: 3,
            respawns: Respawns::default(),
            environment: Environment::default(),
            sun: None,
        }
    }
}

/// Everything the host sets before starting the server.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hosting {
    pub name: String,
    pub port: u16,
    pub map: String,
    pub mode: GameMode,
    /// Seats in the game, bots included.
    pub max_players: u8,
    pub access: Access,
    pub rules: Rules,
}

impl Hosting {
    /// Why these settings cannot start a server, in words for the host.
    pub fn check(&self) -> Result<(), String> {
        let plain = |s: &str| !s.chars().any(char::is_control);
        let rules = &self.rules;
        if self.name.trim().is_empty() || !plain(&self.name) {
            return Err("Give the server a name.".into());
        }
        if self.name.chars().count() > NAME_LIMIT {
            return Err(format!(
                "A server name has at most {NAME_LIMIT} characters."
            ));
        }
        if !(2..=MAX_PLAYERS).contains(&usize::from(self.max_players)) {
            return Err(format!("A server seats 2 to {MAX_PLAYERS} players."));
        }
        if rules.bots >= self.max_players {
            return Err("Bots must leave a seat for you.".into());
        }
        match &self.access {
            Access::Password(word)
                if !(PASSWORD_MIN..=PASSWORD_LIMIT).contains(&word.chars().count())
                    || !plain(word) =>
            {
                return Err(format!(
                    "A password has {PASSWORD_MIN} to {PASSWORD_LIMIT} characters."
                ));
            }
            Access::Invite(code) if read_code(code).as_deref() != Some(code) => {
                return Err("The join code is not valid. Make a new one.".into());
            }
            _ => {}
        }
        let fits = crate::sim::maps::valid_slug(&self.map)
            && (1..=5).contains(&rules.bot_skill)
            && rules.freeze <= MAX_FREEZE_SECONDS
            && rules
                .time_limit
                .is_none_or(|m| super::DEATHMATCH_LIMITS.contains(&m))
            && matches!(rules.team_minutes, 5 | 10 | 15)
            && rules
                .respawns
                .count()
                .is_none_or(|n| (1..=respawns::MAX).contains(&n))
            && rules.sun.is_none_or(|d| (1..=360).contains(&d))
            && (1..=TEAM_KILLS_MAX).contains(&rules.team_kills);
        if fits {
            Ok(())
        } else {
            Err("The match settings are not valid.".into())
        }
    }

    pub(super) fn skills(&self) -> Vec<u8> {
        vec![self.rules.bot_skill; self.rules.bots.into()]
    }

    /// What the server tells its host on joining.
    pub(super) fn welcome(&self) -> String {
        let name = &self.name;
        match &self.access {
            Access::Public => format!("You host {name}. Anyone on your network can join."),
            Access::Password(_) => {
                format!("You host {name}. Players on your network need its password.")
            }
            Access::Invite(code) => {
                format!(
                    "You host {name}. Players join with the code {}.",
                    show_code(code)
                )
            }
        }
    }
}

/// A new random join code.
pub fn new_code() -> io::Result<String> {
    let mut bytes = [0; CODE_LENGTH];
    getrandom::fill(&mut bytes).map_err(|e| io::Error::other(e.to_string()))?;
    Ok(bytes
        .iter()
        .map(|b| CODE_SYMBOLS[usize::from(b % 32)] as char)
        .collect())
}

/// A typed join code in its plain form, or `None` if it cannot be one.
pub fn read_code(typed: &str) -> Option<String> {
    let code: String = typed
        .chars()
        .filter(|c| !matches!(c, ' ' | '-'))
        .map(|c| c.to_ascii_uppercase())
        .collect();
    (code.len() == CODE_LENGTH && code.bytes().all(|b| CODE_SYMBOLS.contains(&b))).then_some(code)
}

/// A join code as people read it out, `K7QF-2M9P`.
pub fn show_code(code: &str) -> String {
    match code.split_at_checked(CODE_LENGTH / 2) {
        Some((a, b)) if !b.is_empty() => format!("{a}-{b}"),
        _ => code.into(),
    }
}

pub(super) type Nonce = [u8; 16];
type Proof = [u8; 32];
type Mac = hmac::Hmac<sha2::Sha256>;

fn mac(purpose: &str, secret: &str, nonce: &Nonce) -> Mac {
    use hmac::Mac as _;
    let mut mac = Mac::new_from_slice(secret.as_bytes()).expect("HMAC takes any key length");
    mac.update(purpose.as_bytes());
    mac.update(nonce);
    mac
}

/// Shows that a player knows `secret` without sending it.
fn prove(purpose: &str, secret: &str, nonce: &Nonce) -> Proof {
    use hmac::Mac as _;
    mac(purpose, secret, nonce).finalize().into_bytes().into()
}

fn proven(purpose: &str, secret: &str, nonce: &Nonce, proof: &Proof) -> bool {
    use hmac::Mac as _;
    mac(purpose, secret, nonce).verify_slice(proof).is_ok()
}

const JOIN: &str = "fc-join";
const FIND: &str = "fc-find";

#[cfg(feature = "client")]
pub(super) fn answer(secret: &str, nonce: &Nonce) -> [u8; 32] {
    prove(JOIN, secret, nonce)
}

/// Connections that may wait at the door at once.
const KNOCKING: usize = 16;
/// How long a connection has to show it knows the secret.
const PATIENCE: Duration = Duration::from_secs(10);
/// Wrong tries an address has before it must wait [`LOCKOUT`].
const TRIES: u8 = 5;
const LOCKOUT: Duration = Duration::from_secs(30);

/// Holds newcomers to a private game until they prove they know its
/// password or join code. They have no seat and learn nothing before that.
pub(super) struct Door {
    secret: String,
    refusal: &'static str,
    knocking: Vec<(Wire, Nonce, Instant)>,
    wrong: HashMap<IpAddr, (u8, Instant)>,
}

impl Door {
    pub fn new(access: &Access) -> Option<Self> {
        Some(Self {
            secret: access.secret()?.to_owned(),
            refusal: match access {
                Access::Invite(_) => "Wrong join code.",
                _ => "Wrong password.",
            },
            knocking: vec![],
            wrong: HashMap::new(),
        })
    }

    fn address(wire: &Wire) -> Option<IpAddr> {
        wire.socket.peer_addr().ok().map(|a| a.ip())
    }

    /// A new connection. Returns it when it is turned away at once.
    pub fn knock(&mut self, mut wire: Wire) -> Option<Wire> {
        self.wrong.retain(|_, (_, at)| at.elapsed() < LOCKOUT);
        let locked_out = Self::address(&wire)
            .and_then(|ip| self.wrong.get(&ip))
            .is_some_and(|(tries, _)| *tries >= TRIES);
        if locked_out {
            let text = "Too many wrong tries. Wait 30 seconds.".to_owned();
            let _ = wire.send(&transport::Reply::Notice(text));
            return Some(wire);
        }
        let mut nonce = Nonce::default();
        if self.knocking.len() < KNOCKING
            && getrandom::fill(&mut nonce).is_ok()
            && wire.send(&transport::Reply::Locked(nonce)).is_ok()
        {
            self.knocking.push((wire, nonce, Instant::now()));
        }
        None
    }

    /// The next connection that proved itself. Those turned away go to
    /// `closing`, so they still hear why.
    pub fn admit(&mut self, closing: &mut Vec<(Wire, Instant)>) -> Option<Wire> {
        for i in (0..self.knocking.len()).rev() {
            let (wire, nonce, since) = &mut self.knocking[i];
            let proof = match wire.receive::<transport::Request>(256) {
                Ok(None) if since.elapsed() < PATIENCE => continue,
                Ok(Some(transport::Request::Unlock(proof))) => proof,
                _ => {
                    self.knocking.swap_remove(i);
                    continue;
                }
            };
            let right = proven(JOIN, &self.secret, nonce, &proof);
            let (mut wire, ..) = self.knocking.swap_remove(i);
            let ip = Self::address(&wire);
            if right {
                if let Some(ip) = ip {
                    self.wrong.remove(&ip);
                }
                return Some(wire);
            }
            if let Some(ip) = ip {
                let (tries, at) = self.wrong.entry(ip).or_insert((0, Instant::now()));
                (*tries, *at) = (tries.saturating_add(1), Instant::now());
            }
            let _ = wire.send(&transport::Reply::Refused(self.refusal.into()));
            closing.push((wire, Instant::now()));
        }
        None
    }
}

/// Ports a hosted game listens on for searches: the first one free, so
/// several games on one computer can all be found.
const FIND_PORTS: std::ops::Range<u16> = 47640..47648;
const FIND_TAG: &[u8] = b"FCLAN1";

/// "Which games are there?", or with a proof "where is the game with this
/// join code?".
#[derive(Serialize, Deserialize)]
struct Search {
    nonce: Nonce,
    proof: Option<Proof>,
}

/// What a hosted game says about itself.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Listing {
    /// Tells one game from another when it answers on several addresses.
    id: u64,
    nonce: Nonce,
    protocol: Vec<u8>,
    pub name: String,
    port: u16,
    pub players: u8,
    pub capacity: u8,
    pub map: String,
    pub mode: GameMode,
    pub password: bool,
}

fn pack(item: &impl Serialize) -> io::Result<Vec<u8>> {
    let mut bytes = FIND_TAG.to_vec();
    bytes.extend(postcard::to_stdvec(item).map_err(io::Error::other)?);
    Ok(bytes)
}

fn unpack<T: for<'a> Deserialize<'a>>(bytes: &[u8]) -> Option<T> {
    postcard::from_bytes(bytes.strip_prefix(FIND_TAG)?).ok()
}

/// Answers searches on the local network.
pub(super) struct Beacon {
    socket: UdpSocket,
    /// Set for an invite-only game, which answers only to its code.
    code: Option<String>,
    listing: Listing,
}

impl Beacon {
    pub fn open(hosting: &Hosting, port: u16) -> io::Result<Self> {
        let socket = FIND_PORTS
            .into_iter()
            .find_map(|p| UdpSocket::bind((Ipv4Addr::UNSPECIFIED, p)).ok())
            .ok_or_else(|| io::Error::other("no free port to answer searches on"))?;
        socket.set_nonblocking(true)?;
        Ok(Self {
            socket,
            code: match &hosting.access {
                Access::Invite(code) => Some(code.clone()),
                _ => None,
            },
            listing: Listing {
                id: getrandom::u64().map_err(|e| io::Error::other(e.to_string()))?,
                nonce: Nonce::default(),
                protocol: transport::VERSION.to_vec(),
                name: hosting.name.trim().to_owned(),
                port,
                players: 0,
                capacity: hosting.max_players,
                map: hosting.map.clone(),
                mode: hosting.mode,
                password: matches!(hosting.access, Access::Password(_)),
            },
        })
    }

    pub fn answer(&mut self, players: usize, map: &str, mode: GameMode) {
        let mut buf = [0; 256];
        // Bounded, so a flood of searches cannot hold up a tick.
        for _ in 0..8 {
            let (size, from) = match self.socket.recv_from(&mut buf) {
                Ok(got) => got,
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => return,
                // Windows reports an earlier answer nobody took here.
                Err(_) => continue,
            };
            let Some(search) = unpack::<Search>(&buf[..size]) else {
                continue;
            };
            let wanted = match (&self.code, &search.proof) {
                (None, None) => true,
                (Some(code), Some(proof)) => proven(FIND, code, &search.nonce, proof),
                _ => false,
            };
            if !wanted {
                continue;
            }
            self.listing.nonce = search.nonce;
            self.listing.players = players.min(MAX_PLAYERS) as u8;
            self.listing.mode = mode;
            if self.listing.map != map {
                self.listing.map = map.to_owned();
            }
            if let Ok(bytes) = pack(&self.listing) {
                let _ = self.socket.send_to(&bytes, from);
            }
        }
    }
}

/// This computer's address on the network, for the host to pass on. Choosing
/// a route sends nothing.
pub fn local_address() -> Option<Ipv4Addr> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    socket.connect((Ipv4Addr::new(192, 0, 2, 1), 9)).ok()?;
    match socket.local_addr().ok()?.ip() {
        IpAddr::V4(ip) if !ip.is_loopback() && !ip.is_unspecified() => Some(ip),
        _ => None,
    }
}

/// A game found on the local network.
#[derive(Clone, Debug)]
pub struct Found {
    pub address: String,
    pub listing: Listing,
}

impl Found {
    /// Whether this build of the game can join it.
    pub fn joinable(&self) -> bool {
        self.listing.protocol == transport::VERSION
    }
}

const SEARCH_TIME: Duration = Duration::from_millis(900);

/// Looks for hosted games on the local network: every listed one, or the one
/// with a join code. Takes about a second.
pub fn find(code: Option<&str>) -> io::Result<Vec<Found>> {
    let mut nonce = Nonce::default();
    getrandom::fill(&mut nonce).map_err(|e| io::Error::other(e.to_string()))?;
    let search = pack(&Search {
        nonce,
        proof: code.map(|code| prove(FIND, code, &nonce)),
    })?;
    // A broadcast leaves by one network only, so also send it from this
    // computer's main address.
    let sockets: Vec<_> = [Some(Ipv4Addr::UNSPECIFIED), local_address()]
        .into_iter()
        .flatten()
        .filter_map(|ip| {
            let socket = UdpSocket::bind((ip, 0)).ok()?;
            socket.set_broadcast(true).ok()?;
            socket.set_nonblocking(true).ok()?;
            Some(socket)
        })
        .collect();
    if sockets.is_empty() {
        return Err(io::Error::other("no network"));
    }
    let ask = || {
        for port in FIND_PORTS {
            for socket in &sockets {
                let _ = socket.send_to(&search, (Ipv4Addr::BROADCAST, port));
            }
            let _ = sockets[0].send_to(&search, (Ipv4Addr::LOCALHOST, port));
        }
    };
    let start = Instant::now();
    let mut found: Vec<Found> = vec![];
    ask();
    let mut asked_again = false;
    while start.elapsed() < SEARCH_TIME {
        if !asked_again && start.elapsed() > SEARCH_TIME / 3 {
            asked_again = true;
            ask();
        }
        let mut buf = [0; 512];
        for socket in &sockets {
            for _ in 0..64 {
                let (size, from) = match socket.recv_from(&mut buf) {
                    Ok(got) => got,
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                    Err(_) => continue,
                };
                if let Some(listing) = unpack::<Listing>(&buf[..size])
                    && listing.nonce == nonce
                    && sound(&listing)
                {
                    note(&mut found, from, listing);
                }
            }
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    found.sort_by(|a, b| a.listing.name.cmp(&b.listing.name));
    Ok(found)
}

/// Whether an answer is fit to show. Anyone on the network can send one.
fn sound(l: &Listing) -> bool {
    l.port != 0
        && l.capacity > 0
        && usize::from(l.capacity) <= MAX_PLAYERS
        && l.players <= l.capacity
        && !l.name.is_empty()
        && l.name.chars().count() <= NAME_LIMIT
        && !l.name.chars().any(char::is_control)
        && crate::sim::maps::valid_slug(&l.map)
}

fn note(found: &mut Vec<Found>, from: SocketAddr, listing: Listing) {
    let address = SocketAddr::new(from.ip(), listing.port).to_string();
    if let Some(known) = found.iter_mut().find(|f| f.listing.id == listing.id) {
        // Over loopback the host is its server's admin, so prefer that.
        if from.ip().is_loopback() {
            known.address = address;
        }
    } else if found.len() < 64 {
        found.push(Found { address, listing });
    }
}

/// A free port for a hosted game, the usual one first.
#[cfg(feature = "client")]
fn free_port() -> io::Result<u16> {
    (4762..4782)
        .find(|&port| {
            let any = (Ipv4Addr::UNSPECIFIED, port);
            std::net::TcpListener::bind(any).is_ok() && UdpSocket::bind(any).is_ok()
        })
        .ok_or_else(|| io::Error::other("No free network port for a server."))
}

/// The server a player hosts. It stops when this is dropped.
#[cfg(feature = "client")]
pub struct Hosted {
    child: std::process::Child,
    pub hosting: Hosting,
    /// The last thing the server said went wrong.
    trouble: std::sync::Arc<std::sync::Mutex<String>>,
}

#[cfg(feature = "client")]
impl Hosted {
    pub fn start(hosting: Hosting) -> io::Result<Self> {
        Self::start_with(&std::env::current_exe()?, hosting)
    }

    pub fn start_with(program: &std::path::Path, mut hosting: Hosting) -> io::Result<Self> {
        use std::io::{BufRead, Write};
        use std::process::{Command, Stdio};
        hosting.check().map_err(io::Error::other)?;
        hosting.port = free_port()?;
        let mut child = Command::new(program)
            .arg("--host")
            .stdin(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        let trouble = std::sync::Arc::new(std::sync::Mutex::new(String::new()));
        if let Some(stderr) = child.stderr.take() {
            let trouble = trouble.clone();
            std::thread::spawn(move || {
                for line in io::BufReader::new(stderr).lines().map_while(Result::ok) {
                    eprintln!("{line}");
                    *trouble.lock().unwrap_or_else(|e| e.into_inner()) = line;
                }
            });
        }
        let mut order = serde_json::to_vec(&hosting)?;
        order.push(b'\n');
        let sent = child
            .stdin
            .as_mut()
            .ok_or_else(|| io::Error::other("no way to reach the server"))
            .and_then(|input| input.write_all(&order).and_then(|()| input.flush()));
        let hosted = Self {
            child,
            hosting,
            trouble,
        };
        sent.map(|()| hosted)
    }

    /// Where the host joins.
    pub fn address(&self) -> String {
        format!("127.0.0.1:{}", self.hosting.port)
    }

    /// What this server asks of newcomers, for the host's own join.
    pub fn secret(&self) -> Option<String> {
        self.hosting.access.secret().map(str::to_owned)
    }

    /// Why the server is no longer running, once it is not.
    pub fn stopped(&mut self) -> Option<String> {
        match self.child.try_wait() {
            Ok(None) => None,
            _ => {
                let why = self.trouble.lock().unwrap_or_else(|e| e.into_inner());
                Some(if why.is_empty() {
                    "The server stopped.".into()
                } else {
                    format!("The server stopped: {why}")
                })
            }
        }
    }
}

#[cfg(feature = "client")]
impl Drop for Hosted {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Joins a game hosted on this computer, waiting for it to come up.
#[cfg(feature = "client")]
pub fn join_own(
    address: &str,
    secret: Option<String>,
    mut progress: impl FnMut(super::Progress),
) -> io::Result<super::Client> {
    let start = Instant::now();
    while let Err(e) = std::net::TcpStream::connect(address) {
        if start.elapsed() > Duration::from_secs(30) {
            return Err(e);
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    super::Client::join_held(address, 0, secret, &mut progress)
}

/// Runs the server for `--host`: settings on standard input, gone when that
/// input closes.
pub fn main() -> io::Result<()> {
    let mut line = String::new();
    io::stdin().read_line(&mut line)?;
    let hosting: Hosting = serde_json::from_str(&line)?;
    std::thread::spawn(|| {
        let _ = io::copy(&mut io::stdin(), &mut io::sink());
        std::process::exit(0);
    });
    super::game_log::enable_server();
    run(hosting)
}

fn run(hosting: Hosting) -> io::Result<()> {
    hosting.check().map_err(io::Error::other)?;
    let (level, _, _, scene) =
        crate::sim::maps::load_slug(&hosting.map, crate::map_art::read_scene)?;
    let mut art = crate::map_art::preload(std::path::Path::new("assets"));
    art.push(scene);
    let listener = std::net::TcpListener::bind((Ipv4Addr::UNSPECIFIED, hosting.port))?;
    super::serve_hosted(
        listener,
        level,
        &hosting.skills(),
        hosting.mode,
        art,
        &[],
        Some(&hosting),
    )
}

#[cfg(all(test, feature = "client"))]
mod tests {
    use super::super::{Client, Input, Phase};
    use super::*;

    fn game(access: Access) -> Hosting {
        Hosting {
            name: "Ben's range".into(),
            port: free_port().unwrap(),
            map: "range".into(),
            mode: GameMode::Deathmatch,
            max_players: 4,
            access,
            rules: Rules::default(),
        }
    }

    /// Runs the game and returns where to join it.
    fn start(hosting: &Hosting) -> String {
        let run_it = hosting.clone();
        std::thread::spawn(move || run(run_it).unwrap());
        let address = format!("127.0.0.1:{}", hosting.port);
        let deadline = Instant::now() + Duration::from_secs(20);
        while std::net::TcpStream::connect(&address).is_err() {
            assert!(Instant::now() < deadline, "the server never came up");
            std::thread::sleep(Duration::from_millis(50));
        }
        address
    }

    fn join(address: &str, secret: Option<&str>) -> io::Result<Client> {
        Client::join(address, 0, secret.map(str::to_owned), |_| {})
    }

    /// Plays until `done`, which gets the client after each tick.
    fn play(client: &mut Client, done: impl Fn(&Client) -> bool) {
        let (mut map, mut player) = client.world();
        for _ in 0..64 * 8 {
            client
                .update(Input::default(), &mut player, &mut map)
                .unwrap();
            if done(client) {
                return;
            }
            std::thread::sleep(Duration::from_millis(15));
        }
        panic!("never happened; console: {:?}", client.console());
    }

    // Ports are picked by looking, so these run as one test, not at once.
    #[test]
    fn hosted_games_are_found_guarded_and_run_as_set() {
        // Open to all: listed, with the rules the host chose.
        let mut open = game(Access::Public);
        open.max_players = 3;
        open.mode = GameMode::Team;
        open.rules = Rules {
            iff: Iff::Off,
            enemy_map: radar::EnemyMap::OFF,
            team_kills: 7,
            bots: 1,
            respawns: Respawns::Team(6),
            sun: Some(120),
            ..Rules::default()
        };
        let address = start(&open);
        let mut host = join(&address, None).unwrap();
        play(&mut host, |c| c.admin() && c.scores().len() == 2);
        assert_eq!(host.iff(), Iff::Off);
        assert_eq!(host.enemy_map(), radar::EnemyMap::OFF);
        assert_eq!(host.respawns(), Respawns::Team(6));
        assert_eq!(host.environment().sun, Some(120));
        assert_eq!(host.game().unwrap().mode, GameMode::Team);
        assert!(host.console().iter().any(|l| l.contains("You host")));
        // The default password lets nobody take over.
        host.say("/logout".into());
        play(&mut host, |c| !c.admin());
        std::thread::sleep(Duration::from_millis(1100));
        host.say("/login admin".into());
        play(&mut host, |c| {
            c.console().iter().any(|l| l.contains("Wrong admin"))
        });
        assert!(!host.admin());
        // The third seat is the last one.
        let _guest = join(&address, None).unwrap();
        let error = join(&address, None).err().unwrap();
        assert!(error.to_string().contains("full (3/3"), "{error}");

        // Behind a password: listed as such, and shut without it.
        let word = "open sesame";
        let mut locked = game(Access::Password(word.into()));
        locked.name = "Locked".into();
        let address = start(&locked);
        for wrong in [None, Some("open-sesame")] {
            let error = join(&address, wrong).err().unwrap();
            assert_eq!(error.kind(), io::ErrorKind::PermissionDenied, "{error}");
        }
        let mut client = join(&address, Some(word)).unwrap();
        play(&mut client, |c| c.id != 0);
        // Reconnecting, as after a map switch, remembers the password.
        client.error = Some("lost".into());
        client.reconnect(true);
        for _ in 0..400 {
            client.reconnect(false);
            if client.error.is_none() && !client.retrying() {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(client.error.is_none(), "{:?}", client.error);

        // Invite only: hidden, and found by its code alone.
        let code = new_code().unwrap();
        let mut hidden = game(Access::Invite(code.clone()));
        hidden.name = "Hidden".into();
        let address = start(&hidden);
        let listed = find(None).unwrap();
        let named = |name: &str| listed.iter().find(|f| f.listing.name == name);
        let shown = named("Ben's range").expect("a public game is listed");
        assert!(shown.joinable() && !shown.listing.password);
        assert_eq!(
            (shown.listing.capacity, shown.listing.mode),
            (3, GameMode::Team)
        );
        assert!(
            named("Locked")
                .expect("a locked game is listed")
                .listing
                .password
        );
        assert!(named("Hidden").is_none());
        assert!(find(Some("22222222")).unwrap().is_empty());
        let found = find(Some(&code)).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].address, address, "the host joins over loopback");
        assert!(join(&found[0].address, Some(&code)).is_ok());
        // Guessing soon has to wait, even with the right code after it.
        for _ in 0..TRIES {
            assert!(join(&address, Some("33333333")).is_err());
        }
        let error = join(&address, Some(&code)).err().unwrap();
        assert!(error.to_string().contains("Wait"), "{error}");
        let _ = Phase::Live;
    }

    #[test]
    fn codes_read_back_as_people_type_them() {
        let code = new_code().unwrap();
        let shown = show_code(&code);
        assert_eq!(shown.len(), CODE_LENGTH + 1);
        assert_eq!(read_code(&shown.to_lowercase()).as_deref(), Some(&*code));
        for bad in ["", "ABCD", "ABCD-EFG0", "ABCD-EFGHJ", "ÄBCD-EFGH"] {
            assert_eq!(read_code(bad), None, "{bad}");
        }
    }

    #[test]
    fn settings_that_cannot_run_are_explained() {
        let good = game(Access::Public);
        assert_eq!(good.check(), Ok(()));
        let bad = |change: fn(&mut Hosting)| {
            let mut hosting = good.clone();
            change(&mut hosting);
            hosting.check().unwrap_err()
        };
        assert!(bad(|h| h.name = "  ".into()).contains("name"));
        assert!(bad(|h| h.max_players = 1).contains("2 to 20"));
        assert!(bad(|h| h.max_players = 21).contains("2 to 20"));
        assert!(bad(|h| h.rules.bots = 4).contains("Bots"));
        assert!(bad(|h| h.access = Access::Password("abc".into())).contains("password"));
        assert!(bad(|h| h.access = Access::Invite("nope".into())).contains("code"));
        assert!(bad(|h| h.map = "../range".into()).contains("settings"));
        // What the menu sends is what the server reads.
        let line = serde_json::to_string(&good).unwrap();
        assert!(!line.contains('\n'));
        assert_eq!(serde_json::from_str::<Hosting>(&line).unwrap(), good);
    }
}
