//! Two runs of webbing share the front left shoulder loop. The sling is
//! cosmetic. Only the ragdoll's centre-to-centre constraint takes load.
use super::{ArmJoint, Joint, Owner, RifleLook, ShadowOnlyMaterial, collapse};
use crate::injury::RIFLE;
use bevy::{
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};

#[derive(Component)]
#[require(Transform, Visibility)]
pub(super) struct Sling {
    owner: Owner,
    pose: Option<([Transform; 3], Arms, Magazines)>,
    front: Option<Front>,
}

impl Sling {
    pub(super) fn new(owner: Owner) -> Self {
        Self {
            owner,
            pose: None,
            front: None,
        }
    }
}

// torso.glb's shoulder buckle and the rifle's stock/receiver junction and
// handguard cap. These are kit-space coordinates, in metres.
const LOOP: Vec3 = vec3(-0.095, 0.425, -0.231);
const STOCK: Vec3 = vec3(-0.024, -0.099, -0.244);
const FRONT: Vec3 = vec3(-0.024, -0.093, -0.625);
const STEPS: usize = 32;
const WIDTH: f32 = 0.025;
const THICKNESS: f32 = 0.002;
const BEND: f32 = 0.035;
type Path = [Vec3; STEPS + 1];
type Magazines = [Option<Transform>; 2];
type Arms = [[Vec3; 3]; 2];

struct Capsule {
    base: Vec3,
    axis: Vec3,
    length: f32,
    radius: f32,
}

impl Capsule {
    fn new(([a, b], r): ([Vec3; 2], f32)) -> Self {
        let d = b - a;
        Self {
            base: a,
            axis: d.normalize_or_zero(),
            length: d.length(),
            radius: r,
        }
    }

    fn outside(&self, p: Vec3, margin: f32) -> Vec3 {
        let along = (p - self.base).dot(self.axis).clamp(0., self.length);
        let centre = self.base + self.axis * along;
        let delta = p - centre;
        let radius = self.radius + margin;
        if delta.length_squared() < radius * radius {
            centre + delta.normalize_or(Vec3::NEG_Z) * radius
        } else {
            p
        }
    }
}

// Re-space by arc length. Projected points can bunch at the edge of a
// pouch, which would otherwise let a short segment turn almost in place.
fn resample(path: &mut [Vec3; STEPS + 1]) {
    let old = *path;
    let mut length = [0.; STEPS + 1];
    for i in 1..=STEPS {
        length[i] = length[i - 1] + old[i].distance(old[i - 1]);
    }
    let mut j = 1;
    for (i, p) in path.iter_mut().enumerate().take(STEPS).skip(1) {
        let s = length[STEPS] * (i as f32 / STEPS as f32);
        while j < STEPS && length[j] < s {
            j += 1;
        }
        *p = old[j - 1].lerp(
            old[j],
            (s - length[j - 1]) / (length[j] - length[j - 1]).max(1e-7),
        );
    }
}

// A loose magazine can cross the entire ribbon between draws. Always
// lead the strap over its feed lips instead of projecting onto whichever
// side is nearest this frame. The shell ends 27 mm above the mount and
// spans 54 x 89 mm. Allow the half-width and room to round the bend.
fn over_magazine(p: Vec3, magazine: Transform, prone: f32, margin: f32) -> Vec3 {
    let v = magazine.rotation.inverse() * (p - magazine.translation);
    let distance = v.xz().distance(vec2(0., -0.011));
    let lip = 0.066 - (distance - 0.068).max(0.) * 1.25;
    if v.y >= -0.18 && v.y < lip {
        // The empty drops below an already clear run in prone. Stop
        // lifting it over the lip once the entire ribbon is clear.
        let gap = ((v + vec3(0., 0.075, 0.011)).abs() - vec3(0.027, 0.102, 0.045)).max_element();
        let clear = ((gap - margin) / 0.03).clamp(0., 1.);
        p + magazine.rotation * Vec3::Y * ((lip - v.y) * (1. - clear * prone))
    } else {
        p
    }
}

