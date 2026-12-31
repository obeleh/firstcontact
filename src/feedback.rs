//! F8 captures only the game render target. Cropping precedes encoding and upload.
#[path = "annotations.rs"]
mod annotations;
use super::{Controls, browser::Browser, settings::Settings};
use crate::sim::Range;
use ab_glyph::{Font, FontRef, ScaleFont, point};
use base64::{Engine, engine::general_purpose::STANDARD};
use bevy::{
    input::keyboard::KeyboardInput,
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
    window::CursorOptions,
};
use image::{Rgb, RgbImage, imageops};
use std::{io::Write, process::Stdio, thread::JoinHandle, time::Instant};

#[derive(Component)]
pub(super) struct Overlay;

#[derive(Default, Clone, Copy, PartialEq, Eq, Debug)]
enum Tool {
    #[default]
    Crop,
    Draw,
}

const MARK_RED: [u8; 3] = [232, 36, 36];

#[derive(Resource, Default)]
pub(super) struct Editor {
    capture: Option<(Entity, Instant)>,
    original: Option<Handle<Image>>,
    canvas: Option<Handle<Image>>,
    preview: Option<Handle<Image>>,
    jpeg: Vec<u8>,
    tool: Tool,
    annotation: Option<annotations::Drawing>,
    start: Option<Vec2>,
    drawing: bool,
    crop: Option<Rect>,
    strokes: Vec<Vec<Vec2>>,
    note: String,
    /// The lobby code. A report keeps it for the rest of the session, so
    /// later reports reuse it until the lobby asks for a fresh one (#550).
    code: String,
    /// The lobby accepted `code` for an earlier report this session.
    saved: bool,
    map: String,
    /// Where the player stood and looked when the shot was taken, as an
    /// `FC_SHOT` pose, so the view can be rendered again (#784).
    pose: String,
    status: String,
    job: Option<JoinHandle<Result<u64, Rejection>>>,
    posted: bool,
}

/// Why the lobby turned a report down.
#[derive(Debug, PartialEq)]
struct Rejection {
    message: String,
    /// The code has expired or is unknown: ask for a fresh one.
    reauth: bool,
}

impl Editor {
    /// A blank editor that keeps the session's lobby code.
    fn reset(&mut self) -> Self {
        Self {
            code: std::mem::take(&mut self.code),
            saved: self.saved,
            ..default()
        }
    }

    /// Show how a submission ended. The code is kept unless the lobby asked
    /// for a fresh one; the draft is kept either way so it can be sent again.
    fn settle(&mut self, result: Result<u64, Rejection>) {
        self.posted = result.is_ok();
        self.status = match result {
            Ok(id) => {
                self.saved = true;
                format!("Created github.com/obeleh/firstcontact/issues/{id}")
            }
            Err(Rejection { message, reauth }) => {
                if reauth {
                    self.code.clear();
                    self.saved = false;
                }
                message
            }
        };
    }
}

fn tool_buttons(window: Vec2) -> (Rect, Rect) {
    let draw = Rect::from_corners(
        Vec2::new(window.x - 132., 16.),
        Vec2::new(window.x - 32., 48.),
    );
    let crop = Rect::from_corners(
        Vec2::new(window.x - 242., 16.),
        Vec2::new(window.x - 142., 48.),
    );
    (crop, draw)
}

fn stroke_radius(width: u32, height: u32) -> f32 {
    (width.min(height) as f32 * 0.0045).clamp(2.2, 5.5)
}

fn paint_segment(
    width: u32,
    height: u32,
    a: Vec2,
    b: Vec2,
    radius: f32,
    mut blend: impl FnMut(u32, u32, f32),
) {
    if width == 0 || height == 0 {
        return;
    }
    let min_x = (a.x.min(b.x) - radius - 1.).floor().max(0.) as u32;
    let max_x = (a.x.max(b.x) + radius + 1.)
        .ceil()
        .clamp(0., (width - 1) as f32) as u32;
    let min_y = (a.y.min(b.y) - radius - 1.).floor().max(0.) as u32;
    let max_y = (a.y.max(b.y) + radius + 1.)
        .ceil()
        .clamp(0., (height - 1) as f32) as u32;
    let ab = b - a;
    let len_sq = ab.length_squared();
    for py in min_y..=max_y {
        for px in min_x..=max_x {
            let p = Vec2::new(px as f32 + 0.5, py as f32 + 0.5);
            let t = if len_sq > 1e-6 {
                ((p - a).dot(ab) / len_sq).clamp(0., 1.)
            } else {
                0.
            };
            let d = p.distance(a + ab * t);
            let alpha = (radius + 0.65 - d).clamp(0., 1.);
            if alpha > 0. {
                blend(px, py, alpha);
            }
        }
    }
}

