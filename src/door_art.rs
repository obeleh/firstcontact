//! Joinery and ironmongery for styled door leaves (#814): the parts a
//! [`DoorStyle`] adds to a plain leaf, laid out in the leaf's own frame so
//! they swing with it. The leaf is `size` wide (x, from the hinge at
//! `-size.x / 2` to the meeting edge), tall (y) and thick (z), centred on the
//! origin; every part is mirrored onto both faces.

use crate::sim::maps::DoorStyle;
use bevy::math::Vec3;

/// What a part is made of.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Finish {
    /// The leaf's paint, lightened or darkened by the factor.
    Paint(f32),
    /// Dark, glossy glazing.
    Glass,
    /// Black wrought iron: straps and hinges.
    Iron,
    /// Polished brass: pulls.
    Brass,
}

/// One box on a leaf face, centred at `centre`, `tilt` radians about the
/// leaf's z axis.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Part {
    pub centre: Vec3,
    pub size: Vec3,
    pub tilt: f32,
    pub finish: Finish,
}

/// The model that draws a whole leaf of this style in place of a slab and
/// its parts, in the same frame.
pub fn model(style: DoorStyle) -> Option<&'static str> {
    (style == DoorStyle::Firehouse).then_some("embassy-fire-door.glb")
}

/// The parts that dress a leaf of `size` in `style`, on both faces.
pub fn parts(style: DoorStyle, size: Vec3) -> Vec<Part> {
    let front = match style {
        DoorStyle::Panelled => panelled(size),
        DoorStyle::Boarded => boarded(size),
        DoorStyle::Planked => planked(size),
        DoorStyle::Firehouse => return vec![], // drawn from `model`
    };
    front
        .iter()
        .flat_map(|p| {
            let back = Part {
                centre: p.centre * Vec3::new(1., 1., -1.),
                ..*p
            };
            [*p, back]
        })
        .collect()
}

/// A part standing `depth` proud of the front face (+z).
fn on_face(size: Vec3, x: f32, y: f32, w: f32, h: f32, depth: f32, finish: Finish) -> Part {
    Part {
        centre: Vec3::new(x, y, size.z / 2. + depth / 2.),
        size: Vec3::new(w, h, depth),
        tilt: 0.,
        finish,
    }
}

/// A firehouse leaf: stiles and rails framing a glazed top row of three
/// lights and four raised, fielded panels below, with strap hinges and a
/// brass pull at the meeting edge.
fn panelled(size: Vec3) -> Vec<Part> {
    let (w, h) = (size.x, size.y);
    let frame = Finish::Paint(0.74);
    let (stile, top, bottom, mid, lock) = (0.13, 0.13, 0.22, 0.11, 0.1);
    let glaze = (0.24 * h).min(0.7);
    let inner = w - 2. * stile;
    let mut v = vec![
        on_face(size, -w / 2. + stile / 2., 0., stile, h, 0.025, frame),
        on_face(size, w / 2. - stile / 2., 0., stile, h, 0.025, frame),
        on_face(size, 0., h / 2. - top / 2., inner, top, 0.025, frame),
        on_face(size, 0., -h / 2. + bottom / 2., inner, bottom, 0.025, frame),
    ];
    // The glazed row under the top rail: three lights between two bars.
    let glaze_mid = h / 2. - top - glaze / 2.;
    v.push(on_face(
        size,
        0.,
        glaze_mid,
        inner,
        glaze,
        0.006,
        Finish::Glass,
    ));
    for i in [-1., 1.] {
        v.push(on_face(
            size,
            i * inner / 6.,
            glaze_mid,
            0.045,
            glaze,
            0.03,
            frame,
        ));
    }
    let mid_y = h / 2. - top - glaze - mid / 2.;
    v.push(on_face(size, 0., mid_y, inner, mid, 0.025, frame));
    // Four fielded panels below, split by a lock rail and a centre muntin.
    let (low, high) = (-h / 2. + bottom, mid_y - mid / 2.);
    let lock_y = (low + high) / 2.;
    v.push(on_face(size, 0., lock_y, inner, lock, 0.025, frame));
    v.push(on_face(
        size,
        0.,
        (low + high) / 2.,
        0.1,
        high - low,
        0.025,
        frame,
    ));
    let (pw, ph) = ((inner - 0.1) / 2., (high - low - lock) / 2.);
    for sx in [-1., 1.] {
        for sy in [-1., 1.] {
            let (x, y) = (sx * (pw + 0.1) / 2., lock_y + sy * (ph + lock) / 2.);
            // A raised field inside a bevelled margin.
            v.push(on_face(
                size,
                x,
                y,
                pw - 0.12,
                ph - 0.12,
                0.018,
                Finish::Paint(1.14),
            ));
            v.push(on_face(
                size,
                x,
                y,
                pw - 0.2,
                ph - 0.2,
                0.024,
                Finish::Paint(1.3),
            ));
        }
    }
    // On the bottom and mid rails, clear of the glazing.
    v.extend(straps(size, &[-h / 2. + bottom / 2., mid_y], 0.6));
    v.push(pull(size, 0.04, 0.42, Finish::Brass));
    v
}

