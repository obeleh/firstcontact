//! The Grenadier's rocket launcher as the player sees it: the tube and its
//! encased round, the hands that change that round in three stages, the
//! optical sight with its stadia lines, and rockets in flight.
//!
//! The rules live in [`sim::rocket`]. Rockets here are drawn by flying the
//! server's launch on with the same steps, for nothing guides them.
use super::*;
use crate::sim::rocket::{self, Launch, Rocket, Stage};
use std::f32::consts::FRAC_PI_2;

/// Whose launcher a model is.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Holder {
    /// The player's own, in the first-person view.
    View,
    Soldier(rifle_models::Owner),
}

/// A launcher, shown only while its holder has it in hand.
#[derive(Component)]
pub struct Launcher(pub Holder);

/// The encased round latched onto a launcher's rear.
#[derive(Component)]
pub struct Round(Holder);

/// A first-person glove, -1 left, 1 right.
#[derive(Component)]
pub struct Hand(f32);

/// A sleeve segment of a first-person arm: the forearm, or the upper arm.
#[derive(Component)]
pub struct Sleeve(f32, bool);

/// What a launcher looks like now.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Carry {
    pub loaded: bool,
    /// Seconds of the reload left; zero when not reloading.
    pub left: f32,
}

/// The remote soldiers with a launcher in hand this frame.
#[derive(Resource, Default)]
pub struct Held(pub Vec<(u64, Carry)>);
impl Held {
    pub fn get(&self, id: u64) -> Option<Carry> {
        self.0.iter().find(|h| h.0 == id).map(|h| h.1)
    }
    pub fn update(&mut self, poses: &[net::Pose]) {
        self.0 = poses
            .iter()
            .filter(|p| p.alive() && p.rocket)
            .map(|p| (p.id, Carry::of(p)))
            .collect();
    }
}
impl Carry {
    pub fn of(pose: &net::Pose) -> Self {
        Self {
            loaded: pose.ammo > 0,
            left: pose.reload,
        }
    }
    pub fn local(p: &Player) -> Option<Self> {
        (p.health.hp > 0 && p.slot == WeaponSlot::Rocket).then_some(Self {
            loaded: p.rocket_loaded,
            left: p.rocket_reload,
        })
    }
}

/// Where the tube meets the round, along the bore from the shoulder rest.
const LATCH: f32 = 0.12;
/// How far a round turns in the latch.
const TWIST: f32 = 0.9;
/// The sight's eyepiece in the launcher's frame.
const EYEPIECE: Vec3 = vec3(-0.098, 0.062, -0.1);
/// Hands on the pistol grip and the fore grip.
const GRIP: Vec3 = vec3(0., -0.115, -0.2);
const FORE: Vec3 = vec3(0., -0.115, -0.4);
const WRIST: Vec3 = vec3(0.07, -0.04, 0.06);

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

/// How far the launcher has come off the shoulder for a reload, 0 to 1.
fn lowered(left: f32) -> f32 {
    if left <= 0. {
        return 0.;
    }
    smooth((rocket::RELOAD_SECONDS - left) / 0.45) * smooth(left / 0.45)
}

/// The round in the launcher's frame, or `None` while the hand is away for
/// a new one: the spent case turns, slides back and drops; the new one is
/// brought up, slid home and turned until it locks.
fn round_pose(left: f32) -> Option<Transform> {
    if left <= 0. {
        return Some(Transform::IDENTITY);
    }
    let (stage, t) = Stage::at(left);
    let (turn, back, fall) = match stage {
        Stage::Unlatch => {
            let fall = ((t - 0.78) / 0.22).max(0.);
            (
                smooth((t - 0.3) / 0.25),
                smooth((t - 0.55) / 0.25),
                fall * fall,
            )
        }
        Stage::Load if t < 0.2 => return None,
        Stage::Load => (
            1.,
            1. - smooth((t - 0.65) / 0.3),
            1. - smooth((t - 0.2) / 0.4),
        ),
        Stage::Lock => (1. - smooth((t - 0.12) / 0.35), 0., 0.),
    };
    Some(
        Transform::from_translation(vec3(0., -0.55 * fall, 0.2 * back + 0.12 * fall))
            .with_rotation(Quat::from_rotation_z(TWIST * turn) * Quat::from_rotation_x(0.5 * fall)),
    )
}

/// The left hand in the launcher's frame: on the fore grip, or under the
/// round it is changing.
fn left_hand(left: f32) -> Transform {
    let fore = Transform::from_translation(FORE);
    if left <= 0. {
        return fore;
    }
    // Under the case, palm up; the empty hand is where a round would be.
    let round = round_pose(left).unwrap_or(Transform::from_xyz(0.05, -0.6, 0.3));
    let under = Transform::from_translation(round.translation + vec3(0., -0.062, LATCH + 0.2))
        .with_rotation(Quat::from_rotation_x(-FRAC_PI_2) * Quat::from_rotation_y(0.35));
    let on = smooth((rocket::RELOAD_SECONDS - left) / 0.35) * smooth(left / 0.45);
    Transform {
        translation: fore.translation.lerp(under.translation, on),
        rotation: fore.rotation.slerp(under.rotation, on),
        scale: Vec3::ONE,
    }
}

