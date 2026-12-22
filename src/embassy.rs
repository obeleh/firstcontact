//! Embassy District — an original tactical multiplayer map.
//!
//! Two storeys, a central gate and rear service yard. Both alleys
//! feed into the hall through staggered side entrances. Covered passages link the outer
//! streets to both alleys. The café and shops open onto the avenue.
//! Material naming convention for every solid: one of `metal`, `stone`,
//! `wood`, `asphalt`, `dirt`, `glass`, `brick`, `ground`, `trunk`. The
//! color field carries the intended tint for the renderer to key off.

#[cfg(test)]
use crate::sim::Range;
use bevy::prelude::*;

#[cfg(test)]
pub const SIDE_ENTRIES: [(f32, f32); 2] = [(-1., -27.5), (1., -23.8)];

/// Default-yaw player spawns face −Z (north). Each spawn sits in a
/// pocket of hard cover and sees the shared street or courtyard.
///
/// Runtime spawns come from `assets/maps/embassy.map.json`; this table
/// is the test-only baseline the parity test and the
/// `export_maps_to_disk` regeneration share.
#[cfg(test)]
pub(crate) const SPAWNS: [(f32, f32, f32); 4] = [
    // Southwest street corner — tucked immediately south of the parked
    // bus body, looking diagonally past the bus toward the gate.
    (-26.0, 6.8, -1.08),
    // Southeast street corner — tucked immediately south of the box
    // truck, facing the courtyard gate and the flag.
    (26.0, 6.8, 1.08),
    // Northwest rear courtyard — behind the parked service van sitting
    // in the service-yard mouth, facing south across the loading dock.
    (-9.0, -48.0, std::f32::consts::PI),
    // Northeast rear courtyard — behind the second van and the cargo
    // crates, facing south across the loading dock.
    (9.0, -48.0, std::f32::consts::PI),
];

#[cfg(test)]
use baseline_colors::*;
#[cfg(test)]
mod baseline_colors {
    pub(super) const STONE: u32 = 0xcbb591; // warm limestone embassy facade
    pub(super) const STONE_D: u32 = 0x8f7d5e; // shadowed stone / plinth
    pub(super) const STONE_W: u32 = 0xa99a7b; // weathered compound wall
    pub(super) const BRICK: u32 = 0x8f4a35; // deep red brick townhouse
    pub(super) const BRICK_D: u32 = 0x5e3523; // scorched brick band
    pub(super) const PLASTER: u32 = 0xd6b997; // warm townhouse plaster (named "brick")
    pub(super) const PLASTER_U: u32 = 0xc39f7c; // upper-floor plaster (ochre)
    pub(super) const WOOD: u32 = 0x6a4a32; // doors, shutters, beams
    pub(super) const WOOD_D: u32 = 0x3f2c1e; // dark wood (desks, counters)
    pub(super) const METAL: u32 = 0x333532; // iron railings, gates, poles
    pub(super) const ASPHALT: u32 = 0x2b2d2a; // avenue tarmac
    pub(super) const CURB: u32 = 0xbfa987; // pavement / curb stone
    pub(super) const GLASS: u32 = 0x3b5760; // window & shopfront glass
    pub(super) const SLATE: u32 = 0x3d4248; // slate roof panels (named "metal")
    pub(super) const COPPER: u32 = 0x5a7a6a; // oxidized copper roofing
    pub(super) const CRIMSON: u32 = 0xa0331f; // flag / awning red
    pub(super) const NAVY: u32 = 0x1e3a5a; // flag blue
    pub(super) const CREAM: u32 = 0xe0d3b4; // flag white / linen
    pub(super) const TAXI_YEL: u32 = 0xc48730; // taxi body
    pub(super) const BUS_CREAM: u32 = 0xd4cdb7; // bus body
    pub(super) const CAR_CHARCOAL: u32 = 0x24282a; // sedan body (keyed to metal palette)
    pub(super) const MUNI_GREEN: u32 = 0x3a4a30; // municipal paint (phone booth, benches)
}
#[cfg(test)]
fn side_fences() -> impl Iterator<Item = (f32, f32, f32)> {
    SIDE_ENTRIES.into_iter().flat_map(|(side, z)| {
        [(-45., z - 1.3), (z + 1.3, -10.)].map(|(a, b)| (side * 20., (a + b) * 0.5, b - a))
    })
}

// Outer streets lead back toward the embassy through covered passages.
// Offset the archways from the doors to break long views into the hall.
pub const PASSAGES: [(f32, f32); 2] = [(-1., -25.), (1., -27.)];

#[cfg(test)]
fn district(map: &mut Range) {
    for z in [-65., 37.] {
        map.block("brick", vec3(0., 3., z), vec3(105., 6., 1.), BRICK_D);
    }
    for (side, passage) in PASSAGES {
        let x = |n: f32| side * n;
        let tint = if side < 0. { BRICK } else { PLASTER_U };
        map.block("brick", vec3(x(52.), 3., -14.), vec3(1., 6., 102.), STONE_W);
        map.block(
            "asphalt",
            vec3(x(45.), 0.002, -14.),
            vec3(9., 0.01, 98.),
            ASPHALT,
        );
        map.block("brick", vec3(x(37.), 4., 20.), vec3(9., 8., 16.), PLASTER);
        map.block(
            "metal",
            vec3(x(21.), 1., 6.5),
            vec3(1.4, 2., 2.5),
            MUNI_GREEN,
        );
        for (start, end) in [(-48., passage - 2.), (passage + 2., -10.)] {
            map.block(
                "brick",
                vec3(x(35.), 4., (start + end) * 0.5),
                vec3(10., 8., end - start),
                tint,
            );
        }
        map.block(
            "brick",
            vec3(x(35.), 5.6, passage),
            vec3(10., 4.8, 4.),
            tint,
        );
        map.block(
            "stone",
            vec3(x(35.), 8.1, -29.),
            vec3(10.6, 0.2, 38.6),
            STONE,
        );
        for edge in [29.9, 40.1] {
            map.block(
                "stone",
                vec3(x(edge), 3.4, passage),
                vec3(0.35, 0.4, 5.),
                STONE,
            );
            for z in [passage - 2.2, passage + 2.2] {
                map.block("stone", vec3(x(edge), 1.6, z), vec3(0.4, 3.2, 0.4), STONE);
            }
            for i in 0..9 {
                map.block(
                    "glass",
                    vec3(x(edge), 5.7, -13. - 4. * i as f32),
                    vec3(0.12, 1.8, 1.4),
                    GLASS,
                );
            }
        }
        // Street corners, staggered planters and a rear garden screen.
        for (offset, z) in [
            (49., -42.),
            (42., -17.),
            (49., -4.),
            (43., 9.),
            (49., 23.),
            (36., 32.),
            (18., 32.),
            (8., -60.),
            (32., -56.),
        ] {
            map.block(
                "stone",
                vec3(x(offset), 0.46, z),
                vec3(3.6, 0.92, 2.4),
                CURB,
            );
            map.1.push((
                "fir",
                Transform::from_xyz(x(offset), 0.74, z).with_scale(Vec3::splat(0.85)),
            ));
            for dz in [-0.65, 0.65] {
                map.1.push((
                    "shrub",
                    planter_shrub(vec3(x(offset), 0.92, z + dz), 0.7, 0.),
                ));
            }
        }
        map.block(
            "stone",
            vec3(x(17.), 1.4, -53.),
            vec3(20., 2.8, 0.6),
            STONE_W,
        );
        map.block("brick", vec3(x(23.), 2.5, -61.), vec3(9., 5., 7.), tint);
        map.block(
            "metal",
            vec3(x(23.), 2., -57.45),
            vec3(5., 4., 0.12),
            0x42484a,
        );
        // Recesses in the outer street break up the skyline.
        for (z, h) in [(-56., 8.), (-34., 11.), (-10., 7.), (14., 10.), (31., 6.)] {
            map.block("brick", vec3(x(51.), h * 0.5, z), vec3(2., h, 9.), tint);
        }
    }
    map.block("stone", vec3(0., 1.3, -57.), vec3(8., 2.6, 0.6), STONE_W);
    map.block("stone", vec3(0., 1.3, 34.), vec3(11., 2.6, 0.6), STONE_W);
}

