//! The three network looks keep their original order. Additional profiles
//! are addressed by file stem, never by directory order or a wire value.
use super::skin;
use bevy::prelude::*;
use fc_sim::character_profile::{Profile, ShapeSet, standard};
use std::{collections::BTreeMap, fs, io::Read, path::Path};

const STOCK: [&str; 3] = ["rifleman", "ghillie", "veteran"];
/// The veteran's profile index: stock looks keep their order.
pub(super) const VETERAN: usize = 2;

#[derive(Resource)]
pub(super) struct Profiles {
    pub all: Vec<Profile>,
    parade: Vec<usize>,
}

impl Default for Profiles {
    fn default() -> Self {
        let root = Path::new("assets");
        let assets = if root.is_dir() {
            root.to_owned()
        } else {
            bevy::asset::io::file::FileAssetReader::get_base_path().join(root)
        };
        let parade = std::env::var("FC_PARADE_PROFILE").ok();
        Self::load(&assets, parade.as_deref())
            .unwrap_or_else(|e| panic!("loading character profiles from {}: {e}", assets.display()))
    }
}

// A single root transform keeps the gear, skin and joints together.
// This rig permits one vertical and one horizontal scale. A different
// leg-to-height or hip-to-shoulder ratio requires a different bind pose.
fn fit(body: fc_sim::reference::Body) -> Result<Vec3, String> {
    let base = standard().body;
    let height = body.height_m / base.height_m;
    let width = body.shoulder_width_m / base.shoulder_width_m;
    if (height * base.leg_length_m - body.leg_length_m).abs() > 0.0005
        || (width * base.hip_width_m - body.hip_width_m).abs() > 0.0005
    {
        return Err("body proportions do not fit the soldier bind pose".into());
    }
    Ok(Vec3::new(width, height, width))
}

impl Profiles {
    fn load(assets: &Path, parade: Option<&str>) -> Result<Self, String> {
        let torso = torso_metadata(&assets.join("kit/torso.glb"))
            .map_err(|e| format!("kit/torso.glb: {e}"))?;
        let dir = assets.join("characters");
        let mut files = BTreeMap::new();
        for entry in fs::read_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))? {
            let path = entry.map_err(|e| e.to_string())?.path();
            if path.extension().is_none_or(|ext| ext != "json") {
                continue;
            }
            let name = path
                .file_stem()
                .and_then(|s| s.to_str())
                .ok_or_else(|| format!("invalid profile name {}", path.display()))?;
            let fail = |e: String| format!("{}: {e}", path.display());
            let json = fs::read_to_string(&path).map_err(|e| fail(e.to_string()))?;
            let p = Profile::parse(&json).map_err(&fail)?;
            check_nodes(&torso, &p).map_err(&fail)?;
            fit(p.body).map_err(&fail)?;
            if STOCK.contains(&name) && (p.body != standard().body || p.gait != standard().gait) {
                return Err(fail(
                    "live body and gait must match the simulation fit".into(),
                ));
            }
            files.insert(name.to_owned(), p);
        }
        let mut all = Vec::new();
        let mut indices = BTreeMap::new();
        for name in STOCK {
            let profile = files
                .remove(name)
                .ok_or_else(|| format!("missing characters/{name}.json"))?;
            indices.insert(name.to_owned(), all.len());
            all.push(profile);
        }
        for (name, p) in files {
            indices.insert(name, all.len());
            all.push(p);
        }
        // A comma-separated cast repeats in soldier ID order. A single
        // name still selects one look for the whole parade.
        let selected = parade
            .into_iter()
            .flat_map(|s| s.split(','))
            .map(|name| {
                indices
                    .get(name.trim())
                    .copied()
                    .ok_or_else(|| format!("unknown FC_PARADE_PROFILE {name:?}"))
            })
            .collect::<Result<Vec<_>, _>>()?;
        // The glTF material is shared across instances of each scan.
        for (i, p) in all.iter().enumerate() {
            if all[..i]
                .iter()
                .any(|q| q.head.face == p.head.face && q.head.double_sided != p.head.double_sided)
            {
                return Err(format!(
                    "conflicting double_sided for shared scan {}",
                    p.head.face
                ));
            }
        }
        Ok(Self {
            all,
            parade: selected,
        })
    }

    pub fn scale(&self, index: usize) -> Vec3 {
        fit(self.all[index].body).expect("validated standing measurements")
    }

    pub fn index(&self, appearance: usize, parade: bool) -> usize {
        if parade && !self.parade.is_empty() {
            return self.parade[appearance % self.parade.len()];
        }
        appearance % STOCK.len()
    }
}

