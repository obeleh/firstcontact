//! A partial powered rig. Track offsets from the current action so a moving
//! wrist, a reload and the next planted boot never rewind on recovery.
use super::*;
use crate::client::wounds::{FLINCH_DURATION, FlinchState};

#[derive(Default)]
struct Motor {
    offset: Vec3,
    velocity: Vec3,
}

impl Motor {
    // Exact critically damped step for a held target. Stiffness per unit
    // mass is w², damping 2w. A new target retains both position and speed.
    fn track(&mut self, goal: Vec3, w: f32, dt: f32) -> Vec3 {
        let decay = (-w * dt).exp();
        let delta = self.offset - goal;
        let c = self.velocity + delta * w;
        self.offset = goal + (delta + c * dt) * decay;
        self.velocity = (self.velocity - c * (w * dt)) * decay;
        self.offset
    }
}

#[derive(Default)]
pub(super) struct Reaction {
    trunk: Motor,
    shift: Motor,
    pelvis: Motor,
    hips: [Motor; 2],
    feet: [Motor; 2],
    neck: Motor,
    elbows: Motor,
    buckle: Motor,
    legs: Motor,
    trigger: Option<f32>,
    lever: Vec3,
    side: usize,
}

impl History {
    pub(in crate::client::kit) fn react(
        &mut self,
        hit: &FlinchState,
        followups: &[FlinchState],
        root: &Transform,
        f: &mut Figure,
        speed: f32,
        dt: f32,
    ) {
        // Queue entries survive recovery. Stop updating when the motors
        // have returned to the action, and discard them on a fatal cut.
        if self.reaction.is_none() && hit.elapsed >= FLINCH_DURATION {
            return;
        }
        let state = self.reaction.get_or_insert_with(Default::default);
        if state.trigger != Some(hit.last_trigger) {
            state.trigger = Some(hit.last_trigger);
            state.side = state.strike(hit, root, f);
            let at = root.rotation.inverse() * (hit.point - root.translation);
            state.lever = (at - f.chest.translation).clamp_length_max(0.65);
            if matches!(
                hit.region,
                Region::UpperArm | Region::Forearm | Region::Thigh | Region::Shin
            ) {
                state.lever.x = SIDES[state.side] * state.lever.x.abs().max(0.001);
            }
        }
        for round in followups {
            state.strike(round, root, f);
        }
        state.drive(hit, root, f, speed, dt.clamp(0., 0.1));
        if hit.elapsed >= FLINCH_DURATION && state.settled() {
            self.reaction = None;
        }
    }
}

impl Reaction {
    fn settled(&self) -> bool {
        [
            &self.trunk,
            &self.shift,
            &self.pelvis,
            &self.neck,
            &self.elbows,
            &self.buckle,
            &self.legs,
            &self.hips[0],
            &self.hips[1],
            &self.feet[0],
            &self.feet[1],
        ]
        .iter()
        .all(|m| m.offset.length_squared() < 1e-10 && m.velocity.length_squared() < 1e-7)
    }

    // Use the fatal contact query once per round, including boot and
    // glove shapes. Project its momentum onto the freedoms left by
    // the planted boot and two-handed grip. Never reset a motor offset.
    fn strike(&mut self, hit: &FlinchState, root: &Transform, f: &Figure) -> usize {
        let inv = root.rotation.inverse();
        let at = inv * (hit.point - root.translation);
        let dir = inv * hit.dir.normalize_or_zero();
        let b = spawn(f);
        let shapes = collision::shapes(&b, f.hold.is_some());
        let c = Collapse::with_impact(Some(hit.region), Some(dir), Vec3::ZERO, 0., 0).at_point(
            at,
            Vec3::ZERO,
            0.,
        );
        let (j, _, _) = c.strike(&b, &shapes);
        let impulse = b[j].impact_impulse(dir, at);
        // Share the load through the vest. The hips resist translation
        // and the trunk turns about the belt, not the bullet entry point.
        let belt = f.chest.translation;
        self.shift.velocity = (self.shift.velocity + impulse / b[CHEST].mass).clamp_length_max(0.8);
        let inertia = b[CHEST].mass * b[CHEST].com.length_squared();
        self.trunk.velocity =
            (self.trunk.velocity + (at - belt).cross(impulse) / inertia).clamp_length_max(3.);
        // Effective moment of inertia of the two links around their
        // constrained axis, including the offset of each mass centre.
        let kick = |start: usize, pivot: Vec3, axis: Vec3| {
            let mut inertia = 0.;
            for link in &b[start..start + 2] {
                let local = link.at.rotation.inverse() * axis;
                inertia += local.dot(link.inertia * local)
                    + link.mass * axis.cross(link.centre() - pivot).length_squared();
            }
            axis.dot((at - pivot).cross(impulse)) / inertia.max(0.01)
        };
        for i in 0..2 {
            if (ARM[i]..ARM[i] + 3).contains(&j) {
                let shoulder = b[ARM[i]].at.translation;
                let axis = (b[ARM[i] + 2].at.translation - shoulder).normalize_or_zero();
                self.elbows.velocity[i] =
                    (self.elbows.velocity[i] + kick(ARM[i], shoulder, axis)).clamp(-3., 3.);
                return i;
            }
            if (THIGH[i]..THIGH[i] + 3).contains(&j) {
                let ankle = b[THIGH[i] + 2].at.translation;
                let axis = f.boot(SIDES[i]) * Quat::from_rotation_y(SIDES[i] * 0.08) * Vec3::X;
                self.legs.velocity[i] =
                    (self.legs.velocity[i] + kick(THIGH[i], ankle, axis)).clamp(-1.5, 1.5);
                return i;
            }
        }
        usize::from(at.x >= belt.x)
    }

