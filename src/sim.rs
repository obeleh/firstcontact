use avian3d::prelude::Collider;
use bevy::prelude::*;

pub const BOARDS: [(f32, f32); 4] = [(0., 10.), (-3., 25.), (5., 50.), (-6., 100.)];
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
            vec3(0., 5., -108.),
            vec3(46., 10., 1.),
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
    pub fn shoot(&self, eye: Vec3, rot: Quat) -> Shot {
        let forward = rot * Vec3::NEG_Z;
        let aim = self
            .ray(eye, forward, 250.)
            .map_or(eye + forward * 250., |h| h.point);
        let offset = rot * vec3(0., -0.16, -0.65);
        let muzzle = eye + offset;
        let obstruction = self.ray(eye, offset.normalize(), offset.length());
        // Zero at eight metres so distant scenery behind a near miss cannot
        // change where the round crosses the edge of a calibration board.
        let zero = eye + forward * eye.distance(aim).min(8.);
        let delta = zero - muzzle;
        let hit = obstruction
            .or_else(|| self.ray(muzzle, delta.normalize_or_zero(), delta.length() + 0.002))
            .or_else(|| self.ray(zero, forward, 250.));
        Shot {
            eye,
            aim,
            muzzle: obstruction.map_or(muzzle, |h| h.point),
            hit,
        }
    }
}
#[derive(Clone, Copy)]
pub struct Shot {
    pub eye: Vec3,
    pub aim: Vec3,
    pub muzzle: Vec3,
    pub hit: Option<Hit>,
}
#[derive(Resource)]
pub struct Player {
    pub feet: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub crouch: bool,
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
            crouch: false,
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
        self.feet + Vec3::Y * if self.crouch { 1.05 } else { 1.55 }
    }
    pub fn rot(&self) -> Quat {
        Quat::from_rotation_y(self.yaw) * Quat::from_rotation_x(self.pitch + self.recoil)
    }
    pub fn walk(&mut self, map: &Range, movement: Vec2, duck: bool, dt: f32) {
        let before = self.feet;
        let blocked = |p: Vec3, height: f32| {
            map.0.iter().any(|s| {
                let local = s.pose.rotation.inverse() * (p - s.pose.translation);
                let half = s.size * 0.5;
                if s.name == "bank" {
                    // Walk up the incline but block entry through its raised sides.
                    return local.x.abs() < half.x
                        && local.z.abs() < half.z
                        && local.y + 0.08 < half.y;
                }
                local.x.abs() < half.x + 0.27
                    && local.z.abs() < half.z + 0.27
                    && local.y + height > -half.y
                    && local.y + 0.08 < half.y
            })
        };
        self.crouch = duck || blocked(self.feet, 1.75);
        let delta = Quat::from_rotation_y(self.yaw)
            * movement.normalize_or_zero().extend(0.).xzy()
            * dt
            * if self.crouch { 1.7 } else { 3.8 };
        for step in [Vec3::X * delta.x, Vec3::Z * delta.z] {
            let next = self.feet + step;
            if !blocked(next, if self.crouch { 1.2 } else { 1.75 })
                && next.x.abs() < 22.
                && (-107.0..12.).contains(&next.z)
            {
                self.feet = next;
            }
        }
        self.velocity -= 9.81 * dt;
        let ground = map
            .ray(self.feet + Vec3::Y * 0.1, Vec3::NEG_Y, 10.)
            .map_or(0., |h| h.point.y);
        self.feet.y += self.velocity * dt;
        if self.feet.y <= ground {
            self.feet.y = ground;
            self.velocity = 0.;
        }
        self.steps += (self.feet - before).xz().length();
    }
    pub fn tick(&mut self, map: &Range, fire: bool, reload: bool, dt: f32) -> Option<Shot> {
        self.recoil = (self.recoil - dt * 0.12).max(0.);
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
        let shot = map.shoot(self.eye(), self.rot());
        self.last = Some(shot);
        self.flash = 0.07;
        if !self.calibration {
            self.recoil += 0.025;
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
                    let h = map.shoot(eye, rot).hit.unwrap();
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
    fn muzzle_and_cover() {
        let map = Range::layout();
        let s = map.shoot(vec3(8., 1.55, -3.), Quat::IDENTITY);
        assert!(s.aim.z < -5.);
        assert_eq!(s.hit.unwrap().name, "wall");
        let s = map.shoot(vec3(8., 1.55, -3.7), Quat::IDENTITY);
        assert_eq!(s.hit.unwrap().name, "wall");
        assert!(s.muzzle.z >= -3.851);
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
            assert_eq!(map.shoot(eye, rot).hit.unwrap().name, "board");
        }
    }
    #[test]
    fn movement() {
        let map = Range::layout();
        let mut p = Player::default();
        for _ in 0..64 {
            p.walk(&map, Vec2::NEG_Y, false, 1. / 64.);
        }
        assert!((p.feet.z + 3.8).abs() < 0.001);
        p.feet = vec3(8., 0., 0.);
        for _ in 0..128 {
            p.walk(&map, Vec2::NEG_Y, false, 1. / 64.);
        }
        assert!(p.feet.z > -3.6);
        p.feet = vec3(15., 0., -15.);
        p.walk(&map, Vec2::ZERO, false, 1. / 64.);
        assert!(p.crouch);
    }
}
