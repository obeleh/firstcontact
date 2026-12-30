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

/// The leaf spray tints (make-temple-map.py's `BAMBOO_LEAF`), multiplied
/// into the leaf texture as vertex colours.
const LEAF_TINTS: [u32; 3] = [0xDBE9BE, 0xB9D2AD, 0xF4E8B4];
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
        Aabb::enclosing(
            self.cards()
                .flat_map(|spray| spray.sides)
                .flat_map(|(_, corners)| corners),
        )
        .expect("a culm always has sprays")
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

    /// Where each leaf spray hangs from: the fraction up the culm, the
    /// direction it leans out in (round the culm), its length and how far
    /// it tips out from hanging straight down.
    pub fn sprays(&self) -> Vec<(f32, f32, f32, f32)> {
        let count = 10 + (self.variant as usize * 3) % 5;
        let phase = self.variant as f32 * 1.7;
        (0..count)
            .map(|j| {
                let f = (j as f32 + 0.5) / count as f32;
                let t = 0.38 + 0.6 * f.powf(0.75);
                // Branches alternate round the culm, favouring its outer
                // side, so the arch carries its leaves out over the gap.
                let round = phase + j as f32 * 2.4;
                let around = round.sin() * 2.2;
                let wobble = ((j as f32 * 3.7 + phase).sin() + 1.) * 0.5;
                let length = (1.25 + 0.45 * wobble) * (1. - 0.3 * t) * self.placement().w;
                // Low sprays droop, high ones fan out into the crown.
                let tilt = 0.55 + 0.75 * t * t + 0.2 * wobble;
                (t, around, length, tilt)
            })
            .collect()
    }

    /// The same corners drive the reference mesh and per-plant bounds.
    fn cards(&self) -> impl Iterator<Item = LeafSpray> {
        self.sprays().into_iter().map(|(t, around, length, tilt)| {
            let tangent = self.tangent(t);
            let out_dir = Vec3::Z.cross(tangent);
            let radial = (out_dir * around.cos() + Vec3::Z * around.sin()).normalize();
            // Lean out horizontally, then tip down from there.
            let flat = vec3(radial.x, 0., radial.z).normalize_or(Vec3::X);
            let hang = (flat * tilt.sin() - Vec3::Y * tilt.cos()).normalize();
            let root = self.spine(t) + radial * (self.radius(t) + 0.03);
            let across = Vec3::Y.cross(flat).normalize();
            let sides = [-0.55f32, 0.55].map(|turn| {
                let side = Quat::from_axis_angle(hang, turn) * across;
                let half = side * length * 0.45;
                let normal = (side.cross(hang).normalize() * 0.35 + Vec3::Y).normalize();
                (
                    normal,
                    [
                        root - half,
                        root + half,
                        root - half + hang * length,
                        root + half + hang * length,
                    ],
                )
            });
            LeafSpray { t, radial, sides }
        })
    }

    /// Reference and placed twig roots for CPU picking of the shared mesh.
    pub fn spray_roots(&self) -> Vec<(Vec3, Vec3)> {
        let reference = Self {
            height: REFERENCE_HEIGHT,
            diameter: REFERENCE_DIAMETER,
            ..*self
        };
        reference
            .cards()
            .map(|spray| {
                let root = |plant: &Self| {
                    plant.spine(spray.t) + spray.radial * (plant.radius(spray.t) + 0.03)
                };
                (root(&reference), root(self))
            })
            .collect()
    }

    /// The leaf sprays: two crossed cut-out cards each, their twig ends at
    /// the culm. The normals lean up, as on the other foliage cards, so a
    /// sunlit canopy seen from beneath reads as leaves rather than as
    /// dark cut-outs against the sky.
    pub fn leaves(&self, instances: &mut Instances) -> Mesh {
        let (mut positions, mut normals, mut uvs, mut colors, mut indices) =
            (vec![], vec![], vec![], vec![], vec![]);
        let mut anchors = Vec::new();
        for (j, LeafSpray { t, radial, sides }) in self.cards().enumerate() {
            let anchor = instances.spray(self.spine(t), radial, self.radius(t));
            let tint = super::scene::color(LEAF_TINTS[(self.variant as usize + j) % 3])
                .to_linear()
                .to_f32_array();
            let shade = 0.78 + 0.22 * t;
            let rgba = [tint[0] * shade, tint[1] * shade, tint[2] * shade, 1.];
            for (normal, corners) in sides {
                let base = positions.len() as u32;
                for (corner, uv) in
                    corners
                        .into_iter()
                        .zip([[0., 0.], [1., 0.], [0., 1.], [1., 1.]])
                {
                    positions.push(corner.to_array());
                    anchors.push([anchor, 0.]);
                    normals.push(normal.to_array());
                    uvs.push(uv);
                    colors.push(rgba);
                }
                indices.extend([base, base + 2, base + 1, base + 1, base + 2, base + 3]);
            }
        }
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_1, anchors)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
        .with_inserted_indices(Indices::U32(indices))
    }
}

struct LeafSpray {
    t: f32,
    radial: Vec3,
    sides: [(Vec3, [Vec3; 4]); 2],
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

    pub fn leaf(
        &mut self,
        materials: &mut Assets<StandardMaterial>,
        texture: impl FnOnce() -> Handle<Image>,
    ) -> Handle<StandardMaterial> {
        self.leaf
            .get_or_insert_with(|| {
                materials.add(StandardMaterial {
                    base_color: Color::WHITE,
                    base_color_texture: Some(texture()),
                    // Cut-out cards: the foliage pass tunes the cutoff and
                    // draws both faces.
                    alpha_mode: AlphaMode::Mask(0.5),
                    perceptual_roughness: 0.75,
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
            assert!(width(rings) < 0.3 * width(0), "a blunt tip");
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
        let sprays = culm.sprays();
        assert!(sprays.len() >= 10, "{} sprays", sprays.len());
        let (low, high) = sprays
            .iter()
            .fold((1f32, 0f32), |(lo, hi), s| (lo.min(s.0), hi.max(s.0)));
        assert!(low < 0.45 && high > 0.9, "leaves from {low} to {high}");
        let points = positions(&culm.leaves(&mut Instances::default()));
        assert_eq!(points.len(), sprays.len() * 8);
        for (j, &(t, ..)) in sprays.iter().enumerate() {
            // The top edge's centre of each card is its twig's root.
            for card in 0..2 {
                let at = j * 8 + card * 4;
                let root = (points[at] + points[at + 1]) / 2.;
                let gap = root.distance(culm.spine(t));
                assert!(gap < culm.radius(t) + 0.05, "spray {j} floats {gap} m off");
                let tip = (points[at + 2] + points[at + 3]) / 2.;
                assert!(tip.y < root.y, "spray {j} does not hang down");
            }
        }
    }
}
