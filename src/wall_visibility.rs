//! Embassy static scenery only. Precompute groups at load, then cache the
//! visibility of whole eye cells. Never remove a caster from a shadow view.
use bevy::ecs::system::EntityCommands;
use bevy::{camera::visibility::VisibleEntities, prelude::*};
use std::{any::TypeId, collections::HashMap};

#[derive(Clone, Copy)]
struct Bounds {
    lo: Vec3,
    hi: Vec3,
}

struct Wall {
    axis: usize,
    plane: f32,
    lo: Vec2,
    hi: Vec2,
}

impl Wall {
    fn new(s: &crate::sim::Solid) -> Option<Self> {
        if s.collision_only
            || !matches!(s.name, "brick" | "stone" | "concrete")
            || s.pose.rotation != Quat::IDENTITY
            || s.size.y < 2.4
            || s.size.x.max(s.size.z) < 3.
            || s.size.x.min(s.size.z) < 0.1
        {
            return None;
        }
        let axis = if s.size.x < s.size.z { 0 } else { 2 };
        let c = s.pose.translation;
        let center = vec2(c[2 - axis], c.y);
        let half = vec2(s.size[2 - axis], s.size.y) * 0.5 - Vec2::splat(0.04);
        Some(Self {
            axis,
            plane: c[axis],
            lo: center - half,
            hi: center + half,
        })
    }

    fn hides(&self, eye: Bounds, target: Bounds) -> bool {
        let a = self.axis;
        // Order the two boxes along the wall normal. Neither may straddle
        // the plane. Leave room between the eye and the near clip plane.
        let (left, right) = if eye.hi[a] < self.plane - 0.25 && target.lo[a] > self.plane {
            (eye, target)
        } else if eye.lo[a] > self.plane + 0.25 && target.hi[a] < self.plane {
            (target, eye)
        } else {
            return false;
        };
        // Every possible segment crosses at an interpolation fraction in
        // [t0,t1]. Both extreme cross-sections must fit inside ONE wall.
        let t0 = (self.plane - left.hi[a]) / (right.hi[a] - left.hi[a]);
        let t1 = (self.plane - left.lo[a]) / (right.lo[a] - left.lo[a]);
        let project = |p: Vec3| vec2(p[2 - a], p.y);
        [t0, t1].into_iter().all(|t| {
            project(left.lo)
                .lerp(project(right.lo), t)
                .cmpge(self.lo)
                .all()
                && project(left.hi)
                    .lerp(project(right.hi), t)
                    .cmple(self.hi)
                    .all()
        })
    }
}

#[derive(Component)]
pub(super) struct Group(usize);

#[derive(Component, Default)]
pub(super) struct Cells {
    walls: Vec<Wall>,
    groups: Vec<Bounds>,
    indices: HashMap<IVec3, usize>,
    masks: HashMap<IVec3, Vec<bool>>,
}

impl Cells {
    pub fn new(solids: &[crate::sim::Solid]) -> Self {
        Self {
            walls: solids.iter().filter_map(Wall::new).take(192).collect(),
            ..default()
        }
    }

    pub fn add(&mut self, entity: &mut EntityCommands, center: Vec3, radius: f32) {
        if radius > 3. {
            return;
        }
        let key = (center / 2.).floor().as_ivec3();
        let index = *self.indices.entry(key).or_insert_with(|| {
            self.groups.push(Bounds {
                lo: center,
                hi: center,
            });
            self.groups.len() - 1
        });
        let group = &mut self.groups[index];
        group.lo = group.lo.min(center - Vec3::splat(radius));
        group.hi = group.hi.max(center + Vec3::splat(radius));
        entity.insert(Group(index));
    }

    fn mask(&mut self, eye: Vec3) -> &[bool] {
        let size = vec3(2., 0.5, 2.);
        let key = (eye / size).floor().as_ivec3();
        if self.masks.len() >= 128 && !self.masks.contains_key(&key) {
            self.masks.clear();
        }
        self.masks.entry(key).or_insert_with(|| {
            let lo = key.as_vec3() * size;
            let cell = Bounds { lo, hi: lo + size };
            self.groups
                .iter()
                .map(|&g| self.walls.iter().any(|w| w.hides(cell, g)))
                .collect()
        })
    }
}

