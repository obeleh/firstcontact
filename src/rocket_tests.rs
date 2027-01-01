use super::*;
use crate::sim::DT;

fn rocketeer() -> Player {
    let mut p = Player {
        feet: vec3(0., 0., 5.),
        ..default()
    };
    p.select_kit(UnitRole::Grenadier, RifleVariant::Carbine)
        .unwrap();
    p
}
fn shouldered() -> Player {
    let mut p = rocketeer();
    assert!(p.switch_weapon(WeaponSlot::Rocket));
    p.equip = 0.;
    p
}
/// Flies a level launch along -Z to `distance` and returns where it crosses.
fn cross(wind: Vec3, distance: f32) -> Vec3 {
    let mut rocket = Rocket::new(Vec3::ZERO, Vec3::NEG_Z * MUZZLE_SPEED);
    loop {
        let from = rocket.step(wind, DT);
        if -rocket.pos.z >= distance {
            let t = (distance + from.z) / (from.z - rocket.pos.z);
            return from.lerp(rocket.pos, t);
        }
    }
}

#[test]
fn the_grenadier_picks_a_rocket_kit_or_the_40mm_never_both() {
    let p = rocketeer();
    assert_eq!(
        (p.role, p.rifle),
        (UnitRole::Grenadier, RifleVariant::Carbine)
    );
    assert_eq!((p.rocket_loaded, p.rockets, p.grenades), (true, 2, 0));
    assert!(p.carries(WeaponSlot::Rocket) && !p.carries(WeaponSlot::Launcher));
    let mut p = p;
    p.select_kit(UnitRole::Grenadier, RifleVariant::Service)
        .unwrap();
    assert_eq!((p.rocket_loaded, p.rockets, p.grenades), (false, 0, 4));
    assert!(!p.carries(WeaponSlot::Rocket) && p.carries(WeaponSlot::Launcher));
    for role in UnitRole::ALL {
        for &rifle in role.rifles() {
            p.select_kit(role, rifle).unwrap();
            assert_eq!(p.carries(WeaponSlot::Rocket), carried_by(role, rifle));
        }
    }
}

#[test]
fn the_flight_drops_and_drifts_instead_of_running_straight() {
    let still = cross(Vec3::ZERO, 250.);
    assert!(still.x.abs() < 1e-4);
    assert!((-9. ..-6.).contains(&still.y), "{still}");
    assert!((drop_at(250.) + still.y).abs() < 1e-3);
    let blown = cross(Vec3::X * 10., 250.);
    assert!((1. ..2.5).contains(&blown.x), "{blown}");
    let far = cross(Vec3::X * 10., 400.);
    assert!(far.x > 2. * blown.x, "drift builds with distance: {far}");
    assert!((cross(Vec3::NEG_X * 10., 250.).x + blown.x).abs() < 1e-3);
    // A tail wind carries it on, so it drops less.
    assert!(cross(Vec3::NEG_Z * 10., 250.).y > still.y);
}

/// It is a dumb rocket: nothing steers it. In still air it never leaves the
/// vertical plane it was fired in and turns no faster than gravity turns it.
#[test]
fn the_rocket_is_unguided() {
    let mut rocket = Launch {
        eye: vec3(0., 1.5, 0.),
        dir: Vec3::NEG_Z,
    }
    .rocket();
    for _ in 0..64 {
        let before = rocket.vel;
        rocket.step(Vec3::ZERO, DT);
        assert_eq!(rocket.vel.x, 0., "no sideways force exists");
        let turn = before.angle_between(rocket.vel);
        assert!(turn <= 9.81 * DT / before.length() + 1e-3, "{turn}");
    }
}

#[test]
fn the_warhead_arms_between_fifteen_and_twenty_metres() {
    assert!((15. ..=20.).contains(&ARM_DISTANCE));
    let mut rocket = Rocket::new(Vec3::ZERO, Vec3::NEG_Z * MUZZLE_SPEED);
    while rocket.flown < ARM_DISTANCE + 4. {
        let from = rocket.step(Vec3::ZERO, DT);
        for t in [0.1, 0.5, 0.9] {
            let at = from.lerp(rocket.pos, t);
            let flown = at.length();
            if (flown - ARM_DISTANCE).abs() > 0.05 {
                assert_eq!(rocket.armed_at(at), flown > ARM_DISTANCE, "{flown}");
            }
        }
    }
}

