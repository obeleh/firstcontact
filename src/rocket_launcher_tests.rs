use super::*;

fn rocketeer() -> Player {
    let mut p = Player::default();
    p.select_kit(UnitRole::Grenadier, RifleVariant::Carbine)
        .unwrap();
    p.slot = WeaponSlot::Rocket;
    p
}

#[test]
fn the_reload_shows_three_stages_without_a_jump() {
    // The round leaves view once, while the hand fetches a new one.
    let steps = (rocket::RELOAD_SECONDS / net::DT) as usize;
    let at = |i: usize| rocket::RELOAD_SECONDS - i as f32 * net::DT;
    let mut gone = 0;
    for i in 1..steps {
        let (a, b) = (round_pose(at(i - 1)), round_pose(at(i)));
        gone += usize::from(a.is_some() && b.is_none());
        if let (Some(a), Some(b)) = (a, b) {
            let step = a.translation.distance(b.translation);
            assert!(step < 0.1, "round jumps {step} at {}", at(i));
        }
        let (a, b) = (view_pose(0., 0., at(i - 1)), view_pose(0., 0., at(i)));
        assert!(a.translation.distance(b.translation) < 0.06);
        assert!(a.rotation.angle_between(b.rotation) < 0.12);
    }
    assert_eq!(gone, 1);
    assert_eq!(round_pose(0.), Some(Transform::IDENTITY));
    let ready = view_pose(0., 0., 0.);
    let last = view_pose(0., 0., 0.001);
    assert!(ready.translation.distance(last.translation) < 0.01);
    // Unlatching turns it; locking turns it back.
    let turn = |left| {
        round_pose(left)
            .unwrap()
            .rotation
            .angle_between(Quat::IDENTITY)
    };
    assert!(turn(rocket::RELOAD_SECONDS) < 0.01);
    assert!(turn(Stage::Lock.seconds()) > 0.8);
    assert!(turn(0.2) < 0.01);
}

#[test]
fn the_sight_comes_to_the_eye() {
    let eye = view_pose(1., 0., 0.).transform_point(EYEPIECE);
    assert!(eye.xy().length() < 1e-4, "{eye}");
    assert!((-0.08..-0.02).contains(&eye.z));
    assert!(view_pose(0., 1., 0.).translation.y < view_pose(0., 0., 0.).translation.y - 0.3);
}

#[test]
fn the_reticle_marks_drop_and_range() {
    // Marks run down the ladder in order and stay inside the lens.
    let marks: Vec<_> = HUNDREDS.map(|r| holdover(r as f32 * 100.)).into();
    assert!(
        marks.is_sorted() && marks[0] > 0.02 && marks[4] < 0.42,
        "{marks:?}"
    );
    // A soldier at 200 m fills the step labelled 2 and no other.
    let tall = 0.5 * (STADIA_HEIGHT / 200.) / half_view();
    assert!((stadia(200.) - tall).abs() < 1e-6);
    assert!((stadia(200.) - stadia(300.)).abs() > 0.005);

    let (w, h) = (1920_u32, 1080_u32);
    let mask = reticle(w, h);
    let at = |x: f32, y: f32| {
        let column = (w as f32 / 2. + x * h as f32).round() as u32;
        let row = (h as f32 / 2. + y * h as f32).round() as u32;
        (row.saturating_sub(1)..=row + 1)
            .map(|r| mask[(r * w + column) as usize])
            .max()
            .unwrap()
    };
    assert_eq!(at(0.005, 0.004), 0, "the aiming point is open");
    assert_eq!(at(0.2, -0.2), 0, "clear glass");
    assert_eq!(at(0.48, 0.), 255, "dark outside the lens");
    assert!(at(0.1, 0.) > 200, "lead line");
    for hundreds in HUNDREDS {
        let r = hundreds as f32;
        assert!(at(0.01, holdover(r * 100.)) > 200, "holdover {r}");
        assert!(at(stadia_x(r), STADIA_BASE) > 200, "stadia base {r}");
        assert!(
            at(stadia_x(r), STADIA_BASE - stadia(r * 100.)) > 200,
            "stadia step {r}"
        );
    }
}

