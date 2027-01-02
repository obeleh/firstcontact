use super::rifle_models::{Look, Owner, RifleLook, RifleSlot};
use super::*;
use crate::injury::{self, Figure, GRIP, MAG, Rig, SUPPORT, shoulder};
use bevy::mesh::morph::MeshMorphWeights;

#[path = "kit_actions.rs"]
mod actions;
#[path = "kit_handling.rs"]
mod handling;
use handling::{Handling, Item, Pitch, Request};
#[path = "kit_breath.rs"]
mod respiration;
use respiration::Breath;
#[path = "kit_collapse.rs"]
pub(super) mod collapse;
#[path = "kit_contact.rs"]
pub(super) mod contact;
#[path = "kit_sling.rs"]
mod sling;
use collapse::Collapse;
use std::f32::consts::{PI, TAU};

pub fn model(assets: &AssetServer, name: &str) -> WorldAssetRoot {
    WorldAssetRoot(assets.load(GltfAssetLabel::Scene(0).from_asset(format!("kit/{name}.glb"))))
}

#[derive(Component)]
pub enum ViewPart {
    Arms,
    Magazine,
    Hand,
    Grip,
    Sleeve,
    GripSleeve,
}

#[derive(Component)]
pub enum ArmJoint {
    Upper(f32),
    Magazine,
    SpentMagazine,
    SupportHand,
    GripHand,
    Binoculars,
    /// Accepted phase of the visible item transfer, read by grip fitting.
    Transfer(f32),
    /// Carries the rifle bodies, the rifle slot and the muzzle flash, so
    /// they rise to the eye with the hands when the soldier aims (#717).
    Rifle,
}

/// The right hand of the local shadow body, where handheld items attach.
#[derive(Component)]
pub(super) struct LocalGrip;

pub(super) fn segment(start: Vec3, end: Vec3) -> Transform {
    let axis = end - start;
    Transform::from_translation(start.lerp(end, 0.53))
        .with_rotation(Quat::from_rotation_arc(Vec3::Y, axis.normalize_or(Vec3::Y)))
        .with_scale(vec3(1., axis.length() / 0.34, 1.))
}
/// The wrist in a glove's own frame.
fn wrist(side: f32) -> Vec3 {
    vec3(side * 0.07, -0.04, 0.06)
}
fn forearm(hand: Transform, side: f32, elbow_shift: Vec3) -> Transform {
    forearm_from(hand.transform_point(wrist(side)), side, elbow_shift)
}
fn forearm_from(wrist: Vec3, side: f32, elbow_shift: Vec3) -> Transform {
    // Keep the support elbow low and tucked as the wrist comes back.
    let elbow = if side < 0. {
        vec3(-0.19, -0.285, -0.08)
    } else {
        vec3(0.215, -0.25, -0.1)
    };
    segment(elbow + elbow_shift, wrist)
}
const MODULAR_RIFLES: [(Look, &str, &str); 6] = [
    (Look::Charcoal, "rifle-charcoal", "magazine-charcoal"),
    (Look::Carbon, "rifle-carbon", "magazine-charcoal"),
    (Look::Coyote, "rifle-coyote", "magazine-coyote"),
    (Look::Midnight, "rifle-midnight", "magazine-midnight"),
    (Look::Sopmod, "rifle-sopmod", "magazine-sopmod"),
    (Look::Pistol, "pistol-m18", "magazine-m18"),
];
const GLOVES: &str = "kit/hands-view.glb";
/// Where the M4A1's reflex sight lights its dot: on the sight line, just
/// behind the glass (#856). Aiming puts the eye on the rifle's -Z axis.
pub const REFLEX_DOT: Vec3 = vec3(0., 0., -0.3405);
/// Two and a half milliradians across at the glass, a few pixels when aimed.
const REFLEX_DOT_RADIUS: f32 = 0.00045;

/// The lit red dot of the M4A1's reflex sight. It faces the eye, so only the
/// shooter sees it, and keeps its own unlit material.
#[derive(Component)]
pub struct ReflexDot;
const SUPPORT_SURFACES: usize = 3;
/// A glove shaped for the pistol, or for everything else. Only one pair shows.
#[derive(Component, Clone, Copy, PartialEq)]
pub struct Gloves {
    pistol: bool,
}

pub fn view(gun: &mut ChildSpawnerCommands, assets: &AssetServer) {
    for (look, rifle, magazine) in MODULAR_RIFLES {
        let visible = RifleLook {
            look,
            owner: Owner::Local,
        };
        gun.spawn((model(assets, rifle), visible));
        gun.spawn((
            model(assets, magazine),
            ViewPart::Magazine,
            visible,
            Transform::from_translation(MAG),
        ));
    }
    gun.spawn((
        Mesh3d(assets.add(Circle::new(REFLEX_DOT_RADIUS).mesh().resolution(24).build())),
        MeshMaterial3d(assets.add(StandardMaterial {
            base_color: Color::srgb(1., 0.08, 0.04),
            unlit: true,
            ..default()
        })),
        Transform::from_translation(REFLEX_DOT),
        RifleLook {
            look: Look::Coyote,
            owner: Owner::Local,
        },
        ReflexDot,
        bevy::light::NotShadowCaster,
    ));
    gun.spawn(RifleSlot {
        owner: Owner::Local,
        stretch: false,
    });
    gun.spawn(super::flashlight::Lamp(Owner::Local));
    // Cancel the rifle length scale before rotating either glove or sleeve.
    gun.spawn((ViewPart::Arms, Transform::default(), Visibility::Inherited))
        .with_children(|gun| {
            let support = support_pose(Look::Charcoal, 0.).2;
            let grip = Transform::from_translation(GRIP);
            // Both glove poses share their fabric textures. Leave the lighter
            // third-person meshes on remote soldiers and the local shadow.
            // The thumb, pads and fingers each use their own material. Drive their
            // morphs directly so only this hand closes around the magazine.
            for index in 0..SUPPORT_SURFACES {
                let surface = GltfAssetLabel::Primitive {
                    mesh: 0,
                    primitive: index,
                };
                let material = super::scene::gltf_standard_material(GLOVES, index);
                gun.spawn((
                    Mesh3d(assets.load(surface.from_asset(GLOVES))),
                    MeshMaterial3d::<StandardMaterial>(assets.load(material)),
                    MeshMorphWeights::Value {
                        weights: finger_weights(Look::Charcoal, 0.).to_vec(),
                    },
                    ViewPart::Hand,
                    Gloves { pistol: false },
                    support,
                ));
                // The pistol's pair has the same surfaces, without materials.
                let shaped = |mesh| {
                    let primitive = index;
                    let surface = GltfAssetLabel::Primitive { mesh, primitive };
                    Mesh3d(assets.load(surface.from_asset(super::pistol::GLOVES)))
                };
                gun.spawn((
                    shaped(0),
                    MeshMaterial3d::<StandardMaterial>(
                        assets.load(super::scene::gltf_standard_material(GLOVES, index)),
                    ),
                    MeshMorphWeights::Value { weights: vec![0.] },
                    ViewPart::Hand,
                    Gloves { pistol: true },
                    Transform::from_translation(super::pistol::GRIP),
                    Visibility::Hidden,
                ));
                gun.spawn((
                    shaped(1),
                    MeshMaterial3d::<StandardMaterial>(
                        assets.load(super::scene::gltf_standard_material(GLOVES, index)),
                    ),
                    ViewPart::Grip,
                    Gloves { pistol: true },
                    Transform::from_translation(super::pistol::GRIP),
                    Visibility::Hidden,
                ));
            }
            gun.spawn((
                model(assets, "sleeve-view"),
                ViewPart::Sleeve,
                forearm(support, -1., Vec3::ZERO),
            ));
            gun.spawn((
                WorldAssetRoot(assets.load(GltfAssetLabel::Scene(1).from_asset(GLOVES))),
                ViewPart::Grip,
                Gloves { pistol: false },
                grip,
            ));
            gun.spawn((
                model(assets, "sleeve-view"),
                ViewPart::GripSleeve,
                forearm(grip, 1., Vec3::ZERO),
            ));
        });
}
// Rest between the launcher saddles, clear of the receiver.
const LAUNCHER_SUPPORT: Vec3 = Vec3::new(-0.005, -0.140, -0.505);

/// Offset the thumb pad for narrow fore-ends. By the time the wrist has
/// turned to grasp the magazine, all looks use the same reload pose.
fn support_pose(look: Look, progress: f32) -> (Vec3, f32, Transform) {
    let (rest, pitch) = match look {
        Look::Charcoal => (vec3(0., -0.086, -0.48), 0.),
        Look::Carbon => (LAUNCHER_SUPPORT, 0.),
        Look::Coyote => (vec3(0.003, -0.084, -0.47), 0.),
        Look::Midnight => (vec3(0.003, -0.084, -0.485), 0.),
        Look::Bolt => (vec3(0.013, -0.099, -0.455), -0.34),
        Look::Heavy => (vec3(0.012, -0.072, -0.475), -0.18),
        Look::Sopmod => (vec3(0.003, -0.090, -0.47), 0.),
        Look::Pistol => return super::pistol::support(progress),
    };
    let (mag, mag_tilt, hand, tilt) = injury::reload_pose_from(progress, rest);
    let rotation = Quat::from_rotation_x(tilt + pitch * (1. - tilt / injury::SUPPORT_TILT).max(0.));
    (
        mag,
        mag_tilt,
        Transform::from_translation(hand).with_rotation(rotation),
    )
}

/// Support glove morphs in hands-view.glb. Open the fingers on the way
/// between grips, then follow the tilt of the magazine while holding it.
fn finger_weights(look: Look, progress: f32) -> [f32; 6] {
    let (reach, pull) = injury::reload_phases(progress);
    // Give the fingertips clearance as they pass the magazine well.
    let resting = (1. - 2. * reach).max(0.).powi(2);
    let holding = (2. * reach - 1.).max(0.).powi(2);
    let [stock, rail, launcher] = match look {
        Look::Charcoal => [0., 0., 0.], // The base pose fits the round handguard.
        Look::Bolt | Look::Heavy => [resting, 0., 0.],
        Look::Coyote | Look::Midnight | Look::Sopmod => [0., resting, 0.],
        Look::Pistol => return [0.; 6], // It has gloves of its own.
        Look::Carbon => [0., 0., resting],
    };
    [
        stock,
        rail,
        launcher,
        1. - resting - holding,
        holding * (1. - pull),
        holding * pull,
    ]
}

/// Where the glove sits round the bolt knob: just behind and under it, so
/// the closed fingers hold it as they hold the pistol grip.
const KNOB_HOLD: Vec3 = Vec3::new(0.017, -0.007, 0.004);

/// The trigger hand through the M24's bolt cycle `t` (#853). It leaves the
/// grip as the cycle starts and reaches the knob during the lift. It
/// rides the knob up, back, home and down, then returns to the grip before
/// the next shot can be fired.
fn bolt_hand(grip: Transform, t: f32) -> Transform {
    let ease = |a: f32, b: f32| {
        let x = ((t - a) / (b - a)).clamp(0., 1.);
        x * x * (3. - 2. * x)
    };
    let reach = ease(0., 0.1) * (1. - ease(0.7, 0.91));
    let knob = super::rifle_models::bolt_knob(t) + KNOB_HOLD;
    // Turn the wrist a little toward the knob on the right.
    let turned = grip.rotation * Quat::from_rotation_z(-0.35);
    Transform {
        translation: grip.translation.lerp(knob, reach),
        rotation: grip.rotation.slerp(turned, reach),
        scale: grip.scale,
    }
}

#[allow(clippy::type_complexity)]
pub fn animate(
    watch: Res<watch::Watch>,
    killcam: Res<super::killcam::Killcam>,
    c: Res<Controls>,
    fixed: Res<Time<Fixed>>,
    p: Res<Player>,
    mut parts: Query<(
        &ViewPart,
        &mut Transform,
        Option<&mut MeshMorphWeights>,
        Option<(&Gloves, &mut Visibility)>,
    )>,
) {
    // The killcam holds the killer's rifle (#561), as the replay viewer
    // holds the watched soldier's.
    let replay = watch.view_weapon().or_else(|| {
        let (look, killer) = killcam.view_weapon()?;
        Some((look, killer.clone()))
    });
    let (look, p) = replay.as_ref().map_or_else(
        || (Look::equipped(&p), &*p),
        |(look, player)| (*look, player),
    );
    // Keep the fingertips on the far side of the solid sniper stocks.
    let grip = Transform::from_translation(match look {
        Look::Bolt => GRIP + vec3(0.026, -0.024, 0.),
        Look::Heavy => GRIP + vec3(0.021, -0.026, 0.),
        Look::Pistol => super::pistol::GRIP,
        _ => GRIP,
    });
    // Between M24 shots the trigger hand works the bolt (#853).
    let grip = match super::rifle_models::cycle(p, fixed.overstep_fraction()) {
        Some(t) if look == Look::Bolt => bolt_hand(grip, t),
        _ => grip,
    };
    let progress = if replay.is_some() {
        p.rifle_reload_progress()
    } else {
        c.reload_view.progress(fixed.overstep_fraction())
    };
    let (mag, mag_tilt, hand) = support_pose(look, progress);
    let prone = ((1.25 - p.height) / 0.57).clamp(0., 1.);
    let local_move = (Quat::from_rotation_y(p.yaw).inverse() * p.speed).clamp_length_max(3.) / 3.;
    let fp_crawl = if replay
        .as_ref()
        .map_or(c.reload_view.elapsed.is_none(), |(_, player)| {
            player.reload <= 0.
        }) {
        injury::crawl_blend(prone, local_move) * (1. - 0.65 * p.ads.clamp(0., 1.))
    } else {
        0.
    };
    let dir = vec3(local_move.x, 0., local_move.z).normalize_or_zero();
    let ads = p.ads.clamp(0., 1.);
    let elbow_shift = |side: f32| {
        // Tuck elbows gently inward & downward during ADS so forearms stay clear of the camera/stock.
        let ads_tuck = vec3(side * -0.018, -0.014, 0.012) * ads;
        if fp_crawl <= 0. || dir == Vec3::ZERO {
            return ads_tuck;
        }
        let (along, lift) = injury::crawl_step(p.stride, side, std::f32::consts::PI, 0.30);
        // Subtle first-person forearm pull that never shifts the rifle or aim point.
        ads_tuck + (dir * (along * 0.22) + vec3(side * 0.006 * lift, 0.010 * lift, 0.)) * fp_crawl
    };
    // Keep contact with the scaled receiver, but measure limb lengths in metres.
    let length = p.arm().specs().barrel_scale;
    let reach = |mut pose: Transform| {
        pose.translation.z *= length;
        pose
    };
    let hand = reach(hand);
    let grip = reach(grip);
    let pistol = look == Look::Pistol;
    let (hand, support_wrist, weights) = if pistol {
        let (hand, closed) = super::pistol::glove(progress);
        let hand = reach(hand);
        let wrist = hand.transform_point(super::pistol::WRIST);
        (hand, wrist, vec![closed])
    } else {
        let weights = finger_weights(look, progress).to_vec();
        (hand, hand.transform_point(wrist(-1.)), weights)
    };
    for (part, mut pose, glove, shown) in &mut parts {
        if let Some((gloves, mut visible)) = shown {
            visible.set_if_neq(if gloves.pistol == pistol {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            });
            if gloves.pistol != pistol {
                continue;
            }
        }
        *pose = match part {
            ViewPart::Arms => Transform::from_scale(vec3(1., 1., length.recip())),
            ViewPart::Magazine => {
                Transform::from_translation(mag).with_rotation(Quat::from_rotation_x(mag_tilt))
            }
            ViewPart::Hand => {
                if let Some(mut glove) = glove
                    && let MeshMorphWeights::Value { weights: current } = &*glove
                    && current[..] != weights[..]
                    && let MeshMorphWeights::Value { weights: current } = &mut *glove
                {
                    current.copy_from_slice(&weights);
                }
                hand
            }
            ViewPart::Grip => grip,
            ViewPart::Sleeve => forearm_from(support_wrist, -1., elbow_shift(-1.)),
            ViewPart::GripSleeve => forearm(grip, 1., elbow_shift(1.)),
        };
    }
}

#[derive(Component)]
pub struct LocalShadowBody {
    pub(super) grip: Option<(contact::Grip, f32)>,
    retained: Option<frag::Held>,
    dropped: Option<(frag::Held, Transform)>,
    handling: Handling,
    magazine: handling::Magazine,
    alive: bool,
    pub(super) collapse: Option<Collapse>,
    motion: collapse::History,
    breath: Breath,
    rest_feet: Vec3,
    rest_yaw: f32,
}

impl Default for LocalShadowBody {
    fn default() -> Self {
        Self {
            grip: None,
            retained: None,
            dropped: None,
            handling: default(),
            magazine: default(),
            alive: true,
            collapse: None,
            motion: default(),
            breath: default(),
            rest_feet: Vec3::ZERO,
            rest_yaw: 0.,
        }
    }
}

/// A material that casts a shadow but draws nothing in the camera's view,
/// for the local soldier, who is seen only as a shadow (#343). Bevy queues a
/// shadow only for meshes on the camera's render layers, so the body cannot
/// hide on another layer. With the prepass off it leaves no depth in the
/// view, and its fragment shader discards every pixel.
#[derive(Asset, TypePath, bevy::render::render_resource::AsBindGroup, Clone, Default)]
pub struct ShadowOnly {}

const SHADOW_ONLY_SHADER: Handle<Shader> =
    bevy::asset::uuid_handle!("714a95e1-f309-43c2-bf93-84d086b06937");

impl Material for ShadowOnly {
    fn fragment_shader() -> bevy::shader::ShaderRef {
        SHADOW_ONLY_SHADER.into()
    }

    fn enable_prepass() -> bool {
        false
    }
}

#[derive(Resource)]
pub struct ShadowOnlyMaterial(Handle<ShadowOnly>);

pub fn shadow_only_plugin(app: &mut App) {
    app.add_systems(
        Update,
        collapse::fingers::sample
            .after(remotes)
            .after(local_shadow)
            .before(skin::pose),
    );
    app.add_systems(
        PostUpdate,
        (
            collapse::fingers::unload,
            collapse::launchers,
            collapse::show_prop,
            sling::draw,
        )
            .chain()
            .before(bevy::transform::TransformSystems::Propagate),
    );
    app.add_observer(bind_nape);
    app.add_plugins(MaterialPlugin::<ShadowOnly>::default());
    app.world_mut()
        .resource_mut::<Assets<Shader>>()
        .insert(
            SHADOW_ONLY_SHADER.id(),
            Shader::from_wgsl(include_str!("shadow_only.wgsl"), "shadow_only.wgsl"),
        )
        .expect("a UUID asset id is always valid");
    let material = app
        .world_mut()
        .resource_mut::<Assets<ShadowOnly>>()
        .add(ShadowOnly {});
    app.insert_resource(ShadowOnlyMaterial(material));
}

/// Tag loaded glTF `Mesh3d` descendants once on spawn:
/// - First-person `scene::Rifle` meshes get `NotShadowCaster` so they never cast
///   a duplicate floating weapon shadow.
/// - `LocalShadowBody` meshes, the soldier and the rifle they carry, get the
///   [`ShadowOnly`] material so the camera never sees them but the sun casts
///   their full-body and rifle shadow. The player's own flashlight does not:
///   it shines from beside that rifle.
#[allow(clippy::type_complexity)]
pub fn shadow_casters(
    mut commands: Commands,
    shadow_only: Res<ShadowOnlyMaterial>,
    added: Query<Entity, (Added<Mesh3d>, Without<ReflexDot>)>,
    parents: Query<&ChildOf>,
    held: Query<
        (),
        Or<(
            With<scene::Rifle>,
            With<super::binoculars::ViewHand>,
            With<super::rocket_launcher::ViewModel>,
        )>,
    >,
    looks: Query<&RifleLook>,
    shadow_bodies: Query<(), With<LocalShadowBody>>,
) {
    for entity in &added {
        let mut surface = view_finish::ViewSurface::Gear;
        for p in parents.iter_ancestors(entity) {
            if let Ok(look) = looks.get(p) {
                surface = view_finish::ViewSurface::Rifle(look.owner);
                if matches!(look.owner, Owner::Remote(_)) {
                    commands.entity(entity).insert(surface);
                    break;
                }
            }
            if held.contains(p) {
                commands
                    .entity(entity)
                    .insert((bevy::light::NotShadowCaster, surface));
                break;
            }
            if shadow_bodies.contains(p) {
                commands
                    .entity(entity)
                    .remove::<MeshMaterial3d<StandardMaterial>>()
                    .insert((
                        MeshMaterial3d(shadow_only.0.clone()),
                        super::flashlight::own_body(),
                    ));
                break;
            }
        }
    }
}

/// Blend into the pin and shell grips, then open the throwing hand.
pub(super) fn throw_fingers(
    remote: Option<&Remote>,
    shadow: Option<&LocalShadowBody>,
    d: &mut crate::skeleton::Drivers,
) {
    if let Some(h) = remote
        .map(|r| r.handling)
        .or_else(|| shadow.map(|s| s.handling))
        && h.item == Item::Grenade
        && h.draw > 0.
    {
        contact::grenade_grip(d, h.draw, h.through);
    }
}

fn held_item(p: &Player) -> Option<frag::Held> {
    if p.health.hp == 0 || !p.carries(p.slot) {
        return None;
    }
    match p.slot {
        WeaponSlot::Frag | WeaponSlot::Smoke if p.frag_cooldown <= 0. => Some(frag::Held::Grenade),
        WeaponSlot::Sensor => Some(frag::Held::Sensor),
        _ => None,
    }
}

