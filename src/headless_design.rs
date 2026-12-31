//! A terminal designer is a normal multiplayer peer with an independent
//! camera. The server owns authentication, history and all durable edits.
use super::{
    net::{
        Client, Input,
        editing::{self, EditorSession, Patch, inspection::*},
    },
    sim::{
        Player, Range,
        maps::{self, MapFile},
    },
};
use bevy::prelude::*;
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    fs, io,
    path::PathBuf,
    time::{Duration, Instant},
};
#[path = "design_geometry.rs"]
mod geometry;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[derive(Deserialize)]
struct Request {
    id: u64,
    op: String,
    selection: Option<u64>,
    message: Option<String>,
    view: Option<CaptureView>,
    patch: Option<Patch>,
}

struct Designer {
    link: Client,
    command: Option<Instant>,
    map: Range,
    player: Player,
    session: EditorSession,
    base: [usize; 3],
    ticket: u64,
    camera: Transform,
    draft: Option<(Patch, MapFile)>,
    logs: LayerLogs,
    steps: Vec<String>,
    cursor: usize,
    dir: PathBuf,
    art: geometry::Art,
}

impl Designer {
    fn invalidate(&mut self) {
        self.ticket = self.ticket.wrapping_add(1);
        self.draft = None;
    }

    fn tick(&mut self) -> Result<bool> {
        let cmd = Input {
            yaw: self.player.yaw,
            pitch: self.player.pitch,
            ..default()
        };
        let editing = self.link.editing();
        self.link.update(cmd, &mut self.player, &mut self.map)?;
        if self.link.map_switching().is_some() || self.link.error.is_some() {
            return Err("Map changed or connection lost. Restart design.".into());
        }
        if editing != self.link.editing() {
            self.invalidate();
        }
        let mut ours = false;
        let edits = self.link.take_edits();
        if !edits.is_empty() {
            let mut next = self.link.editor_session()?;
            if editing::active_layer(&self.session.file) != editing::active_layer(&next.file)
                && let Some(from) = LayerLogs::leaving(&mut self.session.file)
            {
                self.logs
                    .switch(from, &mut next.file, &mut self.steps, &mut self.cursor);
            }
            self.session = next;
            self.invalidate();
        }
        for (author, step) in edits {
            ours |= author == self.link.id;
            match step {
                editing::LAYER_STEP => {
                    self.base = editing::counts(&self.session.file);
                }
                editing::NEW_STEP => {
                    self.steps.truncate(self.cursor);
                    self.steps.push(self.link.player_name(author));
                    self.cursor += 1;
                }
                1 => self.cursor = (self.cursor + 1).min(self.steps.len()),
                _ => self.cursor = self.cursor.saturating_sub(1),
            }
        }
        Ok(ours)
    }

    fn wait<T>(
        &mut self,
        mut check: impl FnMut(&mut Self, bool) -> Result<Option<T>>,
    ) -> Result<T> {
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(8) {
            std::thread::sleep(Duration::from_secs_f32(super::net::DT));
            let landed = self.tick()?;
            if let Some(value) = check(self, landed)? {
                return Ok(value);
            }
        }
        self.invalidate();
        Err("No server confirmation. Inspect the session before retrying.".into())
    }

    // Login, edit mode and save share the server's one-second chat gate.
    // Keep consuming snapshots while waiting for the next command slot.
    fn command_slot(&mut self) -> Result<()> {
        if let Some(sent) = self.command {
            self.wait(|_, _| Ok((sent.elapsed() >= Duration::from_millis(1100)).then_some(())))?;
        }
        self.command = Some(Instant::now());
        Ok(())
    }

    fn access(&mut self, action: &str) -> Result<Value> {
        if action == "on" && !self.link.admin() {
            let password = std::env::var("FC_DESIGN_ADMIN_PASSWORD").map_err(
                |_| "Admin required. Set FC_DESIGN_ADMIN_PASSWORD before starting the bridge.",
            )?;
            if password.is_empty() || password.chars().any(char::is_whitespace) {
                return Err("Invalid admin password format".into());
            }
            self.command_slot()?;
            self.link.say(format!("/login {password}"));
            self.wait(|s, _| Ok(s.link.admin().then_some(())))
                .map_err(|_| "Server did not grant admin access")?;
        }
        if matches!(action, "on" | "off") && self.link.editing() != (action == "on") {
            self.command_slot()?;
            self.link.say(format!("/edit {action}"));
            self.wait(|s, _| Ok((s.link.editing() == (action == "on")).then_some(())))?;
        }
        Ok(
            json!({"online":true,"headless":true,"admin":self.link.admin(),"editing":self.link.editing(),"map":self.session.file.id}),
        )
    }

