//! The bird-themed graffiti mural (#552), painted over a whole wall:
//!
//! - a sprayed dusk sky from indigo through teal to peach, with a pale
//!   ringed sun and drifting spray clouds, covering every bit of the face;
//! - three big swallows in flight, each filled with a two-tone gradient and
//!   feather bands, a white highlight along the leading edge, a thick dark
//!   outline and a plum drop shadow for the 3D graffiti look;
//! - drips running down from the big birds, overspray speckle around their
//!   outlines, a small flock of gulls and a few falling feathers.
//!
//! It has no lettering. The plaster grain, relief and image building are
//! shared with the flag mural in [`super`].

use super::{Art, MAX_TEXELS, TEXELS_PER_M, fbm, hash, srgb_hex};

/// The birds' soft charcoal outline.
const OUTLINE: Vec3 = Vec3::new(0.14, 0.14, 0.15);
use bevy::prelude::*;

/// Sky gradient stops, top to bottom of the wall.
const SKY: [(f32, Vec3); 4] = [
    (0., Vec3::new(0.13, 0.16, 0.29)),
    (0.45, Vec3::new(0.23, 0.39, 0.43)),
    (0.8, Vec3::new(0.72, 0.46, 0.3)),
    (1., Vec3::new(0.6, 0.32, 0.22)),
];
const SUN: Vec3 = Vec3::new(0.85, 0.73, 0.46);
const CLOUD: Vec3 = Vec3::new(0.66, 0.6, 0.6);
/// The 3D drop shadow behind each big bird.
const SHADOW: Vec3 = Vec3::new(0.24, 0.12, 0.2);
const HIGHLIGHT: Vec3 = Vec3::new(0.86, 0.84, 0.78);
const FEATHER: Vec3 = Vec3::new(0.82, 0.78, 0.7);
const GULL: Vec3 = Vec3::new(0.12, 0.13, 0.18);
/// Outline width around a big bird, in metres.
const LINE: f32 = 0.06;
/// The drop shadow's offset down and right, in metres.
const DROP: Vec2 = Vec2::new(0.11, 0.09);

/// A big bird's two paint tones: the shoulders and body, then the tips.
const PALETTES: [(Vec3, Vec3); 3] = [
    (Vec3::new(0.78, 0.58, 0.24), Vec3::new(0.6, 0.2, 0.17)),
    (Vec3::new(0.29, 0.53, 0.52), Vec3::new(0.15, 0.2, 0.33)),
    (Vec3::new(0.84, 0.8, 0.72), Vec3::new(0.44, 0.45, 0.5)),
];

/// Which part of a bird a point is nearest.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Part {
    Body,
    /// A wing, with how far out from the shoulder (`0..1`) and across the
    /// stroke (`-1` leading edge to `1` trailing edge).
    Wing {
        t: f32,
        across: f32,
    },
    Tail,
}

/// A swallow in flight seen from below: wings spread and swept, forked tail.
#[derive(Clone, Copy, Debug)]
pub(super) struct Bird {
    /// Centre on the wall, metres from the top-left corner.
    pub centre: Vec2,
    /// Half the wingspan in metres.
    pub span: f32,
    /// Heading: 0 flies straight up the wall, positive turns right.
    pub heading: f32,
    /// How far the wings sweep up, in half-spans.
    pub lift: f32,
    pub palette: usize,
}

impl Bird {
    /// Signed distance in metres from `p` to the bird (negative inside), and
    /// the nearest part.
    fn sdf(&self, p: Vec2) -> (f32, Part) {
        let (sin, cos) = self.heading.sin_cos();
        let d = (p - self.centre) / self.span;
        // Into the bird's frame, where the head is at -y.
        let l = Vec2::new(d.x * cos + d.y * sin, -d.x * sin + d.y * cos);
        let body = ellipse(l - Vec2::new(0., 0.05), Vec2::new(0.11, 0.42))
            .min(l.distance(Vec2::new(0., -0.42)) - 0.12)
            .min(capsule(l, Vec2::new(0., -0.5), Vec2::new(0., -0.6), 0.03));
        let tail = [-1., 1.]
            .map(|side| capsule(l, Vec2::new(0., 0.38), Vec2::new(side * 0.17, 0.8), 0.05))
            .into_iter()
            .fold(f32::MAX, f32::min);
        let (mut best, mut part) = (body, Part::Body);
        if tail < best {
            (best, part) = (tail, Part::Tail);
        }
        for side in [-1., 1.] {
            let m = Vec2::new(side, 1.);
            let (dist, t, across) = wing(l * m, self.lift);
            if dist < best {
                (best, part) = (dist, Part::Wing { t, across });
            }
        }
        (best * self.span, part)
    }