#[test]
fn the_backblast_kills_behind_and_spares_the_front_and_sides() {
    let map = Range::layout();
    let eye = vec3(0., 1.55, 5.);
    let hit = |feet: Vec3| backblast(&map, eye, Vec3::NEG_Z, feet, 1.75);
    assert_eq!(hit(vec3(0., 0., 8.)), 100, "3 m behind");
    assert_eq!(hit(vec3(0., 0., 3.)), 0, "in front");
    assert_eq!(hit(vec3(3., 0., 5.5)), 0, "beside");
    let hurt = hit(vec3(0., 0., 14.));
    assert!((1..100).contains(&hurt), "hurt further back: {hurt}");
    assert_eq!(hit(vec3(0., 0., 5. + VENTURI + BACKBLAST_REACH + 0.5)), 0);
    assert_eq!(hit(eye.with_y(0.)), 0, "the shooter is ahead of it");
}

#[test]
fn a_wall_stops_backblast_and_fragments() {
    let mut map = Range::layout();
    let (eye, feet) = (vec3(0., 1.55, 5.), vec3(0., 0., 8.));
    let burst = vec3(0., 0.3, 5.);
    assert!(backblast(&map, eye, Vec3::NEG_Z, feet, 1.75) > 0);
    assert!(fragments(&map, burst, feet, 1.75) > 0);
    let size = vec3(8., 5., 0.3);
    map.block("wall", vec3(0., 2.5, 6.8), size, 0);
    assert_eq!(backblast(&map, eye, Vec3::NEG_Z, feet, 1.75), 0);
    assert_eq!(fragments(&map, burst, feet, 1.75), 0);
    assert_eq!(blast(&map, burst, feet, 1.75), 0);
}

#[test]
fn fragments_reach_past_the_blast_and_thin_out() {
    let map = Range::layout();
    let burst = vec3(0., 0.3, 0.);
    let mean = |r: f32| {
        let n = 40;
        (0..n)
            .map(|i| {
                let feet = burst.with_y(0.) + Quat::from_rotation_y(i as f32 * 0.03) * Vec3::Z * r;
                f32::from(fragments(&map, burst, feet, 1.75))
            })
            .sum::<f32>()
            / n as f32
    };
    let (near, middle, far) = (mean(3.), mean(8.), mean(13.));
    assert!(
        near > middle && middle > far && far > 0.,
        "{near} {middle} {far}"
    );
    assert_eq!(blast(&map, burst, vec3(0., 0., BLAST_RADIUS + 1.), 1.75), 0);
    assert!(blast(&map, burst, vec3(0., 0., BLAST_RADIUS - 1.), 1.75) > 0);
    assert_eq!(mean(FRAGMENT_RADIUS + 1.), 0.);
}

#[test]
fn stages_run_in_order_and_fill_the_reload() {
    assert_eq!(Stage::at(RELOAD_SECONDS).0, Stage::Unlatch);
    assert_eq!(Stage::at(RELOAD_SECONDS - 1.3).0, Stage::Load);
    assert_eq!(Stage::at(0.5).0, Stage::Lock);
    let mut seen = vec![];
    let mut left = RELOAD_SECONDS;
    while left > 0. {
        let (stage, _) = Stage::at(left);
        if seen.last() != Some(&stage) {
            seen.push(stage);
        }
        left -= DT;
    }
    assert_eq!(seen, Stage::ALL);
}

#[test]
fn launcher_handling_and_reload() {
    let map = Range::layout();
    two_spares_reload_while_still_and_then_the_launcher_is_empty(&map);
    a_reload_carries_on_at_a_walk_and_waits_out_a_sprint(&map);
    the_launcher_is_slow_to_raise_carry_and_aim(&map);
    a_sprint_cannot_launch_and_a_walk_can(&map);
    a_peek_cannot_launch_until_the_soldier_is_upright_again(&map);
}

fn two_spares_reload_while_still_and_then_the_launcher_is_empty(map: &Range) {
    let mut p = shouldered();
    for left in [2, 1, 0] {
        assert!(p.fire_rocket().is_some());
        assert!(p.fire_rocket().is_none(), "one round a tube");
        assert_eq!(p.rockets, left);
        if left == 0 {
            break;
        }
        let mut ticks = 0;
        p.tick(map, false, true, DT);
        while !p.rocket_loaded {
            p.tick(map, false, false, DT);
            assert!(p.rocket_loaded || p.fire_rocket().is_none());
            ticks += 1;
            assert!(ticks < 1000);
        }
        let took = ticks as f32 * DT;
        assert!((took - RELOAD_SECONDS).abs() < 0.1, "{took}");
    }
    assert_eq!(p.slot, WeaponSlot::Rifle, "nothing left to hold");
    assert!(!p.carries(WeaponSlot::Rocket));
}

