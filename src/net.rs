use crate::injury::{self, Health};
use crate::rewind;
use crate::shot_trace::{self, ShotTrace};
use crate::sim::rocket::{self, Launch, Rocket};
use crate::sim::tuning::{Knob, Tuning};
use crate::sim::*;
use bevy::prelude::*;
use respawns::Respawns;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{
    io::{self, Read, Write},
    net::{TcpListener, TcpStream},
    time::{Duration, Instant},
};

pub use crate::sim::DT;
const TICK: Duration = Duration::from_nanos(15_625_000);
// At most a quarter second of discarded deadlines, recovered over up to eight
// normal ticks when movement is uninterrupted.
const MAX_RECOVERY: u8 = 16;
#[path = "delta.rs"]
mod delta;
#[path = "editing.rs"]
pub mod editing;
#[path = "radar.rs"]
pub mod radar;
#[path = "respawns.rs"]
pub mod respawns;
// At 64 Hz, allow up to 94 ms for a split input batch to arrive.
const INPUT_GRACE: u8 = 6;
#[path = "game_log.rs"]
pub mod game_log;
#[path = "hosting.rs"]
pub mod hosting;
#[path = "kill_view.rs"]
pub(crate) mod kill_view;
#[cfg(feature = "client")]
#[path = "map_cache.rs"]
pub mod map_cache;
#[path = "map_join.rs"]
mod map_join;
#[path = "map_state.rs"]
mod map_state;
#[path = "scene_delta.rs"]
mod scene_delta;
#[path = "server_metrics.rs"]
mod server_metrics;
#[path = "transport.rs"]
mod transport;
pub use kill_view::{AFTER as KILL_TAIL, BEFORE as KILL_LEAD};
const LIMIT: usize = 256 * 1024;
/// Seats per server, humans and bots together.
pub const MAX_PLAYERS: usize = 20;
/// Bots never take the last seat, so a human can always join.
const MAX_BOTS: usize = MAX_PLAYERS - 1;
/// Bots fill seats from the top down, leaving the low seats to humans.
fn bot_seat(index: usize) -> usize {
    MAX_PLAYERS - 1 - index
}

// TCP preserves input order and delivers every shot once per connection.
// Keep partial frames across ticks. Drop stalled peers instead of blocking the range.
struct Wire {
    socket: TcpStream,
    input: Vec<u8>,
    output: Vec<u8>,
    last_read: Instant,
    last_edit: Option<Instant>,
    /// How long the peer may send nothing before it counts as stalled.
    patience: Duration,
}
/// A peer that sends nothing for this long has stalled.
const STALL: Duration = Duration::from_secs(8);
impl Wire {
    fn new(socket: TcpStream) -> io::Result<Self> {
        socket.set_nonblocking(true)?;
        socket.set_nodelay(true)?;
        Ok(Self {
            socket,
            input: vec![],
            output: vec![],
            last_read: Instant::now(),
            last_edit: None,
            patience: STALL,
        })
    }
    // A client rebuilding a large imported scene can miss several input
    // ticks. Bound the grace period even if other admins continue editing.
    fn send_live_edit(&mut self, update: &transport::Reply) -> io::Result<()> {
        self.send(update)?;
        if self.last_edit.is_none_or(|sent| self.last_read > sent) {
            self.last_edit = Some(Instant::now());
        }
        Ok(())
    }

    fn receive<T: DeserializeOwned>(&mut self, max: usize) -> io::Result<Option<T>> {
        let mut buf = [0; 8192];
        loop {
            if self.input.len() >= 2 {
                let size = u16::from_be_bytes([self.input[0], self.input[1]]) as usize;
                if size > max {
                    return Err(io::Error::other("oversize frame"));
                }
                if self.input.len() >= size + 2 {
                    let item = transport::decode(&self.input[2..size + 2])?;
                    self.input.drain(..size + 2);
                    return Ok(Some(item));
                }
            }
            if self.input.len() > max + 2 {
                return Err(io::Error::other("invalid or stalled connection"));
            }
            match self.socket.read(&mut buf) {
                Ok(0) => return Err(io::Error::other("disconnected")),
                Ok(n) => {
                    server_metrics::received(false, n);
                    self.input.extend_from_slice(&buf[..n]);
                    self.last_read = Instant::now();
                }
                // Stalled means the peer has sent nothing for `patience`
                // (8 s, longer while it loads a map). Data that waits in the
                // socket while this side is busy is read above, not taken
                // for a stall.
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                    if self.last_read.elapsed() > self.patience
                        && self
                            .last_edit
                            .is_none_or(|sent| sent.elapsed() > Duration::from_secs(30))
                    {
                        return Err(io::Error::other("invalid or stalled connection"));
                    }
                    return Ok(None);
                }
                Err(e) => return Err(e),
            }
        }
    }
    fn send(&mut self, item: &impl Serialize) -> io::Result<()> {
        self.send_encoded(transport::encode(item)?)
    }
    fn send_encoded(&mut self, data: Vec<u8>) -> io::Result<()> {
        let len = u16::try_from(data.len()).map_err(io::Error::other)?;
        server_metrics::sent(false, 2 + data.len());
        self.output.extend(len.to_be_bytes());
        self.output.extend(data);
        self.flush()
    }
    fn flush(&mut self) -> io::Result<()> {
        if self.output.len() > LIMIT {
            return Err(io::Error::other("send backlog"));
        }
        while !self.output.is_empty() {
            match self.socket.write(&self.output) {
                Ok(0) => return Err(io::Error::other("closed socket")),
                Ok(n) => {
                    self.output.drain(..n);
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                Err(e) => return Err(e),
            }
        }
        Ok(())
    }
    /// One step of closing without losing what was sent last. Closing a
    /// socket that holds unread input resets the connection, and Windows then
    /// throws away data the peer has not read yet. So send the rest, end this
    /// side and discard input until the peer closes too. True once it has.
    fn hang_up(&mut self) -> bool {
        if self.flush().is_err() {
            return true;
        }
        if self.output.is_empty() {
            let _ = self.socket.shutdown(std::net::Shutdown::Write);
        }
        let mut buf = [0; 8192];
        // Bounded, so a peer that never stops sending cannot hold up a tick.
        for _ in 0..16 {
            match self.socket.read(&mut buf) {
                Ok(0) => return true,
                Ok(_) => {}
                Err(e) => return e.kind() != io::ErrorKind::WouldBlock,
            }
        }
        false
    }
}
/// How long a connection may take to close after a refusal.
const HANG_UP: Duration = Duration::from_secs(5);

#[derive(Clone, Copy, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct Input {
    #[serde(default)]
    pub respawn: bool,
    pub seq: u64,
    pub movement: Vec2,
    pub yaw: f32,
    pub pitch: f32,
    #[serde(default)]
    pub peek: i8,
    #[serde(default)]
    pub jump: bool,
    pub duck: bool,
    pub prone: bool,
    pub jog: bool,
    /// Held shuffle walk (#208).
    #[serde(default)]
    pub shuffle: bool,
    pub aim: bool,
    pub fire: bool,
    pub reload: bool,
    pub calibration: bool,
    /// Throw a frag grenade on this tick.
    #[serde(default)]
    pub throw: bool,
    /// Put this weapon in hand on this tick.
    #[serde(default)]
    pub switch: Option<WeaponSlot>,
    /// On a trigger pull, the server tick (with its fraction) at which the
    /// shooter saw the other soldiers. The bullet flies against those poses,
    /// within [`rewind::MAX_TICKS`] (#162).
    #[serde(default)]
    pub shown: Option<rewind::View>,
    /// Open or close the door the player looks at, on this tick (#270).
    #[serde(default)]
    pub interact: bool,
    /// Fly through the map as an admin (#616). While it is on, `jump` and
    /// `duck` are held keys that rise and sink.
    #[serde(default)]
    pub noclip: bool,
    /// The rifle's flashlight is switched on.
    #[serde(default)]
    pub torch: bool,
}
impl Input {
    /// What a soldier may still do during freeze time: look, aim, reload and
    /// switch weapons, but not move, change stance or attack (#257).
    pub fn frozen(self) -> Self {
        Self {
            movement: Vec2::ZERO,
            peek: 0,
            jump: false,
            duck: false,
            prone: false,
            jog: false,
            shuffle: false,
            fire: false,
            throw: false,
            ..self
        }
    }
    /// What a noclip flier may do: move and look, nothing that touches
    /// anyone else (#616).
    pub fn inspecting(self) -> Self {
        Self {
            fire: false,
            reload: false,
            throw: false,
            interact: false,
            switch: None,
            shown: None,
            peek: 0,
            ..self
        }
    }
    pub fn apply(self, p: &mut Player, map: &Range) -> Option<Shot> {
        if p.health.hp == 0 {
            // Dying drops a building throw; the grenade stays unthrown.
            p.charge = 0.;
            p.torch = false;
            return None;
        }
        p.torch = self.torch && p.can_light();
        p.restock();
        p.set_prone(self.prone);
        let yaw = p.limited_yaw(self.yaw);
        let turn = (yaw - p.yaw + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU)
            - std::f32::consts::PI;
        p.yaw = yaw;
        p.pitch = self.pitch.clamp(-1.47, 1.47);
        if p.noclip != self.noclip {
            p.noclip = self.noclip;
            if !self.noclip {
                p.land_from_flight(map);
            }
        }
        if p.noclip {
            // A flier inspects: nothing hurts them and they cannot fire,
            // throw, reload or open doors (see `Input::inspecting`).
            p.health.shield = p.health.shield.max(1);
            let rise = f32::from(u8::from(self.jump)) - f32::from(u8::from(self.duck));
            p.fly(self.movement, rise, self.jog, DT);
            return None;
        }
        // Through a scope the sprint key holds breath instead.
        p.jog = self.jog && !p.optic_up();
        p.breathe(self.jog, DT);
        p.shuffle = self.shuffle;
        if self.calibration {
            p.recoil = 0.;
            p.kick = 0.;
        }
        p.calibration = self.calibration;
        if let Some(slot) = self.switch {
            p.switch_weapon(slot);
        }
        p.rechamber &= self.aim;
        let raise = match p.slot {
            WeaponSlot::Rifle => !p.rechamber && p.reload <= 0.,
            WeaponSlot::Pistol => p.ready() && p.reload <= 0.,
            // Binoculars come up to the eyes once they are in hand (#680).
            WeaponSlot::Binoculars => p.ready(),
            WeaponSlot::Rocket => p.ready() && p.rocket_reload <= 0.,
            _ => false,
        };
        let zoom = if self.aim && raise { 1. } else { 0. };
        let handling = if p.slot == WeaponSlot::Rocket {
            crate::sim::rocket::ADS_SPEED
        } else {
            p.arm().specs().ads_speed
        };
        let step = DT * 6. * p.health.steadiness() * handling;
        p.ads += (zoom - p.ads).clamp(-step, step);
        if self.jump && !self.duck && !self.prone {
            p.try_jump(map, self.movement);
        }
        p.air_strafe(self.movement, turn, DT);
        p.walk(map, self.movement, self.duck, DT);
        if p.health.hp == 0 {
            p.charge = 0.;
            return None;
        }
        p.peek(map, self.peek, DT);
        // Spawn protection runs out, or ends the moment the player attacks.
        if p.health.shield > 0 {
            p.health.shield = if self.fire || self.throw {
                0
            } else {
                p.health.shield - 1
            };
        }
        // Holding the trigger with a grenade in hand builds the throw;
        // releasing it throws (see `throws` and `smokes`).
        if self.fire && matches!(p.slot, WeaponSlot::Frag | WeaponSlot::Smoke) {
            p.charge_throw(DT);
        }
        p.tick(map, self.fire, self.reload, DT)
    }
    /// Whether this tick throws a frag: the quick-throw key, or releasing the
    /// trigger after building a throw with a frag in hand. Call after
    /// [`Input::apply`].
    pub fn throws(&self, p: &Player) -> bool {
        self.throw || self.releases(p, WeaponSlot::Frag)
    }
    /// Whether this tick throws the smoke grenade held in hand.
    pub fn smokes(&self, p: &Player) -> bool {
        self.releases(p, WeaponSlot::Smoke)
    }
    fn releases(&self, p: &Player, slot: WeaponSlot) -> bool {
        !self.fire && p.slot == slot && p.charge > 0.
    }
    /// Whether this tick sets down the motion sensor held in hand (#209).
    pub fn deploys(&self, p: &Player) -> bool {
        self.fire && p.slot == WeaponSlot::Sensor
    }
    /// Whether this tick marks the spot the binoculars look at (#680).
    pub fn marks(&self, p: &Player) -> bool {
        self.fire && p.binoculars_up()
    }
    /// Whether this tick fires the 40mm launcher held in hand.
    pub fn launches(&self, p: &Player) -> bool {
        self.fire && p.slot == WeaponSlot::Launcher && p.ready()
    }
    /// Whether this tick fires the rocket launcher held in hand.
    pub fn rockets(&self, p: &Player) -> bool {
        self.fire && p.slot == WeaponSlot::Rocket && p.ready()
    }
}
#[derive(Serialize, Deserialize, Clone, Copy)]
pub struct Event {
    pub victim: Option<u64>,
    #[serde(skip)]
    pub tick: u64,
    pub id: u64,
    pub shooter: u64,
    pub seq: u64,
    pub shot: Shot,
    /// False when the shot is fired, true when its bullet lands. A landed
    /// event carries the hit, the strike and the victim.
    pub landed: bool,
    /// The rifle that fired it, so every listener hears that rifle (#240).
    pub rifle: RifleVariant,
    /// Ticks the bullet rewinds other soldiers by: its shooter's view (#162).
    #[serde(skip)]
    pub rewind: rewind::Clock,
}
/// The action the remote soldier’s hands should follow. The reload timer stays
/// independent: a rifle can begin a magazine change during a bolt cycle.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum HandAction {
    #[default]
    None,
    Bolt(f32),
    Frag(f32),
    Smoke(f32),
    /// Seconds since release, even if the last grenade emptied its slot.
    Throw(f32),
}

impl HandAction {
    fn of(p: &Player) -> Self {
        if p.health.hp == 0 {
            return Self::None;
        }
        let specs = p.rifle.specs();
        match p.slot {
            // A switch to optics or a launcher takes precedence over a
            // previous throw. An empty grenade slot returns to the rifle.
            WeaponSlot::Rifle | WeaponSlot::Frag | WeaponSlot::Smoke if p.frag_cooldown > 0. => {
                Self::Throw(FRAG_COOLDOWN_SECONDS - p.frag_cooldown)
            }
            WeaponSlot::Frag => Self::Frag(p.throw_strength()),
            WeaponSlot::Smoke => Self::Smoke(p.throw_strength()),
            WeaponSlot::Rifle if specs.bolt_action && p.cooldown > 0. => {
                Self::Bolt((1. - p.cooldown / specs.cooldown).clamp(0., 1.))
            }
            _ => Self::None,
        }
    }

    /// Interpolate within a stroke only. Keep the release, switch and
    /// start of the next cycle on their actual snapshot boundaries.
    pub(crate) fn blend(self, next: Self, t: f32) -> Self {
        match (self, next) {
            (Self::Bolt(a), Self::Bolt(b)) if b >= a => Self::Bolt(a.lerp(b, t)),
            (Self::Frag(a), Self::Frag(b)) if b >= a => Self::Frag(a.lerp(b, t)),
            (Self::Smoke(a), Self::Smoke(b)) if b >= a => Self::Smoke(a.lerp(b, t)),
            (Self::Throw(a), Self::Throw(b)) if b >= a => Self::Throw(a.lerp(b, t)),
            _ => self,
        }
    }
}

/// Another soldier as a snapshot shows them. Fields only drawn, not
/// simulated, travel coarsened so a full server's snapshot fits one datagram.
#[derive(Serialize, Deserialize, Clone, Copy)]
#[serde(into = "WirePose", from = "WirePose")]
pub struct Pose {
    pub stride: f32,
    pub speed: Vec3,
    /// Health left, zero once down. Teammates show it while spectated (#267).
    pub hp: u8,
    pub id: u64,
    pub feet: Vec3,
    pub height: f32,
    pub yaw: f32,
    /// Where the soldier looks up or down, for the killcam (#252).
    pub pitch: f32,
    pub lean: f32,
    /// In the air after a takeoff; clears on the landing that follows.
    pub jumped: bool,
    /// Shuffle walking, so footsteps stay hushed (#208).
    pub shuffle: bool,
    /// Seconds left on the server's reload timer, zero when not reloading.
    pub reload: f32,
    /// Rounds left in the held weapon, for the killcam (#341).
    pub ammo: u8,
    /// How far recoil has thrown the aim, in radians, so the killcam's
    /// crosshair opens with the killer's shots (#415).
    pub recoil: f32,
    /// Aiming down the sights, so a replay raises the rifle and zooms with
    /// the soldier (#496).
    pub aiming: bool,
    /// Binoculars in hand, so others see them instead of the rifle (#723).
    pub glasses: bool,
    /// The rifle's flashlight is lit.
    pub torch: bool,
    /// The rocket launcher in hand. `ammo` then says whether it is loaded
    /// and `reload` how much of changing the round is left.
    pub rocket: bool,
    /// The leg a wound makes the soldier favour, so everyone sees the limp.
    pub limp: injury::Limp,
    pub action: HandAction,
    /// The pistol in hand instead of the rifle.
    pub pistol: bool,
}
impl Pose {
    /// Seconds left on the rifle's own reload; `reload` times the rocket
    /// launcher's while that is in hand.
    pub fn rifle_reload(&self) -> f32 {
        if self.rocket { 0. } else { self.reload }
    }
    pub fn alive(&self) -> bool {
        self.hp > 0
    }

    /// Round-trip an offline observer sample through the live snapshot codec.
    #[cfg(feature = "client")]
    pub fn as_sent(self) -> Self {
        transport::decode(&transport::encode(&self).expect("encode pose")).expect("decode pose")
    }

    /// Soldier `id` as a snapshot shows them.
    pub fn of(id: u64, p: &Player) -> Self {
        Self {
            id,
            stride: p.stride,
            speed: p.speed,
            hp: p.health.hp,
            feet: p.feet,
            height: p.height,
            yaw: p.yaw,
            pitch: p.pitch,
            lean: p.lean,
            jumped: p.jumped,
            shuffle: p.shuffle,
            reload: p.reload.max(p.rocket_reload).max(0.),
            ammo: p.ammo_readout().in_magazine,
            recoil: p.recoil.hypot(p.kick),
            aiming: p.ads >= 0.5,
            glasses: p.slot == WeaponSlot::Binoculars,
            torch: p.torch && p.can_light(),
            rocket: p.slot == WeaponSlot::Rocket,
            limp: p.health.limp,
            action: HandAction::of(p),
            pistol: p.slot == WeaponSlot::Pistol,
        }
    }
}
/// The recoil a pose carries, in radians per step: six bits reach 0.126,
/// past the 0.085 recoil cap plus the sideways kick.
const RECOIL_STEP: f32 = 0.002;
/// Compact wire forms for [`Pose`] fields.
/// [`Pose`] on the wire: its two flags share one byte, which pays for the
/// rounds byte (#341) and keeps a full server's snapshot in one datagram.
#[derive(Serialize, Deserialize)]
struct WirePose {
    stride: f32,
    speed: [u8; 6],
    /// Health in bits 0 to 6 (it never passes 100), aiming in bit 7 (#496).
    hp: u8,
    #[serde(with = "packed::id")]
    id: u64,
    feet: Vec3,
    #[serde(with = "packed::centimetres")]
    height: f32,
    /// The [`injury::Limp`] in its two lowest bits: the heading moves by at
    /// most three units in the last place, as the smoke flag moves a
    /// grenade (#777).
    yaw: f32,
    #[serde(with = "packed::pitch")]
    pitch: f32,
    #[serde(with = "packed::signed_centimetres")]
    lean: f32,
    /// Bit 0 jumped, bit 1 shuffle, bits 2 to 7 the recoil in
    /// [`RECOIL_STEP`]s (#415). Older senders leave those bits clear.
    flags: u8,
    #[serde(with = "packed::fiftieths")]
    reload: f32,
    /// Rounds in bits 0 to 4. In the high three bits, 001 is the pistol,
    /// 010 the torch, 100 binoculars, 110 the rocket. Hand actions only
    /// occur without a pistol, binoculars or rocket, so 101 and 111
    /// signal a packed action with the torch off and on respectively.
    ammo: u8,
}
impl From<Pose> for WirePose {
    fn from(p: Pose) -> Self {
        let action = if p.pistol || p.glasses || p.rocket {
            HandAction::None
        } else {
            p.action
        };
        let (speed, active) = packed::speed::pack(p.speed, action);
        WirePose {
            stride: p.stride,
            speed,
            hp: p.hp.min(127) | u8::from(p.aiming) << 7,
            id: p.id,
            feet: p.feet,
            height: p.height,
            yaw: f32::from_bits(p.yaw.to_bits() & !3 | p.limp.bits()),
            pitch: p.pitch,
            lean: p.lean,
            flags: u8::from(p.jumped)
                | u8::from(p.shuffle) << 1
                | ((p.recoil / RECOIL_STEP).round().clamp(0., 63.) as u8) << 2,
            reload: p.reload,
            ammo: p.ammo.min(31)
                | u8::from(p.pistol || active) << 5
                | u8::from(p.torch || p.rocket) << 6
                | u8::from(p.glasses || p.rocket || active) << 7,
        }
    }
}
impl From<WirePose> for Pose {
    fn from(w: WirePose) -> Self {
        let (speed, action) = packed::speed::unpack(w.speed, w.ammo & 0xa0 == 0xa0);
        Pose {
            stride: w.stride,
            speed,
            action,
            hp: w.hp & 127,
            id: w.id,
            feet: w.feet,
            height: w.height,
            yaw: w.yaw,
            limp: injury::Limp::from_bits(w.yaw.to_bits()),
            pitch: w.pitch,
            lean: w.lean,
            jumped: w.flags & 1 != 0,
            shuffle: w.flags & 2 != 0,
            reload: w.reload,
            ammo: w.ammo & 31,
            pistol: w.ammo >> 5 == 1,
            recoil: f32::from(w.flags >> 2) * RECOIL_STEP,
            aiming: w.hp & 128 != 0,
            glasses: w.ammo >> 5 == 4,
            torch: matches!(w.ammo >> 5, 2 | 7),
            rocket: w.ammo >> 5 == 6,
        }
    }
}
mod packed {
    use bevy::math::Vec3;
    use serde::{Deserialize, Deserializer, Serializer};

    /// Metres as whole centimetres in a byte, 0 to 2.55 m.
    pub mod centimetres {
        use super::*;
        pub fn serialize<S: Serializer>(v: &f32, s: S) -> Result<S::Ok, S::Error> {
            s.serialize_u8((v * 100.).round().clamp(0., 255.) as u8)
        }
        pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<f32, D::Error> {
            Ok(f32::from(u8::deserialize(d)?) / 100.)
        }
    }
    /// Metres either side of zero as centimetres in a signed byte.
    pub mod signed_centimetres {
        use super::*;
        pub fn serialize<S: Serializer>(v: &f32, s: S) -> Result<S::Ok, S::Error> {
            s.serialize_i8((v * 100.).round().clamp(-127., 127.) as i8)
        }
        pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<f32, D::Error> {
            Ok(f32::from(i8::deserialize(d)?) / 100.)
        }
    }
    /// Pitch in a signed byte, steps of about two thirds of a degree up to
    /// the 1.47 rad limit.
    pub mod pitch {
        use super::*;
        const STEPS: f32 = 86.;
        pub fn serialize<S: Serializer>(v: &f32, s: S) -> Result<S::Ok, S::Error> {
            s.serialize_i8((v * STEPS).round().clamp(-127., 127.) as i8)
        }
        pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<f32, D::Error> {
            Ok(f32::from(i8::deserialize(d)?) / STEPS)
        }
    }
    /// Seconds in fiftieths in a byte, up to 5.1 s.
    pub mod fiftieths {
        use super::*;
        pub fn serialize<S: Serializer>(v: &f32, s: S) -> Result<S::Ok, S::Error> {
            s.serialize_u8((v * 50.).round().clamp(0., 255.) as u8)
        }
        pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<f32, D::Error> {
            Ok(f32::from(u8::deserialize(d)?) / 50.)
        }
    }
    /// A position in decimetres, one little-endian `i16` per axis in six
    /// fixed bytes, so it costs the same anywhere within 3.2 km (#209).
    pub mod decimetres {
        use super::*;
        fn pack(v: Vec3) -> [u8; 6] {
            let axis = |a: f32| ((a * 10.).round().clamp(-32767., 32767.) as i16).to_le_bytes();
            let [x, y, z] = [axis(v.x), axis(v.y), axis(v.z)];
            [x[0], x[1], y[0], y[1], z[0], z[1]]
        }
        fn unpack(b: [u8; 6]) -> Vec3 {
            let axis = |i: usize| f32::from(i16::from_le_bytes([b[i], b[i + 1]])) / 10.;
            Vec3::new(axis(0), axis(2), axis(4))
        }
        pub fn serialize<S: Serializer>(v: &Vec3, s: S) -> Result<S::Ok, S::Error> {
            serde::Serialize::serialize(&pack(*v), s)
        }
        pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec3, D::Error> {
            Ok(unpack(<[u8; 6]>::deserialize(d)?))
        }
        pub mod list {
            use super::*;
            pub fn serialize<S: Serializer>(v: &[Vec3], s: S) -> Result<S::Ok, S::Error> {
                let packed: Vec<[u8; 6]> = v.iter().map(|&p| pack(p)).collect();
                serde::Serialize::serialize(&packed, s)
            }
            pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<Vec3>, D::Error> {
                let packed = Vec::<[u8; 6]>::deserialize(d)?;
                Ok(packed.into_iter().map(unpack).collect())
            }
        }
    }
    /// Positions as plain `f32`s, each with a flag in the lowest bit of its
    /// height, which moves it by well under a micrometre (#777).
    pub mod flagged {
        use super::*;
        pub fn pack((v, flag): (Vec3, bool)) -> [f32; 3] {
            let y = f32::from_bits(v.y.to_bits() & !1 | u32::from(flag));
            [v.x, y, v.z]
        }
        pub fn unpack([x, y, z]: [f32; 3]) -> (Vec3, bool) {
            (Vec3::new(x, y, z), y.to_bits() & 1 != 0)
        }
        pub fn serialize<S: Serializer>(v: &[(Vec3, bool)], s: S) -> Result<S::Ok, S::Error> {
            let packed: Vec<[f32; 3]> = v.iter().map(|&p| pack(p)).collect();
            serde::Serialize::serialize(&packed, s)
        }
        pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<(Vec3, bool)>, D::Error> {
            let packed = Vec::<[f32; 3]>::deserialize(d)?;
            Ok(packed.into_iter().map(unpack).collect())
        }
    }
    /// A velocity in centimetres per second, one little-endian `i16` per
    /// axis in six fixed bytes. A varint would change width whenever a
    /// running soldier turned through an axis, shifting every byte after it
    /// and spoiling the snapshot delta (#160).
    pub mod speed {
        use super::super::HandAction;
        use super::*;

        const BOLT_TICKS: f32 =
            crate::sim::RifleVariant::SniperBolt.specs().cooldown / crate::sim::DT;
        const CHARGE_TICKS: f32 = crate::sim::THROW_CHARGE_SECONDS / crate::sim::DT;

        // While acting, use the three redundant sign bits per component
        // for two bits of kind and seven of phase (76 ticks for the M24).
        // Even fast flight is only 24 m/s. Preserve extreme velocities and
        // old recordings verbatim when the ammo marker is clear.
        pub fn pack(v: Vec3, action: HandAction) -> ([u8; 6], bool) {
            let (kind, ticks) = match action {
                HandAction::None => (0, 0.),
                HandAction::Bolt(t) => (0, t * BOLT_TICKS),
                HandAction::Frag(t) => (1, t * CHARGE_TICKS),
                HandAction::Smoke(t) => (2, t * CHARGE_TICKS),
                HandAction::Throw(t) => (3, t / crate::sim::DT),
            };
            let bits = kind << 7 | ticks.round().clamp(0., 127.) as u16;
            let active = action != HandAction::None && v.abs().max_element() <= 40.95;
            let axis = |a: f32, shift: u32| {
                let cm = (a * 100.).round().clamp(-32767., 32767.) as i16;
                if active {
                    ((cm as u16 & 0x1fff) | (bits >> shift) << 13).to_le_bytes()
                } else {
                    cm.to_le_bytes()
                }
            };
            let [x, y, z] = [axis(v.x, 0), axis(v.y, 3), axis(v.z, 6)];
            ([x[0], x[1], y[0], y[1], z[0], z[1]], active)
        }

        pub fn unpack(b: [u8; 6], active: bool) -> (Vec3, HandAction) {
            let [x, y, z] = [0, 2, 4].map(|i| i16::from_le_bytes([b[i], b[i + 1]]));
            let axis = |a: i16| f32::from(if active { (a << 3) >> 3 } else { a }) / 100.;
            let action = if active {
                let high = |a: i16| (a as u16) >> 13;
                let bits = high(x) | high(y) << 3 | high(z) << 6;
                let ticks = f32::from(bits & 127);
                match bits >> 7 {
                    0 => HandAction::Bolt((ticks / BOLT_TICKS).min(1.)),
                    1 => HandAction::Frag((ticks / CHARGE_TICKS).min(1.)),
                    2 => HandAction::Smoke((ticks / CHARGE_TICKS).min(1.)),
                    _ => HandAction::Throw(
                        (ticks * crate::sim::DT).min(crate::sim::FRAG_COOLDOWN_SECONDS),
                    ),
                }
            } else {
                HandAction::None
            };
            (Vec3::new(axis(x), axis(y), axis(z)), action)
        }
    }
    /// A soldier id as a zigzag varint. Humans count up from one and bots
    /// down from `u64::MAX`, so both take one byte instead of a bot's ten.
    pub mod id {
        use super::*;
        pub fn serialize<S: Serializer>(v: &u64, s: S) -> Result<S::Ok, S::Error> {
            s.serialize_i64(*v as i64)
        }
        pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<u64, D::Error> {
            Ok(i64::deserialize(d)? as u64)
        }
    }
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub enum GrenadeCue {
    Throw(Vec3),
    Bounce(Vec3),
    Ignite(Vec3),
    /// A rocket leaves soldier `owner`'s launcher. Everyone flies it on from
    /// here themselves: nothing steers it, so nothing more need be sent.
    Rocket {
        owner: u64,
        launch: Launch,
    },
    /// Where `owner`'s rocket struck, and whether its warhead went off.
    RocketHit {
        owner: u64,
        at: Vec3,
        armed: bool,
    },
}

/// Sent only to the owner's side, separately from public match statistics.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Supplies {
    pub id: u64,
    pub hp: u8,
    pub utility: [u8; 3],
}

impl Supplies {
    fn of(id: u64, p: &Player) -> Self {
        Self {
            id,
            hp: p.health.hp,
            utility: [p.frags, p.smokes, p.sensors],
        }
    }
}

#[derive(Serialize, Deserialize)]
struct Snapshot {
    key: [u8; 16],
    targets: [Health; 4],
    tick: u64,
    id: u64,
    ack: u64,
    player: Player,
    others: Vec<Pose>,
    events: Vec<Event>,
    /// Grenades in flight or rolling, and whether each is a smoke grenade,
    /// so it is drawn as a canister (#777).
    #[serde(with = "packed::flagged")]
    grenades: Vec<(Vec3, bool)>,
    /// Recent frag explosions, repeated for a few ticks so a dropped
    /// snapshot cannot lose one.
    blasts: Vec<(u64, Vec3)>,
    /// Smoke clouds still hanging in the air.
    smokes: Vec<Smoke>,
    /// Motion sensors scanning, every side's, so they can be found (#209).
    #[serde(with = "packed::decimetres::list")]
    sensors: Vec<Vec3>,
    /// Bit `i` is set when `sensors[i]` is this player's or their team's,
    /// so the minimap rings its range (#359).
    ours: u8,
    /// Enemies this player's side's sensors pick up, and only those.
    contacts: Vec<Contact>,
    /// How far open each of the map's doors stands, out of 255 (#270).
    doors: crate::sim::doors::DoorStates,
}

/// Smoke clouds in the air at most; the oldest makes room. Only endless
/// smoke grenades or a long burn time get near it.
const MAX_SMOKES: usize = 32;
/// Deployed sensors sent in a snapshot, nearest the player first.
const SENT_SENSORS: usize = 4;
const _: () = assert!(SENT_SENSORS <= u8::BITS as usize, "Snapshot::ours");
/// Sensor contacts sent in a snapshot, clearest and nearest first.
const SENT_CONTACTS: usize = 6;
/// Binocular marks a player is sent at most, the newest (#680).
const SENT_MARKS: usize = 8;

/// A spot a soldier marked through binoculars for their side (#680). Each
/// soldier has one: a new mark replaces it.
#[derive(Clone, Copy, Debug)]
struct Mark {
    owner: u64,
    team: Option<Team>,
    pos: Vec3,
    age: f32,
}

/// The marks shown to `id` on `team`: their own and their teammates',
/// newest first. Enemies never see them.
fn sent_marks(marks: &[Mark], id: u64, team: Option<Team>) -> Vec<Vec3> {
    marks
        .iter()
        .rev()
        .filter(|m| m.owner == id || (m.team.is_some() && m.team == team))
        .take(SENT_MARKS)
        .map(|m| m.pos)
        .collect()
}

/// Only a team can issue an attack order. Free-for-all marks are private.
fn attack_order(marks: &[Mark], team: Option<Team>) -> Option<Vec3> {
    let team = team?;
    marks
        .iter()
        .rev()
        .find(|m| m.team == Some(team))
        .map(|m| m.pos)
}

/// Puts `owner`'s mark at `pos`, replacing the one they had.
fn place_mark(marks: &mut Vec<Mark>, owner: u64, team: Option<Team>, pos: Vec3) {
    marks.retain(|m| m.owner != owner);
    marks.push(Mark {
        owner,
        team,
        pos,
        age: 0.,
    });
}

/// An enemy a motion sensor picked up (#209). A faint contact carries only
/// the square the soldier is in.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct Contact {
    #[serde(with = "packed::decimetres")]
    pub pos: Vec3,
    pub reading: Reading,
}

/// A motion sensor set down on the server.
#[derive(Clone, Copy, Debug)]
struct Deployed {
    owner: u64,
    team: Option<Team>,
    pos: Vec3,
    age: f32,
}

/// The server's combat effects, which belong to one match on one map
/// (#347). [`Combat::reset`] clears them together when the map switches and
/// whenever a match or round goes live, so no bullet, grenade, cloud, sensor,
/// assist credit or rewound pose from before reaches the fresh start.
///
/// What survives lives elsewhere: team scores and rounds in [`Game`], the
/// scoreboard rows, bot skills and each peer's session.
struct Combat {
    team_maps: [TeamMap; 2],
    /// What each team's bots know of the map between lives.
    intel: [crate::intel::Intel; 2],
    map_shots: std::collections::HashMap<u64, u32>,
    /// Bullets still in flight, each with the shot that fired it.
    flights: Vec<(Event, injury::Flight)>,
    /// Frag and smoke grenades in flight or rolling, with their throwers.
    frags: Vec<(u64, Frag)>,
    /// Rockets in flight, with who launched each and from where.
    rockets: Vec<(u64, Launch, Rocket)>,
    // Predicted landing and first safe tick, shared only with the throwing team.
    bot_blast: [Option<(Vec3, u64)>; 2],
    /// Recent explosions: id, tick and position.
    blasts: Vec<(u64, u64, Vec3)>,
    smokes: Vec<Smoke>,
    sensors: Vec<Deployed>,
    marks: Vec<Mark>,
    /// Everyone who damaged each player during their current life.
    damage: std::collections::HashMap<u64, Vec<u64>>,
    /// Poses sent to clients, for lag compensation (#162).
    history: rewind::History,
    /// Respawns used since this round or match went live.
    respawns: respawns::Used,
}

#[derive(Default)]
struct TeamMap {
    tracks: std::collections::HashMap<u64, radar::Track>,
    blips: Vec<radar::Blip>,
    mode: radar::EnemyMap,
}

impl TeamMap {
    #[allow(clippy::too_many_arguments)]
    fn scan(
        &mut self,
        map: &Range,
        now: f32,
        team: Team,
        soldiers: &[(u64, Option<Team>, &Player)],
        shots: &std::collections::HashMap<u64, u32>,
        sensors: &[Deployed],
        conditions: crate::sighting::Conditions,
    ) {
        let mut looks = vec![];
        let mut listeners = vec![];
        let mut enemies = vec![];
        let mut targets = std::collections::HashMap::new();
        for &(id, side, p) in soldiers {
            if side == Some(team) {
                if p.health.hp > 0 {
                    looks.push((p.eye(), crate::sighting::forward(p.yaw, p.pitch)));
                    listeners.push(p.feet);
                }
            } else if side.is_some() {
                targets.insert(id, crate::sighting::Target::of(p));
                enemies.push(radar::Enemy {
                    id,
                    feet: p.feet,
                    speed: p.speed.xz().length(),
                    alive: p.health.hp > 0,
                    shots: Some(shots.get(&id).copied().unwrap_or(0)),
                });
            }
        }
        radar::observe(&mut self.tracks, now, &listeners, &enemies, |e| {
            radar::spot_secs(map, conditions, &looks, &targets[&e.id])
        });
        self.blips.clear();
        // Only team-owned sensor readings. Never expose a faint return's exact position.
        let ours: Vec<_> = sensors
            .iter()
            .copied()
            .filter(|s| self.mode.sensors() && s.team == Some(team))
            .collect();
        for c in sensor_contacts(&ours, 0, Some(team), soldiers.iter().copied()) {
            let exact = c.reading == Reading::Clear;
            self.blips.push(radar::Blip {
                at: c.pos.xz(),
                alpha: if exact { 1. } else { 0.35 },
                exact,
            });
        }
        self.blips
            .extend(radar::marks(&self.tracks, now, self.mode));
        self.blips
            .truncate(radar::BLIPS.saturating_sub(listeners.len().saturating_sub(1)));
    }
}

impl Combat {
    fn new(history: rewind::History) -> Self {
        Self {
            team_maps: default(),
            intel: default(),
            map_shots: default(),
            flights: vec![],
            frags: vec![],
            rockets: vec![],
            bot_blast: [None; 2],
            blasts: vec![],
            smokes: vec![],
            sensors: vec![],
            marks: vec![],
            damage: default(),
            history,
            respawns: default(),
        }
    }

    fn coordinate_frags(
        &mut self,
        map: &Range,
        tick: u64,
        bots: &[Computer],
        actions: &mut [Input],
        occupied: &[(Vec3, Option<Team>)],
    ) {
        // Stagger trajectory checks. At most one preview per server tick.
        let i = tick as usize % bots.len().max(16);
        if i < bots.len() {
            let b = &bots[i];
            let p = &b.player;
            let a = &mut actions[i];
            if let Some(team) = b.team
                && self.bot_blast[team.index()].is_none_or(|(_, until)| tick >= until)
                && p.health.hp > 0
                && p.frags > 0
                && p.frag_cooldown <= 0.
                && p.ready()
                && p.reload <= 0.
                && !a.fire
                && !a.reload
                && !a.jog
                && !p.jumped
                && !p.climbing
                && let Some(target) = b.brain.frag_target()
                && (13.0..=32.).contains(&p.feet.distance(target))
            {
                let mut preview = p.clone();
                let mut toss = *a;
                toss.throw = true;
                toss.movement = Vec2::ZERO;
                toss.pitch = 0.;
                toss.aim = false;
                toss.apply(&mut preview, map);
                if let Some(mut grenade) = preview.throw_frag(map) {
                    let mut until = tick;
                    loop {
                        until += 1;
                        if grenade.step(map, DT) {
                            break;
                        }
                    }
                    if grenade.pos.distance(target) < 6.
                        && occupied.iter().all(|(at, side)| {
                            *side != Some(team)
                                || at.distance(grenade.pos) > p.tuning.get(Knob::FragRadius) + 1.
                        })
                    {
                        *a = toss;
                        self.bot_blast[team.index()] = Some((grenade.pos, until));
                    }
                }
            }
        }
        for (b, a) in bots.iter().zip(actions) {
            if let Some(team) = b.team
                && let Some((at, until)) = self.bot_blast[team.index()]
                && tick < until
            {
                let delta = (at - b.player.feet).xz();
                let step =
                    (Quat::from_rotation_y(a.yaw) * Vec3::new(a.movement.x, 0., a.movement.y)).xz();
                if delta.length() < b.player.tuning.get(Knob::FragRadius) + 1.
                    && step.dot(delta) > 0.
                {
                    a.movement = Vec2::ZERO;
                    a.jog = false;
                }
            }
        }
    }

    /// Forget every effect and pose from before a fresh start.
    fn reset(&mut self) {
        self.team_maps = default();
        self.intel = default();
        self.map_shots.clear();
        self.flights.clear();
        self.frags.clear();
        self.rockets.clear();
        self.bot_blast = [None; 2];
        self.blasts.clear();
        self.smokes.clear();
        self.sensors.clear();
        self.marks.clear();
        self.damage.clear();
        self.history.clear();
        self.respawns = default();
    }
}

impl Deployed {
    /// Whether `id` on `team` sees what this sensor picks up.
    fn serves(&self, id: u64, team: Option<Team>) -> bool {
        id == self.owner || (self.team.is_some() && team == self.team)
    }

    /// Whether this sensor reports soldier `id` on `team`.
    fn watches(&self, id: u64, team: Option<Team>) -> bool {
        id != self.owner && (self.team.is_none() || team != self.team)
    }

    /// Whether a landed bullet or a fresh frag blast destroyed this sensor.
    fn struck(&self, shots: &[Shot], blasts: &[Vec3]) -> bool {
        let centre = self.pos;
        shots.iter().any(|shot| {
            let end = shot.hit.map_or(shot.end, |h| h.point);
            let path = end - shot.muzzle;
            let along = (centre - shot.muzzle)
                .dot(path)
                .clamp(0., path.length_squared());
            let nearest = shot.muzzle + path * (along / path.length_squared().max(1e-6));
            nearest.distance(centre) < SENSOR_SIZE
        }) || blasts.iter().any(|b| b.distance(centre) < SENSOR_BLAST)
    }
}

/// The sensors sent to `id` on `team` standing at `feet`, nearest first,
/// and which of them are theirs or their team's ([`Snapshot::ours`]).
fn sent_sensors(sensors: &[Deployed], id: u64, team: Option<Team>, feet: Vec3) -> (Vec<Vec3>, u8) {
    let mut near: Vec<_> = sensors.iter().collect();
    near.sort_by(|a, b| a.pos.distance(feet).total_cmp(&b.pos.distance(feet)));
    near.truncate(SENT_SENSORS);
    let ours = near
        .iter()
        .enumerate()
        .filter(|(_, s)| s.serves(id, team))
        .fold(0, |mask, (i, _)| mask | 1 << i);
    (near.iter().map(|s| s.pos).collect(), ours)
}

/// What `id` on `team` is shown by their side's sensors: each enemy at
/// most once, at the clearest reading. Still and shuffle-walking enemies,
/// and every enemy no sensor of this side picks up, are left out entirely.
fn sensor_contacts<'a>(
    sensors: &[Deployed],
    id: u64,
    team: Option<Team>,
    soldiers: impl Iterator<Item = (u64, Option<Team>, &'a Player)>,
) -> Vec<Contact> {
    let ours: Vec<_> = sensors.iter().filter(|s| s.serves(id, team)).collect();
    if ours.is_empty() {
        return vec![];
    }
    let mut contacts: Vec<(Reading, f32, Vec3)> = soldiers
        .filter_map(|(other, side, p)| {
            let reading = ours
                .iter()
                .filter(|s| s.watches(other, side))
                .filter_map(|s| sense(s.pos, p))
                .max()?;
            let nearest = ours
                .iter()
                .map(|s| s.pos.distance(p.feet))
                .fold(f32::MAX, f32::min);
            Some((reading, nearest, p.feet))
        })
        .collect();
    contacts.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.total_cmp(&b.1)));
    contacts
        .into_iter()
        .take(SENT_CONTACTS)
        .map(|(reading, _, feet)| Contact {
            pos: match reading {
                Reading::Faint => faint_position(feet),
                Reading::Clear => feet,
            },
            reading,
        })
        .collect()
}
#[path = "chat.rs"]
pub mod chat;
#[path = "identity.rs"]
mod identity;

#[cfg(feature = "client")]
pub fn saved_nickname() -> Option<String> {
    identity::load_saved_nickname()
}

/// A player's choice of surface treatment. It travels with the weapon label,
/// outside the prediction and weapon simulation state.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RifleFinish {
    #[default]
    Factory,
    Service,
    Field,
}

impl RifleFinish {
    pub const ALL: [Self; 3] = [Self::Factory, Self::Service, Self::Field];

    pub fn label(self) -> &'static str {
        match self {
            Self::Factory => "Factory",
            Self::Service => "Service",
            Self::Field => "Field",
        }
    }

    fn parse(name: &str) -> Result<Self, String> {
        Self::ALL
            .into_iter()
            .find(|f| f.label().eq_ignore_ascii_case(name))
            .ok_or_else(|| "Choose a finish from factory, service or field.".into())
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Score {
    pub id: u64,
    pub name: String,
    pub bot: bool,
    pub alive: bool,
    /// A teamkill takes one away, so this can go negative.
    pub kills: i32,
    pub deaths: u32,
    pub team: Option<Team>,
    /// Lives this player damaged that someone else finished.
    pub assists: u32,
    pub weapon: String,
    pub finish: RifleFinish,
    /// Round trip the client last reported, in milliseconds. Bots have none.
    pub ping: Option<u16>,
    /// Accuracy, damage and streaks behind the scoreboard's extra columns (#284).
    pub stats: Stats,
}

/// What a player did to enemies this match (#284). Hits on teammates and
/// damage to them count for nothing.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Stats {
    /// Health taken from enemies by bullets and grenades.
    pub damage: u32,
    /// Bullets fired.
    pub fired: u32,
    /// Bullets that struck an enemy.
    pub hit: u32,
    /// Enemies killed. Unlike [`Score::kills`], a teamkill takes nothing away.
    pub frags: u32,
    /// Enemies whose killing blow struck the head.
    pub headshots: u32,
    /// Enemies killed since this player last died.
    pub streak: u32,
    /// The longest streak this match.
    pub best_streak: u32,
}

impl Stats {
    fn frag(&mut self) {
        self.frags += 1;
        self.streak += 1;
        self.best_streak = self.best_streak.max(self.streak);
    }
}

/// Health one attacker took from one victim this tick: `bullet` is false
/// for a grenade blast.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Dealt {
    by: u64,
    to: u64,
    hp: u32,
    bullet: bool,
}

/// Whether `a` and `b` are enemies: everyone is in free-for-all.
fn enemies(scores: &[Score], a: u64, b: u64) -> bool {
    let team = |id| scores.iter().find(|r| r.id == id).and_then(|r| r.team);
    a != b && (team(a).is_none() || team(a) != team(b))
}

/// Count this tick's bullets fired and the hits and damage they and the
/// grenades dealt. Returns whether any row changed.
fn credit_stats(scores: &mut [Score], fired: impl Iterator<Item = u64>, dealt: &[Dealt]) -> bool {
    let mut changed = false;
    for shooter in fired {
        if let Some(row) = scores.iter_mut().find(|r| r.id == shooter) {
            row.stats.fired += 1;
            changed = true;
        }
    }
    for d in dealt {
        if !enemies(scores, d.by, d.to) {
            continue;
        }
        if let Some(row) = scores.iter_mut().find(|r| r.id == d.by) {
            row.stats.damage += d.hp;
            row.stats.hit += u32::from(d.bullet);
            changed = true;
        }
    }
    changed
}

/// Count each enemy finished with a shot to the head. Only the killing
/// blow matters: a body shot after a helmet hit is not a headshot kill.
fn credit_headshots(scores: &mut [Score], ended: &[(u64, Option<u64>)], events: &[Event]) {
    for &(victim, killer) in ended {
        let headshot = events
            .iter()
            .find(|e| e.victim == Some(victim) && e.shot.strike.is_some_and(|s| s.remaining == 0))
            .filter(|e| Some(e.shooter) == killer)
            .is_some_and(|e| {
                e.shot
                    .strike
                    .is_some_and(|s| s.region == injury::Region::Head)
            });
        if headshot
            && let Some(k) = killer
            && enemies(scores, k, victim)
            && let Some(row) = scores.iter_mut().find(|r| r.id == k)
        {
            row.stats.headshots += 1;
        }
    }
}

/// A player named in a kill feed row, as they were when the life ended.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Fighter {
    pub id: u64,
    pub name: String,
    pub team: Option<Team>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum Cause {
    /// `wallbang` marks a bullet that passed through cover first.
    Rifle {
        weapon: String,
        headshot: bool,
        wallbang: bool,
    },
    Grenade,
    Fall,
    TeamSwitch,
    /// The player typed `/kill`.
    Suicide,
    /// A rocket's body, blast or fragments, or the backblast of a launch.
    Rocket,
}

/// One ended life. A fall, a team switch or a player's own grenade has no killer.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Kill {
    pub killer: Option<Fighter>,
    pub cause: Cause,
    pub victim: Fighter,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
pub enum Team {
    #[serde(alias = "Red")]
    Gold,
    Blue,
}
impl Team {
    pub fn name(self) -> &'static str {
        match self {
            Team::Gold => "GOLD",
            Team::Blue => "BLUE",
        }
    }
    pub fn index(self) -> usize {
        self as usize
    }
    fn parse(word: &str) -> Option<Self> {
        match word {
            "gold" | "GOLD" | "Gold" | "red" | "RED" | "Red" => Some(Team::Gold),
            "blue" | "BLUE" | "Blue" => Some(Team::Blue),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum Phase {
    /// Players join and pick a team. Kills do not count for the teams.
    #[default]
    Warmup,
    Countdown,
    Live,
    /// The result, with no winner on a draw.
    Over(Option<Team>),
}

/// The team match as the server last announced it.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Match {
    pub phase: Phase,
    /// Seconds left in a timed phase when the server sent this.
    pub seconds: u32,
    pub score: [i32; 2],
    pub limit: i32,
    pub mode: GameMode,
    /// False while a round-based mode keeps the dead down until the next round.
    pub respawns: bool,
    /// Seconds each round holds players at spawn before it goes live (#257).
    pub freeze: u8,
    /// The server tick this round's freeze time ends.
    pub freeze_until: u64,
    /// What happened at the objective this round (#255).
    pub site: Site,
    /// The team alone in the capture zone and gaining on it, which the
    /// zone's faint smoke shows in its colour (#329).
    pub capturing: Option<Team>,
}
impl Match {
    /// Whether the server holds players at spawn on `tick`.
    pub fn frozen(&self, tick: u64) -> bool {
        self.phase == Phase::Live && tick < self.freeze_until
    }
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum GameMode {
    #[default]
    Deathmatch,
    Team,
    Elimination,
    Capture,
    SearchAndDestroy,
}

impl GameMode {
    pub fn slug(self) -> &'static str {
        match self {
            Self::Deathmatch => "deathmatch",
            Self::Team => "team",
            Self::Elimination => "elimination",
            Self::Capture => "capture",
            Self::SearchAndDestroy => "snd",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Deathmatch => "Deathmatch",
            Self::Team => "Team Deathmatch",
            Self::Elimination => "Elimination",
            Self::Capture => "Capture",
            Self::SearchAndDestroy => "Search & Destroy",
        }
    }
}

pub fn parse_mode(name: &str) -> Option<GameMode> {
    match name.trim().to_ascii_lowercase().as_str() {
        "deathmatch" | "dm" | "ffa" => Some(GameMode::Deathmatch),
        "team" | "tdm" | "tvt" => Some(GameMode::Team),
        "elimination" | "elim" => Some(GameMode::Elimination),
        "capture" | "cap" => Some(GameMode::Capture),
        "snd" | "search" => Some(GameMode::SearchAndDestroy),
        _ => None,
    }
}

const COUNTDOWN_TICKS: u64 = 64 * 15;
const MATCH_TICKS: u64 = 64 * 600;
const RESULT_TICKS: u64 = 64 * 10;
const SCORE_LIMIT: i32 = 30;
/// The highest team deathmatch winning score `/teamkills` sets (#641).
pub const TEAM_KILLS_MAX: u32 = 999;
const ELIMINATION_ROUND_TICKS: u64 = 64 * 180;
const ELIMINATION_RESET_TICKS: u64 = 64 * 5;
const ELIMINATION_WIN_ROUNDS: i32 = 5;
const CAPTURE_ZONE_RADIUS: f32 = 4.5;
const CAPTURE_HOLD_TICKS: i32 = 64 * 12;
const SND_BOMB_TICKS: u64 = 64 * 35;
const SND_HALFTIME_ROUNDS: u32 = 4;
/// Default and longest freeze time at the start of a round, in seconds (#257).
pub const FREEZE_SECONDS: u8 = 10;
pub const MAX_FREEZE_SECONDS: u8 = 30;

/// What happened at a round's objective, so a recording can mark the
/// moment on its timeline (#255). It returns to `Open` when a round goes live.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum Site {
    #[default]
    Open,
    /// The attackers planted the bomb.
    Planted,
    /// The defenders defused it.
    Defused,
    /// It went off.
    Destroyed,
    /// This team held the smoke zone long enough to take the round.
    Captured(Team),
}

/// What a game mode asks a team to take on the map (#268).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ObjectiveKind {
    /// The central smoke zone a team holds in Capture.
    Capture,
    /// The site the attackers plant the bomb at in Search & Destroy.
    BombSite,
}

/// A game mode's objective zone: a circle on the ground, `radius` metres
/// around `center` (world X and Z).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Objective {
    pub kind: ObjectiveKind,
    pub center: Vec2,
    pub radius: f32,
}

impl GameMode {
    /// The zone this mode is played over, which the minimap marks. The
    /// server's own zone checks use the same circle.
    pub fn objective(self) -> Option<Objective> {
        let kind = match self {
            Self::Capture => ObjectiveKind::Capture,
            Self::SearchAndDestroy => ObjectiveKind::BombSite,
            _ => return None,
        };
        Some(Objective {
            kind,
            center: Vec2::ZERO,
            radius: CAPTURE_ZONE_RADIUS,
        })
    }
}

impl Objective {
    /// Whether `feet` stand inside the zone.
    pub fn contains(&self, feet: Vec3) -> bool {
        feet.xz().distance(self.center) <= self.radius
    }
}

/// True when a living player (standing, crouching, or prone) is inside the
/// central smoke capture zone, which is also the Search & Destroy bomb site.
fn in_capture_zone(feet: Vec3, alive: bool) -> bool {
    alive
        && GameMode::Capture
            .objective()
            .is_some_and(|zone| zone.contains(feet))
}

#[derive(Clone, Copy)]
struct TeamLimits {
    minutes: u32,
    kills: i32,
}
impl Default for TeamLimits {
    fn default() -> Self {
        Self {
            minutes: (MATCH_TICKS / 64 / 60) as u32,
            kills: SCORE_LIMIT,
        }
    }
}

#[derive(Default)]
struct Game {
    last_loss: [Option<(u64, Vec3)>; 2],
    phase: Phase,
    until: u64,
    score: [i32; 2],
    team_limits: TeamLimits,
    elimination: bool,
    capture: bool,
    snd: bool,
    attackers: Option<Team>,
    bomb_until: Option<u64>,
    bomb_defused: bool,
    rounds_played: u32,
    capture_ticks: [i32; 2],
    round_reset: bool,
    round_notice: Option<String>,
    /// The admin's limit on respawns.
    respawns: Respawns,
    /// Seconds of freeze time the next round starts with.
    freeze: u8,
    freeze_until: u64,
    site: Site,
    /// The team gaining on the capture zone this tick (#329).
    capturing: Option<Team>,
}
impl Game {
    fn new(elimination: bool) -> Self {
        Self {
            elimination,
            ..Self::default()
        }
    }
    fn new_capture() -> Self {
        Self {
            capture: true,
            ..Self::default()
        }
    }
    fn new_snd() -> Self {
        Self {
            snd: true,
            attackers: Some(Team::Gold),
            ..Self::default()
        }
    }
    /// Only scoreboard counts, friendly casualties and public round state
    /// enter the plan. Reassign vacant posts by living bot rank.
    fn squad(
        &self,
        tick: u64,
        team: Team,
        rank: usize,
        allies: usize,
        foes: usize,
    ) -> crate::bot::Squad {
        if self.phase != Phase::Live {
            return Default::default();
        }
        let loss = self.last_loss[team.index()]
            .filter(|(at, _)| tick.saturating_sub(*at) < 64 * 8)
            .map(|(_, p)| p);
        let mode = if self.snd {
            GameMode::SearchAndDestroy
        } else if self.capture {
            GameMode::Capture
        } else {
            GameMode::Team
        };
        let site = mode.objective().map(|zone| {
            // Attackers switch to defending the instant the site is planted.
            let defending = self.snd
                && if self.bomb_until.is_some() {
                    Some(team) == self.attackers
                } else {
                    team == self.defenders()
                };
            let urgent = self.until.saturating_sub(tick) < 64 * 15
                || self.bomb_until.is_some()
                || self.capturing.is_some_and(|t| t != team);
            let entrants = if defending {
                0
            } else if self.capture {
                // Keep three inside even once progress starts.
                if urgent { 4 } else { 3 }
            } else if urgent || allies > foes {
                2
            } else {
                1
            };
            crate::bot::SiteOrder {
                center: zone.center,
                radius: zone.radius,
                guard: rank >= entrants,
                capture: self.capture,
                slot: rank,
            }
        });
        crate::bot::Squad {
            site,
            loss,
            numbers: allies.cmp(&foes),
            team_patrol: !self.elimination && !self.capture && !self.snd,
        }
    }

    /// Bots must stay alive and eligible inside the site for a full
    /// second. Use the same authoritative actions as /plant and /defuse.
    fn bot_site_action(&mut self, tick: u64, bot: &mut Computer) -> Option<String> {
        let team = bot.team?;
        let plant = Some(team) == self.attackers;
        if !self.snd
            || self.phase != Phase::Live
            || self.frozen(tick)
            || tick >= self.until
            || self.bomb_defused
            || plant == self.bomb_until.is_some()
            || !in_capture_zone(bot.player.feet, bot.player.health.hp > 0)
        {
            bot.site_ticks = 0;
            return None;
        }
        bot.site_ticks += 1;
        if bot.site_ticks < 64 {
            return None;
        }
        bot.site_ticks = 0;
        if plant {
            self.plant_bomb(tick, team, bot.player.feet, true).ok()
        } else {
            self.defuse_bomb(team, bot.player.feet, true).ok()
        }
    }

    fn defenders(&self) -> Team {
        match self.attackers.unwrap_or(Team::Gold) {
            Team::Gold => Team::Blue,
            Team::Blue => Team::Gold,
        }
    }
    fn plant_bomb(
        &mut self,
        tick: u64,
        team: Team,
        feet: Vec3,
        alive: bool,
    ) -> Result<String, String> {
        if !self.snd || self.phase != Phase::Live {
            return Err("No active Search & Destroy round.".into());
        }
        if !alive {
            return Err("Cannot plant while downed.".into());
        }
        if Some(team) != self.attackers {
            return Err("Only attackers can plant at the site.".into());
        }
        if self.bomb_until.is_some() {
            return Err("Bomb is already planted.".into());
        }
        if !in_capture_zone(feet, true) {
            return Err("Move into the bomb site (within 4.5 m of center) to plant.".into());
        }
        self.bomb_until = Some(tick + SND_BOMB_TICKS);
        self.until = tick + SND_BOMB_TICKS;
        self.site = Site::Planted;
        Ok(format!(
            "Bomb planted! {} seconds to detonation.",
            SND_BOMB_TICKS / 64
        ))
    }
    fn defuse_bomb(&mut self, team: Team, feet: Vec3, alive: bool) -> Result<String, String> {
        if !self.snd || self.phase != Phase::Live {
            return Err("No active Search & Destroy round.".into());
        }
        if !alive {
            return Err("Cannot defuse while downed.".into());
        }
        if team != self.defenders() {
            return Err("Only defenders can defuse the bomb.".into());
        }
        if self.bomb_until.is_none() {
            return Err("No bomb is planted.".into());
        }
        if !in_capture_zone(feet, true) {
            return Err("Move into the bomb site to defuse.".into());
        }
        self.bomb_defused = true;
        self.site = Site::Defused;
        Ok("Bomb defused!".into())
    }
    /// Hold everyone at spawn from `tick`, then run the round clock.
    fn go_live(&mut self, tick: u64) {
        self.last_loss = [None; 2];
        self.site = Site::Open;
        self.freeze_until = tick + u64::from(self.freeze) * 64;
        self.until = self.freeze_until + self.round_ticks();
    }
    fn frozen(&self, tick: u64) -> bool {
        self.phase == Phase::Live && tick < self.freeze_until
    }
    fn round_based(&self) -> bool {
        self.elimination || self.capture || self.snd
    }
    fn allow_respawn(&self) -> bool {
        self.phase != Phase::Live || self.respawns.in_mode(self.mode()) != Respawns::None
    }
    fn mode(&self) -> GameMode {
        if self.snd {
            GameMode::SearchAndDestroy
        } else if self.elimination {
            GameMode::Elimination
        } else if self.capture {
            GameMode::Capture
        } else {
            GameMode::Team
        }
    }
    /// The teams with players of whom nobody is up or may come back, while
    /// respawns are limited. `living` counts those who are or may.
    fn beaten(&self, sizes: [usize; 2], living: [usize; 2]) -> [bool; 2] {
        let limited = self.respawns.in_mode(self.mode()) != Respawns::Unlimited;
        [0, 1].map(|i| limited && sizes[i] > 0 && living[i] == 0)
    }
    fn round_ticks(&self) -> u64 {
        if self.round_based() {
            ELIMINATION_ROUND_TICKS
        } else {
            u64::from(self.team_limits.minutes) * 64 * 60
        }
    }
    fn score_limit(&self) -> i32 {
        if self.round_based() {
            ELIMINATION_WIN_ROUNDS
        } else {
            self.team_limits.kills
        }
    }
    #[cfg(test)]
    fn advance(&mut self, tick: u64, sizes: [usize; 2]) -> Option<Phase> {
        self.advance_with_living(tick, sizes, sizes, [0, 0])
    }
    /// `living` counts players who are up or may still respawn this round.
    fn advance_with_living(
        &mut self,
        tick: u64,
        sizes: [usize; 2],
        living: [usize; 2],
        in_zone: [usize; 2],
    ) -> Option<Phase> {
        let manned = sizes.iter().all(|&n| n > 0);
        let next = match self.phase {
            Phase::Warmup if manned => {
                self.until = tick + COUNTDOWN_TICKS;
                self.round_reset = false;
                self.round_notice = None;
                self.capture_ticks = [0, 0];
                self.capturing = None;
                Phase::Countdown
            }
            Phase::Countdown if !manned => {
                self.round_reset = false;
                self.round_notice = None;
                self.capture_ticks = [0, 0];
                self.capturing = None;
                Phase::Warmup
            }
            Phase::Countdown if tick >= self.until => {
                self.go_live(tick);
                if !self.round_reset {
                    self.score = [0; 2];
                    self.rounds_played = 0;
                    if self.snd {
                        self.attackers = Some(Team::Gold);
                    }
                }
                self.bomb_until = None;
                self.bomb_defused = false;
                self.capture_ticks = [0, 0];
                self.capturing = None;
                self.round_reset = false;
                self.round_notice = None;
                Phase::Live
            }
            Phase::Live if self.snd => {
                let atk = self.attackers.unwrap_or(Team::Gold);
                let def = self.defenders();
                let atk_alive = living[atk.index()];
                let def_alive = living[def.index()];
                let planted = self.bomb_until.is_some();
                let reason_winner = if self.bomb_defused {
                    Some((def, "bomb defused"))
                } else if self.bomb_until.is_some_and(|t| tick >= t) {
                    self.site = Site::Destroyed;
                    Some((atk, "target destroyed"))
                } else if def_alive == 0 {
                    Some((atk, "defenders eliminated"))
                } else if !planted && atk_alive == 0 {
                    Some((def, "attackers eliminated"))
                } else if !planted && tick >= self.until {
                    Some((def, "time expired"))
                } else {
                    None
                };
                let (winner, reason) = reason_winner?;
                self.score[winner.index()] += 1;
                self.rounds_played += 1;
                self.bomb_until = None;
                self.bomb_defused = false;
                if self.score.iter().any(|&s| s >= ELIMINATION_WIN_ROUNDS) {
                    self.until = tick + RESULT_TICKS;
                    self.round_reset = false;
                    self.round_notice = None;
                    Phase::Over(Some(winner))
                } else {
                    let swapped = if self.rounds_played == SND_HALFTIME_ROUNDS {
                        self.attackers = Some(def);
                        true
                    } else {
                        false
                    };
                    self.until = tick + ELIMINATION_RESET_TICKS;
                    self.round_reset = true;
                    let [red, blue] = self.score;
                    let swap_msg = if swapped {
                        format!(
                            " Halftime side swap: {} attacking, {} defending.",
                            self.attackers.unwrap().name(),
                            self.defenders().name()
                        )
                    } else {
                        String::new()
                    };
                    self.round_notice = Some(format!(
                        "{} wins the round ({reason}; {red} to {blue}).{swap_msg} Next round in {} seconds.",
                        winner.name(),
                        ELIMINATION_RESET_TICKS / 64
                    ));
                    Phase::Countdown
                }
            }
            Phase::Live if self.capture => {
                let [red_z, blue_z] = in_zone;
                // Alone in the zone and still short of holding it (#329).
                self.capturing = match (red_z > 0, blue_z > 0) {
                    (true, false) if self.capture_ticks[0] < CAPTURE_HOLD_TICKS => Some(Team::Gold),
                    (false, true) if self.capture_ticks[1] < CAPTURE_HOLD_TICKS => Some(Team::Blue),
                    _ => None,
                };
                match (red_z > 0, blue_z > 0) {
                    (true, false) => {
                        self.capture_ticks[0] = (self.capture_ticks[0] + 1).min(CAPTURE_HOLD_TICKS);
                        self.capture_ticks[1] = (self.capture_ticks[1] - 1).max(0);
                    }
                    (false, true) => {
                        self.capture_ticks[1] = (self.capture_ticks[1] + 1).min(CAPTURE_HOLD_TICKS);
                        self.capture_ticks[0] = (self.capture_ticks[0] - 1).max(0);
                    }
                    (true, true) => {} // Contested: pause without resetting
                    (false, false) => {
                        for c in &mut self.capture_ticks {
                            *c = (*c - 1).max(0);
                        }
                    }
                }
                let beaten = self.beaten(sizes, living);
                let expired = tick >= self.until || beaten == [true, true];
                let round_winner = if self.capture_ticks[0] >= CAPTURE_HOLD_TICKS {
                    self.site = Site::Captured(Team::Gold);
                    Some(Some(Team::Gold))
                } else if self.capture_ticks[1] >= CAPTURE_HOLD_TICKS {
                    self.site = Site::Captured(Team::Blue);
                    Some(Some(Team::Blue))
                } else if beaten == [false, true] {
                    Some(Some(Team::Gold))
                } else if beaten == [true, false] {
                    Some(Some(Team::Blue))
                } else if expired {
                    Some(match self.capture_ticks[0].cmp(&self.capture_ticks[1]) {
                        std::cmp::Ordering::Greater => Some(Team::Gold),
                        std::cmp::Ordering::Less => Some(Team::Blue),
                        std::cmp::Ordering::Equal => None,
                    })
                } else {
                    None
                };
                let winner = round_winner?;
                self.capture_ticks = [0, 0];
                self.capturing = None;
                if let Some(team) = winner {
                    self.score[team.index()] += 1;
                }
                if self.score.iter().any(|&s| s >= ELIMINATION_WIN_ROUNDS) {
                    self.until = tick + RESULT_TICKS;
                    self.round_reset = false;
                    self.round_notice = None;
                    Phase::Over(winner)
                } else {
                    self.until = tick + ELIMINATION_RESET_TICKS;
                    self.round_reset = true;
                    let [red, blue] = self.score;
                    self.round_notice = Some(match winner {
                        Some(t) if beaten != [false; 2] => format!(
                            "{} wins the round: the other team is out of respawns ({red} to {blue}). Next round in {} seconds.",
                            t.name(),
                            ELIMINATION_RESET_TICKS / 64
                        ),
                        Some(t) => format!(
                            "{} captured the smoke zone ({red} to {blue}). Next round in {} seconds.",
                            t.name(),
                            ELIMINATION_RESET_TICKS / 64
                        ),
                        None => format!(
                            "Capture round draw ({red} to {blue}). Next round in {} seconds.",
                            ELIMINATION_RESET_TICKS / 64
                        ),
                    });
                    Phase::Countdown
                }
            }
            Phase::Live if self.elimination => {
                let [red_alive, blue_alive] = living;
                let expired = tick >= self.until;
                let round_winner = match (red_alive, blue_alive, expired) {
                    (0, 0, _) => Some(None),
                    (r, 0, _) if r > 0 => Some(Some(Team::Gold)),
                    (0, b, _) if b > 0 => Some(Some(Team::Blue)),
                    (r, b, true) => Some(match r.cmp(&b) {
                        std::cmp::Ordering::Greater => Some(Team::Gold),
                        std::cmp::Ordering::Less => Some(Team::Blue),
                        std::cmp::Ordering::Equal => None,
                    }),
                    _ => None,
                };
                let winner = round_winner?;
                if let Some(team) = winner {
                    self.score[team.index()] += 1;
                }
                if self.score.iter().any(|&s| s >= ELIMINATION_WIN_ROUNDS) {
                    self.until = tick + RESULT_TICKS;
                    self.round_reset = false;
                    self.round_notice = None;
                    Phase::Over(winner)
                } else {
                    self.until = tick + ELIMINATION_RESET_TICKS;
                    self.round_reset = true;
                    let [red, blue] = self.score;
                    self.round_notice = Some(match winner {
                        Some(t) => format!(
                            "{} wins the round ({red} to {blue}). Next round in {} seconds.",
                            t.name(),
                            ELIMINATION_RESET_TICKS / 64
                        ),
                        None => format!(
                            "Round draw ({red} to {blue}). Next round in {} seconds.",
                            ELIMINATION_RESET_TICKS / 64
                        ),
                    });
                    Phase::Countdown
                }
            }
            Phase::Live
                if tick >= self.until
                    || self.score.iter().any(|&s| s >= self.score_limit())
                    || self.beaten(sizes, living) != [false; 2] =>
            {
                self.until = tick + RESULT_TICKS;
                let [red, blue] = self.score;
                Phase::Over(match (self.beaten(sizes, living), red.cmp(&blue)) {
                    ([false, true], _) => Some(Team::Gold),
                    ([true, false], _) => Some(Team::Blue),
                    (_, std::cmp::Ordering::Greater) => Some(Team::Gold),
                    (_, std::cmp::Ordering::Less) => Some(Team::Blue),
                    (_, std::cmp::Ordering::Equal) => None,
                })
            }
            Phase::Over(_) if tick >= self.until => {
                self.round_reset = false;
                self.round_notice = None;
                Phase::Warmup
            }
            _ => return None,
        };
        if next != Phase::Live {
            self.capturing = None;
        }
        self.phase = next;
        Some(next)
    }
    /// Run an admin's `/match` action. Returns the new phase and what happened.
    fn force(&mut self, text: &str, tick: u64) -> Result<(Phase, &'static str), String> {
        let mut words = text.split_whitespace().skip(1);
        let action = match (words.next(), words.next()) {
            (Some(action), None) => action,
            _ => return Err(MATCH_USAGE.into()),
        };
        let running = self.phase == Phase::Live;
        let (next, done) = match action {
            "start" if running => return Err("The match is running. Use /match restart.".into()),
            "start" => (Phase::Live, "started the match"),
            "restart" if running => (Phase::Live, "restarted the match"),
            "end" if running || self.phase == Phase::Countdown => {
                (Phase::Warmup, "ended the match")
            }
            "restart" | "end" => return Err("No match is running.".into()),
            _ => return Err(MATCH_USAGE.into()),
        };
        self.round_reset = false;
        self.round_notice = None;
        if next == Phase::Live {
            self.go_live(tick);
            self.score = [0; 2];
        }
        self.phase = next;
        Ok((next, done))
    }
    fn state(&self, tick: u64) -> Match {
        let timed = matches!(self.phase, Phase::Countdown | Phase::Live | Phase::Over(_));
        Match {
            phase: self.phase,
            seconds: if timed {
                (self.until.saturating_sub(tick)).div_ceil(64) as u32
            } else {
                0
            },
            score: self.score,
            limit: self.score_limit(),
            mode: self.mode(),
            respawns: self.allow_respawn(),
            freeze: self.freeze,
            freeze_until: self.freeze_until,
            site: self.site,
            capturing: self.capturing.filter(|_| self.phase == Phase::Live),
        }
    }
    fn announcement(&self) -> String {
        if let Some(note) = &self.round_notice {
            return note.clone();
        }
        match self.phase {
            Phase::Warmup => "Warmup. The match starts when both teams have a player.".into(),
            Phase::Countdown => format!(
                "Match starts in {} seconds. Pick a side with /team gold or /team blue.",
                COUNTDOWN_TICKS / 64
            ),
            Phase::Live if self.snd => format!(
                "Search & Destroy live. {} attacking (/plant at site), {} defending (/defuse). First to {ELIMINATION_WIN_ROUNDS} wins.",
                self.attackers.unwrap_or(Team::Gold).name(),
                self.defenders().name()
            ),
            Phase::Live if self.capture => format!(
                "Capture round live. Hold the smoke zone uncontested for {} seconds (prone counts); first to {ELIMINATION_WIN_ROUNDS} wins.",
                CAPTURE_HOLD_TICKS / 64
            ),
            Phase::Live if self.elimination => format!(
                "Elimination round live. Last team standing wins the round; first to {ELIMINATION_WIN_ROUNDS} rounds wins."
            ),
            Phase::Live => format!(
                "Match started. First team to {} kills or the most after {} minutes wins.",
                self.team_limits.kills, self.team_limits.minutes
            ),
            Phase::Over(winner) => {
                let [red, blue] = self.score;
                match winner {
                    Some(team) => format!("{} wins {red} to {blue}.", team.name()),
                    None => format!("Draw, {red} to {blue}."),
                }
            }
        }
    }
}

/// The side a new member should join: fewer humans first, then fewer members.
fn smaller_team(members: impl Iterator<Item = (Team, bool)>, human: bool) -> Team {
    let mut humans = [0; 2];
    let mut total = [0; 2];
    for (team, is_human) in members {
        humans[team.index()] += usize::from(is_human);
        total[team.index()] += 1;
    }
    let key = |t: Team| {
        if human {
            (humans[t.index()], total[t.index()])
        } else {
            (total[t.index()], 0)
        }
    };
    if key(Team::Blue) < key(Team::Gold) {
        Team::Blue
    } else {
        Team::Gold
    }
}

const MATCH_USAGE: &str = "Use /match start, /match restart or /match end.";
/// The answer to `/match` on a deathmatch server, which has no rounds (#468).
/// F5 shows the same text in place of the round buttons.
const UNKNOWN_MODE: &str = "Unknown mode. Use: deathmatch|team|elimination|capture|snd";
pub const NO_ROUNDS: &str = "Deathmatch has no rounds to start, restart or end. Change the mode to Team Deathmatch, Elimination, Capture or Search & Destroy to use the round controls.";
const TEAM_USAGE: &str = "Use /team gold, /team blue or /team auto.";

/// Pick a side for a player. `humans` counts the players, bots excluded, on
/// each team, and `bots` the bots. A player may not leave the other team short
/// of humans unless a bot on the chosen team can take the player's old place:
/// then the second value is true and the caller swaps one bot across.
fn team_choice(
    text: &str,
    current: Team,
    humans: [usize; 2],
    bots: [usize; 2],
) -> Result<(Team, bool), String> {
    let mut words = text.split_whitespace().skip(1);
    let target = match (words.next(), words.next()) {
        (Some("auto"), None) => {
            let other = if current == Team::Gold {
                Team::Blue
            } else {
                Team::Gold
            };
            if humans[other.index()] + 1 < humans[current.index()] {
                other
            } else {
                current
            }
        }
        (Some(word), None) => Team::parse(word).ok_or(TEAM_USAGE)?,
        _ => return Err(TEAM_USAGE.into()),
    };
    if target == current {
        return Err(format!("You are on {}.", current.name()));
    }
    if humans[target.index()] >= humans[current.index()] {
        if bots[target.index()] > 0 {
            return Ok((target, true));
        }
        return Err(format!(
            "{} would outnumber {}.",
            target.name(),
            current.name()
        ));
    }
    Ok((target, false))
}

type Roster<'a> = (u64, Option<&'a str>, bool, bool, Option<u64>, Option<Team>);

// A life ends once, regardless of how many ticks the body stays down.
// Only a lethal weapon hit supplies a killer. Fatal falls count as deaths.
// `tally` collects each team's change: a kill adds one, a teamkill takes one.
fn update_scores<'a>(
    scores: &mut Vec<Score>,
    roster: impl Iterator<Item = Roster<'a>> + Clone,
    tally: &mut [i32; 2],
) -> bool {
    let count = scores.len();
    scores.retain(|row| roster.clone().any(|r| r.0 == row.id));
    let mut dirty = count != scores.len();
    for (id, name, bot, _, _, team) in roster.clone() {
        if let Some(row) = scores.iter_mut().find(|r| r.id == id) {
            if let Some(name) = name
                && name != row.name
            {
                row.name = name.to_owned();
                dirty = true;
            }
            if row.team != team {
                row.team = team;
                dirty = true;
            }
        } else {
            let name = name.map(str::to_owned).unwrap_or_else(|| {
                if bot {
                    bot_name((u64::MAX - id) as usize)
                } else {
                    format!("Guest P{id}")
                }
            });
            scores.push(Score {
                id,
                name,
                bot,
                alive: true,
                kills: 0,
                deaths: 0,
                team,
                ..default()
            });
            dirty = true;
        }
    }
    for (id, _, _, alive, killer, team) in roster {
        let row = scores.iter_mut().find(|r| r.id == id).unwrap();
        if row.alive == alive {
            continue;
        }
        dirty = true;
        row.alive = alive;
        if !alive {
            row.deaths += 1;
            row.stats.streak = 0;
            if let Some(k) = killer
                && k != id
                && let Some(shooter) = scores.iter_mut().find(|r| r.id == k)
            {
                let friendly = team.is_some() && shooter.team == team;
                shooter.kills += if friendly { -1 } else { 1 };
                if !friendly {
                    shooter.stats.frag();
                }
                if let Some(side) = shooter.team {
                    tally[side.index()] += if friendly { -1 } else { 1 };
                }
            }
        }
    }
    if dirty {
        scores.sort_by_key(|r| (r.team, std::cmp::Reverse(r.kills), r.deaths, r.id));
    }
    dirty
}

/// Lives that end with this roster: each victim and the killer the server recorded.
fn deaths<'a>(
    scores: &[Score],
    roster: impl Iterator<Item = Roster<'a>>,
) -> Vec<(u64, Option<u64>)> {
    roster
        .filter(|r| !r.3 && scores.iter().any(|s| s.id == r.0 && s.alive))
        .map(|r| (r.0, r.4))
        .collect()
}

fn fighter(scores: &[Score], id: u64) -> Option<Fighter> {
    let row = scores.iter().find(|r| r.id == id)?;
    Some(Fighter {
        id,
        name: row.name.clone(),
        team: row.team,
    })
}

/// Explain a death from this tick's landed shots. A recorded killer without a
/// lethal shot threw a grenade; no killer means a fall unless the victim
/// switched teams.
fn kill(
    scores: &[Score],
    (victim, killer): (u64, Option<u64>),
    events: &[Event],
    weapon: impl Fn(u64) -> Option<&'static str>,
    chosen: &[(u64, Cause)],
) -> Option<Kill> {
    let lethal = events
        .iter()
        .find(|e| e.victim == Some(victim) && e.shot.strike.is_some_and(|s| s.remaining == 0));
    let (killer, cause) = match (lethal, killer) {
        (Some(e), _) => (
            Some(e.shooter),
            Cause::Rifle {
                weapon: weapon(e.shooter).unwrap_or("RIFLE").to_owned(),
                headshot: e
                    .shot
                    .strike
                    .is_some_and(|s| s.region == injury::Region::Head),
                wallbang: e.shot.entry.is_some(),
            },
        ),
        (None, Some(k)) => (
            Some(k),
            chosen
                .iter()
                .find(|(id, cause)| *id == victim && *cause == Cause::Rocket)
                .map_or(Cause::Grenade, |(_, cause)| cause.clone()),
        ),
        (None, None) => (
            None,
            chosen
                .iter()
                .find(|(id, _)| *id == victim)
                .map_or(Cause::Fall, |(_, cause)| cause.clone()),
        ),
    };
    Some(Kill {
        killer: killer
            .filter(|&k| k != victim)
            .and_then(|k| fighter(scores, k)),
        cause,
        victim: fighter(scores, victim)?,
    })
}

/// Credit an assist to everyone else who damaged a victim during the life
/// that just ended. Teammates of the victim earn nothing.
fn credit_assists(
    scores: &mut [Score],
    ended: &[(u64, Option<u64>)],
    damage: &mut std::collections::HashMap<u64, Vec<u64>>,
) {
    for &(victim, killer) in ended {
        let Some(hitters) = damage.remove(&victim) else {
            continue;
        };
        let side = scores.iter().find(|r| r.id == victim).and_then(|r| r.team);
        for row in scores.iter_mut().filter(|r| {
            hitters.contains(&r.id)
                && Some(r.id) != killer
                && r.id != victim
                && (side.is_none() || r.team != side)
        }) {
            row.assists += 1;
        }
    }
}

/// Copy each player's current weapon, finish and reported ping into the board.
fn refresh_details<'a>(
    scores: &mut [Score],
    details: impl Iterator<Item = (u64, &'a str, RifleFinish, Option<u16>)>,
) -> bool {
    let mut dirty = false;
    for (id, weapon, finish, ping) in details {
        let Some(row) = scores.iter_mut().find(|r| r.id == id) else {
            continue;
        };
        if row.weapon != weapon {
            row.weapon = weapon.to_owned();
            dirty = true;
        }
        if row.finish != finish {
            row.finish = finish;
            dirty = true;
        }
        if row.ping != ping {
            row.ping = ping;
            dirty = true;
        }
    }
    dirty
}

const BOT_USAGE: &str = "Use /bot add [skill 1-5] or /bot remove [bot number, name or all].";

const BOT_NAMES: [&str; 50] = [
    "Rambo", "Batman", "John Doe", "Maverick", "Ghost", "Viking", "Bishop", "Cobra", "Nomad",
    "Hunter", "Raven", "Sarge", "Tank", "Rook", "Spectre", "Blaze", "Hawkeye", "Jester", "Brick",
    "Duke", "Shadow", "Bandit", "Iceman", "Wolf", "Ranger", "Diesel", "Atlas", "Gunny", "Comet",
    "Lucky", "Ace", "Bravo", "Boomer", "Doc", "Falcon", "Grizzly", "Hammer", "Joker", "Kodiak",
    "Mustang", "Nova", "Outlaw", "Patch", "Reaper", "Scout", "Titan", "Vandal", "Warden", "Yeti",
    "Zulu",
];

/// A bot's name for its slot. Each server shuffles the list once, so names
/// change between servers but stay distinct and fixed for each slot.
fn bot_name(index: usize) -> String {
    static SEED: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    let seed = *SEED.get_or_init(|| {
        let mut bytes = [0; 8];
        let _ = getrandom::fill(&mut bytes);
        u64::from_le_bytes(bytes) as usize
    });
    // Each step is coprime with 50, so slots visit every name before one repeats.
    let step = [1, 3, 7, 9, 11, 13, 17, 19, 21, 23][seed % 10];
    format!(
        "BOT {}",
        BOT_NAMES[(seed / 10 + index * step) % BOT_NAMES.len()]
    )
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Iff {
    /// Every visible teammate.
    #[default]
    LineOfSight,
    /// Only the teammate under the crosshair.
    Reticle,
    Off,
    /// All living teammates, including those behind cover.
    Names,
}

impl Iff {
    pub const ALL: [Self; 4] = [Self::Names, Self::LineOfSight, Self::Reticle, Self::Off];

    pub fn label(self) -> &'static str {
        match self {
            Self::Names => "Names",
            Self::LineOfSight => "Line of sight",
            Self::Reticle => "Reticle",
            Self::Off => "Off",
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        let name = name.trim();
        // Keep existing server configs and admin macros working.
        if name.eq_ignore_ascii_case("friendly") {
            return Some(Self::Reticle);
        }
        if name.eq_ignore_ascii_case("los") {
            return Some(Self::LineOfSight);
        }
        Self::ALL
            .into_iter()
            .find(|mode| mode.label().eq_ignore_ascii_case(name))
    }

    /// Whether a soldier on `theirs` gets a name for a player on `mine`.
    pub fn names(self, mine: Option<Team>, theirs: Option<Team>, aimed: bool) -> bool {
        mine.is_some()
            && mine == theirs
            && match self {
                Self::LineOfSight | Self::Names => true,
                Self::Reticle => aimed,
                Self::Off => false,
            }
    }
}

const HELP: &str = "\
Commands (type them here or in chat with a leading /):
  /status             players with their id, team and ping
  /kill               end your own life
  /name <new name>    change your name (3-20 letters, digits, _ or -)
  /team gold|blue|auto change sides
  /login <password>   become a server admin until you disconnect (F5 opens the admin menu)
  /admin <password>   the same as /login
  /logout             give up admin rights on this connection
Admins only:
  /edit on|off        join or leave session map editing (F7)
  /edit off all       end map editing for every admin
  /map <name> [mode]  switch map, and mode in the same restart
  /map next           switch to the next map in the server's rotation
  /map reload         reload this map for everyone and discard unsaved edits
  /noclip [on|off]    toggle inspection flight or set it explicitly
  /iff names|los|reticle|off   set teammate name visibility
  /minimap all|off|los+noise+sensor   set which enemies the minimap shows; name any of the three
  /time default|dawn|day|sunset|night|<hh:mm>   set the time of day at once
  /sun 1-360|auto     turn the sun or moon to a side: 90 is right on the minimap, 360 the top
  /weather default|clear|clouded|drizzle|rain|lightfog|densefog|storm|snow
  /tune <knob>=<value>  try another speed, height, throw or smoke; /tune reset
  /ammo on|off        your own ammunition and utility never run out
  /heal               restore your own health
  /mode <mode>        switch mode (deathmatch|team|elimination|capture|snd)
  /match start|restart|end
  /respawns unlimited|none|individual <n>|team <n>   limit respawns in a round or match
  /teamtime 5|10|15   set the team-deathmatch clock
  /teamkills 1-999    set the team-deathmatch winning score
  /kick <id or name>  disconnect a player
  /password <new>     change the admin password
  /bot add [skill] | /bot remove [number, name or all]";

struct StatusRow {
    id: String,
    name: String,
    team: Option<Team>,
    ping: Option<u16>,
    /// `None` for bots.
    address: Option<String>,
}

/// The `/status` reply: an ASCII table of everyone on the server. Only
/// admins see addresses.
fn status_table(rows: &[StatusRow], admin: bool) -> String {
    let mut header = vec!["ID", "NAME", "TEAM", "PING"];
    if admin {
        header.push("ADDRESS");
    }
    let cells: Vec<Vec<String>> = rows
        .iter()
        .map(|row| {
            let mut cells = vec![
                row.id.clone(),
                row.name.clone(),
                row.team.map_or("-", Team::name).to_owned(),
                match (row.ping, &row.address) {
                    (_, None) => "BOT".into(),
                    (Some(ms), _) => format!("{ms} ms"),
                    (None, _) => "-".into(),
                },
            ];
            if admin {
                cells.push(row.address.clone().unwrap_or_else(|| "-".into()));
            }
            cells
        })
        .collect();
    let widths: Vec<usize> = (0..header.len())
        .map(|i| {
            cells
                .iter()
                .map(|r| r[i].chars().count())
                .chain([header[i].len()])
                .max()
                .unwrap_or(0)
        })
        .collect();
    let rule = widths
        .iter()
        .fold("+".to_owned(), |line, w| line + &"-".repeat(w + 2) + "+");
    let line = |cells: &[String]| {
        cells
            .iter()
            .zip(&widths)
            .fold("|".to_owned(), |line, (cell, w)| {
                line + &format!(" {cell:<w$} |")
            })
    };
    let header: Vec<String> = header.into_iter().map(str::to_owned).collect();
    let mut out = vec![rule.clone(), line(&header), rule.clone()];
    out.extend(cells.iter().map(|r| line(r)));
    out.push(rule);
    out.join("\n")
}

/// Told to a player whose signed lobby ticket carries admin rights (#121).
const LOBBY_ADMIN: &str =
    "Your lobby account is an admin on this server: Server Controls (F5) need no password.";

/// `/admin <password>` is another name for `/login <password>` (#333).
fn admin_alias(order: &str) -> String {
    match order.strip_prefix("/admin") {
        Some(rest) if rest.is_empty() || rest.starts_with(char::is_whitespace) => {
            format!("/login{rest}")
        }
        _ => order.to_owned(),
    }
}

#[test]
fn admin_is_another_name_for_login() {
    assert_eq!(admin_alias("/admin hunter22"), "/login hunter22");
    assert_eq!(admin_alias("/admin"), "/login");
    assert_eq!(admin_alias("/administer x"), "/administer x");
    assert_eq!(admin_alias("/login pw"), "/login pw");
}

/// Wrong passwords a connection may try before `/login` stops answering.
const MAX_LOGINS: u8 = 5;

/// The server's admin password (#109), kept as a SHA-256 hash. It starts as
/// `FC_ADMIN_PASSWORD`, or `admin`, until an admin changes it. A change is
/// saved to `FC_ADMIN_PASSWORD_FILE` (default `admin-password.sha256`) so it
/// outlives a restart.
struct AdminPassword {
    hash: [u8; 32],
    file: Option<std::path::PathBuf>,
}

impl AdminPassword {
    const DEFAULT: &str = "admin";

    fn digest(password: &str) -> [u8; 32] {
        use sha2::{Digest, Sha256};
        Sha256::digest(password.as_bytes()).into()
    }

    fn from_env() -> Self {
        // Test servers keep the default in memory and never touch a saved password.
        if cfg!(test) {
            return Self {
                hash: Self::digest(Self::DEFAULT),
                file: None,
            };
        }
        let file = std::env::var_os("FC_ADMIN_PASSWORD_FILE")
            .map_or_else(|| "admin-password.sha256".into(), std::path::PathBuf::from);
        Self::load(file, std::env::var("FC_ADMIN_PASSWORD").ok())
    }

    fn load(file: std::path::PathBuf, initial: Option<String>) -> Self {
        let saved = std::fs::read_to_string(&file).ok().and_then(|text| {
            let text = text.trim();
            let bytes: Vec<u8> = (0..text.len())
                .step_by(2)
                .filter_map(|i| u8::from_str_radix(text.get(i..i + 2)?, 16).ok())
                .collect();
            <[u8; 32]>::try_from(bytes).ok()
        });
        let initial = initial.unwrap_or_else(|| Self::DEFAULT.into());
        Self {
            hash: saved.unwrap_or_else(|| Self::digest(&initial)),
            file: Some(file),
        }
    }

    /// For a game a player hosts: nobody knows it, so nobody on the network
    /// takes over by the default. The host is admin without it, and may set
    /// one for others with `/password`.
    fn unknown() -> io::Result<Self> {
        let mut hash = [0; 32];
        getrandom::fill(&mut hash).map_err(|e| io::Error::other(e.to_string()))?;
        Ok(Self { hash, file: None })
    }

    fn is_default(&self) -> bool {
        self.hash == Self::digest(Self::DEFAULT)
    }

    fn matches(&self, guess: &str) -> bool {
        Self::digest(guess) == self.hash
    }

    fn set(&mut self, password: &str) -> io::Result<()> {
        let hash = Self::digest(password);
        if let Some(file) = &self.file {
            let hex: String = hash.iter().map(|b| format!("{b:02x}")).collect();
            std::fs::write(file, hex + "\n")?;
        }
        self.hash = hash;
        Ok(())
    }
}

/// Run an admin's `/bot` command. Each bot keeps the player slot matching its
/// index, so `taken` reports the slots humans hold or are joining into.
fn bot_command(
    text: &str,
    bots: &mut Vec<Computer>,
    taken: impl Fn(usize) -> bool,
    level: Level,
    tick: u64,
) -> Result<String, String> {
    let mut words = text.split_whitespace();
    // The admin panel buttons send "/bots".
    if !matches!(words.next(), Some("/bot" | "/bots")) {
        return Err(format!("Unknown command. {BOT_USAGE}"));
    }
    match (words.next(), words.next(), words.next()) {
        (Some("add"), skill, None) => {
            let skill = match skill {
                None => 3,
                Some(s) => s
                    .parse()
                    .ok()
                    .filter(|s| (1..=5).contains(s))
                    .ok_or("Bot skill must be 1 to 5.")?,
            };
            let index = (0..MAX_BOTS)
                .find(|&i| !bots.iter().any(|b| b.index == i) && !taken(bot_seat(i)))
                .ok_or("The server is full.")?;
            bots.push(Computer::new(level, index, skill, tick));
            Ok(format!(
                "added {} (bot {}, skill {skill})",
                bot_name(index),
                index + 1
            ))
        }
        (Some("remove"), None, None) => {
            let bot = bots.pop().ok_or("No such bot.")?;
            Ok(format!("removed {}", bot_name(bot.index)))
        }
        (Some("remove"), Some(target), None) if target.eq_ignore_ascii_case("all") => {
            if bots.is_empty() {
                return Err("No bots to remove.".into());
            }
            bots.clear();
            Ok("removed all bots".into())
        }
        (Some("remove"), Some(_), _) => {
            // A name may contain a space, like "John Doe".
            let wanted = text
                .split_whitespace()
                .skip(2)
                .collect::<Vec<_>>()
                .join(" ");
            let named = |b: &&Computer| {
                let name = bot_name(b.index);
                name.eq_ignore_ascii_case(&wanted)
                    || name[4..].eq_ignore_ascii_case(&wanted)
                    || wanted.parse::<usize>() == Ok(b.index + 1)
            };
            let at = bots.iter().position(|b| named(&b)).ok_or("No such bot.")?;
            Ok(format!("removed {}", bot_name(bots.remove(at).index)))
        }
        _ => Err(BOT_USAGE.into()),
    }
}

pub const RESPAWN_DELAY: Duration = Duration::from_secs(3);
/// Seconds of spawn protection after every spawn (#195). The server's
/// `FC_SPAWN_PROTECTION` (seconds, 0 turns it off) overrides it.
pub const SPAWN_PROTECTION: f32 = 3.;

/// Spawn protection in ticks, read once from the environment.
fn spawn_protection_ticks() -> u16 {
    static TICKS: std::sync::OnceLock<u16> = std::sync::OnceLock::new();
    *TICKS.get_or_init(|| {
        let seconds = std::env::var("FC_SPAWN_PROTECTION")
            .ok()
            .and_then(|v| v.trim().parse::<f32>().ok())
            .filter(|s| s.is_finite() && *s >= 0.)
            .unwrap_or(SPAWN_PROTECTION);
        (seconds.min(30.) / DT).round() as u16
    })
}
/// Bots come back on their own after this long.
pub const BOT_RESPAWN_DELAY: Duration = Duration::from_secs(5);

fn map_file_name(level: Level) -> &'static str {
    match level {
        Level::Range => "range",
        Level::Embassy => "embassy",
        Level::Castle => "castle",
    }
}

fn short_revision(bytes: &[u8; 32]) -> String {
    bytes
        .iter()
        .take(6)
        .fold(String::with_capacity(12), |mut acc, b| {
            use std::fmt::Write;
            let _ = write!(acc, "{b:02x}");
            acc
        })
}

struct Peer {
    clips: Vec<kill_view::Clip>,
    permit: Option<kill_view::Permit>,
    finish: RifleFinish,
    stats: Option<net_trace::ServerRow>,
    down_since: Option<Instant>,
    name: Option<String>,
    admin: bool,
    /// The admin status this client was last told.
    told_admin: (bool, bool),
    password_verified: bool,
    /// Owes this client the map list: on join, and when it asks (#204).
    owe_maps: bool,
    told_iff: Option<Iff>,
    told_enemy_map: Option<radar::EnemyMap>,
    /// The respawn rule and this player's respawns left, as last told.
    told_respawns: Option<(Respawns, Option<u8>)>,
    /// The tuning and endless ammunition this client last heard of.
    told_tuning: Option<(Tuning, bool)>,
    /// The glass panes' states this client was last told (#366).
    told_panes: Option<crate::sim::glass::PaneStates>,
    /// The spinner epoch and count this client was last told (#851).
    told_spins: Option<(u32, usize)>,
    told_environment: Option<crate::weather::Environment>,
    /// Wrong `/login` passwords on this connection.
    failed_logins: u8,
    throttle: chat::Throttle,
    message: Option<String>,
    commands: Vec<String>,
    edit: Option<editing::Request>,
    editing: bool,
    catch_up: bool,
    credit: u8,
    backlog_ticks: u8,
    recovery_grace: u8,
    spawn_feet: Vec3,
    route: transport::Route,
    queue: std::collections::BTreeMap<u64, Input>,
    wire: Wire,
    id: u64,
    slot: usize,
    ack: u64,
    player: Player,
    held: Input,
    /// The tick the shooter saw when this tick's shot was fired.
    shown: Option<rewind::View>,
    /// A frag or smoke grenade thrown this tick, waiting to join the
    /// server's list.
    frag: Option<Frag>,
    /// A 40mm round fired from the hand this tick, waiting to land.
    launch: Option<GrenadeBlast>,
    /// The rocket fired on this tick.
    rocket: Option<Launch>,
    /// Where a motion sensor was set down this tick (#209).
    deploy: Option<Vec3>,
    /// Where this tick's binocular mark landed (#680).
    mark: Option<Vec3>,
    /// The marks last sent to this player.
    marks_sent: Vec<Vec3>,
    /// Asked this tick to open or close the door they look at (#270).
    use_door: bool,
    killer: Option<(u64, Vec3)>,
    idle_ticks: u16,
    team: Option<Team>,
    allow_respawn: bool,
    /// Held at spawn by the round's freeze time (#257).
    frozen: bool,
    ready: bool,
    ping: Option<u16>,
}

/// Connection state that survives replacing the simulation and UDP route.
struct Session {
    id: u64,
    name: Option<String>,
    admin: bool,
    password_verified: bool,
    failed_logins: u8,
    throttle: chat::Throttle,
    team: Option<Team>,
}
fn identify(ticket: &str, tickets: &mut identity::Tickets) -> io::Result<(String, bool)> {
    if let Some(raw) = ticket.strip_prefix("name:") {
        if !identity::valid_nickname(raw) {
            return Err(io::Error::other("invalid nickname"));
        }
        Ok((raw.to_owned(), false))
    } else {
        tickets
            .redeem(ticket)
            .ok_or_else(|| io::Error::other("expired join, retry from lobby"))
    }
}

impl Peer {
    /// Validate the whole order before changing either the kit or its finish.
    /// A cosmetic switch must never restock a weapon or interrupt an action.
    fn kit_order(&mut self, text: &str) -> Result<String, String> {
        let mut words = text.split_whitespace();
        if words.next() == Some("/finish") {
            let (Some(name), None) = (words.next(), words.next()) else {
                return Err("Usage: /finish factory | service | field".into());
            };
            self.finish = RifleFinish::parse(name)?;
            return Ok(format!("{} finish selected", self.finish.label()));
        }

        const USAGE: &str =
            "Usage: /role rifleman | sniper | medic | grenadier [rifle | rocket [finish]]";
        let role = words.next().and_then(UnitRole::parse).ok_or(USAGE)?;
        let rifle = match words.next() {
            // The launcher names the Grenadier's second kit better than its
            // carbine does.
            Some("rocket" | "launcher") if role == UnitRole::Grenadier => RifleVariant::Carbine,
            Some(name) => {
                RifleVariant::parse(name).ok_or_else(|| format!("No rifle called {name}."))?
            }
            None => role.specs().default_rifle,
        };
        let finish = words.next().map(RifleFinish::parse).transpose()?;
        if words.next().is_some() {
            return Err(USAGE.into());
        }
        if finish.is_none() || (role, rifle) != (self.player.role, self.player.rifle) {
            self.player.select_kit(role, rifle)?;
        }
        if let Some(finish) = finish {
            self.finish = finish;
        }
        Ok(format!(
            "switched to {} ({}), {}",
            role.specs().label,
            rifle.specs().label,
            if self.player.health.hp > 0 {
                "in hand now"
            } else {
                "from your next life"
            }
        ))
    }

    /// Stand up fresh at `feet`, keeping the view direction.
    fn place(&mut self, feet: Vec3) {
        let role = self.player.role;
        let rifle = self.player.rifle;
        self.killer = None;
        self.down_since = None;
        self.spawn_feet = feet;
        self.player = Player {
            feet,
            yaw: self.player.yaw,
            tuning: self.player.tuning,
            endless: self.player.endless,
            health: Health {
                shield: spawn_protection_ticks(),
                ..default()
            },
            ..default()
        };
        // The kit was valid when it was picked, so it is again now.
        let _ = self.player.select_kit(role, rifle);
        self.held = Input {
            yaw: self.player.yaw,
            ..default()
        };
    }
    fn enqueue(&mut self, commands: Vec<Input>) -> io::Result<()> {
        for cmd in commands {
            if cmd.seq <= self.ack {
                continue;
            }
            if cmd.seq - self.ack > 256
                || !cmd.movement.is_finite()
                || cmd.movement.abs().max_element() > 1.
                || !cmd.yaw.is_finite()
                || !cmd.pitch.is_finite()
                || !(-1..=1).contains(&cmd.peek)
            {
                return Err(io::Error::other("invalid input"));
            }
            if let std::collections::btree_map::Entry::Vacant(slot) = self.queue.entry(cmd.seq) {
                // Only an admin may shoot without recoil (#288) or fly (#616).
                let noclip = cmd.noclip && self.admin;
                let cmd = Input {
                    calibration: cmd.calibration && self.admin,
                    noclip,
                    ..cmd
                };
                slot.insert(if noclip { cmd.inspecting() } else { cmd });
                if let Some(stats) = &mut self.stats {
                    stats.new_inputs += 1;
                }
            }
        }
        Ok(())
    }
    fn step(
        &mut self,
        map: &Range,
        tickets: &mut identity::Tickets,
        occupied: &mut Vec<Occupant>,
        missed: u8,
    ) -> io::Result<Option<Shot>> {
        self.idle_ticks = self.idle_ticks.saturating_add(1);
        for _ in 0..16 {
            let Some(request) =
                self.wire
                    .receive::<transport::Request>(if self.admin && self.editing {
                        32768
                    } else {
                        2048
                    })?
            else {
                break;
            };
            match request {
                // Only the door asks for proof, before a player has a seat.
                transport::Request::Unlock(_)
                | transport::Request::MapAck
                | transport::Request::Spawn => {}
                transport::Request::Movement(clip) => self.clips.push(clip),
                transport::Request::Inputs(batch) => {
                    if let Some(stats) = &mut self.stats {
                        stats.tcp_batches += 1;
                    }
                    self.route.acknowledge(batch.seen);
                    self.enqueue(batch.inputs)?;
                }
                transport::Request::Identify(ticket) => {
                    if self
                        .name
                        .as_deref()
                        .is_some_and(|name| ticket.strip_prefix("name:") == Some(name))
                    {
                        continue;
                    }
                    if self.name.is_some() {
                        return Err(io::Error::other("already identified"));
                    }
                    let (name, admin) = identify(&ticket, tickets)?;
                    self.wire.send(&transport::Reply::Identity(name.clone()))?;
                    self.name = Some(name);
                    self.admin |= admin;
                    if admin {
                        self.wire
                            .send(&transport::Reply::Notice(LOBBY_ADMIN.into()))?;
                    }
                }
                transport::Request::Chat(text) if text.trim_start().starts_with('/') => {
                    let mut words = text.split_whitespace();
                    let adding_bot = matches!(words.next(), Some("/bot" | "/bots"))
                        && words.next() == Some("add");
                    // F5 sends one command per click. Several can arrive in one server tick.
                    let accepted = if self.admin && adding_bot {
                        chat::valid(&text)
                    } else {
                        self.throttle.accept(&text, Instant::now())
                    };
                    if accepted {
                        self.commands.push(admin_alias(text.trim()));
                    }
                }
                transport::Request::Chat(text) => {
                    if self.player.health.hp > 0 && self.throttle.accept(&text, Instant::now()) {
                        self.message = Some(text.trim().to_owned());
                    }
                }
                transport::Request::Edit(edit) => {
                    if self.admin && self.editing && self.edit.is_none() {
                        self.edit = Some(edit);
                    } else {
                        self.wire.send(&transport::Reply::EditDenied(
                            "Enable edit mode as admin first.".into(),
                        ))?;
                    }
                }
                transport::Request::Maps => self.owe_maps = true,
                transport::Request::Ping(ms) => {
                    // Small jitter would rebroadcast the board for nothing.
                    let ms = ms.min(999);
                    if self.ping.is_none_or(|p| p.abs_diff(ms) >= 5) {
                        self.ping = Some(ms);
                    }
                }
            }
        }
        // For short gaps the client keeps predicting. Only spend time the server
        // actually missed, at most two extra movement steps. Stop before action edges.
        if self.catch_up {
            // A scheduler reset discards deadlines without running the usual
            // wait ticks. Only credit consecutive inputs already here, reserving
            // one for this tick. An idle peer cannot bank a pause for later.
            if missed > 0 {
                let available = (1..=u64::from(MAX_RECOVERY) + 1)
                    .take_while(|n| self.queue.contains_key(&(self.ack + n)))
                    .count()
                    .saturating_sub(1) as u8;
                self.credit += missed.min(available.saturating_sub(self.credit));
            }
            if !self.queue.contains_key(&(self.ack + 1)) && self.credit < INPUT_GRACE {
                self.backlog_ticks = 0;
                self.credit += 1;
                self.recovery_grace = INPUT_GRACE;
                if let Some(stats) = &mut self.stats {
                    stats.waiting = true;
                }
                return Ok(None);
            }
            for _ in 0..2 {
                if self.credit == 0 || !self.queue.contains_key(&(self.ack + 2)) {
                    break;
                }
                let Some(cmd) = self.queue.get(&(self.ack + 1)) else {
                    break;
                };
                if cmd.fire
                    || cmd.reload
                    || cmd.jump
                    || cmd.respawn
                    || cmd.throw
                    || cmd.interact
                    || self.player.charge > 0.
                {
                    break;
                }
                let cmd = self.queue.remove(&(self.ack + 1)).unwrap();
                self.ack = cmd.seq;
                self.credit -= 1;
                if let Some(stats) = &mut self.stats {
                    stats.catch_up += 1;
                }
                let cmd = if self.frozen { cmd.frozen() } else { cmd };
                cmd.apply(&mut self.player, map);
            }
            // The first packet after a gap may cover only part of the wait.
            // Retain unspent steps for the rest of the batch, without granting
            // any new steps or extending the two-extra-steps-per-tick limit.
            self.recovery_grace = self.recovery_grace.saturating_sub(1);
            if self.recovery_grace == 0
                && self.queue.contains_key(&(self.ack + 1))
                && !self.queue.contains_key(&(self.ack + 2))
            {
                self.credit = 0;
            }
        }
        // A pause can land between peers, after we sampled the clock. Allow
        // one tick for the scheduler to notice before trimming a new burst.
        // Keep a hard limit even then, and exclude funded recovery steps.
        let queue_limit = 8 + usize::from(if self.backlog_ticks == 0 && self.credit == 0 {
            MAX_RECOVERY
        } else {
            self.credit
        });
        // Drain a persistent unfunded backlog every four ticks after eight.
        self.backlog_ticks =
            if self.credit == 0 && (1..=3).all(|n| self.queue.contains_key(&(self.ack + n))) {
                self.backlog_ticks.saturating_add(1)
            } else {
                0
            };
        let drain = self.catch_up && self.backlog_ticks >= 8;
        let first = self.ack + 1;
        for _ in 0..32 {
            let Some(cmd) = self.queue.remove(&(self.ack + 1)) else {
                break;
            };
            self.idle_ticks = 0;
            self.ack = cmd.seq;
            self.held = cmd;
            if cmd.fire
                || cmd.reload
                || cmd.jump
                || cmd.respawn
                || cmd.throw
                || cmd.interact
                || cmd.switch.is_some()
                // Each input counts while a throw builds, so its release is
                // never merged away.
                || self.player.charge > 0.
                || (self.catch_up && self.queue.len() < queue_limit && !(drain && cmd.seq == first))
            {
                break;
            }
        }
        if drain && self.ack > first {
            self.backlog_ticks = 4;
        }
        if self.idle_ticks > 2 {
            self.held.movement = Vec2::ZERO;
        }
        if std::mem::take(&mut self.held.respawn)
            && self.allow_respawn
            && self.player.health.hp == 0
            && self
                .down_since
                .is_some_and(|t| t.elapsed() >= RESPAWN_DELAY)
        {
            let Some(feet) = respawn_site(
                map,
                self.player.feet,
                self.spawn_feet,
                occupied,
                self.killer.map(|(_, eye)| eye),
                self.team,
            ) else {
                return Ok(None);
            };
            occupied.push((feet, self.team));
            self.place(feet);
        }

        if self.frozen {
            self.held = self.held.frozen();
        }
        let shot = self.held.apply(&mut self.player, map);
        self.shown = self.held.shown.take();
        if self.held.throws(&self.player) {
            self.frag = self.player.throw_frag(map);
        } else if self.held.smokes(&self.player) {
            self.frag = self.player.throw_smoke(map);
        }
        if self.held.launches(&self.player) {
            self.launch = self.player.fire_grenade(map);
        }
        if self.held.rockets(&self.player) {
            self.rocket = self.player.fire_rocket();
        }
        if self.held.deploys(&self.player) {
            self.deploy = self.player.deploy_sensor(map);
        }
        if self.held.marks(&self.player) {
            self.mark = self.player.binocular_target(map);
        }
        self.held.throw = false;
        self.held.switch = None;
        self.use_door |= std::mem::take(&mut self.held.interact);
        // Aim inputs are absolute. Keep the shot's settled aim on ticks without a packet.
        self.held.pitch = self.player.pitch;
        self.held.yaw = self.player.yaw;
        // A building throw keeps the trigger held through a missing packet,
        // so a late packet cannot release it early.
        if self.player.charge <= 0. {
            self.held.fire = false;
        }
        self.held.reload = false;
        self.held.jump = false;
        Ok(shot)
    }
}
/// Every soldier as a snapshot shows them. A noclip flier is left out, so
/// nobody sees or shoots them (#616).
fn poses(peers: &[Peer], bots: &[Computer]) -> Vec<Pose> {
    peers
        .iter()
        .filter(|p| !p.player.noclip)
        .map(|p| (p.id, &p.player))
        .chain(bots.iter().map(|b| (b.id, &b.player)))
        .map(|(id, p)| Pose::of(id, p))
        .collect()
}
/// Applies an armed 40mm blast to every living soldier and returns how many
/// it hurt. A dud hurts no one.
fn launcher_hits(
    map: &mut Range,
    blast: GrenadeBlast,
    (owner, owner_eye, tick): (u64, Vec3, u64),
    peers: &mut [Peer],
    bots: &mut [Computer],
    damage: &mut std::collections::HashMap<u64, Vec<u64>>,
    dealt: &mut Vec<Dealt>,
) -> usize {
    if !blast.armed {
        return 0;
    }
    // Glass nearby breaks first, so the blast reaches through it (#366).
    map.blast_panes(blast.impact);
    let targets = peers
        .iter_mut()
        .map(|p| (p.id, &mut p.player, &mut p.killer, Some(&mut p.wire)))
        .chain(
            bots.iter_mut()
                .map(|b| (b.id, &mut b.player, &mut b.killer, None)),
        );
    let mut hits = 0;
    for (id, player, killer, wire) in targets {
        if player.health.hp == 0 {
            continue;
        }
        let dmg = grenade_blast_damage(map, blast.impact, player.feet, player.height);
        let before = player.health.hp;
        if !player.health.blast(dmg) {
            continue;
        }
        damage.entry(id).or_default().push(owner);
        dealt.push(Dealt {
            by: owner,
            to: id,
            hp: u32::from(before - player.health.hp),
            bullet: false,
        });
        if player.health.hp == 0 {
            *killer = Some((owner, owner_eye));
            // Only the victim needs the trajectory, and only for a killcam.
            if id != owner
                && let Some(wire) = wire
            {
                let _ = wire.send(&transport::Reply::FatalLauncher(tick, blast));
            }
        }
        hits += 1;
    }
    hits
}

/// A living soldier a rocket can hurt: id, player, killer, and the wire of a
/// human, whose killcam wants the trajectory.
type Target<'a> = (
    u64,
    &'a mut Player,
    &'a mut Option<(u64, Vec3)>,
    Option<&'a mut Wire>,
);
fn rocket_targets<'a>(
    peers: &'a mut [Peer],
    bots: &'a mut [Computer],
) -> impl Iterator<Item = Target<'a>> {
    peers
        .iter_mut()
        .filter(|p| !p.player.noclip)
        .map(|p| (p.id, &mut p.player, &mut p.killer, Some(&mut p.wire)))
        .chain(
            bots.iter_mut()
                .map(|b| (b.id, &mut b.player, &mut b.killer, None)),
        )
        .filter(|(_, player, _, _)| player.health.hp > 0)
}

/// What a launch or a rocket did to soldiers, for the scores.
struct Harm<'a> {
    owner: u64,
    owner_eye: Vec3,
    tick: u64,
    damage: &'a mut std::collections::HashMap<u64, Vec<u64>>,
    dealt: &'a mut Vec<Dealt>,
    chosen: &'a mut Vec<(u64, Cause)>,
}
impl Harm<'_> {
    /// Hurts one soldier, friend or foe, and says whether it did.
    fn hurt(&mut self, target: Target, amount: u8, blast: Option<GrenadeBlast>) -> bool {
        let (id, player, killer, wire) = target;
        let before = player.health.hp;
        if !player.health.blast(amount) {
            return false;
        }
        self.damage.entry(id).or_default().push(self.owner);
        self.dealt.push(Dealt {
            by: self.owner,
            to: id,
            hp: u32::from(before - player.health.hp),
            bullet: false,
        });
        if player.health.hp == 0 {
            *killer = Some((self.owner, self.owner_eye));
            self.chosen.push((id, Cause::Rocket));
            if id != self.owner
                && let (Some(wire), Some(blast)) = (wire, blast)
            {
                let _ = wire.send(&transport::Reply::FatalLauncher(self.tick, blast));
            }
        }
        true
    }

    /// The gas behind a launch. It spares nobody but the shooter.
    fn backblast(
        &mut self,
        map: &Range,
        launch: &Launch,
        peers: &mut [Peer],
        bots: &mut [Computer],
    ) -> usize {
        let mut hits = 0;
        let owner = self.owner;
        for target in rocket_targets(peers, bots).filter(|t| t.0 != owner) {
            let p = &target.1;
            let amount = rocket::backblast(map, launch.eye, launch.dir, p.feet, p.height);
            hits += usize::from(self.hurt(target, amount, None));
        }
        hits
    }

    /// A rocket striking at `at`, `struck` being the soldier it met. Under
    /// the arming distance only that soldier is hurt.
    fn rocket(
        &mut self,
        map: &mut Range,
        blast: GrenadeBlast,
        struck: Option<u64>,
        peers: &mut [Peer],
        bots: &mut [Computer],
    ) -> usize {
        let at = blast.impact;
        if blast.armed {
            // Glass nearby breaks first, so the blast reaches through it (#366).
            map.blast_panes(at);
        }
        let mut hits = 0;
        for target in rocket_targets(peers, bots) {
            let (id, p) = (target.0, &mut *target.1);
            let mut amount = 0_u8;
            if struck == Some(id) {
                amount = rocket::IMPACT_DAMAGE;
            }
            if blast.armed {
                amount = amount
                    .saturating_add(rocket::blast(map, at, p.feet, p.height))
                    .saturating_add(rocket::fragments(map, at, p.feet, p.height));
                if amount > 0 {
                    p.knock(frag_knockback(at, rocket::BLAST_RADIUS, p.feet, p.height));
                }
            }
            hits += usize::from(self.hurt(target, amount, Some(blast)));
        }
        hits
    }
}

/// The first soldier on the straight path a rocket flew this tick.
fn rocket_meets(
    from: Vec3,
    to: Vec3,
    owner: u64,
    peers: &[Peer],
    bots: &[Computer],
) -> Option<(u64, Vec3)> {
    let (dir, len) = (to - from).normalize_and_length();
    peers
        .iter()
        .map(|p| (p.id, &p.player))
        .chain(bots.iter().map(|b| (b.id, &b.player)))
        .filter(|(id, p)| *id != owner && p.health.hp > 0 && !p.noclip)
        .filter_map(|(id, p)| Some((id, injury::Body::player(p).struck_at(from, dir, len)?)))
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(id, at)| (id, from + dir * at))
}

// Server-side only. Consume the same distance counter as local footstep audio.
fn movement_sound(p: &mut Player, landed: bool) -> Option<f32> {
    if p.health.hp == 0 || p.noclip || p.climbing || p.jumped || p.velocity != 0. {
        p.steps = 0.;
        return None;
    }
    if landed {
        p.steps = 0.;
        return Some(20.);
    }
    if p.height < 1. || p.speed.xz().length_squared() < 0.01 {
        p.steps = 0.;
        return None;
    }
    let sprint = p.height >= 1.6 && p.speed.xz().length() > SPRINT_THRESHOLD;
    let (stride, reach) = if p.height < 1.6 {
        (0.95, 4.)
    } else if sprint {
        (1.84, 25.)
    } else {
        (1.6, 12.)
    };
    if p.steps < stride {
        return None;
    }
    p.steps %= stride;
    Some(if p.shuffle && !sprint {
        reach * SHUFFLE_HUSH
    } else {
        reach
    })
}

// Reserve nearby fire support before committing to a partial magazine change.
fn stagger_reloads(bots: &[Computer], peers: &[Peer], actions: &mut [Input]) {
    for (i, b) in bots.iter().enumerate() {
        let Some(team) = b.team else { continue };
        if !actions[i].reload
            || b.player.ammo < b.player.arm().specs().capacity / 4
            || b.player.health.hp == 0
            || b.player.reload > 0.
        {
            continue;
        }
        let close = |p: &Player| p.health.hp > 0 && p.feet.distance_squared(b.player.feet) < 64.;
        // Fewer rounds goes first. Break ties by seat so both never wait.
        let busy = bots.iter().enumerate().any(|(j, m)| {
            j != i
                && m.team == Some(team)
                && close(&m.player)
                && (m.player.reload > 0.
                    || (actions[j].reload
                        && m.player.ammo < m.player.arm().specs().capacity
                        && (m.player.ammo, j) < (b.player.ammo, i)))
        }) || peers.iter().any(|m| {
            m.team == Some(team) && !m.player.noclip && m.player.reload > 0. && close(&m.player)
        });
        if busy {
            actions[i].reload = false;
        }
    }
}

struct Computer {
    site_ticks: u8,
    id: u64,
    index: usize,
    skill: u8,
    brain: crate::bot::Bot,
    player: Player,
    down_ticks: u16,
    killer: Option<(u64, Vec3)>,
    spawn_feet: Vec3,
    team: Option<Team>,
}
impl Computer {
    fn new(level: Level, index: usize, skill: u8, tick: u64) -> Self {
        let id = u64::MAX - index as u64;
        let mut player = level.spawn(bot_seat(index));
        let range_posts = [vec3(-4., 0., -23.), vec3(6., 0., -35.), vec3(10., 0., -11.)];
        if level == Level::Range
            && let Some(&post) = range_posts.get(index)
        {
            // The normal range spawn line is for cooperative shooting practice.
            player.feet = post;
            player.yaw = std::f32::consts::PI;
        } else if level == Level::Embassy && index == 0 {
            player.feet = vec3(-12., 0., -3.);
            player.yaw = std::f32::consts::FRAC_PI_2;
        }
        player.health.shield = spawn_protection_ticks();
        Self {
            id,
            index,
            skill,
            site_ticks: 0,
            brain: crate::bot::Bot::new(skill, (index as u64 + 1) * 7919 + tick),
            killer: None,
            spawn_feet: player.feet,
            player,
            down_ticks: 0,
            team: None,
        }
    }
}
const RANGE_STARTS: [(f32, f32); 12] = [
    (-12., -18.),
    (4., -16.),
    (-5., -26.),
    (2., -30.),
    (-14., -33.),
    (5., -39.),
    (-3., -43.),
    (12., -45.),
    (-13., -48.),
    (1., -53.),
    (-6., -57.),
    (10., -55.),
];

const EMBASSY_STARTS: [(f32, f32); 16] = [
    (-15., -18.),
    (29., -18.),
    (-15., -35.),
    (29., -35.),
    (-11., -2.),
    (11., -1.5),
    (-33., -2.),
    (33., -2.),
    (-9., -27.),
    (23., -24.),
    (3.6, -23.),
    (12., -23.),
    (-13., -49.),
    (13., -49.),
    (3., -38.),
    (11., -38.),
];

/// Respawn sites for maps without a hand-placed table, such as converted
/// GR1 maps: each map spawn plus two rings around it, standing on the
/// surface. The outer ring lies beyond the 10 m a respawn keeps from anyone,
/// so someone standing on a spawn leaves the outer sites free.
fn spawn_ring_sites(map: &Range) -> Vec<Vec3> {
    ring_sites(map, &map.5.spawns)
}

/// Each spawn and rings of sites round it at its own height.
fn ring_sites(map: &Range, spawns: &[[f32; 2]]) -> Vec<Vec3> {
    let mut sites = vec![];
    for &[x, z] in spawns {
        // A spawn inside a building stands on its floor, not its roof (#873).
        let Some(site) = map.spawn_point(x, z) else {
            continue;
        };
        sites.push(site);
        for (radius, count) in [(8., 8), (16., 12)] {
            for step in 0..count {
                let angle = step as f32 * std::f32::consts::TAU / count as f32;
                let (rx, rz) = (x + angle.cos() * radius, z + angle.sin() * radius);
                // The floor level with the spawn: skip ring points on a
                // cliff, a roof or off the map.
                if let Some(ry) = map
                    .spawn_height(rx, rz)
                    .filter(|ry| (ry - site.y).abs() <= 1.5)
                {
                    let candidate = vec3(rx, ry, rz);
                    if candidate.distance_squared(site) > 0.001 {
                        sites.push(candidate);
                    }
                }
            }
        }
    }
    sites
}

fn spawn_center(map: &Range) -> Vec2 {
    let spawns = &map.5.spawns;
    if spawns.is_empty() {
        return Vec2::ZERO;
    }
    spawns.iter().map(|&p| Vec2::from_array(p)).sum::<Vec2>() / spawns.len() as f32
}

/// A living player's feet and side, as respawn sites see them.
type Occupant = (Vec3, Option<Team>);

/// Enemies closer than this make a respawn site unsafe.
const SPAWN_THREAT_RANGE: f32 = 30.;
/// A respawn keeps this far from anyone alive while the map has room.
const SPAWN_CLEARANCE: f32 = 10.;
/// Enemies farther than this cannot see a respawn site through the fog.
const SPAWN_SIGHT_RANGE: f32 = 150.;

/// How dangerous a site is: enemies within [`SPAWN_THREAT_RANGE`], whether
/// any enemy can see it, then nearness of the closest enemy. Lower is safer.
fn spawn_danger(map: &Range, site: Vec3, enemies: &[Vec3]) -> (usize, bool, u32) {
    let eye = site + Vec3::Y * 1.55;
    let near = enemies
        .iter()
        .filter(|e| e.distance(site) < SPAWN_THREAT_RANGE)
        .count();
    let seen = enemies.iter().any(|e| {
        let from = *e + Vec3::Y * 1.55;
        let ray = eye - from;
        ray.length() < SPAWN_SIGHT_RANGE
            && map
                .ray(from, ray.normalize_or_zero(), ray.length())
                .is_none()
    });
    let nearest = enemies
        .iter()
        .map(|e| e.distance(site))
        .fold(SPAWN_SIGHT_RANGE, f32::min);
    (near, seen, (SPAWN_SIGHT_RANGE - nearest) as u32)
}

fn respawn_site(
    map: &Range,
    death: Vec3,
    previous: Vec3,
    occupied: &[Occupant],
    killer: Option<Vec3>,
    side: Option<Team>,
) -> Option<Vec3> {
    let mut sites = match map.3 {
        Level::Range => RANGE_STARTS.map(|(x, z)| vec3(x, 0., z)).to_vec(),
        Level::Embassy => EMBASSY_STARTS.map(|(x, z)| vec3(x, 0., z)).to_vec(),
        Level::Castle => spawn_ring_sites(map),
    };
    let center = match map.3 {
        Level::Embassy => vec2(7., -14.),
        Level::Range => vec2(0., -47.5),
        Level::Castle => spawn_center(map),
    };
    let free = |sites: &[Vec3], clearance: f32| -> Vec<Vec3> {
        sites
            .iter()
            .copied()
            .filter(|&p| {
                p.distance(previous) > 5.
                    && p.distance(death) > 5.
                    && occupied
                        .iter()
                        .all(|(other, _)| p.distance(*other) >= clearance)
                    && map.fits(p, STAND_HEIGHT)
            })
            .collect()
    };
    let mut available = free(&sites, SPAWN_CLEARANCE);
    // A crowded map first adds rings round its spawns, then lets people
    // spawn closer together, so a full server still seats everyone.
    if available.is_empty() && map.3 != Level::Castle {
        sites.extend(spawn_ring_sites(map));
        available = free(&sites, SPAWN_CLEARANCE);
    }
    for clearance in [SPAWN_CLEARANCE / 2., SPAWN_CLEARANCE / 4.] {
        if available.is_empty() {
            available = free(&sites, clearance);
        }
    }
    // In free-for-all every other living player is an enemy.
    let enemies: Vec<_> = occupied
        .iter()
        .filter(|(_, team)| side.is_none() || *team != side)
        .map(|(feet, _)| *feet)
        .collect();
    let mut scored: Vec<_> = available
        .into_iter()
        .map(|p| (spawn_danger(map, p, &enemies), p))
        .collect();
    // Teams start on opposite halves while their half is safe; otherwise
    // any safer site will do. Fall back to any free site when the home half
    // is full.
    let home = |p: &Vec3| match side {
        Some(Team::Gold) => p.x < center.x,
        Some(Team::Blue) => p.x >= center.x,
        None => true,
    };
    // A map's reserve pockets (#750) open only once no home spawn is safe,
    // so a pushed team re-enters from the flanks instead of the enemy's guns.
    let home_safe = scored
        .iter()
        .any(|((near, seen, _), p)| (*near, *seen) == (0, false) && home(p));
    if !home_safe && !map.5.fallback_spawns.is_empty() {
        let pockets = free(&ring_sites(map, &map.5.fallback_spawns), SPAWN_CLEARANCE);
        scored.extend(
            pockets
                .into_iter()
                .map(|p| (spawn_danger(map, p, &enemies), p)),
        );
    }
    // A wall protects a spawn better than a few extra metres in plain
    // sight. Keep the existing clearance and fallback rules on full maps.
    if scored.iter().any(|((_, seen, _), _)| !seen) {
        scored.retain(|((_, seen, _), _)| !seen);
    }
    let safest = |sites: &[((usize, bool, u32), Vec3)], keep: &dyn Fn(&Vec3) -> bool| {
        sites
            .iter()
            .filter(|(_, p)| keep(p))
            .map(|&((near, seen, _), _)| (near, seen))
            .min()
    };
    let overall = safest(&scored, &|_| true);
    let at_home = safest(&scored, &home);
    if at_home.is_some() && (at_home == overall || at_home == Some((0, false))) {
        scored.retain(|(_, p)| home(p));
    }
    // Keep only the safest sites: no enemy near and none in sight when
    // possible, else the least crowded and then the farthest from enemies.
    if let Some(&(best, _)) = scored.iter().min_by_key(|(danger, _)| *danger) {
        let safe = (best.0, best.1) == (0, false);
        scored.retain(|&(danger, _)| {
            (danger.0, danger.1) == (best.0, best.1) && (safe || danger.2 <= best.2 + 10)
        });
    }
    let mut available: Vec<_> = scored.into_iter().map(|(_, p)| p).collect();
    if available.is_empty() {
        return None;
    }
    if let Some(eye) = killer {
        // Use the playable area centre, not the world origin. Keep the
        // existing clearance filters even if every distant site is occupied.
        let origin = eye.xz();
        let mirror = center * 2. - origin;
        let farthest = available
            .iter()
            .map(|p| p.xz().distance(origin))
            .fold(0., f32::max);
        let threshold = if farthest >= 30. { 30. } else { farthest * 0.9 };
        available.retain(|p| p.xz().distance(origin) >= threshold);
        let opposite = |p: &Vec3| (p.xz() - center).dot(origin - center) < 0.;
        if available.iter().any(opposite) {
            available.retain(opposite);
        }
        let hidden = |p: &Vec3| {
            let ray = *p + Vec3::Y * 1.55 - eye;
            map.ray(eye, ray.normalize_or_zero(), ray.length())
                .is_some()
        };
        if available.iter().any(hidden) {
            available.retain(hidden);
        }
        available.sort_by(|a, b| {
            a.xz()
                .distance_squared(mirror)
                .total_cmp(&b.xz().distance_squared(mirror))
        });
        available.truncate(3);
    }
    Some(available[getrandom::u32().unwrap_or_default() as usize % available.len()])
}

impl Computer {
    fn respawn(&mut self, map: &Range, tick: u64, occupied: &[Occupant]) {
        self.down_ticks = self.down_ticks.saturating_add(1);
        if (self.down_ticks as u64) < BOT_RESPAWN_DELAY.as_secs() * 64 {
            return;
        }
        let Some(feet) = respawn_site(
            map,
            self.player.feet,
            self.spawn_feet,
            occupied,
            self.killer.map(|(_, eye)| eye),
            self.team,
        ) else {
            return;
        };
        self.place(map, tick, feet);
        println!("bot {} respawned at {:?}", self.id, feet);
    }
    /// Takes the weapons that suit the map for a new life.
    fn outfit(&mut self, map: &Range, tick: u64) {
        let (role, rifle) = crate::bot::kit::kit_for(map.sight_line(), self.index, tick);
        let _ = self.player.select_kit(role, rifle);
    }

    fn place(&mut self, map: &Range, tick: u64, feet: Vec3) {
        let team = self.team;
        *self = Self::new(map.3, self.index, self.skill, tick);
        self.team = team;
        self.outfit(map, tick);
        self.spawn_feet = feet;
        self.player.feet = feet;
        self.player.yaw = feet.x.atan2(feet.z);
        self.player.health.shield = spawn_protection_ticks();
    }
}
/// Whether someone stands within respawn clearance of `feet`.
fn crowded(feet: Vec3, occupied: &[Occupant]) -> bool {
    occupied
        .iter()
        .any(|(other, _)| other.distance(feet) < SPAWN_CLEARANCE)
}

/// Move the newest bot off a crowded seat or one in enemy sight.
fn spread_new_bot(map: &Range, peers: &[Peer], bots: &mut [Computer], tick: u64) {
    let Some((bot, others)) = bots.split_last_mut() else {
        return;
    };
    bot.outfit(map, tick);
    let occupied = alive_feet(peers, others);
    let exposed = occupied.iter().any(|&(feet, team)| {
        (bot.team.is_none() || bot.team != team) && spawn_danger(map, bot.player.feet, &[feet]).1
    });
    if (exposed || crowded(bot.player.feet, &occupied))
        && let Some(feet) = respawn_site(
            map,
            bot.player.feet,
            bot.player.feet,
            &occupied,
            None,
            bot.team,
        )
    {
        bot.place(map, tick, feet);
    }
}

fn alive_feet(peers: &[Peer], bots: &[Computer]) -> Vec<Occupant> {
    peers
        .iter()
        .map(|p| (&p.player, p.team))
        .chain(bots.iter().map(|b| (&b.player, b.team)))
        .filter(|(p, _)| p.health.hp > 0)
        .map(|(p, team)| (p.feet, team))
        .collect()
}

/// Give new bots a side and move bots until the teams differ by at most one.
fn balance_bots(peers: &[Peer], bots: &mut [Computer], map: &Range, tick: u64) {
    loop {
        let members = |bots: &[Computer]| {
            peers
                .iter()
                .filter_map(|p| p.team.map(|t| (t, true)))
                .chain(bots.iter().filter_map(|b| b.team.map(|t| (t, false))))
                .collect::<Vec<_>>()
        };
        let mut total = [0usize; 2];
        for (team, _) in members(bots) {
            total[team.index()] += 1;
        }
        let (big, small) = if total[0] > total[1] {
            (Team::Gold, Team::Blue)
        } else {
            (Team::Blue, Team::Gold)
        };
        let at = if let Some(at) = bots.iter().position(|b| b.team.is_none()) {
            bots[at].team = Some(smaller_team(members(bots).into_iter(), false));
            at
        } else if total[big.index()] > total[small.index()] + 1
            && let Some(at) = bots.iter().rposition(|b| b.team == Some(big))
        {
            bots[at].team = Some(small);
            at
        } else {
            return;
        };
        seat_bot(peers, bots, at, map, tick);
    }
}

/// Stand a bot that just changed sides up again on its new side.
fn seat_bot(peers: &[Peer], bots: &mut [Computer], at: usize, map: &Range, tick: u64) {
    let occupied = alive_feet(peers, bots);
    let bot = &mut bots[at];
    if let Some(feet) = respawn_site(
        map,
        bot.player.feet,
        bot.spawn_feet,
        &occupied,
        None,
        bot.team,
    ) {
        bot.place(map, tick, feet);
    }
    println!("bot {} plays for {:?}", bot.id, bot.team);
}

/// Clear the board and stand everyone up fresh on their own side.
/// The time limits, in minutes, an admin can set on deathmatch (#360).
pub const DEATHMATCH_LIMITS: [u32; 3] = [5, 10, 15];

/// A deathmatch time limit from `/timelimit`: `Some(None)` for none.
fn parse_time_limit(word: &str) -> Option<Option<u32>> {
    match word.trim_end_matches("min").trim_end_matches('m') {
        "off" | "none" | "0" | "infinite" | "inf" => Some(None),
        minutes => minutes
            .parse()
            .ok()
            .filter(|m| DEATHMATCH_LIMITS.contains(m))
            .map(Some),
    }
}

/// The tick a deathmatch started on `tick` ends with `limit` minutes on
/// the clock; `None` runs without end.
fn deathmatch_end(limit: Option<u32>, tick: u64) -> Option<u64> {
    limit.map(|minutes| tick + u64::from(minutes) * 60 * 64)
}

/// A deathmatch as clients see it: live, with respawns, and the seconds
/// left on its clock while a time limit is set (#360).
fn deathmatch_state(until: Option<u64>, tick: u64) -> Match {
    Match {
        phase: Phase::Live,
        mode: GameMode::Deathmatch,
        respawns: true,
        seconds: until.map_or(0, |until| until.saturating_sub(tick).div_ceil(64) as u32),
        ..default()
    }
}

/// What the server says when a deathmatch's time runs out: the player with
/// the most kills wins, fewer deaths breaking a tie.
fn deathmatch_result(scores: &[Score]) -> String {
    let best = scores
        .iter()
        .max_by_key(|row| (row.kills, std::cmp::Reverse(row.deaths)));
    match best {
        Some(row) if row.kills > 0 => {
            let kills = if row.kills == 1 { "kill" } else { "kills" };
            format!(
                "Time! {} wins the deathmatch with {} {kills}.",
                row.name, row.kills
            )
        }
        _ => "Time! The deathmatch ends without a kill.".into(),
    }
}

/// What the server says once a deathmatch with limited respawns is decided:
/// at most one of several players is up or may come back. A player alone
/// plays until they are out. `soldiers` holds ids and who is still in it.
fn last_one_standing(soldiers: &[(u64, bool)], scores: &[Score]) -> Option<String> {
    let mut left = soldiers.iter().filter(|(_, playing)| *playing);
    let winner = left.next();
    let decided = match winner {
        Some(_) => soldiers.len() > 1 && left.next().is_none(),
        None => !soldiers.is_empty(),
    };
    let next = ELIMINATION_RESET_TICKS / 64;
    decided.then(|| {
        match winner.and_then(|(id, _)| scores.iter().find(|row| row.id == *id)) {
            Some(row) => format!(
                "{} is the last one standing and wins the deathmatch. Next match in {next} seconds.",
                row.name
            ),
            None => format!("Nobody has a respawn left. Next match in {next} seconds."),
        }
    })
}

/// Put everyone back at a spawn as a match or round goes live, with the
/// doors shut and no combat left over from before (#347).
fn start_match(
    peers: &mut [Peer],
    bots: &mut [Computer],
    scores: &mut [Score],
    map: &mut Range,
    combat: &mut Combat,
    tick: u64,
) {
    map.reset_doors();
    map.reset_panes();
    map.reset_spinners();
    combat.reset();
    for row in scores.iter_mut() {
        row.kills = 0;
        row.deaths = 0;
    }
    let mut occupied = vec![];
    for p in peers.iter_mut() {
        let feet = respawn_site(map, p.player.feet, p.player.feet, &occupied, None, p.team)
            .unwrap_or(p.spawn_feet);
        occupied.push((feet, p.team));
        p.place(feet);
    }
    for b in bots.iter_mut() {
        let feet = respawn_site(map, b.player.feet, b.player.feet, &occupied, None, b.team)
            .unwrap_or(b.spawn_feet);
        occupied.push((feet, b.team));
        b.place(map, tick, feet);
    }
}

/// Puts `target` in force and seats everyone on the sides it needs. The
/// caller restarts the match or switches the map.
fn set_mode(
    target: GameMode,
    team_limits: TeamLimits,
    game: &mut Option<Game>,
    peers: &mut [Peer],
    bots: &mut [Computer],
    scores: &mut [Score],
) {
    *game = match target {
        GameMode::Deathmatch => None,
        GameMode::Team => Some(Game {
            team_limits,
            ..Game::new(false)
        }),
        GameMode::Elimination => Some(Game::new(true)),
        GameMode::Capture => Some(Game::new_capture()),
        GameMode::SearchAndDestroy => Some(Game::new_snd()),
    };
    if target == GameMode::Deathmatch {
        for p in peers.iter_mut() {
            p.team = None;
            p.allow_respawn = true;
            p.ready = false;
        }
        for b in bots.iter_mut() {
            b.team = None;
        }
    } else {
        // Preserve existing teams where set, and balance unassigned
        // humans and bots across both sides.
        let mut counts = [0usize; 2];
        for t in peers
            .iter()
            .filter_map(|p| p.team)
            .chain(bots.iter().filter_map(|b| b.team))
        {
            counts[t.index()] += 1;
        }
        for p in peers.iter_mut() {
            p.allow_respawn = true;
            p.ready = false;
            if p.team.is_none() {
                let pick = if counts[0] <= counts[1] {
                    Team::Gold
                } else {
                    Team::Blue
                };
                counts[pick.index()] += 1;
                p.team = Some(pick);
            }
        }
        for b in bots.iter_mut() {
            if b.team.is_none() {
                let pick = if counts[0] <= counts[1] {
                    Team::Gold
                } else {
                    Team::Blue
                };
                counts[pick.index()] += 1;
                b.team = Some(pick);
            }
        }
    }
    for row in scores.iter_mut() {
        row.assists = 0;
        row.team = peers
            .iter()
            .find(|p| p.id == row.id)
            .and_then(|p| p.team)
            .or_else(|| bots.iter().find(|b| b.id == row.id).and_then(|b| b.team));
    }
}

pub fn parse_level(name: &str) -> Option<Level> {
    match name.trim().to_ascii_lowercase().as_str() {
        "range" => Some(Level::Range),
        "embassy" => Some(Level::Embassy),
        "castle" => Some(Level::Castle),
        _ => None,
    }
}

/// A validated map switch: slug, level, package hash, package bytes and the
/// optional visual scene.
type MapSwitch = (
    String,
    Level,
    [u8; 32],
    std::sync::Arc<[u8]>,
    Option<Vec<u8>>,
);

/// Validates an admin `/map <slug>` request against bundled and uploaded PVC maps (#92, #129).
/// Hot-reloads any newly staged PVC package from `FC_PACKAGES` and keeps the current map
/// active on any validation or permission failure.
fn validate_map_switch(
    current_slug: &str,
    text: &str,
    admin: bool,
    available: &[String],
) -> Result<MapSwitch, String> {
    if !admin {
        return Err("Only server admins can switch maps.".into());
    }
    let mut words = text.split_whitespace().skip(1);
    let raw_slug = match (words.next(), words.next()) {
        (Some(s), None) => s.trim().to_ascii_lowercase(),
        _ => {
            let list = available.join(", ");
            return Err(format!("Usage: /map <name> (available: {list})"));
        }
    };
    if !maps::valid_slug(&raw_slug) {
        let list = available.join(", ");
        return Err(format!("Unknown map '{raw_slug}'. Available: {list}"));
    }
    if raw_slug == current_slug {
        return Err(format!("Already playing {raw_slug}."));
    }
    load_map_switch(raw_slug)
}

/// Load a map the server is about to switch to, for `/map` or the rotation.
fn load_map_switch(slug: String) -> Result<MapSwitch, String> {
    let (target, rev, bytes, scene) = maps::load_slug(&slug, crate::map_art::read_scene)
        .map_err(|e| format!("Cannot switch to '{slug}': {e}"))?;
    if bytes.len() > map_join::MAX_BYTES {
        return Err(format!(
            "Cannot switch to '{slug}': layout exceeds transfer limit."
        ));
    }
    Ok((slug, target, rev, bytes, scene))
}

/// A reload keeps the current game mode and uses the same validated package
/// loader and client handover as switching maps. Never race an in-flight save.
fn reload_map(
    current: &str,
    admin: bool,
    saving: bool,
    pending: &mut Option<MapSwitch>,
) -> Result<String, String> {
    if !admin {
        return Err("Only server admins can reload maps.".into());
    }
    if saving || pending.is_some() {
        return Err("Another map change or save is in progress.".into());
    }
    *pending = Some(load_map_switch(current.to_owned())?);
    Ok(format!("reloaded {current}"))
}

/// The map after `current` in the server's rotation (#335). A map outside
/// the rotation moves to its first entry; one map alone never rotates.
fn next_in_rotation<'a>(rotation: &'a [String], current: &str) -> Option<&'a str> {
    let next = match rotation.iter().position(|slug| slug == current) {
        Some(i) => &rotation[(i + 1) % rotation.len()],
        None => rotation.first()?,
    };
    (next != current).then_some(next.as_str())
}

/// Parse `FC_MAP_ROTATION`: comma-separated map slugs the server cycles
/// through as matches finish (#335).
pub fn map_rotation(value: &str) -> Result<Vec<String>, String> {
    let rotation: Vec<String> = value
        .split(',')
        .map(|slug| slug.trim().to_ascii_lowercase())
        .filter(|slug| !slug.is_empty())
        .collect();
    let known = maps::discover_maps();
    match rotation.iter().find(|slug| !known.contains(slug)) {
        Some(slug) => Err(format!(
            "FC_MAP_ROTATION names an unknown map '{slug}'. Available: {}",
            known.join(", ")
        )),
        None => Ok(rotation),
    }
}

/// Format headless game-server runtime metrics in Prometheus exposition format (#127).
pub(crate) fn format_server_metrics(
    players: usize,
    bots: usize,
    udp_peers: usize,
    ticks_total: u64,
    late_ticks_total: u64,
    max_late_us: u64,
) -> String {
    format!(
        "# HELP firstcontact_server_players Connected human players\n\
         # TYPE firstcontact_server_players gauge\n\
         firstcontact_server_players {players}\n\
         # HELP firstcontact_server_bots Active bot players\n\
         # TYPE firstcontact_server_bots gauge\n\
         firstcontact_server_bots {bots}\n\
         # HELP firstcontact_server_udp_peers Connected players actively using UDP transport\n\
         # TYPE firstcontact_server_udp_peers gauge\n\
         firstcontact_server_udp_peers {udp_peers}\n\
         # HELP firstcontact_server_ticks_total Total 64 Hz simulation ticks executed\n\
         # TYPE firstcontact_server_ticks_total counter\n\
         firstcontact_server_ticks_total {ticks_total}\n\
         # HELP firstcontact_server_late_ticks_total Simulation ticks that started past their scheduled deadline\n\
         # TYPE firstcontact_server_late_ticks_total counter\n\
         firstcontact_server_late_ticks_total {late_ticks_total}\n\
         # HELP firstcontact_server_max_late_us Peak tick start delay (microseconds) in the last 5s window\n\
         # TYPE firstcontact_server_max_late_us gauge\n\
         firstcontact_server_max_late_us {max_late_us}\n"
    )
}

pub fn serve(listener: TcpListener, level: Level, skills: &[u8], mode: GameMode) -> io::Result<()> {
    serve_with_art(
        listener,
        level,
        skills,
        mode,
        crate::map_art::preload(std::path::Path::new("assets")),
        &[],
    )
}
/// Serve a game. `rotation` lists the maps the server moves through as
/// matches finish; empty keeps the map until an admin switches it (#335).
pub fn serve_with_art(
    listener: TcpListener,
    level: Level,
    skills: &[u8],
    mode: GameMode,
    art: Vec<Option<Vec<u8>>>,
    rotation: &[String],
) -> io::Result<()> {
    serve_hosted(listener, level, skills, mode, art, rotation, None)
}
/// [`serve_with_art`], for a game a player hosts when `hosting` is set.
fn serve_hosted(
    listener: TcpListener,
    mut level: Level,
    skills: &[u8],
    mode: GameMode,
    mut art: Vec<Option<Vec<u8>>>,
    rotation: &[String],
    hosting: Option<&hosting::Hosting>,
) -> io::Result<()> {
    let rules = hosting.map(|h| &h.rules);
    // Players and bots together never take more seats than this.
    let seats = hosting.map_or(MAX_PLAYERS, |h| h.max_players.into());
    // The admin's time of day and weather; each map starts at its own (#491).
    let mut environment = rules.map_or_else(default, |r| crate::weather::Environment {
        sun: r.sun,
        ..r.environment
    });
    let mut enemy_map = rules.map_or_else(default, |r| r.enemy_map);
    // Values an admin is trying out; they outlast a map switch.
    let mut tuning = Tuning::default();
    let mut iff = match std::env::var("FC_IFF") {
        Ok(value) => Iff::parse(&value).ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "FC_IFF must be names, line of sight (los), reticle or off",
            )
        })?,
        Err(_) => Iff::default(),
    };
    if let Some(rules) = rules {
        iff = rules.iff;
    }
    let mut freeze = match std::env::var("FC_FREEZE") {
        Ok(value) => value
            .parse()
            .ok()
            .filter(|&s| s <= MAX_FREEZE_SECONDS)
            .ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!("FC_FREEZE must be 0 to {MAX_FREEZE_SECONDS} seconds"),
                )
            })?,
        Err(_) => FREEZE_SECONDS,
    };
    if let Some(rules) = rules {
        freeze = rules.freeze;
    }
    let mut revision = level.revision().map_err(|e| {
        io::Error::other(format!(
            "cannot load map {level:?} revision: {e}. Deploy assets/maps/{}.map.json alongside the server binary.",
            map_file_name(level)
        ))
    })?;
    println!("map {level:?} revision {}", short_revision(&revision));
    let mut bots: Vec<_> = skills
        .iter()
        .take(MAX_BOTS)
        .enumerate()
        .map(|(i, &s)| Computer::new(level, i, s, 0))
        .collect();
    // The lobby heartbeat in the same pod adds this to its connection count.
    let bot_file = std::env::var_os("FC_BOT_COUNT_FILE");
    let metrics_file = std::env::var_os("FC_METRICS_FILE");
    let mut late_ticks_total = 0u64;
    let mut window_max_late_us = 0u64;
    let publish_bots = |count: usize| {
        if let Some(path) = &bot_file
            && let Err(e) = std::fs::write(path, count.to_string())
        {
            println!("cannot publish bot count: {e}");
        }
    };
    publish_bots(bots.len());
    // The heartbeat reports this as the server's capacity.
    if let Some(path) = std::env::var_os("FC_CAPACITY_FILE")
        && let Err(e) = std::fs::write(path, seats.to_string())
    {
        println!("cannot publish capacity: {e}");
    }
    // The heartbeat reports the active map and the server's verdict on staged uploads (#181).
    let map_slot = std::sync::Arc::new(std::sync::atomic::AtomicU8::new(map_state::encode(level)));
    let map_updates = map_state::spawn(map_slot.clone())?;
    let mut available = Vec::new();
    listener.set_nonblocking(true)?;
    let udp = transport::bind(listener.local_addr()?).ok();
    println!("UDP enabled: {}", udp.is_some());
    let mut map = level.build();
    let mut visibility = crate::bot::Visibility::new(&map, environment);
    // Bots' walkable navigation of the map (#177), learned as they route.
    let mut nav = crate::nav::Nav::default();
    for seated in 1..=bots.len() {
        spread_new_bot(&map, &[], &mut bots[..seated], 0);
    }
    let catch_up = std::env::var_os("FC_DISABLE_CATCH_UP").is_none();
    let mut tickets = identity::Tickets::from_env();
    // Without lobby tickets this is a local or development server, so whoever
    // runs it on this machine controls it.
    let local_admins = hosting.is_some() || !tickets.configured();
    let mut password = match hosting {
        Some(_) => AdminPassword::unknown()?,
        None => AdminPassword::from_env(),
    };
    let mut door = hosting.and_then(|h| hosting::Door::new(&h.access));
    let mut beacon = match hosting {
        Some(h) => match hosting::Beacon::open(h, listener.local_addr()?.port()) {
            Ok(beacon) => Some(beacon),
            Err(e) => {
                println!("players cannot find this game on the network: {e}");
                None
            }
        },
        None => None,
    };
    if password.is_default() {
        println!(
            "admin password is the default; change it from the F5 menu or set FC_ADMIN_PASSWORD"
        );
    }
    let mut peers = Vec::<Peer>::new();
    let mut scores = Vec::new();
    let mut previous_supplies = Vec::new();
    let mut team_limits = rules.map_or_else(TeamLimits::default, |r| TeamLimits {
        minutes: r.team_minutes,
        kills: r.team_kills as i32,
    });
    let mut game = match mode {
        GameMode::Deathmatch => None,
        GameMode::Team => Some(Game {
            team_limits,
            ..Game::new(false)
        }),
        GameMode::Elimination => Some(Game::new(true)),
        GameMode::Capture => Some(Game::new_capture()),
        GameMode::SearchAndDestroy => Some(Game::new_snd()),
    };
    let mut announced = None;
    // The match headline last printed; `announced` resets for each newcomer.
    let mut logged: Option<game_log::Headline> = None;
    let mut rescore = false;
    // Health taken this tick, for the scoreboard's damage and accuracy (#284).
    let mut dealt: Vec<Dealt> = vec![];
    // The board changed only in those stats; sent at most a few times a second.
    let mut restat = false;
    let mut current_slug = maps::active_slug(level);
    let mut bytes = maps::bytes(level)?;
    let mut saving: Option<(u64, std::thread::JoinHandle<String>)> = None;
    let mut live = editing::Live::default();
    if bytes.len() > map_join::MAX_BYTES {
        return Err(io::Error::other("multiplayer map exceeds 2 MiB"));
    }
    let mut joining = Vec::<map_join::Joining>::new();
    // Finish delivering refusals before closing the socket.
    let mut closing = Vec::<(Wire, Instant)>::new();
    // Chunk digests of the scene, so a join only plans which chunks to send (#184).
    let index_scene = |data: Vec<u8>| {
        let index = scene_delta::Index::new(&data);
        (data, index)
    };
    let mut active_scene = art
        .get_mut(crate::map_art::SCENE_ID)
        .and_then(Option::take)
        .map(index_scene);
    // A map switch from `/map` or the rotation, applied once this tick's
    // commands are done (#335).
    let mut switch_to: Option<MapSwitch> = None;
    // The deathmatch time limit in minutes, and when the running one ends (#360).
    let mut time_limit: Option<u32> = rules.and_then(|r| r.time_limit);
    let mut deathmatch_until = deathmatch_end(time_limit, 0);
    // The deathmatch was won by the last one up, and restarts shortly.
    let mut last_standing = false;
    let mut respawns = rules.map_or_else(default, |r| r.respawns);
    let mut waiting = None;
    let mut trace = net_trace::Server::open(level);
    let mut next = Instant::now();
    // Work time per tick for the metrics file (#159).
    let mut tick_times = server_metrics::TickTimes::default();
    let mut tick_started: Option<Instant> = None;
    let (mut tick, mut id, mut shot_id) = (0u64, 0u64, 0u64);
    let mut blast_id = 0u64;
    let mut combat = Combat::new(rewind::History::from_env());
    println!("{level:?} server listening on {}", listener.local_addr()?);
    loop {
        if let Some(started) = tick_started {
            tick_times.record(started.elapsed());
        }
        std::thread::sleep(next.saturating_duration_since(Instant::now()));
        let due = next;
        let now = Instant::now();
        tick_started = Some(now);
        let late_us = now.saturating_duration_since(due).as_micros() as u64;
        if late_us > 1000 {
            late_ticks_total += 1;
        }
        window_max_late_us = window_max_late_us.max(late_us);
        next += TICK;
        let missed = if next + TICK * 4 < now {
            // Keep the fractional tick so repeated pauses don't accumulate drift.
            let late = (now - due).as_nanos();
            next = now + TICK - Duration::from_nanos((late % TICK.as_nanos()) as u64);
            (late / TICK.as_nanos()).min(u128::from(MAX_RECOVERY)) as u8
        } else {
            0
        };
        tick_times.skipped(missed);
        tick += 1;
        if tick.is_multiple_of(320)
            && let Some(path) = &metrics_file
        {
            let udp_peers = peers.iter().filter(|p| p.route.is_udp()).count();
            let text = format_server_metrics(
                peers.len(),
                bots.len(),
                udp_peers,
                tick,
                late_ticks_total,
                window_max_late_us,
            ) + &tick_times.render();
            window_max_late_us = 0;
            let _ = std::fs::write(path, text);
        }
        if let Some(t) = &mut trace {
            t.begin(now, due, missed > 0, tick, &mut peers);
        }
        map.move_plate(tick as f32 * DT);
        let mut events = vec![];
        // A jump may finish in any of the peer's queued inputs this tick.
        let mut airborne = Vec::new();
        if !bots.is_empty() {
            airborne.extend(peers.iter().filter(|p| p.player.jumped).map(|p| p.id));
            airborne.extend(bots.iter().filter(|b| b.player.jumped).map(|b| b.id));
        }
        // Deaths a player chose: a team switch or `/kill`.
        let mut chosen = vec![];
        if let Some(socket) = &udp {
            let mut buf = [0; 1201];
            for _ in 0..64 {
                let Ok((n, addr)) = socket.recv_from(&mut buf) else {
                    break;
                };
                server_metrics::received(true, n);
                if n > 1200 {
                    continue;
                }
                let Ok(batch) = transport::decode::<transport::Batch>(&buf[..n]) else {
                    continue;
                };
                if let Some(peer) = peers.iter_mut().find(|p| p.route.key == batch.key)
                    && peer
                        .wire
                        .socket
                        .peer_addr()
                        .is_ok_and(|a| a.ip() == addr.ip())
                    && peer.route.accept(socket, addr, &batch)
                {
                    if let Some(stats) = &mut peer.stats {
                        stats.udp_batches += 1;
                    }
                    peer.route.acknowledge(batch.seen);
                    let _ = peer.enqueue(batch.inputs);
                }
            }
        }
        let mut occupied: Vec<_> = peers
            .iter()
            .filter(|p| p.player.health.hp > 0)
            .map(|p| (p.player.feet, p.team))
            .chain(
                bots.iter()
                    .filter(|b| b.player.health.hp > 0)
                    .map(|b| (b.player.feet, b.team)),
            )
            .collect();
        let live_eyes: Vec<_> = peers
            .iter()
            .map(|p| (p.id, &p.player))
            .chain(bots.iter().map(|b| (b.id, &b.player)))
            .filter(|(_, p)| p.health.hp > 0)
            .map(|(id, p)| (id, p.eye()))
            .collect();
        // Follow a moving killer while the victim waits. Retain the last
        // known location if the killer leaves or is down.
        for killer in peers
            .iter_mut()
            .map(|p| &mut p.killer)
            .chain(bots.iter_mut().map(|b| &mut b.killer))
            .flatten()
        {
            if let Some((_, eye)) = live_eyes.iter().find(|(id, _)| *id == killer.0) {
                killer.1 = *eye;
            }
        }
        // Outside a live round everyone comes back.
        let limit = match &game {
            Some(g) if g.phase != Phase::Live => Respawns::Unlimited,
            Some(g) => respawns.in_mode(g.mode()),
            None => respawns.in_mode(GameMode::Deathmatch),
        };
        let frozen = game.as_ref().is_some_and(|g| g.frozen(tick));
        peers.retain_mut(|peer| {
            peer.frozen = frozen;
            // Checked per player: teammates may share the last respawn.
            peer.allow_respawn = combat.respawns.left(limit, peer.id, peer.team) != Some(0);
            let down = peer.player.health.hp == 0;
            match peer.step(&map, &mut tickets, &mut occupied, missed) {
                Ok(shot) => {
                    if down && peer.player.health.hp > 0 {
                        combat.respawns.spend(peer.id, peer.team);
                    }
                    if let Some(shot) = shot {
                        shot_id += 1;
                        events.push(Event {
                            victim: None,
                            tick,
                            id: shot_id,
                            shooter: peer.id,
                            seq: peer.ack,
                            shot,
                            landed: false,
                            rifle: peer.player.arm(),
                            rewind: combat.history.clock(tick, peer.shown),
                        });
                    }
                    true
                }
                Err(e) => {
                    println!("leave {} {e}", peer.id);
                    false
                }
            }
        });
        let mut door_users: Vec<usize> = vec![];
        for p in &mut peers {
            if std::mem::take(&mut p.use_door)
                && let Some(door) = map.door_for(&p.player)
            {
                door_users.push(door);
            }
        }
        if game.is_some() {
            balance_bots(&peers, &mut bots, &map, tick);
        }
        for p in peers
            .iter_mut()
            .filter(|p| (p.admin, p.password_verified) != p.told_admin)
        {
            p.told_admin = (p.admin, p.password_verified);
            let _ = p.wire.send(&transport::Reply::Admin {
                granted: p.admin,
                password_verified: p.password_verified,
            });
        }
        for p in peers
            .iter_mut()
            .filter(|p| p.told_environment != Some(environment))
        {
            if p.wire
                .send(&transport::Reply::Environment(environment, environment.sun))
                .is_ok()
            {
                p.told_environment = Some(environment);
            }
        }
        for p in peers.iter_mut().filter(|p| p.told_iff != Some(iff)) {
            if p.wire.send(&transport::Reply::Iff(iff)).is_ok() {
                p.told_iff = Some(iff);
            }
        }
        for p in peers
            .iter_mut()
            .filter(|p| p.told_enemy_map != Some(enemy_map))
        {
            if p.wire.send(&transport::Reply::EnemyMap(enemy_map)).is_ok() {
                p.told_enemy_map = Some(enemy_map);
            }
        }
        for p in &mut peers {
            let left = combat.respawns.left(limit, p.id, p.team);
            let due = Some((respawns, left));
            if p.told_respawns != due
                && p.wire
                    .send(&transport::Reply::Respawns(respawns, left))
                    .is_ok()
            {
                p.told_respawns = due;
            }
        }
        for b in &mut bots {
            b.player.tuning = tuning;
        }
        for p in &mut peers {
            p.player.tuning = tuning;
            let due = (tuning, p.player.endless);
            if p.told_tuning != Some(due)
                && p.wire.send(&transport::Reply::Tuning(due.0, due.1)).is_ok()
            {
                p.told_tuning = Some(due);
            }
        }
        // Glass breaks seldom and must not be missed, so the reliable
        // stream carries it rather than every snapshot (#366). A joining
        // client is told at once.
        let panes = map.pane_states();
        for p in peers.iter_mut() {
            if p.told_panes.as_ref() != Some(&panes)
                && p.wire.send(&transport::Reply::Panes(panes.clone())).is_ok()
            {
                p.told_panes = Some(panes.clone());
            }
        }
        // Spinners turn alike everywhere once told how they stand, so the
        // server speaks only when a shot, a body or a round changes them.
        if !map.spinners().is_empty() {
            let spins = map.spin_states();
            let told = Some((spins.epoch, spins.states.len()));
            for p in peers.iter_mut().filter(|p| p.told_spins != told) {
                if p.wire.send(&transport::Reply::Spins(spins.clone())).is_ok() {
                    p.told_spins = told;
                }
            }
        }
        while let Ok(maps) = map_updates.try_recv() {
            available = maps;
            for peer in &mut peers {
                peer.owe_maps = true;
            }
        }
        if peers.iter().any(|p| p.owe_maps) {
            let list = transport::Reply::Maps(available.clone(), current_slug.clone());
            for p in peers.iter_mut().filter(|p| p.owe_maps) {
                p.owe_maps = p.wire.send(&list).is_err();
            }
        }
        live.retain(|id| peers.iter().any(|p| p.id == id && p.admin));
        for peer in &mut peers {
            let enabled = peer.admin && live.editing(peer.id);
            if enabled != peer.editing
                && peer.wire.send(&transport::Reply::Editing(enabled)).is_ok()
            {
                peer.editing = enabled;
            }
            if !enabled {
                peer.edit = None;
            }
        }
        // Apply every editor's request in arrival order of the peer list. A
        // later one in the same tick is checked against the earlier result.
        let proposing: Vec<u64> = peers
            .iter()
            .filter(|p| p.edit.is_some() && p.admin && live.editing(p.id))
            .map(|p| p.id)
            .collect();
        for id in proposing {
            let Some(request) = peers
                .iter_mut()
                .find(|p| p.id == id)
                .and_then(|p| p.edit.take())
            else {
                continue;
            };
            let player = &peers.iter().find(|p| p.id == id).unwrap().player;
            let occupants = peers
                .iter()
                .map(|p| p.player.feet)
                .chain(bots.iter().map(|b| b.player.feet));
            let result = if !joining.is_empty() {
                Err("A player is downloading the map. Retry after they join.".to_owned())
            } else {
                live.apply(
                    id,
                    request,
                    &mut map,
                    &mut revision,
                    &mut bytes,
                    player,
                    occupants,
                )
            };
            match result {
                Ok((change, step)) => {
                    nav = crate::nav::Nav::default();
                    let update = transport::Reply::Edited(revision, change, id, step);
                    peers.retain_mut(|peer| peer.wire.send_live_edit(&update).is_ok());
                }
                Err(reason) => {
                    if let Some(peer) = peers.iter_mut().find(|p| p.id == id) {
                        let _ = peer.wire.send(&transport::Reply::EditDenied(reason));
                    }
                }
            }
        }
        if saving.as_ref().is_some_and(|(_, job)| job.is_finished()) {
            let (id, job) = saving.take().unwrap();
            let message = job.join().unwrap_or_else(|_| "Server save failed".into());
            if let Some(peer) = peers.iter_mut().find(|p| p.id == id) {
                let _ = peer.wire.send(&transport::Reply::Notice(message));
            }
        }
        let orders: Vec<_> = peers
            .iter_mut()
            .flat_map(|p| {
                let sender = p.id;
                p.commands.drain(..).map(move |text| (sender, text))
            })
            .collect();
        for (sender, text) in orders {
            // An earlier command in the same tick may have logged out or kicked this player.
            let Some(peer) = peers.iter().find(|p| p.id == sender) else {
                continue;
            };
            let admin = peer.admin;
            let name = peer
                .name
                .clone()
                .unwrap_or_else(|| format!("Guest P{sender}"));
            let mut follow_up = None;
            let first = text.split_whitespace().next();
            // Never log or echo a password.
            let logged = if matches!(first, Some("/login" | "/password")) {
                format!("{} ***", first.unwrap_or(""))
            } else {
                text.clone()
            };
            // Planting or defusing is an attack: it ends spawn protection.
            if matches!(first, Some("/plant" | "/defuse"))
                && let Some(p) = peers.iter_mut().find(|p| p.id == sender)
            {
                p.player.health.shield = 0;
            }
            if let Some(expected) = text.strip_prefix("/edit save ") {
                let error = if !admin || !live.editing(sender) {
                    "Server save requires active admin editing"
                } else if switch_to.is_some() {
                    "Map change already pending"
                } else if saving.is_some() {
                    "Server save already running"
                } else if expected != short_revision(&revision) {
                    "Server save rejected. Map changed."
                } else {
                    let layout = bytes.clone();
                    let slug = current_slug.clone();
                    saving = Some((
                        sender,
                        std::thread::spawn(move || match maps::save_edits(level, &slug, &layout) {
                            Ok(()) => format!("Server saved {slug} {}", short_revision(&revision)),
                            Err(e) => format!("Server save failed: {e}"),
                        }),
                    ));
                    continue;
                };
                if let Some(peer) = peers.iter_mut().find(|p| p.id == sender) {
                    let _ = peer.wire.send(&transport::Reply::Notice(error.into()));
                }
                continue;
            }
            let result = if let Some(expected) = text.strip_prefix("/edit restart ") {
                if !admin || !live.editing(sender) {
                    Err("Map restart requires active admin editing".into())
                } else if expected != short_revision(&revision) {
                    Err("Map changed. Inspect again before restarting.".into())
                } else {
                    reload_map(&current_slug, admin, saving.is_some(), &mut switch_to)
                }
            } else if first == Some("/edit") {
                live.toggle(admin, sender, text.trim())
            } else if first == Some("/login") {
                let guess = text.split_whitespace().nth(1).unwrap_or("");
                match peers.iter_mut().find(|p| p.id == sender) {
                    Some(p) if p.password_verified => Err("You are already an admin.".into()),
                    Some(p) if p.failed_logins >= MAX_LOGINS => {
                        Err("Too many wrong passwords. Reconnect to try again.".into())
                    }
                    Some(p) if password.matches(guess) => {
                        p.password_verified = true;
                        if p.admin {
                            let _ = p.wire.send(&transport::Reply::Notice(
                                "Shot inspection unlocked. Press I to toggle.".into(),
                            ));
                            continue;
                        }
                        p.admin = true;
                        Ok("is now a server admin".into())
                    }
                    Some(p) => {
                        p.failed_logins += 1;
                        Err("Wrong admin password.".into())
                    }
                    None => Err("Player not found.".into()),
                }
            } else if first == Some("/logout") {
                match peers.iter_mut().find(|p| p.id == sender) {
                    Some(p) if p.admin => {
                        p.admin = false;
                        p.password_verified = false;
                        p.player.endless = false;
                        Ok("is no longer a server admin".into())
                    }
                    _ => Err("You are not an admin.".into()),
                }
            } else if first == Some("/password") {
                match text.split_whitespace().nth(1) {
                    _ if !admin => Err("Only server admins can change the admin password.".into()),
                    Some(new) if text.split_whitespace().count() == 2 && new.len() >= 4 => {
                        match password.set(new) {
                            Ok(()) => {
                                if let Some(p) = peers.iter_mut().find(|p| p.id == sender) {
                                    let note = "Admin password changed.".to_owned();
                                    let _ = p.wire.send(&transport::Reply::Notice(note));
                                }
                                println!("command {sender} {name} {logged:?}: Ok");
                                continue;
                            }
                            Err(e) => Err(format!("Could not save the admin password: {e}")),
                        }
                    }
                    _ => Err("Usage: /password <new password, 4+ characters, no spaces>".into()),
                }
            } else if first == Some("/freeze") {
                let mut args = text.split_whitespace().skip(1);
                let seconds = |word: &str| match word {
                    "off" => Some(0),
                    _ => word.trim_end_matches('s').parse().ok(),
                };
                match (args.next().and_then(seconds), args.next()) {
                    _ if !admin => Err("Only server admins can change freeze time.".into()),
                    (Some(s), None) if s <= MAX_FREEZE_SECONDS => {
                        freeze = s;
                        Ok(format!(
                            "set freeze time to {s} seconds from the next round"
                        ))
                    }
                    _ => Err(format!(
                        "Usage: /freeze <0 to {MAX_FREEZE_SECONDS} seconds>"
                    )),
                }
            } else if first == Some("/respawns") {
                let mode = game.as_ref().map_or(GameMode::Deathmatch, Game::mode);
                match Respawns::parse(text.split_whitespace().skip(1)) {
                    _ if !admin => Err("Only server admins can change respawns.".into()),
                    None => Err(respawns::USAGE.into()),
                    Some(Respawns::Team(_)) if mode == GameMode::Deathmatch => {
                        Err("Deathmatch has no teams. Use /respawns individual.".into())
                    }
                    Some(rule) if !rule.fits(mode) => Err(format!(
                        "{} ends a round when a team is down. Limit the respawns instead.",
                        mode.label()
                    )),
                    Some(rule) => {
                        // Another kind of limit starts counting from now; a
                        // new number keeps what is used.
                        if !rule.same_kind(respawns.in_mode(mode)) {
                            combat.respawns = default();
                        }
                        respawns = rule;
                        Ok(format!("set respawns to {}", rule.describe()))
                    }
                }
            } else if first == Some("/timelimit") {
                let mut args = text.split_whitespace().skip(1);
                match (args.next().and_then(parse_time_limit), args.next()) {
                    _ if !admin => Err("Only server admins can change the time limit.".into()),
                    (Some(limit), None) => {
                        time_limit = limit;
                        if game.is_none() && !last_standing {
                            // The new clock starts now.
                            deathmatch_until = deathmatch_end(limit, tick);
                        }
                        Ok(match limit {
                            Some(minutes) => {
                                format!("set the deathmatch time limit to {minutes} minutes")
                            }
                            None => "removed the deathmatch time limit".into(),
                        })
                    }
                    _ => Err("Usage: /timelimit 5 | 10 | 15 | off".into()),
                }
            } else if let Some(command @ ("/teamtime" | "/teamkills")) = first {
                let mut args = text.split_whitespace().skip(1);
                let value = args.next().and_then(|word| word.parse::<u32>().ok());
                match (game.as_mut(), admin, command, value, args.next()) {
                    (_, false, _, _, _) => Err("Only server admins can change team limits.".into()),
                    (None, _, _, _, _) => Err("Team limits require team deathmatch.".into()),
                    (Some(g), _, _, _, _) if g.round_based() => {
                        Err("Team limits require team deathmatch.".into())
                    }
                    (Some(g), _, "/teamtime", Some(minutes @ (5 | 10 | 15)), None) => {
                        team_limits.minutes = minutes;
                        g.team_limits = team_limits;
                        if g.phase == Phase::Live {
                            g.until = g.freeze_until + g.round_ticks();
                        }
                        Ok(format!(
                            "set the team deathmatch clock to {minutes} minutes"
                        ))
                    }
                    (Some(g), _, "/teamkills", Some(kills @ 1..=TEAM_KILLS_MAX), None) => {
                        team_limits.kills = kills as i32;
                        g.team_limits = team_limits;
                        Ok(format!(
                            "set the team deathmatch winning score to {kills} kills"
                        ))
                    }
                    _ if command == "/teamtime" => Err("Usage: /teamtime 5 | 10 | 15".into()),
                    _ => Err(format!("Usage: /teamkills <1-{TEAM_KILLS_MAX}>")),
                }
            } else if let Some(command @ ("/time" | "/weather" | "/sun")) = first {
                use crate::weather::{TimeOfDay, Weather, parse_sun, sun_name};
                let word = text
                    .split_whitespace()
                    .skip(1)
                    .collect::<Vec<_>>()
                    .join(" ");
                let times = TimeOfDay::ALL.map(|t| t.label().to_ascii_lowercase());
                let skies = Weather::ALL.map(|w| w.slug());
                match command {
                    _ if !admin => {
                        Err("Only server admins can change the time and weather.".into())
                    }
                    "/time" => match TimeOfDay::parse(&word) {
                        Some(time) => {
                            environment.time = time;
                            visibility = crate::bot::Visibility::new(&map, environment);
                            Ok(format!("set the time of day to {}", time.name()))
                        }
                        None => Err(format!("Usage: /time {} | hh:mm", times.join(" | "))),
                    },
                    "/sun" => match parse_sun(&word) {
                        Some(sun) => {
                            environment.sun = sun;
                            Ok(match sun {
                                Some(_) => format!("set the sun to {} degrees", sun_name(sun)),
                                None => "set the sun to follow the time of day".into(),
                            })
                        }
                        None => Err("Usage: /sun 1-360 | auto".into()),
                    },
                    _ => match Weather::parse(&word) {
                        Some(weather) => {
                            environment.weather = weather;
                            visibility = crate::bot::Visibility::new(&map, environment);
                            Ok(format!("set the weather to {}", weather.label()))
                        }
                        None => Err(format!("Usage: /weather {}", skies.join(" | "))),
                    },
                }
            } else if first == Some("/iff") {
                let name = text
                    .split_whitespace()
                    .skip(1)
                    .collect::<Vec<_>>()
                    .join(" ");
                match Iff::parse(&name) {
                    _ if !admin => Err("Only server admins can change IFF.".into()),
                    Some(mode) => {
                        iff = mode;
                        Ok(format!("set IFF to {}", mode.label()))
                    }
                    _ => Err("Usage: /iff names | line of sight | reticle | off".into()),
                }
            } else if first == Some("/minimap") {
                let name = text
                    .split_whitespace()
                    .skip(1)
                    .collect::<Vec<_>>()
                    .join(" ");
                match radar::EnemyMap::parse(&name) {
                    _ if !admin => Err("Only server admins can change the minimap.".into()),
                    Some(mode) => {
                        enemy_map = mode;
                        Ok(format!("set enemies on the minimap to {}", mode.label()))
                    }
                    _ => Err(
                        "Usage: /minimap all | off | any of los, noise and sensor, as los+noise"
                            .into(),
                    ),
                }
            } else if first == Some("/tune") {
                let wanted = text.trim().trim_start_matches("/tune");
                if !admin {
                    Err("Only server admins can tune the game.".into())
                } else {
                    tuning.order(wanted).map(|new| {
                        let changed: Vec<_> = new
                            .changes(tuning)
                            .map(|k| format!("{} to {}", k.label(), new.text(k)))
                            .collect();
                        tuning = new;
                        if new == Tuning::default() {
                            "reset the tuning".into()
                        } else if changed.is_empty() {
                            "left the tuning as it was".into()
                        } else {
                            format!("set {}", changed.join(", "))
                        }
                    })
                }
            } else if first == Some("/ammo") {
                let endless = match text.split_whitespace().nth(1) {
                    Some("on") => Some(true),
                    Some("off") => Some(false),
                    _ => None,
                };
                match (endless, peers.iter_mut().find(|p| p.id == sender)) {
                    _ if !admin => Err("Only server admins can have infinite ammo.".into()),
                    (Some(on), Some(p)) => {
                        p.player.endless = on;
                        Ok(format!(
                            "turned infinite ammo {} for themselves",
                            if on { "on" } else { "off" }
                        ))
                    }
                    _ => Err("Usage: /ammo on | off".into()),
                }
            } else if first == Some("/heal") {
                match peers.iter_mut().find(|p| p.id == sender) {
                    _ if !admin => Err("Only server admins can heal themselves.".into()),
                    Some(p) => {
                        if p.player.health.restore() {
                            Ok("restored their own health".into())
                        } else {
                            Err("You can heal once you respawn.".into())
                        }
                    }
                    None => Err("Player not found.".into()),
                }
            } else if first == Some("/kick") {
                let target = text
                    .split_whitespace()
                    .skip(1)
                    .collect::<Vec<_>>()
                    .join(" ");
                let found = peers.iter().position(|p| {
                    p.id.to_string() == target
                        || p.name
                            .as_deref()
                            .is_some_and(|n| n.eq_ignore_ascii_case(&target))
                });
                match found {
                    _ if !admin => Err("Only server admins can kick players.".into()),
                    _ if target.is_empty() => Err("Usage: /kick <player id or name>".into()),
                    None => Err(format!(
                        "No player {target}. /status lists ids; /bot remove takes bots."
                    )),
                    Some(i) if peers[i].id == sender => Err("You cannot kick yourself.".into()),
                    Some(i) => {
                        let mut gone = peers.remove(i);
                        let note = format!("You were kicked from the server by {name}.");
                        let _ = gone.wire.send(&transport::Reply::Notice(note));
                        let _ = gone.wire.flush();
                        Ok(format!(
                            "kicked {}",
                            gone.name.unwrap_or_else(|| format!("Guest P{}", gone.id))
                        ))
                    }
                }
            } else if first == Some("/kill") {
                match peers.iter_mut().find(|p| p.id == sender) {
                    Some(p) if p.player.health.hp > 0 => {
                        p.player.health.hp = 0;
                        p.killer = None;
                        chosen.push((p.id, Cause::Suicide));
                        println!("command {sender} {name} \"/kill\": Ok");
                        continue;
                    }
                    _ => Err("You are already down.".into()),
                }
            } else if matches!(first, Some("/status" | "/help")) {
                let out = if first == Some("/help") {
                    HELP.to_owned()
                } else {
                    let rows: Vec<_> = scores
                        .iter()
                        .map(|row: &Score| {
                            let peer = peers.iter().find(|p| p.id == row.id);
                            let address = peer.and_then(|p| p.wire.socket.peer_addr().ok());
                            StatusRow {
                                id: if peer.is_some() {
                                    row.id.to_string()
                                } else {
                                    format!("B{}", u64::MAX - row.id + 1)
                                },
                                name: row.name.clone(),
                                team: row.team,
                                ping: row.ping,
                                address: address.map(|a| a.ip().to_string()),
                            }
                        })
                        .collect();
                    status_table(&rows, admin)
                };
                if let Some(p) = peers.iter_mut().find(|p| p.id == sender) {
                    let _ = p.wire.send(&transport::Reply::Console(out));
                }
                continue;
            } else if text.split_whitespace().next() == Some("/team") {
                let mut humans = [0; 2];
                for team in peers.iter().filter_map(|p| p.team) {
                    humans[team.index()] += 1;
                }
                let mut seated = [0; 2];
                for team in bots.iter().filter_map(|b| b.team) {
                    seated[team.index()] += 1;
                }
                let live = game.as_ref().is_some_and(|g| g.phase == Phase::Live);
                let current = peers.iter().find(|p| p.id == sender).and_then(|p| p.team);
                match current {
                    None => Err("Teams are off on this server.".into()),
                    Some(current) => {
                        team_choice(&text, current, humans, seated).map(|(team, swap)| {
                            // A bot on the full side takes the player's old
                            // place, so both teams keep their size. Commands
                            // run one at a time, so no bot moves twice.
                            let bot = swap
                                .then(|| bots.iter().rposition(|b| b.team == Some(team)))
                                .flatten();
                            if let Some(at) = bot {
                                bots[at].team = Some(current);
                                seat_bot(&peers, &mut bots, at, &map, tick);
                            }
                            let peer = peers.iter_mut().find(|p| p.id == sender).unwrap();
                            peer.team = Some(team);
                            if live && peer.player.health.hp > 0 {
                                // Switching sides mid-match costs a life.
                                peer.player.health.hp = 0;
                                peer.killer = None;
                                chosen.push((peer.id, Cause::TeamSwitch));
                            }
                            match bot {
                                Some(_) => {
                                    format!("joined {}, swapping places with a bot", team.name())
                                }
                                None => format!("joined {}", team.name()),
                            }
                        })
                    }
                }
            } else if matches!(text.split_whitespace().next(), Some("/role" | "/finish")) {
                peers
                    .iter_mut()
                    .find(|p| p.id == sender)
                    .ok_or_else(|| "Player not found.".to_string())
                    .and_then(|peer| peer.kit_order(&text))
            } else if matches!(
                text.split_whitespace().next(),
                Some("/gl") | Some("/grenade")
            ) {
                let shooter_idx = peers.iter().position(|p| p.id == sender);
                match shooter_idx {
                    None => Err("Player not found.".into()),
                    Some(si) if peers[si].player.health.hp == 0 => {
                        Err("Cannot launch grenades while downed.".into())
                    }
                    Some(si) if peers[si].player.role != UnitRole::Grenadier => Err(
                        "Switch to Grenadier (/role grenadier) to use the 40mm launcher.".into(),
                    ),
                    Some(si) if peers[si].player.grenades == 0 => {
                        Err("No 40mm rounds remaining this life.".into())
                    }
                    Some(si) if peers[si].player.grenade_reload > 0. => {
                        Err("Reloading 40mm launcher.".into())
                    }
                    Some(si) => {
                        let shooter_id = peers[si].id;
                        let shooter_eye = peers[si].player.eye();
                        if let Some(blast) = peers[si].player.fire_grenade(&map) {
                            let hits = launcher_hits(
                                &mut map,
                                blast,
                                (shooter_id, shooter_eye, tick),
                                &mut peers,
                                &mut bots,
                                &mut combat.damage,
                                &mut dealt,
                            );
                            if !blast.armed {
                                Ok(format!(
                                    "40mm dud at {:.0} m (too close to arm; {} left)",
                                    blast.distance, peers[si].player.grenades
                                ))
                            } else {
                                Ok(format!(
                                    "40mm impact at {:.0} m ({hits} hit, {} left)",
                                    blast.distance, peers[si].player.grenades
                                ))
                            }
                        } else {
                            Err("Could not fire 40mm launcher.".into())
                        }
                    }
                }
            } else if text.split_whitespace().next() == Some("/heal") {
                let medic_idx = peers.iter().position(|p| p.id == sender);
                match medic_idx {
                    None => Err("Player not found.".into()),
                    Some(mi) if peers[mi].player.health.hp == 0 => {
                        Err("Cannot treat while downed.".into())
                    }
                    Some(mi) if peers[mi].player.role != UnitRole::Medic => {
                        Err("Switch to Medic (/role medic) to treat teammates.".into())
                    }
                    Some(mi) if peers[mi].player.medkits == 0 => {
                        Err("No medkits remaining this life.".into())
                    }
                    Some(mi) => {
                        let medic_pos = peers[mi].player.feet;
                        let medic_team = peers[mi].team;
                        let teammate_idx = peers
                            .iter()
                            .enumerate()
                            .filter(|&(i, p)| {
                                i != mi
                                    && medic_team.is_some()
                                    && p.team == medic_team
                                    && p.player.health.needs_treatment()
                                    && p.player.feet.distance(medic_pos) <= 3.2
                            })
                            .min_by(|(_, a), (_, b)| {
                                a.player
                                    .feet
                                    .distance_squared(medic_pos)
                                    .total_cmp(&b.player.feet.distance_squared(medic_pos))
                            })
                            .map(|(i, _)| i);
                        if let Some(ti) = teammate_idx {
                            let target_name = peers[ti]
                                .name
                                .clone()
                                .unwrap_or_else(|| format!("Guest P{}", peers[ti].id));
                            let mut target_health = peers[ti].player.health;
                            if peers[mi].player.treat_target(&mut target_health) {
                                peers[ti].player.health = target_health;
                                Ok(format!(
                                    "treated {target_name} ({} HP, {} medkits left)",
                                    peers[ti].player.health.hp, peers[mi].player.medkits
                                ))
                            } else {
                                Err("Target does not need treatment.".into())
                            }
                        } else if peers[mi].player.health.needs_treatment() {
                            let mut self_health = peers[mi].player.health;
                            peers[mi].player.treat_target(&mut self_health);
                            peers[mi].player.health = self_health;
                            Ok(format!(
                                "treated self ({} HP, {} medkits left)",
                                peers[mi].player.health.hp, peers[mi].player.medkits
                            ))
                        } else {
                            Err("No injured teammate within 3 m.".into())
                        }
                    }
                }
            } else if matches!(
                text.split_whitespace().next(),
                Some("/ready") | Some("/unready")
            ) {
                let want_ready = text.split_whitespace().next() == Some("/ready");
                if let Some(peer) = peers.iter_mut().find(|p| p.id == sender) {
                    peer.ready = want_ready;
                    if let Some(g) = &mut game
                        && g.phase == Phase::Countdown
                        && !peers.is_empty()
                        && peers.iter().all(|p| p.ready)
                    {
                        g.until = g.until.min(tick + 64 * 3);
                    }
                    Ok(if want_ready {
                        "marked ready".into()
                    } else {
                        "marked not ready".into()
                    })
                } else {
                    Err("Player not found.".into())
                }
            } else if text.split_whitespace().next() == Some("/plant") {
                match (&mut game, peers.iter().find(|p| p.id == sender)) {
                    (Some(g), Some(p)) if p.team.is_some() => {
                        g.plant_bomb(tick, p.team.unwrap(), p.player.feet, p.player.health.hp > 0)
                    }
                    _ => Err("Planting is only available in Search & Destroy.".into()),
                }
            } else if text.split_whitespace().next() == Some("/defuse") {
                match (&mut game, peers.iter().find(|p| p.id == sender)) {
                    (Some(g), Some(p)) if p.team.is_some() => {
                        g.defuse_bomb(p.team.unwrap(), p.player.feet, p.player.health.hp > 0)
                    }
                    _ => Err("Defusing is only available in Search & Destroy.".into()),
                }
            } else if matches!(first, Some("/name" | "/nick")) {
                let mut words = text.split_whitespace().skip(1);
                // Names are unique on a server, ignoring case, bots included.
                let taken = |raw: &str| {
                    scores
                        .iter()
                        .any(|s| s.id != sender && s.name.eq_ignore_ascii_case(raw))
                        || joining
                            .iter()
                            .filter_map(map_join::Joining::name)
                            .any(|name| name.eq_ignore_ascii_case(raw))
                };
                match (words.next(), words.next()) {
                    (Some(raw), None) if identity::valid_nickname(raw) && taken(raw) => {
                        Err(format!("The name {raw} is taken."))
                    }
                    (Some(raw), None) if identity::valid_nickname(raw) => {
                        if let Some(peer) = peers.iter_mut().find(|p| p.id == sender) {
                            peer.name = Some(raw.to_owned());
                            let _ = peer.wire.send(&transport::Reply::Identity(raw.to_owned()));
                            if let Some(row) = scores.iter_mut().find(|s| s.id == sender) {
                                row.name = raw.to_owned();
                            }
                            rescore = true;
                            Ok(format!("is now known as {raw}"))
                        } else {
                            Err("Player not found.".into())
                        }
                    }
                    _ => Err(
                        "Usage: /name <name> (3-20 letters, digits, _ or -; P# reserved)".into(),
                    ),
                }
            } else if text.split_whitespace().next() == Some("/maps") {
                let list = available.join(", ");
                Ok(format!("available maps: {list} (current: {current_slug})"))
            } else if first == Some("/map") && text.split_whitespace().nth(1) == Some("reload") {
                if text.split_whitespace().count() != 2 {
                    Err("Usage: /map reload".into())
                } else {
                    reload_map(&current_slug, admin, saving.is_some(), &mut switch_to)
                }
            } else if first == Some("/map") {
                // `/map <name> <mode>` changes both in one restart.
                let mut words: Vec<_> = text.split_whitespace().collect();
                let wanted = (words.len() == 3).then(|| words.pop().unwrap_or_default());
                let next = words.get(1) == Some(&"next");
                let chosen = if next && admin {
                    next_in_rotation(rotation, &current_slug)
                        .ok_or_else(|| "The server has no map rotation.".to_owned())
                        .and_then(|slug| load_map_switch(slug.to_owned()))
                } else {
                    validate_map_switch(&current_slug, &words.join(" "), admin, &available)
                };
                chosen.and_then(|switch| {
                    let mut done = format!("switched map to {}", switch.0);
                    if let Some(raw) = wanted {
                        let target = parse_mode(raw).ok_or(UNKNOWN_MODE)?;
                        set_mode(
                            target,
                            team_limits,
                            &mut game,
                            &mut peers,
                            &mut bots,
                            &mut scores,
                        );
                        done += &format!(" and mode to {}", target.label());
                    }
                    switch_to = Some(switch);
                    Ok(done)
                })
            } else if text.split_whitespace().next() == Some("/mode") {
                if !admin {
                    Err("Only server admins can switch modes.".into())
                } else {
                    let mut words = text.split_whitespace().skip(1);
                    match (words.next(), words.next()) {
                        (Some(raw), None) => match parse_mode(raw) {
                            Some(target) => {
                                set_mode(
                                    target,
                                    team_limits,
                                    &mut game,
                                    &mut peers,
                                    &mut bots,
                                    &mut scores,
                                );
                                start_match(
                                    &mut peers,
                                    &mut bots,
                                    &mut scores,
                                    &mut map,
                                    &mut combat,
                                    tick,
                                );
                                rescore = true;
                                announced = None;
                                last_standing = false;
                                deathmatch_until = deathmatch_end(
                                    time_limit.filter(|_| target == GameMode::Deathmatch),
                                    tick,
                                );
                                if target == GameMode::Deathmatch {
                                    let clear = transport::Reply::Match(deathmatch_state(
                                        deathmatch_until,
                                        tick,
                                    ));
                                    peers.retain_mut(|p| p.wire.send(&clear).is_ok());
                                } else if let Some(g) = &game {
                                    follow_up = Some(g.announcement());
                                }
                                println!("switched mode to {}", target.label());
                                Ok(format!("switched mode to {}", target.label()))
                            }
                            None => Err(UNKNOWN_MODE.into()),
                        },
                        _ => Err("Usage: /mode <deathmatch|team|elimination|capture|snd>".into()),
                    }
                }
            } else if text.split_whitespace().next() == Some("/match") {
                match &mut game {
                    None => Err(NO_ROUNDS.into()),
                    Some(_) if !admin => Err("Only server admins can control the match.".into()),
                    Some(g) => g.force(&text, tick).map(|(phase, done)| {
                        if phase == Phase::Live {
                            start_match(
                                &mut peers,
                                &mut bots,
                                &mut scores,
                                &mut map,
                                &mut combat,
                                tick,
                            );
                            rescore = true;
                        }
                        follow_up = Some(g.announcement());
                        done.to_owned()
                    }),
                }
            } else if admin {
                let seated = bots.len();
                let people = peers.len() + joining.len();
                // Bots leave the last seat to a human.
                let full = seated + 1 >= seats || seated + people >= seats;
                let taken = |slot| {
                    full || peers.iter().any(|p| p.slot == slot)
                        || joining.iter().any(|j| j.slot == slot)
                };
                let done = bot_command(&text, &mut bots, taken, level, tick);
                if bots.len() > seated {
                    spread_new_bot(&map, &peers, &mut bots, tick);
                }
                done
            } else if matches!(first, Some("/bot" | "/bots")) {
                Err("Only server admins can manage bots.".into())
            } else {
                Err(format!(
                    "Unknown command {}. Type /help.",
                    first.unwrap_or("")
                ))
            };
            println!("command {sender} {name} {logged:?}: {result:?}");
            match result {
                Ok(done) => {
                    publish_bots(bots.len());
                    let notices: Vec<_> = std::iter::once(format!("{name} {done}."))
                        .chain(follow_up)
                        .map(transport::Reply::Notice)
                        .collect();
                    peers.retain_mut(|p| notices.iter().all(|n| p.wire.send(n).is_ok()));
                }
                Err(e) => {
                    if let Some(p) = peers.iter_mut().find(|p| p.id == sender) {
                        let _ = p.wire.send(&transport::Reply::Notice(e));
                    }
                }
            }
        }
        if let Some((new_slug, target, new_rev, new_bytes, scene)) = switch_to.take() {
            live = editing::Live::default();
            environment = crate::weather::Environment::default();
            // Let in-flight downloads finish with exactly the bytes advertised
            // in their Welcome, then send them straight to the latest map.
            if !joining.is_empty() {
                let old = std::sync::Arc::new(map_join::PreviousMap {
                    bytes: bytes.clone(),
                    revision,
                    scene: active_scene.take(),
                });
                for transfer in &mut joining {
                    transfer.previous.get_or_insert_with(|| old.clone());
                }
            }
            if art.len() > crate::map_art::SCENE_ID {
                active_scene = scene.map(index_scene);
            }
            current_slug = new_slug;
            level = target;
            map_slot.store(
                map_state::encode(level),
                std::sync::atomic::Ordering::Relaxed,
            );
            revision = new_rev;
            bytes = new_bytes;
            map = level.build();
            visibility = crate::bot::Visibility::new(&map, environment);
            nav = crate::nav::Nav::default();
            combat.reset();
            last_standing = false;
            deathmatch_until = deathmatch_end(time_limit, tick);
            println!(
                "switched map to {current_slug} ({level:?}) revision {}",
                short_revision(&revision)
            );
            if let Some(g) = &mut game {
                g.phase = Phase::Warmup;
                g.score = [0; 2];
                g.round_reset = false;
                g.round_notice = None;
                g.bomb_until = None;
                g.bomb_defused = false;
                g.capture_ticks = [0, 0];
                g.capturing = None;
            }
            for (i, b) in bots.iter_mut().enumerate() {
                let skill = b.brain.skill();
                *b = Computer::new(level, i, skill, tick);
                b.outfit(&map, tick);
            }
            for peer in peers.drain(..) {
                let mut pending = map_join::Joining::new(peer.wire, peer.slot);
                pending.returning = Some(Session {
                    id: peer.id,
                    name: peer.name,
                    admin: peer.admin,
                    password_verified: peer.password_verified,
                    failed_logins: peer.failed_logins,
                    throttle: peer.throttle,
                    team: peer.team,
                });
                joining.extend(pending.switch(&current_slug, level));
            }
            scores.clear();
            announced = None;
        }
        closing.retain_mut(|(wire, since)| !wire.hang_up() && since.elapsed() < HANG_UP);
        let mut cues = Vec::new();
        // Observe once, then apply everyone's input before resolving any shot.
        if !bots.is_empty() {
            let ready = peers.iter().any(|p| p.ack >= 128);
            // Share one scan per side instead of repeating team visibility for each bot.
            if ready && game.is_some() && tick.is_multiple_of((radar::SCAN / DT).ceil() as u64) {
                let soldiers: Vec<_> = peers
                    .iter()
                    .filter(|p| p.ack >= 128 && !p.player.noclip)
                    .map(|p| (p.id, p.team, &p.player))
                    .chain(bots.iter().map(|b| (b.id, b.team, &b.player)))
                    .collect();
                combat
                    .map_shots
                    .retain(|id, _| soldiers.iter().any(|(i, _, _)| i == id));
                for team in [Team::Gold, Team::Blue] {
                    if bots
                        .iter()
                        .any(|b| b.team == Some(team) && b.player.health.hp > 0)
                    {
                        combat.team_maps[team.index()].mode = enemy_map;
                        combat.team_maps[team.index()].scan(
                            &map,
                            tick as f32 * DT,
                            team,
                            &soldiers,
                            &combat.map_shots,
                            &combat.sensors,
                            crate::sighting::Conditions {
                                smoke: &combat.smokes,
                                visibility,
                            },
                        );
                    } else {
                        combat.team_maps[team.index()] = default();
                    }
                }
            }
            let mut actions = vec![Input::default(); bots.len()];
            let mut mates = Vec::new();
            let mut callouts = Vec::new();
            nav.begin_tick();
            nav.prepare_workers(&map);
            if ready {
                // Each round starts with nothing checked.
                let round = game.as_ref().map_or(0, |g| g.freeze_until);
                for team in [Team::Gold, Team::Blue] {
                    if !bots.iter().any(|b| b.team == Some(team)) {
                        continue;
                    }
                    let intel = &mut combat.intel[team.index()];
                    intel.begin_tick(&map, round);
                    let looks = peers
                        .iter()
                        .filter(|p| p.ack >= 128 && !p.player.noclip)
                        .map(|p| (p.id, p.team, &p.player))
                        .chain(bots.iter().map(|b| (b.id, b.team, &b.player)));
                    for (id, side, player) in looks {
                        if side == Some(team) && player.health.hp > 0 {
                            let forward = Quat::from_rotation_y(player.yaw) * Vec3::NEG_Z;
                            intel.observe(&map, id, player.feet, player.eye(), forward);
                        }
                    }
                }
            }
            // Rotate first access to the bounded search queue.
            for k in 0..bots.len() {
                let i = (k + tick as usize) % bots.len();
                let (left, rest) = bots.split_at_mut(i);
                let (bot, right) = rest.split_first_mut().unwrap();
                if bot.player.health.hp == 0 || !ready {
                    continue;
                }
                let side = bot.team;
                let foe = |team: Option<Team>| side.is_none() || team != side;
                // Include fallen opponents so the brain can discard stale sightings.
                let mut opponents = Vec::with_capacity(peers.len() + left.len() + right.len());
                opponents.extend(
                    peers
                        .iter()
                        // Allow two seconds of acknowledged inputs for the scene to load.
                        .filter(|p| p.ack >= 128 && foe(p.team) && !p.player.noclip)
                        .map(|p| (p.id, &p.player))
                        .chain(
                            left.iter()
                                .chain(right.iter())
                                .filter(|b| foe(b.team))
                                .map(|b| (b.id, &b.player)),
                        ),
                );
                bot.brain.see_conditions(visibility, &combat.smokes);
                // Teammates, and the enemies their bots can see (#179).
                let friend = |team: Option<Team>| side.is_some() && team == side;
                mates.clear();
                callouts.clear();
                for p in peers.iter().filter(|p| {
                    p.ack >= 128 && friend(p.team) && p.player.health.hp > 0 && !p.player.noclip
                }) {
                    mates.push(crate::bot::Mate {
                        id: p.id,
                        feet: p.player.feet,
                        height: p.player.height,
                        engaging: None,
                        flanking: None,
                        sight: Some((
                            p.player.eye(),
                            p.player.view_rotation(p.player.gait_sway()) * Vec3::NEG_Z,
                        )),
                        goal: None,
                        holding: false,
                    });
                }
                let humans = mates.len();
                let mut rank = 0;
                for b in left
                    .iter()
                    .chain(right.iter())
                    .filter(|b| friend(b.team) && b.player.health.hp > 0)
                {
                    rank += usize::from(b.index < bot.index);
                    mates.push(crate::bot::Mate {
                        id: b.id,
                        feet: b.player.feet,
                        height: b.player.height,
                        engaging: b.brain.engaging(),
                        flanking: b.brain.flanking(),
                        sight: None,
                        goal: b.brain.goal(),
                        holding: b.brain.holding(),
                    });
                    callouts.extend(b.brain.callouts());
                }
                // Bot IDs descend with seat index. Keep pairs stable even
                // when the server rotates who thinks first each tick.
                mates[humans..].sort_unstable_by_key(|m| std::cmp::Reverse(m.id));
                bot.brain.see_team(&mates, &callouts);
                bot.brain.read_map(
                    bot.player.feet,
                    side.map_or(&[][..], |t| combat.team_maps[t.index()].blips.as_slice()),
                );
                bot.brain.assign_partner(humans, rank);
                let squad = game
                    .as_ref()
                    .zip(side)
                    .map(|(g, team)| {
                        g.squad(
                            tick,
                            team,
                            rank,
                            mates.len() + 1,
                            opponents.iter().filter(|(_, p)| p.health.hp > 0).count(),
                        )
                    })
                    .unwrap_or_default();
                bot.brain.orders(
                    &map,
                    bot.player.feet,
                    rank,
                    attack_order(&combat.marks, side),
                    squad,
                );
                let intel = side.map(|t| &mut combat.intel[t.index()]);
                actions[i] = bot
                    .brain
                    .think_with(&map, &mut nav, intel, &bot.player, &opponents);
            }
            if ready {
                for team in [Team::Gold, Team::Blue] {
                    if bots.iter().any(|b| b.team == Some(team)) {
                        combat.intel[team.index()].end_tick(&map, &mut nav);
                    }
                }
            }
            let mut occupied: Vec<_> = peers
                .iter()
                .filter(|p| p.player.health.hp > 0)
                .map(|p| (p.player.feet, p.team))
                .collect();
            occupied.extend(
                bots.iter()
                    .filter(|b| b.player.health.hp > 0)
                    .map(|b| (b.player.feet, b.team)),
            );
            if ready && !frozen {
                stagger_reloads(&bots, &peers, &mut actions);
                combat.coordinate_frags(&map, tick, &bots, &mut actions, &occupied);
            }
            for (b, action) in bots.iter_mut().zip(actions) {
                if b.player.health.hp == 0 {
                    if combat.respawns.left(limit, b.id, b.team) != Some(0) {
                        b.respawn(&map, tick, &occupied);
                        if b.player.health.hp > 0 {
                            combat.respawns.spend(b.id, b.team);
                            occupied.push((b.player.feet, b.team));
                        }
                    }
                    continue;
                }
                if !ready {
                    continue;
                }
                let action = if frozen { action.frozen() } else { action };
                if action.interact
                    && let Some(door) = map.door_for(&b.player)
                {
                    door_users.push(door);
                }
                let shot = action.apply(&mut b.player, &map);
                if action.throw
                    && let Some(frag) = b.player.throw_frag(&map)
                {
                    cues.push(GrenadeCue::Throw(frag.pos));
                    combat.frags.push((b.id, frag));
                }
                if let Some(shot) = shot {
                    shot_id += 1;
                    events.push(Event {
                        victim: None,
                        id: shot_id,
                        tick,
                        shooter: b.id,
                        seq: tick,
                        shot,
                        landed: false,
                        rifle: b.player.arm(),
                        rewind: Default::default(),
                    });
                }
            }
        }
        // Doors move after everyone has, and wait for anyone in their way
        // (#270). The first soldier to use a door this tick decides it.
        map.use_doors(&door_users);
        if !map.doors().is_empty() || !map.spinners().is_empty() {
            let bodies: Vec<_> = peers
                .iter()
                .map(|p| &p.player)
                .chain(bots.iter().map(|b| &b.player))
                .filter(|p| p.health.hp > 0)
                .map(|p| (p.feet, p.height))
                .collect();
            map.swing_doors(&bodies);
            // Spinners turn the same way, and bounce off anyone in the way (#851).
            map.spin_spinners(&bodies);
        }
        let mut footfalls = Vec::new();
        if !bots.is_empty() {
            for (id, p) in peers
                .iter_mut()
                .filter(|p| p.ack >= 128)
                .map(|p| (p.id, &mut p.player))
                .chain(bots.iter_mut().map(|b| (b.id, &mut b.player)))
            {
                let landed = p.recovery > 0. && airborne.contains(&id);
                if let Some(radius) = movement_sound(p, landed) {
                    footfalls.push((id, p.feet + Vec3::Y * 0.2, radius));
                }
            }
        }
        // Bots hear this tick's gunfire before they next think. They ignore
        // their own team's shots.
        let sides: Vec<_> = peers
            .iter()
            .map(|p| (p.id, p.team))
            .chain(bots.iter().map(|b| (b.id, b.team)))
            .collect();
        if game.is_some() && !bots.is_empty() {
            // A suppressed shot does not give its place away on the map.
            for event in events.iter().filter(|e| !e.rifle.suppressed()) {
                combat.map_shots.insert(event.shooter, event.id as u32);
            }
        }
        for b in bots.iter_mut().filter(|b| b.player.health.hp > 0) {
            let side = b.team;
            let friend = |id| side.is_some() && sides.contains(&(id, side));
            for &(id, source, radius) in &footfalls {
                if id != b.id && !friend(id) {
                    b.brain.hear_step(&map, &b.player, id, source, radius);
                }
            }
            for e in events
                .iter()
                .filter(|e| e.shooter != b.id && !friend(e.shooter))
            {
                let carries = e.rifle.heard_share();
                b.brain
                    .hear_shot(&map, &b.player, e.shooter, e.shot.muzzle, carries);
                b.brain.near_miss(&b.player, e.shot.muzzle, e.shot.end);
            }
        }
        let messages: Vec<_> = peers
            .iter_mut()
            .filter_map(|peer| {
                peer.message.take().map(|text| match &peer.name {
                    Some(name) => transport::Reply::NamedChat(name.clone(), text),
                    None => transport::Reply::Chat(peer.id, text),
                })
            })
            .collect();
        if game_log::server() {
            for msg in &messages {
                match msg {
                    transport::Reply::NamedChat(name, text) => {
                        game_log::emit(game_log::Tag::Chat, &game_log::chat(name, text));
                    }
                    transport::Reply::Chat(id, text) => {
                        let name = scores
                            .iter()
                            .find(|r| r.id == *id)
                            .map_or_else(|| format!("Guest P{id}"), |r| r.name.clone());
                        game_log::emit(game_log::Tag::Chat, &game_log::chat(&name, text));
                    }
                    _ => {}
                }
            }
        }
        if !messages.is_empty() {
            peers.retain_mut(|peer| messages.iter().all(|msg| peer.wire.send(msg).is_ok()));
        }
        // Launch and fly after all movement so the order of connected peers
        // cannot shift hitboxes. Bullets meet the poses their shooter saw.
        combat.history.record(tick, &poses(&peers, &bots));
        let fired: Vec<u64> = events.iter().map(|e| e.shooter).collect();
        for event in &mut events {
            let others = peers
                .iter()
                .filter(|p| p.id != event.shooter)
                .map(|p| (p.id, &p.player))
                .chain(
                    bots.iter()
                        .filter(|b| b.id != event.shooter)
                        .map(|b| (b.id, &b.player)),
                );
            let flight = combat
                .history
                .launch(&map, tick, event.rewind, event.shot, others)
                .with_rifle(event.rifle);
            event.shot = flight.shot;
            combat.flights.push((*event, flight));
        }
        combat.flights.retain_mut(|(fired, flight)| {
            let targets = peers
                .iter_mut()
                .filter(|p| p.id != fired.shooter)
                .map(|p| (p.id, &mut p.player));
            let computers = bots
                .iter_mut()
                .filter(|b| b.id != fired.shooter)
                .map(|b| (b.id, &mut b.player));
            let others = targets.chain(computers);
            let Some(victim) = combat
                .history
                .fly(&mut map, tick, fired.rewind, flight, others)
            else {
                return true;
            };
            shot_id += 1;
            let event = Event {
                victim,
                id: shot_id,
                tick,
                shot: flight.shot,
                landed: true,
                ..*fired
            };
            if let Some(victim) = event.victim
                && let Some(strike) = event.shot.strike
            {
                combat.damage.entry(victim).or_default().push(event.shooter);
                dealt.push(Dealt {
                    by: event.shooter,
                    to: victim,
                    hp: u32::from(strike.damage),
                    bullet: true,
                });
            }
            if let Some(victim) = event.victim
                && event.shot.strike.is_some_and(|s| s.remaining == 0)
            {
                let killer = Some((event.shooter, event.shot.eye));
                if let Some(p) = peers.iter_mut().find(|p| p.id == victim) {
                    p.killer = killer;
                }
                if let Some(b) = bots.iter_mut().find(|b| b.id == victim) {
                    b.killer = killer;
                }
            }
            // Explain the shot to an admin shooter's inspect view (#163).
            if peers.iter().any(|p| p.id == event.shooter && p.admin) {
                let soldiers: Vec<_> = peers
                    .iter()
                    .map(|p| (p.id, &p.player))
                    .chain(bots.iter().map(|b| (b.id, &b.player)))
                    .filter(|(id, _)| *id != event.shooter)
                    .map(|(id, p)| {
                        let met = combat.history.sample(id, tick, event.rewind);
                        (id, met.unwrap_or_else(|| Pose::of(id, p)))
                    })
                    .collect();
                let (target, closest, verdict) =
                    shot_trace::explain(&event.shot, event.victim, soldiers.into_iter());
                let trace = transport::Reply::Trace(Box::new(ShotTrace {
                    id: event.id,
                    seq: event.seq,
                    fired: fired.tick,
                    landed: tick,
                    rewind: event.rewind.lag,
                    shot: event.shot,
                    target,
                    closest,
                    verdict,
                }));
                if let Some(p) = peers.iter_mut().find(|p| p.id == event.shooter) {
                    let _ = p.wire.send(&trace);
                }
            }
            println!(
                "shot {} player {} seq {} rewind {:.0} ms hit {:?} strike {:?}",
                event.id,
                event.shooter,
                event.seq,
                rewind::millis(event.rewind.lag),
                event.shot.hit,
                event.shot.strike
            );
            events.push(event);
            false
        });
        // A one-shot sound must not crowd movement out of a full UDP
        // snapshot. Deliver these infrequent events once on the reliable wire.
        for peer in &mut peers {
            if let Some(frag) = peer.frag.take() {
                cues.push(GrenadeCue::Throw(frag.pos));
                combat.frags.push((peer.id, frag));
            }
        }
        let launches: Vec<_> = peers
            .iter_mut()
            .filter_map(|p| p.launch.take().map(|blast| (p.id, p.player.eye(), blast)))
            .collect();
        for (owner, eye, blast) in launches {
            if blast.armed {
                // Every client sees and hears the round go off (#490).
                blast_id += 1;
                combat.blasts.push((blast_id, tick, blast.impact));
            }
            let hits = launcher_hits(
                &mut map,
                blast,
                (owner, eye, tick),
                &mut peers,
                &mut bots,
                &mut combat.damage,
                &mut dealt,
            );
            println!(
                "40mm {owner} landed at {} armed {} hits {hits}",
                blast.impact, blast.armed
            );
        }
        let launches: Vec<_> = peers
            .iter_mut()
            .filter_map(|p| p.rocket.take().map(|launch| (p.id, p.team, launch)))
            .collect();
        for (owner, side, launch) in launches {
            cues.push(GrenadeCue::Rocket { owner, launch });
            let hits = Harm {
                owner,
                owner_eye: launch.eye,
                tick,
                damage: &mut combat.damage,
                dealt: &mut dealt,
                chosen: &mut chosen,
            }
            .backblast(&map, &launch, &mut peers, &mut bots);
            for b in bots
                .iter_mut()
                .filter(|b| b.player.health.hp > 0 && (side.is_none() || b.team != side))
            {
                b.brain.hear(&map, &b.player, owner, launch.eye);
            }
            println!(
                "rocket {owner} launched from {} backblast hits {hits}",
                launch.eye
            );
            combat.rockets.push((owner, launch, launch.rocket()));
        }
        let wind = environment.weather.wind();
        let mut flying = std::mem::take(&mut combat.rockets);
        flying.retain_mut(|(owner, launch, round)| {
            let owner = *owner;
            let from = round.step(wind, DT);
            let (dir, len) = (round.pos - from).normalize_and_length();
            let wall = map.ray(from, dir, len);
            let reach = wall.map_or(round.pos, |h| h.point);
            let body = rocket_meets(from, reach, owner, &peers, &bots);
            let at = match (body, wall) {
                (Some((_, at)), _) => at,
                // Clear of the surface, or it would shield everyone.
                (None, Some(hit)) => hit.point - dir * 0.1,
                (None, None) => return !round.spent(),
            };
            let blast = launch.impact(round, at);
            cues.push(GrenadeCue::RocketHit {
                owner,
                at,
                armed: blast.armed,
            });
            if blast.armed {
                blast_id += 1;
                combat.blasts.push((blast_id, tick, at));
            }
            let hits = Harm {
                owner,
                owner_eye: launch.eye,
                tick,
                damage: &mut combat.damage,
                dealt: &mut dealt,
                chosen: &mut chosen,
            }
            .rocket(&mut map, blast, body.map(|b| b.0), &mut peers, &mut bots);
            println!(
                "rocket {owner} struck at {at} armed {} hits {hits}",
                blast.armed
            );
            false
        });
        combat.rockets = flying;
        combat.blasts.retain(|&(_, at, _)| tick - at < 32);
        combat.smokes.retain_mut(|cloud| {
            cloud.tune(&tuning);
            cloud.settle(&map);
            !cloud.step(DT)
        });
        for p in &mut peers {
            if let Some(pos) = p.deploy.take() {
                println!("sensor {} deployed at {pos}", p.id);
                combat.sensors.push(Deployed {
                    owner: p.id,
                    team: p.team,
                    pos,
                    age: 0.,
                });
            }
            if let Some(pos) = p.mark.take() {
                place_mark(&mut combat.marks, p.id, p.team, pos);
            }
        }
        combat.frags.retain_mut(|(owner, frag)| {
            if !frag.step_with_bounce(&map, DT, |at| cues.push(GrenadeCue::Bounce(at))) {
                return true;
            }
            let owner = *owner;
            if frag.smoke {
                cues.push(GrenadeCue::Ignite(frag.pos));
                if combat.smokes.len() >= MAX_SMOKES {
                    combat.smokes.remove(0);
                }
                let mut cloud = Smoke::new(frag.pos);
                cloud.tune(&tuning);
                cloud.settle(&map);
                combat.smokes.push(cloud);
                println!("smoke {owner} deployed at {}", frag.pos);
                return false;
            }
            let blast = frag.pos;
            // Glass nearby breaks first, so the blast reaches through it (#366).
            map.blast_panes(blast);
            blast_id += 1;
            combat.blasts.push((blast_id, tick, blast));
            let owner_eye = peers
                .iter()
                .find(|p| p.id == owner)
                .map(|p| p.player.eye())
                .or_else(|| bots.iter().find(|b| b.id == owner).map(|b| b.player.eye()))
                .unwrap_or(blast);
            let radius = tuning.get(Knob::FragRadius);
            let targets = peers
                .iter_mut()
                .map(|p| (p.id, &mut p.player, &mut p.killer))
                .chain(
                    bots.iter_mut()
                        .map(|b| (b.id, &mut b.player, &mut b.killer)),
                );
            for (id, player, killer) in targets {
                if player.health.hp == 0 {
                    continue;
                }
                let dmg = frag_damage(&map, blast, &tuning, player.feet, player.height);
                if dmg == 0 {
                    continue;
                }
                player.knock(frag_knockback(blast, radius, player.feet, player.height));
                let before = player.health.hp;
                if !player.health.blast(dmg) {
                    continue;
                }
                combat.damage.entry(id).or_default().push(owner);
                dealt.push(Dealt {
                    by: owner,
                    to: id,
                    hp: u32::from(before - player.health.hp),
                    bullet: false,
                });
                if player.health.hp == 0 {
                    *killer = Some((owner, owner_eye));
                }
            }
            let side = sides
                .iter()
                .find(|(id, _)| *id == owner)
                .and_then(|(_, team)| *team);
            for b in bots
                .iter_mut()
                .filter(|b| b.player.health.hp > 0 && (side.is_none() || b.team != side))
            {
                b.brain.hear(&map, &b.player, owner, blast);
            }
            println!("frag {owner} exploded at {blast}");
            false
        });
        let landed: Vec<Shot> = events.iter().filter(|e| e.landed).map(|e| e.shot).collect();
        for shot in &landed {
            puncture(&mut combat.smokes, Puncture::shot(shot), 0.);
        }
        for event in cues {
            let sound = transport::Reply::Grenade(event);
            for peer in &mut peers {
                let _ = peer.wire.send(&sound);
            }
        }
        let fresh: Vec<Vec3> = combat
            .blasts
            .iter()
            .filter(|&&(_, at, _)| at == tick)
            .map(|&(_, _, pos)| pos)
            .collect();
        for &at in &fresh {
            puncture(&mut combat.smokes, Puncture::Blast(at), 0.);
        }
        combat.sensors.retain_mut(|sensor| {
            sensor.age += DT;
            let struck = sensor.struck(&landed, &fresh);
            if struck {
                println!("sensor {} destroyed at {}", sensor.owner, sensor.pos);
            }
            sensor.age < SENSOR_SECONDS && !struck
        });
        combat.marks.retain_mut(|mark| {
            mark.age += DT;
            mark.age < MARK_SECONDS
        });
        for p in &mut peers {
            let marks = sent_marks(&combat.marks, p.id, p.team);
            if marks != p.marks_sent && p.wire.send(&transport::Reply::Marks(marks.clone())).is_ok()
            {
                p.marks_sent = marks;
            }
        }
        let grenades: Vec<_> = combat.frags.iter().map(|(_, f)| (f.pos, f.smoke)).collect();
        let recent: Vec<_> = combat
            .blasts
            .iter()
            .map(|&(id, _, pos)| (id, pos))
            .collect();
        for peer in &mut peers {
            if peer.player.health.hp == 0 {
                peer.down_since.get_or_insert_with(Instant::now);
            } else {
                peer.down_since = None;
            }
        }
        let roster = peers
            .iter()
            .map(|p| {
                (
                    p.id,
                    p.name.as_deref(),
                    false,
                    p.player.health.hp > 0,
                    p.killer.map(|k| k.0),
                    p.team,
                )
            })
            .chain(bots.iter().map(|b| {
                (
                    b.id,
                    None,
                    true,
                    b.player.health.hp > 0,
                    b.killer.map(|k| k.0),
                    b.team,
                )
            }));
        let mut tally = [0; 2];
        let ended = deaths(&scores, roster.clone());
        if let Some(g) = game.as_mut().filter(|g| g.phase == Phase::Live) {
            for &(victim, _) in &ended {
                if let Some((_, Some(team), feet)) = peers
                    .iter()
                    .map(|p| (p.id, p.team, p.player.feet))
                    .chain(bots.iter().map(|b| (b.id, b.team, b.player.feet)))
                    .find(|(id, _, _)| *id == victim)
                {
                    g.last_loss[team.index()] = Some((tick, feet));
                }
            }
        }
        credit_headshots(&mut scores, &ended, &events);
        credit_assists(&mut scores, &ended, &mut combat.damage);
        let changed = update_scores(&mut scores, roster, &mut tally);
        restat |= credit_stats(&mut scores, fired.into_iter(), &std::mem::take(&mut dealt));
        // A single comparison avoids rebuilding private rows for every recipient every tick.
        let supplies: Vec<_> = peers
            .iter()
            .map(|p| (p.team, Supplies::of(p.id, &p.player)))
            .chain(bots.iter().map(|b| (b.team, Supplies::of(b.id, &b.player))))
            .collect();
        if supplies != previous_supplies {
            for peer in &mut peers {
                let rows = supplies
                    .iter()
                    .filter(|(team, row)| {
                        row.id == peer.id || (peer.team.is_some() && peer.team == *team)
                    })
                    .map(|(_, row)| *row)
                    .collect();
                let _ = peer.wire.send(&transport::Reply::Supplies(rows));
            }
            previous_supplies = supplies;
        }
        let kit_label = |player: &Player| {
            if player.role == UnitRole::Grenadier && !player.rocketeer() {
                crate::sim::GRENADIER_RIFLE_LABEL
            } else {
                player.rifle.specs().label
            }
        };
        let details = peers
            .iter()
            .map(|p| (p.id, kit_label(&p.player), p.finish, p.ping))
            .chain(
                bots.iter()
                    .map(|b| (b.id, kit_label(&b.player), RifleFinish::Factory, None)),
            );
        let detailed = refresh_details(&mut scores, details);
        // Every shot changes someone's accuracy: send those changes a few
        // times a second, not every tick.
        let stats_due = restat && tick % 16 == 0;
        kill_view::relay(&mut peers, tick);
        if changed || detailed || std::mem::take(&mut rescore) || stats_due {
            restat = false;
            let weapon = |id| {
                peers
                    .iter()
                    .map(|p| (p.id, &p.player))
                    .chain(bots.iter().map(|b| (b.id, &b.player)))
                    .find(|(shooter, _)| *shooter == id)
                    .map(|(_, player)| player.arm().specs().label)
            };
            let feed: Vec<_> = ended
                .into_iter()
                .filter_map(|death| kill(&scores, death, &events, weapon, &chosen))
                .map(transport::Reply::Kill)
                .collect();
            let mut requested = Vec::new();
            for row in &feed {
                if let transport::Reply::Kill(k) = row
                    && let Some(killer) = &k.killer
                    && killer.id != k.victim.id
                    && let Some(v) = peers.iter_mut().find(|p| p.id == k.victim.id)
                {
                    v.permit = Some(kill_view::Permit::new(killer.id, tick));
                    if !requested.contains(&killer.id) {
                        requested.push(killer.id);
                        peers.retain_mut(|p| {
                            p.id != killer.id
                                || p.wire.send(&transport::Reply::Capture(tick)).is_ok()
                        });
                    }
                }
                if game_log::server()
                    && let transport::Reply::Kill(kill) = row
                {
                    game_log::emit(game_log::Tag::Kill, &game_log::kill(kill));
                }
                peers.retain_mut(|p| p.wire.send(row).is_ok());
            }
            let board = transport::Reply::Scores(scores.clone());
            peers.retain_mut(|p| p.wire.send(&board).is_ok());
        }
        if let Some(g) = &mut game {
            g.freeze = freeze;
            g.respawns = respawns;
            if g.phase == Phase::Live && !g.round_based() {
                for (score, change) in g.score.iter_mut().zip(tally) {
                    *score += change;
                }
            }
            let mut sizes = [0; 2];
            let mut living = [0; 2];
            let mut in_zone = [0; 2];
            for (id, team, alive, feet) in peers
                .iter()
                .map(|p| (p.id, p.team, p.player.health.hp > 0, p.player.feet))
                .chain(
                    bots.iter()
                        .map(|b| (b.id, b.team, b.player.health.hp > 0, b.player.feet)),
                )
            {
                if let Some(side) = team {
                    sizes[side.index()] += 1;
                    if alive || combat.respawns.left(limit, id, team) != Some(0) {
                        living[side.index()] += 1;
                    }
                    if in_capture_zone(feet, alive) {
                        in_zone[side.index()] += 1;
                    }
                }
            }
            if g.snd && peers.iter().any(|p| p.ack >= 128) {
                for bot in &mut bots {
                    if let Some(msg) = g.bot_site_action(tick, bot) {
                        let notice = transport::Reply::Notice(msg);
                        peers.retain_mut(|p| p.wire.send(&notice).is_ok());
                    }
                }
            }
            // Bots alone never start a match.
            if peers.is_empty() {
                sizes = [0; 2];
                living = [0; 2];
                in_zone = [0; 2];
            }
            let finishing = matches!(g.phase, Phase::Over(_));
            if let Some(phase) = g.advance_with_living(tick, sizes, living, in_zone) {
                println!("match {phase:?} {:?}", g.score);
                // The results have shown: on to the rotation's next map (#335).
                if finishing
                    && phase == Phase::Warmup
                    && let Some(slug) = next_in_rotation(rotation, &current_slug)
                {
                    match load_map_switch(slug.to_owned()) {
                        Ok(switch) => switch_to = Some(switch),
                        Err(e) => eprintln!("map rotation: {e}"),
                    }
                }
                if game_log::server() {
                    game_log::emit(game_log::Tag::Server, &g.announcement());
                }
                let notice = transport::Reply::Notice(g.announcement());
                peers.retain_mut(|p| p.wire.send(&notice).is_ok());
                if phase == Phase::Live {
                    for p in &mut peers {
                        p.ready = false;
                    }
                    start_match(
                        &mut peers,
                        &mut bots,
                        &mut scores,
                        &mut map,
                        &mut combat,
                        tick,
                    );
                    rescore = true;
                }
            }
            let state = g.state(tick);
            if announced != Some(state) {
                if game_log::server()
                    && let Some(text) = game_log::match_change(logged, &state)
                {
                    game_log::emit(game_log::Tag::Match, &text);
                }
                logged = Some(game_log::headline(&state));
                announced = Some(state);
                let reply = transport::Reply::Match(state);
                peers.retain_mut(|p| p.wire.send(&reply).is_ok());
            }
        } else {
            // With limited respawns the last one up wins. Leave the result
            // on screen for a moment, as between rounds.
            if !last_standing && !peers.is_empty() {
                let soldiers: Vec<_> = peers
                    .iter()
                    .map(|p| (p.id, p.player.health.hp > 0))
                    .chain(bots.iter().map(|b| (b.id, b.player.health.hp > 0)))
                    .map(|(id, up)| (id, up || combat.respawns.left(limit, id, None) != Some(0)))
                    .collect();
                if let Some(result) = last_one_standing(&soldiers, &scores) {
                    println!("{result}");
                    let notice = transport::Reply::Notice(result);
                    peers.retain_mut(|p| p.wire.send(&notice).is_ok());
                    last_standing = true;
                    deathmatch_until = Some(tick + ELIMINATION_RESET_TICKS);
                }
            }
            // Deathmatch: when time runs out, name the winner and start a
            // fresh match on the same map (#360).
            if deathmatch_until.is_some_and(|until| tick >= until) {
                if !std::mem::take(&mut last_standing) {
                    let result = deathmatch_result(&scores);
                    println!("{result}");
                    let notice = transport::Reply::Notice(result);
                    peers.retain_mut(|p| p.wire.send(&notice).is_ok());
                }
                start_match(
                    &mut peers,
                    &mut bots,
                    &mut scores,
                    &mut map,
                    &mut combat,
                    tick,
                );
                rescore = true;
                deathmatch_until = deathmatch_end(time_limit, tick);
            }
            let state = Match {
                respawns: respawns != Respawns::None,
                ..deathmatch_state(deathmatch_until, tick)
            };
            if announced != Some(state) {
                announced = Some(state);
                let reply = transport::Reply::Match(state);
                peers.retain_mut(|p| p.wire.send(&reply).is_ok());
            }
        }
        let poses = poses(&peers, &bots);
        let soldiers: Vec<_> = peers
            .iter()
            .filter(|p| !p.player.noclip)
            .map(|p| (p.id, p.team, &p.player))
            .chain(bots.iter().map(|b| (b.id, b.team, &b.player)))
            .collect();
        let shown: Vec<_> = peers
            .iter()
            .map(|p| {
                // Withheld here, so no client can show what the mode hides.
                let contacts = if enemy_map.sensors() {
                    sensor_contacts(&combat.sensors, p.id, p.team, soldiers.iter().copied())
                } else {
                    vec![]
                };
                let (near, ours) = sent_sensors(&combat.sensors, p.id, p.team, p.player.feet);
                (near, ours, contacts)
            })
            .collect();
        drop(soldiers);
        let doors = map.door_states();
        let mut shown = shown.into_iter();
        peers.retain_mut(|p| {
            let (sensors, ours, contacts) = shown.next().unwrap_or_default();
            let state = Snapshot {
                key: p.route.key,
                targets: map.2,
                tick,
                id: p.id,
                ack: p.ack,
                player: p.player.clone(),
                others: poses.iter().copied().filter(|v| v.id != p.id).collect(),
                events: events.clone(),
                grenades: grenades.clone(),
                blasts: recent.clone(),
                smokes: combat.smokes.clone(),
                sensors,
                ours,
                contacts,
                doors: doors.clone(),
            };
            let result = p.route.send(udp.as_ref(), &mut p.wire, state);
            if let Some(t) = &mut trace {
                t.sent(p, result.as_ref().copied().unwrap_or("error"));
            }
            result.is_ok()
        });
        // Let a retiring connection release its slot before admitting its replacement.
        if waiting.is_none()
            && let Ok((socket, _)) = listener.accept()
            && let Ok(wire) = Wire::new(socket)
        {
            match &mut door {
                Some(door) => {
                    closing.extend(door.knock(wire).map(|wire| (wire, Instant::now())));
                }
                None => waiting = Some((wire, tick)),
            }
        }
        if waiting.is_none()
            && let Some(door) = &mut door
        {
            waiting = door.admit(&mut closing).map(|wire| (wire, tick));
        }
        if let Some((mut wire, arrived)) = waiting.take() {
            let taken = bots.len() + peers.len() + joining.len();
            if let Some(slot) = (0..MAX_PLAYERS).find(|s| {
                taken < seats
                    && !bots.iter().any(|b| bot_seat(b.index) == *s)
                    && !peers.iter().any(|p| p.slot == *s)
                    && !joining.iter().any(|p| p.slot == *s)
            }) {
                if wire
                    .send(&transport::Reply::Welcome(level, slot as u8, revision))
                    .is_ok()
                {
                    joining.push(map_join::Joining::new(wire, slot));
                }
            } else if tick - arrived < 16 {
                waiting = Some((wire, arrived));
            } else {
                // Tell the excess player why before closing.
                let full = format!("The server is full ({seats}/{seats} players).");
                let _ = wire.send(&transport::Reply::Notice(full));
            }
        }
        if let Some(beacon) = &mut beacon {
            let mode = game
                .as_ref()
                .map_or(GameMode::Deathmatch, |g| g.state(tick).mode);
            beacon.answer(bots.len() + peers.len(), &current_slug, mode);
        }
        // A downloading player reserves a slot but cannot be shot or spawn
        // until its client has validated the exact layout used for simulation.
        for i in (0..joining.len()).rev() {
            match joining[i].advance(&bytes, revision, &art, active_scene.as_ref(), &mut tickets) {
                Ok(false) => continue,
                Err(_) => {
                    joining.swap_remove(i);
                    continue;
                }
                Ok(true) => {}
            }
            let mut pending = joining.swap_remove(i);
            let peer_ip = pending.wire.socket.peer_addr().ok().map(|a| a.ip());
            let proved = pending.identity.take();
            let mut session = pending.returning.take().unwrap_or_else(|| {
                id += 1;
                Session {
                    id,
                    name: None,
                    admin: local_admins && peer_ip.is_some_and(|ip| ip.is_loopback()),
                    password_verified: false,
                    failed_logins: 0,
                    throttle: default(),
                    team: None,
                }
            });
            let lobby_admin = proved.as_ref().is_some_and(|(_, admin)| *admin);
            if let Some((name, admin)) = proved
                && session.name.is_none()
            {
                session.name = Some(name);
                session.admin |= admin;
            }
            if pending.previous.is_some() {
                pending.returning = Some(session);
                joining.extend(pending.switch(&current_slug, level));
                continue;
            }
            let slot = pending.slot;
            let mut wire = pending.wire;
            let Session {
                id,
                name: restored_name,
                admin,
                password_verified,
                failed_logins,
                throttle,
                team: restored_team,
            } = session;
            if let Some(ref name) = restored_name {
                let _ = wire.send(&transport::Reply::Identity(name.clone()));
            }
            if lobby_admin {
                let _ = wire.send(&transport::Reply::Notice(LOBBY_ADMIN.into()));
            }
            if let Some(hosting) = hosting
                && peer_ip.is_some_and(|ip| ip.is_loopback())
            {
                let _ = wire.send(&transport::Reply::Notice(hosting.welcome()));
            }
            let mut player = level.spawn(slot);
            let team = game.as_ref().map(|_| {
                restored_team.unwrap_or_else(|| {
                    let members = peers
                        .iter()
                        .filter_map(|p| p.team.map(|t| (t, true)))
                        .chain(bots.iter().filter_map(|b| b.team.map(|t| (t, false))));
                    smaller_team(members, true)
                })
            });
            // Seats share the map's few spawns, so step off a taken one.
            let occupied = alive_feet(&peers, &bots);
            if (team.is_some() || crowded(player.feet, &occupied))
                && let Some(feet) =
                    respawn_site(&map, player.feet, player.feet, &occupied, None, team)
            {
                player.feet = feet;
            }
            player.health.shield = spawn_protection_ticks();
            if team.is_some() {
                // Everyone hears the match state again, the newcomer included.
                announced = None;
            }
            let yaw = player.yaw;
            peers.push(Peer {
                finish: default(),
                stats: None,
                name: restored_name,
                admin,
                told_admin: (false, false),
                password_verified,
                owe_maps: true,
                told_iff: None,
                told_enemy_map: None,
                told_respawns: None,
                told_tuning: None,
                told_panes: None,
                told_spins: None,
                clips: vec![],
                permit: None,
                told_environment: None,
                failed_logins,
                throttle,
                message: None,
                commands: Vec::new(),
                edit: None,
                editing: false,
                catch_up,
                credit: 0,
                backlog_ticks: 0,
                recovery_grace: 0,
                spawn_feet: player.feet,
                route: transport::Route::new()?,
                queue: default(),
                wire,
                id,
                slot,
                player,
                ack: 0,
                killer: None,
                idle_ticks: 0,
                down_since: None,
                held: Input { yaw, ..default() },
                shown: None,
                frag: None,
                launch: None,
                rocket: None,
                deploy: None,
                mark: None,
                marks_sent: vec![],
                use_door: false,
                team,
                allow_respawn: true,
                frozen: false,
                ready: false,
                ping: None,
            });
            println!("join {id} {team:?}");
        }
    }
}

#[cfg(feature = "client")]
#[path = "demo.rs"]
pub mod demo;
#[path = "net_trace.rs"]
mod net_trace;
#[cfg(feature = "client")]
pub use map_join::{Progress, Stage};
#[cfg(feature = "client")]
pub use prediction::{Client, Last3};
#[cfg(feature = "client")]
mod prediction {
    use super::*;
    use std::collections::VecDeque;

    /// Tries to follow the server to a new map before giving up (#183).
    const SWITCH_ATTEMPTS: u8 = 3;
    /// Wait before the next try, multiplied by the failures so far.
    const SWITCH_BACKOFF: Duration = Duration::from_secs(1);

    /// The mean of the last three samples (#135): quick enough to follow a
    /// change, steady enough to read.
    #[derive(Clone, Copy, Debug, Default)]
    pub struct Last3 {
        samples: [f32; 3],
        len: usize,
        next: usize,
    }

    impl Last3 {
        pub fn push(&mut self, sample: f32) {
            self.samples[self.next] = sample;
            self.next = (self.next + 1) % 3;
            self.len = (self.len + 1).min(3);
        }
        pub fn mean(&self) -> Option<f32> {
            (self.len > 0).then(|| self.samples[..self.len].iter().sum::<f32>() / self.len as f32)
        }
    }

    #[derive(Resource)]
    pub struct Client {
        file: maps::MapFile,
        revision: [u8; 32],
        pub level: Level,
        pub slot: usize,
        channel: transport::Channel,
        pub latency_ms: u64,
        /// The password or join code this server asked for, to rejoin with.
        secret: Option<String>,
        authoritative_tick: u64,
        // The download worker exclusively owns the stream during a switch.
        wire: Option<Wire>,
        address: String,
        retry: Option<std::thread::JoinHandle<io::Result<Self>>>,
        /// How far the reconnection in `retry` has got (#183).
        retry_progress: std::sync::Arc<std::sync::Mutex<Progress>>,
        /// Failed attempts to follow the server to a new map, and when to
        /// try again.
        switch_failures: u8,
        retry_at: Option<Instant>,
        pub id: u64,
        pub(super) seq: u64,
        pending: VecDeque<(Input, Instant)>,
        pub others: Vec<Pose>,
        pub tick: u64,
        pub last_event: u64,
        pub trace: Option<net_trace::Trace>,
        pub correction: f32,
        pub shift: Vec3,
        pub playback: crate::playback::Playback,
        /// Recent poses and shots, for the killcam (#252).
        pub recording: crate::playback::Recording,
        pub predicted_fire: bool,
        /// Whether the newest input the server acknowledged asked for noclip
        /// (#616). The snapshot leaves `Player::noclip` out, so the client
        /// restores it from this and its admin grant, as the server does.
        acked_noclip: bool,
        /// The shot this tick's input fired, by its input sequence, so the
        /// game can draw it as it leaves the rifle (#206).
        pub predicted_shot: Option<(u64, Shot)>,
        pub predicted_ids: VecDeque<u64>,
        /// Frag grenades from the latest snapshot.
        pub grenades: Vec<Vec3>,
        /// Which of `grenades` are smoke grenades (#777).
        pub smoking: Vec<bool>,
        /// Frag explosions first seen in the last update.
        pub blasts: Vec<Vec3>,
        /// Smoke clouds from the latest snapshot.
        pub smokes: Vec<Smoke>,
        /// Motion sensors near the player from the latest snapshot (#209).
        pub sensors: Vec<Vec3>,
        /// Those of them that are the player's or their team's (#359).
        pub own_sensors: Vec<Vec3>,
        /// Enemies this player's side's sensors pick up.
        pub contacts: Vec<Contact>,
        /// The player's and their team's binocular marks (#680).
        pub marks: Vec<Vec3>,
        last_blast: u64,
        /// Smoothed time for an input to come back acknowledged, in ms.
        /// Recent input-ack round trips, in milliseconds.
        rtt: Last3,
        ping_sent: Option<Instant>,
        // The UDP snapshot can acknowledge an input before its reliable
        // shot event arrives, so keep fire timing separate from replay.
        fire_times: VecDeque<(u64, Instant)>,
        pub confirmation: Option<(u64, f32)>,
        pub error: Option<String>,
        /// The match being recorded to disk, if any (#255).
        recorder: Option<crate::replay::Recorder>,
        /// When the newest kill already recorded arrived.
        recorded_kill: Option<Instant>,
        /// The demo being recorded, if any.
        demo: Option<demo::Recorder>,
        /// The demo this session plays instead of a connection.
        play: Option<Play>,
        /// Whether the server has been asked to put this player in the world.
        spawned: bool,
        /// Wait for [`Client::spawn`] instead of spawning on the first
        /// update, so the game can build the map first (#183).
        hold: bool,
    }

    /// An encoded snapshot and messages that set up a session.
    type Standing = (Option<Vec<u8>>, Vec<Vec<u8>>);

    struct Play {
        demo: demo::Demo,
        /// Ticks played so far.
        next: u64,
        /// When the demo's first tick is taken to have been.
        epoch: Instant,
        /// A chunk's opening snapshot and messages, for its first tick.
        opening: Option<Standing>,
        error: Option<String>,
    }

    impl Play {
        fn now(&self) -> Instant {
            self.epoch + Duration::from_secs_f64(self.next as f64 * f64::from(DT))
        }

        /// The next tick, or `None` at the end or where the file is damaged.
        fn step(&mut self) -> Option<demo::Tick> {
            let mut tick = match self.demo.tick(self.next) {
                Ok(tick) => tick?,
                Err(e) => {
                    self.error = Some(e.to_string());
                    return None;
                }
            };
            if let Some((frame, replies)) = self.opening.take() {
                tick.frames.splice(0..0, frame);
                tick.replies.splice(0..0, replies);
            }
            self.next += 1;
            Some(tick)
        }
    }

    /// Chunks played unseen before the moment skipped to, so that the
    /// killcam and the kill feed know what just happened.
    const LEAD_CHUNKS: usize = 2;

    impl Client {
        pub fn world(&self) -> (Range, Player) {
            let mut world = self
                .file
                .to_range(self.level)
                .expect("validated session map");
            world.4 = Some(self.revision);
            let spawn = &self.file.spawns[self.slot % self.file.spawns.len()];
            (
                world,
                Player {
                    feet: vec3(spawn.pos[0], 0., spawn.pos[1]),
                    yaw: spawn.yaw,
                    ..default()
                },
            )
        }
        #[cfg(test)]
        pub fn connect(address: &str) -> io::Result<Self> {
            Self::with_latency(address, 0)
        }
        /// Snapshots rebuilt from deltas, and deltas dropped for a missing baseline or bad check.
        pub fn snapshot_deltas(&self) -> (u64, u64) {
            (self.channel.deltas, self.channel.delta_misses)
        }
        pub fn with_latency(address: &str, latency_ms: u64) -> io::Result<Self> {
            Self::join(address, latency_ms, None, |_| {})
        }
        /// Joins and enters the world at once.
        pub fn join(
            address: &str,
            latency_ms: u64,
            secret: Option<String>,
            progress: impl FnMut(Progress),
        ) -> io::Result<Self> {
            Self::join_at(address, latency_ms, secret, false, progress)
        }
        /// Joins, but stays out of the world until [`Client::spawn`], so
        /// the game can build the map first. Reconnections and map switches
        /// of this connection wait the same way (#183).
        pub fn join_held(
            address: &str,
            latency_ms: u64,
            secret: Option<String>,
            progress: impl FnMut(Progress),
        ) -> io::Result<Self> {
            Self::join_at(address, latency_ms, secret, true, progress)
        }
        fn join_at(
            address: &str,
            latency_ms: u64,
            secret: Option<String>,
            hold: bool,
            mut progress: impl FnMut(Progress),
        ) -> io::Result<Self> {
            progress(Progress::default());
            let wire = Wire::new(TcpStream::connect(address)?)?;
            Self::join_on(wire, address, latency_ms, secret, hold, progress)
        }

        fn join_on(
            mut wire: Wire,
            address: &str,
            latency_ms: u64,
            secret: Option<String>,
            hold: bool,
            progress: impl FnMut(Progress),
        ) -> io::Result<Self> {
            let mut channel = transport::Channel::open(wire.socket.peer_addr()?, latency_ms);
            let (level, slot, server_revision) = channel.welcome(&mut wire, secret.as_deref())?;
            let file = map_join::prepare(&mut wire, level, server_revision, progress)?;
            if !hold {
                wire.send(&transport::Request::Spawn)?;
            }
            Ok(Self {
                latency_ms,
                secret,
                wire: Some(wire),
                address: address.into(),
                trace: net_trace::Trace::open(level, latency_ms),
                spawned: !hold,
                hold,
                ..Self::fresh(file, (level, slot, server_revision), channel)
            })
        }

        /// A session on `file` that has heard nothing yet.
        fn fresh(
            file: maps::MapFile,
            (level, slot, revision): (Level, usize, [u8; 32]),
            channel: transport::Channel,
        ) -> Self {
            Self {
                file,
                revision,
                level,
                slot,
                latency_ms: 0,
                secret: None,
                channel,
                authoritative_tick: 0,
                wire: None,
                address: String::new(),
                retry: None,
                retry_progress: default(),
                switch_failures: 0,
                retry_at: None,
                id: 0,
                seq: 0,
                pending: default(),
                others: vec![],
                tick: 0,
                last_event: 0,
                trace: None,
                correction: 0.,
                shift: Vec3::ZERO,
                playback: default(),
                recording: default(),
                predicted_fire: false,
                acked_noclip: false,
                predicted_shot: None,
                predicted_ids: default(),
                grenades: vec![],
                smoking: vec![],
                blasts: vec![],
                smokes: vec![],
                sensors: vec![],
                own_sensors: vec![],
                contacts: vec![],
                marks: vec![],
                last_blast: 0,
                rtt: Last3::default(),
                ping_sent: None,
                fire_times: default(),
                confirmation: None,
                error: None,
                recorder: None,
                recorded_kill: None,
                demo: None,
                play: None,
                spawned: true,
                hold: false,
            }
        }

        /// Now, or the time in the demo being played: what the HUD ages by.
        pub fn clock(&self) -> Instant {
            self.channel.now()
        }

        /// Whether the map is loaded but the player is not in the world yet.
        pub fn loading(&self) -> bool {
            self.wire.is_some() && !self.spawned
        }
        /// The revision of the map this connection plays.
        pub fn revision(&self) -> [u8; 32] {
            self.revision
        }
        /// Asks the server to put this player in the world. The server has
        /// waited without reading this connection, so restart its clock.
        pub fn spawn(&mut self) -> io::Result<()> {
            let Some(wire) = &mut self.wire else {
                return Ok(());
            };
            if !self.spawned {
                self.spawned = true;
                wire.last_read = Instant::now();
                wire.send(&transport::Request::Spawn)?;
            }
            Ok(())
        }

        /// Starts recording a demo of this player's own game to `dir`.
        pub fn start_demo(
            &mut self,
            dir: &std::path::Path,
            game_version: &str,
        ) -> io::Result<std::path::PathBuf> {
            let header = demo::Header {
                about: self.about(game_version),
                level: self.level,
                slot: self.slot as u8,
                revision: self.revision,
            };
            let map = serde_json::to_vec(&self.file).map_err(io::Error::other)?;
            let recorder = demo::Recorder::create(dir, header, map)?;
            let path = recorder.path().to_path_buf();
            self.demo = Some(recorder);
            Ok(path)
        }
        /// Stops recording the demo and returns where it is.
        pub fn stop_demo(&mut self) -> Option<io::Result<std::path::PathBuf>> {
            self.channel.kept = None;
            self.demo.take().map(demo::Recorder::finish)
        }
        pub fn recording_demo(&self) -> bool {
            self.demo.is_some()
        }
        /// The player's own state for the coming tick of the demo.
        pub fn sit(&mut self, seat: demo::Seat) {
            if let Some(demo) = &mut self.demo {
                demo.sit(seat);
            }
        }
        /// The aim on this drawn frame, for the demo.
        pub fn note_look(&mut self, overstep: f32, aim: Vec2) {
            if let Some(demo) = &mut self.demo
                && let Err(e) = demo.look(overstep, aim)
            {
                self.end_demo(&format!("Demo stopped: {e}"));
            }
        }
        /// Closes the demo file early and says why.
        fn end_demo(&mut self, why: &str) {
            if let Some(result) = self.stop_demo() {
                let why = match result {
                    Ok(_) => why.to_owned(),
                    Err(e) => format!("{why} The demo could not be saved: {e}"),
                };
                self.channel.log.notice(why);
            }
        }
        /// Everything a new session needs to carry on from here.
        fn opening(&self, p: &Player, map: &Range, seat: demo::Seat) -> demo::Opening {
            demo::Opening {
                player: p.clone(),
                steps: p.steps,
                seat,
                seq: self.seq,
                pending: self.pending.iter().map(|(input, _)| *input).collect(),
                noclip: self.acked_noclip,
                last_event: self.last_event,
                last_blast: self.last_blast,
                frame: self.channel.newest(),
                replies: self.channel.standing(map),
            }
        }

        /// Opens a demo at its start, with its map and the player.
        pub fn play_demo(mut demo: demo::Demo) -> io::Result<(Self, Range, Player, demo::Seat)> {
            let file = demo.map().map_err(io::Error::other)?;
            let header = &demo.header;
            let place = (header.level, header.slot as usize, header.revision);
            let mut session = Self::fresh(file, place, Default::default());
            session.play = Some(Play {
                demo,
                next: 0,
                epoch: Instant::now(),
                opening: None,
                error: None,
            });
            if session.file.spawns.is_empty() {
                return Err(io::Error::other("the demo's map has no spawns"));
            }
            let mut map = session
                .file
                .to_range(session.level)
                .map_err(io::Error::other)?;
            map.4 = Some(session.revision);
            let mut p = Player::default();
            let seat = session.seek_demo(0, &mut p, &mut map)?;
            Ok((session, map, p, seat))
        }
        /// Carries on from `tick` of the demo. Starts from an earlier chunk
        /// and plays the ticks between without showing them. Returns the
        /// player's own state there.
        pub fn seek_demo(
            &mut self,
            tick: u64,
            p: &mut Player,
            map: &mut Range,
        ) -> io::Result<demo::Seat> {
            let Some(mut play) = self.play.take() else {
                return Err(io::Error::other("no demo is playing"));
            };
            let tick = tick.min(play.demo.len());
            let index = play.demo.index(tick).saturating_sub(LEAD_CHUNKS);
            let (first, chunk) = play.demo.chunk(index).map_err(io::Error::other)?;
            let opening = chunk.opening.clone();
            play.next = first;
            play.error = None;
            play.opening = Some((opening.frame, opening.replies));
            let place = (self.level, self.slot, self.revision);
            *self = Self::fresh(
                std::mem::take(&mut self.file),
                place,
                transport::Channel::default(),
            );
            self.playback = crate::playback::Playback::since(play.epoch);
            self.channel.set_clock(play.now());
            let now = self.channel.now();
            self.pending = opening.pending.into_iter().map(|i| (i, now)).collect();
            self.seq = opening.seq;
            self.acked_noclip = opening.noclip;
            self.last_event = opening.last_event;
            self.last_blast = opening.last_blast;
            self.play = Some(play);
            *p = opening.player;
            p.steps = opening.steps;
            let mut seat = opening.seat;
            while self.demo_ticks().is_some_and(|(next, _)| next < tick) {
                seat = self.demo_seat().unwrap_or(seat);
                self.update(Input::default(), p, map)?;
                if self.demo_error().is_some() {
                    break;
                }
            }
            Ok(seat)
        }
        /// Ticks played and ticks in all, while this session plays a demo.
        pub fn demo_ticks(&self) -> Option<(u64, u64)> {
            self.play.as_ref().map(|p| (p.next, p.demo.len()))
        }
        pub fn demo_about(&self) -> Option<&crate::replay::Header> {
            self.play.as_ref().map(|p| &p.demo.header.about)
        }
        /// Why the demo cannot be played further.
        pub fn demo_error(&self) -> Option<&str> {
            self.play.as_ref()?.error.as_deref()
        }
        /// The player's own state for the coming tick, if it changes there.
        pub fn demo_seat(&mut self) -> Option<demo::Seat> {
            let play = self.play.as_mut()?;
            play.demo.seat(play.next)
        }
        /// Where the player aimed, `overstep` of a tick past the last one.
        pub fn demo_look(&mut self, overstep: f32) -> Option<Vec2> {
            let play = self.play.as_mut()?;
            play.demo.look(play.next as f64 + f64::from(overstep))
        }
        fn about(&self, game_version: &str) -> crate::replay::Header {
            crate::replay::Header {
                game_version: game_version.into(),
                // The map's own name: a custom map shares Castle's slot (#746).
                map: crate::replay::map_name(&self.file.id),
                mode: self.game().map(|g| g.mode).unwrap_or_default(),
                started: std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |d| d.as_secs()),
                me: self.id,
            }
        }
        /// Starts recording what this client sees to a new replay file in
        /// `dir` (#255). Kills already in the feed are left out.
        pub fn record_to(
            &mut self,
            dir: &std::path::Path,
            game_version: &str,
        ) -> io::Result<std::path::PathBuf> {
            let header = self.about(game_version);
            let recorder = crate::replay::Recorder::create(dir, header)?;
            let path = recorder.path().to_path_buf();
            // Players never get Castle-slot maps with the game, and the map
            // cache keeps one of them, so keep this one beside the recording.
            if self.level == Level::Castle {
                let json = serde_json::to_vec(&self.file).map_err(io::Error::other)?;
                crate::net::map_cache::write_atomic(&crate::replay::map_path(&path), &json)?;
            }
            self.recorded_kill = self.kills().last().map(|(at, _)| *at);
            self.recorder = Some(recorder);
            Ok(path)
        }
        /// Stops recording and closes the file, returning where it is.
        pub fn stop_recording(&mut self) -> Option<io::Result<std::path::PathBuf>> {
            self.recorder.take().map(crate::replay::Recorder::finish)
        }
        /// Grenade sounds received during the latest network update.
        pub fn grenade_cues(&self) -> &[GrenadeCue] {
            &self.channel.cues
        }
        /// The file being recorded to, if any.
        pub fn recording(&self) -> Option<&std::path::Path> {
            self.recorder.as_ref().map(|r| r.path())
        }
        /// Adds this tick to the recording. A recording stops when the
        /// server moves to another map, or when the file cannot be written.
        fn record(&mut self, p: &Player, map: &Range, events: &[Event]) {
            let Some(recorder) = &mut self.recorder else {
                return;
            };
            // Two custom maps share a slot, so compare the maps' names (#746).
            if recorder.header().map != crate::replay::map_name(&self.file.id) {
                self.stop_recording();
                return;
            }
            let since = self.recorded_kill;
            let kills: Vec<Kill> = self
                .channel
                .kills
                .iter()
                .filter(|(at, _)| since.is_none_or(|s| *at > s))
                .map(|(_, k)| k.clone())
                .collect();
            if let Some((at, _)) = self.channel.kills.last() {
                self.recorded_kill = Some(*at);
            }
            let mut poses = vec![Pose::of(self.id, p)];
            poses.extend(self.others.iter().copied());
            let frame = crate::replay::Frame {
                tick: self.authoritative_tick,
                world: crate::replay::WorldState {
                    environment: Some(self.channel.environment),
                    sensors: self.sensors.clone(),
                },
                poses,
                events: events.to_vec(),
                kills,
                grenades: self.grenades.clone(),
                cues: self.channel.cues.clone(),
                blasts: self.blasts.clone(),
                smokes: self.smokes.clone(),
                doors: map.door_states(),
                panes: map.pane_states(),
                game: self.channel.game,
                scores: Some(self.channel.scores.clone()),
            };
            if let Err(e) = recorder.record(frame) {
                self.recorder = None;
                self.chat_log().notice(format!("Recording stopped: {e}"));
            }
        }
        pub fn identify(&mut self, ticket: String) -> io::Result<()> {
            let Some(wire) = &mut self.wire else {
                return Err(io::Error::other("switching maps"));
            };
            self.channel.lobby = !ticket.starts_with("name:");
            wire.send(&transport::Request::Identify(ticket))
        }
        /// Whether this connection joined through a signed-in lobby account.
        pub fn lobby_account(&self) -> bool {
            self.channel.lobby
        }
        pub fn supplies(&self) -> &[Supplies] {
            &self.channel.supplies
        }
        pub fn scores(&self) -> &[Score] {
            &self.channel.scores
        }
        pub fn verified_name(&self) -> Option<&str> {
            self.channel.name.as_deref()
        }
        /// The team match, or `None` on a free-for-all server.
        pub fn game(&self) -> Option<Match> {
            self.channel.game
        }
        /// Seconds left on a timed deathmatch (#360).
        pub fn deathmatch_clock(&self) -> Option<u32> {
            self.channel.deathmatch_clock
        }
        pub fn team(&self, id: u64) -> Option<Team> {
            self.channel.scores.iter().find(|r| r.id == id)?.team
        }
        pub fn display_name(&self) -> String {
            self.channel
                .name
                .clone()
                .unwrap_or_else(|| format!("Guest P{}", self.id))
        }
        pub fn say(&mut self, text: String) {
            let Some(wire) = &mut self.wire else {
                return;
            };
            if let Err(e) = self.channel.reliable(wire, transport::Request::Chat(text)) {
                self.error = Some(e.to_string());
            }
        }
        /// When the client saw this player go down, if they are down.
        pub fn down_since(&self, id: u64) -> Option<Instant> {
            self.channel
                .downed
                .iter()
                .find(|(down, _)| *down == id)
                .map(|(_, at)| *at)
        }
        /// Hide labels until the server supplies its policy.
        pub fn iff(&self) -> Iff {
            self.channel.iff.unwrap_or(Iff::Off)
        }
        /// The respawn rule an admin set on the server.
        pub fn respawns(&self) -> Respawns {
            self.channel.respawns
        }
        /// How often this player may still come back in the running round or
        /// match, `None` for no limit.
        pub fn respawns_left(&self) -> Option<u8> {
            self.channel.respawns_left
        }
        /// Which enemies the server lets the minimap show.
        pub fn enemy_map(&self) -> radar::EnemyMap {
            self.channel.enemy_map
        }
        /// The speeds and distances the server has in force.
        pub fn tuning(&self) -> Tuning {
            self.channel.tuning
        }
        /// Whether this player's ammunition and utility never run out.
        pub fn endless(&self) -> bool {
            self.channel.endless
        }
        /// The server tick of the latest authoritative world snapshot.
        pub fn snapshot_tick(&self) -> u64 {
            self.authoritative_tick
        }
        /// The time of day and weather the server set (#491).
        pub fn environment(&self) -> crate::weather::Environment {
            self.channel.environment
        }
        /// Whether the server lets this client use the admin controls.
        pub fn editing(&self) -> bool {
            self.admin() && self.channel.editing && self.error.is_none()
        }
        /// Queue the request. The map switch notice confirms acceptance.
        pub fn restart_live_map(&mut self) -> Result<(), String> {
            if !self.editing() {
                return Err("Join as an admin and enable editing first".into());
            }
            self.say(format!("/edit restart {}", short_revision(&self.revision)));
            self.error.clone().map_or(Ok(()), Err)
        }
        pub fn save_live_map(&mut self) {
            self.channel.save_result = None;
            self.say(format!("/edit save {}", short_revision(&self.revision)));
        }
        pub fn take_save_result(&mut self) -> Option<String> {
            self.channel.save_result.take()
        }
        pub fn edit_error(&mut self) -> Option<String> {
            self.channel.edit_error.take()
        }
        /// Edits applied since the last call: their editor and timeline step.
        pub fn take_edits(&mut self) -> Vec<(u64, i8)> {
            std::mem::take(&mut self.channel.landed)
        }
        pub fn player_name(&self, id: u64) -> String {
            self.channel
                .scores
                .iter()
                .find(|s| s.id == id)
                .map_or_else(|| format!("P{id}"), |s| s.name.clone())
        }
        pub fn editor_session(&self) -> io::Result<editing::EditorSession> {
            editing::EditorSession::from_map_file(
                self.level,
                Default::default(),
                serde_json::from_slice(&serde_json::to_vec(&self.file)?)?,
            )
        }
        pub fn propose(
            &mut self,
            base: [u8; 32],
            eye: Vec3,
            forward: Vec3,
            surface: usize,
            patch: Option<editing::Patch>,
        ) -> Result<(), String> {
            // The server decides whether an older base still holds after
            // another admin's edit.
            if !self.editing() {
                return Err("Pin a surface in admin edit mode.".into());
            }
            let patch = patch
                .map(|p| serde_json::to_string(&p))
                .transpose()
                .map_err(|e| e.to_string())?;
            if patch.as_ref().is_some_and(|p| p.len() > 30000) {
                return Err("Split this edit into smaller pieces.".into());
            }
            let Some(wire) = &mut self.wire else {
                return Err("Switching maps".into());
            };
            self.channel.edit_error = None;
            self.channel
                .reliable(
                    wire,
                    transport::Request::Edit(editing::Request {
                        base,
                        eye,
                        forward,
                        surface,
                        patch,
                    }),
                )
                .map_err(|e| e.to_string())
        }
        pub fn admin(&self) -> bool {
            self.channel.admin
        }
        /// Lobby and local admin rights alone do not unlock shot inspection.
        pub fn can_inspect(&self) -> bool {
            self.admin()
                && self.channel.password_verified
                && self.id != 0
                && self.error.is_none()
                && !self.retrying()
        }
        pub fn console(&self) -> &std::collections::VecDeque<String> {
            &self.channel.console
        }
        /// Lines ever printed to the console; grows by one per line received.
        pub fn printed(&self) -> u64 {
            self.channel.printed
        }
        /// Add a line to the console scrollback, such as an echoed command.
        pub fn echo(&mut self, line: &str) {
            self.channel.print(line);
        }
        pub fn kills(&self) -> &[(Instant, Kill)] {
            &self.channel.kills
        }
        /// The server's explanations of this admin's latest shots, oldest
        /// first (#163).
        pub fn traces(&self) -> impl DoubleEndedIterator<Item = &ShotTrace> {
            self.channel.traces.iter()
        }
        pub fn messages(&self, open: bool) -> impl Iterator<Item = &chat::Line> {
            self.channel.log.lines(open)
        }
        pub fn chat_log(&mut self) -> &mut chat::Log {
            &mut self.channel.log
        }
        pub fn chat_scrolled(&self) -> usize {
            self.channel.log.scrolled()
        }
        pub fn connected_to(&self, addr: &str) -> bool {
            self.address == addr && self.error.is_none()
        }
        /// The ping the HUD and scoreboard show: the mean input-ack round trip.
        pub fn ping_ms(&self) -> Option<f32> {
            self.rtt.mean()
        }
        pub fn udp(&self) -> bool {
            self.channel.active()
        }
        pub fn retrying(&self) -> bool {
            self.retry.is_some()
        }
        pub fn map_switching(&self) -> Option<&str> {
            self.channel.map_switching.as_deref()
        }
        /// The server's switchable map slugs and its current one, once it has said (#204).
        pub fn maps(&self) -> Option<(&[String], &str)> {
            self.channel
                .maps
                .as_ref()
                .map(|(slugs, current)| (slugs.as_slice(), current.as_str()))
        }
        #[cfg(test)]
        pub fn forget_maps(&mut self) {
            self.channel.maps = None;
        }
        /// Ask the server for its map list again; uploaded maps can appear at any time.
        pub fn request_maps(&mut self) {
            let Some(wire) = &mut self.wire else {
                return;
            };
            if let Err(e) = self.channel.reliable(wire, transport::Request::Maps) {
                self.error = Some(e.to_string());
            }
        }
        /// How far a reconnection, or a switch to the server's new map, has
        /// got while one is running (#183).
        pub fn join_progress(&self) -> Option<Progress> {
            self.retry.as_ref().map(|_| {
                *self
                    .retry_progress
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
            })
        }
        /// Failed attempts to follow the server to its new map so far.
        pub fn switch_failures(&self) -> u8 {
            self.switch_failures
        }
        pub fn reconnect(&mut self, requested: bool) {
            let auto_switch = self.channel.map_switching.is_some();
            if self.retry.as_ref().is_some_and(|job| job.is_finished()) {
                let job = self.retry.take().unwrap();
                let err = match job.join() {
                    Ok(Ok(new)) => {
                        *self = new;
                        return;
                    }
                    Ok(Err(err)) => err.to_string(),
                    Err(_) => "connection failed".into(),
                };
                self.error = Some(err);
                // Keep following the server to its new map for a few tries,
                // so one failed download does not end the session.
                self.switch_failures += 1;
                if auto_switch && self.switch_failures < SWITCH_ATTEMPTS {
                    self.retry_at =
                        Some(Instant::now() + SWITCH_BACKOFF * u32::from(self.switch_failures));
                } else {
                    self.channel.map_switching = None;
                    self.retry_at = None;
                }
            } else if (requested || auto_switch)
                && self.retry.is_none()
                && self.error.is_some()
                && (requested || self.retry_at.is_none_or(|at| Instant::now() >= at))
            {
                if requested {
                    self.switch_failures = 0;
                }
                self.retry_at = None;
                let address = self.address.clone();
                let ms = self.latency_ms;
                let secret = self.secret.clone();
                let hold = self.hold;
                let saved = self
                    .channel
                    .rejoin_name()
                    .map(str::to_owned)
                    .or_else(saved_nickname);
                let progress = std::sync::Arc::new(std::sync::Mutex::new(Progress::default()));
                self.retry_progress = progress.clone();
                self.retry = Some(std::thread::spawn(move || {
                    let mut client = Self::join_at(&address, ms, secret, hold, |p| {
                        *progress.lock().unwrap_or_else(|e| e.into_inner()) = p;
                    })?;
                    if let Some(name) = saved {
                        let _ = client.identify(format!("name:{name}"));
                    }
                    Ok(client)
                }));
            }
        }
        pub fn update(
            &mut self,
            mut cmd: Input,
            p: &mut Player,
            map: &mut Range,
        ) -> io::Result<Vec<Event>> {
            let mut played = None;
            if let Some(play) = &mut self.play {
                let Some(tick) = play.step() else {
                    // Nothing more happens: the last shot must not repeat.
                    self.predicted_fire = false;
                    self.predicted_shot = None;
                    self.blasts.clear();
                    self.channel.cues.clear();
                    self.shift = Vec3::ZERO;
                    return Ok(vec![]);
                };
                self.channel.set_clock(play.now());
                cmd = tick.input;
                played = Some(tick);
            } else if self.wire.is_none() {
                self.reconnect(false);
                if self.wire.is_none() {
                    return Ok(vec![]);
                }
                // A reload can have the same level and content hash.
                (*map, *p) = self.world();
                cmd = Input {
                    yaw: p.yaw,
                    ..default()
                };
            } else if map.3 != self.level || map.4 != Some(self.revision) {
                (*map, *p) = self.world();
                cmd.yaw = p.yaw;
            }
            if !self.spawned {
                // The server sends nothing until the spawn, and reads
                // nothing but the spawn and a name.
                return Ok(vec![]);
            }
            let mut events = vec![];
            // What tore into smoke, and when.
            let mut torn = vec![];
            self.blasts.clear();
            self.shift = Vec3::ZERO;
            self.correction = 0.;
            let mut latest = None;
            let previous_tick = self.authoritative_tick;
            let udp_before = self.channel.received;
            let given = cmd;
            if let Some(seat) = (self.demo.as_ref())
                .filter(|d| d.wants_opening())
                .map(|d| d.seat())
            {
                let opening = self.opening(p, map, seat);
                if let Some(Err(e)) = self.demo.as_mut().map(|d| d.open(opening)) {
                    self.end_demo(&format!("Demo stopped: {e}"));
                }
            }
            self.channel.kept = self.demo.is_some().then(Vec::new);
            let mut frames = match played {
                Some(tick) => self.channel.play(tick)?,
                None => {
                    let wire = self.wire.as_mut().expect("active connection");
                    self.channel.frames(wire)?
                }
            };
            if self.channel.map_switching.is_some() || !self.channel.edits.is_empty() {
                self.end_demo("The map changed, so the demo ended and was saved.");
            }
            if let Some(demo) = &mut self.demo {
                let mut kept = vec![];
                for state in &mut frames {
                    // The key belongs to the connection, not to the game.
                    state.key = Default::default();
                    if state.tick > self.authoritative_tick
                        || !state.events.is_empty()
                        || !state.blasts.is_empty()
                    {
                        kept.push(postcard::to_stdvec(state).map_err(io::Error::other)?);
                    }
                }
                demo.tick(demo::Tick {
                    input: given,
                    seat: None,
                    frames: kept,
                    replies: self.channel.kept.take().unwrap_or_default(),
                });
            }
            let mut wire = self.wire.as_mut();
            if self.channel.map_switching.is_some() {
                let mut wire = self.wire.take().unwrap();
                let address = self.address.clone();
                let ms = self.latency_ms;
                let secret = self.secret.clone();
                let lobby = self.channel.lobby;
                let lobby_name = self.channel.lobby_name.clone();
                let hold = self.hold;
                let progress = std::sync::Arc::new(std::sync::Mutex::new(Progress::default()));
                self.retry_progress = progress.clone();
                self.retry = Some(std::thread::spawn(move || {
                    wire.send(&transport::Request::MapAck)?;
                    let mut client = Self::join_on(wire, &address, ms, secret, hold, |p| {
                        *progress.lock().unwrap_or_else(|e| e.into_inner()) = p;
                    })?;
                    client.channel.lobby = lobby;
                    client.channel.lobby_name = lobby_name;
                    Ok(client)
                }));
                return Ok(vec![]);
            }
            for (rev, change, editor, step) in std::mem::take(&mut self.channel.edits) {
                let mut next = editing::receive(&mut self.file, self.level, rev, &change)?;
                editing::preserve(map, &mut next);
                self.revision = rev;
                *map = next;
                if self.channel.landed.len() < 64 {
                    self.channel.landed.push((editor, step));
                }
            }
            if let Some(launch) = self.channel.fatal_launcher.take() {
                self.recording.fatal_launcher = Some(launch);
            }
            for trace in &mut self.channel.traces {
                for h in [&mut trace.shot.hit, &mut trace.shot.entry]
                    .into_iter()
                    .flatten()
                {
                    h.name = map.surface_name(h.surface).unwrap_or("?");
                    h.material = map.surface_material(h.surface).unwrap_or_default();
                }
            }
            if let Some(t) = &mut self.trace {
                t.row.snapshots = frames.len();
                t.row.udp_frames = self.channel.received - udp_before;
                t.row.udp_active = self.channel.active();
            }
            for mut state in frames {
                self.id = state.id;
                for &(id, pos) in &state.blasts {
                    if id > self.last_blast {
                        self.last_blast = id;
                        self.blasts.push(pos);
                        torn.push((state.tick, Puncture::Blast(pos)));
                    }
                }
                for mut event in state.events.drain(..) {
                    event.tick = state.tick;
                    if event.id <= self.last_event {
                        continue;
                    }
                    self.last_event = event.id;
                    for h in [&mut event.shot.hit, &mut event.shot.entry]
                        .into_iter()
                        .flatten()
                    {
                        h.name = map
                            .surface_name(h.surface)
                            .ok_or_else(|| io::Error::other("range version mismatch"))?;
                        h.material = map.surface_material(h.surface).unwrap_or_default();
                    }
                    if event.shooter == self.id {
                        self.confirmation = self
                            .fire_times
                            .iter()
                            .find(|(seq, _)| *seq == event.seq)
                            .map(|(_, sent)| {
                                (event.id, self.channel.since(*sent).as_secs_f32() * 1000.)
                            });
                        self.fire_times.retain(|(seq, _)| *seq > event.seq);
                    }
                    self.recording.event(event);
                    if event.landed {
                        torn.push((event.tick, Puncture::shot(&event.shot)));
                    }
                    events.push(event);
                }
                if state.tick <= self.authoritative_tick {
                    if let Some(t) = &mut self.trace {
                        t.row.stale += 1;
                    }
                    continue;
                }
                self.authoritative_tick = state.tick;
                let now = self.channel.now();
                self.playback.push_on(state.tick, state.others.clone(), now);
                let mut everyone = state.others.clone();
                everyone.push(Pose::of(state.id, &state.player));
                self.recording.push(state.tick, everyone);
                latest = Some(state);
            }
            if let Some(state) = latest {
                map.2 = state.targets;
                map.set_door_states(&state.doors);
                if let Some(panes) = &self.channel.panes {
                    map.set_pane_states(panes);
                }
                if let Some(spins) = self.channel.spins.take() {
                    map.set_spin_states(&spins.states);
                }
                self.others = state.others;
                (self.grenades, self.smoking) = state.grenades.into_iter().unzip();
                let mut before = std::mem::replace(&mut self.smokes, state.smokes);
                for cloud in &mut self.smokes {
                    cloud.tune(&self.channel.tuning);
                    cloud.inherit(&mut before);
                    cloud.follow(map);
                }
                for (tick, by) in torn {
                    let ago = state.tick.saturating_sub(tick) as f32 * DT;
                    puncture(&mut self.smokes, by, ago);
                }
                self.own_sensors = (state.sensors.iter().enumerate())
                    .filter(|(i, _)| state.ours & 1 << i != 0)
                    .map(|(_, &pos)| pos)
                    .collect();
                self.sensors = state.sensors;
                self.contacts = state.contacts;
                self.marks = self.channel.marks.clone();
                let ack_ms = self
                    .pending
                    .iter()
                    .rev()
                    .find(|(cmd, _)| cmd.seq == state.ack)
                    .map(|(_, sent)| self.channel.since(*sent).as_secs_f32() * 1000.);
                if let Some(ms) = ack_ms {
                    self.rtt.push(ms);
                }
                if let Some(t) = &mut self.trace {
                    t.row.ack = state.ack;
                    t.row.input_ack_ms = ack_ms;
                    t.row.remote_delay_ms = self.playback.delay_ms();
                }
                // Report the ping the HUD shows to the scoreboard every two seconds.
                if let Some(rtt) = self.rtt.mean()
                    && let Some(wire) = wire.as_deref_mut()
                    && self
                        .ping_sent
                        .is_none_or(|at| at.elapsed() >= Duration::from_secs(2))
                {
                    self.ping_sent = Some(Instant::now());
                    let ping = transport::Request::Ping(rtt.round().min(999.) as u16);
                    self.channel.reliable(wire, ping)?;
                }
                if let Some((acked, _)) =
                    self.pending.iter().rev().find(|(i, _)| i.seq <= state.ack)
                {
                    self.acked_noclip = acked.noclip;
                }
                self.pending.retain(|(i, _)| i.seq > state.ack);
                if let Some(t) = &mut self.trace {
                    t.row.replayed = self.pending.len();
                }
                let before = p.eye();
                let steps = p.steps;
                let last = p.last;
                *p = state.player;
                p.noclip = self.acked_noclip && self.channel.admin;
                p.tuning = self.channel.tuning;
                p.endless = self.channel.endless;
                self.tick = state.tick;
                // Inputs sent before the client learned of a freeze still
                // carry movement; the server holds them, so replay them held.
                let game = self.channel.game;
                for (input, _) in &self.pending {
                    self.tick += 1;
                    map.move_plate(self.tick as f32 * DT);
                    if game.is_some_and(|g| g.frozen(self.tick)) {
                        input.frozen().apply(p, map);
                    } else {
                        input.apply(p, map);
                    }
                }
                self.shift = p.eye() - before;
                self.correction = self.shift.length();
                p.steps = steps;
                p.last = last;
            }
            if self.pending.len() >= 256 {
                return Err(io::Error::other("input acknowledgements stalled"));
            }
            self.seq += 1;
            cmd.seq = self.seq;
            // The server lets only an admin fly; predict as it decides (#616).
            cmd.noclip &= self.channel.admin;
            // The server applies this input on the next predicted tick, and
            // holds it the same way if the round's freeze time covers it.
            if self.channel.game.is_some_and(|g| g.frozen(self.tick + 1)) {
                cmd = cmd.frozen();
            }
            if cmd.fire && cmd.shown.is_none() {
                cmd.shown = self.playback.view();
            }
            let sent = self.channel.now();
            if cmd.fire {
                if self.fire_times.len() >= 256 {
                    self.fire_times.pop_front();
                }
                self.fire_times.push_back((cmd.seq, sent));
            }
            self.pending.push_back((cmd, sent));
            if let Some(wire) = wire.as_deref_mut() {
                self.channel.send(wire, &self.pending)?;
            }
            self.tick += 1;
            map.move_plate(self.tick as f32 * DT);
            let last = p.last;
            self.predicted_shot = cmd.apply(p, map).map(|shot| (cmd.seq, shot));
            self.channel
                .recorder
                .record(self.tick, Pose::of(self.id, p));
            for (id, clip) in self.channel.movements.drain(..) {
                self.recording.track.append(id, clip);
            }
            if let Some(clip) = self.channel.recorder.next(self.authoritative_tick)
                && let Some(wire) = wire
            {
                self.channel
                    .reliable(wire, transport::Request::Movement(clip))?;
            }
            self.predicted_fire = self.predicted_shot.is_some();
            if self.predicted_fire {
                self.predicted_ids.push_back(cmd.seq);
            }
            while self.predicted_ids.len() > 256 {
                self.predicted_ids.pop_front();
            }
            p.last = last;
            if let Some(t) = &mut self.trace {
                let r = &mut t.row;
                r.peer = self.id;
                r.seq = self.seq;
                r.server_tick = self.authoritative_tick;
                r.tick_delta = self.authoritative_tick - previous_tick;
                r.pending = self.pending.len();
                r.oldest_input_ms = self
                    .pending
                    .front()
                    .map_or(0., |(_, sent)| sent.elapsed().as_secs_f32() * 1000.);
                r.shift_mm = (self.shift * 1000.).to_array();
                r.correction_mm = self.correction * 1000.;
                r.moving = cmd.movement != Vec2::ZERO;
                r.speed_mps = p.speed.with_y(0.).length();
                r.vertical_mps = p.velocity;
                r.height_m = p.height;
                r.lean = p.lean;
                r.alive = p.health.hp > 0;
            }
            self.record(p, map, &events);
            Ok(events)
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn a_failed_map_switch_retries_then_hands_the_player_a_rejoin() {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let addr = listener.local_addr().unwrap().to_string();
            std::thread::spawn(move || {
                let _ = serve(listener, Level::Range, &[], GameMode::Deathmatch);
            });
            let mut client = Client::with_latency(&addr, 0).unwrap();
            // The server moved to a new map and is unreachable for now.
            let gone = TcpListener::bind("127.0.0.1:0").unwrap();
            client.address = gone.local_addr().unwrap().to_string();
            drop(gone);
            client.channel.map_switching = Some("range".into());
            client.error = Some("switching".into());
            let start = Instant::now();
            let mut tries = vec![];
            while client.map_switching().is_some() && start.elapsed() < Duration::from_secs(20) {
                client.reconnect(false);
                if client.retrying() && tries.last() != Some(&client.switch_failures()) {
                    tries.push(client.switch_failures());
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            assert_eq!(tries, [0, 1, 2], "three attempts");
            assert_eq!(client.switch_failures(), SWITCH_ATTEMPTS);
            assert!(client.map_switching().is_none() && client.error.is_some());
            // One then two seconds of backoff between the attempts.
            assert!(
                start.elapsed() >= SWITCH_BACKOFF * 3,
                "{:?}",
                start.elapsed()
            );
            // Without a request it stays put; Enter rejoins the server.
            client.reconnect(false);
            assert!(!client.retrying());
            client.address = addr;
            client.reconnect(true);
            let start = Instant::now();
            while client.retrying() || client.error.is_some() {
                assert!(
                    start.elapsed() < Duration::from_secs(10),
                    "{:?}",
                    client.error
                );
                client.reconnect(false);
                std::thread::sleep(Duration::from_millis(10));
            }
            assert_eq!(client.switch_failures(), 0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn redraw_grace_is_limited_to_live_edits_and_cannot_extend_a_silent_connection() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let _client = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let mut wire = Wire::new(listener.accept().unwrap().0).unwrap();
        wire.last_read = Instant::now() - Duration::from_secs(32);
        assert!(wire.receive::<transport::Request>(2048).is_err());
        let change = transport::Reply::Edited([0; 32], vec![], 1, 0);
        wire.send_live_edit(&change).unwrap();
        wire.last_edit = Some(Instant::now() - Duration::from_secs(10));
        assert!(wire.receive::<transport::Request>(2048).unwrap().is_none());
        wire.last_edit = Some(Instant::now() - Duration::from_secs(31));
        wire.send_live_edit(&change).unwrap();
        assert!(wire.receive::<transport::Request>(2048).is_err());
    }

    #[test]
    fn server_movement_and_stance() {
        let map = Range::layout();
        movement_noise_follows_stride_and_jump_landing_once(&map);
        prone_turn_stops_each_way_until_a_short_crawl(&map);
        a_held_shuffle_slows_the_server_player_and_reaches_the_snapshot(&map);
        injuries_affect_control_and_death_blocks_input(&map);
    }

    fn movement_noise_follows_stride_and_jump_landing_once(map: &Range) {
        let mut p = Player {
            speed: Vec3::X * 3.,
            steps: 1.59,
            ..default()
        };
        assert_eq!(movement_sound(&mut p, false), None);
        p.steps += 0.02;
        assert_eq!(movement_sound(&mut p, false), Some(12.));
        assert_eq!(movement_sound(&mut p, false), None);
        p.steps = 1.85;
        p.speed = Vec3::X * 5.;
        assert_eq!(movement_sound(&mut p, false), Some(25.));
        p.height = KNEEL_HEIGHT;
        p.steps = 1.;
        assert_eq!(movement_sound(&mut p, false), Some(4.));
        p.shuffle = true;
        p.steps = 1.;
        assert_eq!(movement_sound(&mut p, false), Some(4. * SHUFFLE_HUSH));
        p.noclip = true;
        p.steps = 2.;
        assert_eq!(movement_sound(&mut p, false), None);
        let mut p = Player::default();
        p.try_jump(map, Vec2::ZERO);
        let mut sounds = vec![];
        for _ in 0..96 {
            let airborne = p.jumped;
            p.walk(map, Vec2::NEG_Y, false, DT);
            let landed = airborne && p.recovery > 0.;
            if let Some(sound) = movement_sound(&mut p, landed) {
                sounds.push(sound);
            }
        }
        assert_eq!(sounds.first(), Some(&20.));
        assert_eq!(sounds.iter().filter(|&&s| s == 20.).count(), 1);
    }

    #[test]
    fn teammates_stagger_partial_reloads_but_never_delay_empty_magazines() {
        let mut bots: Vec<_> = (0..3)
            .map(|i| {
                let mut bot = Computer::new(Level::Range, i, 3, 0);
                bot.team = Some(Team::Blue);
                bot.player = Player {
                    ammo: [8, 6, 6][i],
                    feet: Vec3::X * i as f32,
                    ..default()
                };
                bot
            })
            .collect();
        let reload = |bots: &[Computer]| {
            let mut actions = [Input {
                reload: true,
                ..default()
            }; 3];
            stagger_reloads(bots, &[], &mut actions);
            actions.map(|a| a.reload)
        };
        assert_eq!(reload(&bots), [false, true, false]);
        bots[1].player.reload = 1.;
        bots[2].player.ammo = 0;
        assert_eq!(reload(&bots), [false, true, true]);
        bots[1].team = Some(Team::Gold);
        bots[2].player.feet = Vec3::X * 15.;
        assert_eq!(reload(&bots), [true, true, true]);
    }
    #[test]
    fn bot_frag_requires_sustained_contact_and_a_clear_team_radius() {
        let mut map = Range::default();
        map.block("dirt", vec3(0., -0.5, 0.), vec3(90., 1., 90.), 0);
        let mut bot = Computer::new(Level::Range, 0, 4, 0);
        bot.team = Some(Team::Blue);
        bot.player = Player::default();
        let mut probe = bot.player.clone().throw_frag(&map).unwrap();
        while !probe.step(&map, DT) {}
        let target = Player {
            feet: probe.pos.with_y(0.),
            ..default()
        };
        let mut nav = crate::nav::Nav::default();
        let mut combat = Combat::new(rewind::History::disabled());
        let mut actions = [Input::default()];
        for _ in 0..40 {
            bot.brain
                .think(&map, &mut nav, &bot.player, &[(7, &target)]);
        }
        assert!(bot.brain.frag_target().is_none());
        for _ in 0..120 {
            bot.brain
                .think(&map, &mut nav, &bot.player, &[(7, &target)]);
            if bot.brain.frag_target().is_some() {
                break;
            }
        }
        let bots = [bot];
        combat.coordinate_frags(
            &map,
            160,
            &bots,
            &mut actions,
            &[(target.feet, Some(Team::Blue))],
        );
        assert!(!actions[0].throw);
        combat.coordinate_frags(
            &map,
            176,
            &bots,
            &mut actions,
            &[(target.feet, Some(Team::Gold))],
        );
        assert!(
            actions[0].throw,
            "expected a throw toward {:?}",
            target.feet
        );
        let mut player = bots[0].player.clone();
        actions[0].apply(&mut player, &map);
        let mut actual = player.throw_frag(&map).unwrap();
        while !actual.step(&map, DT) {}
        let (at, until) = combat.bot_blast[Team::Blue.index()].unwrap();
        assert_eq!(at, actual.pos);
        assert_eq!(until, 176 + 192);
        actions[0] = Input::default();
        combat.coordinate_frags(&map, 192, &bots, &mut actions, &[]);
        assert!(!actions[0].throw);
    }

    #[test]
    fn friendly_frag_pauses_approach_only_until_detonation() {
        let map = Range::default();
        let mut bot = Computer::new(Level::Range, 0, 3, 0);
        bot.team = Some(Team::Gold);
        let mut combat = Combat::new(rewind::History::disabled());
        combat.bot_blast[Team::Gold.index()] = Some((bot.player.feet - Vec3::Z * 11.8, 100));
        let bots = [bot];
        let step = |combat: &mut Combat, tick, dir| {
            let mut actions = [Input {
                movement: dir,
                jog: true,
                ..default()
            }];
            combat.coordinate_frags(&map, tick, &bots, &mut actions, &[]);
            actions[0].movement
        };
        assert_eq!(step(&mut combat, 99, Vec2::NEG_Y), Vec2::ZERO);
        assert_eq!(step(&mut combat, 99, Vec2::Y), Vec2::Y);
        assert_eq!(step(&mut combat, 100, Vec2::NEG_Y), Vec2::NEG_Y);
        combat.reset();
        assert_eq!(combat.bot_blast, [None; 2]);
    }
    // Input::apply drives the shared simulation, so these live with Input (#131).
    fn sniper() -> Player {
        let mut p = Player::default();
        p.select_rifle(RifleVariant::SniperBolt);
        p
    }
    fn aim_input(aim: bool, jog: bool) -> Input {
        Input {
            aim,
            jog,
            ..default()
        }
    }
    fn prone_turn_stops_each_way_until_a_short_crawl(map: &Range) {
        let body = 175_f32.to_radians();
        let mut p = Player {
            feet: Vec3::new(-5., 0., 0.),
            yaw: body,
            ..default()
        };
        let mut cmd = Input {
            prone: true,
            yaw: -90_f32.to_radians(),
            ..default()
        };
        let check =
            |yaw: f32, degrees: f32| assert!(((yaw - body).to_degrees() - degrees).abs() < 0.001);
        for _ in 0..120 {
            cmd.apply(&mut p, map);
            check(p.yaw, 65.);
        }
        p.turn_by(4.);
        check(p.yaw, 65.);
        p.turn_by(-1_f32.to_radians());
        cmd.yaw = p.yaw;
        cmd.apply(&mut p, map);
        check(p.yaw, 64.);
        cmd.yaw = body - 2.;
        cmd.apply(&mut p, map);
        check(p.yaw, -65.);
        cmd.yaw = p.yaw;
        cmd.movement = Vec2::X;
        let start = p.feet;
        for _ in 0..90 {
            cmd.apply(&mut p, map);
            check(p.yaw, -65.);
            if p.feet.distance(start) >= 0.25 {
                break;
            }
            check(p.prone_yaw, -65. * p.feet.distance(start) / 0.25);
        }
        check(p.prone_yaw, -65.);
        cmd.yaw -= 1.;
        cmd.apply(&mut p, map);
        assert!((p.yaw - cmd.yaw).abs() < 1e-5);
        for duck in [true, false] {
            cmd = Input {
                duck,
                yaw: p.yaw + 2.5,
                ..default()
            };
            cmd.apply(&mut p, map);
            assert_eq!(p.yaw, cmd.yaw);
        }
    }

    /// A sprint-jump on an open Range lane through `Input::apply`. Each
    /// airborne tick strafes with `strafe` and turns the view by `turn`
    /// radians per second. Returns the takeoff-to-landing distance, the
    /// fastest horizontal air speed and the player after landing.
    fn sprint_jump(strafe: f32, turn: f32) -> (f32, f32, Player) {
        let map = Range::layout();
        let mut p = Player {
            feet: Vec3::new(-5., 0., 0.),
            ..default()
        };
        let mut input = Input {
            movement: Vec2::NEG_Y,
            jog: true,
            ..default()
        };
        for _ in 0..64 {
            input.apply(&mut p, &map);
        }
        input.jump = true;
        input.apply(&mut p, &map);
        input.jump = false;
        let start = p.feet;
        assert!(p.jumped && p.velocity != 0., "the sprint-jump took off");
        input.movement = Vec2::new(strafe, -1.);
        let mut fastest: f32 = 0.;
        for _ in 0..128 {
            if p.velocity == 0. {
                break;
            }
            input.yaw += turn * DT;
            fastest = fastest.max(p.speed.xz().length());
            input.apply(&mut p, &map);
        }
        assert_eq!(p.velocity, 0., "the jump landed");
        ((p.feet - start).xz().length(), fastest, p)
    }
    #[test]
    fn a_matched_air_strafe_carries_a_sprint_jump_further_within_the_cap() {
        let (plain, plain_top, _) = sprint_jump(0., 0.);
        // Forward alone and a strafe with a steady view gain nothing.
        let (strafe, _, _) = sprint_jump(1., 0.);
        assert!(
            (strafe - plain).abs() < 0.01,
            "strafe {strafe} plain {plain}"
        );
        // Turning against the strafe gains nothing either.
        let (against, _, _) = sprint_jump(1., 1.2);
        assert!(against <= plain + 0.01, "against {against} plain {plain}");
        // A right strafe with a right turn at the optimal rate (yaw falls).
        let (best, top, landed) = sprint_jump(1., -1.2);
        let gain = best / plain - 1.;
        assert!(
            (0.08..=0.12).contains(&gain),
            "gain {gain}: {best} vs {plain}"
        );
        // The cap holds: never above 1.12 times sprint pace.
        assert!(
            top <= plain_top * 1.12 + 1e-3,
            "top {top} sprint {plain_top}"
        );
        // The left strafe mirrors it.
        let (left, _, _) = sprint_jump(-1., 1.2);
        assert!((left - best).abs() < 0.02, "left {left} right {best}");
        // A whipped mouse, twice the optimal rate, gains nothing.
        let (whip, _, _) = sprint_jump(1., -2.4);
        assert!(whip < plain * 1.02, "whip {whip} plain {plain}");
        // The landing scrubs the extra speed like any other jump.
        assert!(landed.recovery > 0.);
        assert!(landed.speed.xz().length() <= plain_top * 0.56 * 1.12 + 1e-3);
    }
    #[test]
    fn an_air_strafe_needs_a_sprint_jump() {
        // A fall or a running jump gains nothing from a strafe and turn.
        let mut p = Player {
            feet: Vec3::new(-5., 0., 0.),
            speed: Vec3::new(0., 0., -3.23),
            velocity: 2.,
            ..default()
        };
        p.air_strafe(Vec2::new(1., -1.), -1.2 * DT, DT);
        assert_eq!(p.speed.z, -3.23, "a fall is no jump");
        p.jumped = true;
        p.air_strafe(Vec2::new(1., -1.), -1.2 * DT, DT);
        assert_eq!(p.speed.z, -3.23, "a running jump is no sprint-jump");
        p.speed.z = -4.5;
        p.air_strafe(Vec2::new(1., -1.), -1.2 * DT, DT);
        assert!(p.speed.z < -4.5, "a sprint-jump gains");
    }
    fn a_held_shuffle_slows_the_server_player_and_reaches_the_snapshot(map: &Range) {
        let mut p = Player::default();
        let walk = |p: &mut Player, shuffle: bool| {
            for _ in 0..48 {
                Input {
                    movement: Vec2::NEG_Y,
                    shuffle,
                    ..default()
                }
                .apply(p, map);
            }
            p.speed.length()
        };
        let shuffle = walk(&mut p, true);
        assert!(Pose::of(1, &p).shuffle);
        let pose = postcard::from_bytes::<Pose>(&postcard::to_stdvec(&Pose::of(1, &p)).unwrap());
        assert!(pose.unwrap().shuffle, "the flag survives the wire");
        assert!(shuffle < walk(&mut p, false) * 0.5);
        assert!(
            !Pose::of(1, &p).shuffle,
            "releasing the key restores the step"
        );
    }
    #[test]
    fn scoped_aim_and_breath_control() {
        let map = Range::layout();
        working_the_bolt_drops_the_scope_until_aim_is_pressed_again(&map);
        every_rifle_optic_sways_and_a_held_breath_steadies_it(&map);
        holding_breath_steadies_the_scope_for_four_seconds_then_recovers(&map);
    }

    fn working_the_bolt_drops_the_scope_until_aim_is_pressed_again(map: &Range) {
        let mut p = sniper();
        for _ in 0..64 {
            aim_input(true, false).apply(&mut p, map);
        }
        assert!(p.scoped());
        let recoil = p.recoil;
        let fire = Input {
            fire: true,
            ..aim_input(true, false)
        };
        assert!(fire.apply(&mut p, map).is_some());
        assert!(!p.scoped() && p.rechamber);
        assert!(p.recoil > recoil + 0.05, "a heavy kick throws the view up");
        for _ in 0..64 {
            aim_input(true, false).apply(&mut p, map);
        }
        assert_eq!(p.ads, 0., "holding aim does not bring the scope back");
        aim_input(false, false).apply(&mut p, map);
        for _ in 0..64 {
            aim_input(true, false).apply(&mut p, map);
        }
        assert!(p.scoped(), "a fresh press does");
    }
    fn every_rifle_optic_sways_and_a_held_breath_steadies_it(map: &Range) {
        let drift = |rifle, jog| {
            let mut p = Player::default();
            p.select_rifle(rifle);
            for _ in 0..64 {
                aim_input(true, false).apply(&mut p, map);
            }
            aim_input(true, jog).apply(&mut p, map);
            let peak = (0..400)
                .map(|i| {
                    let mut q = p.clone();
                    q.sway_time = i as f32 * 0.02;
                    q.scope_sway().length()
                })
                .fold(0f32, f32::max);
            (peak, p.steady, p.jog)
        };
        // Iron sights do not drift; the Mk12's optic does, if less than a
        // sniper scope (#614).
        assert_eq!(drift(RifleVariant::Service, false).0, 0.);
        let (mk12, ..) = drift(RifleVariant::Marksman, false);
        let (m24, ..) = drift(RifleVariant::SniperBolt, false);
        assert!(mk12 > 0.3 * m24 && mk12 < 0.8 * m24, "{mk12} vs {m24}");
        let (held, steady, jog) = drift(RifleVariant::Marksman, true);
        assert!(steady && !jog, "sprint holds breath through the Mk12 optic");
        assert!(held < mk12 * 0.1, "{held} vs {mk12}");
    }
    fn holding_breath_steadies_the_scope_for_four_seconds_then_recovers(map: &Range) {
        let mut p = sniper();
        for _ in 0..64 {
            aim_input(true, false).apply(&mut p, map);
        }
        let drift = |p: &Player| {
            (0..400)
                .map(|i| {
                    let mut q = p.clone();
                    q.sway_time = i as f32 * 0.02;
                    q.scope_sway().length()
                })
                .fold(0f32, f32::max)
        };
        let loose = drift(&p);
        aim_input(true, true).apply(&mut p, map);
        assert!(p.steady && !p.jog, "sprint holds breath through a scope");
        assert!(drift(&p) < loose * 0.1, "{} vs {loose}", drift(&p));
        let mut held = 1;
        while p.steady {
            aim_input(true, true).apply(&mut p, map);
            held += 1;
        }
        let seconds = held as f32 / 64.;
        assert!(
            (BREATH_SECONDS..BREATH_SECONDS + 0.1).contains(&seconds),
            "{seconds} s"
        );
        for _ in 0..64 {
            aim_input(true, true).apply(&mut p, map);
        }
        assert!(!p.steady, "a spent breath must be released first");
        for _ in 0..(BREATH_RECOVERY_SECONDS * 64.) as usize + 1 {
            aim_input(true, false).apply(&mut p, map);
        }
        assert_eq!(p.breath, BREATH_SECONDS);
        for _ in 0..64 {
            aim_input(false, true).apply(&mut p, map);
        }
        assert!(!p.steady && p.jog, "outside the scope the key sprints");
    }
    fn injuries_affect_control_and_death_blocks_input(map: &Range) {
        let mut p = Player::default();
        let mut healthy = p.clone();
        p.health.wound(injury::Region::UpperArm, false);
        p.health.wound(injury::Region::Shin, false);
        let input = Input {
            movement: Vec2::NEG_Y,
            aim: true,
            ..default()
        };
        for _ in 0..12 {
            input.apply(&mut p, map);
            input.apply(&mut healthy, map);
        }
        assert!((p.speed.length() / healthy.speed.length() - 0.75).abs() < 0.01);
        assert!(p.ads < healthy.ads && p.rot() != healthy.rot());
        p.health.wound(injury::Region::Chest, false);
        let feet = p.feet;
        assert!(
            Input {
                fire: true,
                ..input
            }
            .apply(&mut p, map)
            .is_none()
        );
        assert_eq!(p.feet, feet);
        assert_eq!(p.ammo, 20);
    }
    #[test]
    fn deathmatch_scores_track_lives_and_disconnects() {
        let mut board = vec![];
        let tally = &mut [0; 2];
        let bot = (u64::MAX, None, true, true, None, None);
        let victim = (1, Some("Scout"), false, false, Some(u64::MAX), None);
        assert!(update_scores(&mut board, [victim, bot].into_iter(), tally));
        assert!(!update_scores(&mut board, [victim, bot].into_iter(), tally));
        assert_eq!((board[0].kills, board[1].deaths), (1, 1));
        assert_eq!(
            fighter(&board, u64::MAX).map(|f| f.name).as_deref(),
            Some(bot_name(0).as_str())
        );
        update_scores(
            &mut board,
            [(1, None, false, true, None, None), bot].into_iter(),
            tally,
        );
        update_scores(
            &mut board,
            [(1, None, false, false, None, None), bot].into_iter(),
            tally,
        );
        assert_eq!((board[0].kills, board[1].deaths), (1, 2));
        update_scores(&mut board, [bot].into_iter(), tally);
        assert_eq!(board.len(), 1);
        assert_eq!(*tally, [0, 0]);
    }
    #[test]
    fn kill_feed_names_the_cause_of_each_death() {
        let roster = |alive: [bool; 4]| {
            [
                (1, Some("Finch"), false, alive[0], None, Some(Team::Gold)),
                (2, Some("Viper"), false, alive[1], Some(1), Some(Team::Blue)),
                (3, Some("Hawk"), false, alive[2], Some(3), Some(Team::Blue)),
                (4, Some("Crow"), false, alive[3], None, Some(Team::Gold)),
            ]
        };
        let mut board = vec![];
        update_scores(&mut board, roster([true; 4]).into_iter(), &mut [0; 2]);
        let ended = deaths(&board, roster([true, false, false, false]).into_iter());
        assert_eq!(ended, [(2, Some(1)), (3, Some(3)), (4, None)]);
        let wall = Hit {
            surface: 0,
            name: "wall",
            material: crate::sim::material::Material::named("wall"),
            point: Vec3::ZERO,
            normal: Vec3::Z,
        };
        let lethal = Event {
            victim: Some(2),
            tick: 0,
            id: 1,
            shooter: 1,
            seq: 0,
            shot: Shot {
                tracer: false,
                strike: Some(injury::Strike {
                    region: injury::Region::Head,
                    damage: 100,
                    remaining: 0,
                    count: 1,
                }),
                eye: Vec3::ZERO,
                aim: Vec3::Z,
                end: Vec3::Z,
                muzzle: Vec3::ZERO,
                hit: None,
                entry: Some(wall),
            },
            landed: true,
            rifle: RifleVariant::Service,
            rewind: Default::default(),
        };
        let weapon = |id| (id == 1).then_some("M24 SWS");
        let feed = |death, chosen: &[(u64, Cause)]| {
            kill(&board, death, &[lethal], weapon, chosen).unwrap()
        };
        let shot = feed(ended[0], &[]);
        assert_eq!(
            shot.killer.map(|k| (k.name, k.team)),
            Some(("Finch".into(), Some(Team::Gold)))
        );
        assert_eq!(
            shot.cause,
            Cause::Rifle {
                weapon: "M24 SWS".into(),
                headshot: true,
                wallbang: true,
            }
        );
        assert_eq!(shot.victim.name, "Viper");
        // A player caught in their own blast has no killer.
        let own = feed(ended[1], &[]);
        assert_eq!((own.killer, own.cause), (None, Cause::Grenade));
        assert_eq!(feed(ended[2], &[]).cause, Cause::Fall);
        assert_eq!(
            feed(ended[2], &[(4, Cause::TeamSwitch)]).cause,
            Cause::TeamSwitch
        );
        assert_eq!(feed(ended[2], &[(4, Cause::Suicide)]).cause, Cause::Suicide);
    }
    #[test]
    fn admin_password_checks_hashes_and_survives_a_restart() {
        let dir = std::env::temp_dir().join(format!("fc-admin-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("admin-password.sha256");
        let mut password = AdminPassword::load(file.clone(), None);
        assert!(password.is_default() && password.matches("admin"));
        password.set("hunter22").unwrap();
        assert!(!password.matches("admin") && password.matches("hunter22"));
        let saved = std::fs::read_to_string(&file).unwrap();
        assert!(!saved.contains("hunter22") && saved.trim().len() == 64);
        let reloaded = AdminPassword::load(file, Some("ignored".into()));
        assert!(reloaded.matches("hunter22") && !reloaded.is_default());
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn status_lists_everyone_and_shows_addresses_to_admins_only() {
        let rows = [
            StatusRow {
                id: "3".into(),
                name: "Viper".into(),
                team: Some(Team::Gold),
                ping: Some(24),
                address: Some("203.0.113.7".into()),
            },
            StatusRow {
                id: "B1".into(),
                name: "BOT Rambo".into(),
                team: Some(Team::Blue),
                ping: None,
                address: None,
            },
        ];
        assert_eq!(
            status_table(&rows, true),
            "\
+----+-----------+------+-------+-------------+
| ID | NAME      | TEAM | PING  | ADDRESS     |
+----+-----------+------+-------+-------------+
| 3  | Viper     | GOLD | 24 ms | 203.0.113.7 |
| B1 | BOT Rambo | BLUE | BOT   | -           |
+----+-----------+------+-------+-------------+"
        );
        let public = status_table(&rows, false);
        assert!(!public.contains("203.0.113.7") && !public.contains("ADDRESS"));
        assert!(public.contains("| Viper     | GOLD | 24 ms |"));
    }
    #[test]
    fn the_board_counts_damage_accuracy_headshot_kills_and_streaks_against_enemies_only() {
        let (gold, blue) = (Some(Team::Gold), Some(Team::Blue));
        let mut board: Vec<_> = [(1, gold), (2, blue), (3, gold)]
            .map(|(id, team)| Score {
                id,
                team,
                alive: true,
                ..default()
            })
            .into();
        let stats = |board: &[Score], id: u64| board.iter().find(|r| r.id == id).unwrap().stats;
        // Gold 1 fires four bullets: one hits Blue 2 for 30, one hits
        // teammate 3, and a grenade takes 40 more from Blue 2.
        let dealt = [
            Dealt {
                by: 1,
                to: 2,
                hp: 30,
                bullet: true,
            },
            Dealt {
                by: 1,
                to: 3,
                hp: 25,
                bullet: true,
            },
            Dealt {
                by: 1,
                to: 2,
                hp: 40,
                bullet: false,
            },
        ];
        assert!(credit_stats(&mut board, [1, 1, 1, 1].into_iter(), &dealt));
        let s = stats(&board, 1);
        assert_eq!((s.fired, s.hit, s.damage), (4, 1, 70));
        assert!(!credit_stats(&mut board, std::iter::empty(), &[]));

        let strike = |shooter, victim, region, remaining| Event {
            victim: Some(victim),
            tick: 0,
            id: 0,
            shooter,
            seq: 0,
            shot: Shot {
                tracer: false,
                strike: Some(injury::Strike {
                    region,
                    damage: 30,
                    remaining,
                    count: 1,
                }),
                eye: Vec3::ZERO,
                aim: Vec3::Z,
                end: Vec3::Z,
                muzzle: Vec3::ZERO,
                hit: None,
                entry: None,
            },
            landed: true,
            rifle: RifleVariant::Service,
            rewind: Default::default(),
        };
        use injury::Region::{Chest, Head};
        // Body shots finished with the head are a headshot kill; a helmet
        // hit finished in the body is not.
        let finished_in_the_head = [strike(1, 2, Chest, 70), strike(1, 2, Head, 0)];
        let finished_in_the_body = [strike(1, 2, Head, 40), strike(1, 2, Chest, 0)];
        let roster = |alive2: bool, alive1: bool, killer2, killer1| {
            [
                (1, None, false, alive1, killer1, gold),
                (2, None, false, alive2, killer2, blue),
                (3, None, false, true, None, gold),
            ]
        };
        let mut tally = [0; 2];
        // Gold 1 kills Blue 2 three times, the first with a headshot.
        for (life, events) in [
            &finished_in_the_head[..],
            &finished_in_the_body[..],
            &finished_in_the_body[..],
        ]
        .into_iter()
        .enumerate()
        {
            let ended = [(2, Some(1))];
            credit_headshots(&mut board, &ended, events);
            update_scores(
                &mut board,
                roster(false, true, Some(1), None).into_iter(),
                &mut tally,
            );
            update_scores(
                &mut board,
                roster(true, true, None, None).into_iter(),
                &mut tally,
            );
            assert_eq!(stats(&board, 1).streak, life as u32 + 1);
        }
        let s = stats(&board, 1);
        assert_eq!(
            (s.frags, s.headshots, s.streak, s.best_streak),
            (3, 1, 3, 3)
        );
        // Blue 2 ends the streak; the best stays. Gold 1's teamkill on 3
        // costs a kill but is no frag and starts no streak.
        update_scores(
            &mut board,
            roster(true, false, None, Some(2)).into_iter(),
            &mut tally,
        );
        let s = stats(&board, 1);
        assert_eq!((s.streak, s.best_streak), (0, 3));
        assert_eq!(stats(&board, 2).streak, 1);
        update_scores(
            &mut board,
            roster(true, true, None, None).into_iter(),
            &mut tally,
        );
        let teamkill = [
            (1, None, false, true, None, gold),
            (2, None, false, true, None, blue),
            (3, None, false, false, Some(1), gold),
        ];
        credit_headshots(&mut board, &[(3, Some(1))], &[strike(1, 3, Head, 0)]);
        update_scores(&mut board, teamkill.into_iter(), &mut tally);
        let s = stats(&board, 1);
        assert_eq!((s.frags, s.headshots, s.streak), (3, 1, 0));
        assert_eq!(board.iter().find(|r| r.id == 1).unwrap().kills, 2);
    }
    #[test]
    fn team_deathmatch_uses_its_configured_clock_and_winning_score() {
        let limits = TeamLimits {
            minutes: 5,
            kills: 15,
        };
        let mut game = Game {
            team_limits: limits,
            ..Game::new(false)
        };
        game.force("/match start", 64).unwrap();
        assert_eq!(game.until, 64 + 5 * 60 * 64);
        assert_eq!(game.state(64).limit, 15);
        assert!(game.announcement().contains("15 kills"));
        game.score = [14, 8];
        assert_eq!(game.advance(65, [1, 1]), None);
        game.score[0] = 15;
        assert_eq!(
            game.advance(66, [1, 1]),
            Some(Phase::Over(Some(Team::Gold)))
        );
        game.force("/match start", 100).unwrap();
        game.score = [5, 6];
        assert_eq!(
            game.advance(game.until, [1, 1]),
            Some(Phase::Over(Some(Team::Blue)))
        );
    }

    #[test]
    fn a_deathmatch_time_limit_runs_its_clock_and_names_the_top_fragger() {
        assert_eq!(parse_time_limit("10"), Some(Some(10)));
        assert_eq!(parse_time_limit("15m"), Some(Some(15)));
        assert_eq!(parse_time_limit("5min"), Some(Some(5)));
        assert_eq!(parse_time_limit("off"), Some(None));
        assert_eq!(parse_time_limit("infinite"), Some(None));
        assert_eq!(parse_time_limit("7"), None, "only the offered limits");
        assert_eq!(parse_time_limit("soon"), None);

        assert_eq!(deathmatch_end(None, 100), None);
        let until = deathmatch_end(Some(5), 100);
        assert_eq!(until, Some(100 + 5 * 60 * 64));
        assert_eq!(deathmatch_state(until, 100).seconds, 300);
        assert_eq!(deathmatch_state(until, 101).seconds, 300, "rounds up");
        assert_eq!(deathmatch_state(until, until.unwrap() - 64).seconds, 1);
        let open = deathmatch_state(None, 100);
        assert_eq!(
            (open.seconds, open.mode, open.respawns),
            (0, GameMode::Deathmatch, true)
        );

        let row = |name: &str, kills, deaths| Score {
            name: name.into(),
            kills,
            deaths,
            ..default()
        };
        let board = [row("ana", 7, 4), row("bo", 9, 6), row("cy", 9, 2)];
        assert_eq!(
            deathmatch_result(&board),
            "Time! cy wins the deathmatch with 9 kills.",
            "fewer deaths break the tie"
        );
        assert_eq!(
            deathmatch_result(&[row("ana", 1, 0)]),
            "Time! ana wins the deathmatch with 1 kill."
        );
        assert_eq!(
            deathmatch_result(&[row("ana", 0, 0)]),
            "Time! The deathmatch ends without a kill."
        );
    }

    #[test]
    fn damage_before_a_combat_reset_earns_no_assist_after_it() {
        let board = || -> Vec<Score> {
            [1, 2, 3]
                .map(|id| Score {
                    id,
                    alive: true,
                    ..default()
                })
                .into()
        };
        let assists = |board: &[Score]| board.iter().map(|r| r.assists).collect::<Vec<_>>();
        let mut combat = Combat::new(rewind::History::disabled());
        // Player 2 wounds player 3; player 1 finishes them.
        let (mut kept, mut reset) = (board(), board());
        combat.damage.insert(3, vec![2]);
        credit_assists(&mut kept, &[(3, Some(1))], &mut combat.damage);
        assert_eq!(assists(&kept), [0, 1, 0], "control");
        combat.damage.insert(3, vec![2]);
        combat.reset();
        credit_assists(&mut reset, &[(3, Some(1))], &mut combat.damage);
        assert_eq!(assists(&reset), [0, 0, 0]);
    }

    #[test]
    fn assists_go_to_other_enemies_who_damaged_the_victim() {
        let (red, blue) = (Some(Team::Gold), Some(Team::Blue));
        let mut board: Vec<_> = [(1, red), (2, red), (3, blue), (4, blue)]
            .map(|(id, team)| Score {
                id,
                team,
                alive: true,
                ..default()
            })
            .into();
        // Red 1 kills Blue 3 after Red 2, Blue 4 (friendly fire) and Red 1 hit them.
        let mut damage = std::collections::HashMap::from([(3, vec![2, 4, 1, 2])]);
        credit_assists(&mut board, &[(3, Some(1))], &mut damage);
        let assists: Vec<_> = board.iter().map(|r| r.assists).collect();
        assert_eq!(assists, [0, 1, 0, 0]);
        assert!(damage.is_empty());
        assert!(refresh_details(
            &mut board,
            [
                (1, "M4A1", RifleFinish::Service, Some(42)),
                (3, "M24 SWS", default(), None)
            ]
            .into_iter()
        ));
        assert_eq!(
            (board[0].weapon.as_str(), board[0].ping),
            ("M4A1", Some(42))
        );
        assert!(!refresh_details(
            &mut board,
            [(1, "M4A1", RifleFinish::Service, Some(42))].into_iter()
        ));
        assert!(refresh_details(
            &mut board,
            [(1, "M4A1", RifleFinish::Field, Some(42))].into_iter()
        ));
        assert_eq!(board[0].finish, RifleFinish::Field);
    }
    #[test]
    fn team_kills_score_for_the_side_and_teamkills_cost_one() {
        let (red, blue) = (Some(Team::Gold), Some(Team::Blue));
        let mut board = vec![];
        let mut tally = [0; 2];
        let roster = |a: bool, b: bool, c: bool, killer| {
            [
                (1, Some("A"), false, a, killer, red),
                (2, Some("B"), false, b, killer, red),
                (3, Some("C"), false, c, killer, blue),
            ]
        };
        update_scores(
            &mut board,
            roster(true, true, true, None).into_iter(),
            &mut tally,
        );
        // A kills C, then A kills teammate B.
        update_scores(
            &mut board,
            roster(true, true, false, Some(1)).into_iter(),
            &mut tally,
        );
        assert_eq!(tally, [1, 0]);
        update_scores(
            &mut board,
            roster(true, false, false, Some(1)).into_iter(),
            &mut tally,
        );
        assert_eq!(tally, [0, 0]);
        let a = board.iter().find(|r| r.id == 1).unwrap();
        assert_eq!((a.kills, a.team), (0, red));
        // Rows group by team, red first.
        let order: Vec<_> = board.iter().map(|r| r.team).collect();
        assert_eq!(order, [red, red, blue]);
    }
    #[test]
    fn a_team_match_waits_counts_down_plays_and_reports() {
        let mut game = Game::default();
        assert_eq!(game.advance(1, [1, 0]), None);
        assert_eq!(game.advance(2, [1, 1]), Some(Phase::Countdown));
        assert_eq!(game.state(2).seconds, 15);
        // Someone leaves during the countdown.
        assert_eq!(game.advance(3, [0, 1]), Some(Phase::Warmup));
        assert_eq!(game.advance(10, [2, 1]), Some(Phase::Countdown));
        assert_eq!(game.advance(10 + COUNTDOWN_TICKS - 1, [2, 1]), None);
        game.score = [4, 2];
        assert_eq!(
            game.advance(10 + COUNTDOWN_TICKS, [2, 1]),
            Some(Phase::Live)
        );
        assert_eq!(game.score, [0, 0], "warmup kills do not count");
        let start = 10 + COUNTDOWN_TICKS;
        game.score = [12, SCORE_LIMIT];
        assert_eq!(
            game.advance(start + 64, [2, 1]),
            Some(Phase::Over(Some(Team::Blue)))
        );
        assert_eq!(game.announcement(), "BLUE wins 12 to 30.");
        assert_eq!(
            game.advance(start + 64 + RESULT_TICKS, [2, 1]),
            Some(Phase::Warmup)
        );
        // A drawn match runs out the clock.
        game.advance(0, [1, 1]);
        game.advance(COUNTDOWN_TICKS, [1, 1]);
        game.score = [3, 3];
        assert_eq!(
            game.advance(COUNTDOWN_TICKS + MATCH_TICKS, [1, 1]),
            Some(Phase::Over(None))
        );
    }
    #[test]
    fn admins_start_restart_and_end_a_match() {
        let mut game = Game::default();
        assert!(game.force("/match restart", 5).is_err());
        assert!(game.force("/match end", 5).is_err());
        assert!(game.force("/match stop", 5).is_err());
        // Start from the warmup even though one team is still empty.
        assert_eq!(
            game.force("/match start", 5),
            Ok((Phase::Live, "started the match"))
        );
        assert_eq!(game.state(5).seconds, (MATCH_TICKS / 64) as u32);
        assert!(game.force("/match start", 6).is_err());
        game.score = [7, 3];
        assert_eq!(game.force("/match restart", 640).unwrap().0, Phase::Live);
        assert_eq!((game.score, game.state(640).seconds), ([0, 0], 600));
        assert_eq!(game.force("/match end", 700).unwrap().0, Phase::Warmup);
        assert_eq!(game.advance(701, [1, 0]), None, "back to team selection");
        game.advance(702, [1, 1]);
        assert_eq!(game.force("/match end", 703).unwrap().0, Phase::Warmup);
    }

    #[test]
    fn a_team_out_of_limited_respawns_loses_at_once() {
        let live = |mut game: Game, respawns| {
            game.respawns = respawns;
            game.advance(1, [2, 2]);
            game.advance(1 + COUNTDOWN_TICKS, [2, 2]);
            assert_eq!(game.phase, Phase::Live);
            game
        };
        let at = 2 + COUNTDOWN_TICKS;
        let limit = Respawns::Team(4);

        let mut game = live(Game::new(false), limit);
        assert!(game.allow_respawn());
        game.score = [0, 9];
        assert_eq!(game.advance_with_living(at, [2, 2], [1, 1], [0; 2]), None);
        assert_eq!(
            game.advance_with_living(at, [2, 2], [1, 0], [0; 2]),
            Some(Phase::Over(Some(Team::Gold))),
            "whatever the score"
        );
        let mut both = live(Game::new(false), Respawns::None);
        assert!(!both.allow_respawn());
        both.score = [3, 9];
        assert_eq!(
            both.advance_with_living(at, [2, 2], [0, 0], [0; 2]),
            Some(Phase::Over(Some(Team::Blue))),
            "the score decides when both are out"
        );
        let mut open = live(Game::new(false), Respawns::Unlimited);
        assert_eq!(open.advance_with_living(at, [2, 2], [1, 0], [0; 2]), None);
        let mut alone = live(Game::new(false), limit);
        assert_eq!(alone.advance_with_living(at, [1, 0], [1, 0], [0; 2]), None);

        let mut capture = live(Game::new_capture(), limit);
        assert_eq!(
            capture.advance_with_living(at, [2, 2], [0, 2], [0; 2]),
            Some(Phase::Countdown)
        );
        assert_eq!(capture.score, [0, 1]);
        assert!(capture.announcement().contains("out of respawns"));

        let elimination = live(Game::new(true), Respawns::Individual(2));
        assert!(elimination.allow_respawn(), "an admin may allow some");
    }

    #[test]
    fn the_last_one_standing_wins_a_deathmatch() {
        let scores = [1, 2].map(|id| Score {
            id,
            name: format!("P{id}"),
            ..default()
        });
        let end = |soldiers: &[(u64, bool)]| last_one_standing(soldiers, &scores);
        assert_eq!(end(&[(1, true), (2, true)]), None);
        assert!(end(&[(1, false), (2, true)]).unwrap().starts_with("P2 is"));
        assert!(end(&[(1, false), (2, false)]).unwrap().contains("Nobody"));
        assert_eq!(end(&[(1, true)]), None, "alone until out");
        assert!(end(&[(1, false)]).is_some());
        assert_eq!(end(&[]), None);
    }

    #[cfg(feature = "client")]
    #[test]
    fn limited_respawns_run_out_and_return_with_the_next_match() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        std::thread::spawn(move || {
            let _ = serve(listener, Level::Range, &[], GameMode::Deathmatch);
        });
        let mut host = Client::with_latency(&addr, 0).unwrap();
        let (mut map, mut player) = host.world();
        let mut guest = Client::with_latency(&addr, 0).unwrap();
        let (mut other, mut soldier) = guest.world();
        // Runs both clients until `done`, always asking to respawn.
        let mut run = |order: Option<&str>,
                       seconds: f32,
                       done: &dyn Fn(&Client, u8, u8) -> bool| {
            // The server takes one command a second.
            for tick in 0..70 + (seconds / DT) as u32 {
                if tick == 70
                    && let Some(order) = order
                {
                    host.say(order.into());
                }
                let cmd = Input {
                    respawn: true,
                    ..default()
                };
                host.update(cmd, &mut player, &mut map).unwrap();
                guest.update(cmd, &mut soldier, &mut other).unwrap();
                if tick > 70 && done(&host, player.health.hp, guest.respawns_left().unwrap_or(99)) {
                    return true;
                }
                std::thread::sleep(Duration::from_secs_f32(DT));
            }
            false
        };
        let one = Respawns::Individual(1);
        assert!(run(Some("/respawns individual 1"), 3., &|h, _, guest| {
            h.respawns() == one && h.respawns_left() == Some(1) && guest == 1
        }));
        assert!(run(Some("/respawns team 3"), 3., &|h, _, _| h
            .console()
            .iter()
            .any(|l| l.contains("Deathmatch has no teams"))));
        assert!(run(Some("/kill"), 3., &|_, hp, _| hp == 0));
        assert!(
            run(None, 6., &|h, hp, guest| hp > 0
                && h.respawns_left() == Some(0)
                && guest == 1),
            "comes back once, at no cost to others"
        );
        assert!(run(Some("/kill"), 3., &|_, hp, _| hp == 0));
        assert!(
            !run(None, 2.5, &|_, hp, _| hp > 0),
            "stays down past the respawn delay"
        );
        assert!(
            run(None, 6., &|h, hp, _| hp > 0 && h.respawns_left() == Some(1)),
            "the next match gives the respawn back"
        );
        assert!(
            host.console()
                .iter()
                .any(|l| l.contains("is the last one standing")),
            "{:?}",
            host.console()
        );
    }

    #[test]
    fn elimination_round_win_draw_no_respawn_and_match_victory_rules() {
        let mut game = Game::new(true);
        assert!(game.allow_respawn(), "warmup allows respawn");
        assert_eq!(
            game.advance_with_living(1, [2, 2], [2, 2], [0, 0]),
            Some(Phase::Countdown)
        );
        assert!(game.allow_respawn(), "countdown allows respawn");
        assert_eq!(
            game.advance_with_living(1 + COUNTDOWN_TICKS, [2, 2], [2, 2], [0, 0]),
            Some(Phase::Live)
        );
        assert!(
            !game.allow_respawn(),
            "live elimination round disables respawns"
        );
        assert_eq!(
            game.state(1 + COUNTDOWN_TICKS).limit,
            ELIMINATION_WIN_ROUNDS
        );

        // Round 1: Gold eliminates all Blue players -> Gold wins round, enters 5s reset countdown.
        let r1 = 1 + COUNTDOWN_TICKS + 120;
        assert_eq!(
            game.advance_with_living(r1, [2, 2], [1, 0], [0, 0]),
            Some(Phase::Countdown)
        );
        assert_eq!(game.score, [1, 0]);
        assert!(game.announcement().contains("GOLD wins the round"));
        // Next round starts with round score preserved!
        let r2_start = r1 + ELIMINATION_RESET_TICKS;
        assert_eq!(
            game.advance_with_living(r2_start, [2, 2], [2, 2], [0, 0]),
            Some(Phase::Live)
        );
        assert_eq!(
            game.score,
            [1, 0],
            "round scores must persist across rounds"
        );

        // Round 2: Simultaneous last-player elimination -> Round draw (no points).
        let r2_end = r2_start + 64;
        assert_eq!(
            game.advance_with_living(r2_end, [2, 2], [0, 0], [0, 0]),
            Some(Phase::Countdown)
        );
        assert_eq!(game.score, [1, 0]);
        assert!(game.announcement().contains("Round draw"));

        // Round 3: Timer expires with more Blue survivors -> Blue wins round.
        let r3_start = r2_end + ELIMINATION_RESET_TICKS;
        assert_eq!(
            game.advance_with_living(r3_start, [2, 2], [2, 2], [0, 0]),
            Some(Phase::Live)
        );
        let r3_end = r3_start + ELIMINATION_ROUND_TICKS;
        assert_eq!(
            game.advance_with_living(r3_end, [2, 2], [1, 2], [0, 0]),
            Some(Phase::Countdown)
        );
        assert_eq!(game.score, [1, 1]);

        // Round 4: Timer expires tied on living players -> Round draw.
        let r4_start = r3_end + ELIMINATION_RESET_TICKS;
        assert_eq!(
            game.advance_with_living(r4_start, [2, 2], [2, 2], [0, 0]),
            Some(Phase::Live)
        );
        let r4_end = r4_start + ELIMINATION_ROUND_TICKS;
        assert_eq!(
            game.advance_with_living(r4_end, [2, 2], [1, 1], [0, 0]),
            Some(Phase::Countdown)
        );
        assert_eq!(game.score, [1, 1]);

        // Reaching ELIMINATION_WIN_ROUNDS (5) wins the match!
        game.score = [ELIMINATION_WIN_ROUNDS - 1, 1];
        let final_start = r4_end + ELIMINATION_RESET_TICKS;
        assert_eq!(
            game.advance_with_living(final_start, [2, 2], [2, 2], [0, 0]),
            Some(Phase::Live)
        );
        assert_eq!(
            game.advance_with_living(final_start + 64, [2, 2], [2, 0], [0, 0]),
            Some(Phase::Over(Some(Team::Gold)))
        );
        assert_eq!(game.score, [ELIMINATION_WIN_ROUNDS, 1]);
        assert_eq!(game.announcement(), "GOLD wins 5 to 1.");
    }

    #[test]
    fn team_map_uses_shared_sight_sound_and_only_its_own_sensor_cells() {
        const CLEAR: crate::sighting::Conditions = crate::sighting::Conditions::CLEAR;
        let mut map = Range::default();
        map.block("wall", vec3(0., 2., -12.), vec3(30., 4., 0.4), 0);
        let mut intel = TeamMap::default();
        let ally = Player {
            feet: vec3(0., 0., -16.),
            ..default()
        };
        let observer = Player::default();
        let mut foe = Player {
            feet: vec3(3., 0., -19.),
            ..default()
        };
        let gold = Some(Team::Gold);
        let blue = Some(Team::Blue);
        let mut shots = std::collections::HashMap::new();
        let soldiers = [(1, gold, &observer), (2, gold, &ally), (3, blue, &foe)];
        intel.scan(&map, 0., Team::Gold, &soldiers, &shots, &[], CLEAR);
        assert_eq!(intel.blips[0].at, foe.feet.xz());
        let last = foe.feet;
        foe.feet.x += 2.;
        foe.speed.x = 3.;
        let pair = [(1, gold, &observer), (3, blue, &foe)];
        intel.scan(&map, 6., Team::Gold, &pair, &shots, &[], CLEAR);
        assert_eq!(intel.blips[0].at, last.xz());
        assert!(intel.blips[0].alpha < 1.);
        let sensor = Deployed {
            team: blue,
            owner: 3,
            pos: foe.feet,
            age: 0.,
        };
        intel.scan(&map, 8., Team::Gold, &pair, &shots, &[sensor], CLEAR);
        assert!(intel.blips.is_empty());
        intel.scan(
            &map,
            9.,
            Team::Gold,
            &pair,
            &shots,
            &[Deployed {
                team: gold,
                owner: 1,
                ..sensor
            }],
            CLEAR,
        );
        assert_eq!(intel.blips[0].at, faint_position(foe.feet).xz());
        assert!(!intel.blips[0].exact);
        shots.insert(3, 1);
        intel.scan(&map, 10., Team::Gold, &pair, &shots, &[], CLEAR);
        assert!(!intel.blips[0].exact);
        assert_ne!(intel.blips[0].at, foe.feet.xz());
        intel.scan(&map, 12., Team::Gold, &pair, &shots, &[], CLEAR);
        assert!(intel.blips.is_empty());

        // Bots read the same map, so the admin's mode limits it too. Here a
        // sensor picks up an enemy who is heard but not seen.
        let ours = Deployed {
            team: gold,
            owner: 1,
            ..sensor
        };
        shots.insert(3, 2);
        let mut blips = |mode| {
            intel.mode = mode;
            intel.scan(&map, 13., Team::Gold, &pair, &shots, &[ours], CLEAR);
            intel.blips.len()
        };
        let only = |words| radar::EnemyMap::parse(words).unwrap();
        assert_eq!(blips(radar::EnemyMap::ON), 2);
        assert_eq!(blips(only("los+noise")), 1);
        assert_eq!(blips(only("los")), 0);
        assert_eq!(blips(only("noise+sensor")), 2);
        assert_eq!(blips(only("sensor")), 1);
        assert_eq!(blips(radar::EnemyMap::OFF), 0);
    }

    #[cfg(feature = "client")]
    #[test]
    fn admins_tune_the_game_for_everyone_and_test_kit_for_themselves() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        std::thread::spawn(move || {
            let _ = serve(listener, Level::Range, &[], GameMode::Deathmatch);
        });
        let mut host = Client::with_latency(&addr, 0).unwrap();
        let (mut map, mut player) = host.world();
        let mut guest = Client::with_latency(&addr, 0).unwrap();
        let (mut other, mut soldier) = guest.world();
        guest.say("/logout".into());
        // Each step waits out the one-second command throttle first.
        type Done<'a> = &'a dyn Fn(&Client, &Client, &Player) -> bool;
        let mut step = |by_host: bool, command: &str, keys: Input, done: Done| {
            for tick in 0..64 * 5 {
                if tick == 70 {
                    let sender = if by_host { &mut host } else { &mut guest };
                    sender.say(command.into());
                }
                host.update(keys, &mut player, &mut map).unwrap();
                guest.update(default(), &mut soldier, &mut other).unwrap();
                if tick > 70 && done(&host, &guest, &player) {
                    return host.correction;
                }
                std::thread::sleep(Duration::from_secs_f32(DT));
            }
            panic!("{command}: {:?}, {:?}", host.tuning(), guest.tuning());
        };
        let refused = |g: &Client, why: &str| g.console().iter().any(|s| s.contains(why));
        for command in ["/tune sprint=30", "/ammo on", "/heal"] {
            step(false, command, default(), &|h, g, _| {
                refused(g, "Only server admins can")
                    && h.tuning() == Tuning::default()
                    && !g.endless()
            });
        }
        step(true, "/tune sprint=25 fall=6", default(), &|h, g, p| {
            [h.tuning(), g.tuning(), p.tuning].iter().all(|t| {
                t.text(Knob::SprintForward) == "25.0 km/h" && t.get(Knob::FallHeight) == 6.
            })
        });
        // The client predicts the new pace as the server runs it.
        let run = Input {
            movement: Vec2::NEG_Y,
            jog: true,
            ..default()
        };
        let drift = step(true, "/ammo on", run, &|h, g, p| {
            h.endless() && !g.endless() && p.speed.xz().length() * 3.6 > 24.9
        });
        assert!(drift < 0.01, "prediction drifts {drift} m");
        // Endless ammunition outlasts far more than a magazine.
        let trigger = Input {
            fire: true,
            ..default()
        };
        step(true, "/heal", trigger, &|h, _, p| {
            p.reload == 0. && refused(h, "restored their own health")
        });
    }

    #[test]
    fn hanging_up_delivers_the_last_notice_despite_unread_input() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let mut client = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let mut wire = Wire::new(listener.accept().unwrap().0).unwrap();
        client.write_all(&[7; 20_000]).unwrap();
        std::thread::sleep(Duration::from_millis(50));
        wire.send(&transport::Reply::Notice("Switching map".into()))
            .unwrap();
        assert!(!wire.hang_up(), "the client has not closed yet");
        // Input that crosses the notice on the way must not reset it either.
        client.write_all(&[7; 1000]).unwrap();
        std::thread::sleep(Duration::from_millis(50));
        assert!(!wire.hang_up());
        let mut heard = vec![];
        client.read_to_end(&mut heard).unwrap();
        assert!(heard.ends_with(b"Switching map"), "{heard:?}");
        drop(client);
        std::thread::sleep(Duration::from_millis(50));
        assert!(wire.hang_up());
    }

    #[cfg(feature = "client")]
    #[test]
    fn a_map_and_mode_change_together_in_one_restart() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        std::thread::spawn(move || {
            let _ = serve(listener, Level::Range, &[2], GameMode::Deathmatch);
        });
        let mut host = Client::with_latency(&addr, 0).unwrap();
        let (mut map, mut player) = host.world();
        for (command, answer) in [
            ("/map embassy pinball", "Unknown mode"),
            (
                "/map embassy capture",
                "switched map to embassy and mode to Capture",
            ),
        ] {
            let mut heard = false;
            for tick in 0..64 * 5 {
                if tick == 70 {
                    host.say(command.into());
                }
                let alive = host.update(default(), &mut player, &mut map).is_ok();
                heard = host.console().iter().any(|s| s.contains(answer));
                if heard || !alive {
                    break;
                }
                std::thread::sleep(Duration::from_secs_f32(DT));
            }
            assert!(heard, "{command}: {:?}", host.console());
        }
        // Whoever joins next lands in both at once.
        let mut next = Client::with_latency(&addr, 0).unwrap();
        let (mut map, mut player) = next.world();
        assert_eq!(map.3, Level::Embassy);
        for _ in 0..200 {
            next.update(default(), &mut player, &mut map).unwrap();
            if next.game().is_some_and(|g| g.mode == GameMode::Capture)
                && next.scores().iter().any(|s| s.bot)
                && next.scores().iter().all(|s| s.team.is_some())
            {
                return;
            }
            std::thread::sleep(Duration::from_secs_f32(DT));
        }
        panic!("{:?} {:?}", next.game(), next.scores());
    }

    #[cfg(feature = "client")]
    #[test]
    fn admins_set_the_enemy_minimap_for_current_and_joining_players() {
        let sensor = radar::EnemyMap::parse("sensor").unwrap();
        let los_noise = radar::EnemyMap::parse("los+noise").unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        std::thread::spawn(move || {
            let _ = serve(listener, Level::Range, &[], GameMode::Team);
        });
        let mut host = Client::with_latency(&addr, 0).unwrap();
        let (mut map, mut player) = host.world();
        let mut guest = Client::with_latency(&addr, 0).unwrap();
        let (mut other, mut soldier) = guest.world();
        guest.say("/logout".into());
        // Each step waits out the one-second command throttle first.
        let mut step = |by_host: bool, command: &str, done: &dyn Fn(&Client, &Client) -> bool| {
            for tick in 0..64 * 4 {
                if tick == 70 {
                    let sender = if by_host { &mut host } else { &mut guest };
                    sender.say(command.into());
                }
                host.update(default(), &mut player, &mut map).unwrap();
                guest.update(default(), &mut soldier, &mut other).unwrap();
                if tick > 70 && done(&host, &guest) {
                    return;
                }
                std::thread::sleep(Duration::from_secs_f32(DT));
            }
            panic!("{command}: {:?}, {:?}", host.enemy_map(), guest.enemy_map());
        };
        let both =
            |mode| move |h: &Client, g: &Client| h.enemy_map() == mode && g.enemy_map() == mode;
        step(true, "/minimap los+noise", &both(los_noise));
        step(true, "/minimap Sensors only", &both(sensor));
        step(false, "/minimap default", &|h, g| {
            both(sensor)(h, g)
                && g.console()
                    .iter()
                    .any(|s| s.contains("Only server admins can change the minimap"))
        });
        let mut late = Client::with_latency(&addr, 0).unwrap();
        let (mut third, mut newcomer) = late.world();
        for _ in 0..160 {
            late.update(default(), &mut newcomer, &mut third).unwrap();
            if late.enemy_map() == sensor {
                return;
            }
            std::thread::sleep(Duration::from_secs_f32(DT));
        }
        panic!("the late joiner was not told: {:?}", late.enemy_map());
    }

    #[test]
    fn sensors_show_moving_enemies_to_their_side_only() {
        let sensor = Deployed {
            owner: 1,
            team: Some(Team::Gold),
            pos: vec3(0., 0.1, 0.),
            age: 0.,
        };
        let moving = |x: f32, speed: f32, shuffle: bool| Player {
            feet: vec3(x, 0., 3.),
            speed: vec3(speed, 0., 0.),
            shuffle,
            ..default()
        };
        let sprinter = moving(9.3, 6., false);
        let walker = moving(-5.3, 3.8, false);
        let shuffler = moving(4., 1.5, true);
        let still = moving(2., 0., false);
        let friend = moving(1., 6., false);
        let far = moving(40., 6., false);
        let soldiers = [
            (1, Some(Team::Gold), &friend),
            (2, Some(Team::Gold), &friend),
            (3, Some(Team::Blue), &walker),
            (4, Some(Team::Blue), &sprinter),
            (5, Some(Team::Blue), &shuffler),
            (6, Some(Team::Blue), &still),
            (7, Some(Team::Blue), &far),
        ];
        let shown = |id, team| sensor_contacts(&[sensor], id, team, soldiers.iter().copied());
        let gold = shown(2, Some(Team::Gold));
        assert_eq!(
            gold,
            vec![
                Contact {
                    pos: sprinter.feet,
                    reading: Reading::Clear
                },
                Contact {
                    pos: vec3(-6., 0., 2.),
                    reading: Reading::Faint
                },
            ],
            "a teammate sees the sprinter exactly and the walker's square only"
        );
        assert_eq!(shown(1, Some(Team::Gold)), gold, "the owner sees the same");
        assert!(
            shown(3, Some(Team::Blue)).is_empty(),
            "the enemy sees nothing"
        );
        // Without teams a sensor serves its owner alone and reports everyone else.
        let lone = Deployed {
            team: None,
            ..sensor
        };
        let free = |id| sensor_contacts(&[lone], id, None, soldiers.iter().copied());
        // The other "friend" now counts too: 2 sprinting, 3 walking, 4 sprinting.
        assert_eq!(free(1).len(), 3, "{:?}", free(1));
        assert!(free(2).is_empty());
        // A crowd is capped to fit the snapshot, sprinters first.
        let crowd: Vec<_> = (10..30).map(|id| (id, Some(Team::Blue), &walker)).collect();
        let mut many = crowd.clone();
        many.push((4, Some(Team::Blue), &sprinter));
        let capped = sensor_contacts(&[sensor], 2, Some(Team::Gold), many.into_iter());
        assert_eq!(capped.len(), SENT_CONTACTS);
        assert_eq!(capped[0].reading, Reading::Clear);
    }

    #[test]
    fn a_bullet_or_blast_close_to_a_sensor_destroys_it() {
        let sensor = Deployed {
            owner: 1,
            team: None,
            pos: vec3(0., 0.1, -20.),
            age: 0.,
        };
        let shot = |end: Vec3| Shot {
            tracer: false,
            strike: None,
            eye: vec3(0., 1.6, 0.),
            aim: end,
            end,
            muzzle: vec3(0., 1.5, 0.),
            hit: None,
            entry: None,
        };
        // A round into the ground just past it passes through it.
        assert!(sensor.struck(&[shot(vec3(0., 0., -21.))], &[]));
        // One a hand's width to the side, or stopping short, misses.
        assert!(!sensor.struck(&[shot(vec3(0.4, 0., -21.))], &[]));
        assert!(!sensor.struck(&[shot(vec3(0., 0.5, -14.))], &[]));
        assert!(sensor.struck(&[], &[vec3(3., 0., -20.)]));
        assert!(!sensor.struck(&[], &[vec3(6., 0., -20.)]));
    }

    #[test]
    fn a_snapshot_marks_the_nearest_sensors_that_are_yours_or_your_teams() {
        let at = |owner, team, x: f32| Deployed {
            owner,
            team,
            pos: vec3(x, 0.1, 0.),
            age: 0.,
        };
        let (gold, blue) = (Some(Team::Gold), Some(Team::Blue));
        let sensors = [
            at(3, blue, 2.),
            at(1, gold, 4.),
            at(2, gold, 1.),
            at(4, blue, 3.),
            at(5, gold, 9.),
        ];
        let (sent, ours) = sent_sensors(&sensors, 1, gold, Vec3::ZERO);
        let xs: Vec<_> = sent.iter().map(|p| p.x).collect();
        assert_eq!(xs, [1., 2., 3., 4.], "the nearest four");
        assert_eq!(ours, 0b1001, "a teammate's and their own, not Blue's");
        assert_eq!(sent_sensors(&sensors, 3, blue, Vec3::ZERO).1, 0b0110);
        // Without teams only your own sensor is yours.
        let lone = [at(1, None, 1.), at(2, None, 2.)];
        assert_eq!(sent_sensors(&lone, 2, None, Vec3::ZERO).1, 0b10);
    }

    #[test]
    fn binocular_marks_reach_the_marker_and_their_team_but_never_the_enemy() {
        let (gold, blue) = (Some(Team::Gold), Some(Team::Blue));
        let mut marks = vec![];
        place_mark(&mut marks, 1, gold, vec3(5., 0., 0.));
        place_mark(&mut marks, 2, gold, vec3(2., 0., 0.));
        place_mark(&mut marks, 3, blue, vec3(1., 0., 0.));
        let xs = |marks: &[Mark], id, team| -> Vec<f32> {
            sent_marks(marks, id, team).iter().map(|p| p.x).collect()
        };
        assert_eq!(
            xs(&marks, 1, gold),
            [2., 5.],
            "own and a teammate's, newest first"
        );
        assert_eq!(
            xs(&marks, 4, gold),
            [2., 5.],
            "a teammate who marked nothing sees both"
        );
        assert_eq!(xs(&marks, 3, blue), [1.], "Blue sees only its own");
        assert_eq!(attack_order(&marks, gold), Some(Vec3::X * 2.));
        assert_eq!(attack_order(&marks, blue), Some(Vec3::X));
        // A new mark replaces the soldier's last one.
        place_mark(&mut marks, 1, gold, vec3(9., 0., 0.));
        assert_eq!(xs(&marks, 1, gold), [9., 2.]);
        assert_eq!(attack_order(&marks, gold), Some(Vec3::X * 9.));
        assert_eq!(attack_order(&marks, blue), Some(Vec3::X));
        // Without teams a mark is its owner's alone.
        let mut lone = vec![];
        place_mark(&mut lone, 1, None, Vec3::X);
        assert_eq!(sent_marks(&lone, 1, None), [Vec3::X]);
        assert!(sent_marks(&lone, 2, None).is_empty());
        assert_eq!(attack_order(&lone, None), None);
        assert_eq!(attack_order(&lone, gold), None);
        // A player is sent at most SENT_MARKS, the newest.
        let many: Vec<_> = (0..9)
            .map(|i| Mark {
                owner: i,
                team: gold,
                pos: Vec3::X * i as f32,
                age: 0.,
            })
            .collect();
        assert_eq!(sent_marks(&many, 0, gold).len(), SENT_MARKS);
    }

    #[test]
    fn binoculars_come_up_on_aim_and_the_trigger_marks_instead_of_firing() {
        let map = Range::layout();
        let mut p = Player::default();
        assert!(p.carries(WeaponSlot::Binoculars), "default kit");
        let ammo = p.ammo;
        let look = |aim, fire, switch| Input {
            aim,
            fire,
            switch,
            pitch: -0.2,
            ..default()
        };
        look(false, false, Some(WeaponSlot::Binoculars)).apply(&mut p, &map);
        assert_eq!(p.slot, WeaponSlot::Binoculars);
        for _ in 0..60 {
            let fire = look(false, true, None);
            assert!(fire.apply(&mut p, &map).is_none());
            assert!(!fire.marks(&p), "lowered, the trigger marks nothing");
        }
        assert!(p.binocular_target(&map).is_none(), "lowered, no reading");
        for _ in 0..60 {
            look(true, false, None).apply(&mut p, &map);
        }
        assert!(p.binoculars_up());
        let fire = look(true, true, None);
        assert!(fire.apply(&mut p, &map).is_none(), "no shot leaves");
        assert!(fire.marks(&p));
        assert_eq!(p.ammo, ammo);
        let at = p.binocular_target(&map).expect("the ground ahead");
        let range = p.eye().distance(at);
        let flat = (p.eye().y - at.y) / 0.2f32.tan();
        assert!((range - flat).abs() < 0.5 + 0.1 * flat, "{range} vs {flat}");
        // Straight up there is only sky: no reading.
        p.pitch = 1.4;
        assert!(p.binocular_target(&map).is_none());
    }

    #[cfg(feature = "client")]
    #[test]
    fn a_binocular_mark_reaches_its_marker_but_not_another_side() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        std::thread::spawn(move || {
            let _ = serve(listener, Level::Range, &[], GameMode::Deathmatch);
        });
        let mut owner = Client::with_latency(&addr, 0).unwrap();
        let mut enemy = Client::with_latency(&addr, 0).unwrap();
        let (mut map, mut player) = owner.world();
        let (mut other_map, mut other) = enemy.world();
        let (mut marked, mut glasses_seen) = (None, false);
        for tick in 0..200u32 {
            let cmd = Input {
                switch: (tick == 16).then_some(WeaponSlot::Binoculars),
                aim: tick > 20,
                fire: tick == 80,
                yaw: player.yaw,
                pitch: -0.2,
                ..default()
            };
            if tick == 80 {
                marked = player.binocular_target(&map);
            }
            owner.update(cmd, &mut player, &mut map).unwrap();
            enemy
                .update(
                    Input {
                        yaw: other.yaw,
                        ..default()
                    },
                    &mut other,
                    &mut other_map,
                )
                .unwrap();
            assert!(
                enemy.marks.is_empty(),
                "tick {tick}: the enemy never sees it"
            );
            // The enemy sees the binoculars in hand, not the rifle (#723).
            let pose = enemy.others.iter().find(|o| o.id == owner.id);
            if let Some(pose) = pose {
                if tick < 10 {
                    assert!(!pose.glasses, "tick {tick}: the rifle comes first");
                }
                glasses_seen |= pose.glasses;
            }
            if tick > 100 {
                break;
            }
            std::thread::sleep(Duration::from_secs_f32(DT));
        }
        let marked = marked.expect("binoculars up by the trigger pull");
        assert_eq!(owner.marks.len(), 1, "the marker sees their mark");
        assert!(
            owner.marks[0].distance(marked) < 0.2,
            "{} vs {marked}",
            owner.marks[0]
        );
        assert_eq!(player.slot, WeaponSlot::Binoculars);
        assert!(glasses_seen, "the other side sees the binoculars in hand");
    }

    #[test]
    fn a_motion_sensor_reports_an_enemy_sprinting_past_but_not_a_shuffle() {
        let map = Range::layout();
        // The owner sets the sensor down the way the server does it.
        let mut owner = Player::default();
        let mut at = None;
        for tick in 0..64 {
            let cmd = Input {
                switch: (tick == 0).then_some(WeaponSlot::Sensor),
                fire: tick > 0,
                ..default()
            };
            cmd.apply(&mut owner, &map);
            if cmd.deploys(&owner) {
                at = owner.deploy_sensor(&map);
                if at.is_some() {
                    break;
                }
            }
        }
        let sensor = Deployed {
            owner: 1,
            team: None,
            pos: at.expect("the sensor goes down"),
            age: 0.,
        };
        assert_eq!(owner.sensors, 0);
        // In free-for-all both players find the sensor; only the owner rings it.
        assert_eq!(
            sent_sensors(&[sensor], 1, None, owner.feet),
            (vec![sensor.pos], 1)
        );
        assert_eq!(
            sent_sensors(&[sensor], 2, None, owner.feet),
            (vec![sensor.pos], 0)
        );
        // The enemy stands, shuffles, walks and sprints away over open ground.
        let mut enemy = Player {
            feet: owner.feet + vec3(5., 0., 0.),
            ..default()
        };
        let mut readings = vec![];
        for (phase, (shuffle, walk, jog)) in [
            (false, false, false),
            (true, true, false),
            (false, true, false),
            (false, true, true),
        ]
        .into_iter()
        .enumerate()
        {
            for tick in 0..60 {
                Input {
                    movement: if walk { vec2(0., -1.) } else { Vec2::ZERO },
                    shuffle,
                    jog,
                    yaw: -std::f32::consts::FRAC_PI_2,
                    ..default()
                }
                .apply(&mut enemy, &map);
                let soldiers = [(1, None, &owner), (2, None, &enemy)];
                assert!(
                    sensor_contacts(&[sensor], 2, None, soldiers.into_iter()).is_empty(),
                    "an enemy never sees the owner's contacts"
                );
                let contacts = sensor_contacts(&[sensor], 1, None, soldiers.into_iter());
                assert!(contacts.len() <= 1, "{contacts:?}");
                let reading = contacts.first().map(|c| c.reading);
                if let Some(contact) = contacts.first() {
                    let pos = match contact.reading {
                        Reading::Clear => enemy.feet,
                        Reading::Faint => faint_position(enemy.feet),
                    };
                    assert_eq!(contact.pos, pos);
                }
                // Skip the first ticks of each phase while the pace changes.
                if tick >= 20 {
                    readings.push((phase, reading));
                }
            }
        }
        assert!(
            enemy.feet.distance(sensor.pos) < SENSOR_RADIUS,
            "the enemy stays in range"
        );
        let seen = |phase| {
            readings
                .iter()
                .filter(|(p, _)| *p == phase)
                .map(|(_, r)| *r)
                .collect::<Vec<_>>()
        };
        assert!(seen(0).iter().all(Option::is_none), "{readings:?}");
        assert!(seen(1).iter().all(Option::is_none), "{readings:?}");
        assert!(
            seen(2).iter().all(|r| *r == Some(Reading::Faint)),
            "{readings:?}"
        );
        assert!(
            seen(3).iter().all(|r| *r == Some(Reading::Clear)),
            "{readings:?}"
        );
    }

    /// #329: the match state names the team gaining on the zone, and
    /// nobody while it is empty, contested or between rounds.
    #[test]
    fn squad_orders_follow_live_objectives_and_forget_friendly_losses() {
        let mut game = Game::new_capture();
        assert!(game.squad(0, Team::Blue, 0, 3, 2).site.is_none());
        game.phase = Phase::Live;
        game.go_live(0);
        game.last_loss[Team::Blue.index()] = Some((10, Vec3::X));
        let order = game.squad(11, Team::Blue, 1, 3, 2);
        assert!(order.numbers.is_gt());
        assert_eq!(order.loss, Some(Vec3::X));
        assert!(!order.site.unwrap().guard);
        assert!(game.squad(11, Team::Gold, 1, 2, 3).loss.is_none());
        game.capturing = Some(Team::Blue);
        assert!(game.squad(11, Team::Blue, 3, 4, 3).site.unwrap().guard);
        assert!(game.squad(522, Team::Blue, 1, 2, 3).loss.is_none());
        game.go_live(12);
        assert!(game.squad(12, Team::Blue, 0, 1, 1).loss.is_none());
    }

    #[test]
    fn bots_must_hold_the_site_and_switch_duties_after_a_plant() {
        let mut game = Game::new_snd();
        game.phase = Phase::Live;
        game.go_live(0);
        let mut bot = Computer::new(Level::Range, 0, 3, 0);
        bot.team = Some(Team::Gold);
        bot.player.feet = Vec3::ZERO;
        assert!(game.squad(1, Team::Blue, 0, 1, 1).site.unwrap().guard);
        for tick in 1..64 {
            assert!(game.bot_site_action(tick, &mut bot).is_none());
        }
        bot.player.feet = Vec3::X * 6.;
        assert!(game.bot_site_action(64, &mut bot).is_none());
        bot.player.feet = Vec3::ZERO;
        for tick in 65..128 {
            assert!(game.bot_site_action(tick, &mut bot).is_none());
        }
        assert!(game.bot_site_action(128, &mut bot).is_some());
        assert_eq!(game.site, Site::Planted);
        assert!(game.squad(129, Team::Gold, 0, 1, 1).site.unwrap().guard);
        assert!(!game.squad(129, Team::Blue, 0, 1, 1).site.unwrap().guard);
        bot.team = Some(Team::Blue);
        for tick in 129..192 {
            assert!(game.bot_site_action(tick, &mut bot).is_none());
        }
        assert!(game.bot_site_action(192, &mut bot).is_some());
        assert_eq!(game.site, Site::Defused);
    }

    #[test]
    fn a_bot_can_reach_the_embassy_objective() {
        let map = Level::Embassy.build();
        let mut game = Game::new_snd();
        game.phase = Phase::Live;
        game.go_live(0);
        let mut nav = crate::nav::Nav::default();
        for (x, z) in [(-11., -2.), (11., -2.)] {
            let mut bot = Computer::new(Level::Embassy, 0, 3, 0);
            bot.team = Some(Team::Gold);
            bot.player.feet = vec3(x, 0., z);
            for tick in 1..=64 * 25 {
                nav.begin_tick();
                bot.brain.orders(
                    &map,
                    bot.player.feet,
                    0,
                    None,
                    game.squad(tick, Team::Gold, 0, 1, 1),
                );
                let input = bot.brain.think(&map, &mut nav, &bot.player, &[]);
                input.apply(&mut bot.player, &map);
                if in_capture_zone(bot.player.feet, true) {
                    break;
                }
            }
            assert!(
                in_capture_zone(bot.player.feet, true),
                "from {x} to {:?}",
                bot.player.feet
            );
        }
    }

    #[test]
    fn the_match_state_names_the_team_capturing_the_zone() {
        let mut game = Game::new_capture();
        game.advance_with_living(1, [2, 2], [2, 2], [1, 0]);
        assert_eq!(game.state(1).capturing, None, "not before the match");
        let start = 1 + COUNTDOWN_TICKS;
        game.advance_with_living(start, [2, 2], [2, 2], [1, 0]);
        let mut tick = start;
        let mut step = |game: &mut Game, in_zone| {
            tick += 1;
            game.advance_with_living(tick, [2, 2], [2, 2], in_zone);
            game.state(tick).capturing
        };
        assert_eq!(step(&mut game, [1, 0]), Some(Team::Gold));
        assert_eq!(step(&mut game, [1, 1]), None, "contested");
        assert_eq!(step(&mut game, [0, 0]), None, "empty");
        // Blue alone wins back Gold's progress first; that is gaining too.
        assert_eq!(step(&mut game, [0, 2]), Some(Team::Blue));
        // Gold holds it to the end: the next round starts with clear air.
        let won = (0..2 * CAPTURE_HOLD_TICKS).find_map(|_| {
            step(&mut game, [1, 0]);
            (game.phase != Phase::Live).then_some(game.phase)
        });
        assert_eq!(won, Some(Phase::Countdown));
        assert_eq!(game.state(tick).capturing, None);
        assert_eq!(game.capturing, None);
    }

    #[test]
    fn capture_smoke_zone_counts_prone_players_pauses_when_contested_and_awards_round_after_hold() {
        // Living prone player inside 4.5 m smoke zone counts; dead or outside does not.
        assert!(in_capture_zone(vec3(2.0, 0., -2.0), true));
        assert!(!in_capture_zone(vec3(2.0, 0., -2.0), false));
        assert!(!in_capture_zone(vec3(6.0, 0., 0.), true));

        let mut game = Game::new_capture();
        assert_eq!(
            game.advance_with_living(1, [2, 2], [2, 2], [0, 0]),
            Some(Phase::Countdown)
        );
        let start = 1 + COUNTDOWN_TICKS;
        assert_eq!(
            game.advance_with_living(start, [2, 2], [2, 2], [0, 0]),
            Some(Phase::Live)
        );

        // Red holds smoke zone uncontested for half the hold duration.
        let half = (CAPTURE_HOLD_TICKS / 2) as u64;
        for dt in 1..=half {
            assert_eq!(
                game.advance_with_living(start + dt, [2, 2], [2, 2], [1, 0]),
                None
            );
        }
        let mid_progress = game.capture_ticks[0];
        assert_eq!(mid_progress, half as i32);

        // Blue enters the smoke zone -> contested, progress pauses cleanly without resetting.
        for dt in 1..=30 {
            assert_eq!(
                game.advance_with_living(start + half + dt, [2, 2], [2, 2], [1, 1]),
                None
            );
        }
        assert_eq!(game.capture_ticks[0], mid_progress);

        // Red clears Blue and finishes the uncontested hold -> Red captures round!
        let mut tick = start + half + 30;
        let mut won = None;
        for _ in 0..CAPTURE_HOLD_TICKS {
            tick += 1;
            if let Some(phase) = game.advance_with_living(tick, [2, 2], [2, 2], [1, 0]) {
                won = Some(phase);
                break;
            }
        }
        assert_eq!(won, Some(Phase::Countdown));
        assert_eq!(game.score, [1, 0]);
        assert!(game.announcement().contains("GOLD captured the smoke zone"));
        // Recordings see the capture until the next round goes live (#255).
        assert_eq!(game.state(tick).site, Site::Captured(Team::Gold));
    }

    #[test]
    fn search_and_destroy_models_plant_detonation_defuse_elimination_and_halftime_side_swap() {
        let mut game = Game::new_snd();
        assert_eq!(game.attackers, Some(Team::Gold));
        assert_eq!(
            game.advance_with_living(1, [2, 2], [2, 2], [0, 0]),
            Some(Phase::Countdown)
        );
        let mut t = 1 + COUNTDOWN_TICKS;
        assert_eq!(
            game.advance_with_living(t, [2, 2], [2, 2], [0, 0]),
            Some(Phase::Live)
        );
        assert!(
            !game.allow_respawn(),
            "S&D disables respawns during live rounds"
        );

        // Defenders cannot plant; attackers outside site cannot plant.
        assert!(
            game.plant_bomb(t + 10, Team::Blue, Vec3::ZERO, true)
                .is_err()
        );
        assert!(
            game.plant_bomb(t + 10, Team::Gold, vec3(10., 0., 0.), true)
                .is_err()
        );

        // Round 1: Red plants at site, even if all Red players die afterward defenders must defuse; detonation awards Red.
        assert!(
            game.plant_bomb(t + 10, Team::Gold, Vec3::ZERO, true)
                .is_ok()
        );
        assert_eq!(
            game.advance_with_living(t + 20, [2, 2], [0, 1], [0, 0]),
            None
        );
        assert_eq!(game.state(t + 20).site, Site::Planted);
        t += 10 + SND_BOMB_TICKS;
        assert_eq!(
            game.advance_with_living(t, [2, 2], [0, 1], [0, 0]),
            Some(Phase::Countdown)
        );
        assert_eq!(game.score, [1, 0]);
        assert!(game.announcement().contains("target destroyed"));
        assert_eq!(game.state(t).site, Site::Destroyed);

        // Round 2: Red plants, Blue defuses -> Blue wins round.
        t += ELIMINATION_RESET_TICKS;
        assert_eq!(
            game.advance_with_living(t, [2, 2], [2, 2], [0, 0]),
            Some(Phase::Live)
        );
        assert_eq!(
            game.state(t).site,
            Site::Open,
            "a new round clears the site"
        );
        assert!(
            game.plant_bomb(t + 10, Team::Gold, Vec3::ZERO, true)
                .is_ok()
        );
        assert!(game.defuse_bomb(Team::Blue, Vec3::ZERO, true).is_ok());
        assert_eq!(
            game.advance_with_living(t + 11, [2, 2], [1, 1], [0, 0]),
            Some(Phase::Countdown)
        );
        assert_eq!(game.score, [1, 1]);
        assert!(game.announcement().contains("bomb defused"));
        // The round ends on the defuse's tick, yet the snapshot still says so.
        assert_eq!(game.state(t + 11).site, Site::Defused);

        // Round 3: Timer expires before plant -> Defenders (Blue) win.
        t += 11 + ELIMINATION_RESET_TICKS;
        assert_eq!(
            game.advance_with_living(t, [2, 2], [2, 2], [0, 0]),
            Some(Phase::Live)
        );
        t += ELIMINATION_ROUND_TICKS;
        assert_eq!(
            game.advance_with_living(t, [2, 2], [1, 1], [0, 0]),
            Some(Phase::Countdown)
        );
        assert_eq!(game.score, [1, 2]);

        // Round 4 (halftime): Gold eliminates Blue -> Gold wins round 4 and sides swap (Blue attacks, Gold defends)!
        t += ELIMINATION_RESET_TICKS;
        assert_eq!(
            game.advance_with_living(t, [2, 2], [2, 2], [0, 0]),
            Some(Phase::Live)
        );
        t += 64;
        assert_eq!(
            game.advance_with_living(t, [2, 2], [1, 0], [0, 0]),
            Some(Phase::Countdown)
        );
        assert_eq!(game.score, [2, 2]);
        assert_eq!(
            game.attackers,
            Some(Team::Blue),
            "halftime should swap attackers to Blue"
        );
        assert!(game.announcement().contains("Halftime side swap"));
    }

    #[test]
    fn admin_map_switch_validates_target_rejects_guests_and_keeps_current_map_on_error() {
        assert_eq!(parse_level("range"), Some(Level::Range));
        assert_eq!(parse_level("EMBASSY"), Some(Level::Embassy));
        assert_eq!(parse_level("castle"), Some(Level::Castle));
        assert_eq!(parse_level("unknown"), None);

        // Guests / non-admins cannot switch maps.
        assert!(validate_map_switch("embassy", "/map range", false, &[]).is_err());
        let mut pending = None;
        assert!(reload_map("range", false, false, &mut pending).is_err());
        assert!(reload_map("range", true, true, &mut pending).is_err());
        assert!(pending.is_none());
        // Unknown or same map rejected with actionable error.
        assert!(validate_map_switch("embassy", "/map embassy", true, &[]).is_err());
        assert!(validate_map_switch("embassy", "/map moon", true, &[]).is_err());
        // Authorized admin switching to a valid bundled map succeeds with matching revision.
        let (slug, target, rev, bytes, _scene) =
            validate_map_switch("embassy", "/map range", true, &[])
                .expect("valid admin map switch");
        assert_eq!(slug, "range");
        assert_eq!(target, Level::Range);
        assert_eq!(rev, Level::Range.revision().unwrap());
        assert!(!bytes.is_empty());
    }

    #[cfg(feature = "client")]
    #[test]
    fn a_held_client_stays_out_of_the_world_until_it_spawns() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        std::thread::spawn(move || serve(listener, Level::Range, &[], GameMode::Deathmatch));
        let mut seen = Client::with_latency(&addr, 0).unwrap();
        let mut held = Client::join_held(&addr, 0, None, |_| {}).unwrap();
        assert!(held.loading());
        // A name given while loading arrives with the spawn.
        held.identify("name:Finch".into()).unwrap();
        let (mut seen_world, mut held_world) = (seen.world(), held.world());
        let mut tick = |seen: &mut Client, held: &mut Client| {
            seen.update(Input::default(), &mut seen_world.1, &mut seen_world.0)
                .unwrap();
            held.update(Input::default(), &mut held_world.1, &mut held_world.0)
                .unwrap();
            std::thread::sleep(Duration::from_millis(15));
        };
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(1) {
            tick(&mut seen, &mut held);
            assert!(
                seen.others.is_empty(),
                "a loading player is not in the world"
            );
            assert_eq!(held.id, 0);
        }
        held.spawn().unwrap();
        assert!(!held.loading());
        let start = Instant::now();
        while seen.others.is_empty() || held.id == 0 || held.verified_name() != Some("Finch") {
            assert!(
                start.elapsed() < Duration::from_secs(20),
                "the spawn never landed"
            );
            tick(&mut seen, &mut held);
        }
        assert!(held.error.is_none() && seen.error.is_none());
    }

    #[test]
    fn server_metrics_render_valid_prometheus_text() {
        let out = format_server_metrics(3, 1, 2, 6400, 4, 1850);
        assert!(out.contains("firstcontact_server_players 3\n"));
        assert!(out.contains("firstcontact_server_bots 1\n"));
        assert!(out.contains("firstcontact_server_udp_peers 2\n"));
        assert!(out.contains("firstcontact_server_ticks_total 6400\n"));
        assert!(out.contains("firstcontact_server_late_ticks_total 4\n"));
        assert!(out.contains("firstcontact_server_max_late_us 1850\n"));
    }

    #[test]
    fn the_rotation_moves_on_to_the_next_map_and_wraps_round() {
        let rotation: Vec<String> = ["embassy", "range", "castle"].map(String::from).into();
        assert_eq!(next_in_rotation(&rotation, "embassy"), Some("range"));
        assert_eq!(next_in_rotation(&rotation, "castle"), Some("embassy"));
        // A map outside the rotation goes back to its start.
        assert_eq!(next_in_rotation(&rotation, "wilderness"), Some("embassy"));
        // One map, or none, never switches.
        assert_eq!(next_in_rotation(&rotation[..1], "embassy"), None);
        assert_eq!(next_in_rotation(&[], "embassy"), None);
        assert_eq!(
            map_rotation(" Embassy, range ,").unwrap(),
            ["embassy", "range"]
        );
        assert!(map_rotation("embassy,moon").unwrap_err().contains("moon"));
    }

    /// #335: everyone connected follows the server to the rotation's next
    /// map without asking to rejoin, and keeps their own name and side even
    /// when they share an address.
    #[cfg(feature = "client")]
    #[test]
    fn every_connected_player_follows_the_server_to_the_next_map_in_its_rotation() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        std::thread::spawn(move || {
            let rotation = ["embassy", "range"].map(String::from);
            let art = crate::map_art::preload(std::path::Path::new("assets"));
            let _ = serve_with_art(
                listener,
                Level::Embassy,
                &[],
                GameMode::Team,
                art,
                &rotation,
            );
        });
        let join = |name: &'static str| {
            let addr = addr.clone();
            std::thread::spawn(move || {
                let mut client = Client::with_latency(&addr, 0).expect("join Embassy");
                client.identify(format!("name:{name}")).unwrap();
                let world = client.world();
                assert_eq!(world.0.3, Level::Embassy);
                (client, world)
            })
        };
        let mut players = vec![join("Sjuul").join().unwrap()];
        // The admin keeps playing while the guest joins: a client silent
        // for eight seconds is dropped as stalled.
        let guest = join("Guest");
        while !guest.is_finished() {
            for (c, (map, me)) in &mut players {
                let _ = c.update(Input::default(), me, map);
            }
            std::thread::sleep(Duration::from_millis(15));
        }
        players.push(guest.join().unwrap());
        // Names and sides settled; local players are admins.
        let seated = |players: &[(Client, (Range, Player))]| {
            players
                .iter()
                .all(|(c, _)| c.verified_name().is_some() && c.admin() && c.team(c.id).is_some())
        };
        let start = Instant::now();
        while !seated(&players) {
            // Generous: the whole suite's loopback servers share the CPU.
            assert!(start.elapsed() < Duration::from_secs(20), "no identities");
            for (c, (map, me)) in &mut players {
                let _ = c.update(Input::default(), me, map);
            }
            std::thread::sleep(Duration::from_millis(15));
        }
        let before: Vec<_> = players
            .iter()
            .map(|(c, _)| {
                (
                    c.verified_name().map(String::from),
                    c.team(c.id),
                    c.id,
                    c.slot,
                )
            })
            .collect();
        assert_ne!(before[0].1, before[1].1, "one on each side");
        players[0].0.say("/map next".into());
        let start = Instant::now();
        loop {
            for (c, (map, me)) in &mut players {
                c.update(Input::default(), me, map)
                    .expect("switch on the existing connection");
                assert!(c.error.is_none(), "{:?}", c.error);
            }
            if players
                .iter()
                .all(|(c, _)| c.error.is_none() && !c.retrying() && c.level == Level::Range)
                && seated(&players)
            {
                break;
            }
            assert!(
                start.elapsed() < Duration::from_secs(60),
                "{:?}",
                players
                    .iter()
                    .map(|(c, _)| (
                        c.level,
                        c.error.clone(),
                        c.map_switching(),
                        c.switch_failures(),
                        c.verified_name(),
                        c.team(c.id)
                    ))
                    .collect::<Vec<_>>()
            );
            std::thread::sleep(Duration::from_millis(20));
        }
        let after: Vec<_> = players
            .iter()
            .map(|(c, _)| {
                (
                    c.verified_name().map(String::from),
                    c.team(c.id),
                    c.id,
                    c.slot,
                )
            })
            .collect();
        assert_eq!(after, before);
    }

    #[cfg(feature = "client")]
    #[test]
    fn live_edit_requires_a_grant_and_reaches_observers_and_late_joiners() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        std::thread::spawn(move || {
            let _ = serve(listener, Level::Range, &[], GameMode::Deathmatch);
        });
        let mut a = Client::with_latency(&addr, 0).unwrap();
        let mut b = Client::with_latency(&addr, 0).unwrap();
        let (mut ma, mut pa) = a.world();
        let (mut mb, mut pb) = b.world();
        let old = ma.4.unwrap();
        let pump = |a: &mut Client,
                    b: &mut Client,
                    ma: &mut Range,
                    mb: &mut Range,
                    pa: &mut Player,
                    pb: &mut Player,
                    ticks: usize| {
            for _ in 0..ticks {
                a.update(Input::default(), pa, ma).unwrap();
                b.update(Input::default(), pb, mb).unwrap();
                std::thread::sleep(Duration::from_millis(16));
            }
        };
        let eye = vec3(0., 1.55, 0.);
        let aim = (vec3(8., 1., -4.) - eye).normalize();
        let wall = ma.ray(eye, aim, 30.).unwrap();
        assert_eq!(wall.name, "wall");
        let patch = || {
            Some(editing::Patch {
                material: Some("wood".into()),
                height_m: Some(2.5),
                ..default()
            })
        };
        assert!(a.propose(old, eye, aim, wall.surface, patch()).is_err());
        a.say("/edit on".into());
        b.say("/logout".into());
        pump(&mut a, &mut b, &mut ma, &mut mb, &mut pa, &mut pb, 40);
        assert!(a.editing());
        assert!(!b.admin());
        assert!(!b.editing());
        a.propose(old, eye, aim, wall.surface, patch()).unwrap();
        pump(&mut a, &mut b, &mut ma, &mut mb, &mut pa, &mut pb, 40);
        assert_ne!(ma.4, Some(old), "{:?}", a.edit_error());
        assert_eq!(mb.4, ma.4);
        assert_eq!(mb.0[wall.surface].size.y, 2.5);
        assert_eq!(mb.0[wall.surface].name, "wood");
        // The server, not the client, judges an older base. Repeating the
        // applied edit on it changes nothing.
        let applied = ma.4;
        a.propose(old, eye, aim, wall.surface, patch()).unwrap();
        pump(&mut a, &mut b, &mut ma, &mut mb, &mut pa, &mut pb, 25);
        assert!(a.edit_error().unwrap().contains("No change"));
        assert_eq!(ma.4, applied);
        // A tile larger than the normal input frame must reach current peers
        // and be included in the exact bytes downloaded by a new arrival.
        use base64::Engine;
        let mut jpeg = Vec::new();
        let pixels: Vec<u8> = (0..128 * 128 * 3).map(|i| (i * 31) as u8).collect();
        image::codecs::jpeg::JpegEncoder::new(&mut jpeg)
            .encode(&pixels, 128, 128, image::ExtendedColorType::Rgb8)
            .unwrap();
        let tile = base64::engine::general_purpose::STANDARD.encode(jpeg);
        assert!(tile.len() > 2048);
        // Keep aiming at the wall while changing the ground underfoot by ID.
        let ground = ma.ray(eye, Vec3::NEG_Y, 3.).unwrap().surface;
        assert_eq!(ma.0[ground].name, "ground");
        a.propose(
            ma.4.unwrap(),
            eye,
            aim,
            wall.surface,
            Some(editing::Patch {
                tile: Some(tile.clone()),
                texture_index: Some(ground),
                ..default()
            }),
        )
        .unwrap();
        pump(&mut a, &mut b, &mut ma, &mut mb, &mut pa, &mut pb, 35);
        assert_eq!(
            mb.5.surface_tiles.get(&ground),
            Some(&tile),
            "{:?}",
            a.edit_error()
        );
        let late = Client::with_latency(&addr, 0).unwrap();
        let (mc, _) = late.world();
        assert_eq!(mc.5.surface_tiles, mb.5.surface_tiles);
        assert_eq!(mc.4, ma.4);
        assert_eq!(mc.0[wall.surface].name, "wood");
        // The Ready message crosses TCP after connect returns. Don't edit
        // until the newcomer has a seat on the old revision.
        pump(&mut a, &mut b, &mut ma, &mut mb, &mut pa, &mut pb, 10);
        a.propose(ma.4.unwrap(), eye, aim, wall.surface + 1, None)
            .unwrap();
        pump(&mut a, &mut b, &mut ma, &mut mb, &mut pa, &mut pb, 25);
        assert!(a.edit_error().unwrap().contains("pin"));
        assert_eq!(mb.0[wall.surface].name, "wood");
        a.propose(ma.4.unwrap(), eye, aim, wall.surface, None)
            .unwrap();
        pump(&mut a, &mut b, &mut ma, &mut mb, &mut pa, &mut pb, 30);
        assert!(mb.5.surface_tiles.is_empty());
        for step in [1, -1, -1] {
            a.propose(
                ma.4.unwrap(),
                eye,
                aim,
                wall.surface,
                Some(editing::Patch {
                    step: Some(step),
                    ..default()
                }),
            )
            .unwrap();
            pump(&mut a, &mut b, &mut ma, &mut mb, &mut pa, &mut pb, 30);
            assert_eq!(mb.5.surface_tiles.contains_key(&ground), step == 1);
            assert_eq!(ma.4, mb.4);
        }
        assert_eq!(mb.0[wall.surface].name, "wall", "{:?}", a.edit_error());
        // A sparse selection must never replace the unselected solid between its IDs.
        let n = a.editor_session().unwrap().file.solids.len();
        let create: editing::Patch = serde_json::from_value(serde_json::json!({
            "action":{"kind":"create","boxes":[
                {"center":[2,1,-2],"size":[0.2,2,0.2],"material":"wood"},
                {"center":[3,1,-2],"size":[0.2,2,0.2],"material":"metal"},
                {"center":[4,1,-2],"size":[0.2,2,0.2],"material":"wood"}
            ]},"site":[2,1,-2]
        }))
        .unwrap();
        let transform: editing::Patch = serde_json::from_value(serde_json::json!({
            "action":{"kind":"transform","indices":[n,n+2],"translation":[0,0,-1]},
            "site":[3,1,-3]
        }))
        .unwrap();
        for change in [create, transform] {
            a.propose(ma.4.unwrap(), eye, aim, wall.surface, Some(change))
                .unwrap();
            pump(&mut a, &mut b, &mut ma, &mut mb, &mut pa, &mut pb, 30);
            assert_eq!(a.edit_error(), None);
            assert_eq!(ma.4, mb.4);
        }
        assert_eq!(
            [n, n + 1, n + 2].map(|i| mb.0[i].pose.translation.z),
            [-3., -2., -3.]
        );
        // A compound replacement lands on the observer in one revision.
        let prior = ma.4;
        let assembly = serde_json::json!({"kind":"group","id":"gate","members":{"solids":[n,n+2]}});
        let replace = serde_json::json!({"kind":"replace","id":"gate","solids":[
            {"name":"wood","pos":[3,1,-3],"size":[3,2,0.2],"rot":[0,0,0,1],"color":12345}],
            "decorations":[{"shape":"box","pos":[3,2,-3],"rot":[0,0,0,1],"size":[3,0.1,0.4],
                "material":{"color":12345,"roughness":0.8,"metallic":0.1}}]});
        for op in [assembly, replace] {
            let patch = serde_json::from_value(serde_json::json!({"operation":op})).unwrap();
            a.propose(ma.4.unwrap(), eye, aim, wall.surface, Some(patch))
                .unwrap();
            pump(&mut a, &mut b, &mut ma, &mut mb, &mut pa, &mut pb, 35);
            assert_eq!(a.edit_error(), None);
            assert_eq!(ma.4, mb.4);
        }
        assert!(mb.0[n].disabled && mb.0[n + 2].disabled);
        assert!(mb.5.design.objects["gate"].solids.contains(&(n + 3)));
        let observer = Client::with_latency(&addr, 0).unwrap();
        let (joined, _) = observer.world();
        assert_eq!(joined.4, ma.4);
        assert_eq!(joined.5.design, mb.5.design);
        assert!(joined.0[n].disabled);
        pump(&mut a, &mut b, &mut ma, &mut mb, &mut pa, &mut pb, 12);
        for _ in 0..2 {
            a.propose(
                ma.4.unwrap(),
                eye,
                aim,
                wall.surface,
                Some(editing::Patch {
                    step: Some(-1),
                    ..default()
                }),
            )
            .unwrap();
            pump(&mut a, &mut b, &mut ma, &mut mb, &mut pa, &mut pb, 35);
            assert_eq!(a.edit_error(), None);
        }
        assert_eq!(prior, mb.4);
        assert!(!mb.0[n].disabled);
        a.say("/edit off".into());
        b.say("/edit on".into());
        pump(&mut a, &mut b, &mut ma, &mut mb, &mut pa, &mut pb, 24);
        assert!(!a.editing() && !b.editing());
    }

    #[cfg(feature = "client")]
    #[test]
    fn several_admins_edit_together_on_one_shared_timeline() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        std::thread::spawn(move || {
            let _ = serve(listener, Level::Range, &[], GameMode::Deathmatch);
        });
        let mut a = Client::with_latency(&addr, 0).unwrap();
        let mut b = Client::with_latency(&addr, 0).unwrap();
        let (mut ma, mut pa) = a.world();
        let (mut mb, mut pb) = b.world();
        let pump = |a: &mut Client,
                    b: &mut Client,
                    ma: &mut Range,
                    mb: &mut Range,
                    pa: &mut Player,
                    pb: &mut Player,
                    ticks: usize| {
            for _ in 0..ticks {
                a.update(Input::default(), pa, ma).unwrap();
                b.update(Input::default(), pb, mb).unwrap();
                std::thread::sleep(Duration::from_millis(16));
            }
        };
        a.say("/edit on".into());
        b.say("/edit on".into());
        pump(&mut a, &mut b, &mut ma, &mut mb, &mut pa, &mut pb, 40);
        assert!(
            a.editing() && b.editing(),
            "both admins hold the editing session"
        );
        // A pins a wall near the shared spawn, B the ground at its own feet.
        let ea = vec3(0., 1.55, 0.);
        let fa = (vec3(8., 1., -4.) - ea).normalize();
        let wa = ma.ray(ea, fa, 30.).unwrap();
        assert_eq!(wa.name, "wall");
        let wa = wa.surface;
        let eb = pb.feet + Vec3::Y * 1.55;
        let fb = Vec3::NEG_Y;
        let gb = mb.ray(eb, fb, 3.).unwrap().surface;
        let plants = |c: &Client| c.editor_session().unwrap().file.scenery.len();
        let before = plants(&b);
        let base = ma.4.unwrap();
        let wood = editing::Patch {
            material: Some("wood".into()),
            ..default()
        };
        a.propose(base, ea, fa, wa, Some(wood)).unwrap();
        pump(&mut a, &mut b, &mut ma, &mut mb, &mut pa, &mut pb, 30);
        assert_ne!(mb.4, Some(base), "{:?}", a.edit_error());
        assert_eq!(mb.0[wa].name, "wood");
        // B pinned before A's edit landed. A's change kept every ID, so the
        // server still accepts B's edit on the older revision.
        let grass = || editing::Patch {
            plant: Some("grass".into()),
            ..default()
        };
        b.propose(base, eb, fb, gb, Some(grass())).unwrap();
        pump(&mut a, &mut b, &mut ma, &mut mb, &mut pa, &mut pb, 30);
        assert_eq!(b.edit_error(), None);
        assert_eq!(ma.4, mb.4);
        let grown = plants(&a);
        assert!(grown > before);
        assert_eq!(ma.0[wa].name, "wood", "B's edit keeps A's");
        let step = |n| editing::Patch {
            step: Some(n),
            ..default()
        };
        // Undo acts on the newest shared step, so it must see that step.
        b.propose(base, eb, fb, gb, Some(step(-1))).unwrap();
        pump(&mut a, &mut b, &mut ma, &mut mb, &mut pa, &mut pb, 30);
        assert!(b.edit_error().unwrap().contains("Another admin"));
        // Shared history: A undoes B's newer edit, then redoes it.
        for (n, count) in [(-1, before), (1, grown)] {
            a.propose(ma.4.unwrap(), ea, fa, wa, Some(step(n))).unwrap();
            pump(&mut a, &mut b, &mut ma, &mut mb, &mut pa, &mut pb, 30);
            assert_eq!(a.edit_error(), None);
            assert_eq!(plants(&b), count);
        }
        assert_eq!(
            b.take_edits(),
            vec![(a.id, 0), (b.id, 0), (a.id, -1), (a.id, 1)],
            "every client hears each step and who made it"
        );
        // Removing plants changes what later IDs mean. A pin from before
        // that must be made again.
        let before_undo = mb.4.unwrap();
        a.propose(before_undo, ea, fa, wa, Some(step(-1))).unwrap();
        pump(&mut a, &mut b, &mut ma, &mut mb, &mut pa, &mut pb, 30);
        assert_eq!(plants(&b), before);
        b.propose(before_undo, eb, fb, gb, Some(grass())).unwrap();
        pump(&mut a, &mut b, &mut ma, &mut mb, &mut pa, &mut pb, 30);
        assert!(b.edit_error().unwrap().contains("Stale pin"));
        // A layer switch changes the meaning of pins even if counts match.
        // Verify the live peer and a new connection both reconstruct the view.
        let layer = |action| editing::Patch {
            independent: true,
            layer: Some(action),
            ..default()
        };
        let shared = ma.4.unwrap();
        for (patch, name, count) in [
            (
                layer(editing::LayerAction::Create("Lawn".into())),
                "Lawn",
                before,
            ),
            (grass(), "Lawn", grown),
            (
                layer(editing::LayerAction::Switch("base".into())),
                "base",
                before,
            ),
            (
                layer(editing::LayerAction::Switch("Lawn".into())),
                "Lawn",
                grown,
            ),
        ] {
            b.propose(mb.4.unwrap(), eb, fb, gb, Some(patch)).unwrap();
            pump(&mut a, &mut b, &mut ma, &mut mb, &mut pa, &mut pb, 30);
            assert_eq!(b.edit_error(), None);
            assert_eq!(ma.4, mb.4);
            assert_eq!(
                editing::active_layer(&a.editor_session().unwrap().file),
                name
            );
            assert_eq!(plants(&a), count);
        }
        let late = Client::with_latency(&addr, 0).unwrap();
        assert_eq!(late.world().0.4, ma.4);
        drop(late);
        a.propose(
            shared,
            ea,
            fa,
            wa,
            Some(editing::Patch {
                material: Some("brick".into()),
                ..default()
            }),
        )
        .unwrap();
        pump(&mut a, &mut b, &mut ma, &mut mb, &mut pa, &mut pb, 30);
        assert!(
            a.edit_error().is_some(),
            "reject pins from a different layer"
        );
        assert_eq!(mb.0[wa].name, "wood");
        // Leaving keeps the other editor in. Any admin can end it for all.
        a.say("/edit off".into());
        pump(&mut a, &mut b, &mut ma, &mut mb, &mut pa, &mut pb, 24);
        assert!(!a.editing() && b.editing());
        // Wait out the one-second command throttle.
        pump(&mut a, &mut b, &mut ma, &mut mb, &mut pa, &mut pb, 40);
        a.say("/edit off all".into());
        pump(&mut a, &mut b, &mut ma, &mut mb, &mut pa, &mut pb, 24);
        assert!(!a.editing() && !b.editing());
    }
    #[cfg(feature = "client")]
    #[test]
    fn editor_can_restart_the_current_map_after_a_fresh_pin() {
        check_live_reload(true);
    }

    #[cfg(feature = "client")]
    #[test]
    fn map_reload_restarts_the_same_map_without_entering_edit_mode() {
        check_live_reload(false);
    }

    #[cfg(feature = "client")]
    fn check_live_reload(editing: bool) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        std::thread::spawn(move || {
            let _ = serve(listener, Level::Range, &[], GameMode::Deathmatch);
        });
        let mut client = Client::with_latency(&addr, 0).unwrap();
        let (mut map, mut player) = client.world();
        assert!(client.restart_live_map().is_err());
        client.identify("name:Sjuul".into()).unwrap();
        let mut requested = false;
        let mut enabled = false;
        for _ in 0..250 {
            client
                .update(Input::default(), &mut player, &mut map)
                .unwrap();
            assert!(client.error.is_none());
            if client.map_switching().is_some() {
                assert!(requested);
                assert_eq!(client.map_switching(), Some("range"));
                return;
            }
            if client.admin() && !editing && !requested {
                assert!(!client.editing());
                client.say("/map reload".into());
                requested = true;
            }
            if editing && client.admin() && !enabled {
                client.say("/edit on".into());
                enabled = true;
            }
            if client.editing() && !requested {
                std::thread::sleep(Duration::from_millis(1100));
                client.restart_live_map().unwrap();
                requested = true;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        panic!("no restart notice");
    }

    #[cfg(feature = "client")]
    #[test]
    fn seamless_map_switch_transitions_connected_client_preserving_name_and_admin() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        std::thread::spawn(move || {
            let _ = serve(listener, Level::Embassy, &[], GameMode::Deathmatch);
        });

        let mut client = Client::with_latency(&addr, 0).expect("connect to Embassy server");
        let (mut map, mut player) = client.world();
        assert_eq!(map.3, Level::Embassy);
        client.identify("name:Sjuul".into()).unwrap();

        // Wait until the server confirms nickname + admin status.
        for _ in 0..80 {
            let _ = client.update(Input::default(), &mut player, &mut map);
            if client.verified_name() == Some("Sjuul") && client.admin() {
                break;
            }
            std::thread::sleep(Duration::from_millis(15));
        }
        assert_eq!(client.verified_name(), Some("Sjuul"));
        assert!(client.admin());

        // A second player has received the old Welcome but hasn't downloaded yet.
        let mut slow = Wire::new(TcpStream::connect(&addr).unwrap()).unwrap();
        let mut channel = transport::Channel::open(slow.socket.peer_addr().unwrap(), 0);
        let (old, seat, revision) = channel.welcome(&mut slow, None).unwrap();
        assert_eq!(old, Level::Embassy);

        // Trigger live map switch to Range.
        client.say("/map range".into());
        let mut switched = false;
        let started = Instant::now();
        let original = (client.id, client.slot);
        let mut stages = vec![];
        for _ in 0..200 {
            if let Some(p) = client.join_progress()
                && stages.last() != Some(&p.stage)
            {
                stages.push(p.stage);
                assert_eq!(client.map_switching(), Some("range"));
            }
            client
                .update(Input::default(), &mut player, &mut map)
                .unwrap();
            assert!(client.error.is_none(), "{:?}", client.error);
            if client.error.is_none()
                && !client.retrying()
                && client.level == Level::Range
                && client.verified_name() == Some("Sjuul")
                && client.admin()
            {
                switched = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(
            switched,
            "client should seamlessly transition to Range keeping nickname & admin (level={:?}, name={:?}, admin={}, err={:?})",
            client.level,
            client.verified_name(),
            client.admin(),
            client.error
        );
        // #183: a switch to a cached map takes well under five seconds.
        assert_eq!((client.id, client.slot), original);
        assert_eq!(map.3, Level::Range);
        let took = started.elapsed();
        assert!(took < Duration::from_secs(5), "{took:?} {stages:?}");
        eprintln!("cached switch took {took:?}, stages seen {stages:?}");

        // Finish the old transfer on the same socket. It must go straight
        // to the current map without ever playing an Embassy frame.
        map_join::prepare(&mut slow, old, revision, |_| {}).unwrap();
        slow.send(&transport::Request::Identify("name:Finch".into()))
            .unwrap();
        slow.send(&transport::Request::Spawn).unwrap();
        let start = Instant::now();
        while channel.map_switching.is_none() {
            assert!(channel.frames(&mut slow).unwrap().is_empty());
            assert!(start.elapsed() < Duration::from_secs(5));
            std::thread::sleep(Duration::from_millis(10));
        }
        slow.send(&transport::Request::MapAck).unwrap();
        let (level, slot, revision) = channel.welcome(&mut slow, None).unwrap();
        assert_eq!((level, slot), (Level::Range, seat));
        map_join::prepare(&mut slow, level, revision, |_| {}).unwrap();
        slow.send(&transport::Request::Spawn).unwrap();
        let start = Instant::now();
        while channel.name.is_none() {
            channel.frames(&mut slow).unwrap();
            assert!(start.elapsed() < Duration::from_secs(5));
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(channel.name.as_deref(), Some("Finch"));
    }
    #[test]
    fn players_pick_sides_without_stranding_a_team() {
        let members = |list: &[(Team, bool)]| smaller_team(list.iter().copied(), true);
        assert_eq!(members(&[]), Team::Gold);
        assert_eq!(members(&[(Team::Gold, true)]), Team::Blue);
        // A newcomer joins the side with fewer people, even when bots fill it.
        assert_eq!(
            members(&[(Team::Gold, true), (Team::Blue, false), (Team::Blue, false)]),
            Team::Blue
        );
        assert_eq!(
            smaller_team([(Team::Gold, true), (Team::Blue, false)].into_iter(), false),
            Team::Gold
        );
        assert_eq!(
            team_choice("/team blue", Team::Gold, [1, 0], [0, 0]),
            Ok((Team::Blue, false))
        );
        assert!(team_choice("/team blue", Team::Gold, [1, 1], [0, 0]).is_err());
        assert!(team_choice("/team gold", Team::Gold, [1, 0], [0, 0]).is_err());
        assert_eq!(Team::parse("red"), Team::parse("gold"));
        assert!(team_choice("/team green", Team::Gold, [3, 0], [0, 0]).is_err());
        assert_eq!(
            team_choice("/team auto", Team::Gold, [3, 1], [0, 0]),
            Ok((Team::Blue, false))
        );
        assert!(team_choice("/team auto", Team::Gold, [1, 1], [0, 0]).is_err());
        // A full side with a bot on it swaps that bot across; a full side of
        // humans still refuses, and a bot on your own side does not help.
        assert_eq!(
            team_choice("/team blue", Team::Gold, [1, 1], [0, 2]),
            Ok((Team::Blue, true))
        );
        assert!(team_choice("/team blue", Team::Gold, [1, 1], [2, 0]).is_err());
        assert!(team_choice("/team blue", Team::Gold, [1, 3], [0, 0]).is_err());
    }
    fn unteamed(feet: &[Vec3]) -> Vec<Occupant> {
        feet.iter().map(|&p| (p, None)).collect()
    }
    /// A flat converted-style map with a spawn zone in each corner, far
    /// enough apart that enemies at one cannot see another.
    fn four_zone_map(solids: Vec<maps::SolidData>) -> Range {
        let file = maps::MapFile {
            schema: 2,
            id: "fourzones".into(),
            spawns: [(-300., -60.), (-300., 60.), (300., -60.), (300., 60.)]
                .map(|(x, z)| maps::SpawnData {
                    pos: [x, z],
                    yaw: 0.,
                })
                .to_vec(),
            solids,
            collision_mesh: Some(maps::CollisionMesh {
                vertices: vec![
                    [-400., 5., -400.],
                    [-400., 5., 400.],
                    [400., 5., -400.],
                    [400., 5., 400.],
                ],
                indices: vec![[0, 1, 2], [2, 1, 3]],
                materials: vec![],
                tri_materials: vec![],
            }),
            ..Default::default()
        };
        file.to_range(Level::Castle).unwrap()
    }

    #[test]
    fn respawns_avoid_zones_crowded_by_enemies_even_with_the_killer_elsewhere() {
        let map = four_zone_map(vec![]);
        let zone = |x: f32, z: f32| vec3(x, 5., z);
        let near = |site: Vec3, at: Vec3| site.xz().distance(at.xz()) < 20.;
        // Three blues camp at the red zone in the south-west; the killer is
        // far east, so the old rule would send red towards the campers.
        let camp = [zone(-300., -60.), zone(-296., -62.), zone(-302., -55.)];
        let mut occupied: Vec<Occupant> = camp.iter().map(|&p| (p, Some(Team::Blue))).collect();
        occupied.push((zone(300., 0.), Some(Team::Blue)));
        let killer = Some(zone(300., 0.) + Vec3::Y * 1.55);
        for _ in 0..12 {
            let red = respawn_site(
                &map,
                Vec3::ZERO,
                Vec3::ZERO,
                &occupied,
                killer,
                Some(Team::Gold),
            )
            .unwrap();
            assert!(near(red, zone(-300., 60.)), "quiet home zone: {red}");
        }
        // With campers at both red zones, red leaves its half.
        occupied.extend([zone(-300., 60.), zone(-297., 57.)].map(|p| (p, Some(Team::Blue))));
        for _ in 0..12 {
            let red = respawn_site(
                &map,
                Vec3::ZERO,
                Vec3::ZERO,
                &occupied,
                None,
                Some(Team::Gold),
            )
            .unwrap();
            assert!(red.x > 0., "safe zone across the map: {red}");
        }
        // Teammates are not a threat: blue still spawns beside them at home.
        let blue = respawn_site(
            &map,
            Vec3::ZERO,
            Vec3::ZERO,
            &occupied,
            None,
            Some(Team::Blue),
        )
        .unwrap();
        assert!(blue.x > 0., "{blue}");
        // In free-for-all everyone is an enemy, whatever their team.
        let crowd: Vec<Occupant> = [zone(-300., -60.), zone(-300., 60.), zone(300., -60.)]
            .into_iter()
            .zip([Some(Team::Gold), None, Some(Team::Blue)])
            .collect();
        for _ in 0..12 {
            let site = respawn_site(&map, Vec3::ZERO, Vec3::ZERO, &crowd, None, None).unwrap();
            assert!(near(site, zone(300., 60.)), "the one empty zone: {site}");
        }
    }

    /// Reserve pockets (#750) stay shut while a home spawn is safe, and
    /// open, ahead of the enemy's half, once campers hold every home spawn.
    #[test]
    fn a_pushed_team_respawns_in_its_reserve_pocket_not_across_the_map() {
        let mut map = four_zone_map(vec![]);
        let pocket = vec3(-40., 5., 300.);
        map.5.fallback_spawns = vec![[pocket.x, pocket.z]];
        let zone = |x: f32, z: f32| vec3(x, 5., z);
        let near = |site: Vec3, at: Vec3| site.xz().distance(at.xz()) < 20.;
        let gold = |occupied: &[Occupant]| {
            respawn_site(
                &map,
                Vec3::ZERO,
                Vec3::ZERO,
                occupied,
                None,
                Some(Team::Gold),
            )
            .unwrap()
        };
        // Enemies in mid-field: the home zones are safe, so the pocket stays shut.
        let mut occupied = vec![(zone(0., 0.), Some(Team::Blue))];
        for _ in 0..24 {
            let site = gold(&occupied);
            assert!(site.x < -250., "home zone, not the pocket: {site}");
        }
        // Campers at both home zones: gold comes in from its pocket rather
        // than crossing to the enemy's half.
        occupied.extend([zone(-300., -60.), zone(-300., 60.)].map(|p| (p, Some(Team::Blue))));
        for _ in 0..24 {
            let site = gold(&occupied);
            assert!(near(site, pocket), "reserve pocket: {site}");
        }
        // Blue's own spawns are safe, so blue never uses gold's pocket.
        for _ in 0..24 {
            let site =
                respawn_site(&map, Vec3::ZERO, Vec3::ZERO, &[], None, Some(Team::Blue)).unwrap();
            assert!(site.x > 250., "blue home zone: {site}");
        }
    }

    /// On the temple map (#750), defenders driven off both north spawns
    /// come back in through an east or west garden pocket on their own half.
    #[test]
    fn temple_defenders_pushed_off_their_spawns_respawn_in_a_garden_pocket() {
        let bytes = std::fs::read(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../assets/maps/temple.map.json"
        ))
        .unwrap();
        let file: maps::MapFile = serde_json::from_slice(&bytes).unwrap();
        let pockets: Vec<_> = file
            .fallback_spawns
            .iter()
            .filter(|p| p[0] < 0.)
            .copied()
            .collect();
        let homes: Vec<_> = file
            .spawns
            .iter()
            .filter(|s| s.pos[0] < 0.)
            .map(|s| s.pos)
            .collect();
        let map = file.to_range(Level::Castle).unwrap();
        let near = |site: Vec3, spots: &[[f32; 2]]| {
            spots
                .iter()
                .any(|p| site.xz().distance(Vec2::from_array(*p)) < 17.)
        };
        let feet = |p: [f32; 2]| vec3(p[0], map.surface_height(p[0], p[1]).unwrap(), p[1]);
        let gold = |occupied: &[Occupant]| {
            respawn_site(
                &map,
                Vec3::ZERO,
                Vec3::ZERO,
                occupied,
                None,
                Some(Team::Gold),
            )
            .unwrap()
        };
        // Attackers fighting at the pavilion: defenders use their own spawns.
        let fight = [(vec3(0., 1.23, 4.), Some(Team::Blue))];
        for _ in 0..16 {
            let site = gold(&fight);
            assert!(
                near(site, &homes) && !near(site, &pockets),
                "home spawn: {site}"
            );
        }
        // Attackers on both north spawns: defenders enter from a pocket.
        let camp: Vec<Occupant> = homes.iter().map(|&p| (feet(p), Some(Team::Blue))).collect();
        for _ in 0..16 {
            let site = gold(&camp);
            assert!(near(site, &pockets), "garden pocket: {site}");
            assert!(site.x < 0., "stays on the defenders' half: {site}");
        }
    }

    #[test]
    fn respawns_prefer_cover_and_fall_back_to_the_least_dangerous_site() {
        // A block hides the north-west zone from an enemy between the two
        // west zones; the south-west zone stays in plain sight.
        let block = maps::SolidData {
            name: "wall".into(),
            pos: [-270., 10., 30.],
            rot: [0., 0., 0., 1.],
            size: [20., 10., 20.],
            color: 0x808080,
            collision_only: false,
            material: None,
        };
        let map = four_zone_map(vec![block]);
        let watcher = [(vec3(-240., 5., 0.), Some(Team::Blue))];
        for _ in 0..12 {
            let red = respawn_site(
                &map,
                Vec3::ZERO,
                Vec3::ZERO,
                &watcher,
                None,
                Some(Team::Gold),
            )
            .unwrap();
            assert!(
                red.xz().distance(vec2(-300., 60.)) < 20.,
                "behind the block: {red}"
            );
            assert!(!spawn_danger(&map, red, &[watcher[0].0]).1, "hidden: {red}");
        }
        // An enemy on every zone and two on one: no site is safe, but a
        // respawn still happens, clear of everyone and away from the pair.
        let map = four_zone_map(vec![]);
        let mut everywhere: Vec<Occupant> = map
            .5
            .spawns
            .iter()
            .map(|&[x, z]| (vec3(x, 5., z), None))
            .collect();
        everywhere.push((vec3(-300., 5., -48.), None));
        for _ in 0..12 {
            let site = respawn_site(&map, Vec3::ZERO, Vec3::ZERO, &everywhere, None, None)
                .expect("the least dangerous site when none is safe");
            assert!(
                everywhere.iter().all(|(p, _)| site.distance(*p) >= 10.),
                "{site}"
            );
            assert!(
                site.xz().distance(vec2(-300., -60.)) > 30.,
                "not at the pair: {site}"
            );
        }
    }

    #[test]
    fn converted_maps_respawn_on_their_spawns_at_surface_height() {
        let file = maps::MapFile {
            schema: 2,
            id: "riverbed".into(),
            spawns: [(-30., 0.), (-30., 20.), (30., 0.), (30., 20.)]
                .map(|(x, z)| maps::SpawnData {
                    pos: [x, z],
                    yaw: 0.,
                })
                .to_vec(),
            collision_mesh: Some(maps::CollisionMesh {
                vertices: vec![
                    [-60., 5., -60.],
                    [-60., 5., 60.],
                    [60., 5., -60.],
                    [60., 5., 60.],
                ],
                indices: vec![[0, 1, 2], [2, 1, 3]],
                materials: vec![],
                tri_materials: vec![],
            }),
            ..Default::default()
        };
        let map = file.to_range(Level::Castle).unwrap();
        for _ in 0..16 {
            let red =
                respawn_site(&map, Vec3::ZERO, Vec3::ZERO, &[], None, Some(Team::Gold)).unwrap();
            let blue =
                respawn_site(&map, Vec3::ZERO, Vec3::ZERO, &[], None, Some(Team::Blue)).unwrap();
            assert!(red.x < 0. && blue.x >= 0., "{red} {blue}");
            assert!(
                (red.y - 5.).abs() < 0.01 && (blue.y - 5.).abs() < 0.01,
                "{red} {blue}"
            );
        }
        // Four spawns still seat more players than spawns, ten metres apart.
        let mut occupied = vec![];
        for _ in 0..6 {
            let feet = respawn_site(&map, Vec3::ZERO, Vec3::ZERO, &occupied, None, None).unwrap();
            occupied.push((feet, None));
        }
        let killer = Some(vec3(-30., 6.5, 0.));
        let far = respawn_site(&map, Vec3::ZERO, Vec3::ZERO, &[], killer, None).unwrap();
        assert!(far.x > 0., "respawns away from the killer: {far}");
    }

    /// A converted map's spawns inside a warehouse put soldiers on its floor,
    /// not on its roof (#873). Converted spawns only carry `(x, z)`, and the
    /// first walkable surface a ray from the sky meets is the roof.
    #[test]
    fn spawns_inside_a_building_stand_on_its_floor_not_its_roof() {
        // Ground at y = 50 and a 6 m high roof over each half's spawns; a
        // closed box roof on the west, a single roof face on the east.
        let mut vertices = vec![
            [-60., 50., -60.],
            [-60., 50., 60.],
            [60., 50., -60.],
            [60., 50., 60.],
            [15., 56., -15.],
            [15., 56., 35.],
            [45., 56., -15.],
            [45., 56., 35.],
        ];
        let mut indices = vec![[0, 1, 2], [2, 1, 3], [4, 5, 6], [6, 5, 7]];
        let base = vertices.len() as u32;
        for y in [56., 56.4] {
            vertices.extend([
                [-45., y, -15.],
                [-45., y, 35.],
                [-15., y, -15.],
                [-15., y, 35.],
            ]);
        }
        indices.extend([[0, 1, 2], [2, 1, 3], [4, 5, 6], [6, 5, 7]].map(|t| t.map(|i| i + base)));
        let file = maps::MapFile {
            schema: 2,
            id: "docks".into(),
            spawns: [(-30., 0.), (-30., 20.), (30., 0.), (30., 20.)]
                .map(|(x, z)| maps::SpawnData {
                    pos: [x, z],
                    yaw: 0.,
                })
                .to_vec(),
            collision_mesh: Some(maps::CollisionMesh {
                vertices,
                indices,
                materials: vec![],
                tri_materials: vec![],
            }),
            ..Default::default()
        };
        let map = file.to_range(Level::Castle).unwrap();
        // The roof is walkable, so a spawn used to land on it.
        assert!(map.surface_height(-30., 0.).unwrap() > 55.);
        for (slot, spawn) in file.spawns.iter().take(4).enumerate() {
            let [x, z] = spawn.pos;
            let floor = map.spawn_height(x, z).unwrap();
            assert!((floor - 50.).abs() < 0.01, "spawn {slot} at y = {floor}");
        }
        for _ in 0..24 {
            for team in [Team::Gold, Team::Blue] {
                let site =
                    respawn_site(&map, Vec3::ZERO, Vec3::ZERO, &[], None, Some(team)).unwrap();
                assert!(
                    (site.y - 50.).abs() < 0.01,
                    "{team:?} respawned on a roof: {site}"
                );
            }
        }
        // Open ground is unchanged.
        assert!((map.spawn_height(0., -50.).unwrap() - 50.).abs() < 0.01);

        // The Docks anchor has no floor directly below, but part of
        // the first ring lies inside the warehouse. Keep the roof out.
        let mut partial = file;
        let mesh = partial.collision_mesh.as_mut().unwrap();
        for v in &mut mesh.vertices[..4] {
            v[0] = v[0].min(27.);
        }
        let map = partial.to_range(Level::Castle).unwrap();
        let sites = ring_sites(&map, &[[30., 0.]]);
        assert!(sites.len() > 1);
        assert!(sites.iter().all(|p| (p.y - 50.).abs() < 0.01));
        assert!(sites[0].x < 27. && map.fits(sites[0], STAND_HEIGHT));
    }

    /// Converted-map floor selection must leave bundled starts unchanged.
    #[test]
    fn bundled_spawns_keep_their_height() {
        for (name, level) in [
            ("range", Level::Range),
            ("embassy", Level::Embassy),
            ("castle", Level::Castle),
            ("oasis", Level::Castle),
            ("temple", Level::Castle),
            ("waldau", Level::Castle),
        ] {
            let path = format!(
                "{}/../../assets/maps/{name}.map.json",
                env!("CARGO_MANIFEST_DIR")
            );
            let file: maps::MapFile =
                serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
            let map = file.to_range(level).unwrap();
            let spots = file.spawns.iter().map(|s| s.pos);
            for [x, z] in spots.chain(file.fallback_spawns.iter().copied()) {
                let (top, spawn) = (map.surface_height(x, z), map.spawn_point(x, z));
                assert!(
                    top.zip(spawn)
                        .is_some_and(|(a, b)| vec3(x, a, z).distance(b) < 0.01),
                    "{name} spawn at ({x}, {z}): top {top:?}, spawn {spawn:?}"
                );
            }
        }
    }
    #[test]
    fn embassy_respawn_clearance_and_selection() {
        let map = Level::Embassy.build();
        teams_respawn_on_their_own_half(&map);
        new_embassy_bot_avoids_an_exposed_but_uncrowded_seat(&map);
        embassy_respawn_sites_fit_a_standing_player(&map);
        embassy_respawn_prefers_far_opposite_sites_and_never_ignores_occupants(&map);
    }

    fn teams_respawn_on_their_own_half(map: &Range) {
        for _ in 0..16 {
            let red =
                respawn_site(map, Vec3::ZERO, Vec3::ZERO, &[], None, Some(Team::Gold)).unwrap();
            let blue =
                respawn_site(map, Vec3::ZERO, Vec3::ZERO, &[], None, Some(Team::Blue)).unwrap();
            // The halves of the Embassy meet at x 7, where the building stands.
            assert!(red.x < 7. && blue.x >= 7., "{red} {blue}");
        }
    }
    #[test]
    fn verified_lobby_nicknames_and_guest_labels_flow_through_scoreboard_and_kill_messages() {
        let mut board = vec![];
        // Direct connection without a valid lobby ticket is clearly marked as a guest.
        assert!(update_scores(
            &mut board,
            [
                (1, None, false, true, None, None),
                (2, None, false, true, None, None)
            ]
            .into_iter(),
            &mut [0; 2]
        ));
        assert_eq!(board[0].name, "Guest P1");
        assert_eq!(board[1].name, "Guest P2");

        // Once verified by the server, lobby nicknames replace guest labels on the scoreboard
        // and in kill messages while unverified connections remain clearly marked as guests.
        assert!(update_scores(
            &mut board,
            [
                (1, Some("Finch"), false, true, None, None),
                (2, Some("Viper"), false, false, Some(1), None),
                (3, None, false, true, None, None),
            ]
            .into_iter(),
            &mut [0; 2]
        ));
        assert_eq!(fighter(&board, 2).map(|f| f.name).as_deref(), Some("Viper"));
        assert!(board.iter().any(|r| r.id == 1 && r.name == "Finch"));
        assert!(board.iter().any(|r| r.id == 2 && r.name == "Viper"));
        assert!(board.iter().any(|r| r.id == 3 && r.name == "Guest P3"));
    }
    fn new_embassy_bot_avoids_an_exposed_but_uncrowded_seat(map: &Range) {
        let (_, mut watcher) = connected_peer();
        watcher.player.feet = vec3(26.64, 0., -35.57);
        let eyes = [watcher.player.feet];
        let mut bot = Computer::new(Level::Embassy, 0, 3, 0);
        bot.player.feet = EMBASSY_STARTS
            .iter()
            .map(|&(x, z)| vec3(x, 0., z))
            .find(|&site| {
                site.distance(eyes[0]) > SPAWN_CLEARANCE && spawn_danger(map, site, &eyes).1
            })
            .expect("an exposed seat outside the crowd radius");
        spread_new_bot(map, &[watcher], std::slice::from_mut(&mut bot), 1);
        assert!(!spawn_danger(map, bot.player.feet, &eyes).1);
    }

    fn embassy_respawn_sites_fit_a_standing_player(map: &Range) {
        for (x, z) in EMBASSY_STARTS {
            assert!(!map.overlaps(vec3(x, 0.015, z), 1.75), "blocked at {x},{z}");
        }
    }

    #[test]
    fn a_full_server_seats_everyone_clear_of_each_other_on_every_map() {
        let far = vec3(1e4, 0., 1e4);
        for level in [Level::Range, Level::Embassy, Level::Castle] {
            let map = level.build();
            for teams in [false, true] {
                let mut occupied: Vec<Occupant> = vec![];
                for i in 0..MAX_PLAYERS {
                    let side = teams.then(|| [Team::Gold, Team::Blue][i % 2]);
                    let site = respawn_site(&map, far, far, &occupied, None, side)
                        .unwrap_or_else(|| panic!("{level:?} teams {teams}: no site for {i}"));
                    assert!(
                        occupied
                            .iter()
                            .all(|(o, _)| o.distance(site) >= SPAWN_CLEARANCE / 4.),
                        "{level:?} teams {teams}: player {i} spawned on someone at {site}"
                    );
                    assert!(!map.overlaps(site + Vec3::Y * 0.015, 1.75));
                    occupied.push((site, side));
                }
            }
        }
    }

    #[test]
    fn a_poses_flags_and_rounds_survive_the_wire() {
        for (jumped, shuffle) in [(false, false), (true, false), (false, true), (true, true)] {
            let pose = Pose {
                jumped,
                shuffle,
                ammo: 27,
                recoil: 0.,
                hp: 64,
                aiming: jumped,
                glasses: false,
                torch: false,
                rocket: false,
                pistol: false,
                ..Pose::of(9, &Player::default())
            };
            let back: Pose = postcard::from_bytes(&postcard::to_stdvec(&pose).unwrap()).unwrap();
            assert_eq!((back.jumped, back.shuffle), (jumped, shuffle));
            assert_eq!((back.ammo, back.hp, back.id), (27, 64, 9));
            assert_eq!(back.aiming, jumped, "aiming shares the health byte");
        }
    }

    #[test]
    fn a_limp_survives_the_wire_in_the_yaw_without_turning_the_soldier() {
        use injury::Limp;
        for yaw in [0., 2.1, -std::f32::consts::PI, 1e-3, 812.5] {
            for limp in [Limp::None, Limp::Left, Limp::Right] {
                let pose = Pose {
                    yaw,
                    limp,
                    ..Pose::of(9, &Player::default())
                };
                let bytes = transport::encode(&pose).unwrap();
                let back: Pose = transport::decode(&bytes).unwrap();
                assert_eq!(back.limp, limp, "yaw {yaw}");
                // Only the two lowest bits of the heading change.
                assert!(
                    back.yaw.to_bits() ^ yaw.to_bits() <= 3,
                    "{yaw} became {}",
                    back.yaw
                );
                // Every limp takes the same bytes, so deltas line up.
                let plain = Pose {
                    limp: Limp::None,
                    ..pose
                };
                assert_eq!(bytes.len(), transport::encode(&plain).unwrap().len());
            }
        }
        // The server sends the leg the last thigh or shin wound struck.
        let mut p = Player::default();
        p.health.wound(injury::Region::Shin, true);
        assert_eq!(Pose::of(1, &p).limp, Limp::Right);
        p.health.wound(injury::Region::Thigh, false);
        assert_eq!(Pose::of(1, &p).limp, Limp::Left);
        p.health.wound(injury::Region::Pelvis, false);
        assert_eq!(
            Pose::of(1, &p).limp,
            Limp::Left,
            "a pelvis wound has no side"
        );
    }

    #[test]
    fn hand_actions_round_trip_every_tick_without_growing_or_moving_a_pose() {
        let map = Range::default();
        let mut p = Player {
            speed: vec3(-3.56, 2.8, -24.),
            yaw: 2.1,
            ..default()
        };
        p.health.limp = injury::Limp::Left;
        let width = transport::encode(&Pose::of(7, &p)).unwrap().len();
        let check = |p: &Player, expected: HandAction| {
            let pose = Pose::of(7, p);
            let mut bytes = transport::encode(&pose).unwrap();
            assert_eq!(bytes.len(), width);
            let back: Pose = transport::decode(&bytes).unwrap();
            assert_eq!((back.id, back.ammo, back.limp), (7, pose.ammo, pose.limp));
            assert_eq!(back.speed, p.speed);
            assert!((back.reload - pose.reload).abs() <= 0.01001);
            assert_eq!(transport::encode(&back).unwrap(), bytes);
            bytes[..4].copy_from_slice(b"FC83");
            assert!(transport::decode::<Pose>(&bytes).is_err());
            assert_eq!(back.action, expected);
            assert_eq!(
                (back.pistol, back.torch, back.rocket, back.glasses),
                (pose.pistol, pose.torch, pose.rocket, pose.glasses)
            );
        };
        check(&p, HandAction::None);
        p.slot = WeaponSlot::Pistol;
        check(&p, HandAction::None);
        p.slot = WeaponSlot::Rifle;
        p.torch = true;
        p.frag_cooldown = FRAG_COOLDOWN_SECONDS;
        check(&p, HandAction::Throw(0.));
        p.frag_cooldown = 0.;
        p.torch = false;
        for speed in [vec3(-40.95, 40.95, -0.01), vec3(0., 0., 327.)] {
            let (bytes, active) = packed::speed::pack(speed, HandAction::Frag(1.));
            let (back, action) = packed::speed::unpack(bytes, active);
            assert_eq!(back, speed);
            assert_eq!(
                action,
                if speed.z > 40.95 {
                    HandAction::None
                } else {
                    HandAction::Frag(1.)
                }
            );
        }
        p.select_rifle(RifleVariant::SniperBolt);
        assert!(p.tick(&map, true, false, DT).is_some());
        for i in 0..76 {
            check(&p, HandAction::Bolt(i as f32 / 76.));
            p.tick(&map, false, i == 6, DT);
        }
        assert!(p.reload > 0.);
        check(&p, HandAction::None);
        for slot in [WeaponSlot::Frag, WeaponSlot::Smoke] {
            p.frags = 1;
            assert!(p.switch_weapon(slot));
            p.equip = 0.;
            for i in 0..=64 {
                let t = i as f32 / 64.;
                check(
                    &p,
                    if slot == WeaponSlot::Frag {
                        HandAction::Frag(t)
                    } else {
                        HandAction::Smoke(t)
                    },
                );
                p.charge_throw(DT);
            }
            if slot == WeaponSlot::Frag {
                p.throw_frag(&map).unwrap();
            } else {
                p.throw_smoke(&map).unwrap();
            }
            assert_eq!(p.slot, WeaponSlot::Rifle);
            for i in 0..64 {
                check(&p, HandAction::Throw(i as f32 * DT));
                p.tick(&map, false, false, DT);
            }
            check(&p, HandAction::None);
        }
    }

    #[test]
    fn hand_actions_keep_release_and_cancellation_on_snapshot_edges() {
        use HandAction::*;
        assert_eq!(Bolt(0.25).blend(Bolt(0.75), 0.5), Bolt(0.5));
        assert_eq!(Frag(0.).blend(Frag(1.), 0.5), Frag(0.5));
        assert_eq!(Frag(1.).blend(Throw(0.), 0.9), Frag(1.));
        assert_eq!(Smoke(0.5).blend(None, 0.9), Smoke(0.5));
        assert_eq!(Throw(0.95).blend(Throw(0.05), 0.5), Throw(0.95));
        let map = Range::default();
        let mut p = Player::default();
        assert!(p.switch_weapon(WeaponSlot::Frag));
        assert!(p.switch_weapon(WeaponSlot::Rifle));
        assert_eq!(Pose::of(7, &p).action, None);
        p.equip = 0.;
        p.throw_frag(&map).unwrap();
        assert_eq!(Pose::of(7, &p).action, Throw(0.));
        p.slot = WeaponSlot::Binoculars;
        assert_eq!(Pose::of(7, &p).action, None);
        p.slot = WeaponSlot::Frag;
        p.health.hp = 0;
        assert_eq!(Pose::of(7, &p).action, None);
    }

    #[test]
    fn grenades_carry_their_kind_without_a_visible_shift() {
        for (pos, smoke) in [
            (vec3(-120.5, 3.2, 88.1), true),
            (vec3(-120.5, 3.2, 88.1), false),
            (vec3(1., 0., -1.), true),
            (vec3(1., -0.75, 2000.), false),
        ] {
            let (back, flag) = packed::flagged::unpack(packed::flagged::pack((pos, smoke)));
            assert_eq!(flag, smoke);
            assert!(back.distance(pos) < 1e-6, "{pos} became {back}");
        }
    }

    #[test]
    fn a_full_servers_snapshot_fits_one_datagram() {
        let pose = |id| Pose {
            stride: 13.7,
            speed: vec3(3.25, -0.27, -1.73),
            hp: 100,
            id,
            feet: vec3(-120.5, 3.2, 88.1),
            height: 1.75,
            yaw: 2.1,
            pitch: -1.47,
            lean: -0.42,
            jumped: false,
            shuffle: false,
            reload: 2.15,
            ammo: 0,
            recoil: 0.0371,
            aiming: false,
            glasses: false,
            torch: false,
            rocket: false,
            limp: injury::Limp::Right,
            action: HandAction::Bolt(0.35),
            pistol: false,
        };
        // Bot ids are the longest on the wire.
        let others = (1..MAX_PLAYERS as u64)
            .map(|i| pose(u64::MAX - i))
            .collect();
        let state = Snapshot {
            key: [7; 16],
            targets: default(),
            tick: u32::MAX as u64,
            id: 5,
            ack: u32::MAX as u64,
            player: Player {
                feet: vec3(-10.2, 1., 40.),
                speed: vec3(1., 0., 2.),
                ..default()
            },
            others,
            events: vec![],
            grenades: vec![(Vec3::ONE, true); 3],
            blasts: vec![(u32::MAX as u64, Vec3::ONE); 3],
            smokes: vec![Smoke::new(Vec3::ONE); 2],
            sensors: vec![vec3(-3000., 300., 3000.); SENT_SENSORS],
            ours: u8::MAX,
            contacts: vec![
                Contact {
                    pos: vec3(-3000., 300., 3000.),
                    reading: Reading::Clear,
                };
                SENT_CONTACTS
            ],
            doors: vec![u8::MAX; maps::MAX_DOORS],
        };
        let bytes = transport::encode(&transport::Reply::Frame(Box::new(state))).unwrap();
        assert!(bytes.len() <= transport::MTU, "{} bytes", bytes.len());

        // Packed fields lose only what nobody sees.
        let sent = pose(9);
        let got: Pose = transport::decode(&transport::encode(&sent).unwrap()).unwrap();
        assert!(got.speed.distance(sent.speed) <= 0.01, "{}", got.speed);
        assert!((got.height - sent.height).abs() <= 0.005);
        assert!((got.lean - sent.lean).abs() <= 0.005);
        assert!((got.pitch - sent.pitch).abs() <= 0.006, "{}", got.pitch);
        assert!((got.reload - sent.reload).abs() <= 0.01);
        assert!(
            (got.recoil - sent.recoil).abs() <= RECOIL_STEP / 2.,
            "{}",
            got.recoil
        );
        assert_eq!(
            (got.feet, got.yaw, got.stride),
            (sent.feet, sent.yaw, sent.stride)
        );
        // Recoil shares the flags byte: past its top it saturates and
        // leaves the flags alone (#415).
        let wild = Pose {
            recoil: 1.,
            jumped: true,
            shuffle: true,
            ..sent
        };
        let got: Pose = transport::decode(&transport::encode(&wild).unwrap()).unwrap();
        assert!(
            (got.recoil - 63. * RECOIL_STEP).abs() < 1e-6,
            "{}",
            got.recoil
        );
        assert!(got.jumped && got.shuffle);
        let calm = Pose {
            recoil: 0.,
            jumped: true,
            ..sent
        };
        let got: Pose = transport::decode(&transport::encode(&calm).unwrap()).unwrap();
        assert_eq!((got.recoil, got.jumped, got.shuffle), (0., true, false));
        // Binoculars and the flashlight share the rounds byte and leave the
        // count alone (#723).
        for (glasses, torch, ammo) in [
            (true, false, 30),
            (false, false, 30),
            (true, false, 0),
            (false, true, 30),
            (false, true, 0),
        ] {
            let got: Pose = transport::decode(
                &transport::encode(&Pose {
                    glasses,
                    torch,
                    ammo,
                    ..sent
                })
                .unwrap(),
            )
            .unwrap();
            assert_eq!((got.glasses, got.torch, got.ammo), (glasses, torch, ammo));
            assert!(!got.rocket);
        }
        // The rocket launcher uses the pair of flags no soldier can have.
        for ammo in [0, 1] {
            let sent = Pose {
                rocket: true,
                ammo,
                ..sent
            };
            let got: Pose = transport::decode(&transport::encode(&sent).unwrap()).unwrap();
            assert_eq!(
                (got.rocket, got.glasses, got.torch, got.ammo),
                (true, false, false, ammo)
            );
        }
    }

    #[test]
    fn others_see_the_flashlight_only_while_the_rifle_that_carries_it_is_up() {
        let map = Level::Range.build();
        let mut p = Player::default();
        let lit = Input {
            torch: true,
            ..default()
        };
        lit.apply(&mut p, &map);
        assert!(Pose::of(1, &p).torch);
        lit.frozen().apply(&mut p, &map);
        assert!(Pose::of(1, &p).torch, "freeze time leaves it on");
        Input::default().apply(&mut p, &map);
        assert!(!Pose::of(1, &p).torch, "switched off");
        lit.apply(&mut p, &map);
        p.slot = WeaponSlot::Frag;
        assert!(!Pose::of(1, &p).torch, "the rifle is put away");
        p.slot = WeaponSlot::Rifle;
        p.rifle = crate::sim::RifleVariant::SniperBolt;
        lit.apply(&mut p, &map);
        assert!(!Pose::of(1, &p).torch, "the M24 has no lamp");
        p.rifle = crate::sim::RifleVariant::Carbine;
        p.health.hp = 0;
        lit.apply(&mut p, &map);
        assert!(!Pose::of(1, &p).torch, "it goes out with its owner");
    }

    #[test]
    fn every_pose_takes_the_same_bytes_so_deltas_line_up() {
        // The snapshot delta XORs bytes in place. A pose that changed width
        // would shift every pose after it and turn a small patch into a
        // whole frame (#160).
        let width = |id, speed| {
            let pose = Pose {
                speed,
                id,
                ..Pose::of(id, &Player::default())
            };
            postcard::to_stdvec(&pose).unwrap().len()
        };
        let standing = width(1, Vec3::ZERO);
        for speed in [
            vec3(0.5, 0., 0.),
            vec3(3.23, 0., -0.01),
            vec3(-4.5, -9.8, 0.7),
            vec3(-327., 327., 0.),
        ] {
            assert_eq!(width(1, speed), standing, "speed {speed}");
        }
        // The first human and the first bot.
        assert_eq!(width(u64::MAX, Vec3::ZERO), standing, "first bot");
        let got: Pose = transport::decode(
            &transport::encode(&Pose {
                id: u64::MAX - 18,
                ..Pose::of(0, &Player::default())
            })
            .unwrap(),
        )
        .unwrap();
        assert_eq!(got.id, u64::MAX - 18, "a bot id round-trips");
    }

    #[test]
    fn a_pose_carries_the_recoil_a_shot_throws_into_the_aim() {
        let map = Range::layout();
        let mut p = Player::default();
        assert_eq!(Pose::of(1, &p).recoil, 0.);
        p.tick(&map, true, false, DT);
        let kicked = Pose::of(1, &p).recoil;
        assert!(kicked > 0.01, "{kicked}");
        for _ in 0..64 {
            p.tick(&map, false, false, DT);
        }
        assert!(Pose::of(1, &p).recoil < kicked / 4., "the aim settles");
    }

    fn embassy_respawn_prefers_far_opposite_sites_and_never_ignores_occupants(map: &Range) {
        for x in [-26., 26.] {
            let eye = vec3(x, 1.55, 6.8);
            for _ in 0..12 {
                let site = respawn_site(map, Vec3::ZERO, Vec3::ZERO, &[], Some(eye), None).unwrap();
                assert!(site.xz().distance(eye.xz()) >= 30.);
                assert!((site.xz() - vec2(0., -14.)).dot(eye.xz() - vec2(0., -14.)) < 0.);
            }
        }
        let occupied: Vec<_> = EMBASSY_STARTS
            .iter()
            .map(|&(x, z)| vec3(x, 0., z))
            .collect();
        // With every start taken a site off the table still keeps clear.
        let spare = respawn_site(
            map,
            Vec3::ZERO,
            Vec3::ZERO,
            &unteamed(&occupied),
            Some(Vec3::Y),
            None,
        )
        .expect("a ring site");
        assert!(
            occupied
                .iter()
                .all(|o| o.distance(spare) >= SPAWN_CLEARANCE),
            "{spare}"
        );
        let close = vec3(0., 1.55, -23.);
        let fallback = respawn_site(map, Vec3::ZERO, Vec3::ZERO, &[], Some(close), None).unwrap();
        assert!(fallback.xz().distance(close.xz()) > 25.);
    }

    #[test]
    fn castle_respawns_even_with_someone_on_every_spawn() {
        let map = Level::Castle.build();
        let spawns: Vec<_> = map
            .5
            .spawns
            .iter()
            .filter_map(|&[x, z]| Some(vec3(x, map.surface_height(x, z)?, z)))
            .collect();
        assert_eq!(spawns.len(), 4);
        for (index, &death) in spawns.iter().enumerate() {
            let others: Vec<_> = (0..4).filter(|&i| i != index).map(|i| spawns[i]).collect();
            for side in [None, Some(Team::Gold), Some(Team::Blue)] {
                let site = respawn_site(&map, death, death, &unteamed(&others), None, side)
                    .expect("a free site with every other spawn taken");
                assert!(others.iter().all(|other| site.distance(*other) >= 10.));
                assert!(site.distance(death) > 5.);
            }
        }
        let site = respawn_site(&map, Vec3::ZERO, Vec3::ZERO, &unteamed(&spawns), None, None)
            .expect("a free site with every spawn taken");
        assert!(spawns.iter().all(|other| site.distance(*other) >= 10.));
    }

    #[test]
    fn range_bot_respawns_clear_of_players_and_previous_site() {
        let map = Range::layout();
        let mut bot = Computer::new(Level::Range, 0, 3, 0);
        let occupied = [
            vec3(-12., 0., -18.),
            vec3(2., 0., -30.),
            vec3(10., 0., -55.),
        ];
        for i in 0..12 {
            let old = bot.player.feet;
            bot.player.health.hp = 0;
            for t in 1..320 {
                bot.respawn(&map, i * 320 + t, &unteamed(&occupied));
            }
            assert_eq!(bot.player.health.hp, 0);
            bot.respawn(&map, (i + 1) * 320, &unteamed(&occupied));
            assert_eq!(bot.player.health.hp, 100);
            assert!(bot.player.feet.distance(old) > 5.);
            assert!(occupied.iter().all(|p| p.distance(bot.player.feet) >= 10.));
            assert!(!map.overlaps(bot.player.feet + Vec3::Y * 0.015, 1.75));
        }
    }

    #[cfg(feature = "client")]
    #[test]
    fn movement_reaches_two_fallen_victims_and_stops_at_respawn() {
        let (source, killer) = connected_peer();
        let (left, mut a) = connected_peer();
        let (right, mut b) = connected_peer();
        a.id = 2;
        b.id = 3;
        for v in [&mut a, &mut b] {
            v.player.health.hp = 0;
            v.permit = Some(kill_view::Permit::new(1, 1000));
        }
        let mut peers = [killer, a, b];
        let mut source = Wire::new(source).unwrap();
        let mut clients = [Wire::new(left).unwrap(), Wire::new(right).unwrap()];
        let mut recorder = kill_view::Recorder::default();
        for t in 950..=1000 {
            recorder.record(t, Pose::of(1, &peers[0].player));
        }
        recorder.request(1000);
        let map = Range::layout();
        for tick in 1000..=1001 {
            source
                .send(&transport::Request::Movement(recorder.next(tick).unwrap()))
                .unwrap();
            let deadline = Instant::now() + Duration::from_secs(2);
            while peers[0].clips.is_empty() {
                assert!(Instant::now() < deadline);
                peers[0].step(&map, &mut default(), &mut vec![], 0).unwrap();
            }
            kill_view::relay(&mut peers, tick);
            for (i, c) in clients.iter_mut().enumerate() {
                if tick == 1001 && i == 0 {
                    continue;
                }
                loop {
                    assert!(Instant::now() < deadline);
                    if let Some(reply) = c.receive::<transport::Reply>(32768).unwrap() {
                        assert!(matches!(reply, transport::Reply::Movement(1, _)));
                        break;
                    }
                }
            }
            peers[1].player.health.hp = 100;
        }
        assert!(peers[1].permit.is_none());
        assert!(
            clients[0]
                .receive::<transport::Reply>(32768)
                .unwrap()
                .is_none()
        );
    }

    fn connected_peer() -> (TcpStream, Peer) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let sender = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let wire = Wire::new(listener.accept().unwrap().0).unwrap();
        let peer = Peer {
            finish: default(),
            told_admin: (false, false),
            password_verified: false,
            owe_maps: true,
            told_iff: None,
            told_enemy_map: None,
            told_respawns: None,
            told_tuning: None,
            told_panes: None,
            told_spins: None,
            clips: vec![],
            permit: None,
            told_environment: None,
            failed_logins: 0,
            stats: None,
            name: None,
            admin: false,
            throttle: default(),
            message: None,
            commands: Vec::new(),
            edit: None,
            editing: false,
            catch_up: true,
            credit: 0,
            backlog_ticks: 0,
            recovery_grace: 0,
            spawn_feet: Vec3::ZERO,
            queue: default(),
            route: transport::Route::new().unwrap(),
            wire,
            id: 1,
            slot: 0,
            ack: 0,
            player: Player::default(),
            held: Input::default(),
            shown: None,
            frag: None,
            launch: None,
            rocket: None,
            deploy: None,
            mark: None,
            marks_sent: vec![],
            use_door: false,
            killer: None,
            idle_ticks: 0,
            down_since: None,
            team: None,
            allow_respawn: true,
            frozen: false,
            ready: false,
            ping: None,
        };
        (sender, peer)
    }

    /// Holds the trigger with a frag in hand for `hold` ticks, releases it
    /// and returns how far from the thrower the grenade first lands, or None
    /// when nothing was thrown.
    fn first_landing(map: &Range, yaw: f32, hold: usize) -> Option<f32> {
        let mut p = Player { yaw, ..default() };
        let input = |fire| Input {
            yaw,
            fire,
            ..default()
        };
        p.health.shield = 0;
        p.switch_weapon(WeaponSlot::Frag);
        while !p.ready() {
            input(false).apply(&mut p, map);
        }
        let (mut thrown, mut ticks) = (None, 0);
        while thrown.is_none() && ticks <= hold {
            let cmd = input(ticks < hold);
            cmd.apply(&mut p, map);
            if cmd.throws(&p) {
                thrown = p.throw_frag(map);
            }
            ticks += 1;
        }
        let mut frag = thrown?;
        let start = p.feet.with_y(0.);
        let mut falling = false;
        while !frag.step(map, DT) {
            if falling && frag.vel.y > -1. {
                return Some(frag.pos.with_y(0.).distance(start));
            }
            falling = frag.vel.y < -1.;
        }
        None
    }

    #[test]
    fn server_grenade_throw_inputs() {
        let map = Range::layout();
        holding_the_trigger_throws_a_grenade_farther(&map);
        a_building_throw_cancels_on_a_weapon_switch_or_death_and_keeps_the_grenade(&map);
        the_server_builds_a_throw_through_missing_packets_and_throws_on_release(&map);
    }

    fn holding_the_trigger_throws_a_grenade_farther(map: &Range) {
        // Due east of the range start is open, flat ground.
        let land = |hold| first_landing(map, 1.57, hold).expect("lands");
        let full = (THROW_CHARGE_SECONDS / DT) as usize;
        let [tap, medium, held, beyond] = [1, full / 2, full, full * 2].map(land);
        println!("tap {tap:.1} m, half {medium:.1} m, full {held:.1} m, beyond {beyond:.1} m");
        assert!(tap < 6., "a tap is a short toss: {tap}");
        assert!(
            tap + 2. < medium && medium + 2. < held,
            "{tap} {medium} {held}"
        );
        assert_eq!(held, beyond, "holding past full strength adds nothing");
        // The quick-throw key keeps its full-strength throw.
        let mut p = Player {
            yaw: 1.57,
            ..default()
        };
        let quick = p.throw_frag(map).unwrap();
        let mut charged = Player {
            yaw: 1.57,
            charge: THROW_CHARGE_SECONDS,
            ..default()
        };
        assert_eq!(quick.vel, charged.throw_frag(map).unwrap().vel);
    }

    fn a_building_throw_cancels_on_a_weapon_switch_or_death_and_keeps_the_grenade(map: &Range) {
        let hold = |p: &mut Player, ticks| {
            for _ in 0..ticks {
                Input {
                    fire: true,
                    ..default()
                }
                .apply(p, map);
            }
        };
        let mut p = Player::default();
        p.switch_weapon(WeaponSlot::Frag);
        hold(&mut p, 64);
        assert!(p.charge > 0., "the throw builds once the frag is in hand");
        p.switch_weapon(WeaponSlot::Rifle);
        let release = Input::default();
        release.apply(&mut p, map);
        assert!(!release.throws(&p), "switching away cancels the throw");
        assert_eq!((p.charge, p.frags), (0., FRAG_COUNT));

        p.switch_weapon(WeaponSlot::Smoke);
        hold(&mut p, 64);
        assert!(p.charge > 0.);
        p.health.hp = 0;
        release.apply(&mut p, map);
        assert!(!release.smokes(&p), "dying cancels the throw");
        assert_eq!((p.charge, p.smokes), (0., SMOKE_COUNT));
    }

    #[test]
    fn admin_movement_and_recoil_permissions() {
        let map = Range::layout();
        only_an_admin_flies_and_then_unseen_unharmed_and_unarmed(&map);
        the_server_lets_only_an_admin_fire_without_recoil(&map);
    }

    fn only_an_admin_flies_and_then_unseen_unharmed_and_unarmed(map: &Range) {
        let (_sender, mut peer) = connected_peer();
        peer.player.feet = map.3.spawn(0).feet;
        let ground = peer.player.feet.y;
        let mut seq = 0;
        let mut fly = |peer: &mut Peer, admin: bool, ticks: usize, input: Input| {
            peer.admin = admin;
            let mut shots = 0;
            for _ in 0..ticks {
                seq += 1;
                peer.enqueue(vec![Input { seq, ..input }]).unwrap();
                let shot = peer.step(map, &mut default(), &mut vec![], 0).unwrap();
                shots += usize::from(shot.is_some());
            }
            shots
        };
        let sink = Input {
            noclip: true,
            duck: true,
            ..default()
        };
        fly(&mut peer, false, 64, sink);
        assert!(!peer.player.noclip, "a player cannot fly");
        assert!(
            peer.player.feet.y > ground - 0.3,
            "nor sink into the ground"
        );
        assert_eq!(poses(std::slice::from_ref(&peer), &[]).len(), 1);

        fly(&mut peer, true, 64, sink);
        assert!(peer.player.noclip, "an admin flies");
        assert!(peer.player.feet.y < ground - 5., "through the ground");
        assert!(
            poses(std::slice::from_ref(&peer), &[]).is_empty(),
            "out of every snapshot and the shot history"
        );
        assert!(!peer.player.health.blast(100), "nothing hurts a flier");
        let ammo = peer.player.ammo;
        let fire = Input {
            noclip: true,
            fire: true,
            throw: true,
            ..default()
        };
        assert_eq!(fly(&mut peer, true, 64, fire), 0, "a flier does not fire");
        assert_eq!((peer.player.ammo, peer.player.frags), (ammo, FRAG_COUNT));

        fly(&mut peer, true, 128, Input::default());
        assert!(!peer.player.noclip, "switching it off lands");
        assert!(peer.player.feet.y > ground - 3., "back on the ground");
        assert_eq!(peer.player.health.hp, 100, "without a fall");
        assert!(!peer.player.health.shielded(), "and harm applies again");
        assert_eq!(poses(std::slice::from_ref(&peer), &[]).len(), 1);
    }

    fn the_server_lets_only_an_admin_fire_without_recoil(map: &Range) {
        let (_sender, mut peer) = connected_peer();
        let mut seq = 0;
        let mut fire = |peer: &mut Peer, admin: bool| {
            peer.admin = admin;
            // Release the trigger first, so each round starts a fresh burst.
            seq += 1;
            peer.enqueue(vec![Input { seq, ..default() }]).unwrap();
            peer.step(map, &mut default(), &mut vec![], 0).unwrap();
            while !peer.player.ready() {
                seq += 1;
                peer.enqueue(vec![Input { seq, ..default() }]).unwrap();
                peer.step(map, &mut default(), &mut vec![], 0).unwrap();
            }
            peer.player.recoil = 0.;
            for _ in 0..4 {
                seq += 1;
                let shot = Input {
                    seq,
                    fire: true,
                    calibration: true,
                    ..default()
                };
                peer.enqueue(vec![shot]).unwrap();
                peer.step(map, &mut default(), &mut vec![], 0).unwrap();
            }
            (peer.player.calibration, peer.player.recoil)
        };
        let (calibrated, recoil) = fire(&mut peer, false);
        assert!(!calibrated && recoil > 0., "a player calibrated: {recoil}");
        assert_eq!(fire(&mut peer, true), (true, 0.), "an admin calibrates");
        let (calibrated, recoil) = fire(&mut peer, false);
        assert!(!calibrated && recoil > 0., "signing out keeps it: {recoil}");
    }

    fn the_server_builds_a_throw_through_missing_packets_and_throws_on_release(map: &Range) {
        let (_sender, mut peer) = connected_peer();
        peer.player.switch_weapon(WeaponSlot::Frag);
        let mut seq = 0;
        let mut send = |peer: &mut Peer, fire| {
            seq += 1;
            peer.enqueue(vec![Input {
                seq,
                fire,
                ..default()
            }])
            .unwrap();
            peer.step(map, &mut default(), &mut vec![], 0).unwrap();
        };
        while !peer.player.ready() {
            send(&mut peer, false);
        }
        for _ in 0..16 {
            send(&mut peer, true);
        }
        // Eight ticks without a packet: the server waits a little for late
        // input, then simulates the trigger still held. Nothing is thrown
        // and the throw keeps building.
        for _ in 0..8 {
            peer.step(map, &mut default(), &mut vec![], 0).unwrap();
        }
        assert!(peer.frag.is_none(), "a missing packet released the throw");
        assert_eq!(peer.player.frags, FRAG_COUNT);
        assert!(peer.player.charge > 16. * DT, "{}", peer.player.charge);
        send(&mut peer, false);
        assert!(peer.frag.is_some(), "releasing the trigger throws");
        assert_eq!(peer.player.frags, FRAG_COUNT - 1);
        assert_eq!(peer.player.charge, 0.);
    }

    #[test]
    fn spawn_protection_starts_on_spawn_counts_down_and_ends_on_attack() {
        let map = Range::layout();
        let (_sender, mut peer) = connected_peer();
        peer.place(Vec3::ZERO);
        let full = spawn_protection_ticks();
        assert_eq!(full, (SPAWN_PROTECTION / DT).round() as u16);
        assert_eq!(peer.player.health.shield, full);
        // Standing still lets it run out one tick at a time.
        let mut p = peer.player.clone();
        default::<Input>().apply(&mut p, &map);
        assert_eq!(p.health.shield, full - 1);
        for _ in 1..full {
            default::<Input>().apply(&mut p, &map);
        }
        assert!(!p.health.shielded());
        // Firing or throwing ends it at once.
        for attack in [
            Input {
                fire: true,
                ..default()
            },
            Input {
                throw: true,
                ..default()
            },
        ] {
            let mut p = peer.player.clone();
            attack.apply(&mut p, &map);
            assert_eq!(p.health.shield, 0);
        }
        // Bots spawn protected too.
        let bot = Computer::new(Level::Range, 0, 3, 0);
        assert_eq!(bot.player.health.shield, full);
    }

    #[test]
    fn a_blast_spares_a_spawn_protected_soldier() {
        let mut map = Range::layout();
        let (_a, mut fresh) = connected_peer();
        fresh.place(vec3(0., 0., -20.));
        let (_b, mut exposed) = connected_peer();
        exposed.id = 2;
        exposed.player.feet = vec3(1., 0., -20.);
        let blast = GrenadeBlast {
            muzzle: Vec3::Y,
            flight_seconds: 0.5,
            impact: vec3(0.5, 0.1, -20.),
            armed: true,
            distance: 20.,
        };
        let mut peers = vec![fresh, exposed];
        let mut damage = default();
        let hurt = launcher_hits(
            &mut map,
            blast,
            (9, Vec3::Y, 42),
            &mut peers,
            &mut [],
            &mut damage,
            &mut vec![],
        );
        assert_eq!(hurt, 1);
        assert_eq!(peers[0].player.health.hp, 100);
        assert!(peers[1].player.health.hp < 100);
        assert!(!damage.contains_key(&1) && damage.contains_key(&2));
    }

    /// Soldiers `(id, team, feet)` as peers, for rocket tests.
    fn rocket_range(soldiers: &[(u64, Team, Vec3)]) -> Vec<Peer> {
        soldiers
            .iter()
            .map(|&(id, team, feet)| {
                let (_, mut peer) = connected_peer();
                (peer.id, peer.team, peer.player.feet) = (id, Some(team), feet);
                peer
            })
            .collect()
    }
    fn harm<'a>(
        damage: &'a mut std::collections::HashMap<u64, Vec<u64>>,
        dealt: &'a mut Vec<Dealt>,
        chosen: &'a mut Vec<(u64, Cause)>,
    ) -> Harm<'a> {
        Harm {
            owner: 1,
            owner_eye: Vec3::Y * 1.55,
            tick: 5,
            damage,
            dealt,
            chosen,
        }
    }

    #[test]
    fn a_launch_kills_friend_and_foe_behind_the_tube_but_not_the_shooter() {
        let map = Range::default();
        let mut peers = rocket_range(&[
            (1, Team::Gold, Vec3::ZERO),
            (2, Team::Gold, vec3(0.3, 0., 3.)),
            (3, Team::Blue, vec3(-0.3, 0., 4.)),
            (4, Team::Blue, vec3(0., 0., -4.)),
        ]);
        let launch = Launch {
            eye: Vec3::Y * 1.55,
            dir: Vec3::NEG_Z,
        };
        let (mut damage, mut dealt, mut chosen) = default();
        let hits = harm(&mut damage, &mut dealt, &mut chosen).backblast(
            &map,
            &launch,
            &mut peers,
            &mut [],
        );
        assert_eq!(hits, 2);
        let hp: Vec<_> = peers.iter().map(|p| p.player.health.hp).collect();
        assert_eq!(hp, [100, 0, 0, 100]);
        assert_eq!(peers[1].killer.unwrap().0, 1);
        assert_eq!(chosen, [(2, Cause::Rocket), (3, Cause::Rocket)]);
    }

    #[test]
    fn a_dud_hurts_only_the_soldier_it_strikes_and_an_armed_round_all_nearby() {
        for armed in [false, true] {
            let mut map = Range::default();
            let at = vec3(0., 1., -30.);
            let mut peers = rocket_range(&[
                (2, Team::Blue, at.with_y(0.)),
                (3, Team::Blue, vec3(1.5, 0., -30.)),
                (4, Team::Gold, vec3(-3.5, 0., -30.)),
            ]);
            let blast = GrenadeBlast {
                muzzle: Vec3::Y * 1.55,
                flight_seconds: 0.15,
                impact: at,
                armed,
                distance: 30.,
            };
            let (mut damage, mut dealt, mut chosen) = default();
            harm(&mut damage, &mut dealt, &mut chosen).rocket(
                &mut map,
                blast,
                Some(2),
                &mut peers,
                &mut [],
            );
            let hp: Vec<_> = peers.iter().map(|p| p.player.health.hp).collect();
            assert_eq!(hp[0], 0, "the body of the rocket kills either way");
            if armed {
                assert!(hp[1] == 0 && hp[2] < 100, "{hp:?}");
            } else {
                assert_eq!(hp[1..], [100, 100]);
            }
        }
    }

    #[test]
    fn a_rocket_flies_past_a_soldier_and_never_turns_toward_them() {
        let near_miss = vec3(1.2, 0., -60.);
        let peers = rocket_range(&[(2, Team::Blue, near_miss)]);
        let launch = Launch {
            eye: Vec3::Y * 1.55,
            dir: Vec3::NEG_Z,
        };
        let mut round = launch.rocket();
        for _ in 0..40 {
            let from = round.step(Vec3::ZERO, DT);
            assert!(rocket_meets(from, round.pos, 1, &peers, &[]).is_none());
            assert_eq!(round.pos.x, 0.);
        }
        assert!(round.pos.z < near_miss.z);
        // The same path through a body does strike it.
        let peers = rocket_range(&[
            (1, Team::Gold, Vec3::ZERO),
            (2, Team::Blue, vec3(0., 0., -3.)),
        ]);
        let mut round = launch.rocket();
        let from = round.step(Vec3::ZERO, DT);
        assert_eq!(
            rocket_meets(from, round.pos, 1, &peers, &[]).map(|(id, _)| id),
            Some(2),
            "and passes the shooter's own body"
        );
    }

    #[test]
    fn only_a_fatal_launcher_hit_sends_the_victim_the_killcam_arc() {
        let mut map = Range::default();
        let (socket, mut target) = connected_peer();
        let mut receiver = Wire::new(socket).unwrap();
        target.id = 2;
        target.player.feet = vec3(0., 0., -20.);
        let mut shooter = Player::default();
        shooter.select_role(UnitRole::Grenadier);
        shooter.pitch = -0.1;
        let blast = shooter.fire_grenade(&map).unwrap();
        assert!(blast.armed && blast.flight_seconds > 0.);
        target.player.feet = blast.impact;
        let mut peers = [target];
        for tick in [10, 11] {
            assert_eq!(
                launcher_hits(
                    &mut map,
                    blast,
                    (1, shooter.eye(), tick),
                    &mut peers,
                    &mut [],
                    &mut default(),
                    &mut vec![]
                ),
                1
            );
        }
        assert_eq!(peers[0].player.health.hp, 0);
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            if let Some(reply) = receiver.receive::<transport::Reply>(4096).unwrap() {
                let transport::Reply::FatalLauncher(11, round) = reply else {
                    panic!("expected the lethal shot only")
                };
                assert_eq!(
                    (round.muzzle, round.impact, round.flight_seconds),
                    (blast.muzzle, blast.impact, blast.flight_seconds)
                );
                break;
            }
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    #[test]
    fn server_prediction_across_delayed_inputs() {
        let map = Range::layout();
        split_delivery_recovers_waited_movement_without_losing_fire(&map);
        expired_wait_does_not_accelerate_a_later_burst(&map);
        rescheduled_walk_matches_prediction_without_a_single_tick_burst(&map);
        burst_between_peers_survives_until_the_next_clock_sample(&map);
        pause_without_contiguous_inputs_cannot_fund_a_later_burst(&map);
        buffered_trigger_edges_are_single_use_and_replays_are_rejected(&map);
    }

    fn split_delivery_recovers_waited_movement_without_losing_fire(map: &Range) {
        let (_sender, mut peer) = connected_peer();
        let mut predicted = peer.player.clone();
        let mut seq = 0;
        // Three waits, then two partial packets. Previously the first packet
        // exhausted the queue and discarded the final waited step.
        for (tick, count) in [0, 0, 0, 3, 2, 1].into_iter().enumerate() {
            for _ in 0..count {
                seq += 1;
                let input = Input {
                    seq,
                    movement: Vec2::NEG_Y,
                    jog: true,
                    fire: seq == 5,
                    ..default()
                };
                input.apply(&mut predicted, map);
                peer.enqueue(vec![input]).unwrap();
            }
            let before = peer.ack;
            let shot = peer.step(map, &mut default(), &mut vec![], 0).unwrap();
            assert_eq!(shot.is_some(), tick == 4);
            assert!(peer.ack - before <= 3);
            assert!(peer.ack <= tick as u64 + 1);
            assert_eq!(peer.player.feet, predicted.feet);
        }
        assert_eq!(peer.credit, 0);
        assert_eq!(peer.player.ammo, 19);
    }

    fn expired_wait_does_not_accelerate_a_later_burst(map: &Range) {
        let (_sender, mut peer) = connected_peer();
        peer.step(map, &mut default(), &mut vec![], 0).unwrap();
        for seq in 1..=u64::from(INPUT_GRACE) {
            peer.enqueue(vec![Input { seq, ..default() }]).unwrap();
            peer.step(map, &mut default(), &mut vec![], 0).unwrap();
        }
        assert_eq!(peer.credit, 0);
        let before = peer.ack;
        peer.enqueue(
            (before + 1..=before + 4)
                .map(|seq| Input { seq, ..default() })
                .collect(),
        )
        .unwrap();
        peer.step(map, &mut default(), &mut vec![], 0).unwrap();
        assert_eq!(peer.ack, before + 1);
    }

    fn rescheduled_walk_matches_prediction_without_a_single_tick_burst(map: &Range) {
        let (_sender, mut peer) = connected_peer();
        let mut predicted = peer.player.clone();
        // Twelve inputs arrived during a pause; one more arrives each tick.
        for i in 0..6 {
            let first = if i == 0 { 1 } else { 12 + i };
            for seq in first..=12 + i {
                let cmd = Input {
                    seq,
                    movement: Vec2::NEG_Y,
                    ..default()
                };
                peer.enqueue(vec![cmd]).unwrap();
            }
            let before = peer.ack;
            let missed = if i == 0 { 11 } else { 0 };
            peer.step(map, &mut default(), &mut vec![], missed).unwrap();
            assert!(peer.ack - before <= 3);
            for seq in before + 1..=peer.ack {
                Input {
                    seq,
                    movement: Vec2::NEG_Y,
                    ..default()
                }
                .apply(&mut predicted, map);
            }
            assert_eq!(peer.player.feet, predicted.feet);
        }
        assert_eq!(peer.ack, 17);
        assert_eq!(peer.credit, 0);
    }

    #[cfg(feature = "client")]
    #[test]
    fn observer_sees_still_boots_in_flight_then_running_or_idle() {
        for release in [false, true] {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let addr = listener.local_addr().unwrap().to_string();
            std::thread::spawn(move || {
                let _ = serve(listener, Level::Range, &[], GameMode::Deathmatch);
            });
            let mut runner = Client::with_latency(&addr, 0).unwrap();
            let mut observer = Client::with_latency(&addr, 0).unwrap();
            let (mut map, mut me) = runner.world();
            let (mut view, mut them) = observer.world();
            let mut poses = Vec::new();
            for frame in 0..150 {
                let cmd = Input {
                    movement: if release && frame >= 40 {
                        Vec2::ZERO
                    } else {
                        Vec2::NEG_Y
                    },
                    jump: frame == 32,
                    jog: true,
                    yaw: if frame >= 45 { 0.25 } else { 0. },
                    ..default()
                };
                runner.update(cmd, &mut me, &mut map).unwrap();
                observer.update(default(), &mut them, &mut view).unwrap();
                if let Some(pose) = observer.others.iter().find(|o| o.id == runner.id) {
                    poses.push(*pose);
                }
                std::thread::sleep(Duration::from_secs_f32(DT));
            }
            let takeoff = poses.iter().position(|p| p.jumped).expect("jump observed");
            assert!(
                poses[..takeoff]
                    .windows(2)
                    .any(|s| s[1].stride > s[0].stride)
            );
            let (air, ground) =
                poses[takeoff..].split_at(poses[takeoff..].iter().take_while(|p| p.jumped).count());
            let boots = |p: &Pose| {
                let velocity = injury::gait_velocity(p.speed, p.yaw, p.jumped);
                let figure = injury::Figure::new(
                    &injury::Rig::new(p.height, p.lean, 0.),
                    p.stride,
                    Quat::from_rotation_y(-p.yaw) * velocity,
                    p.reload,
                );
                figure.shins.map(|shin| shin.end())
            };
            assert!(air.windows(2).any(|s| s[1].feet.y > s[0].feet.y));
            assert!(air.windows(2).any(|s| s[1].feet.y < s[0].feet.y));
            for p in air {
                assert_eq!(p.stride, air[0].stride);
                for (a, b) in boots(p).into_iter().zip(boots(&air[0])) {
                    assert!(a.distance(b) < 0.001, "boot moved in flight: {a} -> {b}");
                }
            }
            let last = ground.last().expect("landing observed");
            if release {
                assert_eq!(last.speed, Vec3::ZERO);
                assert_eq!(last.stride, ground[ground.len() - 5].stride);
            } else {
                assert!(last.stride > ground[0].stride);
                assert!(last.speed.length() > 0.);
            }
        }
    }

    #[test]
    fn jump_and_burst_prediction() {
        let map = Range::layout();
        chained_jump_landings_match_prediction(&map);
        a_held_burst_kicks_the_server_player_as_predicted(&map);
    }

    fn chained_jump_landings_match_prediction(map: &Range) {
        let (_sender, mut peer) = connected_peer();
        peer.player.feet = Vec3::X * -5.;
        let mut predicted = peer.player.clone();
        let mut landings = 0;
        for seq in 1..=192 {
            let cmd = Input {
                seq,
                movement: Vec2::NEG_Y,
                jog: true,
                jump: true,
                ..default()
            };
            peer.enqueue(vec![cmd]).unwrap();
            peer.step(map, &mut default(), &mut vec![], 0).unwrap();
            let recovering = predicted.recovery;
            cmd.apply(&mut predicted, map);
            landings += usize::from(predicted.recovery > recovering);
            assert_eq!(peer.player.feet, predicted.feet);
            assert_eq!(peer.player.recovery, predicted.recovery);
        }
        assert!(landings >= 2, "{landings}");
    }

    fn a_held_burst_kicks_the_server_player_as_predicted(map: &Range) {
        let (_sender, mut peer) = connected_peer();
        let mut predicted = peer.player.clone();
        let mut rounds = 0;
        for seq in 1..=40 {
            let cmd = Input {
                seq,
                yaw: predicted.yaw,
                pitch: predicted.pitch,
                aim: true,
                fire: seq > 16,
                ..default()
            };
            peer.enqueue(vec![cmd]).unwrap();
            peer.step(map, &mut default(), &mut vec![], 0).unwrap();
            rounds += usize::from(cmd.apply(&mut predicted, map).is_some());
            let state = |p: &Player| (p.pitch, p.yaw, p.recoil, p.kick, p.burst, p.ammo);
            assert_eq!(state(&peer.player), state(&predicted), "seq {seq}");
        }
        assert!(rounds >= 4, "{rounds}");
    }

    #[test]
    fn only_a_signed_lobby_admin_ticket_grants_admin_and_says_so() {
        let map = Range::layout();
        let mut tickets = identity::Tickets::with_key("test-only-join-key");
        let join = |ticket: String, tickets: &mut identity::Tickets| {
            let (sender, mut peer) = connected_peer();
            let mut wire = Wire::new(sender).unwrap();
            wire.send(&transport::Request::Identify(ticket)).unwrap();
            std::thread::sleep(Duration::from_millis(50));
            let _ = peer.step(&map, tickets, &mut vec![], 0);
            let mut notices = vec![];
            std::thread::sleep(Duration::from_millis(50));
            while let Ok(Some(reply)) = wire.receive::<transport::Reply>(4096) {
                if let transport::Reply::Notice(text) = reply {
                    notices.push(text);
                }
            }
            (peer.admin, peer.name, notices)
        };
        // The admin's nickname alone, or a signed ticket without the grant.
        let (admin, name, notices) = join("name:Finch".into(), &mut tickets);
        assert!(!admin && name.as_deref() == Some("Finch") && notices.is_empty());
        let plain = tickets.issue("Finch", "0123456789abcdef0123456789abcdef", false);
        assert!(!join(plain, &mut tickets).0);
        let granted = tickets.issue("Finch", "fedcba9876543210fedcba9876543210", true);
        let (admin, _, notices) = join(granted, &mut tickets);
        assert!(admin);
        assert_eq!(notices, [LOBBY_ADMIN]);
    }

    fn burst_between_peers_survives_until_the_next_clock_sample(map: &Range) {
        let (_sender, mut peer) = connected_peer();
        peer.enqueue((1..=13).map(|seq| Input { seq, ..default() }).collect())
            .unwrap();
        peer.step(map, &mut default(), &mut vec![], 0).unwrap();
        assert_eq!(peer.ack, 1);
        peer.step(map, &mut default(), &mut vec![], 11).unwrap();
        assert_eq!(peer.ack, 4);
    }

    fn pause_without_contiguous_inputs_cannot_fund_a_later_burst(map: &Range) {
        let (_sender, mut peer) = connected_peer();
        for seq in [1, 3, 4, 5] {
            peer.enqueue(vec![Input { seq, ..default() }]).unwrap();
        }
        peer.step(map, &mut default(), &mut vec![], 11).unwrap();
        peer.enqueue(vec![Input {
            seq: 2,
            ..default()
        }])
        .unwrap();
        peer.step(map, &mut default(), &mut vec![], 0).unwrap();
        assert_eq!(peer.ack, 2);
    }

    fn buffered_trigger_edges_are_single_use_and_replays_are_rejected(map: &Range) {
        let (_sender, mut peer) = connected_peer();
        assert!(
            peer.step(map, &mut default(), &mut vec![], 0)
                .unwrap()
                .is_none()
        );
        assert_eq!(peer.credit, 1);
        let mut predicted = peer.player.clone();
        for seq in 1..=6 {
            let cmd = Input {
                seq,
                movement: Vec2::NEG_Y,
                ..default()
            };
            cmd.apply(&mut predicted, map);
            peer.enqueue(vec![cmd]).unwrap();
        }
        // One missed tick allows exactly one extra step, not the entire batch.
        for ack in 2..=6 {
            assert!(
                peer.step(map, &mut default(), &mut vec![], 0)
                    .unwrap()
                    .is_none()
            );
            assert_eq!(peer.ack, ack);
        }
        assert_eq!(peer.player.feet, predicted.feet);
        assert!(
            peer.step(map, &mut default(), &mut vec![], 0)
                .unwrap()
                .is_none()
        );
        for (seq, fire) in [(8, true), (7, false), (9, true), (9, true)] {
            peer.enqueue(vec![Input {
                seq,
                fire,
                ..default()
            }])
            .unwrap();
        }
        assert!(
            peer.step(map, &mut default(), &mut vec![], 0)
                .unwrap()
                .is_some()
        );
        assert_eq!((peer.ack, peer.player.ammo), (8, 19));
        assert!(peer.held.pitch > 0.);
        assert_eq!(peer.held.pitch, peer.player.pitch);
        assert_eq!(peer.held.yaw, peer.player.yaw);
        // The second edge is consumed, but the rifle is still cycling.
        assert!(
            peer.step(map, &mut default(), &mut vec![], 0)
                .unwrap()
                .is_none()
        );
        assert_eq!((peer.ack, peer.player.ammo), (9, 19));
        peer.enqueue(vec![Input {
            seq: 9,
            fire: true,
            ..default()
        }])
        .unwrap();
        assert!(
            peer.step(map, &mut default(), &mut vec![], 0)
                .unwrap()
                .is_none()
        );
        assert_eq!(peer.ack, 9);
        assert_eq!(peer.player.ammo, 19);
        // A persistent four-command delay must drain even with no gap
        // credits. A fire command at the drain boundary must be delivered.
        peer.credit = 0;
        for i in 0..8 {
            let from = if i == 0 { 10 } else { 13 + i };
            peer.enqueue(
                (from..=13 + i)
                    .map(|seq| Input {
                        seq,
                        fire: seq == 18,
                        ..default()
                    })
                    .collect(),
            )
            .unwrap();
            let shot = peer.step(map, &mut default(), &mut vec![], 0).unwrap();
            assert_eq!(shot.is_some(), i == 7);
        }
        assert_eq!(peer.ack, 18);
    }

    #[test]
    fn welcome_wire_carries_protocol_tag_and_revision() {
        // Guards the handshake: the first bytes must identify the
        // protocol, and the Welcome payload must round-trip the slot and
        // the 32-byte map revision so the client can validate before gameplay.
        let revision = [0xABu8; 32];
        let encoded =
            transport::encode(&transport::Reply::Welcome(Level::Embassy, 3, revision)).unwrap();
        assert!(
            encoded.starts_with(transport::VERSION),
            "expected {:?} tag, got {:?}",
            transport::VERSION,
            &encoded[..4.min(encoded.len())]
        );
        match transport::decode::<transport::Reply>(&encoded).unwrap() {
            transport::Reply::Welcome(level, slot, got) => {
                assert_eq!(level, Level::Embassy);
                assert_eq!(slot, 3);
                assert_eq!(got, revision);
            }
            _ => panic!("expected Welcome"),
        }
    }

    #[test]
    fn decoding_rejects_prior_protocol_tags() {
        // A client speaking FC10 (or any other tag) must not be silently
        // accepted — it would bypass the revision handshake entirely.
        for tag in [
            b"FC10", b"FC21", b"FC22", b"FC23", b"FC24", b"FC25", b"FC26", b"FC27", b"FC28",
            b"FC29", b"FC30", b"FC31", b"FC32", b"FC33", b"FC34", b"FC35", b"FC36", b"FC37",
            b"FC38", b"FC39", b"FC40", b"FC41", b"FC42", b"FC43", b"FC44", b"FC45", b"FC46",
            b"FC47", b"FC48", b"FC49", b"FC50", b"FC51", b"FC52", b"FC53", b"FC54", b"FC55",
            b"FC56", b"FC57", b"FC58", b"FC59", b"FC60", b"FC61", b"FC62", b"FC63", b"FC64",
            b"FC74", b"FC75", b"FC76", b"FC77", b"FC78", b"FC79", b"FC80", b"FC81", b"FC82",
            b"FC83", b"FC84", b"FC85", b"FC86",
        ] {
            let mut legacy = tag.to_vec();
            legacy.extend_from_slice(&[0; 8]);
            assert!(transport::decode::<transport::Reply>(&legacy).is_err());
        }
    }

    #[cfg(feature = "client")]
    fn fake_welcome_server(revision: [u8; 32]) -> (String, std::thread::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        let handle = std::thread::spawn(move || {
            let (socket, _) = listener.accept().unwrap();
            let mut wire = Wire::new(socket).expect("wire");
            let _ = wire.send(&transport::Reply::Welcome(Level::Range, 0, revision));
            // Keep the stream open so the client-side welcome() does not race the EOF.
            std::thread::sleep(Duration::from_millis(500));
        });
        (addr, handle)
    }

    #[cfg(feature = "client")]
    #[test]
    fn client_rejects_mismatch_when_server_does_not_supply_map() {
        // Exercises the whole handshake: the mismatch must abort the join
        // before any gameplay state is exchanged, and the error must be
        // actionable so the player knows what to do next.
        let local = Level::Range.revision().unwrap();
        let mut bogus = local;
        bogus[0] ^= 0xFF;
        let (addr, handle) = fake_welcome_server(bogus);
        let err = match Client::with_latency(&addr, 0) {
            Ok(_) => panic!("mismatched revision was accepted"),
            Err(err) => err,
        };
        let msg = err.to_string();
        assert!(
            msg.contains("revision mismatch"),
            "missing revision mismatch phrasing: {msg}"
        );
        assert!(
            msg.contains("--update-assets") || msg.contains("reinstall"),
            "mismatch error must tell the player how to recover: {msg}"
        );
        let _ = handle.join();
    }

    #[test]
    fn modified_cover_on_disk_changes_shot_collision() {
        // Regression for the whole map-data-on-disk pipeline: a changed
        // cover position in the JSON must change what the server's
        // collision ray hits, without recompilation. This half runs in
        // process via the public `MapFile` API; the matching subprocess
        // test in `tests/map_regression.rs` proves a fresh process picks
        // up the same disk edit.
        use crate::sim::maps::MapFile;
        let bytes = std::fs::read(crate::sim::maps::path(Level::Range)).expect("range map on disk");
        let original: MapFile = serde_json::from_slice(&bytes).expect("parse range map");
        original.validate(Level::Range).expect("original validates");

        // Pick the lane-10 target board (BOARDS[0] = (0, 10)): it sits at
        // (0, 1.5, -10) with a ~1.5m wide face. A shot from the firing
        // line down the lane hits it at point.z ≈ -10.
        let board_index = original
            .solids
            .iter()
            .position(|s| s.name == "board" && s.pos[0].abs() < 0.1 && (s.pos[2] + 10.).abs() < 0.1)
            .expect("lane 10 board in disk map");
        let baseline_range = original.to_range(Level::Range).unwrap();
        let eye = vec3(0., 1.6, 0.);
        let aim = Vec3::NEG_Z;
        let baseline = baseline_range
            .ray(eye, aim, 250.)
            .expect("ray hits something downrange");
        assert_eq!(
            baseline.name, "board",
            "baseline should hit the first lane board"
        );
        assert!(
            (baseline.point.z + 10.).abs() < 0.2,
            "baseline z {}",
            baseline.point.z
        );

        // Move the board 20m to the side so the ray can no longer reach it.
        let mut shifted = original;
        shifted.solids[board_index].pos[0] += 20.;
        shifted
            .validate(Level::Range)
            .expect("edited copy validates");
        let shifted_range = shifted.to_range(Level::Range).unwrap();
        let shifted_hit = shifted_range
            .ray(eye, aim, 250.)
            .expect("still hits backstop");
        assert_ne!(
            shifted_hit.surface, baseline.surface,
            "moved board should not be the first surface hit any more"
        );
        assert!(
            (shifted_hit.point - baseline.point).length() > 1.0,
            "shifted hit {:?} too close to baseline {:?}",
            shifted_hit.point,
            baseline.point
        );
    }

    #[cfg(feature = "client")]
    #[test]
    fn client_accepts_matching_map_revision() {
        // Pair of the mismatch test: when the revisions line up the
        // handshake must succeed through the same code path without
        // tripping the gameplay guard.
        let local = Level::Range.revision().unwrap();
        let (addr, handle) = fake_welcome_server(local);
        let client = Client::with_latency(&addr, 0).expect("matching revision accepted");
        assert_eq!(client.level, Level::Range);
        drop(client);
        let _ = handle.join();
    }

    #[cfg(feature = "client")]
    #[test]
    fn bots_added_at_different_skills_keep_their_own() {
        let mut bots = vec![Computer::new(Level::Range, 0, 2, 0)];
        let run = |text: &str, bots: &mut Vec<Computer>| {
            bot_command(text, bots, |_| false, Level::Range, 9)
        };
        assert!(run("/bots add 1", &mut bots).unwrap().ends_with("skill 1)"));
        assert!(run("/bots add 5", &mut bots).unwrap().ends_with("skill 5)"));
        assert_eq!(
            run("/bots add 0", &mut bots).unwrap_err(),
            "Bot skill must be 1 to 5."
        );
        let skills: Vec<_> = bots.iter().map(|b| (b.skill, b.brain.skill())).collect();
        assert_eq!(
            skills,
            [(2, 2), (1, 1), (5, 5)],
            "the existing bot is unchanged"
        );
    }

    #[test]
    fn admins_add_bots_into_free_slots_and_remove_them_by_number() {
        let mut bots = vec![Computer::new(Level::Range, 0, 3, 0)];
        // A human holds the seat that belongs to the second bot.
        let taken = |slot| slot == bot_seat(1);
        let run =
            |text: &str, bots: &mut Vec<Computer>| bot_command(text, bots, taken, Level::Range, 9);
        assert_eq!(
            run("/bot add", &mut bots).unwrap(),
            format!("added {} (bot 3, skill 3)", bot_name(2))
        );
        while run("/bot add", &mut bots).is_ok() {}
        assert_eq!(bots.len(), MAX_PLAYERS - 2, "all but two seats");
        assert!(bots.iter().all(|b| b.index != 1 && bot_seat(b.index) != 0));
        assert_eq!(
            run("/bot add 5", &mut bots).unwrap_err(),
            "The server is full."
        );
        assert!(run("/bot add 6", &mut bots).is_err());
        assert!(run("/bot remove 2", &mut bots).is_err());
        assert!(run("/kick Bot", &mut bots).is_err());
        assert_eq!(
            run("/bot remove 1", &mut bots).unwrap(),
            format!("removed {}", bot_name(0))
        );
        assert_eq!(
            run("/bots add 5", &mut bots).unwrap(),
            format!("added {} (bot 1, skill 5)", bot_name(0))
        );
        // By name, with or without the BOT prefix, in any case.
        let name = bot_name(0)[4..].to_uppercase();
        assert_eq!(
            run(&format!("/bot remove {name}"), &mut bots).unwrap(),
            format!("removed {}", bot_name(0))
        );
        run("/bot add", &mut bots).unwrap();
        assert_eq!(
            run("/bot remove", &mut bots).unwrap(),
            format!("removed {}", bot_name(0))
        );
        let left: Vec<_> = bots.iter().map(|b| (b.index, b.id)).collect();
        assert_eq!(left.len(), MAX_PLAYERS - 3);
        assert_eq!(left[0], (2, u64::MAX - 2));
        assert!(run("/bot remove all extra", &mut bots).is_err());
        assert_eq!(bots.len(), left.len());
        assert_eq!(
            run("/bots remove all", &mut bots).unwrap(),
            "removed all bots"
        );
        assert!(bots.is_empty());
        assert_eq!(
            run("/bot remove all", &mut bots).unwrap_err(),
            "No bots to remove."
        );
    }

    #[cfg(feature = "client")]
    #[test]
    fn rapid_bot_adds_reach_both_clients_and_respect_logout() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        std::thread::spawn(move || {
            let _ = serve(listener, Level::Range, &[], GameMode::Deathmatch);
        });
        let mut host = Client::with_latency(&addr, 0).unwrap();
        let mut guest = Client::with_latency(&addr, 0).unwrap();
        let (mut map, mut player) = host.world();
        let (mut other, mut soldier) = guest.world();
        for order in [
            "/bots add 1",
            "/bot add 5",
            "/bots add",
            "/logout",
            "/bots add 2",
        ] {
            host.say(order.into());
        }

        let bot_count = |client: &Client| client.scores().iter().filter(|row| row.bot).count();
        let denied = |client: &Client| {
            client
                .console()
                .iter()
                .any(|line| line == "Only server admins can manage bots.")
        };
        // A server tick may fall between logout and the final add. That last
        // request can be throttled as a guest or rejected by the admin check.
        for _ in 0..64 {
            host.update(default(), &mut player, &mut map).unwrap();
            guest.update(default(), &mut soldier, &mut other).unwrap();
            if !host.admin() && bot_count(&host) >= 3 && bot_count(&guest) >= 3 && denied(&host) {
                break;
            }
            std::thread::sleep(Duration::from_secs_f32(DT));
        }
        assert!(!host.admin());
        assert_eq!(bot_count(&host), 3);
        assert_eq!(bot_count(&guest), 3);
        for (index, skill) in [1, 5, 3].into_iter().enumerate() {
            let notice = format!(
                "added {} (bot {}, skill {skill}).",
                bot_name(index),
                index + 1
            );
            assert!(host.console().iter().any(|line| line.ends_with(&notice)));
        }
    }

    #[cfg(feature = "client")]
    #[test]
    fn a_server_seats_twenty_and_turns_the_next_player_away() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        std::thread::spawn(move || {
            let _ = serve(listener, Level::Range, &[1; MAX_BOTS], GameMode::Deathmatch);
        });
        let mut client = Client::with_latency(&addr, 0).unwrap();
        let (mut map, mut player) = client.world();
        let full = Client::with_latency(&addr, 0)
            .err()
            .expect("no seat is left");
        assert_eq!(full.to_string(), "The server is full (20/20 players).");
        // Bots start thinking once the client has two seconds of inputs in.
        for _ in 0..200 {
            let cmd = Input {
                yaw: player.yaw,
                ..default()
            };
            client.update(cmd, &mut player, &mut map).unwrap();
            std::thread::sleep(Duration::from_secs_f32(DT));
        }
        assert_eq!(client.others.len(), MAX_PLAYERS - 1);
        let mut everyone: Vec<_> = client.others.iter().map(|o| o.feet).collect();
        everyone.push(player.feet);
        for (i, a) in everyone.iter().enumerate() {
            for b in &everyone[i + 1..] {
                assert!(a.distance(*b) >= 1., "two soldiers share a spot: {a} {b}");
            }
        }
    }

    #[cfg(feature = "client")]
    #[test]
    fn a_team_server_seats_players_and_balances_bots() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        std::thread::spawn(move || {
            let _ = serve(listener, Level::Embassy, &[2], GameMode::Team);
        });
        let mut client = Client::with_latency(&addr, 0).unwrap();
        let (mut map, mut player) = client.world();
        let bot = u64::MAX;
        let mut sides = vec![];
        for tick in 0..192 {
            if tick == 64 {
                client.say("/team gold".into());
            }
            client.update(default(), &mut player, &mut map).unwrap();
            let now = (
                client.team(client.id),
                client.team(bot),
                client.game().map(|g| g.phase),
            );
            if now.0.is_some() && sides.last() != Some(&now) {
                sides.push(now);
            }
            std::thread::sleep(Duration::from_secs_f32(DT));
        }
        // The bot fills red first. The newcomer joins blue, which starts the
        // countdown, then moves to red and the bot changes sides to balance.
        let (red, blue, countdown) = (Some(Team::Gold), Some(Team::Blue), Some(Phase::Countdown));
        assert_eq!(sides.first(), Some(&(blue, red, countdown)));
        assert_eq!(sides.last(), Some(&(red, blue, countdown)));
        assert!(
            client
                .chat_log()
                .lines(true)
                .any(|l| l.text.contains("joined GOLD")),
        );
    }

    #[cfg(feature = "client")]
    #[test]
    fn a_player_swaps_places_with_a_bot_to_join_a_full_team() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        std::thread::spawn(move || {
            let _ = serve(listener, Level::Range, &[2, 2], GameMode::Team);
        });
        let mut a = Client::with_latency(&addr, 0).unwrap();
        let (mut map_a, mut player_a) = a.world();
        let mut b = Client::with_latency(&addr, 0).unwrap();
        let (mut map_b, mut player_b) = b.world();
        let bots = [u64::MAX, u64::MAX - 1];
        let other = |t: Team| {
            if t == Team::Gold {
                Team::Blue
            } else {
                Team::Gold
            }
        };
        let mut sizes = vec![];
        let (mut step, mut at, mut start, mut first_swap) = (0, 0, None, None);
        for tick in 0..640 {
            a.update(default(), &mut player_a, &mut map_a).unwrap();
            b.update(default(), &mut player_b, &mut map_b).unwrap();
            // The server hands out ids after the handshake.
            let ids = [a.id, b.id];
            let known = ids.into_iter().chain(bots).all(|id| a.team(id).is_some());
            match step {
                // Each human starts on a side of their own, next to a bot.
                0 if known => {
                    let (ta, tb) = (a.team(a.id).unwrap(), a.team(b.id));
                    assert_ne!(Some(ta), tb);
                    start = Some(ta);
                    a.say(format!("/team {}", other(ta).name()));
                }
                // A swapped with a bot, so B now goes over to A's old side
                // and the bots rebalance as usual.
                1 if tick >= at + 96 => {
                    first_swap = Some(bots.map(|id| a.team(id)));
                    b.say(format!("/team {}", start.unwrap().name()));
                }
                // The other way round: A follows B back with another swap.
                2 if tick >= at + 96 => a.say(format!("/team {}", start.unwrap().name())),
                _ => {
                    // B's plain switch may show uneven sides until the bots
                    // rebalance; the swaps must never.
                    if known && step != 2 {
                        let mut size = [0; 2];
                        for id in ids.into_iter().chain(bots) {
                            size[a.team(id).unwrap().index()] += 1;
                        }
                        sizes.push(size);
                    }
                    std::thread::sleep(Duration::from_secs_f32(DT));
                    continue;
                }
            }
            (step, at) = (step + 1, tick);
            std::thread::sleep(Duration::from_secs_f32(DT));
        }
        assert_eq!(step, 3, "the clients never learned the teams");
        let start = start.unwrap();
        let first_swap = first_swap.unwrap();
        assert_eq!(
            first_swap.iter().filter(|&&t| t == Some(start)).count(),
            2,
            "the bot from A's new side took A's old place: {first_swap:?}"
        );
        assert_eq!([a.team(a.id), a.team(b.id)], [Some(start); 2]);
        assert!(
            sizes.iter().all(|&s| s == [2, 2]),
            "both teams stay at two through each swap: {:?}",
            sizes.iter().find(|&&s| s != [2, 2])
        );
        let swaps = a
            .chat_log()
            .lines(true)
            .filter(|l| l.text.contains("swapping places with a bot"))
            .count();
        assert_eq!(swaps, 2);
    }

    #[cfg(feature = "client")]
    #[test]
    fn the_admin_grant_lasts_the_connection_through_respawns_and_rounds() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        std::thread::spawn(move || {
            let _ = serve(listener, Level::Range, &[], GameMode::Team);
        });
        let mut client = Client::with_latency(&addr, 0).unwrap();
        let (mut map, mut player) = client.world();
        let mut seen = vec![];
        let mut respawned = false;
        // Chat allows one message a second.
        for tick in 0..560 {
            match tick {
                16 => client.say("/kill".into()),
                96 => client.say("/logout".into()),
                176 => client.say("/login wrong".into()),
                256 => client.say("/login admin".into()),
                336 => client.say("/match start".into()),
                416 => client.say("/match restart".into()),
                496 => client.say("/logout".into()),
                _ => {}
            }
            let cmd = Input {
                respawn: tick > 300,
                ..default()
            };
            let alive = player.health.hp > 0;
            client.update(cmd, &mut player, &mut map).unwrap();
            respawned |= tick > 300 && !alive && player.health.hp > 0;
            if tick % 80 == 79 {
                seen.push(client.admin());
                assert_eq!(client.can_inspect(), (256..496).contains(&tick));
            }
            std::thread::sleep(Duration::from_secs_f32(DT));
        }
        assert_eq!(
            seen,
            [true, false, false, true, true, true, false],
            "local, signed out, wrong password, retry, new round, after it, signed out"
        );
        assert!(respawned, "respawned while signed in");
        let notices: Vec<_> = client
            .chat_log()
            .lines(true)
            .map(|l| l.text.clone())
            .collect();
        assert!(
            notices.iter().any(|n| n == "Wrong admin password."),
            "{notices:?}"
        );
        assert!(
            notices.iter().any(|n| n.ends_with("restarted the match.")),
            "{notices:?}"
        );
        assert!(
            !notices.iter().any(|n| n.contains("/login")),
            "passwords are never echoed"
        );
    }

    #[cfg(feature = "client")]
    #[test]
    fn a_flying_admin_predicts_the_flight_and_vanishes_from_other_players() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        std::thread::spawn(move || {
            let _ = serve(listener, Level::Range, &[], GameMode::Deathmatch);
        });
        let mut a = Client::with_latency(&addr, 0).unwrap();
        let mut b = Client::with_latency(&addr, 0).unwrap();
        let (mut map_a, mut pa) = a.world();
        let (mut map_b, mut pb) = b.world();
        let sink = Input {
            noclip: true,
            duck: true,
            ..default()
        };
        let (mut ground, mut deepest, mut worst) = (None, f32::MAX, 0f32);
        let (mut hidden, mut shown_again, mut b_flew) = (false, false, false);
        // Chat allows one message a second.
        for tick in 0..640 {
            if tick == 16 {
                b.say("/logout".into());
            }
            let flying = (200..328).contains(&tick);
            let ia = if flying { sink } else { Input::default() };
            let ib = if tick >= 200 { sink } else { Input::default() };
            a.update(ia, &mut pa, &mut map_a).unwrap();
            b.update(ib, &mut pb, &mut map_b).unwrap();
            if tick == 199 {
                ground = Some(pa.feet.y);
            }
            if (240..400).contains(&tick) {
                worst = worst.max(a.correction);
            }
            if flying && tick > 240 {
                deepest = deepest.min(pa.feet.y);
                hidden |= tick > 300 && b.others.iter().all(|o| o.id != a.id);
            }
            if tick > 600 {
                shown_again |= b.others.iter().any(|o| o.id == a.id);
                b_flew |= pb.noclip;
            }
            std::thread::sleep(Duration::from_secs_f32(DT));
        }
        let ground = ground.unwrap();
        assert!(deepest < ground - 5., "A flew down through the ground");
        assert!(
            worst < 0.5,
            "the client predicts the flight and the landing: {worst}"
        );
        assert!(hidden, "B stops seeing A in flight");
        assert!(!pa.noclip && pa.feet.y > ground - 3., "A lands again");
        assert_eq!(pa.health.hp, 100, "unhurt");
        assert!(shown_again, "and B sees A again");
        assert!(
            !b_flew && pb.feet.y > ground - 3.,
            "B, signed out, cannot fly"
        );
    }

    #[cfg(feature = "client")]
    #[test]
    fn a_local_admin_forces_the_match_through_its_phases() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        std::thread::spawn(move || {
            let _ = serve(listener, Level::Range, &[], GameMode::Team);
        });
        let mut client = Client::with_latency(&addr, 0).unwrap();
        let (mut map, mut player) = client.world();
        let mut phases = vec![];
        // Chat allows one message a second.
        for tick in 0..240 {
            match tick {
                16 => client.say("/match start".into()),
                96 => client.say("/match restart".into()),
                176 => client.say("/match end".into()),
                _ => {}
            }
            client.update(default(), &mut player, &mut map).unwrap();
            if let Some(game) = client.game()
                && phases.last() != Some(&game.phase)
            {
                phases.push(game.phase);
            }
            std::thread::sleep(Duration::from_secs_f32(DT));
        }
        // Alone on red, so the warmup only ends when the admin starts it.
        assert_eq!(phases, [Phase::Warmup, Phase::Live, Phase::Warmup]);
        let notices: Vec<_> = client
            .chat_log()
            .lines(true)
            .map(|l| l.text.clone())
            .collect();
        for done in [
            "started the match.",
            "restarted the match.",
            "ended the match.",
        ] {
            assert!(
                notices.iter().any(|n| n.ends_with(done)),
                "{done} in {notices:?}"
            );
        }
    }

    #[cfg(feature = "client")]
    #[test]
    fn a_local_admin_learns_their_role_and_kicks_a_player() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        std::thread::spawn(move || {
            let _ = serve(listener, Level::Range, &[], GameMode::Deathmatch);
        });
        let mut host = Client::with_latency(&addr, 0).unwrap();
        let (mut map, mut player) = host.world();
        let mut guest = Client::with_latency(&addr, 0).unwrap();
        let (mut guest_map, mut guest_player) = guest.world();
        let mut kicked = false;
        for tick in 0..160 {
            if tick == 64 {
                host.say(format!("/kick {}", guest.id));
            }
            host.update(default(), &mut player, &mut map).unwrap();
            if !kicked {
                kicked = guest
                    .update(default(), &mut guest_player, &mut guest_map)
                    .is_err()
                    || guest.error.is_some();
            }
            std::thread::sleep(Duration::from_secs_f32(DT));
        }
        assert!(host.admin(), "loopback hosts are told they are admins");
        assert!(kicked, "the guest's connection ends");
        assert!(host.scores().iter().all(|r| r.id != guest.id));
        assert!(
            host.chat_log()
                .lines(true)
                .any(|l| l.text.contains("kicked Guest P"))
        );
    }

    #[test]
    fn each_round_opens_with_freeze_time_before_its_clock_runs() {
        let mut game = Game::new(true);
        game.freeze = 10;
        game.advance(1, [1, 1]);
        let start = 1 + COUNTDOWN_TICKS;
        assert_eq!(game.advance(start, [1, 1]), Some(Phase::Live));
        assert!(game.frozen(start + 639));
        assert!(!game.frozen(start + 640));
        let state = game.state(start);
        assert_eq!((state.freeze, state.freeze_until), (10, start + 640));
        assert!(state.frozen(start + 639) && !state.frozen(start + 640));
        assert_eq!(state.seconds as u64, (640 + ELIMINATION_ROUND_TICKS) / 64);
        // The next round freezes again.
        let end = start + 700;
        assert_eq!(
            game.advance_with_living(end, [1, 1], [1, 0], [0, 0]),
            Some(Phase::Countdown)
        );
        assert!(!game.frozen(end + 1), "no freeze between rounds");
        let next = end + ELIMINATION_RESET_TICKS;
        assert_eq!(game.advance(next, [1, 1]), Some(Phase::Live));
        assert!(game.frozen(next + 1));
        // An admin's forced start freezes too; zero turns it off.
        game.freeze = 0;
        game.force("/match restart", next + 10).unwrap();
        assert!(!game.frozen(next + 10));
    }

    #[test]
    fn a_frozen_soldier_looks_and_switches_weapons_but_stays_put_and_holds_fire() {
        let map = Range::layout();
        let mut p = Level::Range.spawn(0);
        let feet = p.feet;
        let ammo = p.ammo;
        let held = Input {
            movement: Vec2::new(0., 1.),
            jump: true,
            prone: true,
            fire: true,
            throw: true,
            yaw: p.yaw + 1.,
            pitch: 0.3,
            ..default()
        };
        for _ in 0..64 {
            assert!(held.frozen().apply(&mut p, &map).is_none());
            assert!(!held.frozen().throws(&p));
        }
        assert_eq!(p.feet, feet);
        assert_eq!(p.ammo, ammo);
        assert!(!p.prone);
        assert_eq!((p.yaw, p.pitch), (held.yaw, 0.3));
        let switch = Input {
            switch: Some(WeaponSlot::Frag),
            ..held
        };
        switch.frozen().apply(&mut p, &map);
        assert_eq!(p.slot, WeaponSlot::Frag);
    }

    #[cfg(feature = "client")]
    #[test]
    fn freeze_time_holds_the_player_at_spawn_on_server_and_client_alike() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        std::thread::spawn(move || {
            let _ = serve(listener, Level::Range, &[], GameMode::Team);
        });
        let mut host = Client::with_latency(&addr, 0).unwrap();
        let (mut map, mut player) = host.world();
        host.say("/freeze 2".into());
        let mut frozen_ticks = 0;
        let mut held_at = None;
        let mut first_frozen = None;
        let mut largest_correction: f32 = 0.;
        let mut next = std::time::Instant::now();
        for tick in 0..640 {
            if tick == 80 {
                host.say("/match start".into());
            }
            let live = host.game().is_some_and(|g| g.phase == Phase::Live);
            let input = Input {
                movement: Vec2::new(0., 1.),
                fire: live,
                yaw: player.yaw,
                ..default()
            };
            host.update(input, &mut player, &mut map).unwrap();
            // The first frozen ticks carry the move to spawn; after that,
            // client and server agree through the freeze and its end.
            if frozen_ticks > 16 {
                largest_correction = largest_correction.max(host.correction);
            }
            if host.game().is_some_and(|g| g.frozen(host.tick)) {
                frozen_ticks += 1;
                first_frozen.get_or_insert(host.tick);
                let (feet, ammo) = *held_at.get_or_insert((player.feet, player.ammo));
                assert_eq!(player.feet.xz(), feet.xz(), "held at spawn");
                assert_eq!(player.ammo, ammo, "no shots while frozen");
            } else if let Some((feet, _)) = held_at
                && player.feet.xz().distance(feet.xz()) > 2.
            {
                let game = host.game().unwrap();
                assert_eq!(game.freeze, 2);
                let held = game.freeze_until - first_frozen.unwrap();
                assert!(held >= 120, "held for {held} of 128 ticks");
                assert!(
                    largest_correction < 0.01,
                    "corrected {largest_correction} m"
                );
                return;
            }
            // Pace by deadline, as the game's fixed timestep does: sleep
            // overshoot (large on macOS) would otherwise leave this client
            // ticking slower than the server, which then repeats a held
            // input and corrects the walk by a step (#592).
            next += Duration::from_secs_f32(DT);
            std::thread::sleep(next.saturating_duration_since(std::time::Instant::now()));
        }
        panic!("the player never moved off spawn ({frozen_ticks} frozen ticks)");
    }

    #[cfg(feature = "client")]
    #[test]
    fn iff_is_set_by_admins_for_current_and_joining_players() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        std::thread::spawn(move || {
            let _ = serve(listener, Level::Range, &[], GameMode::Team);
        });
        let mut host = Client::with_latency(&addr, 0).unwrap();
        let (mut map, mut player) = host.world();
        host.say("/iff reticle".into());
        for _ in 0..160 {
            host.update(default(), &mut player, &mut map).unwrap();
            if host.iff() == Iff::Reticle {
                break;
            }
            std::thread::sleep(Duration::from_secs_f32(DT));
        }
        assert_eq!(host.iff(), Iff::Reticle);
        let mut guest = Client::with_latency(&addr, 0).unwrap();
        let (mut other, mut soldier) = guest.world();
        guest.say("/logout".into());
        for _ in 0..80 {
            guest.update(default(), &mut soldier, &mut other).unwrap();
            host.update(default(), &mut player, &mut map).unwrap();
            std::thread::sleep(Duration::from_secs_f32(DT));
        }
        assert_eq!(guest.iff(), Iff::Reticle);
        assert!(!guest.admin());
        let denied = |c: &Client| {
            c.console()
                .iter()
                .any(|s| s.contains("Only server admins can change IFF"))
        };
        guest.say("/iff names".into());
        for _ in 0..160 {
            guest.update(default(), &mut soldier, &mut other).unwrap();
            if denied(&guest) {
                break;
            }
            std::thread::sleep(Duration::from_secs_f32(DT));
        }
        assert!(denied(&guest));
        for mode in [Iff::LineOfSight, Iff::Names, Iff::Off] {
            host.say(format!("/iff {}", mode.label()));
            // Keep both clients connected across the chat rate limit.
            for _ in 0..80 {
                guest.update(default(), &mut soldier, &mut other).unwrap();
                host.update(default(), &mut player, &mut map).unwrap();
                std::thread::sleep(Duration::from_secs_f32(DT));
            }
            assert_eq!(guest.iff(), mode);
            assert_eq!(host.iff(), mode);
        }
    }

    #[cfg(feature = "client")]
    #[test]
    fn admins_set_time_and_weather_for_current_and_joining_players() {
        use crate::weather::{Environment, TimeOfDay, Weather};
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        std::thread::spawn(move || {
            let _ = serve(listener, Level::Embassy, &[], GameMode::Deathmatch);
        });
        let mut host = Client::with_latency(&addr, 0).unwrap();
        let (mut map, mut player) = host.world();
        let mut guest = Client::with_latency(&addr, 0).unwrap();
        let (mut other, mut soldier) = guest.world();
        guest.say("/logout".into());
        // The server takes one command a second from each player, so each
        // step waits out the throttle, sends, and runs until `done`.
        let mut step = |by_host: bool, command: &str, done: &dyn Fn(&Client, &Client) -> bool| {
            for tick in 0..64 * 4 {
                if tick == 70 {
                    if by_host {
                        host.say(command.into());
                    } else {
                        guest.say(command.into());
                    }
                }
                host.update(default(), &mut player, &mut map).unwrap();
                guest.update(default(), &mut soldier, &mut other).unwrap();
                if tick > 70 && done(&host, &guest) {
                    return;
                }
                std::thread::sleep(Duration::from_secs_f32(DT));
            }
            panic!(
                "{command}: host {:?}, guest {:?}",
                host.environment(),
                guest.environment()
            );
        };
        step(true, "/time sunset", &|h, g| {
            h.environment().time == TimeOfDay::Sunset && g.environment().time == TimeOfDay::Sunset
        });
        step(true, "/time 14:30", &|h, g| {
            h.environment().time == TimeOfDay::At(870) && g.environment().time == TimeOfDay::At(870)
        });
        let night = Environment {
            time: TimeOfDay::Night,
            ..default()
        };
        step(true, "/time night", &|h, g| {
            h.environment() == night && g.environment() == night
        });
        let fog = Environment {
            weather: Weather::DenseFog,
            ..night
        };
        step(true, "/weather dense fog", &|h, g| {
            h.environment() == fog && g.environment() == fog
        });
        // A guest cannot change it.
        let console_has = |c: &Client, text: &str| c.console().iter().any(|s| s.contains(text));
        step(false, "/weather clear", &|_, g| {
            console_has(g, "Only server admins can change the time and weather")
                && !g.admin()
                && g.environment() == fog
        });
        // A word the server does not know leaves the weather as it was.
        step(true, "/weather hail", &|h, _| {
            console_has(h, "Usage: /weather") && h.environment() == fog
        });
        let snow = Environment {
            weather: Weather::Snow,
            ..night
        };
        step(true, "/weather snow", &|h, g| {
            h.environment() == snow && g.environment() == snow
        });
        step(false, "/sun 90", &|_, g| {
            console_has(g, "Only server admins") && g.environment() == snow
        });
        step(true, "/sun 361", &|h, _| {
            console_has(h, "Usage: /sun") && h.environment() == snow
        });
        let snow = Environment {
            sun: Some(270),
            ..snow
        };
        step(true, "/sun 270", &|h, g| {
            h.environment() == snow && g.environment() == snow
        });
        // A player who joins now is told at once.
        let mut late = Client::with_latency(&addr, 0).unwrap();
        let (mut late_map, mut late_player) = late.world();
        for _ in 0..160 {
            late.update(default(), &mut late_player, &mut late_map)
                .unwrap();
            if late.environment() == snow {
                return;
            }
            std::thread::sleep(Duration::from_secs_f32(DT));
        }
        panic!("the late joiner was not told: {:?}", late.environment());
    }

    #[cfg(feature = "client")]
    #[test]
    fn installed_maps_reach_a_connected_player_without_a_rescan() {
        use sha2::{Digest, Sha256};
        // Isolate the package environment and the active map registry from
        // all the other servers running concurrently in this test binary.
        const CHILD: &str = "FC_CATALOG_TEST_CHILD";
        const KEY: &str = "catalog-test";
        if std::env::var_os(CHILD).is_none() {
            let root = std::env::temp_dir().join(format!("fc-catalog-{}", std::process::id()));
            std::fs::create_dir(&root).unwrap();
            let status = std::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "installed_maps_reach_a_connected_player_without_a_rescan",
                    "--nocapture",
                ])
                .env(CHILD, "1")
                .env("FC_PACKAGES", &root)
                .env("FC_JOIN_KEY", KEY)
                .env_remove("FC_MAP_STATE_FILE")
                .status()
                .unwrap();
            std::fs::remove_dir_all(root).unwrap();
            assert!(status.success());
            return;
        }
        let root = std::path::PathBuf::from(std::env::var_os("FC_PACKAGES").unwrap())
            .join(format!("{:x}", Sha256::digest(KEY)));
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        std::thread::spawn(move || {
            serve(listener, Level::Range, &[], GameMode::Deathmatch).unwrap();
        });
        let mut client = Client::with_latency(&addr, 0).unwrap();
        let (mut map, mut player) = client.world();
        let wait = |client: &mut Client, map: &mut Range, player: &mut Player, slug: &str| {
            let start = Instant::now();
            loop {
                client.update(default(), player, map).unwrap();
                if let Some((list, current)) = client.maps()
                    && list.iter().any(|s| s == slug)
                {
                    assert_eq!(current, "range");
                    assert_eq!(list.iter().filter(|s| *s == slug).count(), 1);
                    assert_eq!(map.3, Level::Range);
                    println!("{slug} visible after {:?}", start.elapsed());
                    break;
                }
                assert!(start.elapsed() < Duration::from_secs(20), "missing {slug}");
                std::thread::sleep(Duration::from_millis(15));
            }
        };
        wait(&mut client, &mut map, &mut player, "range");
        let direct = root.join("courtyard/current/assets/maps");
        std::fs::create_dir_all(&direct).unwrap();
        let layout = direct.join("courtyard.map.json");
        std::fs::write(&layout, b"{").unwrap();
        let stage = root.join("plaza/revision/assets/maps");
        std::fs::create_dir_all(&stage).unwrap();
        let mut fixture = maps::fixture(Level::Castle);
        fixture.id = "plaza".into();
        std::fs::write(stage.join("plaza.map.json"), maps::to_bytes(&fixture)).unwrap();
        std::fs::rename(root.join("plaza/revision"), root.join("plaza/current")).unwrap();
        wait(&mut client, &mut map, &mut player, "plaza");
        assert!(!client.maps().unwrap().0.iter().any(|s| s == "courtyard"));
        fixture.id = "courtyard".into();
        std::fs::write(layout, maps::to_bytes(&fixture)).unwrap();
        wait(&mut client, &mut map, &mut player, "courtyard");
        assert!(client.admin());
        client.say("/map courtyard".into());
        let start = Instant::now();
        while client.level != Level::Castle {
            if client.error.is_some() {
                client.reconnect(false);
            } else if let Err(e) = client.update(default(), &mut player, &mut map) {
                client.error = Some(e.to_string());
            }
            assert!(
                start.elapsed() < Duration::from_secs(20),
                "map switch failed"
            );
            std::thread::sleep(Duration::from_millis(15));
        }
        let mut guest = Client::with_latency(&addr, 0).unwrap();
        let (mut map, mut player) = guest.world();
        assert_eq!(map.3, Level::Castle);
        while guest.maps().is_none() {
            guest.update(default(), &mut player, &mut map).unwrap();
            assert!(start.elapsed() < Duration::from_secs(30));
            std::thread::sleep(Duration::from_millis(15));
        }
        let (list, current) = guest.maps().unwrap();
        assert_eq!(current, "courtyard");
        assert_eq!(list.iter().filter(|s| *s == current).count(), 1);
        // A recording names the custom map, not the Castle slot it shares,
        // and keeps that map beside it for playback (#746).
        let dir = root.join("replays");
        let path = guest.record_to(&dir, "9.9.9").unwrap();
        for _ in 0..80 {
            guest.update(default(), &mut player, &mut map).unwrap();
            std::thread::sleep(Duration::from_secs_f32(DT));
        }
        guest.stop_recording().unwrap().unwrap();
        let replay = crate::replay::Replay::open(&path).unwrap();
        assert_eq!(replay.header.map, "Courtyard");
        let name = path.file_name().unwrap().to_str().unwrap();
        assert!(name.ends_with("_Courtyard.replay"), "{name}");
        let kept = std::fs::read(crate::replay::map_path(&path)).unwrap();
        let kept: maps::MapFile = serde_json::from_slice(&kept).unwrap();
        assert_eq!(kept.id, "courtyard");
        assert!(kept.validate(Level::Castle).is_ok());
    }

    #[cfg(feature = "client")]
    #[test]
    fn joining_clients_learn_every_server_map_and_can_ask_again() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        std::thread::spawn(move || {
            let _ = serve(listener, Level::Range, &[], GameMode::Deathmatch);
        });
        let mut client = Client::with_latency(&addr, 0).unwrap();
        let (mut map, mut player) = client.world();
        let mut tick = |client: &mut Client, until: &dyn Fn(&Client) -> bool| {
            for _ in 0..320 {
                client.update(default(), &mut player, &mut map).unwrap();
                if until(client) {
                    return true;
                }
                std::thread::sleep(Duration::from_secs_f32(DT));
            }
            false
        };
        assert!(tick(&mut client, &|c| c.maps().is_some()), "sent on join");
        let (slugs, current) = client.maps().unwrap();
        assert_eq!(current, "range");
        assert_eq!(slugs, maps::discover_maps().as_slice());
        // Uploaded packages (River, Wilderness) come from the same discovery.
        for slug in ["range", "embassy", "castle"] {
            assert!(
                slugs.iter().any(|s| s == slug),
                "{slug} missing from {slugs:?}"
            );
        }

        client.forget_maps();
        client.request_maps();
        assert!(
            tick(&mut client, &|c| c.maps().is_some()),
            "sent again on request"
        );
    }

    #[cfg(feature = "client")]
    #[test]
    fn a_client_prints_chat_kills_notices_and_match_changes_to_the_console() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        std::thread::spawn(move || {
            let _ = serve(listener, Level::Range, &[], GameMode::Team);
        });
        let mut host = Client::with_latency(&addr, 0).unwrap();
        let (mut map, mut player) = host.world();
        let mut guest = Client::with_latency(&addr, 0).unwrap();
        let (mut guest_map, mut guest_player) = guest.world();
        game_log::EMITTED.with(|lines| lines.borrow_mut().clear());
        for tick in 0..240 {
            match tick {
                40 => guest.say("/name Rambo".into()),
                120 => guest.say("hold the line".into()),
                200 => guest.say("/kill".into()),
                _ => {}
            }
            host.update(default(), &mut player, &mut map).unwrap();
            guest
                .update(default(), &mut guest_player, &mut guest_map)
                .unwrap();
            std::thread::sleep(Duration::from_secs_f32(DT));
        }
        let lines = game_log::EMITTED.with(|lines| lines.borrow().clone());
        // Both clients print in this thread, so every line comes twice.
        let count = |text: &str| lines.iter().filter(|l| l.contains(text)).count();
        assert_eq!(count("CHAT   Rambo: hold the line"), 2, "{lines:?}");
        assert_eq!(count("KILL   [SUICIDE] Rambo (BLUE)"), 2, "{lines:?}");
        assert!(count("SERVER ") >= 2, "{lines:?}");
        // The clock ticks every second, but only the phase is printed.
        let matches: Vec<_> = lines.iter().filter(|l| l.contains("MATCH  ")).collect();
        assert!(!matches.is_empty(), "{lines:?}");
        assert!(matches.len() <= 6, "{matches:?}");
        assert!(
            lines
                .iter()
                .all(|l| l.starts_with('[') && l.as_bytes()[10] == b']' && !l.contains('\n')),
            "{lines:?}"
        );
    }

    #[cfg(feature = "client")]
    #[test]
    fn players_rename_with_name_but_never_to_a_taken_name() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        std::thread::spawn(move || {
            let _ = serve(listener, Level::Range, &[], GameMode::Deathmatch);
        });
        let mut host = Client::with_latency(&addr, 0).unwrap();
        let (mut map, mut player) = host.world();
        let mut guest = Client::with_latency(&addr, 0).unwrap();
        let (mut guest_map, mut guest_player) = guest.world();
        // Chat allows one message a second, so commands are 80 ticks apart.
        for tick in 0..400 {
            match tick {
                40 => guest.say("/name JohnRambo".into()),
                120 => host.say("/name johnrambo".into()),
                200 => host.say("/name a".into()),
                280 => host.say("/nick Trautman".into()),
                _ => {}
            }
            host.update(default(), &mut player, &mut map).unwrap();
            guest
                .update(default(), &mut guest_player, &mut guest_map)
                .unwrap();
            std::thread::sleep(Duration::from_secs_f32(DT));
        }
        let name_of = |c: &Client, id: u64| {
            c.scores()
                .iter()
                .find(|r| r.id == id)
                .map(|r| r.name.clone())
        };
        assert_eq!(guest.display_name(), "JohnRambo");
        assert_eq!(name_of(&host, guest.id).as_deref(), Some("JohnRambo"));
        // The taken and invalid names changed nothing; the /nick alias still works.
        assert_eq!(host.display_name(), "Trautman");
        assert_eq!(name_of(&guest, host.id).as_deref(), Some("Trautman"));
        let mut seen: Vec<String> = host.console().iter().cloned().collect();
        seen.extend(host.chat_log().lines(true).map(|l| l.text.clone()));
        let has = |text: &str| seen.iter().any(|l| l.contains(text));
        assert!(has("is now known as JohnRambo"), "{seen:?}");
        assert!(has("The name johnrambo is taken."), "{seen:?}");
        assert!(has("Usage: /name"), "{seen:?}");
    }

    #[cfg(feature = "client")]
    #[test]
    fn a_joining_player_sees_spawn_protection_run_out() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        std::thread::spawn(move || {
            let _ = serve(listener, Level::Range, &[], GameMode::Deathmatch);
        });
        let mut client = Client::with_latency(&addr, 0).unwrap();
        let (mut map, mut player) = client.world();
        let mut shield = vec![];
        let limit = spawn_protection_ticks() as usize + 96;
        for _ in 0..limit {
            client.update(default(), &mut player, &mut map).unwrap();
            shield.push(player.health.shield);
            std::thread::sleep(Duration::from_secs_f32(DT));
        }
        // From the first snapshot on, protection only runs down.
        let first = shield.iter().position(|&s| s > 0).expect("never protected");
        assert!(shield[first] > spawn_protection_ticks() - 16, "{shield:?}");
        let held = &shield[first..];
        assert!(held.windows(2).all(|w| w[1] <= w[0]), "{shield:?}");
        assert_eq!(*shield.last().unwrap(), 0, "{shield:?}");
    }

    #[cfg(feature = "client")]
    #[test]
    fn the_server_groups_settled_sight_shots_tighter_than_hip_shots() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        std::thread::spawn(move || {
            let _ = serve(listener, Level::Range, &[], GameMode::Deathmatch);
        });
        let mut client = Client::with_latency(&addr, 0).unwrap();
        let (mut map, mut player) = client.world();
        let mut fired = vec![];
        // Eight single shots from the hip, then eight with the sights up,
        // three quarters of a second apart, same stance and aim point.
        for tick in 0..900u32 {
            let aim = tick >= 420;
            let fire = tick >= 40 && tick % 48 == 40 && tick != 424 && fired.len() < 16;
            let input = Input {
                fire,
                aim,
                calibration: true,
                yaw: 0.,
                pitch: 0.05,
                ..default()
            };
            let events = client.update(input, &mut player, &mut map).unwrap();
            fired.extend(
                events
                    .into_iter()
                    .filter(|e| e.shooter == client.id && !e.landed)
                    .map(|e| (e.shot.aim - e.shot.eye).normalize()),
            );
            if fired.len() == 16 {
                break;
            }
            std::thread::sleep(Duration::from_secs_f32(DT));
        }
        assert_eq!(fired.len(), 16);
        let group = |dirs: &[Vec3]| {
            let mut widest: f32 = 0.;
            for a in dirs {
                for b in dirs {
                    widest = widest.max(a.angle_between(*b));
                }
            }
            widest * 25. * 100.
        };
        let (hip, sights) = (group(&fired[..8]), group(&fired[8..]));
        println!("server 25 m groups: hip {hip:.1} cm, iron sights {sights:.1} cm");
        assert!(hip > 30., "{hip}");
        assert!(sights < 1., "{sights}");
    }

    #[cfg(feature = "client")]
    #[test]
    fn a_frag_thrown_at_the_ground_explodes_after_its_fuse_and_hurts_the_thrower() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        std::thread::spawn(move || {
            let _ = serve(listener, Level::Range, &[], GameMode::Deathmatch);
        });
        let mut client = Client::with_latency(&addr, 0).unwrap();
        let (mut map, mut player) = client.world();
        let (mut flying, mut blasts) = (0, vec![]);
        let mut cues = vec![];
        for tick in 0..320 {
            let cmd = Input {
                throw: tick == 32,
                yaw: player.yaw,
                pitch: -1.4,
                ..default()
            };
            client.update(cmd, &mut player, &mut map).unwrap();
            cues.extend_from_slice(client.grenade_cues());
            flying += usize::from(!client.grenades.is_empty());
            assert_eq!(client.smoking.len(), client.grenades.len());
            assert!(!client.smoking.contains(&true), "a frag is no canister");
            blasts.extend(client.blasts.iter().copied());
            std::thread::sleep(Duration::from_secs_f32(DT));
        }
        assert_eq!(
            cues.iter()
                .filter(|e| matches!(e, GrenadeCue::Throw(_)))
                .count(),
            1
        );
        assert!(cues.iter().any(|e| matches!(e, GrenadeCue::Bounce(_))));
        assert_eq!(blasts.len(), 1, "one explosion, seen once");
        assert!(
            blasts[0].distance(player.feet) < 6.,
            "{} {}",
            blasts[0],
            player.feet
        );
        // Client updates run a little slower than server ticks here.
        assert!(
            (100..200).contains(&flying),
            "grenade visible for {flying} updates"
        );
        assert_eq!(player.frags, FRAG_COUNT - 1);
        assert!(player.health.hp < 100, "the thrower is inside the blast");
    }

    #[cfg(feature = "client")]
    #[test]
    fn the_server_switches_to_a_held_frag_and_the_trigger_throws_it() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        std::thread::spawn(move || {
            let _ = serve(listener, Level::Range, &[], GameMode::Deathmatch);
        });
        let mut client = Client::with_latency(&addr, 0).unwrap();
        let (mut map, mut player) = client.world();
        let mut blasts = vec![];
        let mut slots = vec![];
        for tick in 0..480 {
            let cmd = Input {
                switch: match tick {
                    16 => Some(WeaponSlot::Frag),
                    // A rifleman carries no launcher; the server refuses.
                    90 => Some(WeaponSlot::Launcher),
                    _ => None,
                },
                // The first pull lands inside the equip delay and does nothing.
                fire: matches!(tick, 18 | 64 | 160),
                yaw: player.yaw,
                pitch: -0.1,
                ..default()
            };
            client.update(cmd, &mut player, &mut map).unwrap();
            blasts.extend(client.blasts.iter().copied());
            if slots.last() != Some(&player.slot) {
                slots.push(player.slot);
            }
            std::thread::sleep(Duration::from_secs_f32(DT));
        }
        assert_eq!(blasts.len(), 2, "both frags explode: {blasts:?}");
        assert_eq!(player.frags, 0);
        assert_eq!(
            slots,
            [WeaponSlot::Rifle, WeaponSlot::Frag, WeaponSlot::Rifle],
            "the rifle comes back after the last frag"
        );
        assert_eq!(
            player.ammo,
            player.rifle.specs().capacity,
            "the trigger never fired the rifle while a frag was in hand"
        );
    }

    #[cfg(feature = "client")]
    #[test]
    fn the_rocket_kit_launches_over_the_network_and_waits_out_a_sprint() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        std::thread::spawn(move || {
            let _ = serve(listener, Level::Range, &[], GameMode::Deathmatch);
        });
        let mut client = Client::with_latency(&addr, 0).unwrap();
        let (mut map, mut player) = client.world();
        let (mut cues, mut slots, mut blasts) = (vec![], vec![], vec![]);
        let mut done = None;
        for tick in 0..900 {
            if tick == 8 {
                client.say("/role grenadier rocket".into());
            }
            let cmd = Input {
                switch: (tick == 64).then_some(WeaponSlot::Rocket),
                // The first is mid sprint and must not launch.
                fire: matches!(tick, 165 | 200),
                reload: tick == 240,
                // One sprint with the round in the tube, a second of it
                // while loading, and then a walk that costs nothing.
                jog: tick < 400,
                movement: match tick {
                    155..170 | 336..400 => vec2(0., -1.),
                    420..460 => vec2(0., 1.),
                    _ => Vec2::ZERO,
                },
                // Between the range boards, or the round is a dud at 10 m.
                yaw: 0.25,
                pitch: -0.02,
                ..default()
            };
            client.update(cmd, &mut player, &mut map).unwrap();
            if slots.last() != Some(&player.slot) {
                slots.push(player.slot);
            }
            cues.extend_from_slice(client.grenade_cues());
            blasts.extend(client.blasts.iter().copied());
            if tick > 240 && player.rocket_loaded && done.is_none() {
                done = Some(tick);
            }
            std::thread::sleep(Duration::from_secs_f32(DT));
        }
        assert_eq!(slots, [WeaponSlot::Rifle, WeaponSlot::Rocket]);
        let launches = cues
            .iter()
            .filter(|c| matches!(c, GrenadeCue::Rocket { owner, .. } if *owner == client.id));
        assert_eq!(launches.count(), 1);
        assert!(
            cues.iter()
                .any(|c| matches!(c, GrenadeCue::RocketHit { armed: true, .. }))
        );
        assert_eq!(blasts.len(), 1);
        assert!(blasts[0].distance(player.feet) > rocket::ARM_DISTANCE);
        assert_eq!((player.rocket_loaded, player.rockets), (true, 1));
        // Four seconds, the sprint and the part of a stage it cost.
        let took = done.unwrap() - 240;
        assert!((256 + 64..256 + 64 + 70).contains(&took), "took {took}");
    }

    #[cfg(feature = "client")]
    #[test]
    fn a_grenadier_selects_the_held_launcher_and_the_trigger_fires_it() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        std::thread::spawn(move || {
            let _ = serve(listener, Level::Range, &[], GameMode::Deathmatch);
        });
        let mut client = Client::with_latency(&addr, 0).unwrap();
        let (mut map, mut player) = client.world();
        let mut slots = vec![];
        let mut rounds = vec![];
        let mut blasts = vec![];
        for tick in 0..480 {
            if tick == 8 {
                client.say("/role grenadier".into());
            }
            let cmd = Input {
                switch: (tick == 64).then_some(WeaponSlot::Launcher),
                fire: matches!(tick, 140 | 141),
                yaw: player.yaw,
                pitch: -0.1,
                ..default()
            };
            client.update(cmd, &mut player, &mut map).unwrap();
            if slots.last() != Some(&player.slot) {
                slots.push(player.slot);
            }
            if rounds.last() != Some(&player.grenades) {
                rounds.push(player.grenades);
            }
            blasts.extend(client.blasts.iter().copied());
            std::thread::sleep(Duration::from_secs_f32(DT));
        }
        // The round goes off where it lands, for everyone to see (#490).
        assert_eq!(blasts.len(), 1, "one 40mm detonation: {blasts:?}");
        let downrange = blasts[0] - player.feet;
        assert!(
            downrange.length() > crate::sim::GRENADE_ARM_DIST,
            "it lands downrange, armed: {}",
            blasts[0]
        );
        assert_eq!(
            client
                .scores()
                .iter()
                .find(|row| row.id == client.id)
                .map(|row| row.weapon.as_str()),
            Some(crate::sim::GRENADIER_RIFLE_LABEL),
            "the launcher transition retains the Grenadier kit on the score board",
        );
        assert_eq!(player.role, UnitRole::Grenadier);
        assert_eq!(
            slots,
            [WeaponSlot::Rifle, WeaponSlot::Launcher],
            "{slots:?}"
        );
        let full = UnitRole::Grenadier.specs().grenades;
        assert_eq!(
            rounds.last(),
            Some(&(full - 1)),
            "one round fired: {rounds:?}"
        );
        assert_eq!(
            player.ammo,
            player.rifle.specs().capacity,
            "the rifle never fired"
        );
    }

    #[cfg(feature = "client")]
    #[test]
    fn a_sniper_online_holds_the_scoped_rifle_and_aims_through_its_scope() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        std::thread::spawn(move || {
            let _ = serve(listener, Level::Range, &[], GameMode::Deathmatch);
        });
        let mut client = Client::with_latency(&addr, 0).unwrap();
        let (mut map, mut player) = client.world();
        let mut scoped = false;
        for tick in 0..320 {
            if tick == 8 {
                client.say("/role sniper".into());
            }
            let cmd = Input {
                aim: tick >= 160,
                yaw: player.yaw,
                pitch: player.pitch,
                ..default()
            };
            client.update(cmd, &mut player, &mut map).unwrap();
            scoped |= player.scoped();
            std::thread::sleep(Duration::from_secs_f32(DT));
        }
        // Before #210 the client rebuilt a default service rifle from every
        // snapshot, so the scope picture never showed online (#199).
        assert_eq!(player.role, UnitRole::Sniper);
        assert_eq!(player.rifle, UnitRole::Sniper.specs().default_rifle);
        assert!(player.rifle.specs().scoped);
        assert!(
            scoped,
            "aiming a sniper rifle online looks through the scope"
        );
    }

    /// Input that walks `p` towards `to` on the ground, or stands still there.
    #[cfg(feature = "client")]
    fn walk_towards(p: &Player, to: Vec2) -> Input {
        let d = to - p.feet.xz();
        if d.length() < 0.2 {
            return Input {
                yaw: p.yaw,
                ..default()
            };
        }
        Input {
            yaw: (-d.x).atan2(-d.y),
            movement: Vec2::NEG_Y,
            ..default()
        }
    }

    /// Input that walks `p` to `to` along a route planned on the nav grid,
    /// planning it again when the goal moves, and walking straight for the
    /// last metre.
    #[cfg(feature = "client")]
    fn route_towards(
        nav: &mut crate::nav::Nav,
        map: &Range,
        p: &Player,
        route: &mut Option<(Vec2, crate::nav::Route)>,
        to: Vec2,
    ) -> Input {
        if p.feet.xz().distance(to) < 1. {
            return walk_towards(p, to);
        }
        if route.as_ref().is_none_or(|(goal, _)| *goal != to) {
            let goal = vec3(to.x, p.feet.y, to.y);
            *route = nav.route(map, p.feet, goal).ok().map(|r| (to, r));
        }
        match route.as_mut().and_then(|(_, r)| r.steer(nav, map, p.feet)) {
            Some(steer) => walk_towards(p, steer.point.xz()),
            None => walk_towards(p, to),
        }
    }

    /// Input that looks at `at` from where `p` stands, using the door there.
    #[cfg(feature = "client")]
    fn use_door_at(p: &Player, at: Vec3) -> Input {
        let d = at - p.eye();
        Input {
            yaw: (-d.x).atan2(-d.z),
            pitch: d.y.atan2(d.xz().length()),
            interact: true,
            ..default()
        }
    }

    #[cfg(feature = "client")]
    #[test]
    fn a_door_one_player_shuts_waits_for_another_in_its_way_and_reaches_a_late_joiner() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        std::thread::spawn(move || {
            let _ = serve(listener, Level::Range, &[], GameMode::Deathmatch);
        });
        let mut a = Client::with_latency(&addr, 0).unwrap();
        let mut b = Client::with_latency(&addr, 0).unwrap();
        let (mut a_map, mut a_p) = a.world();
        let (mut b_map, mut b_p) = b.world();
        assert_eq!(a_map.doors().len(), 1, "the Range hut has a door");
        assert_eq!(a_map.doors()[0].open, 1., "it starts open");
        // A goes to stand outside the hut's doorway. B goes in, to stand
        // where the leaf sweeps as it shuts.
        let outside = vec2(10.9, -14.1);
        let inside = vec2(11.1, -15.7);
        let leaf = vec3(10.22, 1.2, -15.6);
        let mut nav = crate::nav::Nav::default();
        let (mut a_route, mut b_route) = (None, None);
        let (mut asked, mut stopped_at, mut b_feet) = (None, None, Vec3::ZERO);
        for tick in 0..64 * 30 {
            // Wait for the first snapshots to place both at their spawns.
            let settled = tick > 32;
            let a_cmd = match asked {
                None if !settled => Input::default(),
                None if a_p.feet.xz().distance(outside) < 0.25
                    && b_p.feet.xz().distance(inside) < 0.25 =>
                {
                    asked = Some(tick);
                    use_door_at(&a_p, leaf)
                }
                None => route_towards(&mut nav, &a_map, &a_p, &mut a_route, outside),
                Some(_) => Input {
                    yaw: a_p.yaw,
                    pitch: a_p.pitch,
                    ..default()
                },
            };
            a.update(a_cmd, &mut a_p, &mut a_map).unwrap();
            let b_cmd = if !settled {
                Input::default()
            } else if stopped_at.is_some() {
                // Once the leaf has stopped against B, B steps along the
                // wall, out of its sweep.
                walk_towards(&b_p, vec2(12.9, -15.6))
            } else {
                route_towards(&mut nav, &b_map, &b_p, &mut b_route, inside)
            };
            b.update(b_cmd, &mut b_p, &mut b_map).unwrap();
            if let Some(at) = asked
                && stopped_at.is_none()
                && tick > at + 64
            {
                stopped_at = Some(b_map.doors()[0].open);
                b_feet = b_p.feet;
            }
            if stopped_at.is_some() && b_map.doors()[0].open == 0. {
                break;
            }
            std::thread::sleep(Duration::from_secs_f32(DT));
        }
        assert!(
            asked.is_some(),
            "A at {} and B at {} never got into place",
            a_p.feet,
            b_p.feet
        );
        let stopped = stopped_at.unwrap();
        assert!(
            stopped > 0.1 && stopped < 1.,
            "the leaf did not wait for B: {stopped}"
        );
        assert!(
            b_feet.xz().distance(inside) < 0.3,
            "the leaf pushed B to {b_feet}"
        );
        assert_eq!(
            b_map.doors()[0].open,
            0.,
            "B sees it shut once out of the way; B at {}, asked {asked:?}",
            b_p.feet
        );
        assert!(!b_map.fits(vec3(11., 0., -15.3), STAND_HEIGHT));
        // Someone who joins now finds it shut.
        let mut late = Client::with_latency(&addr, 0).unwrap();
        let (mut late_map, mut late_p) = late.world();
        assert_eq!(late_map.doors()[0].open, 1., "a fresh map has it open");
        for _ in 0..32 {
            late.update(Input::default(), &mut late_p, &mut late_map)
                .unwrap();
            std::thread::sleep(Duration::from_secs_f32(DT));
        }
        assert_eq!(late_map.doors()[0].open, 0.);
    }

    #[cfg(feature = "client")]
    #[test]
    fn glass_one_player_shoots_out_breaks_for_everyone_and_a_late_joiner() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        std::thread::spawn(move || {
            let _ = serve(listener, Level::Embassy, &[], GameMode::Deathmatch);
        });
        let mut a = Client::with_latency(&addr, 0).unwrap();
        let mut b = Client::with_latency(&addr, 0).unwrap();
        let (mut a_map, mut a_p) = a.world();
        let (mut b_map, mut b_p) = b.world();
        assert!(!a_map.panes().is_empty(), "Embassy has glass");
        let mut target = None;
        let mut fired = 0;
        for tick in 0..64 * 20 {
            // Wait for the first snapshots to place A at a spawn, then pick
            // a pane A can see straight through to.
            if tick == 48 {
                let eye = a_p.eye();
                target = a_map.panes().iter().position(|pane| {
                    let to = pane.pose.translation - eye;
                    let hit = a_map.ray(eye, to.normalize(), to.length() + 0.5);
                    hit.is_some_and(|h| h.surface == pane.solid) && to.length() < 60.
                });
                assert!(target.is_some(), "no pane in view from {eye}");
            }
            let a_cmd = match target {
                Some(i) if !b_map.panes()[i].state.broken() => {
                    let d = a_map.panes()[i].pose.translation - a_p.eye();
                    // One careful shot every half second.
                    let fire = tick % 32 == 0;
                    fired += usize::from(fire);
                    Input {
                        yaw: (-d.x).atan2(-d.z),
                        pitch: d.y.atan2(d.xz().length()),
                        fire,
                        ..default()
                    }
                }
                _ => Input {
                    yaw: a_p.yaw,
                    pitch: a_p.pitch,
                    ..default()
                },
            };
            a.update(a_cmd, &mut a_p, &mut a_map).unwrap();
            b.update(Input::default(), &mut b_p, &mut b_map).unwrap();
            if target.is_some_and(|i| b_map.panes()[i].state.broken()) {
                break;
            }
            std::thread::sleep(Duration::from_secs_f32(DT));
        }
        let i = target.unwrap();
        assert!(
            b_map.panes()[i].state.broken(),
            "{fired} shots from {} left the pane whole",
            a_p.eye()
        );
        // The opening is clear on B's map too.
        let solid = b_map.panes()[i].solid;
        assert!(b_map.0[solid].pose.translation.y < -1000.);
        // Someone who joins now finds it broken, and the rest whole.
        let mut late = Client::with_latency(&addr, 0).unwrap();
        let (mut late_map, mut late_p) = late.world();
        assert!(!late_map.panes()[i].state.broken(), "a fresh map is whole");
        for _ in 0..32 {
            late.update(Input::default(), &mut late_p, &mut late_map)
                .unwrap();
            std::thread::sleep(Duration::from_secs_f32(DT));
        }
        let states: Vec<_> = late_map.panes().iter().map(|p| p.state).collect();
        let want: Vec<_> = b_map.panes().iter().map(|p| p.state).collect();
        assert_eq!(states, want);
    }

    #[cfg(feature = "client")]
    #[test]
    fn a_client_records_what_it_sees_and_the_file_plays_back() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        std::thread::spawn(move || {
            let _ = serve(listener, Level::Range, &[], GameMode::Deathmatch);
        });
        let mut client = Client::with_latency(&addr, 0).unwrap();
        let mut other = Client::with_latency(&addr, 0).unwrap();
        let (mut map, mut player) = client.world();
        let (mut other_map, mut other_p) = other.world();
        let dir = std::env::temp_dir().join(format!("fc-record-{}", getrandom::u64().unwrap()));
        let mut path = None;
        let mut walked = vec![];
        for tick in 0..300 {
            if tick == 20 {
                path = Some(client.record_to(&dir, "9.9.9").unwrap());
            }
            if tick == 40 {
                other.say("/finish field".into());
            }
            if tick == 150 {
                client.say("/kill".into());
            }
            let cmd = Input {
                yaw: player.yaw,
                movement: Vec2::NEG_Y,
                respawn: tick > 200,
                ..default()
            };
            client.update(cmd, &mut player, &mut map).unwrap();
            if client.recording().is_some() {
                walked.push((client.tick, player.feet));
            }
            let idle = Input {
                yaw: other_p.yaw,
                ..default()
            };
            other.update(idle, &mut other_p, &mut other_map).unwrap();
            std::thread::sleep(Duration::from_secs_f32(DT));
        }
        let path = path.unwrap();
        assert_eq!(client.recording(), Some(path.as_path()));
        assert_eq!(client.stop_recording().unwrap().unwrap(), path);
        assert!(client.recording().is_none());
        let name = path.file_name().unwrap().to_str().unwrap();
        assert!(name.ends_with("_9.9.9_Deathmatch_Range.replay"), "{name}");

        let mut playback =
            crate::replay::Playback::new(crate::replay::Replay::open(&path).unwrap());
        assert_eq!(playback.header().me, client.id);
        let recorded = (playback.duration() / DT).round() as u64;
        let (first, last) = (walked[0].0, walked[walked.len() - 1].0);
        assert_eq!(recorded, last - first);
        // Where the client stood on a tick is where the replay shows it,
        // and the other soldier is there too.
        let (tick, feet) = walked[walked.len() / 2];
        playback.seek((tick - first) as f32 * DT);
        let frame = playback.frame().unwrap();
        let me = frame.poses.iter().find(|p| p.id == client.id).unwrap();
        assert!(me.feet.distance(feet) < 0.01, "{} vs {feet}", me.feet);
        assert!(frame.poses.iter().any(|p| p.id == other.id));
        let board = playback.scores().unwrap();
        assert!(
            board
                .iter()
                .any(|s| s.id == client.id && s.finish == RifleFinish::Factory)
        );
        assert!(
            board
                .iter()
                .any(|s| s.id == other.id && s.finish == RifleFinish::Field)
        );
        let markers = playback.markers().unwrap();
        assert!(
            markers
                .iter()
                .any(|m| m.kind == crate::replay::MarkerKind::Death),
            "the /kill is marked"
        );
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[cfg(feature = "client")]
    #[test]
    fn a_demo_plays_back_exactly_what_the_player_had_on_every_tick() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        std::thread::spawn(move || {
            let _ = serve(listener, Level::Range, &[], GameMode::Deathmatch);
        });
        let mut client = Client::with_latency(&addr, 40).unwrap();
        let mut other = Client::with_latency(&addr, 0).unwrap();
        let (mut map, mut player) = client.world();
        let (mut other_map, mut other_p) = other.world();
        let dir = std::env::temp_dir().join(format!("fc-demo-{}", getrandom::u64().unwrap()));

        /// All that a tick leaves for the game to draw and sound.
        #[derive(PartialEq, Debug)]
        struct Seen {
            player: Vec<u8>,
            steps: f32,
            others: Vec<u8>,
            events: Vec<u8>,
            fired: Option<u64>,
            shift: Vec3,
            kills: usize,
            scores: Vec<u8>,
            game: Vec<u8>,
        }
        fn seen(c: &Client, p: &Player, events: &[Event]) -> Seen {
            Seen {
                player: postcard::to_stdvec(p).unwrap(),
                steps: p.steps,
                others: postcard::to_stdvec(&c.others).unwrap(),
                events: postcard::to_stdvec(events).unwrap(),
                fired: c.predicted_shot.map(|(seq, _)| seq),
                shift: c.shift,
                kills: c.kills().len(),
                scores: postcard::to_stdvec(c.scores()).unwrap(),
                game: postcard::to_stdvec(&c.game()).unwrap(),
            }
        }
        let seat = |tick: usize| demo::Seat {
            active: true,
            goggles: (300..420).contains(&tick),
            ..default()
        };
        let mut live = vec![];
        let mut looks = vec![];
        for tick in 0..900_usize {
            if tick == 40 {
                client.start_demo(&dir, "9.9.9").unwrap();
            }
            if tick == 100 {
                other.say("hello".into());
            }
            if tick == 500 {
                client.say("/kill".into());
            }
            let cmd = Input {
                yaw: player.yaw + 0.02,
                pitch: (tick as f32 * 0.05).sin() * 0.3,
                movement: vec2((tick as f32 * 0.03).sin(), -1.),
                jump: tick % 90 == 0,
                fire: tick % 60 < 12,
                respawn: tick > 740,
                ..default()
            };
            client.sit(seat(tick));
            let events = client.update(cmd, &mut player, &mut map).unwrap();
            if client.recording_demo() {
                live.push(seen(&client, &player, &events));
                // Three drawn frames a tick, turning on between ticks.
                for part in 0..3 {
                    let aim = vec2(tick as f32 * 0.02 + part as f32 * 0.005, 0.1);
                    client.note_look(part as f32 / 3., aim);
                    looks.push(aim);
                }
            }
            let idle = Input {
                yaw: other_p.yaw + 0.01,
                movement: Vec2::NEG_Y,
                ..default()
            };
            other.update(idle, &mut other_p, &mut other_map).unwrap();
            std::thread::sleep(Duration::from_secs_f32(DT * 0.6));
        }
        let path = client.stop_demo().unwrap().unwrap();
        assert!(
            path.to_str()
                .unwrap()
                .ends_with("_9.9.9_Deathmatch_Range.demo")
        );
        assert!(live.iter().any(|s| s.fired.is_some()), "shots were fired");
        assert!(live.iter().any(|s| s.kills > 0), "the player went down");

        let summary = demo::summary(&path).unwrap();
        assert!((summary.duration - live.len() as f32 * DT).abs() < 0.001);
        assert_eq!(summary.scores.len(), 2);

        let open = || Client::play_demo(demo::Demo::open(&path).unwrap()).unwrap();
        let (mut played, mut map, mut p, _) = open();
        assert_eq!(played.demo_ticks(), Some((0, live.len() as u64)));
        for (i, want) in live.iter().enumerate() {
            let now = played.demo_seat();
            if i + 40 == 300 || i + 40 == 420 {
                assert_eq!(now, Some(seat(i + 40)), "the goggles change on their tick");
            }
            let events = played.update(default(), &mut p, &mut map).unwrap();
            assert_eq!(&seen(&played, &p, &events), want, "tick {i}");
            for part in 0..3 {
                let aim = played.demo_look(part as f32 / 3.).unwrap();
                let want = looks[i * 3 + part];
                assert!(aim.distance(want) < 1e-3, "tick {i}.{part}: {aim} {want}");
            }
        }
        assert!(played.messages(true).any(|l| l.text == "hello"));
        // Past the end nothing more happens, and no shot repeats.
        assert!(
            played
                .update(default(), &mut p, &mut map)
                .unwrap()
                .is_empty()
        );
        assert!(played.predicted_shot.is_none() && played.demo_error().is_none());

        // Skipping back and forth lands on the same state.
        for target in [700_usize, 333, 1, 321, 640] {
            played.seek_demo(target as u64, &mut p, &mut map).unwrap();
            assert_eq!(played.demo_ticks().unwrap().0, target as u64);
            for (i, want) in live.iter().enumerate().skip(target).take(20) {
                let events = played.update(default(), &mut p, &mut map).unwrap();
                let got = seen(&played, &p, &events);
                assert_eq!(got.player, want.player, "tick {i} after skipping");
                assert_eq!(
                    (got.others, got.events),
                    (want.others.clone(), want.events.clone())
                );
            }
        }

        // A file cut off by a crash plays up to its last whole chunk.
        let bytes = std::fs::read(&path).unwrap();
        let cut = dir.join("cut.demo");
        std::fs::write(&cut, &bytes[..bytes.len() - 20]).unwrap();
        assert_eq!(demo::Demo::open(&cut).unwrap().len(), 640);
        std::fs::write(&cut, b"FCRP and more").unwrap();
        assert!(demo::Demo::open(&cut).is_err());
        println!("{} ticks in {} bytes", live.len(), bytes.len());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_finish_change_leaves_every_gameplay_field_alone_even_mid_reload() {
        let (_socket, mut peer) = connected_peer();
        peer.player.ammo = 2;
        peer.player.reload = 0.63;
        peer.player.ads = 0.33;
        peer.player.frags = 0;
        peer.player.cooldown = 0.07;
        let before = postcard::to_stdvec(&peer.player).unwrap();
        peer.kit_order("/finish service").unwrap();
        assert_eq!(peer.finish, RifleFinish::Service);
        peer.kit_order("/role rifleman m16a4 field").unwrap();
        assert_eq!(peer.finish, RifleFinish::Field);
        for invalid in [
            "/finish",
            "/finish silver",
            "/finish service extra",
            "/role medic m4a1 unknown",
            "/role sniper m24 factory extra",
            "/role medic m82a1 factory",
        ] {
            assert!(peer.kit_order(invalid).is_err(), "{invalid}");
            assert_eq!(peer.finish, RifleFinish::Field);
        }
        assert_eq!(postcard::to_stdvec(&peer.player).unwrap(), before);
        peer.kit_order("/role medic").unwrap();
        assert_eq!(peer.finish, RifleFinish::Field);
    }

    #[cfg(feature = "client")]
    #[test]
    fn a_kit_menu_order_reaches_every_client_survives_respawn_and_bad_kits_are_refused() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        std::thread::spawn(move || {
            let _ = serve(listener, Level::Range, &[], GameMode::Deathmatch);
        });
        let mut client = Client::with_latency(&addr, 0).unwrap();
        let mut watcher = Client::with_latency(&addr, 0).unwrap();
        let (mut map, mut player) = client.world();
        let (mut other_map, mut other) = watcher.world();
        // The order the kit menu sends for the M82A1.
        let heavy = "/role sniper m82a1 field".to_string();
        let (mut seen, mut kits, mut respawned) = (None, vec![], false);
        // Chat allows one message a second.
        for tick in 0..520 {
            match tick {
                16 => client.say(heavy.clone()),
                96 => client.say("/finish service".into()),
                176 => client.say("/role medic m82a1".into()),
                256 => client.say("/kill".into()),
                336 => client.say("/role sniper m16".into()),
                _ => {}
            }
            let cmd = Input {
                respawn: tick > 300,
                yaw: player.yaw,
                fire: tick == 52,
                reload: tick == 68,
                ..default()
            };
            let alive = player.health.hp > 0;
            client.update(cmd, &mut player, &mut map).unwrap();
            respawned |= tick > 300 && !alive && player.health.hp > 0;
            let idle = Input {
                yaw: other.yaw,
                ..default()
            };
            watcher.update(idle, &mut other, &mut other_map).unwrap();
            if tick == 90 {
                seen = watcher
                    .scores()
                    .iter()
                    .find(|s| s.id == client.id)
                    .map(|s| (s.weapon.clone(), s.finish));
            }
            if tick == 132 {
                assert_eq!(player.ammo, player.rifle.specs().capacity - 1);
                assert!(player.reload > 0., "the finish did not cancel the reload");
                assert!(
                    watcher
                        .scores()
                        .iter()
                        .any(|s| s.id == client.id && s.finish == RifleFinish::Service)
                );
            }
            if tick % 80 == 79 {
                kits.push((player.role, player.rifle));
            }
            std::thread::sleep(Duration::from_secs_f32(DT));
        }
        let sniper = (UnitRole::Sniper, RifleVariant::SniperHeavy);
        assert_eq!(
            seen,
            Some(("M82A1".into(), RifleFinish::Field)),
            "the other client sees it"
        );
        for link in [&client, &watcher] {
            assert!(
                link.scores()
                    .iter()
                    .any(|s| s.id == client.id && s.finish == RifleFinish::Service)
            );
            assert!(
                link.scores()
                    .iter()
                    .any(|s| s.id == watcher.id && s.finish == RifleFinish::Factory)
            );
        }
        assert_eq!(kits, [sniper; 6], "refused kits change nothing");
        assert!(respawned, "came back from /kill");
        assert_eq!(
            (player.role, player.rifle),
            sniper,
            "the kit outlives a death"
        );
        let notices: Vec<_> = client
            .chat_log()
            .lines(true)
            .map(|l| l.text.clone())
            .collect();
        for expected in [
            "switched to SNIPER (M82A1), in hand now.",
            "A medic carries the M4A1, not the M82A1.",
            "No rifle called m16.",
        ] {
            assert!(
                notices.iter().any(|n| n.ends_with(expected)),
                "{expected:?} in {notices:?}"
            );
        }
    }

    #[cfg(feature = "client")]
    #[test]
    fn every_listener_hears_the_rifle_the_shooter_holds_after_switching_and_respawning() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        std::thread::spawn(move || {
            let _ = serve(listener, Level::Range, &[], GameMode::Deathmatch);
        });
        let mut shooter = Client::with_latency(&addr, 0).unwrap();
        let (mut map_a, mut a) = shooter.world();
        let mut listener = Client::with_latency(&addr, 0).unwrap();
        let (mut map_b, mut b) = listener.world();
        let mut heard_by_shooter = vec![];
        let mut heard_by_listener = vec![];
        let mut bolt_seen = false;
        let mut respawned = None;
        // Chat allows one message a second.
        for tick in 0..700 {
            match tick {
                8 => shooter.say("/role sniper".into()),
                120 => shooter.say("/kill".into()),
                _ => {}
            }
            let back = respawned.map(|at| tick - at);
            if back == Some(80) {
                shooter.say("/role sniper m82a1".into());
            }
            if back == Some(160) {
                shooter.say("/role rifleman".into());
            }
            let alive = a.health.hp > 0;
            let input = Input {
                fire: tick == 64 || back == Some(40) || back == Some(120) || back == Some(200),
                respawn: tick > 140,
                yaw: a.yaw,
                pitch: 0.2,
                ..default()
            };
            let fired = |events: Vec<Event>| {
                events
                    .into_iter()
                    .filter(|e| !e.landed)
                    .map(|e| e.rifle)
                    .collect::<Vec<_>>()
            };
            let id = shooter.id;
            heard_by_shooter.extend(fired(shooter.update(input, &mut a, &mut map_a).unwrap()));
            let events = listener.update(default(), &mut b, &mut map_b).unwrap();
            bolt_seen |= listener.others.iter().any(|o| {
                o.id == id && matches!(o.action, HandAction::Bolt(t) if (0.2..0.6).contains(&t))
            });
            heard_by_listener.extend(fired(
                events.into_iter().filter(|e| e.shooter == id).collect(),
            ));
            if tick > 140 && !alive && a.health.hp > 0 {
                respawned = Some(tick);
            }
            std::thread::sleep(Duration::from_secs_f32(DT));
        }
        assert!(
            respawned.is_some(),
            "the sniper came back for the second shot"
        );
        assert!(bolt_seen, "the listener sees the M24 worked between shots");
        let expected = [
            RifleVariant::SniperBolt,
            RifleVariant::SniperBolt,
            RifleVariant::SniperHeavy,
            RifleVariant::Service,
        ];
        assert_eq!(heard_by_shooter, expected);
        assert_eq!(
            heard_by_listener, expected,
            "the other player hears the M24, still after respawning, then the M82A1 and the service rifle"
        );
    }

    #[cfg(feature = "client")]
    #[test]
    fn a_held_smoke_grenade_pours_a_cloud_every_client_sees_without_a_blast() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        std::thread::spawn(move || {
            let _ = serve(listener, Level::Range, &[], GameMode::Deathmatch);
        });
        let mut client = Client::with_latency(&addr, 0).unwrap();
        let mut watcher = Client::with_latency(&addr, 0).unwrap();
        let (mut map, mut player) = client.world();
        let (mut other_map, mut other) = watcher.world();
        let (mut blasts, mut slots, mut clouds) = (0, vec![], vec![]);
        let mut ignitions = Vec::new();
        let (mut held, mut released) = (false, false);
        let mut canisters = 0;
        for tick in 0..400 {
            let cmd = Input {
                switch: (tick == 16).then_some(WeaponSlot::Smoke),
                fire: tick == 64,
                yaw: player.yaw,
                pitch: -0.3,
                ..default()
            };
            client.update(cmd, &mut player, &mut map).unwrap();
            let idle = Input {
                yaw: other.yaw,
                ..default()
            };
            watcher.update(idle, &mut other, &mut other_map).unwrap();
            if let Some(o) = watcher.others.iter().find(|o| o.id == client.id) {
                held |= matches!(o.action, HandAction::Smoke(_));
                released |= held && matches!(o.action, HandAction::Throw(_));
            }
            ignitions.extend(watcher.grenade_cues().iter().filter_map(|cue| match cue {
                GrenadeCue::Ignite(pos) => Some(*pos),
                _ => None,
            }));
            blasts += client.blasts.len();
            assert_eq!(watcher.smoking.len(), watcher.grenades.len());
            canisters += watcher.smoking.iter().filter(|s| **s).count();
            if slots.last() != Some(&player.slot) {
                slots.push(player.slot);
            }
            if let Some(cloud) = watcher.smokes.first() {
                clouds.push(cloud.clone());
            }
            std::thread::sleep(Duration::from_secs_f32(DT));
        }
        assert_eq!(
            slots,
            [WeaponSlot::Rifle, WeaponSlot::Smoke, WeaponSlot::Rifle]
        );
        assert_eq!((player.smokes, player.frags), (0, FRAG_COUNT));
        assert_eq!(
            ignitions,
            [clouds[0].pos],
            "observer hears a single ignition at the cloud"
        );
        assert_eq!(blasts, 0, "smoke does not explode");
        assert!(
            released,
            "the observer sees the hand release the last smoke"
        );
        assert!(canisters > 0, "the other client sees a canister fly (#777)");
        assert_eq!(player.health.hp, 100, "smoke does not hurt");
        assert!(clouds.len() > 150, "the cloud hangs on: {}", clouds.len());
        let last = clouds.last().unwrap();
        assert!(last.age > 2. && last.strength() > 0.5, "{last:?}");
        assert!(last.pos.distance(player.feet) < 15., "{last:?}");
        let at = |c: &Client| c.smokes.iter().map(|s| s.pos).collect::<Vec<_>>();
        assert_eq!(at(&client), vec![last.pos], "both clients see one cloud");
        // A shot into it opens the same tunnel for both, without a word
        // about it on the wire.
        assert_eq!(last.openings().count(), 0);
        let aim = (last.pos + Vec3::Y * 1.3 - player.eye()).normalize();
        let (mut mine, mut theirs) = (0, 0);
        for tick in 0..64 {
            let cmd = Input {
                fire: tick == 8,
                yaw: f32::atan2(-aim.x, -aim.z),
                pitch: aim.y.asin(),
                ..default()
            };
            client.update(cmd, &mut player, &mut map).unwrap();
            let idle = Input {
                yaw: other.yaw,
                ..default()
            };
            watcher.update(idle, &mut other, &mut other_map).unwrap();
            mine = mine.max(client.smokes[0].openings().count());
            theirs = theirs.max(watcher.smokes[0].openings().count());
            std::thread::sleep(Duration::from_secs_f32(DT));
        }
        assert_eq!((mine, theirs), (1, 1));
    }

    #[cfg(feature = "client")]
    #[test]
    fn admin_switches_live_mode_between_deathmatch_and_team_without_disconnect() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        std::thread::spawn(move || {
            let _ = serve(listener, Level::Range, &[2], GameMode::Deathmatch);
        });
        let mut client = Client::with_latency(&addr, 0).unwrap();
        let (mut map, mut player) = client.world();
        assert_eq!(client.game(), None);

        client.say("/mode team".into());
        let mut saw_team = false;
        for _ in 0..80 {
            client
                .update(Input::default(), &mut player, &mut map)
                .unwrap();
            if client.game().is_some_and(|g| g.mode == GameMode::Team)
                && client.scores().iter().all(|s| s.team.is_some())
                && client.scores().len() >= 2
            {
                saw_team = true;
                break;
            }
            std::thread::sleep(Duration::from_secs_f32(DT));
        }
        assert!(
            saw_team,
            "expected live switch to Team Deathmatch with team assignments, got game={:?} scores={:?}",
            client.game(),
            client.scores()
        );

        // Wait past the server's 1s command throttle before sending the second /mode.
        std::thread::sleep(Duration::from_millis(1100));
        client.say("/mode deathmatch".into());
        let mut saw_dm = false;
        for _ in 0..80 {
            client
                .update(Input::default(), &mut player, &mut map)
                .unwrap();
            if client.game().is_none() && client.scores().iter().all(|s| s.team.is_none()) {
                saw_dm = true;
                break;
            }
            std::thread::sleep(Duration::from_secs_f32(DT));
        }
        assert!(
            saw_dm,
            "expected live switch back to Deathmatch with cleared teams, got game={:?} scores={:?}",
            client.game(),
            client.scores()
        );
    }

    /// Throws a smoke grenade, waits for its cloud, then throws a frag and
    /// returns as soon as the frag is in the air (#347).
    #[cfg(feature = "client")]
    fn smoke_then_frag_in_flight(client: &mut Client, map: &mut Range, player: &mut Player) {
        // The tick the frag came out, once the cloud hangs.
        let mut frag_out = None;
        for tick in 0..400 {
            if frag_out.is_none() && !client.smokes.is_empty() {
                frag_out = Some(tick);
            }
            // Raising a grenade takes a moment before it can be thrown.
            let cmd = Input {
                switch: if tick == 16 {
                    Some(WeaponSlot::Smoke)
                } else if frag_out == Some(tick) {
                    Some(WeaponSlot::Frag)
                } else {
                    None
                },
                fire: tick == 64 || frag_out.is_some_and(|out| tick == out + 48),
                yaw: player.yaw,
                pitch: -0.3,
                ..default()
            };
            client.update(cmd, player, map).unwrap();
            if frag_out.is_some() && !client.grenades.is_empty() {
                return;
            }
            std::thread::sleep(Duration::from_secs_f32(DT));
        }
        panic!(
            "no frag in the air over a smoke cloud: smokes {:?} grenades {:?} out {frag_out:?}",
            client.smokes, client.grenades
        );
    }

    #[cfg(feature = "client")]
    #[test]
    fn a_mode_change_clears_smoke_and_grenades_but_keeps_players_and_bots() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        std::thread::spawn(move || {
            let _ = serve(listener, Level::Range, &[], GameMode::Deathmatch);
        });
        let mut client = Client::with_latency(&addr, 0).unwrap();
        let (mut map, mut player) = client.world();
        smoke_then_frag_in_flight(&mut client, &mut map, &mut player);
        // A live opponent can kill the thrower during setup. Add it once
        // both effects exist, then let the one-second command throttle expire.
        client.say("/bot add 2".into());
        for _ in 0..72 {
            client
                .update(Input::default(), &mut player, &mut map)
                .unwrap();
            std::thread::sleep(Duration::from_secs_f32(DT));
        }
        assert!(!client.smokes.is_empty() && !client.grenades.is_empty());
        let name = |c: &Client| {
            let mut rows: Vec<_> = c.scores().iter().map(|r| (r.id, r.name.clone())).collect();
            rows.sort();
            rows
        };
        let before = name(&client);
        assert_eq!(before.len(), 2, "the player and a bot: {before:?}");

        client.say("/mode team".into());
        let (mut teamed, mut left) = (0, vec![]);
        for _ in 0..320 {
            // Observe without giving the bot a target for a new frag.
            let idle = Input {
                noclip: true,
                yaw: player.yaw,
                ..default()
            };
            client.update(idle, &mut player, &mut map).unwrap();
            if client.game().is_some_and(|g| g.mode == GameMode::Team) {
                teamed += 1;
                let effects = (
                    client.smokes.len(),
                    client.grenades.len(),
                    client.blasts.len(),
                );
                if effects != (0, 0, 0) {
                    left.push(effects);
                }
            }
            std::thread::sleep(Duration::from_secs_f32(DT));
        }
        assert!(teamed > 200, "the switch took too long: {teamed}");
        assert!(
            left.is_empty(),
            "smoke, grenades, blasts after the switch: {left:?}"
        );
        assert_eq!(name(&client), before, "the same player and bot stay on");
    }

    #[cfg(feature = "client")]
    #[test]
    fn a_map_switch_leaves_the_old_maps_smoke_and_grenades_behind() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        std::thread::spawn(move || {
            let _ = serve(listener, Level::Embassy, &[], GameMode::Deathmatch);
        });
        let mut client = Client::with_latency(&addr, 0).unwrap();
        let (mut map, mut player) = client.world();
        smoke_then_frag_in_flight(&mut client, &mut map, &mut player);

        client.say("/map range".into());
        let (mut arrived, mut left) = (0, vec![]);
        for _ in 0..600 {
            if client.error.is_some() {
                client.reconnect(false);
            } else if let Err(e) = client.update(Input::default(), &mut player, &mut map) {
                client.error = Some(e.to_string());
                client.reconnect(false);
            } else if client.level == Level::Range && !client.retrying() {
                arrived += 1;
                let effects = (
                    client.smokes.len(),
                    client.grenades.len(),
                    client.blasts.len(),
                );
                if effects != (0, 0, 0) {
                    left.push(effects);
                }
                if arrived == 256 {
                    break;
                }
            }
            std::thread::sleep(Duration::from_secs_f32(DT));
        }
        assert_eq!(arrived, 256, "never settled on Range: {:?}", client.error);
        assert!(
            left.is_empty(),
            "smoke, grenades, blasts on the new map: {left:?}"
        );
    }

    #[cfg(feature = "client")]
    #[test]
    fn an_admin_times_a_deathmatch_and_every_client_sees_the_clock() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        std::thread::spawn(move || {
            let _ = serve(listener, Level::Range, &[], GameMode::Deathmatch);
        });
        let mut host = Client::with_latency(&addr, 0).unwrap();
        let mut guest = Client::with_latency(&addr, 0).unwrap();
        let (mut map, mut player) = host.world();
        let (mut guest_map, mut other) = guest.world();
        let mut run = |ticks, host: &mut Client, guest: &mut Client| {
            for _ in 0..ticks {
                host.update(default(), &mut player, &mut map).unwrap();
                guest.update(default(), &mut other, &mut guest_map).unwrap();
                std::thread::sleep(Duration::from_secs_f32(DT));
            }
        };
        run(32, &mut host, &mut guest);
        assert_eq!(host.deathmatch_clock(), None, "no limit by default");

        host.say("/timelimit 10".into());
        run(160, &mut host, &mut guest);
        for client in [&host, &guest] {
            let left = client.deathmatch_clock().unwrap();
            assert!((596..=600).contains(&left), "{left}");
            assert_eq!(client.game(), None, "still a free-for-all");
        }

        // Past the server's command throttle.
        std::thread::sleep(Duration::from_millis(1100));
        host.say("/timelimit off".into());
        run(64, &mut host, &mut guest);
        assert_eq!(host.deathmatch_clock(), None);
        assert_eq!(guest.deathmatch_clock(), None);

        // F5's round buttons send /match. A deathmatch has no rounds, so the
        // answer names the in-game way out, not a launch flag (#468).
        std::thread::sleep(Duration::from_millis(1100));
        host.say("/match restart".into());
        run(64, &mut host, &mut guest);
        let answer = host.console().iter().find(|l| l.contains("no rounds"));
        assert_eq!(
            answer.map(|l| l.contains(NO_ROUNDS)),
            Some(true),
            "{answer:?}"
        );
        assert!(!host.console().iter().any(|l| l.contains("--mode")));
    }

    #[cfg(feature = "client")]
    #[test]
    fn team_deathmatch_limits_reach_every_client() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        std::thread::spawn(move || {
            let _ = serve(listener, Level::Range, &[], GameMode::Team);
        });
        let mut host = Client::with_latency(&addr, 0).unwrap();
        let mut guest = Client::with_latency(&addr, 0).unwrap();
        let (mut map, mut player) = host.world();
        let (mut guest_map, mut other) = guest.world();
        for tick in 0..460 {
            match tick {
                16 => host.say("/teamtime 5".into()),
                // Any score up to the limit (#641); one past it is refused.
                96 => host.say("/teamkills 42".into()),
                176 => host.say(format!("/teamkills {}", TEAM_KILLS_MAX + 1)),
                256 => host.say("/teamkills 0".into()),
                336 => host.say("/match start".into()),
                _ => {}
            }
            host.update(default(), &mut player, &mut map).unwrap();
            guest.update(default(), &mut other, &mut guest_map).unwrap();
            std::thread::sleep(Duration::from_secs_f32(DT));
        }
        for client in [&host, &guest] {
            let game = client.game().expect("team match state");
            assert_eq!(game.mode, GameMode::Team);
            assert_eq!(game.phase, Phase::Live);
            assert_eq!(game.limit, 42);
            assert!(
                (295..=300).contains(&game.seconds.saturating_sub(u32::from(game.freeze))),
                "{game:?}"
            );
        }
    }

    #[cfg(feature = "client")]
    #[test]
    fn a_local_host_manages_bots_without_restarting_the_match() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        std::thread::spawn(move || {
            let _ = serve(listener, Level::Range, &[2], GameMode::Deathmatch);
        });
        let mut client = Client::with_latency(&addr, 0).unwrap();
        let (mut map, mut player) = client.world();
        let mut seen = vec![];
        for tick in 0..256 {
            match tick {
                16 => client.say("/bot add 4".into()),
                96 => client.say("/bot remove 1".into()),
                160 => client.say("/bots remove all".into()),
                _ => {}
            }
            client.update(default(), &mut player, &mut map).unwrap();
            let bots: Vec<_> = client
                .scores()
                .iter()
                .filter(|r| r.bot)
                .map(|r| r.name.clone())
                .collect();
            if seen.last() != Some(&bots) {
                seen.push(bots);
            }
            std::thread::sleep(Duration::from_secs_f32(DT));
        }
        assert_eq!(
            seen,
            [
                vec![],
                vec![bot_name(0)],
                vec![bot_name(1), bot_name(0)],
                vec![bot_name(1)],
                vec![]
            ]
        );
    }

    /// #162 end to end: a shooter on a 120 ms link aims at the running target
    /// it is shown. The server rewinds each bullet to that pose, so the shots
    /// that strike the target on screen strike it on the server too.
    #[cfg(feature = "client")]
    #[test]
    fn a_lagged_shooter_hits_the_running_target_it_sees() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        std::thread::spawn(move || {
            let _ = serve(listener, Level::Range, &[], GameMode::Deathmatch);
        });
        let mut shooter = Client::with_latency(&addr, 120).unwrap();
        let (mut map_a, mut a) = shooter.world();
        let mut target = Client::with_latency(&addr, 0).unwrap();
        let (mut map_b, mut b) = target.world();
        let mut seen = std::collections::HashMap::new();
        let (mut agreed, mut disputes) = (0, vec![]);
        let mut rewinds = std::collections::HashMap::new();
        let (mut placed, mut heading) = (false, 1.);
        // Hits the shooter saw land, to check the scoreboard's counts (#284).
        let (mut triggers, mut hits, mut dealt) = (0, 0, 0);
        // Match the server's 64 Hz clock. Sleeping a full tick after processing
        // both clients makes the shooter drift beyond the rewind window.
        let mut next = std::time::Instant::now();
        for tick in 0..1600u64 {
            // Run to the open ground left of the first board, in clear view
            // of the shooter's spawn, then strafe across it.
            let lane = -4.;
            if !placed && (b.feet.x - lane).abs() < 0.3 && b.feet.z >= -6. {
                placed = true;
            }
            if b.feet.x > -2. {
                heading = -1.;
            } else if b.feet.x < -6. {
                heading = 1.;
            }
            let movement = if placed {
                Vec2::X * heading
            } else if (b.feet.x - lane).abs() >= 0.3 {
                Vec2::X * (lane - b.feet.x).signum()
            } else {
                Vec2::Y
            };
            let run = Input {
                movement,
                jog: true,
                respawn: true,
                ..default()
            };
            target.update(run, &mut b, &mut map_b).unwrap();
            let shown = shooter.playback.sample(DT);
            let pose = shown.iter().find(|p| p.id == target.id && p.alive());
            let mut input = Input {
                yaw: a.yaw,
                pitch: a.pitch,
                // Sights up: a bolt-action rifle scatters from the hip.
                aim: true,
                calibration: true,
                respawn: true,
                ..default()
            };
            if let Some(pose) = pose.filter(|_| placed && tick % 16 == 0) {
                let aim = (pose.feet + Vec3::Y * 1.3 - a.eye()).normalize();
                input.yaw = (-aim.x).atan2(-aim.z);
                input.pitch = aim.y.asin();
                input.fire = true;
                triggers += 1;
                let mut predicted = a.clone();
                if let Some(shot) = input.apply(&mut predicted, &map_a) {
                    let hit = crate::hit_audit::strikes(&mut map_a, shot, pose);
                    seen.insert(shooter.seq + 1, hit);
                }
            }
            for event in shooter.update(input, &mut a, &mut map_a).unwrap() {
                if event.landed && event.shooter == shooter.id {
                    if event.victim == Some(target.id)
                        && let Some(strike) = event.shot.strike
                    {
                        hits += 1;
                        dealt += u32::from(strike.damage);
                    }
                    match seen.remove(&event.seq) {
                        Some(true) if event.victim == Some(target.id) => agreed += 1,
                        Some(true) => disputes.push(event.seq),
                        _ => {}
                    }
                }
            }
            for trace in shooter.traces() {
                rewinds.insert(trace.seq, trace.rewind);
            }
            next += Duration::from_secs_f32(DT);
            std::thread::sleep(next.saturating_duration_since(std::time::Instant::now()));
        }
        // A shot the server could not rewind far enough is the bound at
        // work, not a dispute: under machine load this loop falls behind the
        // server (#163 traces report each shot's rewind).
        let capped = |seq: &u64| {
            rewinds
                .get(seq)
                .is_some_and(|&r| r >= crate::rewind::MAX_TICKS as f32)
        };
        let disputed = disputes.iter().filter(|seq| !capped(seq)).count();
        let capped = disputes.len() - disputed;
        assert!(
            agreed >= 5,
            "agreed {agreed} disputed {disputed} capped {capped}"
        );
        assert!(
            disputed * 10 <= agreed,
            "agreed {agreed} disputed {disputed} capped {capped}"
        );
        // Hold fire until the board has caught up with the last shot.
        let idle = Input {
            respawn: true,
            ..default()
        };
        for _ in 0..64 {
            target.update(idle, &mut b, &mut map_b).unwrap();
            shooter.update(idle, &mut a, &mut map_a).unwrap();
            std::thread::sleep(Duration::from_secs_f32(DT));
        }
        let board = shooter.scores().iter().find(|r| r.id == shooter.id);
        let stats = board.expect("the shooter is on the board").stats;
        // Every hit the shooter saw is on the board; a lost datagram can
        // only hide hits from the shooter, never add them to the board.
        assert!(
            stats.hit >= hits && stats.damage >= dealt,
            "{stats:?} after {hits} hits for {dealt}"
        );
        assert!(
            stats.hit > 0 && stats.hit <= stats.fired && stats.fired <= triggers,
            "{stats:?} from {triggers} triggers"
        );
    }

    #[cfg(feature = "client")]
    #[test]
    fn an_admin_receives_a_trace_for_each_landed_shot() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        std::thread::spawn(move || {
            let _ = serve(listener, Level::Range, &[], GameMode::Deathmatch);
        });
        // A loopback player without a join key is the server's admin.
        let mut shooter = Client::with_latency(&addr, 0).unwrap();
        let (mut map, mut p) = shooter.world();
        let mut landed = vec![];
        for tick in 0..480u64 {
            let input = Input {
                yaw: p.yaw,
                pitch: -0.05,
                aim: true,
                calibration: true,
                respawn: true,
                fire: tick % 32 == 16,
                ..default()
            };
            for event in shooter.update(input, &mut p, &mut map).unwrap() {
                if event.landed && event.shooter == shooter.id {
                    landed.push((event.id, event.seq));
                }
            }
            std::thread::sleep(Duration::from_secs_f32(DT));
        }
        assert!(shooter.admin());
        let traces: Vec<_> = shooter.traces().collect();
        assert!(traces.len() >= 4, "{} traces, {landed:?}", traces.len());
        for trace in traces {
            assert!(landed.contains(&(trace.id, trace.seq)), "{landed:?}");
            assert!(trace.landed >= trace.fired);
            // Nobody else is on the range, and the ground stopped it.
            assert_eq!(trace.verdict, crate::shot_trace::Verdict::Clear);
            assert_ne!(trace.shot.hit.map(|h| h.name), Some("?"));
            assert!(trace.summary(|_| None).contains("no one within"));
        }
    }

    #[cfg(feature = "client")]
    #[test]
    fn a_lagged_observer_sees_one_uninterrupted_reload() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        std::thread::spawn(move || {
            let _ = serve(listener, Level::Range, &[], GameMode::Deathmatch);
        });
        let mut shooter = Client::with_latency(&addr, 0).unwrap();
        let (mut map_a, mut a) = shooter.world();
        let mut observer = Client::with_latency(&addr, 120).unwrap();
        let (mut map_b, mut b) = observer.world();
        let mut seen = vec![];
        for tick in 0..400 {
            // Walk while reloading so the shooter's prediction is corrected.
            let input = Input {
                fire: tick == 40,
                reload: tick == 60,
                movement: if tick > 50 { Vec2::X } else { Vec2::ZERO },
                yaw: a.yaw,
                pitch: 0.2,
                ..default()
            };
            shooter.update(input, &mut a, &mut map_a).unwrap();
            observer.update(default(), &mut b, &mut map_b).unwrap();
            if let Some(pose) = observer.playback.sample(DT).first() {
                seen.push(pose.reload);
            }
            std::thread::sleep(Duration::from_secs_f32(DT));
        }
        let reloading: Vec<_> = seen.iter().copied().filter(|&r| r > 0.).collect();
        assert!(reloading.len() > 64, "{seen:?}");
        assert!(reloading[0] > crate::sim::RELOAD_SECONDS - 0.1, "{seen:?}");
        assert!(reloading.windows(2).all(|w| w[1] <= w[0]), "{seen:?}");
        // One contiguous run: the timer never restarts after it ends.
        let start = seen.iter().position(|&r| r > 0.).unwrap();
        let end = start + reloading.len();
        assert!(seen[end..].iter().all(|&r| r == 0.), "{seen:?}");
    }

    #[cfg(feature = "client")]
    #[test]
    fn shooter_and_observer_receive_the_same_tracer_rounds_and_landings() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        std::thread::spawn(move || {
            let _ = serve(listener, Level::Range, &[], GameMode::Deathmatch);
        });
        let mut shooter = Client::with_latency(&addr, 0).unwrap();
        let (mut map_a, mut a) = shooter.world();
        let mut observer = Client::with_latency(&addr, 0).unwrap();
        let (mut map_b, mut b) = observer.world();
        let mut received_a = vec![];
        let mut received_b = vec![];
        let mut predicted = vec![];
        for tick in 0..192 {
            let input = Input {
                fire: tick == 32 || tick == 48 || (64..=82).contains(&tick),
                yaw: a.yaw,
                pitch: 0.2,
                ..default()
            };
            let events = shooter.update(input, &mut a, &mut map_a).unwrap();
            predicted.extend(shooter.predicted_shot);
            received_a.extend(events.into_iter().filter(|e| e.shooter == shooter.id));
            let events = observer.update(default(), &mut b, &mut map_b).unwrap();
            received_b.extend(events.into_iter().filter(|e| e.shooter == shooter.id));
            if received_a.iter().filter(|e| e.landed).count() == 6
                && received_b.iter().filter(|e| e.landed).count() == 6
            {
                break;
            }
            std::thread::sleep(Duration::from_secs_f32(DT));
        }
        let launches = |events: &[Event]| {
            events
                .iter()
                .filter(|e| !e.landed)
                .map(|e| (e.seq, e.shot.tracer))
                .collect::<Vec<_>>()
        };
        let fired = launches(&received_a);
        assert_eq!(
            fired.iter().map(|(_, tracer)| *tracer).collect::<Vec<_>>(),
            [false, false, true, false, false, true]
        );
        assert_eq!(launches(&received_b), fired);
        // The shooter predicts each shot, tracer and all, under the sequence
        // the server reports it by, so its tracer is drawn once (#206).
        let foreseen: Vec<_> = predicted.iter().map(|(seq, s)| (*seq, s.tracer)).collect();
        assert_eq!(foreseen, fired);
        for ((_, mine), theirs) in predicted
            .iter()
            .zip(received_a.iter().filter(|e| !e.landed))
        {
            assert!(mine.muzzle.distance(theirs.shot.muzzle) < 0.05);
        }
        for events in [&received_a, &received_b] {
            let landings = events
                .iter()
                .filter(|e| e.landed)
                .map(|e| (e.seq, e.shot.tracer))
                .collect::<Vec<_>>();
            assert_eq!(landings.len(), 6);
            assert!(fired.iter().all(|launch| landings.contains(launch)));
        }
    }

    #[cfg(feature = "client")]
    #[test]
    fn server_reports_the_shot_then_the_landing_after_its_flight() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        std::thread::spawn(move || {
            let _ = serve(listener, Level::Range, &[], GameMode::Deathmatch);
        });
        let mut client = Client::with_latency(&addr, 0).unwrap();
        let (mut map, mut player) = client.world();
        let (mut fired, mut landed) = (None, None);
        for tick in 0..192 {
            // Aim high down the Range, over the near boards.
            let input = Input {
                fire: tick == 32,
                yaw: player.yaw,
                pitch: 0.2,
                ..default()
            };
            for e in client.update(input, &mut player, &mut map).unwrap() {
                if e.landed {
                    landed = Some(e);
                } else {
                    fired = Some(e);
                }
            }
            if landed.is_some() {
                break;
            }
            std::thread::sleep(Duration::from_secs_f32(DT));
        }
        let (fired, landed) = (fired.unwrap(), landed.unwrap());
        assert_eq!((fired.seq, fired.shooter), (landed.seq, landed.shooter));
        assert!(fired.shot.hit.is_none() && landed.id > fired.id);
        // The bullet is in the air for several ticks.
        let distance = landed.shot.muzzle.distance(landed.shot.end);
        assert!(distance > 30., "{distance}");
        let flight = (distance / fired.rifle.specs().muzzle_speed / DT) as u64;
        assert!(
            landed.tick >= fired.tick + flight,
            "{} {}",
            fired.tick,
            landed.tick
        );
    }
}
