//! Whole bamboo culms for the Temple groves (#840). A culm decoration
//! (`Shape::Culm`) is drawn as one smoothly curved stalk that tapers from
//! its foot to a fine tip and arches outwards over its upper half, with
//! the nodes of its texture every internode, and as a child mesh of
//! leaf sprays hung from it all the way up the arch. The vertex shader
//! fits a shared curve and sprays to each plant's dimensions in metres.
//! The pair sways about the culm's foot as one decoration.
use super::instances::Instances;
use super::*;
use crate::sim::maps::{Decoration, culm};
use bevy::asset::RenderAssetUsages;
use bevy::camera::primitives::Aabb;
use bevy::mesh::{Indices, PrimitiveTopology};

const LEAF_TINTS: [u32; 6] = [0x395e12, 0x2d531a, 0x46771e, 0x285519, 0x538222, 0x365d13];
/// Distinct curves and leaf layouts. Each culm takes one by its position,
/// so neighbours differ while the meshes stay shared.
const VARIANTS: u32 = culm::BOWS.len() as u32;
const REFERENCE_HEIGHT: f32 = 10.;
const REFERENCE_DIAMETER: f32 = 0.1;

/// How one culm decoration is drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Culm {
    pub height: f32,
    pub diameter: f32,
    pub internodes: u32,
    pub variant: u32,
}

/// Rings and sides round the culm, near and far.
const NEAR: (usize, usize) = (18, 8);
const FAR: (usize, usize) = (7, 5);

impl Culm {
    pub fn new(prop: &Decoration) -> Self {
        Self {
            height: prop.size[1].abs().max(0.5),
            diameter: prop.size[0].abs().max(0.01),
            internodes: prop.texture_repeats.map_or(1., |r| r[1]).max(1.) as u32,
            variant: culm::variant(prop.pos),
        }
    }

    /// The shader scales the arch by height, the tube by diameter, and
    /// the length of the sprays by the square root of the height.
    pub fn placement(&self) -> Vec4 {
        let scale = self.height / REFERENCE_HEIGHT;
        Vec4::new(
            scale,
            self.diameter / REFERENCE_DIAMETER,
            self.internodes as f32,
            scale.sqrt(),
        )
    }

    /// Keep culling tied to the plant in metres, not the reference mesh.
    /// The near and far tubes both fit within a radius of the same arch.
    pub fn stalk_bounds(&self) -> Aabb {
        let margin = Vec3::splat(self.diameter * 0.5);
        Aabb::from_min_max(self.spine(0.) - margin, self.spine(1.) + margin)
    }

    pub fn leaf_bounds(&self) -> Aabb {
        let margin = Vec3::splat(4.3 * self.placement().w);
        Aabb::from_min_max(self.spine(0.37) - margin, self.spine(1.) + margin)
    }

    /// How far the tip bows out from the line of the foot, as a fraction
    /// of the height.
    fn bow(&self) -> f32 {
        culm::BOWS[self.variant as usize]
    }

    /// The centre of the culm at fraction `t` of its height, in the
    /// decoration's frame: the foot at `-height / 2` on the Y axis. It
    /// rises nearly straight and arches towards +X as it climbs.
    pub fn spine(&self, t: f32) -> Vec3 {
        culm::spine(self.variant, self.height, t)
    }

    fn tangent(&self, t: f32) -> Vec3 {
        let h = self.height;
        vec3(self.bow() * h * 2.2 * t.max(1e-4).powf(1.2), h, 0.).normalize()
    }

    /// The culm's radius at fraction `t`: it narrows slowly through the
    /// lower culm and quickly towards the whip-thin tip.
    pub fn radius(&self, t: f32) -> f32 {
        culm::radius(self.diameter, t)
    }

