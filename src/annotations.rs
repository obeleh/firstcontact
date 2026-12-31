//! Private drawing on a frozen edit view. All strokes use image coordinates,
//! so resizing the window never changes the saved picture.
use super::*;
use crate::client::screenshot::Screenshots;

#[derive(Default)]
pub(super) struct Drawing {
    circle: bool,
    pub(super) drag: Option<(Vec2, Vec2)>,
    pub(super) close: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Action {
    Pen,
    Circle,
    Undo,
    Clear,
    Save,
    Copy,
    Close,
}

fn buttons(width: f32) -> [(Action, &'static str, Rect); 7] {
    use Action::*;
    let actions = [
        (Pen, "Pen"),
        (Circle, "Circle"),
        (Undo, "Undo"),
        (Clear, "Clear"),
        (Save, "Save"),
        (Copy, "Copy"),
        (Close, "Close"),
    ];
    let count = actions.len() as f32;
    let step = (width / count).min(108.);
    let mut x = (width - step * count) * 0.5;
    actions.map(|(action, label)| {
        let rect = Rect::from_corners(Vec2::new(x + 2., 12.), Vec2::new(x + step - 2., 48.));
        x += step;
        (action, label, rect)
    })
}

fn frame(window: Vec2, size: Vec2) -> Rect {
    let area = (window - Vec2::new(24., 108.)).max(Vec2::ONE);
    Rect::from_center_size(
        window * 0.5 + Vec2::Y * 6.,
        size * (area / size).min_element(),
    )
}

fn circle(center: Vec2, edge: Vec2, size: Vec2) -> Vec<Vec2> {
    let radius = ((edge - center) * size).length();
    let segments = (radius.sqrt() * 5.).ceil().max(24.) as usize;
    (0..=segments)
        .map(|i| {
            center
                + Vec2::from_angle(std::f32::consts::TAU * i as f32 / segments as f32) * radius
                    / size
        })
        .collect()
}

impl Editor {
    /// Only Shift+F8 / Draw on view owns an annotation. Regular F8 feedback
    /// shares the canvas machinery but must never be readable through MCP.
    pub(in super::super) fn drawing_snapshot(
        &self,
        images: &Assets<Image>,
    ) -> Result<Image, &'static str> {
        let drawing = self
            .annotation
            .as_ref()
            .filter(|d| !d.close)
            .ok_or("Open Draw on view or Shift+F8 first")?;
        let mut image = self
            .canvas
            .as_ref()
            .and_then(|h| images.get(h))
            .ok_or("Drawing canvas is not ready")?
            .clone();
        // The circle under the pointer is an overlay until release. Include
        // it in the copy without committing it to the player's undo history.
        if let Some((center, edge)) = drawing.drag {
            let size = image.size().as_vec2();
            let radius = stroke_radius(image.width(), image.height());
            for pair in circle(center, edge, size).windows(2) {
                paint_segment_rgba(&mut image, pair[0] * size, pair[1] * size, radius);
            }
        }
        Ok(image)
    }
}

pub(super) fn edit(
    editor: &mut Editor,
    images: &mut Assets<Image>,
    keys: &ButtonInput<KeyCode>,
    mouse: &ButtonInput<MouseButton>,
    window: &Window,
    shots: &mut Screenshots,
    copy: impl FnOnce(arboard::ImageData<'_>) -> Result<(), arboard::Error>,
) {
    use Action::*;
    let Some(canvas) = editor.canvas.as_ref().and_then(|h| images.get(h)) else {
        return;
    };
    let size = canvas.size().as_vec2();
    let drawing = editor.annotation.as_mut().unwrap();
    let left = MouseButton::Left;
    let pos = window.cursor_position();
    let action = if mouse.just_pressed(MouseButton::Right)
        || (keys.any_pressed([
            KeyCode::ControlLeft,
            KeyCode::ControlRight,
            KeyCode::SuperLeft,
            KeyCode::SuperRight,
        ]) && keys.just_pressed(KeyCode::KeyZ))
    {
        Some(Undo)
    } else if mouse.just_pressed(left) {
        buttons(window.width())
            .into_iter()
            .find(|(_, _, rect)| pos.is_some_and(|p| rect.contains(p)))
            .map(|(button, _, _)| button)
    } else {
        None
    };
    if action.is_some() || mouse.just_pressed(left) {
        editor.status.clear();
    }
    if let Some(action) = action {
        editor.drawing = false;
        drawing.drag = None;
        match action {
            Pen | Circle => drawing.circle = action == Circle,
            Undo | Clear => {
                if action == Clear {
                    editor.strokes.clear();
                } else {
                    editor.strokes.pop();
                }
                rebuild_canvas(editor, images);
            }
            Save => shots.write(canvas.clone(), "Drawing", &editor.map),
            Copy => {
                // Use the full-resolution marked pixels, independent of UI scale.
                editor.status = match canvas.clone().try_into_dynamic() {
                    Ok(image) => {
                        let rgba = image.into_rgba8();
                        let data = arboard::ImageData {
                            width: rgba.width() as usize,
                            height: rgba.height() as usize,
                            bytes: rgba.into_raw().into(),
                        };
                        match copy(data) {
                            Ok(()) => "Drawing copied to clipboard.",
                            Err(_) => "Could not copy drawing. Try Save instead.",
                        }
                    }
                    Err(_) => "Could not convert the drawing for the clipboard.",
                }
                .into();
            }
            // Let the modal consume this press before returning to mouse-look.
            Close => drawing.close = true,
        }
        return;
    }
    let frame = frame(window.size(), size);
    if let Some(pos) = pos {
        let uv = ((pos - frame.min) / frame.size()).clamp(Vec2::ZERO, Vec2::ONE);
        if drawing.circle {
            if mouse.just_pressed(left) && frame.contains(pos) {
                drawing.drag = Some((uv, uv));
            } else if let Some((_, edge)) = &mut drawing.drag {
                *edge = uv;
            }
        } else {
            freehand(editor, images, mouse, frame.contains(pos), uv, size);
        }
    }
    if !mouse.pressed(left) {
        editor.drawing = false;
        if let Some((center, edge)) = editor.annotation.as_mut().unwrap().drag.take() {
            editor.strokes.push(circle(center, edge, size));
            rebuild_canvas(editor, images);
        }
    }
}

#[derive(Default)]
pub(in super::super) struct Icons(Option<[Handle<Image>; 2]>);

impl Icons {
    fn get(&mut self, images: &mut Assets<Image>, action: Action) -> Handle<Image> {
        // Monochrome camera and bin. No dependence on platform emoji fonts.
        let icons = self.0.get_or_insert_with(|| {
            [
                [
                    0x0000u16, 0x07e0, 0x0ff0, 0x7ffe, 0xffff, 0xfc3f, 0xf99f, 0xf3cf, 0xf3cf,
                    0xf99f, 0xfc3f, 0xffff, 0x7ffe, 0, 0, 0,
                ],
                [
                    0x03c0, 0x03c0, 0x7ffe, 0x7ffe, 0, 0x3ffc, 0x399c, 0x399c, 0x399c, 0x399c,
                    0x399c, 0x399c, 0x399c, 0x3ffc, 0x1ff8, 0,
                ],
            ]
            .map(|rows| {
                let img = image::RgbaImage::from_fn(16, 16, |x, y| {
                    let on = rows[y as usize] & (1u16 << x) != 0;
                    image::Rgba([255, 255, 255, if on { 255 } else { 0 }])
                });
                images.add(Image::from_dynamic(img.into(), true, default()))
            })
        });
        icons[usize::from(action == Action::Clear)].clone()
    }
}

pub(super) fn draw(
    ui: &mut ChildSpawnerCommands,
    editor: &Editor,
    drawing: &Drawing,
    images: &mut Assets<Image>,
    icons: &mut Icons,
    win: Vec2,
) {
    use Action::*;
    for (action, label, rect) in buttons(win.x) {
        let active = action == if drawing.circle { Circle } else { Pen };
        let bg = if active { 0xffae53 } else { 0x23433b };
        let fg = if active { 0x10201a } else { 0xffffff };
        let fg = crate::client::scene::color(fg);
        ui.spawn((
            Node {
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                column_gap: px(6),
                border_radius: BorderRadius::all(px(5)),
                ..at(rect.min.x, rect.min.y, rect.width(), rect.height())
            },
            BackgroundColor(crate::client::scene::color(bg)),
        ))
        .with_children(|row| {
            let icon = matches!(action, Save | Clear);
            if icon {
                row.spawn((
                    ImageNode::new(icons.get(images, action)).with_color(fg),
                    Node {
                        width: px(18),
                        height: px(18),
                        ..default()
                    },
                ));
            }
            if !icon || rect.width() > 70. {
                row.spawn((
                    Text::new(label),
                    TextFont::from_font_size(14.),
                    TextColor(fg),
                ));
            }
        });
    }
    let Some(handle) = &editor.canvas else { return };
    let Some(img) = images.get(handle) else {
        return;
    };
    let frame = frame(win, img.size().as_vec2());
    ui.spawn((
        ImageNode::new(handle.clone()),
        at(frame.min.x, frame.min.y, frame.width(), frame.height()),
    ));
    if let Some((center, edge)) = drawing.drag {
        let radius = ((center - edge) * frame.size()).length();
        let top = frame.min + center * frame.size() - Vec2::splat(radius);
        ui.spawn((Node {
            overflow: Overflow::clip(),
            ..at(frame.min.x, frame.min.y, frame.width(), frame.height())
        },))
            .with_child((
                Node {
                    border: UiRect::all(px(2.
                        * stroke_radius(img.width(), img.height())
                        * frame.width()
                        / img.width() as f32)),
                    border_radius: BorderRadius::MAX,
                    ..at(
                        top.x - frame.min.x,
                        top.y - frame.min.y,
                        2. * radius,
                        2. * radius,
                    )
                },
                BorderColor::all(Color::srgb_u8(232, 36, 36)),
            ));
    }
    if !editor.status.is_empty() {
        return;
    }
    let hint = if drawing.circle {
        "Drag from the center to the edge"
    } else {
        "Drag to draw"
    };
    ui.spawn((
        Text::new(format!(
            "{hint}    /    Right-click to undo    /    Save to screenshots/    /    Esc to close"
        )),
        TextFont::from_font_size(14.),
        TextColor(Color::WHITE),
        at(16., win.y - 32., win.x - 32., 24.),
    ));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::client::level_editor::LevelEditor;

    #[test]
    fn plain_f8_still_opens_feedback_and_a_draw_request_is_local_only() {
        let mut app = App::new();
        app.init_resource::<Editor>()
            .init_resource::<Controls>()
            .init_resource::<LevelEditor>()
            .init_resource::<Screenshots>()
            .init_resource::<Settings>()
            .init_resource::<Browser>()
            .init_resource::<Range>()
            .init_resource::<crate::sim::Player>()
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<ButtonInput<MouseButton>>()
            .init_resource::<Assets<Image>>()
            .add_message::<KeyboardInput>()
            .add_systems(PreUpdate, super::super::edit);
        let world = app.world_mut();
        let window = world
            .spawn((
                Window {
                    focused: true,
                    ..default()
                },
                CursorOptions {
                    grab_mode: bevy::window::CursorGrabMode::Locked,
                    visible: false,
                    ..default()
                },
            ))
            .id();
        world
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::F8);
        world.run_schedule(PreUpdate);
        assert!(world.resource::<Controls>().feedback);
        assert!(world.resource::<Editor>().annotation.is_none());
        let stale = world.resource::<Editor>().capture.unwrap().0;
        world
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::Escape);
        world.run_schedule(PreUpdate);
        assert!(!world.resource::<Controls>().feedback);
        world.resource_mut::<ButtonInput<KeyCode>>().reset_all();
        world.resource_mut::<LevelEditor>().annotate = true;
        world.run_schedule(PreUpdate);
        assert!(world.get::<CursorOptions>(window).unwrap().visible);
        assert!(world.resource::<Editor>().annotation.is_some());
        let current = world.resource::<Editor>().capture.unwrap().0;
        let image = Image::from_dynamic(image::RgbaImage::new(240, 120).into(), true, default());
        world.trigger(ScreenshotCaptured {
            entity: stale,
            image: image.clone(),
        });
        assert!(world.resource::<Editor>().canvas.is_none());
        world.trigger(ScreenshotCaptured {
            entity: current,
            image,
        });
        world
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::Enter);
        world.run_schedule(PreUpdate);
        let editor = world.resource::<Editor>();
        assert!(editor.canvas.is_some());
        assert!(editor.job.is_none() && editor.preview.is_none() && editor.status.is_empty());
    }

    #[test]
    fn drawing_capture_never_reads_feedback_or_a_closed_canvas() {
        let mut images = Assets::<Image>::default();
        let mut editor = Editor {
            tool: Tool::Draw,
            canvas: Some(images.add(Image::default())),
            ..default()
        };
        assert!(editor.drawing_snapshot(&images).is_err());
        editor.annotation = Some(Drawing {
            close: true,
            ..default()
        });
        assert!(editor.drawing_snapshot(&images).is_err());
        editor.annotation = Some(Drawing::default());
        editor.canvas = None;
        assert!(editor.drawing_snapshot(&images).is_err());
    }

    #[test]
    fn a_circle_stays_round_in_picture_pixels_and_is_one_undo_step() {
        let mut images = Assets::<Image>::default();
        let original = Image::from_dynamic(
            image::RgbaImage::from_pixel(320, 160, image::Rgba([255; 4])).into(),
            true,
            default(),
        );
        let canvas = images.add(original.clone());
        let mut editor = Editor {
            annotation: Some(Drawing::default()),
            canvas: Some(canvas.clone()),
            original: Some(images.add(original.clone())),
            ..default()
        };
        let mut window = Window::default();
        window.resolution.set(2146., 1200.);
        let mut mouse = ButtonInput::default();
        let size = original.size().as_vec2();
        let frame = frame(window.size(), size);
        let center = frame.center();
        let button = |action| {
            buttons(window.width())
                .into_iter()
                .find(|(a, _, _)| *a == action)
                .unwrap()
                .2
                .center()
        };
        let (circle, undo, clear, copy) = (
            button(Action::Circle),
            button(Action::Undo),
            button(Action::Clear),
            button(Action::Copy),
        );
        let copied = std::cell::RefCell::new(None);
        let mut input = |editor: &mut Editor, images: &mut Assets<Image>, pos, pressed| {
            window.set_cursor_position(pos);
            mouse.clear();
            if pressed {
                mouse.press(MouseButton::Left);
            } else {
                mouse.release(MouseButton::Left);
            }
            edit(
                editor,
                images,
                &default(),
                &mouse,
                &window,
                &mut Screenshots::default(),
                |image| {
                    copied.replace(Some(image.to_owned_img()));
                    Ok(())
                },
            );
        };
        input(&mut editor, &mut images, Some(center), true);
        input(&mut editor, &mut images, Some(center + Vec2::Y * 15.), true);
        input(&mut editor, &mut images, None, false);
        assert!(!editor.drawing);
        let pen = images.get(&canvas).unwrap().data.clone();
        assert!(pen != original.data);
        input(&mut editor, &mut images, Some(copy), true);
        input(&mut editor, &mut images, None, false);
        let image = copied.take().unwrap();
        assert_eq!((image.width, image.height), (320, 160));
        assert_eq!(image.bytes.as_ref(), pen.as_deref().unwrap());
        assert_eq!(editor.strokes.len(), 1);
        assert!(editor.status.contains("copied"));
        assert!(!editor.annotation.as_ref().unwrap().close);
        input(&mut editor, &mut images, Some(circle), true);
        input(&mut editor, &mut images, None, false);
        input(&mut editor, &mut images, Some(center), true);
        input(
            &mut editor,
            &mut images,
            Some(center + Vec2::X * frame.width() / 8.),
            true,
        );
        let snapshot = editor.drawing_snapshot(&images).unwrap();
        assert_ne!(snapshot.data, pen);
        assert_eq!(images.get(&canvas).unwrap().data, pen);
        assert_eq!(editor.strokes.len(), 1);
        input(&mut editor, &mut images, None, false);
        assert_eq!(editor.strokes.len(), 2);
        let committed = editor.drawing_snapshot(&images).unwrap();
        assert_eq!(committed.data, images.get(&canvas).unwrap().data);
        for point in &editor.strokes[1] {
            assert!((((*point - Vec2::splat(0.5)) * size).length() - 40.).abs() < 0.01);
        }
        assert!(images.get(&canvas).unwrap().data != pen);
        input(&mut editor, &mut images, Some(undo), true);
        assert!(images.get(&canvas).unwrap().data == pen);
        input(&mut editor, &mut images, None, false);
        input(&mut editor, &mut images, Some(clear), true);
        assert!(editor.strokes.is_empty());
        assert!(images.get(&canvas).unwrap().data == original.data);
    }
}
