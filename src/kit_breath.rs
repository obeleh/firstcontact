//! Draw-only respiration. One clock per living soldier. The simulation owns
//! scope drift, held breath, recoil and the shot ray independently.
use crate::injury::Figure;
use bevy::prelude::*;
use std::f64::consts::TAU;

#[derive(Clone, Copy, Default)]
pub(in crate::client) struct Breath {
    radians: f64,
    exertion: f64,
}

impl Breath {
    pub(super) fn new(seed: f32) -> Self {
        Self {
            radians: (seed as f64).rem_euclid(TAU),
            exertion: 0.,
        }
    }

    /// The target is constant over this sample. Integrate the exponential
    /// itself so splitting a frame changes neither the rate nor the phase.
    pub(super) fn advance(&mut self, dt: f32, hz: f32, speed: f32) {
        self.advance_with(
            dt,
            hz,
            speed,
            fc_sim::character_profile::standard().movement.recovery_s,
        );
    }

    pub(super) fn advance_with(&mut self, dt: f32, hz: f32, speed: f32, recovery_s: f32) {
        if dt <= 0. {
            return;
        }
        let dt = f64::from(dt);
        let target = f64::from((speed / 6.).clamp(0., 1.));
        let tau = if target > self.exertion {
            1.2
        } else {
            f64::from(recovery_s)
        };
        let change = (self.exertion - target) * (-dt / tau).exp_m1();
        let area = target * dt - tau * change;
        self.exertion += change;
        self.radians = (self.radians + TAU * (f64::from(hz) * dt + 0.30 * area)).rem_euclid(TAU);
    }

    pub(in crate::client) fn phase(self) -> f32 {
        self.radians as f32
    }

    pub(in crate::client) fn effort(self) -> f32 {
        self.exertion as f32
    }

    /// -1 at the end of expiration, +1 at full inspiration. Give the
    /// exhale longer to settle, with zero slope at both reversals.
    pub(in crate::client) fn wave(self) -> f32 {
        let t = self.phase() / std::f32::consts::TAU;
        let half = if t < 0.42 { t / 0.42 } else { (1. - t) / 0.58 };
        -(std::f32::consts::PI * half).cos()
    }

    /// Carry the stock with the breathing shoulder. Take the chest
    /// before acceleration or braking as neutral. As the sights rise,
    /// the arms counter some of that same turn about the heel. Use the
    /// drawn raise so moving, lowering into a reload and reversing all
    /// share the same blend, even when the input has already switched.
    pub(super) fn carry(
        self,
        f: &mut Figure,
        seconds: f32,
        seed: f32,
        pose: &crate::net::Pose,
        neutral: Quat,
    ) {
        self.apply(f, seconds, seed);
        let raised = (f.raise.y / crate::injury::AIM_RAISE.y).clamp(0., 1.);
        if raised == 0. || f.hold.is_some() || f.climbing || pose.rocket {
            return;
        }

        // Give the pitch spring full control during fast sweeps.
        let aligned = (1. - (pose.pitch - f.look).abs() / 0.15).clamp(0., 1.);
        let brace = raised * aligned * aligned * (3. - 2. * aligned);
        let heel = super::contact::stock(f);
        let at = f.arms.transform_point(heel);
        let undo = neutral * f.chest.rotation.inverse();
        f.arms.rotation = Quat::IDENTITY.slerp(undo, 0.65 * brace) * f.arms.rotation;

        // Pose carries recoil magnitude, not a second sight direction.
        // Compress the pocket along the stock without adding pitch or
        // a second oscillator. Both grips stay in the receiver frame.
        let give = (pose.recoil * 0.22).min(0.008) * raised;
        f.arms.translation = at + f.arms.rotation * (Vec3::Z * give - heel);
    }

