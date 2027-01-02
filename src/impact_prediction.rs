//! Local impact prediction for the player's own rounds (#207). The client
//! flies each round it fires through the map with the shared ballistics and
//! shows its static-surface impact when the bullet would arrive, without
//! waiting a round trip. The server stays the authority: its landed event
//! confirms the prediction, corrects it, or removes it. Rounds that a body
//! could intercept are not predicted; blood, hit markers, damage and kills
//! always wait for the server.
use crate::sim::Shot;
use std::collections::VecDeque;

/// A shot by its shooter and their shot sequence.
pub type Key = (u64, u64);

/// Seconds past its predicted arrival an unconfirmed prediction is kept.
pub const EXPIRY: f32 = 2.;
/// A server impact this close to the predicted one confirms it.
pub const TOLERANCE: f32 = 0.1;
/// Predictions kept at once. Older ones are expired first.
const CAPACITY: usize = 128;

struct Pending {
    key: Key,
    shot: Shot,
    fired: f32,
    arrival: f32,
    shown: bool,
    /// The server announced the round as fired.
    accepted: bool,
}

/// Running prediction accuracy, for the debug overlay.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Counts {
    pub predicted: u64,
    pub matched: u64,
    pub mismatched: u64,
    pub expired: u64,
    /// Predictions the server never fired.
    pub rejected: u64,
    /// Rounds a body could intercept, left to the server.
    pub deferred: u64,
}

impl Counts {
    /// Mismatched predictions as a share of those the server resolved.
    pub fn mismatch_percent(&self) -> Option<f32> {
        let resolved = self.matched + self.mismatched;
        (resolved > 0).then(|| 100. * self.mismatched as f32 / resolved as f32)
    }
}

/// What to do with the server's impact for a shot.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Verdict {
    /// Show the server's impact.
    Show,
    /// The predicted impact already shows it: keep that and skip this one.
    Duplicate,
    /// Remove the predicted impact, then show the server's.
    Correct,
}

#[derive(Default)]
pub struct Predictions {
    pending: VecDeque<Pending>,
    pub counts: Counts,
    /// Seconds from firing to the server's confirmation, last and mean.
    pub latency: Option<(f32, f32)>,
    confirmed: u64,
}

impl Predictions {
    /// Records a round fired at `now`: where and after how long it lands,
    /// or None when the round was deferred to the server.
    pub fn predict(&mut self, key: Key, landing: Option<(Shot, f32)>, now: f32) {
        let Some((shot, flight)) = landing else {
            self.counts.deferred += 1;
            return;
        };
        if self.pending.iter().any(|p| p.key == key) {
            return;
        }
        if self.pending.len() == CAPACITY {
            self.pending.pop_front();
            self.counts.expired += 1;
        }
        self.counts.predicted += 1;
        self.pending.push_back(Pending {
            key,
            shot,
            fired: now,
            arrival: now + flight,
            shown: false,
            accepted: false,
        });
    }

    /// Notes that the server fired a round.
    pub fn accept(&mut self, key: Key) {
        if let Some(p) = self.pending.iter_mut().find(|p| p.key == key) {
            p.accepted = true;
        }
    }

    /// Predicted impacts whose bullets arrive by `now`, each once.
    pub fn arrivals(&mut self, now: f32) -> Vec<(Key, Shot)> {
        self.pending
            .iter_mut()
            .filter(|p| !p.shown && p.arrival <= now)
            .map(|p| {
                p.shown = true;
                (p.key, p.shot)
            })
            .collect()
    }

    /// Resolves a prediction with the server's landed shot and its victim.
    pub fn confirm(&mut self, key: Key, shot: &Shot, victim: Option<u64>, now: f32) -> Verdict {
        let Some(i) = self.pending.iter().position(|p| p.key == key) else {
            return Verdict::Show;
        };
        let p = self.pending.remove(i).unwrap();
        let latency = now - p.fired;
        self.confirmed += 1;
        let mean = self.latency.map_or(latency, |(_, mean)| {
            mean + (latency - mean) / self.confirmed as f32
        });
        self.latency = Some((latency, mean));
        let same = |a: Option<crate::sim::Hit>, b: Option<crate::sim::Hit>| match (a, b) {
            (None, None) => true,
            (Some(a), Some(b)) => a.surface == b.surface && a.point.distance(b.point) <= TOLERANCE,
            _ => false,
        };
        let matched = victim.is_none()
            && shot.strike.is_none()
            && same(p.shot.hit, shot.hit)
            && same(p.shot.entry, shot.entry);
        if matched {
            self.counts.matched += 1;
        } else {
            self.counts.mismatched += 1;
        }
        match (matched, p.shown) {
            (true, true) => Verdict::Duplicate,
            (false, true) => Verdict::Correct,
            (_, false) => Verdict::Show,
        }
    }

    /// Drops predictions the server has not confirmed `EXPIRY` seconds
    /// after their arrival. Returns the shown ones the server never fired,
    /// whose impacts should be removed.
    pub fn expire(&mut self, now: f32) -> Vec<Key> {
        let mut retract = vec![];
        let counts = &mut self.counts;
        self.pending.retain(|p| {
            if now < p.arrival + EXPIRY {
                return true;
            }
            if p.accepted {
                counts.expired += 1;
            } else {
                counts.rejected += 1;
                if p.shown {
                    retract.push(p.key);
                }
            }
            false
        });
        retract
    }