fn paint_segment_rgba(img: &mut Image, a: Vec2, b: Vec2, radius: f32) {
    let w = img.width();
    let h = img.height();
    let Some(data) = img.data.as_mut() else {
        return;
    };
    if data.len() != (w as usize * h as usize * 4) {
        return;
    }
    paint_segment(w, h, a, b, radius, |px, py, alpha| {
        let i = ((py * w + px) * 4) as usize;
        for ch in 0..3 {
            let bg = data[i + ch] as f32;
            data[i + ch] = (bg + (MARK_RED[ch] as f32 - bg) * alpha).round() as u8;
        }
    });
}

fn paint_strokes_rgb(
    img: &mut RgbImage,
    strokes: &[Vec<Vec2>],
    crop_min: Vec2,
    crop_size: Vec2,
    src_size: Vec2,
) {
    let w = img.width();
    let h = img.height();
    if w == 0 || h == 0 || crop_size.x <= 0. || crop_size.y <= 0. {
        return;
    }
    let pic_size = Vec2::new(w as f32, h as f32);
    let radius = stroke_radius(w, h);
    let to_pic = |uv: Vec2| ((uv * src_size - crop_min) / crop_size) * pic_size;
    for stroke in strokes {
        if stroke.is_empty() {
            continue;
        }
        if stroke.len() == 1 {
            let p = to_pic(stroke[0]);
            paint_segment(w, h, p, p, radius, |px, py, alpha| {
                let pixel = img.get_pixel_mut(px, py);
                for (channel, red) in pixel.0.iter_mut().zip(MARK_RED) {
                    let bg = *channel as f32;
                    *channel = (bg + (red as f32 - bg) * alpha).round() as u8;
                }
            });
            continue;
        }
        for pair in stroke.windows(2) {
            let a = to_pic(pair[0]);
            let b = to_pic(pair[1]);
            paint_segment(w, h, a, b, radius, |px, py, alpha| {
                let pixel = img.get_pixel_mut(px, py);
                for (channel, red) in pixel.0.iter_mut().zip(MARK_RED) {
                    let bg = *channel as f32;
                    *channel = (bg + (red as f32 - bg) * alpha).round() as u8;
                }
            });
        }
    }
}

fn rebuild_canvas(editor: &Editor, images: &mut Assets<Image>) {
    let (Some(orig_h), Some(canvas_h)) = (&editor.original, &editor.canvas) else {
        return;
    };
    let Some(orig_data) = images.get(orig_h).and_then(|i| i.data.clone()) else {
        return;
    };
    let Some(mut canvas) = images.get_mut(canvas_h) else {
        return;
    };
    canvas.data = Some(orig_data);
    let size = canvas.size().as_vec2();
    let radius = stroke_radius(canvas.width(), canvas.height());
    for stroke in &editor.strokes {
        if stroke.is_empty() {
            continue;
        }
        // Freehand paints a dot on mouse-down before adding line segments.
        // Replay that first dab too, so undo restores the same blended edges.
        let p = stroke[0] * size;
        paint_segment_rgba(&mut canvas, p, p, radius);
        for pair in stroke.windows(2) {
            paint_segment_rgba(&mut canvas, pair[0] * size, pair[1] * size, radius);
        }
    }
}

fn bounds(window: Vec2, size: Vec2) -> Rect {
    let area = Vec2::new(window.x - 64., window.y - 244.).max(Vec2::ONE);
    let extent = size * (area / size).min_element();
    let min = Vec2::new((window.x - extent.x) * 0.5, 65. + (area.y - extent.y) * 0.5);
    Rect::from_corners(min, min + extent)
}

/// The colour of the stamp line under a feedback picture.
const STAMP: [u8; 3] = [255, 172, 83];

/// The player's pose as `FC_SHOT` reads it: feet `x,y,z` in metres, then
/// yaw and pitch in degrees (#784).
fn pose(feet: Vec3, yaw: f32, pitch: f32) -> String {
    let yaw = yaw.to_degrees().rem_euclid(360.);
    format!(
        "{:.2},{:.2},{:.2},{:.1},{:.1}",
        feet.x,
        feet.y,
        feet.z,
        yaw,
        pitch.to_degrees()
    )
}

/// The line stamped under every picture: map, build and pose.
fn stamp(map: &str, pose: &str) -> String {
    format!("{map}   /   v{}   /   FC_SHOT={pose}", crate::version())
}

