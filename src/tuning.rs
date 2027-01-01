//! Movement, throwing and smoke values an admin can change while a server
//! runs, to try a balance before it ships as a constant.
//!
//! The server owns them and tells every client, because both sides must move
//! a player the same way. Each value travels in tenths of its shown unit, and
//! an untouched one stands for the shipped constant itself, so the normal
//! game plays exactly as it did before.
use super::{
    FRAG_BLAST_RADIUS, FRAG_FUSE_SECONDS, FRAG_LETHAL_RADIUS, FRAG_THROW_SPEED, SHUFFLE_PACE,
    SMOKE_FUSE_SECONDS, SMOKE_RADIUS, SMOKE_SECONDS, SMOKE_THROW_SPEED, SPRINT_PACE, STAND_HEIGHT,
    WALK_PACE,
};
use crate::injury::SAFE_FALL;

const GRAVITY: f32 = 9.81;
/// The launch speed of a jump from level ground.
pub(super) const JUMP_SPEED: f32 = 3.4;
/// What a throw adds upward to the speed along the view.
pub(super) const THROW_LIFT: f32 = 3.;
/// How far ahead of the eye a grenade leaves the hand.
pub(super) const THROW_HAND: f32 = 0.4;

/// One value an admin can change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Knob {
    SprintForward,
    SprintStrafe,
    SprintBackwards,
    Walk,
    Shuffle,
    JumpHeight,
    /// The shortest drop that hurts.
    FallHeight,
    /// The farthest a frag grenade carries over level ground.
    FragDistance,
    /// The farthest a smoke grenade carries over level ground.
    SmokeDistance,
    /// How far from a frag's blast it still hurts.
    FragRadius,
    /// How far from a frag's blast it deals full damage.
    FragKillzone,
    SmokeRadius,
    SmokeSeconds,
}

/// What a knob is called, and its values in tenths.
struct Spec {
    label: &'static str,
    slug: &'static str,
    unit: &'static str,
    normal: u16,
    min: u16,
    max: u16,
}

impl Knob {
    pub const ALL: [Self; 13] = [
        Self::SprintForward,
        Self::SprintStrafe,
        Self::SprintBackwards,
        Self::Walk,
        Self::Shuffle,
        Self::JumpHeight,
        Self::FallHeight,
        Self::FragDistance,
        Self::SmokeDistance,
        Self::FragRadius,
        Self::FragKillzone,
        Self::SmokeRadius,
        Self::SmokeSeconds,
    ];

    fn spec(self) -> Spec {
        let (label, slug, unit, normal, min, max) = match self {
            Self::SprintForward => ("Sprint Forward", "sprint", "km/h", 162, 10, 600),
            Self::SprintStrafe => ("Sprint Strafe", "strafe", "km/h", 116, 10, 600),
            Self::SprintBackwards => ("Sprint Backwards", "back", "km/h", 116, 10, 600),
            Self::Walk => ("Walk", "walk", "km/h", 116, 10, 600),
            Self::Shuffle => ("Shuffle", "shuffle", "km/h", 47, 10, 600),
            Self::JumpHeight => ("Jumping Height", "jump", "m", 6, 1, 50),
            Self::FallHeight => ("Fall Damage Height", "fall", "m", 30, 5, 500),
            Self::FragDistance => (
                "Frag Grenade Throwing Distance",
                "throw",
                "m",
                427,
                20,
                1500,
            ),
            Self::SmokeDistance => (
                "Smoke Grenade Throwing Distance",
                "smokethrow",
                "m",
                280,
                20,
                1500,
            ),
            Self::FragRadius => ("Frag Grenade Damage Radius", "blast", "m", 110, 20, 300),
            Self::FragKillzone => ("Frag Grenade Killzone Radius", "kill", "m", 35, 0, 300),
            Self::SmokeRadius => ("Smoke Grenade Radius (Volume)", "smoke", "m", 50, 10, 300),
            Self::SmokeSeconds => ("Smoke Burn Time (Duration)", "burn", "s", 240, 10, 1200),
        };
        Spec {
            label,
            slug,
            unit,
            normal,
            min,
            max,
        }
    }

