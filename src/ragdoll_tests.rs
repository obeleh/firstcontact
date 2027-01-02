use super::*;

fn floor() -> Range {
    let mut m = Range::default();
    m.block("floor", vec3(0., -0.1, 0.), vec3(40., 0.2, 40.), 0);
    m
}

#[test]
fn runner_keeps_the_live_stride_and_limb_momentum() {
    let mut motion = History::default();
    let speed = Vec3::NEG_Z * 3.5;
    let rig = Rig::new(STAND_HEIGHT, 0., 0.);
    let dt = 1. / 60.;
    let previous = Figure::new(&rig, 0.6, speed, 0.);
    let f = Figure::new(&rig, 0.7, speed, 0.);
    motion.sample(&previous, 0., dt);
    motion.sample(&f, 0., dt);
    let c = Collapse::new(Some(Region::Head), speed, 0.).with_live(&mut motion);
    let b = &c.island.as_ref().unwrap().links;
    let before = spawn(&previous);
    for j in THIGH {
        let v = speed + (b[j].centre() - before[j].centre()) / dt;
        assert!(b[j].body.linear_velocity.distance(v) < 0.001);
        assert!(
            b[j].at
                .translation
                .distance(f.thighs[usize::from(j == 6)].at.translation)
                < 0.001
        );
    }
    assert!(
        b[3].body
            .linear_velocity
            .distance(b[6].body.linear_velocity)
            > 0.1
    );
}

#[test]
fn slower_frames_follow_the_same_fall() {
    let map = floor();
    let run = |hz: usize| {
        let mut c = Collapse::new(Some(Region::Chest), Vec3::ZERO, 0.);
        for _ in 0..hz {
            c.advance(&map, Transform::IDENTITY, 1. / hz as f32);
        }
        c.island.unwrap().links.map(|link| link.at)
    };
    let fast = run(120);
    for slow in [run(30), run(20)] {
        for (a, b) in fast.iter().zip(slow) {
            assert!(a.translation.distance(b.translation) < 0.001);
        }
    }
}

#[test]
fn front_back_and_side_hits_end_in_distinct_poses() {
    let map = floor();
    let [back, front, side] = [Vec3::Z, Vec3::NEG_Z, Vec3::X].map(|dir| {
        let mut c = Collapse::with_impact(Some(Region::Chest), Some(dir), Vec3::ZERO, 0., 0);
        for _ in 0..180 {
            c.advance(&map, Transform::IDENTITY, 1. / 60.);
        }
        let b = &c.island.as_ref().unwrap().links;
        assert!(b[GUN].centre().distance(b[SKULL].centre()) > 0.4);
        for j in ARM {
            assert!(b[GUN].centre().distance(b[j + 2].centre()) > 0.15);
        }
        b[SKULL].centre()
    });
    assert!(
        back.z > 0.4 && front.z < -0.4 && side.x > 0.4,
        "{back} {front} {side}"
    );
    assert!(side.distance(back) > 0.5 && side.distance(front) > 0.5);
}
const REGIONS: [Region; 8] = [
    Region::Chest,
    Region::Head,
    Region::Thigh,
    Region::UpperArm,
    Region::Shin,
    Region::Forearm,
    Region::Pelvis,
    Region::Abdomen,
];

#[derive(Default)]
struct Peak {
    value: f32,
    at: String,
}

impl Peak {
    fn record(&mut self, value: f32, at: impl FnOnce() -> String) {
        assert!(value.is_finite(), "non-finite sample {}", at());
        if value > self.value {
            self.value = value;
            self.at = at();
        }
    }
}

// The solver runs four times per 30 Hz draw. Compare each joint with its
// parent at every step, including the first after waking an island.
#[derive(Default)]
struct JointAudit {
    previous: Option<[Quat; GUN]>,
    rate: Peak,
}

impl JointAudit {
    fn sample(&mut self, b: &RigBodies, tick: usize) {
        let turns = std::array::from_fn(|i| {
            let l = &b[i];
            let (lo, hi) = l.joint.bounds();
            assert!(
                l.q.cmpge(lo).all() && l.q.cmple(hi).all(),
                "tick {tick} link {i} {:?}",
                l.q
            );
            let q = b[l.parent].at.rotation.inverse() * l.at.rotation;
            if i != CHEST {
                assert!(
                    (q * l.joint.rotation(l.q).inverse())
                        .to_scaled_axis()
                        .length()
                        < 1e-4
                );
                if let Some(old) = &self.previous {
                    let rate = (q * old[i].inverse())
                        .to_scaled_axis()
                        .length()
                        .to_degrees()
                        / H;
                    self.rate
                        .record(rate, || format!("link {i} {:?} tick {tick}", l.joint));
                    assert!(rate <= 400., "{} {rate}", self.rate.at);
                }
            }
            q
        });
        self.previous = Some(turns);
    }
}

fn sweep(h: f32, speed: f32) {
    let m = floor();
    let mut peaks: [Peak; 9] = std::array::from_fn(|_| Peak::default());
    let mut tips = f32::INFINITY;
    let mut hands = Vec::new();
    let mut chests = Vec::new();
    let mut release = Vec::new();
    let mut count = 0;
    for n in 0..8 {
        let dir = Quat::from_rotation_y(n as f32 * std::f32::consts::FRAC_PI_4) * Vec3::Z;
        for region in REGIONS {
            for seed in 0..5 {
                count += 1;
                let mut c =
                    Collapse::with_impact(Some(region), Some(dir), Vec3::NEG_Z * speed, 0., seed)
                        .with_stance(h)
                        .with_stride(seed as f32 * 1.17);
                let mut last_grip = 0.;
                let mut audit = JointAudit::default();
                let mut plants = [None; COUNT];
                for frame in 0..=360 {
                    let root = c.advance(&m, Transform::IDENTITY, if frame == 0 { 0. } else { H });
                    let island = c.island.as_ref().unwrap();
                    let b = &island.links;
                    let at = |i: usize| {
                        format!("{region:?}, hit {n}, seed {seed}, tick {frame}, link {i}")
                    };
                    let gun = b[GUN].centre();
                    let distance = gun.distance(b[CHEST].centre());
                    assert!(distance <= SLING, "{} sling {distance}", at(GUN));
                    if island
                        .grips
                        .iter()
                        .any(|g| !g.broken && c.elapsed < g.duration)
                    {
                        last_grip = c.elapsed;
                    }
                    let mut bottom = [(f32::INFINITY, Vec3::ZERO); COUNT];
                    for shape in &island.shapes {
                        let j = shape.link;
                        for p in shape.ends {
                            let touch = b[j].at.transform_point(p) - Vec3::Y * shape.radius;
                            peaks[0].record(-touch.y, || at(j));
                            if touch.y < bottom[j].0 {
                                bottom[j] = (touch.y, touch);
                            }
                        }
                    }
                    for j in THIGH {
                        for i in [j + 1, j + 2] {
                            // Track the same point on the tread or pad until
                            // it lifts. Rolling onto a new lug is not slip.
                            let link = b[i].at;
                            if let Some((origin, local)) = plants[i] {
                                let point = link.transform_point(local);
                                if point.y > 0.006 {
                                    plants[i] = None;
                                } else {
                                    peaks[1].record(point.xz().distance(origin), || at(i));
                                }
                            }
                            if plants[i].is_none() && bottom[i].0 <= 0.004 {
                                let point = bottom[i].1;
                                plants[i] = Some((
                                    point.xz(),
                                    link.rotation.inverse() * (point - link.translation),
                                ));
                            }
                        }
                    }
                    audit.sample(b, frame);
                    peaks[2].record(audit.rate.value, || {
                        format!("{region:?}, hit {n}, seed {seed}, {}", audit.rate.at)
                    });
                    for (k, a) in island
                        .shapes
                        .iter()
                        .enumerate()
                        .filter(|(_, s)| s.link < GUN)
                    {
                        for z in &island.shapes[..k] {
                            if !collision::collide(a.link, z.link, b) {
                                continue;
                            }
                            let (_, _, gap) = collision::separation(a, z, b);
                            peaks[3].record(-gap, || format!("{} vs {}", at(a.link), z.link));
                        }
                    }
                    let d = c.pose();
                    {
                        for (joint, i, v, lo, hi) in super::super::tests::anatomy(&d) {
                            peaks[4].record((lo - v).max(v - hi), || {
                                format!("{} {} {v}", at(i), joint)
                            });
                        }
                    }
                    use skeleton::*;
                    let bones = solve(&d);
                    let rest = BONES[HEAD].head.distance(BONES[NECK01].head);
                    let reach = bones[HEAD].translation.distance(bones[NECK01].translation);
                    peaks[5].record((reach - rest).abs(), || at(SKULL));
                    for (k, bone) in BONES.iter().enumerate() {
                        let tip = bones[k].transform_point(bone.tail - bone.head);
                        let low = tip.y.min(bones[k].translation.y) + root.translation.y;
                        peaks[6].record(-low, || format!("{} {}", at(k), bone.name));
                    }
                    for j in [
                        FINGER1_3_L,
                        FINGER2_3_L,
                        FINGER3_3_L,
                        FINGER4_3_L,
                        FINGER5_3_L,
                        FINGER1_3_R,
                        FINGER2_3_R,
                        FINGER3_3_R,
                        FINGER4_3_R,
                        FINGER5_3_R,
                    ] {
                        tips = tips.min(
                            bones[j].transform_point(BONES[j].tail - BONES[j].head).y
                                + root.translation.y,
                        );
                    }
                    if h == STAND_HEIGHT && speed == 0. && [2, 4, 6].contains(&n) && frame >= 72 {
                        for i in [FOOT_L, FOOT_R] {
                            let foot = bones[i];
                            let toe = foot.transform_point(BONES[i].tail - BONES[i].head);
                            let hips = (bones[UPPERLEG01_L].translation
                                + bones[UPPERLEG01_R].translation)
                                * 0.5;
                            let lift = toe.y.max(foot.translation.y) - hips.y;
                            peaks[7].record(lift, || at(i));
                        }
                    }
                    if island.quiet >= SLEEP || frame == 360 {
                        let [a, z] = ARM.map(|j| gun.distance(b[j + 2].centre()));
                        hands.push(a.min(z));
                        chests.push(distance);
                        release.push(last_grip + H);
                        assert!((0.2..=0.6).contains(&(last_grip + H)), "{}", at(GUN));
                        for rifle in island.shapes.iter().filter(|s| s.link == GUN) {
                            for helmet in island.shapes.iter().filter(|s| s.link == SKULL) {
                                let gap = collision::separation(rifle, helmet, b).2;
                                assert!(gap >= 0., "{} helmet {gap}", at(GUN));
                            }
                        }
                        if h == STAND_HEIGHT && speed == 0. && n == 4 {
                            // A folded body balancing on its helmet and toe
                            // caps can pass the angle and sleep checks.
                            let seat = b[SEAT].at.translation.y;
                            let straight = THIGH.iter().all(|&j| b[j + 1].q.x < 0.45);
                            assert!(
                                !(straight && seat > 0.45),
                                "{} hip at {seat} m over two straight knees",
                                at(SEAT)
                            );
                        }
                        peaks[8]
                            .record(if island.quiet >= SLEEP { c.elapsed } else { 4. }, || at(0));
                        break;
                    }
                }
            }
        }
    }
    let caps = [0.01, 0.03, 400., 0.01, 0., 0.01, 0.01, 0.02, 3.001];
    let names = [
        "floor",
        "slip",
        "joint rate",
        "self",
        "anatomy",
        "neck",
        "bone",
        "boot",
        "sleep",
    ];
    for (j, p) in peaks.iter().enumerate() {
        println!("h{h} v{speed} {count} {} {:.6} {}", names[j], p.value, p.at);
    }
    println!("h{h} v{speed} lowest gloved fingertip centre {tips:.5} m");
    for (name, mut values) in [("hand", hands), ("chest", chests), ("release", release)] {
        values.sort_by(f32::total_cmp);
        let n = values.len();
        println!(
            "h{h} v{speed} {name} min/median/p95/max {:.4} {:.4} {:.4} {:.4}",
            values[0],
            (values[n / 2 - 1] + values[n / 2]) * 0.5,
            values[n * 95 / 100 - 1],
            values[n - 1]
        );
    }
    assert!(tips >= 0.008);
    assert!(peaks.iter().zip(caps).all(|(p, limit)| p.value <= limit));
}
#[test]
fn standing_deaths() {
    sweep(STAND_HEIGHT, 0.);
}
#[test]
fn crouching_deaths() {
    sweep(1.25, 0.);
}
#[test]
fn prone_deaths() {
    sweep(0.5, 0.);
}
#[test]
fn running_deaths() {
    sweep(STAND_HEIGHT, 3.5);
}

// Test actual link support rather than the old invisible floor-aligned root.
fn land(map: &Range, base: Transform, speed: Vec3) -> (Vec3, Vec3, Vec<(usize, Vec3)>) {
    let mut c = Collapse::new(None, speed, 0.);
    let mut mid = Vec3::ZERO;
    for tick in 1..=360 {
        c.advance(map, base, H);
        let island = c.island.as_ref().unwrap();
        let body = base.transform_point(island.links[CHEST].centre());
        if tick == 30 {
            mid = body
        }
        let cs = contacts(&island.links, &island.shapes, map, base, island.released, H);
        let mut support = Vec::new();
        for a in cs.iter().filter(|a| a.b == COUNT) {
            assert!(
                a.gap >= -0.01,
                "tick {tick}, link {}, depth {}",
                a.a,
                -a.gap
            );
            if a.gap < 0.003 && a.a != GUN && a.normal.y > 0.5 {
                support.push((a.a, base.transform_point(a.point)));
            }
        }
        if island.quiet >= SLEEP {
            assert!(!support.is_empty());
            let saved = island.links.each_ref().map(|l| l.at);
            c.advance(map, base, 0.2);
            assert_eq!(saved, c.island.unwrap().links.map(|l| l.at));
            return (mid, body, support);
        }
    }
    panic!("still moving");
}

#[test]
fn embassy_fall_spans_the_curb_with_both_ends_supported() {
    let map = crate::sim::Level::Embassy.build();
    let (_, _, points) = land(&map, Transform::from_xyz(1.15, 1.5, -4.85), Vec3::ZERO);
    let at = |i| points.iter().find(|(j, _)| *j == i).unwrap().1.y;
    assert!((at(CHEST) - at(THIGH[0] + 2)).abs() > 0.08);
}

#[test]
fn falling_from_a_ledge_keeps_momentum_until_the_floor_catches_the_body() {
    let mut map = floor();
    map.block("ledge", vec3(-1., 0.9, 0.), vec3(2., 0.2, 4.), 0);
    let (mid, end, points) = land(&map, Transform::from_xyz(-0.15, 1., 0.), Vec3::X * 3.);
    assert!(mid.x > 0.25 && mid.y < 2.1 && end.x > mid.x && end.y < 0.35);
    assert!(points.iter().all(|(_, p)| p.y.abs() < 0.01));
}

#[test]
fn oblique_wall_contact_keeps_tangential_motion_and_stops_penetration() {
    let mut map = floor();
    map.block("wall", vec3(0.55, 1., 0.), vec3(0.1, 2., 20.), 0);
    let (mid, end, _) = land(&map, Transform::IDENTITY, vec3(4., 0., -2.));
    assert!(mid.x < 0.4 && end.x < 0.4 && end.z < -0.25);
}