    /// The paint inside the bird at `p`, given its nearest `part`.
    fn fill(&self, p: Vec2, d: f32, part: Part, s: f32) -> Vec3 {
        let (a, b) = PALETTES[self.palette % PALETTES.len()];
        let spray = 0.92 + 0.12 * fbm(p * 14. + s, 2);
        let colour = match part {
            Part::Wing { t, across } => {
                let mut c = a.lerp(b, t.powf(0.8));
                // Feather bands out along the wing, darker to the trailing
                // edge.
                if (t * 8.).fract() < 0.1 && t > 0.15 {
                    c *= 0.72;
                }
                c *= 1. - 0.18 * across.max(0.);
                // The white highlight along the leading edge.
                if across < -0.55 && d < -0.012 {
                    c = c.lerp(HIGHLIGHT, 0.65);
                }
                c
            }
            Part::Body => {
                let v = ((p - self.centre).length() / (self.span * 0.5)).min(1.);
                a.lerp(b, 0.25 * v)
            }
            Part::Tail => b.lerp(a, 0.2),
        };
        colour * spray
    }

    /// Whether `p` is the bird's eye: white with a dark pupil.
    fn eye(&self, p: Vec2) -> Option<Vec3> {
        let (sin, cos) = self.heading.sin_cos();
        let at = |x: f32, y: f32| {
            self.centre + Vec2::new(x * cos - y * sin, x * sin + y * cos) * self.span
        };
        let r = 0.035 * self.span;
        for side in [-1., 1.] {
            let c = at(side * 0.06, -0.45);
            let dist = p.distance(c);
            if dist < r * 0.5 {
                return Some(OUTLINE);
            }
            if dist < r {
                return Some(HIGHLIGHT);
            }
        }
        None
    }

    /// The wall rectangle the bird, its outline and shadow can reach.
    fn reach(&self) -> (Vec2, Vec2) {
        let pad = Vec2::splat(self.span * 1.25 + LINE + 0.3);
        (self.centre - pad, self.centre + pad + DROP)
    }
}

/// The three big birds and the flock for a wall of `size`, varied by `s`.
pub(super) fn birds(size: Vec2, s: f32) -> [Bird; 3] {
    let jitter = |k: f32| (hash(k + s) - 0.5) * 0.04;
    let span = size.x.min(size.y * 1.7);
    [
        Bird {
            centre: size * Vec2::new(0.3 + jitter(1.), 0.47 + jitter(2.)),
            span: span * 0.21,
            heading: 0.55,
            lift: 0.1,
            palette: 0,
        },
        Bird {
            centre: size * Vec2::new(0.63 + jitter(3.), 0.66 + jitter(4.)),
            span: span * 0.15,
            heading: 0.95,
            lift: -0.05,
            palette: 1,
        },
        Bird {
            centre: size * Vec2::new(0.8 + jitter(5.), 0.28 + jitter(6.)),
            span: span * 0.1,
            heading: 0.3,
            lift: 0.18,
            palette: 2,
        },
    ]
}

/// A drip of paint run down from a big bird's lower edge.
#[derive(Clone, Copy)]
struct Drip {
    x: f32,
    start: f32,
    length: f32,
    width: f32,
    colour: Vec3,
}

/// Width of the wall columns that may each carry one drip.
const DRIP_COLUMN: f32 = 0.06;

