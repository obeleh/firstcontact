//! Built-in offline Level Editor for laying out geometry, placing assets and
//! spawn points, saving/reopening `#34` `.map.json` files, and instant
//! playtesting inside First Contact (Issue #27).

#[path = "design.rs"]
pub(super) mod design;

use super::{Controls, browser, hud_style, scene, settings};
use crate::client::hud_style::Button;
use crate::net;
#[cfg(test)]
use crate::sim::Level;
#[cfg(test)]
use crate::sim::maps::{MapFile, SolidData, SpawnData};
use crate::sim::{Player, Range};
use bevy::prelude::*;
use std::io;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditorAction {
    PlaceWall,
    PlaceBrick,
    PlaceWood,
    PlaceMetal,
    PlaceStair,
    PlacePlatform,
    PlacePine,
    PlaceShrub,
    PlaceCamoNet,
    PlaceCar,
    PlaceTank,
    SetSpawn,
    Undo,
    Save,
    Reload,
    Playtest,
}

impl EditorAction {
    pub fn label(self) -> &'static str {
        match self {
            Self::PlaceWall => "+ Wall",
            Self::PlaceBrick => "+ Brick",
            Self::PlaceWood => "+ Wood",
            Self::PlaceMetal => "+ Metal",
            Self::PlaceStair => "+ Stair",
            Self::PlacePlatform => "+ Platform",
            Self::PlacePine => "+ Pine",
            Self::PlaceShrub => "+ Shrub",
            Self::PlaceCamoNet => "+ Camo Net",
            Self::PlaceCar => "+ Car",
            Self::PlaceTank => "+ Tank",
            Self::SetSpawn => "Set Spawn",
            Self::Undo => "Undo",
            Self::Save => "Save .map.json",
            Self::Reload => "Reload",
            Self::Playtest => "Playtest (F6)",
        }
    }
}

pub use crate::net::editing::EditorSession;

#[derive(Resource, Default)]
pub(super) struct LevelEditor {
    pub open: bool,
    pub designing: bool,
    pub annotate: bool,
    pub session: Option<EditorSession>,
    pub feedback: String,
}

#[derive(Component)]
pub(super) struct Root;

#[derive(Component)]
pub(super) struct StatusText;

#[derive(Component)]
pub(super) struct FeedbackText;

#[derive(Component)]
pub(super) struct EditorBtn(EditorAction);