/// Holding the mark for a range on a target there puts the rocket on it.
#[test]
fn the_holdover_marks_hit_at_their_ranges() {
    for hundreds in HUNDREDS {
        let range = hundreds as f32 * 100.;
        let up = (holdover(range) * 2. * half_view()).atan();
        let mut round = Launch {
            eye: Vec3::ZERO,
            dir: Quat::from_rotation_x(up) * Vec3::NEG_Z,
        }
        .rocket();
        let mut from = Vec3::ZERO;
        while -round.pos.z < range {
            from = round.step(Vec3::ZERO, net::DT);
        }
        let t = (range + from.z) / (from.z - round.pos.z);
        let miss = from.y + (round.pos.y - from.y) * t;
        assert!(miss.abs() < 0.35, "{miss} m at {range} m");
    }
}

#[test]
fn the_status_line_explains_duds_and_held_reloads() {
    let map = Range::layout();
    let mut p = rocketeer();
    p.pitch = -1.2;
    assert_eq!(status(&p, &map, Vec3::X).unwrap(), "DUD  < 17 m");
    p.rocket_reload = rocket::RELOAD_SECONDS - 0.48;
    assert_eq!(status(&p, &map, Vec3::X).unwrap(), "1/3  UNLATCHING  50%");
    p.sprinting = true;
    assert_eq!(
        status(&p, &map, Vec3::X).unwrap(),
        "STOP SPRINTING TO RELOAD"
    );
    p.rocket_reload = 0.;
    assert_eq!(status(&p, &map, Vec3::X).unwrap(), "STOP SPRINTING TO FIRE");
    (p.sprinting, p.lean) = (false, -0.42);
    assert_eq!(status(&p, &map, Vec3::X).unwrap(), "STOP PEEKING TO FIRE");
    p = rocketeer();
    p.slot = WeaponSlot::Rifle;
    assert_eq!(status(&p, &map, Vec3::X), None);
    assert_eq!(wind_line(&p, Vec3::X * 4.), "WIND 4 m/s >");
    p.yaw = std::f32::consts::PI;
    assert_eq!(wind_line(&p, Vec3::X * 4.), "< WIND 4 m/s");
}

#[test]
fn an_offline_round_flies_strikes_and_leaves_the_tube_empty() {
    let mut map = Range::layout();
    let mut p = rocketeer();
    p.yaw = 0.25;
    p.pitch = -0.02;
    let mut c = Controls::default();
    fire_offline(&mut c, &mut p, &mut map);
    assert_eq!((c.rounds.len(), p.rocket_loaded), (1, false));
    let mut blasts = vec![];
    for _ in 0..200 {
        blasts.extend(offline(&mut c, &mut p, &mut map, Vec3::ZERO));
    }
    assert!(c.rounds.is_empty());
    assert_eq!(blasts.len(), 1);
    assert!(blasts[0].distance(p.eye()) > rocket::ARM_DISTANCE);
    assert_eq!(c.rocket_cues.len(), 2, "one launch and one impact");
}