#[allow(clippy::too_many_arguments)]
fn drape(
    end: Vec3,
    front: bool,
    slack: f32,
    down: Vec3,
    floor: f32,
    capsules: &[Capsule],
    magazines: &Magazines,
    guided: Option<Transform>,
    previous: Option<&Path>,
) -> Path {
    // When loaded, keep both runs close to the carrier. With the gun
    // forward let the long run hang outside the support elbow.
    let carry = ((-end.z - 0.31) / 0.28).clamp(0., 1.);
    // Start the long run a forearm radius higher on the buckle
    // side. As the chest pitches into a run, the nearest surface
    // otherwise switches to the underside of the raised sleeve.
    let sag = if front {
        down * 0.24 + vec3(-0.32, 0.06, -0.08) * carry
    } else {
        down * 0.06 + Vec3::NEG_Z * 0.045
    };
    // In prone the forearm reaches across the shoulder buckle.
    // Leave the webbing on the shoulder side of that sweep.
    let prone = ((-down.z - 0.6) / 0.25).clamp(0., 1.);
    let laid = vec3(-0.25, 0.10, -0.05) * if front { 1. } else { 0.25 };
    let sag = sag.lerp(laid, prone);
    let mut path = std::array::from_fn(|i| {
        let t = i as f32 / STEPS as f32;
        let mut p = LOOP.lerp(end, t) + sag * (slack * 4. * t * (1. - t));
        // Seed the route around the outside of the plate when the
        // released receiver passes behind the shoulder.
        let edge = (p.x.abs() - 0.15).max(0.);
        let top = (p.y - 0.40).max(0.);
        let bottom = (0.17 - p.y).max(0.);
        if i > 0 && i < STEPS {
            p.z = p.z.min(-0.24 + 1.85 * edge + top + bottom);
        }
        p
    });
    // A steep aim or a draw can put the free-hanging curve through
    // the arm. Carry the last route with the swivel, then let it move
    // one bend radius toward free hang before resolving contacts.
    if let Some(old) = previous {
        let travel = end - old[STEPS];
        for i in 1..STEPS {
            let at = old[i] + travel * (i as f32 / STEPS as f32);
            path[i] = at + (path[i] - at).clamp_length_max(BEND);
        }
    }
    let margin = (WIDTH * 0.5).hypot(THICKNESS * 0.5) + 0.004;
    for _ in 0..18 {
        resample(&mut path);
        let old = path;
        for i in 1..STEPS {
            let midpoint = (old[i - 1] + old[i + 1]) * 0.5;
            // Bound the sagitta of this chord by that of a circular
            // bend. For a shallow arc this is h² / (2 R).
            let h2 = old[i - 1].distance_squared(old[i + 1]) * 0.25;
            let limit = h2 / (2. * BEND);
            let mut p = midpoint + ((old[i] - midpoint) * 0.45).clamp_length_max(limit);
            for capsule in capsules {
                p = capsule.outside(p, margin);
            }
            for magazine in magazines.iter().flatten() {
                p = over_magazine(p, *magazine, prone, margin);
            }
            if let Some(mag) = guided {
                // Both swivels sit on the left. Round that face of the
                // shell to avoid climbing up into the receiver.
                let v = mag.rotation.inverse() * (p - mag.translation);
                let edge = (v.yz() + vec2(0.075, 0.011)).abs() - vec2(0.102, 0.045);
                let left = -0.027 - margin - 0.006 + edge.max(Vec2::ZERO).length();
                let near = ((0.09 - v.x) / 0.04).clamp(0., 1.);
                p -= mag.rotation * Vec3::X * ((v.x - left).max(0.) * near);
            }
            path[i] = p - down * (p.dot(down) - floor).max(0.);
        }
    }
    resample(&mut path);
    // A contact can introduce a tighter bend on the last iteration.
    // Spend the clearance margin on rounding only those corners.
    for _ in 0..128 {
        let mut changed = false;
        for i in 1..STEPS {
            let a = path[i - 1];
            let b = path[i + 1];
            let mid = (a + b) * 0.5;
            let limit = a.distance_squared(b) / (8. * BEND);
            let d = path[i] - mid;
            if d.length_squared() > limit * limit {
                path[i] = mid + d.normalize_or_zero() * (0.8 * limit);
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    path
}

struct Front {
    path: Path,
    elbow: Vec3,
    wrist: Vec3,
}

impl Front {
    // At impact a cuff can travel through the web in one frame.
    // Carry nearby points with it and let them slide out over the
    // end of the sleeve. Fade the correction back to the elbow.
    fn slide(&mut self, elbow: Vec3, wrist: Vec3) {
        let travel = wrist - self.wrist;
        if travel.length() <= WIDTH * 2. {
            return;
        }
        let along = (wrist - elbow).normalize_or_zero();
        let old = (self.wrist - self.elbow).normalize_or_zero();
        let reach = crate::skeleton::FOREARM;
        for p in &mut self.path[1..STEPS] {
            let at = *p - self.wrist;
            let weight = ((reach - at.length()) / (reach - 0.075)).clamp(0., 1.);
            let out = (at - old * at.dot(old).min(0.)).normalize_or_zero();
            let slip = (along + out).normalize_or_zero() * travel.length();
            *p += (travel + slip) * weight;
        }
    }
}

fn webbing(
    chest: Transform,
    head: Transform,
    rifle: Transform,
    arms: Arms,
    mags: Magazines,
    front: &mut Option<Front>,
) -> Mesh {
    let local = |p| chest.rotation.inverse() * (p - chest.translation);
    let face = local(head.transform_point(vec3(0., 0.65, -0.055)));
    let receiver = local(rifle.transform_point(vec3(0., -0.08, -0.38)));
    let span = receiver.distance(Vec3::Y * 0.309);
    let slack = ((collapse::SLING - span) / 0.3).clamp(0., 1.);
    let down = chest.rotation.inverse() * Vec3::NEG_Y;
    let capsules: Vec<_> = collapse::chest_capsules()
        .chain([([face; 2], 0.136)])
        .chain(
            arms.into_iter()
                .flat_map(|arm| collapse::arm_capsules(arm.map(local))),
        )
        .map(Capsule::new)
        .collect();
    // A seated magazine moves with the swivels. Follow the actual
    // mounts of the active reload and the previous discard separately.
    let well = rifle.transform_point(crate::injury::MAG);
    let mut magazines = mags.map(|m| {
        m.map(|m| {
            Transform::from_translation(local(m.translation))
                .with_rotation(chest.rotation.inverse() * m.rotation)
        })
    });
    // In prone the glove brings the magazine up inside the webbing.
    // Keep that route from pickup to seating so it never switches sides.
    let guided = if down.z < -0.85 || mags[0].is_some_and(|m| m.translation.distance(well) <= 0.05)
    {
        magazines[0].take()
    } else {
        None
    };
    let mut vertices = Vec::with_capacity(24 * (STEPS + 1) + 64);
    let mut colors = Vec::with_capacity(vertices.capacity());
    let mut indices = Vec::with_capacity(144 * STEPS + 336);
    let [_, elbow, wrist] = arms[0].map(local);
    if let Some(previous) = front {
        previous.slide(elbow, wrist);
    }
    for socket in [STOCK, FRONT] {
        let end = local(rifle.transform_point(socket));
        let floor = (chest.translation.y - WIDTH * 0.51)
            .max(LOOP.dot(down))
            .max(end.dot(down));
        let path = drape(
            end,
            socket == FRONT,
            slack,
            down,
            floor,
            &capsules,
            &magazines,
            guided,
            if socket == FRONT {
                front.as_ref().map(|old| &old.path)
            } else {
                None
            },
        );
        if socket == FRONT {
            *front = Some(Front { path, elbow, wrist });
        }
        let path = path.map(|p| chest.transform_point(p));
        // Lay both tails flat when they are pulled across the plate.
        let across = ((end.z + 0.3) / 0.28).clamp(0., 1.);
        let initial = if socket == FRONT { Vec3::X } else { Vec3::Y };
        let mut width = chest.rotation * initial.lerp(Vec3::Y, across);
        for (i, p) in path.into_iter().enumerate() {
            let tangent =
                (path[(i + 1).min(STEPS)] - path[i.saturating_sub(1)]).normalize_or(Vec3::Z);
            width = width
                .reject_from_normalized(tangent)
                .normalize_or(tangent.any_orthonormal_vector());
            let taper = if i == 0 || i == STEPS { 0.63 } else { 1. };
            let roll = if socket == FRONT {
                -0.75 * (1. - across) * (i as f32 * std::f32::consts::PI / STEPS as f32).sin()
            } else {
                0.
            };
            let w = Quat::from_axis_angle(tangent, roll) * width;
            let normal = tangent.cross(w) * (THICKNESS * 0.5);
            let k = vertices.len() as u32;
            for side in [1., -1.] {
                for (x, shade) in [
                    (-0.5, 0.38),
                    (-0.42, 1.95),
                    (-0.37, 0.86),
                    (0.37, 0.86),
                    (0.42, 1.95),
                    (0.5, 0.38),
                ] {
                    vertices.push((p + (w * (WIDTH * taper * x) + normal) * side).to_array());
                    let light = if i == 0 || i == STEPS { 0.24 } else { shade };
                    colors.push([0.124_f32 * light, 0.119 * light, 0.065 * light, 1.]);
                }
            }
            if i > 0 {
                for j in k..k + 12 {
                    let next = k + (j - k + 1) % 12;
                    indices.extend([j - 12, j, next, j - 12, next, next - 12]);
                }
            }
        }
    }
    // The carrier buckle ends at z = -0.202. Bridge the stand-off to
    // the free webbing with a round, dark metal shackle. Both tails
    // wrap the pin, clear of the inflated shoulder contact.
    let bow = [
        (-0.011, 0.035),
        (-0.011, 0.005),
        (-0.009, 0.001),
        (-0.006, 0.),
        (0.006, 0.),
        (0.009, 0.001),
        (0.011, 0.005),
        (0.011, 0.035),
    ]
    .map(|(x, z)| LOOP + vec3(x, 0., z));
    for (i, p) in bow.into_iter().enumerate() {
        let along = (bow[(i + 1).min(bow.len() - 1)] - bow[i.saturating_sub(1)]).normalize();
        let k = vertices.len() as u32;
        for j in 0..8 {
            let (s, c) = (std::f32::consts::TAU * j as f32 / 8.).sin_cos();
            let offset = Vec3::Y * c + Vec3::Y.cross(along) * s;
            vertices.push(chest.transform_point(p + offset * 0.003).to_array());
            colors.push([0.048, 0.044, 0.032, 1.]);
            if i > 0 {
                let a = k + j;
                let b = k + (j + 1) % 8;
                indices.extend([a - 8, a, b, a - 8, b, b - 8]);
            }
        }
    }
    Mesh::new(PrimitiveTopology::TriangleList, default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, vertices)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
        .with_inserted_indices(Indices::U32(indices))
        .with_computed_area_weighted_normals()
}

#[allow(clippy::too_many_arguments)]
pub(super) fn draw(
    mut commands: Commands,
    mut slings: Query<(
        Entity,
        &ChildOf,
        &mut Sling,
        &mut Visibility,
        Option<&Mesh3d>,
    )>,
    looks: Query<(&RifleLook, &Visibility), Without<Sling>>,
    children: Query<&Children>,
    joints: Query<(&Joint, &Transform)>,
    arms: Query<(&ArmJoint, &Transform, Option<&Visibility>), Without<Sling>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut cloth: Local<Option<Handle<StandardMaterial>>>,
    shadow: Res<ShadowOnlyMaterial>,
) {
    for (entity, parent, mut sling, mut visible, mesh) in &mut slings {
        let shown = looks.iter().any(|(l, v)| {
            l.owner == sling.owner && l.look != super::Look::Pistol && *v != Visibility::Hidden
        });
        visible.set_if_neq(if shown {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
        if !shown {
            sling.front = None;
            sling.pose = None;
            continue;
        }
        let mut mags = [None; 2];
        let mut sleeves = [[Vec3::ZERO; 3]; 2];
        let (mut chest, mut head, mut rifle) = (None, None, None);
        let Ok(parts) = children.get(parent.parent()) else {
            continue;
        };
        for child in parts.iter() {
            let Ok((joint, at)) = joints.get(child) else {
                continue;
            };
            match joint {
                Joint::Chest => chest = Some(*at),
                Joint::Head => head = Some(*at),
                Joint::Arms => {
                    let Ok(mounts) = children.get(child) else {
                        continue;
                    };
                    for e in mounts.iter() {
                        let Ok((part, t, visibility)) = arms.get(e) else {
                            continue;
                        };
                        match *part {
                            ArmJoint::Magazine | ArmJoint::SpentMagazine
                                if visibility != Some(&Visibility::Hidden) =>
                            {
                                mags[usize::from(matches!(part, ArmJoint::SpentMagazine))] =
                                    Some(*at * *t);
                            }
                            ArmJoint::Rifle if visibility != Some(&Visibility::Hidden) => {
                                rifle = Some(*at * *t * Transform::from_translation(RIFLE));
                            }
                            ArmJoint::Upper(side) => {
                                // kit::segment places its origin 53% along the bone.
                                let arm = &mut sleeves[usize::from(side > 0.)];
                                arm[0] = at.transform_point(
                                    t.transform_point(Vec3::NEG_Y * (0.34 * 0.53)),
                                );
                                arm[1] =
                                    at.transform_point(t.transform_point(Vec3::Y * (0.34 * 0.47)));
                            }
                            ArmJoint::SupportHand | ArmJoint::GripHand => {
                                let i = usize::from(matches!(part, ArmJoint::GripHand));
                                let side = [-1., 1.][i];
                                let hand = t.rotation * crate::skeleton::grip_rotation(side);
                                sleeves[i][2] = at.transform_point(crate::skeleton::wrist(
                                    side,
                                    t.translation,
                                    hand,
                                ));
                            }
                            _ => {}
                        }
                    }
                }
                _ => {}
            }
        }
        let (Some(chest), Some(head), Some(rifle)) = (chest, head, rifle) else {
            visible.set_if_neq(Visibility::Hidden);
            continue;
        };
        // Sleeping bodies retain their last uploaded mesh.
        let pose = ([chest, head, rifle], sleeves, mags);
        if sling.pose == Some(pose) {
            continue;
        }
        sling.pose = Some(pose);
        for [shoulder, elbow, wrist] in &mut sleeves {
            *elbow = crate::skeleton::elbow(*shoulder, *wrist, *elbow);
        }
        let shape = webbing(chest, head, rifle, sleeves, mags, &mut sling.front);
        if let Some(mesh) = mesh {
            if let Some(mut old) = meshes.get_mut(&mesh.0) {
                *old = shape;
            }
        } else {
            let mut child = commands.entity(entity);
            child.insert((
                Mesh3d(meshes.add(shape)),
                bevy::camera::visibility::NoAutoAabb,
                bevy::camera::primitives::Aabb::from_min_max(Vec3::splat(-2.), Vec3::splat(2.)),
            ));
            if sling.owner == Owner::Local {
                child.insert((
                    MeshMaterial3d(shadow.0.clone()),
                    crate::client::flashlight::own_body(),
                ));
            } else {
                let material = cloth.get_or_insert_with(|| {
                    materials.add(StandardMaterial {
                        double_sided: true,
                        cull_mode: None,
                        perceptual_roughness: 0.94,
                        ..default()
                    })
                });
                child.insert(MeshMaterial3d(material.clone()));
            }
        }
    }
}

#[test]
fn webbing_follows_both_swivels_and_takes_up_slack() {
    // Measured in the chest frame. Move the receiver from close carry
    // to the end of the tether, with both swivels clear of the vest.
    let chest = Transform::from_rotation(Quat::from_rotation_y(0.7));
    let midpoint = |span| {
        let rifle = chest * Transform::from_xyz(0., 0.389, 0.38 - span);
        let mesh = webbing(
            chest,
            chest,
            rifle,
            [[Vec3::splat(3.); 3]; 2],
            [None; 2],
            &mut None,
        );
        let points = mesh
            .attribute(Mesh::ATTRIBUTE_POSITION)
            .unwrap()
            .as_float3()
            .unwrap();
        let mut deflection = 0.;
        for (i, socket) in [STOCK, FRONT].into_iter().enumerate() {
            let at = |step: usize| {
                let j = 12 * (i * (STEPS + 1) + step);
                let a = Vec3::from_array(points[j]);
                let b = Vec3::from_array(points[j + 5]);
                if step != 0 && step != STEPS {
                    assert!((a.distance(b) - 0.025).abs() < 1e-6);
                    assert!(
                        (a.distance(Vec3::from_array(points[j + 11])) - THICKNESS).abs() < 1e-6
                    );
                }
                (a + Vec3::from_array(points[j + 6])) * 0.5
            };
            assert!(at(0).distance(chest.transform_point(LOOP)) < 1e-6);
            assert!(at(STEPS).distance(rifle.transform_point(socket)) < 1e-6);
            deflection += at(STEPS / 2).distance(at(0).lerp(at(STEPS), 0.5));
        }
        deflection
    };
    assert!(midpoint(0.42) > 0.1);
    assert!(midpoint(collapse::SLING) < 1e-5);

    // Running side fall, frame 23. Both swivels are above ground but
    // the free loop used to hang 118 mm through the range floor.
    let chest = Transform::from_xyz(0., 0.285, 0.)
        .with_rotation(Quat::from_xyzw(0.165, 0.744, 0.606, -0.228).normalize());
    let low = Transform::from_xyz(-0.141, 0.046, 0.456)
        .with_rotation(Quat::from_xyzw(-0.272, -0.259, 0.671, 0.639).normalize());
    let landed = webbing(
        chest,
        chest,
        low,
        [[Vec3::splat(3.); 3]; 2],
        [None; 2],
        &mut None,
    );
    assert!(
        landed
            .attribute(Mesh::ATTRIBUTE_POSITION)
            .unwrap()
            .as_float3()
            .unwrap()
            .iter()
            .all(|v| v[1] >= 0.)
    );
}

#[test]
fn the_dressed_sling_clears_the_sleeve_and_rounds_the_edge_of_the_plate() {
    // Chest-local trace samples. Crouch 00 and the released rifle across
    // the chest in the original Death 60 review.
    for (down, end, arm, slack) in [
        (
            vec3(-0.05536, -0.85269, -0.51947),
            vec3(-0.05188, 0.51935, -0.65581),
            [
                vec3(-0.215, 0.47905, -0.06904),
                vec3(-0.23243, 0.33961, -0.35653),
                vec3(-0.05352, 0.47698, -0.48584),
            ],
            1.,
        ),
        (
            vec3(0., -0.17262, 0.98499),
            vec3(0.44211, 0.16141, 0.02341),
            [
                vec3(0.2061, 0.4331, -0.05324),
                vec3(0.29034, 0.21063, 0.1608),
                vec3(0.43098, -0.00773, 0.17263),
            ],
            0.04,
        ),
    ] {
        let obstacles: Vec<_> = collapse::chest_capsules()
            .chain(collapse::arm_capsules(arm))
            .map(Capsule::new)
            .collect();
        let path = drape(
            end, true, slack, down, 1., &obstacles, &[None; 2], None, None,
        );
        for triple in path.windows(3) {
            let a = triple[1] - triple[0];
            let b = triple[2] - triple[1];
            let radius = (a + b).length() / (2. * a.angle_between(b).sin());
            assert!(radius >= BEND, "bend {radius} at {:?}", triple[1]);
        }
        // Check the whole chord against each capsule, including the
        // width and thickness on the outside of a twist.
        for pair in path.windows(2) {
            for i in 0..=8 {
                let p = pair[0].lerp(pair[1], i as f32 / 8.);
                for capsule in &obstacles {
                    let projected = capsule.outside(p, (WIDTH * 0.5).hypot(THICKNESS * 0.5));
                    assert!(
                        p.distance(projected) < 1e-5,
                        "intrusion at {p:?} vs {projected:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn the_front_run_stays_outside_the_sleeve_as_the_chest_rolls() {
    // Consecutive chest-local samples around the arm hit. A pointwise
    // clearance check alone missed a 143 mm jump through the sleeve.
    let path = |down, elbow| {
        let arm = [
            vec3(-0.215, 0.43849, -0.06985),
            elbow,
            vec3(-0.04873, 0.41577, -0.47025),
        ];
        let obstacles: Vec<_> = collapse::chest_capsules()
            .chain(collapse::arm_capsules(arm))
            .map(Capsule::new)
            .collect();
        drape(
            vec3(-0.04846, 0.42967, -0.64487),
            true,
            0.7142,
            down,
            1.,
            &obstacles,
            &[None; 2],
            None,
            None,
        )
    };
    let a = path(
        vec3(-0.01373, -0.99976, -0.01678),
        vec3(-0.23586, 0.28251, -0.34848),
    );
    let b = path(
        vec3(0.03271, -0.9994, -0.01096),
        vec3(-0.24131, 0.28799, -0.35098),
    );
    assert!(a.into_iter().zip(b).all(|(p, q)| p.distance(q) < WIDTH));
}

#[test]
fn the_front_run_clears_the_rising_forearm_without_crossing_it() {
    // Movement restart, 0.667 to 0.700 s. The swivel travels 15 mm,
    // but choosing the opposite side of the sleeve moved the web 144 mm.
    let mut previous: Option<Path> = None;
    for step in 0..=8 {
        let t = step as f32 / 8.;
        let arm = [
            vec3(-0.2181, 0.4570, -0.0567).lerp(vec3(-0.2177, 0.4598, -0.0581), t),
            vec3(-0.2472, 0.3137, -0.3413).lerp(vec3(-0.2445, 0.3225, -0.3459), t),
            vec3(-0.0704, 0.4456, -0.4788).lerp(vec3(-0.0669, 0.4550, -0.4820), t),
        ];
        let obstacles: Vec<_> = collapse::chest_capsules()
            .chain(collapse::arm_capsules(arm))
            .map(Capsule::new)
            .collect();
        let path = drape(
            vec3(-0.0770, 0.4751, -0.6514).lerp(vec3(-0.0722, 0.4894, -0.6537), t),
            true,
            0.6663 - t * 0.0137,
            vec3(-0.0058, -0.9900, -0.1409).lerp(vec3(0.0194, -0.9824, -0.1860), t),
            1.,
            &obstacles,
            &[None; 2],
            None,
            None,
        );
        if let Some(old) = previous {
            for (p, q) in old.into_iter().zip(path) {
                assert!(p.distance(q) < WIDTH / 4., "jump at {step}: {p:?} to {q:?}");
            }
        }
        previous = Some(path);
    }
}

#[test]
fn lowering_from_high_aim_keeps_the_web_on_the_same_side() {
    // At 30 Hz the swivel moves 20 mm. Starting from a fresh curve
    // at the second sample sent the middle of the strap through 192 mm.
    let route = |t: f32, previous| {
        let arm = [
            vec3(-0.2017, 0.4789, -0.1084).lerp(vec3(-0.2037, 0.4739, -0.1067), t),
            vec3(-0.2019, 0.4748, -0.4284).lerp(vec3(-0.2026, 0.4609, -0.4265), t),
            vec3(-0.0337, 0.6729, -0.4368).lerp(vec3(-0.0343, 0.6588, -0.4359), t),
        ];
        let obstacles: Vec<_> = collapse::chest_capsules()
            .chain(collapse::arm_capsules(arm))
            .map(Capsule::new)
            .collect();
        drape(
            vec3(-0.0030, 0.7967, -0.5539).lerp(vec3(-0.0039, 0.7776, -0.5582), t),
            true,
            0.5365 + 0.0234 * t,
            vec3(-0.0097, -0.9757, -0.2188).lerp(vec3(-0.0099, -0.9716, -0.2365), t),
            1.,
            &obstacles,
            &[None; 2],
            None,
            previous,
        )
    };
    let a = route(0., None);
    let b = route(1., Some(&a));
    assert!(
        a.into_iter()
            .zip(b)
            .all(|(p, q)| p.distance(q) < WIDTH * 2.)
    );
}

#[test]
fn the_loose_magazine_clears_the_webbing_between_draws() {
    // At 30 Hz the falling rifle can carry the strap clear across the
    // magazine between two individually admissible poses.
    let frames = [
        (
            vec3(0.069824, 0.190316, -0.798820),
            vec3(0.004215, -0.995118, 0.098604),
            0.276655,
            Transform::from_translation(vec3(0.022255, 0.238220, -0.592132)).with_rotation(
                Quat::from_xyzw(-0.069811, 0.060978, -0.153013, 0.983867).normalize(),
            ),
        ),
        (
            vec3(0.141292, 0.084189, -0.803064),
            vec3(0.008290, -0.994056, 0.108552),
            0.130699,
            Transform::from_translation(vec3(0.038803, 0.195586, -0.628005)).with_rotation(
                Quat::from_xyzw(-0.073305, 0.050803, -0.151014, 0.984500).normalize(),
            ),
        ),
        (
            vec3(0.234512, -0.024440, -0.778145),
            vec3(0.010983, -0.993572, 0.112665),
            0.033078,
            Transform::from_translation(vec3(0.064623, 0.148584, -0.661569)).with_rotation(
                Quat::from_xyzw(-0.073061, 0.036157, -0.149270, 0.985431).normalize(),
            ),
        ),
    ];
    let paths = frames.map(|(end, down, slack, m)| {
        drape(
            end,
            true,
            slack,
            down,
            1.,
            &[],
            &[Some(m), None],
            None,
            None,
        )
        .map(|p| m.rotation.inverse() * (p - m.translation))
    });
    let half = vec3(0.027, 0.102, 0.045);
    for pair in paths.windows(2) {
        for step in 0..=16 {
            let at = |i: usize| pair[0][i].lerp(pair[1][i], step as f32 / 16.);
            for j in 0..STEPS {
                for k in 0..=4 {
                    let p = at(j).lerp(at(j + 1), k as f32 / 4.);
                    let gap = ((p - vec3(0., -0.075, -0.011)).abs() - half)
                        .max(Vec3::ZERO)
                        .length();
                    assert!(gap > WIDTH * 0.5, "gap {gap} at {p:?}");
                }
            }
        }
    }
}

#[test]
fn prone_sling_clears_both_magazines_through_the_reload() {
    use super::{AimSpring, Handling, actions};
    use crate::{net::Pose, sim, skeleton};
    let p = Pose::of(
        1,
        &sim::Player {
            height: 0.5,
            ..default()
        },
    );
    let mut clearance = f32::INFINITY;
    let mut magazine = super::handling::Magazine::default();
    let map = sim::Range::default();
    let mut front = None;
    let mut last: Vec<Vec3> = vec![];
    let mut peak = 0f32;
    let steps = (sim::RELOAD_SECONDS * 30.).round() as usize;
    for k in 0..=steps {
        let reload = k as f32 / steps as f32;
        let f = Handling {
            reload,
            ..default()
        }
        .pose(
            &p,
            fc_sim::character_profile::standard().gait,
            &AimSpring::default(),
            0.,
            None,
        );
        let gun = f.arms * ArmJoint::Rifle.pose(&f) * Transform::from_translation(RIFLE);
        let mag = f.arms * actions::magazine(&f);
        let empty = magazine
            .update(Transform::IDENTITY, &f, reload, 1. / 30., &map)
            .map(|p| f.arms * p);
        let d = f.drivers();
        let sleeves = std::array::from_fn(|i| {
            [
                d.shoulders[i],
                d.elbows[i],
                skeleton::wrist([-1., 1.][i], d.held[i], d.hands[i]),
            ]
        });
        let mesh = webbing(
            Joint::Chest.pose(&f),
            f.head(),
            gun,
            sleeves,
            [Some(mag), empty],
            &mut front,
        );
        let vertices = mesh
            .attribute(Mesh::ATTRIBUTE_POSITION)
            .unwrap()
            .as_float3()
            .unwrap();
        let now = vertices
            .iter()
            .take(24 * (STEPS + 1))
            .step_by(12)
            .map(|v| Vec3::from_array(*v))
            .collect::<Vec<_>>();
        let jump = now
            .iter()
            .zip(&last)
            .map(|(a, b)| a.distance(*b))
            .fold(0f32, f32::max);
        peak = peak.max(jump);
        last = now;
        for run in vertices.as_chunks::<{ 12 * (STEPS + 1) }>().0 {
            for pair in run.windows(24).step_by(12) {
                for edge in [0, 5, 6, 11] {
                    for sample in 0..=4 {
                        let p = Vec3::from_array(pair[edge])
                            .lerp(Vec3::from_array(pair[edge + 12]), sample as f32 / 4.);
                        for case in [Some(mag), empty].into_iter().flatten() {
                            let q = case.rotation.inverse() * (p - case.translation);
                            let delta =
                                (q + vec3(0., 0.075, 0.011)).abs() - vec3(0.027, 0.102, 0.045);
                            clearance = clearance.min(delta.max_element());
                        }
                    }
                }
            }
        }
    }
    println!("Prone webbing clearance {:.2} mm", clearance * 1000.);
    println!("Peak sling travel: {:.2} mm", 1000. * peak);
    assert!(clearance > 0. && peak < 0.04);
}
