use super::*;
use crate::injury::{self, Rig};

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
        let Some(pose) = link.others.iter().find(|p| p.id == actor.id && p.alive) else {
            commands.entity(entity).despawn();
            continue;
        };
        let delta = (pose.feet - root.translation) * blend;
        root.translation += delta;
        root.rotation = root.rotation.slerp(Quat::from_rotation_y(pose.yaw), blend);
        actor.height += (pose.height - actor.height) * blend;
        let rig = Rig::new(actor.height, pose.lean, 0.);
        let movement = (root.rotation.inverse() * pose.speed).clamp_length_max(3.) / 3.;
        for child in children.iter() {
            if let Ok((joint, mut transform)) = joints.get_mut(child) {
                *transform = joint.pose(&rig, pose.stride, movement);
            }
        }
    }
    for pose in link.others.iter().filter(|p| p.alive) {
        if existing.iter().any(|(_, actor, _, _)| actor.id == pose.id) {
            continue;
        }
        commands
            .spawn((
                Remote {
                    id: pose.id,
                    height: pose.height,
                },
                Transform::from_translation(pose.feet)
                    .with_rotation(Quat::from_rotation_y(pose.yaw)),
                Visibility::default(),
            ))
            .with_children(|body| soldier(body, &assets));
    }
}

impl Joint {
    fn pose(&self, rig: &Rig, stride: f32, movement: Vec3) -> Transform {
        match *self {
            Self::Chest => rig.chest,
            Self::Arms => rig.arms,
            Self::Thigh(side) | Self::Shin(side) => {
                let [start, knee, foot] = rig.leg(side, stride, movement);
                let (a, b) = if matches!(self, Self::Thigh(_)) {
                    (start, knee)
                } else {
                    (knee, foot)
                };
                Transform::from_translation(a)
                    .with_rotation(Quat::from_rotation_arc(Vec3::NEG_Y, (b - a).normalize()))
            }
        }
    }
}

#[derive(Component)]
pub struct Dummy {
    index: usize,
    hits: u8,
    elapsed: f32,
}
impl Dummy {
    pub fn new(index: usize) -> Self {
        Self {
            index,
            hits: 0,
            elapsed: 1.,
        }
    }
}

pub fn react(
    map: Res<Range>,
    time: Res<Time>,
    mut figures: Query<(&mut Dummy, &mut Transform, &Children)>,
    mut joints: Query<(&Joint, &mut Transform), Without<Dummy>>,
) {
    for (mut dummy, mut root, children) in &mut figures {
        let health = map.2[dummy.index];
        if dummy.hits != health.hits {
            dummy.hits = health.hits;
            dummy.elapsed = 0.;
        }
        let dt = time.delta_secs();
        dummy.elapsed += dt;
        let fall = if health.hp == 0 {
            smooth(dummy.elapsed / 0.55)
        } else {
            0.
        };
        let flinch = if health.hits > 0 {
            0.11 * (dummy.elapsed * 19.).sin() * (-dummy.elapsed * 8.).exp()
        } else {
            0.
        };
        *root = injury::station(dummy.index);
        root.rotate_local_x(1.57 * fall + flinch);
        root.translation.y += 0.19 * fall;
        let rig = Rig::dummy(health);
        let blend = if health.hits == 0 {
            1.
        } else {
            1. - (-dt * 17.).exp()
        };
        for child in children.iter() {
            if let Ok((joint, mut pose)) = joints.get_mut(child) {
                let goal = joint.pose(&rig, 0., Vec3::ZERO);
                pose.translation = pose.translation.lerp(goal.translation, blend);
                pose.rotation = pose.rotation.slerp(goal.rotation, blend);
            }
        }
    }
}
