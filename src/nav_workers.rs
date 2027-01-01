//! Only workers lock the queue and cache. The simulation submits and polls
//! without waiting, and continues local steering while a route is pending.
use super::{Nav, NoRoute, Range, Search, Vec3};
use std::collections::VecDeque;
use std::sync::{
    Arc, Mutex, Weak,
    atomic::{AtomicU64, Ordering},
    mpsc,
};
use std::thread;

type Answer = Result<Vec<Vec3>, NoRoute>;

pub(crate) enum Pending {
    Inline(Search),
    Remote {
        from: Vec3,
        result: mpsc::Receiver<Answer>,
        _interest: Arc<()>,
    },
}

struct Job {
    from: Vec3,
    to: Vec3,
    limit: usize,
    reply: mpsc::SyncSender<Answer>,
    interest: Weak<()>,
}

pub(super) struct Workers {
    generation: u64,
    submit: mpsc::SyncSender<Job>,
    doors: Vec<f32>,
    broken: Vec<bool>,
    _alive: Arc<()>,
}

impl Workers {
    fn changed(&self, map: &Range) -> bool {
        map.doors().len() != self.doors.len()
            || map
                .doors()
                .iter()
                .zip(&self.doors)
                .any(|(door, &open)| !door.swinging() && door.open != open)
            || map
                .5
                .panes
                .iter()
                .map(|p| p.state.broken())
                .ne(self.broken.iter().copied())
    }

    fn new(map: &Range) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        // Only collision geometry is needed. The static snapshot builds its
        // spatial index lazily on the workers and never borrows the live map.
        let mut snapshot = Range::default();
        snapshot.0.clone_from(&map.0);
        snapshot.3 = map.3;
        snapshot.5.terrain = map.5.terrain.clone();
        snapshot.5.collision_trimesh = map.5.collision_trimesh.clone();
        let snapshot = Arc::new(snapshot);
        let (submit, jobs) = mpsc::sync_channel::<Job>(crate::net::MAX_PLAYERS);
        let jobs = Arc::new(Mutex::new(jobs));
        let cache = Arc::new(Mutex::new(Cache::default()));
        let alive = Arc::new(());
        for i in 0..2 {
            let jobs = jobs.clone();
            let cache = cache.clone();
            let scene = snapshot.clone();
            let active = Arc::downgrade(&alive);
            thread::Builder::new()
                .name(format!("bot-nav-{i}"))
                .spawn(move || {
                    let mut nav = Nav::default();
                    loop {
                        let job = jobs.lock().unwrap().recv();
                        let Ok(job) = job else { break };
                        if active.strong_count() == 0 {
                            break;
                        }
                        if job.interest.strong_count() == 0 {
                            continue;
                        }
                        // Bound retained grid memory on large, open maps.
                        if nav.edges.len() > 400_000 {
                            nav = Nav::default();
                        }
                        let answer = solve(&mut nav, &scene, &cache, &job, &active);
                        if let Some(result) = answer {
                            let _ = job.reply.try_send(result);
                        }
                    }
                })
                .expect("start bot navigation worker");
        }
        Self {
            generation: NEXT.fetch_add(1, Ordering::Relaxed),
            submit,
            doors: map.doors().iter().map(|d| d.open).collect(),
            broken: map.5.panes.iter().map(|p| p.state.broken()).collect(),
            _alive: alive,
        }
    }
}

#[derive(Default)]
struct Cache(VecDeque<(Vec3, Vec3, Vec<Vec3>)>);

fn solve(
    nav: &mut Nav,
    map: &Range,
    cache: &Mutex<Cache>,
    job: &Job,
    active: &Weak<()>,
) -> Option<Answer> {
    let candidate = cache
        .lock()
        .unwrap()
        .0
        .iter()
        .rev()
        .find(|(from, to, _)| *to == job.to && from.distance_squared(job.from) < 1.)
        .cloned();
    if let Some((from, _, points)) = candidate
        && (from == job.from || points.first().is_some_and(|p| nav.clear(map, job.from, *p)))
    {
        return Some(Ok(points));
    }
    let mut search = match nav.plan(map, job.from, job.to) {
        Ok(search) => search,
        Err(e) => return Some(Err(e)),
    };
    search.limit = job.limit;
    while active.strong_count() != 0 && job.interest.strong_count() != 0 {
        nav.begin_tick();
        if let Some(result) = nav.advance(map, &mut search) {
            if let Ok(points) = &result {
                let mut cache = cache.lock().unwrap();
                if cache.0.len() >= 128 {
                    cache.0.pop_front();
                }
                cache.0.push_back((job.from, job.to, points.clone()));
            }
            return Some(result);
        }
    }
    None
}