/// Build the diplomatic district layout. Solids are the collider soup;
/// the second vector carries decorative plant placements the renderer
/// draws with existing foliage assets.
#[cfg(test)]
pub fn layout() -> Range {
    let mut map = Range::default();

    // =========================================================
    //  Ground, paving and the central avenue
    // =========================================================

    // Large flat cobble / packed earth ground plate underfoot.
    map.block(
        "ground",
        vec3(0.0, -0.5, -10.0),
        vec3(110.0, 1.0, 120.0),
        0x999890,
    );
    // Avenue asphalt painted across the ground (thin slab, flush walk).
    map.block(
        "asphalt",
        vec3(0.0, 0.002, 2.0),
        vec3(90.0, 0.01, 16.0),
        ASPHALT,
    );
    // Painted centre line — split into dashes with four short panels.
    for dx in [-28.0, -10.0, 8.0, 26.0] {
        map.block(
            "asphalt",
            vec3(dx, 0.009, 2.0),
            vec3(2.4, 0.006, 0.18),
            CREAM,
        );
    }
    // North and south kerb strips (flush pavements).
    map.block(
        "stone",
        vec3(0.0, 0.006, -7.5),
        vec3(90.0, 0.015, 3.5),
        CURB,
    );
    map.block(
        "stone",
        vec3(0.0, 0.006, 11.0),
        vec3(90.0, 0.015, 3.0),
        CURB,
    );
    // Plaza paving in front of the embassy portico.
    map.block(
        "stone",
        vec3(0.0, 0.01, -12.5),
        vec3(30.0, 0.018, 4.0),
        STONE,
    );
    // Rear service yard concrete pad.
    map.block(
        "stone",
        vec3(0.0, 0.008, -48.0),
        vec3(28.0, 0.012, 8.0),
        0x909090,
    );

    // =========================================================
    //  Embassy residence — 2 storeys with an enterable hall
    // =========================================================
    //
    // Outer footprint x ∈ [-13, 13], z ∈ [-40, -18]. Entrance
    // facing south (toward the street). A central portico with six
    // columns shelters the main doors. A ramp inside climbs to a
    // mezzanine floor. The south balcony overlooks the avenue.

    // -- Ground-floor exterior walls (y ∈ [0, 3.2]) --
    // South facade, split around the main entrance (10 m × 2.8 m opening).
    map.block("stone", vec3(-9.0, 1.6, -18.0), vec3(8.0, 3.2, 0.4), STONE);
    map.block("stone", vec3(9.0, 1.6, -18.0), vec3(8.0, 3.2, 0.4), STONE);
    map.block("stone", vec3(0.0, 3.0, -18.0), vec3(10.0, 0.4, 0.4), STONE);
    // Stagger the doors to avoid a straight shot across both alleys.
    for (side, door) in SIDE_ENTRIES {
        for (start, end) in [(-40., door - 1.1), (door + 1.1, -18.)] {
            map.block(
                "stone",
                vec3(side * 13., 1.6, (start + end) * 0.5),
                vec3(0.4, 3.2, end - start),
                STONE,
            );
        }
        map.block(
            "stone",
            vec3(side * 13., 2.8, door),
            vec3(0.4, 0.8, 2.2),
            STONE,
        );
        map.block(
            "metal",
            vec3(side * 13.8, 2.55, door),
            vec3(1.6, 0.14, 3.),
            COPPER,
        );
    }
    // North service wall, split around a 2 m × 2.2 m service door.
    map.block("stone", vec3(-7.0, 1.6, -40.0), vec3(12.0, 3.2, 0.4), STONE);
    map.block("stone", vec3(7.0, 1.6, -40.0), vec3(12.0, 3.2, 0.4), STONE);
    map.block("stone", vec3(0.0, 2.7, -40.0), vec3(2.0, 1.0, 0.4), STONE);

    // -- Interior partition dividing the atrium from back offices --
    map.block(
        "stone",
        vec3(-7.5, 1.3, -32.0),
        vec3(11.0, 2.6, 0.3),
        PLASTER,
    );
    map.block(
        "stone",
        vec3(7.5, 1.3, -32.0),
        vec3(11.0, 2.6, 0.3),
        PLASTER,
    );
    map.block(
        "stone",
        vec3(0.0, 2.45, -32.0),
        vec3(4.0, 0.3, 0.3),
        PLASTER,
    );

    // Reception counter dominating the rear hall.
    map.block("wood", vec3(0.0, 0.42, -34.0), vec3(6.0, 0.84, 1.1), WOOD_D);
    // Low bench pair inside the entry hall.
    map.block("wood", vec3(-10.0, 0.22, -26.0), vec3(2.6, 0.44, 0.6), WOOD);
    map.block("wood", vec3(10.0, 0.22, -26.0), vec3(2.6, 0.44, 0.6), WOOD);

    // -- Mezzanine slab covering the rear half of the atrium --
    map.block(
        "stone",
        vec3(0.0, 3.3, -33.0),
        vec3(25.6, 0.2, 13.6),
        STONE_D,
    );
    // -- Narrow bridge from the mezzanine edge to the south balcony door --
    map.block("stone", vec3(0.0, 3.3, -22.2), vec3(3.2, 0.2, 8.0), STONE_D);

    // -- Interior ramp from ground to mezzanine, west side --
    // Leave room to turn in from the hall below the foot of the ramp.
    map.block(
        "stone",
        vec3(-9.0, 1.515, -22.95),
        vec3(1.8, 0.3, 7.55),
        STONE_D,
    );
    map.0.last_mut().unwrap().pose.rotate_x(0.482);

    // -- Second-storey exterior walls (y ∈ [3.2, 6.2]) --
    // South facade, split around a 3 m × 2.1 m balcony door.
    map.block("stone", vec3(-8.75, 4.7, -18.0), vec3(8.5, 3.0, 0.4), STONE);
    map.block("stone", vec3(8.75, 4.7, -18.0), vec3(8.5, 3.0, 0.4), STONE);
    map.block("stone", vec3(0.0, 5.75, -18.0), vec3(9.0, 0.9, 0.4), STONE);
    // Side walls, back wall.
    map.block(
        "stone",
        vec3(-13.0, 4.7, -29.0),
        vec3(0.4, 3.0, 22.0),
        STONE,
    );
    map.block("stone", vec3(13.0, 4.7, -29.0), vec3(0.4, 3.0, 22.0), STONE);
    map.block("stone", vec3(0.0, 4.7, -40.0), vec3(26.0, 3.0, 0.4), STONE);

    // -- Roof slab and south parapet --
    map.block(
        "stone",
        vec3(0.0, 6.3, -29.0),
        vec3(26.0, 0.2, 22.0),
        STONE_D,
    );
    map.block("stone", vec3(0.0, 6.7, -18.0), vec3(26.0, 0.8, 0.3), STONE);
    map.block("stone", vec3(0.0, 6.7, -40.0), vec3(26.0, 0.8, 0.3), STONE);
    map.block(
        "stone",
        vec3(-13.0, 6.7, -29.0),
        vec3(0.3, 0.8, 22.0),
        STONE,
    );
    map.block("stone", vec3(13.0, 6.7, -29.0), vec3(0.3, 0.8, 22.0), STONE);

    // -- Portico columns, roof and pediment --
    for cx in [-7.5, -4.5, -1.5, 1.5, 4.5, 7.5] {
        map.block("stone", vec3(cx, 2.5, -16.3), vec3(0.7, 5.0, 0.7), STONE);
    }
    map.block(
        "stone",
        vec3(0.0, 5.15, -16.3),
        vec3(18.0, 0.3, 3.2),
        STONE_D,
    );
    // Stacked pediment bands reading as a shallow triangle.
    for (band, len) in [(0, 16.0), (1, 12.0), (2, 8.0)] {
        map.block(
            "stone",
            vec3(0.0, 5.45 + band as f32 * 0.3, -16.3),
            vec3(len, 0.3, 0.6),
            STONE,
        );
    }

    // -- Front balcony slab projecting from the second-storey door --
    map.block("stone", vec3(0.0, 3.3, -17.3), vec3(6.0, 0.2, 1.8), STONE_D);

    // -- Embassy plaque above the main entrance --
    map.block(
        "stone",
        vec3(0.0, 3.20, -17.78),
        vec3(6.0, 0.4, 0.08),
        STONE_D,
    );

    // -- Flag pole beside the portico, west side --
    map.block(
        "metal",
        vec3(-11.0, 4.0, -16.0),
        vec3(0.18, 8.0, 0.18),
        METAL,
    );
    // Furled national flag (red/white/navy horizontal bands rendered as one body).
    map.block(
        "wood",
        vec3(-9.9, 7.4, -16.0),
        vec3(2.0, 0.9, 0.05),
        CRIMSON,
    );

    // =========================================================
    //  Compound perimeter — stone base + iron fence
    // =========================================================
    // South wall with a central 4 m vehicle/pedestrian gate.
    map.block(
        "stone",
        vec3(-12.0, 0.6, -10.0),
        vec3(16.0, 1.2, 0.4),
        STONE_W,
    );
    map.block(
        "stone",
        vec3(12.0, 0.6, -10.0),
        vec3(16.0, 1.2, 0.4),
        STONE_W,
    );
    for (x, z, len) in side_fences() {
        map.block("stone", vec3(x, 0.6, z), vec3(0.4, 1.2, len), STONE_W);
    }
    // North service-gate wall, 3 m opening.
    map.block(
        "stone",
        vec3(-11.5, 0.6, -45.0),
        vec3(17.0, 1.2, 0.4),
        STONE_W,
    );
    map.block(
        "stone",
        vec3(11.5, 0.6, -45.0),
        vec3(17.0, 1.2, 0.4),
        STONE_W,
    );
    // Use individual metal solids so shots can hit the iron and pass
    // through the gaps between pickets.
    let fence_lengths = [
        (-12.0, -10.0, 16.0, true),
        (12.0, -10.0, 16.0, true),
        (-11.5, -45.0, 17.0, true),
        (11.5, -45.0, 17.0, true),
    ];
    for (cx, cz, len, axis_x) in fence_lengths
        .into_iter()
        .chain(side_fences().map(|(x, z, l)| (x, z, l, false)))
    {
        let (sx, sz) = if axis_x { (len, 0.08) } else { (0.08, len) };
        map.block("metal", vec3(cx, 1.98, cz), vec3(sx, 0.08, sz), METAL);
        let count = (len / 0.4) as i32;
        for i in 0..count {
            let offset = ((i as f32 + 0.5) / count as f32 - 0.5) * len;
            let (x, z) = if axis_x {
                (cx + offset, cz)
            } else {
                (cx, cz + offset)
            };
            map.block("metal", vec3(x, 1.58, z), vec3(0.045, 0.8, 0.045), METAL);
        }
    }
    // Four tall corner piers (raise the silhouette to 2 m).
    for (cx, cz) in [(-20.0, -10.0), (-20.0, -45.0), (20.0, -10.0), (20.0, -45.0)] {
        map.block("stone", vec3(cx, 1.1, cz), vec3(0.7, 2.2, 0.7), STONE);
    }
    // Front gatehouse pillars flanking the main gate.
    map.block("stone", vec3(-2.3, 1.3, -10.0), vec3(0.5, 2.6, 0.5), STONE);
    map.block("stone", vec3(2.3, 1.3, -10.0), vec3(0.5, 2.6, 0.5), STONE);
    // Rear service-gate posts.
    map.block(
        "stone",
        vec3(-1.7, 1.3, -45.0),
        vec3(0.45, 2.6, 0.45),
        STONE,
    );
    map.block("stone", vec3(1.7, 1.3, -45.0), vec3(0.45, 2.6, 0.45), STONE);

    // -- Small guard booth west of the main gate --
    map.block(
        "brick",
        vec3(-5.5, 1.1, -11.3),
        vec3(0.2, 2.2, 1.6),
        PLASTER,
    );
    map.block(
        "brick",
        vec3(-3.9, 1.1, -11.3),
        vec3(0.2, 2.2, 1.6),
        PLASTER,
    );
    map.block(
        "brick",
        vec3(-4.7, 1.1, -12.1),
        vec3(1.8, 2.2, 0.2),
        PLASTER,
    );
    map.block(
        "metal",
        vec3(-4.7, 2.25, -11.3),
        vec3(2.0, 0.15, 2.0),
        COPPER,
    );

    // -- Anti-vehicle barriers along the gate approach --
    for (cx, cz) in [
        (-5.0, -8.6),
        (-2.5, -8.6),
        (0.0, -8.6),
        (2.5, -8.6),
        (5.0, -8.6),
    ] {
        map.block("metal", vec3(cx, 0.4, cz), vec3(0.4, 0.8, 0.4), METAL);
    }
    // Low concrete barricades between kerb and fence line.
    map.block(
        "stone",
        vec3(-9.0, 0.35, -8.3),
        vec3(2.6, 0.7, 0.5),
        STONE_W,
    );
    map.block("stone", vec3(9.0, 0.35, -8.3), vec3(2.6, 0.7, 0.5), STONE_W);

    // -- Courtyard planters inside the compound --
    for (cx, cz) in [(-15.0, -14.0), (15.0, -14.0), (-15.0, -36.0), (15.0, -36.0)] {
        map.block("stone", vec3(cx, 0.3, cz), vec3(3.2, 0.6, 2.0), STONE_W);
    }
    // Low ornamental fountain basin at the centre of the courtyard.
    map.block("stone", vec3(0.0, 0.3, -14.0), vec3(3.4, 0.6, 3.4), STONE_W);
    map.block("stone", vec3(0.0, 0.8, -14.0), vec3(0.6, 1.2, 0.6), STONE);

    // =========================================================
    //  Rear service courtyard (behind the embassy)
    // =========================================================
    // Elevated loading dock (climb up for a raised position).
    map.block("stone", vec3(0.0, 0.5, -48.0), vec3(8.0, 1.0, 2.2), STONE_D);
    // Generator shed, open to the south.
    map.block("metal", vec3(-7.3, 1.1, -48.0), vec3(0.2, 2.2, 2.8), METAL);
    map.block("metal", vec3(-3.9, 1.1, -48.0), vec3(0.2, 2.2, 2.8), METAL);
    map.block("metal", vec3(-5.6, 1.1, -49.3), vec3(3.6, 2.2, 0.2), METAL);
    map.block(
        "metal",
        vec3(-5.6, 2.25, -48.0),
        vec3(3.6, 0.15, 3.0),
        COPPER,
    );
    // Generator cabinet at the back, leaving the open side clear.
    map.block(
        "metal",
        vec3(-5.6, 0.64, -48.55),
        vec3(1.7, 1.28, 1.1),
        MUNI_GREEN,
    );
    // Dumpster against the west service wall.
    map.block(
        "metal",
        vec3(6.0, 0.55, -47.0),
        vec3(1.8, 1.1, 1.2),
        MUNI_GREEN,
    );
    // Stacked crates near the east perimeter for climbable cover.
    map.block("wood", vec3(10.0, 0.4, -46.5), vec3(1.4, 0.8, 1.4), WOOD);
    map.block("wood", vec3(10.0, 1.1, -46.5), vec3(1.2, 0.6, 1.2), WOOD);
    // Two parked service vans sit between the back doors and the rear
    // spawns so new players are not immediately visible from inside.
    map.block(
        "metal",
        vec3(-4.5, 1.0, -44.0),
        vec3(2.5, 2.0, 2.5),
        BUS_CREAM,
    );
    map.block("glass", vec3(-4.5, 1.5, -42.8), vec3(2.2, 0.8, 0.08), GLASS);
    map.block(
        "metal",
        vec3(4.5, 1.0, -44.0),
        vec3(2.5, 2.0, 2.5),
        CAR_CHARCOAL,
    );
    map.block("glass", vec3(4.5, 1.5, -42.8), vec3(2.2, 0.8, 0.08), GLASS);

    // =========================================================
    //  Townhouse row (south of the avenue)
    // =========================================================
    //
    // Four connected buildings read as a continuous street wall of
    // facades in weathered plaster over brick. Each has its own
    // chromatic accent so players can orient themselves instantly.

    // ---- Townhouse A (west), x ∈ [-32, -22], 2 storeys ----
    // South, east, west exterior walls.
    map.block(
        "brick",
        vec3(-27.0, 2.5, 28.0),
        vec3(10.0, 5.0, 0.4),
        PLASTER,
    );
    map.block(
        "brick",
        vec3(-22.0, 2.5, 20.0),
        vec3(0.4, 5.0, 16.0),
        PLASTER,
    );
    map.block(
        "brick",
        vec3(-32.0, 2.5, 20.0),
        vec3(0.4, 5.0, 16.0),
        PLASTER,
    );
    // North (street) facade split around a 2 m × 2.2 m doorway at x=-28.
    map.block(
        "brick",
        vec3(-30.5, 1.3, 12.0),
        vec3(3.0, 2.6, 0.4),
        PLASTER,
    );
    map.block(
        "brick",
        vec3(-24.5, 1.3, 12.0),
        vec3(5.0, 2.6, 0.4),
        PLASTER,
    );
    map.block(
        "brick",
        vec3(-28.0, 2.5, 12.0),
        vec3(2.0, 0.2, 0.4),
        BRICK_D,
    );
    // Upper floor front wall (continuous above the lintel).
    map.block(
        "brick",
        vec3(-27.0, 4.1, 12.0),
        vec3(10.0, 2.2, 0.4),
        PLASTER_U,
    );
    // Intermediate floor slab.
    map.block(
        "brick",
        vec3(-27.0, 2.65, 20.0),
        vec3(9.6, 0.2, 15.6),
        WOOD_D,
    );
    // Shallow pitched roof (one tilted slab, ridge along east).
    map.block(
        "brick",
        vec3(-27.0, 5.3, 20.0),
        vec3(10.4, 0.3, 16.4),
        BRICK_D,
    );
    map.0.last_mut().unwrap().pose.rotate_z(0.08);

    // ---- Townhouse B (café + apartments), x ∈ [-22, -6] ----
    // South, east, west walls.
    map.block(
        "brick",
        vec3(-14.0, 2.5, 28.0),
        vec3(16.0, 5.0, 0.4),
        PLASTER,
    );
    map.block(
        "brick",
        vec3(-6.0, 2.5, 20.0),
        vec3(0.4, 5.0, 16.0),
        PLASTER,
    );
    // (no west wall — shared with townhouse A at x = -22)
    // North facade: café opens with wide shopfront, upper floor solid.
    map.block(
        "brick",
        vec3(-20.95, 1.2, 12.0),
        vec3(2.1, 2.4, 0.4),
        PLASTER,
    );
    map.block("brick", vec3(-7.0, 1.2, 12.0), vec3(2.0, 2.4, 0.4), PLASTER);
    map.block(
        "brick",
        vec3(-14.0, 2.5, 12.0),
        vec3(16.0, 0.2, 0.4),
        BRICK_D,
    );
    // Upper floor.
    map.block(
        "brick",
        vec3(-14.0, 4.1, 12.0),
        vec3(16.0, 2.2, 0.4),
        PLASTER_U,
    );
    map.block(
        "brick",
        vec3(-14.0, 2.65, 20.0),
        vec3(15.6, 0.2, 15.6),
        WOOD_D,
    );
    map.block(
        "brick",
        vec3(-14.0, 5.3, 20.0),
        vec3(16.4, 0.3, 16.4),
        SLATE,
    );
    map.0.last_mut().unwrap().pose.rotate_z(-0.07);
    // Interior café counter.
    map.block("wood", vec3(-11.0, 0.55, 15.0), vec3(8.0, 1.1, 0.8), WOOD_D);
    map.block("wood", vec3(-11.0, 0.55, 18.5), vec3(8.0, 1.1, 0.8), WOOD);

    // ---- Townhouse C (east), x ∈ [-6, 10] ----
    map.block("brick", vec3(2.0, 2.5, 28.0), vec3(16.0, 5.0, 0.4), PLASTER);
    map.block(
        "brick",
        vec3(10.0, 2.5, 20.0),
        vec3(0.4, 5.0, 16.0),
        PLASTER,
    );
    // North facade with doorway at x=3.5.
    map.block("brick", vec3(-3.5, 1.2, 12.0), vec3(5.0, 2.4, 0.4), PLASTER);
    map.block("brick", vec3(6.5, 1.2, 12.0), vec3(7.0, 2.4, 0.4), PLASTER);
    map.block("brick", vec3(2.0, 2.5, 12.0), vec3(16.0, 0.2, 0.4), BRICK_D);
    map.block(
        "brick",
        vec3(2.0, 4.1, 12.0),
        vec3(16.0, 2.2, 0.4),
        PLASTER_U,
    );
    map.block(
        "brick",
        vec3(2.0, 2.65, 20.0),
        vec3(15.6, 0.2, 15.6),
        WOOD_D,
    );
    map.block(
        "brick",
        vec3(2.0, 5.3, 20.0),
        vec3(16.4, 0.3, 16.4),
        BRICK_D,
    );
    map.0.last_mut().unwrap().pose.rotate_z(0.08);

    // Narrow gap x ∈ [10, 12] connects to the corner shop — a usable
    // pedestrian passage with a low planter blocking vehicles.
    map.block("stone", vec3(11.0, 0.3, 18.0), vec3(1.8, 0.6, 2.4), STONE_W);

    // ---- Townhouse D (corner shop / single storey), x ∈ [12, 30] ----
    map.block("brick", vec3(21.0, 1.9, 28.0), vec3(18.0, 3.8, 0.4), BRICK);
    map.block("brick", vec3(12.0, 1.9, 20.0), vec3(0.4, 3.8, 16.0), BRICK);
    map.block("brick", vec3(30.0, 1.9, 20.0), vec3(0.4, 3.8, 16.0), BRICK);
    // Corner-shop fixtures leave the approach from x = 19–24 open.
    map.block("wood", vec3(16., 0.53, 16.), vec3(4., 1.06, 1.2), WOOD_D);
    for x in [16., 21., 26.] {
        map.block("wood", vec3(x, 0.9, 27.1), vec3(3.2, 1.8, 0.8), WOOD);
    }
    // Shop front with awning-covered doorway at x=22.
    map.block("brick", vec3(16.5, 1.2, 12.0), vec3(5.0, 2.4, 0.4), PLASTER);
    map.block("brick", vec3(26.5, 1.2, 12.0), vec3(5.0, 2.4, 0.4), PLASTER);
    map.block(
        "brick",
        vec3(21.0, 2.5, 12.0),
        vec3(18.0, 0.2, 0.4),
        BRICK_D,
    );
    map.block(
        "brick",
        vec3(21.0, 3.1, 12.0),
        vec3(18.0, 1.0, 0.4),
        PLASTER_U,
    );
    // Flat roof slab with a low parapet rim.
    map.block(
        "brick",
        vec3(21.0, 3.75, 20.0),
        vec3(18.0, 0.2, 16.0),
        BRICK_D,
    );
    map.block(
        "brick",
        vec3(21.0, 4.15, 28.0),
        vec3(18.0, 0.8, 0.25),
        BRICK_D,
    );
    map.block(
        "brick",
        vec3(21.0, 4.15, 12.0),
        vec3(18.0, 0.8, 0.25),
        BRICK_D,
    );

    // =========================================================
    //  Café terrace in front of townhouse B
    // =========================================================
    // Raised stone terrace edge gives shoulder cover from the street.
    map.block(
        "stone",
        vec3(-14.0, 0.45, 10.4),
        vec3(14.0, 0.9, 0.5),
        STONE_W,
    );
    // Three round terrace tables (small cuboids) and a bench.
    map.block("wood", vec3(-18.0, 0.42, 11.6), vec3(1.0, 0.85, 1.0), WOOD);
    map.block("wood", vec3(-14.0, 0.42, 11.6), vec3(1.0, 0.85, 1.0), WOOD);
    map.block("wood", vec3(-10.0, 0.42, 11.6), vec3(1.0, 0.85, 1.0), WOOD);
    map.block(
        "wood",
        vec3(-14.0, 0.22, 13.5),
        vec3(5.0, 0.44, 0.5),
        WOOD_D,
    );

    // =========================================================
    //  Alleys flanking the embassy compound
    // =========================================================
    // West alley clutter.
    map.block(
        "metal",
        vec3(-27.0, 0.55, -16.0),
        vec3(1.8, 1.1, 1.2),
        MUNI_GREEN,
    );
    map.block(
        "metal",
        vec3(-27.0, 0.55, -30.0),
        vec3(1.8, 1.1, 1.2),
        MUNI_GREEN,
    );
    map.block("wood", vec3(-24.0, 0.2, -22.0), vec3(1.6, 0.4, 1.2), WOOD);
    map.block("wood", vec3(-24.0, 0.7, -22.0), vec3(1.4, 0.4, 1.0), WOOD);
    map.block("wood", vec3(-24.0, 1.2, -22.0), vec3(1.2, 0.4, 0.9), WOOD);
    // Scaffolding uprights + a couple of horizontals against the outer wall.
    map.block(
        "metal",
        vec3(-29.0, 2.0, -36.0),
        vec3(0.14, 4.0, 0.14),
        METAL,
    );
    map.block(
        "metal",
        vec3(-29.0, 2.0, -20.0),
        vec3(0.14, 4.0, 0.14),
        METAL,
    );
    map.block(
        "metal",
        vec3(-29.0, 3.6, -28.0),
        vec3(0.14, 0.12, 16.0),
        METAL,
    );
    // A parked van filling the west alley mid-section (cover + visual block).
    map.block(
        "metal",
        vec3(-26.0, 1.05, -8.0),
        vec3(1.9, 2.1, 4.0),
        BUS_CREAM,
    );
    // East alley clutter.
    map.block(
        "metal",
        vec3(27.0, 0.55, -18.0),
        vec3(1.8, 1.1, 1.2),
        MUNI_GREEN,
    );
    map.block("wood", vec3(26.5, 0.4, -30.0), vec3(1.5, 0.8, 1.2), WOOD);
    map.block("wood", vec3(26.5, 1.1, -30.0), vec3(1.3, 0.6, 1.0), WOOD);
    map.block("metal", vec3(28.5, 0.3, -36.0), vec3(1.0, 0.6, 1.0), METAL);
    map.block("metal", vec3(28.5, 0.75, -36.0), vec3(0.7, 0.4, 0.7), METAL);
    // Parked SUV in east alley.
    map.block(
        "metal",
        vec3(26.0, 0.8, -10.0),
        vec3(1.9, 1.6, 4.0),
        CAR_CHARCOAL,
    );

    // =========================================================
    //  Vehicles on the main avenue
    // =========================================================
    // -- Charcoal sedan parked north kerb, west --
    map.block(
        "metal",
        vec3(-14.0, 0.45, 3.4),
        vec3(4.3, 0.9, 1.7),
        CAR_CHARCOAL,
    );
    map.block("glass", vec3(-14.0, 1.1, 3.4), vec3(2.4, 0.55, 1.6), GLASS);
    // -- Taxi cab, middle of the street --
    map.block("metal", vec3(6.0, 0.45, 3.2), vec3(4.1, 0.9, 1.7), TAXI_YEL);
    map.block("glass", vec3(6.0, 1.1, 3.2), vec3(2.3, 0.55, 1.6), GLASS);
    // -- Delivery truck, east end --
    map.block(
        "metal",
        vec3(23.0, 0.9, 3.4),
        vec3(1.9, 1.8, 2.0),
        CAR_CHARCOAL,
    );
    map.block("glass", vec3(23.0, 1.5, 3.4), vec3(1.7, 0.7, 1.9), GLASS);
    map.block(
        "metal",
        vec3(27.2, 1.4, 3.4),
        vec3(5.4, 2.8, 2.2),
        BUS_CREAM,
    );
    // -- City bus, west end, parked along the north kerb --
    map.block(
        "metal",
        vec3(-30.0, 1.4, 4.0),
        vec3(10.0, 2.6, 2.4),
        BUS_CREAM,
    );
    map.block("glass", vec3(-30.0, 2.1, 4.0), vec3(9.6, 0.6, 2.42), GLASS);

    // =========================================================
    //  Street furniture (lamps, benches, bins, kiosk, hydrant)
    // =========================================================
    // Six lamp posts along the avenue.
    for &(cx, cz) in &[
        (-36.0, -7.0),
        (-6.0, -7.0),
        (18.0, -7.0),
        (-24.0, 11.5),
        (0.0, 11.5),
        (24.0, 11.5),
    ] {
        map.block("metal", vec3(cx, 2.6, cz), vec3(0.14, 5.2, 0.14), METAL);
    }
    // Three street benches on the south kerb.
    for &cx in &[-20.0, 14.0, 28.0] {
        map.block("wood", vec3(cx, 0.25, 11.5), vec3(2.2, 0.5, 0.45), WOOD);
    }
    // Four trash bins.
    for &(cx, cz) in &[(-10.0, -6.5), (12.0, -6.5), (-16.0, 11.3), (20.0, 11.3)] {
        map.block("metal", vec3(cx, 0.4, cz), vec3(0.5, 0.8, 0.5), MUNI_GREEN);
    }
    // Phone booth (box + cap).
    map.block(
        "metal",
        vec3(-32.0, 1.1, -7.0),
        vec3(0.9, 2.2, 0.9),
        MUNI_GREEN,
    );
    map.block("metal", vec3(-32.0, 2.3, -7.0), vec3(1.0, 0.1, 1.0), METAL);
    // Newspaper kiosk (hut with awning).
    map.block("wood", vec3(32.0, 1.0, -6.0), vec3(1.8, 2.0, 1.8), WOOD);
    map.block(
        "wood",
        vec3(32.0, 2.15, -6.0),
        vec3(2.2, 0.15, 2.2),
        CRIMSON,
    );
    map.block("wood", vec3(32.0, 1.0, -7.1), vec3(2.0, 1.2, 0.08), CREAM);
    // Fire hydrant.
    map.block("metal", vec3(-4.0, 0.3, 11.0), vec3(0.3, 0.6, 0.3), CRIMSON);
    // Six square street planters.
    for &(cx, cz) in &[
        (-35.0, 11.3),
        (-20.0, -6.5),
        (-2.0, 11.3),
        (10.0, 11.3),
        (26.0, -6.5),
        (36.0, 11.3),
    ] {
        map.block("stone", vec3(cx, 0.3, cz), vec3(1.6, 0.6, 1.6), STONE_W);
    }
    // Six concrete bollards close to the bus stop line.
    for cx in [-34.0, -31.0, -28.0, 14.0, 17.0, 20.0] {
        map.block("stone", vec3(cx, 0.35, -6.0), vec3(0.3, 0.7, 0.3), STONE_W);
    }
    // Two mailboxes outside townhouses.
    map.block(
        "metal",
        vec3(-24.0, 0.6, 11.3),
        vec3(0.4, 1.2, 0.4),
        CRIMSON,
    );
    map.block("metal", vec3(2.0, 0.6, 11.3), vec3(0.4, 1.2, 0.4), NAVY);

    // =========================================================
    //  Map plant placements — rendered with existing foliage
    // =========================================================
    // "fir" doubles as upright trees (olive, cypress, plane).
    // "shrub" fills planters, hedges and ivy. "grass" is scattered
    // tufts; "rock" places weathered kerbstones.
    let mut rng = {
        let mut seed = 101_911u32;
        move || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            seed as f32 / u32::MAX as f32
        }
    };
    // Cypress columns spaced along the compound perimeter walls.
    for i in 0..10 {
        let z = -12.0 - i as f32 * 3.4;
        for side in [-1.0_f32, 1.0] {
            map.1.push((
                "fir",
                Transform::from_xyz(side * 18.7, -0.1, z)
                    .with_scale(Vec3::splat(0.7 + rng() * 0.15))
                    .with_rotation(Quat::from_rotation_y(rng() * 6.28)),
            ));
        }
    }
    // Olive trees in street planters.
    for (cx, cz) in [
        (-35.0, 11.3),
        (-2.0, 11.3),
        (10.0, 11.3),
        (36.0, 11.3),
        (-20.0, -6.5),
        (26.0, -6.5),
    ] {
        map.1.push((
            "fir",
            Transform::from_xyz(cx, 0.48, cz)
                .with_scale(Vec3::splat(0.58))
                .with_rotation(Quat::from_rotation_y(rng() * 6.28)),
        ));
    }
    // Boxwood hedges inside the compound (around the fountain).
    for i in 0..24 {
        let a = i as f32 * (std::f32::consts::TAU / 24.0);
        map.1.push((
            "shrub",
            Transform::from_xyz(a.cos() * 4.5, 0.0, -14.0 + a.sin() * 4.5)
                .with_scale(Vec3::splat(0.95 + rng() * 0.2))
                .with_rotation(Quat::from_rotation_y(a + rng() * 0.4)),
        ));
    }
    // Lush shrubs in the four corner courtyard planters.
    for (cx, cz) in [(-15.0, -14.0), (15.0, -14.0), (-15.0, -36.0), (15.0, -36.0)] {
        for k in 0..6 {
            let a = k as f32 * (std::f32::consts::TAU / 6.0);
            map.1.push((
                "shrub",
                planter_shrub(
                    vec3(cx + a.cos() * 1.1, 0.6, cz + a.sin() * 0.65),
                    0.22 + rng() * 0.04,
                    a,
                ),
            ));
        }
    }
    // Street planter overflow.
    for (cx, cz) in [
        (-35.0, 11.3),
        (-2.0, 11.3),
        (10.0, 11.3),
        (36.0, 11.3),
        (-20.0, -6.5),
        (26.0, -6.5),
    ] {
        for _ in 0..4 {
            let dx = (rng() - 0.5) * 0.7;
            let dz = (rng() - 0.5) * 0.7;
            let scale = 0.26 + rng() * 0.08;
            let yaw = rng() * 6.28;
            map.1.push((
                "shrub",
                planter_shrub(vec3(cx + dx, 0.66, cz + dz), scale, yaw),
            ));
        }
    }
    // Grass tufts breaking up the plaza joints and service yard edges.
    for _ in 0..60 {
        let x = -14.0 + rng() * 28.0;
        let z = -14.5 - rng() * 1.5;
        map.1.push((
            "grass",
            Transform::from_xyz(x, 0.02, z)
                .with_scale(Vec3::splat(0.4 + rng() * 0.5))
                .with_rotation(Quat::from_rotation_y(rng() * 6.28)),
        ));
    }
    // Service yard weeds.
    for _ in 0..40 {
        let x = -12.0 + rng() * 24.0;
        let z = -50.5 + rng() * 2.2;
        map.1.push((
            "grass",
            Transform::from_xyz(x, 0.0, z)
                .with_scale(Vec3::splat(0.5 + rng() * 0.7))
                .with_rotation(Quat::from_rotation_y(rng() * 6.28)),
        ));
    }
    // Alley weed tufts along the outer walls.
    for side in [-1.0_f32, 1.0] {
        for _ in 0..24 {
            let z = -10.0 - rng() * 35.0;
            let x = side * (29.0 - rng() * 0.6);
            map.1.push((
                "grass",
                Transform::from_xyz(x, 0.0, z)
                    .with_scale(Vec3::splat(0.5 + rng() * 0.8))
                    .with_rotation(Quat::from_rotation_y(rng() * 6.28)),
            ));
        }
    }
    // Decorative rubble rocks in the service yard and alleys.
    for _ in 0..18 {
        let x = -12.0 + rng() * 24.0;
        let z = -46.0 - rng() * 4.5;
        map.1.push((
            "rock",
            Transform::from_xyz(x, 0.0, z).with_scale(Vec3::splat(0.4 + rng() * 0.5)),
        ));
    }
    for side in [-1.0_f32, 1.0] {
        for _ in 0..10 {
            let z = -10.0 - rng() * 32.0;
            let x = side * (24.5 + rng() * 0.8);
            map.1.push((
                "rock",
                Transform::from_xyz(x, 0.0, z).with_scale(Vec3::splat(0.35 + rng() * 0.4)),
            ));
        }
    }

    district(&mut map);
    let trunks: Vec<_> = map
        .1
        .iter()
        .filter(|(name, _)| *name == "fir")
        .map(|(_, t)| t.translation)
        .collect();
    for root in trunks {
        map.block("trunk", root + Vec3::Y * 3., vec3(0.22, 6., 0.22), WOOD);
    }
    map
}

