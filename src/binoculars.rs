//! Tactical binoculars (#680): every soldier carries them. Aim looks
//! through two round lenses with a stepped zoom, a rangefinder reads the
//! distance to whatever sits under the centre, and the trigger marks that
//! spot for the team. Marks show in the world and on the minimap.
//!
//! Sits with the scope picture above the night-vision housing and below
//! the HUD, so readouts stay legible through the lenses.

use super::*;
use std::f32::consts::FRAC_PI_2;

#[derive(Component)]
pub struct BinocularMask;

#[derive(Component)]
pub struct Readout;

/// A pair of binoculars in a soldier's hands, shown only while that soldier
/// holds them (#723).
#[derive(Component)]
pub struct InHand(pub rifle_models::Owner);

/// The first-person pair: held below the view, raised to the eyes on aim.
#[derive(Component)]
pub struct ViewGlasses;

/// A first-person glove round one barrel. Its sleeve, [`ViewSleeve`], runs
/// back from it to the elbow and on to the shoulder.
#[derive(Component)]
pub struct ViewHand;

/// Which side (`-1.` left, `1.` right) a first-person binocular glove belongs to.
#[derive(Component)]
pub struct ViewBinoHand(pub f32);

/// One sleeve segment of a [`ViewHand`]'s arm, -1 left, 1 right: the
/// forearm from wrist to elbow, or the upper arm from elbow to shoulder.
#[derive(Component)]
pub struct ViewSleeve(f32, bool);

/// Centre of the dorsal padding in the firing glove (scene 1). The
/// line from the sleeve seam to this pad is the back of the hand.
const PAD: Vec3 = vec3(0.0565, -0.0185, -0.0065);

/// Bring the elbow under the barrel on the way up. The camera rig has
/// exaggerated reach at low ready, so limit the bend there as well.
fn elbow(side: f32, hand: Transform, raise: f32) -> Vec3 {
    let wrist = hand.transform_point(WRIST);
    let along = (hand.transform_point(PAD) - wrist).normalize();
    let low = vec3(side * 0.24, -0.46, -0.16);
    let reach = wrist - low;
    let bend = along.angle_between(reach).max(1e-5);
    let t = raise * raise * (3. - 2. * raise);
    let flex = (1. - t) * (62f32.to_radians() / bend).min(1.);
    wrist - along.slerp(reach.normalize(), flex) * reach.length().lerp(crate::skeleton::FOREARM, t)
}

/// The shoulders, in the camera's frame, behind and below the eyes.
fn shoulder(side: f32) -> Vec3 {
    vec3(side * 0.19, -0.2, 0.12)
}

/// The closed firing glove, the same one that holds the rifle grip.
const GLOVE: &str = "kit/hands-view.glb";
/// Sleeve attachment on the unmirrored glove, in glove space.
const WRIST: Vec3 = vec3(0.07, -0.04, 0.06);

/// Hold each barrel just ahead of the eyecup. The glove closes around
/// local Y. Point that axis back towards the eye to put the curled fingers
/// on top and the thumb and wrist below the barrel.
fn hand_pose(side: f32) -> Transform {
    let right = Transform::from_xyz(0.044, 0.003, -0.046)
        .with_rotation(Quat::from_rotation_z(4f32.to_radians()) * Quat::from_rotation_x(FRAC_PI_2));
    if side > 0. {
        right
    } else {
        // Mirror across the binoculars' centre plane.
        let mirror = Mat4::from_scale(vec3(-1., 1., 1.));
        Transform::from_matrix(mirror * right.to_matrix() * mirror).with_scale(vec3(-1., 1., 1.))
    }
}

/// The remote soldiers holding binoculars this frame, and whether each has
/// them at the eyes, as their poses show.
#[derive(Resource, Default)]
pub struct Held(pub Vec<(u64, bool, bool)>);

impl Held {
    // Only the prone hold replaces the rifle. Upright it hangs from the sling.
    pub fn get(&self, id: u64) -> Option<bool> {
        self.0.iter().find(|h| h.0 == id && h.2).map(|h| h.1)
    }
}

#[cfg(test)]
pub use crate::injury::hold_glasses as hold;

/// What a binocular part is made of.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Finish {
    /// The olive rubber armour over the barrels.
    Armour,
    /// Black rubber: eyecups, the objective hoods, the focus wheel.
    Rubber,
    /// The domed eyepiece glass, set back inside each eyecup.
    Ocular,
    /// The domed, coated objective glass, set back inside each hood.
    Objective,
}