#[test]
fn the_model_meets_the_latch_the_hands_and_the_eye() {
    let doc = gltf::Gltf::open("assets/kit/rocket-launcher.glb").unwrap();
    let bytes = doc.blob.as_deref().unwrap();
    let scenes: Vec<_> = doc.scenes().collect();
    let points = |index: usize| -> Vec<Vec3> {
        scenes[index]
            .nodes()
            .flat_map(|node| node.mesh().unwrap().primitives().collect::<Vec<_>>())
            .flat_map(|part| {
                part.reader(|_| Some(bytes))
                    .read_positions()
                    .unwrap()
                    .map(Vec3::from)
                    .collect::<Vec<_>>()
            })
            .collect()
    };
    let (tube, round, flight) = (
        points(TUBE_SCENE),
        points(ROUND_SCENE),
        points(ROCKET_SCENE),
    );
    let ends = |points: &[Vec3]| {
        points
            .iter()
            .fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(p.z), b.max(p.z)))
    };
    let along = |p: &Vec3| p.xy().length() < 0.06;
    let barrel: Vec<_> = tube.iter().copied().filter(along).collect();
    assert!((ends(&barrel).1 - LATCH).abs() < 0.01);
    assert!((ends(&round).0 - LATCH).abs() < 0.01);
    assert!((ends(&round).1 - rocket::VENTURI).abs() < 0.1);
    assert!(ends(&flight).0 < -0.3);
    // A grip in each hand, and the eyecup round the sight line.
    for grip in [GRIP, FORE] {
        assert!(tube.iter().filter(|p| p.distance(grip) < 0.03).count() > 50);
    }
    assert!(tube.iter().filter(|p| p.distance(EYEPIECE) < 0.022).count() > 50);
    for scene in &scenes {
        for part in scene
            .nodes()
            .flat_map(|n| n.mesh().unwrap().primitives().collect::<Vec<_>>())
        {
            assert!(part.get(&gltf::Semantic::Normals).is_some());
            let textured = part.material().normal_texture().is_some();
            assert_eq!(textured, part.get(&gltf::Semantic::Tangents).is_some());
        }
    }
}

#[test]
fn a_near_warhead_shakes_the_view_and_a_far_one_does_not() {
    let turn = |distance| shaken(jolt(distance), 0.026).angle_between(Quat::IDENTITY);
    assert!(turn(15.) > 0.008 && turn(15.) < 0.06, "{}", turn(15.));
    assert!(turn(15.) > turn(40.));
    assert_eq!(jolt(90.), 0.);
}

#[test]
fn skinned_reload_stays_in_reach_and_below_the_joint_speed_limit() {
    use crate::skeleton::*;
    use kit::contact::{Grip, solve_live};
    for fps in [30., 60.] {
        let mut previous: Option<[Transform; BONES.len()]> = None;
        let (mut peak, mut name, mut when) = (0f32, "", 0.);
        let mut deviation = 0f32;
        let mut gone = 0;
        let mut visible = true;
        for tick in 0..=(rocket::RELOAD_SECONDS * fps) as usize {
            let t = tick as f32 / fps;
            // The 30 Hz take requests reload at frame 36. Count the
            // actual 64 Hz steps before rounding to wire fiftieths.
            let elapsed = if fps == 30. {
                let sim_tick = |i: usize| (i as f32 / fps / net::DT).round();
                let steps = sim_tick(tick + 36) - sim_tick(35) - 1.;
                (steps * net::DT * 50.).round() / 50.
            } else {
                t
            };
            let left = (rocket::RELOAD_SECONDS - elapsed).max(0.);
            let aim = (1. - (t - 4. / 30.).max(0.) * 2.8).max(0.);
            let mut f =
                injury::Figure::with_aim(&injury::Rig::new(1.75, 0., 0.), 0., Vec3::ZERO, 0., aim);
            hold(
                &mut f,
                Carry {
                    left,
                    loaded: false,
                },
            );
            kit::collapse::tests::check_action(&f);
            let mut d = f.drivers();
            d.rifle = None;
            // The hidden rifle magazine must have no influence even
            // when the returning palm passes through its contact zone.
            d.fingers[0] = [(tick % 2) as f32; 5];
            let b = solve_live(&mut d, Some((Grip::Launcher(left), aim)));
            for (i, (elbow, wrist_idx)) in [(LOWERARM01_L, WRIST_L), (LOWERARM01_R, WRIST_R)]
                .into_iter()
                .enumerate()
            {
                let side = [-1., 1.][i];
                let w = b[wrist_idx];
                assert!(w.translation.distance(wrist(side, d.held[i], d.hands[i])) < 0.001);
                let fore = (w.translation - b[elbow].translation).normalize();
                let thumb = w.rotation * kit::wrist_thumb(i);
                deviation = deviation.max(fore.dot(thumb).asin().abs().to_degrees());
            }
            let case = exchange(left).1;
            gone += usize::from(visible && case.is_none());
            visible = case.is_some();
            if let Some(case) = case
                && (1.36..3.3).contains(&t)
            {
                let centre =
                    worn_pose(left).transform_point(case.translation + Vec3::Z * (LATCH + 0.12));
                assert!((0.05..0.06).contains(&f.hands[0].distance(centre)));
            }
            if let Some(prev) = previous {
                for (j, bone) in BONES.iter().enumerate() {
                    let relative = |v: &[Transform]| {
                        bone.parent
                            .map_or(Quat::IDENTITY, |p| v[p].rotation.inverse())
                            * v[j].rotation
                    };
                    let rate = prev[j]
                        .rotation
                        .angle_between(b[j].rotation)
                        .max(relative(&prev).angle_between(relative(&b)))
                        .to_degrees()
                        * fps;
                    if rate > peak {
                        (peak, name, when) = (rate, bone.name, t);
                    }
                }
            }
            previous = Some(b);
        }
        println!(
            "Launcher peak {peak:.1} deg/s on {name} at {when:.3} s, wrist deviation {deviation:.2} deg"
        );
        assert_eq!(gone, 1);
        assert_eq!(worn_pose(0.), worn_pose(rocket::RELOAD_SECONDS));
        assert!(peak < 400. && deviation < 25.);
    }
}

