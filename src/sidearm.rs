//! The M18 pistol every soldier carries beside their rifle, and which
//! weapon the trigger works.
use super::{Player, RifleVariant, Vec3, WeaponSlot, vec3};

/// The pistol's muzzle from the eye with the sights up. Shorter than a
/// rifle's, so it clears corners a barrel would catch on.
pub const MUZZLE: Vec3 = vec3(0., -0.0205, -0.577);
/// Raises the pistol's bore less than a rifle's: its slide sits higher.
pub const SHOT_LIFT: f32 = 0.0;

impl Player {
    /// The firearm whose trigger, magazine and sights are in use: the pistol
    /// while it is in hand, the rifle otherwise.
    pub fn arm(&self) -> RifleVariant {
        if self.slot == WeaponSlot::Pistol {
            RifleVariant::Pistol
        } else {
            self.rifle
        }
    }

    /// A firearm is in hand rather than a launcher, grenade or tool.
    pub fn holds_firearm(&self) -> bool {
        matches!(self.slot, WeaponSlot::Rifle | WeaponSlot::Pistol)
    }

    /// Trades the magazine in use for the holstered weapon's as `next` comes
    /// up. `ammo` and `cooldown` always belong to [`Self::arm`], so an
    /// unfinished bolt stroke waits for its rifle.
    pub(super) fn swap_magazine(&mut self, next: WeaponSlot) {
        if (self.slot == WeaponSlot::Pistol) != (next == WeaponSlot::Pistol) {
            std::mem::swap(&mut self.ammo, &mut self.holstered);
            std::mem::swap(&mut self.cooldown, &mut self.holstered_cooldown);
            self.rechamber = false;
        }
    }

    /// A full pistol in the holster and the rifle in hand.
    pub(super) fn issue_pistol(&mut self) {
        self.holstered = RifleVariant::Pistol.specs().capacity;
        self.holstered_cooldown = 0.;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::{DT, Range, UnitRole};

    fn armed(rifle: RifleVariant) -> Player {
        let mut p = Player::default();
        p.select_rifle(rifle);
        p
    }

    fn wait(p: &mut Player, map: &Range, seconds: f32) {
        for _ in 0..(seconds / DT).ceil() as u32 {
            p.tick(map, false, false, DT);
        }
    }

    #[test]
    fn everyone_draws_a_full_pistol_and_each_weapon_keeps_its_rounds() {
        let map = Range::default();
        for role in UnitRole::ALL {
            for &rifle in role.rifles() {
                let mut p = Player::default();
                p.select_kit(role, rifle).unwrap();
                let rounds = p.ammo;
                assert!(p.carries(WeaponSlot::Pistol));
                assert!(p.switch_weapon(WeaponSlot::Pistol));
                assert_eq!((p.arm(), p.ammo), (RifleVariant::Pistol, 17));
                wait(&mut p, &map, 1.);
                assert!(p.tick(&map, true, false, DT).is_some());
                assert_eq!(p.ammo, 16);
                assert!(p.switch_weapon(WeaponSlot::Rifle));
                assert_eq!((p.arm(), p.ammo), (rifle, rounds));
                assert!(p.switch_weapon(WeaponSlot::Pistol));
                assert_eq!(p.ammo, 16, "the pistol was not topped up");
            }
        }
    }

    #[test]
    fn a_grenade_after_the_pistol_leaves_the_rifle_loaded() {
        let mut p = armed(RifleVariant::Carbine);
        p.ammo = 11;
        p.switch_weapon(WeaponSlot::Pistol);
        p.switch_weapon(WeaponSlot::Frag);
        p.switch_weapon(WeaponSlot::Rifle);
        assert_eq!((p.ammo, p.holstered), (11, 17));
    }

    #[test]
    fn drawing_the_pistol_does_not_skip_the_bolt_stroke() {
        let map = Range::default();
        let mut p = armed(RifleVariant::SniperBolt);
        assert!(p.tick(&map, true, false, DT).is_some());
        let left = p.cooldown;
        p.switch_weapon(WeaponSlot::Pistol);
        assert_eq!(p.cooldown, 0., "the pistol itself is ready");
        wait(&mut p, &map, 1.5);
        p.switch_weapon(WeaponSlot::Rifle);
        assert_eq!(p.cooldown, left);
    }

    #[test]
    fn a_new_kit_puts_the_pistol_away_full() {
        let mut p = armed(RifleVariant::Service);
        p.switch_weapon(WeaponSlot::Pistol);
        p.ammo = 2;
        p.select_kit(UnitRole::Sniper, RifleVariant::Suppressed)
            .unwrap();
        assert_eq!((p.slot, p.ammo, p.holstered), (WeaponSlot::Rifle, 30, 17));
        p.switch_weapon(WeaponSlot::Pistol);
        p.select_rifle(RifleVariant::Carbine);
        assert_eq!((p.slot, p.ammo, p.holstered), (WeaponSlot::Rifle, 30, 17));
    }

    #[test]
    fn nobody_picks_the_pistol_as_their_rifle() {
        for role in UnitRole::ALL {
            assert!(!role.rifles().contains(&RifleVariant::Pistol));
            let mut p = Player::default();
            assert!(p.select_kit(role, RifleVariant::Pistol).is_err());
        }
    }

    #[test]
    fn the_suppressed_carbine_is_as_strong_up_close_and_weaker_far_away() {
        let (quiet, loud) = (
            RifleVariant::Suppressed.specs(),
            RifleVariant::Carbine.specs(),
        );
        assert_eq!(quiet.power_at(20.), loud.power_at(20.));
        assert!(quiet.power_at(150.) < loud.power_at(150.));
        assert!(quiet.power_at(150.) > 0.8);
        let pistol = RifleVariant::Pistol.specs();
        assert!(pistol.power_at(5.) < loud.power_at(5.));
        assert!(pistol.power_at(100.) < pistol.power_at(5.));
    }
}