pub(super) fn setup(mut commands: Commands) {
    let btn = |action: EditorAction, accent: Color| {
        (
            Button,
            EditorBtn(action),
            Node {
                padding: UiRect::axes(px(10), px(6)),
                border: UiRect::all(px(1.5)),
                ..default()
            },
            BackgroundColor(Color::srgba(0.08, 0.11, 0.10, 0.96)),
            BorderColor::all(accent),
            children![(
                Text::new(action.label()),
                TextFont {
                    font_size: FontSize::Px(12.),
                    ..default()
                },
                TextColor(Color::WHITE),
            )],
        )
    };

    let amber = scene::color(0xffae53);
    let green = Color::srgb(0.55, 0.85, 0.55);
    let cyan = Color::srgb(0.45, 0.78, 0.92);

    commands
        .spawn((
            Root,
            GlobalZIndex(46),
            Node {
                position_type: PositionType::Absolute,
                top: px(76),
                left: percent(50.),
                margin: UiRect::left(px(-310)),
                width: px(620),
                padding: UiRect::all(px(14)),
                flex_direction: FlexDirection::Column,
                row_gap: px(9),
                display: Display::None,
                ..default()
            },
            BackgroundColor(Color::srgba(0.02, 0.035, 0.03, 0.94)),
            hud_style::panel_outline(hud_style::BORDER_NORMAL),
        ))
        .with_children(|root| {
            root.spawn((
                Text::new(
                    "LEVEL EDITOR (OFFLINE) — Place geometry, assets & spawns, then F6 to Playtest",
                ),
                TextFont {
                    font_size: FontSize::Px(14.),
                    ..default()
                },
                TextColor(amber),
            ));
            root.spawn((
                StatusText,
                Text::new(""),
                TextFont {
                    font_size: FontSize::Px(12.),
                    ..default()
                },
                TextColor(Color::WHITE),
            ));

            // Row 1: Solid geometry
            root.spawn(Node {
                column_gap: px(6),
                ..default()
            })
            .with_children(|row| {
                row.spawn(btn(EditorAction::PlaceWall, hud_style::BORDER_NORMAL));
                row.spawn(btn(EditorAction::PlaceBrick, hud_style::BORDER_NORMAL));
                row.spawn(btn(EditorAction::PlaceWood, hud_style::BORDER_NORMAL));
                row.spawn(btn(EditorAction::PlaceMetal, hud_style::BORDER_NORMAL));
                row.spawn(btn(EditorAction::PlaceStair, hud_style::BORDER_NORMAL));
                row.spawn(btn(EditorAction::PlacePlatform, hud_style::BORDER_NORMAL));
            });

            // Row 2: Foliage, camouflage nets, and static vehicles
            root.spawn(Node {
                column_gap: px(6),
                ..default()
            })
            .with_children(|row| {
                row.spawn(btn(EditorAction::PlacePine, green));
                row.spawn(btn(EditorAction::PlaceShrub, green));
                row.spawn(btn(EditorAction::PlaceCamoNet, green));
                row.spawn(btn(EditorAction::PlaceCar, cyan));
                row.spawn(btn(EditorAction::PlaceTank, cyan));
                row.spawn(btn(EditorAction::SetSpawn, amber));
            });

            // Row 3: Undo, Save, Reload, Playtest
            root.spawn(Node {
                column_gap: px(8),
                ..default()
            })
            .with_children(|row| {
                row.spawn(btn(EditorAction::Undo, hud_style::BORDER_NORMAL));
                row.spawn(btn(EditorAction::Save, amber));
                row.spawn(btn(EditorAction::Reload, cyan));
                row.spawn(btn(EditorAction::Playtest, green));
            });

            root.spawn((
                FeedbackText,
                Text::new(
                    "Places 4 m ahead of your aim on the ground. Save writes schema v2 .map.json.",
                ),
                TextFont {
                    font_size: FontSize::Px(12.),
                    ..default()
                },
                TextColor(amber),
            ));
        });
}

