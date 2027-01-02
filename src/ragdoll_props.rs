//! Draw-time attachments at the last live sample. All transforms start in
//! the death island's frame, not the pelvis frame that moves during a fall.
use super::*;
use crate::client::{
    frag,
    kit::{ArmJoint, Handling, actions},
    rocket_launcher::{Launcher, Round},
};

#[derive(Default)]
pub(super) struct Props {
    // When the free link is the binoculars the rifle is already slung.
    stowed: Option<Transform>,
    magazine: Option<Magazine>,
    launcher: Option<Case>,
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
    shape: LooseShape,
    resting: bool,
}

fn relative(parent: Transform, at: Transform) -> Transform {
    let inv = parent.rotation.inverse();
    Transform::from_translation(inv * (at.translation - parent.translation))
        .with_rotation(inv * at.rotation)
}

fn momentum(at: Transform, speed: Vec3, previous: Option<(Transform, f32, f32)>) -> (Vec3, Vec3) {
    let mut velocity = speed;
    let mut spin = Vec3::ZERO;
    if let Some((old, turn, dt)) = previous.filter(|p| (0.001..=0.15).contains(&p.2)) {
        let rotate = Quat::from_rotation_y(turn);
        velocity += ((at.translation - rotate * old.translation) / dt).clamp_length_max(8.);
        spin = ((at.rotation * (rotate * old.rotation).inverse()).to_scaled_axis() / dt)
            .clamp_length_max(12.);
    }
    (velocity, spin)
}

impl Drop {
    fn new(
        at: Transform,
        speed: Vec3,
        previous: Option<(Transform, f32, f32)>,
        shape: LooseShape,
    ) -> Self {
        let (velocity, spin) = momentum(at, speed, previous);
        Self {
            at,
            velocity,
            spin,
            shape,
            resting: false,
        }
    }

    fn depth(&self) -> f32 {
        match self.shape {
            LooseShape::Handheld(half) => 0.045 + half * (self.at.rotation * Vec3::Y).y.max(0.),
            LooseShape::Case => 0.073 + 0.292 * (self.at.rotation * Vec3::Z).y.abs(),
        }
    }

    fn step(&mut self, map: &Range, base: Transform, dt: f32) {
        // Loose items can land outside the sleeping rig's envelope.
        // Check their support independently, at the same landing point.
        if self.resting {
            let from = base.transform_point(self.at.translation);
            let depth = self.depth();
            if let Some(hit) = map.ray(from, Vec3::NEG_Y, depth + 0.0001)
                && (hit.point.y + depth - from.y).abs() < 0.0001
            {
                return;
            }
            self.resting = false;
        }
        let old = self.at.translation;
        self.at.translation += (self.velocity - Vec3::Y * (4.905 * dt)) * dt;
        self.velocity.y -= 9.81 * dt;
        self.at.rotation = (Quat::from_scaled_axis(self.spin * dt) * self.at.rotation).normalize();
        // Sweep to the lower end of the magazine or grenade. A released
        // prop can finish falling after the body comes to rest.
        let depth = self.depth();
        let from = self.at.translation.with_y(old.y.max(self.at.translation.y));
        let reach = from.y - self.at.translation.y + depth;
        if let Some(hit) = map.ray(base.transform_point(from), Vec3::NEG_Y, reach) {
            self.at.translation.y = hit.point.y - base.translation.y + depth;
            self.velocity = Vec3::ZERO;
            self.spin = Vec3::ZERO;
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
                    props.magazine = Some(Magazine::Loose(Drop::new(
                        at,
                        speed,
                        old,
                        LooseShape::Handheld(0.135),
                    )));
                }
            }
        }
        if let Some((item, mount)) = held {
            let at = |pose: &Figure| pose.arms * ArmJoint::GripHand.pose(pose) * mount;
            let old = previous.map(|(p, r, t)| (at(&p), r, t));
            props.held = Some((item, Drop::new(at(f), speed, old, LooseShape::Handheld(0.))));
        }
        props
    }

    pub(super) fn launcher(&self) -> bool {
        self.launcher.is_some()
    }

    pub(super) fn step(&mut self, map: &Range, base: Transform, dt: f32) {
        if let Some(Case::Loose(drop)) = &mut self.launcher {
            drop.step(map, base, dt);
        }
        if let Some(Magazine::Loose(drop)) = &mut self.magazine {
            drop.step(map, base, dt);
        }
        if let Some((_, drop)) = &mut self.held {
            drop.step(map, base, dt);
        }
    }
}

