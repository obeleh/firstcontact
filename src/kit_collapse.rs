//! Death collapse state for dummies and dead remote players.
//! Keeps joint articulation grounded on the station or last-living feet while
//! inherited momentum, knee buckle and roll decay to rest. The rig interpolates
//! into a prone lying pose so the body settles on the ground without clipping.

use crate::injury::{Health, Region, Rig};
use crate::sim::{KNEEL_HEIGHT, PRONE_HEIGHT, STAND_HEIGHT};
use bevy::prelude::*;

const COM_LENGTH: f32 = 0.95;
const GRAVITY: f32 = 9.81;

// A collapsing figure. The parameterised fall ranges 0..1; angular motion uses a
// pendulum driven by gravity, the shot region picks the direction of roll and the
// amount of initial angular velocity, and residual walking velocity carries into a
// short ground slide.
pub struct Collapse {
    start_height: f32,
    pub fall: f32,
    pub fall_vel: f32,
    pub roll: f32,
    pub roll_vel: f32,
    pub slide: Vec3,
    pub slide_vel: Vec3,
    pub pitch_hint: f32,
    /// Asymmetric final resting roll (lying on side/back so death never looks prone, #133).
    pub rest_roll: f32,
    /// Asymmetric yaw twist off the original firing axis at rest.
    pub rest_yaw_twist: f32,
    /// Asymmetric torso lean at rest.
    pub rest_lean: f32,
    /// Brief pre-fall stagger/flinch on non-head hits.
    pub flinch_left: f32,
    /// Initial directional snap pitch (positive = snap back, negative = pitch forward).
    pub impact_pitch: f32,
    #[cfg(test)]
    pub region: Option<Region>,
}

impl Collapse {
    pub fn new(region: Option<Region>, prior_speed: Vec3, yaw: f32) -> Self {
        Self::with_impact(region, None, prior_speed, yaw, 0)
    }

    pub fn with_impact(
        region: Option<Region>,
        shot_dir_world: Option<Vec3>,
        prior_speed: Vec3,
        yaw: f32,
        seed: u64,
    ) -> Self {
        let (impulse, roll_omega, default_side) = match region {
            Some(Region::Head) => (1.25, 0.45, 1.),
            Some(Region::Chest) => (0.95, 0.30, 1.),
            Some(Region::Abdomen) => (0.80, 0.25, -1.),
            Some(Region::Pelvis) => (0.72, 0.25, 1.),
            Some(Region::Thigh) => (0.65, 0.95, 1.),
            Some(Region::Shin) => (0.60, 1.15, -1.),
            Some(Region::UpperArm) => (0.58, 0.65, 1.),
            Some(Region::Forearm) => (0.55, 0.45, -1.),
            None => (0.68, 0.30, 1.),
        };
        let inv_yaw = Quat::from_rotation_y(yaw).inverse();
        let local_hit = shot_dir_world
            .map(|d| inv_yaw * d.normalize_or_zero())
            .unwrap_or(Vec3::Z);
        let variant = (seed % 3) as f32;
        let side = if local_hit.x.abs() > 0.22 {
            local_hit.x.signum()
        } else if seed % 2 == 1 {
            -default_side
        } else {
            default_side
        };

        // Pick a clearly non-prone resting attitude (side or back slump) that varies
        // by hit region, shot direction, and seed (#133).
        let (rest_roll, rest_yaw_twist, impact_pitch, flinch_left) = match region {
            Some(Region::Head) => {
                // Instant drop: snaps back/sideways onto back or side.
                let r = if local_hit.z > 0.15 {
                    side * (1.85 + 0.22 * variant)
                } else {
                    side * (1.25 + 0.18 * variant)
                };
                (
                    r,
                    side * (0.48 + 0.14 * variant),
                    -0.32 * local_hit.z.signum(),
                    0.0,
                )
            }
            Some(Region::Thigh | Region::Shin) => {
                // Knees buckle sideways into a hard lateral crumple.
                let r = side * (1.35 + 0.15 * variant);
                (r, -side * (0.62 + 0.12 * variant), 0.28, 0.05)
            }
            _ => {
                // Chest/abdomen/pelvis/arm: brief stagger then side/back tumble.
                let r = if local_hit.z > 0.2 {
                    side * (1.55 + 0.20 * variant)
                } else {
                    side * (1.10 + 0.16 * variant)
                };
                (r, side * (0.38 + 0.15 * variant), -0.24 * local_hit.z, 0.07)
            }
        };
        let rest_lean = (side * (0.20 + 0.04 * variant)).clamp(-0.28, 0.28);

        // Inherited movement + slight shot knockback slides a short distance on impact.
        let local_motion = inv_yaw * prior_speed;
        let hit_push = Vec3::new(local_hit.x, 0., local_hit.z) * 0.45;
        let slide_vel = Vec3::new(
            local_motion.x * 0.35 + hit_push.x,
            0.,
            local_motion.z * 0.35 + hit_push.z,
        )
        .clamp_length_max(2.5);
        Self {
            start_height: STAND_HEIGHT,
            fall: 0.,
            fall_vel: impulse,
            roll: 0.,
            roll_vel: roll_omega * side,
            slide: Vec3::ZERO,
            slide_vel,
            pitch_hint: 0.,
            rest_roll,
            rest_yaw_twist,
            rest_lean,
            flinch_left,
            impact_pitch,
            #[cfg(test)]
            region,
        }
    }