/// A coach-house leaf: tongue-and-groove boards under a row of glazed
/// lights, three ledges with a braced zig-zag between them, long iron
/// straps on the ledges and an iron pull.
fn boarded(size: Vec3) -> Vec<Part> {
    let (w, h) = (size.x, size.y);
    let mut v = Vec::new();
    // Grooves between boards about 15 cm wide.
    let boards = (w / 0.15).round().max(2.);
    let glaze = 0.42;
    let glaze_top = h / 2. - 0.16;
    for k in 1..boards as usize {
        let x = -w / 2. + k as f32 * w / boards;
        v.push(on_face(size, x, 0., 0.014, h, 0.003, Finish::Paint(0.55)));
    }
    // A framed row of three lights near the head.
    let frame = Finish::Paint(0.9);
    let gy = glaze_top - glaze / 2.;
    let gw = w - 0.24;
    v.push(on_face(size, 0., gy, gw, glaze, 0.006, Finish::Glass));
    v.push(on_face(
        size,
        0.,
        glaze_top + 0.035,
        gw + 0.07,
        0.07,
        0.03,
        frame,
    ));
    v.push(on_face(
        size,
        0.,
        glaze_top - glaze - 0.035,
        gw + 0.07,
        0.07,
        0.03,
        frame,
    ));
    for i in 0..4 {
        let x = -gw / 2. + i as f32 * gw / 3.;
        v.push(on_face(size, x, gy, 0.07, glaze, 0.03, frame));
    }
    // Ledges and the braces between them, rising from the hinge side.
    let ledge = 0.16;
    let ys = [
        -h / 2. + 0.3,
        (-h / 2. + 0.3 + glaze_top - glaze - 0.25) / 2.,
        glaze_top - glaze - 0.25,
    ];
    let lw = w - 0.12;
    for y in ys {
        v.push(on_face(size, 0., y, lw, ledge, 0.03, frame));
    }
    for pair in ys.windows(2) {
        let (x0, y0) = (-lw / 2. + 0.12, pair[0] + ledge / 2.);
        let (x1, y1) = (lw / 2. - 0.12, pair[1] - ledge / 2.);
        let (dx, dy) = (x1 - x0, y1 - y0);
        let mut brace = on_face(
            size,
            (x0 + x1) / 2.,
            (y0 + y1) / 2.,
            (dx * dx + dy * dy).sqrt(),
            0.13,
            0.028,
            frame,
        );
        brace.tilt = dy.atan2(dx);
        v.push(brace);
    }
    v.extend(straps(size, &[ys[0], ys[2]], 0.9 * w));
    v.push(pull(size, 0.05, 0.32, Finish::Iron));
    v
}

/// Unglazed ledged door. Keep the joinery in leaf space, including on narrow doors.
fn planked(size: Vec3) -> Vec<Part> {
    let (w, h) = (size.x, size.y);
    let count = (w / 0.115).round().clamp(3., 24.) as usize;
    let pitch = w / count as f32;
    let mut v = Vec::new();
    for i in 0..count {
        let shade = [0.94, 1.04, 1., 0.97][i % 4];
        v.push(on_face(
            size,
            (i as f32 + 0.5) * pitch - w / 2.,
            0.,
            pitch * 0.973,
            h,
            0.006,
            Finish::Paint(shade),
        ));
    }
    let frame = Finish::Paint(0.82);
    let rail = (h * 0.055).min(0.13);
    let y = h * 0.39;
    for at in [-y, 0., y] {
        v.push(on_face(size, 0., at, w * 0.97, rail, 0.031, frame));
    }
    let dx = w * 0.82;
    let dy = y - rail;
    for at in [-y / 2., y / 2.] {
        let mut brace = on_face(size, 0., at, dx.hypot(dy), rail.min(w * 0.12), 0.027, frame);
        brace.tilt = dy.atan2(dx);
        v.push(brace);
    }
    v.extend(straps(size, &[-y, y], w * 0.36));
    v.push(on_face(
        size,
        w * 0.39,
        0.,
        w * 0.19,
        rail * 0.32,
        0.045,
        Finish::Iron,
    ));
    v
}

/// Iron strap hinges `long` metres out from the hinge edge at heights `ys`,
/// each with its knuckle.
fn straps(size: Vec3, ys: &[f32], long: f32) -> Vec<Part> {
    let w = size.x;
    ys.iter()
        .flat_map(|&y| {
            [
                on_face(
                    size,
                    -w / 2. + long / 2.,
                    y,
                    long,
                    0.065,
                    0.04,
                    Finish::Iron,
                ),
                // A wider, rounded end.
                on_face(
                    size,
                    -w / 2. + long - 0.03,
                    y,
                    0.06,
                    0.1,
                    0.04,
                    Finish::Iron,
                ),
                on_face(size, -w / 2. + 0.025, y, 0.05, 0.16, 0.05, Finish::Iron),
            ]
        })
        .collect()
}