impl Collapse {
    pub(in crate::client::kit) fn has_launcher(&self) -> bool {
        self.island.as_ref().is_some_and(|i| i.props.launcher())
    }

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

// The launcher and round are posed independently of Handling. Capture
// the actual two mounts after the inventory systems run, while the
// round can still be absent, sliding out, or turning in the latch.
#[derive(Clone, Copy)]
struct Mounts {
    tube: Transform,
    case: Option<Transform>,
}

pub(super) struct LauncherHistory {
    last: Mounts,
    previous: Option<Mounts>,
}

enum Case {
    Absent,
    Latched(Transform),
    Loose(Drop),
}

enum LooseShape {
    Handheld(f32),
    Case,
}

// make-rocket-launcher.py places the disposable case along local Z,
// from the latch at 0.12 to the bumper at 0.705 m.
const CASE_CENTRE: Vec3 = vec3(0., 0., 0.4125);

impl LauncherHistory {
    pub(super) fn release(
        self,
        island: &mut Island,
        speed: Vec3,
        previous: Option<(Figure, f32, f32)>,
    ) -> Props {
        let Mounts { tube, case } = self.last;
        let old = self
            .previous
            .zip(previous)
            .map(|(mounts, (_, yaw, dt))| (mounts, yaw, dt));
        let centre = |at: Transform, offset| at * Transform::from_translation(offset);
        let case = match case {
            None => Case::Absent,
            Some(at) if at.translation.length() < 0.001 => Case::Latched(at),
            Some(at) => {
                let pose = |tube, at| centre(tube * at, CASE_CENTRE);
                let prior = old.and_then(|(m, yaw, dt)| Some((pose(m.tube, m.case?), yaw, dt)));
                Case::Loose(Drop::new(pose(tube, at), speed, prior, LooseShape::Case))
            }
        };
        // One free link, replacing the hidden rifle. Start its centre
        // of mass with the same motion as the last two live samples.
        let latched = matches!(case, Case::Latched(_));
        let (mass, com, length) = if latched {
            (6., Vec3::ZERO, 1.28)
        } else {
            (4., Vec3::NEG_Z * 0.22, 0.70)
        };
        let prior = old.map(|(m, yaw, dt)| (centre(m.tube, com), yaw, dt));
        let (velocity, spin) = momentum(centre(tube, com), speed, prior);
        let mut link = Link::new(
            Joint::Free,
            GUN,
            Vec3::ZERO,
            Vec3::ZERO,
            mass,
            com,
            vec3(0.15, 0.20, length),
        );
        link.at = tube;
        link.body.linear_velocity = velocity;
        link.body.angular_velocity = spin;
        island.links[GUN] = link;
        island.shapes.retain(|s| s.link != GUN);
        let mut add = |a, b, r| island.shapes.push(Shape::new(GUN, a, b, r));
        add(Vec3::NEG_Z * 0.52, Vec3::Z * 0.065, 0.056);
        add(vec3(0., -0.145, -0.20), vec3(0., -0.145, -0.40), 0.031);
        add(
            vec3(-0.098, 0.062, -0.10),
            vec3(-0.098, 0.062, -0.29),
            0.036,
        );
        if latched {
            add(Vec3::Z * 0.17, Vec3::Z * 0.634, 0.072);
        }
        // Do not bind the changing hand to an empty socket.
        for (i, grip) in island.grips.iter_mut().enumerate() {
            let palm = island.links[ARM[i] + 2].centre();
            grip.socket = tube.rotation.inverse() * (palm - tube.translation);
            let handle = vec3(0., -0.115, if i == 0 { -0.4 } else { -0.2 });
            grip.broken = grip.socket.distance(handle) > 0.12;
        }
        Props {
            launcher: Some(case),
            ..default()
        }
    }
}

// Only soldier tubes have a Joint::Arms parent. In particular this
// never changes the inventory or the first-person view model.
#[allow(clippy::type_complexity)]
pub(in crate::client::kit) fn launchers(
    mut tubes: Query<(&ChildOf, &Children, &mut Transform, &mut Visibility), With<Launcher>>,
    mut rounds: Query<(&mut Transform, &mut Visibility), (With<Round>, Without<Launcher>)>,
    arms: Query<&ChildOf, With<kit::Joint>>,
    mut remotes: Query<&mut kit::Remote>,
    mut shadows: Query<&mut kit::LocalShadowBody>,
) {
    for (parent, children, mut tube, mut visible) in &mut tubes {
        let Ok(body) = arms.get(parent.parent()) else {
            continue;
        };
        let (history, fall) = if let Ok(actor) = remotes.get_mut(body.parent()) {
            let a = actor.into_inner();
            (&mut a.motion, &a.collapse)
        } else if let Ok(actor) = shadows.get_mut(body.parent()) {
            let a = actor.into_inner();
            (&mut a.motion, &a.collapse)
        } else {
            continue;
        };
        let Some(id) = children.iter().find(|id| rounds.contains(*id)) else {
            continue;
        };
        let Ok((mut round, mut shown)) = rounds.get_mut(id) else {
            continue;
        };
        if let Some(c) = fall {
            let Some(island) = &c.island else { continue };
            let Some(case) = &island.props.launcher else {
                continue;
            };
            let at = island.links[GUN].at;
            *tube = relative(island.links[CHEST].at, at);
            *visible = Visibility::Inherited;
            let pose = match case {
                Case::Absent => None,
                Case::Latched(mount) => Some(*mount),
                Case::Loose(drop) => Some(relative(
                    at,
                    drop.at * Transform::from_translation(-CASE_CENTRE),
                )),
            };
            *shown = if let Some(pose) = pose {
                *round = pose;
                Visibility::Inherited
            } else {
                Visibility::Hidden
            };
        } else {
            let previous = history.launcher.take().map(|h| h.last);
            if *visible != Visibility::Hidden
                && let Some((f, _)) = &history.last
            {
                let last = Mounts {
                    tube: f.arms * *tube,
                    case: (*shown != Visibility::Hidden).then_some(*round),
                };
                history.launcher = Some(LauncherHistory { last, previous });
            }
        }
    }
}

#[test]
fn released_props_follow_a_removed_support_without_replaying_their_launch() {
    let mut m = Range::default();
    m.block("floor", vec3(0., -0.1, 0.), vec3(8., 0.2, 8.), 0);
    m.block("deck", vec3(0., 0.5, 0.), vec3(4., 0.2, 4.), 0);
    for shape in [
        LooseShape::Case,
        LooseShape::Handheld(0.),
        LooseShape::Handheld(0.135),
    ] {
        let mut item = Drop::new(Transform::from_xyz(0., 1., 0.), Vec3::X, None, shape);
        for removed in [false, true] {
            m.solids_mut()[1].disabled = removed;
            let x = item.at.translation.x;
            for _ in 0..60 {
                item.step(&m, Transform::IDENTITY, H);
            }
            assert!(item.resting);
            let y = if removed { 0. } else { 0.6 };
            assert!((item.at.translation.y - item.depth() - y).abs() < 0.0001);
            if removed {
                assert_eq!(item.at.translation.x, x);
            }
            let pose = item.at;
            item.step(&m, Transform::IDENTITY, H);
            assert_eq!(item.at, pose);
        }
    }
}
