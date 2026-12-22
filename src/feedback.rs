//! F8 captures only the game render target. Cropping precedes encoding and upload.
use super::{Controls, browser::Browser, settings::Settings};
use crate::sim::Range;
use ab_glyph::{Font, FontRef, ScaleFont, point};
use base64::{Engine, engine::general_purpose::STANDARD};
use bevy::{
    input::keyboard::KeyboardInput,
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
    window::{CursorGrabMode, CursorOptions},
};
use image::{Rgb, RgbImage, imageops};
use std::{io::Write, process::Stdio, thread::JoinHandle, time::Instant};

#[derive(Component)]
pub(super) struct Overlay;

#[derive(Resource, Default)]
pub(super) struct Editor {
    capture: Option<(Entity, Instant)>,
    original: Option<Handle<Image>>,
    preview: Option<Handle<Image>>,
    jpeg: Vec<u8>,
    start: Option<Vec2>,
    crop: Option<Rect>,
    note: String,
    code: String,
    map: String,
    status: String,
    job: Option<JoinHandle<Result<u64, String>>>,
    posted: bool,
}

fn bounds(window: Vec2, size: Vec2) -> Rect {
    let area = Vec2::new(window.x - 64., window.y - 244.).max(Vec2::ONE);
    let extent = size * (area / size).min_element();
    let min = Vec2::new((window.x - extent.x) * 0.5, 65. + (area.y - extent.y) * 0.5);
    Rect::from_corners(min, min + extent)
}