#[test]
fn the_launcher_clears_the_helmet_chest_and_support_sleeve_during_both_turns() {
    use avian3d::parry::{
        math::Pose, query::details::closest_points_segment_segment_with_locations, shape::Segment,
    };
    for step in 0..=400 {
        let left = step as f32 * 0.01;
        if off_grip(left) == 1. {
            continue;
        }
        let tube = worn_pose(left);
        for aim in [0., 1.] {
            let mut f =
                injury::Figure::with_aim(&injury::Rig::new(1.75, 0., 0.), 0., Vec3::ZERO, 0., aim);
            hold(
                &mut f,
                Carry {
                    left,
                    loaded: false,
                },
            );
            // The encased round extends far beyond the latch. Include
            // its 70 mm flared end, with the narrower 52 mm shell.
            for (from, to, radius) in [(-0.56, 0.64, 0.052), (0.64, 0.70, 0.070)] {
                let at = |z| f.arms.transform_point(tube.transform_point(Vec3::Z * z));
                let bore = Segment::new(at(from).into(), at(to).into());
                let clear = |a: Vec3, b: Vec3, r: f32, part| {
                    let body = Segment::new(a.into(), b.into());
                    let (u, v) = closest_points_segment_segment_with_locations(
                        &Pose::IDENTITY,
                        &bore,
                        &body,
                    );
                    let x: Vec3 = bore.point_at(&u).into();
                    let y: Vec3 = body.point_at(&v).into();
                    let gap = x.distance(y) - radius - r;
                    assert!(gap >= 0., "{part} gap {gap} at {left} s left, aim {aim}");
                };
                let head = f.head();
                clear(
                    head.transform_point(vec3(0., 0.622, -0.035)),
                    head.transform_point(vec3(0., 0.719, -0.03)),
                    0.133,
                    "helmet",
                );
                clear(
                    f.chest.transform_point(vec3(-0.066, 0.36, 0.)),
                    f.chest.transform_point(vec3(0.066, 0.36, 0.)),
                    0.138,
                    "chest",
                );
                clear(
                    f.arms.transform_point(f.shoulders[0]),
                    f.arms.transform_point(f.elbows[0]),
                    0.072,
                    "sleeve",
                );
            }
        }
    }
}