    pub(super) fn apply(self, f: &mut Figure, seconds: f32, seed: f32) {
        // Keep the existing slow balance sway independent of breathing.
        // Rotate the chest and both shoulder sockets about the same pelvis.
        // The carried rifle inherits this once, after grip and aim IK.
        let still = 1. - 0.6 * f.prone;
        let sway = (std::f32::consts::TAU * 0.09 * seconds + 2.3 * seed).sin() * still;
        let pitch = -(0.009 + 0.012 * self.effort()) * self.wave() * still;
        let q = Quat::from_rotation_y(0.012 * sway)
            * Quat::from_rotation_z(0.006 * sway)
            * Quat::from_rotation_x(pitch);
        let pelvis = f.chest.translation;
        f.chest.rotation = q * f.chest.rotation;
        f.arms.translation = pelvis + q * (f.arms.translation - pelvis);
        f.arms.rotation = q * f.arms.rotation;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::injury::{IdleProfile, Rig};
    use crate::skeleton::{LOWERARM01_L, WRIST_L, solve};

    #[test]
    fn respiratory_phase_integrates_the_whole_frame_and_recovers_after_a_stop() {
        let seed = 41.406;
        let hz = IdleProfile::of(seed).breath_hz;
        let mut reference = Breath::new(seed);
        // A long wait makes an oscillator that multiplies the current
        // speed by time since startup jump at the first speed transition.
        reference.advance(3600., hz, 0.);
        let at_rest = reference;
        let mut fine = [at_rest; 4];
        for (second, speed) in [4.5; 6].into_iter().chain([0.; 16]).enumerate() {
            reference.advance(1., hz, speed);
            for (clock, fps) in fine.iter_mut().zip([24, 30, 60, 144]) {
                let dt = 1. / fps as f32;
                for _ in 0..fps {
                    let before = *clock;
                    clock.advance(dt, hz, speed);
                    let cycles = (clock.radians - before.radians).rem_euclid(TAU) / TAU;
                    let rate = cycles as f32 / dt;
                    assert!((hz - 1e-5..=hz + 0.2251).contains(&rate));
                    assert!((clock.wave() - before.wave()).abs() < 4. * dt);
                }
                assert!((clock.radians - reference.radians).abs() < 1e-5);
                assert!((clock.exertion - reference.exertion).abs() < 1e-6);
            }
            if second == 6 {
                assert!(reference.effort() > 0.5);
            }
        }
        assert!(reference.effort() < 0.01);
        let end = reference;
        reference.advance(0., hz, 4.5);
        assert_eq!(reference.phase(), end.phase());
        assert_eq!(reference.effort(), end.effort());
    }

    #[test]
    fn each_profile_recovers_on_its_own_clock() {
        let profiles = crate::client::Profiles::default();
        for p in &profiles.all {
            let hz = IdleProfile::draw(0.618, p.idle).breath_hz;
            let tau = p.movement.recovery_s;
            let mut clock = Breath::new(0.618);
            clock.advance_with(6., hz, 4.5, tau);
            let peak = clock.effort();
            let mut split = clock;
            clock.advance_with(tau, hz, 0., tau);
            for _ in 0..120 {
                split.advance_with(tau / 120., hz, 0., tau);
            }
            assert!((clock.effort() - peak / std::f32::consts::E).abs() < 1e-6);
            assert!((clock.phase() - split.phase()).abs() < 1e-5);
        }
    }

    #[test]
    fn breathing_carries_the_shoulder_and_rifle_once_through_a_stop_and_raise() {
        use super::super::{AimSpring, ArmJoint};
        let seed = 1.236;
        let mut breath = Breath::new(seed);
        let rig = Rig::new(1.75, 0., 0.);
        let mut peak = 0f32;
        for frame in 0..480 {
            let speed = if frame < 180 { 4.5 } else { 0. };
            let aim = ((frame as f32 - 200.) / 30.).clamp(0., 1.);
            let t = frame as f32 / 60.;
            breath.advance(1. / 60., IdleProfile::of(seed).breath_hz, speed);
            let mut plain = Figure::with_aim(&rig, t * 9., Vec3::NEG_Z * speed, 0., aim);
            let lag = AimSpring::default();
            lag.pose(&mut plain, 0.);
            let mut posed = plain;
            breath.apply(&mut posed, t, seed);
            let rotation = posed.chest.rotation * plain.chest.rotation.inverse();
            let pivot = plain.chest.translation;
            let carried = |p| pivot + rotation * (p - pivot);
            let gun = |f: &Figure| f.arms * ArmJoint::Rifle.pose(f);
            let muzzle = |f: &Figure| {
                gun(f).transform_point(super::super::muzzle_flash::THIRD_PERSON_OFFSET)
            };
            let movement = muzzle(&posed).distance(muzzle(&plain));
            peak = peak.max(movement);
            assert!(muzzle(&posed).distance(carried(muzzle(&plain))) < 0.0001);
            let a = solve(&plain.drivers());
            let b = solve(&posed.drivers());
            for i in [crate::skeleton::UPPERARM01_L, LOWERARM01_L, WRIST_L] {
                assert!(b[i].translation.distance(carried(a[i].translation)) < 0.0001);
            }
        }
        assert!(peak > 0.005 && peak < 0.035);
    }
}