    pub fn label(self) -> &'static str {
        self.spec().label
    }

    /// The knob's name in `/tune`.
    pub fn slug(self) -> &'static str {
        self.spec().slug
    }

    /// The shipped value in metres per second, metres or seconds.
    fn shipped(self) -> f32 {
        match self {
            Self::SprintForward => SPRINT_PACE,
            Self::SprintStrafe | Self::SprintBackwards | Self::Walk => WALK_PACE,
            Self::Shuffle => WALK_PACE * SHUFFLE_PACE,
            Self::FallHeight => SAFE_FALL,
            Self::SmokeRadius => SMOKE_RADIUS,
            Self::SmokeSeconds => SMOKE_SECONDS,
            Self::JumpHeight => JUMP_SPEED * JUMP_SPEED / (2. * GRAVITY),
            Self::FragDistance | Self::SmokeDistance => f32::from(self.spec().normal) / 10.,
            Self::FragRadius => FRAG_BLAST_RADIUS,
            Self::FragKillzone => FRAG_LETHAL_RADIUS,
        }
    }

    /// How far one press moves the value, in tenths. Speeds move in half
    /// kilometres per hour from 10 up, and in tenths below that.
    fn step(self, now: u16) -> u16 {
        match self {
            Self::SprintForward
            | Self::SprintStrafe
            | Self::SprintBackwards
            | Self::Walk
            | Self::Shuffle => {
                if now >= 100 {
                    5
                } else {
                    1
                }
            }
            Self::JumpHeight => 1,
            Self::FallHeight
            | Self::FragDistance
            | Self::SmokeDistance
            | Self::FragRadius
            | Self::FragKillzone
            | Self::SmokeRadius
            | Self::SmokeSeconds => 5,
        }
    }
}

/// Every knob's value, in tenths of its unit.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Tuning([u16; Knob::ALL.len()]);

impl Default for Tuning {
    fn default() -> Self {
        Self(Knob::ALL.map(|knob| knob.spec().normal))
    }
}

impl Tuning {
    fn shipped(&self, knob: Knob) -> bool {
        self.0[knob as usize] == knob.spec().normal
    }

    /// The value in metres per second, metres or seconds.
    pub fn get(&self, knob: Knob) -> f32 {
        if self.shipped(knob) {
            return knob.shipped();
        }
        let shown = f32::from(self.0[knob as usize]) / 10.;
        if knob.spec().unit == "km/h" {
            shown / 3.6
        } else {
            shown
        }
    }

    /// The value as the menu shows it, without its unit.
    pub fn number(&self, knob: Knob) -> String {
        let tenths = self.0[knob as usize];
        format!("{}.{}", tenths / 10, tenths % 10)
    }

    /// The value as the menu shows it.
    pub fn text(&self, knob: Knob) -> String {
        format!("{} {}", self.number(knob), knob.spec().unit)
    }

    /// One press of the knob's `<<` or `>>` later.
    pub fn stepped(mut self, knob: Knob, more: bool) -> Self {
        let Spec { min, max, .. } = knob.spec();
        let value = &mut self.0[knob as usize];
        let step = knob.step(*value);
        *value = if more {
            *value + step
        } else {
            value.saturating_sub(step)
        }
        .clamp(min, max);
        self
    }

    /// With `knob` set to a typed number, or why it cannot be.
    pub fn with(mut self, knob: Knob, typed: &str) -> Result<Self, String> {
        let Spec {
            label,
            unit,
            min,
            max,
            ..
        } = knob.spec();
        let tenths = typed.parse::<f32>().map_or(-1., |v| (v * 10.).round());
        if !(f32::from(min)..=f32::from(max)).contains(&tenths) {
            return Err(format!(
                "{label} runs from {:.1} to {:.1} {unit}.",
                f32::from(min) / 10.,
                f32::from(max) / 10.
            ));
        }
        self.0[knob as usize] = tenths as u16;
        Ok(self)
    }