// Read only the glTF JSON chunk. A typo in a scene, face or carrier name
// must fail at startup, before a soldier can spawn with missing parts.
fn torso_metadata(path: &Path) -> Result<serde_json::Value, std::io::Error> {
    let mut file = fs::File::open(path)?;
    let mut header = [0; 20];
    file.read_exact(&mut header)?;
    let len = u32::from_le_bytes(header[12..16].try_into().unwrap());
    if &header[..4] != b"glTF" || &header[16..] != b"JSON" {
        return Err(std::io::Error::other("expected glTF metadata"));
    }
    let mut json = Vec::new();
    file.take(u64::from(len)).read_to_end(&mut json)?;
    Ok(serde_json::from_slice(&json)?)
}

fn check_nodes(torso: &serde_json::Value, p: &Profile) -> Result<(), String> {
    let node = |scene: usize, name: &str| {
        torso["scenes"][scene]["nodes"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|n| torso["nodes"].get(n.as_u64()? as usize))
            .find(|n| n["name"] == name)
            .ok_or_else(|| format!("scene {scene} has no node {name:?}"))
    };
    node(p.kit.vest_scene, &p.kit.carrier)?;
    let h = &p.head;
    if h.eyes[0] == h.eyes[1] {
        return Err("left and right eyes must be distinct".into());
    }
    for name in &h.eyes {
        node(h.scene, name)?;
    }
    let shapes = match h.shapes {
        ShapeSet::Arkit52 => &skin::ARKIT[..],
    };
    for (name, expected) in [(&h.face, shapes), (&h.mouth, &["jawOpen"][..])] {
        let mesh = node(h.scene, name)?["mesh"]
            .as_u64()
            .ok_or_else(|| format!("no mesh for {name}"))?;
        let names = torso["meshes"][mesh as usize]["extras"]["targetNames"].as_array();
        if !names.is_some_and(|names| {
            names.ends_with(
                &expected
                    .iter()
                    .map(|n| serde_json::Value::from(*n))
                    .collect::<Vec<_>>(),
            )
        }) {
            return Err(format!("wrong morph targets on {name}"));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use fc_sim::reference::{Paths, Reference};

    #[test]
    fn character_profiles_cycle_only_in_preview() {
        let p = Profiles::load(Path::new("assets"), Some("operator, veteran")).unwrap();
        assert_eq!(p.all[p.index(0, true)].head.scene, 1);
        assert!(p.index(0, true) >= STOCK.len());
        assert_eq!(p.index(1, true), VETERAN);
        assert_eq!(p.index(2, true), p.index(0, true));
        assert_eq!(p.index(3, false), 0);
        assert!(Profiles::load(Path::new("assets"), Some("operator,missing")).is_err());
    }

    #[test]
    fn character_profiles_match_rig_and_motion_sources() {
        let profiles = Profiles::load(Path::new("assets"), None).unwrap();
        assert_eq!(profiles.scale(0), Vec3::ONE);
        let mut taller = standard().body;
        taller.height_m *= 1.05;
        assert!(fit(taller).is_err());
        taller.leg_length_m *= 1.05;
        assert_eq!(fit(taller).unwrap(), Vec3::new(1., 1.05, 1.));
        let references = Reference::load().unwrap();
        let paths = Paths::load().unwrap();
        for name in ["pelvis", "head", "left_ankle", "right_ankle"] {
            assert!(paths.joint(name).is_some());
        }
        for p in &profiles.all {
            for source in &p.sources {
                assert!(references.sources.iter().any(|s| &s.name == source));
            }
        }
        for (i, p) in profiles.all.iter().take(3).enumerate() {
            assert_eq!(profiles.index(i + 3, false), i);
            assert_eq!((p.kit.vest_scene, p.head.scene), (2 * i, 2 * i + 1));
            assert_eq!(p.kit.ghillie.legs, i == 1);
            assert_eq!(p.kit.knit_collar, i == 2);
            assert_eq!(p.gait, standard().gait);
            assert_eq!(p.body, standard().body);
        }
    }

    #[test]
    fn character_profiles_keep_distinct_seeded_stances_and_planted_boots() {
        use fc_sim::injury::{Figure, IdleProfile, Rig};
        let cast = "rifleman,ghillie,veteran,operator";
        let profiles = Profiles::load(Path::new("assets"), Some(cast)).unwrap();
        let rig = Rig::new(1.75, 0., 0.);
        let at = |i: usize| &profiles.all[profiles.index(i, true)];
        for second in 0..=30 {
            let rank: Vec<_> = (0..16)
                .map(|i| {
                    let p = at(i);
                    let phase = (i + 1) as f32 * 0.618;
                    let idle = IdleProfile::draw(phase, p.idle);
                    assert_eq!(idle, IdleProfile::draw(phase, p.idle));
                    let mut f = Figure::new(&rig, 0., Vec3::ZERO, 0.);
                    f.plant_with([0.; 2], [0.; 2], idle.load, p.turn);
                    f.habit_with(phase, 1., idle);
                    f.look_around_with(second as f32, phase, 1., idle);
                    let ahead = f.chest.rotation * Vec3::NEG_Z;
                    (
                        f.chest.translation * profiles.scale(profiles.index(i, true)),
                        (-ahead.x).atan2(-ahead.z).to_degrees(),
                    )
                })
                .collect();
            for (i, &(hips, yaw)) in rank.iter().enumerate() {
                for (j, &(other, heading)) in rank[..i].iter().enumerate() {
                    assert!(
                        hips.distance(other) >= 0.015 || (yaw - heading).abs() >= 2.,
                        "actors {} and {} at {second}s: {} mm, {} deg",
                        i + 1,
                        j + 1,
                        hips.distance(other) * 1000.,
                        yaw - heading
                    );
                }
            }
        }

        let speed = Vec3::NEG_Z * 1.4;
        for i in 0..4 {
            let p = at(i);
            let mut peak = 0f32;
            for k in 0..64 {
                let phase = std::f32::consts::TAU * k as f32 / 64.;
                let mut f = Figure::with_gait(&rig, phase, speed, 0., 0., p.gait);
                let original = f;
                f.tactical(speed, 0., p.movement, speed.length());
                let drop = original.chest.translation.y - f.chest.translation.y;
                assert!((drop - p.movement.tactical_drop_m).abs() < 1e-5);
                for (leg, [heel, ball]) in original.soles().into_iter().enumerate() {
                    let delta = f.shins[leg].end() - original.shins[leg].end();
                    if heel.y.min(ball.y) <= 0.01 {
                        assert!(delta.length() < 1e-5);
                    }
                    peak = peak.max(delta.length());
                    assert!((f.thighs[leg].length - original.thighs[leg].length).abs() < 1e-4);
                    assert!((f.shins[leg].length - original.shins[leg].length).abs() < 1e-4);
                }
                let mut aimed = Figure::with_gait(&rig, phase, speed, 0., 1., p.gait);
                let before = aimed;
                aimed.tactical(speed, 1., p.movement, speed.length());
                assert_eq!((aimed.arms, aimed.chest), (before.arms, before.chest));
            }
            assert!((peak - p.movement.stride_reach_m.abs()).abs() < 1e-4);
        }
    }

    #[test]
    fn character_profiles_unload_the_stride_before_the_last_plant() {
        use fc_sim::injury::{Figure, Rig, Surge};
        let profiles = Profiles::load(Path::new("assets"), None).unwrap();
        let rig = Rig::new(1.75, 0., 0.);
        for p in &profiles.all {
            let mut surge = Surge::default();
            let mut last_drop = p.movement.tactical_drop_m;
            for pace in [1.4, 0.65].into_iter().chain([0.; 30]) {
                let speed = Vec3::NEG_Z * pace;
                surge.follow_with(speed, 1. / 30., p.movement.brake_rate);
                let mut f = Figure::with_gait(&rig, 1.1, speed, 0., 0., p.gait);
                let before = f;
                f.tactical(speed, 0., p.movement, surge.pace());
                let drop = before.chest.translation.y - f.chest.translation.y;
                if pace < 0.8 {
                    for i in 0..2 {
                        assert!(before.shins[i].end().distance(f.shins[i].end()) < 1e-5);
                    }
                }
                assert!(drop <= last_drop + 1e-5 && last_drop - drop < 0.012);
                last_drop = drop;
            }
            assert_eq!(last_drop, 0.);
        }
    }

    #[test]
    fn character_profiles_fit_reference_walk_on_their_own_body() {
        use fc_sim::injury::{Figure, Rig};
        let profiles = Profiles::load(Path::new("assets"), None).unwrap();
        let references = Reference::load().unwrap();
        let rig = Rig::new(1.75, 0., 0.);
        for (index, p) in profiles.all.iter().enumerate() {
            let scale = profiles.scale(index);
            let clip = references
                .of_kind("walk")
                .filter(|c| p.sources.contains(&c.source))
                .filter_map(|c| Some((c, c.scalar("speed_m_s")?)))
                .min_by(|(_, a), (_, b)| (a - 1.4).abs().total_cmp(&(b - 1.4).abs()))
                .expect("no measured walk for the chosen sources")
                .0;
            let mut roll = 0f32;
            let mut lateral = 0f32;
            let mut low = f32::MAX;
            let mut high = f32::MIN;
            for k in 0..64 {
                let phase = std::f32::consts::TAU * k as f32 / 64.;
                let f = Figure::with_gait(&rig, phase, Vec3::NEG_Z * 1.4, 0., 0., p.gait);
                let [left, right] = f.thighs.map(|leg| leg.at.translation * scale);
                let hip = (left + right) * 0.5;
                roll = roll.max((right - left).normalize().y.asin().to_degrees().abs());
                lateral = lateral.max(hip.x.abs());
                low = low.min(hip.y);
                high = high.max(hip.y);
            }
            let bob = high - low;
            // A vertical distance scales with leg length. An angle does not.
            let expected =
                clip.scalar("pelvis_bob_m").unwrap() * p.body.leg_length_m / clip.body.leg_length_m;
            let ref_roll = clip.scalar("pelvis_roll_range_deg").unwrap();
            eprintln!(
                "profile {index} vs {}: roll ±{roll:.3} deg, lateral ±{lateral:.4} m, bob {bob:.4} m (reference scaled {expected:.4} m)",
                clip.clip
            );
            assert!((3.0..=4.0).contains(&roll));
            assert!((0.020..=0.025).contains(&lateral));
            assert!((0.0399..=0.0501).contains(&bob));
            assert!((bob / expected - 1.).abs() <= 0.25);
            assert!((2. * roll / ref_roll - 1.).abs() <= 0.25);
        }
    }

    #[test]
    fn character_profiles_reject_bad_ranges_nodes_and_typos() {
        let json = include_str!("../assets/characters/rifleman.json");
        for bad in [
            json.replace("step_s", "steps"),
            json.replace("0.66", "0.0"),
            json.replace("arkit52", "arkit25"),
        ] {
            assert!(Profile::parse(&bad).is_err());
        }
        for (section, field, value) in [
            ("face_driver", "fixation_scale", 0.),
            ("movement", "stride_reach_m", 0.4),
            ("movement", "recovery_s", -1.),
            ("movement", "brake_rate", 0.),
            ("idle", "scan_rate", 10.),
        ] {
            let mut bad: serde_json::Value = serde_json::from_str(json).unwrap();
            bad[section][field] = value.into();
            assert!(Profile::parse(&bad.to_string()).is_err());
        }
        let mut p = Profile::parse(json).unwrap();
        p.head.scene = 0;
        assert!(
            check_nodes(
                &torso_metadata(Path::new("assets/kit/torso.glb")).unwrap(),
                &p
            )
            .is_err()
        );
        assert!(Profiles::load(Path::new("assets"), Some("missing")).is_err());
    }
}
