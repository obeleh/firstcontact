//! Which weapons bots bring to a map, and when they draw the pistol.
use super::{Params, params_for};
use crate::sim::{Player, RifleVariant, UnitRole, WeaponSlot};

/// Mean clear metres around a soldier on a close-quarters map and below.
const CLOSE_MAP: f32 = 16.;
/// Mean clear metres on an open map and above.
const OPEN_MAP: f32 = 48.;

/// Each kit with its share of the bots on a close map and on an open one.
const MIX: [(UnitRole, RifleVariant, f32, f32); 7] = {
    use RifleVariant::*;
    use UnitRole::{Rifleman, Sniper};
    [
        (Rifleman, Carbine, 0.34, 0.08),
        (Rifleman, Suppressed, 0.28, 0.10),
        (Rifleman, Service, 0.24, 0.20),
        (Rifleman, Marksman, 0.10, 0.17),
        (Sniper, Suppressed, 0., 0.05),
        (Sniper, SniperBolt, 0.04, 0.25),
        (Sniper, SniperHeavy, 0., 0.15),
    ]
};

/// The kit for bot `index` in the life that starts at `tick`, on a map whose
/// mean sight line is `sight` metres. Neighbouring seats land far apart in
/// the mix, so even a few bots bring different weapons.
pub fn kit_for(sight: f32, index: usize, tick: u64) -> (UnitRole, RifleVariant) {
    let open = ((sight - CLOSE_MAP) / (OPEN_MAP - CLOSE_MAP)).clamp(0., 1.);
    let mut roll = (index as f64 * 0.618_034 + tick as f64 * 0.013_7).fract() as f32;
    for (role, rifle, close_share, open_share) in MIX {
        let share = close_share + (open_share - close_share) * open;
        if roll < share {
            return (role, rifle);
        }
        roll -= share;
    }
    (UnitRole::Rifleman, RifleVariant::Service)
}

/// `params_for` with the distances suited to the weapon in hand.
pub(super) fn params_with(skill: u8, arm: RifleVariant) -> Params {
    let mut params = params_for(skill);
    let (reach, stand_off) = match arm {
        RifleVariant::SniperBolt | RifleVariant::SniperHeavy => (2.4, 2.),
        RifleVariant::Marksman => (1.4, 1.25),
        RifleVariant::Pistol => (0.7, 0.7),
        _ => (1., 1.),
    };
    params.engage_range *= reach;
    params.desired_distance *= stand_off;
    params
}

/// The weapon to change to, given how far off the enemy in sight is. The
/// pistol is quicker than a fresh magazine, or than a bolt, close up.
pub(super) fn weapon_choice(me: &Player, threat: Option<f32>) -> Option<WeaponSlot> {
    if !me.ready() {
        return None;
    }
    match (me.slot, threat) {
        (WeaponSlot::Rifle, Some(distance)) => {
            let empty = me.ammo == 0 && distance < 25.;
            let clumsy = me.rifle.specs().bolt_action && distance < 9.;
            (me.holstered > 0 && (empty || clumsy)).then_some(WeaponSlot::Pistol)
        }
        (WeaponSlot::Pistol, None) => Some(WeaponSlot::Rifle),
        (WeaponSlot::Pistol, Some(distance)) => {
            (me.ammo == 0 || distance > 35.).then_some(WeaponSlot::Rifle)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::Level;

    fn snipers(sight: f32) -> usize {
        (0..200)
            .filter(|&i| kit_for(sight, i, 0).0 == UnitRole::Sniper)
            .count()
    }

    #[test]
    fn bots_mix_their_weapons_and_open_maps_bring_snipers() {
        for (_, _, close, open) in MIX {
            assert!(close >= 0. && open >= 0.);
        }
        assert!((MIX.iter().map(|m| m.2).sum::<f32>() - 1.).abs() < 1e-5);
        assert!((MIX.iter().map(|m| m.3).sum::<f32>() - 1.).abs() < 1e-5);
        for sight in [5., 30., 100.] {
            let few: std::collections::BTreeSet<_> = (0..6)
                .map(|i| kit_for(sight, i, 0).1.specs().label)
                .collect();
            assert!(few.len() >= 3, "{sight} m: {few:?}");
            for i in 0..40 {
                let (role, rifle) = kit_for(sight, i, 977);
                assert!(role.rifles().contains(&rifle));
            }
        }
        assert!(snipers(5.) < 20);
        assert!(snipers(100.) > 70);
    }

    #[test]
    fn embassy_counts_as_a_close_map() {
        let embassy = Level::Embassy.build().sight_line();
        assert!(embassy < (CLOSE_MAP + OPEN_MAP) / 2., "{embassy} m");
    }

    #[test]
    fn an_empty_rifle_gives_way_to_the_pistol_only_in_a_fight() {
        let mut p = Player::default();
        assert_eq!(weapon_choice(&p, Some(10.)), None);
        p.ammo = 0;
        assert_eq!(weapon_choice(&p, None), None);
        assert_eq!(weapon_choice(&p, Some(60.)), None);
        assert_eq!(weapon_choice(&p, Some(10.)), Some(WeaponSlot::Pistol));
        p.holstered = 0;
        assert_eq!(weapon_choice(&p, Some(10.)), None, "both are empty");
        p.holstered = 17;
        p.switch_weapon(WeaponSlot::Pistol);
        p.equip = 0.;
        assert_eq!(weapon_choice(&p, Some(10.)), None);
        assert_eq!(weapon_choice(&p, None), Some(WeaponSlot::Rifle));
    }
}
