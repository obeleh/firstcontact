//! Offline parade telemetry. No extra schedule edges between game systems:
//! collect the values they actually used and join by entity in Last.
use super::{
    dev_shot::{RECORDING_RATE, Shots},
    kit,
};
use crate::{injury, net, skeleton as sk};
use bevy::{mesh::morph::MorphWeights, prelude::*};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, HashMap},
    fs::File,
    io::{BufWriter, Write},
    path::PathBuf,
    sync::{Mutex, OnceLock},
};

#[path = "trace_agreement.rs"]
mod agreement;
#[path = "trace_sequence.rs"]
pub(super) mod sequence;

pub(super) type Pose = BTreeMap<&'static str, (Vec3, Option<Quat>)>;
pub(super) fn point(t: Transform) -> (Vec3, Option<Quat>) {
    (t.translation, Some(t.rotation))
}

struct Skin {
    veteran: bool,
    drivers: sk::Drivers,
    bones: [Transform; sk::BONES.len()],
}

#[derive(Default)]
struct Frame {
    parade: Vec<net::Pose>,
    clock: u32,
    cue: sequence::Cue,
    before_hit: HashMap<u64, injury::Figure>,
    solved: HashMap<Entity, Skin>,
    eyes: HashMap<u64, [Value; 2]>,
    eye_children: Vec<(u64, Entity, Quat)>,
    weights: HashMap<u64, Vec<f32>>,
    projection: HashMap<usize, [Pose; 2]>,
}

// The same explicit opt-in at build and capture time lets the optimiser
// remove even the guard from ordinary release builds.
const COMPILED: bool = option_env!("FC_ANIMATION_TRACE").is_some();
static SAMPLE: OnceLock<Mutex<Frame>> = OnceLock::new();

#[inline]
fn sample(f: impl FnOnce(&mut Frame)) {
    if COMPILED && let Some(data) = SAMPLE.get() {
        f(&mut data.lock().unwrap());
    }
}

#[inline]
pub(super) fn parade(shots: Option<&Shots>, parade: Option<&[net::Pose]>) {
    sample(|s| {
        if let (Some(shots), Some(poses)) = (shots, parade) {
            s.parade.extend_from_slice(poses);
            s.clock = shots.progress().1;
        }
    });
}

#[inline]
pub(super) fn bones(
    entity: Entity,
    veteran: bool,
    d: &sk::Drivers,
    b: &[Transform; sk::BONES.len()],
) {
    sample(|s| {
        s.solved.insert(
            entity,
            Skin {
                veteran,
                drivers: *d,
                bones: *b,
            },
        );
    });
}

#[inline]
pub(super) fn eye(id: u64, aim: Vec2, eye: &Transform, parent: Entity) {
    sample(|s| {
        // A named glTF mesh primitive can match the eye query as well
        // as its parent node. Preserve the rotation on both, in order.
        if eye.translation == Vec3::ZERO {
            s.eye_children.push((id, parent, eye.rotation));
            return;
        }
        let i = usize::from(eye.translation.x > 0.);
        let target = Quat::from_rotation_y(-aim.x) * Quat::from_rotation_x(aim.y);
        s.eyes.entry(id).or_default()[i] = json!({
            "origin": eye.translation, "target": target * Vec3::NEG_Z,
            "node": eye.rotation * Vec3::NEG_Z, "direction": eye.rotation * Vec3::NEG_Z
        });
    });
}

#[inline]
pub(super) fn face(id: u64, weights: &[f32]) {
    sample(|s| {
        s.weights.insert(id, weights.to_vec());
    });
}

#[inline]
pub(super) fn projection(key: usize, corrected: bool, pose: impl FnOnce() -> Pose) {
    sample(|s| s.projection.entry(key).or_default()[usize::from(corrected)] = pose());
}

#[derive(Resource)]
struct Output {
    file: BufWriter<File>,
    frames: u32,
    intent: BTreeMap<&'static str, String>,
    held: HashMap<Entity, Skin>,
}

