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
/// Seconds a blood stain takes to soak out to its full size.
pub const SOAK_SECONDS: f32 = 4.;
/// Side of the soak decal quad, in metres, before scaling by damage.
const SOAK_QUAD: f32 = 0.2;

#[derive(Resource, Clone)]
pub struct WoundAssets {
    pub quad: Handle<Mesh>,
    pub fabric_materials: Vec<Handle<StandardMaterial>>,
    pub skin_materials: Vec<Handle<StandardMaterial>>,
    pub soak_quad: Handle<Mesh>,
    pub soak_materials: Vec<Handle<StandardMaterial>>,
}

/// Blood spreading through the uniform around a fabric wound.
#[derive(Component)]
pub struct Soak {
    pub age: f32,
    /// Scale the stain grows to, set by the wound's damage.
    pub full: f32,
    /// The stain's shape, kept while it grows.
    pub shape: Vec2,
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
    /// Health the wound took; a killing wound counts its full region damage.
    pub damage: u8,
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
    /// Last lethal `(region, shot_dir)` per remote player ID for directional death collapse (#133).
    pub fatal_impacts: HashMap<u64, (Region, Vec3)>,
    pub last_body_audio: f32,
}

impl WoundQueue {
    pub fn record_confirmed_strike(&mut self, victim: Option<u64>, shot: &Shot, now: f32) {
        let Some(strike) = shot.strike else {
            return;
        };
        let shot_dir = (shot.end - shot.muzzle).normalize_or_zero();
        self.pending.push(PendingWound {
            victim,
            region: strike.region,
            world_point: shot.end,
            shot_dir,
            damage: if strike.remaining == 0 {
                strike.damage.max(strike.region.damage())
            } else {
                strike.damage
            },
        });
        if let Some(id) = victim {
            if strike.remaining == 0 {
                self.fatal_impacts.insert(id, (strike.region, shot_dir));
            } else {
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
            (
                Region::Head | Region::Chest | Region::Abdomen | Region::Pelvis,
                kit::Joint::Chest | kit::Joint::Head,
            ) => Quat::from_rotation_x(a),
            (Region::UpperArm | Region::Forearm, kit::Joint::Arms) => {
                Quat::from_rotation_z(a * 0.9)
            }
            (Region::Thigh | Region::Shin, kit::Joint::Chest | kit::Joint::Head) => {
                Quat::from_rotation_x(a * 0.6)
            }
            _ => Quat::IDENTITY,
        }
    }

    pub fn take_fatal_impact(&mut self, id: u64) -> Option<(Region, Vec3)> {
        self.fatal_impacts.remove(&id)
    }

    pub fn clear_remote(&mut self, id: u64) {
        self.flinches.remove(&id);
        self.fatal_impacts.remove(&id);
    }
}

/// Amplitude of the seeded lobe phase offsets. Close to, but deliberately not,
/// PI: every wound decal's shape is derived from this value.
#[expect(
    clippy::approx_constant,
    reason = "a tuning amplitude, not PI; changing it would reshape every wound decal"
)]
const LOBE_PHASE: f32 = 3.14;

