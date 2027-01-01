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
    let c = Collapse::new(Some(Region::Head), speed, 0.).from_live(&mut motion);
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
