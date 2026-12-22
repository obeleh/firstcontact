use super::*;

pub fn model(assets: &AssetServer, name: &str) -> SceneRoot {
    SceneRoot(assets.load(GltfAssetLabel::Scene(0).from_asset(format!("kit/{name}.glb"))))
}

#[derive(Component)]
pub enum ViewPart {
    Magazine,
    Hand,
    Sleeve,
}

const SUPPORT: Vec3 = Vec3::new(0., -0.086, -0.535);
const GRIP: Vec3 = Vec3::new(0., -0.134, -0.284);
const MAG: Vec3 = Vec3::new(0., -0.121, -0.404);

fn segment(start: Vec3, end: Vec3) -> Transform {
    let axis = end - start;
    Transform::from_translation(start.lerp(end, 0.53))
        .with_rotation(Quat::from_rotation_arc(Vec3::Y, axis.normalize_or(Vec3::Y)))
        .with_scale(vec3(1., axis.length() / 0.34, 1.))
}
fn forearm(hand: Vec3, side: f32) -> Transform {
    segment(
        vec3(side * 0.215, -0.25, -0.1),
        hand + vec3(side * 0.07, -0.04, 0.06),
    )
}
pub fn view(gun: &mut ChildSpawnerCommands, assets: &AssetServer) {
    gun.spawn(model(assets, "rifle"));
    gun.spawn((
        model(assets, "magazine"),
        ViewPart::Magazine,
        Transform::from_translation(MAG),
    ));
    gun.spawn((
        model(assets, "support"),
        ViewPart::Hand,
        Transform::from_translation(SUPPORT),
    ));
    gun.spawn((
        model(assets, "sleeve"),
        ViewPart::Sleeve,
        forearm(SUPPORT, -1.),
    ));
    gun.spawn((model(assets, "grip"), Transform::from_translation(GRIP)));
    gun.spawn((model(assets, "sleeve"), forearm(GRIP, 1.)));
}
fn smooth(x: f32) -> f32 {
    let u = x.clamp(0., 1.);
    u * u * (3. - 2. * u)
}
pub fn animate(
    p: Res<Player>,
    mut parts: Query<(&ViewPart, &mut Transform)>,
    mut flash: Single<&mut Visibility, With<scene::Flash>>,
) {
    let t = (1. - p.reload / 1.5).clamp(0., 1.);
    let reach = smooth(t / 0.22) * smooth((1. - t) / 0.23);
    let pull = smooth((t - 0.22) / 0.22) * smooth((0.77 - t) / 0.23);
    let mag = MAG + vec3(-0.06, -0.22, 0.035) * pull;
    let hand = SUPPORT.lerp(mag - Vec3::Y * 0.055, reach);
    for (part, mut pose) in &mut parts {
        *pose =
            match part {
                ViewPart::Magazine => Transform::from_translation(mag)
                    .with_rotation(Quat::from_rotation_x(-0.28 * pull)),
                ViewPart::Hand => Transform::from_translation(hand)
                    .with_rotation(Quat::from_rotation_x(1.25 * reach)),
                ViewPart::Sleeve => forearm(hand, -1.),
            };
    }
    **flash = if p.flash > 0.034 {
        Visibility::Visible
    } else {
        Visibility::Hidden
    };
}

#[derive(Component)]
pub struct Remote {
    id: u64,
    height: f32,
    stride: f32,
    movement: Vec3,
}
#[derive(Component)]
pub enum Joint {
    Chest,
    Arms,
    Thigh(f32),
    Shin(f32),
}

pub fn soldier(body: &mut ChildSpawnerCommands, assets: &AssetServer) {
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
            Transform::from_xyz(sign * 0.115, 0.855, 0.),
        ));
        body.spawn((
            Joint::Shin(sign),
            model(assets, "shin"),
            Transform::from_xyz(sign * 0.115, 0.46, 0.),
        ));
    }
    body.spawn((
        Joint::Chest,
        model(assets, "torso"),
        Transform::from_xyz(0., 0.855, 0.),
    ));
    body.spawn((
        Joint::Arms,
        Transform::from_xyz(0., 0.855, 0.),
        Visibility::default(),
    ))
    .with_children(|upper| {
        let rifle = vec3(0.123, 0.52, 0.02);
        upper.spawn((model(assets, "rifle"), Transform::from_translation(rifle)));
        upper.spawn((
            model(assets, "magazine"),
            Transform::from_translation(rifle + MAG),
        ));
        for (side, grasp, name) in [(-1., SUPPORT, "support"), (1., GRIP, "grip")] {
            let shoulder = vec3(side * 0.208, 0.446, -0.015);
            let elbow = vec3(side * 0.238, 0.214, -0.21);
            let hand = rifle + grasp;
            upper.spawn((model(assets, name), Transform::from_translation(hand)));
            upper.spawn((model(assets, "upper-arm"), segment(shoulder, elbow)));
            upper.spawn((
                model(assets, "sleeve"),
                segment(elbow, hand + vec3(side * 0.07, -0.04, 0.06)),
            ));
        }
    });
}