pub(super) fn cull(
    mut maps: Query<&mut Cells>,
    mut camera: Single<(&GlobalTransform, &mut VisibleEntities), With<Camera3d>>,
    groups: Query<&Group>,
) {
    let Ok(mut cells) = maps.single_mut() else {
        return;
    };
    let hidden = cells.mask(camera.0.translation());
    camera
        .1
        .get_mut(TypeId::of::<Mesh3d>())
        .retain(|&e| !groups.get(e).is_ok_and(|g| hidden[g.0]));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_fully_covered_group_is_hidden_from_both_sides() {
        let wall = Wall {
            axis: 2,
            plane: 0.,
            lo: vec2(-2., 0.),
            hi: vec2(2., 3.),
        };
        let eye = Bounds {
            lo: vec3(-1., 1., -5.),
            hi: vec3(1., 2., -3.),
        };
        let group = Bounds {
            lo: vec3(-1., 0., 3.),
            hi: vec3(1., 2., 5.),
        };
        assert!(wall.hides(eye, group));
        assert!(wall.hides(group, eye));
        // A peek around a jamb or over the wall must keep the entire group.
        for hi in [vec3(3., 2., 5.), vec3(1., 4., 5.)] {
            assert!(!wall.hides(eye, Bounds { hi, ..group }));
        }
        assert!(!wall.hides(eye, eye));
        assert!(!wall.hides(
            Bounds {
                hi: vec3(1., 2., -0.1),
                ..eye
            },
            group
        ));
    }

    #[test]
    fn doorway_and_changed_camera_cell_remain_visible() {
        let mut cells = Cells::default();
        for z in [-6., 1.] {
            cells.walls.push(Wall {
                axis: 0,
                plane: 0.,
                lo: vec2(z, 0.),
                hi: vec2(z + 5., 4.),
            });
        }
        cells.groups.push(Bounds {
            lo: vec3(4., 1., -0.1),
            hi: vec3(5., 2., 0.1),
        });
        let blocked = vec3(-4., 1.7, -8.);
        assert!(cells.mask(blocked)[0]);
        assert!(!cells.mask(vec3(-4., 1.7, 0.))[0]);
        assert!(!cells.mask(vec3(-4., 10., -8.))[0]);
        assert!(cells.mask(blocked)[0]);
    }

    #[test]
    fn embassy_alley_hides_static_props_but_never_an_untagged_actor() {
        use bevy::ecs::system::RunSystemOnce;
        let map = crate::sim::Level::Embassy.build();
        let mut world = World::new();
        let mut cells = Cells::new(&map.0);
        let mut visible = VisibleEntities::default();
        let meshes = visible.get_mut(TypeId::of::<Mesh3d>());
        for prop in &map.5.decorations {
            let mut commands = world.commands();
            let mut entity = commands.spawn_empty();
            cells.add(
                &mut entity,
                Vec3::from_array(prop.pos),
                Vec3::from_array(prop.size).length() * 0.5,
            );
            meshes.push(entity.id());
        }
        world.flush();
        let actor = world.spawn_empty().id();
        meshes.push(actor);
        let before = meshes.len();
        world.spawn(cells);
        let camera = world
            .spawn((
                Camera3d::default(),
                GlobalTransform::from_translation(vec3(-27., 1.6, -13.)),
                visible,
            ))
            .id();
        world.run_system_once(cull).unwrap();
        let after = world
            .get::<VisibleEntities>(camera)
            .unwrap()
            .get(TypeId::of::<Mesh3d>());
        assert!(after.contains(&actor));
        assert!(after.len() > 1 && after.len() < before);
        println!(
            "Alley: {} of {} decorations hidden before frustum filtering",
            before - after.len(),
            before - 1
        );
    }
}