fn annotated(
    src: &RgbImage,
    crop: Option<Rect>,
    strokes: &[Vec<Vec2>],
    note: &str,
    stamp: &str,
) -> RgbImage {
    let rect = crop.unwrap_or(Rect::new(0., 0., 1., 1.));
    let size = Vec2::new(src.width() as f32, src.height() as f32);
    let min = (rect.min * size).floor().as_uvec2();
    let max = (rect.max * size).ceil().as_uvec2().min(size.as_uvec2());
    let part = imageops::crop_imm(src, min.x, min.y, max.x - min.x, max.y - min.y).to_image();
    let mut picture = if part.width() > 1600 || part.height() > 1000 {
        imageops::thumbnail(
            &part,
            (part.width() as f32 * (1600. / part.width() as f32).min(1000. / part.height() as f32))
                as u32,
            (part.height() as f32 * (1600. / part.width() as f32).min(1000. / part.height() as f32))
                as u32,
        )
    } else {
        part
    };
    paint_strokes_rgb(
        &mut picture,
        strokes,
        min.as_vec2(),
        (max - min).as_vec2(),
        size,
    );
    let width = picture.width().max(640);
    let font = FontRef::try_from_slice(bevy::text::DEFAULT_FONT_DATA).unwrap();
    let mut y = picture.height() as f32 + 8.;
    let mut glyphs = Vec::new();
    // The stamp, then the note, each wrapped to the picture's width.
    for (text, size, colour) in [(stamp, 18., STAMP), (note, 24., [245; 3])] {
        if text.is_empty() {
            continue;
        }
        let scaled = font.as_scaled(size);
        let mut x = 22.;
        y += size * 1.25;
        for ch in text.chars() {
            let id = scaled.glyph_id(ch);
            let advance = scaled.h_advance(id);
            if x + advance > width as f32 - 22. {
                x = 22.;
                y += size * 1.25;
            }
            if let Some(g) = font.outline_glyph(id.with_scale_and_position(size, point(x, y))) {
                glyphs.push((g, colour));
            }
            x += advance;
        }
    }
    let mut result = RgbImage::from_pixel(width, y as u32 + 18, Rgb([16, 23, 21]));
    imageops::replace(
        &mut result,
        &picture,
        ((width - picture.width()) / 2).into(),
        0,
    );
    for col in 0..width {
        result.put_pixel(col, picture.height(), Rgb([255, 172, 83]));
    }
    for (g, colour) in glyphs {
        let p = g.px_bounds().min;
        g.draw(|x, y, a| {
            if let Some(pixel) = result.get_pixel_mut_checked(p.x as u32 + x, p.y as u32 + y) {
                *pixel = Rgb(std::array::from_fn(|i| {
                    (f32::from(pixel.0[i]) * (1. - a) + f32::from(colour[i]) * a) as u8
                }));
            }
        });
    }
    result
}