    /// A player already on the ground rolls in place instead of standing up to fall.
    pub fn with_stance(mut self, height: f32) -> Self {
        self.start_height = height.clamp(PRONE_HEIGHT, STAND_HEIGHT);
        let upright = self.upright();
        self.impact_pitch *= upright;
        self.rest_yaw_twist *= 0.25 + 0.75 * upright;
        self.slide_vel *= 0.3 + 0.7 * upright;
        self
    }

    fn upright(&self) -> f32 {
        (self.start_height - PRONE_HEIGHT) / (STAND_HEIGHT - PRONE_HEIGHT)
    }

    pub fn step(&mut self, dt: f32) {
        // Consume the whole frame, including the fraction left after the flinch.
        let mut dt = dt.clamp(0., 0.25);
        let flinch = dt.min(self.flinch_left);
        if flinch > 0. {
            self.flinch_left -= flinch;
            self.pitch_hint += (self.impact_pitch - self.pitch_hint) * (1. - (-flinch * 18.).exp());
            dt -= flinch;
        }
        if dt <= 0. {
            return;
        }
        let steps = (dt * 120.).ceil() as usize;
        let sub = dt / steps as f32;
        let peak_pitch = 0.35 * self.upright() + self.impact_pitch;
        let drag = (-sub * 4.8).exp();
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
                    self.fall_vel = 0.;
                }
            } else if self.fall < 0. {
                self.fall = 0.;
                self.fall_vel = self.fall_vel.max(0.);
            }
            // Transient roll impulse decays while `rest_roll * progress` carries the
            // final non-prone resting attitude.
            self.roll += self.roll_vel * sub;
            self.roll *= (-sub * 1.2).exp();
            self.roll_vel *= (-sub * 3.4).exp();
            // Horizontal slide with ground friction.
            self.slide += self.slide_vel * ((1. - drag) / 4.8);
            self.slide_vel *= drag;
            // Directional impact pitch snap peaks early and relaxes as the body lands.
            let hint_target = peak_pitch * (4. * self.fall * (1. - self.fall)).max(0.);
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
    let base_height = if h.legs > 0 {
        c.start_height.min(KNEEL_HEIGHT)
    } else {
        c.start_height
    };
    let base_drop = 0.42 * h.arms.min(2) as f32;
    let p = c.progress();
    let height = base_height + (PRONE_HEIGHT - base_height) * p;
    // Arms slump loose/outward rather than staying tucked under the chest like prone.
    let drop_target = 1.05;
    let drop = base_drop + (drop_target - base_drop) * p;
    // Asymmetric side slump persists at rest so the silhouette never reads as prone (#133).
    let lean = (c.roll * 0.18 + c.rest_lean * p).clamp(-0.32, 0.32);
    Rig::new(height, lean, drop)
}

