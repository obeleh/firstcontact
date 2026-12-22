//! Confirmed opponent wound marks and subtle, non-stacking hit flinch (Issue #52).
//!
//! Each confirmed bullet strike (`shot.strike.is_some()`) attaches a small dark
//! crimson mark as a child of the hit `kit::Joint` in joint-local coordinates so
//! it tracks walking, leaning, stance changes, crawling and death collapses
//! automatically, and clears cleanly on respawn or offline reset.

use super::*;
use crate::injury::Region;
use std::collections::HashMap;

pub const MAX_WOUNDS_PER_ACTOR: usize = 16;
pub const FLINCH_DURATION: f32 = 0.16;
pub const FLINCH_COOLDOWN: f32 = 0.14;
pub const BODY_IMPACT_COOLDOWN: f32 = 0.11;

#[derive(Resource, Clone)]
pub struct WoundAssets {
    pub mesh: Handle<Mesh>,
    pub material: Handle<StandardMaterial>,
}

#[derive(Component)]
pub struct WoundMark {
    pub owner: WoundOwner,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum WoundOwner {
    Remote(u64),
    Dummy(usize),
}

#[derive(Clone, Copy, Debug)]
pub struct PendingWound {
    pub victim: Option<u64>,
    pub region: Region,
    pub world_point: Vec3,
    pub shot_dir: Vec3,
}

#[derive(Clone, Copy, Debug)]
pub struct FlinchState {
    pub region: Region,
    pub elapsed: f32,
    pub last_trigger: f32,
}

impl FlinchState {
    /// Subtle damped pitch/roll reaction (`<= 0.075 rad`) that never stacks into
    /// continuous twitching during bursts.
    pub fn angle(&self) -> f32 {
        if self.elapsed >= FLINCH_DURATION {
            return 0.;
        }
        let u = (self.elapsed / FLINCH_DURATION).clamp(0., 1.);
        0.075 * (u * std::f32::consts::PI).sin() * (-u * 2.2).exp()
    }
}

#[derive(Resource, Default)]
pub struct WoundQueue {
    pub pending: Vec<PendingWound>,
    pub flinches: HashMap<u64, FlinchState>,
    pub last_body_audio: f32,
}

impl WoundQueue {
    pub fn record_confirmed_strike(
        &mut self,
        victim: Option<u64>,
        shot: &Shot,
        now: f32,
    ) {
        let Some(strike) = shot.strike else {
            return;
        };
        let shot_dir = (shot.end - shot.muzzle).normalize_or_zero();
        self.pending.push(PendingWound {
            victim,
            region: strike.region,
            world_point: shot.end,
            shot_dir,
        });
        if let Some(id) = victim
            && strike.remaining > 0
        {
            let can_flinch = self
                .flinches
                .get(&id)
                .is_none_or(|f| now - f.last_trigger >= FLINCH_COOLDOWN);
            if can_flinch {
                self.flinches.insert(
                    id,
                    FlinchState {
                        region: strike.region,
                        elapsed: 0.,
                        last_trigger: now,
                    },
                );
            }
        }
    }

    pub fn allow_body_audio(&mut self, now: f32) -> bool {
        if now - self.last_body_audio >= BODY_IMPACT_COOLDOWN || self.last_body_audio == 0. {
            self.last_body_audio = now;
            true
        } else {
            false
        }
    }

    pub fn step_flinches(&mut self, dt: f32) {
        for f in self.flinches.values_mut() {
            f.elapsed = (f.elapsed + dt.max(0.)).min(FLINCH_DURATION);
        }
    }

    pub fn flinch_for(&self, id: u64, joint: &kit::Joint) -> Quat {
        let Some(f) = self.flinches.get(&id) else {
            return Quat::IDENTITY;
        };
        let a = f.angle();
        if a <= 1e-4 {
            return Quat::IDENTITY;
        }
        match (f.region, joint) {
            (Region::Head | Region::Chest | Region::Abdomen | Region::Pelvis, kit::Joint::Chest) => {
                Quat::from_rotation_x(a)
            }
            (Region::UpperArm | Region::Forearm, kit::Joint::Arms) => {
                Quat::from_rotation_z(a * 0.9)
            }
            (Region::Thigh | Region::Shin, kit::Joint::Chest) => Quat::from_rotation_x(a * 0.6),
            _ => Quat::IDENTITY,
        }
    }

