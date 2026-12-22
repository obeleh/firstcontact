//! Death collapse state for dummies and dead remote players.
//! Keeps joint articulation grounded on the station or last-living feet while
//! inherited momentum, knee buckle and roll decay to rest. The rig interpolates
//! into a prone lying pose so the body settles on the ground without clipping.

use crate::injury::{Health, Region, Rig};
use bevy::prelude::*;

const SETTLE_HEIGHT: f32 = 0.68;
const COM_LENGTH: f32 = 0.95;
const GRAVITY: f32 = 9.81;

// A collapsing figure. The parameterised fall ranges 0..1; angular motion uses a
// pendulum driven by gravity, the shot region picks the direction of roll and the
// amount of initial angular velocity, and residual walking velocity carries into a
// short ground slide.
pub struct Collapse {
    pub t: f32,
    pub fall: f32,
    pub fall_vel: f32,
    pub roll: f32,
    pub roll_vel: f32,
    pub slide: Vec3,
    pub slide_vel: Vec3,
    pub pitch_hint: f32,
    #[cfg(test)]
    pub region: Option<Region>,
}

impl Collapse {
    pub fn new(region: Option<Region>, prior_speed: Vec3, yaw: f32) -> Self {
        let (impulse, roll_omega, side) = match region {
            Some(Region::Head) => (1.1, 0.35, 1.),
            Some(Region::Chest) => (0.9, 0.2, 1.),
            Some(Region::Abdomen) => (0.75, 0., 1.),
            Some(Region::Pelvis) => (0.65, 0., 1.),
            Some(Region::Thigh) => (0.6, 0.9, 1.),
            Some(Region::Shin) => (0.55, 1.1, -1.),
            Some(Region::UpperArm) => (0.5, 0.6, 1.),
            Some(Region::Forearm) => (0.5, 0.4, -1.),
            None => (0.55, 0., 1.),
        };
        // Inherited movement slides a short distance on impact in body-local space.
        let local_motion = Quat::from_rotation_y(yaw).inverse() * prior_speed;
        let slide_vel =
            Vec3::new(local_motion.x * 0.35, 0., local_motion.z * 0.35).clamp_length_max(2.5);
        Self {
            t: 0.,
            fall: 0.,
            fall_vel: impulse,
            roll: 0.,
            roll_vel: roll_omega * side,
            slide: Vec3::ZERO,
            slide_vel,
            pitch_hint: 0.,
            #[cfg(test)]
            region,
        }
    }

    pub fn step(&mut self, dt: f32) {
        self.t += dt;
        let dt = dt.clamp(0., 1. / 30.);
        if dt <= 0. {
            return;
        }
        let steps = 2;
        let sub = dt / steps as f32;
        for _ in 0..steps {
            // Pendulum from the feet. Gravity accelerates the fall as the body tips.
            let theta = self.fall.clamp(0., 1.) * std::f32::consts::FRAC_PI_2;
            let alpha = (GRAVITY / COM_LENGTH) * theta.sin();
            self.fall_vel += alpha / std::f32::consts::FRAC_PI_2 * sub;
            self.fall_vel = self.fall_vel.clamp(-6., 6.);
            self.fall += self.fall_vel * sub;
            if self.fall >= 1. {
                self.fall = 1.;
                if self.fall_vel > 0.1 {
                    self.fall_vel = -self.fall_vel * 0.12;
                } else {
                    self.fall_vel *= (-sub * 14.).exp();
                }
            } else if self.fall < 0. {
                self.fall = 0.;
                self.fall_vel = self.fall_vel.max(0.);
            }
            // Roll damping — side tumble decays smoothly.
            self.roll += self.roll_vel * sub;
            self.roll *= (-sub * 1.2).exp();
            self.roll_vel *= (-sub * 3.4).exp();
            // Horizontal slide with ground friction.
            self.slide += self.slide_vel * sub;
            self.slide_vel *= (-sub * 4.8).exp();
            // A faint pitch overshoot peaks mid-fall and relaxes to zero.
            let hint_target = 0.35 * (4. * self.fall * (1. - self.fall)).max(0.);
            self.pitch_hint += (hint_target - self.pitch_hint) * (1. - (-sub * 6.).exp());
        }
        if self.fall_vel.abs() < 0.04 && (self.fall - 1.).abs() < 0.01 {
            self.fall = 1.;
            self.fall_vel = 0.;
        }
        if self.slide_vel.length_squared() < 1e-6 {
            self.slide_vel = Vec3::ZERO;
        }
        if self.roll_vel.abs() < 0.02 {
            self.roll_vel = 0.;
        }
    }