/// Two armoured barrels, each with a rolled rubber eyecup round recessed
/// eyepiece glass, a body that widens to a rimmed objective bell, and a
/// grip ridge. A hinge axle, two bridge plates and a focus wheel join the
/// barrels (#774). The eyepieces sit at the origin and the lenses face -Z.
fn parts() -> Vec<(Mesh, Transform, Finish)> {
    use Finish::*;
    // Primitives stand along +Y; barrel parts lie along Z, eye end at +Z.
    let along = Quat::from_rotation_x(std::f32::consts::FRAC_PI_2);
    let at = |x: f32, y: f32, z: f32| Transform::from_xyz(x, y, z).with_rotation(along);
    let ring = |major: f32, minor: f32| -> Mesh {
        Torus::new(major - minor, major + minor)
            .mesh()
            .minor_resolution(12)
            .build()
    };
    // An open sleeve along Z, its walls `outer - inner` thick.
    let tube = |inner: f32, outer: f32, depth: f32| -> Mesh {
        Extrusion::new(Annulus::new(inner, outer), depth)
            .mesh()
            .build()
    };
    let open = |x: f32, z: f32| Transform::from_xyz(x, 0., z);
    // Lens glass: a flattened ball whose rim meets the sleeve's inner wall,
    // so it bulges a little and catches the light across its face.
    let lens = |radius: f32| -> Mesh { Sphere::new(radius).mesh().ico(4).unwrap() };
    let domed =
        |x: f32, z: f32, bulge: f32| Transform::from_xyz(x, 0., z).with_scale(vec3(1., 1., bulge));
    let mut parts = vec![];
    for side in [-1., 1.] {
        let x = side * 0.034;
        // The eyecup: an open sleeve with a rolled lip, the glass set back
        // inside it.
        parts.push((ring(0.0165, 0.0045), at(x, 0., -0.004), Rubber));
        parts.push((tube(0.0125, 0.0205, 0.02), open(x, -0.014), Rubber));
        parts.push((lens(0.0125), domed(x, -0.014, 0.3), Ocular));
        // The body widens from the eyepiece to the objective.
        let body = ConicalFrustum {
            radius_top: 0.0225,
            radius_bottom: 0.0275,
            height: 0.098,
        };
        parts.push((body.into(), at(x, 0., -0.073), Armour));
        parts.push((ring(0.026, 0.0028), at(x, 0., -0.092), Rubber));
        // The objective bell: a closed back, an open hood with its rim, and
        // the domed, coated glass a few millimetres inside it.
        parts.push((
            Cylinder::new(0.0305, 0.006).into(),
            at(x, 0., -0.123),
            Rubber,
        ));
        parts.push((tube(0.0236, 0.0305, 0.02), open(x, -0.136), Rubber));
        parts.push((ring(0.0285, 0.003), at(x, 0., -0.146), Rubber));
        parts.push((lens(0.0236), domed(x, -0.135, 0.2), Objective));
    }
    // The hinge: a central axle and two plates out to the barrels.
    parts.push((
        Cylinder::new(0.0105, 0.104).into(),
        at(0., 0., -0.07),
        Armour,
    ));
    for z in [-0.046, -0.104] {
        let plate = Transform::from_xyz(0., 0.001, z);
        parts.push((Cuboid::new(0.05, 0.009, 0.026).into(), plate, Armour));
    }
    // The focus wheel turns across the barrels, just ahead of the eyecups.
    let wheel = Transform::from_xyz(0., 0.0125, -0.033)
        .with_rotation(Quat::from_rotation_z(std::f32::consts::FRAC_PI_2));
    parts.push((Cylinder::new(0.012, 0.024).into(), wheel, Rubber));
    parts
}

/// Adds the binocular meshes under `parent`.
pub fn model(parent: &mut ChildSpawnerCommands, assets: &AssetServer, view: bool) {
    let paint = |color: u32, roughness: f32| StandardMaterial {
        base_color: scene::color(color),
        perceptual_roughness: roughness,
        ..default()
    };
    let armour = assets.add(paint(0x4b5337, 0.85));
    let rubber = assets.add(paint(0x17191b, 0.75));
    // Coated glass: dark, glossy, with the coating's tint in its sheen.
    let glass = |color: u32, tint: u32, reflectance: f32| StandardMaterial {
        reflectance,
        specular_tint: scene::color(tint),
        ..paint(color, 0.06)
    };
    let ocular = assets.add(glass(0x05080b, 0x8c9cb8, 0.4));
    let objective = assets.add(glass(0x080c10, 0x9c96c8, 0.5));
    for (mesh, pose, finish) in parts() {
        let material = match finish {
            Finish::Armour => armour.clone(),
            Finish::Rubber => rubber.clone(),
            Finish::Ocular => ocular.clone(),
            Finish::Objective => objective.clone(),
        };
        let mut part = parent.spawn((Mesh3d(assets.add(mesh)), MeshMaterial3d(material), pose));
        if view {
            part.insert(bevy::light::NotShadowCaster);
        }
    }
    if view {
        let glove = assets.load(GltfAssetLabel::Scene(1).from_asset(GLOVE));
        for side in [-1., 1.] {
            parent.spawn((
                WorldAssetRoot(glove.clone()),
                ViewHand,
                ViewBinoHand(side),
                hand_pose(side),
            ));
            for upper in [false, true] {
                parent.spawn((kit::model(assets, "sleeve-view"), ViewSleeve(side, upper)));
            }
        }
    }
}

/// Whether `owner` holds binoculars, and whether at the eyes.
fn holding(owner: rifle_models::Owner, p: &Player, held: &Held) -> Option<bool> {
    match owner {
        rifle_models::Owner::Local => {
            (p.health.hp > 0 && p.slot == WeaponSlot::Binoculars).then_some(p.binoculars_up())
        }
        rifle_models::Owner::Remote(id) => held.0.iter().find(|h| h.0 == id).map(|h| h.1),
        rifle_models::Owner::Fixed => None,
    }
}

