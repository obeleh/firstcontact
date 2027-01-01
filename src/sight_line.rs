//! How open a map is, which decides the weapons its bots bring.
use super::{Range, vec3};

/// How far one sight line is followed.
const SIGHT_LIMIT: f32 = 150.;

impl Range {
    /// Mean metres a standing soldier sees in every direction around the
    /// map's spawns and hideouts. Measured once for each built map.
    pub fn sight_line(&self) -> f32 {
        *self.5.sight_line.get_or_init(|| {
            let posts: Vec<_> = self
                .5
                .spawns
                .iter()
                .chain(&self.5.hideouts)
                .filter_map(|&[x, z]| self.spawn_point(x, z))
                .collect();
            if posts.is_empty() {
                return 32.;
            }
            // At most 48 posts, spread over the whole list.
            let step = posts.len().div_ceil(48);
            let (mut sum, mut lines) = (0., 0.);
            for &post in posts.iter().step_by(step) {
                let eye = post + vec3(0., 1.6, 0.);
                for turn in 0..16 {
                    let (x, z) = (turn as f32 * std::f32::consts::TAU / 16.).sin_cos();
                    sum += self
                        .ray(eye, vec3(x, 0., z), SIGHT_LIMIT)
                        .map_or(SIGHT_LIMIT, |hit| hit.point.distance(eye));
                    lines += 1.;
                }
            }
            sum / lines
        })
    }
}