/// Paints the bird mural on a wall `size` metres across of colour `wall`.
pub(super) fn paint(size: Vec2, wall: u32, seed: u32) -> Art {
    let scale = TEXELS_PER_M.min(MAX_TEXELS / size.x.max(size.y));
    let (width, height) = (
        (size.x * scale).round().max(8.) as u32,
        (size.y * scale).round().max(8.) as u32,
    );
    let s = seed as f32 * 17.31;
    let base = srgb_hex(wall);
    let big = birds(size, s);
    let gulls = flock(size, s);
    let feathers = falling_feathers(size, s);
    let drips = drips(&big, size, s);
    let n = (width * height) as usize;
    let mut art = Art {
        width,
        height,
        colour: Vec::with_capacity(n),
        relief: Vec::with_capacity(n),
        painted: Vec::with_capacity(n),
    };
    for py in 0..height {
        for px in 0..width {
            let p = Vec2::new(px as f32 + 0.5, py as f32 + 0.5) / scale;
            let grain = fbm(p * 2.2 + s, 4);
            let fine = fbm(p * 19. + s * 1.3, 2);
            let mut relief = 0.2 * grain + 0.08 * fine + 0.1 * fbm(p * 55. + s, 2);
            let plaster = base * (0.84 + 0.22 * grain + 0.08 * fine);
            // Only a few worn flecks let the plaster through the sky.
            let worn = fbm(p * 7. + s * 2.1, 3) < 0.2;
            let (mut colour, mut painted) = if worn {
                (plaster, false)
            } else {
                relief += 0.04;
                (sky(p, size, s) * (0.9 + 0.12 * fine), true)
            };
            if let Some(c) = gulls.iter().find_map(|g| g.paint(p)) {
                colour = c;
                relief += 0.03;
                painted = true;
            }
            if let Some(c) = feathers.iter().find_map(|f| f.paint(p)) {
                colour = c;
                relief += 0.03;
                painted = true;
            }
            if let Some(c) = drip(&drips, p) {
                colour = c;
                relief += 0.04;
                painted = true;
            }
            for bird in &big {
                let (lo, hi) = bird.reach();
                if p.cmplt(lo).any() || p.cmpgt(hi).any() {
                    continue;
                }
                let (d, part) = bird.sdf(p);
                let shadow = bird.sdf(p - DROP).0;
                if d < 0. {
                    colour = bird.eye(p).unwrap_or_else(|| bird.fill(p, d, part, s));
                    relief += 0.07;
                    painted = true;
                } else if d < LINE {
                    colour = OUTLINE;
                    relief += 0.08;
                    painted = true;
                } else if shadow < LINE {
                    colour = SHADOW * (0.92 + 0.1 * fine);
                    relief += 0.05;
                    painted = true;
                } else if d < LINE + 0.18 {
                    // Overspray: fine speckle thinning away from the line.
                    let cell = (p / 0.012).floor();
                    let falloff = 1. - (d - LINE) / 0.18;
                    if hash(cell.x * 7.13 + cell.y * 91.7 + s) < 0.35 * falloff * falloff {
                        colour = colour.lerp(OUTLINE, 0.7);
                        painted = true;
                    }
                }
            }
            art.colour.push(colour);
            art.relief.push(relief * 2.5);
            art.painted.push(painted);
        }
    }
    art
}

/// The sprayed sky at `p`: the dusk gradient, the sun and its halo, and a
/// few soft clouds.
fn sky(p: Vec2, size: Vec2, s: f32) -> Vec3 {
    // A wobble in the bands, as a can sweeps them across.
    let v = (p.y / size.y + 0.03 * (fbm(p * Vec2::new(0.5, 2.) + s, 2) - 0.5)).clamp(0., 1.);
    let i = SKY
        .iter()
        .position(|&(at, _)| at >= v)
        .unwrap_or(SKY.len() - 1)
        .max(1);
    let ((a, ca), (b, cb)) = (SKY[i - 1], SKY[i]);
    let mut c = ca.lerp(cb, ((v - a) / (b - a)).clamp(0., 1.));
    let sun = Vec2::new(size.x * 0.74, size.y * 0.34);
    let r = size.y * 0.17;
    let d = p.distance(sun);
    if d < r {
        // Two rings of a deeper tone inside the disc.
        let ring = d / r;
        let band = (0.55..0.6).contains(&ring) || (0.8..0.85).contains(&ring);
        c = SUN * if band { 0.86 } else { 1. };
    } else if d < r + 0.45 {
        c = c.lerp(SUN, 0.45 * (1. - (d - r) / 0.45).powi(2));
    }
    let cloud = fbm(p * Vec2::new(0.45, 1.6) + Vec2::splat(s * 0.7), 4);
    let high = p.y < size.y * 0.7;
    if high && cloud > 0.62 {
        c = c.lerp(CLOUD, ((cloud - 0.62) * 4.).min(0.5));
    }
    c
}

/// A small gull far off: a dark "m" stroke.
struct Gull {
    centre: Vec2,
    size: f32,
}