    /// Predictions still awaiting the server.
    pub fn pending(&self) -> usize {
        self.pending.len()
    }

    /// Forgets every prediction, as when the connection is lost.
    pub fn clear(&mut self) {
        self.pending.clear();
    }

    /// One line for the debug overlay.
    pub fn summary(&self) -> String {
        let c = self.counts;
        let mut line = format!(
            "Impact prediction: {} predicted, {} matched, {} mismatched, {} pending, {} expired, {} rejected, {} deferred",
            c.predicted,
            c.matched,
            c.mismatched,
            self.pending(),
            c.expired,
            c.rejected,
            c.deferred
        );
        if let Some(percent) = c.mismatch_percent() {
            line.push_str(&format!(", mismatch {percent:.1}%"));
        }
        if let Some((last, mean)) = self.latency {
            line.push_str(&format!(
                ", confirmed after {:.0} ms (mean {:.0} ms)",
                last * 1000.,
                mean * 1000.
            ));
        }
        line
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::injury::Strike;
    use crate::sim::Hit;
    use bevy::prelude::*;

    fn shot(point: Vec3) -> Shot {
        let hit = Hit {
            surface: 0,
            name: "wall",
            material: crate::sim::material::Material::named("wall"),
            point,
            normal: Vec3::Z,
        };
        Shot {
            tracer: false,
            strike: None,
            eye: Vec3::ZERO,
            aim: point,
            end: point,
            muzzle: Vec3::ZERO,
            hit: Some(hit),
            entry: None,
        }
    }

    #[test]
    fn a_prediction_shows_on_arrival_and_the_server_copy_is_a_duplicate() {
        let mut p = Predictions::default();
        let wall = shot(vec3(0., 1., -85.));
        p.predict((7, 1), Some((wall, 0.1)), 1.);
        assert!(
            p.arrivals(1.05).is_empty(),
            "shown before the bullet arrives"
        );
        let shown = p.arrivals(1.1);
        assert_eq!(shown.len(), 1);
        assert_eq!(shown[0].0, (7, 1));
        assert_eq!(shown[0].1.end, wall.end);
        assert!(p.arrivals(1.2).is_empty(), "shown twice");
        p.accept((7, 1));
        assert_eq!(p.confirm((7, 1), &wall, None, 1.25), Verdict::Duplicate);
        assert_eq!(p.confirm((7, 1), &wall, None, 1.3), Verdict::Show);
        assert_eq!(p.counts.matched, 1);
        assert_eq!(p.pending(), 0);
        assert!((p.latency.unwrap().0 - 0.25).abs() < 1e-5);
        assert_eq!(p.counts.mismatch_percent(), Some(0.));
    }

    #[test]
    fn a_server_impact_elsewhere_or_on_a_body_corrects_the_prediction() {
        let mut p = Predictions::default();
        let wall = shot(vec3(0., 1., -85.));
        let off = shot(vec3(0., 1.3, -85.));
        p.predict((7, 1), Some((wall, 0.1)), 1.);
        p.arrivals(1.1);
        assert_eq!(p.confirm((7, 1), &off, None, 1.2), Verdict::Correct);
        // A soldier who stepped into the path takes the round.
        p.predict((7, 2), Some((wall, 0.1)), 2.);
        p.arrivals(2.1);
        let mut struck = wall;
        struck.strike = Some(Strike {
            region: crate::injury::Region::Chest,
            damage: 40,
            remaining: 60,
            count: 1,
        });
        assert_eq!(p.confirm((7, 2), &struck, Some(3), 2.2), Verdict::Correct);
        // Confirmed before the predicted arrival: the server's impact shows.
        p.predict((7, 3), Some((wall, 0.3)), 3.);
        assert_eq!(p.confirm((7, 3), &off, None, 3.1), Verdict::Show);
        assert!(p.arrivals(4.).is_empty());
        assert_eq!((p.counts.matched, p.counts.mismatched), (0, 3));
        assert_eq!(p.counts.mismatch_percent(), Some(100.));
    }

    #[test]
    fn unconfirmed_predictions_expire_and_unfired_ones_are_removed() {
        let mut p = Predictions::default();
        let wall = shot(vec3(0., 1., -85.));
        p.predict((7, 1), Some((wall, 0.1)), 1.);
        p.predict((7, 2), Some((wall, 0.1)), 1.);
        p.predict((7, 3), None, 1.);
        p.accept((7, 1));
        p.arrivals(1.1);
        assert!(p.expire(1.1 + EXPIRY - 0.01).is_empty());
        assert_eq!(p.pending(), 2);
        assert_eq!(p.expire(1.1 + EXPIRY), vec![(7, 2)]);
        let c = p.counts;
        assert_eq!(
            (c.predicted, c.expired, c.rejected, c.deferred),
            (2, 1, 1, 1)
        );
        assert_eq!(p.pending(), 0);
        assert!(p.summary().contains("1 deferred"));
    }
}
