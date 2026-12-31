//! Embassy HUD callouts (#481). Coordinates are metres in embassy.map.json.
use super::*;

#[derive(Component)]
pub(super) struct Location;

// Check the building footprint and small landmarks before the larger streets.
// Vehicle zones include enough space to stand alongside the collision box.
pub(super) fn embassy(feet: Vec3) -> &'static str {
    let Vec3 { x, y, z } = feet;
    let side = x.abs();
    // The Embassy's centre line lies east of the map's.
    let across = x - 7.;
    let off = across.abs();
    if off <= 13. && (-40. ..=-18.).contains(&z) {
        return if y >= 6.3 {
            "Embassy Roof"
        } else {
            "Inside Embassy"
        };
    }
    if (-33. ..=-23.).contains(&x) && (-48. ..-27.).contains(&z) && y < 7.9 {
        return "Distillery Hall";
    }
    if (-33. ..=-23.).contains(&x) && (-23. ..-10.).contains(&z) && y < 7.9 {
        return "Plum Store";
    }
    if off <= 14. && (-49. ..-40.).contains(&z) {
        return "Terrace";
    }
    if z < -61. && (18.5..=27.5).contains(&x) {
        return "Brew & Chew";
    }
    // The ice-cream shop's front slants from its neighbour to the station.
    if (27.5..=36.5).contains(&x) && z < -61.4 - (x - 27.5) * 0.35 {
        return "Scoop & Swirl";
    }
    if x >= 36. && z < -49. {
        return "Station";
    }
    if x > 49.6 && (-5. ..=6.).contains(&z) {
        return "Rail Tunnel";
    }
    if z < -54.5 && (-29.0..=-18.5).contains(&x) {
        return "Outdoor Life";
    }
    if z < -49. {
        return "Gardens";
    }
    if z >= 25. {
        return "Back Street";
    }
    // North of Main Street the west road runs closer in, and the school
    // stands beside the railway bank.
    if z < -6. && !(-33. ..47.).contains(&x) {
        return if x < 0. { "West Road" } else { "East Road" };
    }
    if z >= -6. && side >= 40. {
        return if x < 0. { "West Road" } else { "East Road" };
    }
    if z >= 6.5 {
        return match x {
            -32.0..-22. => "Joe's Garage",
            -22.0..-6. => "Luigi's Pizza",
            -6.0..1. => "Law Office",
            1.0..=10. => "Bakery",
            12.0..=30. => "Bookstore",
            32.5..40. => "Fire Station",
            _ => "Shop Alley",
        };
    }
    if (-37.0..=-27.).contains(&x) && z >= 2. {
        return "Recovery Truck";
    }
    if (24.5..=35.).contains(&x) && z >= 2.5 {
        return "Fire Engine";
    }
    if (7.5..=16.).contains(&x) && (-6. ..=-2.).contains(&z) {
        return "SUV";
    }
    if (-11.5..=-6.).contains(&x) && z >= 2.5 {
        return "Yellow Car";
    }
    if z >= -6. {
        return "Main Street";
    }
    if off > 20. {
        return if across < 0. {
            "West Alley"
        } else {
            "East Alley"
        };
    }
    if z >= -11. {
        return "Main Gate";
    }
    if z >= -18. {
        return "Forecourt";
    }
    if across < 0. {
        "West Lawn"
    } else {
        "East Lawn"
    }
}

pub(super) fn update(
    map: Res<Range>,
    player: Res<Player>,
    mut label: Single<(&mut Text, &mut Node), With<Location>>,
) {
    let (text, node) = &mut *label;
    let show = map.3 == Level::Embassy && player.health.hp > 0;
    let display = if show { Display::Flex } else { Display::None };
    if node.display != display {
        node.display = display;
    }
    if show {
        let name = embassy(player.feet);
        if text.0 != name {
            name.clone_into(&mut text.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_location_collapses_on_death_and_when_leaving_embassy() {
        use bevy::ecs::system::RunSystemOnce;
        let mut world = World::new();
        world.insert_resource(Range::default());
        world.insert_resource(Player::default());
        let label = world
            .spawn((Location, Text::default(), Node::default()))
            .id();
        for (level, hp, expected) in [
            (Level::Embassy, 100, Display::Flex),
            (Level::Embassy, 0, Display::None),
            (Level::Embassy, 100, Display::Flex),
            (Level::Range, 100, Display::None),
        ] {
            world.resource_mut::<Range>().3 = level;
            world.resource_mut::<Player>().health.hp = hp;
            world.run_system_once(update).unwrap();
            assert_eq!(world.get::<Node>(label).unwrap().display, expected);
        }
    }

    #[test]
    fn embassy_landmarks_take_priority_over_their_street_or_yard() {
        for (x, z, name) in [
            (7., -19., "Inside Embassy"),
            (7., -17., "Forecourt"),
            (7., -41., "Terrace"),
            (-18., -25., "West Alley"),
            (-37., -25., "West Road"),
            (-44., 12., "West Road"),
            (48., -25., "East Road"),
            (32., -25., "East Alley"),
            (0., 0., "Main Street"),
            (7., -46., "Terrace"),
            (0., -50., "Gardens"),
            (23., -63., "Brew & Chew"),
            (32., -65., "Scoop & Swirl"),
            (32., -60., "Gardens"),
            (23., -55., "Gardens"),
            (-8.75, 3., "Yellow Car"),
            (-32., 3.3, "Recovery Truck"),
            (-32., 0., "Main Street"),
            (12., -3., "SUV"),
            (-14., 0.4, "Main Street"),
            (30., 4., "Fire Engine"),
            (24., 0., "Main Street"),
            (-28., -37., "Distillery Hall"),
            (-28., -15., "Plum Store"),
            (-14., 9., "Luigi's Pizza"),
            (-3., 11., "Law Office"),
            (6., 11., "Bakery"),
            (37., 11., "Fire Station"),
            (-27., 11., "Joe's Garage"),
            (-23., -58., "Outdoor Life"),
            (21., 9., "Bookstore"),
        ] {
            assert_eq!(embassy(vec3(x, 0., z)), name, "{x}, {z}");
        }
        assert_eq!(embassy(vec3(7., 3.4, -33.)), "Inside Embassy");
        assert_eq!(embassy(vec3(7., 6.4, -33.)), "Embassy Roof");
        assert_eq!(embassy(vec3(-28., 9., -37.)), "West Alley");
    }
}
