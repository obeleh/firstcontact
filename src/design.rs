//! F7 pins the rendered camera ray. Remote pins need a server-granted editing session.
//! The optional stdio MCP companion owns the private mailbox and launches the game.
use super::super::surface_pick;
use super::super::{Controls, browser, main_menu, settings};
use super::{EditorSession, LevelEditor, Player, Range};
use crate::client::hud_style::Button;
use crate::net::editing::inspection::*;
use crate::net::{
    Client,
    editing::{
        Action, DELETE_STEP, LAYER_STEP, LayerAction, Live, Patch, Plan, active_layer, counts,
        editable, keeps_ids, layer_names, movable, removal_target,
    },
};
use crate::sim::{Hit, maps::MapFile};
use bevy::{input::keyboard::KeyboardInput, prelude::*};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    fs,
    path::PathBuf,
    time::{Duration, Instant},
};

// Parse only complete, unambiguous phrases. Everything else stays intact
// for the connected agent, including negations and relative edits.
fn quick(text: &str, current: f32) -> Option<Patch> {
    let line = text.trim().trim_end_matches('.').to_ascii_lowercase();
    let normalized = line.replace(',', "").replace("vicintiy", "vicinity");
    let words = normalized.split_whitespace().collect::<Vec<_>>();
    let action = match words.as_slice() {
        [
            "somewhere",
            "in",
            "this" | "the",
            "vicinity",
            "add",
            "a",
            "new",
            "building",
        ]
        | ["add", "a", "building" | "guardhouse"]
        | ["add", "a", "new", "building", "nearby"]
        | ["add", "a", "building", "nearby"] => Some(Action::Building),
        ["add", "a", "chair"] | ["add", "a", "chair", "nearby"] => Some(Action::Chair),
        _ => None,
    };
    if action.is_some() {
        return Some(Patch {
            action,
            ..default()
        });
    }
    let phrase = [
        "make this wall ",
        "make this ",
        "make it ",
        "make the wall ",
        "change this to ",
    ]
    .into_iter()
    .find_map(|prefix| line.strip_prefix(prefix))
    .unwrap_or(&line);
    let plant = match phrase {
        "lower branches" | "lower the branches" => Some("lower_branches"),
        "wider branches" | "spread the branches" => Some("wide_branches"),
        "more leaves" | "add more leaves" | "more foliage" => Some("leaves"),
        "different grass" | "different grass here" | "taller grass" | "tall grass" => {
            Some("tall_grass")
        }
        "more grass" | "short grass" | "grass" => Some("grass"),
        "ferns" | "fern" => Some("fern"),
        "bush" | "hedge" | "shrub" => Some(phrase),
        _ => None,
    };
    if let Some(kind) = plant {
        return Some(Patch {
            plant: Some(kind.into()),
            ..default()
        });
    }
    let relative = match phrase {
        "a bit lower" | "a little shorter" | "slightly lower" => Some(current - 0.25),
        "a bit higher" | "a little taller" | "slightly higher" => Some(current + 0.25),
        "waist high" | "waist-high" => Some(1.0),
        "chest high" | "chest-high" => Some(1.35),
        _ => None,
    };
    if relative.is_some() {
        return Some(Patch {
            height_m: relative,
            ..default()
        });
    }
    let phrase = match phrase {
        "wooden" | "timber" | "planks" => "wood",
        "brik" | "bricks" | "brickwork" | "brck" => "brick",
        "steel" | "iron" => "metal",
        _ => phrase,
    };
    let words: Vec<_> = phrase.split_whitespace().collect();
    let (material, height) = match words.as_slice() {
        [m] => (Some(*m), None),
        ["height", h] | [h, "m", "tall"] => (None, Some(*h)),
        [m, "and", h, "m", "tall"] => (Some(*m), Some(*h)),
        _ => return None,
    };
    if material.is_some_and(|m| !matches!(m, "brick" | "wood" | "metal" | "concrete" | "stone")) {
        return None;
    }
    Some(Patch {
        material: material.map(str::to_owned),
        height_m: match height {
            Some(h) => Some(h.parse().ok()?),
            None => None,
        },
        ..default()
    })
}

#[derive(Deserialize)]
struct Request {
    id: u64,
    op: String,
    selection: Option<u64>,
    patch: Option<Patch>,
    message: Option<String>,
    view: Option<CaptureView>,
}

/// Frames a moved camera holds before the picture, so shadows, temporal
/// anti-aliasing and culling catch up with the cut.
const CAPTURE_SETTLE: u32 = 10;

struct CaptureJob {
    id: u64,
    dir: PathBuf,
    pose: Option<(Transform, f32)>,
    show_weapon: bool,
    frames: u32,
    shot: Option<Entity>,
    started: Instant,
    info: Value,
}

/// A screenshot in progress. The camera override lasts from PostUpdate to the
/// start of the next frame, so movement, aim and the server never see it.
#[derive(Resource, Default)]
pub(in super::super) struct Capture {
    job: Option<CaptureJob>,
    preview: Option<Range>,
    stash: Option<Stash>,
}

impl Capture {
    pub(in super::super) fn rendered(&self) -> Option<&Range> {
        self.job.as_ref().and(self.preview.as_ref())
    }
}

/// The player's camera, lens and weapon visibility while a capture holds.
struct Stash {
    camera: Transform,
    lens: Projection,
    rig: Vec<(Entity, Visibility)>,
}

/// Hold the requested camera and take the picture of the world image, which
/// has no HUD or F7 panel. Gizmos for the pin and a staged preview show.
#[allow(clippy::type_complexity)]
pub(in super::super) fn hold_capture(
    mut commands: Commands,
    mut capture: ResMut<Capture>,
    mut camera: Single<(&mut Transform, &mut Projection), With<Camera3d>>,
    mut rig: Query<
        (Entity, &mut Visibility),
        Or<(
            With<super::scene::Rifle>,
            With<super::super::binoculars::ViewGlasses>,
        )>,
    >,
    world: Res<super::scene::WorldImage>,
) {
    let Capture { job, stash, .. } = &mut *capture;
    let Some(active) = job.as_mut() else {
        return;
    };
    if active.started.elapsed() > Duration::from_secs(10) {
        let _ = write_reply(
            &active.dir,
            active.id,
            json!({"error":"Screenshot timed out. Bring the game window forward and retry."}),
        );
        *job = None;
        return;
    }
    if active.pose.is_some() || !active.show_weapon {
        *stash = Some(Stash {
            camera: *camera.0,
            lens: camera.1.clone(),
            rig: rig.iter().map(|(e, v)| (e, *v)).collect(),
        });
        if let Some((pose, fov)) = active.pose {
            *camera.0 = pose;
            if let Projection::Perspective(lens) = &mut *camera.1 {
                lens.fov = fov;
            }
        }
        if !active.show_weapon {
            for (_, mut v) in &mut rig {
                *v = Visibility::Hidden;
            }
        }
    }
    active.frames += 1;
    let settle = if active.pose.is_some() || !active.show_weapon {
        CAPTURE_SETTLE
    } else {
        1
    };
    if active.shot.is_none() && active.frames >= settle {
        active.shot = Some(
            commands
                .spawn(bevy::render::view::screenshot::Screenshot::image(
                    world.0.clone(),
                ))
                .observe(captured)
                .id(),
        );
    }
}

/// Put the player's camera and weapon back before anything reads them.
pub(in super::super) fn release_capture(
    mut capture: ResMut<Capture>,
    mut camera: Single<(&mut Transform, &mut Projection), With<Camera3d>>,
    mut rig: Query<&mut Visibility>,
) {
    if let Some(Stash {
        camera: pose,
        lens,
        rig: shown,
    }) = capture.stash.take()
    {
        *camera.0 = pose;
        *camera.1 = lens;
        for (e, v) in shown {
            if let Ok(mut current) = rig.get_mut(e) {
                *current = v;
            }
        }
    }
}

fn captured(
    event: On<bevy::render::view::screenshot::ScreenshotCaptured>,
    mut capture: ResMut<Capture>,
) {
    if capture.job.as_ref().and_then(|j| j.shot) != Some(event.entity) {
        return;
    }
    let job = capture.job.take().unwrap();
    capture.preview = None;
    send_capture(job.dir, job.id, job.info, event.image.clone());
}

fn send_capture(dir: PathBuf, id: u64, mut info: Value, image: Image) {
    // Encode off the main thread so the game keeps its frame rate.
    std::thread::spawn(move || {
        let result = (|| {
            let rgb = image
                .try_into_dynamic()
                .map_err(|e| e.to_string())?
                .to_rgb8();
            let path = dir.join(format!("capture-{id}.jpg"));
            let tmp = dir.join(format!("capture-{id}.tmp"));
            let mut file =
                std::io::BufWriter::new(fs::File::create(&tmp).map_err(|e| e.to_string())?);
            image::codecs::jpeg::JpegEncoder::new_with_quality(&mut file, 92)
                .encode_image(&rgb)
                .map_err(|e| e.to_string())?;
            drop(file);
            fs::rename(&tmp, &path).map_err(|e| e.to_string())?;
            info["image"] = json!(path);
            info["width"] = json!(rgb.width());
            info["height"] = json!(rgb.height());
            Ok::<_, String>(info)
        })();
        let _ = write_reply(
            &dir,
            id,
            result.unwrap_or_else(|e| json!({"error":format!("Screenshot failed: {e}")})),
        );
    });
}

