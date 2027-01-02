//! Two damped spans on each ribbon. Work in metres relative to the posed
//! cloth, so inertia can never detach the knot or straighten a sewn fold.
use super::*;
use bevy::mesh::skinning::SkinnedMesh;

#[path = "strand_contact.rs"]
mod contact;
use contact::Ground;

pub(super) const STEP: f32 = 1. / 120.;

#[derive(Default, Debug, Clone, Copy, PartialEq)]
pub(super) struct Clock(pub(super) f32);

impl Clock {
    pub(super) fn ticks(&mut self, dt: f32) -> usize {
        self.0 += dt.min(0.05);
        let n = (self.0 / STEP).floor() as usize;
        self.0 -= n as f32 * STEP;
        n
    }
}

#[derive(Clone, Copy)]
struct Anchor {
    point: Vec3,
    weights: [f32; CAPE_BONES],
}

impl Anchor {
    fn posed(self, bones: &[GlobalTransform; CAPE_BONES]) -> Vec3 {
        // skin_cape adds PELVIS and the inverse bind subtracts it again.
        if self.weights[0] == 1. {
            return bones[0].transform_point(self.point);
        }
        let mut p = Vec3::ZERO;
        for (bone, weight) in bones.iter().zip(self.weights) {
            if weight != 0. {
                p += weight * bone.transform_point(self.point);
            }
        }
        p
    }
}

/// Shared across all observers. The middle control is the fold at t=0.68.
pub(super) struct Guide {
    joint: usize,
    shelter: f32,
    root: Anchor,
    spans: [Anchor; 2],
    virtuals: [Anchor; 2],
    out: Vec3,
    length: f32,
    omega: f32,
    margin: f32,
}

pub(super) fn guides(strips: &[Strip], cape: bool) -> Vec<Guide> {
    assert!(2 * strips.len() <= contact::FIELD);
    strips
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let joint = if let Lie::Leg(i) = s.lie { i } else { 0 };
            let anchor = |point| Anchor {
                point,
                weights: if cape {
                    cape_weights(point)
                } else {
                    std::array::from_fn(|i| f32::from(i == joint))
                },
            };
            let root = s.at(0.);
            let mid = s.at(0.68);
            let end = s.at(1.);
            let length = root.distance(mid) + mid.distance(end);
            let light = (i as f32 * 0.618_034).fract();
            Guide {
                joint,
                // Between the outer chest fringe and the backing, each
                // fold catches a different share of the delayed breeze.
                shelter: if matches!(s.lie, Lie::Hood | Lie::Pleat)
                    && root.z < -0.07
                    && root.y < 0.56
                {
                    ((0.042 - s.reach) / 0.026 + 0.36 * (light - 0.5)).clamp(0., 1.)
                } else {
                    0.
                },
                root: anchor(root),
                spans: [anchor(mid), anchor(end)],
                virtuals: [anchor(s.at(0.34)), anchor(s.at(0.84))],
                out: s.out,
                length,
                omega: 17. + 8. * light + 11. * (1. - length / 0.22).max(0.),
                margin: s.width + 0.006,
            }
        })
        .collect()
}

impl Guide {
    fn tether(&self) -> f32 {
        (0.30 * self.length).min(0.060)
    }
}

/// Swept sphere along a joint or the receiver, in world space.
#[derive(Clone, Copy)]
pub(super) struct Capsule {
    pub(super) a: Vec3,
    pub(super) b: Vec3,
    pub(super) radius: f32,
}

impl Capsule {
    fn sleeve(pose: &GlobalTransform) -> Self {
        // kit::segment places its origin 53% of the way down
        // a 34 cm sleeve, scaled to the posed arm.
        Self {
            a: pose.transform_point(Vec3::NEG_Y * (0.53 * 0.34)),
            b: pose.transform_point(Vec3::Y * (0.47 * 0.34)),
            radius: 0.068,
        }
    }

