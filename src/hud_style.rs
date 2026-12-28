//! Shared visual tokens and panel builders for the combat HUD (Issue #60).
//!
//! Uses the bottom-right ammunition (#39) and vitals panels as the reference:
//! translucent charcoal backdrops, pale mint primary readouts, muted sage
//! secondary/diagnostic labels, thin accent bars, and preserved amber/coral
//! injury and warning colors.

use super::*;

pub const MARGIN: f32 = 16.;
pub const PAD_X: f32 = 12.;
pub const PAD_Y: f32 = 8.;
pub const ACCENT_HEIGHT: f32 = 2.;

/// Menus stay opaque enough to read over sky and bright paving.
pub const MENU_PANEL: Color = Color::srgba(0.02, 0.035, 0.03, 0.97);
pub const MENU_BUTTON: Color = Color::srgba(0.08, 0.11, 0.10, 0.96);
pub const MENU_TITLE: Color = Color::srgb(1., 0.72, 0.30);
pub const MENU_TEXT: Color = Color::srgb(0.83, 0.92, 0.87);

pub const PANEL_BG: Color = Color::srgba(0.025, 0.04, 0.035, 0.85);
pub const PANEL_BG_SUBTLE: Color = Color::srgba(0.025, 0.04, 0.035, 0.78);

pub const TEXT_PRIMARY: u32 = 0xd3ebde;
pub const TEXT_SECONDARY: u32 = 0x8ba397;
pub const TEXT_MUTED: u32 = 0x6e8278;

pub const ACCENT_NORMAL: u32 = 0x7cc4a0;
pub const WARN_AMBER: u32 = 0xffb84d;
pub const ALERT_RED: u32 = 0xff5c4d;
pub const INJURY_PEACH: u32 = 0xffb49a;

/// Round-trip latency in the status strip and the Tab scoreboard.
pub fn ping_color(ms: u32) -> Color {
    match ms {
        0..70 => Color::srgb(0.49, 0.77, 0.63),
        70..140 => Color::srgb(1.0, 0.68, 0.33),
        _ => Color::srgb(1.0, 0.36, 0.30),
    }
}

pub const BORDER_NORMAL: Color = Color::srgba(0.45, 0.62, 0.54, 0.38);
pub const BORDER_WARN: Color = Color::srgba(1.0, 0.72, 0.30, 0.72);
pub const BORDER_ALERT: Color = Color::srgba(1.0, 0.36, 0.30, 0.85);

pub fn panel_outline(color: Color) -> Outline {
    Outline {
        width: px(1),
        offset: px(0),
        color,
    }
}

pub fn accent_bar(color: Color) -> impl Bundle {
    (
        Node {
            width: percent(100.),
            height: px(ACCENT_HEIGHT),
            ..default()
        },
        BackgroundColor(color),
    )
}

pub fn health_border(hp: u8, injured: bool) -> Color {
    if hp == 0 {
        BORDER_ALERT
    } else if injured || hp < 100 {
        BORDER_WARN
    } else {
        BORDER_NORMAL
    }
}

pub(super) fn truncate_name(name: &str, max_chars: usize) -> String {
    let count = name.chars().count();
    if count <= max_chars {
        return name.to_owned();
    }
    if max_chars <= 3 {
        return name.chars().take(max_chars).collect();
    }
    let mut out: String = name.chars().take(max_chars - 3).collect();
    out.push_str("...");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn health_border_preserves_normal_warning_and_down_states() {
        assert_eq!(health_border(100, false), BORDER_NORMAL);
        assert_eq!(health_border(72, true), BORDER_WARN);
        assert_eq!(health_border(0, true), BORDER_ALERT);
    }

    #[test]
    fn panel_backdrop_stays_opaque_enough_for_bright_sky_and_nvg_legibility() {
        let bg = PANEL_BG.to_srgba();
        assert!(
            bg.alpha >= 0.80,
            "primary HUD panel alpha too low: {}",
            bg.alpha
        );
        let subtle = PANEL_BG_SUBTLE.to_srgba();
        assert!(
            subtle.alpha >= 0.74,
            "secondary HUD panel alpha too low: {}",
            subtle.alpha
        );
    }
}

pub(crate) use bevy::picking::hover::Hovered;
pub(crate) use bevy::ui::Pressed;

/// Marks a clickable menu node. Bevy's headless button inserts [`Pressed`]
/// while the pointer holds the node down, and picking keeps [`Hovered`] up to
/// date. Only nodes with [`Pickable`](bevy::picking::Pickable) take part in UI picking (see
/// [`picking_settings`]), so overlays never take a click from a button.
#[derive(Component, Debug, Default, Clone, Copy, PartialEq, Eq)]
#[require(Node, bevy::ui_widgets::Button, Hovered, bevy::picking::Pickable)]
pub(crate) struct Button;

/// UI picking considers only [`Button`] nodes and their text, the way
/// `FocusPolicy` let overlays pass the pointer through before Bevy 0.20.
pub(crate) fn picking_settings() -> bevy::ui::picking_backend::UiPickingSettings {
    bevy::ui::picking_backend::UiPickingSettings {
        require_markers: true,
    }
}

/// A [`Button`]'s pointer state.
#[derive(bevy::ecs::query::QueryData)]
pub(crate) struct PointerState {
    hovered: &'static Hovered,
    pressed: Option<Ref<'static, Pressed>>,
}

impl PointerStateItem<'_, '_> {
    pub(crate) fn hovered(&self) -> bool {
        self.hovered.get()
    }

    pub(crate) fn pressed(&self) -> bool {
        self.pressed.is_some()
    }

    /// True in the frame the pointer pressed the button.
    pub(crate) fn just_pressed(&self) -> bool {
        self.pressed.as_ref().is_some_and(Ref::is_added)
    }

    /// True while the pointer is over the button or holds it down.
    pub(crate) fn engaged(&self) -> bool {
        self.hovered() || self.pressed()
    }
}