#[cfg(target_os = "macos")]
fn native_prompt() -> Option<String> {
    // Flow can focus a real macOS text field. The fixed script receives no map
    // data or user input as code. Only stdout contains the confirmed draft.
    let output=std::process::Command::new("/usr/bin/osascript")
        .args(["-e",r#"activate
return text returned of (display dialog "First Contact — describe your edit. Use Wispr Flow or type, then review in F7." default answer "" buttons {"Cancel", "Review"} default button "Review" cancel button "Cancel" with title "First Contact Design")"#])
        .output().ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

fn append_text(line: &mut String, text: &str) {
    let room = 360usize.saturating_sub(line.chars().count());
    line.extend(text.chars().filter(|c| !c.is_control()).take(room));
}

// Wait for release so Cmd+V and other chords never open the dialog.
#[cfg(target_os = "macos")]
fn right_cmd_tapped(keys: &ButtonInput<KeyCode>, armed: &mut bool) -> bool {
    use KeyCode::SuperRight;
    if keys.just_pressed(SuperRight) {
        *armed = true;
    }
    if keys
        .get_pressed()
        .chain(keys.get_just_pressed())
        .any(|key| *key != SuperRight)
    {
        *armed = false;
    }
    keys.just_released(SuperRight) && std::mem::take(armed)
}

pub(in super::super) struct Studio {
    #[cfg(target_os = "macos")]
    right_cmd_tap: bool,
    #[cfg(target_os = "macos")]
    dialog: Option<(u64, std::thread::JoinHandle<Option<String>>)>,
    #[cfg(target_os = "macos")]
    listener: Option<std::process::Child>,
    #[cfg(target_os = "macos")]
    listener_enabled: bool,
    dir: Option<PathBuf>,
    profiles: Vec<String>,
    profile: usize,
    preferred_claude: Option<bool>,
    poll: Instant,
    pending: Option<(Instant, Option<u64>)>,
    online: bool,
    saving: Option<Instant>,
    save_request: Option<u64>,
    detached: bool,
    offline: Live,
    preview: Option<(Patch, Option<Plan>)>,
    logs: LayerLogs,
    log: Vec<String>,
    cursor: usize,
    recording: Option<(i8, String)>,
    ticket: u64,
    target: Option<usize>,
    revision: Option<[u8; 32]>,
    hit: Option<Hit>,
    /// The static detail under the crosshair at pin time, and the point
    /// detail edits measure from.
    aimed: Option<usize>,
    anchor: Option<Vec3>,
    /// Solid, detail and plant counts when this editing session began.
    baseline: Option<[usize; 3]>,
    pose: Value,
    line: String,
    conversation: Vec<Value>,
    brief: String,
    status: String,
}
impl Default for Studio {
    fn default() -> Self {
        Self {
            #[cfg(target_os = "macos")]
            listener: None,
            #[cfg(target_os = "macos")]
            listener_enabled: false,
            dir: std::env::var_os("FC_DESIGN_DIR").map(PathBuf::from),
            #[cfg(target_os = "macos")]
            right_cmd_tap: false,
            #[cfg(target_os = "macos")]
            dialog: None,
            profiles: std::env::var("FC_DESIGN_PROVIDER")
                .ok()
                .and_then(|v| serde_json::from_str(&v).ok())
                .unwrap_or_default(),
            profile: 0,
            preferred_claude: None,
            poll: Instant::now(),
            pending: None,
            online: false,
            saving: None,
            save_request: None,
            detached: false,
            offline: default(),
            preview: None,
            logs: default(),
            log: vec![],
            cursor: 0,
            recording: None,
            // The same adapter may reconnect to another game. Stay within JS safe integers.
            ticket: getrandom::u64().unwrap_or_else(|_| std::process::id() as u64)
                & ((1 << 52) - 1),
            target: None,
            revision: None,
            hit: None,
            aimed: None,
            anchor: None,
            baseline: None,
            pose: Value::Null,
            line: String::new(),
            conversation: vec![],
            brief: String::new(),
            status: String::new(),
        }
    }
}
impl Studio {
    #[cfg(target_os = "macos")]
    fn sync_listener(
        &mut self,
        enabled: bool,
        start: bool,
        map: &str,
        agent: settings::AgentSettings,
    ) {
        use std::{
            os::unix::fs::DirBuilderExt,
            process::{Command, Stdio},
        };
        if let Some(child) = self.listener.as_mut() {
            if enabled && child.try_wait().ok().flatten().is_none() {
                return;
            }
            // Closing stdin also happens if the game exits unexpectedly.
            let mut child = self.listener.take().unwrap();
            drop(child.stdin.take());
            let dir = self.dir.take();
            std::thread::spawn(move || {
                let _ = child.wait();
                if let Some(dir) = dir {
                    let _ = fs::remove_dir_all(dir);
                }
            });
            self.profiles.clear();
            self.preferred_claude = None;
            if enabled {
                self.status = "Agent stopped. Check listener.err and reopen F7.".into();
                self.brief.clear();
                self.ticket += 1;
            }
            return;
        }
        // Never start a second listener for an externally launched MCP session.
        if !enabled || !start || self.dir.is_some() {
            return;
        }
        let Some(home) = std::env::var_os("HOME") else {
            return;
        };
        let hook = PathBuf::from(home).join("Library/Application Support/firstcontact/start-agent");
        if !hook.is_file() {
            return;
        }
        let Ok(id) = getrandom::u64() else { return };
        let dir = std::env::temp_dir().join(format!("fc-editor-{id:016x}"));
        if fs::DirBuilder::new().mode(0o700).create(&dir).is_err() {
            return;
        }
        match Command::new(hook)
            .env("FC_DESIGN_DIR", &dir)
            .env("FC_DESIGN_MAP", map)
            .env(
                "FC_DESIGN_PRELOAD",
                if agent.skip_preload { "0" } else { "1" },
            )
            .env(
                "FC_DESIGN_AGENT",
                if agent.claude { "Claude" } else { "Codex" },
            )
            .stdin(Stdio::piped())
            .spawn()
        {
            Ok(child) => {
                self.listener = Some(child);
                self.dir = Some(dir);
                self.profiles = vec!["Codex".into(), "Claude".into()];
                self.profile = usize::from(agent.claude);
            }
            Err(_) => {
                let _ = fs::remove_dir(dir);
                self.status = "Could not start the local design agent".into();
            }
        }
    }

    fn receive(&mut self) -> Option<Request> {
        let dir = self.dir.as_ref()?;
        if self.poll.elapsed() < Duration::from_millis(50) {
            return None;
        }
        self.poll = Instant::now();
        let path = dir.join("request");
        if fs::metadata(&path).ok()?.len() > 524288 {
            return None;
        }
        let data = fs::read(&path).ok()?;
        fs::remove_file(path).ok()?;
        serde_json::from_slice(&data).ok()
    }
    fn reply(&self, id: u64, result: Value) -> std::io::Result<()> {
        let dir = self
            .dir
            .as_ref()
            .ok_or_else(|| std::io::Error::other("Editor stopped"))?;
        let tmp = dir.join("reply.tmp");
        fs::write(&tmp, json!({"id":id,"result":result}).to_string())?;
        fs::rename(tmp, dir.join("reply"))
    }
    fn stage_removal(&mut self, patch: Patch, file: &MapFile, map: &Range) -> Result<(), String> {
        let id = patch
            .remove_object
            .as_deref()
            .ok_or("Choose a scene object")?;
        let eye = serde_json::from_value(self.pose["eye"].clone()).map_err(|e| e.to_string())?;
        let dir =
            serde_json::from_value(self.pose["forward"].clone()).map_err(|e| e.to_string())?;
        let surface = self.hit.ok_or("Pin the scene object first")?.surface;
        let object = removal_target(file, map, id, eye, dir, surface)?;
        self.status = format!("Remove {} ({id}) / Enter apply / Esc cancel", object.label);
        let removal = Patch {
            remove_object: patch.remove_object,
            ..default()
        };
        self.preview = Some((removal, None));
        self.brief.clear();
        self.ticket += 1;
        Ok(())
    }

    fn submit(
        &mut self,
        client: Option<&mut Client>,
        s: &mut EditorSession,
        map: &mut Range,
        player: &Player,
        edit: Option<Patch>,
        id: Option<u64>,
    ) -> Result<(), String> {
        let eye: Vec3 =
            serde_json::from_value(self.pose["eye"].clone()).map_err(|e| e.to_string())?;
        let dir: Vec3 =
            serde_json::from_value(self.pose["forward"].clone()).map_err(|e| e.to_string())?;
        let mut edit = edit;
        let surface = self.hit.map_or(usize::MAX, |h| h.surface);
        let mut label = format!("Wall #{}", surface);
        if let Some(patch) = edit.as_mut() {
            if patch.layer.is_some() {
                if self.preview.is_some() || self.saving.is_some() {
                    return Err("Finish or discard pending work before changing layers".into());
                }
                label = "Layer change".into();
            } else if patch.operation.is_some() {
                label = "Object edit".into();
            } else if let Some(action) = &patch.action {
                label = match action {
                    Action::Building => "Add guardhouse",
                    Action::Chair => "Add chair",
                    Action::Transform { .. } => "Transform selection",
                    Action::Create { .. } => "Add geometry",
                }
                .into();
                let plan = s.plan(map, eye, dir, action, patch.site)?;
                if patch.site.is_none() {
                    patch.site = Some(plan.site);
                    let p = plan.site;
                    self.status = format!(
                        "{label} at {:.1}, {:.1}, {:.1} / Enter confirm / Esc cancel",
                        p.x, p.y, p.z
                    );
                    self.preview = Some((edit.unwrap(), Some(plan)));
                    self.brief.clear();
                    self.ticket += 1;
                    return Ok(());
                }
            } else if let Some(id) = &patch.remove_object {
                let object = removal_target(&s.file, map, id, eye, dir, surface)?;
                label = format!("Remove {} ({id})", object.label);
            } else if patch.tile.is_some() {
                label = format!("Texture solid #{}", patch.texture_index.unwrap_or(surface));
            } else if let Some(plant) = &patch.plant {
                label = format!("Plant {plant}")
            } else if !patch.decorations.is_empty() {
                label = if patch.decorations.len() == 1 {
                    "Change 1 detail".into()
                } else {
                    format!("Change {} details", patch.decorations.len())
                };
            } else if !patch.parts.is_empty() {
                label = format!("Add {} parts", patch.parts.len())
            } else if let Some(kind) = &patch.material {
                label = format!("Wall #{surface} / {kind}");
            } else if let Some(height) = patch.height_m {
                label = format!("Wall #{surface} / {height:.2} m");
            }
        }
        self.preview = None;
        let step = edit.as_ref().map_or(-1, |p| {
            if p.layer.is_some() {
                LAYER_STEP
            } else {
                p.step.unwrap_or(0)
            }
        });
        if let Some(client) = client {
            if self.pending.is_some() {
                return Err("Waiting for the server".into());
            }
            if let Some(patch) = edit.as_mut() {
                patch.independent = patch.layer.is_some() || self.pose["independent"] == true;
            }
            client.propose(
                self.revision.ok_or("Missing server revision")?,
                eye,
                dir,
                surface,
                edit,
            )?;
            self.pending = Some((Instant::now(), id));
            self.recording = Some((step, label));
            self.status = "Waiting for server confirmation...".into();
        } else {
            let from = (step == LAYER_STEP)
                .then(|| LayerLogs::leaving(&mut s.file))
                .flatten();
            self.offline
                .offline(s, map, player, eye, dir, surface, edit)?;
            if let Some(from) = from {
                self.logs
                    .switch(from, &mut s.file, &mut self.log, &mut self.cursor);
            }
            self.record(step, label);
            self.finish(map, s);
            self.status = "Unsaved changes".into();
        }
        self.ticket += 1;
        self.brief.clear();
        Ok(())
    }
    /// Move the history like the shared timeline: a new step, undo, redo or delete.
    fn record(&mut self, step: i8, label: String) {
        match step {
            LAYER_STEP => {
                // Slots can be reused by an alternative even with identical counts.
                self.hit = None;
                self.target = None;
                self.aimed = None;
                self.baseline = None;
                self.preview = None;
            }
            DELETE_STEP => {
                if self.cursor > 0 {
                    self.cursor -= 1;
                    self.log.remove(self.cursor);
                }
            }
            -1 => self.cursor = self.cursor.saturating_sub(1),
            1 => self.cursor = (self.cursor + 1).min(self.log.len()),
            _ => {
                self.log.truncate(self.cursor);
                self.log.push(label);
                if self.log.len() > 64 {
                    self.log.remove(0);
                }
                self.cursor = self.log.len();
            }
        }
    }
    /// Reload the live layout after an applied edit and keep the pin.
    /// Returns false when existing IDs may now name different objects.
    fn refresh(&mut self, editor: &mut LevelEditor, client: Option<&Client>, map: &Range) -> bool {
        let before = editor.session.as_ref().map(|s| counts(&s.file));
        let next = client.and_then(|c| c.editor_session().ok());
        let from = editor
            .session
            .as_mut()
            .zip(next.as_ref())
            .filter(|(old, new)| active_layer(&old.file) != active_layer(&new.file))
            .and_then(|(old, _)| LayerLogs::leaving(&mut old.file));
        editor.session = next;
        let Some(s) = editor.session.as_mut() else {
            self.revision = map.4;
            self.detached = false;
            self.target = None;
            self.hit = None;
            editor.designing = false;
            editor.open = false;
            return false;
        };
        let stable_layer = from.is_none();
        if let Some(from) = from {
            self.logs
                .switch(from, &mut s.file, &mut self.log, &mut self.cursor);
        }
        self.finish(map, s);
        stable_layer && before.is_none_or(|b| keeps_ids(b, counts(&s.file)))
    }
    fn finish(&mut self, map: &Range, s: &EditorSession) {
        self.revision = map.4;
        self.pose["revision"] = json!(map.4);
        self.pose["surface"] = Value::Null;
        self.pose["visual_hits"] = json!([]);
        self.pose["selected_visual"] = Value::Null;
        self.pose["scene_object"] = json!(
            pinned_object(&s.file.scene_objects, self.hit)
                .map(|(id, object)| json!({"id":id,"label":object.label}))
        );
        self.target = self
            .target
            .filter(|&i| s.file.solids.get(i).is_some_and(editable));
    }
    fn remember(&mut self, user: String) {
        if user.is_empty() {
            return;
        }
        self.conversation
            .push(json!({"user":user,"assistant":self.status}));
        if self.conversation.len() > 6 {
            self.conversation.remove(0);
        }
    }
    fn hide(&mut self, cancel: bool) {
        self.detached =
            !cancel && (!self.brief.is_empty() || self.preview.is_some() || self.pending.is_some());
        if cancel {
            self.ticket += 1;
            self.preview = None;
            self.brief.clear();
            self.status = "Cancelled".into();
        }
    }

    fn reset_history(&mut self) {
        self.detached = false;
        self.brief.clear();
        self.conversation.clear();
        self.logs = default();
        self.log.clear();
        self.cursor = 0;
        self.recording = None;
        self.preview = None;
        self.baseline = None;
        self.offline = default();
    }
}

// Local shorthand only. Connected agents can select arbitrary sets of solid IDs.
fn relative_move(line: &str, s: &EditorSession, eye: Vec3, hit: Option<usize>) -> Option<Patch> {
    let line = line.trim().trim_end_matches('.').to_ascii_lowercase();
    let words = line.split_whitespace().collect::<Vec<_>>();
    let [
        "move",
        "the" | "this",
        noun,
        amount,
        unit @ ("cm" | "m"),
        "to",
        "the",
        side @ ("left" | "right"),
    ] = words.as_slice()
    else {
        return None;
    };
    let d = amount.parse::<f32>().ok()?;
    if !d.is_finite() || d <= 0. {
        return None;
    }
    let mut ids = s
        .file
        .solids
        .iter()
        .enumerate()
        .filter(|(_, part)| {
            part.name == *noun && movable(part) && Vec3::from_array(part.pos).distance(eye) <= 18.
        })
        .map(|(i, _)| object_ids(&s.file, i));
    let indices = ids
        .clone()
        .find(|group| hit.is_some_and(|i| group.contains(&i)))
        .or_else(|| {
            let one = ids.next()?;
            ids.next().is_none().then_some(one)
        })?;
    let dx = d * if *unit == "cm" { 0.01 } else { 1. } * if *side == "left" { -1. } else { 1. };
    Some(Patch {
        action: Some(Action::Transform {
            indices,
            translation: Vec3::X * dx,
            yaw_deg: 0.,
            scale: 1.,
            camera_relative: true,
        }),
        ..default()
    })
}

#[derive(Component)]
pub(in super::super) struct Dock;
#[derive(Component)]
pub(in super::super) struct Label(u8);
#[derive(Component)]
pub(in super::super) struct AgentSpinner;
#[derive(Component)]
pub(in super::super) struct SaveMap(bool);
#[derive(Component)]
pub(in super::super) struct Annotate;

// F7 reads the physical keyboard first. Other systems (including the kit menu,
// lobby and remapped bindings) see no keys until the next input frame.
#[derive(Resource, Default)]
pub(in super::super) struct CapturedKeys(Option<ButtonInput<KeyCode>>);

pub(in super::super) fn capture_keyboard(
    editor: Res<LevelEditor>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut captured: ResMut<CapturedKeys>,
    mut was_designing: Local<bool>,
) {
    // Consume the dismissing Esc/F7 as well. F6 explicitly hands off to the level editor.
    let closing = *was_designing && keys.any_just_pressed([KeyCode::Escape, KeyCode::F7]);
    if editor.designing || closing {
        captured.0 = Some(std::mem::take(&mut *keys));
    }
    *was_designing = editor.designing;
}

pub(in super::super) fn restore_keyboard(
    mut captured: ResMut<CapturedKeys>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
) {
    // Keep held modifiers across frames for dictation, paste and undo.
    if captured.0.is_some() {
        *keys = captured.0.take().unwrap();
    }
}

fn layer_command(line: &str) -> Result<LayerAction, String> {
    let (verb, name) = line.trim().split_once(' ').unwrap_or((line.trim(), ""));
    let name = name.trim();
    match verb {
        "new" if !name.is_empty() => Ok(LayerAction::Create(name.into())),
        "use" if !name.is_empty() => Ok(LayerAction::Switch(name.into())),
        "copy" if !name.is_empty() => Ok(LayerAction::Duplicate(name.into())),
        "promote" if name.is_empty() => Ok(LayerAction::Promote),
        _ => Err("/layer new NAME, use NAME, copy NAME, list or promote".into()),
    }
}

fn history_text(log: &[String], cursor: usize) -> String {
    let mut text = format!(
        "HISTORY {cursor}/{}   Shift+Up/Down   Del remove",
        log.len()
    );
    // Keep the newest five visible until the cursor moves below them.
    let start = log.len().saturating_sub(5).min(cursor.saturating_sub(1));
    let end = (start + 5).min(log.len());
    if end < log.len() {
        text.push_str(&format!("\n     ... {} newer", log.len() - end));
    }
    for (i, label) in log.iter().enumerate().take(end).skip(start).rev() {
        let marker = if i + 1 == cursor { ">" } else { " " };
        text.push_str(&format!("\n{marker} {:02}  {label}", i + 1));
    }
    if start > 0 {
        text.push_str(&format!("\n     ... {start} earlier"));
    }
    text.push_str(if cursor == 0 {
        "\n> 00  Starting point"
    } else {
        "\n  00  Starting point"
    });
    if log.is_empty() {
        #[cfg(target_os = "macos")]
        text.push_str("\nRight Cmd or Option / Ctrl+D field / Cmd+V paste");
        #[cfg(not(target_os = "macos"))]
        text.push_str("\nCtrl+V paste");
    }
    text
}

fn history_step(keys: &ButtonInput<KeyCode>) -> Option<i8> {
    use KeyCode::*;
    if !keys.any_pressed([ShiftLeft, ShiftRight])
        || keys.any_pressed([
            ControlLeft,
            ControlRight,
            SuperLeft,
            SuperRight,
            AltLeft,
            AltRight,
        ])
    {
        return None;
    }
    match (keys.just_pressed(ArrowUp), keys.just_pressed(ArrowDown)) {
        (true, false) => Some(1),
        (false, true) => Some(-1),
        _ => None,
    }
}

const WAITING: &str = "Waiting for agent / F7 walk / Ctrl+Esc cancel";

pub(in super::super) fn setup(mut commands: Commands) {
    commands
        .spawn((
            Dock,
            GlobalZIndex(47),
            Node {
                position_type: PositionType::Absolute,
                top: px(44),
                right: px(18),
                width: px(420),
                max_width: percent(94.),
                display: Display::None,
                flex_direction: FlexDirection::Column,
                row_gap: px(9),
                padding: UiRect::all(px(14)),
                border: UiRect::left(px(3)),
                ..default()
            },
            BackgroundColor(Color::srgba(0.025, 0.055, 0.047, 0.96)),
            BorderColor::all(Color::srgb(1., 0.65, 0.3)),
        ))
        .with_children(|ui| {
            for (i, size, color) in [
                (0, 14., 0xffae53),
                (8, 13., 0x9fe5cd),
                (1, 13., 0xc3e6d6),
                (2, 16., 0xffffff),
                (3, 13., 0xbacdc1),
                (4, 12., 0xffae53),
                (5, 13., 0xc3e6d6),
            ] {
                let text = (
                    Label(i),
                    Text::new(""),
                    TextFont {
                        font_size: FontSize::Px(size),
                        ..default()
                    },
                    TextColor(super::scene::color(color)),
                );
                if i == 3 {
                    ui.spawn(Node {
                        align_items: AlignItems::Center,
                        column_gap: px(8),
                        ..default()
                    })
                    .with_children(|row| {
                        let mut ring = BorderColor::all(Color::srgba(1., 0.65, 0.3, 0.22));
                        ring.top = super::scene::color(0xffae53);
                        ring.right = super::scene::color(0xffae53);
                        row.spawn((
                            AgentSpinner,
                            Node {
                                width: px(14),
                                height: px(14),
                                flex_shrink: 0.,
                                display: Display::None,
                                border_radius: BorderRadius::MAX,
                                border: UiRect::all(px(2)),
                                ..default()
                            },
                            ring,
                        ));
                        row.spawn(text);
                    });
                    continue;
                }
                let mut label = ui.spawn(text);
                if i == 2 {
                    label.insert((
                        BackgroundColor(Color::srgba(0.13, 0.19, 0.16, 1.)),
                        Node {
                            padding: UiRect::all(px(9)),
                            ..default()
                        },
                    ));
                }
            }
            ui.spawn((
                Annotate,
                Button,
                Node {
                    padding: UiRect::axes(px(12), px(7)),
                    justify_content: JustifyContent::Center,
                    ..default()
                },
                BackgroundColor(super::scene::color(0x285248)),
            ))
            .with_child((
                Text::new("Draw on view    Shift+F8"),
                TextFont::from_font_size(14.),
                TextColor(Color::WHITE),
            ));
            for server in [false, true] {
                ui.spawn((
                    SaveMap(server),
                    Button,
                    Node {
                        padding: UiRect::axes(px(12), px(7)),
                        justify_content: JustifyContent::Center,
                        ..default()
                    },
                    BackgroundColor(super::scene::color(0xffae53)),
                ))
                .with_child((
                    Label(if server { 7 } else { 6 }),
                    Text::new(""),
                    TextFont {
                        font_size: FontSize::Px(14.),
                        ..default()
                    },
                    TextColor(super::scene::color(0x10201a)),
                ));
            }
        });
}
fn save_copy(session: &EditorSession) -> std::io::Result<PathBuf> {
    use std::io::Error;
    let slug = &session.file.id;
    if !crate::sim::maps::valid_slug(slug) {
        return Err(Error::other("Invalid map name"));
    }
    session.file.validate(session.level)?;
    let parent = settings::game_root()
        .ok_or_else(|| Error::other("Missing game folder"))?
        .join("map-saves");
    fs::create_dir_all(&parent)?;
    let id = getrandom::u64().map_err(|_| Error::other("Cannot name save"))?;
    let folder = parent.join(format!("{slug}-{id:016x}"));
    fs::create_dir(&folder)?;
    let assets = folder.join("assets");
    fs::create_dir_all(assets.join("maps"))?;
    if let Some(name) = &session.file.visual_scene {
        if !crate::map_art::scene_name(name) {
            return Err(Error::other("Invalid scene name"));
        }
        crate::map_art::with_scene(name, |data| fs::write(assets.join(name), data))
            .ok_or_else(|| Error::other("Missing scene data"))??;
    }
    fs::write(
        assets.join("maps").join(format!("{slug}.map.json")),
        serde_json::to_vec(&session.file)?,
    )?;
    Ok(folder)
}

#[path = "mesh_inspect.rs"]
mod mesh_inspect;
#[path = "visual_pick.rs"]
mod visual_pick;

type Addressed<'w, 's> = Query<
    'w,
    's,
    (
        &'static super::super::mesh_edit::MeshAddress,
        Option<&'static super::super::scenery_tiles::TileSource>,
        &'static Mesh3d,
        Option<&'static surface_pick::Receiver>,
        Option<&'static super::super::scene::MeshDetail>,
        &'static GlobalTransform,
    ),
>;

fn source<'a>(
    mesh: &'a Mesh3d,
    tile: Option<&'a super::super::scenery_tiles::TileSource>,
    receiver: Option<&'a surface_pick::Receiver>,
    lod: Option<&'a super::super::scene::MeshDetail>,
) -> &'a Handle<Mesh> {
    if let Some(t) = tile {
        &t.0
    } else if let Some(r) = receiver {
        &r.source
    } else if let Some(l) = lod {
        &l.near
    } else {
        &mesh.0
    }
}

type SaveControls<'w, 's> = Query<
    'w,
    's,
    (
        &'static SaveMap,
        crate::client::hud_style::PointerState,
        &'static mut Node,
        &'static mut BackgroundColor,
    ),
    (Without<Dock>, Without<AgentSpinner>),
>;
type SpinnerFilter = (With<AgentSpinner>, Without<Dock>);

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(in super::super) fn update(
    mut studio: Local<Studio>,
    mut gizmos: Gizmos,
    mut editor: ResMut<LevelEditor>,
    mut map: ResMut<Range>,
    player: Res<Player>,
    camera: Query<&Transform, With<Camera3d>>,
    mut link: Option<ResMut<Client>>,
    menus: (
        Res<settings::Settings>,
        Res<browser::Browser>,
        Res<main_menu::MainMenu>,
        Res<super::super::escape_menu::EscapeMenu>,
    ),
    controls: Res<Controls>,
    keys: Res<ButtonInput<KeyCode>>,
    mut typing: MessageReader<KeyboardInput>,
    mut dock: Single<&mut Node, With<Dock>>,
    (mut save, draw, feedback, images): (
        SaveControls,
        Query<crate::client::hud_style::PointerState, With<Annotate>>,
        Res<crate::client::feedback::Editor>,
        Res<Assets<Image>>,
    ),
    mut labels: Query<(&Label, &mut Text)>,
    mut spinner: Single<(&mut Node, &mut UiTransform), SpinnerFilter>,
    (time, mut capture, lens, meshes, rendered, imported, loading, addresses): (
        Res<Time<Real>>,
        ResMut<Capture>,
        Query<&Projection, With<Camera3d>>,
        Option<Res<Assets<Mesh>>>,
        Query<(&surface_pick::DetailIndex, &Mesh3d)>,
        Query<(&surface_pick::Receiver, &GlobalTransform)>,
        Query<(), (With<surface_pick::Imported>, Without<surface_pick::Loaded>)>,
        Addressed,
    ),
) {
    use KeyCode::*;
    let agent = menus.0.agent;
    // Keep an F7 override until the saved default changes. Never route a
    // pending instruction to a different provider.
    if studio.preferred_claude != Some(agent.claude)
        && studio.pending.is_none()
        && studio.brief.is_empty()
        && studio.preview.is_none()
    {
        studio.preferred_claude = Some(agent.claude);
        if studio.profiles == ["Codex", "Claude"] && studio.profile != usize::from(agent.claude) {
            studio.profile = usize::from(agent.claude);
            studio.ticket += 1;
            studio.conversation.clear();
        }
    }
    let allowed = link.as_deref().is_none_or(Client::editing);
    if studio.online != link.is_some() || !allowed && (editor.designing || studio.detached) {
        studio.reset_history();
        studio.online = link.is_some();
        editor.session = None;
        editor.designing = false;
        editor.open = false;
        studio.target = None;
        studio.hit = None;
    }
    if !allowed && !studio.log.is_empty() {
        studio.reset_history();
    }
    let mut request = None;
    // Several admins share one timeline. Mirror every applied step in the
    // history and tell this admin's own confirmation apart from the others.
    let mut own = false;
    if let Some(client) = link.as_deref_mut() {
        let me = client.id;
        for (author, step) in client.take_edits() {
            let label = if author == me && studio.pending.is_some() && !own {
                own = true;
                studio
                    .recording
                    .take()
                    .map_or_else(|| "Edit".into(), |(_, label)| label)
            } else {
                format!("{}: edit", client.player_name(author))
            };
            studio.record(step, label);
        }
    }
    if let Some((since, id)) = studio.pending {
        let failure = link
            .as_deref_mut()
            .and_then(Client::edit_error)
            .or_else(|| {
                (!own && (!allowed || link.is_none() || since.elapsed() > Duration::from_secs(3)))
                    .then(|| "Editing stopped or timed out. Inspect before retrying.".into())
            });
        if let Some(reason) = failure.filter(|_| !own) {
            if let Some(id) = id {
                let _ = studio.reply(id, json!({"error":reason}));
            }
            studio.recording = None;
            studio.status = reason;
            studio.pending = None;
        } else if own {
            studio.pending = None;
            studio.refresh(&mut editor, link.as_deref(), &map);
            studio.status = "Live / Edit applied".into();
            request = id.map(|id| Request {
                id,
                op: "inspect".into(),
                selection: None,
                patch: None,
                message: None,
                view: None,
            });
        }
    }
    if studio.online
        && studio.pending.is_none()
        && editor.session.is_some()
        && map.4 != studio.revision
    {
        // Decal indices and checkpoint contents can change even if all
        // primitive counts stay constant. Never silently rebase a draft.
        let stable = studio.refresh(&mut editor, link.as_deref(), &map);
        studio.ticket += 1;
        if !stable || studio.preview.is_some() {
            studio.preview = None;
            studio.status = "Another admin changed the map. Inspect again.".into();
        }
    }
    if studio.pending.is_none() && request.is_none() {
        request = studio.receive();
    }

    let op = request.as_ref().map_or("", |r| r.op.as_str());
    let busy = !allowed
        || menus.0.open
        || menus.1.open
        || menus.2.open
        || menus.3.open
        || controls.feedback
        || controls.draft.is_some()
        || controls.console.is_some();
    if op == "pin" && !loading.is_empty() {
        let r = request.take().unwrap();
        let _ = studio.reply(
            r.id,
            json!({"error":"Map artwork is still loading. Wait for the scene before picking."}),
        );
        return;
    }
    if op == "editing" {
        let r = request.take().unwrap();
        let reply = match link.as_deref_mut() {
            Some(client) if client.admin() => {
                let enabled = client.editing();
                let requested = match r.message.as_deref() {
                    Some("on") => Some(true),
                    Some("off") => Some(false),
                    _ => None,
                };
                if let Some(want) = requested
                    && want != enabled
                {
                    client.say(if want { "/edit on" } else { "/edit off" }.into());
                }
                json!({"online":true,"admin":true,"editing":enabled,"requested":requested})
            }
            Some(_) => json!({"online":true,"admin":false,"editing":false}),
            None => json!({"online":false,"editing":true}),
        };
        let _ = studio.reply(r.id, reply);
        return;
    }
    // Drawing mode owns the input and may have no F7 selection. Read only
    // its frozen canvas, independently of the live camera and any preview.
    if op == "capture_drawing" {
        let r = request.take().unwrap();
        let image = if !allowed {
            Err("Enable /edit on to share a drawing online")
        } else if !controls.feedback {
            Err("Open Draw on view or Shift+F8 first")
        } else {
            feedback.drawing_snapshot(&images)
        };
        match image {
            Ok(image) => send_capture(
                studio
                    .dir
                    .clone()
                    .expect("received a design mailbox request"),
                r.id,
                json!({"source":"drawing"}),
                image,
            ),
            Err(error) => {
                let _ = studio.reply(r.id, json!({"error":error}));
            }
        }
        return;
    }
    if op == "capture" {
        let r = request.take().unwrap();
        let started = (|| {
            if capture.job.is_some() {
                return Err("A screenshot is already in progress".to_owned());
            }
            let cam = camera.single().map_err(|e| e.to_string())?;
            let mut view = r.view.unwrap_or_default();
            let fov = match lens.single() {
                Ok(Projection::Perspective(p)) => p.fov,
                _ => 1.05,
            };
            let aim = map
                .ray(cam.translation, *cam.forward(), 250.)
                .map(|h| h.point);
            let pin = studio.anchor.filter(|_| editor.session.is_some());
            let mut independent = *cam;
            if allowed && studio.pose["independent"] == true {
                independent.translation = serde_json::from_value(studio.pose["eye"].clone())
                    .map_err(|e| e.to_string())?;
                let forward: Vec3 = serde_json::from_value(studio.pose["forward"].clone())
                    .map_err(|e| e.to_string())?;
                independent.look_to(forward, Vec3::Y);
                if view.eye.is_none()
                    && view.orbit_yaw_deg.is_none()
                    && view.orbit_pitch_deg.is_none()
                    && view.distance_m.is_none()
                {
                    view.eye = Some(independent.translation);
                    view.look_at
                        .get_or_insert(independent.translation + forward);
                }
            }
            let pose = capture_pose(&view, &independent, fov, pin, aim)?;
            capture.preview = None;
            if allowed
                && studio.revision == map.4
                && let Some((patch, _)) = &studio.preview
                && let Some(session) = editor.session.as_ref()
            {
                capture.preview = Some(crate::net::editing::preview(
                    session,
                    &map,
                    &player,
                    serde_json::from_value(studio.pose["eye"].clone())
                        .map_err(|e| e.to_string())?,
                    serde_json::from_value(studio.pose["forward"].clone())
                        .map_err(|e| e.to_string())?,
                    studio.hit.map_or(usize::MAX, |h| h.surface),
                    patch,
                )?);
            }
            if pose.is_some() && !allowed {
                return Err("Moving the screenshot camera online needs /edit on".to_owned());
            }
            let (eye, forward, fov) = pose
                .map_or((cam.translation, *cam.forward(), fov), |(t, fov)| {
                    (t.translation, *t.forward(), fov)
                });
            Ok(CaptureJob {
                id: r.id,
                dir: studio.dir.clone().ok_or("Editor stopped")?,
                pose,
                show_weapon: view.show_weapon,
                frames: 0,
                shot: None,
                started: Instant::now(),
                info: json!({"map":map.5.name,"revision":map.4,"eye":eye.to_array(),"forward":forward.to_array(),
                    "fov_deg":fov.to_degrees(),"pin":pin.map(|p|p.to_array()),"player_view":pose.is_none(),
                    "staged_preview":capture.preview.is_some(),"selection":studio.ticket}),
            })
        })();
        match started {
            Ok(job) => capture.job = Some(job),
            Err(e) => {
                let _ = studio.reply(r.id, json!({"error":e}));
            }
        }
        return;
    }
    if op == "look"
        && !busy
        && let Ok(cam) = camera.single()
    {
        let origin = cam.translation;
        let dir = *cam.forward();
        let _ = studio.reply(
            request.as_ref().unwrap().id,
            view(&map, &player, origin, dir, map.ray(origin, dir, 250.)),
        );
        return;
    }
    let independent = if op == "pin"
        && let Some(view) = request.as_ref().and_then(|r| r.view.as_ref())
    {
        let Some((eye, dir)) = view
            .eye
            .zip(view.look_at)
            .and_then(|(p, q)| (q - p).try_normalize().map(|d| (p, d)))
            .filter(|(p, d)| {
                p.is_finite()
                    && p.abs().max_element() <= crate::sim::maps::MAX_COORD
                    && d.is_finite()
            })
        else {
            let _ = studio.reply(
                request.as_ref().unwrap().id,
                json!({"error":"Choose a valid eye and distinct look_at"}),
            );
            return;
        };
        Some((eye, dir))
    } else {
        None
    };
    let recall = !editor.designing
        && keys.just_pressed(F7)
        && (studio.detached || keys.pressed(ShiftLeft) || keys.pressed(ShiftRight));
    editor.annotate = !busy
        && capture.job.is_none()
        && (!editor.open || editor.designing)
        && ((editor.designing && draw.iter().any(|button| button.just_pressed()))
            || (keys.just_pressed(F8) && keys.any_pressed([ShiftLeft, ShiftRight])));
    let close = editor.designing
        && (editor.annotate
            || keys.just_pressed(Escape)
            || keys.just_pressed(F6)
            || keys.just_pressed(F7));
    let pin =
        studio.pending.is_none() && ((!editor.designing && keys.just_pressed(F7)) || op == "pin");
    if busy
        || close
        || editor
            .session
            .as_ref()
            .is_some_and(|s| s.level != map.3 || s.file.id != map.5.name)
    {
        if editor.designing {
            let cancel = keys.just_pressed(Escape)
                && (studio.brief.is_empty()
                    || keys.any_pressed([ControlLeft, ControlRight, SuperLeft, SuperRight]));
            studio.hide(cancel);
            editor.open = false;
            editor.designing = false;
        }
        if !allowed
            || editor
                .session
                .as_ref()
                .is_some_and(|s| s.level != map.3 || s.file.id != map.5.name)
        {
            editor.session = None;
            studio.target = None;
            studio.hit = None;
        }
    } else if recall {
        if studio.pose.is_object() && editor.session.is_some() && studio.revision == map.4 {
            editor.open = true;
            editor.designing = true;
            if !studio.detached {
                studio.ticket += 1;
                studio.line.clear();
                studio.brief.clear();
                studio.status = "Previous pin   /   Enter preview   /   F7 walk".into();
            }
            studio.detached = false;
        }
    } else if pin && let Ok(cam) = camera.single() {
        let path = crate::sim::maps::path(map.3);
        if editor.session.is_none() || link.is_some() {
            match link
                .as_deref()
                .map_or_else(|| EditorSession::open(map.3, path), Client::editor_session)
            {
                Ok(s) => editor.session = Some(s),
                Err(e) => studio.status = e.to_string(),
            }
        }
        if let Some(s) = editor.session.as_ref() {
            let (origin, dir) = independent.unwrap_or((cam.translation, *cam.forward()));
            let hit = map.ray(origin, dir, 250.);
            studio.preview = None;
            if studio.revision != map.4 || studio.pose["map"].as_str() != Some(&map.5.name) {
                studio.reset_history();
            }
            studio.hit = hit;
            studio.revision = map.4;
            studio.detached = independent.is_some();
            studio.conversation.clear();
            studio.pose = view(&map, &player, origin, dir, hit);
            studio.pose["independent"] = json!(independent.is_some());
            if let Some(meshes) = meshes.as_deref() {
                studio.pose["visual_hits"] =
                    json!(visual_pick::hits(&s.file, origin, dir, meshes, &addresses));
                studio.pose["surface"] = json!(surface_pick::pick(
                    &s.file, origin, dir, meshes, &rendered, &imported, hit
                ));
            }
            let aimed = crate::net::editing::aimed_detail(
                &s.file,
                origin,
                dir,
                hit.map_or(250., |h| origin.distance(h.point)),
            );
            studio.aimed = aimed.map(|(i, _)| i);
            studio.anchor = aimed
                .map(|(_, t)| origin + dir * t)
                .or(hit.map(|h| h.point));
            if !studio
                .aimed
                .is_some_and(|i| s.file.decorations[i].shape == crate::sim::maps::Shape::Culm)
                && let Ok(point) =
                    serde_json::from_value::<Vec3>(studio.pose["surface"]["point"].clone())
            {
                studio.anchor = Some(point);
            }
            studio.baseline.get_or_insert(counts(&s.file));
            if let Some((i, t)) = aimed {
                let d = &s.file.decorations[i];
                studio.pose["aimed_detail"] = json!({"index":i,"distance_m":t,"shape":d.shape,"pos":d.pos,"size":d.size,"color":d.material.color});
            }
            studio.target = hit.and_then(|h| {
                let i = h.surface;
                let solid = s.file.solids.get(i)?;
                let live = map.0.get(i)?;
                (editable(solid)
                    && live.name == solid.name
                    && live.pose.translation == Vec3::from_array(solid.pos)
                    && live.size == Vec3::from_array(solid.size))
                .then_some(i)
            });
            studio.ticket += 1;
            studio.line.clear();
            studio.brief.clear();
            studio.status = if studio.hit.is_some() || studio.aimed.is_some() {
                "Enter to preview   /   Esc to close"
            } else {
                "Try add a building nearby or add a chair"
            }
            .into();
            studio.detached = independent.is_some();
            editor.open = !studio.detached;
            editor.designing = !studio.detached;
        }
    }
    #[cfg(target_os = "macos")]
    {
        let granted = link.is_some() && allowed;
        let offline = link.is_none() && editor.session.is_some();
        let enabled = granted || (offline && (studio.listener_enabled || editor.designing));
        let start = enabled && (!studio.listener_enabled || (pin && editor.designing));
        studio.listener_enabled = enabled;
        studio.sync_listener(enabled, start, &map.5.name, agent);
    }
    dock.display = if editor.designing {
        Display::Flex
    } else {
        Display::None
    };
    let visible = editor.designing;
    if !visible
        && (!studio.detached || !allowed || editor.session.is_none() || studio.revision != map.4)
    {
        studio.detached = false;
        #[cfg(target_os = "macos")]
        {
            studio.right_cmd_tap = false;
        }
        typing.clear();
        if let Some(r) = request {
            let _ = studio.reply(
                r.id,
                json!({"error":"Pin with F7. Online, enable /edit on as server admin first."}),
            );
        }
        return;
    }
    let s = editor.session.as_mut().unwrap();
    let shortcut = [ControlLeft, ControlRight, SuperLeft, SuperRight]
        .iter()
        .any(|k| keys.pressed(*k));
    #[cfg(target_os = "macos")]
    let mut reviewing = false;
    #[cfg(not(target_os = "macos"))]
    let reviewing = false;
    #[cfg(target_os = "macos")]
    {
        if visible
            && studio
                .dialog
                .as_ref()
                .is_some_and(|(_, job)| job.is_finished())
            && let Some((ticket, job)) = studio.dialog.take()
            && ticket == studio.ticket
        {
            reviewing = true;
            if let Ok(Some(transcript)) = job.join() {
                if !studio.line.is_empty() {
                    studio.line.push(' ');
                }
                append_text(&mut studio.line, &transcript);
                studio.status = "Review the text, then press Enter".into();
            } else {
                studio.status = "No transcript. Type or paste with Cmd+V.".into();
            }
        }
        let tap = visible && right_cmd_tapped(&keys, &mut studio.right_cmd_tap);
        if visible
            && (tap || keys.just_pressed(AltRight) || (shortcut && keys.just_pressed(KeyD)))
            && studio.dialog.is_none()
        {
            studio.ticket += 1;
            studio.brief.clear();
            studio.dialog = Some((studio.ticket, std::thread::spawn(native_prompt)));
            studio.status = "Dictate in the macOS text field".into();
        }
        reviewing |= studio.dialog.is_some();
    }
    if let Some(start) = studio.saving {
        if let Some(message) = link.as_deref_mut().and_then(Client::take_save_result) {
            studio.status = message;
            studio.saving = None;
        } else if start.elapsed() > Duration::from_secs(12) {
            studio.status = "No save confirmation. Check server before retrying.".into();
            studio.saving = None;
        }
    }
    if studio.saving.is_none()
        && let Some(id) = studio.save_request.take()
    {
        let _ = studio.reply(
            id,
            if studio.status.starts_with("Server saved ") {
                json!({"saved":studio.status})
            } else {
                json!({"error":studio.status})
            },
        );
    }
    let can_save = studio.pending.is_none()
        && studio.preview.is_none()
        && studio.brief.is_empty()
        && !reviewing
        && studio.saving.is_none();
    let mut save_pressed = shortcut && keys.just_pressed(KeyS);
    let mut server_pressed = false;
    for (SaveMap(server), interaction, mut node, mut color) in &mut save {
        node.display = if *server && !studio.online {
            Display::None
        } else {
            Display::Flex
        };
        color.0 = super::scene::color(if !can_save {
            0x71847c
        } else if interaction.hovered() {
            0xffcf88
        } else {
            0xffae53
        });
        if interaction.just_pressed() {
            if *server {
                server_pressed = studio.online;
            } else {
                save_pressed = true;
            }
        }
    }
    if !visible || pin || reviewing || studio.pending.is_some() {
        typing.clear()
    } else {
        let delete_edit = studio.line.is_empty()
            && studio.cursor > 0
            && studio.preview.is_none()
            && studio.brief.is_empty()
            && !shortcut
            && (keys.just_pressed(Delete)
                || (cfg!(target_os = "macos") && keys.just_pressed(Backspace)));
        for event in typing.read().filter(|e| {
            e.state.is_pressed() && !shortcut && !matches!(e.key_code, ArrowUp | ArrowDown)
        }) {
            if event.key_code == Backspace {
                studio.line.pop();
            } else if let Some(t) = &event.text {
                append_text(&mut studio.line, t);
            }
        }
        let layer_input = studio
            .line
            .trim()
            .strip_prefix("/layer")
            .filter(|tail| tail.is_empty() || tail.starts_with(' '))
            .map(|tail| tail.trim().to_owned());
        let cycle = shortcut && keys.just_pressed(KeyL);
        if cycle || (keys.just_pressed(Enter) && layer_input.is_some()) {
            let input = layer_input.unwrap_or_default();
            if !can_save {
                studio.status = "Finish pending work before changing layers".into();
            } else if !cycle && input == "list" {
                studio.status = layer_names(&s.file).join(" / ");
                studio.line.clear();
            } else {
                let action = if cycle {
                    let names = layer_names(&s.file);
                    let pos = names
                        .iter()
                        .position(|name| name == active_layer(&s.file))
                        .unwrap_or(0);
                    if names.len() < 2 {
                        Err("Create an alternative with /layer new NAME".into())
                    } else {
                        Ok(LayerAction::Switch(names[(pos + 1) % names.len()].clone()))
                    }
                } else {
                    layer_command(&input)
                };
                match action.and_then(|layer| {
                    studio.submit(
                        link.as_deref_mut(),
                        s,
                        &mut map,
                        &player,
                        Some(Patch {
                            layer: Some(layer),
                            independent: true,
                            ..default()
                        }),
                        None,
                    )
                }) {
                    Ok(()) if !cycle => studio.line.clear(),
                    Ok(()) => (),
                    Err(e) => studio.status = e,
                }
            }
        } else if server_pressed
            && can_save
            && let Some(client) = link.as_deref_mut()
        {
            client.save_live_map();
            studio.saving = Some(Instant::now());
            studio.status = "Saving on server...".into();
        } else if save_pressed && can_save {
            let saved = if studio.online {
                save_copy(s)
            } else {
                s.save_to(&s.path).map(|_| s.path.clone())
            };
            studio.status = match saved {
                Ok(path) => format!("Saved {}", path.display()),
                Err(err) => format!("Save failed: {err}"),
            };
        } else if shortcut && keys.just_pressed(KeyP) && !studio.profiles.is_empty() {
            studio.profile = (studio.profile + 1) % studio.profiles.len();
            studio.ticket += 1;
            studio.brief.clear();
            studio.conversation.clear();
            studio.preview = None;
            studio.status = "Agent switched. Sends brief, pose and vicinity.".into();
        } else if shortcut && keys.just_pressed(KeyV) {
            if let Ok(text) = arboard::Clipboard::new().and_then(|mut c| c.get_text()) {
                append_text(&mut studio.line, &text);
            }
        } else if let Some(step) = history_step(&keys).or(delete_edit.then_some(DELETE_STEP)) {
            if let Err(e) = studio.submit(
                link.as_deref_mut(),
                s,
                &mut map,
                &player,
                Some(Patch {
                    step: Some(step),
                    ..default()
                }),
                None,
            ) {
                studio.status = e;
            }
        } else if keys.just_pressed(Enter)
            && studio.line.trim().is_empty()
            && studio.preview.is_some()
        {
            let (edit, _) = studio.preview.take().unwrap();
            if let Err(e) =
                studio.submit(link.as_deref_mut(), s, &mut map, &player, Some(edit), None)
            {
                studio.status = e;
            }
        } else if keys.just_pressed(Enter) && !studio.line.trim().is_empty() {
            studio.preview = None;
            if matches!(
                studio
                    .line
                    .trim()
                    .trim_end_matches('.')
                    .to_ascii_lowercase()
                    .as_str(),
                "remove this log pile"
                    | "remove the log pile"
                    | "remove this woodpile"
                    | "remove this object"
            ) {
                let result = pinned_object(&s.file.scene_objects, studio.hit)
                    .ok_or_else(|| "Pin a removable scene object first".to_owned())
                    .and_then(|(id, _)| {
                        let patch = Patch {
                            remove_object: Some(id.to_owned()),
                            ..default()
                        };
                        studio.stage_removal(patch, &s.file, &map)
                    });
                match result {
                    Ok(()) => studio.line.clear(),
                    Err(error) => studio.status = error,
                }
            } else if let Some(edit) = quick(
                &studio.line,
                studio.target.map_or(0., |i| s.file.solids[i].size[1]),
            )
            .or_else(|| {
                relative_move(
                    &studio.line,
                    s,
                    serde_json::from_value(studio.pose["eye"].clone()).ok()?,
                    studio.hit.map(|h| h.surface),
                )
            }) {
                if let Err(e) =
                    studio.submit(link.as_deref_mut(), s, &mut map, &player, Some(edit), None)
                {
                    studio.status = e;
                } else {
                    studio.line.clear();
                }
            } else if studio.dir.is_some() {
                studio.ticket += 1;
                studio.brief = std::mem::take(&mut studio.line);
                studio.status = WAITING.into();
            } else {
                studio.status =
                    "Try wood, more leaves or tall grass. Free text needs an agent.".into();
            }
        }
    }
    if let Some(r) = request {
        if r.op == "mesh" {
            let value =
                if r.selection != Some(studio.ticket) || studio.revision != map.4 || !allowed {
                    json!({"error":"Stale selection"})
                } else {
                    mesh_inspect::inspect(
                        r.message.as_deref().unwrap_or_default(),
                        &s.file,
                        meshes.as_deref(),
                        &addresses,
                        studio.ticket,
                    )
                    .unwrap_or_else(|e| json!({"error":e}))
                };
            let _ = studio.reply(r.id, value);
            return;
        }
        if r.op == "save"
            && r.selection == Some(studio.ticket)
            && can_save
            && allowed
            && studio.revision == map.4
            && let Some(client) = link.as_deref_mut()
        {
            client.save_live_map();
            studio.save_request = Some(r.id);
            studio.saving = Some(Instant::now());
            return;
        }
        let prior = studio.brief.clone();
        let change = match r.op.as_str() {
            "pin" | "inspect" | "nearby" | "catalog" => Ok(()),
            "focus" => (|| {
                if r.selection != Some(studio.ticket) || studio.revision != map.4 || !allowed {
                    return Err("Stale selection".into());
                }
                if studio.preview.is_some() {
                    return Err("Commit or discard the current preview first".into());
                }
                let target: Value = serde_json::from_str(r.message.as_deref().unwrap_or_default())
                    .map_err(|e| e.to_string())?;
                let picked = studio.pose["visual_hits"]
                    .as_array()
                    .and_then(|v| v.iter().find(|v| v["target"] == target))
                    .cloned()
                    .ok_or("Choose a target from pose.visual_hits")?;
                studio.anchor = Some(
                    serde_json::from_value(picked["point"].clone()).map_err(|e| e.to_string())?,
                );
                studio.aimed = if target["kind"] == "detail" {
                    target["index"].as_u64().map(|n| n as usize)
                } else {
                    None
                };
                studio.pose["aimed_detail"] = studio.aimed.map_or(
                    Value::Null,
                    |index| json!({"index":index,"distance_m":picked["distance_m"]}),
                );
                studio.pose["selected_visual"] = picked;
                studio.pose["surface"] = Value::Null;
                studio.pose["scene_object"] = Value::Null;
                studio.target = None;
                studio.hit = None;
                studio.ticket += 1;
                studio.status = "Visual primitive selected".into();
                Ok(())
            })(),
            "survey" => {
                let response = match (
                    studio.hit,
                    r.message.as_deref().and_then(|v| v.parse::<f32>().ok()),
                ) {
                    _ if r.selection != Some(studio.ticket) || studio.revision != map.4 => {
                        json!({"error":"Stale selection"})
                    }
                    (Some(hit), Some(radius)) if (1.0..=12.0).contains(&radius) => survey(
                        &s.file,
                        &map,
                        hit,
                        radius,
                        &studio.pose["surface"]["target"],
                    ),
                    _ => json!({"error":"Pin a surface and supply a radius of 1–12 metres"}),
                };
                if let Err(e) = studio.reply(r.id, response) {
                    studio.status = e.to_string();
                }
                return;
            }
            "edit" | "stage" | "confirm" | "clarify" if r.selection != Some(studio.ticket) => {
                Err("Stale selection. Inspect again.".into())
            }
            "restart" | "save" | "checkpoint" | "restore" | "cancel"
                if r.selection != Some(studio.ticket) || studio.revision != map.4 =>
            {
                Err("Stale selection".into())
            }
            "restart" => (|| {
                if !allowed || !can_save {
                    return Err("Finish or discard pending work before restarting".into());
                }
                link.as_deref_mut()
                    .ok_or("Restart requires a server")?
                    .restart_live_map()?;
                studio.ticket += 1;
                studio.status = "Restart requested. Verify after reconnecting.".into();
                Ok(())
            })(),
            "cancel" => {
                studio.preview = None;
                studio.status = "Preview discarded".into();
                studio.ticket += 1;
                Ok(())
            }
            "save" if can_save && allowed && link.is_none() => s
                .save_to(&s.path)
                .map(|_| {
                    studio.status = "Saved offline".into();
                })
                .map_err(|e| e.to_string()),
            "save" | "checkpoint" | "restore" if !can_save || !allowed => {
                Err("Finish or discard pending work before saving".into())
            }
            "checkpoint" | "restore" => (|| {
                let name = r.message.as_deref().ok_or("Missing checkpoint name")?;
                if !crate::sim::maps::design_data::valid_id(name)
                    || !crate::sim::maps::valid_slug(&s.file.id)
                {
                    return Err("Invalid checkpoint name".into());
                }
                let dir = PathBuf::from("map-saves")
                    .join("checkpoints")
                    .join(&s.file.id);
                let path = dir.join(format!("{name}.json"));
                if r.op == "checkpoint" {
                    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
                    if path.exists() {
                        return Err("Checkpoint already exists".into());
                    }
                    s.save_to(&path).map_err(|e| e.to_string())?;
                    studio.status = format!("Saved checkpoint {name}");
                } else {
                    let old = EditorSession::open(s.level, path).map_err(|e| e.to_string())?;
                    let op = crate::net::editing::assembly::restore(&s.file, &old.file)?;
                    studio.preview = Some((
                        Patch {
                            operation: Some(op),
                            ..default()
                        },
                        None,
                    ));
                    studio.ticket += 1;
                    studio.status = format!("Restore checkpoint {name} / Enter apply");
                }
                Ok(())
            })(),
            "clarify" if !studio.brief.is_empty() => {
                studio.ticket += 1;
                studio.status = r
                    .message
                    .as_deref()
                    .unwrap_or_default()
                    .chars()
                    .filter(|c| !c.is_control())
                    .take(140)
                    .collect();
                studio.brief.clear();
                Ok(())
            }
            "stage" if r.patch.as_ref().is_some_and(|p| p.operation.is_some()) => (|| {
                let patch = r.patch.unwrap();
                if let Some(crate::net::editing::assembly::Operation::Mesh { edit }) =
                    &patch.operation
                {
                    mesh_inspect::check(edit, meshes.as_deref(), &addresses)?;
                }
                crate::net::editing::preview(
                    s,
                    &map,
                    &player,
                    serde_json::from_value(studio.pose["eye"].clone())
                        .map_err(|e| e.to_string())?,
                    serde_json::from_value(studio.pose["forward"].clone())
                        .map_err(|e| e.to_string())?,
                    studio.hit.map_or(usize::MAX, |h| h.surface),
                    &patch,
                )?;
                studio.preview = Some((patch, None));
                studio.ticket += 1;
                studio.brief.clear();
                studio.status = "Object edit / Capture to inspect / Enter apply".into();
                Ok(())
            })(),
            "stage" | "edit" if r.patch.as_ref().is_some_and(|p| p.remove_object.is_some()) => {
                studio.stage_removal(r.patch.unwrap(), &s.file, &map)
            }
            "stage" if r.patch.as_ref().is_some_and(|p| p.tile.is_some()) => (|| {
                let patch = r.patch.unwrap();
                let eye = serde_json::from_value(studio.pose["eye"].clone())
                    .map_err(|e| e.to_string())?;
                let id = crate::net::editing::texture_target(
                    &s.file,
                    eye,
                    patch.texture_index,
                    studio.hit.map(|h| h.surface),
                )?;
                crate::sim::maps::surface_tile(patch.tile.as_deref().ok_or("Missing JPEG")?)
                    .map_err(|e| e.to_string())?;
                studio.preview = Some((patch, None));
                studio.ticket += 1;
                studio.brief.clear();
                studio.status = format!(
                    "Texture {} #{id} / Enter apply / Esc cancel",
                    s.file.solids[id].name
                );
                Ok(())
            })(),
            "confirm" => {
                if let Some((patch, _)) = studio.preview.take() {
                    studio.submit(
                        link.as_deref_mut(),
                        s,
                        &mut map,
                        &player,
                        Some(patch),
                        Some(r.id),
                    )
                } else {
                    Err("No pending preview".into())
                }
            }
            "edit" | "stage"
                if r.patch
                    .as_ref()
                    .is_some_and(|p| p.site.is_some() || p.tile.is_some()) =>
            {
                Err("Stage this change first".into())
            }
            "stage" if r.patch.as_ref().is_some_and(|p| !p.decorations.is_empty()) => (|| {
                let patch = r.patch.unwrap();
                let point = studio.anchor.ok_or("Pin a surface or detail first")?;
                let changes =
                    crate::net::editing::revised_details(&s.file, point, &patch.decorations)?;
                studio.status = format!(
                    "Change {} existing details / Enter apply / Esc cancel",
                    changes.len()
                );
                studio.preview = Some((patch, None));
                studio.ticket += 1;
                studio.brief.clear();
                Ok(())
            })(
            ),
            "stage" if r.patch.as_ref().is_some_and(|p| p.action.is_none()) => {
                studio.preview = Some((r.patch.unwrap(), None));
                studio.ticket += 1;
                studio.brief.clear();
                studio.status = "Pending surface edit / Enter apply / Esc cancel".into();
                Ok(())
            }
            "stage" | "edit" if r.patch.is_some() => studio.submit(
                link.as_deref_mut(),
                s,
                &mut map,
                &player,
                r.patch,
                Some(r.id),
            ),
            _ => Err("Unknown design request".into()),
        };
        let response = match change {
            Err(e) => {
                if r.selection == Some(studio.ticket) {
                    studio.status = e.clone();
                }
                json!({"error":e})
            }
            Ok(()) => {
                if studio.brief.is_empty() && matches!(r.op.as_str(), "clarify" | "stage" | "edit")
                {
                    studio.remember(prior);
                }
                let preview = studio.preview.as_ref().map(|(patch, plan)| {
                    if let Some(plan) = plan {
                        let indices = if plan.indices.is_empty() {
                            (plan.start..plan.start + plan.parts.len()).collect::<Vec<_>>()
                        } else {
                            plan.indices.clone()
                        };
                        json!({"site":plan.site,"parts":plan.parts.len(),"indices":indices})
                    } else if let Some(id) = &patch.remove_object {
                        json!({"kind":"remove","object_id":id})
                    } else if patch.operation.is_some(){json!({"kind":"object"})
                    } else if patch.tile.is_some() {
                        json!({"kind":"texture","index":patch.texture_index.or(studio.hit.map(|h|h.surface))})
                    } else {
                        json!(patch)
                    }
                });
                let scene_object = pinned_object(&s.file.scene_objects, studio.hit)
                    .map(|(id, object)| json!({"id":id,"label":object.label}));
                let mut result = json!({
                   "layers":{"active":active_layer(&s.file),"names":layer_names(&s.file)},
                   "status":studio.status,"selection":studio.ticket, "scene_object":scene_object, "conversation":studio.conversation, "timeline":{"steps":studio.log,"cursor":studio.cursor},
                   "preview":preview, "pose":studio.pose, "profile":studio.profile,"auto_apply":!agent.review,
                   "index":studio.target, "solid":studio.target.and_then(|i|s.file.solids.get(i)), "brief":studio.brief,
                   "aimed_detail":studio.aimed
                });
                if r.op == "catalog" {
                    let start = r
                        .message
                        .as_deref()
                        .and_then(|s| s.parse::<usize>().ok())
                        .unwrap_or_default();
                    result = catalog(&s.file, studio.ticket, start);
                }
                if r.op == "nearby"
                    && let Ok(eye) = serde_json::from_value(studio.pose["eye"].clone())
                {
                    let baseline = studio.baseline.unwrap_or_else(|| counts(&s.file));
                    result["vicinity"] = nearby(&s.file, eye, studio.anchor, baseline);
                }
                result
            }
        };
        if studio.pending.is_none()
            && let Err(e) = studio.reply(r.id, response)
        {
            studio.status = e.to_string();
        }
    }
    if capture.rendered().is_some() || (!visible && capture.job.is_none()) {
        return;
    }
    if let Some((_, Some(plan))) = &studio.preview {
        for piece in &plan.parts {
            gizmos.cube(
                Transform {
                    translation: piece.pos.into(),
                    rotation: Quat::from_array(piece.rot),
                    scale: piece.size.into(),
                },
                Color::srgb(0.35, 1., 0.65),
            );
        }
    }
    if let Some((patch, None)) = &studio.preview {
        let green = Color::srgb(0.35, 1., 0.65);
        if let Some(id) = &patch.remove_object
            && let Some(object) = s.file.scene_objects.get(id)
            && !object.removed
        {
            let solid = &s.file.solids[object.solid];
            gizmos.cube(
                Transform {
                    translation: solid.pos.into(),
                    rotation: Quat::from_array(solid.rot),
                    scale: Vec3::from_array(solid.size) + Vec3::splat(0.06),
                },
                Color::srgb(1., 0.25, 0.15),
            );
        }
        if let Some(hit) = studio.hit {
            for part in &patch.parts {
                if let Ok((center, rotation)) = part.pose(hit.point, hit.normal) {
                    gizmos.cube(
                        Transform {
                            translation: center,
                            rotation,
                            scale: part.size(),
                        },
                        green,
                    );
                }
            }
        }
        for change in &patch.decorations {
            if let Some(d) = s.file.decorations.get(change.index) {
                gizmos.cube(
                    Transform {
                        translation: Vec3::from_array(d.pos),
                        rotation: Quat::from_array(d.rot),
                        scale: Vec3::from_array(change.size.unwrap_or(d.size)) + 0.012,
                    },
                    green,
                );
            }
        }
    }
    let highlighted = studio
        .preview
        .as_ref()
        .and_then(|(p, _)| p.texture_index)
        .or(studio.target);
    if let Some(i) = highlighted {
        let solid = &s.file.solids[i];
        gizmos.cube(
            Transform {
                translation: Vec3::from_array(solid.pos),
                rotation: Quat::from_array(solid.rot),
                scale: Vec3::from_array(solid.size) + Vec3::splat(0.012),
            },
            Color::srgb(1., 0.65, 0.3),
        );
    }
    if highlighted.is_none()
        && let Some(hit) = studio.hit
    {
        gizmos.sphere(
            Isometry3d::from_translation(hit.point),
            0.065,
            Color::srgb(1., 0.65, 0.3),
        );
    }
    if !visible {
        return;
    }
    let waiting = !studio.brief.is_empty() && studio.status == WAITING;
    if waiting {
        spinner.1.rotation =
            Rot2::radians((time.elapsed_secs_f64() * 8.0 % std::f64::consts::TAU) as f32);
    }
    let display = if waiting {
        Display::Flex
    } else {
        Display::None
    };
    if spinner.0.display != display {
        spinner.0.display = display;
    }
    for (Label(n), mut t) in &mut labels {
        let line = match n {
            0 => format!(
                "/// {}   /   {}   /   {}",
                if studio.online { "LIVE EDIT" } else { "DESIGN" },
                map.title(),
                if let Some(name) = studio.profiles.get(studio.profile) {
                    name.as_str()
                } else if studio.dir.is_some() {
                    "MCP"
                } else {
                    "LOCAL INPUT"
                }
            ),
            1 if let Some((id, object)) = pinned_object(&s.file.scene_objects, studio.hit) => {
                format!("{}   /   {id}", object.label)
            }
            1 => match studio.target {
                Some(i) => {
                    let b = &s.file.solids[i];
                    format!(
                        "{} #{}   /   {:.2} x {:.2} x {:.2} m",
                        b.name, i, b.size[0], b.size[1], b.size[2]
                    )
                }
                None => format!(
                    "{}   /   Surface pin",
                    studio.pose["hit"]["surface"].as_str().unwrap_or("No hit")
                ),
            },
            2 if studio.preview.is_some() && studio.line.is_empty() => {
                "Review change before applying".into()
            }
            2 if !studio.line.is_empty() => format!("{}_", studio.line),
            2 if !studio.brief.is_empty() => studio.brief.clone(),
            2 if pinned_object(&s.file.scene_objects, studio.hit).is_some() => {
                "Remove this object".into()
            }
            2 if studio.target.is_some() => "Make this brick and 3 m tall".into(),
            2 if studio.hit.is_some_and(|h| h.name == "trunk") => "More leaves".into(),
            2 => "Describe a change here...".into(),
            3 => studio.status.clone(),
            6 => format!(
                "{}   {}",
                if studio.online {
                    "Save local copy"
                } else {
                    "Save map"
                },
                if cfg!(target_os = "macos") {
                    "Cmd+S"
                } else {
                    "Ctrl+S"
                }
            ),
            8 => format!(
                "Layer  /  {}   ·   Ctrl/Cmd+L cycle   ·   /layer",
                active_layer(&s.file)
            ),
            7 => "Save on server".into(),
            5 => history_text(&studio.log, studio.cursor),
            _ if !studio.profiles.is_empty() => {
                "Ctrl/Cmd+P agent   /   F7 walk   /   F6 tools".into()
            }
            _ if studio.online => "F7 walk  /  Shift+F7 recall  /  /edit off to end".into(),
            _ => "F7 walk   /   Shift+F7 recall   /   F6 tools".into(),
        };
        if t.0 != line {
            t.0 = line;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::Level;

    #[test]
    fn switching_designs_invalidates_pins_even_with_equal_geometry_counts() {
        let level = Level::Range;
        let mut s = EditorSession::open(level, crate::sim::maps::path(level)).unwrap();
        let mut map = s.file.to_range(level).unwrap();
        let player = Player::default();
        let mut studio = Studio {
            pose: view(
                &map,
                &player,
                player.feet + Vec3::Y * 1.55,
                Vec3::NEG_Z,
                None,
            ),
            target: Some(0),
            aimed: Some(0),
            ..default()
        };
        for (command, name) in [
            ("new Dense woods", "Dense woods"),
            ("use base", "base"),
            ("use Dense woods", "Dense woods"),
        ] {
            let patch = Patch {
                layer: Some(layer_command(command).unwrap()),
                independent: true,
                ..default()
            };
            studio
                .submit(None, &mut s, &mut map, &player, Some(patch), None)
                .unwrap();
            assert_eq!(active_layer(&s.file), name);
            assert!(studio.target.is_none() && studio.aimed.is_none());
            assert!(studio.log.is_empty());
        }
        assert!(layer_command("promote Dense woods").is_err());
    }

    #[test]
    fn screenshots_keep_the_player_view_or_orbit_the_pin_within_reach() {
        let cam = Transform::from_xyz(0., 1., 5.).looking_at(Vec3::Y, Vec3::Y);
        let pin = Some(Vec3::Y);
        let none = CaptureView::default();
        assert!(
            capture_pose(&none, &cam, 1.05, pin, None)
                .unwrap()
                .is_none()
        );
        // The player stands on +Z. A quarter turn counterclockwise seen from
        // above puts the camera on +X, looking back at the pin.
        let side = CaptureView {
            orbit_yaw_deg: Some(90.),
            orbit_pitch_deg: Some(0.),
            distance_m: Some(4.),
            ..default()
        };
        let (pose, fov) = capture_pose(&side, &cam, 1.05, pin, None).unwrap().unwrap();
        assert!(
            pose.translation.distance(vec3(4., 1., 0.)) < 1e-4,
            "{pose:?}"
        );
        assert!(pose.forward().dot(Vec3::NEG_X) > 0.999);
        assert!((fov - 1.05).abs() < 1e-5);
        // Straight down still has a usable up vector.
        let top = CaptureView {
            orbit_pitch_deg: Some(89.),
            ..default()
        };
        let (pose, _) = capture_pose(&top, &cam, 1.05, pin, None).unwrap().unwrap();
        assert!(pose.rotation.is_finite() && pose.forward().y < -0.99);
        for bad in [
            CaptureView {
                eye: Some(vec3(0., 1., 60.)),
                ..default()
            },
            CaptureView {
                eye: Some(vec3(1., 1., 1.)),
                distance_m: Some(3.),
                ..default()
            },
            CaptureView {
                fov_deg: Some(5.),
                ..default()
            },
        ] {
            assert!(capture_pose(&bad, &cam, 1.05, pin, None).is_err());
        }
    }

    #[test]
    fn walking_keeps_the_ticket_through_staging_and_cancel_invalidates_it() {
        let mut s = Studio {
            brief: "Add a shelter".into(),
            ..default()
        };
        let ticket = s.ticket;
        s.hide(false);
        assert!(s.detached);
        assert_eq!(s.ticket, ticket);
        assert_eq!(s.brief, "Add a shelter");
        s.preview = Some((Patch::default(), None));
        s.brief.clear();
        s.hide(false);
        assert!(s.detached && s.preview.is_some());
        s.hide(true);
        assert!(!s.detached && s.preview.is_none() && s.ticket != ticket);
    }
    #[test]
    fn followup_includes_the_request_and_question_until_reset() {
        let mut s = Studio {
            status: "How many posts?".into(),
            ..default()
        };
        s.remember("Add a structure here".into());
        assert_eq!(
            s.conversation[0],
            json!({"user":"Add a structure here","assistant":"How many posts?"})
        );
        for i in 0..7 {
            s.remember(i.to_string());
        }
        assert_eq!(s.conversation.len(), 6);
        s.reset_history();
        assert!(s.conversation.is_empty());
    }
    #[test]
    fn history_keeps_future_edits_and_moves_the_marker_in_arrow_order() {
        let edits = ["Paint".into(), "Resize".into()];
        for cursor in 0..=2 {
            let text = history_text(&edits, cursor);
            let rows: Vec<_> = text.lines().skip(1).collect();
            assert_eq!(rows.len(), 3);
            assert!(rows[2 - cursor].starts_with('>'));
            assert!(rows[2].ends_with("00  Starting point"));
            assert!(rows[1].ends_with("01  Paint"));
            assert!(rows[0].ends_with("02  Resize"));
        }
        let long = vec!["Change".into(); 10];
        assert!(history_text(&long, 5).contains("... 1 newer\n  09  Change"));
        assert!(
            history_text(&long, 6)
                .ends_with("> 06  Change\n     ... 5 earlier\n  00  Starting point")
        );
        assert!(history_text(&long, 7).contains("> 07  Change\n  06  Change"));
    }

    #[test]
    fn history_moves_once_per_shift_arrow_and_ignores_text_undo() {
        use KeyCode::*;
        for (shift, key, expected) in [(ShiftLeft, ArrowUp, 1), (ShiftRight, ArrowDown, -1)] {
            let mut keys = ButtonInput::default();
            keys.press(key);
            assert_eq!(history_step(&keys), None);
            keys.reset_all();
            keys.press(shift);
            keys.press(key);
            assert_eq!(history_step(&keys), Some(expected));
            keys.clear();
            assert_eq!(history_step(&keys), None);
        }
        for modifier in [ControlLeft, SuperRight] {
            let mut keys = ButtonInput::default();
            keys.press(modifier);
            keys.press(KeyZ);
            assert_eq!(history_step(&keys), None);
            keys.press(ShiftRight);
            keys.press(ArrowUp);
            assert_eq!(history_step(&keys), None);
        }
    }

    #[test]
    fn design_keyboard_consumes_shortcuts_and_restores_held_modifiers() {
        let mut app = App::new();
        app.init_resource::<CapturedKeys>()
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<LevelEditor>()
            .add_systems(PreUpdate, capture_keyboard)
            .add_systems(Last, restore_keyboard);
        let world = app.world_mut();
        world.resource_mut::<LevelEditor>().designing = true;
        let mut keys = world.resource_mut::<ButtonInput<KeyCode>>();
        keys.press(KeyCode::SuperLeft);
        for k in [
            KeyCode::KeyK,
            KeyCode::F2,
            KeyCode::F8,
            KeyCode::Tab,
            KeyCode::Enter,
        ] {
            keys.press(k);
        }
        world.run_schedule(PreUpdate);
        let hidden = world.resource::<ButtonInput<KeyCode>>();
        assert_eq!(hidden.get_pressed().count(), 0);
        assert_eq!(hidden.get_just_pressed().count(), 0);
        world.run_schedule(Last);
        let mut keys = world.resource_mut::<ButtonInput<KeyCode>>();
        assert!(keys.pressed(KeyCode::SuperLeft));
        keys.reset_all();
        keys.press(KeyCode::Escape);
        world.resource_mut::<LevelEditor>().designing = false;
        world.run_schedule(PreUpdate);
        assert!(
            !world
                .resource::<ButtonInput<KeyCode>>()
                .just_pressed(KeyCode::Escape)
        );
        world.run_schedule(Last);
        let mut keys = world.resource_mut::<ButtonInput<KeyCode>>();
        keys.reset_all();
        keys.press(KeyCode::KeyK);
        world.run_schedule(PreUpdate);
        assert!(
            world
                .resource::<ButtonInput<KeyCode>>()
                .just_pressed(KeyCode::KeyK)
        );
    }

    #[test]
    fn embassy_bin_pin_can_edit_visible_parts_without_replacing_collision() {
        use crate::sim::maps::Shape;
        let level = Level::Embassy;
        let mut s = EditorSession::open(level, crate::sim::maps::path(level)).unwrap();
        let mut map = s.file.to_range(level).unwrap();
        // The Main Street bin is dressed over a collision-only box.
        let eye = vec3(18.55, 1.557, 6.5);
        let dir = (vec3(18.55, 0.5, 8.3) - eye).normalize();
        let player = Player {
            feet: eye - Vec3::Y * 1.55,
            ..default()
        };
        let hit = map.ray(eye, dir, 10.).unwrap();
        assert!(s.file.solids[hit.surface].collision_only);
        let anchor = crate::net::editing::detail_anchor(&s.file, eye, dir, hit.point);
        let context = nearby(&s.file, eye, Some(anchor), counts(&s.file));
        let post = context["decorations"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| {
                p["shape"] == "cylinder" && (p["pos"][0].as_f64().unwrap() - 18.55).abs() < 0.01
            })
            .unwrap();
        let i = post["index"].as_u64().unwrap() as usize;
        let before = s.file.decorations.clone();
        let mut live = Live::default();
        // Repaint the rim and slats without touching the liner.
        let mut painted = before.clone();
        let mut edits = Vec::new();
        for (id, prop) in painted.iter_mut().enumerate() {
            if prop.material.color == 0x004225
                && Vec3::from_array(prop.pos).distance(vec3(18.55, 0.332, 8.3)) < 0.5
            {
                assert!(
                    context["decorations"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .any(|v| v["index"] == id)
                );
                prop.material.color = 0xff0000;
                edits.push(json!({"index":id,"color":0xff0000}));
            }
        }
        assert_eq!(edits.len(), 18);
        for (patch, expected) in [
            (json!({"decorations":edits}), &painted),
            (json!({"step":-1}), &before),
        ] {
            live.offline(
                &mut s,
                &mut map,
                &player,
                eye,
                dir,
                hit.surface,
                Some(serde_json::from_value(patch).unwrap()),
            )
            .unwrap();
            assert!(&s.file.decorations == expected);
            assert!(matches!(
                map.5.live_edit,
                Some((_, crate::sim::maps::VisualChange::Details))
            ));
        }
        for change in [
            json!({"decorations":[{"index":i,"shape":"rounded_cylinder","flat_face":"negative_x","color":12345}]}),
            json!({"step":-1}),
            json!({"step":1}),
        ] {
            let undo = change["step"] == -1;
            live.offline(
                &mut s,
                &mut map,
                &player,
                eye,
                dir,
                hit.surface,
                Some(serde_json::from_value(change).unwrap()),
            )
            .unwrap();
            let mut expected = before.clone();
            if !undo {
                expected[i].shape = Shape::Half {
                    source: crate::sim::maps::Primitive::RoundedCylinder,
                    face: crate::sim::maps::FaceAxis::NegativeX,
                };
                expected[i].material.color = 12345;
            }
            assert_eq!(s.file.decorations.len(), expected.len());
            assert!(s.file.decorations == expected);
            assert_eq!(map.ray(eye, dir, 10.).unwrap().surface, hit.surface);
        }
    }

    #[test]
    fn short_requests_are_relative_but_never_guess_at_negation() {
        assert_eq!(
            quick("Make it a bit lower", 2.).unwrap().height_m,
            Some(1.75)
        );
        assert_eq!(
            quick("make this brik", 2.).unwrap().material.as_deref(),
            Some("brick")
        );
        assert!(quick("don't make this brick", 2.).is_none());
        assert!(quick("wood or metal", 2.).is_none());
        assert!(matches!(
            quick("Somewhere in this vicinity, add a new building.", 0.)
                .unwrap()
                .action,
            Some(Action::Building)
        ));
    }

    #[test]
    fn repeated_solids_expand_in_one_edit_and_validate_every_copy() {
        let level = Level::Range;
        let s = EditorSession::open(level, crate::sim::maps::path(level)).unwrap();
        let map = s.file.to_range(level).unwrap();
        let plan = |count, delta: f32| {
            let action: Action = serde_json::from_value(json!({"kind":"create","boxes":[{
                "center":[-5,1,-3],"size":[0.02,1,0.02],"material":"wood",
                "repeat":{"count":count,"delta":[delta,0,0]}
            }]}))
            .unwrap();
            s.plan(&map, Vec3::ZERO, Vec3::NEG_Z, &action, None)
        };
        let row = plan(200, 0.05).unwrap();
        assert_eq!(row.parts.len(), 200);
        assert!((row.parts[199].pos[0] - 4.95).abs() < 0.001);
        assert!(plan(200, 0.5).is_err());
        assert_eq!(plan(1200, 0.012).unwrap().parts.len(), 1200);
        assert!(plan(crate::sim::maps::MAX_SOLIDS + 1, 0.012).is_err());
    }

    #[test]
    fn vicinity_edits_are_atomic_and_a_new_branch_discards_redo() {
        let level = Level::Range;
        let mut s = EditorSession::open(level, crate::sim::maps::path(level)).unwrap();
        let mut map = s.file.to_range(level).unwrap();
        let player = Player::default();
        let eye = player.feet + Vec3::Y * 1.55;
        let dir = vec3(2., 0., -1.).normalize();
        let mut studio = Studio {
            pose: view(&map, &player, eye, dir, None),
            ..default()
        };
        let n = s.file.solids.len();
        let perform =
            |studio: &mut Studio, s: &mut EditorSession, map: &mut Range, patch: Patch| {
                studio.submit(None, s, map, &player, Some(patch), None)?;
                if let Some((patch, _)) = studio.preview.take() {
                    studio.submit(None, s, map, &player, Some(patch), None)?;
                }
                Ok::<_, String>(())
            };
        let step = |i| Patch {
            step: Some(i),
            ..default()
        };
        perform(
            &mut studio,
            &mut s,
            &mut map,
            quick("add a chair", 0.).unwrap(),
        )
        .unwrap();
        let original = s.file.solids[n..].to_vec();
        assert_eq!(original.len(), 6);
        let movement = relative_move("move the chair 50 cm to the left", &s, eye, None).unwrap();
        perform(&mut studio, &mut s, &mut map, movement).unwrap();
        for (old, new) in original.iter().zip(&s.file.solids[n..]) {
            assert!(
                (Vec3::from_array(old.pos) - dir.cross(Vec3::Y) * 0.5).distance(new.pos.into())
                    < 0.0001
            );
        }
        let moved = map.4;
        perform(&mut studio, &mut s, &mut map, step(-1)).unwrap();
        assert_eq!(&s.file.solids[n..], original);
        let err = perform(&mut studio, &mut s, &mut map, step(DELETE_STEP)).unwrap_err();
        assert!(err.contains("later edit"));
        assert_eq!(studio.cursor, 1);
        assert_eq!(&s.file.solids[n..], original);
        perform(&mut studio, &mut s, &mut map, step(1)).unwrap();
        assert_eq!(map.4, moved);
        perform(&mut studio, &mut s, &mut map, step(-1)).unwrap();
        perform(
            &mut studio,
            &mut s,
            &mut map,
            quick("add a building nearby", 0.).unwrap(),
        )
        .unwrap();
        assert!(s.file.solids.len() > n + 6);
        assert!(perform(&mut studio, &mut s, &mut map, step(1)).is_err());
        perform(&mut studio, &mut s, &mut map, step(-1)).unwrap();
        assert_eq!(&s.file.solids[n..], original);
        perform(&mut studio, &mut s, &mut map, step(DELETE_STEP)).unwrap();
        assert_eq!(s.file.solids.len(), n);
        assert_eq!(studio.cursor, 0);
        assert_eq!(studio.log.len(), 1);
        perform(&mut studio, &mut s, &mut map, step(1)).unwrap();
        assert!(s.file.solids.len() > n);
        perform(&mut studio, &mut s, &mut map, step(-1)).unwrap();
        assert_eq!(s.file.solids.len(), n);
    }

    #[test]
    fn preview_changes_geometry_and_revision_and_undo_restores_both() {
        let level = Level::Range;
        let mut s = EditorSession::open(level, crate::sim::maps::path(level)).unwrap();
        let mut map = s
            .place_solid("wall", vec3(0., 0., -8.), vec3(4., 2., 0.4), 0., 0x958c76)
            .unwrap();
        let i = s.file.solids.len() - 1;
        let mut studio = Studio {
            target: Some(i),
            ..default()
        };
        let p = Player {
            feet: vec3(0., 0., -6.),
            ..default()
        };
        let eye = p.feet + Vec3::Y * 1.55;
        studio.hit = map.ray(eye, Vec3::NEG_Z, 10.);
        studio.pose = view(&map, &p, eye, Vec3::NEG_Z, studio.hit);
        for phrase in ["wood", "make this brick and 3 m tall", "height 13"] {
            let rev = map.4;
            let result = studio.submit(None, &mut s, &mut map, &p, quick(phrase, 2.), None);
            if phrase == "height 13" {
                assert!(result.is_err());
                assert_eq!(rev, map.4);
            } else {
                result.unwrap();
                assert_ne!(rev, map.4);
            }
        }
        let ray = |map: &Range| {
            map.ray(vec3(0., 2.6, -7.5), Vec3::NEG_Z, 1.)
                .map(|h| h.surface)
        };
        assert_eq!(ray(&map), Some(i));
        assert_eq!(s.file.solids[i].pos[1], 1.5);
        studio
            .submit(None, &mut s, &mut map, &p, None, None)
            .unwrap();
        assert_eq!(ray(&map), None);
        assert_eq!(s.file.solids[i].name, "wood");
    }
    #[test]
    fn foliage_and_custom_details_undo_without_changing_collision() {
        let level = Level::Range;
        let mut s = EditorSession::open(level, crate::sim::maps::path(level)).unwrap();
        let original = serde_json::to_vec(&s.file).unwrap();
        let map = s.file.to_range(level).unwrap();
        let trunk = map.ray(vec3(9., 1.55, -10.), Vec3::NEG_Z, 20.).unwrap();
        assert_eq!(trunk.name, "trunk");
        let ground = map.ray(vec3(0., 1.55, 0.), Vec3::NEG_Y, 3.).unwrap();
        let angled = json!({"shape":"cone","size":[0.08,0.3,0.08],"offset":[0.,0.4,0.],"color":123,"roll_deg":90});
        let group =
            |n| serde_json::from_value::<Patch>(json!({"parts":vec![angled.clone();n]})).unwrap();
        assert!(
            s.paint(ground, group(crate::sim::maps::MAX_DECORATIONS + 1), &map)
                .is_err()
        );
        let remaining = crate::sim::maps::MAX_DECORATIONS - s.file.decorations.len();
        s.paint(ground, group(remaining), &map).unwrap();
        assert_eq!(s.file.decorations.len(), crate::sim::maps::MAX_DECORATIONS);
        let tip = Quat::from_array(s.file.decorations.last().unwrap().rot) * Vec3::Y;
        assert!(tip.distance(Vec3::NEG_X) < 1e-5);
        s.undo().unwrap();
        assert_eq!(serde_json::to_vec(&s.file).unwrap(), original);
        for (hit, edit) in [
            (trunk, quick("more leaves", 0.).unwrap()),
            (ground, quick("different grass", 0.).unwrap()),
            (
                ground,
                serde_json::from_str(
                    r#"{"parts":[{"shape":"box","size":[1,1,1],"offset":[0,0.5,0],"color":123}]}"#,
                )
                .unwrap(),
            ),
        ] {
            let built = s.paint(hit, edit, &map).unwrap();
            assert_eq!(built.0.len(), map.0.len());
            assert_ne!(serde_json::to_vec(&s.file).unwrap(), original);
            s.undo().unwrap();
            assert_eq!(serde_json::to_vec(&s.file).unwrap(), original);
        }
        assert!(
            s.paint(trunk, quick("tall grass", 0.).unwrap(), &map)
                .is_err()
        );
    }
}