pub(super) fn install(app: &mut App) {
    if !COMPILED
        || std::env::var("FC_ANIMATION_TRACE").as_deref() != Ok("1")
        || std::env::var_os("FC_SHOT_GAIT").is_none()
        || std::env::var_os("FC_SHOT_TIMING_ONLY").is_some()
    {
        return;
    }
    let frames = std::env::var("FC_SHOT_FRAMES").unwrap().parse().unwrap();
    if frames == 0 {
        return;
    }
    let dir = std::env::var_os("FC_SHOT_DIR").map_or_else(|| PathBuf::from("."), PathBuf::from);
    std::fs::create_dir_all(&dir).expect("create animation trace directory");
    let file = File::create(dir.join("trace.jsonl")).expect("create animation trace");
    assert!(SAMPLE.set(Mutex::default()).is_ok());
    sequence::install(app);
    app.insert_resource(Output {
        file: BufWriter::new(file),
        frames,
        intent: [
            "FC_SHOT_GAIT",
            "FC_TRACE_AGREEMENT",
            "FC_PARADE_PLAN",
            "FC_PARADE_STANCE",
            "FC_PARADE_SEQUENCE",
            "FC_PARADE_LIMP",
            "FC_PARADE_FLINCH",
            "FC_PARADE_GROUND",
            "FC_PARADE_SPIN",
            "FC_PARADE_TURN",
            "FC_PARADE_ADS",
            "FC_PARADE_DEATH",
            "FC_PARADE_FALL",
        ]
        .into_iter()
        .filter_map(|k| Some((k, std::env::var(k).ok()?)))
        .collect(),
        held: default(),
    })
    .add_systems(Last, write_frame);
}

// A pole or position target has no pre-solve orientation. Leave it null.
fn drivers(root: Transform, d: &sk::Drivers) -> Pose {
    let pos = |p| (root.transform_point(p), None);
    let at = |p, q| point(root * Transform::from_translation(p).with_rotation(q));
    let wrist = |i: usize, side| at(sk::wrist(side, d.held[i], d.hands[i]), d.hands[i]);
    Pose::from([
        ("chest", point(root * d.chest)),
        (
            "pelvis",
            at(d.chest.translation, d.pelvis * d.chest.rotation),
        ),
        (
            "neck",
            point(
                // NECK01 starts on the chest. Only its direction follows the head.
                root * d.chest
                    * Transform::from_translation(sk::BONES[sk::NECK01].head - sk::PELVIS),
            ),
        ),
        ("hip.L", pos(d.hips[0])),
        ("hip.R", pos(d.hips[1])),
        ("knee.L", pos(d.knees[0])),
        ("knee.R", pos(d.knees[1])),
        ("ankle.L", at(d.ankles[0], d.feet[0])),
        ("ankle.R", at(d.ankles[1], d.feet[1])),
        ("shoulder.L", pos(d.shoulders[0])),
        ("shoulder.R", pos(d.shoulders[1])),
        ("elbow.L", pos(d.elbows[0])),
        ("elbow.R", pos(d.elbows[1])),
        ("wrist.L", wrist(0, -1.)),
        ("wrist.R", wrist(1, 1.)),
    ])
}

fn solved(root: Transform, b: &[Transform]) -> Pose {
    use sk::*;
    let at = |j: usize| point(root * b[j]);
    // Map skin bone origins back to the same pivots as the rigid bodies.
    let pivot = |j: usize| point(root * b[j] * Transform::from_translation(PELVIS - BONES[j].head));
    Pose::from([
        ("chest", pivot(SPINE01)),
        ("pelvis", pivot(ROOT)),
        ("neck", at(NECK01)),
        ("hip.L", at(UPPERLEG01_L)),
        ("hip.R", at(UPPERLEG01_R)),
        ("knee.L", at(LOWERLEG01_L)),
        ("knee.R", at(LOWERLEG01_R)),
        ("ankle.L", at(FOOT_L)),
        ("ankle.R", at(FOOT_R)),
        ("shoulder.L", at(UPPERARM01_L)),
        ("shoulder.R", at(UPPERARM01_R)),
        ("elbow.L", at(LOWERARM01_L)),
        ("elbow.R", at(LOWERARM01_R)),
        ("wrist.L", at(WRIST_L)),
        ("wrist.R", at(WRIST_R)),
    ])
}

fn sole(boot: Transform, flex: f32) -> [Vec3; 3] {
    let ball = injury::BOOT_BALL;
    [
        ball.with_z(0.06),
        ball,
        ball + Quat::from_rotation_x(flex) * Vec3::NEG_Z * 0.107,
    ]
    .map(|p| boot.transform_point(p))
}

type Parts<'w, 's> = Query<
    'w,
    's,
    (
        &'static kit::Joint,
        &'static Transform,
        Option<&'static Children>,
        Option<&'static MorphWeights>,
    ),
>;
type Arms<'w, 's> = Query<'w, 's, (&'static kit::ArmJoint, &'static Transform)>;