#[allow(clippy::type_complexity)]
#[allow(clippy::too_many_arguments)]
pub fn local_shadow(
    p: Res<Player>,
    link: Option<Res<net::Client>>,
    map: Res<Range>,
    time: Res<Time>,
    mut belts: Query<(&Belt, &mut MeshMorphWeights)>,
    mut items: Query<
        (&frag::Held, &mut Visibility, &mut Transform),
        (Without<ArmJoint>, Without<Joint>, Without<LocalShadowBody>),
    >,
    mut body: Single<
        (&mut LocalShadowBody, &mut Transform, &Children),
        (Without<Remote>, Without<Joint>, Without<ArmJoint>),
    >,
    mut joints: Query<
        (&Joint, &mut Transform, Option<&Children>),
        (Without<LocalShadowBody>, Without<Remote>, Without<ArmJoint>),
    >,
    mut arm_joints: Query<
        (&mut ArmJoint, &mut Transform, Option<&mut Visibility>),
        (Without<LocalShadowBody>, Without<Remote>, Without<Joint>),
    >,
) {
    let (actor, root, children) = &mut *body;
    let dt = time.delta_secs();
    let tick = time.elapsed_secs_f64() / crate::sim::DT as f64;
    // A cancelled wind-up still owns the grenade until the hand has
    // returned to the carrier. Actual throws release at the simulation edge.
    if p.health.hp == 0 && actor.alive && p.frag_cooldown <= 0. {
        actor.dropped = items
            .iter()
            .find(|(item, _, _)| Some(**item) == actor.retained)
            .map(|(item, _, mount)| (*item, *mount));
    }
    let mut fallen = None;
    if p.health.hp > 0 {
        if !actor.alive || actor.collapse.is_some() {
            actor.collapse = None;
            actor.magazine = default();
            actor.handling = default();
            actor.breath = Breath::default();
            actor.alive = true;
        }
        root.translation = p.feet;
        root.rotation = Quat::from_rotation_y(p.yaw);
        actor.rest_feet = p.feet;
        actor.rest_yaw = p.yaw;
        let pose = net::Pose::of(0, &p);
        let mut figure = if let Some(carry) = super::rocket_launcher::Carry::local(&p) {
            actor.handling.stow_grenade();
            actor.handling.sights = actor.handling.aim(p.ads, dt);
            let mut f = injury::Body::player(&p).figure;
            super::rocket_launcher::hold(&mut f, carry);
            f
        } else if pose.pistol {
            actor.handling = Handling {
                sights: actor.handling.aim(p.ads, dt),
                ..default()
            };
            let mut f = injury::Body::player(&p).figure;
            super::pistol::hold(&mut f);
            f
        } else {
            let item = match p.slot {
                WeaponSlot::Rifle if p.frag_cooldown > 0. => Item::Grenade,
                WeaponSlot::Frag | WeaponSlot::Smoke | WeaponSlot::Sensor => Item::Grenade,
                WeaponSlot::Binoculars => Item::Glasses,
                _ => Item::Rifle,
            };
            let request = Request {
                item,
                pitch: Pitch::new(pose.pitch, 0.),
                aim: p.ads,
                reload: p.reload,
                charge: p.throw_strength(),
                released: p.frag_cooldown > 0.,
                bolt: super::rifle_models::cycle(&p, 0.).unwrap_or_default(),
            };
            actor.handling.advance_at(request, tick, dt, |stage| {
                stage.pose(
                    &pose,
                    fc_sim::character_profile::standard().gait,
                    &AimSpring::default(),
                    0.,
                    None,
                )
            })
        };
        let selected = if matches!(pose.action, net::HandAction::Throw(_)) {
            Some(frag::Held::Grenade)
        } else {
            held_item(&p)
        };
        actor.retained = actor.handling.held(actor.retained, selected);
        actor.handling.finish();
        actor.grip = contact::Grip::live(&pose, actor.handling);
        actor
            .breath
            .advance(dt, injury::IdleProfile::of(0.).breath_hz, p.speed.length());
        let neutral = figure.chest.rotation;
        actor
            .breath
            .carry(&mut figure, time.elapsed_secs(), 0., &pose, neutral);
        actor
            .motion
            .arm_support(&mut figure, &pose, None, Some(&p.health), dt);
        contact::plant_elbows(&mut figure, root, &map);
        settle_neck(&mut figure);
        actor.motion.sample(&figure, p.yaw, dt);
        let handling = actor.handling;
        let props = actor.magazine.props(**root, &figure, handling, dt, &map);
        for child in children.iter() {
            if let Ok((joint, mut transform, arm_children)) = joints.get_mut(child) {
                *transform = joint.pose(&figure);
                if matches!(joint, Joint::Arms)
                    && let Some(arm_children) = arm_children
                {
                    update_arm_joints(arm_children, &mut arm_joints, &figure, None, props);
                }
            }
        }
    } else {
        actor.retained = None;
        if actor.alive || actor.collapse.is_none() {
            actor.rest_feet =
                actor
                    .motion
                    .interruption_origin(actor.rest_feet, p.feet, p.speed, dt);
            actor.rest_yaw = p.yaw;
            let action = actor.handling;
            let dropped = actor.dropped;
            actor.collapse = Some(Collapse::local(&p, link.as_deref()).interrupt(
                &mut actor.motion,
                action,
                dropped,
            ));
            actor.alive = false;
        }
        let base = Transform::from_translation(actor.rest_feet)
            .with_rotation(Quat::from_rotation_y(actor.rest_yaw));
        let actor = &mut **actor;
        let collapse = actor.collapse.as_mut().unwrap();
        **root = collapse.advance(&map, base, dt);
        let rig = collapse::collapsed_rig(p.health, collapse);
        let figure = collapse.figure(&rig);
        let props = actor
            .magazine
            .props(**root, &figure, actor.handling, dt, &map);
        fallen = collapse.held(&figure);
        let dressed = collapse::dressed(collapse, &figure);
        for child in children.iter() {
            if let Ok((joint, mut pose_t, arm_children)) = joints.get_mut(child) {
                *pose_t = dressed(joint);
                if matches!(joint, Joint::Arms)
                    && let Some(arm_children) = arm_children
                {
                    update_arm_joints(
                        arm_children,
                        &mut arm_joints,
                        &figure,
                        Some(collapse),
                        props,
                    );
                }
            }
        }
    }
    let held = actor.retained;
    for (item, mut visibility, mut mount) in &mut items {
        if p.health.hp > 0
            && let Some((kind, rest)) = actor.dropped
            && *item == kind
        {
            *mount = rest;
            actor.dropped = None;
        }
        // A fallen body keeps the item it died holding, away from the glove.
        if let Some((kind, at)) = fallen
            && *item == kind
        {
            *mount = at;
            visibility.set_if_neq(Visibility::Inherited);
            continue;
        }
        visibility.set_if_neq(if Some(*item) == held {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
    fit_belts(std::iter::once(*children), &joints, &mut belts);
}

#[derive(Component)]
pub struct Remote {
    pub(super) profile: usize,
    id: u64,
    /// As last drawn, for the overlay of a demo.
    pose: net::Pose,
    height: f32,
    stride: f32,
    speed: Vec3,
    alive: bool,
    pub(super) collapse: Option<Collapse>,
    motion: collapse::History,
    breath: Breath,
    rest_feet: Vec3,
    rest_yaw: f32,
    /// How far the sights are up, eased like the server raises them.
    ads: f32,
    /// Seconds left on the rifle's reload, zero when not reloading.
    reload: f32,
    /// The change of pace the drawn upper body leans into.
    surge: injury::Surge,
    handling: Handling,
    attention: HeadFollow,
    /// Kind retained through a cancelled draw, cleared at release.
    pub(super) grenade_smoke: Option<bool>,
    magazine: handling::Magazine,
    lag: AimSpring,
    carry: Carry,
    /// The feet through turns on the spot.
    footing: injury::Footing,
}
/// The eyes choose a world point after the body has been posed. Keep
/// their lead on a switch, then share the look with the neck. Measure
/// from the unmodified head each time so a held gaze cannot accumulate.
#[derive(Default)]
struct HeadFollow {
    target: Option<Vec3>,
    wait: f32,
    turn: Vec2,
}

impl HeadFollow {
    fn fixate(&mut self, point: Vec3, switched: bool) {
        if switched {
            self.wait = 0.13;
        }
        self.target = Some(point);
    }

    fn pose(&mut self, f: &mut Figure, root: &Transform, dt: f32, free: bool) {
        // Only consume a fixation updated by the eyes on the previous frame.
        let Some(point) = self.target.take().filter(|_| free) else {
            *self = default();
            return;
        };
        self.wait = (self.wait - dt).max(0.);
        if self.wait == 0. {
            let head = *root * f.head();
            let origin = head.transform_point(vec3(0., 0.65, -0.125));
            let to = head.rotation.inverse() * (point - origin).normalize_or_zero();
            let goal = if to.z < -0.5 {
                let yaw = (-to.x).atan2(-to.z);
                let pitch = to.y.clamp(-1., 1.).asin();
                // Keep a 30 degree look inside the eyes' 0.26 rad
                // viewer cone even when the idle glance turns away.
                vec2(
                    (yaw * 0.55).clamp(-0.27, 0.27),
                    (pitch * 0.4).clamp(-0.07, 0.07),
                )
            } else {
                Vec2::ZERO
            };
            self.turn = self.turn.lerp(goal, 1. - (-12. * dt).exp());
        }
        f.glance = (f.glance + self.turn.x).clamp(-1.2, 1.2);
        f.look += self.turn.y / 0.9;
    }
}

impl Remote {
    pub(super) fn fixate(&mut self, point: Vec3, switched: bool) {
        self.attention.fixate(point, switched);
    }

    pub fn id(&self) -> u64 {
        self.id
    }
    pub(super) fn bolt(&self) -> f32 {
        self.handling.bolt
    }

    pub(super) fn pin_pull(&self) -> f32 {
        actions::pull(self.handling.charge, self.handling.through)
    }

    pub(super) fn action_phases(&self) -> [f32; 4] {
        let h = self.handling;
        [h.reload, h.bolt, h.charge, h.through]
    }

    pub(super) fn grip(&self) -> Option<(contact::Grip, f32)> {
        contact::Grip::live(&self.pose, self.handling)
    }

    pub fn pose(&self) -> &net::Pose {
        &self.pose
    }
    pub fn height(&self) -> f32 {
        self.height
    }
    pub fn alive(&self) -> bool {
        self.alive
    }
    /// Drawn sight raise, 0 to 1, including the time to shoulder the rifle.
    pub fn ads(&self) -> f32 {
        self.ads
    }
    /// Ground speed, metres a second.
    pub fn speed(&self) -> f32 {
        self.speed.length()
    }
    /// Current respiratory sample for the face driver. Reading it never
    /// advances the clock, even when the face updates at a different LOD.
    pub(super) fn breath(&self) -> Breath {
        self.breath
    }
    /// Seconds left on the rifle's reload, zero when not reloading.
    pub fn reload(&self) -> f32 {
        self.reload
    }
}
#[derive(Component)]
pub enum Joint {
    Head,
    Chest,
    Pelvis,
    Arms,
    Thigh(f32),
    Shin(f32),
    Boot(f32),
}

/// The armband that marks a remote soldier's team. Hidden without teams.
#[derive(Component)]
pub struct TeamBand(u64);

#[derive(Resource)]
pub struct Bands {
    mesh: Handle<Mesh>,
    gold: Handle<StandardMaterial>,
    blue: Handle<StandardMaterial>,
}

pub fn setup_bands(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let cloth = |color: u32| StandardMaterial {
        base_color: super::scene::color(color),
        perceptual_roughness: 0.9,
        ..default()
    };
    commands.insert_resource(Bands {
        mesh: meshes.add(Cylinder::new(0.074, 0.045)),
        gold: materials.add(cloth(super::match_hud::GOLD)),
        blue: materials.add(cloth(super::match_hud::BLUE)),
    });
}

/// Show each remote soldier's armband in their team's colour.
pub fn team_bands(
    link: Option<Res<net::Client>>,
    bands: Res<Bands>,
    mut marks: Query<(
        &TeamBand,
        &mut Visibility,
        &mut MeshMaterial3d<StandardMaterial>,
    )>,
) {
    let Some(link) = link else {
        return;
    };
    for (band, mut visible, mut material) in &mut marks {
        let team = link.team(band.0);
        visible.set_if_neq(if team.is_some() {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
        let wanted = match team {
            Some(net::Team::Blue) => &bands.blue,
            _ => &bands.gold,
        };
        if material.0 != *wanted {
            material.0 = wanted.clone();
        }
    }
}

pub fn soldier(
    body: &mut ChildSpawnerCommands,
    assets: &AssetServer,
    remote: Option<(u64, &muzzle_flash::FlashAssets, &Bands)>,
    owner: Owner,
    profiles: &Profiles,
    profile: usize,
) {
    let look = &profiles.all[profile];
    body.spawn(sling::Sling::new(owner));
    // The skinned body draws the legs and arms, posed from the joints below.
    // The pockets, straps and knee protectors ride on the leg joints, and the
    // boot soles flex at the ball as the heel lifts.
    for sign in [-1., 1.] {
        body.spawn((
            Joint::Thigh(sign),
            model(
                assets,
                if sign < 0. {
                    "thigh-left"
                } else {
                    "thigh-right"
                },
            ),
            super::skin::Bare,
            Transform::from_xyz(sign * 0.115, 0.855, 0.),
        ));
        body.spawn((
            Joint::Shin(sign),
            model(assets, "shin"),
            super::skin::Bare,
            Transform::from_xyz(sign * 0.115, 0.46, 0.),
        ));
        body.spawn((
            Joint::Boot(sign),
            WorldAssetRoot(assets.load(GltfAssetLabel::Scene(1).from_asset("kit/shin.glb"))),
            Transform::from_xyz(sign * 0.14, 0.066, 0.),
        ))
        .observe(super::skin::bind_boot);
    }
    super::skin::spawn(body, assets, profile);
    // Paired glTF scenes share the same chest and neck pivots. Choose once at
    // spawn so equipment changes and interpolation cannot change a silhouette.
    let part = |index| {
        WorldAssetRoot(assets.load(GltfAssetLabel::Scene(index).from_asset("kit/torso.glb")))
    };
    body.spawn((
        Joint::Head,
        garment::Outfit(profile),
        part(look.head.scene),
        Transform::from_xyz(0., 0.855, 0.),
    ));
    body.spawn((Joint::Pelvis, Transform::default()));
    let mut vest = body.spawn((
        Joint::Chest,
        garment::Outfit(profile),
        part(look.kit.vest_scene),
        Transform::from_xyz(0., 0.855, 0.),
    ));
    vest.observe(bind_belt);
    body.spawn((
        Joint::Arms,
        Transform::from_xyz(0., 0.855, 0.),
        Visibility::default(),
    ))
    .with_children(|upper| {
        let rifle = muzzle_flash::THIRD_PERSON_RIFLE;
        upper
            .spawn((ArmJoint::Rifle, Transform::default(), Visibility::default()))
            .with_children(|mount| {
                for (look, body, _) in MODULAR_RIFLES {
                    mount.spawn((
                        model(assets, body),
                        RifleLook { look, owner },
                        Transform::from_translation(rifle),
                    ));
                }
                mount.spawn((
                    RifleSlot {
                        owner,
                        stretch: true,
                    },
                    Transform::from_translation(rifle),
                ));
                mount.spawn((
                    super::flashlight::Lamp(owner),
                    Transform::from_translation(super::flashlight::THIRD_PERSON),
                ));
                if let Some((id, flash_assets, _)) = remote {
                    muzzle_flash::spawn_remote(mount, id, flash_assets);
                }
            });
        for (look, _, magazine) in MODULAR_RIFLES {
            let visible = RifleLook { look, owner };
            upper.spawn((
                ArmJoint::Magazine,
                model(assets, magazine),
                visible,
                Transform::from_translation(rifle + MAG),
            ));
        }
        if owner != Owner::Fixed {
            upper
                .spawn((
                    ArmJoint::SpentMagazine,
                    Transform::default(),
                    Visibility::Hidden,
                ))
                .with_children(|mount| {
                    for (look, _, magazine) in MODULAR_RIFLES {
                        mount.spawn((
                            model(assets, magazine),
                            RifleLook { look, owner },
                            Transform::default(),
                        ));
                    }
                });
        }
        upper
            .spawn((
                super::binoculars::InHand(owner),
                ArmJoint::Binoculars,
                Transform::default(),
                Visibility::Hidden,
            ))
            .with_children(|pair| super::binoculars::model(pair, assets, false));
        upper.spawn((ArmJoint::Transfer(0.), Transform::IDENTITY));
        let holder = super::rocket_launcher::Holder::Soldier(owner);
        super::rocket_launcher::model(upper, assets, holder);
        for (side, grasp) in [(-1., SUPPORT), (1., GRIP)] {
            let shoulder = shoulder(side);
            let elbow = injury::crawl_elbow(side, 0., 0., Vec3::ZERO);
            let hand = rifle + grasp;
            let mut grip = upper.spawn((Transform::from_translation(hand), Visibility::default()));
            if side < 0. {
                grip.insert(ArmJoint::SupportHand);
            } else {
                // Every firing hand follows the figure, so it can leave the
                // grip for the binoculars (#723).
                grip.insert(ArmJoint::GripHand);
                if owner == Owner::Local {
                    grip.insert(LocalGrip);
                } else if let Owner::Remote(id) = owner {
                    grip.insert(frag::RemoteGrip::new(id));
                }
            }
            let mut arm = upper.spawn((
                ArmJoint::Upper(side),
                segment(shoulder, elbow),
                Visibility::default(),
            ));
            if let Some((id, _, bands)) = remote {
                // Round the sleeve below the shoulder pad, on both sides.
                arm.with_child((
                    TeamBand(id),
                    Mesh3d(bands.mesh.clone()),
                    MeshMaterial3d(bands.gold.clone()),
                    Transform::from_xyz(0., 0.035, 0.),
                    Visibility::Hidden,
                ));
            }
        }
    });
}

// A yaw change (even a shot's small kick) asks lead_held to re-solve
// rifle elbows. Apply the weapon's own poles and wrist turns afterwards.
fn aim_separate(f: &mut Figure, pose: &net::Pose, spin: f32, held: f32) {
    f.lead_held(spin, held);
    if pose.pistol {
        super::pistol::hold(f);
    } else {
        super::rocket_launcher::hold(f, super::rocket_launcher::Carry::of(pose));
    }
}

/// Remote soldiers' body joints, kept apart from their arm joints.
type BodyJoints<'w, 's> = Query<
    'w,
    's,
    (
        &'static Joint,
        &'static mut Transform,
        Option<&'static Children>,
    ),
    (Without<Remote>, Without<ArmJoint>),
>;

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn remotes(
    mut link: Option<ResMut<net::Client>>,
    mut commands: Commands,
    mut existing: Query<(
        Entity,
        &mut Remote,
        &mut Transform,
        &Children,
        &mut Visibility,
    )>,
    mut joints: BodyJoints,
    mut arm_joints: Query<
        (&mut ArmJoint, &mut Transform, Option<&mut Visibility>),
        (Without<Remote>, Without<Joint>),
    >,
    wound_marks: Query<(Entity, &wounds::WoundMark)>,
    mut wound_queue: ResMut<wounds::WoundQueue>,
    assets: Res<AssetServer>,
    flash_assets: Res<muzzle_flash::FlashAssets>,
    bands: Res<Bands>,
    mut flashes: ResMut<muzzle_flash::MuzzleFlashes>,
    (time, fixed, map): (Res<Time>, Res<Time<Fixed>>, Res<Range>),
    (mut held, mut launchers, mut lit, mut pistols): (
        ResMut<super::binoculars::Held>,
        ResMut<super::rocket_launcher::Held>,
        ResMut<super::flashlight::Lit>,
        ResMut<super::pistol::Held>,
    ),
    killcam: Res<super::killcam::Killcam>,
    spectate: Res<super::spectate::Spectate>,
    (watch, shots, mut belts, profiles): (
        Res<super::watch::Watch>,
        Option<Res<super::dev_shot::Shots>>,
        Query<(&Belt, &mut MeshMorphWeights)>,
        Res<Profiles>,
    ),
) {
    let parade = shots
        .as_deref()
        .and_then(|shots| trace::sequence::parade(shots, &map));
    trace::parade(shots.as_deref(), parade.as_deref());
    let preview = parade.is_some() && link.is_none() && watch.shown().is_none();
    // A recording being watched shows everyone as recorded, except the
    // player whose eyes the camera looks through (#255).
    let (poses, hidden) = if let Some((poses, eyes)) = watch.shown() {
        (poses.to_vec(), eyes)
    } else if let Some(link) = link.as_deref_mut() {
        let live = if link.error.is_some() {
            vec![]
        } else {
            link.playback.sample(time.delta_secs())
        };
        // The killcam shows everyone where they were, except the killer whose
        // eyes the camera looks through.
        let (poses, hidden) = super::killcam::poses(link, &killcam, fixed.overstep_fraction())
            .map_or((live, None), |(poses, killer)| (poses, Some(killer)));
        if let Some(own) = &watch.loose {
            // A demo's free camera sees the recorded player too.
            let mut poses = poses;
            poses.retain(|p| p.id != own.id);
            poses.push(*own);
            (poses, None)
        } else {
            // Nor the teammate being watched (#267).
            let hidden = hidden.or_else(|| spectate.eyes(&poses));
            (poses, hidden)
        }
    } else if let Some(parade) = parade {
        (parade, None)
    } else {
        for (entity, actor, _, _, _) in &existing {
            flashes.clear_remote(actor.id);
            wound_queue.clear_remote(actor.id);
            commands.entity(entity).despawn();
        }
        return;
    };
    let dt = time.delta_secs();
    let tick = time.elapsed_secs_f64() / crate::sim::DT as f64;
    launchers.update(&poses);
    held.0.clear();
    pistols.0 = poses
        .iter()
        .filter(|p| p.alive() && p.pistol)
        .map(|p| p.id)
        .collect();
    lit.0 = poses
        .iter()
        .filter(|p| p.alive() && p.torch)
        .map(|p| p.id)
        .collect();
    for (entity, mut actor, mut root, children, mut visibility) in &mut existing {
        visibility.set_if_neq(if hidden == Some(actor.id) {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        });
        let Some(pose) = poses.iter().find(|p| p.id == actor.id) else {
            flashes.clear_remote(actor.id);
            wound_queue.clear_remote(actor.id);
            commands.entity(entity).despawn();
            continue;
        };
        actor.pose = *pose;
        if pose.alive() {
            let phase = (actor.id % 97) as f32 * 0.618;
            if !actor.alive || actor.collapse.is_some() {
                actor.ads = 0.;
                actor.breath = Breath::new(phase);
                actor.surge = default();
                actor.handling = Handling::new(pose);
                actor.attention = default();
                actor.grenade_smoke = None;
                actor.magazine = default();
                actor.carry = default();
                actor.lag = AimSpring {
                    pitch: pose.pitch,
                    ..default()
                };
                // Respawn: clear any collapse, wound marks, and flinch cleanly.
                actor.collapse = None;
                actor.alive = true;
                wound_queue.clear_remote(actor.id);
                wounds::despawn_owner_marks(
                    &mut commands,
                    wounds::WoundOwner::Remote(actor.id),
                    &wound_marks,
                );
            }
            root.translation = pose.feet;
            root.rotation = Quat::from_rotation_y(pose.yaw);
            actor.height = pose.height;
            if dt > 0. {
                let turned = (pose.yaw - actor.rest_yaw + PI).rem_euclid(TAU) - PI;
                actor.lag.advance(turned, pose.pitch, dt);
            }
            actor.speed = pose.speed;
            actor.stride = pose.stride;
            actor.rest_feet = pose.feet;
            actor.rest_yaw = pose.yaw;
            actor.reload = pose.rifle_reload();
            let profile = &profiles.all[actor.profile];
            let idle = injury::IdleProfile::draw(phase, profile.idle);
            let velocity = root.rotation.inverse() * pose.speed;
            let surge = actor
                .surge
                .follow_with(velocity, dt, profile.movement.brake_rate);
            let held_turn = actor.footing.turning();
            let request = Request {
                pitch: Pitch::new(pose.pitch, actor.lag.rate.y),
                ..Request::remote(pose)
            };
            let separate = pose.rocket || pose.pistol;
            let action = !separate
                && (!actor.handling.at_rifle()
                    || request.item != Item::Rifle
                    || request.bolt > 0.
                    || request.reload > 0.);
            // During a sweep sample the same contact solve as a weapon
            // change. Preserve the normal gait and planted turn order
            // for the final rifle pose. Steady carries need no previews.
            let mut lag = actor.lag;
            let mut figure = if separate {
                // Both hands switch immediately. Discard any old rifle,
                // optics or grenade stroke, keeping the eased sight lift.
                actor.handling = Handling {
                    sights: actor.handling.aim(request.aim, dt),
                    ..default()
                };
                fc_server::rewind::body_with_gait(pose, actor.handling.sights, profile.gait).figure
            } else {
                let habit = (phase, idle, profile.movement, actor.surge.pace());
                let sample =
                    |stage: Handling| stage.pose(pose, profile.gait, &lag, held_turn, Some(habit));
                if action {
                    actor.handling.advance_at(request, tick, dt, sample)
                } else {
                    if actor.handling.sights != request.aim
                        || actor.handling.pitch != Some(request.pitch)
                    {
                        // Share the lift with the transfer of weight
                        // until both boots are back under the torso.
                        let mut goal = request;
                        if actor.footing.stepping().is_some() {
                            goal.aim = goal.aim.min(actor.handling.sights + 1.5 * dt);
                        }
                        actor.handling.advance_at(goal, tick, dt, sample);
                    }
                    let mut drawn = *pose;
                    if let Some(pitch) = actor.handling.pitch {
                        drawn.pitch = pitch.look;
                        lag.rate.y = pitch.rate;
                    }
                    fc_server::rewind::body_with_gait(&drawn, actor.handling.sights, profile.gait)
                        .figure
                }
            };
            // Throw carries elapsed time only. Keep the last observed kind
            // through the stroke. A quick throw from the rifle is a frag.
            let selected = match pose.action {
                net::HandAction::Smoke(_) => Some(true),
                net::HandAction::Frag(_) => Some(false),
                net::HandAction::Throw(_) => Some(actor.grenade_smoke.unwrap_or(false)),
                _ => None,
            };
            actor.grenade_smoke = actor.handling.held(actor.grenade_smoke, selected);
            actor.handling.finish();
            actor.ads = if actor.handling.draw > 0. {
                actor.handling.lift
            } else {
                actor.handling.sights
            };
            if figure.hold.is_some() {
                held.0.push((pose.id, actor.ads > 0.5, figure.prone > 0.5));
            }
            // Prone and on ladders the feet do not step round.
            let settled = figure.prone > 0. || figure.climbing;
            let pace = if settled { 9. } else { actor.speed.length() };
            let (turn, lift) = actor.footing.follow_with(pose.yaw, pace, dt, profile.turn);
            let at_ease = if settled {
                0.
            } else {
                (1. - actor.ads) * (1. - actor.speed.length() / 1.5)
            };
            let rest = idle.load * at_ease.clamp(0., 1.) * (1. - actor.handling.draw);
            figure.plant_with(
                turn,
                lift,
                (actor.footing.load() + rest).clamp(-1., 1.),
                profile.turn,
            );
            if !action {
                figure.habit_with(
                    phase,
                    (1. - actor.ads) * (1. - actor.speed.length() / 2.),
                    idle,
                );
            }
            if !action && !separate {
                figure.tactical(velocity, actor.ads, profile.movement, actor.surge.pace());
            }
            let neutral = figure.chest.rotation;
            figure.lean_into(surge);
            figure.look_around_with(
                time.elapsed_secs(),
                phase,
                (1. - actor.ads) * (1. - actor.speed.length() / 3.) * (1. - figure.prone),
                idle,
            );
            if separate {
                aim_separate(&mut figure, pose, actor.lag.rate.x, actor.footing.turning());
            } else if !action {
                lag.pose_with_idle(
                    &mut figure,
                    actor.footing.turning(),
                    Some((idle, actor.speed.length())),
                );
            }
            if !action && !separate {
                let ads = actor.ads;
                actor
                    .carry
                    .follow(&mut figure, root.rotation, pose.speed.length(), ads, dt);
            } else {
                actor.carry = default();
            }
            actor.breath.advance_with(
                dt,
                idle.breath_hz,
                pose.speed.length(),
                profile.movement.recovery_s,
            );
            actor
                .breath()
                .carry(&mut figure, time.elapsed_secs(), phase, pose, neutral);
            let free = !pose.aiming && actor.ads == 0. && !pose.glasses && figure.hold.is_none();
            actor.attention.pose(&mut figure, &root, dt, free);
            // The boots stand on the slope or stair under them, as the
            // server's hit volumes do (2.8), and hold their spot while
            // they bear weight (2.10).
            let ground = map.footing(&root, figure.soles());
            let under = |p| map.ground_under(&root, p);
            actor.footing.stand(&mut figure, ground, &under, &root, dt);
            trace::sequence::action(actor.id, &mut figure, &mut flashes);
            let hit = wound_queue.flinches.get(&actor.id);
            actor.motion.arm_support(&mut figure, pose, hit, None, dt);
            if let Some(flinch) = hit {
                let followups = wound_queue.followups(actor.id);
                actor.motion.react(
                    flinch,
                    followups,
                    &root,
                    &mut figure,
                    pose.speed.length(),
                    dt,
                );
            }
            contact::plant_elbows(&mut figure, &root, &map);
            settle_neck(&mut figure);
            actor.motion.sample(&figure, pose.yaw, dt);
            let handling = actor.handling;
            let props = actor.magazine.props(*root, &figure, handling, dt, &map);
            for child in children.iter() {
                if let Ok((joint, mut transform, arm_children)) = joints.get_mut(child) {
                    let mut posed = joint.pose(&figure);
                    snap(&mut posed, wound_queue.flinch_for(actor.id, joint));
                    *transform = posed;
                    if matches!(joint, Joint::Arms)
                        && let Some(arm_children) = arm_children
                    {
                        update_arm_joints(arm_children, &mut arm_joints, &figure, None, props);
                    }
                }
            }
        } else {
            if actor.alive || actor.collapse.is_none() {
                // Fresh death: snapshot last live pose and seed directional collapse (#133).
                actor.rest_feet =
                    actor
                        .motion
                        .interruption_origin(actor.rest_feet, pose.feet, actor.speed, dt);
                actor.rest_yaw = pose.yaw;
                // A killcam can show our own death as a remote after the
                // live wound queue has drained. Never consume a live hit
                // while watching an earlier tick or a saved recording.
                let replay = killcam.replay.as_ref();
                let queued = if replay.is_none() && watch.shown().is_none() {
                    wound_queue.take_fatal_impact(actor.id)
                } else {
                    None
                };
                let fatal = link
                    .as_deref()
                    .filter(|_| watch.shown().is_none())
                    .and_then(|l| {
                        let tick = replay.map_or_else(
                            || l.playback.view().map(|v| v.a),
                            |r| Some(r.tick(fixed.overstep_fraction()) as u64),
                        )?;
                        collapse::recorded_hit(&l.recording, actor.id, tick)
                    })
                    .or(queued);
                let seed = if preview {
                    actor.id ^ (pose.feet.x.to_bits() as u64).wrapping_mul(31)
                } else {
                    actor.id
                };
                let action = actor.handling;
                actor.collapse = Some(
                    Collapse::from_hit(fatal, None, pose.feet, actor.speed, pose.yaw, seed)
                        .with_stance(actor.height)
                        .with_stride(actor.stride)
                        .interrupt(&mut actor.motion, action, None),
                );
                actor.alive = false;
                flashes.clear_remote(actor.id);
            }
            let base = Transform::from_translation(actor.rest_feet)
                .with_rotation(Quat::from_rotation_y(actor.rest_yaw));
            let scale = root.scale;
            let actor = &mut *actor;
            let collapse = actor.collapse.as_mut().unwrap();
            *root = collapse.advance(&map, base, dt).with_scale(scale);
            let rig = collapse::collapsed_rig(injury::Health::default(), collapse);
            let figure = collapse.figure(&rig);
            let props = actor
                .magazine
                .props(*root, &figure, actor.handling, dt, &map);
            let dressed = collapse::dressed(collapse, &figure);
            for child in children.iter() {
                if let Ok((joint, mut pose_t, arm_children)) = joints.get_mut(child) {
                    *pose_t = dressed(joint);
                    if matches!(joint, Joint::Arms)
                        && let Some(arm_children) = arm_children
                    {
                        update_arm_joints(
                            arm_children,
                            &mut arm_joints,
                            &figure,
                            Some(collapse),
                            props,
                        );
                    }
                }
            }
        }
    }
    for pose in poses.iter() {
        if existing
            .iter()
            .any(|(_, actor, _, _, _)| actor.id == pose.id)
        {
            continue;
        }
        if !pose.alive() {
            // Don't spawn an already-dead peer we never saw alive. The server stops
            // tracking disconnected peers, so their dead body wouldn't ever clear.
            continue;
        }
        let profile = profiles.index(pose.id.saturating_sub(1) as usize, preview);
        commands
            .spawn((
                Remote {
                    profile,
                    pose: *pose,
                    id: pose.id,
                    height: pose.height,
                    stride: pose.stride,
                    speed: pose.speed,
                    alive: true,
                    collapse: None,
                    motion: default(),
                    breath: Breath::new((pose.id % 97) as f32 * 0.618),
                    rest_feet: pose.feet,
                    rest_yaw: pose.yaw,
                    ads: f32::from(pose.glasses && pose.aiming),
                    reload: 0.,
                    surge: default(),
                    handling: Handling::new(pose),
                    attention: default(),
                    grenade_smoke: None,
                    magazine: default(),
                    carry: default(),
                    lag: AimSpring {
                        pitch: pose.pitch,
                        ..default()
                    },
                    footing: default(),
                },
                Transform::from_translation(pose.feet)
                    .with_rotation(Quat::from_rotation_y(pose.yaw))
                    .with_scale(profiles.scale(profile)),
                Visibility::default(),
            ))
            .with_children(|body| {
                soldier(
                    body,
                    &assets,
                    Some((pose.id, &flash_assets, &bands)),
                    Owner::Remote(pose.id),
                    &profiles,
                    profile,
                )
            });
    }
    fit_belts(
        existing.iter().map(|(.., children, _)| children),
        &joints,
        &mut belts,
    );
}

/// Use the drawn joints after collapse blending, so the belt ring takes
/// the same share of the limited lumbar arch as the seat bone. This is
/// also needed on offline range dummies and the local shadow.
fn fit_belts<'a, F: bevy::ecs::query::QueryFilter>(
    bodies: impl Iterator<Item = &'a Children>,
    joints: &Query<(&Joint, &mut Transform, Option<&Children>), F>,
    belts: &mut Query<(&Belt, &mut MeshMorphWeights)>,
) {
    let mut turns = Vec::new();
    for children in bodies {
        let (mut vest, mut pelvis) = (None, Quat::IDENTITY);
        for child in children.iter() {
            match joints.get(child) {
                Ok((Joint::Chest, at, _)) => vest = Some((child, at.rotation)),
                Ok((Joint::Pelvis, at, _)) => pelvis = at.rotation,
                _ => {}
            }
        }
        if let Some((vest, chest)) = vest {
            turns.push((
                vest,
                belt_weights(chest, pelvis),
                carrier_weights(chest, pelvis),
            ));
        }
    }
    for (belt, mut weights) in belts {
        if let Some((_, turn, arch)) = turns.iter().find(|(vest, ..)| *vest == belt.vest)
            && let MeshMorphWeights::Value { weights } = &mut *weights
        {
            weights.copy_from_slice(if belt.carrier { arch } else { turn });
        }
    }
}

/// The scan extends below the collar. Weight that skirt to the jacket,
/// fading through the nape to the hairline. Keep the jaw and ears rigid.
fn collar_weight(p: Vec3) -> f32 {
    let ease = |v: f32| {
        let t = v.clamp(0., 1.);
        t * t * (3. - 2. * t)
    };
    ease((0.635 - p.y) / 0.095) * ease((p.z + 0.085) / 0.065)
}

#[derive(Default)]
struct NapeSkins {
    meshes: std::collections::HashMap<AssetId<Mesh>, Handle<Mesh>>,
    bind: Option<Handle<bevy::mesh::skinning::SkinnedMeshInverseBindposes>>,
}

#[allow(clippy::too_many_arguments)]
fn bind_nape(
    ready: On<bevy::world_serialization::WorldInstanceReady>,
    heads: Query<(&ChildOf, &garment::Outfit)>,
    nodes: Query<&ChildOf>,
    mut skins: Local<NapeSkins>,
    profiles: Res<Profiles>,
    children: Query<&Children>,
    joints: Query<&Joint>,
    names: Query<&Name>,
    parts: Query<&Mesh3d>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut binds: ResMut<Assets<bevy::mesh::skinning::SkinnedMeshInverseBindposes>>,
    mut commands: Commands,
) {
    use bevy::mesh::{
        VertexAttributeValues::{Float32x3, Uint16x4},
        skinning::SkinnedMesh,
    };
    let head = ready.entity;
    if !matches!(joints.get(head), Ok(Joint::Head)) {
        return;
    }
    let Ok((parent, outfit)) = heads.get(head) else {
        return;
    };
    let Some(chest) = children
        .get(parent.parent())
        .into_iter()
        .flatten()
        .copied()
        .find(|&e| matches!(joints.get(e), Ok(Joint::Chest)))
    else {
        return;
    };
    let look = &profiles.all[outfit.0].head;
    let eye = |e: Entity| {
        names
            .get(e)
            .is_ok_and(|n| look.eyes.iter().any(|eye| eye == n.as_str()))
    };
    for node in children.iter_descendants(head) {
        if !names.get(node).is_ok_and(|n| n.as_str() == look.face) {
            continue;
        }
        for part in children.iter_descendants(node) {
            let Ok(handle) = parts.get(part) else {
                continue;
            };
            // The veteran's scene root carries his face's name, so this
            // walk also reaches his eyeballs. A skin ignores their nodes'
            // placement and gaze: it would draw each ball inside the neck
            // at the chest joint and leave the sockets empty.
            if nodes.get(part).is_ok_and(|p| eye(p.parent())) {
                continue;
            }
            // The original mesh may already be on the GPU. Publish a
            // separate layout together with its joints in the same frame.
            let mesh = if let Some(done) = skins.meshes.get(&handle.id()) {
                done.clone()
            } else {
                let Some(mut mesh) = meshes.get(handle.id()).cloned() else {
                    continue;
                };
                let Some(Float32x3(points)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION) else {
                    continue;
                };
                let weights: Vec<_> = points
                    .iter()
                    .map(|&p| {
                        let w = collar_weight(p.into());
                        [1. - w, w, 0., 0.]
                    })
                    .collect();
                let indices = Uint16x4(vec![[0, 1, 0, 0]; weights.len()]);
                mesh.insert_attribute(Mesh::ATTRIBUTE_JOINT_INDEX, indices);
                mesh.insert_attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT, weights);
                let done = meshes.add(mesh);
                skins.meshes.insert(handle.id(), done.clone());
                done
            };
            // Both scenes use the same pelvis-relative bind coordinates.
            let bind = skins.bind.get_or_insert_with(|| {
                binds.add(bevy::mesh::skinning::SkinnedMeshInverseBindposes::from(
                    vec![Mat4::IDENTITY; 2],
                ))
            });
            commands.entity(part).insert((
                Mesh3d(mesh),
                SkinnedMesh {
                    inverse_bindposes: bind.clone(),
                    joints: vec![head, chest],
                },
            ));
        }
    }
}

/// The vest scenes' nodes that carry the belt ring, as named in torso.glb.
/// Above [`BELT_TOP`] they are straps and pouches on the vest; below it,
/// the belt. No triangle crosses the cut.
const BELT: [&str; 3] = ["torso_625f400", "torso_34362c0", "torso_2325280"];
/// Top of the belt ring above the hip centre, in the chest frame, metres.
const BELT_TOP: f32 = 0.15;

/// A belt-ring or carrier mesh of a vest scene, with the vest (the chest joint) it
/// hangs from. Its own morph weights, not the vest's: other systems read any
/// kit joint or entity with `MorphWeights` as a boot or a face.
#[derive(Component)]
pub(super) struct Belt {
    vest: Entity,
    carrier: bool,
}

/// Give the belt ring of a vest scene the morphs of [`belt_turns`], so it
/// rolls with the pelvis as the skin of the seat under it does rather than
/// staying square on the rib cage.
#[allow(clippy::too_many_arguments)]
fn bind_belt(
    ready: On<bevy::world_serialization::WorldInstanceReady>,
    outfits: Query<&garment::Outfit>,
    profiles: Res<Profiles>,
    children: Query<&Children>,
    names: Query<&Name>,
    parts: Query<&Mesh3d>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut commands: Commands,
) {
    use bevy::mesh::VertexAttributeValues::Float32x3;
    let Ok(outfit) = outfits.get(ready.entity) else {
        return;
    };
    let carrier_node = &profiles.all[outfit.0].kit.carrier;
    for node in children.iter_descendants(ready.entity) {
        let Ok(name) = names.get(node) else { continue };
        let carrier = name.as_str() == carrier_node;
        if !carrier && !BELT.contains(&name.as_str()) {
            continue;
        }
        for part in children.iter_descendants(node) {
            let Ok(mesh) = parts.get(part) else { continue };
            let Some(shape) = meshes.get(mesh.id()) else {
                continue;
            };
            if !shape.has_morph_targets() {
                let (Some(Float32x3(positions)), Some(Float32x3(normals))) = (
                    shape.attribute(Mesh::ATTRIBUTE_POSITION),
                    shape.attribute(Mesh::ATTRIBUTE_NORMAL),
                ) else {
                    continue;
                };
                let targets = if carrier {
                    carrier_turns(positions, normals)
                } else {
                    belt_turns(positions, normals)
                };
                meshes
                    .get_mut(mesh.id())
                    .unwrap()
                    .set_morph_targets(targets);
            }
            commands.entity(part).insert((
                MeshMorphWeights::Value {
                    weights: vec![0.; if carrier { 2 } else { 9 }],
                },
                Belt {
                    vest: ready.entity,
                    carrier,
                },
            ));
        }
    }
}

/// The jacket under the pouches follows mostly SPINE03 (67–88% at
/// the centre seam). Rotate the row as one rigid piece with the lumbar
/// arch, easing the straps back onto the fixed chest at the shoulders.
/// Only pitch needs to give. Its two terms are sin(a) and 1 - cos(a).
fn carrier_turns(
    positions: &[[f32; 3]],
    normals: &[[f32; 3]],
) -> Vec<bevy::mesh::morph::MorphAttributes> {
    use bevy::mesh::morph::MorphAttributes;
    let mut targets = Vec::with_capacity(2 * positions.len());
    for cosine in [false, true] {
        targets.extend(positions.iter().zip(normals).map(|(&p, &n)| {
            let p = Vec3::from(p);
            let weight = ((0.49 - p.y) / 0.18).clamp(0., 1.) * (-p.z / 0.15).clamp(0., 1.);
            let delta = |v| {
                let sine = Vec3::X.cross(v);
                if cosine {
                    Vec3::X.cross(sine) * weight
                } else {
                    sine * weight
                }
            };
            MorphAttributes::new(delta(p), delta(Vec3::from(n)), Vec3::ZERO)
        }));
    }
    targets
}

fn carrier_weights(chest: Quat, pelvis: Quat) -> [f32; 2] {
    let spine = crate::skeleton::waist(pelvis, crate::skeleton::SPINE03);
    let forward = chest.inverse() * (spine * (chest * Vec3::Y));
    let (sin, cos) = forward.z.atan2(forward.y).min(0.).sin_cos();
    [sin, 1. - cos]
}

/// Nine linear morphs that turn the belt ring about the hip centre (the
/// chest frame's origin) by any angle, exactly. Rodrigues' formula for a
/// turn by `a` about the unit axis `k`: p + sin(a) k x p + (1 - cos(a))
/// (k (k . p) - p). The first term is linear in k (the three morphs e x p);
/// the second is quadratic (e_i p_i - p for each axis, e_i p_j + e_j p_i for
/// each pair). [`belt_weights`] gives their weights.
fn belt_turns(
    positions: &[[f32; 3]],
    normals: &[[f32; 3]],
) -> Vec<bevy::mesh::morph::MorphAttributes> {
    use bevy::mesh::morph::MorphAttributes;
    let shape = |i: usize, v: Vec3| match i {
        0..3 => Vec3::AXES[i].cross(v),
        3..6 => Vec3::AXES[i - 3] * v[i - 3] - v,
        6 => vec3(v.y, v.x, 0.),
        7 => vec3(v.z, 0., v.x),
        _ => vec3(0., v.z, v.y),
    };
    let mut targets = Vec::with_capacity(9 * positions.len());
    for i in 0..9 {
        targets.extend(positions.iter().zip(normals).map(|(&p, &n)| {
            let (p, n) = (Vec3::from(p), Vec3::from(n));
            if p.y < BELT_TOP {
                MorphAttributes::new(shape(i, p), shape(i, n), Vec3::ZERO)
            } else {
                MorphAttributes::new(Vec3::ZERO, Vec3::ZERO, Vec3::ZERO)
            }
        }));
    }
    targets
}

/// The [`belt_turns`] weights for a chest and pelvis pose: the turn of the
/// skeleton's SPINE05 (the seat and belt line) in the chest frame.
fn belt_weights(chest: Quat, pelvis: Quat) -> [f32; 9] {
    let seat = crate::skeleton::waist(pelvis, crate::skeleton::SPINE05);
    let (k, angle) = (chest.inverse() * seat * chest).to_axis_angle();
    let (s, c) = (angle.sin(), 1. - angle.cos());
    [
        s * k.x,
        s * k.y,
        s * k.z,
        c * k.x * k.x,
        c * k.y * k.y,
        c * k.z * k.z,
        c * k.x * k.y,
        c * k.x * k.z,
        c * k.y * k.z,
    ]
}

/// The original clavicle follow precedes the stock fit and brace.
/// Re-evaluate the elevation on the loaded arm in the jacket frame,
/// keeping the reach around the ribs and both grips on the receiver.
fn follow_raise(f: &mut Figure) {
    let reach = injury::reload_phases(f.reload).0;
    let raise = (f.raise.y / injury::AIM_RAISE.y).clamp(0., 1.) * (1. - reach);
    follow_elevation(f, [raise + reach, raise], false);
}

/// Measure the final arm in the jacket frame. A throwing arm can rise as
/// one unit. For a held prop, keep the wrist fixed and re-solve the elbow.
fn follow_elevation(f: &mut Figure, weights: [f32; 2], free: bool) {
    use crate::skeleton::{BONES, CLAVICLE_L, CLAVICLE_R, PELVIS, elbow, wrist};
    if weights == [0.; 2] || f.prone >= 1. {
        return;
    }
    let chest = Joint::Chest.pose(f);
    let turn = chest.rotation.inverse() * f.arms.rotation;
    let hands = f.hand_rotations();
    for (i, (side, bone)) in [(-1., CLAVICLE_L), (1., CLAVICLE_R)]
        .into_iter()
        .enumerate()
    {
        let weight = weights[i] * (1. - f.prone);
        if weight == 0. {
            continue;
        }
        let start = f.shoulders[i];
        let upper = turn * (f.elbows[i] - start);
        let elevation = upper.angle_between(Vec3::NEG_Y);
        // Rocketbox: around six degrees above rest at a 62 degree
        // carry, and 0.16-0.26 degrees per degree through a high raise.
        let goal = -13.5_f32.to_radians() + 0.195 * (elevation - 30_f32.to_radians());
        let shoulder =
            chest.rotation.inverse() * (f.arms.transform_point(start) - chest.translation);
        let reach = shoulder - (BONES[bone].head - PELVIS);
        let flat = reach.with_y(0.);
        let target = (flat.normalize_or(Vec3::X * side) * goal.cos() + Vec3::Y * goal.sin())
            * reach.length();
        let delta = (target - reach) * weight;
        if free {
            let shift = turn.inverse() * delta;
            f.shoulders[i] += shift;
            f.elbows[i] += shift;
            f.hands[i] += shift;
            continue;
        }
        // Leave 2 mm of the 24 mm allowance for the moving brace.
        let delta = delta.clamp_length_max(0.022 * weight);
        let end = wrist(side, f.hands[i], hands[i]);
        let mut next = start + turn.inverse() * delta;
        if f.hold.is_some() {
            let span = start.distance(end);
            let dir = (next - end).normalize_or_zero();
            next = end + dir * next.distance(end).clamp(span.min(0.20), span.max(0.57));
        } else if i == 1 {
            // Do not shrug away from the butt at steep downward aim.
            let heel = contact::stock(f);
            let span = start.distance(heel).max(0.238);
            // Keep the 200 mm minimum reach from seat_stock. The
            // dressed elbow projects another 18 mm at a deep bend.
            // Remove only the component that would fold it further.
            let toward = end - start;
            let axis = toward.normalize_or_zero();
            let room = (toward.length() - 0.20).max(0.);
            // The stock and wrist act in different directions.
            // Recheck the pocket after taking up the wrist slack.
            for _ in 0..3 {
                next = heel + (next - heel).clamp_length_max(span);
                next -= axis * ((next - start).dot(axis) - room).max(0.);
            }
        }
        f.shoulders[i] = next;
        f.elbows[i] = elbow(f.shoulders[i], end, f.elbows[i]);
    }
}

/// The prone trunk cannot be fully counter-rotated by the neck. The
/// muzzle already has its pitch. Let the eyes take the rest of the look
/// before seating the stock, including the last few degrees of nod.
fn settle_neck(f: &mut Figure) {
    let relative = f.chest.rotation.inverse() * f.head().rotation;
    let pitch = relative.to_euler(EulerRot::YXZ).1;
    // Leave room for breathing and for the jacket's counter-turn.
    let limit = 44_f32.to_radians();
    if pitch.abs() > limit {
        // Measure the neutral pitch separately. A very high prone
        // request can already be at Figure::head_pitch's upper stop.
        let goal = f.head_pitch() + pitch.clamp(-limit, limit) - pitch;
        f.look = 0.;
        f.look = (goal - f.head_pitch()) / 0.9;
    }
}

/// Keep 78–130 mm of eye relief. The sight raise already fades to
/// zero at full prone, where the head rests against the stock.
fn seat_stock(f: &mut Figure) {
    let weld = (f.raise.y / injury::AIM_RAISE.y + f.prone).clamp(0., 1.)
        * (1. - injury::reload_phases(f.reload).0);
    if weld <= 0. {
        return;
    }
    let eye = f.head().transform_point(vec3(0.032, 0.65, -0.125));
    let aperture = f
        .arms
        .transform_point(injury::RIFLE + f.raise + vec3(0., 0.01, -0.274));
    let gap = f.arms.rotation.inverse() * (eye - aperture);
    // Give the cheek more comb behind the receiver when level.
    // Tuck the butt back in as the stock tilts into the shoulder.
    let slope = (f.arms.rotation * Vec3::NEG_Z).y;
    let planted = ((f.prone - 0.6) / 0.4).max(0.).powi(2);
    let level = 1. - (slope * 2.).clamp(-1., 1.).powi(2);
    let relief = 0.098 + 0.032 * planted * level;
    let offset = gap - Vec3::Z * 0.078.lerp(relief, f.prone);
    // Keep the planted elbows. For a steep shot bring the aperture
    // the remaining way to the eye without displacing the whole
    // shoulder girdle with it.
    let lift = offset
        .with_y(offset.y * (1. - f.prone))
        .clamp_length_max(0.045);
    let slide = (offset - lift) * weld;
    f.arms.translation += f.arms.rotation * offset * weld;
    if slide != Vec3::ZERO {
        let turns = f.hand_rotations();
        for (i, side) in [-1., 1.].into_iter().enumerate() {
            let wrist = crate::skeleton::wrist(side, f.hands[i], turns[i]);
            // With a 320/260 mm arm, 200..470 mm gives 141..72° of
            // flexion. Let the clavicle follow only as far as necessary,
            // with a little margin for the actor's nonuniform scale.
            let reach = f.shoulders[i] - slide - wrist;
            let follow = (reach.clamp_length(0.20, 0.47) - reach).clamp_length_max(slide.length());
            f.shoulders[i] += follow - slide;
            f.elbows[i] += follow - slide;
        }
    }
}

/// During a planted turn the trunk shifts over the other foot. Let
/// the loaded shoulder girdle give slightly, carrying the rifle and
/// both grips together. Take out the slack before the cheek weld.
#[derive(Default)]
struct Carry {
    previous: Option<[Vec3; 6]>,
}

impl Carry {
    fn follow(&mut self, f: &mut Figure, yaw: Quat, speed: f32, ads: f32, dt: f32) {
        let travel = (0.065 * (1. - speed / 0.5).clamp(0., 1.)).min(0.10 * (1. - ads));
        if travel <= 0. || f.prone > 0. || f.climbing {
            self.previous = None;
            return;
        }
        let d = f.drivers();
        let mut points = [
            d.held[0],
            d.held[1],
            crate::skeleton::wrist(-1., d.held[0], d.hands[0]),
            crate::skeleton::wrist(1., d.held[1], d.hands[1]),
            d.elbows[0],
            d.elbows[1],
        ]
        .map(|p| yaw * p);
        if let Some(previous) = self.previous {
            // Project a single translation into the reach of all six
            // points. Exclude root travel and never drag a planted foot.
            let mut shift = Vec3::ZERO;
            for _ in 0..2 {
                for (p, last) in points.into_iter().zip(previous) {
                    let step = p - last;
                    shift = (step + shift).clamp_length_max(0.85 * dt) - step;
                }
            }
            shift = shift.clamp_length_max(travel);
            f.arms.translation += yaw.inverse() * shift;
            points = points.map(|p| p + shift);
            // A lateral weight transfer can start before yaw stops.
            // Keep the clavicles on the jacket and let the arms reach
            // through the excess travel, keeping the rifle rigid.
            let extra = shift - shift.clamp_length_max(0.024);
            if extra.length_squared() > 1e-12 {
                let give = f.arms.rotation.inverse() * (yaw.inverse() * extra);
                for (i, side) in [-1., 1.].into_iter().enumerate() {
                    f.shoulders[i] -= give;
                    let wrist = crate::skeleton::wrist(side, f.hands[i], f.hand_rotations()[i]);
                    f.elbows[i] = crate::skeleton::elbow(f.shoulders[i], wrist, f.elbows[i]);
                }
                align_wrist(f, 1);
                let solved = f.drivers();
                points[4] = yaw * solved.elbows[0];
                points[5] = yaw * solved.elbows[1];
            }
        }
        self.previous = Some(points);
    }
}

/// Critically damped response to the aim rate. The steady yaw gain and
/// shoulder pivot live in Figure::lead_held. Keep the two axes together so
/// a diagonal sweep and a reversal have the same decay at any frame rate.
#[derive(Clone, Copy, Default)]
struct AimSpring {
    rate: Vec2,
    velocity: Vec2,
    pitch: f32,
}

impl AimSpring {
    fn advance(&mut self, yaw_delta: f32, pitch: f32, dt: f32) {
        if dt <= 0. {
            return;
        }
        let delta = vec2(yaw_delta, pitch - self.pitch);
        self.pitch = pitch;
        let goal = (delta / dt).clamp_length_max(8.);
        // 80% of a step in two 30 Hz frames, under 1% in five.
        let omega = 45.;
        let fall = (-omega * dt).exp();
        let displacement = self.rate - goal;
        let slope = self.velocity + omega * displacement;
        self.rate = goal + (displacement + slope * dt) * fall;
        self.velocity = (self.velocity - omega * slope * dt) * fall;
    }

    fn pose(&self, f: &mut Figure, held: f32) {
        self.pose_with_idle(f, held, None);
    }

    #[cfg(test)]
    fn pose_with(&self, f: &mut Figure, held: f32, habit: Option<(f32, f32)>) {
        self.pose_with_idle(
            f,
            held,
            habit.map(|(phase, pace)| (injury::IdleProfile::of(phase), pace)),
        );
    }

    fn pose_with_idle(&self, f: &mut Figure, held: f32, habit: Option<(injury::IdleProfile, f32)>) {
        let pitch = f.look;
        settle_neck(f);
        self.grip(f, held);
        // Measure the profile draw from the middle of the standard
        // low-ready range. Walking and aiming share the original brace.
        let relaxed = habit.map_or(0., |(idle, pace)| {
            let middle = fc_sim::character_profile::standard()
                .idle
                .muzzle_rad
                .sample(0.5)
                - injury::LOW_READY;
            (idle.muzzle_rad - middle).clamp(-0.12, 0.12) * (1. - pace).clamp(0., 1.)
        });
        contact::carry(f, pitch, relaxed);
        if f.hold.is_none() && !f.climbing {
            follow_raise(f);
            // Lead a pitch sweep after seating the rifle. The damped
            // gaze carries through reversal without using the eye
            // offset to pull the shoulders off the jacket.
            f.look += 0.035 * self.rate.y.clamp(-1., 1.) * (1. - f.prone);
            settle_neck(f);
            align_wrist(f, 1);
            // The moving pouch can draw the support wrist too far
            // toward the thumb as the replacement clears the lip.
            if f.reload < 1. {
                align_wrist(f, 0);
            }
        }
        // Keep the planted support elbow's bend plane. At steep angles
        // the glove must roll around the handguard to avoid overtwist.
        if f.prone > 0. && f.hold.is_none() && !f.climbing && f.reload >= 1. {
            handling::limit_roll(f, 0);
        }
    }

    fn grip(&self, f: &mut Figure, held: f32) {
        // A loaded clavicle follows the rifle. Retain a little of the
        // opposing shoulder swing before adding the reach into a turn.
        if f.hold.is_none() && !f.climbing && f.prone == 0. {
            let ready = (1. - f.raise.y / injury::AIM_RAISE.y).clamp(0., 1.);
            f.shoulders[0].z = f.shoulders[0].z.lerp(shoulder(-1.).z, 0.85 * ready);
        }
        // The yaw pivot is the firing shoulder. Only the support
        // clavicle reaches during lead_held. Its conditional arm solve
        // adds the firing flare a second time above the yaw dead band.
        // Keep the original pole in rifle space for the final grip IK.
        let firing_pole = f.elbows[1];
        f.lead_held(self.rate.x, held);
        if f.hold.is_some() || f.climbing {
            return;
        }
        f.elbows[1] = firing_pole;
        let pivot = f.arms.transform_point(f.shoulders[1]);
        let lag = Quat::from_rotation_x((-0.09 * self.rate.y).clamp(-0.09, 0.09) * (1. - f.prone));
        f.arms.translation = pivot + lag * (f.arms.translation - pivot);
        f.arms.rotation = lag * f.arms.rotation;
        // At low ready carry the stock closer to the centreline. Let the
        // support shoulder reach around the ribs. Moving the pole alone
        // cannot bend a fixed-length arm or shorten the cross-body reach.
        let raise = (f.raise.y / injury::AIM_RAISE.y).clamp(0., 1.);
        let grip = 1. - injury::reload_phases(f.reload).0;
        let brace = grip * (1. - f.prone);
        let low = brace * (1. - raise);
        f.shoulders[0] += vec3(0.025 * brace + 0.010 * low, 0., -0.018 * low);
        let shift = Vec3::NEG_X * (0.054 * low);
        f.raise += shift;
        for hand in &mut f.hands {
            *hand += shift;
        }
        // Roll the glove with the forearm while the finger pads keep
        // their contacts on the underside and far side of the guard.
        use crate::skeleton::hand_turn;
        let ready = hand_turn(-1., vec3(0.38, 0.35, 0.86), vec3(0.72, 0.47, -0.51));
        let aim = hand_turn(-1., vec3(0.42, 0.29, 0.86), vec3(0.56, 0.69, -0.46));
        let prone = contact::prone_grip();
        let turn = ready.slerp(aim, raise).slerp(prone, f.prone);
        let pad = vec3(0.001, -0.001, 0.004);
        if f.reload < 1. {
            actions::reload(f, turn, pad);
            seat_stock(f);
            if grip > 0. {
                Self::brace_support(f, grip);
            }
            return;
        }
        f.rolls[0] = turn * crate::skeleton::grip_rotation(-1.).inverse();
        // Offset to the pad under the index, inside the 5 mm grip tolerance.
        let socket = ArmJoint::Rifle.pose(f).transform_point(
            injury::RIFLE + injury::CARRY_SUPPORT.lerp(injury::PRONE_SUPPORT, f.prone),
        );
        f.hands[0] = socket + pad;

        // Seat the firing glove slightly farther forward on the grip,
        // keeping the middle phalanx outside the front strap as it curls.
        f.hands[1] += Vec3::NEG_Z * 0.008;
        seat_stock(f);
        let rear = crate::skeleton::wrist(1., f.hands[1], f.hand_rotations()[1]);
        f.elbows[1] = crate::skeleton::elbow(f.shoulders[1], rear, f.elbows[1]);
        Self::brace_support(f, 1.);
    }

    fn brace_support(f: &mut Figure, grip: f32) {
        let wrist = crate::skeleton::wrist(-1., f.hands[0], f.hand_rotations()[0]);

        // Near extension the bend plane loses its normal. Supply chest
        // down as the elbow direction (Holden's two-joint pole rule).
        let down = f.arms.rotation.inverse() * (f.chest.rotation * Vec3::NEG_Y);
        let chest = Joint::Chest.pose(f);
        let lateral = f.arms.rotation.inverse() * (chest.rotation * Vec3::X);
        // Start below and outside the shoulder. The two-bone projection
        // absorbs part of a sideways correction, so compensate for that
        // loss to keep the elbow just outside the shoulder through a step.
        let shoulder = f.shoulders[0];
        let hint = shoulder + down * crate::skeleton::UPPER_ARM - lateral * 0.26;
        let elbow = support_elbow(shoulder, wrist, f.elbows[0].lerp(hint, grip), down);
        let error = lateral.dot(elbow - shoulder) + 0.012;
        let braced = crate::skeleton::elbow(shoulder, wrist, elbow - lateral * error * 1.90 * grip);
        // Keep the planted elbow (and the crawl phase). Roll the bend
        // plane slightly to compensate for the new wrist position.
        let axis = (wrist - shoulder).normalize_or(Vec3::NEG_Z);
        let prop = crate::skeleton::elbow(shoulder, wrist, f.elbows[0]);
        let planted = shoulder + Quat::from_axis_angle(axis, 0.12 * grip) * (prop - shoulder);
        f.elbows[0] = crate::skeleton::elbow(shoulder, wrist, braced.lerp(planted, f.prone));
    }
}

pub(super) fn wrist_thumb(i: usize) -> Vec3 {
    use crate::skeleton::{BONES, FINGER1_1_L, FINGER1_1_R, FINGER5_1_L, FINGER5_1_R, forearm};
    let (thumb, pinky) = [(FINGER1_1_L, FINGER5_1_L), (FINGER1_1_R, FINGER5_1_R)][i];
    (BONES[thumb].head - BONES[pinky].head)
        .reject_from_normalized(forearm([-1., 1.][i]))
        .normalize()
}

/// Turn the elbow on its reach circle, leaving both the grip
/// and shoulder fixed. Deviation is the forearm's component toward
/// the thumb. On that circle it is c + a cos(t) + b sin(t).
fn align_wrist(f: &mut Figure, i: usize) {
    use crate::skeleton::{elbow, wrist};
    let hand = f.hand_rotations()[i];
    let thumb = hand * wrist_thumb(i);
    let end = wrist([-1., 1.][i], f.hands[i], hand);
    let start = f.shoulders[i];
    let joint = elbow(start, end, f.elbows[i]);
    let fore = (end - joint).normalize_or_zero();
    let limit = 24.5_f32.to_radians().sin();
    let deviation = fore.dot(thumb);
    if deviation.abs() <= limit {
        return;
    }
    let axis = (end - start).normalize_or(Vec3::NEG_Z);
    let c = axis.dot(fore) * axis.dot(thumb);
    let a = deviation - c;
    let b = axis.cross(fore).dot(thumb);
    let target = (limit.copysign(deviation) - c) / a.hypot(b).max(1e-5);
    let turn = b.atan2(a) - target.clamp(-1., 1.).acos().copysign(b);
    f.elbows[i] = start + Quat::from_axis_angle(axis, turn) * (joint - start);
}

fn support_elbow(shoulder: Vec3, wrist: Vec3, elbow: Vec3, down: Vec3) -> Vec3 {
    use crate::skeleton::{FOREARM, UPPER_ARM, elbow as solve};
    let remaining = UPPER_ARM + FOREARM - wrist.distance(shoulder);
    let fade = (1. - remaining / 0.05).clamp(0., 1.);
    let hint = elbow.lerp(shoulder + down * UPPER_ARM, fade * fade * (3. - 2. * fade));
    solve(shoulder, wrist, hint)
}

/// Turns a posed joint by a hit's snap about the base of the skull, where
/// the head meets the neck, so the head does not slide off its neck. Only
/// the head joint gets a snap; the origin of every joint's scene is down at
/// the chest.
fn snap(posed: &mut Transform, turn: Quat) {
    let pivot = posed.transform_point(injury::HEAD_PIVOT);
    posed.rotation *= turn;
    posed.translation = pivot - posed.rotation * injury::HEAD_PIVOT;
}

#[derive(Clone, Copy, Default)]
struct Props {
    draw: f32,
    spent: Option<Transform>,
    pouched: bool,
}

fn update_arm_joints<F: bevy::ecs::query::QueryFilter>(
    children: &Children,
    arm_joints: &mut Query<(&mut ArmJoint, &mut Transform, Option<&mut Visibility>), F>,
    figure: &Figure,
    fall: Option<&Collapse>,
    props: Props,
) {
    for child in children.iter() {
        if let Ok((mut part, mut transform, visible)) = arm_joints.get_mut(child) {
            if let ArmJoint::Transfer(phase) = *part {
                if phase != props.draw {
                    *part = ArmJoint::Transfer(props.draw);
                }
                continue;
            }
            let part = &*part;
            if matches!(part, ArmJoint::Binoculars) {
                if let Some(mut visible) = visible {
                    visible.set_if_neq(if figure.hold.is_some() && fall.is_none() {
                        Visibility::Inherited
                    } else {
                        Visibility::Hidden
                    });
                }
                *transform = if let Some(c) = fall.filter(|c| c.has_optics()) {
                    Transform::from_translation(injury::RIFLE + figure.raise)
                        .with_rotation(c.weapon_rotation(figure))
                } else {
                    part.pose(figure)
                };
                continue;
            }
            if matches!(part, ArmJoint::SpentMagazine)
                && let Some(mut visible) = visible
            {
                let show = props.spent.is_some();
                visible.set_if_neq(if show {
                    Visibility::Inherited
                } else {
                    Visibility::Hidden
                });
                if !show {
                    continue;
                }
            }
            if let Some(c) = fall
                && let Some(at) = match *part {
                    ArmJoint::Rifle => c.stowed(),
                    ArmJoint::Magazine => c.magazine(),
                    _ => None,
                }
            {
                *transform = at;
                continue;
            }
            *transform = match *part {
                ArmJoint::SpentMagazine => props.spent.unwrap_or_default(),
                ArmJoint::Magazine if props.pouched => {
                    let mut parked = *figure;
                    parked.reload = actions::TAKE;
                    actions::pouch(&parked)
                }
                _ => part.pose(figure),
            };
            if let Some(fall) = fall
                && (matches!(part, ArmJoint::Rifle)
                    || (matches!(part, ArmJoint::Magazine) && !props.pouched))
            {
                let pivot = muzzle_flash::THIRD_PERSON_RIFLE + figure.raise;
                let spin = fall.weapon_rotation(figure);
                transform.translation = pivot + spin * (transform.translation - pivot);
                transform.rotation = spin * transform.rotation;
            }
        }
    }
}

impl ArmJoint {
    /// Where this part of the arms is drawn, in the `Joint::Arms` frame.
    fn pose(&self, figure: &Figure) -> Transform {
        let side_index = |side: f32| usize::from(side > 0.);

        // Turn the rifle and magazine about the pistol grip with the reload.
        let cant = |t: Transform| {
            let pivot = muzzle_flash::THIRD_PERSON_RIFLE + injury::GRIP + figure.raise;
            let turn = injury::reload_cant(figure.reload);
            Transform {
                translation: pivot + turn * (t.translation - pivot),
                rotation: turn * t.rotation,
                ..t
            }
        };
        match *self {
            Self::Upper(side) => segment(
                figure.shoulders[side_index(side)],
                figure.elbows[side_index(side)],
            ),
            Self::Magazine if figure.pistol => {
                let (mag, tilt, _) = super::pistol::support(figure.reload);
                Transform::from_translation(muzzle_flash::THIRD_PERSON_RIFLE + figure.raise + mag)
                    .with_rotation(Quat::from_rotation_x(tilt))
            }
            Self::Rifle if figure.pistol => Transform::from_translation(figure.raise),
            Self::Magazine => actions::magazine(figure),
            Self::Transfer(_) => Transform::IDENTITY,
            Self::SpentMagazine => actions::pulled(figure, actions::DROP),
            Self::Rifle => cant(Transform::from_translation(figure.raise)),
            Self::Binoculars => figure.hold.map_or(Transform::IDENTITY, |h| h.pair),
            Self::SupportHand | Self::GripHand => {
                let i = usize::from(matches!(self, Self::GripHand));
                let side = [-1., 1.][i];
                // Skin adds the bind grip back. Include the IK wrist roll
                // here so the glove and the hit-volume elbow agree.
                Transform::from_translation(figure.hands[i]).with_rotation(
                    figure.hand_rotations()[i] * crate::skeleton::grip_rotation(side).inverse(),
                )
            }
        }
    }
}

impl Joint {
    fn pose(&self, figure: &Figure) -> Transform {
        match *self {
            Self::Head => figure.head(),
            Self::Pelvis => Transform::from_rotation(figure.seat()),
            // Keep the jacket's counter-turn through the handoff to the
            // ragdoll. Steady the grip in this moving frame.
            Self::Chest => figure.jacket(),
            Self::Boot(side) => {
                let ankle = figure.shins[usize::from(side > 0.)].end();
                Transform::from_translation(ankle).with_rotation(figure.boot(side))
            }
            Self::Arms => figure.arms,
            Self::Thigh(side) => figure.thighs[usize::from(side > 0.)].at,
            Self::Shin(side) => figure.shins[usize::from(side > 0.)].at,
        }
    }
}

#[derive(Component)]
pub struct Dummy {
    index: usize,
    hits: u8,
    elapsed: f32,
    pub(super) collapse: Option<Collapse>,
    motion: collapse::History,
}
impl Dummy {
    pub fn new(index: usize) -> Self {
        Self {
            index,
            hits: 0,
            elapsed: 1.,
            collapse: None,
            motion: default(),
        }
    }
    pub fn index(&self) -> usize {
        self.index
    }
}

type DummyJoints<'w, 's> = Query<
    'w,
    's,
    (
        &'static Joint,
        &'static mut Transform,
        Option<&'static Children>,
    ),
    (Without<Dummy>, Without<ArmJoint>),
>;
type DummyArmJoints<'w, 's> = Query<
    'w,
    's,
    (
        &'static mut ArmJoint,
        &'static mut Transform,
        Option<&'static mut Visibility>,
    ),
    (Without<Dummy>, Without<Joint>),
>;

#[allow(clippy::too_many_arguments)]
pub fn react(
    mut commands: Commands,
    mut wounds: Option<ResMut<wounds::WoundQueue>>,
    map: Res<Range>,
    time: Res<Time>,
    mut figures: Query<(&mut Dummy, &mut Transform, &Children)>,
    mut joints: DummyJoints,
    mut arm_joints: DummyArmJoints,
    mut belts: Query<(&Belt, &mut MeshMorphWeights)>,
    wound_marks: Query<(Entity, &wounds::WoundMark)>,
) {
    let dt = time.delta_secs();
    let hits = wounds
        .as_mut()
        .map(|q| std::mem::take(&mut q.fatal_dummies))
        .unwrap_or_default();
    for (mut dummy, mut root, children) in &mut figures {
        let health = map.2[dummy.index];
        if dummy.hits != health.hits {
            let fell = health.hp == 0 && dummy.hits < health.hits;
            dummy.hits = health.hits;
            dummy.elapsed = 0.;
            if fell && dummy.collapse.is_none() {
                let base = injury::station(map.5.stations[dummy.index]);
                let fatal = collapse::dummy_hit(&map, dummy.index, &hits);
                let yaw = base.rotation.to_euler(EulerRot::YXZ).0;
                dummy.collapse = Some(
                    Collapse::from_hit(fatal, health.last, base.translation, Vec3::ZERO, yaw, 0)
                        .with_live(&mut dummy.motion),
                );
            } else if health.hits == 0 {
                // T reset or respawn restores the standing dummy and clears wound marks.
                dummy.collapse = None;
                wounds::despawn_owner_marks(
                    &mut commands,
                    wounds::WoundOwner::Dummy(dummy.index),
                    &wound_marks,
                );
            }
        }
        if health.hp != 0 && dummy.collapse.is_some() {
            dummy.collapse = None;
        }
        dummy.elapsed += dt;
        let base = injury::station(map.5.stations[dummy.index]);
        let (root_target, rig) = if let Some(collapse) = dummy.collapse.as_mut() {
            (
                collapse.advance(&map, base, dt),
                collapse::collapsed_rig(health, collapse),
            )
        } else {
            let flinch = if health.hits > 0 {
                0.11 * (dummy.elapsed * 19.).sin() * (-dummy.elapsed * 8.).exp()
            } else {
                0.
            };
            let mut r = base;
            r.rotate_local_x(flinch);
            (r, Rig::dummy(health))
        };
        *root = root_target;
        let blend = dummy.collapse.as_ref().map_or_else(
            || {
                if health.hits == 0 {
                    1.
                } else {
                    1. - (-dt * 17.).exp()
                }
            },
            |_| 1.,
        );
        let mut figure = dummy
            .collapse
            .as_mut()
            .map_or_else(|| Figure::new(&rig, 0., Vec3::ZERO, 0.), |c| c.figure(&rig));
        if dummy.collapse.is_none() {
            AimSpring::default().pose(&mut figure, 0.);
            dummy.motion.sample(&figure, 0., dt);
        }
        let dressed = dummy
            .collapse
            .as_ref()
            .map(|c| collapse::dressed(c, &figure));
        for child in children.iter() {
            if let Ok((joint, mut pose, children)) = joints.get_mut(child) {
                if matches!(joint, Joint::Arms)
                    && let Some(children) = children
                {
                    update_arm_joints(
                        children,
                        &mut arm_joints,
                        &figure,
                        dummy.collapse.as_ref(),
                        default(),
                    );
                }
                let goal = dressed
                    .as_ref()
                    .map_or_else(|| joint.pose(&figure), |pose| pose(joint));
                pose.translation = pose.translation.lerp(goal.translation, blend);
                pose.rotation = pose.rotation.slerp(goal.rotation, blend);
            }
        }
    }
    fit_belts(
        figures.iter().map(|(_, _, children)| children),
        &joints,
        &mut belts,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::injury::{Health, Region, reload_pose, reload_progress};

    #[test]
    fn head_follows_a_world_fixation_after_the_eyes_and_yields_to_sights() {
        let neutral = Figure::new(&Rig::new(1.75, 0., 0.), 0., Vec3::ZERO, 0.);
        let root = Transform::from_xyz(8., 1., -3.).with_rotation(Quat::from_rotation_y(1.1));
        let head = root * neutral.head();
        let eyes = head.transform_point(vec3(0., 0.65, -0.125));
        let target = |yaw, depth| {
            eyes + head.rotation
                * Quat::from_rotation_y(yaw)
                * Quat::from_rotation_x(0.1)
                * Vec3::NEG_Z
                * depth
        };
        for hz in [30, 60, 120] {
            let mut follow = HeadFollow::default();
            let dt = 1. / hz as f32;
            for (yaw, distance) in [(0.32, 1.1), (-0.28, 15.), (0.523, 1.3)] {
                let before = follow.turn;
                let expected = (yaw * 0.55_f32).clamp(-0.27, 0.27);
                for i in 0..hz {
                    let mut f = neutral;
                    follow.fixate(target(yaw, distance), i == 0);
                    follow.pose(&mut f, &root, dt, true);
                    settle_neck(&mut f);
                    let t = (i + 1) as f32 * dt;
                    if t < 0.12 {
                        assert_eq!(follow.turn, before);
                    }
                    if t >= 0.2 {
                        assert!((f.glance - expected).abs() < (before.x - expected).abs());
                    }
                    if t >= 0.8 {
                        assert!((f.glance - expected).abs() < 0.001);
                        assert!((yaw - f.glance).abs() < 0.26);
                        assert!((f.head_pitch() - neutral.head_pitch() - 0.04).abs() < 0.001);
                    }
                }
            }
            let mut aimed = neutral;
            follow.fixate(target(0.3, 5.), false);
            follow.pose(&mut aimed, &root, dt, false);
            assert_eq!(aimed.head(), neutral.head());
        }
    }

    #[test]
    fn a_small_yaw_kick_does_not_flip_the_pistol_or_launcher_elbows() {
        use crate::skeleton::{LOWERARM01_L, LOWERARM01_R, solve};
        for slot in [WeaponSlot::Pistol, WeaponSlot::Rocket] {
            let pose = net::Pose::of(1, &Player { slot, ..default() });
            let posed = |spin| {
                let mut f = fc_server::rewind::body_with_gait(
                    &pose,
                    1.,
                    fc_sim::character_profile::standard().gait,
                )
                .figure;
                aim_separate(&mut f, &pose, spin, 0.);
                solve(&f.drivers())
            };
            let rest = posed(0.);
            for spin in [-0.01, 0.01] {
                let kick = posed(spin);
                for i in [LOWERARM01_L, LOWERARM01_R] {
                    assert!(kick[i].translation.distance(rest[i].translation) < 0.005);
                }
            }
        }
    }

    #[test]
    fn the_belt_rolls_with_the_seat_not_the_rib_cage_while_walking() {
        use crate::skeleton::{SPINE05, solve};
        let rig = Rig::new(1.75, 0., 0.);
        let roll = |v: Vec3| v.normalize().y.asin().to_degrees();
        // A belt point on the left hip, in the chest frame.
        let hip = vec3(-0.17, 0.09, 0.02);
        let (mut belt, mut vest) = (0f32, 0f32);
        for k in 0..32 {
            let stride = k as f32 / 32. * TAU;
            let f = Figure::with_aim(&rig, stride, Vec3::NEG_Z * 1.4, 0., 0.);
            let (chest, pelvis) = (Joint::Chest.pose(&f), Joint::Pelvis.pose(&f).rotation);
            let w = belt_weights(chest.rotation, pelvis);
            // What the morphs draw, against the turn they stand for.
            let draw = |at: Vec3| {
                let shapes = belt_turns(&[at.to_array()], &[Vec3::Y.to_array()]);
                shapes
                    .iter()
                    .zip(w)
                    .fold(at, |p, (shape, w)| p + shape.position * w)
            };
            let drawn = draw(hip);
            // The skin reads the drawn kit joints, not the figure's chest.
            let mut d = f.drivers();
            (d.chest, d.pelvis) = (chest, pelvis);
            let seat = solve(&d)[SPINE05].rotation;
            let exact = chest.rotation.inverse() * seat * hip;
            assert!(drawn.distance(exact) < 1e-4, "{stride}: {drawn} {exact}");
            // The belt line lies along the seat bone's left-right axis.
            let line = chest.rotation * (draw(hip.with_x(-hip.x)) - drawn);
            assert!((roll(line) - roll(seat * Vec3::X)).abs() < 0.5);
            belt = belt.max(roll(line).abs());
            vest = vest.max(roll(chest.rotation * Vec3::X).abs());
        }
        println!("belt roll {belt:.1} deg, vest roll {vest:.1} deg");
        // The seat rolls 3-4 degrees each way in a walk; the rib cage less.
        assert!(belt > 3. && belt > vest + 0.5, "belt {belt} vest {vest}");
    }

    /// The two ends of a limb drawn with [`segment`].
    fn drawn_ends(t: Transform) -> (Vec3, Vec3) {
        let axis = t.rotation * Vec3::Y * (t.scale.y * 0.34);
        let start = t.translation - axis * 0.53;
        (start, start + axis)
    }

    #[test]
    fn boots_follow_the_ankle_and_roll_on_the_floor() {
        for height in [1.75, 1.25] {
            for i in 0..24 {
                let figure = Figure::new(
                    &Rig::new(height, 0., 0.),
                    i as f32 * std::f32::consts::TAU / 24.,
                    Vec3::NEG_Z * 3.,
                    0.,
                );
                for side in [-1., 1.] {
                    let foot = Joint::Boot(side).pose(&figure);
                    let ankle = figure.shins[usize::from(side > 0.)].end();
                    assert!(foot.translation.abs_diff_eq(ankle, 1e-5));
                    if figure.boots[usize::from(side > 0.)] == 0. {
                        assert!((foot.rotation * Vec3::Y).abs_diff_eq(Vec3::Y, 1e-4));
                    }
                    // Neither end of the sole goes through the floor.
                    for z in [-0.13, 0.06] {
                        assert!(foot.transform_point(vec3(0., -0.066, z)).y > -0.002);
                    }
                }
            }
        }
    }

    #[test]
    fn support_elbow_tracks_the_chest_through_each_step() {
        use crate::skeleton::{LOWERARM01_L, WRIST_L, solve};
        let rig = Rig::new(1.75, 0., 0.);
        for (pace, phase) in [(1.4, 0.618), (3.5, 0.618), (1.4, 1.236), (3.5, 1.236)] {
            let velocity = Vec3::NEG_Z * pace;
            let rate = pace * injury::gait_rate(velocity, 1.75);
            let mut lag = AimSpring::default();
            let mut surge = injury::Surge::default();
            let mut breath = Breath::new(phase);
            let mut path = Vec::new();
            let mut arm = Vec::new();
            let mut wrist = Vec::new();
            // Two strides at 60 Hz include steps across the phase wrap.
            let dt = 1. / 60.;
            for k in 0..=(2. * TAU / (rate * dt)).ceil() as usize {
                let t = k as f32 * dt;
                let mut f = Figure::with_aim(&rig, t * rate, velocity, 0., 0.);
                breath.advance(dt, injury::IdleProfile::of(phase).breath_hz, pace);
                f.habit(phase, 1. - pace / 2.);
                f.lean_into(surge.follow(velocity, dt));
                lag.advance(0., 0., dt);
                lag.pose(&mut f, 0.);
                breath.apply(&mut f, t, phase);
                let b = solve(&f.drivers());
                let chest = Joint::Chest.pose(&f);
                let elbow = b[LOWERARM01_L].translation;
                path.push((chest.rotation.inverse() * (elbow - chest.translation)).x);
                // The whole rifle moves rearward at running footfall. A
                // snap in the arm itself shows up relative to the shoulder.
                let upper = elbow - f.arms.transform_point(f.shoulders[0]);
                let fore = b[WRIST_L].translation - elbow;
                let flex = upper.angle_between(fore).to_degrees();
                let local = chest.rotation.inverse() * upper;
                // A quiet arm can still be overextended or tucked across
                // the chest. Keep the elbow below the shoulder and the
                // load above the elbow through both footfalls.
                assert!((70. ..=100.).contains(&flex), "{pace} m/s: {flex}°");
                assert!(
                    (-0.04..=0.).contains(&local.x) && upper.y < 0. && fore.y > 0.,
                    "{pace} m/s: upper {local:?}, fore {fore:?}"
                );
                collapse::tests::check_action(&f);
                arm.push(local);
                wrist.push(b[WRIST_L].translation.z - chest.translation.z);
            }
            let span = |xs: &[f32]| {
                xs.iter().copied().fold(f32::NEG_INFINITY, f32::max)
                    - xs.iter().copied().fold(f32::INFINITY, f32::min)
            };
            let step = (PI / (rate * dt)).ceil() as usize + 1;
            let travel = path.windows(step).map(span).fold(0., f32::max);
            let side_jump = path
                .windows(2)
                .map(|p| (p[0] - p[1]).abs())
                .fold(0., f32::max);
            let jump = arm
                .windows(2)
                .map(|p| p[0].distance(p[1]))
                .fold(0., f32::max);
            println!(
                "{pace} m/s phase {phase}: elbow {travel:.4} m per step, {jump:.4} m per frame at shoulder, lateral {side_jump:.4}, wrist {:.4} m fore-aft",
                span(&wrist)
            );
            assert!(
                travel <= 0.020 && side_jump < 0.004 && jump < 0.015,
                "{pace} m/s: {travel}, {jump}"
            );
            assert!(span(&wrist) <= 0.12);
        }
    }

    #[test]
    fn loaded_arms_can_reach_across_a_weight_transfer() {
        let mut f = Figure::new(&Rig::new(1.75, 0., 0.), 0., Vec3::ZERO, 0.);
        AimSpring::default().pose(&mut f, 0.);
        let rest = f.drivers();
        let mut last = rest.held;
        let mut carry = Carry::default();
        for mm in [0., 41., 81., 119., 119., 119.] {
            let mut pose = f;
            let load = Vec3::X * (mm / 1000.);
            pose.arms.translation += load;
            carry.follow(&mut pose, Quat::IDENTITY, 0., 0., 1. / 30.);
            let d = pose.drivers();
            for i in 0..2 {
                assert!(d.held[i].distance(last[i]) < 0.030);
                assert!(d.shoulders[i].distance(rest.shoulders[i] + load) < 0.0241);
            }
            assert!((d.held[1] - d.held[0]).distance(rest.held[1] - rest.held[0]) < 1e-6);
            last = d.held;
        }
        assert!(last[1].distance(rest.held[1] + Vec3::X * 0.119) < 1e-6);
    }

    #[test]
    fn planted_turn_carries_both_grips_together_and_settles() {
        let f = Figure::new(&Rig::new(1.75, 0., 0.), 0., Vec3::ZERO, 0.);
        let rest = f.drivers().held;
        let mut carry = Carry::default();
        let mut last = rest;
        for angle in [0., 0.075, 0.075, 0.075] {
            let yaw = Quat::from_rotation_y(angle);
            let mut pose = f;
            carry.follow(&mut pose, yaw, 0., 0., 1. / 30.);
            let hands = pose.drivers().held.map(|p| yaw * p);
            for (p, previous) in hands.into_iter().zip(last) {
                assert!(p.distance(previous) <= 0.030);
            }
            assert!((hands[1] - hands[0]).distance(yaw * (rest[1] - rest[0])) < 1e-6);
            last = hands;
        }
        assert!(last[0].distance(Quat::from_rotation_y(0.075) * rest[0]) < 1e-6);
    }

    #[test]
    fn firing_wrist_tracks_the_grip_through_carry_and_aim() {
        use crate::skeleton::{LOWERARM01_R, WRIST_R, solve};
        let thumb = wrist_thumb(1);
        let mut worst = 0f32;
        for speed in [0., 0.25, 0.75, 1.4, 3.23] {
            for step in 0..32 {
                for aim in [0., 0.25, 0.5, 0.75, 1.] {
                    let mut f = Figure::with_aim(
                        &Rig::new(1.75, 0., 0.),
                        TAU * step as f32 / 32.,
                        Vec3::NEG_Z * speed,
                        0.,
                        aim,
                    );
                    f.habit(1.854, (1. - aim) * (1. - speed / 2.));
                    AimSpring::default().pose(&mut f, 0.);
                    let b = solve(&f.drivers());
                    let w = b[WRIST_R];
                    let fore = (w.translation - b[LOWERARM01_R].translation).normalize();
                    let deviation = fore.dot(w.rotation * thumb).asin().abs();
                    worst = worst.max(deviation);
                    check_rifle_contacts(&f, false);
                }
            }
        }
        assert!(
            worst.to_degrees() <= 25.01,
            "{} degrees",
            worst.to_degrees()
        );
    }

    #[test]
    fn support_wrist_stays_in_line_while_shouldering_the_rifle() {
        use crate::skeleton::{LOWERARM01_L, WRIST_L, forearm};
        for height in [1.75, 1.25, 0.5] {
            let rig = Rig::new(height, 0., 0.);
            let mut max = 0f32;
            for k in 0..=60 {
                let t = k as f32 / 60.;
                let mut f = Figure::with_aim(&rig, TAU * t, Vec3::ZERO, 0., t);
                AimSpring::default().pose(&mut f, 0.);
                let b = contact::solve_grip(&f.drivers());
                let w = b[WRIST_L];
                let arm = w.translation - b[LOWERARM01_L].translation;
                max = max.max(arm.angle_between(w.rotation * forearm(-1.)).to_degrees());
                let upper = (b[LOWERARM01_L].translation - f.arms.transform_point(f.shoulders[0]))
                    .normalize();
                let twist =
                    collapse::limits::forearm_twist(-1., upper, arm.normalize(), w.rotation)
                        .unwrap_or_default();
                assert!(
                    twist.abs() < 80f32.to_radians(),
                    "height {height}, {twist} rad"
                );
            }
            println!("height {height}: peak support wrist bend {max:.2} deg");
            assert!(max < 30., "{height}: {max}");
        }
    }

    #[test]
    fn firing_elbow_is_continuous_as_the_aim_spring_settles() {
        use crate::skeleton::{LOWERARM01_R, UPPERARM01_R, WRIST_R, solve};
        let sample = |lag: &AimSpring| {
            let mut f = Figure::with_aim(&Rig::new(1.75, 0., 0.), 0., Vec3::ZERO, 0., 1.);
            lag.pose(&mut f, 0.);
            let b = solve(&f.drivers());
            [UPPERARM01_R, LOWERARM01_R, WRIST_R].map(|i| b[i].translation)
        };
        // Isolate yaw. Neither recoil pitch nor a changing stance can
        // account for an elbow excursion with the two endpoints fixed.
        let mut worst = 0f32;
        for sign in [-1., 1.] {
            let mut lag = AimSpring::default();
            let rest = sample(&lag);
            let mut prev = rest;
            // Shot yaw from the 30 Hz judge take, then no further input.
            for i in 0..10 {
                lag.advance(if i == 0 { sign * 0.0004921 } else { 0. }, 0., 1. / 30.);
                let next = sample(&lag);
                for k in [0, 2] {
                    assert!(next[k].distance(prev[k]) < 0.001);
                }
                worst = worst.max(next[1].distance(prev[1]));
                prev = next;
            }
            for rate in [0.000099, 0.000101] {
                lag.rate.x = sign * rate;
                let next = sample(&lag);
                worst = worst.max(next[1].distance(rest[1]));
            }
        }
        println!("Firing elbow peak {:.4} mm", 1000. * worst);
        assert!(worst < 0.001);
    }

    fn check_rifle_contacts(f: &Figure, aimed: bool) -> f32 {
        use crate::skeleton::*;
        let gun = f.arms * ArmJoint::Rifle.pose(f);
        let point = |p| gun.transform_point(injury::RIFLE + p);
        let bones = contact::solve_grip(&f.drivers());
        let support = injury::CARRY_SUPPORT.lerp(injury::PRONE_SUPPORT, f.prone);
        for (i, side, target, max) in [
            (WRIST_L, -1., support, 0.005),
            (WRIST_R, 1., injury::PALM, 0.010),
        ] {
            let at = bones[i];
            let palm = at.translation - wrist(side, Vec3::ZERO, at.rotation);
            let error = palm.distance(point(target));
            assert!(error < max, "palm {side} {error}");
        }
        let [s, e, w] = [UPPERARM01_R, LOWERARM01_R, WRIST_R].map(|i| bones[i].translation);
        let bend = (e - s).angle_between(w - e).to_degrees();
        assert!(bend <= 145., "firing elbow {bend} at {}", f.look);
        if aimed {
            let eye = f.head().transform_point(vec3(0.032, 0.65, -0.125));
            let sight = point(vec3(0., 0.01, -0.196 + 0.020 * f.prone));
            let cheek = eye.distance(sight);
            let butt = point(vec3(0., -0.079, -0.045));
            let pocket = f.chest.rotation.inverse() * (butt - s);
            // The heel moves around the inner shoulder as the muzzle
            // rises. Measure from the actual pivot in the chest frame.
            assert!(pocket.x < -0.10 && pocket.length() < 0.24, "{pocket:?}");
            assert!(pocket.yz().length() < 0.13, "{pocket:?}");
            assert!(cheek < 0.04, "eye to aperture target {cheek}");
            let [s, e, w] = [UPPERARM01_L, LOWERARM01_L, WRIST_L].map(|i| bones[i]);
            let upper = (e.translation - s.translation).normalize();
            let lower = (w.translation - e.translation).normalize();
            let roll = collapse::limits::forearm_twist(-1., upper, lower, w.rotation).unwrap();
            assert!(roll.abs().to_degrees() <= 80.);
        }
        bend
    }

    #[test]
    fn prone_elbows_support_the_flinch_on_terrain_without_shortening_the_arms() {
        use crate::skeleton::*;
        let root = Transform::from_xyz(3., 1., -2.)
            .with_rotation(Quat::from_rotation_y(1.2))
            .with_scale(Vec3::splat(1.04));
        let mut map = sim::Range::default();
        map.block("floor", vec3(3., 0.9, -2.), vec3(8., 0.2, 8.), 0);
        // Only the support side is on a raised stone, away from the root.
        let stone = root.transform_point(vec3(-0.2, 0., -0.72));
        map.block("stone", stone, vec3(0.39, 0.08, 0.39), 0);
        let mut low = f32::INFINITY;
        for frame in 0..32 {
            let mut f = Figure::new(
                &Rig::new(0.68, 0., 0.),
                frame as f32 * TAU / 32.,
                Vec3::NEG_Z * 0.55,
                0.,
            );
            AimSpring::default().pose(&mut f, 0.);
            wounds::FlinchState {
                region: Region::Shin,
                point: root.translation,
                dir: root.rotation * Vec3::Z,
                elapsed: frame as f32 / 60.,
                last_trigger: 0.,
            }
            .apply(&root, &mut f);
            let pelvis = f.chest.translation;
            contact::plant_elbows(&mut f, &root, &map);
            settle_neck(&mut f);
            assert_eq!(f.chest.translation, pelvis);
            let d = f.drivers();
            let b = solve(&d);
            for (s, e, w) in [
                (UPPERARM01_L, LOWERARM01_L, WRIST_L),
                (UPPERARM01_R, LOWERARM01_R, WRIST_R),
            ] {
                let [a, b, c] = [s, e, w].map(|j| b[j].translation);
                assert!((a.distance(b) - UPPER_ARM).abs() < 1e-4);
                assert!((b.distance(c) - FOREARM).abs() < 1e-4);
                let world = root.transform_point(b);
                let ground = map.ray(world.with_y(1.5), Vec3::NEG_Y, 1.).unwrap().point.y;
                let gap = world.y - ground;
                assert!(gap >= 0.070, "frame {frame}, elbow {e}: {gap}");
                if e == LOWERARM01_L && ground > 1.02 {
                    low = low.min(gap);
                }
            }
            check_rifle_contacts(&f, true);
        }
        assert!(low < 0.072, "support elbow floats: {low}");
    }

    #[test]
    fn prone_neck_reaches_the_sight_without_overextension() {
        for step in 0..32 {
            let stride = step as f32 * TAU / 32.;
            let mut f = Figure::new(&Rig::new(0.68, 0., 0.), stride, Vec3::NEG_Z * 0.55, 0.);
            AimSpring::default().pose(&mut f, 0.);
            let relative = Joint::Chest.pose(&f).rotation.inverse() * f.head().rotation;
            let pitch = relative.to_euler(EulerRot::YXZ).1.to_degrees();
            assert!(pitch.abs() <= 45., "{pitch} degrees");
            check_rifle_contacts(&f, true);
        }
    }

    #[test]
    fn clavicles_follow_the_loaded_arm_through_a_vertical_sweep() {
        use crate::skeleton::{BONES, CLAVICLE_L, CLAVICLE_R, PELVIS};
        let posed = |pitch: f32, ads: f32| {
            let rig = Rig::new(1.75, 0., 0.).looking(pitch);
            let mut f = Figure::with_aim(&rig, 0., Vec3::ZERO, 0., ads);
            AimSpring::default().pose(&mut f, 0.);
            let d = f.drivers();
            let chest = Joint::Chest.pose(&f);
            let q = chest.rotation.inverse();
            [CLAVICLE_L, CLAVICLE_R].map(|bone| {
                let i = usize::from(bone == CLAVICLE_R);
                let reach = q * (d.shoulders[i] - chest.translation) - (BONES[bone].head - PELVIS);
                let arm = q * (d.elbows[i] - d.shoulders[i]);
                (
                    arm.angle_between(Vec3::NEG_Y).to_degrees(),
                    reach.normalize().y.asin().to_degrees(),
                )
            })
        };
        let rest = posed(0., 0.);
        let aim = posed(0., 1.);
        let high = posed(1., 1.);
        let low = posed(-0.85, 1.);
        println!("Arm and clavicle: rest {rest:.2?} low {low:.2?} aim {aim:.2?} high {high:.2?}");
        for i in [0, 1] {
            let gain = (high[i].1 - low[i].1) / (high[i].0 - low[i].0);
            assert!((0.16..=0.26).contains(&gain), "{i} gain {gain}");
            assert!(high[i].1 > aim[i].1 && aim[i].1 > rest[i].1);
        }
    }

    #[test]
    fn head_leads_the_receiver_then_settles_after_reversal() {
        let mut lag = AimSpring::default();
        let mut gap = Vec::new();
        let dt = 1. / 60.;
        for i in 0..60 {
            let pitch = (12 - (i - 12_i32).abs()).max(0) as f32 * dt;
            lag.advance(0., pitch, dt);
            let rig = Rig::new(1.75, 0., 0.).looking(pitch);
            let mut f = Figure::with_aim(&rig, 0., Vec3::ZERO, 0., 1.);
            lag.pose(&mut f, 0.);
            let angle = |q: Quat| (q * Vec3::NEG_Z).y.asin().to_degrees();
            gap.push(angle(f.head().rotation) - angle(f.arms.rotation));
        }
        let rest = gap[0];
        let offset = |i: usize| gap[i] - rest;
        println!(
            "Relative head lead up {:.2}, reversal {:.2}, down {:.2}, settled {:.2} degrees",
            offset(12),
            offset(13),
            offset(24),
            offset(59)
        );
        assert!((4.5..9.).contains(&offset(12)));
        assert!(offset(13) > 0.);
        assert!((-9. ..-4.5).contains(&offset(24)));
        assert!(offset(59).abs() < 0.1);
    }

    #[test]
    fn loaded_shrug_respects_the_stock_and_elbow_at_the_bottom_of_a_flick() {
        let mut travel = 0_f32;
        let mut bend = 0_f32;
        for rate in [-3., 0., 3.] {
            let lag = AimSpring {
                rate: vec2(0., rate),
                ..default()
            };
            for i in -55..=55 {
                let pitch = i as f32 * 0.02;
                let rig = Rig::new(1.75, 0., 0.).looking(pitch);
                let mut f = Figure::with_aim(&rig, 0., Vec3::ZERO, 0., 1.);
                let mut before = f;
                settle_neck(&mut before);
                lag.grip(&mut before, 0.);
                contact::carry(&mut before, pitch, 0.);
                lag.pose(&mut f, 0.);
                // Include any secondary displacement from the eye fit.
                let start = before.drivers().shoulders;
                for (p, q) in start.into_iter().zip(f.drivers().shoulders) {
                    travel = travel.max(p.distance(q));
                }
                let hand = f.hand_rotations()[1];
                let end = crate::skeleton::wrist(1., f.hands[1], hand);
                // Include the full skin::shape_sleeves projection.
                let at = f.elbows[1];
                let arm = (at - f.shoulders[1]).normalize();
                let fore = (end - at).normalize();
                let point = at + 0.018 * (arm - fore).normalize_or_zero();
                let angle = (point - f.shoulders[1]).angle_between(end - point);
                bend = bend.max(angle.to_degrees());
            }
        }
        println!("Peak shrug {travel:.5} m, firing elbow {bend:.3} degrees");
        assert!(travel <= 0.02401 && bend <= 145.);
    }

    #[test]
    fn rifle_cheek_stays_behind_the_aperture_prone_and_through_a_settled_scan() {
        for height in [0.5, 1.75] {
            for rate in [-40_f32, 0., 40.] {
                let mut lag = AimSpring::default();
                let dt = 1. / 30.;
                for frame in 0..60 {
                    lag.advance(rate.to_radians() * dt, 0., dt);
                    let mut f = Figure::with_aim(&Rig::new(height, 0., 0.), 0., Vec3::ZERO, 0., 1.);
                    lag.pose(&mut f, frame as f32 * dt);
                    if frame < 40 {
                        continue;
                    }
                    let eye = f.head().transform_point(vec3(0.032, 0.65, -0.125));
                    let receiver = f.arms * ArmJoint::Rifle.pose(&f);
                    let gap = receiver.rotation.inverse() * (eye - receiver.translation)
                        - injury::RIFLE
                        - vec3(0., 0.01, -0.274);
                    if height == 0.5 && rate == 0. {
                        assert!(
                            gap.xy().length() < 0.003 && (0.127..0.14).contains(&gap.z),
                            "{gap:?}"
                        );
                    }
                    if height > 1. {
                        let head = receiver.rotation.inverse() * f.head().rotation * Vec3::NEG_Z;
                        assert!(
                            head.x.asin().abs().to_degrees() < 5. && gap.xy().length() < 0.02,
                            "{rate} {head:?} {gap:?}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn relaxed_guard_reach_varies_by_profile_and_blends_out_on_aim() {
        let mut range = [f32::INFINITY, f32::NEG_INFINITY];
        let mut muzzle = [f32::INFINITY, f32::NEG_INFINITY];
        for i in 1..=16 {
            let phase = i as f32 * 0.618;
            let idle = injury::IdleProfile::of(phase);
            let mut f = Figure::new(&Rig::new(1.75, 0., 0.), 0., Vec3::ZERO, 0.);
            f.habit_with(phase, 1., idle);
            AimSpring::default().pose_with_idle(&mut f, 0., Some((idle, 0.)));
            collapse::tests::check_action(&f);
            let d = f.drivers();
            let wrist = crate::skeleton::wrist(-1., d.held[0], d.hands[0]);
            let angle = (d.elbows[0] - d.shoulders[0])
                .angle_between(wrist - d.elbows[0])
                .to_degrees();
            let y = f
                .arms
                .transform_point(injury::RIFLE + f.raise + vec3(0., -0.08, -0.965))
                .y;
            range = [range[0].min(angle), range[1].max(angle)];
            muzzle = [muzzle[0].min(y), muzzle[1].max(y)];
            let mut a = Figure::with_aim(&Rig::new(1.75, 0., 0.), 0., Vec3::ZERO, 0., 1.);
            let mut b = a;
            AimSpring::default().pose_with_idle(&mut a, 0., Some((idle, 0.)));
            AimSpring::default().pose(&mut b, 0.);
            assert!(a.drivers().held[0].distance(b.drivers().held[0]) < 0.001);
        }
        println!("Relaxed elbows {range:.2?} degrees, muzzle {muzzle:.3?} m");
        assert!((70. ..=100.).contains(&range[0]) && range[1] <= 100.);
        assert!((5. ..=12.).contains(&(range[1] - range[0])));
        assert!((0.08..0.18).contains(&(muzzle[1] - muzzle[0])));
    }

    #[test]
    fn vertical_stock_follows_the_eye_through_the_pitch_range() {
        let mut peak = 0f32;
        for height in [1.75, 1.25, 0.95, 0.68] {
            for i in -55..=55 {
                let pitch = i as f32 * 0.02;
                let rig = Rig::new(height, 0., 0.).looking(pitch);
                let mut f = Figure::with_aim(&rig, 0., Vec3::ZERO, 0., 1.);
                AimSpring::default().pose(&mut f, 0.);
                peak = peak.max(check_rifle_contacts(&f, true));
            }
        }
        println!("Vertical peak {peak:.2} deg");
    }

    #[test]
    fn moving_reload_keeps_the_wrist_in_range_through_sprint_recovery() {
        use crate::skeleton::{LOWERARM01_L, WRIST_L, solve};
        let seed = 0.618;
        let idle = injury::IdleProfile::of(seed);
        let mut worst = 0_f32;
        for hz in [30, 60, 120] {
            let dt = 1. / hz as f32;
            let mut handling = Handling::default();
            let mut breath = Breath::new(seed);
            breath.advance(3., idle.breath_hz, 4.5);
            let mut stride = 0.;
            let mut exchanged = false;
            for frame in 0..4 * hz {
                let t = frame as f32 * dt;
                let speed = if t >= 1.5 { 1.4 } else { 0. };
                let velocity = Vec3::NEG_Z * speed;
                stride += dt * speed * injury::gait_rate(velocity, 1.75);
                let mut pose = net::Pose::of(1, &sim::Player::default());
                pose.speed = velocity;
                pose.stride = stride;
                pose.aiming = t < 1.;
                pose.reload = if t >= 0.8 {
                    (sim::RELOAD_SECONDS - t + 0.8).max(0.)
                } else {
                    0.
                };
                let request = Request {
                    aim: f32::from(pose.aiming),
                    reload: pose.reload,
                    ..default()
                };
                let mut f = handling.advance_at(request, (t / sim::DT) as f64, dt, |h| {
                    h.pose(
                        &pose,
                        fc_sim::character_profile::standard().gait,
                        &AimSpring::default(),
                        0.,
                        Some((
                            seed,
                            idle,
                            fc_sim::character_profile::standard().movement,
                            speed,
                        )),
                    )
                });
                handling.finish();
                let phase = breath.phase();
                breath.advance(dt, idle.breath_hz, speed);
                let step = (breath.phase() - phase).rem_euclid(TAU);
                assert!((0. ..=TAU * (idle.breath_hz + 0.30) * dt).contains(&step));
                let neutral = f.chest.rotation;
                breath.carry(&mut f, t, seed, &pose, neutral);
                let b = solve(&f.drivers());
                let w = b[WRIST_L];
                if (actions::TAKE..actions::CLEAR).contains(&f.reload) && speed > 0. {
                    exchanged = true;
                    assert_eq!(handling.sights, 0.);
                    let fresh = f.arms * actions::magazine(&f);
                    let grip = w.translation - crate::skeleton::wrist(-1., Vec3::ZERO, w.rotation);
                    // The hand slides from the rim down the magazine.
                    let local = fresh.rotation.inverse() * (grip - fresh.translation);
                    assert!(
                        local.x.abs() < 0.01
                            && (-0.06..0.02).contains(&local.y)
                            && (-0.095..0.005).contains(&local.z),
                        "{local}"
                    );
                }
                let fore = (w.translation - b[LOWERARM01_L].translation).normalize();
                worst = worst.max(
                    fore.dot(w.rotation * wrist_thumb(0))
                        .asin()
                        .abs()
                        .to_degrees(),
                );
            }
            assert!(exchanged && handling.at_rifle());
        }
        println!("Moving reload worst support deviation {worst:.3} deg");
        assert!(worst <= 25.);
    }

    #[test]
    fn sprint_stop_shot_keeps_grip_through_breath_and_recoil() {
        // The local shadow and the remote with braking lean.
        for braking in [false, true] {
            check_sprint_stop(braking);
        }
    }

    fn check_sprint_stop(braking: bool) {
        use crate::{net, sim};
        let mut surge = injury::Surge::default();
        let dt = net::DT;
        let mut range = sim::Range::default();
        range.block("floor", vec3(0., -0.1, 0.), vec3(100., 0.2, 100.), 0);
        let mut player = sim::Player::default();
        let seed = 1.236;
        let mut breath = Breath::new(seed);
        let mut lag = AimSpring::default();
        let mut handling = Handling::default();
        let mut shots = 0;
        let mut fastest = 0f32;
        let mut drift = 0f32;
        for i in 0..(5. / dt) as usize {
            let t = i as f32 * dt;
            player.jog = t < 3.;
            let movement = if player.jog { Vec2::NEG_Y } else { Vec2::ZERO };
            player.walk(&range, movement, false, dt);
            player.ads =
                super::super::killcam::ease_sights(player.ads, t >= 3.25, player.rifle, dt);
            // The simulation resolves the ray before applying kick.
            let direction = player.rot() * Vec3::NEG_Z;
            let yaw = player.yaw;
            if let Some(shot) = player.tick(&range, i == (3.75 / dt) as usize, false, dt) {
                assert!(direction.angle_between(shot.aim - shot.eye) < 0.001);
                assert_eq!(handling.sights, 1.);
                shots += 1;
            }
            let p = net::Pose::of(1, &player);
            handling.sights = handling.aim(player.ads, dt);
            let mut f = fc_server::rewind::body_with_aim(&p, handling.sights).figure;
            let speed = p.speed.length();
            fastest = fastest.max(speed);
            let neutral = f.chest.rotation;
            if braking {
                let local = Quat::from_rotation_y(-p.yaw) * p.speed;
                f.lean_into(surge.follow(local, dt));
            }
            lag.advance(p.yaw - yaw, p.pitch, dt);
            lag.pose(&mut f, 0.);
            let before = f.arms;
            let heel = contact::stock(&f);
            let chest = f.chest;
            breath.advance(dt, injury::IdleProfile::of(seed).breath_hz, speed);
            breath.carry(&mut f, t, seed, &p, neutral);
            let common = f.chest.rotation * chest.rotation.inverse();
            let pocket =
                chest.translation + common * (before.transform_point(heel) - chest.translation);
            let offset = f.arms.rotation.inverse() * (f.arms.transform_point(heel) - pocket);
            assert!(offset.xy().length() < 1e-5 && offset.z.abs() < 0.0081);
            if p.recoil > 0.01 {
                assert!(offset.z > 0.002, "no compression on firing");
            }
            if handling.sights == 1. {
                let full = f.chest.rotation * neutral.inverse();
                let carried = Quat::IDENTITY.slerp(full, 0.35) * neutral * chest.rotation.inverse();
                assert!(
                    (f.arms.rotation * Vec3::NEG_Z)
                        .distance(carried * before.rotation * Vec3::NEG_Z)
                        < 1e-5
                );
            }
            check_rifle_contacts(&f, handling.sights == 1.);
            if handling.sights == 1. {
                let drawn = Quat::from_rotation_y(p.yaw) * f.arms.rotation * Vec3::NEG_Z;
                drift = drift.max(drawn.angle_between(direction).to_degrees());
            }
        }
        println!(
            "Sprint {fastest:.2} m/s, braking {braking}, {shots} shot, peak ADS drift {drift:.3} deg"
        );
        assert!(fastest > 4.4 && shots == 1 && drift < 2.);
    }

    #[test]
    fn support_follows_the_lagged_handguard_through_sweeps_stops_and_reversals() {
        use crate::skeleton::*;
        let mut drift = 0f32;
        let mut worst = 0f32;
        for hz in [30, 60, 120] {
            let dt = 1. / hz as f32;
            for height in [1.75, 1.25] {
                let mut lag = AimSpring::default();
                let mut pitch = 0.;
                for frame in 0..hz * 2 {
                    let rate = if frame < hz / 2 {
                        1.
                    } else if frame < hz {
                        -1.
                    } else {
                        0.
                    };
                    pitch += rate * dt * 0.36;
                    lag.advance(rate * dt, pitch, dt);
                    let mut f = Figure::with_aim(
                        &Rig::new(height, 0., 0.).looking(pitch),
                        0.,
                        Vec3::ZERO,
                        0.,
                        1.,
                    );
                    let original = f.arms.rotation;
                    let old = f.arms.transform_point(f.elbows[0]);
                    lag.pose(&mut f, frame as f32 * dt);
                    collapse::tests::check_action(&f);
                    let drag = original.angle_between(f.arms.rotation).to_degrees();
                    if frame == hz / 3 {
                        assert!(drag > 4. && drag < 6., "{drag}");
                    }
                    if frame > hz * 3 / 2 {
                        assert!(drag < 0.1);
                    }
                    let b = solve(&f.drivers());
                    let w = b[WRIST_L];
                    let palm = w.translation - wrist(-1., Vec3::ZERO, w.rotation);
                    let socket = (f.arms * ArmJoint::Rifle.pose(&f))
                        .transform_point(injury::RIFLE + injury::CARRY_SUPPORT);
                    worst = worst.max(palm.distance(socket));
                    assert!(worst < 0.005, "{hz} Hz, frame {frame}: {worst}");
                    let elbow = b[LOWERARM01_L].translation;
                    drift = drift.max(old.distance(elbow));
                    assert!((w.translation.distance(elbow) - FOREARM).abs() < 0.001);
                }
            }
        }
        println!("Max elbow displacement {:.1} mm", drift * 1000.);
        println!("Max support hand error {:.4} mm", 1000. * worst);
    }

    #[test]
    fn support_elbow_bends_down_even_when_the_old_hint_crosses_a_straight_arm() {
        for offset in [-0.001, 0., 0.001] {
            let wrist = Vec3::NEG_Z * 0.579;
            let elbow = support_elbow(Vec3::ZERO, wrist, vec3(0., offset, -0.32), Vec3::NEG_Y);
            assert!(elbow.y < -0.01);
        }
    }

    #[test]
    fn the_head_finds_the_scan_in_two_frames_and_returns_to_the_stock() {
        let dt = 1. / 30.;
        let mut f = Figure::with_aim(&Rig::new(1.75, 0., 0.), 0., Vec3::ZERO, 0., 1.);
        let at_rest = f.head().rotation * Vec3::NEG_Z;
        let rate = 40f32.to_radians();
        let mut lag = AimSpring::default();
        for _ in 0..2 {
            lag.advance(rate * dt, 0., dt);
        }
        let rest_shoulder = f.arms.transform_point(f.shoulders[0]);
        let rest_receiver = f.arms.rotation * Vec3::NEG_Z;
        lag.pose(&mut f, 0.);
        let turn = at_rest
            .angle_between(f.head().rotation * Vec3::NEG_Z)
            .to_degrees();
        assert!((7.0..10.).contains(&turn), "{turn} degrees");
        // Head leads the receiver by 9-14 deg as the rifle drags slightly behind
        // and the left clavicle/shoulder protracts ~2.5-4.5 cm around the ribs.
        let head_over_rifle = (f.head().rotation * Vec3::NEG_Z)
            .angle_between(f.arms.rotation * Vec3::NEG_Z)
            .to_degrees();
        assert!(
            (9.5..14.5).contains(&head_over_rifle),
            "head over rifle {head_over_rifle} deg"
        );
        let rifle_lag = rest_receiver
            .angle_between(f.arms.rotation * Vec3::NEG_Z)
            .to_degrees();
        assert!(rifle_lag > 2.0, "rifle drag {rifle_lag} deg");
        let shoulder_travel = rest_shoulder.distance(f.arms.transform_point(f.shoulders[0]));
        assert!(
            (0.020..0.055).contains(&shoulder_travel),
            "left shoulder protraction {shoulder_travel} m"
        );
        for _ in 0..6 {
            lag.advance(0., 0., dt);
        }
        let mut settled = Figure::with_aim(&Rig::new(1.75, 0., 0.), 0., Vec3::ZERO, 0., 1.);
        lag.pose(&mut settled, 0.);
        assert!(
            at_rest
                .angle_between(settled.head().rotation * Vec3::NEG_Z)
                .to_degrees()
                < 1.
        );
    }

    #[test]
    fn skinned_wrists_follow_ik_and_the_index_clears_the_trigger_guard() {
        use crate::skeleton::*;
        for (height, aim, reload) in [
            (1.75, 0., 0.),
            (1.75, 1., 0.),
            (1.25, 0., 0.),
            (0.68, 1., 0.),
            (1.75, 0., crate::sim::RELOAD_SECONDS * 0.5),
        ] {
            let f = Figure::with_aim(&Rig::new(height, 0., 0.), 0., Vec3::ZERO, reload, aim);
            let mut d = f.drivers();
            let rifle = f.arms * ArmJoint::Rifle.pose(&f);
            for (i, joint) in [ArmJoint::SupportHand, ArmJoint::GripHand]
                .into_iter()
                .enumerate()
            {
                let t = f.arms * joint.pose(&f);
                d.hands[i] = t.rotation * grip_rotation([-1., 1.][i]);
                d.held[i] = t.translation;
            }
            let bones = solve(&d);
            for (i, (el, wr)) in [(LOWERARM01_L, WRIST_L), (LOWERARM01_R, WRIST_R)]
                .into_iter()
                .enumerate()
            {
                assert!(bones[el].translation.distance(d.elbows[i]) < 0.001);
                if reload == 0. {
                    let bend = (bones[wr].translation - bones[el].translation)
                        .angle_between(bones[wr].rotation * forearm([-1., 1.][i]));
                    assert!(bend.to_degrees() < 49., "wrist {i} bends {bend} rad");
                }
            }
            let local = |v| rifle.rotation.inverse() * (v - rifle.translation) - injury::RIFLE;
            let base = local(bones[FINGER2_1_R].translation);
            let last = bones[FINGER2_3_R];
            let tip =
                local(last.transform_point(BONES[FINGER2_3_R].tail - BONES[FINGER2_3_R].head));
            let middle = local(bones[FINGER3_2_R].translation);
            let joint = local(bones[FINGER2_2_R].translation);
            assert!(
                joint.y > base.y + 0.011 && joint.x > 0.045,
                "index knuckle {joint} against {base}"
            );
            assert!(
                base.z - tip.z > 0.075 && tip.y > middle.y + 0.018,
                "{base} {tip} {middle}"
            );
            assert!(
                (0.035..0.048).contains(&tip.x) && (-0.105..-0.085).contains(&tip.y),
                "{tip}"
            );
            // A straight run along the outside of the receiver, with
            // daylight above the curled middle finger even while reloading.
            let distal = local(last.translation);
            assert!((joint - tip).length() > 0.052 && (joint.y - tip.y).abs() < 0.003);
            assert!((joint.x - distal.x).abs() < 0.002 && joint.y - middle.y > 0.038);
            if reload == 0. {
                // Fingers and thumb bracket the charcoal fore-end.
                let thumb = local(bones[FINGER1_3_L].translation);
                let fingers = local(bones[FINGER3_3_L].translation);
                assert!(thumb.x < -0.025 && fingers.x > 0.025, "{thumb} {fingers}");
                // The index knuckle cups the lower quadrant of the handguard
                // (rotated ~18 deg off horizontal) and the thumb climbs its near wall.
                let pad = local(bones[FINGER2_1_L].translation);
                assert!(pad.y < -0.098 && thumb.x < -0.037, "{pad} {thumb}");
                let w = local(bones[WRIST_L].translation);
                let idx = local(bones[FINGER2_1_L].translation);
                let pky = local(bones[FINGER5_1_L].translation);
                let palm_n = (pky - w).cross(idx - w).normalize();
                let palm_tilt = palm_n.y.abs().clamp(0., 1.).acos().to_degrees();
                assert!(
                    palm_tilt > 15.,
                    "support palm is too flat ({palm_tilt} deg off horizontal)"
                );
                let start = local(bones[FINGER1_1_L].translation);
                let end = local(
                    bones[FINGER1_3_L]
                        .transform_point(BONES[FINGER1_3_L].tail - BONES[FINGER1_3_L].head),
                );
                assert!(
                    start.z - end.z > 0.065 && end.y - start.y > 0.050,
                    "thumb {start} to {end}"
                );
            }
        }
    }

    #[test]
    fn binocular_overlay_tracks_the_skinned_elbows_and_hands_even_during_sight_easing() {
        for aiming in [false, true] {
            let pose = crate::net::Pose::of(
                1,
                &Player {
                    slot: WeaponSlot::Binoculars,
                    ads: f32::from(aiming),
                    feet: vec3(2., 1., -3.),
                    yaw: 0.8,
                    pitch: -0.2,
                    ..default()
                },
            );
            let world = Transform::from_translation(pose.feet)
                .with_rotation(Quat::from_rotation_y(pose.yaw));
            let drawn = fc_server::rewind::body_with_aim(&pose, f32::from(!aiming)).figure;
            let bones = crate::skeleton::solve(&drawn.drivers());
            let mut count = 0;
            fc_server::rewind::body(&pose).visit_volumes(|v| {
                if v.region == Region::Forearm {
                    let (elbow, hand) = if v.right {
                        (crate::skeleton::LOWERARM01_R, ArmJoint::GripHand)
                    } else {
                        (crate::skeleton::LOWERARM01_L, ArmJoint::SupportHand)
                    };
                    let at = hand.pose(&drawn).translation;
                    let carried = aiming || v.right;
                    assert_eq!(
                        at.distance(drawn.hold.unwrap().pair.translation) < 0.13,
                        carried
                    );
                    assert!(
                        world
                            .transform_point(bones[elbow].translation)
                            .distance(v.a)
                            < 0.001
                    );
                    assert!(
                        world
                            .transform_point(drawn.arms.transform_point(at))
                            .distance(v.b)
                            < 0.001
                    );
                    if aiming {
                        assert!(v.b.y > v.a.y + 0.2);
                    }
                    count += 1;
                }
            });
            assert_eq!(count, 2);
        }
    }

    #[test]
    fn prone_nod_and_cheek_weld_turn_both_ends_of_the_head_capsule() {
        for height in [0.5, 1.25, 1.8] {
            for pitch in [-0.5, 0., 0.5] {
                let body = injury::Body::player(&Player {
                    feet: Vec3::ZERO,
                    height,
                    pitch,
                    ads: 1.,
                    ..default()
                });
                let head = Joint::Head.pose(&body.figure);
                let mut hit = None;
                body.visit_volumes(|v| {
                    if v.region == Region::Head {
                        hit = Some(v)
                    }
                });
                let v = hit.unwrap();
                assert!(v.a.distance(head.transform_point(vec3(0., 0.60, -0.035))) < 1e-5);
                assert!(v.b.distance(head.transform_point(vec3(0., 0.719, -0.03))) < 1e-5);
                if height == 0.5 && pitch == 0. {
                    // The neck extends 44 deg at most; the head nods down
                    // over the stock and the eyes turn up the rest of the
                    // way to the sights, no more than 20 deg.
                    let nod = (v.b.z - v.a.z) / v.b.distance(v.a);
                    assert!(
                        (-0.34..0.17).contains(&nod),
                        "prone eyes look along the sights: {nod}"
                    );
                }
            }
        }
    }

    #[test]
    fn every_drawn_limb_lies_on_its_damage_volume() {
        use std::f32::consts::FRAC_PI_2;
        // Height, lean, stride, speed in the soldier's frame, reload left.
        let poses = [
            (1.75, 0., 0., Vec3::ZERO, 0.),
            (1.75, 0., 1.1, vec3(0., 0., -4.), 0.),
            (1.75, 0.8, 0., Vec3::ZERO, 0.),
            (1.75, -0.8, 0., Vec3::ZERO, 0.),
            (1.25, 0., 0., Vec3::ZERO, 0.),
            (0.95, 0., 0., Vec3::ZERO, 0.),
            (0.68, 0., 0.4, vec3(0., 0., -1.2), 0.),
            (0.68, 0., 2.9, vec3(-0.8, 0., -0.6), 0.),
            (1.75, 0., FRAC_PI_2, vec3(0., 1., 0.), 0.),
            (1.75, 0., -FRAC_PI_2, vec3(0., -1., 0.), 0.),
            (1.75, 0., 0., Vec3::ZERO, crate::sim::RELOAD_SECONDS / 2.),
            (0.68, 0., 0., Vec3::ZERO, crate::sim::RELOAD_SECONDS / 3.),
        ];
        for (height, lean, stride, speed, reload) in poses {
            let at = vec3(3., 0.2, -7.);
            let yaw = 0.7;
            let world = Transform::from_translation(at).with_rotation(Quat::from_rotation_y(yaw));
            let figure =
                Figure::new(&Rig::new(height, lean, 0.), stride, speed, reload).carrying_rifle();
            let body = injury::Body::from_pose(
                at,
                yaw,
                height,
                lean,
                stride,
                world.rotation * speed,
                reload,
                0.,
                0.,
                false,
            );
            let mut volumes = vec![];
            body.visit_volumes(|v| volumes.push(v));
            let volume = |region, right: bool| {
                *volumes
                    .iter()
                    .find(|v| v.region == region && v.right == right)
                    .unwrap()
            };
            let near = |drawn: Vec3, hit: Vec3, what: &str| {
                assert!(
                    drawn.distance(hit) < 1e-4,
                    "{what} at height {height}, lean {lean}, stride {stride}, speed {speed}, \
                     reload {reload}: drawn {drawn}, damage volume {hit}"
                );
            };
            let head = volume(Region::Head, false);
            near(
                world.transform_point(
                    Joint::Head
                        .pose(&figure)
                        .transform_point(vec3(0., 0.6595, -0.0325)),
                ),
                head.a.midpoint(head.b),
                "head",
            );
            let arms =
                |p: Vec3| world.transform_point(Joint::Arms.pose(&figure).transform_point(p));
            let crouch_only = ((1.75 - height) / 0.5).clamp(0., 1.) * (1. - figure.prone);
            for side in [-1., 1.] {
                let right = side > 0.;
                let (shoulder, elbow) = drawn_ends(ArmJoint::Upper(side).pose(&figure));
                let upper = volume(Region::UpperArm, right);
                // Each sleeve's capsule starts 2 cm outside its shoulder.
                let shoulder_fit = world.rotation
                    * Joint::Arms.pose(&figure).rotation
                    * Vec3::X
                    * if right {
                        0.02 + 0.02 * crouch_only
                    } else {
                        -0.02
                    };
                near(arms(shoulder) + shoulder_fit, upper.a, "shoulder");
                let elbow_fit = if !right {
                    -Vec3::Y * (0.025 * crouch_only)
                } else {
                    Vec3::ZERO
                };
                near(arms(elbow) + elbow_fit, upper.b, "elbow");
                let forearm = volume(Region::Forearm, right);
                let forearm_fit = if !right {
                    elbow_fit + world.rotation * Vec3::NEG_Z * (0.022 * figure.prone)
                } else {
                    Vec3::ZERO
                };
                near(arms(elbow) + forearm_fit, forearm.a, "forearm");
                let hand = if right {
                    ArmJoint::GripHand.pose(&figure).translation
                } else {
                    ArmJoint::SupportHand.pose(&figure).translation
                };
                near(arms(hand), forearm.b, "hand");
                for (joint, region) in [
                    (Joint::Thigh(side), Region::Thigh),
                    (Joint::Shin(side), Region::Shin),
                ] {
                    let drawn = world * joint.pose(&figure);
                    let hit = volume(region, right);
                    near(drawn.translation, hit.a, "leg joint");
                    let along = drawn.rotation * Vec3::NEG_Y;
                    near(along, (hit.b - hit.a).normalize(), "leg direction");
                }
            }
        }
    }

    #[test]
    fn third_person_reload_swaps_the_magazine_then_returns_to_aim() {
        let (mag, _, hand, _) = reload_pose(reload_progress(0.));
        assert_eq!((mag, hand), (MAG, SUPPORT));
        assert_eq!(reload_pose(0.).2, SUPPORT);
        // Halfway through, the support hand holds the magazine below the well.
        let (mag, tilt, hand, _) = reload_pose(reload_progress(crate::sim::RELOAD_SECONDS / 2.));
        assert!(mag.y < MAG.y - 0.2 && tilt < 0., "{mag}");
        assert!(hand.distance(mag) < 0.06, "{hand} {mag}");
    }

    #[test]
    fn dummy_collapse_initialises_once_on_lethal_hit_and_clears_on_reset() {
        let mut collapse: Option<Collapse> = None;
        let mut hits = 0;
        let mut health = Health::default();
        // Non-lethal flinch: no collapse.
        health.wound(Region::UpperArm, false);
        if health.hits != hits {
            let fell = health.hp == 0 && hits < health.hits;
            hits = health.hits;
            if fell && collapse.is_none() {
                collapse = Some(Collapse::new(health.last, Vec3::ZERO, 0.));
            } else if health.hits == 0 {
                collapse = None;
            }
        }
        assert!(collapse.is_none());

        // Lethal hit: collapse starts with the reported region.
        health.wound(Region::Head, false);
        if health.hits != hits {
            let fell = health.hp == 0 && hits < health.hits;
            hits = health.hits;
            if fell && collapse.is_none() {
                collapse = Some(Collapse::new(health.last, Vec3::ZERO, 0.));
            }
        }
        assert_eq!(
            collapse.as_ref().map(|c| c.region),
            Some(Some(Region::Head))
        );

        // Reset: hits goes back to 0, collapse clears.
        health = Health::default();
        if health.hits != hits {
            hits = health.hits;
            if health.hits == 0 {
                collapse = None;
            }
        }
        assert!(collapse.is_none());
        let _ = hits;
    }

    #[test]
    fn the_local_body_casts_only_a_shadow_and_the_fp_rifle_none() {
        let mut app = App::new();
        app.insert_resource(ShadowOnlyMaterial(Handle::default()));
        let fp_mesh = app
            .world_mut()
            .spawn(scene::Rifle)
            .with_child(Mesh3d::default())
            .id();
        let fp_child = app.world().get::<Children>(fp_mesh).unwrap()[0];
        let look = app
            .world_mut()
            .spawn((
                RifleLook {
                    look: Look::Charcoal,
                    owner: Owner::Local,
                },
                ChildOf(fp_mesh),
            ))
            .id();
        let barrel = app
            .world_mut()
            .spawn((Mesh3d::default(), ChildOf(look)))
            .id();
        let body = app
            .world_mut()
            .spawn(LocalShadowBody::default())
            .with_child((
                Mesh3d::default(),
                MeshMaterial3d::<StandardMaterial>::default(),
            ))
            .id();
        let body_child = app.world().get::<Children>(body).unwrap()[0];

        app.add_systems(Update, shadow_casters);
        app.update();

        assert!(
            app.world()
                .get::<bevy::light::NotShadowCaster>(fp_child)
                .is_some()
        );
        assert!(
            app.world()
                .get::<bevy::light::NotShadowCaster>(body_child)
                .is_none()
        );
        let body_mesh = app.world().entity(body_child);
        assert!(body_mesh.contains::<MeshMaterial3d<ShadowOnly>>());
        assert_eq!(
            body_mesh.get::<bevy::camera::visibility::RenderLayers>(),
            Some(&super::super::flashlight::own_body())
        );
        assert!(!body_mesh.contains::<MeshMaterial3d<StandardMaterial>>());
        assert!(!body_mesh.contains::<view_finish::ViewSurface>());
        let surface = |id| app.world().get::<view_finish::ViewSurface>(id).copied();
        assert_eq!(
            surface(barrel),
            Some(view_finish::ViewSurface::Rifle(Owner::Local))
        );
        assert_eq!(surface(fp_child), Some(view_finish::ViewSurface::Gear));
    }

    #[test]
    fn shadow_holds_the_grenade_until_the_throw_and_recovers_the_rifle() {
        fn player(app: &mut App) -> Mut<'_, Player> {
            app.world_mut().resource_mut::<Player>()
        }
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
                std::time::Duration::from_secs_f32(1. / 30.),
            ))
            .init_resource::<Player>()
            .init_asset::<Mesh>()
            .init_asset::<Image>()
            .init_asset::<StandardMaterial>()
            .init_asset::<WorldAsset>()
            .init_asset::<bevy::gltf::Gltf>()
            .insert_resource(ShadowOnlyMaterial(Handle::default()))
            .add_systems(Startup, frag::setup)
            .add_systems(PostStartup, frag::shadow_items)
            .init_resource::<Range>()
            .add_systems(Update, (local_shadow, shadow_casters, rifle_models::show));
        let profiles = Profiles::default();
        let assets = app.world().resource::<AssetServer>().clone();
        app.world_mut()
            .commands()
            .spawn((LocalShadowBody::default(), Transform::default()))
            .with_children(|body| soldier(body, &assets, None, Owner::Local, &profiles, 0));
        app.insert_resource(profiles);
        app.world_mut().flush();
        let check = |app: &mut App, expected: Option<frag::Held>| {
            app.update();
            let world = app.world_mut();
            let (hand, pose) = world
                .query_filtered::<(Entity, &Transform), With<LocalGrip>>()
                .single(world)
                .unwrap();
            // The slung rifle turns with the chest. Compare the hand in
            // the soldier's frame, not the rotating sling's axes.
            let arms = world.get::<ChildOf>(hand).unwrap().parent();
            let position = (
                pose.translation,
                world
                    .get::<Transform>(arms)
                    .unwrap()
                    .transform_point(pose.translation),
            );
            let mut items = world.query_filtered::<(&frag::Held,&Visibility,&ChildOf), With<MeshMaterial3d<ShadowOnly>>>();
            assert_eq!(items.iter(world).count(), 2);
            for (item, shown, parent) in items.iter(world) {
                assert_eq!(parent.parent(), hand);
                assert_eq!(*shown == Visibility::Inherited, Some(*item) == expected);
            }
            let drawn = world
                .query_filtered::<(&Visibility, &ChildOf), With<RifleLook>>()
                .iter(world)
                .filter(|(v, parent)| {
                    **v == Visibility::Inherited
                        && world.get::<Visibility>(parent.parent()) != Some(&Visibility::Hidden)
                })
                .count();
            let in_hand = world.resource::<Player>().slot == WeaponSlot::Rifle;
            assert_eq!(drawn, if in_hand { 2 } else { 0 }, "rifle and magazine");
            position
        };
        let (grip, _) = check(&mut app, None);
        assert!(player(&mut app).switch_weapon(WeaponSlot::Frag));
        for _ in 0..35 {
            app.update();
        }
        let (ready_grip, ready) = check(&mut app, Some(frag::Held::Grenade));
        assert_ne!(ready_grip, grip);
        player(&mut app).equip = 0.;
        player(&mut app).charge_throw(crate::sim::THROW_CHARGE_SECONDS);
        for _ in 0..35 {
            app.update();
        }
        let (_, raised) = check(&mut app, Some(frag::Held::Grenade));
        assert!(raised.y > ready.y && raised.z > ready.z);
        let map = Range::default();
        assert!(player(&mut app).throw_frag(&map).is_some());
        check(&mut app, Some(frag::Held::Grenade));
        // Even when the input timer clears early, follow the drawn hand.
        player(&mut app).frag_cooldown = 0.;
        let mut open = false;
        for _ in 0..90 {
            app.update();
            let world = app.world_mut();
            let actor = world.query::<&LocalShadowBody>().single(world).unwrap();
            let t = actor.handling.through;
            if t > 0. {
                assert_eq!(actor.retained.is_some(), t < actions::THROW_RELEASE);
            }
            if (actions::THROW_RELEASE..0.59).contains(&t) {
                open = true;
                let mut d = crate::skeleton::rest_drivers();
                d.fingers[1] = [0.85; 5];
                throw_fingers(None, Some(actor), &mut d);
                assert!(d.fingers[1].iter().all(|v| *v < 0.4));
            }
        }
        assert!(open);
        check(&mut app, Some(frag::Held::Grenade));
        assert!(player(&mut app).throw_frag(&map).is_some());
        // The arm must first follow through and then return to the grip.
        assert_ne!(check(&mut app, Some(frag::Held::Grenade)).0, grip);
        player(&mut app).frag_cooldown = 0.;
        for _ in 0..120 {
            app.update();
        }
        assert_eq!(check(&mut app, None).0, grip);

        player(&mut app).frag_cooldown = 0.;
        assert!(player(&mut app).switch_weapon(WeaponSlot::Sensor));
        for _ in 0..35 {
            app.update();
        }
        check(&mut app, Some(frag::Held::Sensor));
        player(&mut app).frag_cooldown = 0.;
        assert!(player(&mut app).switch_weapon(WeaponSlot::Smoke));
        check(&mut app, Some(frag::Held::Grenade));
        // A death before release drops the existing shadow mesh. It
        // stays parented to the glove but no longer follows the glove.
        let mount = |app: &mut App| {
            let world = app.world_mut();
            world
                .query::<(&frag::Held, &Transform)>()
                .iter(world)
                .find(|(kind, _)| **kind == frag::Held::Grenade)
                .unwrap()
                .1
                .translation
        };
        let rest = mount(&mut app);
        // Model skin::pose having written a non-default knuckle transform.
        // On death the new skin pass would otherwise lose its fitted arch.
        let world = app.world_mut();
        let body = world
            .query_filtered::<Entity, With<skin::SkinnedBody>>()
            .single(world)
            .unwrap();
        let live = Transform::from_xyz(0.01, -0.01, 0.02).with_rotation(Quat::from_rotation_x(0.5));
        let digit = world
            .spawn((ChildOf(body), Name::new("finger1-1.R"), live))
            .id();
        app.add_systems(Update, collapse::fingers::sample.after(local_shadow))
            .add_systems(PostUpdate, collapse::fingers::unload);
        player(&mut app).health.hp = 0;
        check(&mut app, Some(frag::Held::Grenade));
        let finger = |app: &App| *app.world().get::<Transform>(digit).unwrap();
        let first = finger(&app);
        assert!(first.translation.distance(live.translation) < 0.003);
        assert!(first.rotation.angle_between(live.rotation) < 0.05);
        for _ in 0..7 {
            app.update();
        }
        assert!(mount(&mut app).distance(rest) > 0.1);
        assert!(finger(&app).rotation.angle_between(first.rotation) > 0.1);
        for _ in 0..12 {
            app.update();
        }
        let relaxed = finger(&app);
        app.update();
        assert_eq!(finger(&app), relaxed);
        *player(&mut app) = Player::default();
        check(&mut app, None);
        assert_eq!(mount(&mut app), rest);
    }

    #[test]
    fn local_shadow_tracks_stance_lean_jump_death_and_respawn() {
        let mut app = App::new();
        let mut time = Time::<()>::default();
        time.advance_by(std::time::Duration::from_secs_f32(0.05));
        app.insert_resource(time)
            .insert_resource(Player {
                feet: vec3(3., 0.8, -5.),
                yaw: 0.5,
                height: 1.25,
                lean: 0.3,
                ..default()
            })
            .add_systems(Startup, |mut commands: Commands| {
                commands
                    .spawn((
                        LocalShadowBody::default(),
                        Transform::default(),
                        Visibility::default(),
                    ))
                    .with_children(|body| {
                        body.spawn((Joint::Chest, Transform::default()));
                        body.spawn((Joint::Arms, Transform::default()));
                    });
            })
            .init_resource::<Range>()
            .add_systems(Update, local_shadow);

        app.update();
        let root_t = *app
            .world_mut()
            .query_filtered::<&Transform, With<LocalShadowBody>>()
            .single(app.world())
            .unwrap();
        assert_eq!(root_t.translation, vec3(3., 0.8, -5.));
        let chest_crouch_y = app
            .world_mut()
            .query::<(&Joint, &Transform)>()
            .iter(app.world())
            .find(|(j, _)| matches!(j, Joint::Chest))
            .unwrap()
            .1
            .translation
            .y;

        // Going prone lowers the shadow rig's chest significantly.
        app.world_mut().resource_mut::<Player>().height = 0.68;
        app.update();
        let chest_prone_y = app
            .world_mut()
            .query::<(&Joint, &Transform)>()
            .iter(app.world())
            .find(|(j, _)| matches!(j, Joint::Chest))
            .unwrap()
            .1
            .translation
            .y;
        assert!(chest_prone_y < chest_crouch_y - 0.25);

        // A prone player must not rise toward standing on the first frame of death.
        app.world_mut().resource_mut::<Player>().health.hp = 0;
        app.update();
        assert!(
            app.world_mut()
                .query::<&LocalShadowBody>()
                .single(app.world())
                .unwrap()
                .collapse
                .is_some()
        );
        let chest = app
            .world_mut()
            .query::<(&Joint, &Transform)>()
            .iter(app.world())
            .find(|(j, _)| matches!(j, Joint::Chest))
            .unwrap()
            .1;
        assert!(chest.translation.y <= chest_prone_y + 0.001);
        *app.world_mut().resource_mut::<Player>() = Player::default();
        app.update();
        assert!(
            app.world_mut()
                .query::<&LocalShadowBody>()
                .single(app.world())
                .unwrap()
                .collapse
                .is_none()
        );
    }

    #[test]
    fn veteran_eyes_are_free_of_the_helmeted_heads_visor_shadow() {
        let kit = gltf::Gltf::open("assets/kit/torso.glb").unwrap();
        let head = kit.scenes().nth(2 * 2 + 1).expect("veteran head");
        // The old vertex colours darkened the bare eyes a second time,
        // multiplying the skin texture by just 0.35 to 0.45 in linear light.
        let mut eyes = [(0., 0); 2];
        for node in head.nodes() {
            for part in node.mesh().unwrap().primitives() {
                let reader = part.reader(|_| kit.blob.as_deref());
                let mut colors = reader.read_colors(0).map(|c| c.into_rgb_f32());
                for [x, y, z] in reader.read_positions().unwrap() {
                    let tint = colors.as_mut().map_or([1.; 3], |c| c.next().unwrap());
                    // Both eyelids on the fitted scan, in metres relative to the chest.
                    if (x.abs() - 0.032).abs() < 0.012 && (y - 0.649).abs() < 0.005 && z < -0.106 {
                        let (light, samples) = &mut eyes[usize::from(x > 0.)];
                        *light += tint.iter().sum::<f32>() / 3.;
                        *samples += 1;
                    }
                }
            }
        }
        for (light, samples) in eyes {
            assert!(samples > 0, "missing eyelid surface");
            assert!(light / samples as f32 > 0.7, "visor shadow on exposed skin");
        }
    }

    #[test]
    fn a_head_hit_snaps_the_head_back_on_its_neck_without_sliding_it_off() {
        use wounds::{FLINCH_DURATION, FlinchState, WoundQueue};
        let mut figure = Figure::new(&Rig::new(1.75, 0., 0.), 0., Vec3::ZERO, 0.);
        let mut queue = WoundQueue::default();
        let hit = FlinchState {
            region: Region::Head,
            elapsed: 0.18 * FLINCH_DURATION,
            last_trigger: 0.,
            point: Vec3::new(0., 1.62, -0.1),
            dir: Vec3::Z,
        };
        queue.flinches.insert(7, hit);
        hit.apply(&Transform::IDENTITY, &mut figure);
        let neck = Joint::Head.pose(&figure);
        let mut head = neck;
        snap(&mut head, queue.flinch_for(7, &Joint::Head));
        let skull = |t: &Transform| t.transform_point(injury::HEAD_PIVOT);
        assert!(
            skull(&head).distance(skull(&neck)) < 1e-4,
            "the head left its neck"
        );
        // The chin comes up and forward, clear of the collar.
        let chin = injury::HEAD_PIVOT + Vec3::new(0., -0.09, -0.09);
        let lift = head.transform_point(chin) - neck.transform_point(chin);
        assert!(lift.y > 0.005 && lift.z < 0., "the chin moved by {lift}");
    }

    #[test]
    fn the_scanned_nape_stays_in_the_collar_on_a_deep_nod() {
        let kit = gltf::Gltf::open("assets/kit/torso.glb").unwrap();
        let blob = kit.blob.as_deref();
        let nod = Quat::from_rotation_x(-44_f32.to_radians());
        for name in ["face1", "Veteran head"] {
            let node = kit.nodes().find(|n| n.name() == Some(name)).unwrap();
            let mut rim = 0;
            let mut back = 0_f32;
            for part in node.mesh().unwrap().primitives() {
                for p in part
                    .reader(|_| blob)
                    .read_positions()
                    .unwrap()
                    .map(Vec3::from)
                {
                    let w = collar_weight(p);
                    if p.z < -0.085 || p.y >= 0.635 {
                        assert_eq!(w, 0.);
                    }
                    if p.z > 0. && p.y < 0.54 {
                        assert_eq!(w, 1.);
                        rim += 1;
                    }
                    if p.y < 0.635 {
                        let head = injury::HEAD_PIVOT + nod * (p - injury::HEAD_PIVOT);
                        back = back.max(head.lerp(p, w).z);
                    }
                }
            }
            println!("{name}: {rim} seated, nape reaches {:.1} mm", back * 1000.);
            assert!(rim > 0 && back < 0.095);
        }
    }

    #[test]
    fn the_rigid_jacket_shell_is_only_a_collar_so_nothing_stands_off_the_moving_body() {
        let kit = gltf::Gltf::open("assets/kit/torso.glb").unwrap();
        let blob = kit.blob.as_deref();
        for name in ["torso_camo0", "Veteran 0"] {
            let node = kit.nodes().find(|n| n.name() == Some(name)).unwrap();
            for part in node.mesh().unwrap().primitives() {
                let reader = part.reader(|_| blob);
                let at: Vec<Vec3> = reader.read_positions().unwrap().map(Vec3::from).collect();
                let drawn: Vec<Vec3> = reader
                    .read_indices()
                    .unwrap()
                    .into_u32()
                    .map(|i| at[i as usize])
                    .collect();
                assert!(!drawn.is_empty(), "{name} has no collar");
                // The chest joint rides the trunk, not the hips or arms:
                // anything it carries below the belt swung out behind the
                // skinned hips on a lean, and its shoulder caps stood off
                // the raised upper arms as a second lobe.
                let lowest = drawn.iter().map(|p| p.y).fold(f32::INFINITY, f32::min);
                assert!(lowest > 0.05, "{name} draws down to {lowest} m");
                let reach = drawn
                    .iter()
                    .map(|p| vec2(p.x, p.z + 0.02).length())
                    .fold(0., f32::max);
                assert!(reach < 0.17, "{name} reaches {reach} m from the neck");
            }
        }
    }

    #[test]
    fn the_trigger_hand_works_the_m24_bolt_between_shots_and_returns_to_the_grip() {
        use super::super::rifle_models::bolt_knob;
        let mut app = App::new();
        // Frozen time: no fixed-step overstep to blend the stroke ahead by
        // however long the machine took between updates.
        app.add_plugins(MinimalPlugins)
            .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
                std::time::Duration::ZERO,
            ))
            .init_resource::<watch::Watch>()
            .init_resource::<super::super::killcam::Killcam>()
            .init_resource::<Controls>()
            .init_resource::<Player>()
            .add_systems(Update, animate);
        let hand = app
            .world_mut()
            .spawn((ViewPart::Grip, Transform::default()))
            .id();
        let arms = app
            .world_mut()
            .spawn((ViewPart::Arms, Transform::default()))
            .id();
        let at = |app: &mut App, t: Option<f32>| {
            let mut player = app.world_mut().resource_mut::<Player>();
            player.rifle = RifleVariant::SniperBolt;
            player.slot = crate::sim::WeaponSlot::Rifle;
            player.cooldown =
                t.map_or(0., |t| (1. - t) * RifleVariant::SniperBolt.specs().cooldown);
            app.update();
            let root = app.world().get::<Transform>(arms).unwrap();
            assert!(
                (root.scale.z * RifleVariant::SniperBolt.specs().barrel_scale - 1.).abs() < 1e-6
            );
            root.transform_point(app.world().get::<Transform>(hand).unwrap().translation)
        };
        let rest = at(&mut app, None);
        // The hand holds the knob through the stroke, back and home again.
        for t in [0.1, 0.2, 0.3, 0.45, 0.6] {
            let held = at(&mut app, Some(t));
            assert!(
                held.distance(bolt_knob(t)) < 0.02,
                "hand {held} off the knob at {t}"
            );
            assert!(held.distance(rest) > 0.05, "hand still on the grip at {t}");
        }
        assert!(
            at(&mut app, Some(0.3)).z > at(&mut app, Some(0.1)).z + 0.06,
            "rides the bolt back"
        );
        // It is back on the grip before the next shot.
        assert!(at(&mut app, Some(0.92)).distance(rest) < 1e-4);
        // Other rifles keep the hand on the grip.
        app.world_mut().resource_mut::<Player>().rifle = RifleVariant::Service;
        app.world_mut().resource_mut::<Player>().cooldown = 0.05;
        app.update();
        assert_eq!(
            app.world().get::<Transform>(hand).unwrap().translation,
            GRIP
        );
    }

    #[test]
    fn aimed_rifles_leave_the_crosshair_clear() {
        use avian3d::parry::{
            query::{Ray, RayCast},
            shape::Triangle,
        };
        use gltf::material::AlphaMode;

        // These rifles are rendered straight down -Z when aiming. The player
        // looks through the actual sight, including the Mk12's front opening.
        let sight = Ray::new(Vec3::ZERO.into(), Vec3::NEG_Z.into());
        for (_, name, _) in MODULAR_RIFLES {
            let model = gltf::Gltf::open(format!("assets/kit/{name}.glb")).unwrap();
            for node in model.scenes().next().unwrap().nodes() {
                let transform = Mat4::from_cols_array_2d(&node.transform().matrix());
                for part in node.mesh().unwrap().primitives() {
                    let reader = part.reader(|_| model.blob.as_deref());
                    let vertices: Vec<_> = reader
                        .read_positions()
                        .unwrap()
                        .map(|p| transform.transform_point3(Vec3::from_array(p)).into())
                        .collect();
                    let indices: Vec<_> = reader.read_indices().unwrap().into_u32().collect();
                    for face in indices.as_chunks::<3>().0 {
                        let [a, b, c] = face.map(|i| vertices[i as usize]);
                        if !Triangle::new(a, b, c).intersects_local_ray(&sight, f32::MAX) {
                            continue;
                        }
                        let surface = part.material();
                        assert_eq!(surface.alpha_mode(), AlphaMode::Blend, "{name} blocks aim");
                        let tint = surface.pbr_metallic_roughness().base_color_factor()[3];
                        let alpha = reader
                            .read_colors(0)
                            .map(|colors| colors.into_rgba_f32().map(|c| c[3]).collect::<Vec<_>>());
                        assert!(
                            face.iter().all(|&i| alpha.as_ref().map_or(1., |a| a[i as usize]) * tint < 0.3),
                            "{name} glass obscures the crosshair"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn fingers_release_the_fore_end_and_follow_the_magazine() {
        for look in MODULAR_RIFLES
            .map(|(look, _, _)| look)
            .into_iter()
            .filter(|&look| look != Look::Pistol)
            .chain(Look::SNIPERS)
        {
            let rest = finger_weights(look, 0.);
            assert_eq!(rest, finger_weights(look, 1.));
            assert_eq!(rest[3..], [0., 0., 0.]);
            assert!(finger_weights(look, 0.11)[3] > 0.99);
            for progress in [0.22, 0.77] {
                let weights = finger_weights(look, progress);
                assert!(weights[4] > 0.99 && weights.iter().sum::<f32>() <= 1.001);
            }
            assert_eq!(finger_weights(look, 0.5), [0., 0., 0., 0., 0., 1.]);
        }
        assert!(finger_weights(Look::Bolt, 0.)[0] > finger_weights(Look::Charcoal, 0.)[0]);
    }

    #[test]
    fn every_view_grip_meets_the_same_magazine_and_returns_to_rest() {
        for look in MODULAR_RIFLES
            .map(|(look, _, _)| look)
            .into_iter()
            .filter(|&look| look != Look::Pistol)
            .chain(Look::SNIPERS)
        {
            assert_eq!(support_pose(look, 0.), support_pose(look, 1.));
            for progress in [0.22, 0.5, 0.77] {
                let (mag, tilt, hand) = support_pose(look, progress);
                let (pos, angle, grasp, pitch) = reload_pose(progress);
                assert_eq!((mag, tilt, hand.translation), (pos, angle, grasp));
                assert_eq!(hand.rotation, Quat::from_rotation_x(pitch));
            }
        }
    }

    #[test]
    fn reload_hand_clears_receiver_throughout_arc_and_returns_to_support() {
        let (mag0, _, hand0, _) = reload_pose(0.0);
        let (mag1, _, hand1, _) = reload_pose(1.0);
        assert_eq!(mag0, MAG);
        assert_eq!(mag1, MAG);
        assert_eq!(hand0, SUPPORT);
        assert_eq!(hand1, SUPPORT);
        for t in [0., 1.] {
            assert_eq!(
                injury::reload_pose_from(t, LAUNCHER_SUPPORT).2,
                LAUNCHER_SUPPORT
            );
        }
        for t in [0.22, 0.5, 0.77] {
            assert_eq!(
                injury::reload_pose_from(t, LAUNCHER_SUPPORT),
                reload_pose(t)
            );
        }

        // Mid-reach (t = 0.11) arcs slightly outward & downward to avoid clipping the receiver.
        let (_, _, mid_reach, _) = reload_pose(0.11);
        assert!(
            mid_reach.x < -0.015,
            "expected outward clearance arc: {mid_reach}"
        );
        assert!(
            mid_reach.y < SUPPORT.y - 0.025,
            "expected downward clearance arc: {mid_reach}"
        );

        for step in 0..=100 {
            let t = step as f32 / 100.0;
            let (_, _, hand, _) = reload_pose(t);
            assert!(
                hand.y <= SUPPORT.y + 1e-5,
                "hand clipped above handguard at t={t}: {hand}"
            );
            assert!(
                hand.x <= 1e-5,
                "hand crossed right through receiver at t={t}: {hand}"
            );
        }
    }
}