impl Nav {
    pub(crate) fn prepare_workers(&mut self, map: &Range) {
        if self.workers.as_ref().is_none_or(|w| w.changed(map)) {
            self.workers = Some(Workers::new(map));
        }
    }

    pub(crate) fn generation(&self) -> u64 {
        self.workers.as_ref().map_or(0, |w| w.generation)
    }

    pub(crate) fn request(
        &mut self,
        map: &Range,
        from: Vec3,
        to: Vec3,
    ) -> Option<Result<Pending, NoRoute>> {
        self.request_within(map, from, to, crate::nav::SEARCH_LIMIT)
    }

    /// [`Nav::request`] that gives up as `TooFar` after `limit` cells, for
    /// checks that must not tie up the workers.
    pub(crate) fn request_within(
        &mut self,
        map: &Range,
        from: Vec3,
        to: Vec3,
        limit: usize,
    ) -> Option<Result<Pending, NoRoute>> {
        let Some(workers) = &self.workers else {
            return Some(self.plan(map, from, to).map(|mut search| {
                search.limit = limit;
                Pending::Inline(search)
            }));
        };
        let (reply, result) = mpsc::sync_channel(1);
        let interest = Arc::new(());
        let job = Job {
            from,
            to,
            limit,
            reply,
            interest: Arc::downgrade(&interest),
        };
        match workers.submit.try_send(job) {
            Ok(()) => Some(Ok(Pending::Remote {
                from,
                result,
                _interest: interest,
            })),
            Err(mpsc::TrySendError::Full(_)) => None,
            Err(mpsc::TrySendError::Disconnected(_)) => {
                self.workers = None;
                None
            }
        }
    }

    pub(crate) fn obsolete(pending: &Pending, feet: Vec3) -> bool {
        matches!(pending, Pending::Remote { from, .. } if feet.distance_squared(*from) >= 4.)
    }

    pub(crate) fn poll(&mut self, map: &Range, pending: &mut Pending) -> Option<Answer> {
        match pending {
            Pending::Inline(search) => self.advance(map, search),
            Pending::Remote { result, .. } => match result.try_recv() {
                Ok(answer) => Some(answer),
                Err(mpsc::TryRecvError::Empty) => None,
                _ => Some(Err(NoRoute::Nowhere)),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nav::tests::yard;
    use std::time::Duration;

    #[test]
    fn doorway_search_runs_off_tick_and_reuses_the_route() {
        let map = yard();
        let from = Vec3::new(8., 0., -10.);
        let to = Vec3::new(8., 0., -1.);
        let mut nav = Nav::with_budget(0);
        nav.prepare_workers(&map);
        let Pending::Remote {
            result, _interest, ..
        } = nav.request(&map, from, to).unwrap().unwrap()
        else {
            panic!("inline search")
        };
        let path = result
            .recv_timeout(Duration::from_secs(5))
            .unwrap()
            .unwrap();
        assert_eq!(nav.total.expanded, 0);
        assert!(path.iter().any(|p| p.x.abs() < 0.6));

        // A second worker with a cold grid should need no search.
        let cache = Mutex::new(Cache::default());
        let job = Job {
            from,
            to,
            limit: crate::nav::SEARCH_LIMIT,
            reply: mpsc::sync_channel(1).0,
            interest: Arc::downgrade(&_interest),
        };
        cache.lock().unwrap().0.push_back((from, to, path.clone()));
        let mut second = Nav::default();
        assert_eq!(
            solve(&mut second, &map, &cache, &job, &job.interest)
                .unwrap()
                .unwrap(),
            path
        );
        assert_eq!(second.total.searches, 0);
    }

    #[test]
    fn opening_a_door_retires_the_old_grid_and_routes() {
        let mut map = yard();
        map.add_door(&crate::sim::maps::DoorData {
            hinge: [-0.45, 0., -6.],
            yaw: 0.,
            size: [0.9, 2.1, 0.05],
            swing: std::f32::consts::FRAC_PI_2,
            open: false,
            color: 0,
            painted: false,
            style: None,
            locked: false,
            material: None,
        });
        let mut nav = Nav::default();
        nav.prepare_workers(&map);
        let old = nav.generation();
        map.use_door(0);
        map.swing_doors(&[]);
        nav.prepare_workers(&map);
        assert_eq!(nav.generation(), old);
        for _ in 0..100 {
            map.swing_doors(&[]);
        }
        nav.prepare_workers(&map);
        assert_ne!(nav.generation(), old);
    }
}