#[test]
fn a_body_lands_on_a_rotated_solid_and_follows_its_slope() {
    let mut map = Range::default();
    map.block("ramp", Vec3::ZERO, vec3(10., 0.2, 10.), 0);
    let tilt = Quat::from_rotation_x(0.28);
    map.solids_mut()[0].pose.rotation = tilt;
    let (_, _, points) = land(&map, Transform::from_xyz(0., 1.8, 0.), Vec3::Y);
    let normal = tilt * Vec3::Y;
    assert!(
        points
            .iter()
            .all(|(_, p)| (normal.dot(*p) - 0.1).abs() < 0.01)
    );
    assert!(points.iter().any(|(_, p)| p.distance(points[0].1) > 0.8));
}

#[test]
fn falling_boot_keeps_the_tread_out_of_the_ground() {
    use kit::Joint;
    let map = floor();
    let kit = gltf::Gltf::open("assets/kit/shin.glb").unwrap();
    let boot = kit.scenes().nth(1).unwrap();
    let mut points = Vec::new();
    for node in boot.nodes() {
        if !matches!(node.name(), Some("shin_272821" | "shin_493e32")) {
            continue;
        }
        let at = Mat4::from_cols_array_2d(&node.transform().matrix());
        for part in node.mesh().unwrap().primitives() {
            let reader = part.reader(|_| kit.blob.as_deref());
            for p in reader.read_positions().unwrap() {
                let p = at.transform_point3(p.into());
                if p.y <= 0.015 {
                    points.push(p);
                }
            }
        }
    }
    assert!(points.len() > 1000);
    let mut worst = (f32::INFINITY, String::new());
    for (height, speed) in [
        (STAND_HEIGHT, 0.),
        (1.25, 0.),
        (0.5, 0.),
        (STAND_HEIGHT, 3.5),
    ] {
        for dir in [Vec3::X, Vec3::NEG_Z, Vec3::Z, Vec3::NEG_X] {
            for seed in 0..5 {
                let mut c = Collapse::with_impact(
                    Some(Region::Chest),
                    Some(dir),
                    Vec3::NEG_Z * speed,
                    0.,
                    seed,
                )
                .with_stance(height)
                .with_stride(seed as f32 * 1.17);
                for frame in 0..90 {
                    let root = c.advance(&map, Transform::IDENTITY, 1. / 30.);
                    let f = c.figure(&collapsed_rig(Health::default(), &c));
                    let pose = dressed(&c, &f);
                    for side in [-1., 1.] {
                        let at = root * pose(&Joint::Boot(side));
                        let up = at.rotation.inverse() * Vec3::Y;
                        let bottom = points
                            .iter()
                            .map(|p| at.translation.y + up.dot(*p))
                            .fold(f32::INFINITY, f32::min);
                        if bottom < worst.0 {
                            worst = (
                                bottom,
                                format!("{height} {speed} {dir} {seed} {frame} {side}"),
                            );
                        }
                    }
                    if c.island.as_ref().unwrap().quiet >= SLEEP {
                        break;
                    }
                }
            }
        }
    }
    println!("Tread minimum {worst:?}");
    assert!(worst.0 >= -0.0001, "{worst:?}");
}

#[test]
#[ignore = "manual timing, run alone in release mode"]
fn time_sixteen_simultaneous_deaths() {
    use std::{hint::black_box, time::Instant};
    let map = crate::sim::Level::Range.build();
    let samples = 5;
    let mut active = 0;
    let mut ticks = 0;
    let mut times = Vec::new();
    let mut starts = Vec::new();
    let mut asleep = 0.;
    let mut elapsed = 0.;
    for run in 0..samples {
        let mut batch = Vec::new();
        for n in 0..16 {
            let base = injury::station(map.5.stations[n % map.5.stations.len()]);
            let dir = Quat::from_rotation_y((n % 8) as f32 * std::f32::consts::FRAC_PI_4) * Vec3::Z;
            let (h, v) = [
                (STAND_HEIGHT, 0.),
                (1.25, 0.),
                (0.5, 0.),
                (STAND_HEIGHT, 3.5),
            ][n % 4];
            let c = Collapse::with_impact(
                Some(REGIONS[(n + run) % 8]),
                Some(base.rotation * dir),
                base.rotation * Vec3::NEG_Z * v,
                base.rotation.to_euler(EulerRot::YXZ).0,
                run as u64,
            )
            .with_stance(h)
            .with_stride(n as f32);
            batch.push((base, c));
        }
        let mut tick = || {
            let now = Instant::now();
            let mut count = 0;
            let mut steps = 0;
            for (base, c) in &mut batch {
                let t = c.elapsed;
                black_box(c.advance(&map, *base, 1. / 60.));
                count += usize::from(c.elapsed > t);
                steps += ((c.elapsed - t) / H).round() as usize;
            }
            (count, steps, now.elapsed().as_secs_f64() * 1000.)
        };
        for frame in 0..180 {
            let (n, s, ms) = tick();
            if n == 0 {
                break;
            }
            if frame == 0 {
                starts.push(ms);
            }
            times.push(ms);
            elapsed += ms;
            active += n;
            ticks += s;
        }
        for _ in 0..120 {
            let (n, _, ms) = tick();
            assert_eq!(n, 0);
            asleep += ms;
        }
    }
    times.sort_by(f64::total_cmp);
    let at = |q: usize| times[(times.len() - 1) * q / 100];
    println!(
        "{samples} batches of 16 on Range, {active} active draws, {ticks} substeps, {:.2} us/active draw, {:.2} us/substep, first frame {starts:.2?} ms, batch p50 {:.2} p95 {:.2} p99 {:.2} max {:.2} ms, sleeping batch {:.3} us",
        elapsed * 1000. / active as f64,
        elapsed * 1000. / ticks as f64,
        at(50),
        at(95),
        at(99),
        at(100),
        asleep * 1000. / (samples * 120) as f64
    );
}

#[test]
fn fallen_belt_and_knee_pads_follow_the_same_bones_as_the_skin() {
    use kit::{Joint, belt_turns, belt_weights};
    use skeleton::{SPINE05, solve};
    let map = floor();
    let at = vec3(-0.15, 0.12, 0.08);
    let ring = belt_turns(&[at.to_array()], &[Vec3::Y.to_array()]);
    for dir in [Vec3::X, Vec3::NEG_Z, Vec3::Z, Vec3::NEG_X] {
        let mut c = Collapse::with_impact(Some(Region::Chest), Some(dir), Vec3::ZERO, 0., 1);
        for _ in 0..90 {
            c.advance(&map, Transform::IDENTITY, 1. / 30.);
            let f = c.figure(&collapsed_rig(Health::default(), &c));
            let pose = dressed(&c, &f);
            let d = c.pose();
            let chest = pose(&Joint::Chest).rotation;
            let seat = solve(&d)[SPINE05].rotation * at;
            let weights = belt_weights(chest, pose(&Joint::Pelvis).rotation);
            let belt = chest
                * ring
                    .iter()
                    .zip(weights)
                    .fold(at, |v, (shape, w)| v + shape.position * w);
            assert!(belt.distance(seat) < 0.001);
            for (i, s) in SIDES.into_iter().enumerate() {
                assert!(pose(&Joint::Shin(s)).translation.distance(d.knees[i]) < 0.001);
                let boot = pose(&Joint::Boot(s));
                assert!(boot.translation.distance(d.ankles[i]) < 0.001);
                let turn = boot.rotation * Quat::from_rotation_y(s * 0.08);
                assert!((turn * d.feet[i].inverse()).to_scaled_axis().length() < 0.002);
            }
        }
    }
}

#[test]
fn runner_starts_from_the_last_live_stride() {
    let speed = Vec3::NEG_Z * 3.4;
    let rig = Rig::new(STAND_HEIGHT, 0., 0.);
    for stride in [0.2, 1.8, 3.6, 5.] {
        let live = Figure::new(&rig, stride, speed, 0.);
        let mut history = History::default();
        history.sample(&live, 0., 1. / 60.);
        let c = Collapse::new(Some(Region::Chest), speed, 0.)
            .with_stride(stride)
            .with_live(&mut history);
        let first = c.figure(&rig);
        for i in 0..2 {
            let error = live.shins[i].end().distance(first.shins[i].end());
            assert!(error < 0.02, "boot jumped by {error} m at stride {stride}");
        }
    }
}

#[test]
fn the_view_finishes_easing_even_when_a_prone_body_sleeps_early() {
    let map = floor();
    let mut c = Collapse::new(Some(Region::Chest), Vec3::ZERO, 0.).with_stance(0.5);
    c.advance(&map, Transform::IDENTITY, 0.);
    assert_eq!(c.progress(), 0.);
    for _ in 0..60 {
        c.advance(&map, Transform::IDENTITY, 1. / 60.);
    }
    assert_eq!(c.progress(), 1.);
}

#[test]
fn the_dropped_rifle_tips_clear_of_the_floor_and_helmet() {
    let map = floor();
    let mut lowest = f32::INFINITY;
    let mut closest = f32::INFINITY;
    let mut shallowest = 1f32;
    for h in [STAND_HEIGHT, 1.25, 0.5] {
        for region in REGIONS {
            for seed in 0..5 {
                let mut c =
                    Collapse::with_impact(Some(region), Some(Vec3::NEG_Z), Vec3::ZERO, 0., seed)
                        .with_stance(h);
                let mut tip = 0f32;
                for _ in 0..180 {
                    let root = c.advance(&map, Transform::IDENTITY, 1. / 60.);
                    let f = c.figure(&collapsed_rig(Health::default(), &c));
                    let spin = c.weapon_rotation(&f);
                    let gun = |v| {
                        root.transform_point(f.arms.transform_point(RIFLE + f.raise + spin * v))
                    };
                    let muzzle = gun(crate::sim::MUZZLE);
                    lowest = lowest.min(muzzle.y);
                    let barrel = muzzle - gun(crate::sim::MUZZLE.with_z(0.));
                    tip = tip.max(barrel.normalize().y.abs());
                    if c.island.as_ref().unwrap().quiet >= SLEEP {
                        let head = root.transform_point(
                            dressed(&c, &f)(&kit::Joint::Head).transform_point(injury::HEAD_PIVOT),
                        );
                        let t = (muzzle - head).dot(barrel) / barrel.length_squared();
                        closest =
                            closest.min(head.distance(muzzle - barrel * t.clamp(0., 1.)) - 0.14);
                        break;
                    }
                }
                if h > 0.5 {
                    shallowest = shallowest.min(tip);
                }
            }
        }
    }
    println!(
        "Muzzle height {lowest:.4} m, helmet clearance {closest:.4} m, minimum rifle tip {:.2} degrees",
        shallowest.asin().to_degrees()
    );
    // A crouched forward fall puts the muzzle on the floor after 0.3 s,
    // before the rifle can tip far: its steepest pitch is about 18 degrees.
    assert!(lowest > 0.02 && closest > 0.04 && shallowest > 17f32.to_radians().sin());
}

#[test]
fn the_near_elbow_of_a_side_fall_goes_one_way_out_from_the_ribs() {
    // The original review sheet starts 0.30 s before impact. Measure
    // 0.9-1.6 s on that clock in the horizontal plane of the fall.
    use skeleton::*;
    let m = floor();
    for (dir, elbow, wrist) in [
        (Vec3::X, LOWERARM01_R, WRIST_R),
        (Vec3::NEG_X, LOWERARM01_L, WRIST_L),
    ] {
        for seed in 0..5 {
            let mut c = Collapse::with_impact(Some(Region::Chest), Some(dir), Vec3::ZERO, 0., seed);
            let mut outer = 0f32;
            for frame in 1..=156 {
                c.advance(&m, Transform::IDENTITY, H);
                if frame < 72 {
                    continue;
                }
                let b = solve(&c.pose());
                let low = b[SPINE01].translation;
                let axis = (b[NECK01].translation - low)
                    .with_y(0.)
                    .normalize_or(Vec3::Z);
                let at = b[elbow].translation;
                let distance = (at - low).with_y(0.).reject_from_normalized(axis).length();
                outer = outer.max(distance);
                assert!(
                    outer - distance < 0.01,
                    "{dir} seed {seed} tick {frame} from {outer} to {distance}"
                );
                if frame >= 108 {
                    let reach = at.xz().distance(b[wrist].translation.xz());
                    assert!(
                        reach >= 0.15,
                        "{dir} seed {seed} tick {frame} forearm {reach}"
                    );
                }
            }
        }
    }
}

#[test]
fn falling_carrier_stays_in_front_of_the_jacket() {
    use kit::{carrier_turns, carrier_weights};
    let map = floor();
    use crate::skeleton::{SPINE03, SPINE05, waist};
    // Centre of the middle pouch and the seam underneath it, from
    // torso.glb and soldier.glb. The seam blends two lumbar bones.
    let face = vec3(0., 0.227, -0.225);
    let seam = vec3(0., 0.227, -0.154);
    let shape = carrier_turns(&[face.to_array()], &[Vec3::NEG_Z.to_array()]);
    let mut closest = f32::INFINITY;
    let mut rigid = f32::INFINITY;
    for seed in 0..5 {
        let mut c =
            Collapse::with_impact(Some(Region::Chest), Some(Vec3::NEG_Z), Vec3::ZERO, 0., seed);
        for _ in 0..90 {
            c.advance(&map, Transform::IDENTITY, 1. / 30.);
            let d = c.pose();
            let chest = d.chest.rotation;
            let follow = |bone| chest.inverse() * (waist(d.pelvis, bone) * (chest * seam));
            let shirt = follow(SPINE03).lerp(follow(SPINE05), 0.23);
            let [a, b] = carrier_weights(chest, d.pelvis);
            let pouch = face + shape[0].position * a + shape[1].position * b;
            closest = closest.min(shirt.z - pouch.z);
            rigid = rigid.min(shirt.z - face.z);
        }
    }
    println!("Centre seam clearance {rigid:.4} -> {closest:.4} m");
    assert!(closest > 0.045);
}

#[test]
fn the_pack_and_plate_carrier_are_inside_the_rigid_chest_contacts() {
    // Check indexed mesh vertices, including the rear corners the old
    // spine capsule missed. Exclude the straps above the shoulder line.
    let f = Figure::new(&Rig::new(STAND_HEIGHT, 0., 0.), 0., Vec3::ZERO, 0.);
    let shapes = collision::shapes(&spawn(&f), false);
    let kit = gltf::Gltf::open("assets/kit/torso.glb").unwrap();
    for name in ["Comms and webbing0", "Veteran 18", "carrier", "Veteran 20"] {
        let mesh = kit
            .nodes()
            .find(|node| node.name() == Some(name))
            .unwrap()
            .mesh()
            .unwrap();
        let mut worst = f32::NEG_INFINITY;
        for primitive in mesh.primitives() {
            let read = primitive.reader(|_| kit.blob.as_deref());
            let vertices: Vec<_> = read.read_positions().unwrap().map(Vec3::from).collect();
            for index in read.read_indices().unwrap().into_u32() {
                let p = vertices[index as usize];
                if p.y > 0.45 {
                    continue;
                }
                let gap = shapes
                    .iter()
                    .filter(|s| s.link == CHEST)
                    .map(|s| {
                        let [a, b] = s.ends;
                        let ab = b - a;
                        let along = (p - a).dot(ab) / ab.length_squared();
                        p.distance(a + ab * along.clamp(0., 1.)) - s.radius
                    })
                    .fold(f32::INFINITY, f32::min);
                worst = worst.max(gap);
            }
        }
        println!("{name} furthest outside chest support {worst:.5} m");
        assert!(worst.is_finite() && worst <= 0.001);
    }
}