    fn inspect(&self, local: bool) -> Value {
        let eye = self.camera.translation;
        let dir = *self.camera.forward();
        let hit = self.map.ray(eye, dir, 250.);
        let f = &self.session.file;
        let mut pose = view(&self.map, &self.player, eye, dir, hit);
        pose["independent"] = json!(true);
        pose["surface"] = self.art.pick(f, eye, dir, hit);
        let index = hit.map(|h| h.surface).filter(|i| *i < f.solids.len());
        let aimed = editing::aimed_detail(f, eye, dir, hit.map_or(250., |h| eye.distance(h.point)));
        let mut reply = json!({"headless":true,"layers":{"active":editing::active_layer(f),"names":editing::layer_names(f)},"aimed_detail":aimed.map(|(i,_)|i),"selection":self.ticket,"scene_object":pose["scene_object"],"pose":pose,
            "timeline":{"steps":self.steps,"cursor":self.cursor},"index":index,"solid":index.map(|i|&f.solids[i]),
            "preview":self.draft.as_ref().map(|(_,m)|json!({"solids":m.solids.len(),"decorations":m.decorations.len(),"decals":m.decals.len()}))});
        if local {
            let anchor = aimed.map(|(_, t)| eye + dir * t).or(hit.map(|h| h.point));
            reply["vicinity"] = nearby(f, eye, anchor, self.base);
        }
        reply
    }

    fn handle(&mut self, r: Request) -> Result<Value> {
        let msg = r.message.as_deref().unwrap_or_default();
        if r.op == "editing" {
            return self.access(msg);
        }
        if r.op == "capture_drawing" {
            return Err("Drawing capture needs a graphical game client.".into());
        }
        if r.op == "look" {
            return Ok(self.inspect(false)["pose"].take());
        }
        if !self.link.editing() {
            return Err("Enable editing_session('on') first.".into());
        }
        let eye = self.camera.translation;
        let dir = *self.camera.forward();
        let hit = self.map.ray(eye, dir, 250.);
        let index = hit.map_or(usize::MAX, |h| h.surface);
        let f = &self.session.file;
        match r.op.as_str() {
            "pin" => {
                let v = r.view.unwrap_or_default();
                let origin = v.eye.unwrap_or(eye);
                let target = v.look_at.unwrap_or(origin + dir);
                if !origin.is_finite()
                    || origin.abs().max_element() > maps::MAX_COORD
                    || !target.is_finite()
                    || origin.distance(target) < 0.05
                {
                    return Err("Invalid design camera".into());
                }
                self.camera = Transform::from_translation(origin).looking_at(target, Vec3::Y);
                self.invalidate();
            }
            "inspect" | "nearby" => return Ok(self.inspect(r.op == "nearby")),
            "catalog" => return Ok(catalog(f, self.ticket, msg.parse().unwrap_or_default())),
            "capture" => {
                let v = r.view.unwrap_or_default();
                let point = hit.map(|h| h.point);
                let fov = 65_f32.to_radians();
                let (camera, angle) = capture_pose(&v, &self.camera, fov, point, point)?
                    .unwrap_or((self.camera, fov));
                let path = self.dir.join(format!("capture-{}.jpg", r.id));
                self.art.capture(
                    self.draft.as_ref().map_or(f, |(_, file)| file),
                    camera,
                    angle,
                    &path,
                )?;
                return Ok(
                    json!({"image":path,"render":"CPU geometry preview, approximate materials and shapes","preview":self.draft.is_some(),"selection":self.ticket}),
                );
            }
            _ if r.selection != Some(self.ticket) => {
                return Err("Stale selection. Inspect again.".into());
            }
            "survey" => {
                let radius: f32 = msg.parse()?;
                if !(1.0..=12.0).contains(&radius) {
                    return Err("Invalid radius".into());
                }
                let h = hit.ok_or("Aim at a surface")?;
                return Ok(survey(
                    f,
                    &self.map,
                    h,
                    radius,
                    &self.art.pick(f, eye, dir, hit)["target"],
                ));
            }
            "mesh" | "focus" => {
                return Err("Visual mesh selection requires a graphical client".into());
            }
            "stage"
                if matches!(
                    r.patch.as_ref().and_then(|p| p.operation.as_ref()),
                    Some(editing::assembly::Operation::Mesh { .. })
                ) =>
            {
                return Err("Mesh editing requires a graphical client".into());
            }
            "cancel" => self.invalidate(),
            "checkpoint" | "restore" | "stage" => {
                let mut patch = if r.op == "stage" {
                    r.patch.ok_or("Missing patch")?
                } else {
                    if !maps::design_data::valid_id(msg) || !maps::valid_slug(&f.id) {
                        return Err("Invalid checkpoint name".into());
                    }
                    let path = PathBuf::from("map-saves/checkpoints")
                        .join(&f.id)
                        .join(format!("{msg}.json"));
                    if r.op == "checkpoint" {
                        if path.exists() {
                            return Err("Checkpoint already exists".into());
                        }
                        self.session.save_to(&path)?;
                        return Ok(json!({"selection":self.ticket,"checkpoint":msg}));
                    }
                    let old = EditorSession::open(self.session.level, path)?;
                    Patch {
                        operation: Some(editing::assembly::restore(f, &old.file)?),
                        ..default()
                    }
                };
                if patch.step.is_some() {
                    return Err("Use step_history".into());
                }
                patch.independent = true;
                if let Some(action) = &patch.action {
                    patch.site = Some(self.session.plan(&self.map, eye, dir, action, None)?.site);
                }
                let (_, file) = editing::preview_map(
                    &self.session,
                    &self.map,
                    &self.player,
                    eye,
                    dir,
                    index,
                    &patch,
                )?;
                self.invalidate();
                self.draft = Some((patch, file));
            }
            "confirm" | "edit" => {
                let patch = if r.op == "confirm" {
                    self.draft.take().ok_or("Nothing staged")?.0
                } else if r.patch.as_ref().is_some_and(|p| p.layer.is_some()) {
                    if self.draft.is_some() {
                        return Err("Finish or discard the preview before changing layers".into());
                    }
                    Patch {
                        independent: true,
                        layer: r.patch.and_then(|p| p.layer),
                        ..default()
                    }
                } else {
                    let step = r
                        .patch
                        .and_then(|p| p.step)
                        .filter(|s| matches!(s, -1 | 1))
                        .ok_or("Use undo or redo")?;
                    Patch {
                        independent: true,
                        step: Some(step),
                        ..default()
                    }
                };
                self.invalidate();
                self.link.propose(
                    self.map.4.ok_or("Missing revision")?,
                    eye,
                    dir,
                    index,
                    Some(patch),
                )?;
                self.wait(|s, landed| {
                    if let Some(error) = s.link.edit_error() {
                        return Err(error.into());
                    }
                    Ok(landed.then_some(()))
                })?;
            }
            "restart" => {
                self.command_slot()?;
                if r.selection != Some(self.ticket) || self.draft.is_some() {
                    return Err("Inspect again and discard any preview before restarting".into());
                }
                self.link.restart_live_map()?;
                self.invalidate();
                return Ok(json!({"status":"Restart requested. Reconnect and verify the map."}));
            }
            "save" => {
                self.command_slot()?;
                if r.selection != Some(self.ticket) {
                    return Err("Map changed. Inspect before saving.".into());
                }
                self.link.save_live_map();
                let status = self.wait(|s, _| Ok(s.link.take_save_result()))?;
                return Ok(if !status.starts_with("Server saved ") {
                    json!({"error":status})
                } else {
                    json!({"selection":self.ticket,"status":status})
                });
            }
            _ => return Err("Use terminal instructions in headless mode".into()),
        }
        let mut reply = self.inspect(false);
        if matches!(r.op.as_str(), "confirm" | "edit") {
            reply["status"] = json!("Live / Edit applied");
        }
        Ok(reply)
    }
}

