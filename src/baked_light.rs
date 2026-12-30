//! Offline map lighting. The package carries quantized linear irradiance, never
//! dimensions or UVs from a remote author. Reconstruct both from validated geometry.
use super::*;
use crate::sim::maps::{BakedLight, MAX_LAYOUT_BYTES, MapFile, level_for_slug};
use base64::{Engine, engine::general_purpose::STANDARD};
use bevy::pbr::Lightmap;
use std::io::{self, Write};

const FACE: usize = 8;
const WIDTH: usize = FACE * 3 * 16;
const TERRAIN: usize = 256;

#[derive(Component)]
pub(crate) struct Receiver(pub Rect);

pub(crate) struct Layout {
    walls: Vec<usize>,
    height: usize,
}

impl Layout {
    pub(crate) fn new(map: &Range) -> Self {
        let mut walls = Vec::new();
        // These maps give each solid a mesh. Other layouts batch their solids
        // by material, so they use the volume and a dedicated terrain chart.
        if map.3 != crate::sim::Level::Castle {
            for (i, s) in map.0.iter().enumerate() {
                if !s.collision_only
                    && !s.disabled
                    && !map.5.surface_tiles.contains_key(&i)
                    && matches!(
                        s.name,
                        "brick" | "facade" | "stucco" | "stone" | "siding" | "gable" | "wall"
                    )
                    && s.size.y > 1.
                    && s.size.max_element() > 2.
                {
                    walls.push(i);
                }
            }
            walls.sort_by(|&a, &b| {
                map.0[b]
                    .size
                    .length_squared()
                    .total_cmp(&map.0[a].size.length_squared())
            });
            walls.truncate(256);
        }
        let height =
            walls.len().div_ceil(16) * 2 * FACE + if map.5.terrain.is_some() { TERRAIN } else { 0 };
        Self { walls, height }
    }

    fn extent(&self) -> Vec2 {
        vec2(WIDTH as f32, self.height as f32)
    }
    fn origin(slot: usize, axis: usize, negative: bool) -> UVec2 {
        uvec2(
            ((slot % 16 * 3 + axis) * FACE) as u32,
            ((slot / 16 * 2 + usize::from(negative)) * FACE) as u32,
        )
    }

    pub(crate) fn wall(&self, index: usize) -> Option<Receiver> {
        let slot = self.walls.iter().position(|&i| i == index)?;
        let min = Self::origin(slot, 0, false).as_vec2();
        Some(Receiver(Rect::from_corners(
            min / self.extent(),
            (min + Self::wall_size()) / self.extent(),
        )))
    }

    fn wall_size() -> Vec2 {
        vec2(3., 2.) * FACE as f32
    }

    // Geometry can be shared by multiple solids. Only the receiver rectangle
    // is per instance, so a second wall cannot overwrite the first one's UVs.
    pub(crate) fn unwrap_wall(mesh: &mut Mesh) {
        if mesh.contains_attribute(Mesh::ATTRIBUTE_UV_1) {
            return;
        }
        let points = mesh
            .attribute(Mesh::ATTRIBUTE_POSITION)
            .unwrap()
            .as_float3()
            .unwrap();
        let normals = mesh
            .attribute(Mesh::ATTRIBUTE_NORMAL)
            .unwrap()
            .as_float3()
            .unwrap();
        let uv: Vec<_> = points
            .iter()
            .zip(normals)
            .map(|(p, n)| {
                let axis = Vec3::from_array(*n).abs().max_position();
                let start = Self::origin(0, axis, n[axis] < 0.).as_vec2();
                let f = vec2(p[(axis + 1) % 3], p[(axis + 2) % 3]) + 0.5;
                ((start + 0.5 + f * (FACE - 1) as f32) / Self::wall_size()).to_array()
            })
            .collect();
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_1, uv);
    }

    pub(crate) fn ground(&self, mesh: &mut Mesh, terrain: &crate::sim::maps::TerrainMesh) {
        let uv: Vec<_> = (0..terrain.rows)
            .flat_map(|z| {
                (0..terrain.cols).map(move |x| {
                    let u = x as f32 / (terrain.cols - 1) as f32;
                    let v = z as f32 / (terrain.rows - 1) as f32;
                    ((vec2(
                        u * (WIDTH - 1) as f32,
                        (self.height - TERRAIN) as f32 + v * (TERRAIN - 1) as f32,
                    ) + 0.5)
                        / self.extent())
                    .to_array()
                })
            })
            .collect();
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_1, uv);
    }

    fn atlas(&self, map: &Range, baked: &Baked) -> Vec<Vec3> {
        let mut atlas = vec![Vec3::ZERO; WIDTH * self.height];
        let mut paint = |pixel: UVec2, p: Vec3, n: Vec3| {
            let from = p + n * 0.04;
            let rgb = sample(&baked.probe(from + n * 0.28), n);
            // Short cosine-weighted rays resolve contact shadows below grid scale.
            let mut blocked = 0.;
            for dir in directions(16) {
                let weight = dir.dot(n);
                if weight > 0.
                    && let Some(hit) = map.ray(from, dir, 1.2)
                {
                    blocked += weight * (1. - from.distance(hit.point) / 1.2);
                }
            }
            atlas[(pixel.y as usize) * WIDTH + pixel.x as usize] =
                rgb * (1. - (blocked * 0.12).min(0.45));
        };
        for (slot, &i) in self.walls.iter().enumerate() {
            let s = &map.0[i];
            for (face, n) in AXES.into_iter().enumerate() {
                let axis = face / 2;
                let start = Self::origin(slot, axis, face % 2 != 0);
                for y in 0..FACE {
                    for x in 0..FACE {
                        let mut local = n * 0.5;
                        local[(axis + 1) % 3] = x as f32 / (FACE - 1) as f32 - 0.5;
                        local[(axis + 2) % 3] = y as f32 / (FACE - 1) as f32 - 0.5;
                        paint(
                            start + uvec2(x as u32, y as u32),
                            s.pose.translation + s.pose.rotation * (local * s.size),
                            s.pose.rotation * n,
                        );
                    }
                }
            }
        }
        if let Some(t) = &map.5.terrain {
            for y in 0..TERRAIN {
                for x in 0..WIDTH {
                    let px = t.origin[0]
                        + x as f32 / (WIDTH - 1) as f32 * (t.cols - 1) as f32 * t.cell_size;
                    let pz = t.origin[1]
                        + y as f32 / (TERRAIN - 1) as f32 * (t.rows - 1) as f32 * t.cell_size;
                    if let Some((h, n)) = t.sample(px, pz) {
                        paint(
                            uvec2(x as u32, (self.height - TERRAIN + y) as u32),
                            vec3(px, h, pz),
                            n,
                        );
                    }
                }
            }
        }
        atlas
    }
}

