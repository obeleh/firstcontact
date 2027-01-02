//! Render-only movement. The simulation, collision and shooting use authoritative poses.
use crate::net::{DT, Pose};
use bevy::prelude::*;
use std::collections::VecDeque;

#[derive(Default)]
pub struct View {
    previous: Option<Vec3>,
    offset: Vec3,
    lead: Vec3,
}

const WALK_LEAD_SECONDS: f32 = 0.030;

impl View {
    pub fn step(&mut self, before: Vec3, correction: Vec3, reset: bool) {
        let start = before + self.offset + self.lead;
        self.lead = Vec3::ZERO;
        // Preserve the predicted path. Ease ordinary corrections at a bounded
        // speed, with faster convergence if the camera gets far from the body.
        self.offset -= correction;
        let error = self.offset.length();
        // Filter millimetre noise gently. Once the error exceeds roughly
        // one walking tick, catch up sooner to limit camera/body separation.
        let urgency = ((error - 0.02) / 0.10).clamp(0., 1.);
        let decay_seconds = 0.095 - 0.05 * urgency;
        let speed = 0.32 + (error - 0.06).max(0.) * 10.;
        self.offset -=
            (self.offset * (1. - (-DT / decay_seconds).exp())).clamp_length_max(speed * DT);
        if reset || self.offset.length() > 0.35 {
            *self = Self::default();
        } else {
            self.previous = Some(start);
        }
    }

    // Lead horizontal travel by 30 ms in open space. At a wall try the
    // old one-tick lead before dropping to zero, to avoid a backwards pop.
    pub fn predict_walk(&mut self, p: &crate::sim::Player, map: &crate::sim::Range) {
        if self.previous.is_none() || p.health.hp == 0 || p.lean.abs() > 0.001 || p.velocity != 0. {
            return;
        }
        let velocity = p.speed.with_y(0.).clamp_length_max(6.);
        if velocity == Vec3::ZERO {
            return;
        }
        for seconds in [WALK_LEAD_SECONDS, DT] {
            let lead = velocity * seconds;
            let target = p.feet + lead + Vec3::Y * 0.015;
            if map.in_bounds(target)
                && !map.overlaps(target, p.height)
                && (self.offset == Vec3::ZERO || !map.overlaps(target + self.offset, p.height))
            {
                self.lead = lead;
                break;
            }
        }
    }
    pub fn smoothing(&self) -> (Vec3, f32, bool) {
        (self.offset, self.lead.length(), self.previous.is_none())
    }
    pub fn residual(&self) -> f32 {
        self.offset.length()
    }

    pub fn eye(&self, current: Vec3, fraction: f32) -> Vec3 {
        self.previous.map_or(current, |from| {
            from.lerp(current + self.offset + self.lead, fraction)
        })
    }
}

/// Bounds of the remote playback delay, in server ticks.
pub const MIN_DELAY: f64 = 2.;
pub const MAX_DELAY: f64 = 6.;
/// Arrivals (received or lost ticks) that the jitter estimate covers, about two seconds.
const WINDOW: usize = 128;
/// Ticks per second by which the delay may shrink once the link has calmed down.
const SHRINK_RATE: f64 = 1.;

/// Remote-player playback. Snapshots are shown a bounded delay behind the newest
/// server tick. The delay follows the measured lateness of snapshot arrivals, so
/// a steady link adds little latency and a jittery or lossy one rarely runs dry.
pub struct Playback {
    frames: VecDeque<(u64, Vec<Pose>)>,
    cursor: Option<f64>,
    view: Option<crate::rewind::View>,
    epoch: std::time::Instant,
    /// Arrival time minus scheduled tick time, in ticks, for each recent tick.
    offsets: VecDeque<f64>,
    delay: f64,
    fixed: bool,
    /// Seconds rendered past the newest snapshot, since creation.
    pub extrapolated: f64,
    /// The poses the last [`Playback::sample`] returned.
    shown: Vec<Pose>,
}

impl Default for Playback {
    fn default() -> Self {
        Self {
            frames: VecDeque::new(),
            cursor: None,
            view: None,
            epoch: std::time::Instant::now(),
            offsets: VecDeque::new(),
            delay: 3.,
            fixed: false,
            extrapolated: 0.,
            shown: vec![],
        }
    }
}