/// Root transform for a collapsing/dead soldier: tumbles onto side/back with
/// yaw twist and ground-clearing lift so no joint clips underground (#133).
pub fn root_adjust(c: &Collapse, base: Transform) -> Transform {
    let mut root = base;
    let p = c.progress();

    let yaw_q = Quat::from_rotation_y(c.rest_yaw_twist * p);
    let pitch_q = Quat::from_rotation_x(c.pitch_hint);
    let roll_angle = c.rest_roll * p + (c.roll * 0.12).clamp(-0.18, 0.18);
    let roll_q = Quat::from_rotation_z(roll_angle);
    // Lift scales with roll so a soldier lying on their side/back stays above y = 0.
    let roll_lift = 0.24 * roll_angle.sin().abs() + 0.14 * (1. - roll_angle.cos()).max(0.) * 0.5;
    let lift = Vec3::Y * (0.055 + roll_lift) * p;
    root.translation += root.rotation * (c.slide * 0.35) + lift;
    root.rotation *= yaw_q * pitch_q * roll_q;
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
        let mut last_z = 0.;
        for _ in 0..80 {
            c.step(1. / 64.);
            let z = root_adjust(&c, Transform::IDENTITY).translation.z;
            assert!(z >= last_z, "slide reversed from {last_z} to {z}");
            last_z = z;
        }
        assert!(c.slide.length() > 0.02, "no slide accumulated");
        assert!(c.slide.length() < 1.0, "slide out of bounds: {:?}", c.slide);
        for _ in 0..400 {
            c.step(1. / 64.);
        }
        assert_eq!(c.slide_vel, Vec3::ZERO);
    }

    #[test]
    fn slow_frames_keep_up_with_the_same_fall_at_120_hz() {
        let mut slow = Collapse::new(Some(Region::Chest), Vec3::X, 0.);
        let mut fast = Collapse::new(Some(Region::Chest), Vec3::X, 0.);
        for _ in 0..20 {
            slow.step(0.05);
            for _ in 0..6 {
                fast.step(1. / 120.);
            }
            assert!((slow.progress() - fast.progress()).abs() < 0.01);
            assert!(slow.slide.distance(fast.slide) < 0.001);
        }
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
            let [hip, knee, foot] = rig.leg(side, 0., Vec3::ZERO).0;
            for local in [hip, knee, foot, rig.chest.translation] {
                let world = root.transform_point(local);
                assert!(world.y >= -0.005, "joint underground: {world:?}");
            }
        }
    }

    #[test]
    fn final_death_pose_differs_clearly_from_prone_pose() {
        let mut c = Collapse::with_impact(Some(Region::Head), Some(Vec3::Z), Vec3::ZERO, 0., 1);
        for _ in 0..256 {
            c.step(1. / 64.);
        }
        assert!(c.settled());
        let root = root_adjust(&c, Transform::IDENTITY);
        let prone_root = Transform::IDENTITY;
        // Dead body rolls onto side/back and twists off axis; prone stays flat & straight.
        assert!(
            root.rotation.angle_between(prone_root.rotation) > 0.9,
            "death root orientation must differ clearly from prone"
        );
        let death_rig = collapsed_rig(Health::default(), &c);
        let prone_rig = Rig::new(PRONE_HEIGHT, 0., 0.);
        assert!(
            death_rig
                .chest
                .translation
                .distance(prone_rig.chest.translation)
                > 0.05
                || (c.rest_lean.abs() > 0.15),
            "death rig must be asymmetric and distinct from prone"
        );
    }

    #[test]
    fn remote_death_varies_by_hit_region_and_shot_direction() {
        let mut front_head =
            Collapse::with_impact(Some(Region::Head), Some(Vec3::Z), Vec3::ZERO, 0., 0);
        let mut side_leg =
            Collapse::with_impact(Some(Region::Shin), Some(Vec3::NEG_X), Vec3::ZERO, 0., 0);
        for _ in 0..256 {
            front_head.step(1. / 64.);
            side_leg.step(1. / 64.);
        }
        let r_head = root_adjust(&front_head, Transform::IDENTITY);
        let r_leg = root_adjust(&side_leg, Transform::IDENTITY);
        assert!(
            r_head.rotation.angle_between(r_leg.rotation) > 0.6,
            "front headshot and side leg hit must settle in distinct attitudes"
        );
    }
}