/// Shows each soldier's binoculars while they hold them, raised or low.
pub fn in_hand(p: Res<Player>, held: Res<Held>, mut glasses: Query<(&InHand, &mut Visibility)>) {
    for (owner, mut visibility) in &mut glasses {
        // The local shadow follows the rendered hand, including the
        // return to the carrier after the player changes slots.
        if owner.0 == rifle_models::Owner::Local {
            continue;
        }
        let state = holding(owner.0, &p, &held);
        visibility.set_if_neq(if state.is_some() {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
}

/// Where the first-person binoculars sit in the camera's frame as they come
/// up, `raise` 0 to 1 towards the eyes, and `equip` 1 while still coming out.
fn view_pose(raise: f32, equip: f32) -> Transform {
    let t = raise * raise * (3. - 2. * raise);
    // Carried in the right hand when lowered, shifted slightly right of centre
    // so the free left side stays open until the pair rises to the eyes (#854).
    let low = vec3(0.07, -0.19, -0.46) + vec3(0.02, -0.18, 0.05) * equip * equip;
    // Lowered, the barrels lie about level and turn a little across the
    // body, so the eye sees the bridge, focus wheel and barrels side-on
    // rather than looking straight into the eyecups (#774).
    let tipped = Quat::from_euler(EulerRot::YXZ, 0.36, 0.12, -0.12);
    Transform::from_translation(low.lerp(vec3(0., -0.004, -0.05), t))
        .with_rotation(tipped.slerp(Quat::IDENTITY, t))
}

/// First-person binocular glove pose and visibility for `side` (`-1.` left,
/// `1.` right) at `raise` (0 lowered, 1 at the eyes). Lowered, only the right
/// hand carries the pair; the left hand joins only at the eyes.
fn view_hand_state(side: f32, raise: f32) -> (Transform, bool) {
    // The mask takes over when the pair reaches the eyes. On either
    // side of that boundary the free glove stays outside the camera.
    (hand_pose(side), side > 0. || raise >= 1.)
}

/// The reach takes half a second in either direction. Follow local ADS
/// or the remote flag without moving the scope threshold or the rewind.
pub(super) fn travel(current: f32, target: f32, dt: f32) -> f32 {
    let step = dt / 0.5;
    current + (target - current).clamp(-step, step)
}

#[cfg(test)]
pub(super) fn local(p: &Player, raise: f32) -> crate::injury::Figure {
    let rig = crate::injury::Rig::new(p.height, p.lean, 0.)
        .looking(p.pitch)
        .limping(p.health.limp);
    let speed = crate::injury::gait_velocity(p.speed, p.yaw, p.jumped);
    pose(
        rig,
        p.stride,
        Quat::from_rotation_y(-p.yaw) * speed,
        raise,
        fc_sim::character_profile::standard().gait,
    )
}

pub(super) fn remote(
    p: &crate::net::Pose,
    raise: f32,
    gait: fc_sim::character_profile::Gait,
) -> crate::injury::Figure {
    let rig = crate::injury::Rig::new(p.height, p.lean, 0.)
        .looking(p.pitch)
        .limping(p.limp);
    let speed = crate::injury::gait_velocity(p.speed, p.yaw, p.jumped);
    pose(
        rig,
        p.stride,
        Quat::from_rotation_y(-p.yaw) * speed,
        raise,
        gait,
    )
}

fn pose(
    rig: crate::injury::Rig,
    stride: f32,
    speed: Vec3,
    raise: f32,
    gait: fc_sim::character_profile::Gait,
) -> crate::injury::Figure {
    let mut f = crate::injury::Figure::with_gait(&rig, stride, speed, 0., raise, gait);
    lift(&mut f, raise);
    f
}

// Seat each glove behind the hood, with the padded knuckles outside
// the tapered body. Roll the entire grasp about its own optical axis.
fn grip(f: &mut crate::injury::Figure, raised: bool) {
    use crate::skeleton;
    crate::injury::hold_glasses(f, raised);
    if !raised {
        // Hang the pair beside the pouch, not across the buckle.
        f.hold.as_mut().unwrap().pair.translation.x += 0.06;
    }
    let pair = f.hold.unwrap().pair;
    let turns = f.hand_rotations();
    for (i, side) in [-1., 1.].into_iter().enumerate() {
        if i == 0 && !raised {
            // A planted prone elbow would take the free hand across the
            // glass. Start its reach with the hinge behind the wrist.
            // Looking down shortens the reach to the eyes. Keep some
            // flex in the hanging arm so it can join without whipping up.
            f.hands[i].y += (-f.look).max(0.) * 0.05;
            let wrist = skeleton::wrist(side, f.hands[i], turns[i]);
            let hint = f.shoulders[i] + vec3(-0.02, -0.28, 0.08);
            f.elbows[i] = skeleton::elbow(f.shoulders[i], wrist, f.elbows[i].lerp(hint, f.prone));
            continue;
        }
        let roll = Quat::from_rotation_z(if !raised {
            0.43
        } else if side > 0. {
            // Let the carrying wrist roll with an upward look.
            0.20 + 0.10 * f.look.max(0.)
        } else {
            -0.15
        });
        let axis = vec3(side * 0.034, 0., 0.);
        let offset = vec3(side * 0.046, -0.022, -0.093);
        let turn = pair.rotation
            * roll
            * skeleton::hand_turn(
                side,
                vec3(-side * 0.967, -0.219, 0.128),
                vec3(-side * 0.235, 0.899, 0.369),
            );
        f.hands[i] = pair.transform_point(axis + roll * offset);
        f.rolls[i] = turn * turns[i].inverse();
        let wrist = skeleton::wrist(side, f.hands[i], turn);
        f.elbows[i] = skeleton::elbow(f.shoulders[i], wrist, f.elbows[i]);
    }
}

fn lift(f: &mut crate::injury::Figure, ads: f32) {
    use crate::skeleton;
    if ads <= 0. || ads >= 1. {
        grip(f, ads >= 1.);
        kit::contact::glassing(f, ads.clamp(0., 1.));
        return;
    }
    let (mut low, mut high) = (*f, *f);
    grip(&mut low, false);
    grip(&mut high, true);
    *f = if ads > sim::SCOPE_ADS { high } else { low };
    let a = low.hold.unwrap().pair;
    let b = high.hold.unwrap().pair;
    let u = (ads / sim::SCOPE_ADS).min(1.);
    let t = u * u * (3. - 2. * u);
    // A downward look brings the objectives over the top of the
    // carrier. Bring them up beside it before turning in to the eyes.
    let bow = vec3(0.14 * (-f.look - 0.25).max(0.), 0., -0.055);
    let pair = Transform::from_translation(
        a.translation.lerp(b.translation, t) + bow * (4. * t * (1. - t)),
    )
    .with_rotation(a.rotation.slerp(b.rotation, t));
    f.hold.as_mut().unwrap().pair = pair;
    f.rolls = [Quat::IDENTITY; 2];
    let turns = f.hand_rotations();
    let start = low.hand_rotations();
    let end = high.hand_rotations();
    // Roll the carrying hand around the barrel as the cups come up.
    let axis = vec3(0.034, 0., 0.);
    let offset =
        |pair: Transform, at: Vec3| pair.rotation.inverse() * (at - pair.translation) - axis;
    let x = offset(a, low.hands[1]);
    let y = offset(b, high.hands[1]);
    let radial = x.with_z(0.).slerp(y.with_z(0.), t);
    f.hands[1] = pair.transform_point(axis + radial.with_z(x.z.lerp(y.z, t)));
    f.shoulders[1] = low.shoulders[1].lerp(high.shoulders[1], t);
    let turn =
        pair.rotation * (a.rotation.inverse() * start[1]).slerp(b.rotation.inverse() * end[1], t);
    f.rolls[1] = turn * turns[1].inverse();
    kit::contact::glassing(f, t);

    // Carry the elbow's hinge around with the upper arm, then open
    // or close the elbow in that plane. Interpolating the two grasps
    // directly passes too near the elbow and flips the forearm.
    let arm = |p: &crate::injury::Figure, turn: Quat| {
        let upper = (p.elbows[0] - p.shoulders[0]).normalize();
        let lower = (skeleton::wrist(-1., p.hands[0], turn) - p.elbows[0]).normalize();
        let hinge = upper
            .cross(lower)
            .try_normalize()
            .unwrap_or_else(|| upper.any_orthonormal_vector());
        let shoulder = Quat::from_mat3(&Mat3::from_cols(upper, hinge.cross(upper), hinge));
        let bend = upper.angle_between(lower);
        let wrist = (shoulder * Quat::from_rotation_z(bend)).inverse() * turn;
        (shoulder, bend, wrist)
    };
    let (a, flex, hand) = arm(&low, start[0]);
    let (b, bend, grip) = arm(&high, end[0]);
    // Ease the free arm at both ends without delaying the eyecups.
    let v = ads.lerp(ads * ads * (3. - 2. * ads), 0.1);
    let upper = a.slerp(b, v);
    let lower = upper * Quat::from_rotation_z(flex.lerp(bend, v));
    let turn = lower * hand.slerp(grip, v);
    f.shoulders[0] = low.shoulders[0].lerp(high.shoulders[0], v);
    f.elbows[0] = f.shoulders[0] + upper * Vec3::X * skeleton::UPPER_ARM;
    let wrist = f.elbows[0] + lower * Vec3::X * skeleton::FOREARM;
    f.hands[0] = wrist - skeleton::wrist(-1., Vec3::ZERO, turn);

    // Reach around the outside of the objective. Bow the hand path
    // out by about 9 cm midway, rotating both arm segments together so the
    // elbow keeps its bend and the fingers keep their approach angle.
    let left = low.hands[0].x.lerp(high.hands[0].x, v) - 0.35 * v * (1. - v);
    let reach = wrist - f.shoulders[0];
    let x = reach.x + left - f.hands[0].x;
    let radius = (reach.length_squared() - x * x).max(0.).sqrt();
    let target = reach.with_x(0.).normalize_or_zero() * radius + Vec3::X * x;
    let swing = Quat::from_rotation_arc(reach.normalize(), target.normalize());
    f.elbows[0] = f.shoulders[0] + swing * (f.elbows[0] - f.shoulders[0]);
    f.hands[0] += swing * reach - reach;
    f.rolls[0] = turn * turns[0].inverse();
}

/// Holds the first-person binoculars below the view, then lifts them to the
/// eyes as aim comes up; the lens view takes over once they are there.
#[allow(clippy::type_complexity)]
#[allow(clippy::too_many_arguments)]
pub fn view(
    p: Res<Player>,
    c: Res<Controls>,
    fixed: Res<Time<Fixed>>,
    watch: Res<super::watch::Watch>,
    killcam: Res<super::killcam::Killcam>,
    mut glasses: Single<(&mut Transform, &mut Visibility), With<ViewGlasses>>,
    mut hands: Query<
        (&ViewBinoHand, &mut Transform, &mut Visibility),
        (Without<ViewGlasses>, Without<ViewSleeve>),
    >,
    mut sleeves: Query<
        (&ViewSleeve, &mut Transform, &mut Visibility),
        (Without<ViewGlasses>, Without<ViewBinoHand>),
    >,
) {
    let replaying = watch.replaying() || killcam.replay.is_some();
    let ads = c.previous_ads.lerp(p.ads, fixed.overstep_fraction());
    let shown =
        !replaying && p.health.hp > 0 && p.slot == WeaponSlot::Binoculars && ads < sim::SCOPE_ADS;
    glasses.1.set_if_neq(if shown {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    });
    if shown {
        let raise = (ads / sim::SCOPE_ADS).clamp(0., 1.);
        let equip = (p.equip / sim::EQUIP_SECONDS).clamp(0., 1.);
        *glasses.0 = view_pose(raise, equip);
        for (hand, mut pose, mut vis) in &mut hands {
            let (target, visible) = view_hand_state(hand.0, raise);
            *pose = target;
            vis.set_if_neq(if visible {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            });
        }
        // Solve in the camera frame, then parent both sleeves to the pair.
        let to_glasses = glasses.0.to_matrix().inverse();
        for (sleeve, mut pose, mut vis) in &mut sleeves {
            let (hand_local, visible) = view_hand_state(sleeve.0, raise);
            vis.set_if_neq(if visible {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            });
            let hand = Transform::from_matrix(glasses.0.to_matrix() * hand_local.to_matrix());
            let bend = elbow(sleeve.0, hand, raise);
            let arm = if sleeve.1 {
                kit::segment(shoulder(sleeve.0), bend)
            } else {
                kit::segment(bend, hand.transform_point(WRIST))
            };
            *pose = Transform::from_matrix(to_glasses * arm.to_matrix());
        }
    }
}

/// Binocular state the client keeps: the zoom step, the marks shown to
/// this player and, offline, the player's own mark.
#[derive(Resource, Default)]
pub struct Binoculars {
    /// Index into [`sim::BINOCULAR_ZOOMS`].
    pub zoom: usize,
    /// The player's and their team's marks: from the server online, the
    /// local mark offline.
    pub marks: Vec<Vec3>,
    /// Offline, the player's own mark and when it was placed.
    pub offline: Option<(Vec3, f32)>,
}

impl Binoculars {
    pub fn magnification(&self) -> f32 {
        sim::BINOCULAR_ZOOMS[self.zoom.min(sim::BINOCULAR_ZOOMS.len() - 1)]
    }

    /// Wheel up zooms in, wheel down out, stopping at either end.
    pub fn step(&mut self, step: i8) {
        let top = sim::BINOCULAR_ZOOMS.len() - 1;
        self.zoom = if step < 0 {
            (self.zoom + 1).min(top)
        } else {
            self.zoom.saturating_sub(1)
        };
    }

    /// Offline marks expire on the same clock as the server's.
    pub fn place_offline(&mut self, at: Vec3, now: f32) {
        self.offline = Some((at, now));
    }

    fn offline_marks(&mut self, now: f32) -> Vec<Vec3> {
        self.offline = self
            .offline
            .filter(|&(_, set)| now - set < sim::MARK_SECONDS);
        self.offline.map(|(at, _)| at).into_iter().collect()
    }
}

/// The field of view through binoculars `magnification` times as strong
/// as the bare eye's `base`, blended in as they come up (`raised` 0 to 1).
pub fn fov(base: f32, magnification: f32, raised: f32) -> f32 {
    let narrow = 2. * ((base / 2.).tan() / magnification).atan();
    base + (narrow - base) * raised.clamp(0., 1.)
}

const MASK_HEIGHT: u32 = 360;

/// Opacity for each pixel of a `width` x `height` view, row by row: dark
/// outside two overlapping round lenses, with a thin crosshair and range
/// ticks in the middle.
fn binocular_mask(width: u32, height: u32) -> Vec<u8> {
    let (w, h) = (width as f32, height as f32);
    let centre = vec2(w / 2., h / 2.);
    let radius = 0.45 * h;
    let apart = 0.34 * h;
    let mut alpha = Vec::with_capacity((width * height) as usize);
    for y in 0..height {
        for x in 0..width {
            let p = vec2(x as f32 + 0.5, y as f32 + 0.5) - centre;
            let d = (p - vec2(-apart, 0.))
                .length()
                .min((p - vec2(apart, 0.)).length())
                / radius;
            let rim = ((d - 0.93) / 0.07).clamp(0., 1.);
            let thin = 0.0016 * h;
            let cross = (p.y.abs() < thin && p.x.abs() < 0.12 * h)
                || (p.x.abs() < thin && p.y.abs() < 0.12 * h && p.y.abs() > 0.02 * h);
            // Range ticks under the centre, one every 3% of the height.
            let ticks = p.y > 0.04 * h
                && p.y < 0.16 * h
                && (p.y / (0.03 * h)).fract() < 0.1
                && p.x.abs() < 0.015 * h;
            let line = if cross || ticks { 0.85 } else { 0. };
            alpha.push((rim.max(line) * 255.).round() as u8);
        }
    }
    alpha
}

fn mask_image(width: u32, height: u32) -> Image {
    use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
    Image::new(
        Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        binocular_mask(width, height)
            .into_iter()
            .flat_map(|a| [0, 0, 0, a])
            .collect(),
        TextureFormat::Rgba8UnormSrgb,
        default(),
    )
}

pub fn spawn(commands: &mut Commands) {
    commands.spawn((
        BinocularMask,
        ImageNode::default(),
        GlobalZIndex(-30),
        bevy::ui::FocusPolicy::Pass,
        Node {
            position_type: PositionType::Absolute,
            display: Display::None,
            width: percent(100.),
            height: percent(100.),
            ..default()
        },
    ));
    commands.spawn((
        Readout,
        Text::default(),
        TextFont::from_font_size(16.),
        TextColor(scene::color(hud_style::WARN_AMBER)),
        TextShadow::default(),
        GlobalZIndex(-20),
        bevy::ui::FocusPolicy::Pass,
        Node {
            position_type: PositionType::Absolute,
            display: Display::None,
            left: percent(50.),
            top: percent(66.),
            width: px(240),
            margin: UiRect::left(px(-120)),
            justify_content: JustifyContent::Center,
            ..default()
        },
        TextLayout::justify(Justify::Center),
    ));
}

/// The rangefinder's line: the zoom step and the distance to the spot under
/// the centre, or dashes when the line of sight ends in open sky.
pub fn readout(magnification: f32, range: Option<f32>) -> String {
    match range {
        Some(metres) => format!("{magnification:.0}x   RANGE {metres:.0} m"),
        None => format!("{magnification:.0}x   RANGE ---"),
    }
}

/// Shows the lenses and the rangefinder while the player looks through the
/// binoculars, and gathers the marks to draw.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub fn update(
    p: Res<Player>,
    map: Res<Range>,
    link: Option<Res<net::Client>>,
    watch: Res<super::watch::Watch>,
    killcam: Res<super::killcam::Killcam>,
    c: Res<Controls>,
    window: Single<&Window>,
    mut state: ResMut<Binoculars>,
    mut images: ResMut<Assets<Image>>,
    mut mask: Single<(&mut ImageNode, &mut Node), (With<BinocularMask>, Without<Readout>)>,
    mut text: Single<(&mut Text, &mut Node), (With<Readout>, Without<BinocularMask>)>,
) {
    state.marks = match link.as_deref() {
        Some(link) => link.marks.clone(),
        None => state.offline_marks(c.elapsed),
    };
    let replaying = watch.replaying() || killcam.replay.is_some();
    let up = !replaying && p.health.hp > 0 && p.binoculars_up();
    let display = if up { Display::Flex } else { Display::None };
    mask.1.display = display;
    text.1.display = display;
    if !up {
        return;
    }
    let size = window.size();
    if size.min_element() >= 1. {
        let width = (MASK_HEIGHT as f32 * size.x / size.y).round().max(1.) as u32;
        if images.get(&mask.0.image).map(|i| i.width()) != Some(width) {
            mask.0.image = images.add(mask_image(width, MASK_HEIGHT));
        }
    }
    let range = p.binocular_target(&map).map(|at| p.eye().distance(at));
    text.0.0 = readout(state.magnification(), range);
}

/// Draws each mark as an amber post with a diamond on top, so the team can
/// find it across the map.
pub fn draw_marks(state: Res<Binoculars>, mut gizmos: Gizmos) {
    let amber = scene::color(hud_style::WARN_AMBER);
    for &at in &state.marks {
        let top = at + Vec3::Y * 2.5;
        gizmos.line(at, top, amber);
        let r = 0.35;
        let corners = [
            top + Vec3::Y * r,
            top + Vec3::X * r,
            top - Vec3::Y * r,
            top - Vec3::X * r,
            top + Vec3::Y * r,
        ];
        gizmos.linestrip(corners, amber);
        gizmos.sphere(at, 0.12, amber);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eyecups_follow_the_face_and_the_gloves_clear_the_wheel() {
        use crate::injury::{Figure, Rig};
        use crate::skeleton::*;
        for height in [1.75, 1.25, 0.68] {
            for pitch in [-0.45, 0., 0.45] {
                let mut f = Figure::with_aim(
                    &Rig::new(height, 0., 0.).looking(pitch),
                    0.,
                    Vec3::ZERO,
                    0.,
                    1.,
                );
                hold(&mut f, true);
                let pair = f.arms * f.hold.unwrap().pair;
                let local = |v| pair.rotation.inverse() * (v - pair.translation);
                let eye = local(f.head().transform_point(vec3(0., 0.65, -0.114)));
                assert!(
                    eye.xy().length() < 0.005 && (0.025..0.035).contains(&eye.z),
                    "{eye}"
                );
                let d = f.drivers();
                let bones = solve(&d);
                let wheel = vec3(0., 0.0125, -0.033);
                for i in [FINGER2_1_L, FINGER2_1_R] {
                    let knuckle = local(bones[i].translation);
                    assert!(knuckle.y < 0.018 && knuckle.z < -0.032, "{knuckle}");
                    for b in i..i + 12 {
                        let tip = local(bones[b].transform_point(BONES[b].tail - BONES[b].head));
                        assert!(tip.distance(wheel) > 0.022, "{tip} on wheel");
                        assert!(tip.x * knuckle.x > 0., "{tip} across bridge");
                    }
                }
                if height > 1.5 && pitch == 0. {
                    let [left, right] = d.elbows.map(local);
                    assert!(
                        (0.036..0.05).contains(&(left.y - right.y)),
                        "{left} {right}"
                    );
                    assert!(left.x.abs() - right.x > 0.04);
                }
            }
        }
    }

    #[test]
    fn a_soldier_glasses_with_dropped_spread_elbows_and_thumbs_under_the_barrels() {
        use crate::injury::{Figure, Rig};
        use crate::skeleton::*;
        let tips = [
            [
                FINGER1_3_L,
                FINGER2_3_L,
                FINGER3_3_L,
                FINGER4_3_L,
                FINGER5_3_L,
            ],
            [
                FINGER1_3_R,
                FINGER2_3_R,
                FINGER3_3_R,
                FINGER4_3_R,
                FINGER5_3_R,
            ],
        ];
        for raised in [true, false] {
            let mut f = Figure::with_aim(
                &Rig::new(1.75, 0., 0.),
                0.,
                Vec3::ZERO,
                0.,
                f32::from(raised),
            );
            hold(&mut f, raised);
            let d = f.drivers();
            let posed = solve(&d);
            // Everything in the binoculars' own frame: barrels along -Z.
            let pair = (f.arms * f.hold.unwrap().pair).to_matrix();
            let local = |v: Vec3| pair.inverse().transform_point3(v);
            for (i, side) in [-1f32, 1.].into_iter().enumerate() {
                if !raised && i == 0 {
                    // Lowered, the right hand carries the pair alone.
                    let shoulder = crate::injury::shoulder(side);
                    assert!(f.hands[i].y < shoulder.y - 0.5, "the free arm hangs");
                    assert!((f.hands[i].x - shoulder.x).abs() < 0.1, "at the side");
                    continue;
                }
                let hand = local(d.held[i]);
                let wrist = local(posed[[WRIST_L, WRIST_R][i]].translation);
                let elbow = local(posed[[LOWERARM01_L, LOWERARM01_R][i]].translation);
                assert!(
                    elbow.y < hand.y - 0.12,
                    "{raised} {side}: elbow drops {elbow}"
                );
                assert!(
                    elbow.x * side > hand.x * side + 0.08,
                    "{raised} {side}: elbow spreads {elbow}"
                );
                assert!(
                    !raised || elbow.x * side < 0.2,
                    "{raised} {side}: elbow tucked, not winged {elbow}"
                );
                assert!(
                    (wrist - elbow).x * side < -0.05,
                    "{raised} {side}: forearm rises inwards"
                );
                assert!(wrist.y < -0.03, "{raised} {side}: wrist under the barrel");
                let bend = (wrist - elbow)
                    .angle_between(pair.inverse().transform_vector3(d.hands[i] * forearm(side)));
                assert!(bend.to_degrees() < 45., "{raised} wrist bends {bend} rad");
                if raised && i == 0 {
                    let index = local(posed[FINGER2_1_L].translation);
                    let ring = local(posed[FINGER4_1_L].translation);
                    assert!(
                        index.z < -0.055 && ring.z > -0.118 && ring.y < 0.021,
                        "eyecup/objective clearance {index} {ring}"
                    );
                    assert!(
                        bend.to_degrees() < 15.,
                        "support wrist bends {} deg",
                        bend.to_degrees()
                    );
                    assert!(elbow.z < -0.15, "elbow behind the objective {elbow}");
                }
                if raised && i == 1 {
                    assert!(
                        bend.to_degrees() < 32.,
                        "right wrist bends {} deg",
                        bend.to_degrees()
                    );
                }
                let barrel = vec2(side * 0.034, 0.);
                for (finger, &bone) in tips[i].iter().enumerate() {
                    let t = posed[bone];
                    let tip =
                        local(t.translation + t.rotation * (BONES[bone].tail - BONES[bone].head));
                    let off_axis = tip.xy().distance(barrel);
                    assert!(
                        (0.029..0.039).contains(&off_axis),
                        "{raised} {side} {finger}: off the barrel {tip}"
                    );
                    // Fingertips may reach the back of the objective bell
                    // but not its hood, which starts at -0.126.
                    assert!(
                        tip.z > -0.125,
                        "{raised} {side} {finger}: over the lens {tip}"
                    );
                    if !raised && finger != 0 {
                        // The index hooks around the rubber and the last two
                        // fingers close progressively more tightly.
                        let first = posed[bone - 2];
                        let a = first.rotation * (BONES[bone - 1].head - BONES[bone - 2].head);
                        let b = t.rotation * (BONES[bone].tail - BONES[bone].head);
                        let curl = a.angle_between(b).to_degrees();
                        assert!(
                            curl > [0., 78., 84., 90., 114.][finger],
                            "carry finger {finger} bends {curl} degrees"
                        );
                        if finger == 4 {
                            let index = posed[FINGER2_3_R];
                            let start = local(index.transform_point(
                                BONES[FINGER2_3_R].tail - BONES[FINGER2_3_R].head,
                            ));
                            assert!(
                                tip.x - start.x > 0.045 && start.z - tip.z < 0.071,
                                "carry fingertips {start} {tip}"
                            );
                        }
                    }
                    if finger == 0 {
                        assert!(tip.y < -0.005, "{raised} {side}: thumb beneath {tip}");
                    } else {
                        assert!(tip.y > 0.01, "{raised} {side} {finger}: over the top {tip}");
                    }
                }
            }
            // Raised, one hand a little ahead of the other.
            assert!(
                !raised || f.hands[0].z < f.hands[1].z - 0.015,
                "{raised}: left hand leads"
            );
        }
    }

    #[test]
    fn each_lens_is_domed_glass_set_back_inside_its_open_sleeve() {
        let parts = parts();
        let glass: Vec<_> = parts
            .iter()
            .filter(|p| matches!(p.2, Finish::Objective | Finish::Ocular))
            .collect();
        assert_eq!(glass.len(), 4);
        for (_, at, finish) in glass {
            // The dome's crown, towards the open end.
            let objective = *finish == Finish::Objective;
            let radius = if objective { 0.0236 } else { 0.0125 };
            let crown = at.translation.z + if objective { -1. } else { 1. } * radius * at.scale.z;
            assert!(
                at.scale.z > 0.1 && at.scale.z < 0.5,
                "domed, not a flat disc"
            );
            if objective {
                // The hood's rim lies at -0.146; the glass sits well inside.
                assert!(crown > -0.143 && crown < -0.135, "objective at {crown}");
            } else {
                assert!(crown < -0.006 && crown > -0.024, "ocular at {crown}");
            }
        }
    }

    #[test]
    fn zoom_steps_narrow_the_view_by_their_magnification() {
        let base = 1.05;
        assert_eq!(fov(base, 8., 0.), base, "lowered, the view is unchanged");
        for mag in sim::BINOCULAR_ZOOMS {
            let narrow = fov(base, mag, 1.);
            let ratio = (base / 2.).tan() / (narrow / 2.).tan();
            assert!((ratio - mag).abs() < 1e-3, "{mag}x gave {ratio}");
        }
        let halfway = fov(base, 8., 0.5);
        assert!(halfway < base && halfway > fov(base, 8., 1.));
    }

    #[test]
    fn the_wheel_steps_through_the_zooms_and_stops_at_either_end() {
        let mut b = Binoculars::default();
        assert_eq!(b.magnification(), 4.);
        b.step(-1);
        assert_eq!(b.magnification(), 8.);
        b.step(-1);
        b.step(-1);
        assert_eq!(b.magnification(), 12., "stops at the strongest");
        b.step(1);
        b.step(1);
        b.step(1);
        assert_eq!(b.magnification(), 4., "stops at the weakest");
    }

    #[test]
    fn an_offline_mark_expires_with_the_server_clock() {
        let mut b = Binoculars::default();
        b.place_offline(Vec3::ONE, 10.);
        assert_eq!(b.offline_marks(10. + sim::MARK_SECONDS - 0.1), [Vec3::ONE]);
        b.place_offline(Vec3::X, 20.);
        assert_eq!(b.offline_marks(21.), [Vec3::X], "a new mark replaces it");
        assert!(b.offline_marks(20. + sim::MARK_SECONDS).is_empty());
    }

    #[test]
    fn the_rangefinder_reads_metres_or_dashes_for_open_sky() {
        assert_eq!(readout(8., Some(245.4)), "8x   RANGE 245 m");
        assert_eq!(readout(12., None), "12x   RANGE ---");
    }

    #[test]
    fn binoculars_show_only_in_the_hands_that_hold_them() {
        let mut p = Player::default();
        let held = Held(vec![(7, true, false), (9, false, true)]);
        use rifle_models::Owner;
        assert_eq!(holding(Owner::Local, &p, &held), None, "the rifle first");
        assert!(p.switch_weapon(WeaponSlot::Binoculars));
        assert_eq!(holding(Owner::Local, &p, &held), Some(false));
        p.ads = 1.;
        assert_eq!(holding(Owner::Local, &p, &held), Some(true));
        p.health.hp = 0;
        assert_eq!(holding(Owner::Local, &p, &held), None, "dropped on death");
        assert_eq!(holding(Owner::Remote(7), &p, &held), Some(true));
        assert_eq!(holding(Owner::Remote(9), &p, &held), Some(false));
        assert_eq!(holding(Owner::Remote(8), &p, &held), None);
        assert_eq!(holding(Owner::Fixed, &p, &held), None);
        let at = |raised| {
            let mut f = crate::injury::Body::player(&Player::default()).figure;
            hold(&mut f, raised);
            f.hold.unwrap().pair.translation
        };
        assert!(at(true).y > at(false).y + 0.2, "raised to the eyes");
    }

    #[test]
    fn the_first_person_pair_rises_from_below_the_view_to_the_eyes() {
        let (low, high) = (view_pose(0., 0.), view_pose(1., 0.));
        assert!(low.translation.y < -0.1 && low.translation.z < -0.25);
        assert!(high.translation.length() < 0.06, "at the eyes");
        assert!(
            view_pose(0., 1.).translation.y < low.translation.y,
            "still coming out"
        );
        // Lowered, the barrels lie across the line of sight, so the eye sees
        // them side-on and not as two discs down the eyecups (#774).
        let barrels = low.rotation * Vec3::NEG_Z;
        let sight = low.translation.normalize();
        assert!(barrels.angle_between(sight) > 0.6, "{barrels} vs {sight}");
        assert!(barrels.y.abs() < 0.2, "about level: {barrels}");
        // The eyepieces stay behind the lenses, so the far rims face away.
        let rim = parts()
            .iter()
            .map(|p| p.1.translation.z)
            .fold(0f32, f32::min);
        assert!(rim < -0.12);
    }

    #[test]
    fn each_glove_stays_on_its_barrel_ahead_of_the_eyes() {
        let glove = gltf::Gltf::open(format!("assets/{GLOVE}")).unwrap();
        for side in [-1., 1.] {
            let hand = hand_pose(side);
            assert!(hand.transform_point(WRIST).y < 0., "wrist below the barrel");
            let mut over_barrel = false;
            for node in glove.scenes().nth(1).unwrap().nodes() {
                for part in node.mesh().unwrap().primitives() {
                    let reader = part.reader(|_| glove.blob.as_deref());
                    for vertex in reader.read_positions().unwrap() {
                        let p = hand.transform_point(Vec3::from_array(vertex));
                        assert!(p.x * side > 0., "gloves overlap at {p}");
                        assert!(p.z < 0., "glove behind the eyecup at {p}");
                        over_barrel |= p.y > 0.025 && p.x.abs() < 0.034;
                    }
                }
            }
            assert!(over_barrel, "fingers must curl over the barrel");
        }
    }

    #[test]
    fn the_first_person_binoculars_are_carried_in_one_hand_when_lowered_and_two_when_raised() {
        for step in (0..=100).chain((0..100).rev()) {
            let raise = step as f32 / 100.;
            for side in [-1., 1.] {
                let (local, visible) = view_hand_state(side, raise);
                assert_eq!(visible, side > 0. || step == 100);
                if visible {
                    let hand = Transform::from_matrix(
                        view_pose(raise, 0.).to_matrix() * local.to_matrix(),
                    );
                    let wrist = hand.transform_point(WRIST);
                    let fore = wrist - elbow(side, hand, raise);
                    let bend = fore
                        .angle_between(hand.transform_point(PAD) - wrist)
                        .to_degrees();
                    assert!(
                        bend < if step == 100 { 1. } else { 70. },
                        "{side} at {raise}: {bend}"
                    );
                }
            }
        }
    }

    #[test]
    fn binocular_reach_and_reversal_are_continuous() {
        use crate::skeleton::*;
        let mut peak = 0f32;
        for hz in [30, 60, 120] {
            let dt = 1. / hz as f32;
            for snapshot in [false, true] {
                let mut p = Player {
                    slot: WeaponSlot::Binoculars,
                    ..default()
                };
                let mut progress = 0.;
                let mut previous: Option<[Vec3; 2]> = None;
                // Reverse once part way through a raise, then do a full cycle.
                for (target, frames) in [
                    (0., 1),
                    (1., hz / 5),
                    (0., hz / 4),
                    (1., hz / 2),
                    (0., hz / 2),
                ] {
                    for _ in 0..frames {
                        p.ads = if snapshot {
                            target
                        } else {
                            p.ads + (target - p.ads).clamp(-5. * dt, 5. * dt)
                        };
                        progress = travel(progress, p.ads, dt);
                        let figure = if snapshot {
                            super::remote(
                                &crate::net::Pose::of(1, &p),
                                progress,
                                fc_sim::character_profile::standard().gait,
                            )
                        } else {
                            super::local(&p, progress)
                        };
                        kit::collapse::tests::check_action(&figure);
                        let b = solve(&figure.drivers());
                        let forearms = [[LOWERARM01_L, WRIST_L], [LOWERARM01_R, WRIST_R]]
                            .map(|[a, w]| b[w].translation - b[a].translation);
                        if let Some(old) = previous {
                            for (a, b) in old.into_iter().zip(forearms) {
                                peak = peak.max(a.angle_between(b).to_degrees() / dt);
                            }
                        }
                        previous = Some(forearms);
                    }
                    if frames == hz / 2 {
                        assert!((progress - target).abs() < 1e-5);
                    }
                }
            }
        }
        println!("Binocular forearm peak {peak:.1}°/s");
        assert!(peak < 400.);
    }

    #[test]
    fn raising_the_pair_keeps_both_wrists_within_human_range() {
        use crate::skeleton::*;
        let mut worst = [0f32; 2];
        for step in (0..=100).chain((0..100).rev()) {
            let ads = step as f32 / 100.;
            let f = super::local(
                &Player {
                    ads,
                    slot: WeaponSlot::Binoculars,
                    ..default()
                },
                ads,
            );
            kit::collapse::tests::check_action(&f);
            let d = f.drivers();
            let b = solve(&d);
            for (i, side) in [-1., 1.].into_iter().enumerate() {
                let elbow = b[[LOWERARM01_L, LOWERARM01_R][i]].translation;
                let w = b[[WRIST_L, WRIST_R][i]];
                let bend = (w.translation - elbow)
                    .angle_between(w.rotation * forearm(side))
                    .to_degrees();
                worst[i] = worst[i].max(bend);
                if ads == 1. {
                    assert!(bend < [15., 32.][i], "{side}: {bend}°");
                }
            }
        }
        assert!(worst.into_iter().all(|b| b < 70.), "{worst:?}");
    }

    #[test]
    fn two_lenses_are_clear_beside_the_centre_and_dark_outside() {
        let (w, h) = (640u32, 360u32);
        let mask = binocular_mask(w, h);
        let at = |x: u32, y: u32| mask[(y * w + x) as usize];
        let (cx, cy) = (w / 2, h / 2);
        assert_eq!(at(cx + 30, cy - 30), 0, "clear in the middle");
        assert_eq!(at(cx - 200, cy - 40), 0, "the left lens is clear");
        assert_eq!(at(cx + 200, cy - 40), 0, "the right lens is clear");
        assert_eq!(at(5, 5), 255, "dark in the corner");
        assert_eq!(at(cx, 2), 255, "dark above, where the lenses meet");
        assert!(at(cx + 20, cy) > 200, "a crosshair crosses the centre");
        assert_eq!(at(cx + 1, cy + 1), 0, "the crosshair is thin");
    }
}
