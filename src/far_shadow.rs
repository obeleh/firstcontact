//! Keeps the sun's world-fixed far cascade around every shadow caster.
//!
//! The far cascade is drawn over several frames and then reused, so it
//! must not move with the camera. It covers a circle that holds all
//! casters except terrain-sized meshes, and grows when an edit or a late
//! load adds a caster outside it.
use bevy::camera::primitives::Aabb;
use bevy::light::{FixedFarCascade, NotShadowCaster};
use bevy::prelude::*;

/// Casters larger than this, such as the ground, span the whole map.
const TERRAIN_RADIUS: f32 = 40.;
/// Extra room so small growth does not restart the far cascade.
const MARGIN: f32 = 4.;
const EVERY_FRAMES: u32 = 60;

pub(super) fn enabled() -> bool {
    std::env::var("FC_FIXED_FAR").map_or(true, |v| v != "0")
}

pub(super) fn refresh_frames() -> u32 {
    std::env::var("FC_FIXED_FAR")
        .ok()
        .and_then(|v| v.parse().ok())
        .filter(|&n| n > 0)
        .unwrap_or(8)
}

#[allow(clippy::type_complexity)]
pub(super) fn fit(
    mut suns: Query<&mut FixedFarCascade>,
    casters: Query<(&Aabb, &GlobalTransform), (With<Mesh3d>, Without<NotShadowCaster>)>,
    mut frame: Local<u32>,
) {
    *frame += 1;
    if *frame % EVERY_FRAMES != 1 || suns.is_empty() {
        return;
    }
    let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
    for (aabb, xf) in &casters {
        let (scale, _, _) = xf.to_scale_rotation_translation();
        let radius = (Vec3::from(aabb.half_extents) * scale.abs()).length();
        if radius > TERRAIN_RADIUS {
            continue;
        }
        let centre = xf.transform_point(Vec3::from(aabb.center));
        lo = lo.min(centre - radius);
        hi = hi.max(centre + radius);
    }
    if lo.x > hi.x {
        return;
    }
    let centre = (lo + hi) * 0.5;
    let radius = (hi - lo).length() * 0.5;
    for mut sun in &mut suns {
        let covered = sun.center.distance(centre) + radius <= sun.radius;
        // Shrink only when the circle is far too large.
        let oversized = sun.radius > 1.25 * (radius + MARGIN);
        if !covered || oversized {
            sun.center = centre;
            sun.radius = radius + MARGIN;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn caster(app: &mut App, at: Vec3, half: f32) {
        app.world_mut().spawn((
            Mesh3d::default(),
            Aabb {
                center: Vec3::ZERO.into(),
                half_extents: Vec3::splat(half).into(),
            },
            GlobalTransform::from_translation(at),
        ));
    }

    fn sun(app: &mut App) -> (Vec3, f32) {
        let mut q = app.world_mut().query::<&FixedFarCascade>();
        let s = q.single(app.world()).unwrap();
        (s.center, s.radius)
    }

    #[test]
    fn the_far_cascade_covers_every_caster_but_terrain_and_grows_for_new_ones() {
        let mut app = App::new();
        app.add_systems(Update, fit);
        app.world_mut()
            .spawn(FixedFarCascade::new(Vec3::ZERO, 1., 8));
        caster(&mut app, Vec3::new(-10., 0., 0.), 1.);
        caster(&mut app, Vec3::new(10., 0., 0.), 1.);
        caster(&mut app, Vec3::new(500., 0., 0.), 100.);
        app.world_mut().spawn((
            Mesh3d::default(),
            NotShadowCaster,
            Aabb {
                center: Vec3::ZERO.into(),
                half_extents: Vec3::ONE.into(),
            },
            GlobalTransform::from_translation(Vec3::new(0., 0., 300.)),
        ));
        app.update();
        let (centre, radius) = sun(&mut app);
        assert!(centre.distance(Vec3::ZERO) < 1e-3);
        assert!((11. ..20.).contains(&radius), "{radius}");

        // A caster inside the circle keeps the cached cascade where it is.
        caster(&mut app, Vec3::new(0., 0., 5.), 1.);
        for _ in 0..EVERY_FRAMES {
            app.update();
        }
        assert_eq!(sun(&mut app), (centre, radius));

        caster(&mut app, Vec3::new(0., 0., 40.), 1.);
        for _ in 0..EVERY_FRAMES {
            app.update();
        }
        let (centre, radius) = sun(&mut app);
        assert!(centre.distance(Vec3::new(0., 0., 40.)) + 1. <= radius);
        assert!(centre.distance(Vec3::new(-10., 0., 0.)) + 1. <= radius);
    }
}