/// Procedural `64x64` RGBA8 surface wound decal with irregular feathered edges.
/// `exposed_skin = false` renders a dark torn fabric entry with muted rust/crimson
/// cloth seepage; `exposed_skin = true` renders a tighter, glossier dermal mark.
pub fn build_wound_decal_pixels(size: u32, seed: u32, exposed_skin: bool) -> Vec<u8> {
    let mut data = vec![0u8; (size * size * 4) as usize];
    let half = size as f32 * 0.5;
    let s1 = (seed as f32 * 1.73 + 0.4).sin() * LOBE_PHASE;
    let s2 = (seed as f32 * 2.91 + 1.2).cos() * LOBE_PHASE;
    let s3 = (seed as f32 * 4.17 + 2.1).sin() * LOBE_PHASE;

    for py in 0..size {
        for px in 0..size {
            let nx = (px as f32 + 0.5 - half) / half;
            let ny = (py as f32 + 0.5 - half) / half;
            let r = nx.hypot(ny);
            let ang = ny.atan2(nx);

            // Irregular multi-harmonic lobe modulation so no mark reads as a circle/sphere.
            let irreg = 1.0
                + 0.24 * (ang * 2.0 + s1).sin()
                + 0.17 * (ang * 3.0 + s2).cos()
                + 0.11 * (ang * 5.0 + s3).sin();
            let eff_r = r / irreg.max(0.45);

            // Subtle fine grain for cloth fibers / organic splatter edge.
            let grain = {
                let mut h = px
                    .wrapping_mul(374_761_393)
                    .wrapping_add(py.wrapping_mul(668_265_263))
                    .wrapping_add(seed.wrapping_mul(2_147_483_647));
                h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
                ((h ^ (h >> 16)) & 0xff) as f32 / 255.0
            };

            let (rgb, alpha) = if exposed_skin {
                // Exposed skin: compact deep-crimson puncture + soft narrow bruise/bleed halo.
                let core = (1.0 - (eff_r / 0.28)).clamp(0.0, 1.0);
                let halo = (1.0 - ((eff_r - 0.18) / 0.52).clamp(0.0, 1.0)).powf(1.8);
                let a = (core * 0.96 + halo * (0.42 + 0.18 * grain)).clamp(0.0, 0.95);
                let edge_fade = (1.0 - ((r - 0.72) / 0.26).clamp(0.0, 1.0)).clamp(0.0, 1.0);
                let col = Vec3::new(0.42, 0.05, 0.05).lerp(Vec3::new(0.14, 0.015, 0.015), core);
                (col, a * edge_fade)
            } else {
                // Fabric: small dark irregular cloth tear + muted dark-rust/crimson seepage.
                let tear_r = ((nx * 1.35).hypot(ny * 0.85)) / (1.0 + 0.25 * (ang * 4.0 + s2).sin());
                let tear = (1.0 - (tear_r / 0.24)).clamp(0.0, 1.0);
                let stain = (1.0 - ((eff_r - 0.15) / 0.68).clamp(0.0, 1.0)).powf(1.65);
                let a = (tear * 0.92 + stain * (0.50 + 0.22 * grain)).clamp(0.0, 0.90);
                let edge_fade = (1.0 - ((r - 0.75) / 0.24).clamp(0.0, 1.0)).clamp(0.0, 1.0);
                // Muted cloth stain -> very dark charred/torn cloth interior.
                let stain_col = Vec3::new(0.24, 0.055, 0.045);
                let tear_col = Vec3::new(0.05, 0.025, 0.025);
                let col = stain_col.lerp(tear_col, tear);
                (col, a * edge_fade)
            };

            let idx = ((py * size + px) * 4) as usize;
            data[idx] = (rgb.x.clamp(0.0, 1.0) * 255.0).round() as u8;
            data[idx + 1] = (rgb.y.clamp(0.0, 1.0) * 255.0).round() as u8;
            data[idx + 2] = (rgb.z.clamp(0.0, 1.0) * 255.0).round() as u8;
            data[idx + 3] = (alpha.clamp(0.0, 1.0) * 255.0).round() as u8;
        }
    }
    data
}

fn fibre_noise(i: u32, seed: u32) -> f32 {
    let mut h = i
        .wrapping_mul(2_654_435_761)
        .wrapping_add(seed.wrapping_mul(40_503));
    h = (h ^ (h >> 15)).wrapping_mul(2_246_822_519);
    ((h ^ (h >> 13)) & 0xffff) as f32 / 65_535.
}