    pub(super) fn normal(self, at: Vec3) -> Vec3 {
        let axis = self.b - self.a;
        let delta = at - self.a;
        delta - axis * (delta.dot(axis) / axis.length_squared().max(1e-8)).clamp(0., 1.)
    }

    pub(super) fn outside(self, p: Vec3, margin: f32, fallback: Vec3) -> Vec3 {
        let d = self.normal(p);
        let radius = self.radius + margin;
        if d.length_squared() < radius * radius {
            p - d + d.normalize_or(fallback) * radius
        } else {
            p
        }
    }
}

#[derive(Default, Clone, Copy)]
struct Span {
    offset: Vec3,
    speed: Vec3,
}

#[derive(Default, Clone, Copy)]
struct Strand {
    last: Option<(Vec3, Vec3)>,
    pending: Vec3,
    spans: [Span; 2],
}

// A gust reaches folds underneath the chest fringe later and weaker.
const LEE_DELAY: f32 = 0.145;
const LEE_GAIN: f32 = 0.54;

struct Frame<'a> {
    bones: [GlobalTransform; CAPE_BONES],
    obstacles: &'a [Capsule],
    ground: &'a Ground,
    wind: Vec3,
    lee: Vec3,
    dt: f32,
    ticks: usize,
}

impl Strand {
    fn step(&mut self, guide: &Guide, frame: &Frame) -> [Vec3; 2] {
        let root = guide.root.posed(&frame.bones);
        let velocity = match self.last {
            Some((old, prev)) if old.distance_squared(root) < 0.25 => {
                let v = (root - old) / frame.dt;
                self.pending += prev - v;
                v
            }
            None => Vec3::ZERO,
            Some(_) => {
                *self = Self::default();
                Vec3::ZERO
            }
        };
        self.last = Some((root, velocity));
        let turn = frame.bones[guide.joint].affine().matrix3;
        let out = (turn * guide.out).normalize_or(Vec3::Z);
        // Preload against gravity in the authored upright pose. On a slope
        // or a prone body the unbalanced component pulls the cloth down.
        let gravity = (turn * Vec3::Y - Vec3::Y) * 9.81;
        let give = guide.length.min(0.24);
        let wind = frame.wind.lerp(frame.lee, guide.shelter);
        let air = wind * 0.075 - velocity.with_y(0.) * 0.066;
        let target = air.clamp_length_max(0.29) * give;
        let kick = self.pending.clamp_length_max(1.25) / frame.ticks.max(1) as f32;
        if frame.ticks > 0 {
            self.pending = Vec3::ZERO;
        }
        for _ in 0..frame.ticks {
            let mut parent = Vec3::ZERO;
            for (i, span) in self.spans.iter_mut().enumerate() {
                let (rate, share) = if i == 0 { (1.36, 0.36) } else { (1., 0.64) };
                let w = guide.omega * rate;
                let pull = (parent + target * share - span.offset) * (w * w);
                let mass = share * (give / 0.19).min(1.);
                span.speed +=
                    kick * mass + (pull + gravity * mass - span.speed * (1.02 * w)) * STEP;
                span.offset += span.speed * STEP;
                // The backing stops inward travel. Bound the bend even on a
                // discontinuous network correction or a very fast turn.
                span.offset -= out * span.offset.dot(out).min(0.);
                span.offset = span.offset.clamp_length_max(give * (0.32 * share + 0.05));
                parent = span.offset;
            }
        }
        let mut parent = root;
        let mut rest = root;
        let mut offsets = [Vec3::ZERO; 2];
        for i in 0..2 {
            let at = guide.spans[i].posed(&frame.bones);
            let mut p = at + self.spans[i].offset;
            let span = at.distance(rest);
            p = parent + (p - parent).clamp_length_max(span * 1.06);
            // Probe the curved ribbon between controls. A tread or a
            // recovering knee can meet the fold while both ends are clear.
            let halfway =
                guide.virtuals[i].posed(&frame.bones) + ((parent - rest) + (p - at)) * 0.5;
            let separate = |mut point: Vec3| {
                for &capsule in frame.obstacles {
                    point = capsule.outside(point, guide.margin, out);
                }
                point.y = point.y.max(frame.ground.height(point) + guide.margin);
                point
            };
            p += separate(halfway) - halfway;

            // Tether to the posed cloth, not the previous contact. A hard
            // impact must not leave the spring extended on release.
            let bend = (p - at).clamp_length_max(guide.tether() * [0.68, 1.][i]);
            // Rigid contacts move the support itself. Keep that correction
            // out of the free spring and tether again after skinning.
            offsets[i] = separate(at + bend) - at;
            parent = at + offsets[i];
            rest = at;
        }
        offsets
    }
}