fn publish(body: Vec<u8>) -> Result<u64, Rejection> {
    let failed = || Rejection {
        message: "Could not confirm submission. Check GitHub before retrying.".into(),
        reauth: false,
    };
    let mut child = crate::update::curl()
        .args([
            "--no-location",
            "--no-fail",
            "--max-time",
            "30",
            "--max-filesize",
            "8192",
            "-H",
            "Content-Type: application/json",
            "--data-binary",
            "@-",
            "https://firstcontact.kubemaster.com/v1/feedback",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| failed())?;
    let wrote = child.stdin.take().unwrap().write_all(&body);
    let output = child.wait_with_output().map_err(|_| failed())?;
    if !output.status.success() || wrote.is_err() {
        return Err(failed());
    }
    let data: serde_json::Value = serde_json::from_slice(&output.stdout).map_err(|_| failed())?;
    if let Some(error) = data["error"].as_str() {
        return Err(Rejection {
            message: error.chars().take(96).collect(),
            // Lobbies from before #550 spend the code and send only this message.
            reauth: data["reauth"].as_bool() == Some(true)
                || error == "Request a fresh feedback code.",
        });
    }
    data["number"].as_u64().ok_or_else(failed)
}

fn captured(
    event: On<ScreenshotCaptured>,
    mut editor: ResMut<Editor>,
    mut images: ResMut<Assets<Image>>,
) {
    if editor.capture.map(|p| p.0) != Some(event.entity) {
        return;
    }
    editor.capture = None;
    match event.image.clone().try_into_dynamic() {
        Ok(img) => {
            let base = Image::from_dynamic(img, true, default());
            editor.canvas = Some(images.add(base.clone()));
            editor.original = Some(images.add(base));
        }
        Err(_) => editor.status = "Unsupported window format. Press Esc to close.".into(),
    }
}

fn save(bytes: &[u8]) -> std::io::Result<String> {
    let home = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .ok_or_else(|| std::io::Error::other("missing home"))?;
    let dir = std::path::PathBuf::from(home).join("Pictures/First Contact");
    std::fs::create_dir_all(&dir)?;
    let path = dir.join(format!(
        "feedback-{:016x}.jpg",
        getrandom::u64().map_err(|_| std::io::Error::other("randomness unavailable"))?
    ));
    std::fs::File::create_new(&path)?.write_all(bytes)?;
    Ok(format!("Saved to {}", path.display()))
}

const CODE_LEN: usize = 8;

fn code_character(ch: char) -> bool {
    ch.is_ascii_alphabetic() || ('2'..='9').contains(&ch)
}

fn feedback_code(text: &str) -> Option<String> {
    let code = text.trim();
    (code.len() == CODE_LEN && code.chars().all(code_character)).then(|| code.to_ascii_lowercase())
}

#[allow(clippy::too_many_arguments)]
pub(super) fn edit(
    mut commands: Commands,
    mut editor: ResMut<Editor>,
    mut c: ResMut<Controls>,
    prefs: Res<Settings>,
    browser: Res<Browser>,
    map: Res<Range>,
    p: Res<crate::sim::Player>,
    keys: Res<ButtonInput<KeyCode>>,
    mut design: ResMut<super::level_editor::LevelEditor>,
    mut shots: ResMut<super::screenshot::Screenshots>,
    // Linux clipboard contents need a live owner after the drawing closes.
    mut clipboard: Local<Option<arboard::Clipboard>>,
    mouse: Res<ButtonInput<MouseButton>>,
    mut keyboard: MessageReader<KeyboardInput>,
    window: Single<&Window>,
    mut cursor: Single<&mut CursorOptions>,
    mut images: ResMut<Assets<Image>>,
) {
    use KeyCode::*;
    let draw = std::mem::take(&mut design.annotate);
    if !c.feedback {
        keyboard.clear();
        if window.focused
            && (draw || (keys.just_pressed(F8) && !keys.any_pressed([ShiftLeft, ShiftRight])))
            && !prefs.open
            && !browser.open
            && c.draft.is_none()
        {
            let entity = commands
                .spawn(Screenshot::primary_window())
                .observe(captured)
                .id();
            *editor = Editor {
                capture: Some((entity, Instant::now())),
                annotation: draw.then(annotations::Drawing::default),
                map: map.title(),
                pose: pose(p.feet, p.yaw, p.pitch),
                ..editor.reset()
            };
            c.feedback = true;
            c.active = false;
            c.movement = Vec2::ZERO;
            c.held = false;
            c.fire = false;
            c.reload = false;
            c.aim.block();
            c.jump = false;
            c.respawn = false;
            c.peek = 0;
            super::release_cursor(&mut cursor);
        }
        return;
    }
    if editor
        .capture
        .is_some_and(|(_, t)| t.elapsed().as_secs() > 6)
    {
        editor.capture = None;
        editor.status = "Capture timed out. Press Esc and try again.".into();
    }
    if let Some(job) = &editor.job {
        if job.is_finished() {
            let result = editor.job.take().unwrap().join().unwrap_or_else(|_| {
                Err(Rejection {
                    message: "Check GitHub before retrying.".into(),
                    reauth: false,
                })
            });
            editor.settle(result);
        }
        keyboard.clear();
        return;
    }
    if !window.focused {
        keyboard.clear();
        return;
    }
    if keys.just_pressed(Escape) || editor.annotation.as_ref().is_some_and(|a| a.close) {
        if editor.preview.is_some() && !editor.posted {
            editor.preview = None;
            editor.jpeg.clear();
            editor.status.clear();
        } else {
            *editor = editor.reset();
            c.feedback = false;
        }
        keyboard.clear();
        return;
    }
    let Some(orig_size) = editor
        .original
        .as_ref()
        .and_then(|h| images.get(h))
        .map(|i| i.size().as_vec2())
    else {
        keyboard.clear();
        return;
    };
    if editor.annotation.is_some() {
        keyboard.clear();
        if mouse.just_pressed(MouseButton::Left)
            || mouse.pressed(MouseButton::Left)
            || mouse.just_pressed(MouseButton::Right)
            || keys.just_pressed(KeyZ)
            || editor.drawing
            || editor.annotation.as_ref().is_some_and(|a| a.drag.is_some())
        {
            annotations::edit(
                &mut editor,
                &mut images,
                &keys,
                &mouse,
                &window,
                &mut shots,
                |image| {
                    if clipboard.is_none() {
                        *clipboard = Some(arboard::Clipboard::new()?);
                    }
                    clipboard.as_mut().unwrap().set_image(image)
                },
            );
        }
        return;
    }
    let review = editor.preview.is_some();
    if review && keys.just_pressed(F6) {
        editor.status = save(&editor.jpeg).unwrap_or_else(|_| "Could not save to Pictures.".into());
    }
    if editor.posted {
        keyboard.clear();
        return;
    }
    let shortcut = keys.any_pressed([SuperLeft, SuperRight, ControlLeft, ControlRight]);
    if review && shortcut && keys.just_pressed(KeyC) {
        keyboard.clear();
        if editor.code.len() == CODE_LEN {
            editor.status = match arboard::Clipboard::new()
                .and_then(|mut clipboard| clipboard.set_text(editor.code.clone()))
            {
                Ok(()) => "Code copied.".into(),
                Err(_) => "Could not copy the code.".into(),
            };
        }
        return;
    }
    if review && shortcut && keys.just_pressed(KeyV) {
        keyboard.clear();
        match arboard::Clipboard::new().and_then(|mut clipboard| clipboard.get_text()) {
            Ok(text) => {
                if let Some(code) = feedback_code(&text) {
                    editor.code = code;
                    editor.status.clear();
                } else {
                    editor.status = "Copy only the 8-character feedback code.".into();
                }
            }
            Err(_) => editor.status = "Cannot read clipboard. Type the code instead.".into(),
        }
        return;
    }
    for e in keyboard.read().filter(|e| e.state.is_pressed()) {
        if shortcut {
            continue;
        }
        let field = if review {
            &mut editor.code
        } else {
            &mut editor.note
        };
        if e.key_code == Backspace {
            field.pop();
        } else if let Some(s) = &e.text {
            for ch in s.chars().filter(|ch| !ch.is_control()) {
                if review {
                    if code_character(ch) && field.len() < CODE_LEN {
                        field.push(ch.to_ascii_lowercase());
                    }
                } else if field.chars().count() < 240 {
                    field.push(ch);
                }
            }
        }
    }
    if review {
        if keys.just_pressed(Enter) && shortcut {
            if editor.code.len() != CODE_LEN {
                editor.status = "Enter your 8-character lobby code first.".into();
                return;
            }
            let body = serde_json::to_vec(
                &serde_json::json!({"note":editor.note.trim(),"map":editor.map,
                "where":editor.pose,"version":crate::version(),"code":editor.code,"jpeg":STANDARD.encode(&editor.jpeg)}),
            )
            .unwrap();
            editor.status = "Sending to GitHub...".into();
            editor.job = Some(std::thread::spawn(move || publish(body)));
        }
        return;
    }
    if keys.just_pressed(Tab) {
        editor.tool = match editor.tool {
            Tool::Crop => Tool::Draw,
            Tool::Draw => Tool::Crop,
        };
        editor.start = None;
        editor.drawing = false;
    }
    if shortcut && keys.just_pressed(KeyZ) && !editor.strokes.is_empty() {
        editor.strokes.pop();
        editor.drawing = false;
        rebuild_canvas(&editor, &mut images);
    }
    let frame = bounds(window.size(), orig_size);
    let (crop_btn, draw_btn) = tool_buttons(window.size());
    let mut clicked_toolbar = false;
    if mouse.just_pressed(MouseButton::Left)
        && let Some(pos) = window.cursor_position()
    {
        if crop_btn.contains(pos) {
            editor.tool = Tool::Crop;
            editor.start = None;
            editor.drawing = false;
            clicked_toolbar = true;
        } else if draw_btn.contains(pos) {
            editor.tool = Tool::Draw;
            editor.start = None;
            editor.drawing = false;
            clicked_toolbar = true;
        }
    }
    if mouse.just_pressed(MouseButton::Right) {
        match editor.tool {
            Tool::Crop => {
                editor.crop = None;
                editor.start = None;
            }
            Tool::Draw => {
                editor.drawing = false;
                if editor.strokes.pop().is_some() {
                    rebuild_canvas(&editor, &mut images);
                }
            }
        }
    }
    if !clicked_toolbar && let Some(pos) = window.cursor_position() {
        let uv = ((pos - frame.min) / frame.size()).clamp(Vec2::ZERO, Vec2::ONE);
        match editor.tool {
            Tool::Crop => {
                if mouse.just_pressed(MouseButton::Left) && frame.contains(pos) {
                    editor.start = Some(uv);
                }
                if let Some(start) = editor.start {
                    let r = Rect::from_corners(start, uv);
                    if (r.size() * orig_size).min_element() >= 12. {
                        editor.crop = Some(r);
                    }
                }
            }
            Tool::Draw => {
                freehand(
                    &mut editor,
                    &mut images,
                    &mouse,
                    frame.contains(pos),
                    uv,
                    orig_size,
                );
            }
        }
    }
    if !mouse.pressed(MouseButton::Left) {
        editor.start = None;
        editor.drawing = false;
    }
    if keys.just_pressed(Enter) {
        if editor.note.trim().is_empty() {
            editor.status = "Describe the change before reviewing.".into();
            return;
        }
        let Some(original) = editor.original.as_ref().and_then(|h| images.get(h)) else {
            return;
        };
        let src = original.clone().try_into_dynamic().unwrap().into_rgb8();
        let stamp = stamp(&editor.map, &editor.pose);
        let marked = annotated(
            &src,
            editor.crop,
            &editor.strokes,
            editor.note.trim(),
            &stamp,
        );
        let mut bytes = Vec::new();
        if image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 90)
            .encode_image(&marked)
            .is_err()
        {
            editor.status = "Could not encode screenshot.".into();
            return;
        }
        editor.jpeg = bytes;
        editor.preview = Some(images.add(Image::from_dynamic(marked.into(), true, default())));
        editor.status.clear();
    }
}