/// Procedural RGBA8 decal of blood soaked into woven cloth. The stain wicks
/// unevenly along warp and weft threads, so its edge is ragged along the
/// weave. The centre stays wet and dark, the body a deep maroon, and the
/// rim dries into a darker tide line.
pub fn build_soak_pixels(size: u32, seed: u32) -> Vec<u8> {
    let mut data = vec![0u8; (size * size * 4) as usize];
    let half = size as f32 * 0.5;
    let phase = |k: f32| (seed as f32 * k + 0.9).sin() * std::f32::consts::PI;
    let (s1, s2, s3) = (phase(1.31), phase(2.77), phase(3.93));
    for py in 0..size {
        for px in 0..size {
            let nx = (px as f32 + 0.5 - half) / half;
            let ny = (py as f32 + 0.5 - half) / half;
            let ang = ny.atan2(nx);
            let lobes = 1.0
                + 0.16 * (ang * 2.0 + s1).sin()
                + 0.10 * (ang * 3.0 + s2).cos()
                + 0.06 * (ang * 7.0 + s3).sin();
            // Threads along each row and column draw blood further or less far.
            let wick = 0.09 * (fibre_noise(py, seed) + fibre_noise(px + 977, seed) - 1.0);
            let reach = nx.hypot(ny) / (0.86 * lobes.max(0.5)) + wick;
            let body = (1.0 - reach).clamp(0.0, 1.0);
            let tide = (-((reach - 0.9) / 0.07).powi(2)).exp();
            let alpha = (body.powf(0.35) * 0.86 + tide * 0.12).clamp(0.0, 0.9)
                * (1.0 - ((reach - 0.97) / 0.06).clamp(0.0, 1.0));
            let wet = (1.0 - reach / 0.35).clamp(0.0, 1.0);
            let col = Vec3::new(0.34, 0.045, 0.04)
                .lerp(Vec3::new(0.17, 0.018, 0.018), wet)
                .lerp(Vec3::new(0.15, 0.03, 0.025), tide * 0.8);
            let idx = ((py * size + px) * 4) as usize;
            for (k, c) in [col.x, col.y, col.z, alpha].into_iter().enumerate() {
                data[idx + k] = (c.clamp(0.0, 1.0) * 255.0).round() as u8;
            }
        }
    }
    data
}

/// Full scale of the soak for a wound of `damage` health: a light arm wound
/// stains a palm-sized patch, a chest wound most of a hand span.
pub fn soak_full_scale(damage: u8) -> f32 {
    0.45 + 0.6 * (f32::from(damage) / 85.).min(1.25)
}

/// Share of its full size a soak reaches `age` seconds after the hit. Blood
/// spreads fast at first, then slows as the cloth saturates.
pub fn soak_progress(age: f32) -> f32 {
    let t = (age / SOAK_SECONDS).clamp(0., 1.);
    0.25 + 0.75 * (1. - (1. - t).powi(3))
}