fn annotated(src: &RgbImage, crop: Option<Rect>, note: &str) -> RgbImage {
    let rect = crop.unwrap_or(Rect::new(0., 0., 1., 1.));
    let size = Vec2::new(src.width() as f32, src.height() as f32);
    let min = (rect.min * size).floor().as_uvec2();
    let max = (rect.max * size).ceil().as_uvec2().min(size.as_uvec2());
    let part = imageops::crop_imm(src, min.x, min.y, max.x - min.x, max.y - min.y).to_image();
    let picture = if part.width() > 1600 || part.height() > 1000 {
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
    let width = picture.width().max(640);
    let font = FontRef::try_from_slice(bevy::text::DEFAULT_FONT_DATA).unwrap();
    let scaled = font.as_scaled(24.);
    let mut x = 22.;
    let mut y = picture.height() as f32 + 36.;
    let mut glyphs = Vec::new();
    for ch in note.chars() {
        let id = scaled.glyph_id(ch);
        let advance = scaled.h_advance(id);
        if x + advance > width as f32 - 22. {
            x = 22.;
            y += 30.;
        }
        if let Some(g) = font.outline_glyph(id.with_scale_and_position(24., point(x, y))) {
            glyphs.push(g);
        }
        x += advance;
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
    for g in glyphs {
        let p = g.px_bounds().min;
        g.draw(|x, y, a| {
            let v = (20. + 225. * a) as u8;
            if let Some(pixel) = result.get_pixel_mut_checked(p.x as u32 + x, p.y as u32 + y) {
                *pixel = Rgb([v, v, v]);
            }
        });
    }
    result
}

fn publish(body: Vec<u8>) -> Result<u64, String> {
    let failed = || "Could not confirm submission. Check GitHub before retrying.".to_owned();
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
        return Err(error.chars().take(96).collect());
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
        Ok(img) => editor.original = Some(images.add(Image::from_dynamic(img, true, default()))),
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

pub(super) fn edit(
    mut commands: Commands,
    mut editor: ResMut<Editor>,
    mut c: ResMut<Controls>,
    prefs: Res<Settings>,
    browser: Res<Browser>,
    map: Res<Range>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    mut keyboard: MessageReader<KeyboardInput>,
    window: Single<&Window>,
    mut cursor: Single<&mut CursorOptions>,
    mut images: ResMut<Assets<Image>>,
) {
    use KeyCode::*;
    if !c.feedback {
        keyboard.clear();
        if window.focused
            && keys.just_pressed(F8)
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
                map: format!("{:?}", map.3),
                ..default()
            };
            c.feedback = true;
            c.active = false;
            c.movement = Vec2::ZERO;
            c.held = false;
            c.fire = false;
            c.reload = false;
            c.aim = false;
            c.jump = false;
            c.respawn = false;
            c.peek = 0;
            cursor.visible = true;
            cursor.grab_mode = CursorGrabMode::None;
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
            let result = editor
                .job
                .take()
                .unwrap()
                .join()
                .unwrap_or_else(|_| Err("Check GitHub before retrying.".into()));
            editor.code.clear();
            editor.posted = result.is_ok();
            editor.status = match result {
                Ok(id) => format!("Created github.com/obeleh/firstcontact/issues/{id}"),
                Err(e) => e,
            };
        }
        keyboard.clear();
        return;
    }
    if !window.focused {
        keyboard.clear();
        return;
    }
    if keys.just_pressed(Escape) {
        if editor.preview.is_some() && !editor.posted {
            editor.preview = None;
            editor.jpeg.clear();
            editor.code.clear();
            editor.status.clear();
        } else {
            *editor = default();
            c.feedback = false;
        }
        keyboard.clear();
        return;
    }
    let Some(original) = editor.original.as_ref().and_then(|h| images.get(h)) else {
        keyboard.clear();
        return;
    };
    let review = editor.preview.is_some();
    if review && keys.just_pressed(F6) {
        editor.status = save(&editor.jpeg).unwrap_or_else(|_| "Could not save to Pictures.".into());
    }
    if editor.posted {
        keyboard.clear();
        return;
    }
    for e in keyboard.read().filter(|e| e.state.is_pressed()) {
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
                    if ch.is_ascii_hexdigit() && field.len() < 12 {
                        field.push(ch.to_ascii_lowercase());
                    }
                } else if field.chars().count() < 240 {
                    field.push(ch);
                }
            }
        }
    }
    if review {
        if keys.just_pressed(Enter) && (keys.pressed(ControlLeft) || keys.pressed(ControlRight)) {
            if editor.code.len() != 12 {
                editor.status = "Enter your 12-character lobby code first.".into();
                return;
            }
            let body = serde_json::to_vec(
                &serde_json::json!({"note":editor.note.trim(),"map":editor.map,
                "version":crate::VERSION,"code":editor.code,"jpeg":STANDARD.encode(&editor.jpeg)}),
            )
            .unwrap();
            editor.status = "Sending to GitHub...".into();
            editor.job = Some(std::thread::spawn(move || publish(body)));
        }
        return;
    }
    let frame = bounds(window.size(), original.size().as_vec2());
    if mouse.just_pressed(MouseButton::Right) {
        editor.crop = None;
        editor.start = None;
    }
    if let Some(pos) = window.cursor_position() {
        let uv = ((pos - frame.min) / frame.size()).clamp(Vec2::ZERO, Vec2::ONE);
        if mouse.just_pressed(MouseButton::Left) && frame.contains(pos) {
            editor.start = Some(uv);
        }
        if let Some(start) = editor.start {
            let r = Rect::from_corners(start, uv);
            if (r.size() * original.size().as_vec2()).min_element() >= 12. {
                editor.crop = Some(r);
            }
        }
    }
    if editor.start.is_some() && !mouse.pressed(MouseButton::Left) {
        editor.start = None;
    }
    if keys.just_pressed(Enter) {
        if editor.note.trim().is_empty() {
            editor.status = "Describe the change before reviewing.".into();
            return;
        }
        let src = original.clone().try_into_dynamic().unwrap().into_rgb8();
        let marked = annotated(&src, editor.crop, editor.note.trim());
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
    images: Res<Assets<Image>>,
    windows: Single<&Window>,
    old: Query<Entity, With<Overlay>>,
    mut previous: Local<Vec2>,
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
                font_size: size,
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
        let review=editor.preview.is_some();
        let title=if review {"REVIEW PUBLIC REPORT"} else {"CAPTURE FEEDBACK"};
        ui.spawn(text(format!("{}    /    {}    /    v{}",title,editor.map,crate::VERSION),20.,20.,accent));
        if let Some(handle)=editor.preview.as_ref().or(editor.original.as_ref())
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
            ui.spawn(text(format!("Feedback code from the signed-in lobby    {}_", "*".repeat(editor.code.len())),bottom+34.,18.,Color::WHITE));
            ui.spawn(text("Ctrl + Enter  Publish issue     /     F6  Save image     /     Esc  Edit".into(),bottom+76.,16.,accent));
        } else {
            ui.spawn(text("Drag to crop    /    Right-click to reset    /    Enter to review    /    Esc to discard".into(),bottom,16.,muted));
            ui.spawn(text(if editor.note.is_empty() {"What should change?  _".into()}else{format!("{}_",editor.note)},bottom+30.,16.,Color::WHITE));
        }
        ui.spawn(text(editor.status.clone(),win.y-36.,15.,accent));
    });
}

#[cfg(test)]
mod tests {
    use super::*;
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
        let result = annotated(&photo, Some(crop), "Move this wall");
        assert_eq!(result.width(), 800);
        assert!(result.height() > 400);
        assert!(result.pixels().take(800 * 400).all(|p| p.0 == [12, 32, 90]));
        assert!(result.pixels().skip(800 * 401).any(|p| p.0[1] > 200));
    }
}
