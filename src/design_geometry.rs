//! CPU geometry for the terminal designer. No window, GPU or asset server.
//! Use the GLB scene hierarchy, never follow URIs from a downloaded asset.
use super::*;
use crate::{map_art, sim::Hit};
use maps::{DecalFace as Face, DecalTarget as Target};
use std::collections::{HashMap, VecDeque};

struct Part {
    ordinal: usize,
    object: Option<String>,
    two_sided: bool,
    min: Vec3,
    max: Vec3,
    points: Vec<Vec3>,
    indices: Vec<u32>,
    color: u32,
}
impl Part {
    fn triangles(&self) -> impl Iterator<Item = [Vec3; 3]> + '_ {
        self.indices
            .as_chunks::<3>()
            .0
            .iter()
            .map(|t| t.map(|i| self.points[i as usize]))
    }
}

fn decode(data: &[u8]) -> Option<Vec<Part>> {
    let glb = gltf::Gltf::from_slice(data).ok()?;
    let blob = glb.blob.as_deref()?;
    let scene = glb.scenes().next()?;
    let mut queue: VecDeque<_> = scene.nodes().map(|n| (n, Mat4::IDENTITY, None)).collect();
    let mut parts = vec![];
    let mut ordinal = 0;
    let mut visited = std::collections::HashSet::new();
    let mut budget = 8_000_000usize;
    while let Some((node, parent, ancestor)) = queue.pop_front() {
        if !visited.insert(node.index()) {
            return None;
        }
        let pose = parent * Mat4::from_cols_array_2d(&node.transform().matrix());
        let object = ancestor.or_else(|| node.name().map(str::to_owned));
        queue.extend(node.children().map(|child| (child, pose, object.clone())));
        let Some(mesh) = node.mesh() else { continue };
        for prim in mesh.primitives() {
            let index = ordinal;
            ordinal += 1;
            let mat = prim.material();
            if prim.mode() != gltf::mesh::Mode::Triangles
                || mat.alpha_mode() != gltf::material::AlphaMode::Opaque
                || object.as_deref() == Some("waterwheel")
            {
                continue;
            }
            let read =
                prim.reader(|b| matches!(b.source(), gltf::buffer::Source::Bin).then_some(blob));
            let pos = read.read_positions()?;
            budget = budget.checked_sub(pos.len())?;
            let points: Vec<_> = pos.map(|p| pose.transform_point3(p.into())).collect();
            let indices: Vec<_> = if let Some(ids) = read.read_indices() {
                budget = budget.checked_sub(prim.indices()?.count())?;
                ids.into_u32().collect()
            } else {
                (0..points.len() as u32).collect()
            };
            if indices.iter().any(|&i| i as usize >= points.len()) {
                return None;
            }
            let [r, g, b, _] = mat
                .pbr_metallic_roughness()
                .base_color_factor()
                .map(|v| (v.sqrt() * 255.) as u32);
            parts.push(Part {
                ordinal: index,
                object: object.clone(),
                two_sided: mat.double_sided(),
                min: points.iter().copied().fold(Vec3::INFINITY, Vec3::min),
                max: points.iter().copied().fold(Vec3::NEG_INFINITY, Vec3::max),
                points,
                indices,
                color: r << 16 | g << 8 | b,
            });
        }
    }
    Some(parts)
}

pub(super) struct Art(HashMap<String, Vec<Part>>);

fn boxes(file: &MapFile) -> impl Iterator<Item = (Target, Vec3, Quat, Vec3, u32)> + '_ {
    file.solids
        .iter()
        .enumerate()
        .filter(|(i, s)| s.texturable() && !file.design.removed.solids.contains(i))
        .map(|(i, s)| {
            (
                Target::Solid(i),
                s.pos.into(),
                Quat::from_array(s.rot),
                s.size.into(),
                s.color,
            )
        })
        .chain(
            file.decorations
                .iter()
                .enumerate()
                .filter(|(i, d)| {
                    editing::static_detail(d)
                        && !file.design.removed.decorations.contains(i)
                        && d.material.opacity.unwrap_or(1.) == 1.
                })
                .map(|(i, d)| {
                    (
                        Target::Decoration(i),
                        d.pos.into(),
                        Quat::from_array(d.rot),
                        d.size.into(),
                        d.material.color,
                    )
                }),
        )
}

const FACES: [Face; 6] = [
    Face::Front,
    Face::Back,
    Face::Top,
    Face::Bottom,
    Face::Right,
    Face::Left,
];

impl Art {
    pub fn load(file: &MapFile) -> Self {
        let mut art = HashMap::new();
        for name in file.visual_scene.iter().map(String::as_str).chain(
            file.models
                .iter()
                .filter(|m| m.name.decal_receiver())
                .map(|m| m.name.file()),
        ) {
            if art.contains_key(name) {
                continue;
            }
            let data = map_art::with_scene(name, decode).unwrap_or_else(|| {
                if !map_art::scene_name(name) && !file.models.iter().any(|m| m.name.file() == name)
                {
                    return None;
                }
                decode(&fs::read(std::path::Path::new("assets").join(name)).ok()?)
            });
            art.insert(name.to_owned(), data.unwrap_or_default());
        }
        Self(art)
    }