impl Playback {
    /// A playback whose arrivals are timed from `epoch`.
    pub fn since(epoch: std::time::Instant) -> Self {
        Self { epoch, ..default() }
    }

    /// A playback that never adapts, for comparisons.
    pub fn fixed(delay: f64) -> Self {
        Self {
            delay,
            fixed: true,
            ..default()
        }
    }

    pub fn push(&mut self, tick: u64, poses: Vec<Pose>) {
        self.push_on(tick, poses, std::time::Instant::now());
    }

    /// Store a snapshot that arrived at `now`, which a demo sets itself.
    pub fn push_on(&mut self, tick: u64, poses: Vec<Pose>, now: std::time::Instant) {
        let arrival = now.saturating_duration_since(self.epoch).as_secs_f64();
        self.push_at(tick, poses, arrival);
    }

    /// Store a snapshot that arrived `arrival` seconds after this playback started.
    pub fn push_at(&mut self, tick: u64, poses: Vec<Pose>, arrival: f64) {
        if self.frames.back().is_some_and(|(last, _)| *last >= tick) {
            return;
        }
        let arrival = arrival / DT as f64;
        // A lost tick is late until the next snapshot covers its gap.
        let first = self
            .frames
            .back()
            .map_or(tick, |(last, _)| (last + 1).max(tick.saturating_sub(8)));
        for t in first..=tick {
            self.offsets.push_back(arrival - t as f64);
        }
        while self.offsets.len() > WINDOW {
            self.offsets.pop_front();
        }
        self.frames.push_back((tick, poses));
        if self.frames.len() > 16 {
            self.frames.pop_front();
        }
        if !self.fixed {
            let target = self.target();
            // Grow at once (the clock still slews) and shrink slowly.
            self.delay = self.delay.max(target);
        }
    }

    /// One tick to interpolate across, a margin and the 98th percentile
    /// lateness. The playback clock follows the newest snapshot, so lateness
    /// counts from the typical (median) arrival rather than the fastest one.
    fn target(&self) -> f64 {
        let mut late: Vec<f64> = self.offsets.iter().copied().collect();
        late.sort_by(f64::total_cmp);
        let Some(median) = late.get(late.len() / 2) else {
            return MIN_DELAY;
        };
        let p98 = late[late.len() * 98 / 100];
        (1.25 + p98 - median).clamp(MIN_DELAY, MAX_DELAY)
    }

    /// Current playback delay behind the newest server tick, in milliseconds.
    pub fn delay_ms(&self) -> f32 {
        (self.delay * DT as f64 * 1000.) as f32
    }

    /// The server tick, with its fraction, that the last sample showed.
    /// Shots carry it so the server can rewind to what the shooter saw (#162).
    pub fn view(&self) -> Option<crate::rewind::View> {
        self.view
    }

    /// The poses the last sample returned: what the player sees and shoots at.
    pub fn shown(&self) -> &[Pose] {
        &self.shown
    }

    pub fn sample(&mut self, seconds: f32) -> Vec<Pose> {
        self.view = None;
        let poses = self.advance(seconds);
        self.shown.clone_from(&poses);
        poses
    }

    fn advance(&mut self, seconds: f32) -> Vec<Pose> {
        if !self.fixed && !self.offsets.is_empty() {
            let target = self.target();
            self.delay = (self.delay - seconds as f64 * SHRINK_RATE).max(target);
        }
        let Some((tick, latest)) = self.frames.back() else {
            return vec![];
        };
        // Stay the playback delay behind the server. Slew the clock instead of jumping on packet bursts.
        let goal = *tick as f64 - self.delay;
        let cursor = self.cursor.get_or_insert(goal);
        // Each arrival steps the goal by one tick, or two when snapshots come
        // in pairs. Slewing hard on that step pulses remote players' walking
        // speed (#37), so drift within two ticks is pulled back only gently.
        let error = goal - *cursor;
        let drift = error - error.clamp(-1., 1.);
        let rate = (1. + drift * 0.04 + error * 0.005).clamp(0.90, 1.10);
        *cursor = (*cursor + seconds as f64 / DT as f64 * rate)
            .clamp(goal - MAX_DELAY, *tick as f64 + 2.);
        if *cursor > *tick as f64 {
            self.extrapolated += seconds as f64;
        }
        let Some((a, earlier)) = self.frames.iter().rev().find(|(t, _)| *t as f64 <= *cursor)
        else {
            let (first, poses) = self.frames.front().unwrap();
            self.view = Some(crate::rewind::View {
                at: *first as f64,
                a: *first,
                b: *first,
            });
            return poses.clone();
        };
        let Some((b, later)) = self.frames.iter().find(|(t, _)| *t as f64 > *cursor) else {
            self.view = Some(crate::rewind::View {
                at: *cursor,
                a: *tick,
                b: *tick,
            });
            let dt = (*cursor - *tick as f64) as f32 * DT;
            return latest
                .iter()
                .map(|p| crate::rewind::extrapolate(*p, dt))
                .collect();
        };
        self.view = Some(crate::rewind::View {
            at: *cursor,
            a: *a,
            b: *b,
        });
        let t = (*cursor - *a as f64) as f32 / (b - a) as f32;
        crate::rewind::blend(earlier, later, t)
    }
}