impl Gull {
    fn paint(&self, p: Vec2) -> Option<Vec3> {
        let l = (p - self.centre) / self.size;
        if l.abs().max_element() > 1.2 {
            return None;
        }
        let m = Vec2::new(l.x.abs(), l.y);
        let (d, t) = bezier(
            m,
            Vec2::new(0., 0.1),
            Vec2::new(0.45, -0.5),
            Vec2::new(1., 0.1),
        );
        (d < 0.12 * (1. - 0.7 * t)).then_some(GULL)
    }
}

/// A flock of gulls in the open sky, clear of the big birds.
fn flock(size: Vec2, s: f32) -> Vec<Gull> {
    let big = birds(size, s);
    (0..80)
        .map(|i| {
            let k = i as f32 * 3.7 + s;
            Gull {
                centre: size * Vec2::new(0.04 + 0.92 * hash(k), 0.06 + 0.88 * hash(k + 1.3)),
                size: 0.14 + 0.22 * hash(k + 2.9),
            }
        })
        .filter(|g| {
            big.iter()
                .all(|b| g.centre.distance(b.centre) > b.span * 1.15 + g.size)
        })
        .take(16)
        .collect()
}

/// A feather drifting down: a long leaf shape with a dark spine.
struct Feather {
    centre: Vec2,
    length: f32,
    angle: f32,
}

impl Feather {
    fn paint(&self, p: Vec2) -> Option<Vec3> {
        let (sin, cos) = self.angle.sin_cos();
        let d = p - self.centre;
        let l = Vec2::new(d.x * cos + d.y * sin, -d.x * sin + d.y * cos) / self.length;
        if l.x.abs() > 0.6 || l.y.abs() > 0.2 {
            return None;
        }
        // Widest a third of the way from the quill.
        let u = (l.x + 0.5).clamp(0., 1.);
        let half = 0.14 * (u * std::f32::consts::PI).sin().powf(0.7) * (1. - 0.3 * u);
        if (-0.5..0.5).contains(&l.x) && l.y.abs() < half {
            let spine = l.y.abs() < 0.012 || (l.x * 18.).fract() < 0.08;
            return Some(if spine { OUTLINE } else { FEATHER });
        }
        let quill = l.x < -0.45 && l.x > -0.6 && l.y.abs() < 0.012;
        (quill || (-0.5..0.5).contains(&l.x) && l.y.abs() < half + 0.035).then_some(OUTLINE)
    }
}

fn falling_feathers(size: Vec2, s: f32) -> Vec<Feather> {
    [
        (0.12, 0.78),
        (0.47, 0.88),
        (0.5, 0.3),
        (0.9, 0.62),
        (0.08, 0.2),
    ]
    .iter()
    .enumerate()
    .map(|(i, &(x, y))| Feather {
        centre: size * Vec2::new(x, y),
        length: 0.45 + 0.25 * hash(i as f32 + s),
        angle: (hash(i as f32 * 2.1 + s) - 0.5) * 2.4,
    })
    .collect()
}

/// One possible drip per column, run from the lowest fill of a big bird.
fn drips(big: &[Bird], size: Vec2, s: f32) -> Vec<Option<Drip>> {
    let columns = (size.x / DRIP_COLUMN).ceil() as usize;
    (0..columns)
        .map(|c| {
            let k = c as f32 + s;
            if hash(k) < 0.55 {
                return None;
            }
            let x = (c as f32 + 0.3 + 0.4 * hash(k * 1.7)) * DRIP_COLUMN;
            // The lowest point of paint in this column, in 2 cm steps.
            let (bird, start) = big
                .iter()
                .filter_map(|b| {
                    let (lo, hi) = b.reach();
                    if x < lo.x || x > hi.x {
                        return None;
                    }
                    let mut y = hi.y;
                    while y > lo.y {
                        if b.sdf(Vec2::new(x, y)).0 < 0. {
                            return Some((b, y));
                        }
                        y -= 0.02;
                    }
                    None
                })
                .max_by(|a, b| a.1.total_cmp(&b.1))?;
            let (d, part) = bird.sdf(Vec2::new(x, start));
            Some(Drip {
                x,
                start: start - 0.02,
                length: 0.12 + 0.75 * hash(k * 3.1).powi(2),
                width: 0.008 + 0.012 * hash(k * 2.3),
                colour: bird.fill(Vec2::new(x, start), d, part, s) * 0.9,
            })
        })
        .collect()
}