pub fn remotes(
    link: Option<Res<net::Client>>,
    mut commands: Commands,
    mut existing: Query<(Entity, &mut Remote, &mut Transform, &Children)>,
    mut joints: Query<(&Joint, &mut Transform), Without<Remote>>,
    assets: Res<AssetServer>,
    time: Res<Time>,
) {
    let Some(link) = link else { return };
    let blend = 1. - (-time.delta_secs() * 20.).exp();
    for (entity, mut actor, mut root, children) in &mut existing {
        let Some(pose) = link.others.iter().find(|p| p.id == actor.id) else {
            commands.entity(entity).despawn();
            continue;
        };
        let delta = (pose.feet - root.translation) * blend;
        root.translation += delta;
        root.rotation = root.rotation.slerp(Quat::from_rotation_y(pose.yaw), blend);
        actor.height += (pose.height - actor.height) * blend;
        let local = root.rotation.inverse() * delta;
        let distance = local.xz().length();
        actor.stride += distance * 4.8;
        let velocity = local / time.delta_secs().max(0.001);
        actor.movement = actor
            .movement
            .lerp(velocity.clamp_length_max(3.) / 3., blend);
        let crouch = ((1.75 - actor.height) / 0.5).clamp(0., 1.);
        let prone = smooth((1.25 - actor.height) / 0.57);
        let hip = 0.855 - 0.33 * crouch - 0.335 * prone;
        let lean = 0.08 + 0.38 * crouch + 0.98 * prone;
        let shift = pose.lean * 0.24;
        let pelvis = vec3(shift, hip, 0.);
        let roll = Quat::from_rotation_z(-1.16 * pose.lean);
        let torso = roll * Quat::from_rotation_x(-lean);
        for child in children.iter() {
            let Ok((joint, mut transform)) = joints.get_mut(child) else {
                continue;
            };
            let side = match *joint {
                Joint::Arms => {
                    // Follow the shoulder while keeping the rifle level under torso lean.
                    let pivot = vec3(0., 0.446, -0.015);
                    transform.translation = pelvis + torso * pivot - roll * pivot;
                    transform.rotation = roll;
                    continue;
                }
                Joint::Chest => {
                    *transform = Transform::from_translation(pelvis).with_rotation(torso);
                    continue;
                }
                Joint::Thigh(s) | Joint::Shin(s) => s,
            };
            let phase = actor.stride.sin() * side;
            let lift = (actor.stride.cos() * side).max(0.) * actor.movement.length();
            let start = pelvis + Vec3::X * side * 0.103;
            let foot = vec3(
                side * (0.14 + 0.08 * prone),
                0.066 + lift * 0.11,
                0.72 * prone,
            ) + actor.movement * phase * 0.205;
            // Bend each knee toward the front of the body while preserving leg length.
            let line = foot - start;
            let bend = Vec3::NEG_Z
                .lerp(Vec3::NEG_Y, prone)
                .reject_from_normalized(line.normalize())
                .normalize_or_zero();
            let knee = start.lerp(foot, 0.5)
                + bend
                    * (0.4f32.powi(2) - line.length_squared() * 0.25)
                        .max(0.)
                        .sqrt();
            let (a, b) = if matches!(joint, Joint::Thigh(_)) {
                (start, knee)
            } else {
                (knee, foot)
            };
            *transform = Transform::from_translation(a)
                .with_rotation(Quat::from_rotation_arc(Vec3::NEG_Y, (b - a).normalize()));
        }
    }
    for pose in &link.others {
        if existing.iter().any(|(_, actor, _, _)| actor.id == pose.id) {
            continue;
        }
        commands
            .spawn((
                Remote {
                    id: pose.id,
                    height: pose.height,
                    stride: 0.,
                    movement: Vec3::ZERO,
                },
                Transform::from_translation(pose.feet)
                    .with_rotation(Quat::from_rotation_y(pose.yaw)),
                Visibility::default(),
            ))
            .with_children(|body| soldier(body, &assets));
    }
}