    /// The stalk, as a tube of `rings` rings of `sides` sides, closer
    /// together up the arch where it bends. Its texture goes once round
    /// and repeats once per internode, as on the old cylinders.
    pub fn stalk(&self, (rings, sides): (usize, usize)) -> Mesh {
        let ts: Vec<f32> = (0..=rings)
            .map(|i| 1. - (1. - i as f32 / rings as f32).powf(1.7))
            .collect();
        let mut along = vec![0.];
        for w in ts.windows(2) {
            let last = *along.last().unwrap();
            along.push(last + self.spine(w[0]).distance(self.spine(w[1])));
        }
        let length = *along.last().unwrap();
        let (mut positions, mut normals, mut uvs) = (vec![], vec![], vec![]);
        let mut centres = Vec::new();
        for (&t, &s) in ts.iter().zip(&along) {
            let tangent = self.tangent(t);
            let side = Vec3::Z;
            let out = side.cross(tangent);
            for k in 0..=sides {
                let a = std::f32::consts::TAU * k as f32 / sides as f32;
                let normal = out * a.cos() + side * a.sin();
                positions.push((self.spine(t) + normal * self.radius(t)).to_array());
                centres.push(self.spine(t).xy().to_array());
                normals.push(normal.to_array());
                // Bevy's cylinders run v down the stalk; keep the node
                // ring at the bottom of each internode.
                uvs.push([
                    k as f32 / sides as f32,
                    self.internodes as f32 * (1. - s / length),
                ]);
            }
        }
        let mut indices = vec![];
        let row = sides as u32 + 1;
        for i in 0..rings as u32 {
            for k in 0..sides as u32 {
                let (a, b) = (i * row + k, (i + 1) * row + k);
                indices.extend([a, b + 1, b, a, a + 1, b + 1]);
            }
        }
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_1, centres)
        .with_inserted_indices(Indices::U32(indices))
    }

    /// Alternating branches have more room mid-crown than at the tip.
    fn sprays(&self) -> impl Iterator<Item = (f32, f32, f32, f32)> {
        let count = 20 + (self.variant * 3) % 5;
        let phase = self.variant as f32 * 1.7;
        let scale = self.placement().w;
        (0..count).map(move |j| {
            let f = (j as f32 + 0.4) / count as f32;
            let t = 0.37 + 0.63 * f.powf(0.82);
            let variation = (j as f32 * 4.3 + phase).sin();
            let around = phase + j as f32 * 2.4 + variation * 0.35;
            let length = scale
                * (1.32 + 1.08 * (f * std::f32::consts::PI).sin() - 0.74 * f.powi(4)
                    + 0.25 * variation);
            (t, around, length, 0.25 + 0.45 * f + 0.16 * variation)
        })
    }

    /// Match each shader pivot with its placed position for CPU picking.
    pub fn spray_roots(&self) -> Vec<(Vec3, Vec3)> {
        let reference = Self {
            height: REFERENCE_HEIGHT,
            diameter: REFERENCE_DIAMETER,
            ..*self
        };
        self.sprays()
            .map(|(t, ..)| (reference.spine(t), self.spine(t)))
            .collect()
    }

    /// Build once per shared variant. The shader scales every twig and blade
    /// around its own branch origin, including in shadow and depth passes.
    pub fn leaves(&self, instances: &mut Instances) -> Mesh {
        let mut mesh = Crown::default();
        for (j, (t, around, len, rise)) in self.sprays().enumerate() {
            let out = vec3(around.cos(), 0., around.sin());
            let side = Vec3::Y.cross(out);
            let base = self.spine(t);
            // Put the scaling pivot on the spine, so even thin tips connect.
            mesh.anchor = instances.spray(base, Vec3::ZERO, 0.);
            let mut last = base;
            for k in 1..=5 {
                let u = k as f32 / 5.;
                let bend = (around + u * 2.).sin() * 0.10;
                let node =
                    base + len * (out * u + side * (bend * u) + Vec3::Y * u * (rise - 0.56 * u));
                mesh.twig(last, node, 0.016 - 0.008 * u);
                last = node;

                let hand = if (j + k) % 2 == 0 { 1. } else { -1. };
                let fork = (out + side * hand * (1.3 - u + 0.38 * (around * 1.4 + k as f32).sin())
                    - Vec3::Y * (0.6 * u - 0.24))
                    .normalize();
                let span = (0.51 + 0.18 * (around + k as f32).cos()) * self.placement().w;
                let end = node + fork * span;
                mesh.twig(node, end, 0.006);
                for i in 0..6 {
                    let v = 0.14 + i as f32 * 0.165 + 0.035 * (around + k as f32 + i as f32).sin();
                    let turn = if i % 2 == 0 { 1. } else { -1. };
                    let seed = around + 2.7 * i as f32 + k as f32 * 1.7;
                    let dir = (fork
                        + turn * (1.2 - v) * Vec3::Y.cross(fork)
                        + Vec3::Y * 0.34 * seed.sin())
                    .normalize();
                    let length = (0.45 + 0.12 * seed.cos() - 0.055 * v) * self.placement().w;
                    mesh.blade(
                        node.lerp(end, v),
                        dir,
                        length,
                        seed,
                        (i + j + k) % LEAF_TINTS.len(),
                    );
                }
            }
        }
        mesh.finish()
    }
}