fn contacts(
    root: Transform,
    children: &Children,
    parts: &Parts,
    arms: &Arms,
    p: &net::Pose,
    skin: Option<&Skin>,
    map: Option<&crate::sim::Range>,
) -> Value {
    let mut feet = [None; 2];
    let mut boot = [None, None];
    let mut prop = None;
    for child in children.iter() {
        let Ok((joint, t, sub, weights)) = parts.get(child) else {
            continue;
        };
        match *joint {
            kit::Joint::Boot(side) => {
                let flex = weights
                    .and_then(|m| m.weights().first())
                    .copied()
                    .unwrap_or(0.);
                boot[usize::from(side > 0.)] =
                    Some((point(*t), weights.map(|m| m.weights().to_vec())));
                feet[usize::from(side > 0.)] = Some(sole(root * *t, flex));
            }
            kit::Joint::Arms => {
                for a in sub.into_iter().flat_map(|c| c.iter()) {
                    let Ok((part, at)) = arms.get(a) else {
                        continue;
                    };
                    let anchor = match part {
                        kit::ArmJoint::Rifle if !p.glasses && !p.rocket => injury::RIFLE,
                        kit::ArmJoint::Binoculars if p.glasses && p.alive() => Vec3::ZERO,
                        _ => continue,
                    };
                    prop = Some(*t * *at * Transform::from_translation(anchor));
                }
            }
            _ => {}
        }
    }
    let residuals = skin.zip(prop).map(|(s, prop)| {
        let local = |v: Vec3| prop.rotation.inverse() * (v - prop.translation);
        let palm = |j: usize, side| {
            let at = s.bones[j];
            local(at.translation - sk::wrist(side, Vec3::ZERO, at.rotation))
        };
        let hands = [palm(sk::WRIST_L, -1.), palm(sk::WRIST_R, 1.)];
        if p.glasses {
            let gap = [0, 1].map(|i| {
                let v = hands[i];
                v.distance(vec3([-0.034, 0.034][i], 0., v.z.clamp(-0.125, -0.025))) - 0.034
            });
            return json!({"hands": hands, "barrel": gap});
        }
        let d = &s.drivers;
        let prone = fc_server::rewind::body(p).figure.prone;
        let support = injury::CARRY_SUPPORT.lerp(injury::PRONE_SUPPORT, prone);
        let eye = local(d.head.transform_point(vec3(0.032, 0.65, -0.125)));
        let sight = vec3(0., 0.01, -0.274 + 0.078 + 0.020 * prone);
        // Translation from the nominal aimed butt location, in chest axes.
        let pocket = d.chest.transform_point(injury::RIFLE + injury::AIM_RAISE);
        json!({"hands": hands, "grip": [hands[0].distance(support), hands[1].distance(injury::PALM)],
               "stock": pocket.distance(prop.translation), "cheek": eye.distance(sight)})
    });
    let ground = map.map(|map| {
        feet.map(|foot| {
            foot.map(|points| {
                points.map(|p| {
                    map.ray(p + Vec3::Y * 2., Vec3::NEG_Y, 5.)
                        .map(|hit| hit.point.y)
                })
            })
        })
    });
    json!({"feet":feet,"boot":boot,"ground":ground,"prop":prop.map(|t| point(root*t)), "residuals":residuals})
}

fn image(shot: usize, frame: u32, settle: u32, frames: u32) -> Option<String> {
    if frame == 0 || frame > settle || settle - frame >= frames {
        return None;
    }
    Some(if frame == settle {
        format!("shot-{shot}.png")
    } else {
        format!("shot-{shot}-{frame:04}.png")
    })
}