#[test]
fn the_sleeves_clear_the_radio_and_the_antenna_through_the_roll() {
    // Match garment::SOCKET and the curved whip at rest, including
    // its 40 mm spring. The spring chain also deflects around sleeves.
    let lean = Quat::from_rotation_x(0.22) * Quat::from_rotation_z(0.08);
    let mount = vec3(-0.094, 0.428, 0.175) + lean * Vec3::Y * 0.012;
    let antenna = std::array::from_fn::<_, 24, _>(|i| {
        let y = i as f32 * 0.02;
        mount + lean * vec3(0., y, 0.055 * ((y - 0.04) / 0.42).max(0.).powf(2.6))
    });
    let map = floor();
    let mut clearance = f32::INFINITY;
    let mut fastest = 0f32;
    for dir in [Vec3::Z, Vec3::NEG_Z, Vec3::X, Vec3::NEG_X] {
        for seed in 0..5 {
            let mut c = Collapse::with_impact(Some(Region::Chest), Some(dir), Vec3::ZERO, 0., seed);
            let mut last = None;
            for tick in 0..=360 {
                c.advance(&map, Transform::IDENTITY, if tick == 0 { 0. } else { H });
                let island = c.island.as_ref().unwrap();
                let b = &island.links;
                let chest = b[CHEST].at;
                let local =
                    |i: usize| chest.rotation.inverse() * (b[i].at.translation - chest.translation);
                let elbows = ARM.map(|j| local(j + 1));
                if let Some(previous) = last {
                    for (p, q) in elbows.into_iter().zip(previous) {
                        fastest = fastest.max(p.distance(q) / H);
                    }
                }
                last = Some(elbows);
                for (i, j) in ARM.into_iter().enumerate() {
                    let elbow = elbows[i];
                    let forearm = local(j + 2) - elbow;
                    for p in antenna {
                        let t = (p - elbow).dot(forearm) / forearm.length_squared();
                        let gap = p.distance(elbow + forearm * t.clamp(0., 1.)) - 0.061;
                        clearance = clearance.min(gap.min(p.distance(elbow) - 0.072));
                    }
                }
                if island.quiet >= SLEEP {
                    break;
                }
            }
        }
    }
    println!("Sleeve to antenna axis {clearance:.4} m, peak elbow travel {fastest:.3} m/s");
    assert!(clearance > 0.03);
    assert!(fastest <= skeleton::UPPER_ARM * limits::RATE + 0.001);
}

#[test]
fn the_open_gloves_pass_outside_the_thigh_webbing_on_a_side_hit() {
    let map = floor();
    let mut clearance = f32::INFINITY;
    for dir in [Vec3::X, Vec3::NEG_X] {
        for seed in 0..5 {
            let mut c = Collapse::with_impact(Some(Region::Chest), Some(dir), Vec3::ZERO, 0., seed);
            for tick in 1..=108 {
                c.advance(&map, Transform::IDENTITY, H);
                if tick < 60 {
                    continue;
                }
                let island = c.island.as_ref().unwrap();
                for palm in island
                    .shapes
                    .iter()
                    .filter(|s| matches!(island.links[s.link].joint, Joint::Wrist(_)))
                {
                    for leg in island.shapes.iter().filter(|s| THIGH.contains(&s.link)) {
                        clearance =
                            clearance.min(collision::separation(palm, leg, &island.links).2);
                    }
                }
            }
        }
    }
    println!("Glove to thigh clearance {clearance:.4} m");
    assert!(clearance >= 0.03);
}

#[test]
fn the_forefoot_rolls_off_the_ground_and_the_forward_catch_folds() {
    let map = floor();
    let mut roll = 0f32;
    let mut height = f32::NEG_INFINITY;
    let mut separation = f32::INFINITY;
    let mut spread = f32::INFINITY;
    for seed in 0..5 {
        let death =
            |dir| Collapse::with_impact(Some(Region::Chest), Some(dir), Vec3::ZERO, 0., seed);
        let mut front = death(Vec3::Z);
        let mut back = death(Vec3::NEG_Z);
        let mut history = [[0f32; 2]; 24];
        for tick in 0..360 {
            front.advance(&map, Transform::IDENTITY, H);
            back.advance(&map, Transform::IDENTITY, H);
            let f = &front.island.as_ref().unwrap().links;
            for (i, j) in THIGH.into_iter().enumerate() {
                let toe = (f[j + 2].at.rotation * Vec3::NEG_Z).y.asin();
                let previous = &mut history[tick % 24][i];
                if tick >= 24 {
                    roll = roll.max(toe - *previous);
                }
                *previous = toe;
            }
            let island = back.island.as_ref().unwrap();
            let b = &island.links;
            if b[SEAT].at.translation.y < 0.3 {
                height = height.max(b[CHEST].centre().y - b[SEAT].at.translation.y);
            }
            if island.quiet >= SLEEP {
                let [left, right] = THIGH.map(|j| b[j + 2].at.translation);
                separation = separation.min(left.distance(right));
                let [left, right] = THIGH.map(|j| b[j + 1].at.rotation * Vec3::Y);
                spread = spread.min(left.angle_between(right));
                break;
            }
        }
    }
    println!(
        "Peak roll {:.1} deg/0.2s, chest over low pelvis {height:.3} m, resting ankle separation {separation:.3} m, shin angle {:.1} deg",
        roll.to_degrees(),
        spread.to_degrees()
    );
    assert!(roll.to_degrees() < 45.);
    assert!(height.is_finite() && height < 0.2);
    assert!(separation.is_finite() && separation > 0.22 && spread.to_degrees() > 8.);
}

#[test]
fn the_contact_fit_keeps_the_live_ankles_and_impact_velocity() {
    // Include advance(0): starting the links alone misses the contact
    // projection that raised the running and prone boots on the first draw.
    let map = floor();
    for (height, speed) in [(STAND_HEIGHT, 0.), (STAND_HEIGHT, 3.4), (0.5, 0.)] {
        let mut worst = 0f32;
        let v = Vec3::NEG_Z * speed;
        for stride in [0.2, 1.8, 3.6, 5.] {
            let f = Figure::new(&Rig::new(height, 0., 0.), stride, v, 0.);
            let mut motion = History::default();
            motion.sample(&f, 0., 1. / 60.);
            let mut c = Collapse::new(Some(Region::Chest), v, 0.)
                .with_stance(height)
                .with_stride(stride)
                .with_live(&mut motion);
            let before = c
                .island
                .as_ref()
                .unwrap()
                .links
                .each_ref()
                .map(|l| (l.body.linear_velocity, l.body.angular_velocity));
            let root = c.advance(&map, Transform::IDENTITY, 0.);
            let d = c.pose();
            for (p, shin) in d.ankles.into_iter().zip(f.shins) {
                worst = worst.max(root.transform_point(p).distance(shin.end()));
            }
            for (l, expected) in c.island.as_ref().unwrap().links.iter().zip(before) {
                assert_eq!((l.body.linear_velocity, l.body.angular_velocity), expected);
            }
        }
        println!("Handoff {height} m, {speed} m/s: max ankle displacement {worst:.5} m");
        assert!(worst < 0.02);
    }
}

#[test]
fn the_helmet_stays_out_of_the_collar_and_the_muzzle_does_not_prop_up_the_stock() {
    let map = floor();
    let mut longest = 0;
    let mut rise = f32::INFINITY;
    let mut bend = 0f32;
    for h in [STAND_HEIGHT, 1.25, 0.5] {
        for dir in [Vec3::NEG_Z, Vec3::Z, Vec3::X, Vec3::NEG_X] {
            for seed in 0..5 {
                let mut c =
                    Collapse::with_impact(Some(Region::Chest), Some(dir), Vec3::ZERO, 0., seed)
                        .with_stance(h);
                let mut vertical = 0;
                for tick in 1..=360 {
                    c.advance(&map, Transform::IDENTITY, H);
                    let island = c.island.as_ref().unwrap();
                    let b = &island.links;
                    let up = b[CHEST].at.rotation * Vec3::Y;
                    let head = &b[SKULL];
                    rise = rise.min((head.centre() - head.at.translation).dot(up));
                    if tick > 30 {
                        bend = bend.max((head.at.rotation * Vec3::Y).angle_between(up));
                    }
                    let weapon = b[GUN].at;
                    let muzzle = weapon.transform_point(crate::sim::MUZZLE);
                    if muzzle.y < 0.24 && (weapon.rotation * Vec3::NEG_Z).y < -0.86 {
                        vertical += 1;
                        longest = longest.max(vertical);
                    } else {
                        vertical = 0;
                    }
                    if island.quiet >= SLEEP {
                        assert_eq!(vertical, 0);
                        break;
                    }
                }
            }
        }
    }
    println!(
        "Head above collar {rise:.4} m, peak combined bend after 250 ms {:.1} deg, muzzle dwell {:.3} s",
        bend.to_degrees(),
        longest as f32 * H
    );
    assert!(rise > 0.07 && bend.to_degrees() < 45.);
    assert!(longest as f32 * H <= 0.2);
}

#[test]
#[ignore = "two of twenty upright chest-hit falls settle half propped, #1123"]
fn the_staggered_rifleman_lands_on_the_carrier_instead_of_balancing_on_his_helmet() {
    // Match the remote rifleman's support hand and idle weight shift.
    // The fallback pose alone misses the catch on the leading leg.
    let map = floor();
    let pose = |height, time| {
        let phase = 0.618;
        let mut f = Figure::new(&Rig::new(height, 0., 0.), 0., Vec3::ZERO, 0.);
        f.plant([0.; 2], [0.; 2], Figure::rest_load(phase, 1.));
        f.breathe(time, phase, 0.);
        f.habit(phase, 1.);
        f.look_around(time, phase, 1.);
        kit::AimSpring::default().pose(&mut f, 0.);
        f
    };
    let dt = 1. / 30.;
    let mut highest = 0f32;
    let mut longest = 0;
    for height in [STAND_HEIGHT, 1.25] {
        // Both sides of the impact and each of the five pose variants.
        for seed in 0..10 {
            let mut history = History::default();
            history.sample(&pose(height, 5.3 - dt), 0., dt);
            history.sample(&pose(height, 5.3), 0., dt);
            let mut c =
                Collapse::with_impact(Some(Region::Chest), Some(Vec3::NEG_Z), Vec3::ZERO, 0., seed)
                    .with_stance(height)
                    .with_live(&mut history);
            let mut upright = 0;
            for _ in 0..90 {
                c.advance(&map, Transform::IDENTITY, dt);
                let island = c.island.as_ref().unwrap();
                let weapon = island.links[GUN].at;
                if weapon.transform_point(crate::sim::MUZZLE).y < 0.24
                    && (weapon.rotation * Vec3::NEG_Z).y < -0.86
                {
                    upright += 1;
                    longest = longest.max(upright);
                } else {
                    upright = 0;
                }
                if island.quiet >= SLEEP {
                    break;
                }
            }
            let island = c.island.as_ref().unwrap();
            assert!(island.quiet >= SLEEP);
            if height == STAND_HEIGHT {
                highest = highest.max(island.links[SEAT].at.translation.y);
            }
        }
    }
    println!(
        "Ready stance pelvis {highest:.3} m, muzzle dwell {:.3} s",
        longest as f32 * dt
    );
    assert!(highest < 0.33);
    assert!(longest as f32 * dt <= 0.2);
}

#[test]
fn the_rifle_keeps_its_live_momentum_and_both_grips_fade() {
    let v = Vec3::NEG_Z * 3.5;
    let rig = Rig::new(STAND_HEIGHT, 0., 0.);
    let old = Figure::new(&rig, 0.6, v, 0.);
    let f = Figure::new(&rig, 0.7, v, 0.);
    let mut c = Collapse::new(Some(Region::Chest), v, 0.);
    c.start(&f, Some((old, 0., 2. * H)));
    let island = c.island.as_ref().unwrap();
    let gun = &island.links[GUN];
    let prev = &spawn(&old)[GUN];
    let linear = v + (gun.centre() - prev.centre()) / (2. * H);
    let spin = (gun.at.rotation * prev.at.rotation.inverse()).to_scaled_axis() / (2. * H);
    assert!(gun.body.linear_velocity.distance(linear) < 0.001);
    assert!(gun.body.angular_velocity.distance(spin) < 0.001);
    assert_ne!(island.grips[0].duration, island.grips[1].duration);
    for grip in &island.grips {
        assert!((0.2..=0.6).contains(&grip.duration));
        assert_eq!(grip.curl(0.), grip.fingers);
        let halfway = grip.curl(grip.duration * 0.5);
        let slack = grip.curl(0.6);
        for i in 0..5 {
            assert!((halfway[i] - (grip.fingers[i] + slack[i]) * 0.5).abs() < 1e-5);
        }
        assert!(slack[4] > slack[1] && slack[4] < grip.fingers[4]);
    }
}

#[test]
fn the_two_hands_let_go_independently_on_contact_or_overload() {
    let f = Figure::new(&Rig::new(STAND_HEIGHT, 0., 0.), 0., Vec3::ZERO, 0.);
    let mut b = spawn(&f);
    let mut grips = [0, 1].map(|i| Grip::new(&b, &f, 4, i));
    let contact = Contact {
        a: ARM[0] + 2,
        b: COUNT,
        normal: Vec3::Y,
        point: b[ARM[0] + 2].centre(),
        gap: 0.,
        friction: 0.34,
        plant: None,
    };
    for (i, grip) in grips.iter_mut().enumerate() {
        grip.pull(&mut b, i, std::slice::from_ref(&contact), H);
    }
    assert!(grips[0].broken && !grips[1].broken);
    b[GUN].at.translation += Vec3::Y * 0.22;
    grips[1].pull(&mut b, 1, &[], H * 2.);
    assert!(grips[1].broken);
    assert!(b[GUN].body.linear_velocity.length() < 0.001);
}