#[derive(Default)]
struct Crown {
    anchor: f32,
    positions: Vec<[f32; 3]>,
    anchors: Vec<[f32; 2]>,
    normals: Vec<[f32; 3]>,
    colors: Vec<[f32; 4]>,
    indices: Vec<u32>,
}

impl Crown {
    fn patch(&mut self, points: &[Vec3], indices: &[u32], normal: Vec3, color: u32) {
        let start = self.positions.len() as u32;
        let tint = super::scene::color(color).to_linear().to_f32_array();
        self.indices.extend(indices.iter().map(|i| start + i));
        for &p in points {
            self.positions.push(p.to_array());
            self.anchors.push([self.anchor, 0.]);
            self.normals.push(normal.to_array());
            self.colors.push(tint);
        }
    }

    fn twig(&mut self, a: Vec3, b: Vec3, r: f32) {
        let axis = (b - a).normalize();
        let side = axis.cross(Vec3::Y).normalize();
        for offset in [side * r, side.cross(axis) * r] {
            self.patch(
                &[a - offset, a + offset, b - offset * 0.7, b + offset * 0.7],
                &[0, 1, 2, 1, 3, 2],
                Vec3::Y,
                0x65582F,
            );
        }
    }

    fn blade(&mut self, root: Vec3, dir: Vec3, len: f32, seed: f32, tint: usize) {
        let side = Quat::from_axis_angle(dir, (seed * 1.77).sin() * 1.23)
            * dir.cross(Vec3::Y).normalize_or(Vec3::X);
        let bend = 0.46 + 0.26 * (seed * 0.73).sin();
        let curl = 0.105 * (seed * 1.3).cos();
        let point = |t: f32| {
            root + len * (dir * t + Vec3::Y * (0.14 * t - bend * t * t) + side * curl * t * t)
        };
        let width = side * len * 0.095;
        let normal = (Vec3::Y + side * 0.49).normalize();
        self.patch(
            &[
                root,
                point(0.20) - 0.75 * width,
                point(0.20) + 0.75 * width,
                point(0.43) - width,
                point(0.43) + width,
                point(0.68) - width * 0.72,
                point(0.68) + width * 0.72,
                point(0.86) - width * 0.34,
                point(0.86) + width * 0.34,
                point(1.),
            ],
            &[
                0, 1, 2, 1, 3, 2, 2, 3, 4, 3, 5, 4, 4, 5, 6, 5, 7, 6, 6, 7, 8, 7, 9, 8,
            ],
            normal,
            LEAF_TINTS[tint],
        );
        let last = self.colors.len();
        for (i, c) in self.colors[last - 10..].iter_mut().enumerate() {
            let brightness = 0.8 + i as f32 * 0.042;
            for x in &mut c[..3] {
                *x *= brightness;
            }
        }
    }

    fn finish(self) -> Mesh {
        let uvs = vec![[0f32, 0.]; self.positions.len()];
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_1, self.anchors)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.colors)
        .with_inserted_indices(Indices::U32(self.indices))
    }
}

/// The meshes of one curve: near and far stalks and the leaves.
pub(super) type CulmMeshes = (Handle<Mesh>, Handle<Mesh>, Handle<Mesh>);

/// Shared meshes for every culm of a map, and the one leaf material.
#[derive(Default)]
pub(super) struct Culms {
    meshes: [Option<CulmMeshes>; VARIANTS as usize],
    leaf: Option<Handle<StandardMaterial>>,
}

impl Culms {
    pub fn meshes(
        &mut self,
        variant: u32,
        meshes: &mut Assets<Mesh>,
        instances: &mut Instances,
    ) -> CulmMeshes {
        self.meshes[variant as usize]
            .get_or_insert_with(|| {
                let culm = Culm {
                    height: REFERENCE_HEIGHT,
                    diameter: REFERENCE_DIAMETER,
                    internodes: 1,
                    variant,
                };
                (
                    meshes.add(super::instances::tinted(culm.stalk(NEAR))),
                    meshes.add(super::instances::tinted(culm.stalk(FAR))),
                    meshes.add(culm.leaves(instances)),
                )
            })
            .clone()
    }

