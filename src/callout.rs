//! Embassy HUD callouts (#481). Coordinates are metres in embassy.map.json.
use super::*;

#[derive(Component)]
pub(super) struct Location;

// Check the building footprint and small landmarks before the larger streets.
// Vehicle zones include enough space to stand alongside the collision box.
pub(super) fn embassy(feet: Vec3) -> &'static str {
    let Vec3 { x, y, z } = feet;
    let side = x.abs();
    if side <= 13. && (-40. ..=-18.).contains(&z) {
        return if y >= 6.3 {
            "Embassy Roof"
        } else {
            "Inside Embassy"
        };
    }
    if side <= 14. && (-52. ..-40.).contains(&z) {
        return "Terrace";
    }
    if z < -52. {
        return "Gardens";
    }
    if z >= 28. {
        return "Back Street";
    }
    if side >= 40. {
        return if x < 0. { "West Road" } else { "East Road" };
    }
    if z >= 9.5 {
        return match x {
            -32.0..-22. => "West Shop",
            -22.0..-6. => "Trattoria Luna",
            -6.0..1. => "Law Office",
            1.0..=10. => "Bakery",
            12.0..=30. => "Ice Cream Shop",
            32.5..40. => "Fire Station",
            -40.0..-32.5 => "Joe's Garage",
            _ => "Shop Alley",
        };
    }
    if (0. ..=7.).contains(&z) {
        match x {
            -37.0..=-23. => return "Bus",
            -18.0..=-10. => return "Sedan",
            2.0..=10. => return "Taxi",
            20.0..=32. => return "U-Haul Van",
            _ => {}
        }
    }
    if z >= -6. {
        return "Main Street";
    }
    if side > 20. {
        return if x < 0. { "West Alley" } else { "East Alley" };
    }
    if z >= -11. {
        return "Main Gate";
    }
    if z >= -18. {
        return "Forecourt";
    }
    if x < 0. { "West Lawn" } else { "East Lawn" }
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
            (0., -19., "Inside Embassy"),
            (0., -17., "Forecourt"),
            (0., -41., "Terrace"),
            (-25., -25., "West Alley"),
            (25., -25., "East Alley"),
            (0., 3., "Main Street"),
            (6., 5., "Taxi"),
            (27., 5., "U-Haul Van"),
            (-14., 12., "Trattoria Luna"),
            (-3., 14., "Law Office"),
            (6., 14., "Bakery"),
            (37., 14., "Fire Station"),
            (-37., 14., "Joe's Garage"),
            (21., 12., "Ice Cream Shop"),
        ] {
            assert_eq!(embassy(vec3(x, 0., z)), name, "{x}, {z}");
        }
        assert_eq!(embassy(vec3(0., 3.4, -33.)), "Inside Embassy");
        assert_eq!(embassy(vec3(0., 6.4, -33.)), "Embassy Roof");
    }
}