    pub fn settled(&self) -> bool {
        self.fall >= 0.999
            && self.fall_vel == 0.
            && self.slide_vel == Vec3::ZERO
            && self.roll_vel == 0.
    }

    pub fn progress(&self) -> f32 {
        let u = self.fall.clamp(0., 1.);
        u * u * (3. - 2. * u)
    }
}

// Blend from the standing or injured-standing rig into a fully prone rig as the
// collapse progresses. The prone rig already encodes feet near the ground so the
// body does not clip.
pub fn collapsed_rig(h: Health, c: &Collapse) -> Rig {
    let base_height = if h.legs > 0 { 1.25 } else { 1.75 };
    let base_drop = 0.42 * h.arms.min(2) as f32;
    let p = c.progress();
    let height = base_height + (SETTLE_HEIGHT - base_height) * p;
    // Arms slump outwards as the body folds forward.
    let drop_target = 0.62;
    let drop = base_drop + (drop_target - base_drop) * p;
    // The roll bleeds into a mild lean so the torso lists sideways briefly.
    let lean = (c.roll * 0.18).clamp(-0.26, 0.26);
    Rig::new(height, lean, drop)
}

// A modest, non-clipping root adjustment. The pitch_hint tips the body briefly to
// sell the stumble, retreating to zero as the rig takes over the prone pose. A
// small progressive lift lets the settled knee bend clear the ground.
pub fn root_adjust(c: &Collapse, base: Transform) -> Transform {
    let mut root = base;
    let p = c.progress();
    let slide = Vec3::new(c.slide.x, 0., c.slide.z);
    let slide_scale = (1. - p).max(0.35);
    let pitch_q = Quat::from_rotation_x(c.pitch_hint);
    let roll_q = Quat::from_rotation_z((c.roll * 0.12).clamp(-0.18, 0.18));
    let lift = Vec3::Y * 0.045 * p;
    root.translation += root.rotation * (slide * slide_scale) + lift;
    root.rotation *= pitch_q * roll_q;
    root
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pendulum_reaches_ground_within_two_seconds() {
        let mut c = Collapse::new(Some(Region::Chest), Vec3::ZERO, 0.);
        let mut ticks = 0;
        while !c.settled() && ticks < 300 {
            c.step(1. / 64.);
            ticks += 1;
        }
        assert!(
            c.settled(),
            "did not settle in {ticks} ticks, fall={}",
            c.fall
        );
        assert!(ticks as f32 / 64. < 2.5, "settle too slow: {ticks} ticks");
    }

    #[test]
    fn side_hit_induces_roll_then_decays() {
        let mut c = Collapse::new(Some(Region::Thigh), Vec3::ZERO, 0.);
        let mut peak = 0_f32;
        for _ in 0..40 {
            c.step(1. / 64.);
            peak = peak.max(c.roll.abs());
        }
        assert!(peak > 0.05, "no roll developed: peak={peak}");
        for _ in 0..200 {
            c.step(1. / 64.);
        }
        assert!(c.roll.abs() < 0.05, "roll did not settle: roll={}", c.roll);
        assert_eq!(c.roll_vel, 0.);
    }

    #[test]
    fn prior_momentum_produces_bounded_slide_then_rest() {
        let mut c = Collapse::new(Some(Region::Abdomen), Vec3::new(0., 0., 3.8), 0.);
        for _ in 0..40 {
            c.step(1. / 64.);
        }
        assert!(c.slide.length() > 0.02, "no slide accumulated");
        assert!(c.slide.length() < 1.0, "slide out of bounds: {:?}", c.slide);
        for _ in 0..400 {
            c.step(1. / 64.);
        }
        assert_eq!(c.slide_vel, Vec3::ZERO);
    }

    #[test]
    fn collapsed_rig_settles_above_ground_at_rest() {
        let h = Health::default();
        let mut c = Collapse::new(Some(Region::Chest), Vec3::ZERO, 0.);
        for _ in 0..256 {
            c.step(1. / 64.);
        }
        assert!(c.settled());
        let base = Transform::IDENTITY;
        let root = root_adjust(&c, base);
        let rig = collapsed_rig(h, &c);
        for side in [-1., 1.] {
            let [hip, knee, foot] = rig.leg(side, 0., Vec3::ZERO);
            for local in [hip, knee, foot, rig.chest.translation] {
                let world = root.transform_point(local);
                assert!(world.y >= -0.005, "joint underground: {world:?}");
            }
        }
    }
}