    /// Knobs that differ from `other`.
    pub fn changes(self, other: Self) -> impl Iterator<Item = Knob> {
        Knob::ALL
            .into_iter()
            .filter(move |&k| self.0[k as usize] != other.0[k as usize])
    }

    /// Apply `/tune` words, `reset` or some `knob=value`, to these values.
    pub fn order(self, words: &str) -> Result<Self, String> {
        let words = words.trim();
        if words.eq_ignore_ascii_case("reset") {
            return Ok(Self::default());
        }
        let usage = || {
            let slugs = Knob::ALL.map(Knob::slug).join(" | ");
            format!("Usage: /tune reset, or /tune <knob>=<value> with {slugs}")
        };
        if words.is_empty() {
            return Err(usage());
        }
        words.split_whitespace().try_fold(self, |tuning, word| {
            let (slug, value) = word.split_once('=').ok_or_else(usage)?;
            let knob = Knob::ALL
                .into_iter()
                .find(|k| k.slug().eq_ignore_ascii_case(slug))
                .ok_or_else(usage)?;
            tuning.with(knob, value)
        })
    }

    /// Takeoff speed that lifts the feet to the jumping height.
    pub(super) fn jump_speed(&self) -> f32 {
        if self.shipped(Knob::JumpHeight) {
            return JUMP_SPEED;
        }
        (2. * GRAVITY * self.get(Knob::JumpHeight)).sqrt()
    }

    /// How far a frag kills outright and how far it hurts at all. The damage
    /// radius is the outer limit, also for a wider kill zone.
    pub(super) fn frag_zones(&self) -> (f32, f32) {
        let radius = self.get(Knob::FragRadius);
        (self.get(Knob::FragKillzone).min(radius), radius)
    }

    /// Launch speed of a full throw of either grenade.
    pub(super) fn throw_speed(&self, smoke: bool) -> f32 {
        let (knob, speed, fuse) = if smoke {
            (Knob::SmokeDistance, SMOKE_THROW_SPEED, SMOKE_FUSE_SECONDS)
        } else {
            (Knob::FragDistance, FRAG_THROW_SPEED, FRAG_FUSE_SECONDS)
        };
        if self.shipped(knob) {
            return speed;
        }
        let distance = self.get(knob);
        let (mut slow, mut fast) = (0., 300.);
        for _ in 0..24 {
            let speed = (slow + fast) / 2.;
            if throw_reach(speed, fuse) < distance {
                slow = speed;
            } else {
                fast = speed;
            }
        }
        fast
    }
}