    fn drive(&mut self, hit: &FlinchState, root: &Transform, f: &mut Figure, speed: f32, dt: f32) {
        let hit = &FlinchState {
            point: root.transform_point(f.chest.translation + self.lever),
            ..*hit
        };
        let mut goal = *f;
        hit.apply(root, &mut goal);
        // The gait already transfers support. A second catch step there
        // would drag the stance foot and fight the next planted contact.
        if speed < 0.1 && !f.climbing {
            super::super::stagger(hit, root, &mut goal);
        }

        // A crouched knee is folded already. A running knee carries extension and
        // toe-off. Give at the hip around that knee without pulling the
        // planted shin forward or cutting across the next swing.
        let mut yield_angles = Vec3::ZERO;
        if (speed >= 0.1 || f.chest.translation.y < 0.68)
            && matches!(hit.region, Region::Thigh | Region::Shin)
        {
            goal.pelvis = f.pelvis;
            let mut shift = Vec3::ZERO;
            for i in 0..2 {
                let hip = f.thighs[i].at.translation;
                let knee = f.shins[i].at.translation;
                // As the stride reaches a run, the swing knee needs
                // its full angular budget. Take the blow through the
                // trunk over the injured leg instead.
                let give = 1. - super::super::ease((speed - 1.4) / 1.8);
                let yield_angle = (hip.y - goal.thighs[i].at.translation.y).clamp(0., 0.16);
                yield_angles[i] = yield_angle * give;
                let next = knee + Quat::from_rotation_x(yield_angle) * (hip - knee);
                goal.thighs[i] = f.thighs[i];
                shift += (next - hip) * 0.5;
            }
            goal.chest.translation = f.chest.translation + shift;
        }

        // A powered soldier resists the full stagger. Keep the
        // horizontal catch and weight transfer in proportion.
        let give = 0.5;
        // Cap the extra turn when the actor already leans over a held
        // prop. A catch step must not unwind the entire action in one hit.
        let turn = self.trunk.track(
            (goal.chest.rotation * f.chest.rotation.inverse())
                .to_scaled_axis()
                .clamp_length_max(0.30)
                * (0.55 + 0.45 * f.prone),
            34.,
            dt,
        );
        let shift = self.shift.track(
            (goal.chest.translation - f.chest.translation) * give,
            30.,
            dt,
        );
        let roll = self.pelvis.track(
            (goal.pelvis * f.pelvis.inverse()).to_scaled_axis() * give,
            30.,
            dt,
        );
        // The elbow pads and hips take the load in prone. Let the
        // shoulders recoil more across the ground than into it. Apply
        // the restraint to the motor output, including any momentum
        // carried down from a hit while crouching or a repeated shot.
        let brace = super::super::ease(f.prone / 0.18);
        let free = 1. - brace;
        let turn = turn.lerp(
            (turn * vec3(0.06, 0.10, 0.12)).clamp_length_max(0.022),
            brace,
        );
        // Steady the two-handed carry while transferring weight from
        // the knee to the elbows. Restore the prone recoil on landing.
        let support = super::super::ease((f.prone - 0.25) / 0.28)
            * (1. - super::super::ease((f.prone - 0.70) / 0.30));
        let turn = turn * (1. - support);
        let shift = shift * free;
        let roll = roll * free;
        let q = Quat::from_scaled_axis(turn);
        f.look += self.neck.track(Vec3::X * (goal.look - f.look), 32., dt).x;
        f.arms.translation =
            f.chest.translation + shift + q * (f.arms.translation - f.chest.translation);
        f.arms.rotation = q * f.arms.rotation;
        f.chest.translation += shift;
        f.chest.rotation = q * f.chest.rotation;
        // Pelvis rotation is relative to the chest. Let the spine take
        // the twist and protect an already extended rear hip.
        f.pelvis = Quat::from_scaled_axis(roll) * f.pelvis * q.inverse();

        // Swing the struck elbow about the shoulder-to-wrist axis.
        // This leaves both grips and the elbow's hinge angle unchanged.
        let mut twist = Vec3::ZERO;
        if matches!(hit.region, Region::UpperArm | Region::Forearm) {
            twist[self.side] = -SIDES[self.side] * 0.12 * hit.angle();
        }
        // The support glove is already near full pronation on the
        // sprint carry. Resist the extra swivel as the pace increases.
        let sprint = super::super::ease((speed - 1.4) / 1.8);
        let swivel = self.elbows.track(twist, 38., dt) * (1. - 0.65 * brace) * (1. - 0.45 * sprint);
        let buckle = self.buckle.track(yield_angles * give, 30., dt) * free;
        for (i, side) in SIDES.into_iter().enumerate() {
            let shoulder = f.shoulders[i];
            let wrist = skeleton::wrist(side, f.hands[i], f.hand_rotations()[i]);
            let axis = (wrist - shoulder).normalize_or_zero();
            f.elbows[i] =
                shoulder + Quat::from_scaled_axis(axis * swivel[i]) * (f.elbows[i] - shoulder);

            let start = f.thighs[i].at.translation;
            let foot = f.shins[i].end();
            let travel =
                self.hips[i].track((goal.thighs[i].at.translation - start) * give, 30., dt) * free;
            let mut step = self.feet[i].track(
                (goal.shins[i].end() - foot) * vec3(give, 0.75, give),
                30.,
                dt,
            );
            // A second impact can reverse a loaded step before the
            // authored return arc. Unweight the boot as it travels.
            let sweep = self.feet[i].velocity.xz().length();
            step.y = step.y.max(0.035 * super::super::ease(sweep / 1.2));
            step *= free;
            let pivot = f.shins[i].at.translation;
            let bent = pivot + Quat::from_rotation_x(buckle[i]) * (start - pivot);
            if travel.length_squared() + step.length_squared() < 1e-12 {
                if buckle[i].abs() > 1e-6 {
                    f.thighs[i] = Limb::between(bent, pivot);
                }
                continue;
            }
            let ankle = foot + step;
            let reach = f.thighs[i].length;
            let hip = ankle + (bent + travel - ankle).clamp_length_max(2. * reach);
            // Keep the live knee plane, including a turned or swinging leg.
            let pole = f.shins[i].at.translation - start.lerp(foot, 0.5);
            let knee = injury::knee(
                hip,
                ankle,
                f.thighs[i].length,
                pole.normalize_or(Vec3::NEG_Z),
            );
            // The stance boot is a hard contact. When the knee reaches
            // the ankle stop, take the remaining bend at the hip. Never
            // increase an existing gait overshoot on a loaded ankle.
            let toe = f.boot(side) * Quat::from_rotation_y(side * 0.08) * Vec3::NEG_Z;
            let up = (knee - ankle).normalize_or(Vec3::Y);
            let start_up = (f.shins[i].at.translation - foot).normalize_or(Vec3::Y);
            let old = toe.dot(start_up);
            let x = toe.dot(up).clamp(
                limits::ANKLE_PITCH.0.sin().min(old),
                limits::ANKLE_PITCH.1.sin().max(old),
            );
            let axis = up.reject_from_normalized(toe).normalize_or(Vec3::Y);
            let knee = ankle + (toe * x + axis * (1. - x * x).max(0.).sqrt()) * f.shins[i].length;
            let hip = knee + (hip - knee).normalize_or(Vec3::Y) * reach;
            f.thighs[i] = Limb::between(hip, knee);
            f.shins[i] = Limb::between(knee, ankle);
        }
        // Rotate both segments together about the loaded boot. A
        // running knee already uses its full hinge speed at toe-off.
        let recoil = self.legs.track(Vec3::ZERO, 30., dt) * free;
        for (i, side) in SIDES.into_iter().enumerate() {
            if recoil[i].abs() < 1e-6 {
                continue;
            }
            let hip = f.thighs[i].at.translation;
            let knee = f.shins[i].at.translation;
            let ankle = f.shins[i].end();
            let toe = f.boot(side) * Quat::from_rotation_y(side * 0.08) * Vec3::NEG_Z;
            let up = (knee - ankle).normalize_or(Vec3::Y);
            let pitch = toe.dot(up).clamp(-1., 1.).asin();
            let axis = toe.cross(up).normalize_or(Vec3::X);
            let bend = recoil[i].clamp(
                (pitch - limits::ANKLE_PITCH.1).min(0.),
                (pitch - limits::ANKLE_PITCH.0).max(0.),
            );
            // The rear leg may already be at full extension. Fade out
            // over the last few degrees rather than drive it past the stop.
            let thigh = (f.pelvis * f.chest.rotation).inverse() * (knee - hip);
            let flex = (-thigh.z).atan2(-thigh.y);
            let room = if bend < 0. {
                flex - limits::HIP_FLEX.0
            } else {
                limits::HIP_FLEX.1 - flex
            };
            // The stance foot can transmit the impulse. As it lifts
            // into a fast swing, leave the angular budget to the stride.
            let swing = ((ankle.z - 0.02) / 0.14).max((ankle.y - 0.29) / 0.08);
            let load = 1. - sprint * super::super::ease(swing);
            let q = Quat::from_axis_angle(axis, bend * load * super::super::ease(room / 0.10));
            let knee = ankle + q * (knee - ankle);
            f.thighs[i] = Limb::between(ankle + q * (hip - ankle), knee);
            f.shins[i] = Limb::between(knee, ankle);
        }
    }
}