#[test]
fn mirrored_frontal_impacts_select_the_posed_limb_and_turn_it_about_its_centre() {
    let mut f = Figure::new(&Rig::new(STAND_HEIGHT, 0., 0.), 0., Vec3::ZERO, 0.);
    let mirror = vec3(-1., 1., 1.);
    // Use one symmetric pose and the same seed on both sides.
    f.arms.rotation = Quat::IDENTITY;
    f.chest.rotation = Quat::IDENTITY;
    f.pelvis = Quat::IDENTITY;
    f.shoulders[1] = mirror * f.shoulders[0];
    f.elbows[1] = mirror * f.elbows[0];
    let turns = f.hand_rotations();
    // Keep both forearms clear of the shared rifle grip. A point in
    // overlapping capsules does not uniquely identify a side.
    f.hands[0].x = -0.18;
    f.hands[1] = mirror * skeleton::wrist(-1., f.hands[0], turns[0])
        - skeleton::wrist(1., Vec3::ZERO, turns[1]);
    f.thighs[1] = Limb::between(
        f.thighs[0].at.translation * mirror,
        f.thighs[0].end() * mirror,
    );
    f.shins[1] = Limb::between(f.thighs[1].end(), f.shins[0].end() * mirror);
    let initial = spawn(&f);
    let feet = vec3(-8., 2., 4.);
    let yaw = 1.24;
    let world = Quat::from_rotation_y(yaw);
    let speed = Vec3::NEG_Z * 2.;
    for (region, limbs) in [
        (Region::UpperArm, ARM),
        (Region::Forearm, ARM.map(|j| j + 1)),
        (Region::Thigh, THIGH),
        (Region::Shin, THIGH.map(|j| j + 1)),
    ] {
        let response = [0, 1].map(|i| {
            let j = limbs[i];
            let hit = initial[j].centre() + vec3(SIDES[i] * 0.036, 0.02, -0.07);
            let wound = crate::client::wounds::PendingWound {
                victim: Some(42),
                region,
                world_point: feet + world * hit,
                shot_dir: world * Vec3::Z,
                damage: 1,
            };
            let mut c = Collapse::from_hit(Some(wound), None, feet, world * speed, yaw, 42);
            assert_eq!(
                c.strike(&initial, &collision::shapes(&initial, false)).0,
                j,
                "{region:?} {i} {hit:?}"
            );
            c.start(&f, None);
            let b = &c.island.as_ref().unwrap().links;
            let other = &b[limbs[1 - i]].body;
            assert!(other.linear_velocity.distance(speed) < 1e-5);
            assert_eq!(other.angular_velocity, Vec3::ZERO);
            let body = &b[j].body;
            assert!(body.linear_velocity.z > speed.z + 0.1);
            assert!(body.angular_velocity.y * SIDES[i] < -0.1);
            assert!(body.angular_velocity.length() <= 12.001);
            // The spin cap can reduce the impulse. Its moment must
            // still use the confirmed entry point on the moving limb.
            let impulse = (body.linear_velocity - speed) * initial[j].mass;
            let turn = initial[j].at.rotation;
            let moment = turn * (initial[j].inertia * (turn.inverse() * body.angular_velocity));
            let expected = (hit - initial[j].centre()).cross(impulse);
            assert!(
                moment.distance(expected) < 1e-4,
                "{region:?} {i} {moment:?} {expected:?}"
            );
            (body.linear_velocity, body.angular_velocity)
        });
        assert!(
            response[0].0.distance(mirror * response[1].0) < 0.001,
            "{region:?} {response:?}"
        );
        assert!(
            response[0].1.distance(-mirror * response[1].1) < 0.001,
            "{region:?}: {response:?}"
        );
    }
}

#[test]
fn missing_points_keep_the_direction_and_seed_without_an_off_centre_kick() {
    use crate::client::wounds::PendingWound;
    let f = Figure::new(&Rig::new(STAND_HEIGHT, 0., 0.), 0., Vec3::ZERO, 0.);
    let b = spawn(&f);
    let shapes = collision::shapes(&b, false);
    for (region, limbs) in [
        (Region::UpperArm, ARM),
        (Region::Forearm, ARM.map(|j| j + 1)),
        (Region::Thigh, THIGH),
        (Region::Shin, THIGH.map(|j| j + 1)),
    ] {
        for seed in 0..5 {
            for dir in [Vec3::NEG_Z, Vec3::X, Vec3::NEG_X] {
                let plain = Collapse::with_impact(Some(region), Some(dir), Vec3::ZERO, 0., seed);
                let mut missing = Collapse::from_hit(
                    Some(PendingWound {
                        victim: Some(seed),
                        region,
                        world_point: Vec3::NAN,
                        shot_dir: dir,
                        damage: 1,
                    }),
                    None,
                    Vec3::ZERO,
                    Vec3::ZERO,
                    0.,
                    seed,
                );
                let (link, side, point) = missing.strike(&b, &shapes);
                assert_eq!((link, side, point), plain.strike(&b, &shapes));
                assert_eq!(point, None);
                let right = dir.x < 0. || (dir.x == 0. && seed % 2 == 1);
                assert_eq!(link, limbs[usize::from(right)]);
                missing.start(&f, None);
                let body = &missing.island.as_ref().unwrap().links[link].body;
                assert_eq!(body.angular_velocity, Vec3::ZERO);
                assert!(body.linear_velocity.dot(dir) > 0.);
            }
        }
    }
}

fn settle(c: &mut Collapse, m: &Range, base: Transform) {
    for _ in 0..360 {
        c.advance(m, base, H);
        if c.island.as_ref().unwrap().sleep.is_some() {
            return;
        }
    }
    panic!("failed to settle");
}

#[test]
fn sleeping_island_wakes_when_its_support_moves_breaks_or_disappears() {
    for change in 0..3 {
        let mut m = floor();
        m.block("platform", vec3(0., 0.6, 0.), vec3(9., 0.2, 9.), 0);
        let base = Transform::from_xyz(0., 0.7, 0.);
        let mut c = Collapse::new(None, Vec3::ZERO, 0.);
        settle(&mut c, &m, base);
        let height = |c: &Collapse| c.island.as_ref().unwrap().links[CHEST].centre().y;
        let old = height(&c);
        match change {
            0 => m.solids_mut()[1].pose.translation.y -= 0.4,
            1 => m.solids_mut()[1].disabled = true,
            _ => {
                m.solids_mut().pop();
            }
        }
        c.advance(&m, base, H);
        let island = c.island.as_ref().unwrap();
        assert!(island.sleep.is_none());
        assert!(
            island
                .links
                .iter()
                .all(|l| l.body.linear_velocity.length() < 0.3)
        );
        settle(&mut c, &m, base);
        let drop = old - height(&c);
        assert!(
            drop > if change == 0 { 0.25 } else { 0.5 },
            "change {change}: {drop}"
        );
    }
}

#[derive(Default)]
struct ContactAudit {
    joints: JointAudit,
    last: f32,
    depth: Peak,
    gain: Peak,
    ratio: f32,
    warm: usize,
    iterations: usize,
}

impl ContactAudit {
    fn sample(&mut self, island: &Island, cs: &[Contact], tick: usize) {
        self.joints.sample(&island.links, tick);
        if island.sleep.is_some() {
            assert!(
                cs.iter()
                    .any(|c| c.a != GUN && c.b == COUNT && c.normal.y > 0.4 && c.gap < 0.005),
                "unsupported at tick {tick}"
            );
        }
        for p in cs {
            // The live stock can start inside the shoulder. After the
            // sleep/wake boundary audit weapon/body contacts as well.
            if p.b == COUNT || p.a != GUN || tick > 360 {
                self.depth
                    .record(-p.gap, || format!("tick {tick} {} vs {}", p.a, p.b));
            }
        }
        let e = energy(&island.links);
        assert!(e.is_finite());
        // Compare total mechanical energy once both grips and all
        // powered joint drives have faded.
        if tick > 72 {
            self.gain.record(e - self.last, || format!("tick {tick}"));
        }
        self.last = e;
        self.ratio = self.ratio.max(island.cache.ratio);
        self.iterations = self.iterations.max(island.cache.iterations);
        self.warm = self.warm.max(island.cache.warm);
    }

    fn verify(&self, case: &str) {
        println!(
            "{case} residual {:.5} m {}, peak gain {:.5} J {}, mass ratio {:.1}, max iterations {}, peak reused {}, joint {:.3} {}",
            self.depth.value,
            self.depth.at,
            self.gain.value,
            self.gain.at,
            self.ratio,
            self.iterations,
            self.warm,
            self.joints.rate.value,
            self.joints.rate.at
        );
        assert!(self.warm > 0 && self.ratio.is_finite() && self.iterations <= 90);
        assert!(self.depth.value < 0.01 && self.gain.value < 0.25);
    }
}

#[test]
fn the_crate_edge_and_a_slow_door_wake_the_whole_body_and_settle_again() {
    for (case, interval) in [
        ("crate", 1),
        ("door", 1),
        ("crate", 4),
        ("door", 4),
        ("hinge", 1),
        ("hinge", 4),
    ] {
        let crate_edge = case == "crate";
        let mut m = floor();
        let base = Transform::from_xyz(0., if crate_edge { 0.4 } else { 0. }, 0.);
        if crate_edge {
            m.block("crate", vec3(0., 0.2, -0.38), vec3(1.4, 0.4, 1.8), 0);
        } else {
            m.block("door", vec3(0.82, 0.45, 0.8), vec3(0.08, 0.9, 1.75), 0);
        }
        let dir = if crate_edge { Vec3::NEG_Z } else { Vec3::Z };
        let mut c = Collapse::with_impact(Some(Region::Chest), Some(dir), Vec3::ZERO, 0., 0);
        let mut audit = ContactAudit::default();
        let mut start = Vec3::ZERO;
        let mut touched = false;
        let mut woke = false;
        let mut at_rest = None;
        for tick in 0usize..=900 {
            if tick == 360 {
                let island = c.island.as_ref().unwrap();
                assert!(island.sleep.is_some(), "{case} never settled");
                start = island.links[CHEST].centre();
                if crate_edge {
                    let edge = -0.38 - 0.9;
                    assert!(island.links[SKULL].centre().z < edge && start.z > edge);
                }
            }
            // The same 0.52 m/s door can arrive smoothly at physics
            // frequency or jump 17 mm between 30 Hz world updates.
            if tick > 360 && tick <= 540 {
                let d = ((tick - 360).div_ceil(interval) * interval) as f32 * H;
                let p = &mut m.solids_mut()[1].pose;
                if case == "hinge" {
                    // Hinge at the near jamb. The far edge sweeps through
                    // the arm and carrier, changing the contact normal.
                    p.rotation = Quat::from_rotation_y(-0.49 * d);
                    p.translation = vec3(0.82, 0.45, -0.075) + p.rotation * Vec3::Z * 0.875;
                } else if crate_edge {
                    p.translation.y = 0.2 - (d * 1.5).min(0.45);
                } else {
                    p.translation.x = 0.82 - d * 0.52;
                }
            }
            c.advance(&m, base, if tick == 0 { 0. } else { H });
            let island = c.island.as_ref().unwrap();
            let b = &island.links;
            let cs = contacts(b, &island.shapes, &m, base, island.released, 0.);
            audit.sample(island, &cs, tick);
            touched |= cs
                .iter()
                .filter(|p| p.a != GUN && p.b == COUNT && p.gap < 0.005)
                .any(|p| {
                    if crate_edge {
                        tick == 360 && p.normal.y > 0.8 && p.point.y > -0.01
                    } else {
                        tick > 360 && p.normal.x < if case == "hinge" { -0.7 } else { -0.8 }
                    }
                });
            woke |= tick > 360 && island.sleep.is_none();
            if tick >= 540 && island.sleep.is_some() && at_rest.is_none() {
                at_rest = Some((tick, b.each_ref().map(|l| l.at)));
            }
            if let Some((_, rest)) = &at_rest {
                assert!(island.sleep.is_some());
                assert_eq!(*rest, b.each_ref().map(|l| l.at));
            }
        }
        let end = c.island.as_ref().unwrap().links[CHEST].centre();
        let shift = start - end;
        println!(
            "{case} at {} Hz shift {shift:?}, asleep {:?}",
            120 / interval,
            at_rest.map(|p| p.0)
        );
        audit.verify(case);
        assert!(woke && touched);
        assert!(if crate_edge {
            (0.39..0.41).contains(&shift.y)
        } else if case == "hinge" {
            (0.05..0.8).contains(&shift.x)
        } else {
            (0.2..0.8).contains(&shift.x)
        });
        assert!(at_rest.is_some_and(|(tick, _)| tick <= 780));
    }
}

#[test]
fn replacing_or_lowering_the_support_surface_wakes_a_sleeping_body() {
    use crate::sim::maps::{TerrainMesh, Texture};
    use avian3d::prelude::Collider;
    let base = Transform::IDENTITY;
    for mesh in [false, true] {
        let mut m = floor();
        let surface = |y| {
            Collider::trimesh(
                vec![
                    vec3(-4., y, -4.),
                    vec3(-4., y, 4.),
                    vec3(4., y, -4.),
                    vec3(4., y, 4.),
                ],
                vec![[0, 1, 2], [2, 1, 3]],
            )
        };
        if mesh {
            m.5.collision_trimesh = Some(surface(0.));
        } else {
            m.5.terrain = Some(TerrainMesh {
                origin: [-4., -4.],
                cell_size: 8.,
                cols: 2,
                rows: 2,
                heights: vec![0.; 4],
                texture: Texture::Soil,
                color: 0,
                uv_scale: 1.,
                wear: vec![],
            });
        }
        m.solids_mut()[0].pose.translation.y -= 0.5;
        let mut c = Collapse::new(None, Vec3::ZERO, 0.);
        let mut audit = ContactAudit::default();
        let mut old = 0.;
        for tick in 0..=720 {
            if tick == 361 {
                if mesh {
                    m.5.collision_trimesh = Some(surface(-0.4));
                } else {
                    m.5.terrain.as_mut().unwrap().heights.fill(-0.4);
                }
            }
            c.advance(&m, base, if tick == 0 { 0. } else { H });
            let island = c.island.as_ref().unwrap();
            let b = &island.links;
            let cs = contacts(b, &island.shapes, &m, base, island.released, 0.);
            audit.sample(island, &cs, tick);
            match tick {
                360 => {
                    assert!(island.sleep.is_some());
                    old = b[CHEST].centre().y;
                }
                361 => assert!(island.sleep.is_none()),
                720 => {
                    assert!(island.sleep.is_some());
                    assert!(old - b[CHEST].centre().y > 0.3);
                }
                _ => {}
            }
        }
        audit.verify(if mesh { "mesh" } else { "terrain" });
    }
}

#[test]
fn only_a_nearby_moving_door_disturbs_a_sleeping_body() {
    let mut m = floor();
    m.block("door", vec3(8., 1., 0.), vec3(0.08, 2., 4.), 0);
    let base = Transform::IDENTITY;
    let mut c = Collapse::new(None, Vec3::ZERO, 0.);
    settle(&mut c, &m, base);
    let island = c.island.as_ref().unwrap();
    let x = island
        .shapes
        .iter()
        .flat_map(|s| {
            s.ends
                .map(|end| island.links[s.link].at.transform_point(end).x + s.radius)
        })
        .fold(f32::NEG_INFINITY, f32::max);
    m.solids_mut()[1].pose.translation.x = 6.;
    c.advance(&m, base, H);
    assert!(c.island.as_ref().unwrap().sleep.is_some());
    m.solids_mut()[1].pose.translation.x = x + 0.035;
    c.advance(&m, base, H);
    let island = c.island.as_ref().unwrap();
    assert!(island.sleep.is_none());
    assert!(
        island
            .links
            .iter()
            .all(|l| l.body.linear_velocity.length() < 0.5)
    );
    settle(&mut c, &m, base);
}