    fn parts(&self, f: &MapFile, mut visit: impl FnMut(Option<usize>, Mat4, &Part)) {
        let mut draw = |model: Option<usize>, name: &str, pose: Mat4| {
            if let Some(parts) = self.0.get(name) {
                for p in parts {
                    if model.is_none()
                        && p.object
                            .as_ref()
                            .is_some_and(|id| f.scene_objects.get(id).is_some_and(|o| o.removed))
                    {
                        continue;
                    }
                    visit(model, pose, p);
                }
            }
        };
        if let Some(scene) = &f.visual_scene {
            draw(None, scene, Mat4::IDENTITY);
        }
        for (i, m) in f.models.iter().enumerate() {
            draw(
                Some(i),
                m.name.file(),
                Mat4::from_scale_rotation_translation(
                    m.scale.into(),
                    Quat::from_array(m.rot),
                    m.pos.into(),
                ),
            );
        }
    }

    pub fn pick(&self, f: &MapFile, eye: Vec3, dir: Vec3, hit: Option<Hit>) -> Value {
        let mut best = 250.;
        let mut result = Value::Null;
        for (target, center, rot, size, _) in boxes(f) {
            let local = rot.inverse() * (eye - center);
            let ray = rot.inverse() * dir;
            let Some((t, n)) = bounds(local, ray, size * 0.5, best) else {
                continue;
            };
            let Some(face) = FACES.into_iter().find(|f| {
                let (r, u) = f.axes();
                r.cross(u) == n
            }) else {
                continue;
            };
            let (r, u) = face.axes();
            let p = local + t * ray;
            best = t;
            result = json!({"target":target,"id":surface_id(f,target),"point":eye+t*dir,"normal":rot*n,"distance_m":t,"face":face,
               "face_size":[size.dot(r).abs(),size.dot(u).abs()],"offset":[p.dot(r),p.dot(u)],"approximate":matches!(target,Target::Decoration(_))});
        }
        self.parts(f,|model,pose,p|{
            let inv=pose.inverse();
            let origin=inv.transform_point3(eye);
            let ray=inv.transform_vector3(dir);
            if bounds(origin-(p.max+p.min)*0.5,ray,(p.max-p.min)*0.5+Vec3::splat(0.001),best).is_none(){return;}
            for tri in p.triangles(){
                if let Some((t,n))=triangle_hit(tri,origin,ray,best,p.two_sided){
                    best=t;
                    let normal=inv.transpose().transform_vector3(n).normalize();
                    let point=eye+t*dir;
                    let target=mesh_target(f,model,p.ordinal,point,normal,hit);
                    result=json!({"target":target,"id":surface_id(f,target),"face":"front","offset":[0.,0.],"point":point,"normal":normal,"distance_m":t});
                }
            }
        });
        result
    }
}

// A small depth buffer makes inspection possible on machines without a GPU.
// Clip against the near plane first so room-sized floor triangles survive.
const W: usize = 640;
const H: usize = 360;
struct Frame {
    pixels: image::RgbImage,
    depth: Vec<f32>,
    view: Mat4,
    focal: f32,
}

