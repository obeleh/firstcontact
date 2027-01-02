//! Inspect Last Shot (I or F5) requires a server admin who verified
//! the password on this connection.
use super::*;

#[derive(Default, Reflect, GizmoConfigGroup)]
pub(super) struct Hitboxes;

#[derive(Default, Reflect, GizmoConfigGroup)]
pub(super) struct Collision;

const MESH_RADIUS: f32 = 60.;

pub(super) fn configure(app: &mut App) {
    app.init_gizmo_group::<Hitboxes>()
        .init_gizmo_group::<Collision>()
        .add_systems(Update, draw);
    let mut store = app.world_mut().resource_mut::<GizmoConfigStore>();
    // See the capsule even where the visible model is larger than its volume.
    store.config_mut::<Hitboxes>().0.depth_bias = -1.;
    // A small bias prevents collision lines z-fighting with their surfaces.
    store.config_mut::<Collision>().0.depth_bias = -0.0001;
}

pub(super) fn authorized(link: Option<&net::Client>) -> bool {
    link.is_some_and(net::Client::can_inspect)
}

fn region_color(region: injury::Region) -> Color {
    scene::color(match region {
        injury::Region::Head => 0xffdf46,
        injury::Region::Chest => 0x37e1ff,
        injury::Region::Abdomen => 0xff9238,
        injury::Region::Pelvis => 0xb777ff,
        injury::Region::UpperArm => 0x528aff,
        injury::Region::Forearm => 0x70ffe0,
        injury::Region::Thigh => 0xff65d5,
        injury::Region::Shin => 0x72ff56,
    })
}

fn draw_body(gizmos: &mut Gizmos<Hitboxes>, body: injury::Body) {
    body.visit_volumes(|v| {
        let axis = v.b - v.a;
        let rotation = Quat::from_rotation_arc(Vec3::Y, axis.normalize());
        gizmos
            .primitive_3d(
                &Capsule3d::new(v.radius, axis.length()),
                Isometry3d::new(v.a.lerp(v.b, 0.5), rotation),
                region_color(v.region),
            )
            .resolution(8);
    });
}

/// The collider uses world-space triangle vertices. The same scaled mesh is
/// used for ray hits. Limit debug drawing to nearby triangles on large maps.
fn near_collision_triangles(map: &Range, eye: Vec3, mut visit: impl FnMut([Vec3; 3])) {
    let Some(mesh) = map
        .5
        .collision_trimesh
        .as_ref()
        .and_then(|c| c.shape_scaled().as_trimesh())
    else {
        return;
    };
    for triangle in mesh.triangles() {
        let [a, b, c] = [triangle.a, triangle.b, triangle.c].map(|p| vec3(p.x, p.y, p.z));
        let closest = eye.clamp(a.min(b).min(c), a.max(b).max(c));
        if closest.distance_squared(eye) <= MESH_RADIUS.powi(2) {
            visit([a, b, c]);
        }
    }
}

fn draw(
    controls: Res<Controls>,
    map: Res<Range>,
    player: Res<Player>,
    link: Option<Res<net::Client>>,
    shots: Option<Res<dev_shot::Shots>>,
    mut bodies: Gizmos<Hitboxes>,
    mut collision: Gizmos<Collision>,
) {
    // Offline screenshots can show the server's volumes on the paraded
    // soldiers, to compare them with the drawn bodies.
    if std::env::var_os("FC_SHOT_HITBOXES").is_some()
        && let Some(parade) = shots.and_then(|shots| shots.parade())
    {
        for pose in parade.iter().filter(|pose| pose.alive()) {
            draw_body(&mut bodies, fc_server::rewind::body(pose));
        }
    }
    if !controls.debug || !authorized(link.as_deref()) {
        return;
    }
    for solid in map.0.iter().filter(|solid| !solid.disabled) {
        collision.cube(solid.pose.with_scale(solid.size), scene::color(0x66eac5));
    }
    near_collision_triangles(&map, player.eye(), |[a, b, c]| {
        collision.linestrip([a, b, c, a], scene::color(0x66eac5));
    });
    for (health, &pos) in map.2.iter().zip(&map.5.stations) {
        if health.hp > 0 {
            draw_body(&mut bodies, injury::Body::dummy(pos, *health));
        }
    }
    if let Some(link) = link.as_deref() {
        // Draw the poses playback shows: the server rewinds this player's
        // bullets to them (#162).
        for pose in link.playback.shown().iter().filter(|pose| pose.alive()) {
            draw_body(&mut bodies, fc_server::rewind::body(pose));
        }
        // The server's account of the latest landed shot (#163): the target
        // as the bullet met them, the path, and the gap between them.
        if let Some(trace) = link.traces().next_back() {
            if let Some(target) = trace.target {
                draw_body(&mut bodies, fc_server::rewind::body(&target));
            }
            let s = trace.shot;
            bodies.line(s.muzzle, s.end, scene::color(0xff4040));
            if let Some((on_path, on_body)) = trace.closest {
                bodies.line(on_path, on_body, Color::WHITE);
                bodies.sphere(Isometry3d::from_translation(on_path), 0.03, Color::WHITE);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converted_wireframe_uses_the_same_scaled_triangles_as_collision() {
        let mut map = Range::default();
        let vertices = vec![
            vec3(-2., 0., -5.),
            vec3(2., 0., -5.),
            vec3(-2., 3., -5.),
            vec3(2., 3., -5.),
        ];
        map.5.collision_trimesh = Some(avian3d::prelude::Collider::trimesh(
            vertices.clone(),
            vec![[0, 1, 2], [1, 3, 2]],
        ));
        let eye = vec3(0., 1.5, 0.);
        let mut triangles = vec![];
        near_collision_triangles(&map, eye, |triangle| triangles.push(triangle));
        assert_eq!(
            triangles,
            [
                [vertices[0], vertices[1], vertices[2]],
                [vertices[1], vertices[3], vertices[2]]
            ]
        );
        let hit = map.ray(eye, Vec3::NEG_Z, 10.).unwrap();
        assert_eq!(hit.point, vec3(0., 1.5, -5.));
        let mut distant = 0;
        near_collision_triangles(&map, eye + Vec3::X * 100., |_| distant += 1);
        assert_eq!(distant, 0);
    }
}