pub fn init_assets(
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    images: &mut Assets<Image>,
) -> WoundAssets {
    use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
    let quad = meshes.add(Rectangle::new(0.085, 0.085));
    let mut make_mat = |seed: u32, exposed_skin: bool| {
        let pixels = build_wound_decal_pixels(64, seed, exposed_skin);
        let tex = images.add(Image::new(
            Extent3d {
                width: 64,
                height: 64,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            pixels,
            TextureFormat::Rgba8UnormSrgb,
            default(),
        ));
        materials.add(StandardMaterial {
            base_color: Color::WHITE,
            base_color_texture: Some(tex),
            alpha_mode: AlphaMode::Blend,
            perceptual_roughness: if exposed_skin { 0.42 } else { 0.94 },
            metallic: 0.,
            cull_mode: None,
            depth_bias: 2.0,
            ..default()
        })
    };
    let fabric_materials = (0..3).map(|i| make_mat(i + 1, false)).collect();
    let skin_materials = (0..2).map(|i| make_mat(i + 11, true)).collect();
    let soak_materials = (0..4)
        .map(|seed| {
            let tex = images.add(Image::new(
                Extent3d {
                    width: 96,
                    height: 96,
                    depth_or_array_layers: 1,
                },
                TextureDimension::D2,
                build_soak_pixels(96, seed + 21),
                TextureFormat::Rgba8UnormSrgb,
                default(),
            ));
            materials.add(StandardMaterial {
                base_color: Color::WHITE,
                base_color_texture: Some(tex),
                alpha_mode: AlphaMode::Blend,
                perceptual_roughness: 0.97,
                metallic: 0.,
                cull_mode: None,
                // Below the tear decal, which draws over the stain.
                depth_bias: 1.0,
                ..default()
            })
        })
        .collect();
    WoundAssets {
        quad,
        fabric_materials,
        skin_materials,
        soak_quad: meshes.add(Rectangle::new(SOAK_QUAD, SOAK_QUAD)),
        soak_materials,
    }
}

pub fn wound_surface_transform(
    local_pos: Vec3,
    local_out: Vec3,
    region: Region,
    variation_idx: usize,
) -> Transform {
    let normal = local_out.normalize_or(Vec3::Z);
    // Keep decal flush (2.5 mm) so it never floats or protrudes like a sphere.
    let pos = local_pos + normal * 0.0025;
    let seed = variation_idx as f32 * 2.39996 + 0.7;
    let roll = seed % std::f32::consts::TAU;
    let base_scale = if region == Region::Head { 0.62 } else { 1.0 };
    let sx = base_scale * (0.82 + 0.34 * ((seed * 1.7).sin() * 0.5 + 0.5));
    let sy = base_scale * (0.82 + 0.34 * ((seed * 2.3).cos() * 0.5 + 0.5));
    let align = Quat::from_rotation_arc(Vec3::Z, normal) * Quat::from_rotation_z(roll);
    Transform {
        translation: pos,
        rotation: align,
        scale: vec3(sx, sy, 1.0),
    }
}

pub fn joint_matches_region(joint: &kit::Joint, region: Region) -> bool {
    match region {
        Region::Head => matches!(joint, kit::Joint::Head),
        Region::Chest | Region::Abdomen | Region::Pelvis => {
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
    existing_marks: Query<(Entity, &WoundMark), Without<Soak>>,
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
        let count = existing_marks
            .iter()
            .filter(|(_, m)| m.owner == owner)
            .count();
        if count >= MAX_WOUNDS_PER_ACTOR {
            continue;
        }

        let inv = joint_gt.affine().inverse();
        let local_pos = inv.transform_point3(hit.world_point);
        let local_out = inv.transform_vector3(-hit.shot_dir).normalize_or(Vec3::Z);
        let variation = count
            .wrapping_add((hit.world_point.x.to_bits() ^ hit.world_point.z.to_bits()) as usize);
        let material = if hit.region == Region::Head {
            assets.skin_materials[variation % assets.skin_materials.len()].clone()
        } else {
            assets.fabric_materials[variation % assets.fabric_materials.len()].clone()
        };
        let transform = wound_surface_transform(local_pos, local_out, hit.region, variation);

        let mark = commands
            .spawn((
                WoundMark { owner },
                Mesh3d(assets.quad.clone()),
                MeshMaterial3d(material),
                transform,
                bevy::light::NotShadowCaster,
            ))
            .id();
        commands.entity(joint_entity).add_child(mark);
        if hit.region == Region::Head {
            continue;
        }
        // The stain lies just under the tear and spreads from the entry.
        let mut stain = transform;
        stain.translation -= local_out * 0.001;
        let shape = stain.scale.truncate();
        let full = soak_full_scale(hit.damage);
        stain.scale = (shape * full * soak_progress(0.)).extend(1.);
        let soak = commands
            .spawn((
                WoundMark { owner },
                Soak {
                    age: 0.,
                    full,
                    shape,
                },
                Mesh3d(assets.soak_quad.clone()),
                MeshMaterial3d(
                    assets.soak_materials[variation % assets.soak_materials.len()].clone(),
                ),
                stain,
                bevy::light::NotShadowCaster,
            ))
            .id();
        commands.entity(joint_entity).add_child(soak);
    }
}

/// Spreads each fresh blood stain out to its full size.
pub fn soak(time: Res<Time>, mut stains: Query<(&mut Soak, &mut Transform)>) {
    for (mut soak, mut transform) in &mut stains {
        if soak.age >= SOAK_SECONDS {
            continue;
        }
        soak.age += time.delta_secs();
        transform.scale = (soak.shape * soak.full * soak_progress(soak.age)).extend(1.);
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
            tracer: false,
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
            tracer: false,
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
        assert!(joint_matches_region(&kit::Joint::Head, Region::Head));
        assert!(!joint_matches_region(&kit::Joint::Chest, Region::Head));
        assert!(joint_matches_region(&kit::Joint::Chest, Region::Chest));
        assert!(joint_matches_region(&kit::Joint::Chest, Region::Abdomen));
        assert!(joint_matches_region(&kit::Joint::Chest, Region::Pelvis));
        assert!(joint_matches_region(&kit::Joint::Arms, Region::UpperArm));
        assert!(joint_matches_region(&kit::Joint::Arms, Region::Forearm));
        assert!(joint_matches_region(&kit::Joint::Thigh(1.), Region::Thigh));
        assert!(joint_matches_region(&kit::Joint::Shin(-1.), Region::Shin));
        assert!(!joint_matches_region(&kit::Joint::Chest, Region::Shin));
    }

    #[test]
    fn soaked_cloth_is_dark_and_wet_at_the_centre_with_a_ragged_tide_line() {
        let size = 96;
        let soak = build_soak_pixels(size, 3);
        let px = |x: u32, y: u32| {
            let i = ((y * size + x) * 4) as usize;
            [soak[i], soak[i + 1], soak[i + 2], soak[i + 3]]
        };
        let c = size / 2;
        assert_eq!(px(0, 0)[3], 0, "clean cloth at the corners");
        assert!(px(c, c)[3] > 200, "soaked through at the centre");
        assert!(
            px(c, c)[0] < px(c + 18, c)[0],
            "wet centre darker than the body"
        );
        // Walk out along a ray: the edge is where alpha fades out.
        let edge = |dir: Vec2| {
            (0..c)
                .find(|&r| {
                    let p = Vec2::splat(c as f32) + dir * r as f32;
                    px(p.x as u32, p.y as u32)[3] < 40
                })
                .unwrap_or(c)
        };
        let edges: Vec<u32> = (0..32)
            .map(|k| edge(Vec2::from_angle(k as f32 / 32. * std::f32::consts::TAU)))
            .collect();
        let (lo, hi) = (*edges.iter().min().unwrap(), *edges.iter().max().unwrap());
        assert!(hi - lo >= 6, "the stain is not a circle: {edges:?}");
        // Just inside the edge, the dried tide line is darker than the body.
        let rim = edge(Vec2::X) - 3;
        assert!(
            px(c + rim, c)[0] < px(c + rim - 12, c)[0],
            "tide line at {rim}"
        );
        let other = build_soak_pixels(size, 4);
        assert_ne!(soak, other, "each variant has its own shape");
    }
    #[test]
    fn stains_spread_quickly_then_settle_at_a_size_set_by_the_wound() {
        assert!(soak_progress(0.) < 0.3);
        assert!(soak_progress(1.) > 0.6, "most of the spread is early");
        assert_eq!(soak_progress(SOAK_SECONDS), 1.);
        assert_eq!(soak_progress(SOAK_SECONDS * 3.), 1.);
        let steps: Vec<f32> = (0..=8).map(|i| soak_progress(i as f32 * 0.5)).collect();
        assert!(steps.windows(2).all(|w| w[1] >= w[0]), "{steps:?}");
        let arm = soak_full_scale(Region::Forearm.damage());
        let chest = soak_full_scale(Region::Chest.damage());
        assert!(arm < chest && chest * SOAK_QUAD < 0.25, "{arm} {chest}");
        assert_eq!(soak_full_scale(250), soak_full_scale(110), "capped");
    }
    #[test]
    fn surface_wound_textures_have_irregular_feathered_edges_and_distinct_fabric_vs_skin_appearance()
     {
        let fabric = build_wound_decal_pixels(64, 1, false);
        let skin = build_wound_decal_pixels(64, 11, true);
        let px = |buf: &[u8], x: u32, y: u32| {
            let i = ((y * 64 + x) * 4) as usize;
            [buf[i], buf[i + 1], buf[i + 2], buf[i + 3]]
        };
        // Corners must be fully transparent (no square quad edges).
        assert_eq!(px(&fabric, 0, 0)[3], 0);
        assert_eq!(px(&fabric, 63, 63)[3], 0);
        assert_eq!(px(&skin, 0, 0)[3], 0);
        // Center is dark & visible; fabric tear center is darker than skin puncture halo.
        let f_center = px(&fabric, 32, 32);
        let s_center = px(&skin, 32, 32);
        assert!(f_center[3] > 180 && s_center[3] > 180);
        assert!(
            f_center[0] < s_center[0],
            "fabric tear should read darker than dermal wound"
        );

        // Flush surface transform aligns Z to surface normal, stays within 3 mm, and varies per hit.
        let t0 = wound_surface_transform(Vec3::ZERO, Vec3::X, Region::Chest, 0);
        let t1 = wound_surface_transform(Vec3::ZERO, Vec3::X, Region::Chest, 1);
        let t_head = wound_surface_transform(Vec3::ZERO, Vec3::Z, Region::Head, 0);
        assert!(
            t0.translation.length() <= 0.003,
            "mark must rest flush: {:?}",
            t0.translation
        );
        assert!((t0.rotation * Vec3::Z).dot(Vec3::X) > 0.99);
        assert_ne!(
            t0.rotation, t1.rotation,
            "consecutive hits should vary orientation"
        );
        assert!(
            t_head.scale.x < t0.scale.x,
            "skin/head marks should be tighter than fabric marks"
        );
    }
}