/// Only the two free spans sleep at distance. Keep contact constraints
/// attached until the jute itself has dithered out. A zoom changes apparent
/// size, while a cut can cross the entire blend band in a single frame.
#[derive(Default)]
struct Lod {
    gain: f32,
    asleep: f32,
    hidden: bool,
}

impl Lod {
    fn advance(&mut self, distance: f32, fov: f32, dt: f32) -> f32 {
        let apparent = distance * ((0.5 * fov).tan() / 0.525_f32.tan()).min(1.);
        // A strip can be closer than the body origin. Leave two metres
        // beyond the 23..25 m visibility dither for the largest pose.
        self.hidden = distance >= 27.;
        let fraction = ((20. - apparent) / 2.).clamp(0., 1.);
        let target = if self.hidden {
            0.
        } else {
            fraction * fraction * (3. - 2. * fraction)
        };
        let rise = dt.min(0.05) * 6.;
        self.gain += (target - self.gain).clamp(-rise, rise);
        if self.hidden || self.gain == 0. {
            self.asleep = (self.asleep + dt).min(1.);
        }
        self.gain
    }
}

impl Strand {
    fn wake(&mut self, guide: &Guide, elapsed: f32) {
        // Motion while the solver was asleep isn't an acceleration.
        // Rebase the sample and decay residual motion over the gap.
        self.last = None;
        self.pending = Vec3::ZERO;
        let decay = (-0.5 * guide.omega * elapsed).exp();
        for span in &mut self.spans {
            span.offset *= decay;
            span.speed *= decay;
        }
    }
}

#[derive(Component)]
pub(super) struct Drape {
    body: Entity,
    backing: Option<Handle<Strips>>,
    clock: Clock,
    fibers: Vec<Strand>,
    lod: Lod,
}