#[allow(clippy::too_many_arguments)]
pub(super) fn update(
    mut state: ResMut<LevelEditor>,
    link: Option<Res<net::Client>>,
    mut map: ResMut<Range>,
    player: Res<Player>,
    prefs: Res<settings::Settings>,
    browser: Res<browser::Browser>,
    controls: Res<Controls>,
    keys: Res<ButtonInput<KeyCode>>,
    mut root_q: Query<&mut Node, With<Root>>,
    mut status_q: Query<&mut Text, (With<StatusText>, Without<FeedbackText>)>,
    mut feedback_q: Query<&mut Text, (With<FeedbackText>, Without<StatusText>)>,
    interactions: Query<&EditorBtn, Added<hud_style::Pressed>>,
) {
    if state.designing || keys.just_pressed(KeyCode::F7) {
        if let Ok(mut node) = root_q.single_mut() {
            node.display = Display::None;
        }
        return;
    }
    let occluded = link.is_some()
        || prefs.open
        || browser.open
        || controls.feedback
        || controls.draft.is_some();

    if occluded {
        state.open = false;
    } else if keys.just_pressed(KeyCode::F6) {
        state.open = !state.open;
        if state.open && state.session.as_ref().is_none_or(|s| s.level != map.3) {
            let level = map.3;
            let path = crate::sim::maps::path(level);
            match EditorSession::open(level, path.clone()) {
                Ok(sess) => {
                    state.feedback = format!("Opened {}", path.display());
                    state.session = Some(sess);
                }
                Err(e) => {
                    state.feedback = format!("Cannot open {}: {e}", path.display());
                }
            }
        }
    } else if state.open && keys.just_pressed(KeyCode::Escape) {
        state.open = false;
    }

    if let Ok(mut node) = root_q.single_mut() {
        node.display = if state.open {
            Display::Flex
        } else {
            Display::None
        };
    }
    if !state.open {
        return;
    }

    let aim_dir = (player.rot() * Vec3::NEG_Z).normalize_or(Vec3::NEG_Z);
    let place_pos = map
        .ray(player.eye(), aim_dir, 14.0)
        .map(|h| h.point)
        .unwrap_or_else(|| {
            let ahead = player.feet + (aim_dir.with_y(0.).normalize_or(Vec3::NEG_Z)) * 4.5;
            let gy = map
                .surface_height(ahead.x, ahead.z)
                .unwrap_or(player.feet.y);
            Vec3::new(ahead.x, gy, ahead.z)
        });

    for EditorBtn(action) in &interactions {
        if *action == EditorAction::Playtest {
            state.open = false;
            continue;
        }
        let state = &mut *state;
        let Some(sess) = state.session.as_mut() else {
            state.feedback = "No map file loaded.".into();
            continue;
        };
        // F6 appends directly and cannot maintain F7's layer overrides.
        if !matches!(action, EditorAction::Save | EditorAction::Reload)
            && net::editing::layer_names(&sess.file).len() > 1
        {
            state.feedback = "Use F7 to edit a layered map.".into();
            continue;
        }
        let yaw = player.yaw;
        let res: io::Result<Option<Range>> = match action {
            EditorAction::PlaceWall => sess
                .place_solid("wall", place_pos, vec3(3.0, 2.4, 0.4), yaw, 0x958c76)
                .map(Some),
            EditorAction::PlaceBrick => sess
                .place_solid("brick", place_pos, vec3(3.0, 2.4, 0.45), yaw, 0x8f5646)
                .map(Some),
            EditorAction::PlaceWood => sess
                .place_solid("wood", place_pos, vec3(2.4, 1.5, 0.3), yaw, 0x7c5a3d)
                .map(Some),
            EditorAction::PlaceMetal => sess
                .place_solid("metal", place_pos, vec3(2.0, 1.4, 0.25), yaw, 0x5e656b)
                .map(Some),
            EditorAction::PlaceStair => sess
                .place_solid("stair", place_pos, vec3(2.4, 0.45, 1.4), yaw, 0x8b887e)
                .map(Some),
            EditorAction::PlacePlatform => sess
                .place_solid("platform", place_pos, vec3(4.0, 0.35, 4.0), yaw, 0x7d8080)
                .map(Some),
            EditorAction::PlacePine => sess.place_scenery("pine", place_pos, yaw).map(Some),
            EditorAction::PlaceShrub => sess.place_scenery("shrub", place_pos, yaw).map(Some),
            EditorAction::PlaceCamoNet => sess.place_scenery("camo_net", place_pos, yaw).map(Some),
            EditorAction::PlaceCar => sess.place_scenery("car", place_pos, yaw).map(Some),
            EditorAction::PlaceTank => sess.place_scenery("tank", place_pos, yaw).map(Some),
            EditorAction::SetSpawn => sess.set_spawn(place_pos, yaw).map(Some),
            EditorAction::Undo => sess.undo(),
            EditorAction::Save => {
                let path = sess.path.clone();
                match sess.save_to(&path) {
                    Ok(rev) => {
                        state.feedback = format!(
                            "Saved {} (rev {:02x}{:02x}{:02x}{:02x})",
                            path.display(),
                            rev[0],
                            rev[1],
                            rev[2],
                            rev[3]
                        );
                        Ok(None)
                    }
                    Err(e) => Err(e),
                }
            }
            EditorAction::Reload => {
                let level = sess.level;
                let path = sess.path.clone();
                EditorSession::open(level, path).and_then(|reopened| {
                    let built = reopened.file.to_range(level)?;
                    *sess = reopened;
                    Ok(Some(built))
                })
            }
            EditorAction::Playtest => Ok(None),
        };
        match res {
            Ok(Some(mut built)) => {
                net::editing::stamp(&mut built, &sess.file);
                *map = built;
                state.feedback = format!("Applied {} — press F6 to playtest.", action.label());
            }
            Ok(None) => {}
            Err(e) => {
                state.feedback = format!("Rejected: {e}");
            }
        }
    }

    if let (Ok(mut st), Some(sess)) = (status_q.single_mut(), state.session.as_ref()) {
        st.0 = sess.summary();
    }
    if let Ok(mut fb) = feedback_q.single_mut()
        && !state.feedback.is_empty()
    {
        fb.0 = state.feedback.clone();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn level_editor_places_geometry_assets_and_spawns_saves_reopens_and_matches_shared_collision() {
        let dir = std::env::temp_dir().join(format!("fc-editor-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let save_path = dir.join("castle.map.json");

        let base = MapFile {
            schema: crate::sim::maps::SCHEMA,
            id: "castle".into(),
            spawns: vec![
                SpawnData {
                    pos: [-10., -10.],
                    yaw: 0.,
                },
                SpawnData {
                    pos: [10., -10.],
                    yaw: 0.,
                },
                SpawnData {
                    pos: [-10., 10.],
                    yaw: 0.,
                },
                SpawnData {
                    pos: [10., 10.],
                    yaw: 0.,
                },
            ],
            solids: vec![SolidData {
                name: "ground".into(),
                pos: [0., -0.5, 0.],
                rot: [0., 0., 0., 1.],
                size: [60., 1., 60.],
                color: 0x5c6b4d,
                collision_only: false,
                material: None,
            }],
            ..MapFile::default()
        };
        let mut editor = EditorSession::from_map_file(Level::Castle, save_path.clone(), base)
            .expect("editor opens base map");

        // Lay out solid cover wall, place tank & pine assets, and move spawn 0.
        editor
            .place_solid("wall", vec3(0., 0., -8.), vec3(4., 2.5, 0.5), 0., 0x958c76)
            .expect("places wall");
        editor
            .place_scenery("tank", vec3(8., 0., -8.), 0.)
            .expect("places tank");
        editor
            .place_scenery("pine", vec3(-8., 0., -8.), 0.)
            .expect("places pine");
        editor
            .set_spawn(vec3(0., 0., 4.), 0.25)
            .expect("sets clear spawn");
        // Spawn overlapping the placed wall is rejected cleanly.
        assert!(editor.set_spawn(vec3(0., 0., -8.), 0.).is_err());

        // Save to disk and reopen as a fresh session (simulating client + server reload).
        let saved_rev = editor.save_to(&save_path).expect("saves .map.json");
        let reopened =
            EditorSession::open(Level::Castle, save_path.clone()).expect("reopens saved .map.json");
        let reopened_bytes = std::fs::read(&save_path).unwrap();
        let reopened_rev: [u8; 32] = <sha2::Sha256 as sha2::Digest>::digest(&reopened_bytes).into();
        assert_eq!(reopened_rev, saved_rev);

        let range = reopened
            .file
            .to_range(Level::Castle)
            .expect("builds shared client/server Range");
        // Wall stops shots, tank synthesizes solid metal cover, pine synthesizes solid trunk.
        let wall_hit = range
            .ray(vec3(0., 1.2, 0.), Vec3::NEG_Z, 12.)
            .expect("wall stops shot");
        assert_eq!(wall_hit.name, "wall");
        let tank_hit = range
            .ray(vec3(8., 1.0, 0.), Vec3::NEG_Z, 12.)
            .expect("tank stops shot");
        assert_eq!(tank_hit.name, "metal");
        assert!(range.0.iter().any(|s| s.name == "trunk"));
        assert_eq!(reopened.file.spawns[0].pos, [0., 4.]);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
