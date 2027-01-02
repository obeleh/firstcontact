//! Draw-time attachments at the last live sample. All transforms start in
//! the death island's frame, not the pelvis frame that moves during a fall.
use super::*;
use crate::client::{
    frag,
    kit::{ArmJoint, Handling, actions},
};

#[derive(Default)]
pub(super) struct Props {
    // When the free link is the binoculars the rifle is already slung.
    stowed: Option<Transform>,
    magazine: Option<Magazine>,
    held: Option<(frag::Held, Drop)>,
}

enum Magazine {
    Pouch(Transform),
    Loose(Drop),
}

struct Drop {
    at: Transform,
    velocity: Vec3,
    spin: Vec3,
    half: f32,
    resting: bool,
}

fn relative(parent: Transform, at: Transform) -> Transform {
    let inv = parent.rotation.inverse();
    Transform::from_translation(inv * (at.translation - parent.translation))
        .with_rotation(inv * at.rotation)
}

impl Drop {
    fn new(at: Transform, speed: Vec3, previous: Option<(Transform, f32, f32)>, half: f32) -> Self {
        let mut velocity = speed;
        let mut spin = Vec3::ZERO;
        if let Some((old, turn, dt)) = previous.filter(|p| (0.001..=0.15).contains(&p.2)) {
            let rotate = Quat::from_rotation_y(turn);
            velocity += ((at.translation - rotate * old.translation) / dt).clamp_length_max(8.);
            spin = ((at.rotation * (rotate * old.rotation).inverse()).to_scaled_axis() / dt)
                .clamp_length_max(12.);
        }
        Self {
            at,
            velocity,
            spin,
            half,
            resting: false,
        }
    }

    fn step(&mut self, map: &Range, base: Transform, dt: f32) {
        if self.resting {
            return;
        }
        let old = self.at.translation;
        self.at.translation += (self.velocity - Vec3::Y * (4.905 * dt)) * dt;
        self.velocity.y -= 9.81 * dt;
        self.at.rotation = (Quat::from_scaled_axis(self.spin * dt) * self.at.rotation).normalize();
        // Sweep to the lower end of the magazine or grenade. A released
        // prop can finish falling after the body comes to rest.
        let depth = 0.045 + self.half * (self.at.rotation * Vec3::Y).y.max(0.);
        let from = self.at.translation.with_y(old.y.max(self.at.translation.y));
        let reach = from.y - self.at.translation.y + depth;
        if let Some(hit) = map.ray(base.transform_point(from), Vec3::NEG_Y, reach) {
            self.at.translation.y = hit.point.y - base.translation.y + depth;
            self.resting = true;
        }
    }
}

impl Props {
    pub(super) fn take(
        island: &mut Island,
        f: &Figure,
        h: Handling,
        held: Option<(frag::Held, Transform)>,
        speed: Vec3,
        previous: Option<(Figure, f32, f32)>,
    ) -> Self {
        let chest = island.links[CHEST].at;
        let mut props = Self::default();
        if f.hold.is_some() {
            if f.prone <= 0.5 {
                props.stowed = Some(relative(chest, f.arms * ArmJoint::Rifle.pose(f)));
            }
        } else if h.draw > 0. {
            for grip in &mut island.grips {
                grip.broken = true
            }
        } else {
            // A hand in transit cannot apply a force at a fictitious
            // socket metres away from the receiver.
            island.grips[0].broken |= injury::reload_phases(h.reload).0 > 0.1;
            island.grips[1].broken |= h.bolt > 0. && h.release < 1.;
        }
        if h.reload > 0. {
            if f.prone <= 0.5 && (actions::DROP..=actions::TAKE).contains(&h.reload) {
                let mut parked = *f;
                parked.reload = actions::TAKE;
                props.magazine = Some(Magazine::Pouch(relative(
                    chest,
                    f.arms * actions::pouch(&parked),
                )));
            } else {
                let magazine = |pose: &Figure| pose.arms * actions::magazine(pose);
                let at = magazine(f);
                let well = (f.arms * ArmJoint::Rifle.pose(f)).transform_point(RIFLE + injury::MAG);
                if at.translation.distance(well) > 0.001 {
                    // A change across DROP is a change of magazine.
                    let old = previous
                        .filter(|(p, _, _)| {
                            f.prone > 0.5
                                || (p.reload < actions::DROP) == (f.reload < actions::DROP)
                        })
                        .map(|(p, r, t)| (magazine(&p), r, t));
                    props.magazine = Some(Magazine::Loose(Drop::new(at, speed, old, 0.135)));
                }
            }
        }
        if let Some((item, mount)) = held {
            let at = |pose: &Figure| pose.arms * ArmJoint::GripHand.pose(pose) * mount;
            let old = previous.map(|(p, r, t)| (at(&p), r, t));
            props.held = Some((item, Drop::new(at(f), speed, old, 0.)));
        }
        props
    }

    pub(super) fn step(&mut self, map: &Range, base: Transform, dt: f32) {
        if let Some(Magazine::Loose(drop)) = &mut self.magazine {
            drop.step(map, base, dt);
        }
        if let Some((_, drop)) = &mut self.held {
            drop.step(map, base, dt);
        }
    }
}

impl Collapse {
    pub(in crate::client::kit) fn stowed(&self) -> Option<Transform> {
        self.island.as_ref()?.props.stowed
    }

    pub(in crate::client::kit) fn magazine(&self) -> Option<Transform> {
        let island = self.island.as_ref()?;
        // The dead arms frame is the chest frame.
        match &island.props.magazine {
            Some(Magazine::Pouch(at)) => Some(*at),
            Some(Magazine::Loose(drop)) => Some(relative(island.links[CHEST].at, drop.at)),
            None => self
                .stowed()
                .map(|mount| mount * Transform::from_translation(RIFLE + injury::MAG)),
        }
    }

    pub(in crate::client::kit) fn held(&self, f: &Figure) -> Option<(frag::Held, Transform)> {
        let island = self.island.as_ref()?;
        let (item, drop) = island.props.held.as_ref()?;
        let hand = island.links[CHEST].at * ArmJoint::GripHand.pose(f);
        Some((*item, relative(hand, drop.at)))
    }
}