fn freehand(
    editor: &mut Editor,
    images: &mut Assets<Image>,
    mouse: &ButtonInput<MouseButton>,
    inside: bool,
    uv: Vec2,
    orig_size: Vec2,
) {
    if mouse.just_pressed(MouseButton::Left) && inside {
        editor.drawing = true;
        editor.strokes.push(vec![uv]);
        if let Some(canvas_h) = &editor.canvas
            && let Some(mut canvas) = images.get_mut(canvas_h)
        {
            let p = uv * orig_size;
            let r = stroke_radius(canvas.width(), canvas.height());
            paint_segment_rgba(&mut canvas, p, p, r);
        }
    } else if editor.drawing && mouse.pressed(MouseButton::Left) {
        let prev = editor.strokes.last().and_then(|s| s.last().copied());
        if let Some(prev_uv) = prev
            && (uv - prev_uv).abs().max_element() * orig_size.max_element() >= 1.5
        {
            if let Some(stroke) = editor.strokes.last_mut() {
                stroke.push(uv);
            }
            if let Some(canvas_h) = &editor.canvas
                && let Some(mut canvas) = images.get_mut(canvas_h)
            {
                let r = stroke_radius(canvas.width(), canvas.height());
                paint_segment_rgba(&mut canvas, prev_uv * orig_size, uv * orig_size, r);
            }
        }
    }
}