#[test]
fn an_overloaded_pad_loses_its_anchor_instead_of_snapping_back() {
    let f = Figure::new(&Rig::new(STAND_HEIGHT, 0., 0.), 0., Vec3::ZERO, 0.);
    let mut b = spawn(&f);
    let ankle = THIGH[0] + 2;
    let mut pad = Contact {
        a: ankle,
        b: COUNT,
        point: b[ankle].centre() - Vec3::Y * 0.06,
        normal: Vec3::Y,
        gap: 0.,
        friction: 0.05,
        plant: None,
    };
    let mut plants = collision::Plants::default();
    plants.update(std::slice::from_mut(&mut pad), &b);
    assert!(pad.plant.is_some());
    for l in &mut b {
        l.body.linear_velocity = Vec3::X * 5.;
    }
    let slipped = solver::step(
        &mut b,
        std::slice::from_ref(&pad),
        solver::Step::Tick(0.),
        &mut solver::Cache::default(),
    );
    assert_eq!(slipped, 1 << ankle);
    plants.release(slipped);
    pad.point = b[ankle].centre() - Vec3::Y * 0.06;
    pad.plant = None;
    plants.update(std::slice::from_mut(&mut pad), &b);
    assert_eq!(pad.plant, Some((pad.point, Vec3::ZERO)));

    // With no change in link pose, the supporting tread can change
    // under the sole. A remote patch must not retain the old lever.
    pad.point.z += 0.12;
    pad.plant = None;
    plants.update(std::slice::from_mut(&mut pad), &b);
    assert_eq!(pad.plant, Some((pad.point, Vec3::ZERO)));
    // A shifted support can leave the old point near the new plane
    // but far from the load, or the boot can roll onto the next face.
    for (travel, normal) in [(0.025, Vec3::Y), (0.003, vec3(0., 0.8, 0.6))] {
        b[ankle].at.translation.x += travel;
        pad.point.x += travel;
        pad.normal = normal;
        pad.plant = None;
        plants.update(std::slice::from_mut(&mut pad), &b);
        assert_eq!(pad.plant, Some((pad.point, Vec3::ZERO)));
    }
}

fn energy(b: &RigBodies) -> f32 {
    b.iter()
        .map(|l| {
            let w = l.at.rotation.inverse() * l.body.angular_velocity;
            l.mass * (l.centre().y * 9.81 + 0.5 * l.body.linear_velocity.length_squared())
                + 0.5 * w.dot(l.inertia * w)
        })
        .sum()
}

#[test]
fn the_released_rifle_does_not_pump_energy_into_a_grounded_body() {
    // The carrier stops while the rifle is still spinning over it.
    // The offset centre used to add almost half a joule in one tick.
    let map = floor();
    let dir = Quat::from_rotation_y(std::f32::consts::PI) * Vec3::NEG_Z;
    let mut c = Collapse::with_impact(Some(Region::Chest), Some(dir), Vec3::ZERO, 0., 6);
    let mut audit = ContactAudit::default();
    let mut spin = 0f32;
    for tick in 0..=360 {
        c.advance(&map, Transform::IDENTITY, if tick == 0 { 0. } else { H });
        let island = c.island.as_ref().unwrap();
        let b = &island.links;
        let cs = contacts(
            b,
            &island.shapes,
            &map,
            Transform::IDENTITY,
            island.released,
            0.,
        );
        audit.sample(island, &cs, tick);
        if tick > 72
            && cs
                .iter()
                .any(|p| p.a == CHEST && p.b == COUNT && p.normal.y > 0.4 && p.gap < 0.005)
        {
            spin = spin.max(b[GUN].body.angular_velocity.length());
        }
    }
    println!("spin {spin:.3} rad/s");
    assert!(spin > 4. && c.island.unwrap().sleep.is_some());
    audit.verify("spinning rifle");
}

#[test]
fn trapped_wrist_pack_against_wall_and_boot_over_stair_edge_settle() {
    for case in ["wrist", "wall", "stair", "lip"] {
        let mut m = floor();
        let mut base = Transform::IDENTITY;
        let edge = -0.12;
        let dir = match case {
            "wall" => {
                m.block("wall", vec3(0., 1., 0.77), vec3(6., 2., 0.1), 0);
                Vec3::Z
            }
            "stair" | "lip" => {
                m.block("stair", vec3(0., 0.08, edge + 1.), vec3(6., 0.16, 2.), 0);
                base.translation.y = 0.16;
                if case == "lip" {
                    Quat::from_rotation_y(std::f32::consts::FRAC_PI_2) * Vec3::NEG_Z
                } else {
                    Vec3::NEG_Z
                }
            }
            _ => Vec3::NEG_Z,
        };
        let mut c = Collapse::with_impact(Some(Region::Chest), Some(dir), Vec3::ZERO, 0., 0);
        let mut audit = ContactAudit::default();
        let mut touched = false;
        for tick in 0..=360 {
            c.advance(&m, base, if tick == 0 { 0. } else { H });
            let island = c.island.as_ref().unwrap();
            let b = &island.links;
            let cs = contacts(b, &island.shapes, &m, base, island.released, H);
            audit.sample(island, &cs, tick);
            let ground = |i| {
                cs.iter()
                    .any(|p| p.a == i && p.b == COUNT && p.gap < 0.003 && p.normal.y > 0.5)
            };
            // Require the difficult contact itself, not just a body
            // that happened to come to rest near the fixture.
            let asleep = island.sleep.is_some();
            touched |= match case {
                // A glancing brush on the way down is not a trap.
                "wrist" => {
                    asleep
                        && ARM.iter().any(|j| {
                            cs.iter().any(|p| {
                                p.a == j + 2 && p.b == COUNT && p.normal.y > 0.5 && p.gap < 0.005
                            }) && cs.iter().any(|p| {
                                p.a == j + 2 && p.b == CHEST && p.normal.y < -0.35 && p.gap < 0.005
                            })
                        })
                }
                // The straight fall rolls off the tread. In a side
                // fall the thigh spans the lip with support below it.
                "lip" => {
                    asleep && {
                        let rests = |p: &Contact| {
                            p.a != GUN && p.b == COUNT && p.normal.y > 0.4 && p.gap < 0.005
                        };
                        cs.iter().any(|p| rests(p) && p.point.y < -0.15)
                            && cs.iter().any(|p| {
                                rests(p)
                                    && THIGH.contains(&p.a)
                                    && (p.point.z - edge).abs() < 0.01
                                    && p.point.y.abs() < 0.01
                            })
                    }
                }
                "wall" => cs
                    .iter()
                    .any(|p| p.a == CHEST && p.b == COUNT && p.gap < 0.004 && p.normal.z < -0.6),
                _ => THIGH.iter().any(|j| {
                    ground(j + 2) && {
                        let boot = &b[j + 2];
                        boot.at.transform_point(Vec3::NEG_Z * 0.2).z < edge
                            && boot.at.transform_point(Vec3::Z * 0.05).z > edge
                    }
                }),
            };
            if island.sleep.is_some() {
                break;
            }
        }
        println!("{case} sleep {:.3} s", c.elapsed);
        assert!(touched, "{case}");
        audit.verify(case);
        let island = c.island.as_ref().unwrap();
        assert!(island.sleep.is_some());
        let pose = island.links.each_ref().map(|l| l.at);
        for _ in 0..120 {
            c.advance(&m, base, H);
            let island = c.island.as_ref().unwrap();
            assert!(island.sleep.is_some());
            assert_eq!(pose, island.links.each_ref().map(|l| l.at));
        }
    }
}

#[test]
fn the_dressed_handoff_is_independent_of_impact_before_the_first_tick() {
    // Anatomical pivots, before the skin's sleeve volume correction.
    // The animation trace also measures the final drawn bone positions.
    use skeleton::*;
    let map = floor();
    let joints = [
        ROOT,
        SPINE01,
        NECK01,
        UPPERLEG01_L,
        LOWERLEG01_L,
        FOOT_L,
        UPPERLEG01_R,
        LOWERLEG01_R,
        FOOT_R,
        UPPERARM01_L,
        LOWERARM01_L,
        WRIST_L,
        UPPERARM01_R,
        LOWERARM01_R,
        WRIST_R,
    ];
    for (name, height, speed) in [
        ("stand", STAND_HEIGHT, 0.),
        ("crouch", 1.25, 0.),
        ("prone", 0.5, 0.),
        ("walk", STAND_HEIGHT, 1.4),
        ("run", STAND_HEIGHT, 3.5),
        ("ADS", STAND_HEIGHT, 0.),
        ("reload", STAND_HEIGHT, 0.),
        ("binoculars", STAND_HEIGHT, 0.),
    ] {
        let v = Vec3::NEG_Z * speed;
        let mut worst = (0., "", 0);
        for frame in 0..=16 {
            let t = frame as f32 / 16.;
            let mut f = if name == "binoculars" {
                crate::client::binoculars::local(&crate::sim::Player::default(), t)
            } else {
                let reload = if name == "reload" {
                    (1. - t) * crate::sim::RELOAD_SECONDS
                } else {
                    0.
                };
                Figure::with_aim(
                    &Rig::new(height, 0., 0.),
                    t * std::f32::consts::TAU,
                    v,
                    reload,
                    f32::from(name == "ADS"),
                )
            };
            // Match the remote order. pose_with seats the stock and arm
            // once, then the common breath moves the whole assembly.
            let seed = 0.618;
            if name != "binoculars" {
                kit::AimSpring::default().pose_with(&mut f, 0., Some((seed, speed)));
            }
            let mut breath = kit::Breath::new(seed);
            breath.advance(5. + t, injury::IdleProfile::of(seed).breath_hz, speed);
            breath.apply(&mut f, 5. + t, seed);
            let bones = kit::contact::solve_grip(&live(&f));
            let [a, b] = [Vec3::X, Vec3::NEG_X].map(|dir| {
                let mut history = History::default();
                history.sample(&f, 0., H);
                let mut c = Collapse::with_impact(Some(Region::Chest), Some(dir), v, 0., 0)
                    .with_stance(height)
                    .with_live(&mut history);
                c.advance(&map, Transform::IDENTITY, 0.);
                assert_eq!(c.elapsed, 0.);
                let fitted = solve(&drivers(&c.island.unwrap().links));
                joints.map(|j| fitted[j].translation)
            });
            assert_eq!(a, b, "{name} frame {frame}");
            for (j, point) in joints.into_iter().zip(a) {
                let delta = bones[j].translation.distance(point);
                if delta > worst.0 {
                    worst = (delta, BONES[j].name, frame);
                }
            }
        }
        println!(
            "{name} worst pre-tick correction {} {:.2} mm at {}/16",
            worst.1,
            worst.0 * 1000.,
            worst.2
        );
    }
}

#[test]
fn the_free_prop_starts_on_the_live_binoculars_without_a_rifle_impulse() {
    let map = floor();
    for lift in [0., 0.25, 0.5, 0.75, 1.] {
        let f = crate::client::binoculars::local(&crate::sim::Player::default(), lift);
        let pair = f.arms * f.hold.unwrap().pair;
        let mut history = History::default();
        history.sample(
            &Figure::new(&Rig::new(STAND_HEIGHT, 0., 0.), 0., Vec3::ZERO, 0.),
            0.,
            H,
        );
        history.sample(&f, 0., H);
        let c = Collapse::new(Some(Region::Chest), Vec3::ZERO, 0.).with_live(&mut history);
        assert!(c.has_optics());
        let island = c.island.as_ref().unwrap();
        let prop = &island.links[GUN];
        assert_eq!(prop.at, pair);
        assert_eq!(prop.body.linear_velocity, Vec3::ZERO);
        assert_eq!(prop.body.angular_velocity, Vec3::ZERO);
        for shape in island.shapes.iter().filter(|s| s.link == GUN) {
            assert!(
                shape
                    .ends
                    .into_iter()
                    .all(|p| p.length() + shape.radius < 0.16)
            );
        }
        history.sample(&f, 0., H);
        history.sample(&f, 0., H);
        // The reviewed hit drives the head back away from the cups.
        // On a forward fall the helmet can strike them in the first tick.
        let mut c = Collapse::with_impact(Some(Region::Chest), Some(Vec3::Z), Vec3::ZERO, 0., 0)
            .with_live(&mut history);
        c.advance(&map, Transform::IDENTITY, 1. / 30.);
        let at = c.island.as_ref().unwrap().links[GUN].at;
        // Both gloves still hold the raised pair and carry it 32 mm
        // forward in the first tick. The helmet does not touch it.
        assert!(
            at.translation.distance(pair.translation) < 0.035,
            "{lift}: {at:?} vs {pair:?}"
        );
    }
}

#[test]
fn the_glasses_descend_with_the_loaded_gloves_before_release() {
    let map = floor();
    for lift in [0., 1.] {
        let f = crate::client::binoculars::local(&crate::sim::Player::default(), lift);
        let mut history = History::default();
        history.sample(&f, 0., H);
        let mut c = Collapse::with_impact(Some(Region::Chest), Some(Vec3::Z), Vec3::ZERO, 0., 1)
            .with_live(&mut history);
        let start = c.island.as_ref().unwrap();
        assert_eq!(start.grips[0].broken, lift == 0.);
        assert!(!start.grips[1].broken);
        let y = start.links[GUN].centre().y;
        // Three recorded frames after impact the downward motion must
        // travel with the hand, well beyond a gravity-only drop of 49 mm.
        for _ in 0..3 {
            c.advance(&map, Transform::IDENTITY, 1. / 30.);
            let island = c.island.as_ref().unwrap();
            let b = &island.links;
            let grip = &island.grips[1];
            let gap = b[GUN]
                .at
                .transform_point(grip.socket)
                .distance(b[ARM[1] + 2].centre());
            assert!(!grip.broken && gap < 0.05, "lift {lift}, slip {gap}");
            assert!(b[GUN].body.angular_velocity.length() < 13.);
        }
        let drop = y - c.island.as_ref().unwrap().links[GUN].centre().y;
        assert!(drop > 0.12, "lift {lift}, drop {drop}");
    }
}

fn interrupted_action(action: &str, t: f32) -> kit::Handling {
    use kit::{Handling, Item};
    match action {
        "reload" => Handling {
            reload: t,
            ..default()
        },
        "bolt" => Handling {
            bolt: t,
            ..default()
        },
        "lift" | "lower" => Handling {
            item: Item::Glasses,
            draw: 1.,
            lift: if action == "lift" { t } else { 1. - t },
            ..default()
        },
        "wind" => Handling {
            item: Item::Grenade,
            draw: 1.,
            charge: t,
            ..default()
        },
        "throw" => Handling {
            item: Item::Grenade,
            draw: 1.,
            charge: 1.,
            through: t,
            ..default()
        },
        "rocket" => Handling::default(),
        _ => unreachable!(),
    }
}

// Only the hand already off the guard for the magazine settles open.
fn released_grip(action: &str) -> [[f32; 5]; 2] {
    let support = if action == "reload" {
        [0.20, 0.055, 0.08, 0.105, 0.135]
    } else {
        SLACK
    };
    [support, SLACK]
}