fn rgb(color: u32) -> Vec3 {
    Vec3::new(
        (color >> 16 & 255) as f32,
        (color >> 8 & 255) as f32,
        (color & 255) as f32,
    )
}
impl Frame {
    fn triangle(&mut self, world: [Vec3; 3], color: u32, marks: &[&maps::DecalData]) {
        let [a, b, c] = world;
        let normal = (b - a).cross(c - a).normalize_or_zero();
        let base = rgb(color) * (0.48 + 0.52 * normal.dot(Vec3::new(0.35, 0.86, 0.37)).abs());
        let cam = world.map(|v| self.view.transform_point3(v));
        const NEAR: f32 = -0.05;
        let mut poly = [(Vec3::ZERO, Vec3::ZERO); 4];
        let mut len = 0;
        for i in 0..3 {
            let j = (i + 1) % 3;
            if cam[i].z <= NEAR {
                poly[len] = (cam[i], world[i]);
                len += 1;
            }
            if (cam[i].z <= NEAR) != (cam[j].z <= NEAR) {
                let t = (NEAR - cam[i].z) / (cam[j].z - cam[i].z);
                poly[len] = (cam[i].lerp(cam[j], t), world[i].lerp(world[j], t));
                len += 1;
            }
        }
        for i in 2..len {
            let tri = [poly[0], poly[i - 1], poly[i]];
            let [a, b, c] = tri.map(|(p, _)| {
                Vec2::new(W as f32, H as f32) * 0.5
                    + p.truncate() * Vec2::new(-self.focal, self.focal) / p.z
            });
            let lo = a.min(b).min(c).max(Vec2::ZERO).as_uvec2();
            let hi = a
                .max(b)
                .max(c)
                .ceil()
                .min(Vec2::new(W as f32, H as f32))
                .as_uvec2();
            if lo.x >= hi.x || lo.y >= hi.y {
                continue;
            }
            let m = Mat2::from_cols(b - a, c - a);
            if m.determinant().abs() < 1e-6 {
                continue;
            }
            let inv = m.inverse();
            let z = Vec3::from(tri.map(|(p, _)| -1. / p.z));
            for y in lo.y..hi.y {
                for x in lo.x..hi.x {
                    let uv = inv * (Vec2::new(x as f32 + 0.5, y as f32 + 0.5) - a);
                    let bary = Vec3::new(1. - uv.x - uv.y, uv.x, uv.y);
                    if bary.min_element() < -0.00001 {
                        continue;
                    }
                    let d = bary.dot(z);
                    let old = &mut self.depth[y as usize * W + x as usize];
                    if d <= *old {
                        continue;
                    }
                    *old = d;
                    let mut paint = base;
                    if !marks.is_empty() {
                        let w = bary * z / d;
                        let point = tri[0].1 * w.x + tri[1].1 * w.y + tri[2].1 * w.z;
                        for mark in marks {
                            let Target::Mesh {
                                point: origin,
                                normal,
                                ..
                            } = mark.target
                            else {
                                continue;
                            };
                            let n = Vec3::from(normal);
                            let delta = point - Vec3::from(origin);
                            if delta.dot(n).abs() > 0.075 {
                                continue;
                            }
                            let r = (if n.y.abs() > 0.99 { -Vec3::Z } else { Vec3::Y })
                                .cross(n)
                                .normalize();
                            let uv = Vec2::new(delta.dot(r), delta.dot(n.cross(r)))
                                / Vec2::from(mark.size);
                            if uv.abs().max_element() <= 0.5 {
                                paint = paint.lerp(rgb(mark.color), mark.opacity);
                            }
                        }
                    }
                    self.pixels
                        .put_pixel(x, y, image::Rgb(paint.to_array().map(|v| v as u8)));
                }
            }
        }
    }
}

impl Art {
    pub fn capture(
        &self,
        f: &MapFile,
        camera: Transform,
        angle: f32,
        path: &std::path::Path,
    ) -> Result<()> {
        let mut frame = Frame {
            pixels: image::RgbImage::from_pixel(W as u32, H as u32, image::Rgb([153, 183, 204])),
            depth: vec![0.; W * H],
            view: camera.to_matrix().inverse(),
            focal: H as f32 * 0.5 / (angle * 0.5).tan(),
        };
        if let Some(t) = &f.terrain {
            let point = |x: usize, z: usize| {
                Vec3::new(
                    t.origin[0] + x as f32 * t.cell_size,
                    t.heights[z * t.cols + x],
                    t.origin[1] + z as f32 * t.cell_size,
                )
            };
            for z in 1..t.rows {
                for x in 1..t.cols {
                    let (a, b, c, d) = (
                        point(x - 1, z - 1),
                        point(x, z - 1),
                        point(x, z),
                        point(x - 1, z),
                    );
                    frame.triangle([a, b, c], t.color, &[]);
                    frame.triangle([a, c, d], t.color, &[]);
                }
            }
        }
        for (target, center, rotation, size, color) in boxes(f) {
            for face in FACES {
                let (r, u) = face.axes();
                let n = r.cross(u);
                let origin = center + rotation * (size * n * 0.5);
                if (camera.translation - origin).dot(rotation * n) <= 0. {
                    continue;
                }
                let marks: Vec<_> = f
                    .decals
                    .iter()
                    .filter(|d| d.target == target && d.face == face)
                    .map(|d| {
                        let mut mark = (*d).clone();
                        mark.target = Target::Mesh {
                            model: None,
                            primitive: 0,
                            point: (origin + rotation * (r * d.offset[0] + u * d.offset[1])).into(),
                            normal: (rotation * n).into(),
                        };
                        mark
                    })
                    .collect();
                let refs: Vec<_> = marks.iter().collect();
                let dx = rotation * (size * r * 0.5);
                let dy = rotation * (size * u * 0.5);
                let [a, b, c, d] = [
                    origin - dx - dy,
                    origin + dx - dy,
                    origin + dx + dy,
                    origin - dx + dy,
                ];
                frame.triangle([a, b, c], color, &refs);
                frame.triangle([a, c, d], color, &refs);
            }
        }
        self.parts(f,|model,pose,p|{
            let marks:Vec<_>=f.decals.iter().filter(|d|matches!(d.target,Target::Mesh{model:m,primitive,..} if m==model && primitive==p.ordinal)).collect();
            for tri in p.triangles(){frame.triangle(tri.map(|v|pose.transform_point3(v)),p.color,&marks);}
        });
        frame.pixels.save(path)?;
        Ok(())
    }
}