impl Drape {
    pub(super) fn new(body: Entity, backing: Option<Handle<Strips>>) -> Self {
        Self {
            body,
            backing,
            clock: default(),
            fibers: Vec::new(),
            lod: default(),
        }
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn simulate(
    time: Res<Time>,
    camera: Single<(&GlobalTransform, &Projection), With<Camera3d>>,
    wardrobe: Res<Wardrobe>,
    map: Res<crate::sim::Range>,
    mut drapes: Query<(
        &mut Drape,
        &Mesh3d,
        &MeshMaterial3d<Strips>,
        &GlobalTransform,
        Option<&SkinnedMesh>,
    )>,
    poses: Query<&GlobalTransform>,
    children: Query<&Children>,
    joints: Query<&kit::Joint>,
    arms: Query<&kit::ArmJoint>,
    mut materials: ResMut<Assets<Strips>>,
) {
    let dt = time.delta_secs();
    if dt <= 0. {
        return;
    }
    let fov = match camera.1 {
        Projection::Perspective(lens) => lens.fov,
        _ => 1.05,
    };
    for (mut drape, mesh, material, world, skin) in &mut drapes {
        let Ok(body) = poses.get(drape.body) else {
            continue;
        };
        let distance = body.translation().distance(camera.0.translation());
        let returning = drape.lod.hidden;
        let fade = drape.lod.advance(distance, fov, dt);
        if drape.lod.hidden {
            continue;
        }
        let gap = if fade > 0. {
            std::mem::take(&mut drape.lod.asleep)
        } else {
            0.
        };
        let legs = mesh.0 == wardrobe.legs;
        let mut bones = [*world; CAPE_BONES];
        let guides = if let Some(skin) = skin {
            for (bone, &joint) in bones.iter_mut().zip(&skin.joints) {
                if let Ok(pose) = poses.get(joint) {
                    *bone = *pose;
                }
            }
            if legs {
                &wardrobe.leg_guides
            } else {
                &wardrobe.cape_guides
            }
        } else {
            &wardrobe.hood_guides
        };
        let mut obstacles = Vec::with_capacity(7);
        let mut guards = Vec::with_capacity(6);
        let mut shins = 0u32;
        let mut receiver_right = Vec3::ZERO;
        if legs {
            obstacles.extend(
                bones
                    .iter()
                    .enumerate()
                    .map(|(i, b)| strand_legs::panel(i, b)),
            );
        }
        let Ok(parts) = children.get(drape.body) else {
            continue;
        };
        for part in parts.iter() {
            let (Ok(joint), Ok(at)) = (joints.get(part), poses.get(part)) else {
                continue;
            };
            let mut add = |a, b, radius| {
                obstacles.push(Capsule {
                    a: at.transform_point(a),
                    b: at.transform_point(b),
                    radius,
                })
            };
            match joint {
                kit::Joint::Head if skin.is_none() => add(Vec3::Y * 0.59, Vec3::Y * 0.70, 0.092),
                kit::Joint::Chest => add(Vec3::Y * 0.02, Vec3::Y * 0.40, 0.108),
                kit::Joint::Thigh(_) | kit::Joint::Shin(_) if skin.is_some() && !legs => {
                    let thigh = matches!(joint, kit::Joint::Thigh(_));
                    if !thigh {
                        shins |= 1 << guards.len();
                    }
                    guards.push(Capsule {
                        a: at.translation(),
                        b: at.transform_point(Vec3::NEG_Y * 0.36),
                        radius: if thigh { 0.075 } else { 0.060 },
                    });
                }
                kit::Joint::Arms => {
                    let Ok(parts) = children.get(part) else {
                        continue;
                    };
                    for mount in parts.iter() {
                        let (Ok(joint), Ok(pose)) = (arms.get(mount), poses.get(mount)) else {
                            continue;
                        };
                        match joint {
                            kit::ArmJoint::Upper(_) if !legs => {
                                guards.push(Capsule::sleeve(pose));
                            }
                            kit::ArmJoint::Rifle if skin.is_none() || legs => {
                                let at = |z| {
                                    pose.transform_point(crate::injury::RIFLE + vec3(0., -0.058, z))
                                };
                                if skin.is_none() {
                                    receiver_right = pose.right().as_vec3();
                                }
                                // The shader reads the hood's tangent plane
                                // from the first guard, before both sleeves.
                                guards.insert(
                                    0,
                                    Capsule {
                                        a: at(-0.02),
                                        b: at(-0.54),
                                        radius: 0.052,
                                    },
                                );
                            }
                            _ => {}
                        }
                    }
                }
                _ => {}
            }
        }
        // The hood clears the receiver on a single tangent plane per
        // strip in the vertex pass. Radially pushing its two spans here
        // can flip a pleat across the bore as the sight sways past it.
        let first = usize::from(receiver_right != Vec3::ZERO);
        obstacles.extend_from_slice(&guards[first..]);
        let (centre, pitch) = if legs {
            (
                bones
                    .iter()
                    .map(|b| b.transform_point(Vec3::NEG_Y * 0.2))
                    .sum::<Vec3>()
                    / 4.,
                0.090,
            )
        } else if skin.is_some() {
            (bones[0].transform_point(vec3(0., 0.1, 0.1)), 0.070)
        } else {
            (world.transform_point(Vec3::Y * 0.56), 0.050)
        };
        let ground = Ground::sample(&map, centre, body.translation().y, pitch);
        let frame = Frame {
            bones,
            obstacles: &obstacles,
            ground: &ground,
            wind: breeze(time.elapsed_secs(), world.translation()),
            lee: breeze(time.elapsed_secs() - LEE_DELAY, world.translation()) * LEE_GAIN,
            dt,
            ticks: drape.clock.ticks(dt),
        };
        if let Some(backing) = &drape.backing
            && let Some(mut shell) = materials.get_mut(backing.id())
        {
            let field = &mut shell.extension;
            field.previous[contact::FIELD..].copy_from_slice(&field.current[contact::FIELD..]);
            ground.write(&mut field.current, &guards, shins, receiver_right);
            if returning {
                field.previous[contact::FIELD..].copy_from_slice(&field.current[contact::FIELD..]);
            }
        }
        let Some(mut m) = materials.get_mut(material.id()) else {
            continue;
        };
        let sway = &mut m.extension;
        sway.previous = sway.current;
        ground.write(&mut sway.current, &guards, shins, receiver_right);
        drape.fibers.resize(guides.len(), Strand::default());
        sway.knots.copy_within(..guides.len(), CONTROLS / 2);
        for (i, ((fiber, guide), pair)) in drape
            .fibers
            .iter_mut()
            .zip(guides)
            .zip(sway.current.as_chunks_mut::<2>().0)
            .enumerate()
        {
            if gap > 0. {
                fiber.wake(guide, gap);
            }
            let [mid, end] = if fade > 0. {
                fiber.step(guide, &frame)
            } else {
                [Vec3::ZERO; 2]
            };
            pair[0] = (mid * fade).extend(guide.tether());
            // The sight separates the chin fringe from the right cheek.
            // Choose the side in the sewn pose, so neither the sway nor a
            // camera cut can send an end over the sight and across the eye.
            let side = if guide.root.point.x > 0.075 { 1. } else { -1. };
            pair[1] = (end * fade).extend(side);
            let root = guide.root.posed(&bones);
            // Compress the free length where a buried shin would otherwise
            // leave loose islands of jute on the tread above its knots.
            let squeeze = if legs {
                ((ground.height(root) - root.y) / 0.055).clamp(0., 1.)
            } else if receiver_right != Vec3::ZERO && guide.root.point.x > 0. {
                // A long cheek tie compressed by the stock folds back
                // towards its seam. Sliding the entire length along the
                // tangent plane makes it stick out in front of the face.
                let gun = guards[0];
                let nearest = guide.spans.map(|s| gun.normal(s.posed(&bones)).length());
                let gap = nearest[0].min(nearest[1]) - gun.radius;
                ((0.082 - gap) / 0.1).clamp(0., 0.78)
            } else {
                0.
            };
            sway.knots[i] = root.extend(1. - squeeze * squeeze * (3. - 2. * squeeze));
        }
        if returning {
            // The previous field belonged to a different patch of ground.
            sway.previous = sway.current;
            sway.knots.copy_within(..guides.len(), CONTROLS / 2);
        }
    }
}

#[cfg(test)]
mod ghillie_motion {
    use super::*;

    static FREE: Ground = Ground::level(-2.);

    fn frame(hz: usize, clock: &mut Clock, at: Vec3) -> Frame<'static> {
        let dt = 1. / hz as f32;
        Frame {
            bones: [GlobalTransform::from_translation(at); 4],
            obstacles: &[],
            ground: &FREE,
            wind: Vec3::ZERO,
            lee: Vec3::ZERO,
            dt,
            ticks: clock.ticks(dt),
        }
    }

    #[test]
    fn both_sleeves_fit_beside_the_leg_guards_and_receiver() {
        let shoulder = vec3(-0.2, 1.46, 0.01);
        let elbow = vec3(-0.28, 1.25, -0.21);
        let arm = Capsule::sleeve(&GlobalTransform::from(kit::segment(shoulder, elbow)));
        assert!(arm.a.distance(shoulder) < 1e-5 && arm.b.distance(elbow) < 1e-5);

        // These offsets are shared with the colour and depth shaders.
        let mut data = [Vec4::ZERO; CONTROLS];
        FREE.write(&mut data, &[arm; 6], 0b1010, Vec3::ZERO);
        assert_eq!(data[1010].w, 6.);
        assert!(data[1018].w < 0.);
        assert!(data[1021].truncate().distance(shoulder) < 1e-5);
        assert!(data[1022].w > 0.);
        assert_eq!(data[1023], Vec4::ZERO);
        FREE.write(&mut data, &[arm; 3], 0, Vec3::X);
        assert_eq!(data[1010].w, 3.);
        assert_eq!(data[1023], Vec3::X.extend(1.));
    }

    #[test]
    fn approach_retreat_and_optic_cuts_limit_the_change_of_bend() {
        let mut lod = Lod::default();
        for hz in [30, 60, 120, 144] {
            let dt = 1. / hz as f32;
            let mut last = lod.gain;
            // Keep a 60 mm tip within 12 mm of its previous bend even
            // when the camera crosses the whole band at 30 Hz.
            for (distance, fov, expected) in [
                (18., 1.05, 1.),
                (19., 1.05, 0.5),
                (22., 1.05, 0.),
                (22., 0.21, 1.),
                (18., 1.05, 1.),
                (27.5, 1.05, 0.),
                (18., 1.05, 1.),
            ] {
                for _ in 0..hz / 3 {
                    let bend = lod.advance(distance, fov, dt);
                    assert!((bend - last).abs() * 0.06 <= 0.01201);
                    last = bend;
                }
                assert!((last - expected).abs() < 1e-4);
            }
        }
    }

    #[test]
    fn waking_after_a_camera_cut_preserves_rebound_without_a_teleport_impulse() {
        let guides = guides(&cape_strips(), true);
        let g = guides
            .iter()
            .find(|g| g.length > 0.19 && g.out.z > 0.8)
            .unwrap();
        let mut clock = Clock::default();
        let mut fiber = Strand::default();
        for i in 0..90 {
            fiber.step(g, &frame(60, &mut clock, Vec3::NEG_Z * (i as f32 / 20.)));
        }
        let prior = fiber.spans[1].offset.length();
        assert!(prior > 0.015);
        let mut remote = fiber;
        for (f, at) in [(&mut fiber, Vec3::ZERO), (&mut remote, Vec3::X * 25.)] {
            f.wake(g, 1. / 60.);
            f.step(g, &frame(60, &mut clock, at));
        }
        let tip = remote.spans[1].offset;
        assert!(tip.length() > 0.5 * prior && tip.length() <= prior);
        assert!(tip.distance(fiber.spans[1].offset) < 1e-5);
        remote.wake(g, 1.);
        let rest = remote.step(g, &frame(60, &mut clock, Vec3::X * 50.))[1];
        assert!(rest.length() < 0.001);
    }

    #[test]
    fn preloaded_strips_rebound_independently_and_settle_within_half_a_second() {
        let guides = guides(&cape_strips(), true);
        let back = |lo: f32, hi: f32| {
            guides
                .iter()
                .find(|g| (lo..hi).contains(&g.length) && g.out.z > 0.8)
                .unwrap()
        };
        let pair = [back(0.19, 0.26), back(0.075, 0.105)];
        for hz in [30, 60, 120, 144] {
            let mut clock = Clock::default();
            let mut strands = [Strand::default(); 2];
            let mut peaks = [0_f32; 2];
            let mut rebound = [0_f32; 2];
            let mut stagger = false;
            let mut last_motion = 0_f32;
            for k in -(hz as i32)..=hz as i32 {
                let t = k as f32 / hz as f32;
                let f = frame(hz, &mut clock, Vec3::Y * (-0.85 * t.clamp(-0.75, 0.)));
                let mut tips = [0.; 2];
                for i in 0..2 {
                    let end = strands[i].step(pair[i], &f)[1];
                    if t < -0.75 {
                        assert!(end.length() < 1e-5);
                    }
                    if t < 0. {
                        continue;
                    }
                    peaks[i] = peaks[i].max(-end.y);
                    rebound[i] = rebound[i].max(end.y);
                    tips[i] = end.y;
                    if end.length() > 0.001 {
                        last_motion = t;
                    }
                }
                stagger |= tips[0] * tips[1] < 0. && (tips[0] - tips[1]).abs() > 0.001;
            }
            eprintln!("{hz} Hz dip {peaks:?}, rebound {rebound:?}, last >1 mm {last_motion:.3}s");
            assert!(peaks[0] > 0.006 && peaks[0] < 0.03 && peaks[1] > 0.002);
            assert!(rebound.iter().all(|&y| y > 0.0004) && stagger);
            assert!(last_motion < 0.5);
        }
    }

    #[test]
    fn running_pulls_a_long_strip_back_then_it_relaxes_without_a_teleport_kick() {
        let guides = guides(&cape_strips(), true);
        let g = guides
            .iter()
            .find(|g| g.length > 0.19 && g.out.z > 0.8)
            .unwrap();
        let mut clock = Clock::default();
        let mut strand = Strand::default();
        for k in 0..=180 {
            let t = k as f32 / 60.;
            let at = Vec3::NEG_Z * 3.5 * t.min(2.);
            let end = strand.step(g, &frame(60, &mut clock, at))[1];
            if k == 120 {
                assert!((0.025..0.075).contains(&end.z), "{end}");
            }
            if k == 150 {
                assert!(end.length() < 0.002, "{end}");
            }
        }
        let end = strand.step(g, &frame(60, &mut clock, Vec3::X * 50.))[1];
        assert!(end.length() < 1e-5);
    }

    #[test]
    fn a_swinging_hem_drives_only_its_weighted_knots() {
        let guides = guides(&cape_strips(), true);
        let mut clock = Clock::default();
        let mut f = frame(60, &mut clock, Vec3::ZERO);
        let mut left = Strand::default();
        let mut right = Strand::default();
        let hem = |side: f32| {
            guides
                .iter()
                .find(|g| g.root.point.y < -0.1 && g.root.point.x * side > 0.08 && g.length > 0.1)
                .unwrap()
        };
        left.step(hem(-1.), &f);
        right.step(hem(1.), &f);
        f.bones[2] = GlobalTransform::from_translation(Vec3::NEG_Y * 0.02);
        let moving = left.step(hem(-1.), &f)[1];
        let quiet = right.step(hem(1.), &f)[1];
        assert!(
            moving.y > 0.001 && quiet.length() < 1e-5,
            "{moving} {quiet}"
        );
    }

    #[test]
    fn overlapping_chest_folds_peak_separately_in_a_gust() {
        let guides = guides(&hood_strips(), false);
        let mut peaks = Vec::new();
        for g in &guides {
            if g.root.point.y >= 0.56 || g.root.point.z >= -0.07 || g.length < 0.08 {
                continue;
            }
            let mut clock = Clock::default();
            let mut strand = Strand::default();
            let mut peak = (0., 0.);
            let gust = |t: f32| Vec3::X * (1. - ((t - 0.3) / 0.24).powi(2)).max(0.);
            for k in 0..120 {
                let t = k as f32 / 120.;
                let mut f = frame(120, &mut clock, Vec3::ZERO);
                f.wind = gust(t);
                f.lee = gust(t - LEE_DELAY) * LEE_GAIN;
                let travel = strand.step(g, &f)[1].length();
                if travel > peak.1 {
                    peak = (t, travel);
                }
            }
            peaks.push(peak);
        }
        peaks.sort_by(|a, b| a.0.total_cmp(&b.0));
        let spread = peaks[peaks.len() * 9 / 10].0 - peaks[peaks.len() / 10].0;
        peaks.sort_by(|a, b| a.1.total_cmp(&b.1));
        let (low, high) = (peaks.first().unwrap().1, peaks.last().unwrap().1);
        eprintln!("chest peaks p10–p90 {spread:.3} s, travel {low:.4}–{high:.4} m");
        assert!((0.08..0.18).contains(&spread));
        assert!(low > 0. && high > 1.5 * low && high < 0.025);
    }

    #[test]
    fn a_knee_between_controls_lifts_the_fold_only_within_its_tether() {
        let guides = guides(&cape_strips(), true);
        let g = guides
            .iter()
            .find(|g| {
                g.length > 0.19
                    && g.virtuals[0].point.distance(g.spans[0].point) > 0.058
                    && g.margin < 0.018
            })
            .unwrap();
        let knee = g.virtuals[0].point - Vec3::Z * 0.005;
        let obstacles = [Capsule {
            a: knee,
            b: knee,
            radius: 0.037,
        }];
        let mut clock = Clock::default();
        let mut f = frame(60, &mut clock, Vec3::ZERO);
        f.obstacles = &obstacles;
        let mut strip = Strand::default();
        let [mid, _] = strip.step(g, &f);
        assert!(mid.z > 0.025 && mid.length() <= 0.68 * g.tether() + 1e-5);
        // No stored spring energy from a contact-only correction.
        f.obstacles = &[];
        assert!(strip.step(g, &f)[0].length() < 1e-5);
    }

    #[test]
    fn moving_receiver_and_floor_keep_both_spans_clear() {
        let guides = guides(&hood_strips(), false);
        let g = guides
            .iter()
            .find(|g| g.root.point.y < 0.52 && g.out.z < -0.6)
            .unwrap();
        let mut clock = Clock::default();
        let mut strand = Strand::default();
        let tip = g.spans[1].point;
        for i in 0..60 {
            let at = tip + Vec3::X * (i as f32 - 30.) * 0.003;
            let gun = Capsule {
                a: at - Vec3::Z * 0.2,
                b: at + Vec3::Z * 0.2,
                radius: 0.052,
            };
            let mut f = frame(60, &mut clock, Vec3::ZERO);
            let obstacles = [gun];
            f.obstacles = &obstacles;
            let floor = tip.y - 0.04;
            let ground = Ground::level(floor);
            f.ground = &ground;
            let offsets = strand.step(g, &f);
            for (p, off) in g.spans.iter().zip(offsets) {
                let point = p.point + off;
                assert!(gun.normal(point).length() >= gun.radius + g.margin - 1e-5);
                assert!(point.y >= floor + g.margin - 1e-5);
            }
        }
    }

    #[test]
    fn short_knots_follow_each_flexing_leg_and_clear_the_trouser_cylinder() {
        let guides = guides(&strand_legs::strips(), false);
        for g in &guides {
            let calf = g.joint % 2 == 1;
            let side = if g.joint < 2 { -1. } else { 1. };
            let mut clock = Clock::default();
            let mut strand = Strand::default();
            let mut travel = 0_f32;
            for k in 0..96 {
                let t = k as f32 / 60.;
                let mut f = frame(60, &mut clock, Vec3::ZERO);
                let angle = (t * 8. + side).sin() * 0.5 + if calf { -0.5 } else { 0. };
                let pose =
                    Transform::from_xyz(side * 0.11, if calf { 0.45 } else { 0.85 }, -3.5 * t)
                        .with_rotation(Quat::from_rotation_x(angle));
                f.bones[g.joint] = pose.into();
                let leg = strand_legs::panel(g.joint, &f.bones[g.joint]);
                let obstacles = [leg];
                f.obstacles = &obstacles;
                let ground = Ground::level(0.);
                f.ground = &ground;
                let root = pose.transform_point(g.root.point);
                assert!(root.distance(g.root.posed(&f.bones)) < 1e-5);
                let offsets = strand.step(g, &f);
                for (p, off) in g.spans.iter().zip(offsets) {
                    let point = pose.transform_point(p.point) + off;
                    assert!(leg.normal(point).length() >= leg.radius + g.margin - 1e-5);
                    assert!(point.y >= g.margin);
                    travel = travel.max(point.distance(root));
                }
            }
            assert!(
                travel <= g.length * 1.14,
                "{travel} m from knot on {} m strip",
                g.length
            );
        }
    }
}