fn a_reload_carries_on_at_a_walk_and_waits_out_a_sprint(map: &Range) {
    let mut p = shouldered();
    p.rocket_loaded = false;
    p.tick(map, false, true, DT);
    // Halfway through seating the new round.
    while Stage::at(p.rocket_reload) < (Stage::Load, 0.5) {
        p.tick(map, false, false, DT);
    }
    let left = p.rocket_reload;
    let ahead = vec2(0., -1.);
    p.walk(map, ahead, false, DT);
    p.tick(map, false, false, DT);
    assert!(p.rocket_reload < left, "a walk carries on");
    p.jog = true;
    p.walk(map, ahead, false, DT);
    p.tick(map, false, false, DT);
    assert!(p.rocket_reload > left, "the stage starts over");
    assert_eq!(Stage::at(p.rocket_reload), (Stage::Load, 0.));
    let held = p.rocket_reload;
    for _ in 0..64 {
        p.tick(map, false, false, DT);
    }
    assert_eq!(p.rocket_reload, held, "and waits");
    p.jog = false;
    p.walk(map, ahead, false, DT);
    p.tick(map, false, false, DT);
    assert!(p.rocket_reload < held, "and goes on at a walk");
    // Putting the launcher away abandons the change of round.
    p.switch_weapon(WeaponSlot::Rifle);
    p.tick(map, false, false, DT);
    assert_eq!((p.rocket_reload, p.rockets), (0., 2));
}

fn the_launcher_is_slow_to_raise_carry_and_aim(map: &Range) {
    let mut p = rocketeer();
    assert!(p.switch_weapon(WeaponSlot::Rocket));
    assert_eq!(p.equip, RAISE_SECONDS);
    assert!(p.fire_rocket().is_none(), "not up yet");
    p.switch_weapon(WeaponSlot::Rifle);
    assert_eq!(p.equip, STOW_SECONDS);
    const { assert!(STOW_SECONDS > EQUIP_SECONDS && RAISE_SECONDS > STOW_SECONDS) };

    let pace = |slot| {
        let mut p = rocketeer();
        p.slot = slot;
        p.jog = true;
        for _ in 0..64 {
            p.walk(map, vec2(0., -1.), false, DT);
        }
        p.speed.xz().length()
    };
    let (light, heavy) = (pace(WeaponSlot::Rifle), pace(WeaponSlot::Rocket));
    assert!((heavy / light - PACE).abs() < 0.02, "{heavy} of {light}");
}

fn a_sprint_cannot_launch_and_a_walk_can(map: &Range) {
    let ahead = vec2(0., -1.);
    let mut p = shouldered();
    p.jog = true;
    p.walk(map, ahead, false, DT);
    assert!(p.sprinting && p.fire_rocket().is_none());
    assert!(p.rocket_loaded, "the round is kept");
    // The key without a forward step is no sprint.
    p.walk(map, vec2(1., 0.), false, DT);
    assert!(!p.sprinting);
    p.jog = false;
    p.walk(map, ahead, false, DT);
    assert!(p.fire_rocket().is_some());
}

fn a_peek_cannot_launch_until_the_soldier_is_upright_again(map: &Range) {
    for side in [-1, 1] {
        let mut p = shouldered();
        let lean = |p: &mut Player, side| (0..64).for_each(|_| p.peek(map, side, DT));
        lean(&mut p, side);
        assert!(p.peeking() && p.fire_rocket().is_none(), "side {side}");
        assert!(p.rocket_loaded, "the round is kept");
        lean(&mut p, 0);
        assert!(p.fire_rocket().is_some(), "side {side}");
    }
}

#[test]
fn a_launch_from_the_hip_strays_and_an_aimed_one_does_not() {
    let stray = |ads: f32| {
        (0..200)
            .map(|i| {
                let mut p = shouldered();
                (p.ads, p.sway_time) = (ads, i as f32 * 0.37);
                // Before the recoil lifts the view.
                let sights = p.rot() * Vec3::NEG_Z;
                p.fire_rocket().unwrap().dir.angle_between(sights)
            })
            .fold(0., f32::max)
    };
    let (hip, aimed) = (stray(0.), stray(1.));
    assert!((0.055..HIP_CONE + 0.001).contains(&hip), "{hip}");
    assert!(aimed < 0.002, "{aimed}");
}