fn drip(drips: &[Option<Drip>], p: Vec2) -> Option<Vec3> {
    let c = (p.x / DRIP_COLUMN).floor();
    let d = (*drips.get(c as usize)?)?;
    let t = (p.y - d.start) / d.length;
    let half = d.width * (1. - 0.6 * t.clamp(0., 1.)) + if t > 0.95 { d.width * 0.4 } else { 0. };
    ((0. ..=1.).contains(&t) && (p.x - d.x).abs() <= half).then_some(d.colour)
}

/// A swept wing from the shoulder out to its tip, in a frame where the
/// right wing points to +x and the head is at -y: distance to its edge
/// (negative inside), how far out the nearest point lies, and where across.
fn wing(l: Vec2, lift: f32) -> (f32, f32, f32) {
    let (d, t) = bezier(
        l,
        Vec2::new(0.06, -0.1),
        Vec2::new(0.55, -0.52 - lift),
        Vec2::new(1.0, -0.22 - lift * 0.5),
    );
    // Broad at the shoulder, a point at the tip, scalloped along the
    // trailing edge where the flight feathers end.
    let thick = 0.2 * (1. - t).powf(0.7) + 0.015;
    let scallop = 0.045 * (t * std::f32::consts::PI * 7.).sin().abs() * (1. - t);
    // Which side of the wing's spine: the leading edge faces the head.
    let tangent = (Vec2::new(0.55, -0.52 - lift) - Vec2::new(0.06, -0.1)).lerp(
        Vec2::new(1.0, -0.22 - lift * 0.5) - Vec2::new(0.55, -0.52 - lift),
        t,
    );
    let on = point(t, lift);
    let side = (l - on).perp_dot(tangent).signum();
    let reach = thick + if side > 0. { 0. } else { scallop };
    let across = (-side * d / reach).clamp(-1., 1.);
    (d - reach, t, across)
}

fn point(t: f32, lift: f32) -> Vec2 {
    let (a, b, c) = (
        Vec2::new(0.06, -0.1),
        Vec2::new(0.55, -0.52 - lift),
        Vec2::new(1.0, -0.22 - lift * 0.5),
    );
    a.lerp(b, t).lerp(b.lerp(c, t), t)
}

/// Distance from `p` to the quadratic curve `a`, `b`, `c` and the curve
/// parameter of the nearest point, by sampling and refining.
fn bezier(p: Vec2, a: Vec2, b: Vec2, c: Vec2) -> (f32, f32) {
    let at = |t: f32| a.lerp(b, t).lerp(b.lerp(c, t), t);
    const N: usize = 16;
    let mut best = (f32::MAX, 0.);
    let mut prev = a;
    for i in 1..=N {
        let t1 = i as f32 / N as f32;
        let next = at(t1);
        let seg = next - prev;
        let h = ((p - prev).dot(seg) / seg.length_squared()).clamp(0., 1.);
        let d = p.distance(prev + seg * h);
        if d < best.0 {
            best = (d, (i as f32 - 1. + h) / N as f32);
        }
        prev = next;
    }
    best
}

/// Approximate signed distance to an axis-aligned ellipse of radii `r`.
fn ellipse(p: Vec2, r: Vec2) -> f32 {
    ((p / r).length() - 1.) * r.min_element()
}