/// How far a standing soldier's best throw at `speed` carries over level
/// ground before it lands or its fuse ends. Bounces come on top.
fn throw_reach(speed: f32, fuse: f32) -> f32 {
    (-20..85)
        .map(|degrees| {
            let (up, ahead) = (degrees as f32).to_radians().sin_cos();
            let rise = speed * up + THROW_LIFT;
            let height = STAND_HEIGHT - 0.2 - super::FRAG_RADIUS + THROW_HAND * up;
            let flight = (rise + (rise * rise + 2. * GRAVITY * height).sqrt()) / GRAVITY;
            ahead * (THROW_HAND + speed * flight.min(fuse))
        })
        .fold(0., f32::max)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::{DT, Frag, Range, Smoke};
    use bevy::prelude::*;

    fn tuned(order: &str) -> Tuning {
        Tuning::default().order(order).unwrap()
    }

    #[test]
    fn untouched_knobs_show_and_keep_the_shipped_values() {
        let t = Tuning::default();
        let shown = Knob::ALL.map(|k| t.text(k));
        assert_eq!(
            shown,
            [
                "16.2 km/h",
                "11.6 km/h",
                "11.6 km/h",
                "11.6 km/h",
                "4.7 km/h",
                "0.6 m",
                "3.0 m",
                "42.7 m",
                "28.0 m",
                "11.0 m",
                "3.5 m",
                "5.0 m",
                "24.0 s"
            ]
        );
        for knob in Knob::ALL {
            let scale = if knob.spec().unit == "km/h" { 3.6 } else { 1. };
            let shown: f32 = t.number(knob).parse().unwrap();
            assert!((t.get(knob) * scale - shown).abs() <= 0.051, "{knob:?}");
        }
        assert_eq!(t.jump_speed(), JUMP_SPEED);
        assert_eq!(t.throw_speed(false), FRAG_THROW_SPEED);
        assert_eq!(t.throw_speed(true), SMOKE_THROW_SPEED);
        for (knob, speed, fuse) in [
            (Knob::FragDistance, FRAG_THROW_SPEED, FRAG_FUSE_SECONDS),
            (Knob::SmokeDistance, SMOKE_THROW_SPEED, SMOKE_FUSE_SECONDS),
        ] {
            let reach = throw_reach(speed, fuse);
            assert!((reach - t.get(knob)).abs() < 0.05, "{knob:?}: {reach}");
        }
    }

    #[test]
    fn presses_step_as_labelled_and_stop_at_the_limits() {
        let press = |knob, from: &str, more| {
            let t = Tuning::default().with(knob, from).unwrap();
            t.stepped(knob, more).number(knob)
        };
        assert_eq!(press(Knob::Walk, "10.0", true), "10.5");
        assert_eq!(press(Knob::Walk, "10.0", false), "9.5");
        assert_eq!(press(Knob::Walk, "9.9", true), "10.0");
        assert_eq!(press(Knob::Walk, "9.9", false), "9.8");
        assert_eq!(press(Knob::JumpHeight, "0.6", true), "0.7");
        for knob in [
            Knob::FallHeight,
            Knob::FragDistance,
            Knob::SmokeDistance,
            Knob::FragRadius,
            Knob::FragKillzone,
            Knob::SmokeRadius,
            Knob::SmokeSeconds,
        ] {
            assert_eq!(press(knob, "20", false), "19.5");
        }
        assert_eq!(press(Knob::JumpHeight, "0.1", false), "0.1");
        assert_eq!(press(Knob::Walk, "60", true), "60.0");
    }

    #[test]
    fn orders_name_knobs_and_refuse_bad_values() {
        let t = tuned("sprint=20 JUMP=1.2");
        assert_eq!(t.changes(Tuning::default()).count(), 2);
        assert_eq!(t.order("reset"), Ok(Tuning::default()));
        for bad in ["", "sprint", "wings=2", "jump=0", "jump=NaN", "walk=-3"] {
            assert!(t.order(bad).is_err(), "{bad}");
        }
    }

    /// The speed a rifleman settles at with these keys on open ground.
    fn pace(tuning: Tuning, movement: Vec2, jog: bool, shuffle: bool) -> f32 {
        let map = Range::layout();
        let mut p = map.3.spawn(0);
        (p.tuning, p.jog, p.shuffle) = (tuning, jog, shuffle);
        for _ in 0..40 {
            p.walk(&map, movement, false, DT);
        }
        p.speed.xz().length() * 3.6
    }

    #[test]
    fn each_speed_moves_only_its_own_gait() {
        let t = tuned("sprint=20 strafe=14 back=13 walk=9 shuffle=3");
        for (keys, jog, shuffle, want) in [
            (Vec2::NEG_Y, true, false, 20.),
            (Vec2::X, true, false, 14.),
            (Vec2::NEG_X, true, false, 14.),
            (Vec2::Y, true, false, 13.),
            (Vec2::NEG_Y, false, false, 9.),
            (Vec2::X, false, false, 9.),
            (Vec2::Y, false, false, 9.),
            (Vec2::NEG_Y, false, true, 3.),
        ] {
            let got = pace(t, keys, jog, shuffle);
            assert!((got - want).abs() < 0.05, "{keys} {jog} {shuffle}: {got}");
        }
    }

    #[test]
    fn a_jump_rises_to_the_height_set() {
        for height in [0.3_f32, 1.5, 4.] {
            let map = Range::layout();
            let mut p = map.3.spawn(0);
            p.tuning = tuned(&format!("jump={height}"));
            p.walk(&map, Vec2::ZERO, false, DT);
            let ground = p.feet.y;
            p.try_jump(&map, Vec2::ZERO);
            let mut top = ground;
            for _ in 0..200 {
                p.walk(&map, Vec2::ZERO, false, DT);
                top = top.max(p.feet.y);
            }
            assert!((top - ground - height).abs() < 0.08, "{height}: {top}");
        }
    }

    #[test]
    fn falls_hurt_from_the_height_set() {
        let hp = |order: &str, drop: f32| {
            let map = Range::layout();
            let mut p = map.3.spawn(0);
            p.tuning = tuned(order);
            p.feet.y = drop;
            for _ in 0..200 {
                p.walk(&map, Vec2::ZERO, false, DT);
            }
            p.health.hp
        };
        assert!(hp("fall=3", 4.) < 100);
        assert_eq!(hp("fall=5", 4.), 100);
        assert!((1..100).contains(&hp("fall=5", 6.)));
        assert_eq!(hp("fall=5", 11.), 0);
    }

    #[test]
    fn each_grenade_carries_as_far_as_its_own_distance() {
        for (frag, canister) in [(10_f32, 30_f32), (30., 60.), (60., 10.)] {
            for (smoke, metres) in [(false, frag), (true, canister)] {
                let map = Range::layout();
                let farthest = (0..70)
                    .map(|degrees| {
                        let mut p = map.3.spawn(0);
                        p.tuning = tuned(&format!("throw={frag} smokethrow={canister}"));
                        p.pitch = (degrees as f32).to_radians();
                        let thrown = if smoke {
                            p.throw_smoke(&map)
                        } else {
                            p.throw_frag(&map)
                        };
                        let Frag {
                            mut pos,
                            mut vel,
                            mut fuse,
                            ..
                        } = thrown.unwrap();
                        while pos.y > crate::sim::FRAG_RADIUS && fuse > 0. {
                            vel.y -= GRAVITY * DT;
                            pos += vel * DT;
                            fuse -= DT;
                        }
                        (pos - p.feet).xz().length()
                    })
                    .fold(0., f32::max);
                assert!(
                    (farthest - metres).abs() < 1.,
                    "{metres} {smoke}: {farthest}"
                );
            }
        }
    }

    #[test]
    fn smoke_grows_and_lasts_as_set() {
        let cloud = |order: &str, age: f32| {
            let mut cloud = Smoke::new(Vec3::ZERO);
            cloud.tune(&tuned(order));
            (cloud.step(age), cloud)
        };
        let map = Range::layout();
        let space = |order: &str| {
            let (_, mut cloud) = cloud(order, 10.);
            cloud.settle(&map);
            cloud.fill_now().volume()
        };
        let grown = space("smoke=10") / space("smoke=5");
        assert!(
            (7.5..9.).contains(&grown),
            "twice as wide, {grown} times the smoke"
        );
        assert!(!cloud("burn=30", 29.).0 && cloud("burn=30", 30.).0);
        // Even a short burn thickens enough to hide someone.
        let (gone, short) = cloud("burn=2", 1.);
        assert!(!gone && short.strength() > 0.9 && short.front() > 1.);
    }

    #[test]
    fn endless_ammunition_skips_reloads_and_keeps_the_utility() {
        let map = Range::layout();
        let mut p = map.3.spawn(0);
        p.endless = true;
        let mut shots = 0;
        for _ in 0..64 * 20 {
            p.restock();
            shots += usize::from(p.tick(&map, true, true, DT).is_some());
            assert_eq!(p.reload, 0.);
        }
        assert!(shots > 60, "{shots}");
        for _ in 0..5 {
            p.frag_cooldown = 0.;
            assert!(p.throw_frag(&map).is_some());
            p.frag_cooldown = 0.;
            assert!(p.throw_smoke(&map).is_some());
        }
        p.switch_weapon(crate::sim::WeaponSlot::Sensor);
        p.equip = 0.;
        assert!(p.deploy_sensor(&map).is_some());
        assert!(
            p.deploy_sensor(&map).is_none(),
            "one a press, not one a tick"
        );
        assert_eq!(p.sensors, crate::sim::SENSOR_COUNT);
    }
}
