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
/// back from it to the shoulder.
#[derive(Component)]
pub struct ViewHand;

/// The sleeve from a [`ViewHand`] back to that shoulder, -1 left, 1 right.
#[derive(Component)]
pub struct ViewSleeve(f32);

/// The closed firing glove, the same one that holds the rifle grip.
const GLOVE: &str = "kit/hands-view.glb";

/// Where each glove holds its barrel, in the binoculars' frame: wrapped
/// round the eyepiece end of the barrel from the outside, fingers over the
/// top and thumb beneath (#795), so the barrels, bridge and objectives show
/// ahead of the hands (#854). The left glove is the right one mirrored.
fn hand_pose(side: f32) -> Transform {
    // The glove's grip runs along its local Y with the palm towards -X.
    // Lay that grip along the barrel, index finger towards the objective,
    // and roll the back of the hand out and down from the barrel.
    let rotation = Quat::from_rotation_z(-20f32.to_radians()) * Quat::from_rotation_x(-FRAC_PI_2);
    let right = Transform::from_xyz(0.004, -0.012, -0.05).with_rotation(rotation);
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
pub struct Held(pub Vec<(u64, bool)>);

impl Held {
    pub fn get(&self, id: u64) -> Option<bool> {
        self.0.iter().find(|h| h.0 == id).map(|h| h.1)
    }
}

/// Where a third-person soldier holds the binoculars, in the `Joint::Arms`
/// frame: at the eyes when raised, else low at the chest.
pub fn in_arms(raised: bool) -> Vec3 {
    if raised {
        vec3(0., 0.6, -0.15)
    } else {
        vec3(0., 0.34, -0.27)
    }
}

/// What a binocular part is made of.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Finish {
    /// The olive rubber armour over the barrels.
    Armour,
    /// Black rubber: eyecups, the objective bells, the focus wheel.
    Rubber,
    /// The dark eyepiece glass, set back inside each eyecup.
    Ocular,
    /// The coated objective glass at the far end of each barrel.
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
    let mut parts = vec![];
    for side in [-1., 1.] {
        let x = side * 0.034;
        // The eyecup: a sleeve with a rolled lip, glass set back inside.
        parts.push((ring(0.0165, 0.0045), at(x, 0., -0.004), Rubber));
        parts.push((
            Cylinder::new(0.0205, 0.02).into(),
            at(x, 0., -0.014),
            Rubber,
        ));
        parts.push((
            Cylinder::new(0.0125, 0.002).into(),
            at(x, 0., -0.003),
            Ocular,
        ));
        // The body widens from the eyepiece to the objective.
        let body = ConicalFrustum {
            radius_top: 0.0225,
            radius_bottom: 0.0275,
            height: 0.098,
        };
        parts.push((body.into(), at(x, 0., -0.073), Armour));
        parts.push((ring(0.026, 0.0028), at(x, 0., -0.092), Rubber));
        // The objective bell, its rim and the coated glass inside.
        parts.push((
            Cylinder::new(0.0305, 0.024).into(),
            at(x, 0., -0.132),
            Rubber,
        ));
        parts.push((ring(0.0285, 0.003), at(x, 0., -0.146), Rubber));
        parts.push((
            Cylinder::new(0.0262, 0.002).into(),
            at(x, 0., -0.145),
            Objective,
        ));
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
    let ocular = assets.add(StandardMaterial {
        reflectance: 0.35,
        ..paint(0x050608, 0.1)
    });
    let objective = assets.add(StandardMaterial {
        metallic: 0.35,
        reflectance: 0.9,
        ..paint(0x1c2a3e, 0.05)
    });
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
            parent.spawn((WorldAssetRoot(glove.clone()), ViewHand, hand_pose(side)));
            parent.spawn((kit::model(assets, "sleeve-view"), ViewSleeve(side)));
        }
    }
}