/// Signed distance to a capsule from `a` to `b` of radius `r`.
fn capsule(p: Vec2, a: Vec2, b: Vec2, r: f32) -> f32 {
    let (pa, ba) = (p - a, b - a);
    let h = (pa.dot(ba) / ba.length_squared()).clamp(0., 1.);
    (pa - ba * h).length() - r
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Joe's Garage's west face on Embassy.
    const WALL: Vec2 = Vec2::new(15.98, 7.96);

    fn mural() -> Art {
        paint(WALL, 0xd6b997, 11)
    }

    fn texel(art: &Art, p: Vec2) -> usize {
        let scale = art.width as f32 / WALL.x;
        let (x, y) = ((p.x * scale) as usize, (p.y * scale) as usize);
        y.min(art.height as usize - 1) * art.width as usize + x.min(art.width as usize - 1)
    }

    #[test]
    fn the_paint_covers_the_whole_wall() {
        let art = mural();
        let painted = art.painted.iter().filter(|p| **p).count();
        assert!(
            painted * 10 > art.painted.len() * 9,
            "{painted} of {}",
            art.painted.len()
        );
        // Every 1 m tile of the face carries paint, corners included.
        for tx in 0..WALL.x as usize {
            for ty in 0..WALL.y as usize {
                let tile = (0..10)
                    .flat_map(|i| (0..10).map(move |j| (i, j)))
                    .filter(|(i, j)| {
                        let p = Vec2::new(
                            tx as f32 + 0.05 + 0.1 * *i as f32,
                            ty as f32 + 0.05 + 0.1 * *j as f32,
                        );
                        art.painted[texel(&art, p)]
                    });
                assert!(tile.count() > 60, "bare tile at {tx},{ty}");
            }
        }
    }

    #[test]
    fn three_big_outlined_birds_fly_over_the_sky() {
        let art = mural();
        let s = 11. * 17.31;
        for bird in birds(WALL, s) {
            // Its body is bird paint, not sky.
            let body = art.colour[texel(&art, bird.centre)];
            let sky_there = sky(bird.centre, WALL, s);
            assert!(
                (body - sky_there).abs().max_element() > 0.1,
                "{body} vs {sky_there}"
            );
            // Out along each wing there is paint, and past the tip sky.
            let (sin, cos) = bird.heading.sin_cos();
            let out = |x: f32, y: f32| {
                bird.centre + Vec2::new(x * cos - y * sin, x * sin + y * cos) * bird.span
            };
            for side in [-1., 1.] {
                let mid = out(side * 0.5, -0.4);
                assert!(bird.sdf(mid).0 < 0., "wing at {mid}");
                assert!(bird.sdf(out(side * 1.25, -0.2)).0 > LINE, "past the tip");
            }
            // A dark outline rings it: walk out from the body to the right.
            let mut p = bird.centre;
            while bird.sdf(p).0 < 0. {
                p += Vec2::new(0.005, 0.);
            }
            assert_eq!(art.colour[texel(&art, p + Vec2::new(0.02, 0.))], OUTLINE);
        }
    }

    #[test]
    fn big_birds_cast_a_drop_shadow_and_drip() {
        let art = mural();
        let s = 11. * 17.31;
        let big = birds(WALL, s);
        let shadow = art
            .colour
            .iter()
            .filter(|c| (**c - SHADOW).abs().max_element() < 0.06)
            .count();
        assert!(shadow > 2000, "{shadow}");
        let drips = drips(&big, WALL, s);
        let running = drips.iter().flatten().count();
        assert!(running >= 10, "{running} drips");
        // Each drip starts on its bird's paint.
        for d in drips.iter().flatten() {
            assert!(
                big.iter()
                    .any(|b| b.sdf(Vec2::new(d.x, d.start - 0.02)).0 < 0.03)
            );
        }
    }

    #[test]
    fn the_paint_stays_muted_and_the_wall_is_not_smooth() {
        for c in SKY
            .map(|(_, c)| c)
            .into_iter()
            .chain([SUN, CLOUD, SHADOW, HIGHLIGHT, FEATHER])
            .chain(PALETTES.iter().flat_map(|&(a, b)| [a, b]))
        {
            assert!(c.max_element() < 0.9, "{c}");
        }
        let art = mural();
        let (lo, hi) = art
            .relief
            .iter()
            .fold((f32::MAX, f32::MIN), |(lo, hi), &r| (lo.min(r), hi.max(r)));
        assert!(hi - lo > 0.2, "{lo} {hi}");
    }

    #[test]
    fn a_mural_themed_birds_paints_birds_and_the_default_still_the_flag() {
        use crate::sim::maps::{MuralData, MuralTheme};
        let wall = MuralData {
            pos: [0.; 3],
            yaw: 0.,
            size: WALL.to_array(),
            wall: 0xd6b997,
            seed: 11,
            theme: MuralTheme::Birds,
            cutout: None,
        };
        assert!(super::super::art(&wall).colour == mural().colour);
        let flag = MuralData {
            theme: MuralTheme::default(),
            ..wall
        };
        assert!(super::super::art(&flag).colour == super::super::paint(WALL, 0xd6b997, 11).colour);
    }

    #[test]
    fn a_small_flock_and_feathers_fill_the_open_sky() {
        let s = 11. * 17.31;
        let gulls = flock(WALL, s);
        assert!(gulls.len() >= 8, "{}", gulls.len());
        let art = mural();
        let inked = |c: Vec3| c == GULL;
        assert!(art.colour.iter().filter(|c| inked(**c)).count() > 500);
        assert!(art.colour.iter().filter(|c| **c == FEATHER).count() > 500);
    }
}