fn encode(colors: impl Iterator<Item = Vec3>) -> String {
    let bytes: Vec<_> = colors
        .flat_map(|v| v.to_array().map(|x| (x.sqrt() * 127.5).round() as u8))
        .collect();
    STANDARD.encode(bytes)
}

fn cached(map: &Range, sun: Sun) -> Option<Baked> {
    decoder(map, sun)?()
}

pub(super) fn decoder(map: &Range, sun: Sun) -> Option<impl FnOnce() -> Option<Baked> + use<>> {
    let data = map.5.baked_light.as_ref()?;
    if sun
        != sun_now(&crate::weather::Atmosphere::of_map(
            map.5.environment.as_ref(),
        ))
    {
        return None;
    }
    let grid = Grid::around(map);
    let height = Layout::new(map).height;
    let size = (grid.len() * 6 + height * WIDTH) * 3;
    if data.len() != size / 3 * 4 {
        return None;
    }
    let data = data.clone();
    Some(move || {
        let bytes = STANDARD.decode(data.as_bytes()).ok()?;
        if bytes.len() != size {
            return None;
        }
        let mut colors = bytes
            .as_chunks::<3>()
            .0
            .iter()
            .map(|v| Vec3::from_array(v.map(|x| (x as f32 / 127.5).powi(2))));
        let cubes = (0..grid.len())
            .map(|_| std::array::from_fn(|_| colors.next().unwrap()))
            .collect();
        let atlas = (height > 0).then(|| {
            let mut pixels = Vec::with_capacity(WIDTH * height * 8);
            for rgb in colors {
                push_half(&mut pixels, (rgb * sun.ambient).min(Vec3::splat(65000.)));
            }
            let mut image = Image::new(
                Extent3d {
                    width: WIDTH as u32,
                    height: height as u32,
                    depth_or_array_layers: 1,
                },
                TextureDimension::D2,
                pixels,
                TextureFormat::Rgba16Float,
                bevy::asset::RenderAssetUsages::RENDER_WORLD,
            );
            image.sampler = bevy::image::ImageSampler::linear();
            image
        });
        Some(Baked {
            grid,
            cubes,
            seconds: 0.,
            atlas,
        })
    })
}

#[derive(Resource, Default)]
pub(super) struct Atlas(pub Option<Handle<Image>>);

pub(super) fn apply(
    mut commands: Commands,
    atlas: Res<Atlas>,
    nvg: Res<night_vision::NightVision>,
    mut previous: Local<Option<Handle<Image>>>,
    receivers: Query<(Entity, Ref<Receiver>)>,
) {
    let active = atlas.0.as_ref().filter(|_| !nvg.enabled);
    let changed = previous.as_ref() != active;
    for (entity, receiver) in &receivers {
        if !changed && !receiver.is_added() {
            continue;
        }
        if let Some(image) = active {
            commands.entity(entity).insert(Lightmap {
                image: image.clone(),
                uv_rect: receiver.0,
                bicubic_sampling: false,
            });
        } else if changed {
            commands.entity(entity).remove::<Lightmap>();
        }
    }
    if changed {
        *previous = active.cloned();
    }
}