#[test]
fn lethal_interruptions_keep_the_sampled_prop_and_velocity() {
    use crate::client::{
        frag,
        kit::{ArmJoint, Handling},
    };
    let map = floor();
    let speed = vec3(0.35, 0., -1.2);
    let sample = |h: Handling| {
        h.pose(
            &crate::net::Pose::of(1, &default()),
            fc_sim::character_profile::standard().gait,
            &kit::AimSpring::default(),
            0.,
            None,
        )
    };
    let mount = Transform::from_xyz(-0.02, 0.045, -0.035);
    let grenade = |f: &Figure| f.arms * ArmJoint::GripHand.pose(f) * mount;
    let mag = |f: &Figure| f.arms * ArmJoint::Magazine.pose(f);
    let mut count = 0;
    for t in [0.09, 0.28, 0.42, 0.54, 0.60, 0.83] {
        for name in ["reload", "bolt", "lift", "lower", "wind", "throw"] {
            let at = |t| interrupted_action(name, t);
            let h = at(t);
            let f = sample(h);
            let old = sample(at(t - H));
            let mut history = History::default();
            history.sample(&old, 0., H);
            history.sample(&f, 0., H);
            let held = (name == "wind").then_some((frag::Held::Grenade, mount));
            let mut c = Collapse::with_impact(Some(Region::Chest), Some(Vec3::Z), speed, 0., 1)
                .interrupt(&mut history, h, held);
            let island = c.island.as_ref().unwrap();
            let b = &island.links;
            let now = spawn(&f);
            let was = spawn(&old);
            assert_eq!(b[GUN].at, now[GUN].at);
            let v = speed + ((now[GUN].centre() - was[GUN].centre()) / H).clamp_length_max(8.);
            assert!(b[GUN].body.linear_velocity.distance(v) < 1e-4);
            let optics = matches!(name, "lift" | "lower");
            assert_eq!(c.stowed().is_some(), optics);
            if let Some(at) = c.stowed() {
                let mount = b[CHEST].at * at;
                let live = f.arms * ArmJoint::Rifle.pose(&f);
                assert!(mount.translation.distance(live.translation) < 1e-5);
                assert!(
                    (mount.rotation * live.rotation.inverse())
                        .to_scaled_axis()
                        .length()
                        < 1e-5
                );
            }
            if matches!(name, "wind" | "throw") {
                assert!(island.grips.iter().all(|g| g.broken));
            }
            let loose = name == "reload" && matches!(t, 0.28 | 0.54 | 0.60);
            assert_eq!(
                c.magazine().is_some(),
                optics || loose || (name == "reload" && t == 0.42)
            );
            let position = |c: &Collapse| {
                let figure = c.figure(&Rig::new(STAND_HEIGHT, 0., 0.));
                let chest = c.island.as_ref().unwrap().links[CHEST].at;
                let item = c.held(&figure);
                assert_eq!(item.is_some(), name == "wind");
                if let Some((_, local)) = item {
                    return Some(chest * ArmJoint::GripHand.pose(&figure) * local);
                }
                c.magazine().map(|at| chest * at)
            };
            if loose || name == "wind" {
                let (a, b) = if loose {
                    (mag(&old), mag(&f))
                } else {
                    (grenade(&old), grenade(&f))
                };
                let first = position(&c).unwrap();
                assert!(first.translation.distance(b.translation) < 1e-5);
                assert!(
                    (first.rotation * b.rotation.inverse())
                        .to_scaled_axis()
                        .length()
                        < 1e-5,
                    "{name} {t}: {first:?} vs {b:?}"
                );
                c.advance(&map, Transform::IDENTITY, H);
                let next = position(&c).unwrap();
                let expected = b.translation
                    + (speed + ((b.translation - a.translation) / H).clamp_length_max(8.)) * H
                    - Vec3::Y * (4.905 * H * H);
                assert!(
                    expected.distance(next.translation) < 1e-5,
                    "{name} {t}: {expected} vs {}",
                    next.translation
                );
                let spin = ((b.rotation * a.rotation.inverse()).to_scaled_axis() / H)
                    .clamp_length_max(12.);
                assert!(
                    (Quat::from_scaled_axis(spin * H) * b.rotation * next.rotation.inverse())
                        .to_scaled_axis()
                        .length()
                        < 1e-5
                );
            }
            for _ in 0..5 {
                c.advance(&map, Transform::IDENTITY, 0.22);
            }
            assert_eq!(c.pose().fingers, released_grip(name), "{name} {t}");
            if loose || name == "wind" {
                let landed = position(&c).unwrap();
                assert!(
                    (0.04..0.19).contains(&landed.translation.y),
                    "{name} {t}: {landed:?}"
                );
                c.advance(&map, Transform::IDENTITY, 0.1);
                assert!(
                    landed
                        .translation
                        .distance(position(&c).unwrap().translation)
                        < 1e-5
                );
            }
            count += 1;
        }
    }
    println!("{count} fatal interruptions, 6 cuts per action");
}

#[test]
fn powered_hits_keep_the_current_action_and_hand_off_recovery_velocity() {
    use crate::client::wounds::{FLINCH_DURATION, FlinchState};
    let dt = 1. / 60.;
    let root = Transform::IDENTITY;
    let map = floor();
    for speed in [0., 1.4, 3.5] {
        let v = Vec3::NEG_Z * speed;
        for region in [Region::UpperArm, Region::Chest, Region::Thigh] {
            let mut history = History::default();
            let mut last = None;
            let mut interrupted = History::default();
            let mut prior_turns: Option<[[Quat; COUNT]; 2]> = None;
            let mut slide = 0f32;
            let mut last_feet = [Vec3::ZERO; 2];
            let mut peak = 0f32;
            let mut step = 0f32;
            let mut rate = 0f32;
            let mut residual = 0f32;
            let mut feet = 0f32;
            for frame in 0..=70 {
                let t = frame as f32 * dt;
                let stride = t * injury::gait_rate(v, STAND_HEIGHT) * speed;
                let h = kit::Handling {
                    reload: 0.03 + t * 0.68,
                    ..default()
                };
                let p = crate::net::Pose::of(
                    1,
                    &crate::sim::Player {
                        speed: v,
                        stride,
                        ..default()
                    },
                );
                let mut f = h.pose(
                    &p,
                    fc_sim::character_profile::standard().gait,
                    &kit::AimSpring::default(),
                    0.,
                    None,
                );
                let live = f;
                let second = frame >= 12;
                let hit = FlinchState {
                    region,
                    point: vec3(0.20, if region == Region::Thigh { 0.6 } else { 1.3 }, -0.1),
                    dir: if second { Vec3::NEG_X } else { Vec3::Z },
                    elapsed: (if second { t - 0.2 } else { t }).min(FLINCH_DURATION),
                    last_trigger: if second { 0.2 } else { 0. },
                };
                history.react(&hit, &[], &root, &mut f, speed, dt);
                // Compare against the same gait and action. The live
                // sprint ankle and moving reload can already exceed
                // the death rate cap, so flag any added excursion.
                let turns =
                    [&live, &f].map(|pose| spawn(pose).each_ref().map(|l| l.joint.rotation(l.q)));
                if let Some(old) = prior_turns {
                    for j in 1..GUN {
                        let [base, reacted] = [0, 1].map(|k| {
                            (turns[k][j] * old[k][j].inverse())
                                .to_scaled_axis()
                                .length()
                                / dt
                        });
                        assert!(
                            reacted <= base.max(limits::RATE) + 0.001,
                            "{region:?} {speed} m/s frame {frame} joint {j}: {reacted} vs {base}"
                        );
                    }
                }
                prior_turns = Some(turns);
                let angle = f.chest.rotation * live.chest.rotation.inverse();
                peak = peak.max(angle.to_scaled_axis().length());
                assert_eq!(f.hands, live.hands);
                assert_eq!(f.reload, live.reload);
                let offsets = [0, 1].map(|i| f.shins[i].end() - live.shins[i].end());
                for i in 0..2 {
                    if offsets[i].y < 0.005 && last_feet[i].y < 0.005 {
                        slide = slide.max((offsets[i] - last_feet[i]).length());
                    }
                }
                last_feet = offsets;
                if speed > 0. || region == Region::Thigh {
                    feet = feet.max(offsets[0].length().max(offsets[1].length()));
                }
                let hand = f.drivers().held[1] - live.drivers().held[1];
                if let Some((prev, q)) = last {
                    step = step.max(hand.distance(prev));
                    let prev_rot: Quat = q;
                    rate = rate.max(
                        (angle * prev_rot.inverse())
                            .to_scaled_axis()
                            .length()
                            .to_degrees()
                            / dt,
                    );
                }
                last = Some((hand, angle));
                if frame <= 25 {
                    let mut pose = live;
                    interrupted.react(&hit, &[], &root, &mut pose, speed, dt);
                    interrupted.sample(&pose, 0., dt);
                }
                if frame == 25 {
                    let old = spawn(&interrupted.previous.unwrap().0);
                    let mut c = Collapse::with_impact(Some(Region::Chest), Some(Vec3::Z), v, 0., 1)
                        .interrupt(&mut interrupted, h, None);
                    let b = &c.island.as_ref().unwrap().links;
                    for j in [ARM[0] + 2, ARM[1] + 2, GUN] {
                        let expect =
                            v + ((b[j].centre() - old[j].centre()) / dt).clamp_length_max(8.);
                        assert!(b[j].body.linear_velocity.distance(expect) < 0.001);
                    }
                    c.advance(&map, root, 0.);
                    let d = drivers(&c.island.as_ref().unwrap().links);
                    let live = f.drivers();
                    for (held, live) in d.held.iter().zip(&live.held) {
                        residual = residual.max(held.distance(*live));
                    }
                }
                history.sample(&f, 0., dt);
                if frame == 70 {
                    assert!(history.reaction.is_none());
                    assert!(angle.to_scaled_axis().length() < 1e-4);
                    assert!(hand.length() < 1e-4);
                    assert!(
                        f.shins[0]
                            .at
                            .translation
                            .distance(live.shins[0].at.translation)
                            < 1e-4
                    );
                }
            }
            println!(
                "{region:?} {speed} m/s peak {:.2} deg relative step {:.2} mm rate {rate:.2} deg/s feet {:.3} mm fatal palm {:.2} mm",
                peak.to_degrees(),
                step * 1000.,
                feet * 1000.,
                residual * 1000.
            );
            assert!(peak > 0.09 && peak < 0.4);
            assert!(feet < 0.0001);
            assert!(slide < 0.006);
            assert!(residual < 0.02);
            assert!(step < 0.06 && rate < 400.);
        }
    }
}

#[test]
fn a_free_shin_neither_drives_itself_nor_locks_on_the_pad() {
    let f = Figure::new(&Rig::new(1.25, 0., 0.), 0., Vec3::ZERO, 0.);
    let mut b = spawn(&f);
    let shin = THIGH[1] + 1;
    b[SKULL].q = Vec3::ZERO;
    b[CHEST].at.rotation =
        Quat::from_rotation_arc(b[shin].at.rotation * Vec3::NEG_Y, vec3(0., 0.6, 0.8))
            * b[CHEST].at.rotation;
    for i in 1..GUN {
        let parent = b[b[i].parent].at;
        b[i].place(parent);
    }
    assert!(free_shin(&b, &[], shin));
    // With no external support, gravity accelerates the entire chain
    // equally. A spring would open the knee even in free fall.
    let bend = b[shin].q.x;
    solver::step(
        &mut b,
        &[],
        solver::Step::Tick(0.),
        &mut solver::Cache::default(),
    );
    assert!((b[shin].q.x - bend).abs() < 1e-5);

    // The pad has a normal lever, but no shear lever about the hinge.
    let mut pad = Contact {
        a: shin,
        b: COUNT,
        point: b[shin].at.translation - Vec3::Y * 0.078,
        normal: Vec3::Y,
        gap: 0.0005,
        friction: 1.15,
        plant: None,
    };
    let mut plants = collision::Plants::default();
    b[shin].body.linear_velocity = Vec3::Y * 0.3;
    plants.update(std::slice::from_mut(&mut pad), &b);
    assert_eq!(pad.plant, Some((pad.point, Vec3::ZERO)));
    b[shin].body.linear_velocity = Vec3::ZERO;
    plants.update(std::slice::from_mut(&mut pad), &b);
    assert_eq!(pad.plant, Some((b[shin].at.translation, Vec3::ZERO)));
    // A boot landing on the next step restores the full plant.
    let mut supported = [
        Contact {
            a: shin + 1,
            point: b[shin + 1].at.translation,
            plant: None,
            ..pad
        },
        pad,
    ];
    plants.update(&mut supported, &b);
    assert_eq!(supported[1].plant, Some((supported[1].point, Vec3::ZERO)));
}

#[test]
fn the_unloaded_shin_falls_after_the_knee_catches_on_a_step() {
    let mut m = floor();
    let yaw = 90f32.to_radians();
    let base = Transform::from_xyz(0.1, 0.16, -3.4).with_rotation(Quat::from_rotation_y(yaw));
    m.block(
        "stair",
        base.transform_point(vec3(0., -0.08, 0.88)),
        vec3(1.7, 0.16, 2.),
        0,
    );
    m.solids_mut()[1].pose.rotation = base.rotation;
    let pose = |time| {
        let phase = 0.618;
        let mut f = Figure::new(&Rig::new(STAND_HEIGHT, 0., 0.), 0., Vec3::ZERO, 0.);
        f.plant([0.; 2], [0.; 2], Figure::rest_load(phase, 1.));
        f.habit(phase, 1.);
        f.look_around(time, phase, 1.);
        kit::AimSpring::default().pose_with(&mut f, 0., Some((phase, 0.)));
        f.breathe(time, phase, 0.);
        f
    };
    let dt = 1. / 30.;
    for seed in 0..10 {
        let mut history = History::default();
        history.sample(&pose(5.3 - dt), yaw, dt);
        history.sample(&pose(5.3), yaw, dt);
        let mut c = Collapse::with_impact(
            Some(Region::Chest),
            Some(Quat::from_rotation_y(yaw + std::f32::consts::PI) * Vec3::Z),
            Vec3::ZERO,
            yaw,
            seed,
        )
        .with_live(&mut history);
        let mut audit = ContactAudit::default();
        for tick in 0..=360 {
            c.advance(&m, base, if tick == 0 { 0. } else { H });
            let island = c.island.as_ref().unwrap();
            let b = &island.links;
            let cs = contacts(b, &island.shapes, &m, base, island.released, H);
            audit.sample(island, &cs, tick);
            if island.sleep.is_some() {
                println!("stair seed {seed} slept after {:.3} s", tick as f32 * H);
                // Both feet can land at different levels. A raised boot
                // must have its own contact beyond the grounded knee.
                for j in THIGH {
                    let rise = b[j + 2].at.translation.y - b[j + 1].at.translation.y;
                    let boot = cs
                        .iter()
                        .any(|c| (c.a == j + 2 || c.b == j + 2) && c.gap < 0.005);
                    assert!(
                        rise <= 0.10 || boot,
                        "seed {seed} link {j} suspended {rise} m"
                    );
                }
                break;
            }
        }
        assert!(c.island.as_ref().unwrap().sleep.is_some(), "seed {seed}");
        audit.verify("stairs");
    }
}