#[allow(clippy::too_many_arguments)]
fn write_frame(
    shots: Res<Shots>,
    mut out: ResMut<Output>,
    map: Res<crate::sim::Range>,
    wounds: Res<super::wounds::WoundQueue>,
    fixed: Res<Time<Fixed>>,
    camera: Query<(&GlobalTransform, &Projection), With<Camera3d>>,
    actors: Query<(Entity, &kit::Remote, &Transform, &Children)>,
    (parts, arms): (Parts, Arms),
    eye_nodes: Query<&Transform, With<super::skin::Eye>>,
) {
    let mut s = std::mem::take(&mut *SAMPLE.get().unwrap().lock().unwrap());

    for (id, parent, child) in s.eye_children {
        if let Ok(node) = eye_nodes.get(parent)
            && let Some(eyes) = s.eyes.get_mut(&id)
        {
            let eye = &mut eyes[usize::from(node.translation.x > 0.)];
            if !eye.is_null() {
                eye["child"] = json!(child);
                eye["direction"] = json!(node.rotation * child * Vec3::NEG_Z);
            }
        }
    }
    let (shot, frame, settle) = shots.progress();
    let path = shot.and_then(|n| image(n, frame, settle, out.frames));
    let camera = camera.single().ok().map(|(c, lens)| {
        let fov = match lens {
            Projection::Perspective(l) => Some(l.fov),
            _ => None,
        };
        json!({"pose": point(c.compute_transform()), "fov": fov})
    });
    for (entity, actor, root, children) in &actors {
        let updated = s.solved.contains_key(&entity);
        if let Some(skin) = s.solved.remove(&entity) {
            out.held.insert(entity, skin);
        }
        let Some(ref path) = path else { continue };
        let id = actor.id();
        let Some(p) = s.parade.iter().find(|p| p.id == id) else {
            continue;
        };
        let skin = out.held.get(&entity);
        let physics = actor.collapse.as_ref().and_then(|c| c.trace_pose(*root)).map(|(key,t,pose)| {
            json!({"elapsed":t, "pose":pose, "handoff":s.projection.remove(&key)})
        });
        let target = p.alive().then(|| agreement::target(p, &map));
        let rewind = target.map(|body| {
            let base =
                Transform::from_translation(p.feet).with_rotation(Quat::from_rotation_y(p.yaw));
            agreement::anchors(base, &body.figure)
        });
        let detail = out
            .intent
            .get("FC_TRACE_AGREEMENT")
            .is_some_and(|v| v == "1")
            .then(|| {
                target.zip(skin).map(|(body, skin)| {
                    agreement::detail(p, actor, *root, &map, body, s.before_hit.get(&id), skin)
                })
            })
            .flatten();
        let ground = out.intent.get("FC_PARADE_GROUND").is_some_and(|v| v == "1");
        let [reload, bolt, charge, through] = actor.action_phases();
        let row = json!({
            "version":1,"actor":id,"shot":shot,"frame":frame,"image":path,"fps":RECORDING_RATE,
            "index":out.frames - (settle-frame) - 1,"frames":out.frames,"pose_frame":s.clock,
            "tick":fixed.elapsed().as_nanos()/fixed.timestep().as_nanos(),"camera":camera,
            "intent":out.intent,"root":point(*root),"alive":actor.alive(),"ads":actor.ads(),
            "input":{"feet":p.feet,"yaw":p.yaw,"pitch":p.pitch,"speed":p.speed,"stride":p.stride,
                     "limp":p.limp.bits(),"flinch":wounds.flinches.get(&id).map(|f| f.elapsed),
                     "pistol":p.pistol,"rocket":p.rocket,"ammo":p.ammo,"recoil":p.recoil,"shot":s.cue.shot,
                     "height":p.height,"aim":p.aiming,"glasses":p.glasses,"reload":p.reload},
            "handling":{"reload":reload,"bolt":bolt,"charge":charge,"through":through,
                        "held":actor.grenade_smoke.is_some()},
            "solved":updated,"veteran":skin.map(|v| v.veteran),
            "pre":skin.map(|v|drivers(*root,&v.drivers)), "post":skin.map(|v|solved(*root,&v.bones)),
            "rewind":rewind,"agreement":detail,"physics":physics,"contacts":contacts(*root,children,&parts,&arms,p,skin,ground.then_some(&map)),
            "eyes":s.eyes.get(&id),"weights":s.weights.get(&id)
        });
        writeln!(out.file, "{row}").expect("write animation trace");
    }
    out.file.flush().expect("flush animation trace");
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn trace_includes_terminal_still_once() {
        let paths: Vec<_> = (0..=155).filter_map(|i| image(2, i, 153, 3)).collect();
        assert_eq!(paths, ["shot-2-0151.png", "shot-2-0152.png", "shot-2.png"]);
    }
    #[test]
    fn flex_keeps_the_toe_down_during_heel_lift() {
        let pitch = 0.5;
        let mut boot = Transform::from_rotation(Quat::from_rotation_x(-pitch));
        boot.translation = -(boot.rotation * injury::BOOT_BALL);
        let [heel, ball, toe] = sole(boot, pitch);
        assert!(heel.y > 0.08 && ball.y.abs() < 1e-6 && toe.y.abs() < 1e-6);
    }
}