/// Server ticks of history the killcam keeps: its replay and the pause
/// before it, with a margin (#252, #872).
pub const RECORDED_TICKS: u64 = crate::net::KILL_LEAD + 4 * 64;

/// The last thirteen seconds of every soldier's pose, the player's own included,
/// and of every shot, for the killcam (#252).
#[derive(Default)]
pub struct Recording {
    pub(crate) track: crate::net::kill_view::Track,
    pub fatal_launcher: Option<(u64, crate::sim::GrenadeBlast)>,
    frames: VecDeque<(u64, Vec<Pose>)>,
    events: VecDeque<crate::net::Event>,
}

impl Recording {
    /// The reliable launch can arrive before or after the fatal snapshot.
    /// Match its tick to the transition, even with dropped UDP frames.
    pub fn launcher_at(&self, death: u64) -> Option<crate::sim::GrenadeBlast> {
        let (tick, blast) = self.fatal_launcher?;
        let (previous, _) = self.frames.iter().rev().find(|(t, _)| *t < death)?;
        (*previous < tick && tick <= death).then_some(blast)
    }

    pub fn push(&mut self, tick: u64, poses: Vec<Pose>) {
        if self.frames.back().is_some_and(|(last, _)| *last >= tick) {
            return;
        }
        self.frames.push_back((tick, poses));
        while self
            .frames
            .front()
            .is_some_and(|(t, _)| t + RECORDED_TICKS < tick)
        {
            self.frames.pop_front();
        }
    }
    pub fn event(&mut self, event: crate::net::Event) {
        let newest = event.tick;
        self.events.push_back(event);
        while self
            .events
            .front()
            .is_some_and(|e| e.tick + RECORDED_TICKS < newest)
        {
            self.events.pop_front();
        }
    }
    /// Everyone's poses at `tick`, blended between the snapshots either side.
    pub fn at(&self, tick: f64) -> Vec<Pose> {
        let mut poses = self.server_at(tick);
        self.track.apply(tick, &mut poses);
        poses
    }
    pub fn oldest(&self) -> u64 {
        self.frames.front().map_or(0, |f| f.0)
    }
    fn server_at(&self, tick: f64) -> Vec<Pose> {
        let Some(later) = self.frames.iter().position(|(t, _)| *t as f64 > tick) else {
            return self.frames.back().map_or(vec![], |(_, p)| p.clone());
        };
        let Some(earlier) = later.checked_sub(1) else {
            return self.frames[0].1.clone();
        };
        let ((a, from), (b, to)) = (&self.frames[earlier], &self.frames[later]);
        crate::rewind::blend(from, to, (tick - *a as f64) as f32 / (b - a) as f32)
    }
    /// Shots fired or landed after tick `from`, up to and including `to`.
    pub fn events(&self, from: u64, to: u64) -> impl Iterator<Item = &crate::net::Event> {
        self.events
            .iter()
            .filter(move |e| e.tick > from && e.tick <= to)
    }
    /// The tick soldier `id` was last seen to go down.
    pub fn death(&self, id: u64) -> Option<u64> {
        let alive = |poses: &[Pose]| poses.iter().find(|p| p.id == id).map(|p| p.alive());
        (1..self.frames.len())
            .rev()
            .find(|&i| {
                alive(&self.frames[i - 1].1) == Some(true)
                    && alive(&self.frames[i].1) == Some(false)
            })
            .map(|i| self.frames[i].0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn small_corrections_are_continuous_but_respawns_snap() {
        let mut view = View::default();
        view.step(Vec3::ZERO, Vec3::X * 0.1, false);
        assert_eq!(view.eye(Vec3::X * 0.1, 0.), Vec3::ZERO);
        assert!(view.eye(Vec3::X * 0.1, 1.).x < 0.03);
        view.step(Vec3::ZERO, Vec3::X, true);
        assert_eq!(view.eye(Vec3::X, 0.), Vec3::X);
    }

    #[test]
    fn small_errors_ease_while_larger_errors_converge_faster() {
        for error in [0.01, 0.12] {
            let mut view = View::default();
            view.step(Vec3::ZERO, Vec3::X * error, false);
            let first = error - view.residual();
            if error < 0.02 {
                assert!(first > 0. && first < 0.002);
            } else {
                assert!(first > 0.01 && first < 0.015);
            }
            for _ in 0..32 {
                let prior = view.residual();
                view.step(Vec3::X * error, Vec3::ZERO, false);
                assert!(view.residual() < prior);
            }
            assert!(view.residual() < 0.001);
        }
    }

    #[test]
    fn running_leads_30_ms_but_never_extends_a_peek_or_jump() {
        let map = crate::sim::Range::default();
        let mut p = crate::sim::Player {
            speed: Vec3::X * 6.,
            ..default()
        };
        let mut view = View::default();
        view.step(p.eye(), Vec3::ZERO, false);
        view.predict_walk(&p, &map);
        assert!((view.smoothing().1 - 0.18).abs() < 0.0001);
        for (lean, velocity) in [(1., 0.), (0., 1.)] {
            p.lean = lean;
            p.velocity = velocity;
            view.step(p.eye(), Vec3::ZERO, false);
            view.predict_walk(&p, &map);
            assert_eq!(view.smoothing().1, 0.);
        }
    }

    #[test]
    fn walk_prediction_is_local_and_stops_before_walls() {
        let mut map = crate::sim::Range::default();
        let mut p = crate::sim::Player {
            speed: Vec3::X * 3.8,
            ..default()
        };
        let mut view = View::default();
        view.step(p.eye(), Vec3::ZERO, false);
        view.predict_walk(&p, &map);
        assert!((view.eye(p.eye(), 1.).x - p.eye().x - 3.8 * 0.030).abs() < 0.0001);
        for speed in [0., -3.8, 3.8] {
            p.speed.x = speed;
            let previous = view.eye(p.eye(), 1.);
            view.step(p.eye(), Vec3::ZERO, false);
            view.predict_walk(&p, &map);
            assert_eq!(view.eye(p.eye(), 0.), previous);
            assert!((view.eye(p.eye(), 1.).x - p.eye().x - speed * 0.030).abs() < 0.0001);
        }
        map.block("wall", p.feet + vec3(0.44, 1., 0.), vec3(0.2, 2., 2.), 0);
        view.step(p.eye(), Vec3::ZERO, false);
        view.predict_walk(&p, &map);
        assert!((view.smoothing().1 - 3.8 * DT).abs() < 0.0001);
        map.block("wall", p.feet + vec3(0.37, 1., 0.), vec3(0.2, 2., 2.), 0);
        view.step(p.eye(), Vec3::ZERO, false);
        view.predict_walk(&p, &map);
        assert_eq!(view.eye(p.eye(), 1.), p.eye());
    }
    /// Replays snapshot arrivals `(tick, seconds)` for a player walking at
    /// 3.8 m/s along X and renders at 144 frames per second.
    struct Replay {
        jumps: usize,
        speed_error: f64,
        extrapolated_ms: f64,
        added_latency_ms: f64,
        final_delay_ms: f32,
    }

    const SPEED: f32 = 3.8;
    const LINK: f64 = 0.03;

    fn replay(mut playback: Playback, arrivals: &[(u64, f64)], end: f64) -> Replay {
        let frame = 1. / 144.;
        let (mut now, mut next, mut previous) = (0., 0, None);
        let (mut jumps, mut latency, mut frames, mut error) = (0, 0., 0, 0.);
        while now < end {
            now += frame;
            while next < arrivals.len() && arrivals[next].1 <= now {
                let tick = arrivals[next].0;
                let pose = Pose {
                    id: 1,
                    hp: 100,
                    feet: Vec3::X * SPEED * tick as f32 * DT,
                    speed: Vec3::X * SPEED,
                    stride: 0.,
                    height: 1.75,
                    lean: 0.,
                    yaw: 0.,
                    pitch: 0.,
                    jumped: false,
                    shuffle: false,
                    reload: 0.,
                    ammo: 0,
                    recoil: 0.,
                    aiming: false,
                    glasses: false,
                    torch: false,
                    rocket: false,
                    limp: crate::injury::Limp::None,
                    action: Default::default(),
                    pistol: false,
                };
                playback.push_at(tick, vec![pose], arrivals[next].1);
                next += 1;
            }
            if now < 1. {
                playback.sample(frame as f32);
                playback.extrapolated = 0.;
                continue;
            }
            let Some(x) = playback.sample(frame as f32).first().map(|p| p.feet.x) else {
                continue;
            };
            if let Some(before) = previous {
                // A step that is visibly off the walking speed is a jump or a freeze.
                let step: f32 = x - before;
                error += ((step / (SPEED * frame as f32) - 1.) as f64).powi(2);
                if (step - SPEED * frame as f32).abs() > SPEED * frame as f32 * 0.5 {
                    jumps += 1;
                }
            }
            previous = Some(x);
            latency += now - LINK - (x / SPEED) as f64;
            frames += 1;
        }
        Replay {
            jumps,
            speed_error: (error / frames as f64).sqrt() * 100.,
            extrapolated_ms: playback.extrapolated * 1000.,
            added_latency_ms: latency / frames as f64 * 1000.,
            final_delay_ms: playback.delay_ms(),
        }
    }

    /// Deterministic uniform noise in [0, 1).
    fn noise(seed: &mut u64) -> f64 {
        *seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (*seed >> 11) as f64 / (1u64 << 53) as f64
    }

    fn traces() -> [(&'static str, Vec<(u64, f64)>); 4] {
        let ticks = 1..=640u64;
        let sent = |t: u64| t as f64 * DT as f64 + LINK;
        let steady = ticks.clone().map(|t| (t, sent(t))).collect();
        let mut seed = 7;
        let mut jittery: Vec<_> = ticks
            .clone()
            .map(|t| (t, sent(t) + noise(&mut seed) * 0.04))
            .collect();
        jittery.sort_by(|a, b| a.1.total_cmp(&b.1));
        // One snapshot in ten held back 50 to 90 ms.
        let mut spiky: Vec<_> = ticks
            .clone()
            .map(|t| {
                let held = noise(&mut seed) < 0.1;
                let extra = noise(&mut seed) * 0.04 + 0.05;
                (t, sent(t) + if held { extra } else { 0. })
            })
            .collect();
        spiky.sort_by(|a, b| a.1.total_cmp(&b.1));
        // Three consecutive snapshots lost every half second.
        let lossy = ticks
            .filter(|t| t % 32 >= 3)
            .map(|t| (t, sent(t)))
            .collect();
        [
            ("steady", steady),
            ("jitter 0-40 ms", jittery),
            ("spikes 10% 50-90", spiky),
            ("burst loss 3/32", lossy),
        ]
    }

    #[test]
    fn adaptive_delay_cuts_latency_when_steady_and_dropouts_when_not() {
        for (name, trace) in traces() {
            let fixed = replay(Playback::fixed(3.), &trace, 10.);
            let adaptive = replay(Playback::default(), &trace, 10.);
            for (mode, r) in [("fixed 3", &fixed), ("adaptive", &adaptive)] {
                println!(
                    "{name:16} {mode:9} jumps {:4}  speed error {:5.1}%  extrapolated {:6.1} ms  added latency {:5.1} ms  delay {:5.1} ms",
                    r.jumps, r.speed_error, r.extrapolated_ms, r.added_latency_ms, r.final_delay_ms
                );
            }
            // Never rougher, and never run dry noticeably more often.
            assert!(adaptive.jumps <= fixed.jumps, "{name}");
            // Growing the delay after a loss slows the clock briefly.
            assert!(adaptive.speed_error <= fixed.speed_error + 0.25, "{name}");
            // Arrival steps must not pulse the walking speed (#37).
            assert!(adaptive.speed_error < 2., "{name}");
            assert!(fixed.speed_error < 2., "{name}");
            assert!(
                adaptive.extrapolated_ms <= fixed.extrapolated_ms + 20.,
                "{name}"
            );
            assert!(adaptive.final_delay_ms <= (MAX_DELAY * DT as f64 * 1000.) as f32);
            if name.starts_with("burst") {
                // Pays some latency to stop freezing through lost bursts.
                assert!(
                    adaptive.extrapolated_ms < fixed.extrapolated_ms / 4.,
                    "{name}"
                );
            } else {
                assert!(
                    adaptive.added_latency_ms < fixed.added_latency_ms - 5.,
                    "{name}"
                );
            }
        }
    }

    #[test]
    fn paired_snapshots_play_back_at_an_even_speed() {
        // The server's sends sometimes coalesce, so two ticks arrive together
        // every other tick. Remote players must still walk at a steady pace.
        let sent = |t: u64| (t + t % 2) as f64 * DT as f64 + LINK;
        let paired: Vec<_> = (1..=640u64).map(|t| (t, sent(t))).collect();
        for (mode, playback) in [
            ("fixed 3", Playback::fixed(3.)),
            ("adaptive", Playback::default()),
        ] {
            let r = replay(playback, &paired, 10.);
            println!(
                "paired {mode:9} jumps {:4}  speed error {:5.2}%  extrapolated {:6.1} ms",
                r.jumps, r.speed_error, r.extrapolated_ms
            );
            assert_eq!(r.jumps, 0, "{mode}");
            assert!(r.speed_error < 1., "{mode}: {:.2}%", r.speed_error);
        }
    }

    #[test]
    fn delay_relaxes_after_jitter_ends() {
        let mut seed = 3;
        let mut trace: Vec<_> = (1..=1280u64)
            .map(|t| {
                let jitter = if t < 256 { noise(&mut seed) * 0.1 } else { 0. };
                (t, t as f64 * DT as f64 + LINK + jitter)
            })
            .collect();
        trace.sort_by(|a, b| a.1.total_cmp(&b.1));
        let early = replay(Playback::default(), &trace[..240], 4.5);
        assert!(early.final_delay_ms > 55., "{}", early.final_delay_ms);
        let late = replay(Playback::default(), &trace, 20.5);
        assert_eq!(late.final_delay_ms, (MIN_DELAY * DT as f64 * 1000.) as f32);
    }

    #[test]
    fn remote_motion_interpolates_bursts_and_freezes_after_two_missing_ticks() {
        let mut buffer = Playback::fixed(3.);
        for tick in 1..=6 {
            buffer.push(
                tick,
                vec![Pose {
                    id: 1,
                    hp: 100,
                    feet: Vec3::X * tick as f32 * DT,
                    speed: Vec3::X,
                    stride: 0.,
                    height: 1.75,
                    lean: 0.,
                    yaw: 0.,
                    pitch: 0.,
                    jumped: false,
                    shuffle: false,
                    reload: 0.,
                    ammo: 0,
                    recoil: 0.,
                    aiming: false,
                    glasses: false,
                    torch: false,
                    rocket: false,
                    limp: crate::injury::Limp::None,
                    action: Default::default(),
                    pistol: false,
                }],
            );
        }
        assert_eq!(buffer.sample(DT * 0.5)[0].feet.x, 3.5 * DT);
        assert_eq!(buffer.sample(2.)[0].feet.x, 8. * DT);
        assert_eq!(buffer.sample(2.)[0].feet.x, 8. * DT);
        let view = buffer.view().unwrap();
        assert_eq!((view.a, view.b, view.at), (6, 6, 8.));
        // A soldier who died with speed on the last snapshot does not slide.
        let mut fallen = buffer.frames.back().unwrap().1[0];
        fallen.hp = 0;
        buffer.push(7, vec![fallen]);
        assert_eq!(buffer.sample(2.)[0].feet.x, 6. * DT);
    }

    #[test]
    fn the_recording_keeps_twelve_seconds_and_finds_the_last_death() {
        let pose = |tick: u64, alive| Pose {
            id: 7,
            hp: if alive { 100 } else { 0 },
            feet: Vec3::X * tick as f32 * 0.01,
            speed: Vec3::ZERO,
            stride: 0.,
            height: 1.75,
            lean: 0.,
            yaw: 0.,
            pitch: 0.,
            jumped: false,
            shuffle: false,
            reload: 0.,
            ammo: 0,
            recoil: 0.,
            aiming: false,
            glasses: false,
            torch: false,
            rocket: false,
            limp: crate::injury::Limp::None,
            action: Default::default(),
            pistol: false,
        };
        let mut recording = Recording::default();
        // Down at 100, back up at 300, down again at 2000.
        for tick in (0..2400).step_by(2) {
            let alive = !(100..300).contains(&tick) && tick < 2000;
            recording.push(tick, vec![pose(tick, alive)]);
        }
        recording.push(10, vec![pose(10, true)]);
        assert_eq!(recording.death(7), Some(2000));
        assert_eq!(recording.death(8), None);
        assert_eq!(recording.at(1901.)[0].feet.x, 19.01);
        assert_eq!(
            recording.at(5000.)[0].feet.x,
            23.98,
            "holds the newest frame"
        );
        let oldest = recording.at(0.)[0].feet.x * 100.;
        assert_eq!(
            oldest.round() as u64,
            2398 - RECORDED_TICKS,
            "trims older frames"
        );
    }
}

#[cfg(test)]
#[test]
#[ignore = "requires a running range at RANGE_TEST_ADDR"]
fn measure_walk() {
    use crate::{
        net::{Client, Input},
        sim::{Player, Range},
    };
    use std::time::{Duration, Instant};
    let ms = std::env::var("RANGE_TEST_LATENCY")
        .unwrap_or_else(|_| "0".into())
        .parse()
        .unwrap();
    let mut link = Client::with_latency(&std::env::var("RANGE_TEST_ADDR").unwrap(), ms).unwrap();
    let mut player = Player::default();
    let mut map = Range::layout();
    let mut view = View::default();
    let mut last = Vec3::ZERO;
    let mut errors = Vec::new();
    let mut corrections = Vec::new();
    let start = Instant::now();
    let mut shots = vec![];
    for tick in 0..832 {
        let target = start + Duration::from_secs_f32(tick as f32 * DT);
        std::thread::sleep(target.saturating_duration_since(Instant::now()));
        let movement = match tick / 128 {
            0 => Vec2::ZERO,
            1 | 5 => Vec2::NEG_Y,
            2 | 6 => Vec2::Y,
            3 => Vec2::X,
            _ => Vec2::NEG_X,
        };
        let before = player.eye();
        let events = link
            .update(
                Input {
                    movement,
                    fire: std::env::var_os("RANGE_TEST_FIRE").is_some() && tick % 48 == 32,
                    calibration: true,
                    ..default()
                },
                &mut player,
                &mut map,
            )
            .unwrap();
        for event in events {
            if event.shooter == link.id {
                shots.push((tick + 1 - event.seq) as f32 * DT * 1000.);
            }
        }
        let old_offset = view.smoothing().0;
        view.step(before, link.shift, false);
        view.predict_walk(&player, &map);
        if let Some(t) = &mut link.trace {
            t.finish(&view, old_offset, link.shift, false);
        }
        for f in [0., 0.5] {
            let eye = view.eye(player.eye(), f);
            if tick >= 128 && tick % 128 >= 32 {
                errors.push(
                    ((eye - last)
                        - vec3(movement.x, 0., movement.y) * crate::sim::WALK_PACE * DT / 2.)
                        .length()
                        * 1000.,
                );
                corrections.push(link.correction * 1000.);
            }
            last = eye;
        }
    }
    println!("Shot confirmations (ms): {shots:?}");
    println!("UDP active: {}", link.udp());
    for (name, mut samples) in [
        ("frame travel error", errors),
        ("reconciliation", corrections),
    ] {
        samples.sort_by(f32::total_cmp);
        let n = samples.len();
        println!(
            "{name} n={n} median={:.3} p95={:.3} p99={:.3} max={:.3} mm",
            samples[n / 2],
            samples[n * 95 / 100],
            samples[n * 99 / 100],
            samples[n - 1]
        );
    }
}