/// An upright pull `inset` in from the meeting edge, `long` tall, on two
/// standoffs.
fn pull(size: Vec3, inset: f32, long: f32, finish: Finish) -> Part {
    let mut p = on_face(
        size,
        size.x / 2. - inset - 0.04,
        -0.05,
        0.03,
        long,
        0.03,
        finish,
    );
    p.centre.z += 0.04;
    p
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEAF: Vec3 = Vec3::new(1.8, 2.78, 0.08);

    fn within(p: &Part, size: Vec3) -> bool {
        let (c, s) = (p.tilt.cos().abs(), p.tilt.sin().abs());
        let half = Vec3::new(
            (p.size.x * c + p.size.y * s) / 2.,
            (p.size.x * s + p.size.y * c) / 2.,
            0.,
        );
        (p.centre.x.abs() + half.x) <= size.x / 2. + 1e-4
            && (p.centre.y.abs() + half.y) <= size.y / 2. + 1e-4
    }

    #[test]
    fn narrow_planked_door_has_two_braces_per_face_and_no_glazing() {
        let size = Vec3::new(0.7, 1.94, 0.036);
        let parts = parts(DoorStyle::Planked, size);
        assert!(
            parts
                .iter()
                .all(|p| within(p, size) && p.finish != Finish::Glass)
        );
        for sign in [-1., 1.] {
            assert_eq!(
                parts
                    .iter()
                    .filter(|p| p.centre.z * sign > 0. && p.tilt > 0.)
                    .count(),
                2
            );
        }
    }

    #[test]
    fn every_style_dresses_both_faces_within_the_leaf() {
        for style in [DoorStyle::Panelled, DoorStyle::Boarded] {
            for size in [LEAF, Vec3::new(1.8, 3.08, 0.08)] {
                let parts = parts(style, size);
                assert!(parts.len() > 20, "{style:?} has {}", parts.len());
                for p in &parts {
                    assert!(within(p, size), "{style:?} {p:?} overhangs the leaf");
                    // Proud of a face, never inside the leaf or far off it.
                    let out = p.centre.z.abs() - p.size.z / 2.;
                    assert!(
                        (size.z / 2. - 1e-4..size.z / 2. + 0.06).contains(&out),
                        "{p:?}"
                    );
                }
                let front = parts.iter().filter(|p| p.centre.z > 0.).count();
                assert_eq!(front * 2, parts.len());
                for finish in [Finish::Glass, Finish::Iron] {
                    assert!(parts.iter().any(|p| p.finish == finish), "{style:?}");
                }
            }
        }
    }

    /// The modelled leaf fills the frame the simulation gives it.
    #[test]
    fn the_firehouse_model_fits_its_leaf() {
        let path = model(DoorStyle::Firehouse).unwrap();
        let glb = gltf::Gltf::open(format!("assets/{path}")).unwrap();
        let (mut lo, mut hi) = (Vec3::INFINITY, Vec3::NEG_INFINITY);
        for part in glb.meshes().flat_map(|m| m.primitives()) {
            let b = part.bounding_box();
            lo = lo.min(b.min.into());
            hi = hi.max(b.max.into());
        }
        let half = LEAF / 2.;
        assert!((lo.truncate() + half.truncate()).length() < 1e-3, "{lo}");
        assert!((hi.truncate() - half.truncate()).length() < 1e-3, "{hi}");
        assert!((0.04..0.11).contains(&hi.z) && (lo.z + hi.z).abs() < 1e-3);
    }

    #[test]
    fn hinges_hang_on_the_hinge_side_and_the_pull_on_the_meeting_edge() {
        for style in [DoorStyle::Panelled, DoorStyle::Boarded] {
            let parts = parts(style, LEAF);
            let knuckles = parts.iter().filter(|p| {
                p.finish == Finish::Iron && p.size.x < 0.06 && (0.12..0.2).contains(&p.size.y)
            });
            assert!(knuckles.clone().count() >= 4);
            assert!(knuckles.clone().all(|p| p.centre.x < -LEAF.x / 2. + 0.1));
            let pull = parts
                .iter()
                .find(|p| {
                    p.finish != Finish::Glass
                        && !matches!(p.finish, Finish::Paint(_))
                        && p.size.y > 0.3
                })
                .unwrap();
            assert!(pull.centre.x > LEAF.x / 2. - 0.15, "{pull:?}");
        }
    }

    #[test]
    fn a_boarded_leaf_braces_rise_from_the_hinge_side() {
        let braces: Vec<_> = parts(DoorStyle::Boarded, LEAF)
            .into_iter()
            .filter(|p| p.tilt != 0. && p.centre.z > 0.)
            .collect();
        assert_eq!(braces.len(), 2);
        assert!(braces.iter().all(|b| (0.3..1.3).contains(&b.tilt)));
    }
}