    pub fn clear_remote(&mut self, id: u64) {
        self.flinches.remove(&id);
    }
}

pub fn init_assets(
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
) -> WoundAssets {
    let mesh = meshes.add(Sphere::new(0.032).mesh().uv(10, 8));
    let material = materials.add(StandardMaterial {
        base_color: scene::color(0x5a0d0b),
        perceptual_roughness: 0.72,
        metallic: 0.,
        ..default()
    });
    WoundAssets { mesh, material }
}

pub fn joint_matches_region(joint: &kit::Joint, region: Region) -> bool {
    match region {
        Region::Head | Region::Chest | Region::Abdomen | Region::Pelvis => {
            matches!(joint, kit::Joint::Chest)
        }
        Region::UpperArm | Region::Forearm => matches!(joint, kit::Joint::Arms),
        Region::Thigh => matches!(joint, kit::Joint::Thigh(_)),
        Region::Shin => matches!(joint, kit::Joint::Shin(_)),
    }
}

pub fn despawn_owner_marks(
    commands: &mut Commands,
    owner: WoundOwner,
    marks: &Query<(Entity, &WoundMark)>,
) {
    for (entity, mark) in marks.iter() {
        if mark.owner == owner {
            commands.entity(entity).despawn();
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn attach_marks(
    mut commands: Commands,
    time: Res<Time>,
    assets: Res<WoundAssets>,
    mut queue: ResMut<WoundQueue>,
    remotes: Query<(&kit::Remote, &Children)>,
    dummies: Query<(&kit::Dummy, &GlobalTransform, &Children)>,
    joints: Query<(&kit::Joint, &GlobalTransform)>,
    existing_marks: Query<(Entity, &WoundMark)>,
) {
    queue.step_flinches(time.delta_secs());
    if queue.pending.is_empty() {
        return;
    }
    let pending: Vec<_> = queue.pending.drain(..).collect();
    for hit in pending {
        let target: Option<(WoundOwner, &Children)> = if let Some(id) = hit.victim {
            remotes
                .iter()
                .find(|(r, _)| r.id() == id)
                .map(|(_, children)| (WoundOwner::Remote(id), children))
        } else {
            dummies
                .iter()
                .min_by(|(_, a, _), (_, b, _)| {
                    a.translation()
                        .distance_squared(hit.world_point)
                        .total_cmp(&b.translation().distance_squared(hit.world_point))
                })
                .filter(|(_, gt, _)| gt.translation().distance(hit.world_point) < 2.2)
                .map(|(d, _, children)| (WoundOwner::Dummy(d.index()), children))
        };
        let Some((owner, children)) = target else {
            continue;
        };

        // Pick the closest matching Joint (disambiguating left/right Thigh & Shin).
        let best_joint = children
            .iter()
            .filter_map(|child| {
                let (joint, gt) = joints.get(child).ok()?;
                if !joint_matches_region(joint, hit.region) {
                    return None;
                }
                let dist_sq = gt.translation().distance_squared(hit.world_point);
                Some((child, gt, dist_sq))
            })
            .min_by(|a, b| a.2.total_cmp(&b.2));

        let Some((joint_entity, joint_gt, _)) = best_joint else {
            continue;
        };

        // Bound marks per character so bursts never leak entities.
        let count = existing_marks.iter().filter(|(_, m)| m.owner == owner).count();
        if count >= MAX_WOUNDS_PER_ACTOR {
            continue;
        }

        let inv = joint_gt.affine().inverse();
        let mut local_pos = inv.transform_point3(hit.world_point);
        // Nudge slightly toward the incoming shot direction so the mark rests flush
        // on clothing/skin without z-fighting inside the mesh.
        let local_out = inv.transform_vector3(-hit.shot_dir).normalize_or_zero();
        local_pos += local_out * 0.008;

        let mark = commands
            .spawn((
                WoundMark { owner },
                Mesh3d(assets.mesh.clone()),
                MeshMaterial3d(assets.material.clone()),
                Transform::from_translation(local_pos).with_scale(vec3(1.0, 1.0, 0.45)),
                bevy::light::NotShadowCaster,
            ))
            .id();
        commands.entity(joint_entity).add_child(mark);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::injury::Strike;

    #[test]
    fn misses_and_cover_hits_leave_no_wound_marks_and_bursts_do_not_stack_flinch_or_audio() {
        let mut queue = WoundQueue::default();
        let miss = Shot {
            strike: None,
            eye: Vec3::ZERO,
            aim: Vec3::NEG_Z * 10.,
            end: Vec3::NEG_Z * 10.,
            muzzle: Vec3::NEG_Z * 0.8,
            hit: None,
            entry: None,
        };
        queue.record_confirmed_strike(Some(2), &miss, 1.0);
        assert!(queue.pending.is_empty());
        assert!(queue.flinches.is_empty());

        // First confirmed burst round triggers mark, subtle flinch, and soft audio.
        let hit = Shot {
            strike: Some(Strike {
                region: Region::Chest,
                damage: 85,
                remaining: 15,
                count: 1,
            }),
            eye: Vec3::ZERO,
            aim: vec3(0., 1.2, -10.),
            end: vec3(0., 1.2, -10.),
            muzzle: vec3(0., 1.2, -0.8),
            hit: None,
            entry: None,
        };
        queue.record_confirmed_strike(Some(2), &hit, 1.0);
        assert_eq!(queue.pending.len(), 1);
        assert!(queue.allow_body_audio(1.0));

        // Second round 0.05s later (inside cooldown) adds mark but does NOT re-trigger
        // twitchy flinch or stack audio.
        queue.step_flinches(0.05);
        queue.record_confirmed_strike(Some(2), &hit, 1.05);
        assert_eq!(queue.pending.len(), 2);
        assert!(!queue.allow_body_audio(1.05));
        assert!((queue.flinches[&2].last_trigger - 1.0).abs() < 1e-5);
        assert!(queue.flinches[&2].angle() <= 0.08);

        // After cooldown expires, audio and flinch are allowed again cleanly.
        assert!(queue.allow_body_audio(1.20));
    }

    #[test]
    fn joint_region_mapping_covers_every_body_region() {
        assert!(joint_matches_region(&kit::Joint::Chest, Region::Head));
        assert!(joint_matches_region(&kit::Joint::Chest, Region::Chest));
        assert!(joint_matches_region(&kit::Joint::Chest, Region::Abdomen));
        assert!(joint_matches_region(&kit::Joint::Chest, Region::Pelvis));
        assert!(joint_matches_region(&kit::Joint::Arms, Region::UpperArm));
        assert!(joint_matches_region(&kit::Joint::Arms, Region::Forearm));
        assert!(joint_matches_region(&kit::Joint::Thigh(1.), Region::Thigh));
        assert!(joint_matches_region(&kit::Joint::Shin(-1.), Region::Shin));
        assert!(!joint_matches_region(&kit::Joint::Chest, Region::Shin));
    }
}