/// The launcher across the body with its breech towards the left hand.
/// `joint` is where the latch then sits.
fn across(joint: Vec3) -> Transform {
    let turn = Quat::from_euler(EulerRot::YXZ, -1.32, 0.1, 0.12);
    Transform::from_translation(joint - turn * (Vec3::Z * LATCH)).with_rotation(turn)
}

fn between(a: Transform, b: Transform, t: f32) -> Transform {
    Transform {
        translation: a.translation.lerp(b.translation, t),
        rotation: a.rotation.slerp(b.rotation, t),
        scale: Vec3::ONE,
    }
}

/// The first-person launcher in the camera's frame. `raise` brings the
/// sight to the eye and `equip` is 1 while it is still coming up.
fn view_pose(raise: f32, equip: f32, left: f32) -> Transform {
    let hip = Transform::from_xyz(0.225, -0.185, -0.17).with_rotation(Quat::from_euler(
        EulerRot::YXZ,
        0.05,
        -0.02,
        0.,
    ));
    let sighted = Transform::from_translation(vec3(0., 0., -0.05) - EYEPIECE);
    let held = between(hip, sighted, smooth(raise));
    let mut pose = between(held, across(vec3(-0.07, -0.13, -0.68)), lowered(left));
    // It swings up from low beside the body.
    let down = smooth(equip);
    pose.translation += vec3(0.1, -0.5, 0.05) * down;
    pose.rotation *= Quat::from_rotation_x(-0.7 * down);
    pose
}

/// A third-person soldier's launcher in the `Joint::Arms` frame.
fn worn_pose(left: f32) -> Transform {
    let shouldered = Transform::from_xyz(0.185, 0.56, -0.02);
    between(shouldered, across(vec3(-0.02, 0.3, -0.36)), lowered(left))
}