#[test]
fn compound_fence_stops_shots_on_iron_but_leaves_gaps() {
    let map = layout();
    for (x, y) in [(-12.2, 1.58), (-12., 1.98)] {
        let hit = map.ray(vec3(x, y, -9.), Vec3::NEG_Z, 2.).unwrap();
        assert_eq!(hit.name, "metal");
        assert!((hit.point.z + 10.).abs() <= 0.05);
    }
    assert!(map.ray(vec3(-12., 1.58, -9.), Vec3::NEG_Z, 2.).is_none());
}

// The shrub asset is a strip spanning x = -2.45 to 0.13 m from its origin.
#[cfg(test)]
fn planter_shrub(center: Vec3, scale: f32, yaw: f32) -> Transform {
    let rotation = Quat::from_rotation_y(yaw);
    Transform::from_translation(center + rotation * (Vec3::X * (1.16 * scale)))
        .with_scale(Vec3::splat(scale))
        .with_rotation(rotation)
}

// =============================================================
//  Decorative pass — rendered only on the client
// =============================================================

#[cfg(feature = "client")]
pub fn decorate(
    commands: &mut ChildSpawnerCommands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    _assets: &AssetServer,
) {
    use std::f32::consts::{FRAC_PI_2, PI};

    // -- Shared geometry (batched by Bevy when mesh + material match) --
    let cube = meshes.add(Cuboid::default());
    let cyl = meshes.add(Cylinder::new(0.5, 1.0));
    let sphere = meshes.add(Sphere::new(0.5).mesh().uv(14, 10));

    // -- Shared palette --
    let mat = |m: &mut Assets<StandardMaterial>, rgb: u32, rough: f32, metal: f32| {
        m.add(StandardMaterial {
            base_color: Color::srgb_u8((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8),
            perceptual_roughness: rough,
            metallic: metal,
            ..default()
        })
    };
    let iron = mat(materials, 0x1a1b1d, 0.55, 0.85);
    let brass = mat(materials, 0xa6822c, 0.42, 0.75);
    let dark_wood = mat(materials, 0x2c1e14, 0.75, 0.0);
    let warm_wood = mat(materials, 0x6a4a32, 0.85, 0.0);
    let shutter_green = mat(materials, 0x2d4432, 0.85, 0.0);
    let shutter_red = mat(materials, 0x6d2a22, 0.85, 0.0);
    let glass = mat(materials, 0x3b5e68, 0.18, 0.1);
    let glass_bright = mat(materials, 0x7a97a0, 0.2, 0.15);
    let frame_stone = mat(materials, 0xdccca6, 0.82, 0.0);
    let plinth_stone = mat(materials, 0x8f7d5e, 0.9, 0.0);
    let flag_red = mat(materials, 0xa0331f, 0.9, 0.0);
    let flag_white = mat(materials, 0xdfd3b2, 0.9, 0.0);
    let flag_navy = mat(materials, 0x1e3a5a, 0.9, 0.0);
    let awning_yellow = mat(materials, 0xb9892a, 0.95, 0.0);
    let awning_red = mat(materials, 0x7a2b22, 0.95, 0.0);
    let awning_green = mat(materials, 0x33573a, 0.95, 0.0);
    let copper_green = mat(materials, 0x5a7a6a, 0.55, 0.45);
    let lamp_glass = materials.add(StandardMaterial {
        emissive: LinearRgba::rgb(12500., 8800., 4500.),
        ..default()
    });
    let bulb = mat(materials, 0xffdb94, 0.2, 0.0);
    let paper_cream = mat(materials, 0xe5dcc0, 0.9, 0.0);

    let spawn = |cmd: &mut ChildSpawnerCommands,
                 mesh: &Handle<Mesh>,
                 mat: &Handle<StandardMaterial>,
                 pos: Vec3,
                 size: Vec3,
                 rot: Quat| {
        cmd.spawn((
            Mesh3d(mesh.clone()),
            MeshMaterial3d(mat.clone()),
            Transform::from_translation(pos)
                .with_rotation(rot)
                .with_scale(size),
        ));
    };

    // =========================================================
    //  Embassy facade — windows, shutters, cornice, frames
    // =========================================================
    // South-facing windows on the second storey (three high windows).
    for cx in [-9.0, -6.0, 6.0, 9.0] {
        // Window reveal frame.
        spawn(
            commands,
            &cube,
            &frame_stone,
            vec3(cx, 4.7, -17.78),
            vec3(1.3, 1.8, 0.1),
            Quat::IDENTITY,
        );
        // Glazing. Sits south of the frame's south face (z = -17.73) so
        // the pane is visible from the street rather than buried in the
        // solid wall slab (face at z = -17.80).
        spawn(
            commands,
            &cube,
            &glass,
            vec3(cx, 4.7, -17.70),
            vec3(1.1, 1.6, 0.04),
            Quat::IDENTITY,
        );
        // Muntin cross, applied on top of the glass.
        spawn(
            commands,
            &cube,
            &dark_wood,
            vec3(cx, 4.7, -17.68),
            vec3(1.1, 0.04, 0.06),
            Quat::IDENTITY,
        );
        spawn(
            commands,
            &cube,
            &dark_wood,
            vec3(cx, 4.7, -17.68),
            vec3(0.04, 1.6, 0.06),
            Quat::IDENTITY,
        );
        // Shutters, left and right. Hinged south of the frame so they
        // project clear of both the frame and the stone wall slab.
        for sign in [-1.0_f32, 1.0] {
            spawn(
                commands,
                &cube,
                &shutter_green,
                vec3(cx + sign * 0.78, 4.7, -17.66),
                vec3(0.38, 1.76, 0.04),
                Quat::IDENTITY,
            );
        }
        // Lower sill, projecting well south of the wall face.
        spawn(
            commands,
            &cube,
            &frame_stone,
            vec3(cx, 3.76, -17.74),
            vec3(1.5, 0.08, 0.2),
            Quat::IDENTITY,
        );
        // Lintel above the window, projecting further than the frame.
        spawn(
            commands,
            &cube,
            &frame_stone,
            vec3(cx, 5.66, -17.72),
            vec3(1.55, 0.14, 0.18),
            Quat::IDENTITY,
        );
        // Keystone centred on the lintel, projecting further again.
        spawn(
            commands,
            &cube,
            &plinth_stone,
            vec3(cx, 5.82, -17.68),
            vec3(0.24, 0.26, 0.22),
            Quat::IDENTITY,
        );
    }

    // ---------------------------------------------------------------
    //  South-facade enrichment: horizontal courses + ground windows
    // ---------------------------------------------------------------
    // The south walls read as two tall flat stone slabs either side of
    // the entrance. A protruding base course, a thin belt between the
    // two storeys and a row of ground-floor windows give them the same
    // grain as the upper storey. Everything sits in the decorate pass
    // so colliders, routes and sightlines stay as they were.
    for sign in [-1.0_f32, 1.0] {
        // Base plinth in the darker limestone.
        spawn(
            commands,
            &cube,
            &plinth_stone,
            vec3(sign * 9.0, 0.32, -17.84),
            vec3(8.0, 0.64, 0.14),
            Quat::IDENTITY,
        );
        // Chamfer strip above the plinth so the top edge reads as a drip.
        // Matches the plinth's 3 cm projection south of the wall face.
        spawn(
            commands,
            &cube,
            &frame_stone,
            vec3(sign * 9.0, 0.68, -17.82),
            vec3(8.0, 0.06, 0.1),
            Quat::IDENTITY,
        );
        // Belt (string) course between the two storeys. Kept clear of
        // the central balcony door opening on the upper wall.
        spawn(
            commands,
            &cube,
            &frame_stone,
            vec3(sign * 8.75, 3.48, -17.84),
            vec3(8.5, 0.14, 0.14),
            Quat::IDENTITY,
        );
        // Thin plinth-coloured capping strip sitting on the belt and
        // projecting a touch further so it reads as a separate course.
        spawn(
            commands,
            &cube,
            &plinth_stone,
            vec3(sign * 8.75, 3.565, -17.81),
            vec3(8.5, 0.05, 0.1),
            Quat::IDENTITY,
        );
    }

    // Ground-floor south windows. Two per side, positioned between the
    // portico columns (cx ±4.5 and ±7.5) so columns never cover them.
    for cx in [-11.0_f32, -6.0, 6.0, 11.0] {
        // Projecting stone sill, matching the upper-window sill.
        spawn(
            commands,
            &cube,
            &frame_stone,
            vec3(cx, 0.94, -17.74),
            vec3(1.5, 0.08, 0.2),
            Quat::IDENTITY,
        );
        // Flat reveal panel (reads as the recessed border).
        spawn(
            commands,
            &cube,
            &frame_stone,
            vec3(cx, 1.78, -17.78),
            vec3(1.2, 1.6, 0.1),
            Quat::IDENTITY,
        );
        // Glazing, south of the frame so the pane is visible from the
        // street rather than buried behind the stone wall slab.
        spawn(
            commands,
            &cube,
            &glass,
            vec3(cx, 1.78, -17.70),
            vec3(1.0, 1.4, 0.04),
            Quat::IDENTITY,
        );
        // Two-over-two muntin cross, applied on top of the glass.
        spawn(
            commands,
            &cube,
            &dark_wood,
            vec3(cx, 1.78, -17.68),
            vec3(1.0, 0.04, 0.06),
            Quat::IDENTITY,
        );
        spawn(
            commands,
            &cube,
            &dark_wood,
            vec3(cx, 1.78, -17.68),
            vec3(0.04, 1.4, 0.06),
            Quat::IDENTITY,
        );
        // Shutters hinged south of the frame so they project clear.
        for sign in [-1.0_f32, 1.0] {
            spawn(
                commands,
                &cube,
                &shutter_green,
                vec3(cx + sign * 0.73, 1.78, -17.66),
                vec3(0.36, 1.56, 0.04),
                Quat::IDENTITY,
            );
        }
        // Lintel + understated keystone, both projecting past the frame.
        spawn(
            commands,
            &cube,
            &frame_stone,
            vec3(cx, 2.66, -17.72),
            vec3(1.5, 0.14, 0.18),
            Quat::IDENTITY,
        );
        spawn(
            commands,
            &cube,
            &plinth_stone,
            vec3(cx, 2.82, -17.68),
            vec3(0.22, 0.24, 0.22),
            Quat::IDENTITY,
        );
    }

    // Entrance architrave — thin jambs sitting just inside the opening
    // edges so they don't overlap the x = ±5 wall-slab seam. Projecting
    // south of the wall face keeps them visible from the portico. The
    // existing cross-beam, plaque and keystone finish the top; anything
    // spanning the opening would collide with them.
    for sign in [-1.0_f32, 1.0] {
        spawn(
            commands,
            &cube,
            &frame_stone,
            vec3(sign * 4.86, 1.4, -17.72),
            vec3(0.24, 2.8, 0.16),
            Quat::IDENTITY,
        );
    }

    // Ground-floor side windows on east and west walls.
    for (sx, sz) in [
        (-13.0, -25.0),
        (-13.0, -32.0),
        (-13.0, -38.0),
        (13.0, -21.0),
        (13.0, -32.0),
        (13.0, -38.0),
    ] {
        let side = f32::signum(sx);
        for (material, y, offset, size) in [
            (&frame_stone, 1.6, 0.22, vec3(0.10, 1.4, 1.0)),
            (&glass, 1.6, 0.28, vec3(0.04, 1.2, 0.8)),
            (&dark_wood, 1.6, 0.307, vec3(0.03, 1.2, 0.04)),
            (&frame_stone, 0.87, 0.27, vec3(0.22, 0.13, 1.14)),
        ] {
            spawn(
                commands,
                &cube,
                material,
                vec3(sx + side * offset, y, sz),
                size,
                Quat::IDENTITY,
            );
        }
    }

    // Upper side elevations overlook the alleys. Keep the floor band
    // above the side-door canopies and below the window sills.
    for side in [-1., 1.] {
        spawn(
            commands,
            &cube,
            &frame_stone,
            vec3(side * 13.23, 3.28, -29.),
            vec3(0.15, 0.15, 22.),
            Quat::IDENTITY,
        );
        for z in [-21., -26.3, -31.7, -37.] {
            for (material, y, offset, size) in [
                (&frame_stone, 4.7, 0.23, vec3(0.14, 1.66, 1.38)),
                (&glass, 4.7, 0.31, vec3(0.04, 1.40, 1.11)),
                (&dark_wood, 4.7, 0.342, vec3(0.035, 1.40, 0.047)),
                (&dark_wood, 4.7, 0.337, vec3(0.031, 0.045, 1.11)),
                (&frame_stone, 3.84, 0.29, vec3(0.24, 0.14, 1.55)),
            ] {
                spawn(
                    commands,
                    &cube,
                    material,
                    vec3(side * (13. + offset), y, z),
                    size,
                    Quat::IDENTITY,
                );
            }
        }
    }

    // Stepped column bases and an inset band on the portico fascia.
    for x in [-7.5, -4.5, -1.5, 1.5, 4.5, 7.5] {
        for (y, height, width) in [(0.12, 0.24, 0.96), (0.32, 0.16, 0.81)] {
            spawn(
                commands,
                &cube,
                &frame_stone,
                vec3(x, y, -16.3),
                vec3(width, height, width),
                Quat::IDENTITY,
            );
        }
    }
    spawn(
        commands,
        &cube,
        &frame_stone,
        vec3(0., 5.13, -14.68),
        vec3(17.9, 0.11, 0.08),
        Quat::IDENTITY,
    );
    // Cornice below the roof slab, wrapping the whole facade.
    for (cx, cz, sx, sz) in [
        (0.0, -17.78, 26.2, 0.3),
        (0.0, -40.22, 26.2, 0.3),
        (-13.22, -29.0, 0.3, 22.4),
        (13.22, -29.0, 0.3, 22.4),
    ] {
        spawn(
            commands,
            &cube,
            &frame_stone,
            vec3(cx, 6.1, cz),
            vec3(sx, 0.2, sz),
            Quat::IDENTITY,
        );
    }
    // Keystone over the main entrance.
    spawn(
        commands,
        &cube,
        &frame_stone,
        vec3(0.0, 3.29, -17.74),
        vec3(0.7, 1.0, 0.18),
        Quat::IDENTITY,
    );
    // Wooden double doors set back into the opening.
    for sign in [-1.0_f32, 1.0] {
        spawn(
            commands,
            &cube,
            &dark_wood,
            vec3(sign * 1.25, 1.4, -18.16),
            vec3(2.4, 2.8, 0.08),
            Quat::IDENTITY,
        );
        spawn(
            commands,
            &sphere,
            &brass,
            vec3(sign * 0.2, 1.4, -18.07),
            vec3(0.14, 0.14, 0.14),
            Quat::IDENTITY,
        );
    }
    // Door knocker ring.
    spawn(
        commands,
        &sphere,
        &brass,
        vec3(0.0, 1.4, -18.05),
        vec3(0.12, 0.12, 0.08),
        Quat::IDENTITY,
    );

    // Portico iron railing between the columns on the balcony.
    for i in 0..13 {
        let x = -3.0 + i as f32 * 0.5;
        spawn(
            commands,
            &cube,
            &iron,
            vec3(x, 3.75, -16.4),
            vec3(0.04, 0.8, 0.04),
            Quat::IDENTITY,
        );
    }
    // Railing top rail across the balcony.
    spawn(
        commands,
        &cube,
        &iron,
        vec3(0.0, 4.14, -16.4),
        vec3(6.2, 0.07, 0.07),
        Quat::IDENTITY,
    );
    // Portico column capitals and bases.
    for cx in [-7.5, -4.5, -1.5, 1.5, 4.5, 7.5] {
        spawn(
            commands,
            &cube,
            &frame_stone,
            vec3(cx, 4.95, -16.3),
            vec3(1.0, 0.25, 1.0),
            Quat::IDENTITY,
        );
        spawn(
            commands,
            &cube,
            &frame_stone,
            vec3(cx, 0.15, -16.3),
            vec3(1.0, 0.3, 1.0),
            Quat::IDENTITY,
        );
    }

    // Flag folds — three coloured bands hanging below the pole top.
    for (y, m) in [(7.65, &flag_red), (7.4, &flag_white), (7.15, &flag_navy)] {
        spawn(
            commands,
            &cube,
            m,
            vec3(-9.9, y, -16.0),
            vec3(2.0, 0.25, 0.05),
            Quat::IDENTITY,
        );
    }
    // Pole finial.
    spawn(
        commands,
        &sphere,
        &brass,
        vec3(-11.0, 8.1, -16.0),
        vec3(0.22, 0.22, 0.22),
        Quat::IDENTITY,
    );

    // Embassy plaque lettering — small raised blocks reading as a crest.
    for (dx, dy, dz) in [
        (-2.5, 0.0, 0.03),
        (-1.5, 0.0, 0.03),
        (-0.5, 0.0, 0.03),
        (0.5, 0.0, 0.03),
        (1.5, 0.0, 0.03),
        (2.5, 0.0, 0.03),
        (0.0, 0.15, 0.03),
        (0.0, -0.15, 0.03),
    ] {
        spawn(
            commands,
            &cube,
            &brass,
            vec3(dx, 3.45 + dy, -17.82 + dz),
            vec3(0.5, 0.12, 0.04),
            Quat::IDENTITY,
        );
    }

    // Decorative finials on the four corner piers.
    for (cx, cz) in [(-20.0, -10.0), (-20.0, -45.0), (20.0, -10.0), (20.0, -45.0)] {
        spawn(
            commands,
            &sphere,
            &brass,
            vec3(cx, 2.3, cz),
            vec3(0.3, 0.3, 0.3),
            Quat::IDENTITY,
        );
    }

    // Gold-leaf scroll above the main gate (linking the pillars).
    spawn(
        commands,
        &cube,
        &iron,
        vec3(0.0, 2.6, -10.0),
        vec3(4.6, 0.3, 0.08),
        Quat::IDENTITY,
    );
    for i in 0..5 {
        let x = -2.0 + i as f32 * 1.0;
        spawn(
            commands,
            &sphere,
            &brass,
            vec3(x, 2.6, -9.96),
            vec3(0.16, 0.16, 0.06),
            Quat::IDENTITY,
        );
    }

    // =========================================================
    //  Townhouse facades — awnings, shutters, window boxes, signs
    // =========================================================
    let townhouses = [
        // (centre-x, left-edge, right-edge, upper-colour, lower-colour, awning)
        (
            -27.0_f32,
            -32.0_f32,
            -22.0_f32,
            &shutter_green,
            &shutter_red,
            &awning_red,
        ),
        (
            -14.0_f32,
            -22.0_f32,
            -6.0_f32,
            &shutter_red,
            &shutter_green,
            &awning_yellow,
        ),
        (
            2.0_f32,
            -6.0_f32,
            10.0_f32,
            &shutter_green,
            &shutter_red,
            &awning_green,
        ),
    ];
    for (cx, left, right, upper_s, lower_s, _awning) in townhouses {
        // Upper-floor window row (two windows per facade).
        let w_count = if (right - left) > 12.0 { 3 } else { 2 };
        for i in 0..w_count {
            let t = (i as f32 + 0.5) / w_count as f32;
            let x = left + t * (right - left);
            // Frame + glass + sill.
            spawn(
                commands,
                &cube,
                &frame_stone,
                vec3(x, 4.1, 11.78),
                vec3(1.1, 1.6, 0.1),
                Quat::IDENTITY,
            );
            spawn(
                commands,
                &cube,
                &glass_bright,
                vec3(x, 4.1, 11.82),
                vec3(0.9, 1.4, 0.04),
                Quat::IDENTITY,
            );
            spawn(
                commands,
                &cube,
                &dark_wood,
                vec3(x, 4.1, 11.8),
                vec3(0.9, 0.04, 0.05),
                Quat::IDENTITY,
            );
            spawn(
                commands,
                &cube,
                &dark_wood,
                vec3(x, 4.1, 11.8),
                vec3(0.04, 1.4, 0.05),
                Quat::IDENTITY,
            );
            // Shutters flanking.
            for sign in [-1.0_f32, 1.0] {
                spawn(
                    commands,
                    &cube,
                    upper_s,
                    vec3(x + sign * 0.65, 4.1, 11.74),
                    vec3(0.34, 1.6, 0.04),
                    Quat::IDENTITY,
                );
            }
            // Flower window box under the sill.
            spawn(
                commands,
                &cube,
                &warm_wood,
                vec3(x, 3.26, 11.68),
                vec3(1.0, 0.18, 0.28),
                Quat::IDENTITY,
            );
            // Three red geranium blooms in the window box.
            for k in 0..3 {
                spawn(
                    commands,
                    &sphere,
                    &flag_red,
                    vec3(x - 0.3 + k as f32 * 0.3, 3.4, 11.66),
                    vec3(0.16, 0.14, 0.16),
                    Quat::IDENTITY,
                );
            }
            // Small cornice bracket above each window.
            spawn(
                commands,
                &cube,
                &frame_stone,
                vec3(x, 4.95, 11.78),
                vec3(1.4, 0.12, 0.18),
                Quat::IDENTITY,
            );
        }
        // Keep the passage clear across the full collision opening.
        if cx != -14.0 {
            let door = if cx < 0. { -28. } else { 1. };
            for side in [-1., 1.] {
                spawn(
                    commands,
                    &cube,
                    &frame_stone,
                    vec3(door + side * 1.09, 1.2, 11.76),
                    vec3(0.18, 2.4, 0.12),
                    Quat::IDENTITY,
                );
            }
            spawn(
                commands,
                &cube,
                &dark_wood,
                vec3(door, 2.5, 11.74),
                vec3(2.4, 0.2, 0.12),
                Quat::IDENTITY,
            );
            // Flanking ground-floor windows.
            for sign in [-1.0_f32, 1.0] {
                let wx = cx + sign * 3.6;
                if wx < left + 0.8 || wx > right - 0.8 {
                    continue;
                }
                spawn(
                    commands,
                    &cube,
                    &frame_stone,
                    vec3(wx, 1.6, 11.78),
                    vec3(1.1, 1.6, 0.1),
                    Quat::IDENTITY,
                );
                spawn(
                    commands,
                    &cube,
                    &glass_bright,
                    vec3(wx, 1.6, 11.82),
                    vec3(0.9, 1.4, 0.04),
                    Quat::IDENTITY,
                );
                spawn(
                    commands,
                    &cube,
                    &dark_wood,
                    vec3(wx, 1.6, 11.8),
                    vec3(0.9, 0.04, 0.05),
                    Quat::IDENTITY,
                );
                spawn(
                    commands,
                    &cube,
                    &dark_wood,
                    vec3(wx, 1.6, 11.8),
                    vec3(0.04, 1.4, 0.05),
                    Quat::IDENTITY,
                );
                for sign2 in [-1.0_f32, 1.0] {
                    spawn(
                        commands,
                        &cube,
                        lower_s,
                        vec3(wx + sign2 * 0.65, 1.6, 11.74),
                        vec3(0.34, 1.6, 0.04),
                        Quat::IDENTITY,
                    );
                }
            }
        }
        // Painted cornice band above the ground floor.
        spawn(
            commands,
            &cube,
            &frame_stone,
            vec3(cx, 2.8, 11.78),
            vec3(right - left - 0.4, 0.2, 0.18),
            Quat::IDENTITY,
        );
        // Downspout at each end of the facade.
        for &x in &[left + 0.3, right - 0.3] {
            spawn(
                commands,
                &cyl,
                &iron,
                vec3(x, 2.6, 11.74),
                vec3(0.12, 5.4, 0.12),
                Quat::IDENTITY,
            );
        }
    }

    // Mount glass on the solid end panels, clear of the café opening.
    for x in [-20.95, -7.] {
        spawn(
            commands,
            &cube,
            &dark_wood,
            vec3(x, 1.4, 11.75),
            vec3(1.7, 1.7, 0.12),
            Quat::IDENTITY,
        );
        spawn(
            commands,
            &cube,
            &glass_bright,
            vec3(x, 1.4, 11.68),
            vec3(1.5, 1.5, 0.04),
            Quat::IDENTITY,
        );
    }
    // Horizontal awning poles.
    spawn(
        commands,
        &cube,
        &dark_wood,
        vec3(-14.0, 2.72, 11.86),
        vec3(16.0, 0.08, 0.1),
        Quat::IDENTITY,
    );
    // Striped awning fabric (red + cream stripes).
    for i in 0..8 {
        let x = -19.0 + i as f32 * 1.4;
        let colour = if i % 2 == 0 {
            &awning_red
        } else {
            &paper_cream
        };
        spawn(
            commands,
            &cube,
            colour,
            vec3(x, 2.65, 10.6),
            vec3(1.3, 0.05, 2.1),
            Quat::from_rotation_x(-0.22),
        );
    }
    // Café sign across the storefront.
    spawn(
        commands,
        &cube,
        &dark_wood,
        vec3(-14.0, 3.0, 11.78),
        vec3(10.0, 0.5, 0.1),
        Quat::IDENTITY,
    );
    for i in 0..9 {
        let x = -18.0 + i as f32 * 1.0;
        spawn(
            commands,
            &cube,
            &brass,
            vec3(x, 3.0, 11.73),
            vec3(0.5, 0.26, 0.04),
            Quat::IDENTITY,
        );
    }
    // Hanging lantern over café entrance.
    spawn(
        commands,
        &cube,
        &iron,
        vec3(-14.0, 2.5, 11.4),
        vec3(0.35, 0.5, 0.35),
        Quat::IDENTITY,
    );
    spawn(
        commands,
        &sphere,
        &lamp_glass,
        vec3(-14.0, 2.4, 11.4),
        vec3(0.3, 0.3, 0.3),
        Quat::IDENTITY,
    );

    // Terrace chairs sit at the ends of the tables. The narrow gaps
    // towards the wall and terrace edge do not have room for seats.
    for cx in [-18.0, -14.0, -10.0] {
        for side in [-1.0, 1.0] {
            spawn(
                commands,
                &cube,
                &warm_wood,
                vec3(cx + side * 0.75, 0.46, 11.6),
                vec3(0.4, 0.06, 0.4),
                Quat::IDENTITY,
            );
            spawn(
                commands,
                &cube,
                &warm_wood,
                vec3(cx + side * 0.92, 0.65, 11.6),
                vec3(0.06, 0.4, 0.4),
                Quat::IDENTITY,
            );
        }
    }

    // Corner shop awning over townhouse D.
    for i in 0..10 {
        let x = 13.35 + i as f32 * 1.7;
        spawn(
            commands,
            &cube,
            &awning_yellow,
            vec3(x, 2.65, 10.9),
            vec3(1.7, 0.05, 1.9),
            Quat::from_rotation_x(-0.22),
        );
    }
    spawn(
        commands,
        &cube,
        &dark_wood,
        vec3(21.0, 3.1, 11.78),
        vec3(17.0, 0.4, 0.1),
        Quat::IDENTITY,
    );

    // Corner-shop checkout and packaged goods. The layout defines the
    // counter and shelf bodies so their visible cover has collision.
    spawn(
        commands,
        &cube,
        &dark_wood,
        vec3(16., 1.1, 16.),
        vec3(4.08, 0.08, 1.28),
        Quat::IDENTITY,
    );
    spawn(
        commands,
        &cube,
        &iron,
        vec3(16.9, 1.27, 16.),
        vec3(0.52, 0.26, 0.38),
        Quat::from_rotation_x(-0.15),
    );
    let packages = [&paper_cream, &awning_red, &awning_yellow, &shutter_green];
    for (shelf, x) in [16., 21., 26.].into_iter().enumerate() {
        for row in 0..3 {
            let y = 0.35 + row as f32 * 0.54;
            spawn(
                commands,
                &cube,
                &dark_wood,
                vec3(x, y, 26.63),
                vec3(3.2, 0.05, 0.16),
                Quat::IDENTITY,
            );
            for item in 0..6 {
                let height = 0.18 + ((item + row) % 3) as f32 * 0.07;
                spawn(
                    commands,
                    &cube,
                    packages[(shelf + row + item) % packages.len()],
                    vec3(x - 1.25 + item as f32 * 0.5, y + 0.025 + height / 2., 26.61),
                    vec3(0.27, height, 0.18),
                    Quat::IDENTITY,
                );
            }
        }
    }

    // =========================================================
    //  Vehicle details (wheels, grilles, mirrors)
    // =========================================================
    let vehicles = [
        // (origin-x, z, half-length, half-width, is_bus)
        (-14.0_f32, 3.4_f32, 2.15_f32, 0.85_f32, false),
        (6.0_f32, 3.2_f32, 2.05_f32, 0.85_f32, false),
        (23.0_f32, 3.4_f32, 0.95_f32, 1.0_f32, false),
        (-30.0_f32, 4.0_f32, 5.0_f32, 1.2_f32, true),
    ];
    for (ox, oz, half, half_width, is_bus) in vehicles {
        let wheel_y = 0.35;
        let axle_set = if is_bus { 3 } else { 2 };
        for a in 0..axle_set {
            let t = if axle_set == 1 {
                0.0
            } else {
                (a as f32 / (axle_set as f32 - 1.0) - 0.5) * (half * 1.5)
            };
            for sign in [-1.0_f32, 1.0] {
                spawn(
                    commands,
                    &cyl,
                    &iron,
                    vec3(ox + t, wheel_y, oz + sign * half_width),
                    vec3(0.7, 0.3, 0.7),
                    Quat::from_rotation_x(FRAC_PI_2),
                );
                spawn(
                    commands,
                    &cyl,
                    &brass,
                    vec3(ox + t, wheel_y, oz + sign * (half_width + 0.15)),
                    vec3(0.3, 0.1, 0.3),
                    Quat::from_rotation_x(FRAC_PI_2),
                );
            }
        }
        // Headlights (front).
        for sign in [-1.0_f32, 1.0] {
            spawn(
                commands,
                &sphere,
                &bulb,
                vec3(ox + half - 0.02, 0.6, oz + sign * 0.6),
                vec3(0.18, 0.18, 0.18),
                Quat::IDENTITY,
            );
        }
        // Rear lights.
        for sign in [-1.0_f32, 1.0] {
            spawn(
                commands,
                &sphere,
                &flag_red,
                vec3(ox - half + 0.02, 0.6, oz + sign * 0.6),
                vec3(0.14, 0.14, 0.14),
                Quat::IDENTITY,
            );
        }
        // Side mirrors.
        for sign in [-1.0_f32, 1.0] {
            let mirror_x = ox + half * 0.6;
            spawn(
                commands,
                &cube,
                &iron,
                vec3(mirror_x, 1.1, oz + sign * (half_width + 0.065)),
                vec3(0.06, 0.04, 0.15),
                Quat::IDENTITY,
            );
            spawn(
                commands,
                &cube,
                &iron,
                vec3(mirror_x, 1.1, oz + sign * (half_width + 0.16)),
                vec3(0.18, 0.1, 0.1),
                Quat::IDENTITY,
            );
        }
    }
    // Sedan and taxi trim follows the existing body and glass dimensions.
    let sedan_paint = mat(materials, 0x303438, 0.38, 0.32);
    let taxi_paint = mat(materials, 0xcf9d34, 0.43, 0.27);
    let silver_trim = mat(materials, 0x777e81, 0.42, 0.65);
    for (x, z, half_length, cabin, paint) in [
        (-14., 3.4, 2.15, 2.4, &sedan_paint),
        (6., 3.2, 2.05, 2.3, &taxi_paint),
    ] {
        let mut trim = |material: &Handle<StandardMaterial>, offset: Vec3, size: Vec3| {
            spawn(
                commands,
                &cube,
                material,
                vec3(x, 0., z) + offset,
                size,
                Quat::IDENTITY,
            );
        };
        trim(paint, vec3(0., 1.396, 0.), vec3(cabin + 0.04, 0.06, 1.64));
        for side in [-1., 1.] {
            trim(
                paint,
                vec3(0., 0.875, side * 0.815),
                vec3(cabin, 0.09, 0.07),
            );
            for pillar in [-1., 0., 1.] {
                trim(
                    paint,
                    vec3(pillar * (cabin / 2. - 0.025), 1.13, side * 0.805),
                    vec3(0.08, 0.48, 0.04),
                );
            }
            trim(
                &iron,
                vec3(0., 0.48, side * 0.854),
                vec3(0.018, 0.68, 0.014),
            );
            for door in [-0.86, 0.31] {
                trim(
                    &silver_trim,
                    vec3(door, 0.72, side * 0.867),
                    vec3(0.19, 0.035, 0.035),
                );
            }
            trim(&iron, vec3(0., 0.22, side * 0.854), vec3(1.75, 0.09, 0.04));
            trim(
                &iron,
                vec3(side * (half_length + 0.025), 0.27, 0.),
                vec3(0.12, 0.18, 1.66),
            );
        }
        trim(
            &iron,
            vec3(half_length + 0.018, 0.59, 0.),
            vec3(0.045, 0.23, 0.74),
        );
        for y in [0.52, 0.59, 0.66] {
            trim(
                &silver_trim,
                vec3(half_length + 0.046, y, 0.),
                vec3(0.02, 0.018, 0.68),
            );
        }
        trim(
            &paper_cream,
            vec3(-half_length - 0.018, 0.56, 0.),
            vec3(0.042, 0.14, 0.32),
        );
        if x > 0. {
            trim(&iron, vec3(0., 1.44, 0.), vec3(0.41, 0.055, 0.62));
            trim(paint, vec3(0., 1.51, 0.), vec3(0.34, 0.13, 0.54));
        }
    }
    // Delivery truck extras.
    for sign in [-1.0_f32, 1.0] {
        spawn(
            commands,
            &cyl,
            &iron,
            vec3(27.2, 0.35, 3.4 + sign * 1.1),
            vec3(0.7, 0.4, 0.7),
            Quat::from_rotation_x(FRAC_PI_2),
        );
    }
    // Truck rear doors + crimson stripe.
    spawn(
        commands,
        &cube,
        &dark_wood,
        vec3(29.9, 1.4, 3.4),
        vec3(0.08, 2.4, 1.9),
        Quat::IDENTITY,
    );
    spawn(
        commands,
        &cube,
        &flag_red,
        vec3(27.2, 1.2, 4.52),
        vec3(5.4, 0.3, 0.02),
        Quat::IDENTITY,
    );

    // =========================================================
    //  Street furniture ornaments
    // =========================================================
    // Lamp post arms and lanterns.
    for (cx, cz) in [
        (-36.0_f32, -7.0_f32),
        (-6.0, -7.0),
        (18.0, -7.0),
        (-24.0, 11.5),
        (0.0, 11.5),
        (24.0, 11.5),
    ] {
        // Decorative base.
        spawn(
            commands,
            &cube,
            &iron,
            vec3(cx, 0.35, cz),
            vec3(0.35, 0.7, 0.35),
            Quat::IDENTITY,
        );
        // Horizontal arm.
        let arm_dz = if cz < 0.0 { 0.6 } else { -0.6 };
        spawn(
            commands,
            &cube,
            &iron,
            vec3(cx, 5.1, cz + arm_dz),
            vec3(0.07, 0.07, arm_dz.abs() * 2.0),
            Quat::IDENTITY,
        );
        // Lantern housing + bulb.
        spawn(
            commands,
            &cube,
            &iron,
            vec3(cx, 4.9, cz + arm_dz * 1.4),
            vec3(0.3, 0.4, 0.3),
            Quat::IDENTITY,
        );
        spawn(
            commands,
            &sphere,
            &lamp_glass,
            vec3(cx, 4.75, cz + arm_dz * 1.4),
            vec3(0.24, 0.24, 0.24),
            Quat::IDENTITY,
        );
        // Decorative scroll on the arm.
        spawn(
            commands,
            &cube,
            &iron,
            vec3(cx, 5.0, cz + arm_dz * 0.6),
            vec3(0.06, 0.3, 0.06),
            Quat::IDENTITY,
        );
        // Flag bracket catching the street signage.
        if cz < 0.0 {
            spawn(
                commands,
                &cube,
                &paper_cream,
                vec3(cx, 3.6, cz),
                vec3(0.9, 0.3, 0.04),
                Quat::IDENTITY,
            );
        }
    }

    // The map block is the bench base. Seat and backrest sit above it.
    for cx in [-20.0, 14.0, 28.0] {
        spawn(
            commands,
            &cube,
            &warm_wood,
            vec3(cx, 0.54, 11.5),
            vec3(2.24, 0.08, 0.45),
            Quat::IDENTITY,
        );
        spawn(
            commands,
            &cube,
            &warm_wood,
            vec3(cx, 0.79, 11.69),
            vec3(2.24, 0.42, 0.06),
            Quat::IDENTITY,
        );
    }

    // Trash bin lids + reflective stripe.
    for &(cx, cz) in &[
        (-10.0_f32, -6.5_f32),
        (12.0, -6.5),
        (-16.0, 11.3),
        (20.0, 11.3),
    ] {
        spawn(
            commands,
            &cube,
            &iron,
            vec3(cx, 0.82, cz),
            vec3(0.58, 0.08, 0.58),
            Quat::IDENTITY,
        );
        spawn(
            commands,
            &cube,
            &paper_cream,
            vec3(cx, 0.4, cz + 0.26),
            vec3(0.42, 0.1, 0.02),
            Quat::IDENTITY,
        );
    }

    // Keep panes 5 mm clear of the 0.45 m half-width shell and the sign 5 mm beyond the glass.
    for sign in [-1.0_f32, 1.0] {
        spawn(
            commands,
            &cube,
            &glass_bright,
            vec3(-32.0 + sign * 0.465, 1.2, -7.0),
            vec3(0.02, 1.8, 0.78),
            Quat::IDENTITY,
        );
    }
    spawn(
        commands,
        &cube,
        &glass_bright,
        vec3(-32.0, 1.2, -6.535),
        vec3(0.76, 1.8, 0.02),
        Quat::IDENTITY,
    );
    spawn(
        commands,
        &cube,
        &paper_cream,
        vec3(-32.0, 2.0, -6.515),
        vec3(0.8, 0.22, 0.01),
        Quat::IDENTITY,
    );

    // Kiosk magazines + decorative trim.
    for i in 0..4 {
        spawn(
            commands,
            &cube,
            &paper_cream,
            vec3(31.0 + i as f32 * 0.25, 1.6, -7.1),
            vec3(0.22, 0.3, 0.02),
            Quat::IDENTITY,
        );
    }
    spawn(
        commands,
        &cube,
        &brass,
        vec3(32.0, 2.038, -6.0),
        vec3(2.17, 0.08, 2.17),
        Quat::IDENTITY,
    );

    // Soil bed under the street planters’ flowering shrubs.
    for (cx, cz) in [
        (-35.0_f32, 11.3_f32),
        (-20.0, -6.5),
        (-2.0, 11.3),
        (10.0, 11.3),
        (26.0, -6.5),
        (36.0, 11.3),
    ] {
        spawn(
            commands,
            &cube,
            &dark_wood,
            vec3(cx, 0.62, cz),
            vec3(1.4, 0.08, 1.4),
            Quat::IDENTITY,
        );
    }

    // =========================================================
    //  Outer district facades — recessed window frames + muntins
    // =========================================================
    // Give the outer townhouse blocks a stone base and a floor band.
    // Split the long runs at the covered passage to leave its trim clear.
    for (side, passage) in PASSAGES {
        for (face, outward) in [(30., -side), (40., side)] {
            let x = side * face;
            for (start, end) in [(-48., passage - 2.65), (passage + 2.65, -10.)] {
                let z = (start + end) / 2.;
                for (y, height, depth) in [(0.35, 0.7, 0.16), (3.95, 0.16, 0.13)] {
                    spawn(
                        commands,
                        &cube,
                        &frame_stone,
                        vec3(x + outward * 0.045, y, z),
                        vec3(depth, height, end - start),
                        Quat::IDENTITY,
                    );
                }
            }
            // Small shuttered service windows on the lower floor.
            for z in [-14., -20., -33., -39., -45.] {
                if (z - passage).abs() < 3.5 {
                    continue;
                }
                spawn(
                    commands,
                    &cube,
                    &frame_stone,
                    vec3(x + outward * 0.05, 2.25, z),
                    vec3(0.16, 1.15, 1.2),
                    Quat::IDENTITY,
                );
                spawn(
                    commands,
                    &cube,
                    &shutter_green,
                    vec3(x + outward * 0.135, 2.25, z),
                    vec3(0.035, 0.93, 0.98),
                    Quat::IDENTITY,
                );
                for y in [2.02, 2.25, 2.48] {
                    spawn(
                        commands,
                        &cube,
                        &dark_wood,
                        vec3(x + outward * 0.16, y, z),
                        vec3(0.025, 0.04, 0.94),
                        Quat::IDENTITY,
                    );
                }
            }
        }
        // End elevations carry the same stone courses and upper windows.
        for (end, outward) in [(-10., 1.), (-48., -1.)] {
            for (y, height, depth) in [(0.35, 0.7, 0.16), (3.95, 0.16, 0.13)] {
                spawn(
                    commands,
                    &cube,
                    &frame_stone,
                    vec3(side * 35., y, end + outward * 0.045),
                    vec3(10., height, depth),
                    Quat::IDENTITY,
                );
            }
            for x in [32.4, 35., 37.6].map(|x| side * x) {
                for (material, y, offset, size) in [
                    (&frame_stone, 5.7, 0.05, vec3(1.38, 1.78, 0.16)),
                    (&glass_bright, 5.7, 0.14, vec3(1.12, 1.51, 0.035)),
                    (&dark_wood, 5.7, 0.17, vec3(0.045, 1.51, 0.03)),
                    (&dark_wood, 5.7, 0.166, vec3(1.12, 0.045, 0.023)),
                    (&frame_stone, 4.8, 0.11, vec3(1.57, 0.16, 0.27)),
                ] {
                    spawn(
                        commands,
                        &cube,
                        material,
                        vec3(x, y, end + outward * offset),
                        size,
                        Quat::IDENTITY,
                    );
                }
            }
        }
    }

    // Set the crown ends into the lintel without protruding below it.
    for (side, z) in PASSAGES {
        for edge in [29.9, 40.1] {
            for i in 0..15 {
                let angle = (i as f32 - 7.) * 0.095;
                let pos = vec3(
                    side * edge,
                    1.10 + 3.16 * angle.cos(),
                    z + 3.16 * angle.sin(),
                );
                spawn(
                    commands,
                    &cube,
                    if i == 7 { &paper_cream } else { &frame_stone },
                    pos,
                    vec3(0.29, 0.33, 0.285),
                    Quat::from_rotation_x(angle),
                );
            }
        }
    }
    // Each outer townhouse facade carries a run of nine tall windows.
    // The layout code drops them as thin glass slabs; wrap each one in
    // a stone reveal (lintel, jambs, sill) and a dark muntin cross so
    // they read as inset windows instead of flat gray panels.
    for side in [-1.0_f32, 1.0] {
        for &edge in &[29.9_f32, 40.1_f32] {
            let xw = side * edge;
            // Outward normal: inner edge (29.9) faces the alley; outer
            // edge (40.1) faces the far street.
            let outward = if edge < 35.0 { -side } else { side };
            for i in 0..9 {
                let z = -13.0 - 4.0 * i as f32;
                // Top lintel.
                spawn(
                    commands,
                    &cube,
                    &frame_stone,
                    vec3(xw, 6.68, z),
                    vec3(0.2, 0.18, 1.7),
                    Quat::IDENTITY,
                );
                // Protruding sill below the opening.
                spawn(
                    commands,
                    &cube,
                    &frame_stone,
                    vec3(xw + outward * 0.04, 4.72, z),
                    vec3(0.26, 0.16, 1.85),
                    Quat::IDENTITY,
                );
                // Side jambs framing the glass.
                for sign in [-1.0_f32, 1.0] {
                    spawn(
                        commands,
                        &cube,
                        &frame_stone,
                        vec3(xw, 5.7, z + sign * 0.78),
                        vec3(0.2, 1.8, 0.12),
                        Quat::IDENTITY,
                    );
                }
                // Muntin cross — sits just outside the glass on the
                // visible face so the window reads as two-over-two.
                let mx = xw + outward * 0.07;
                spawn(
                    commands,
                    &cube,
                    &dark_wood,
                    vec3(mx, 5.7, z),
                    vec3(0.03, 1.8, 0.04),
                    Quat::IDENTITY,
                );
                spawn(
                    commands,
                    &cube,
                    &dark_wood,
                    vec3(mx, 5.7, z),
                    vec3(0.03, 0.04, 1.4),
                    Quat::IDENTITY,
                );
            }
        }
    }

    // =========================================================
    //  Alley details — scaffolding, cables, utility boxes
    // =========================================================
    // Telephone cables run along the inner townhouse walls. Brackets
    // secure both ends and span from the cable to the masonry face.
    for side in [-1.0_f32, 1.0] {
        for y in [4.2, 4.4] {
            spawn(
                commands,
                &cube,
                &iron,
                vec3(side * 29.7, y, -22.0),
                vec3(0.04, 0.04, 20.0),
                Quat::IDENTITY,
            );
            for z in [-32.0, -12.0] {
                spawn(
                    commands,
                    &cube,
                    &iron,
                    vec3(side * 29.86, y, z),
                    vec3(0.36, 0.07, 0.08),
                    Quat::IDENTITY,
                );
            }
        }
    }
    // Utility boxes at the embassy perimeter corners.
    for (cx, cz) in [(-19.2, -13.0), (19.2, -13.0)] {
        spawn(
            commands,
            &cube,
            &iron,
            vec3(cx, 0.7, cz),
            vec3(0.5, 1.4, 0.3),
            Quat::IDENTITY,
        );
        spawn(
            commands,
            &cube,
            &flag_red,
            vec3(cx, 1.3, cz - 0.16),
            vec3(0.3, 0.2, 0.02),
            Quat::IDENTITY,
        );
    }

    // =========================================================
    //  Rear service courtyard — generator pipes, barrels, crates
    // =========================================================
    // Generator service panel faces the opening. The exhaust rises from
    // the cabinet through a roof flashing plate.
    spawn(
        commands,
        &cube,
        &iron,
        vec3(-5.6, 0.75, -47.99),
        vec3(1.54, 0.87, 0.04),
        Quat::IDENTITY,
    );
    for row in 0..5 {
        spawn(
            commands,
            &cube,
            &frame_stone,
            vec3(-5.91, 0.49 + row as f32 * 0.115, -47.959),
            vec3(0.7, 0.035, 0.025),
            Quat::IDENTITY,
        );
    }
    for (x, material) in [(-5.4, &lamp_glass), (-5.18, &flag_red)] {
        spawn(
            commands,
            &sphere,
            material,
            vec3(x, 0.94, -47.955),
            vec3(0.09, 0.09, 0.07),
            Quat::IDENTITY,
        );
    }
    spawn(
        commands,
        &cube,
        &iron,
        vec3(-5.15, 2.34, -48.8),
        vec3(0.46, 0.06, 0.46),
        Quat::IDENTITY,
    );
    spawn(
        commands,
        &cyl,
        &iron,
        vec3(-5.15, 2.12, -48.8),
        vec3(0.22, 1.72, 0.22),
        Quat::IDENTITY,
    );
    // Oil drums.
    for i in 0..4 {
        spawn(
            commands,
            &cyl,
            &iron,
            vec3(
                4.5 + (i % 2) as f32 * 0.9,
                0.45,
                -46.0 + (i / 2) as f32 * 0.9,
            ),
            vec3(0.5, 0.9, 0.5),
            Quat::IDENTITY,
        );
        spawn(
            commands,
            &cube,
            &flag_white,
            vec3(
                4.5 + (i % 2) as f32 * 0.9,
                0.5,
                -45.75 + (i / 2) as f32 * 0.9,
            ),
            vec3(0.4, 0.14, 0.02),
            Quat::IDENTITY,
        );
    }
    // Loading dock bumpers.
    for cx in [-3.0, 0.0, 3.0] {
        spawn(
            commands,
            &cube,
            &dark_wood,
            vec3(cx, 0.7, -46.8),
            vec3(0.4, 0.4, 0.2),
            Quat::IDENTITY,
        );
    }

    // =========================================================
    //  Interior detailing inside the embassy hall
    // =========================================================
    // Pendant fixtures flank the bridge. Lower lights fill the covered gallery.
    for side in [-1., 1.] {
        let x = side * 5.4;
        for (z, y, power) in [
            (-22.8, 4.55, 780000.),
            (-29., 2.85, 580000.),
            (-35., 2.85, 310000.),
        ] {
            commands.spawn((
                PointLight {
                    color: Color::srgb(1., 0.86, 0.68),
                    intensity: power,
                    range: 9.,
                    radius: 0.32,
                    shadows_enabled: false,
                    ..default()
                },
                Transform::from_xyz(x, y, z),
            ));
            let height = if y > 3. { 6.2 - y } else { 3.2 - y };
            spawn(
                commands,
                &cyl,
                &brass,
                vec3(x, y + height / 2., z),
                vec3(0.055, height, 0.055),
                Quat::IDENTITY,
            );
            spawn(
                commands,
                &cyl,
                &brass,
                vec3(x, y + 0.07, z),
                vec3(0.65, 0.09, 0.65),
                Quat::IDENTITY,
            );
            spawn(
                commands,
                &sphere,
                &lamp_glass,
                vec3(x, y, z),
                vec3(0.56, 0.24, 0.56),
                Quat::IDENTITY,
            );
        }
        for (y, h, d, m) in [
            (0.45, 0.9, 0.06, &dark_wood),
            (0.92, 0.045, 0.1, &brass),
            (0.08, 0.16, 0.12, &iron),
            (2.53, 0.14, 0.12, &dark_wood),
        ] {
            spawn(
                commands,
                &cube,
                m,
                vec3(side * 7.4, y, -31.85 + d / 2.),
                vec3(10.8, h, d),
                Quat::IDENTITY,
            );
        }
        for i in 0..10 {
            spawn(
                commands,
                &cube,
                &dark_wood,
                vec3(side * (2.08 + i as f32 * 1.16), 0.48, -31.77),
                vec3(0.07, 0.8, 0.045),
                Quat::IDENTITY,
            );
        }
    }
    // Reception counter top ledger + desk lamp.
    spawn(
        commands,
        &cube,
        &paper_cream,
        vec3(-1.5, 0.86, -34.0),
        vec3(0.8, 0.02, 0.4),
        Quat::IDENTITY,
    );
    spawn(
        commands,
        &sphere,
        &lamp_glass,
        vec3(1.6, 1.05, -34.2),
        vec3(0.2, 0.25, 0.2),
        Quat::IDENTITY,
    );
    spawn(
        commands,
        &cube,
        &dark_wood,
        vec3(1.6, 0.9, -34.2),
        vec3(0.08, 0.3, 0.08),
        Quat::IDENTITY,
    );
    // Frame the office doorway without covering its opening.
    for side in [-1., 1.] {
        spawn(
            commands,
            &cube,
            &dark_wood,
            vec3(side * 2.1, 1.15, -31.74),
            vec3(0.2, 2.3, 0.12),
            Quat::IDENTITY,
        );
    }
    spawn(
        commands,
        &cube,
        &dark_wood,
        vec3(0., 2.39, -31.74),
        vec3(4.4, 0.18, 0.12),
        Quat::IDENTITY,
    );
    // Flag on a stand inside the entrance hall.
    spawn(
        commands,
        &cube,
        &iron,
        vec3(-5.5, 1.5, -22.0),
        vec3(0.08, 3.0, 0.08),
        Quat::IDENTITY,
    );
    spawn(
        commands,
        &cube,
        &flag_red,
        vec3(-4.6, 2.5, -22.0),
        vec3(1.6, 0.9, 0.04),
        Quat::IDENTITY,
    );

    // A woven runner with thin bands and lozenges along its edges.
    for (i, (width, length, m)) in [
        (4., 10., &dark_wood),
        (3.92, 9.92, &paper_cream),
        (3.84, 9.84, &flag_red),
        (3.42, 9.42, &paper_cream),
        (3.36, 9.36, &flag_red),
    ]
    .into_iter()
    .enumerate()
    {
        spawn(
            commands,
            &cube,
            m,
            vec3(0., 0.016 + i as f32 * 0.003, -24.),
            vec3(width, 0.006, length),
            Quat::IDENTITY,
        );
    }
    for side in [-1., 1.] {
        for i in 0..24 {
            spawn(
                commands,
                &cube,
                &paper_cream,
                vec3(side * 1.815, 0.027, -19.4 - i as f32 * 0.4),
                vec3(0.09, 0.004, 0.09),
                Quat::from_rotation_y(PI / 4.),
            );
        }
    }

    // =========================================================
    //  Rooftop details — chimneys, antennas, vents
    // =========================================================
    for (cx, cz) in [
        (-28.0_f32, 26.0_f32),
        (-7.0, 26.0),
        (6.0, 26.0),
        (26.0, 26.0),
    ] {
        spawn(
            commands,
            &cube,
            &iron,
            vec3(cx, 5.9, cz),
            vec3(0.7, 1.0, 0.7),
            Quat::IDENTITY,
        );
        spawn(
            commands,
            &cyl,
            &iron,
            vec3(cx, 6.5, cz),
            vec3(0.3, 0.6, 0.3),
            Quat::IDENTITY,
        );
    }
    // Rusty TV antenna on townhouse C.
    spawn(
        commands,
        &cube,
        &iron,
        vec3(2.0, 6.5, 22.0),
        vec3(0.06, 2.8, 0.06),
        Quat::IDENTITY,
    );
    for i in 0..4 {
        spawn(
            commands,
            &cube,
            &iron,
            vec3(2.0, 7.0 + i as f32 * 0.3, 22.0),
            vec3(1.0 - i as f32 * 0.14, 0.04, 0.04),
            Quat::IDENTITY,
        );
    }
    // AC unit on corner shop roof.
    spawn(
        commands,
        &cube,
        &iron,
        vec3(26.0, 4.2, 18.0),
        vec3(1.4, 1.0, 1.0),
        Quat::IDENTITY,
    );
    spawn(
        commands,
        &cube,
        &copper_green,
        vec3(26.0, 4.7, 18.5),
        vec3(1.2, 0.1, 0.1),
        Quat::IDENTITY,
    );

    // =========================================================
    //  Mezzanine balustrade (second-floor edge railings)
    // =========================================================
    // South edge of the mezzanine (facing into the atrium void).
    for i in 0..21 {
        let x = -10.0 + i as f32 * 1.0;
        if x.abs() < 1.6 || (x + 9.).abs() < 1. {
            continue;
        }
        spawn(
            commands,
            &cube,
            &iron,
            vec3(x, 3.75, -26.0),
            vec3(0.04, 0.8, 0.04),
            Quat::IDENTITY,
        );
    }
    for (x, width) in [(-5., 6.), (6., 8.)] {
        spawn(
            commands,
            &cube,
            &dark_wood,
            vec3(x, 4.15, -26.),
            vec3(width, 0.08, 0.1),
            Quat::IDENTITY,
        );
    }
    // Railing along the ramp.
    for i in 0..9 {
        let t = i as f32 / 8.0;
        let z = -19.7 - t * 6.5;
        let y = 0.2 + t * 3.3;
        spawn(
            commands,
            &cube,
            &iron,
            vec3(-8.0, y + 0.5, z),
            vec3(0.04, 1.0, 0.04),
            Quat::IDENTITY,
        );
    }
}