#[test]
fn prone_flinches_yield_without_lifting_the_base_or_losing_the_rifle() {
    use crate::client::wounds::{FLINCH_DURATION, FlinchState};
    let root = Transform::IDENTITY;
    let dt = 1. / 60.;
    let rig = Rig::new(crate::sim::PRONE_HEIGHT, 0., 0.);
    let mut peak = 0f32;
    for speed in [0., 0.55] {
        let v = Vec3::NEG_Z * speed;
        for region in REGIONS {
            for n in 0..8 {
                let mut history = History::default();
                let mut moved = 0f32;
                let mut last = Quat::IDENTITY;
                for frame in 0..=80 {
                    let t = frame as f32 * dt;
                    let mut f = Figure::new(&rig, t * 4.8 * speed, v, 0.);
                    let live = f;
                    let second = frame >= 12;
                    let hit = FlinchState {
                        region,
                        point: vec3(0.20, 0.15, -0.5),
                        dir: Quat::from_rotation_y(
                            (n as f32 + if second { 2. } else { 0. }) * std::f32::consts::FRAC_PI_4,
                        ) * Vec3::Z,
                        elapsed: (if second { t - 0.2 } else { t }).min(FLINCH_DURATION),
                        last_trigger: if second { 0.2 } else { 0. },
                    };
                    history.react(&hit, &[], &root, &mut f, speed, dt);
                    let q = f.chest.rotation * live.chest.rotation.inverse();
                    assert!((q * last.inverse()).to_scaled_axis().length() < limits::RATE * dt);
                    last = q;
                    assert_eq!(f.hands, live.hands);
                    for i in 0..2 {
                        assert_eq!(f.shins[i].end(), live.shins[i].end());
                        let delta = f.drivers().held[i].distance(live.drivers().held[i]);
                        moved = moved.max(delta);
                        assert!(delta < 0.023, "{region:?}: {delta}");
                        if frame == 80 {
                            assert!(delta < 0.0001);
                        }
                    }
                }
                assert!(moved > 0.001, "{region:?} {n}: {moved}");
                peak = peak.max(moved);
            }
        }
    }
    println!("Prone peak held displacement {peak:.5} m");
}

#[test]
fn fatal_hits_inherit_the_wounded_crawl_and_settle() {
    // The four standard sweeps start from a stance. Also interrupt the
    // rendered pull, including the previous frame used for momentum.
    use crate::{
        net::Pose,
        sim::{PRONE_HEIGHT, Player},
    };
    let map = floor();
    let mut peak = 0f32;
    let mut sleep = 0f32;
    for region in [Region::Thigh, Region::Forearm] {
        for right in [false, true] {
            for dir in [Vec3::NEG_Z, Vec3::Z, Vec3::X, Vec3::NEG_X] {
                let speed = dir * 0.55;
                let mut p = Player {
                    height: PRONE_HEIGHT,
                    speed,
                    ..default()
                };
                p.health.wound(region, right);
                let mut history = History::default();
                let dt = 1. / 30.;
                for frame in 0..12 {
                    p.stride = frame as f32 * dt * 4.8 * 0.55;
                    let pose = Pose::of(1, &p);
                    let mut f = fc_server::rewind::body(&pose).figure;
                    kit::AimSpring::default().pose_with(&mut f, 0., Some((0.618, 0.55)));
                    history.arm_support(&mut f, &pose, None, Some(&p.health), dt);
                    history.sample(&f, 0., dt);
                }
                let mut c = Collapse::new(Some(Region::Chest), speed, 0.).with_live(&mut history);
                let mut audit = JointAudit::default();
                for tick in 1..=360 {
                    c.advance(&map, Transform::IDENTITY, H);
                    let island = c.island.as_ref().unwrap();
                    audit.sample(&island.links, tick);
                    if island.quiet >= SLEEP {
                        break;
                    }
                }
                assert!(
                    c.island.as_ref().unwrap().quiet >= SLEEP,
                    "{region:?} {right} {dir}"
                );
                peak = peak.max(audit.rate.value);
                sleep = sleep.max(c.elapsed);
            }
        }
    }
    println!("16 wounded crawl deaths, peak {peak:.2} deg/s, asleep by {sleep:.3} s");
}

#[test]
fn repeated_strikes_follow_the_action_through_recovery_and_fatal_cuts() {
    use crate::{
        client::{
            kit::{Handling, Item},
            wounds::FlinchState,
        },
        net::Pose,
        sim::Player,
    };
    let dt = 1. / 60.;
    let gait = fc_sim::character_profile::standard().gait;
    let map = floor();
    let mut peaks = [0f32; 5];
    let mut count = 0;
    for action in [
        "carry", "aim", "reload", "bolt", "lift", "lower", "throw", "release", "crouch", "crawl",
        "drop",
    ] {
        for moving in [false, true] {
            let speed = if !moving {
                0.
            } else if matches!(action, "crawl" | "drop") {
                0.55
            } else {
                1.4
            };
            let velocity = vec3(0.8, 0., -0.6) * speed;
            for region in [
                Region::UpperArm,
                Region::Forearm,
                Region::Chest,
                Region::Thigh,
                Region::Shin,
            ] {
                // Replay the same timeline up to either side of the
                // repeat, the return stroke, or completed recovery.
                for end in [11, 12, 23, 37, 80] {
                    let mut history = History::default();
                    let mut incident = None;
                    let mut prev = [Vec3::ZERO; 2];
                    let mut prior_turn = Quat::IDENTITY;
                    for frame in 0..=end {
                        let t = frame as f32 * dt;
                        let u = 0.08 + 0.65 * t;
                        let h = match action {
                            "aim" => Handling {
                                sights: u,
                                ..default()
                            },
                            "reload" => Handling {
                                reload: u,
                                ..default()
                            },
                            "bolt" => Handling {
                                bolt: u,
                                ..default()
                            },
                            "lift" | "lower" => Handling {
                                item: Item::Glasses,
                                draw: 1.,
                                lift: if action == "lift" { u } else { 1. - u },
                                ..default()
                            },
                            "throw" => Handling {
                                item: Item::Grenade,
                                draw: 1.,
                                charge: u,
                                ..default()
                            },
                            "release" => Handling {
                                item: Item::Grenade,
                                draw: 1.,
                                charge: 1.,
                                through: u,
                                ..default()
                            },
                            _ => Handling::default(),
                        };
                        let height = match action {
                            "crouch" => 1.25,
                            "crawl" => 0.68,
                            "drop" => (1.12 - 0.35 * t).max(0.68),
                            _ => STAND_HEIGHT,
                        };
                        let stride = t * injury::gait_rate(velocity, height) * speed;
                        let p = Pose::of(
                            1,
                            &Player {
                                feet: velocity * t,
                                speed: velocity,
                                height,
                                stride,
                                ..default()
                            },
                        );
                        let root = Transform::from_translation(p.feet);
                        let mut f = h.pose(&p, gait, &kit::AimSpring::default(), 0., None);
                        fc_server::rewind::brace_rifle(&mut f, &p);
                        let live = f;
                        let d = live.drivers();
                        if frame == 0 || frame == 12 {
                            let j = usize::from(frame == 12);
                            let at = match region {
                                Region::UpperArm => d.shoulders[j].lerp(d.elbows[j], 0.5),
                                Region::Forearm => d.elbows[j].lerp(d.held[j], 0.5),
                                Region::Thigh => d.hips[j].lerp(d.knees[j], 0.5),
                                Region::Shin => d.knees[j].lerp(d.ankles[j], 0.5),
                                _ => d.chest.transform_point(vec3(SIDES[j] * 0.1, 0.3, 0.)),
                            };
                            incident = Some(FlinchState {
                                region,
                                elapsed: 0.,
                                last_trigger: t,
                                point: p.feet + at,
                                dir: if j == 0 { Vec3::Z } else { Vec3::NEG_X },
                            });
                        }
                        let hit = incident.as_mut().unwrap();
                        hit.elapsed = t - hit.last_trigger;
                        history.react(hit, &[], &root, &mut f, speed, dt);
                        history.sample(&f, 0., dt);
                        assert_eq!(f.hands, live.hands);
                        assert_eq!(f.reload, live.reload);
                        assert_eq!(f.hold.is_some(), live.hold.is_some());
                        let turn = f.chest.rotation * live.chest.rotation.inverse();
                        if matches!(frame, 6 | 18) {
                            assert!(
                                turn.to_scaled_axis().length() > 0.001,
                                "no response {action} {speed} {region:?} {frame}"
                            );
                        }
                        let rate = (turn * prior_turn.inverse()).to_scaled_axis().length() / dt;
                        peaks[0] = peaks[0].max(rate.to_degrees());
                        assert!(rate < limits::RATE);
                        prior_turn = turn;
                        let posed = f.drivers();
                        for i in 0..2 {
                            let offset = posed.held[i] - d.held[i];
                            peaks[1] = peaks[1].max(offset.distance(prev[i]) * 1000.);
                            prev[i] = offset;
                            if moving
                                || matches!(region, Region::Thigh | Region::Shin)
                                || live.prone > 0.
                                || action == "crouch"
                            {
                                let drift = posed.ankles[i].distance(d.ankles[i]);
                                peaks[2] = peaks[2].max(drift * 1000.);
                                assert!(drift < 1e-4);
                            }
                            if frame == 80 {
                                assert!(history.reaction.is_none());
                                assert!(offset.length() < 1e-4);
                                assert!(posed.ankles[i].distance(d.ankles[i]) < 1e-4);
                                assert!(turn.to_scaled_axis().length() < 1e-4);
                            }
                        }
                        if frame != end || end == 80 {
                            continue;
                        }
                        let next = p.feet + velocity * dt;
                        let origin = |feet| history.interruption_origin(p.feet, feet, velocity, dt);
                        assert!(origin(next).distance(p.feet) < 1e-5);
                        assert_eq!(origin(p.feet), p.feet);
                        let correction = next + Vec3::X * 2.;
                        assert_eq!(origin(correction), correction);
                        let before = spawn(&history.previous.unwrap().0);
                        let mut c = Collapse::with_impact(
                            Some(Region::Chest),
                            Some(Vec3::Z),
                            velocity,
                            0.,
                            1,
                        )
                        .interrupt(&mut history, h, None);
                        assert!(history.reaction.is_none());
                        let links = &c.island.as_ref().unwrap().links;
                        let now = spawn(&f);
                        for j in [GUN, THIGH[0] + 2, THIGH[1] + 2, ARM[0] + 2, ARM[1] + 2] {
                            assert_eq!(links[j].at, now[j].at);
                            let vel = velocity
                                + ((now[j].centre() - before[j].centre()) / dt)
                                    .clamp_length_max(8.);
                            assert!(links[j].body.linear_velocity.distance(vel) < 0.001);
                        }
                        c.advance(&map, root, 0.);
                        let fit = drivers(&c.island.as_ref().unwrap().links);
                        for i in 0..2 {
                            peaks[3] = peaks[3].max(fit.held[i].distance(posed.held[i]) * 1000.);
                            peaks[4] =
                                peaks[4].max(fit.ankles[i].distance(posed.ankles[i]) * 1000.);
                        }
                        count += 1;
                    }
                }
            }
        }
    }
    println!(
        "{count} fatal cuts. Peak trunk deg/s, palm step, plant, fatal palm and ankle mm {peaks:?}"
    );
    assert!(peaks[1] < 60. && peaks[3] < 20. && peaks[4] < 20.);
}

#[test]
fn the_victim_can_move_past_the_hit_without_switching_sides() {
    use crate::client::wounds::FlinchState;
    let v = vec3(1.4, 0., 0.);
    let dt = 1. / 60.;
    for region in [Region::Chest, Region::UpperArm, Region::Thigh] {
        let mut history = [History::default(), History::default()];
        for frame in 0..28 {
            let t = frame as f32 * dt;
            let f = Figure::new(&Rig::new(STAND_HEIGHT, 0., 0.), 2.5 * t, v, 0.);
            let hit = FlinchState {
                region,
                elapsed: t,
                last_trigger: 0.,
                point: vec3(0.11, 1.2, -0.05),
                dir: Vec3::Z,
            };
            // Identical gait seen on a treadmill and traversing the range.
            let [a, b] = [0, 1].map(|i| {
                let mut pose = f;
                let root = Transform::from_translation(v * t * i as f32);
                history[i].react(&hit, &[], &root, &mut pose, v.length(), dt);
                pose.drivers()
            });
            assert!(a.chest.rotation.angle_between(b.chest.rotation) < 0.002);
            for i in [0, 1] {
                assert!(a.elbows[i].distance(b.elbows[i]) < 1e-5);
                assert!(a.hips[i].distance(b.hips[i]) < 1e-5);
            }
        }
    }
}

#[test]
fn paired_contacts_follow_posed_segments_in_each_stance() {
    use crate::client::wounds::PendingWound;
    let feet = vec3(3., 0., -7.);
    let yaw = 1.3;
    let world = Quat::from_rotation_y(yaw);
    let mut count = 0;
    for (height, speed) in [
        (STAND_HEIGHT, 0.),
        (STAND_HEIGHT, 3.5),
        (1.25, 0.),
        (0.68, 0.55),
    ] {
        for phase in 0..8 {
            let v = Vec3::NEG_Z * speed;
            let f = Figure::new(
                &Rig::new(height, 0., 0.),
                phase as f32 * std::f32::consts::FRAC_PI_4,
                v,
                0.,
            );
            let b = spawn(&f);
            let shapes = collision::shapes(&b, false);
            for (region, limbs) in [
                (Region::UpperArm, ARM),
                (Region::Forearm, ARM.map(|j| j + 1)),
                (Region::Thigh, THIGH),
                (Region::Shin, THIGH.map(|j| j + 1)),
            ] {
                for (i, j) in limbs.into_iter().enumerate() {
                    let shape = shapes.iter().find(|s| s.link == j).unwrap();
                    let point = b[j]
                        .at
                        .transform_point(shape.ends[0].lerp(shape.ends[1], 0.5));
                    let hit = PendingWound {
                        victim: Some(42),
                        region,
                        world_point: feet + world * point,
                        shot_dir: world * Vec3::Z,
                        damage: 1,
                    };
                    let mut c = Collapse::from_hit(Some(hit), None, feet, world * v, yaw, 42);
                    let (actual, sign, where_at) = c.strike(&b, &shapes);
                    assert_eq!(
                        (actual, sign),
                        (j, SIDES[i]),
                        "{height} {speed} {phase} {region:?}"
                    );
                    assert!(where_at.unwrap().distance(point) < 1e-5);
                    for dir in [Vec3::Z, Vec3::X, Vec3::NEG_X, Vec3::NEG_Z] {
                        c.impact = Some(Impact::Parade(i));
                        c.direction = dir;
                        assert_eq!(
                            c.strike(&b, &shapes).0,
                            j,
                            "{height} {speed} {phase} {region:?} {dir:?}"
                        );
                    }
                    count += 1;
                }
            }
        }
    }
    println!("{count} paired limb samples");
}