fn at(x: f32, y: f32, w: f32, h: f32) -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: px(x),
        top: px(y),
        width: px(w),
        height: px(h),
        ..default()
    }
}

pub(super) fn draw(
    mut commands: Commands,
    editor: Res<Editor>,
    mut images: ResMut<Assets<Image>>,
    windows: Single<&Window>,
    old: Query<Entity, With<Overlay>>,
    mut previous: Local<Vec2>,
    mut icons: Local<annotations::Icons>,
) {
    let win = windows.size();
    if !editor.is_changed() && *previous == win {
        return;
    }
    *previous = win;
    for entity in &old {
        commands.entity(entity).despawn();
    }
    if editor.capture.is_some() || (editor.original.is_none() && editor.status.is_empty()) {
        return;
    }
    let accent = Color::srgb(1., 0.68, 0.32);
    let muted = Color::srgb(0.69, 0.79, 0.74);
    let text = |value: String, y: f32, size: f32, color: Color| {
        (
            Text::new(value),
            TextFont {
                font_size: FontSize::Px(size),
                ..default()
            },
            TextColor(color),
            Node {
                position_type: PositionType::Absolute,
                left: px(32.),
                right: px(32.),
                top: px(y),
                ..default()
            },
        )
    };
    commands.spawn((Overlay,GlobalZIndex(500),at(0.,0.,win.x,win.y),BackgroundColor(Color::srgb(0.04,0.065,0.058))))
    .with_children(|ui|{
        if let Some(drawing) = &editor.annotation {
            annotations::draw(ui, &editor, drawing, &mut images, &mut icons, win);
            ui.spawn(text(editor.status.clone(),win.y-36.,15.,accent));
            return;
        }
        let review=editor.preview.is_some();
        let title=if review {"REVIEW PUBLIC REPORT"} else {"CAPTURE FEEDBACK"};
        ui.spawn(text(format!("{}    /    {}    /    v{}    /    {}",title,editor.map,crate::version(),editor.pose),20.,20.,accent));
        if !review {
            let (crop_btn, draw_btn) = tool_buttons(win);
            let btn_specs = [
                (crop_btn, "Crop", editor.tool == Tool::Crop, accent),
                (
                    draw_btn,
                    "Draw",
                    editor.tool == Tool::Draw,
                    Color::srgb(0.91, 0.22, 0.22),
                ),
            ];
            for (rect, label, active, active_color) in btn_specs {
                let border = if active { active_color } else { Color::srgba(0.69, 0.79, 0.74, 0.35) };
                let bg = if active {
                    Color::srgba(0.14, 0.19, 0.17, 0.96)
                } else {
                    Color::srgba(0.07, 0.10, 0.09, 0.86)
                };
                ui.spawn((
                    Node {
                        border: UiRect::all(px(2.)),
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        ..at(rect.min.x, rect.min.y, rect.width(), rect.height())
                    },
                    BorderColor::all(border),
                    BackgroundColor(bg),
                ))
                .with_child((
                    Text::new(label),
                    TextFont {
                        font_size: FontSize::Px(15.),
                        ..default()
                    },
                    TextColor(if active { Color::WHITE } else { muted }),
                ));
            }
        }
        if let Some(handle)=editor.preview.as_ref().or(editor.canvas.as_ref()).or(editor.original.as_ref())
            && let Some(img)=images.get(handle) {
            let frame=bounds(win,img.size().as_vec2());
            ui.spawn((ImageNode::new(handle.clone()),at(frame.min.x,frame.min.y,frame.width(),frame.height())));
            if !review && let Some(rect)=editor.crop {
                let p=frame.min+rect.min*frame.size();
                let size=rect.size()*frame.size();
                ui.spawn((Node{border:UiRect::all(px(2.)),..at(p.x,p.y,size.x,size.y)},BorderColor::all(accent)));
                let shade=Color::srgba(0.,0.,0.,0.62);
                for node in [at(frame.min.x,frame.min.y,frame.width(),p.y-frame.min.y),
                    at(frame.min.x,p.y+size.y,frame.width(),frame.max.y-p.y-size.y),
                    at(frame.min.x,p.y,p.x-frame.min.x,size.y),
                    at(p.x+size.x,p.y,frame.max.x-p.x-size.x,size.y)] {
                    ui.spawn((node,BackgroundColor(shade)));
                }
            }
        }
        let bottom=win.y-163.;
        if editor.posted {
            ui.spawn(text("Report posted    /    F6 save image    /    Esc close".into(),bottom,17.,muted));
        } else if review {
            ui.spawn(text("Public on obeleh/firstcontact  /  Check the crop for private details before sending.".into(),bottom,16.,muted));
            let label = if editor.saved { "Lobby code (kept for this session)" } else { "Lobby code (Cmd+V / Ctrl+V)" };
            ui.spawn(text(format!("{label}    {}_", editor.code),bottom+34.,18.,Color::WHITE));
            ui.spawn(text("Ctrl + Enter  Publish issue     /     F6  Save image     /     Esc  Edit".into(),bottom+76.,16.,accent));
        } else {
            let hint = match editor.tool {
                Tool::Crop => "Crop mode (Tab or click Draw)    /    Drag to crop    /    Right-click reset    /    Enter review    /    Esc discard",
                Tool::Draw => "Draw mode (Tab or click Crop)    /    Drag red line    /    Right-click / Ctrl+Z undo    /    Enter review    /    Esc discard",
            };
            ui.spawn(text(hint.into(),bottom,16.,muted));
            ui.spawn(text(if editor.note.is_empty() {"What should change?  _".into()}else{format!("{}_",editor.note)},bottom+30.,16.,Color::WHITE));
        }
        ui.spawn(text(editor.status.clone(),win.y-36.,15.,accent));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One code serves every report in a session until the lobby asks for
    /// a fresh one (#550). Closing and reopening F8 keeps it; a refusal
    /// keeps the draft.
    #[test]
    fn the_lobby_code_lasts_the_session_until_the_lobby_asks_again() {
        let mut editor = Editor {
            code: "ab23xy9z".into(),
            note: "Move the crate".into(),
            jpeg: vec![1, 2, 3],
            ..default()
        };
        editor.settle(Ok(7));
        assert!(editor.posted && editor.saved);
        assert_eq!(editor.code, "ab23xy9z");
        // Esc closes, F8 opens the next report: a blank draft, same code.
        let next = editor.reset();
        assert_eq!((next.code.as_str(), next.saved), ("ab23xy9z", true));
        assert!(next.note.is_empty() && next.jpeg.is_empty() && !next.posted);
        let mut editor = Editor {
            note: "Fix the door".into(),
            jpeg: vec![4],
            ..next
        };
        // A rate limit keeps the code and shows when to retry.
        let wait = "25 reports per hour. Try again in 12 minutes.";
        editor.settle(Err(Rejection {
            message: wait.into(),
            reauth: false,
        }));
        assert_eq!(
            (editor.code.as_str(), editor.status.as_str()),
            ("ab23xy9z", wait)
        );
        assert!(!editor.posted);
        // An expired code is dropped, but the draft stays for a fresh code.
        editor.settle(Err(Rejection {
            message: "Request a fresh feedback code.".into(),
            reauth: true,
        }));
        assert!(editor.code.is_empty() && !editor.saved && !editor.posted);
        assert_eq!(
            (editor.note.as_str(), editor.jpeg.as_slice()),
            ("Fix the door", &[4][..])
        );
    }
    #[test]
    fn clipboard_requires_one_complete_code() {
        assert_eq!(feedback_code("  AB23XY9Z\r\n").as_deref(), Some("ab23xy9z"));
        for invalid in ["", "ab23xy9", "ab23xy9!", "ab23xy9z0", "token ab23xy9z"] {
            assert_eq!(feedback_code(invalid), None);
        }
    }

    #[test]
    fn drag_crop_excludes_outer_pixels_and_attaches_caption() {
        let photo = RgbImage::from_fn(1600, 800, |x, y| {
            if (400..1200).contains(&x) && (200..600).contains(&y) {
                Rgb([12, 32, 90])
            } else {
                Rgb([255, 0, 0])
            }
        });
        let crop = Rect::from_corners(Vec2::splat(0.75), Vec2::splat(0.25));
        let result = annotated(&photo, Some(crop), &[], "Move this wall", "");
        assert_eq!(result.width(), 800);
        assert!(result.height() > 400);
        assert!(result.pixels().take(800 * 400).all(|p| p.0 == [12, 32, 90]));
        assert!(result.pixels().skip(800 * 401).any(|p| p.0[1] > 200));
    }

    #[test]
    fn freehand_red_strokes_stay_aligned_across_crop_and_downscale_and_support_multiple_strokes() {
        let photo = RgbImage::from_pixel(2400, 1200, Rgb([20, 40, 80]));
        // Crop to [0.25..0.75] x [0.25..0.75] => 1200 x 600 (no downscale), and also test
        // full-frame downscale (2400 x 1200 -> 1600 x 800).
        let strokes = vec![
            vec![Vec2::new(0.30, 0.50), Vec2::new(0.70, 0.50)],
            vec![Vec2::new(0.50, 0.30), Vec2::new(0.50, 0.70)],
        ];

        // 1. Cropped view: center of crop is (600, 300) where both strokes intersect.
        let crop = Rect::from_corners(Vec2::splat(0.25), Vec2::splat(0.75));
        let cropped = annotated(&photo, Some(crop), &strokes, "Circle this spot", "");
        assert_eq!(cropped.width(), 1200);
        let mid_h = cropped.get_pixel(300, 300).0; // uv (0.375, 0.50) on stroke 1
        let mid_v = cropped.get_pixel(600, 150).0; // uv (0.50, 0.375) on stroke 2
        let bg = cropped.get_pixel(100, 100).0; // off both strokes
        assert!(
            mid_h[0] > 200 && mid_h[1] < 80 && mid_h[2] < 80,
            "stroke 1 missing: {mid_h:?}"
        );
        assert!(
            mid_v[0] > 200 && mid_v[1] < 80 && mid_v[2] < 80,
            "stroke 2 missing: {mid_v:?}"
        );
        assert_eq!(bg, [20, 40, 80], "background should remain clean");

        // 2. Full-frame downscaled view (2400x1200 -> 1600x800): uv (0.5, 0.5) maps to (800, 400).
        let scaled = annotated(&photo, None, &strokes, "Full frame check", "");
        assert_eq!(scaled.width(), 1600);
        let center = scaled.get_pixel(800, 400).0;
        let corner = scaled.get_pixel(40, 40).0;
        assert!(
            center[0] > 200 && center[1] < 80 && center[2] < 80,
            "scaled center missing: {center:?}"
        );
        assert_eq!(corner, [20, 40, 80]);
    }

    #[test]
    fn every_picture_is_stamped_with_its_map_and_pose() {
        let feet = vec3(-12.345, 1.5, 40.);
        let at = pose(feet, -std::f32::consts::FRAC_PI_2, -0.1);
        assert_eq!(at, "-12.35,1.50,40.00,270.0,-5.7");
        // FC_SHOT reads the pose straight back.
        let back = &super::super::dev_shot::parse(&at).unwrap()[0];
        assert!(back.feet.distance(feet) < 0.01);
        let line = stamp("The-country", &at);
        assert!(line.starts_with("The-country"));
        assert!(line.ends_with("FC_SHOT=-12.35,1.50,40.00,270.0,-5.7"));
        assert!(line.contains(crate::version()));

        let photo = RgbImage::from_pixel(800, 400, Rgb([12, 32, 90]));
        let bare = annotated(&photo, None, &[], "Move this wall", "");
        let stamped = annotated(&photo, None, &[], "Move this wall", &line);
        assert!(stamped.height() > bare.height(), "the stamp takes a line");
        let below = |picture: &RgbImage| -> Vec<[u8; 3]> {
            picture.pixels().skip(800 * 401).map(|p| p.0).collect()
        };
        assert!(
            below(&stamped).contains(&STAMP),
            "drawn in the stamp colour"
        );
        assert!(!below(&bare).contains(&STAMP));
    }
}