/// Whether `owner` holds binoculars, and whether at the eyes.
fn holding(owner: rifle_models::Owner, p: &Player, held: &Held) -> Option<bool> {
    match owner {
        rifle_models::Owner::Local => {
            (p.health.hp > 0 && p.slot == WeaponSlot::Binoculars).then_some(p.ads >= 0.5)
        }
        rifle_models::Owner::Remote(id) => held.get(id),
        rifle_models::Owner::Fixed => None,
    }
}

/// Shows each soldier's binoculars while they hold them, raised or low.
pub fn in_hand(
    p: Res<Player>,
    held: Res<Held>,
    mut glasses: Query<(&InHand, &mut Transform, &mut Visibility)>,
) {
    for (owner, mut at, mut visibility) in &mut glasses {
        let state = holding(owner.0, &p, &held);
        visibility.set_if_neq(if state.is_some() {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
        if let Some(raised) = state {
            at.translation = in_arms(raised);
        }
    }
}

/// Where the first-person binoculars sit in the camera's frame as they come
/// up, `raise` 0 to 1 towards the eyes, and `equip` 1 while still coming out.
fn view_pose(raise: f32, equip: f32) -> Transform {
    let t = raise * raise * (3. - 2. * raise);
    // Held low and well out, so the gloves round the eyepieces take no more
    // of the view than the pair itself (#854).
    let low = vec3(0.03, -0.19, -0.46) + vec3(0.02, -0.18, 0.05) * equip * equip;
    // Lowered, the barrels lie about level and turn a little across the
    // body, so the eye sees the bridge, focus wheel and barrels side-on
    // rather than looking straight into the eyecups (#774).
    let tipped = Quat::from_euler(EulerRot::YXZ, 0.32, 0.12, -0.1);
    Transform::from_translation(low.lerp(vec3(0., -0.004, -0.05), t))
        .with_rotation(tipped.slerp(Quat::IDENTITY, t))
}

/// Holds the first-person binoculars below the view, then lifts them to the
/// eyes as aim comes up; the lens view takes over once they are there.
#[allow(clippy::type_complexity)]
pub fn view(
    p: Res<Player>,
    c: Res<Controls>,
    fixed: Res<Time<Fixed>>,
    watch: Res<super::watch::Watch>,
    killcam: Res<super::killcam::Killcam>,
    mut glasses: Single<(&mut Transform, &mut Visibility), With<ViewGlasses>>,
    mut sleeves: Query<(&ViewSleeve, &mut Transform), Without<ViewGlasses>>,
) {
    let replaying = watch.open || killcam.replay.is_some();
    let ads = c.previous_ads.lerp(p.ads, fixed.overstep_fraction());
    let shown =
        !replaying && p.health.hp > 0 && p.slot == WeaponSlot::Binoculars && ads < sim::SCOPE_ADS;
    glasses.1.set_if_neq(if shown {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    });
    if shown {
        let equip = (p.equip / sim::EQUIP_SECONDS).clamp(0., 1.);
        *glasses.0 = view_pose(ads / sim::SCOPE_ADS, equip);
        // Sleeves run from the shoulders, which stay put in the camera's
        // frame, to the gloves, which move with the binoculars.
        let to_glasses = glasses.0.to_matrix().inverse();
        for (sleeve, mut pose) in &mut sleeves {
            let hand =
                Transform::from_matrix(glasses.0.to_matrix() * hand_pose(sleeve.0).to_matrix());
            // The wrist point is on the unmirrored glove, so the left
            // glove's mirror carries it to the left wrist.
            let arm = kit::segment(
                vec3(sleeve.0 * 0.215, -0.25, -0.1),
                hand.transform_point(vec3(0.07, -0.04, 0.06)),
            );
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
    let replaying = watch.open || killcam.replay.is_some();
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
        let held = Held(vec![(7, true), (9, false)]);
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
        assert!(
            in_arms(true).y > in_arms(false).y + 0.2,
            "raised to the eyes"
        );
    }

    #[test]
    fn each_glove_wraps_its_own_barrel_with_the_wrist_out_and_back() {
        let right = hand_pose(1.).to_matrix();
        let left = hand_pose(-1.).to_matrix();
        for (side, glove) in [(1., right), (-1., left)] {
            // The glove's grip runs along the barrel, through the barrel.
            let grip = glove.transform_vector3(Vec3::Y).normalize();
            assert!(grip.z.abs() > 0.95, "{side}: grip along the barrel {grip}");
            let palm = glove.transform_point3(Vec3::ZERO);
            let off_axis = vec2(palm.x - side * 0.034, palm.y).length();
            assert!(off_axis < 0.035, "{side}: {palm} beside its barrel");
            assert!(
                (-0.13..-0.02).contains(&palm.z),
                "{side}: over the body {palm}"
            );
            // The wrist leaves the barrel outboard and towards the eye, where
            // the sleeve can run back to that shoulder.
            let wrist = glove.transform_point3(vec3(0.07, -0.04, 0.06));
            assert!(
                side * wrist.x > 0.034 + 0.02,
                "{side}: wrist outboard {wrist}"
            );
            assert!(wrist.z > palm.z, "{side}: wrist behind the palm {wrist}");
        }
        // The left glove is the right one mirrored, not a second right hand.
        assert!(left.determinant() < 0. && right.determinant() > 0.);
        let mirror = Mat4::from_scale(vec3(-1., 1., 1.));
        assert!(
            (mirror * right * mirror * Mat4::from_scale(vec3(-1., 1., 1.))).abs_diff_eq(left, 1e-5)
        );
    }

    #[test]
    fn lowered_the_gloves_hold_the_eyepiece_ends_and_leave_the_barrels_in_view() {
        // Close to the eye, the gloves round the barrels' middles filled the
        // view as two fists over the pair (#854). Held well out, each glove
        // grips nearer its eyepiece than its objective, so the front of the
        // barrels, the bridge and the objectives show ahead of the hands.
        let parts = parts();
        let lens = |finish: Finish| {
            parts
                .iter()
                .find(|p| p.2 == finish && p.1.translation.x > 0.)
                .map(|p| p.1.translation.z)
                .unwrap()
        };
        let (eye, far) = (lens(Finish::Ocular), lens(Finish::Objective));
        for side in [-1., 1.] {
            let palm = hand_pose(side).translation.z;
            assert!(
                (palm - eye).abs() < (palm - far).abs() / 2.,
                "{side}: palm at {palm} nearer the eyepiece {eye} than the objective {far}"
            );
        }
        let low = view_pose(0., 0.).translation;
        assert!(low.length() > 0.45, "held out at {low}");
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
    fn each_eyecup_rings_recessed_glass_and_each_objective_is_glazed() {
        let parts = parts();
        let glass = |finish: Finish| -> Vec<Vec3> {
            parts
                .iter()
                .filter(|p| p.2 == finish)
                .map(|p| p.1.translation)
                .collect()
        };
        let (oculars, objectives) = (glass(Finish::Ocular), glass(Finish::Objective));
        assert_eq!((oculars.len(), objectives.len()), (2, 2));
        for (eye, far) in oculars.iter().zip(&objectives) {
            assert_eq!(eye.x, far.x, "one barrel per side");
            assert!(eye.z < 0., "set back inside the eyecup");
            assert!(far.z < -0.13, "at the far end");
            // Something rubber stands just behind the glass at each end.
            let rubber_at = |z: f32| {
                parts.iter().any(|p| {
                    p.2 == Finish::Rubber
                        && p.1.translation.x == eye.x
                        && (p.1.translation.z - z).abs() < 0.01
                })
            };
            assert!(
                rubber_at(eye.z) && rubber_at(far.z),
                "a rim round each lens"
            );
        }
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