pub fn run(address: &str) -> io::Result<()> {
    let dir = PathBuf::from(
        std::env::var_os("FC_DESIGN_DIR")
            .ok_or_else(|| io::Error::other("Launch via scene_mcp.py --headless"))?,
    );
    // The bridge owns stdin. Losing it also releases the player slot if
    // the terminal or MCP host exits without a normal shutdown.
    if std::env::var_os("FC_DESIGN_PIPE").is_some() {
        std::thread::spawn(|| {
            let _ = io::copy(&mut io::stdin().lock(), &mut io::sink());
            std::process::exit(0);
        });
    }
    let link = Client::join(
        address,
        0,
        std::env::var("FC_DESIGN_JOIN_SECRET").ok(),
        |_| {},
    )?;
    let (map, player) = link.world();
    let session = link.editor_session()?;
    let camera =
        Transform::from_translation(player.eye()).with_rotation(player.view_rotation(Vec2::ZERO));
    let art = geometry::Art::load(&session.file);
    let mut s = Designer {
        link,
        command: None,
        map,
        player,
        base: editing::counts(&session.file),
        session,
        ticket: getrandom::u64().map_err(|_| io::Error::other("Cannot start session"))? >> 12,
        camera,
        draft: None,
        logs: default(),
        steps: vec![],
        cursor: 0,
        dir,
        art,
    };
    let path = s.dir.join("request");
    loop {
        let start = Instant::now();
        s.tick().map_err(|e| io::Error::other(e.to_string()))?;
        if !s.dir.is_dir() {
            return Ok(());
        }
        if path.is_file() {
            let data = fs::read(&path)?;
            fs::remove_file(&path)?;
            if data.len() <= 524288
                && let Ok(r) = serde_json::from_slice::<Request>(&data)
            {
                let id = r.id;
                let reply = s
                    .handle(r)
                    .unwrap_or_else(|e| json!({"error":e.to_string()}));
                write_reply(&s.dir, id, reply)?;
            }
        }
        std::thread::sleep(Duration::from_secs_f32(super::net::DT).saturating_sub(start.elapsed()));
    }
}