#[test]
fn every_interrupted_grip_unloads_from_all_thirty_fitted_bones() {
    use crate::client::{
        Controls, frag, killcam::Killcam, rocket_launcher as rocket, skin::SkinnedBody,
        watch::Watch,
    };
    use crate::sim::{Player, WeaponSlot, rocket::RELOAD_SECONDS};
    use kit::{ArmJoint, LocalShadowBody};
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default()))
        .init_asset::<Mesh>()
        .init_asset::<Image>()
        .init_asset::<StandardMaterial>()
        .init_asset::<WorldAsset>()
        .init_asset::<bevy::gltf::Gltf>()
        .init_resource::<Player>()
        .init_resource::<Controls>()
        .init_resource::<Watch>()
        .init_resource::<Killcam>()
        .init_resource::<rocket::Held>()
        .add_systems(Update, (rocket::show, fingers::sample))
        .add_systems(
            PostUpdate,
            (fingers::unload, props::launchers, super::super::show_prop).chain(),
        );
    let assets = app.world().resource::<AssetServer>().clone();
    let actor = app
        .world_mut()
        .commands()
        .spawn((LocalShadowBody::default(), Transform::default()))
        .with_children(|body| kit::soldier(body, &assets, None, kit::Owner::Local, &default(), 0))
        .id();
    app.world_mut().flush();
    let world = app.world_mut();
    let skin = world
        .query_filtered::<Entity, With<SkinnedBody>>()
        .single(world)
        .unwrap();
    let digits: Vec<_> = skeleton::BONES
        .iter()
        .enumerate()
        .filter(|(_, b)| b.name.starts_with("finger"))
        .map(|(i, b)| {
            (
                i,
                world
                    .spawn((ChildOf(skin), Name::new(b.name), Transform::default()))
                    .id(),
            )
        })
        .collect();
    assert_eq!(digits.len(), 30);
    let read = |app: &mut App| {
        let w = app.world_mut();
        let (tube, vis) = w
            .query_filtered::<(&Transform, &Visibility), With<rocket::Launcher>>()
            .single(w)
            .unwrap();
        let tube = (*vis != Visibility::Hidden).then_some(*tube);
        let (round, vis) = w
            .query_filtered::<(&Transform, &Visibility), With<rocket::Round>>()
            .single(w)
            .unwrap();
        (tube, (*vis != Visibility::Hidden).then_some(*round))
    };
    let same = |a: Transform, b: Transform| {
        assert!(a.translation.distance(b.translation) < 1e-5);
        assert!(a.scale.distance(b.scale) < 1e-5);
        assert!(
            (a.rotation * b.rotation.inverse())
                .to_scaled_axis()
                .length()
                < 1e-4
        );
    };
    let map = floor();
    let speed = vec3(0.35, 0., -1.2);
    let mount = Transform::from_xyz(-0.02, 0.045, -0.035);
    let mut count = 0;
    let mut peak = Vec3::ZERO;
    for action in ["reload", "bolt", "lift", "lower", "wind", "throw", "rocket"] {
        let launcher = action == "rocket";
        let ready = launcher.then_some(0.);
        for progress in ready.into_iter().chain([0.09, 0.18, 0.30, 0.49, 0.90]) {
            let mut last = None;
            let mut prev = None;
            let interval = if launcher { H / RELOAD_SECONDS } else { H };
            for t in [progress - interval, progress] {
                let h = interrupted_action(action, t);
                let mut player = Player::default();
                if launcher {
                    player.slot = WeaponSlot::Rocket;
                    if progress > 0. {
                        player.rocket_reload = (1. - t) * RELOAD_SECONDS;
                    }
                }
                let pose = crate::net::Pose::of(1, &player);
                let mut f = h.pose(
                    &pose,
                    fc_sim::character_profile::standard().gait,
                    &kit::AimSpring::default(),
                    0.,
                    None,
                );
                if let Some(carry) = rocket::Carry::local(&player) {
                    f = injury::Body::player(&player).figure;
                    rocket::hold(&mut f, carry);
                }
                app.insert_resource(player);
                let mut a = app.world_mut().get_mut::<LocalShadowBody>(actor).unwrap();
                a.collapse = None;
                a.motion.arm_support(&mut f, &pose, None, None, H);
                a.motion.sample(&f, 0., H);
                app.update();
                prev = last.replace((h, f, read(&mut app)));
            }
            let (h, f, (tube, case)) = last.unwrap();
            let (_, old, (prior, prior_case)) = prev.unwrap();
            let mut d = f.drivers();
            if action == "reload" || action == "bolt" {
                d.rifle = Some((f.arms * ArmJoint::Rifle.pose(&f)).rotation);
            }
            let mut live = skeleton::local(&kit::contact::solve_grip(&d));
            for &(i, id) in &digits {
                // A fitted pose can differ from the nominal Drivers.
                live[i].rotation *= Quat::from_rotation_x(0.07);
                live[i].scale.x *= 1.01;
                *app.world_mut().get_mut::<Transform>(id).unwrap() = live[i];
            }
            app.world_mut().resource_mut::<Player>().health.hp = 0;
            let mut a = app.world_mut().get_mut::<LocalShadowBody>(actor).unwrap();
            let held = (action == "wind").then_some((frag::Held::Grenade, mount));
            let mut c = Collapse::with_impact(Some(Region::Chest), Some(Vec3::Z), speed, 0., 1)
                .interrupt(&mut a.motion, h, held);
            assert_eq!(c.has_launcher(), launcher);
            assert_eq!(c.held(&f).is_some(), action == "wind");
            assert_eq!(c.has_optics(), matches!(action, "lift" | "lower"));
            assert_eq!(tube.is_some(), launcher);
            if let Some(tube) = tube {
                let island = c.island.as_ref().unwrap();
                let gun = &island.links[GUN];
                same(gun.at, f.arms * tube);
                let expected = speed
                    + ((gun.centre() - (old.arms * prior.unwrap()).transform_point(gun.com)) / H)
                        .clamp_length_max(8.);
                assert!(expected.distance(gun.body.linear_velocity) < 1e-4);
                assert_eq!(case.is_some(), progress != 0.30);
            }
            let initial = c.island.as_ref().unwrap().links[GUN].at;
            c.advance(&map, Transform::IDENTITY, 0.);
            let b = &c.island.as_ref().unwrap().links;
            let fit = drivers(b);
            for i in [0, 1] {
                // Compare with the fixed-length arm the skin draws,
                // not its pole hint. Exclude the ensuing impact tick.
                let (elbow, wrist) = limits::elbow_of(&d, i);
                let error = vec3(
                    fit.held[i].distance(d.held[i]),
                    fit.elbows[i].distance(elbow),
                    b[ARM[i] + 2].at.translation.distance(wrist),
                );
                peak = peak.max(error);
                assert!(
                    error.cmplt(vec3(0.005, 0.025, 0.040)).all(),
                    "{action} {progress} {i} {error:?}"
                );
            }
            same(initial, b[GUN].at);
            a.collapse = Some(c);
            app.update();
            let mut previous = live;
            let mut wrists = fit.hands;
            for step in 0..=72 {
                let c = app
                    .world()
                    .get::<LocalShadowBody>(actor)
                    .unwrap()
                    .collapse
                    .as_ref()
                    .unwrap();
                let island = c.island.as_ref().unwrap();
                assert_eq!(island.fingers.as_ref().unwrap().len(), 30);
                if matches!(action, "wind" | "throw") {
                    // The gloves must ease apart without either wrist
                    // spinning free after it loses contact.
                    for (old, arm) in wrists.iter_mut().zip(ARM) {
                        let hand = island.links[arm + 2].at.rotation;
                        let rate = old.angle_between(hand).to_degrees() / H;
                        assert!(rate <= 400., "{action} {progress} step {step}: {rate}°/s");
                        *old = hand;
                    }
                }
                if step == 72 {
                    assert!(!island.unhooking_gloves, "{action} {progress}");
                }
                for &(i, id) in &digits {
                    let at = *app.world().get::<Transform>(id).unwrap();
                    if step == 0 {
                        same(at, live[i]);
                    }
                    assert!(at.rotation.angle_between(previous[i].rotation) < 0.12);
                    previous[i] = at;
                }
                if launcher {
                    let at = island.links[CHEST].at;
                    let gun = island.links[GUN].at;
                    let (drawn, shown) = read(&mut app);
                    same(at * drawn.unwrap(), gun);
                    assert_eq!(shown.is_some(), case.is_some());
                    if step == 0
                        && let Some(local) = case
                    {
                        same(shown.unwrap(), local);
                    }
                    if let Some(local) = case {
                        if local.translation.length() < 0.001 {
                            same(local, shown.unwrap());
                        } else if step == 1 {
                            // A detached case integrates from its centre,
                            // independent of the motion of the tube.
                            let centre = |at: Transform| at.transform_point(Vec3::Z * 0.4125);
                            let now = centre(f.arms * tube.unwrap() * local);
                            let old = centre(old.arms * prior.unwrap() * prior_case.unwrap());
                            let actual = centre(gun * shown.unwrap());
                            let expected = now
                                + (speed + ((now - old) / H).clamp_length_max(8.)) * H
                                - Vec3::Y * (4.905 * H * H);
                            assert!(actual.distance(expected) < 1e-5);
                        }
                    }
                    let w = app.world_mut();
                    assert!(
                        w.query::<(&ArmJoint, &Visibility)>()
                            .iter(w)
                            .filter(|(p, _)| matches!(
                                p,
                                ArmJoint::Rifle | ArmJoint::Magazine | ArmJoint::Binoculars
                            ))
                            .all(|(_, v)| *v == Visibility::Hidden)
                    );
                }
                let mut a = app.world_mut().get_mut::<LocalShadowBody>(actor).unwrap();
                a.collapse
                    .as_mut()
                    .unwrap()
                    .advance(&map, Transform::IDENTITY, H);
                app.update();
            }
            let mut relaxed = skeleton::rest_drivers();
            relaxed.fingers = released_grip(action);
            let slack = skeleton::local(&skeleton::solve(&relaxed));
            for &(i, id) in &digits {
                same(*app.world().get::<Transform>(id).unwrap(), slack[i]);
            }
            count += 1;
        }
    }
    println!(
        "{count} fatal cuts with all {} fitted finger transforms, max palm/elbow/wrist {:?} mm",
        digits.len(),
        peak * 1000.
    );
}

#[test]
fn replacing_a_sleeping_support_inside_unchanged_bounds_wakes_before_the_next_tick() {
    use avian3d::prelude::Collider;
    let mut m = floor();
    m.block("deck", vec3(0., 0.6, 0.), vec3(9., 0.2, 9.), 0);
    let base = Transform::from_xyz(0., 0.70, 0.);
    let mut c = Collapse::new(None, Vec3::ZERO, 0.);
    settle(&mut c, &m, base);
    let pose = |c: &Collapse| c.island.as_ref().unwrap().links.each_ref().map(|l| l.at);
    let initial = pose(&c);
    // Rebuilding an identical box must leave the entire island quiet.
    m.solids_mut()[1].collider = Collider::cuboid(9., 0.2, 9.);
    c.advance(&m, base, H);
    let island = c.island.as_ref().unwrap();
    assert!(island.sleep.is_some());
    let mut audit = ContactAudit::default();
    let cs = contacts(&island.links, &island.shapes, &m, base, island.released, 0.);
    audit.sample(island, &cs, 0);
    // Keep the outside edges but remove the deck from between them.
    let rail = Collider::cuboid(0.1, 0.2, 9.);
    m.solids_mut()[1].collider = Collider::compound(vec![
        (Vec3::X * 4.45, Quat::IDENTITY, rail.clone()),
        (Vec3::NEG_X * 4.45, Quat::IDENTITY, rail),
    ]);
    c.advance(&m, base, H * 0.5);
    assert!(c.island.as_ref().unwrap().sleep.is_none());
    assert_eq!(pose(&c), initial);
    c.advance(&m, base, H * 0.5);
    assert!(pose(&c)[CHEST].translation.y < initial[CHEST].translation.y);
    for tick in 361..=720 {
        let island = c.island.as_ref().unwrap();
        let cs = contacts(&island.links, &island.shapes, &m, base, island.released, 0.);
        audit.sample(island, &cs, tick);
        if island.sleep.is_some() {
            break;
        }
        c.advance(&m, base, H);
    }
    audit.verify("deck");
    let end = pose(&c);
    assert!(initial[CHEST].translation.y - end[CHEST].translation.y > 0.55);
    for _ in 0..120 {
        c.advance(&m, base, H);
        assert!(c.island.as_ref().unwrap().sleep.is_some());
        assert_eq!(pose(&c), end);
    }
}

#[test]
fn powered_burst_stacks_inside_the_brace_and_passes_momentum_to_the_fatal_link() {
    use crate::{client::wounds::WoundQueue, injury::Strike, sim::Shot};
    let dt = 1. / 60.;
    let root = Transform::from_xyz(3., 0., -5.).with_rotation(Quat::from_rotation_y(0.7));
    let rig = Rig::new(STAND_HEIGHT, 0., 0.);
    let speed = Vec3::NEG_Z * 3.5;
    for (region, link) in [
        (Region::Chest, CHEST),
        (Region::UpperArm, ARM[0]),
        (Region::Thigh, THIGH[0]),
    ] {
        let mut history = [History::default(), History::default()];
        let mut queue = WoundQueue::default();
        for frame in 0..=7 {
            let time = frame as f32 * dt;
            let live = Figure::new(
                &rig,
                4.68 + time * injury::gait_rate(speed, STAND_HEIGHT) * speed.length(),
                speed,
                0.,
            );
            let b = spawn(&live);
            let dir = if region == Region::UpperArm {
                let grip = b[link + 2].at.translation - b[link].at.translation;
                grip.cross(b[link].centre() - b[link].at.translation)
                    .normalize()
            } else {
                Vec3::Z
            };
            let end = root.transform_point(b[link].centre() - dir * 0.06);
            let shot = Shot {
                tracer: false,
                hit: None,
                entry: None,
                aim: end,
                eye: root.translation,
                muzzle: end - root.rotation * dir,
                end,
                strike: Some(Strike {
                    region,
                    damage: 10,
                    remaining: if frame == 7 { 0 } else { 80 },
                    count: 1,
                }),
            };
            if matches!(frame, 0 | 5 | 7) {
                queue.record_confirmed_strike(Some(9), &shot, time);
            }
            if frame == 7 {
                let motion = &mut history[1];
                let prior = spawn(&motion.previous.unwrap().0);
                let current = motion.last.unwrap().0;
                let posed = spawn(&current);
                let mut fatal = Collapse::from_hit(
                    Some(queue.take_fatal_impact(9).unwrap()),
                    None,
                    root.translation,
                    root.rotation * speed,
                    0.7,
                    9,
                );
                fatal.start(&current, None);
                let kick = fatal.island.take().unwrap();
                let cut = fatal.with_live(motion);
                for (j, l) in cut.island.unwrap().links.iter().enumerate() {
                    assert_eq!(l.at, posed[j].at);
                    let linear = (posed[j].centre() - prior[j].centre()) / dt;
                    let angular = (posed[j].at.rotation * prior[j].at.rotation.inverse())
                        .to_scaled_axis()
                        / dt;
                    let impulse = &kick.links[j].body;
                    assert!(
                        l.body
                            .linear_velocity
                            .distance(impulse.linear_velocity + linear.clamp_length_max(8.))
                            < 1e-4
                    );
                    assert!(
                        l.body
                            .angular_velocity
                            .distance(impulse.angular_velocity + angular.clamp_length_max(12.))
                            < 1e-4
                    );
                }
                break;
            }
            let [single, burst] = [0, 1].map(|i| {
                let mut f = live;
                let extra = if i == 0 { &[][..] } else { queue.followups(9) };
                history[i].react(
                    &queue.flinches[&9],
                    extra,
                    &root,
                    &mut f,
                    speed.length(),
                    dt,
                );
                history[i].sample(&f, 0.7, dt);
                f
            });
            if frame == 5 {
                // In the local arm frame a trunk twist alone cannot pass.
                let at = |f: &Figure| match region {
                    Region::UpperArm => live.arms.rotation * f.elbows[0],
                    Region::Thigh => f.thighs[0].at.translation,
                    _ => f.chest.translation,
                };
                let delta = at(&burst) - at(&single);
                println!("{region:?} second impulse {delta:?}");
                assert!(delta.dot(dir) > 0.0005 && delta.length() < 0.02);
                assert_eq!(burst.elbows[1], single.elbows[1]);
                assert_eq!(burst.hands, single.hands);
                assert!(burst.shins[0].end().distance(live.shins[0].end()) < 1e-6);
            }
            queue.step_flinches(dt);
            assert!(queue.followups(9).is_empty());
        }
    }
}