    pub fn leaf(&mut self, materials: &mut Assets<StandardMaterial>) -> Handle<StandardMaterial> {
        self.leaf
            .get_or_insert_with(|| {
                materials.add(StandardMaterial {
                    base_color: Color::WHITE,
                    cull_mode: None,
                    perceptual_roughness: 0.93,
                    reflectance: 0.13,
                    diffuse_transmission: 0.07,
                    ..default()
                })
            })
            .clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::maps::{DecorationMaterial, Shape, Sway, Texture};

    fn culm(height: f32, x: f32) -> Culm {
        Culm::new(&Decoration {
            shape: Shape::Culm,
            material: DecorationMaterial {
                opacity: None,
                color: 0xBFCB98,
                roughness: 0.76,
                metallic: 0.,
                emissive: None,
                texture: Some(Texture::Bamboo),
            },
            pos: [x, height / 2., 3.],
            size: [0.1, height, 0.1],
            rot: [0., 0., 0., 1.],
            texture_repeats: Some([1., (height / 0.38).ceil(), 1.]),
            sway: Some(Sway::Stem),
        })
    }

    fn positions(mesh: &Mesh) -> Vec<Vec3> {
        mesh.attribute(Mesh::ATTRIBUTE_POSITION)
            .unwrap()
            .as_float3()
            .unwrap()
            .iter()
            .map(|&p| Vec3::from_array(p))
            .collect()
    }

    /// Feedback on #840: the culms were straight, even poles, and splitting
    /// them into two straight lengths read as a snapped elbow. The stalk is
    /// now one tube that bends a little at every ring, never sharply, and
    /// tapers all the way to a fine tip.
    #[test]
    fn a_culm_arches_smoothly_and_tapers_to_its_tip() {
        for x in 0..VARIANTS * 4 {
            let culm = culm(10., x as f32 * 0.37);
            let (rings, sides) = NEAR;
            let points = positions(&culm.stalk(NEAR));
            assert_eq!(points.len(), (rings + 1) * (sides + 1));
            let centre = |i: usize| {
                points[i * (sides + 1)..(i + 1) * (sides + 1) - 1]
                    .iter()
                    .sum::<Vec3>()
                    / sides as f32
            };
            let width = |i: usize| centre(i).distance(points[i * (sides + 1)]);
            let mut turned = 0.;
            for i in 1..rings {
                let (a, b) = (centre(i) - centre(i - 1), centre(i + 1) - centre(i));
                let bend = a.angle_between(b).to_degrees();
                assert!(bend < 8., "a {bend:.1} degree kink at ring {i}");
                turned += bend;
                assert!(width(i + 1) < width(i), "ring {i} is not narrower");
            }
            assert!(turned > 5., "a straight pole: it turns {turned:.1} degrees");
            assert!(width(rings) < 0.05 * width(0), "a blunt tip");
            // The foot stands on the decoration's foot, the tip at its top.
            assert!(centre(0).distance(vec3(0., -5., 0.)) < 1e-3);
            assert!((centre(rings).y - 5.).abs() < 1e-3);
            assert!(centre(rings).x > 0.4, "the arch leans outwards");
        }
    }

    /// Every culm carries its leaves up the whole upper half of its arch,
    /// each spray rooted on the stalk itself.
    #[test]
    fn leaf_sprays_hang_from_the_culm_all_the_way_up_its_arch() {
        let culm = culm(9., 1.);
        let sprays: Vec<_> = culm.sprays().collect();
        assert!(sprays.len() >= 10, "{} sprays", sprays.len());
        let (low, high) = sprays
            .iter()
            .fold((1f32, 0f32), |(lo, hi), s| (lo.min(s.0), hi.max(s.0)));
        assert!(low < 0.45 && high > 0.9, "leaves from {low} to {high}");
        let points = positions(&culm.leaves(&mut Instances::default()));
        for &(t, ..) in &sprays {
            assert!(
                points
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .any(|p| ((p[0] + p[1]) * 0.5).distance(culm.spine(t)) < 0.0001)
            );
        }
        let bounds = culm.leaf_bounds();
        assert!(points.iter().all(|p| {
            (bevy::math::Vec3A::from(*p) - bounds.center)
                .abs()
                .cmple(bounds.half_extents)
                .all()
        }));
    }
}
