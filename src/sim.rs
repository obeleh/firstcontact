use avian3d::prelude::Collider;
use bevy::prelude::*;

pub const MUZZLE: Vec3 = Vec3::new(0., -0.075, -0.78);
pub const BOARDS: [(f32, f32); 4] = [(0., 10.), (-3., 25.), (5., 50.), (-7.5, 100.)];
pub struct Solid {
    pub name: &'static str,
    pub pose: Transform,
    pub size: Vec3,
    pub color: u32,
    pub collider: Collider,
}
#[derive(Resource, Default)]
pub struct Range(pub Vec<Solid>);
#[derive(Clone, Copy, Debug)]
pub struct Hit {
    pub name: &'static str,
    pub point: Vec3,
    pub normal: Vec3,
}
impl Range {
    pub fn block(&mut self, name: &'static str, p: Vec3, size: Vec3, color: u32) {
        self.0.push(Solid {
            name,
            pose: Transform::from_translation(p),
            size,
            color,
            collider: Collider::cuboid(size.x, size.y, size.z),
        });
    }
    pub fn layout() -> Self {
        let mut map = Self::default();
        map.block(
            "ground",
            vec3(0., -0.5, -50.),
            vec3(160., 1., 170.),
            0x74734b,
        );
        map.block(
            "backstop",
            vec3(0., 6., -108.),
            vec3(46., 12., 1.),
            0x584d40,
        );
        for (x, d) in BOARDS {
            map.block(
                "board",
                vec3(x, 1.55, -d - 0.05),
                vec3(1., 1.4, 0.1),
                0xeee7d2,
            );
            map.block(
                "post",
                vec3(x, 0.425, -d - 0.05),
                vec3(0.13, 0.85, 0.1),
                0x63452f,
            );
        }
        map.block("wall", vec3(8., 0.76, -4.), vec3(4., 1.52, 0.3), 0x958c76);
        for x in [9., 13.] {
            map.block("brick", vec3(x, 1.6, -15.), vec3(2.5, 3.2, 0.5), 0x986451);
        }
        map.block("lintel", vec3(11., 2.7, -15.), vec3(1.5, 1., 0.5), 0x82786a);
        map.block(
            "crawlspace",
            vec3(15., 1.45, -15.),
            vec3(1.5, 0.2, 1.),
            0x675949,
        );
        map.block("bank", vec3(11., 0., -25.), vec3(9., 0.4, 12.), 0x666739);
        map.0.last_mut().unwrap().pose.rotate_x(0.24);
        map.block(
            "platform",
            vec3(11., 0.81, -34.),
            vec3(9., 1.62, 6.4),
            0x68643d,
        );
        map.block("board", vec3(11., 2.32, -34.), vec3(1., 1.4, 0.1), 0xeee7d2);
        map
    }
    pub fn ray(&self, origin: Vec3, dir: Vec3, limit: f32) -> Option<Hit> {
        let mut best = limit;
        let mut hit = None;
        for s in &self.0 {
            if let Some((distance, normal)) =
                s.collider
                    .cast_ray(s.pose.translation, s.pose.rotation, origin, dir, best, true)
            {
                best = distance;
                hit = Some(Hit {
                    name: s.name,
                    point: origin + dir * distance,
                    normal,
                });
            }
        }
        hit
    }
    pub fn shoot(&self, eye: Vec3, rot: Quat, offset: Vec3) -> Shot {
        let forward = rot * Vec3::NEG_Z;
        let sight = self.ray(eye, forward, 250.);
        let aim = sight.map_or(eye + forward * 250., |h| h.point);
        let barrel = rot * offset;
        let obstruction = self.ray(eye, barrel.normalize(), barrel.length());
        let muzzle = eye + barrel;
        // Keep the zero on the target plane as the reticle passes its edge.
        // Otherwise a near miss switches the zero to the distant backstop.
        let mut distance = eye.distance(aim);
        if forward.z < -0.001 && !sight.is_some_and(|h| matches!(h.name, "board" | "moving plate"))
        {
            for board in self
                .0
                .iter()
                .filter(|s| matches!(s.name, "board" | "moving plate"))
            {
                let front = board.pose.translation.z + board.size.z * 0.5;
                let t = (front - eye.z) / forward.z;
                if t > 1. && t < distance {
                    let local = (eye + forward * t - board.pose.translation).abs();
                    let margin = board.size * 0.5 + Vec3::splat(0.18);
                    if local.x < margin.x && local.y < margin.y {
                        distance = t;
                    }
                }
            }
        }
        let direction = (eye + forward * distance - muzzle).normalize_or_zero();
        // Very close sight obstructions can be behind the muzzle.
        let hit = obstruction.or_else(|| {
            if direction.dot(forward) <= 0. {
                sight
            } else {
                self.ray(muzzle, direction, 250.)
            }
        });
        Shot {
            eye,
            end: muzzle + direction * 250.,
            aim,
            muzzle: obstruction.map_or(muzzle, |h| h.point),
            hit,
        }
    }
    fn overlaps(&self, feet: Vec3, height: f32) -> bool {
        const RADIUS: f32 = 0.25;
        let body = Collider::capsule(RADIUS, height - 2. * RADIUS);
        let center = feet + Vec3::Y * height * 0.5;
        self.0.iter().any(|s| {
            let relative = s.pose.translation - center;
            let extent = Mat3::from_quat(s.pose.rotation).abs() * (s.size * 0.5);
            if relative.x.abs() > extent.x + RADIUS
                || relative.z.abs() > extent.z + RADIUS
                || relative.y.abs() > extent.y + height * 0.5
            {
                return false;
            }
            avian3d::collision::collider::contact_query::intersection_test(
                &body,
                center,
                Quat::IDENTITY,
                &s.collider,
                s.pose.translation,
                s.pose.rotation,
            )
            .unwrap_or(true)
        })
    }
}
#[derive(Clone, Copy)]
pub struct Shot {
    pub eye: Vec3,
    pub aim: Vec3,
    pub end: Vec3,
    pub muzzle: Vec3,
    pub hit: Option<Hit>,
}
#[derive(Resource)]
pub struct Player {
    pub feet: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub height: f32,
    pub prone: bool,
    pub jog: bool,
    pub speed: Vec3,
    pub ads: f32,
    pub kick: f32,
    pub velocity: f32,
    pub ammo: u8,
    pub reload: f32,
    pub recoil: f32,
    pub calibration: bool,
    pub last: Option<Shot>,
    pub steps: f32,
    pub flash: f32,
}
impl Default for Player {
    fn default() -> Self {
        Self {
            feet: Vec3::ZERO,
            yaw: 0.,
            pitch: 0.,
            height: 1.75,
            prone: false,
            jog: false,
            speed: Vec3::ZERO,
            ads: 0.,
            kick: 0.,
            velocity: 0.,
            ammo: 20,
            reload: 0.,
            recoil: 0.,
            calibration: true,
            last: None,
            steps: 0.,
            flash: 0.,
        }
    }
}
impl Player {
    pub fn eye(&self) -> Vec3 {
        self.feet + Vec3::Y * (self.height - 0.2)
    }
    pub fn rot(&self) -> Quat {
        Quat::from_rotation_y(self.yaw + self.kick)
            * Quat::from_rotation_x(self.pitch + self.recoil)
    }
    pub fn weapon_offset(&self) -> Vec3 {
        vec3(0.13, -0.085, 0.) * (1. - self.ads) + Vec3::Z * self.flash
    }
    pub fn barrel(&self) -> Vec3 {
        self.weapon_offset() + MUZZLE
    }
    pub fn walk(&mut self, map: &Range, movement: Vec2, duck: bool, dt: f32) {
        let before = self.feet;
        let desired = if self.prone {
            0.68
        } else if duck {
            1.25
        } else {
            1.75
        };
        let height = self.height + (desired - self.height).clamp(-dt * 3., dt * 3.);
        let clearance = Vec3::Y * 0.015;
        if height <= self.height || !map.overlaps(self.feet + clearance, height) {
            self.height = height;
        }
        let pace = if self.height < 1. {
            0.85
        } else if self.height < 1.6 {
            1.7
        } else if self.jog && self.ads < 0.1 {
            5.6
        } else {
            3.8
        };
        let wish =
            Quat::from_rotation_y(self.yaw) * movement.normalize_or_zero().extend(0.).xzy() * pace;
        self.speed = self.speed.move_towards(wish, dt * 24.);
        let delta = self.speed * dt;
        for step in [Vec3::X * delta.x, Vec3::Z * delta.z] {
            if step == Vec3::ZERO {
                continue;
            }
            let next = self.feet + step;
            if next.x.abs() >= 22. || !(-107.0..12.).contains(&next.z) {
                continue;
            }
            let floor = map.ray(next + Vec3::Y * 0.21, Vec3::NEG_Y, 0.42);
            let mut candidate = next;
            if let Some(h) = floor.filter(|h| h.normal.y > 0.75) {
                candidate.y = candidate.y.max(h.point.y);
            }
            // The leading rim of the capsule reaches a step before its centre.
            if map.overlaps(candidate + clearance, self.height) {
                let toe = next + step.normalize() * 0.25;
                if let Some(top) = map
                    .ray(toe + Vec3::Y * 0.21, Vec3::NEG_Y, 0.21)
                    .filter(|h| h.normal.y > 0.75 && h.point.y > candidate.y)
                {
                    candidate.y = top.point.y;
                }
            }
            if !map.overlaps(candidate + clearance, self.height) {
                self.feet = candidate;
            } else if step.x != 0. {
                self.speed.x = 0.;
            } else {
                self.speed.z = 0.;
            }
        }
        self.velocity -= 9.81 * dt;
        let ground = map
            .ray(self.feet + Vec3::Y * 0.1, Vec3::NEG_Y, 10.)
            .map_or(0., |h| h.point.y);
        let previous_y = self.feet.y;
        self.feet.y += self.velocity * dt;
        if self.feet.y <= ground {
            self.feet.y = ground;
            self.velocity = 0.;
        }
        if self.feet.y < previous_y && map.overlaps(self.feet + clearance, self.height) {
            self.feet.y = previous_y;
            self.velocity = 0.;
        }
        self.steps += (self.feet - before).xz().length();
    }
    pub fn tick(&mut self, map: &Range, fire: bool, reload: bool, dt: f32) -> Option<Shot> {
        self.kick *= (-12. * dt).exp();
        self.recoil *= (-13. * dt).exp();
        if self.recoil < 0.0005 {
            self.recoil = 0.;
        }
        self.flash = (self.flash - dt).max(0.);
        if reload && self.ammo < 20 && self.reload <= 0. {
            self.reload = 1.5;
        }
        if self.reload > 0. {
            self.reload -= dt;
            if self.reload <= 0. {
                self.ammo = 20;
            }
            return None;
        }
        if !fire || self.ammo == 0 {
            return None;
        }
        self.ammo -= 1;
        let shot = map.shoot(self.eye(), self.rot(), self.barrel());
        self.last = Some(shot);
        self.flash = 0.07;
        if !self.calibration {
            self.recoil = (self.recoil + 0.025).min(0.085);
            self.kick += 0.008 * (self.ammo as f32 * 2.4).sin();
        }
        Some(shot)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn calibration_and_edges() {
        let map = Range::layout();
        let eye = Player::default().eye();
        for (x, d) in BOARDS {
            for offset in [
                Vec2::ZERO,
                Vec2::X * 0.49,
                -Vec2::X * 0.49,
                Vec2::Y * 0.69,
                -Vec2::Y * 0.69,
                Vec2::X * 0.53,
                -Vec2::X * 0.53,
                Vec2::Y * 0.74,
                -Vec2::Y * 0.74,
            ] {
                let point = vec3(x + offset.x, eye.y + offset.y, -d);
                let rot = Quat::from_rotation_arc(Vec3::NEG_Z, (point - eye).normalize());
                for _ in 0..5 {
                    let h = map.shoot(eye, rot, MUZZLE).hit.unwrap();
                    if offset.x.abs() < 0.5 && offset.y.abs() < 0.7 {
                        assert_eq!(h.name, "board", "{point}");
                        assert!(point.distance(h.point) < 0.002);
                    } else {
                        assert_ne!(h.name, "board", "{point}");
                    }
                }
            }
        }
    }
    #[test]
    fn moving_plate_and_hip_fire() {
        let mut map = Range::layout();
        map.block("moving plate", vec3(4., 1.45, -18.), vec3(0.7, 0.9, 0.1), 0);
        let player = Player::default();
        for muzzle in [player.barrel(), MUZZLE] {
            for (x, d) in BOARDS {
                let target = vec3(x, 1.55, -d);
                let rot = Quat::from_rotation_arc(Vec3::NEG_Z, (target - player.eye()).normalize());
                let hit = map.shoot(player.eye(), rot, muzzle).hit.unwrap();
                assert!(hit.point.distance(target) < 0.002, "{target} vs {hit:?}");
            }
            for dx in [-0.38, 0., 0.38] {
                let target = vec3(4. + dx, 1.45, -17.95);
                let rot = Quat::from_rotation_arc(Vec3::NEG_Z, (target - player.eye()).normalize());
                let hit = map.shoot(player.eye(), rot, muzzle).hit.unwrap();
                assert_eq!(hit.name == "moving plate", dx == 0.);
            }
        }
    }
    #[test]
    fn muzzle_and_cover() {
        let map = Range::layout();
        let s = map.shoot(vec3(8., 1.55, -3.), Quat::IDENTITY, MUZZLE);
        assert!(s.aim.z < -5.);
        assert_eq!(s.hit.unwrap().name, "wall");
        let s = map.shoot(vec3(8., 1.55, -3.7), Quat::IDENTITY, MUZZLE);
        assert_eq!(s.hit.unwrap().name, "wall");
        assert!(s.muzzle.distance(s.hit.unwrap().point) < 0.001);
        assert!((s.muzzle.y - 1.52).abs() < 0.001);
    }
    #[test]
    fn magazine_reload_recovery() {
        let map = Range::layout();
        let mut p = Player {
            calibration: false,
            ..default()
        };
        let dt = 1. / 64.;
        for _ in 0..20 {
            assert!(p.tick(&map, true, false, dt).is_some());
            for _ in 0..20 {
                p.tick(&map, false, false, dt);
            }
        }
        assert_eq!(p.recoil, 0.);
        assert!(p.tick(&map, true, false, dt).is_none());
        for i in 0..96 {
            assert!(p.tick(&map, true, i == 0, dt).is_none());
        }
        assert_eq!(p.ammo, 20);
    }
    #[test]
    fn bank_and_doorway() {
        let map = Range::layout();
        let mut p = Player {
            feet: vec3(11., 0., -13.),
            ..default()
        };
        for _ in 0..330 {
            p.walk(&map, Vec2::NEG_Y, false, 1. / 64.);
        }
        assert!(
            p.feet.z < -32. && (p.feet.y - 1.62).abs() < 0.01,
            "{}",
            p.feet
        );
        for height in [1.05, 1.55] {
            let eye = vec3(11., height, -12.);
            let aim = vec3(11., 2.32, -34.);
            let rot = Quat::from_rotation_arc(Vec3::NEG_Z, (aim - eye).normalize());
            assert_eq!(map.shoot(eye, rot, MUZZLE).hit.unwrap().name, "board");
        }
    }
    #[test]
    fn low_step_and_prone_clearance() {
        let mut map = Range::layout();
        map.block("threshold", vec3(0., 0.065, -1.5), vec3(2., 0.13, 0.54), 0);
        map.block("ceiling", vec3(0., 1., -4.), vec3(2., 0.2, 2.), 0);
        let mut p = Player::default();
        for _ in 0..45 {
            p.walk(&map, Vec2::NEG_Y, false, 1. / 64.);
        }
        assert!(p.feet.z < -2., "{:?}", p.feet);
        p.prone = true;
        for _ in 0..110 {
            p.walk(&map, Vec2::NEG_Y, false, 1. / 64.);
        }
        assert!(p.feet.z < -3.);
        p.prone = false;
        for _ in 0..40 {
            p.walk(&map, Vec2::ZERO, false, 1. / 64.);
        }
        assert!(p.height < 0.9);
    }
    #[test]
    fn movement() {
        let map = Range::layout();
        let mut p = Player::default();
        for _ in 0..64 {
            p.walk(&map, Vec2::NEG_Y, false, 1. / 64.);
        }
        assert!((-3.8..-3.4).contains(&p.feet.z));
        p.feet = vec3(8., 0., 0.);
        for _ in 0..128 {
            p.walk(&map, Vec2::NEG_Y, false, 1. / 64.);
        }
        assert!(p.feet.z > -3.6);
        p.height = 1.25;
        p.feet = vec3(15., 0., -15.);
        p.walk(&map, Vec2::ZERO, false, 1. / 64.);
        assert!(p.height < 1.35);
    }
}