/// Puts a third-person soldier's hands on the launcher.
pub fn hold(figure: &mut injury::Figure, carry: Carry) {
    let worn = worn_pose(carry.left);
    figure.raise = Vec3::ZERO;
    figure.hands[1] = worn.transform_point(GRIP);
    figure.hands[0] = worn.transform_point(left_hand(carry.left).translation);
    for (i, side) in [(0, -1.), (1, 1.)] {
        let from = injury::shoulder(side);
        let hang = vec3(side * 0.1, -0.14, 0.02);
        figure.elbows[i] = from.lerp(figure.hands[i], 0.48) + hang;
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Finish {
    /// Olive drab paint on the tube.
    Paint,
    /// The lighter green of the disposable round's case.
    Case,
    /// Matte black grips, pads and caps.
    Rubber,
    /// Worn steel: latch, bolts, the spotting rifle.
    Steel,
    /// The yellow band of a high explosive round.
    Band,
    Glass,
}

type Part = (Mesh, Transform, Finish);

fn along(x: f32, y: f32, z: f32) -> Transform {
    Transform::from_xyz(x, y, z).with_rotation(Quat::from_rotation_x(FRAC_PI_2))
}
/// A bar of radius `r` along the bore from `from` to `to`.
fn bar(x: f32, y: f32, r: f32, from: f32, to: f32, finish: Finish) -> Part {
    let mesh = Cylinder::new(r, (to - from).abs())
        .mesh()
        .resolution(28)
        .build();
    (mesh, along(x, y, (from + to) / 2.), finish)
}
fn ring(x: f32, y: f32, r: f32, wire: f32, z: f32, finish: Finish) -> Part {
    let mesh = Torus::new(r - wire, r + wire)
        .mesh()
        .minor_resolution(10)
        .build();
    (mesh, along(x, y, z), finish)
}
/// An open tube, so the muzzle and the breech read as hollow.
fn pipe(r: f32, wall: f32, from: f32, to: f32, finish: Finish) -> Part {
    let mesh = Extrusion::new(Annulus::new(r - wall, r), (to - from).abs())
        .mesh()
        .build();
    (mesh, Transform::from_xyz(0., 0., (from + to) / 2.), finish)
}
fn block(size: Vec3, at: Vec3, finish: Finish) -> Part {
    let mesh = Cuboid::from_size(size).into();
    (mesh, Transform::from_translation(at), finish)
}

/// The reusable launcher: tube, sight on its left, spotting rifle on its
/// right, two grips and the shoulder rest. The bore runs along -Z.
fn tube_parts() -> Vec<Part> {
    use Finish::*;
    let mut parts = vec![
        pipe(0.045, 0.004, -0.56, LATCH, Paint),
        ring(0., 0., 0.0465, 0.005, -0.557, Rubber),
        ring(0., 0., 0.0465, 0.0035, -0.33, Steel),
        ring(0., 0., 0.0465, 0.0035, -0.1, Steel),
        // The latch: a steel collar with two lugs.
        pipe(0.052, 0.007, LATCH - 0.035, LATCH, Steel),
        block(
            vec3(0.02, 0.014, 0.026),
            vec3(0., 0.056, LATCH - 0.016),
            Steel,
        ),
        block(
            vec3(0.02, 0.014, 0.026),
            vec3(0., -0.056, LATCH - 0.016),
            Steel,
        ),
        // Shoulder rest.
        block(vec3(0.07, 0.022, 0.13), vec3(0., -0.056, 0.01), Rubber),
        // Trigger housing under the tube, its guard and trigger.
        block(vec3(0.034, 0.03, 0.27), vec3(0., -0.058, -0.29), Paint),
        block(vec3(0.008, 0.005, 0.06), vec3(0., -0.112, -0.255), Steel),
        block(vec3(0.006, 0.026, 0.006), vec3(0., -0.086, -0.238), Steel),
        // The spotting rifle beside the tube.
        block(vec3(0.026, 0.034, 0.17), vec3(0.064, 0.004, -0.22), Steel),
        bar(0.064, 0.006, 0.0085, -0.58, -0.3, Steel),
        ring(0.064, 0.006, 0.0085, 0.003, -0.575, Steel),
        block(vec3(0.02, 0.012, 0.03), vec3(0.053, 0.004, -0.47), Paint),
    ];
    for grip in [GRIP, FORE] {
        let lean = Quat::from_rotation_x(-0.16);
        parts.push((
            Capsule3d::new(0.0165, 0.075).into(),
            Transform::from_translation(grip).with_rotation(lean),
            Rubber,
        ));
    }
    // The optical sight on its bracket.
    let (x, y) = (EYEPIECE.x, EYEPIECE.y);
    parts.extend([
        block(vec3(0.052, 0.012, 0.05), vec3(-0.06, 0.036, -0.2), Steel),
        block(vec3(0.036, 0.05, 0.12), vec3(x, y, -0.2), Paint),
        bar(x, y, 0.0155, -0.155, -0.1, Rubber),
        ring(x, y, 0.0165, 0.004, -0.102, Rubber),
        bar(x, y, 0.0125, -0.106, -0.1005, Glass),
        bar(x, y, 0.021, -0.3, -0.25, Paint),
        ring(x, y, 0.0205, 0.003, -0.3, Rubber),
        bar(x, y, 0.0185, -0.3015, -0.297, Glass),
        bar(x, y + 0.03, 0.009, -0.215, -0.2, Steel),
    ]);
    // Folding iron sights on top.
    for z in [-0.5, -0.06] {
        parts.push(block(
            vec3(0.006, 0.03, 0.004),
            vec3(-0.03, 0.054, z),
            Steel,
        ));
    }
    parts
}

/// The encased round: a sealed case with a flared venturi behind.
fn round_parts() -> Vec<Part> {
    use Finish::*;
    let bell = ConicalFrustum {
        radius_top: 0.066,
        radius_bottom: 0.05,
        height: 0.07,
    };
    vec![
        pipe(0.049, 0.004, LATCH + 0.002, 0.63, Case),
        (bell.into(), along(0., 0., 0.665), Case),
        ring(0., 0., 0.064, 0.005, 0.7, Rubber),
        bar(0., 0., 0.05, 0.695, 0.7005, Rubber),
        ring(0., 0., 0.05, 0.0045, LATCH + 0.012, Steel),
        ring(0., 0., 0.05, 0.004, 0.6, Rubber),
        pipe(0.0502, 0.002, 0.2, 0.225, Band),
        // The front cap keeps the rocket sealed until it is latched.
        bar(0., 0., 0.044, LATCH + 0.001, LATCH + 0.006, Rubber),
        block(vec3(0.014, 0.012, 0.3), vec3(0., 0.054, 0.4), Rubber),
    ]
}

/// The rocket itself, nose towards -Z.
fn rocket_parts() -> Vec<Part> {
    use Finish::*;
    let nose = ConicalFrustum {
        radius_top: 0.036,
        radius_bottom: 0.012,
        height: 0.13,
    };
    let mut parts = vec![
        (nose.into(), along(0., 0., -0.27), Paint),
        bar(0., 0., 0.012, -0.36, -0.33, Steel),
        bar(0., 0., 0.038, -0.205, 0.05, Paint),
        ring(0., 0., 0.038, 0.002, -0.13, Band),
        bar(0., 0., 0.026, 0.05, 0.3, Steel),
    ];
    for i in 0..6 {
        let turn = Quat::from_rotation_z(i as f32 * std::f32::consts::FRAC_PI_3);
        parts.push((
            Cuboid::new(0.002, 0.06, 0.07).into(),
            Transform::from_translation(turn * vec3(0., 0.05, 0.26)).with_rotation(turn),
            Steel,
        ));
    }
    parts
}

fn material(assets: &AssetServer, finish: Finish) -> Handle<StandardMaterial> {
    let paint = |color: u32, roughness: f32, metallic: f32| StandardMaterial {
        base_color: scene::color(color),
        perceptual_roughness: roughness,
        metallic,
        reflectance: 0.35,
        ..default()
    };
    assets.add(match finish {
        Finish::Paint => paint(0x4a4f36, 0.78, 0.),
        Finish::Case => paint(0x5d6345, 0.7, 0.),
        Finish::Rubber => paint(0x17191a, 0.86, 0.),
        Finish::Steel => paint(0x34373a, 0.48, 0.75),
        Finish::Band => paint(0xb99a2c, 0.7, 0.),
        Finish::Glass => paint(0x10202c, 0.06, 0.3),
    })
}

fn build(parent: &mut ChildSpawnerCommands, assets: &AssetServer, parts: Vec<Part>, view: bool) {
    let mut made: Vec<(Finish, Handle<StandardMaterial>)> = vec![];
    for (mesh, pose, finish) in parts {
        let paint = match made.iter().find(|m| m.0 == finish) {
            Some((_, paint)) => paint.clone(),
            None => {
                let paint = material(assets, finish);
                made.push((finish, paint.clone()));
                paint
            }
        };
        let mut part = parent.spawn((Mesh3d(assets.add(mesh)), MeshMaterial3d(paint), pose));
        if view {
            part.insert(bevy::light::NotShadowCaster);
        }
    }
}

/// Adds a launcher for `holder` under `parent`, hidden until it is in hand.
pub fn model(parent: &mut ChildSpawnerCommands, assets: &AssetServer, holder: Holder) {
    let view = holder == Holder::View;
    parent
        .spawn((Launcher(holder), Transform::default(), Visibility::Hidden))
        .with_children(|tube| {
            build(tube, assets, tube_parts(), view);
            tube.spawn((Round(holder), Transform::default(), Visibility::default()))
                .with_children(|round| build(round, assets, round_parts(), view));
            if view {
                let glove = assets.load(GltfAssetLabel::Scene(1).from_asset("kit/hands-view.glb"));
                for side in [-1., 1.] {
                    tube.spawn((
                        WorldAssetRoot(glove.clone()),
                        binoculars::ViewHand,
                        Hand(side),
                        Transform::default(),
                    ));
                    for upper in [false, true] {
                        tube.spawn((kit::model(assets, "sleeve-view"), Sleeve(side, upper)));
                    }
                }
            }
        });
}

fn carried(holder: Holder, p: &Player, held: &Held) -> Option<Carry> {
    match holder {
        Holder::View | Holder::Soldier(rifle_models::Owner::Local) => Carry::local(p),
        Holder::Soldier(rifle_models::Owner::Remote(id)) => held.get(id),
        Holder::Soldier(rifle_models::Owner::Fixed) => None,
    }
}

fn hand_pose(side: f32, left: f32) -> Transform {
    if side > 0. {
        Transform::from_translation(GRIP)
    } else {
        // The one glove model is a right hand.
        left_hand(left).with_scale(vec3(-1., 1., 1.))
    }
}

/// Shows and poses every launcher, its round and the first-person arms.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub fn show(
    p: Res<Player>,
    c: Res<Controls>,
    held: Res<Held>,
    fixed: Res<Time<Fixed>>,
    watch: Res<super::watch::Watch>,
    killcam: Res<super::killcam::Killcam>,
    mut launchers: Query<(&Launcher, &mut Transform, &mut Visibility)>,
    mut rounds: Query<(&Round, &mut Transform, &mut Visibility), Without<Launcher>>,
    mut hands: Query<(&Hand, &mut Transform), (Without<Launcher>, Without<Round>)>,
    mut sleeves: Query<
        (&Sleeve, &mut Transform),
        (Without<Launcher>, Without<Round>, Without<Hand>),
    >,
) {
    let replaying = watch.open || killcam.replay.is_some();
    let ads = c.previous_ads.lerp(p.ads, fixed.overstep_fraction());
    let mut view = None;
    for (launcher, mut pose, mut visibility) in &mut launchers {
        let own = launcher.0 == Holder::View;
        let carry =
            carried(launcher.0, &p, &held).filter(|_| !own || (!replaying && ads < sim::SCOPE_ADS));
        visibility.set_if_neq(if carry.is_some() {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
        let Some(carry) = carry else { continue };
        *pose = if own {
            let equip = (p.equip / rocket::RAISE_SECONDS).clamp(0., 1.);
            let mut at = view_pose(ads / sim::SCOPE_ADS, equip, carry.left);
            // Sway with the arms, and rock back as a round leaves.
            let resting = Player {
                ads: p.ads,
                ..default()
            };
            at.translation +=
                p.weapon_offset() - resting.weapon_offset() + Vec3::Z * p.recoil * 0.8;
            view = Some((at, carry.left));
            at
        } else {
            worn_pose(carry.left)
        };
    }
    for (round, mut pose, mut visibility) in &mut rounds {
        let Some(carry) = carried(round.0, &p, &held) else {
            continue;
        };
        let at = round_pose(carry.left);
        visibility.set_if_neq(if at.is_some() {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
        if let Some(at) = at {
            *pose = at;
        }
    }
    let Some((launcher, left)) = view else { return };
    for (hand, mut pose) in &mut hands {
        *pose = hand_pose(hand.0, left);
    }
    let to_launcher = launcher.to_matrix().inverse();
    for (sleeve, mut pose) in &mut sleeves {
        let hand = launcher.to_matrix() * hand_pose(sleeve.0, left).to_matrix();
        let elbow = vec3(sleeve.0 * 0.27, -0.44, -0.08);
        let arm = if sleeve.1 {
            kit::segment(vec3(sleeve.0 * 0.2, -0.22, 0.12), elbow)
        } else {
            kit::segment(elbow, hand.transform_point3(WRIST))
        };
        *pose = Transform::from_matrix(to_launcher * arm.to_matrix());
    }
}

/// Rows in the reticle's picture. Fine lines need more than a scope's.
const MASK_HEIGHT: u32 = 1080;
/// The ranges with a holdover mark and a stadia step, in hundreds of metres.
const HUNDREDS: [u32; 5] = [1, 2, 3, 4, 5];
/// The height the stadia lines are cut for: a standing soldier.
const STADIA_HEIGHT: f32 = sim::STAND_HEIGHT;

/// The tangent of half the sight's field of view.
fn half_view() -> f32 {
    (0.5 * 1.05_f32).tan() / rocket::SIGHT_POWER
}
/// Offset from the centre of an angle's tangent, in view heights.
fn offset(tangent: f32) -> f32 {
    0.5 * tangent / half_view()
}
/// How far below the centre a target at `metres` is held, in view heights.
fn holdover(metres: f32) -> f32 {
    offset(rocket::drop_at(metres) / metres)
}
/// How tall a standing soldier at `metres` looks, in view heights.
fn stadia(metres: f32) -> f32 {
    offset(STADIA_HEIGHT / metres)
}
/// Where along the stadia base a range's step stands, in view heights.
fn stadia_x(hundreds: f32) -> f32 {
    -0.36 + 0.052 * (hundreds - 1.)
}
const STADIA_BASE: f32 = 0.2;
/// Opacity of an etched line.
const LINE: u8 = 235;

/// Three by five digits, one row per octal digit.
const DIGITS: [[u8; 5]; 6] = [
    [7, 5, 5, 5, 7],
    [2, 6, 2, 2, 7],
    [7, 1, 7, 4, 7],
    [7, 1, 7, 1, 7],
    [5, 5, 7, 1, 1],
    [7, 4, 7, 1, 7],
];

/// Opacity of each pixel of the sight picture: dark outside one round lens;
/// a lead line across; a ladder of holdover marks down for the rocket's drop
/// at 100 to 500 m; and at the lower left the stadia lines, a base and a
/// stepped curve. A standing soldier who fits between them is that far off.
fn reticle(width: u32, height: u32) -> Vec<u8> {
    let h = height as f32;
    let mut alpha = vec![0_u8; (width * height) as usize];
    for y in 0..height {
        for x in 0..width {
            let p = (vec2(x as f32 + 0.5, y as f32 + 0.5) - vec2(width as f32, h) / 2.) / h;
            let rim = ((p.length() - 0.455) / 0.02).clamp(0., 1.);
            alpha[(y * width + x) as usize] = (rim * 255.) as u8;
        }
    }
    let line = (h / 540.).round().max(1.);
    let mut fill = |x0: f32, y0: f32, x1: f32, y1: f32| {
        let column = |x: f32| (width as f32 / 2. + x).round().clamp(0., width as f32) as u32;
        let row = |y: f32| (h / 2. + y).round().clamp(0., h) as u32;
        for y in row(y0)..row(y1) {
            for x in column(x0)..column(x1) {
                let at = &mut alpha[(y * width + x) as usize];
                *at = (*at).max(LINE);
            }
        }
    };
    let mut level = |x0: f32, x1: f32, y: f32| {
        fill(x0 * h, y * h - line / 2., x1 * h, y * h + line / 2.);
    };
    // The lead line, open at the aiming point, with a tick each 10 mils.
    level(-0.2, -0.012, 0.);
    level(0.012, 0.2, 0.);
    for hundreds in HUNDREDS {
        let wide = if hundreds % 2 == 0 { 0.03 } else { 0.02 };
        level(-wide, wide, holdover(hundreds as f32 * 100.));
    }
    level(stadia_x(0.5), stadia_x(5.5), STADIA_BASE);
    for hundreds in HUNDREDS {
        let x = hundreds as f32;
        level(
            stadia_x(x - 0.5),
            stadia_x(x + 0.5),
            STADIA_BASE - stadia(x * 100.),
        );
    }
    let mut upright = |x: f32, y0: f32, y1: f32| {
        fill(x * h - line / 2., y0 * h, x * h + line / 2., y1 * h);
    };
    upright(0., -0.05, -0.012);
    upright(0., 0.012, holdover(500.) + 0.015);
    for step in 1..=6 {
        let x = offset(step as f32 * 0.01);
        let tall = if step % 2 == 0 { 0.012 } else { 0.007 };
        upright(x, -tall, tall);
        upright(-x, -tall, tall);
    }
    // Risers join the steps of the curve.
    for hundreds in 1..5 {
        let x = hundreds as f32;
        upright(
            stadia_x(x + 0.5),
            STADIA_BASE - stadia(x * 100.),
            STADIA_BASE - stadia((x + 1.) * 100.),
        );
    }
    let dot = (h / 400.).round().max(2.);
    let mut digit = |n: u32, x: f32, y: f32| {
        for (row, bits) in DIGITS[n as usize].iter().enumerate() {
            for column in 0..3 {
                if bits & (4 >> column) != 0 {
                    let (left, top) = (x * h + column as f32 * dot, y * h + row as f32 * dot);
                    fill(left, top, left + dot, top + dot);
                }
            }
        }
    };
    let half = 2.5 * dot / h;
    for hundreds in HUNDREDS {
        let x = hundreds as f32;
        digit(hundreds, 0.042, holdover(x * 100.) - half);
        digit(hundreds, stadia_x(x) - 1.5 * dot / h, STADIA_BASE + 0.012);
    }
    alpha
}

/// The picture in black, with a faint pale edge along the etched lines so
/// they still read over dark ground.
fn haloed(mask: &[u8], width: u32, height: u32) -> Vec<u8> {
    let (w, h) = (width as i32, height as i32);
    let mut pixels = Vec::with_capacity(mask.len() * 4);
    for y in 0..h {
        for x in 0..w {
            let own = mask[(y * w + x) as usize];
            let beside = own == 0
                && [
                    (1, 0),
                    (-1, 0),
                    (0, 1),
                    (0, -1),
                    (1, 1),
                    (-1, -1),
                    (1, -1),
                    (-1, 1),
                ]
                .iter()
                .any(|(dx, dy)| {
                    let (i, j) = (x + dx, y + dy);
                    // Only the lines are 235; the rim fades through it.
                    (0..w).contains(&i) && (0..h).contains(&j) && mask[(j * w + i) as usize] == LINE
                });
            pixels.extend(if beside {
                [214, 220, 196, 120]
            } else {
                [0, 0, 0, own]
            });
        }
    }
    pixels
}

fn reticle_image(width: u32, height: u32) -> Image {
    use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
    Image::new(
        Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        haloed(&reticle(width, height), width, height),
        TextureFormat::Rgba8UnormSrgb,
        default(),
    )
}

#[derive(Component)]
pub struct SightMask;
/// The line under the sight: a warning, the reload's stage or the wind.
#[derive(Component)]
pub struct Status;

pub fn spawn(commands: &mut Commands) {
    commands.spawn((
        SightMask,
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
        Status,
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
            // Under the reticle, still inside the lens.
            top: percent(86.),
            width: px(420),
            margin: UiRect::left(px(-210)),
            justify_content: JustifyContent::Center,
            ..default()
        },
        TextLayout::justify(Justify::Center),
    ));
}

/// The crosswind and which way it pushes a rocket, for the way `p` faces.
fn wind_line(p: &Player, wind: Vec3) -> String {
    let across = wind.dot(p.rot() * Vec3::X);
    if across.abs() < 0.5 {
        "WIND 0 m/s".into()
    } else if across > 0. {
        format!("WIND {across:.0} m/s >")
    } else {
        format!("< WIND {:.0} m/s", -across)
    }
}

/// What the player should know about the launcher in hand, if anything.
fn status(p: &Player, map: &Range, wind: Vec3) -> Option<String> {
    if p.health.hp == 0 || p.slot != WeaponSlot::Rocket || !p.ready() {
        return None;
    }
    if let Some((stage, done)) = p.rocket_stage() {
        if !p.steady_enough_to_load() {
            return Some("HOLD STILL OR WALK SLOWLY TO RELOAD".into());
        }
        let step = Stage::ALL.iter().position(|&s| s == stage).unwrap_or(0) + 1;
        return Some(format!("{step}/3  {}  {:.0}%", stage.label(), done * 100.));
    }
    if !p.rocket_loaded {
        return Some("TUBE EMPTY".into());
    }
    if p.rocket_too_close(map) {
        return Some(format!("DUD  < {} m", rocket::ARM_DISTANCE));
    }
    p.rocket_sight_up().then(|| wind_line(p, wind))
}

/// Shows the sight picture while aiming, and the status line.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub fn hud(
    p: Res<Player>,
    map: Res<Range>,
    sky: Res<atmosphere::Sky>,
    watch: Res<super::watch::Watch>,
    killcam: Res<super::killcam::Killcam>,
    window: Single<&Window>,
    mut images: ResMut<Assets<Image>>,
    mut mask: Single<(&mut ImageNode, &mut Node), (With<SightMask>, Without<Status>)>,
    mut text: Single<(&mut Text, &mut Node), (With<Status>, Without<SightMask>)>,
) {
    let replaying = watch.open || killcam.replay.is_some();
    let up = !replaying && p.health.hp > 0 && p.rocket_sight_up();
    let show = |on| if on { Display::Flex } else { Display::None };
    if mask.1.display != show(up) {
        mask.1.display = show(up);
    }
    let line = status(&p, &map, sky.wind()).filter(|_| !replaying);
    if text.1.display != show(line.is_some()) {
        text.1.display = show(line.is_some());
    }
    if let Some(line) = line
        && text.0.0 != line
    {
        text.0.0 = line;
    }
    let size = window.size();
    if up && size.min_element() >= 1. {
        let width = (MASK_HEIGHT as f32 * size.x / size.y).round().max(1.) as u32;
        if images.get(&mask.0.image).map(|i| i.width()) != Some(width) {
            mask.0.image = images.add(reticle_image(width, MASK_HEIGHT));
        }
    }
}

/// Rockets being drawn, each with who launched it.
#[derive(Resource, Default)]
pub struct Flying {
    rockets: Vec<(u64, Rocket)>,
    owed: f32,
}

/// The offline player's id among launches.
pub const OFFLINE: u64 = 0;

/// A rocket as drawn, by its place in [`Flying`].
#[derive(Component)]
pub struct Body(usize);

/// The parts of a rocket, made once and shared by every one drawn.
pub struct Shape(Vec<(Handle<Mesh>, Transform, Handle<StandardMaterial>)>);
impl Shape {
    fn new(assets: &AssetServer) -> Self {
        let mut parts: Vec<_> = rocket_parts()
            .into_iter()
            .map(|(mesh, pose, finish)| (assets.add(mesh), pose, material(assets, finish)))
            .collect();
        // The last of the motor still glows as it goes.
        parts.push((
            assets.add(Cylinder::new(0.022, 0.05).into()),
            along(0., 0., 0.32),
            assets.add(StandardMaterial {
                base_color: Color::linear_rgb(18., 7., 1.5),
                unlit: true,
                ..default()
            }),
        ));
        Self(parts)
    }
}

/// Where the drawn rocket stands: out of the tube, not out of the eye.
fn drawn_at(rocket: &Rocket) -> Transform {
    let along = rocket.vel.normalize_or(Vec3::NEG_Z);
    // The tube is to the right of the sight. Close the gap down range.
    let side = along.cross(Vec3::Y).normalize_or_zero() * 0.12 - Vec3::Y * 0.06;
    let gap = (1. - rocket.flown / 40.).max(0.);
    Transform::from_translation(rocket.pos + side * gap).looking_to(along, Vec3::Y)
}

/// Starts, flies and ends the rockets the server or the offline game told
/// of. Between launch and impact they follow the rules on their own.
#[allow(clippy::too_many_arguments)]
pub fn fly(
    mut commands: Commands,
    time: Res<Time>,
    map: Res<Range>,
    sky: Res<atmosphere::Sky>,
    assets: Res<AssetServer>,
    mut shape: Local<Option<Shape>>,
    mut c: ResMut<Controls>,
    mut flying: ResMut<Flying>,
    mut grenades: ResMut<frag::Grenades>,
    mut bodies: Query<(Entity, &Body, &mut Transform)>,
) {
    for cue in std::mem::take(&mut c.rocket_cues) {
        match cue {
            net::GrenadeCue::Rocket { owner, launch } => {
                flying.rockets.push((owner, launch.rocket()));
                grenades.launches.push(launch);
            }
            net::GrenadeCue::RocketHit { owner, at, armed } => {
                if let Some(i) = flying.rockets.iter().position(|r| r.0 == owner) {
                    flying.rockets.remove(i);
                }
                if armed {
                    grenades.warheads.push(at);
                }
            }
            _ => {}
        }
    }
    flying.owed = (flying.owed + time.delta_secs()).min(0.25);
    let wind = sky.wind();
    while flying.owed >= net::DT {
        flying.owed -= net::DT;
        flying.rockets.retain_mut(|(_, rocket)| {
            let from = rocket.step(wind, net::DT);
            let (dir, len) = (rocket.pos - from).normalize_and_length();
            if rocket.flown > 6. {
                grenades.trail.push(from.lerp(rocket.pos, 0.5));
            }
            // It stops at what it strikes; the server says what became of it.
            !rocket.spent() && map.ray(from, dir, len).is_none()
        });
    }
    let shape = shape.get_or_insert_with(|| Shape::new(&assets));
    let mut drawn = 0;
    for (entity, body, mut pose) in &mut bodies {
        if let Some((_, rocket)) = flying.rockets.get(body.0) {
            *pose = drawn_at(rocket);
            drawn = drawn.max(body.0 + 1);
        } else {
            commands.entity(entity).despawn();
        }
    }
    for (i, (_, rocket)) in flying.rockets.iter().enumerate().skip(drawn) {
        commands
            .spawn((Body(i), drawn_at(rocket), Visibility::default()))
            .with_children(|body| {
                for (mesh, pose, material) in &shape.0 {
                    body.spawn((
                        Mesh3d(mesh.clone()),
                        MeshMaterial3d(material.clone()),
                        *pose,
                    ));
                }
            });
    }
}

/// Offline the game is its own server: flies `c.rounds` against the range
/// and its target stations, by the server's rules.
pub fn offline(c: &mut Controls, p: &mut Player, map: &mut Range, wind: Vec3) -> Vec<Vec3> {
    let eye = p.eye();
    let mut blasts = vec![];
    let mut rounds = std::mem::take(&mut c.rounds);
    rounds.retain_mut(|(launch, round)| {
        let from = round.step(wind, net::DT);
        let (dir, len) = (round.pos - from).normalize_and_length();
        let wall = map.ray(from, dir, len);
        let reach = wall.map_or(len, |h| from.distance(h.point));
        let struck = map
            .5
            .stations
            .iter()
            .enumerate()
            .filter(|&(i, _)| map.2[i].hp > 0)
            .filter_map(|(i, &station)| {
                let body = injury::Body::dummy(station, map.2[i]);
                Some((i, body.struck_at(from, dir, reach)?))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1));
        let at = match (struck, wall) {
            (Some((_, distance)), _) => from + dir * distance,
            (None, Some(hit)) => hit.point - dir * 0.1,
            (None, None) => return !round.spent(),
        };
        let armed = launch.impact(round, at).armed;
        let cue = net::GrenadeCue::RocketHit {
            owner: OFFLINE,
            at,
            armed,
        };
        grenade_audio::play(c, eye, cue);
        if armed {
            map.blast_panes(at);
            blasts.push(at);
        }
        let harm = |map: &Range, feet: Vec3, height: f32| {
            if armed {
                rocket::blast(map, at, feet, height)
                    .saturating_add(rocket::fragments(map, at, feet, height))
            } else {
                0
            }
        };
        let hits: Vec<(usize, u8)> = map
            .5
            .stations
            .iter()
            .enumerate()
            .map(|(i, &[x, z])| {
                if struck.is_some_and(|s| s.0 == i) {
                    (i, rocket::IMPACT_DAMAGE)
                } else {
                    (i, harm(map, vec3(x, 0., z), sim::STAND_HEIGHT))
                }
            })
            .filter(|&(i, dmg)| dmg > 0 && map.2[i].hp > 0)
            .collect();
        for (i, dmg) in hits {
            map.2[i].hp = map.2[i].hp.saturating_sub(dmg);
            map.2[i].hits += 1;
            c.hits += 1;
        }
        let dmg = harm(map, p.feet, p.height);
        if dmg > 0 {
            p.knock(frag_knockback(at, rocket::BLAST_RADIUS, p.feet, p.height));
            p.health.blast(dmg);
        }
        false
    });
    c.rounds = rounds;
    blasts
}

/// Fires offline: the launch is seen and heard, its backblast sweeps the
/// target stations and the round is on its way.
pub fn fire_offline(c: &mut Controls, p: &mut Player, map: &mut Range) {
    let Some(launch) = p.fire_rocket() else {
        return;
    };
    let cue = net::GrenadeCue::Rocket {
        owner: OFFLINE,
        launch,
    };
    grenade_audio::play(c, p.eye(), cue);
    for i in 0..map.5.stations.len() {
        let [x, z] = map.5.stations[i];
        let feet = vec3(x, 0., z);
        let dmg = rocket::backblast(map, launch.eye, launch.dir, feet, sim::STAND_HEIGHT);
        if dmg > 0 && map.2[i].hp > 0 {
            map.2[i].hp = map.2[i].hp.saturating_sub(dmg);
            map.2[i].hits += 1;
            c.hits += 1;
        }
    }
    c.rounds.push((launch, launch.rocket()));
}

/// Sounds of the player's own reload, as each stage begins.
pub fn reload_sounds(c: &mut Controls, p: &Player) {
    let stage = p.rocket_stage().map(|(stage, _)| stage);
    if stage == c.rocket_stage {
        return;
    }
    let clip = match (c.rocket_stage, stage) {
        (_, Some(Stage::Unlatch)) => Some(("reload-out.ogg", 0.62)),
        (_, Some(Stage::Load)) => Some(("reload-in.ogg", 0.55)),
        (_, Some(Stage::Lock)) => Some(("reload-bolt.ogg", 0.7)),
        // Locked, not abandoned.
        (Some(Stage::Lock), None) if p.rocket_loaded => Some(("reload-in.ogg", 0.95)),
        _ => None,
    };
    c.rocket_stage = stage;
    if let Some((path, speed)) = clip {
        let mut sound = Sound::distant(path, c.elapsed, 0., 0.6);
        sound.speed = speed;
        c.sounds.push(sound);
    }
}

/// What a launch or an impact sounds like.
pub fn sounds(c: &mut Controls, eye: Vec3, cue: net::GrenadeCue) {
    let (source, clips): (Vec3, &[(&'static str, f32, f32)]) = match cue {
        // The crack of the motor over the thump of the gas behind.
        net::GrenadeCue::Rocket { launch, .. } => (
            launch.eye,
            &[("shot-m82.ogg", 1.3, 0.62), ("frag-blast.ogg", 0.7, 1.7)],
        ),
        net::GrenadeCue::RocketHit {
            at, armed: true, ..
        } => (at, &[("frag-blast.ogg", 1.1, 0.72)]),
        net::GrenadeCue::RocketHit { at, .. } => (
            at,
            &[("metal.ogg", 1., 0.6), ("impact-masonry.ogg", 0.9, 0.8)],
        ),
        _ => return,
    };
    for &(path, volume, speed) in clips {
        let mut sound = Sound::distant(path, c.elapsed, source.distance(eye), volume);
        sound.speed = speed;
        sound.source = Some(source);
        c.sounds.push(sound);
    }
    c.rocket_cues.push(cue);
}

/// A straight-line guess at the launch that ended at `blast`, for a killcam
/// that knows only the ends of the flight.
pub fn recalled(blast: &sim::GrenadeBlast) -> Launch {
    let gap = blast.impact - blast.muzzle;
    let range = gap.length();
    let lift = Vec3::Y * rocket::drop_at(range.max(1.));
    Launch {
        eye: blast.muzzle,
        dir: (gap + lift).normalize_or(Vec3::NEG_Z),
    }
}

#[cfg(test)]
#[path = "rocket_launcher_tests.rs"]
mod tests;
