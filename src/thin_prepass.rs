//! Small meshes skip the camera's depth and normal prepass.
//!
//! On Apple High the prepass gives SSAO its depth and normals, and it draws
//! every visible vertex a second time. A mesh a few dozen pixels across adds
//! little to the ambient occlusion but costs as many vertices there as in
//! the main pass. The main pass still draws it against the prepass depth.
//!
//! Temporal AA and GPU occlusion culling need the complete prepass, so this
//! applies only where the distant hedges also drop it.
use super::scene::{AntiAliasing, Detail, HiddenScenery};
use super::settings::{Occlusion, Settings};
use bevy::camera::primitives::Aabb;
use bevy::pbr::NoPrepass;
use bevy::prelude::*;

/// Meshes narrower than this on screen leave the prepass.
const PIXELS: f32 = 24.;
/// They return once 25% wider, so a mesh at the boundary does not flicker.
const RETURN: f32 = 1.25;
/// Check a quarter of the meshes each frame.
const SHARES: u32 = 4;

pub(super) fn enabled() -> bool {
    std::env::var("FC_THIN_PREPASS").map_or(true, |v| v != "0")
}

fn pixels() -> f32 {
    std::env::var("FC_THIN_PREPASS_PX")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(PIXELS)
}

/// Whether a mesh `width` pixels across leaves the prepass.
fn thin(width: f32, limit: f32, was_thin: bool) -> bool {
    width < limit * if was_thin { RETURN } else { 1. }
}

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub(super) fn select(
    mut commands: Commands,
    preset: Res<Detail>,
    (aa, hidden, settings): (Res<AntiAliasing>, Res<HiddenScenery>, Res<Settings>),
    camera: Single<(&GlobalTransform, &Projection, &Camera), With<Camera3d>>,
    meshes: Query<(Entity, &Aabb, &GlobalTransform, Has<NoPrepass>), With<Mesh3d>>,
    mut frame: Local<u32>,
    mut limit: Local<Option<f32>>,
) {
    let limit = *limit.get_or_insert_with(pixels);
    let active = *preset != Detail::High
        && *aa == AntiAliasing::Msaa
        && !hidden.cull
        && settings.ambient_occlusion() == Occlusion::Auto;
    let (eye, projection, camera) = *camera;
    let lens = match projection {
        Projection::Perspective(lens) if active => Some(lens),
        _ => None,
    };
    let Some(lens) = lens else {
        for (entity, .., marked) in &meshes {
            if marked {
                commands.entity(entity).remove::<NoPrepass>();
            }
        }
        return;
    };
    *frame = frame.wrapping_add(1);
    let share = *frame % SHARES;
    let height = camera
        .physical_viewport_size()
        .map_or(1440., |s| s.y as f32);
    let pixels_per_radian = height / lens.fov;
    let eye = eye.translation();
    for (entity, aabb, xf, marked) in &meshes {
        if entity.index_u32() % SHARES != share {
            continue;
        }
        let (scale, _, _) = xf.to_scale_rotation_translation();
        let diameter = 2. * (Vec3::from(aabb.half_extents) * scale.abs()).length();
        let distance = xf
            .transform_point(Vec3::from(aabb.center))
            .distance(eye)
            .max(0.01);
        let wanted = thin(diameter / distance * pixels_per_radian, limit, marked);
        if wanted && !marked {
            commands.entity(entity).insert(NoPrepass);
        } else if !wanted && marked {
            commands.entity(entity).remove::<NoPrepass>();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mesh_leaves_the_prepass_when_small_and_returns_only_well_past_the_limit() {
        assert!(thin(20., PIXELS, false));
        assert!(!thin(25., PIXELS, false));
        assert!(thin(28., PIXELS, true));
        assert!(!thin(31., PIXELS, true));
    }
}