/// CPU-only publishing step. No renderer, display or running server required.
pub fn bake_map(args: &[String]) -> io::Result<()> {
    let [input, output] = args else {
        return Err(io::Error::other(
            "expected --bake-light INPUT.map.json OUTPUT.map.json",
        ));
    };
    let raw = std::fs::read(input)?;
    if raw.len() > MAX_LAYOUT_BYTES {
        return Err(io::Error::other("layout exceeds transfer limit"));
    }
    let mut file: MapFile = serde_json::from_slice(&raw)?;
    file.baked_light = None;
    let map = file.to_range(level_for_slug(&file.id))?;
    let sun = sun_now(&crate::weather::Atmosphere::of_map(
        file.environment.as_ref(),
    ));
    AsyncComputeTaskPool::get_or_init(bevy::tasks::TaskPool::new);
    let baked = block_on(Scene::new(&map, sun).bake());
    let layout = Layout::new(&map);
    let atlas = layout.atlas(&map, &baked);
    let light = BakedLight {
        source: file.lighting_key(),
        rgb: encode(baked.cubes.into_iter().flatten().chain(atlas)),
    };
    let mut document: serde_json::Value = serde_json::from_slice(&raw)?;
    document["baked_light"] = serde_json::to_value(light)?;
    let bytes = serde_json::to_vec(&document)?;
    if bytes.len() > MAX_LAYOUT_BYTES {
        return Err(io::Error::other("baked layout exceeds transfer limit"));
    }
    let check: MapFile = serde_json::from_slice(&bytes)?;
    if cached(&check.to_range(map.3)?, sun).is_none() {
        return Err(io::Error::other("baked lighting did not round-trip"));
    }
    std::fs::File::create_new(output)?.write_all(&bytes)?;
    println!(
        "Baked {} probes, {} walls and {} lightmap texels into {} bytes",
        baked.grid.len(),
        layout.walls.len(),
        layout.height * WIDTH,
        bytes.len()
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shared_walls_address_separate_charts_inside_texel_centres() {
        let layout = Layout {
            walls: vec![10, 11],
            height: FACE * 2,
        };
        let mut mesh = Mesh::from(Cuboid::default());
        Layout::unwrap_wall(&mut mesh);
        let Some(bevy::mesh::VertexAttributeValues::Float32x2(uv)) =
            mesh.attribute(Mesh::ATTRIBUTE_UV_1)
        else {
            panic!("missing lightmap UVs");
        };
        let first = layout.wall(10).unwrap().0;
        let next = layout.wall(11).unwrap().0;
        assert_eq!(first.max.x, next.min.x);
        for &p in uv {
            let at = Vec2::from(p) * Layout::wall_size();
            assert!(at.fract().abs_diff_eq(Vec2::splat(0.5), 0.0001));
            assert!(at.cmpgt(Vec2::ZERO).all() && at.cmplt(Layout::wall_size()).all());
        }
    }

    #[test]
    fn high_blends_all_eight_probes_and_falls_back_outside() {
        let grid = Grid {
            min: Vec3::ZERO,
            cell: Vec3::ONE,
            count: UVec3::splat(2),
        };
        let baked = Baked {
            grid,
            cubes: (0..8).map(|i| [Vec3::splat(i as f32 * 0.1); 6]).collect(),
            atlas: None,
            seconds: 0.,
        };
        assert!(baked.probe(Vec3::ONE)[2].abs_diff_eq(Vec3::splat(0.35), 1e-5));
        assert!(baked.fill(-Vec3::X).is_none());
        assert_eq!(baked.probe(Vec3::ZERO)[0], Vec3::ZERO);
    }

    #[test]
    fn package_requires_matching_geometry_sky_and_payload_size() {
        let mut file: MapFile =
            serde_json::from_slice(include_bytes!("../assets/maps/range.map.json")).unwrap();
        let level = crate::sim::Level::Range;
        let map = file.to_range(level).unwrap();
        let sun = sun_now(&crate::weather::Atmosphere::of_map(
            file.environment.as_ref(),
        ));
        let count = Grid::around(&map).len() * 6 + Layout::new(&map).height * WIDTH;
        let light = vec3(0.2, 0.4, 0.6);
        file.baked_light = Some(BakedLight {
            source: file.lighting_key(),
            rgb: encode(std::iter::repeat_n(light, count)),
        });
        let loaded = file.to_range(level).unwrap();
        assert!(cached(&loaded, sun).unwrap().cubes[0][0].abs_diff_eq(light, 0.01));
        assert!(
            cached(
                &loaded,
                Sun {
                    ambient: sun.ambient * 0.5,
                    ..sun
                }
            )
            .is_none()
        );
        file.baked_light.as_mut().unwrap().rgb.truncate(4);
        assert!(cached(&file.to_range(level).unwrap(), sun).is_none());
        file.solids[0].color ^= 1;
        assert!(file.to_range(level).unwrap().5.baked_light.is_none());
    }
}
