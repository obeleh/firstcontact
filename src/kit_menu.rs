//! The kit menu (#243): choose a role and a rifle without chat commands.
//! It opens with K in play or from the match lobby, shows the kit in hand,
//! and lists every role with the rifles it may carry. A click or the arrow
//! keys pick a row, and the pick stays while the pointer crosses other rows
//! on its way to APPLY (#412). Enter or APPLY confirms, Esc or CANCEL keeps the
//! current kit. Online the choice goes to the server as `/role`, which
//! validates it and answers when it applies.
use super::{Controls, browser, hud_style, scene, settings};
use crate::net;
use crate::sim::{Player, RifleVariant, UnitRole};
use bevy::prelude::*;

/// A role and the rifle to carry with it.
pub type Kit = (UnitRole, RifleVariant);

/// Every kit the menu offers, role by role.
pub fn options() -> Vec<Kit> {
    UnitRole::ALL
        .into_iter()
        .flat_map(|role| role.rifles().iter().map(move |&rifle| (role, rifle)))
        .collect()
}

/// The chat command that asks the server for a kit.
pub fn order((role, rifle): Kit) -> String {
    format!(
        "/role {} {}",
        role.specs().label.to_lowercase(),
        rifle.specs().label.replace(' ', "").to_lowercase()
    )
}

/// One menu row: the role, the rifle and the role's own equipment.
fn row_label((role, rifle): Kit) -> String {
    let equipment = role.equipment();
    let mut label = format!("{:<10} {}", role.specs().label, rifle.specs().label);
    if !equipment.is_empty() {
        label.push_str(&format!("   + {equipment}"));
    }
    label
}

/// What the soldier carries now.
fn current(p: &Player) -> String {
    let mut kit = format!(
        "In hand: {} with {}. Frags {}, smoke {}, sensor {}",
        p.role.specs().label,
        p.rifle.specs().label,
        p.frags,
        p.smokes,
        p.sensors
    );
    if p.role == UnitRole::Grenadier {
        kit.push_str(&format!(", 40mm {}", p.grenades));
    }
    if p.role == UnitRole::Medic {
        kit.push_str(&format!(", medkits {}", p.medkits));
    }
    kit
}

/// A key the menu answers to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuKey {
    Up,
    Down,
    Confirm,
    Cancel,
}

#[derive(Resource, Default)]
pub(super) struct KitMenu {
    pub open: bool,
    /// The menu closed this frame or the last, so the click or key that
    /// closed it must not reach the game.
    pub just_closed: bool,
    highlight: usize,
}

impl KitMenu {
    /// Opens on the kit in hand.
    pub fn show(&mut self, kit: Kit) {
        self.open = true;
        self.highlight = options().iter().position(|&k| k == kit).unwrap_or(0);
    }

    fn close(&mut self) {
        self.open = false;
        self.just_closed = true;
    }

    /// Handles a key. Returns the kit to apply on confirm.
    pub fn press(&mut self, key: MenuKey) -> Option<Kit> {
        let n = options().len();
        match key {
            MenuKey::Up => self.highlight = (self.highlight + n - 1) % n,
            MenuKey::Down => self.highlight = (self.highlight + 1) % n,
            MenuKey::Cancel => self.close(),
            MenuKey::Confirm => {
                self.close();
                return options().get(self.highlight).copied();
            }
        }
        None
    }

    /// Answers the pointer on a row. Only a click picks it: passing over
    /// rows on the way to APPLY must not change the kit (#412).
    pub fn pointer(&mut self, row: usize, interaction: Interaction) {
        if interaction == Interaction::Pressed && row < options().len() {
            self.highlight = row;
        }
    }
}

#[derive(Component)]
pub(super) struct Root;
#[derive(Component)]
pub(super) struct CurrentText;
#[derive(Component)]
pub(super) struct HintText;
#[derive(Component)]
pub(super) struct KitRow(usize);
#[derive(Component, Clone, Copy)]
pub(super) enum KitAction {
    Apply,
    Cancel,
}
/// A button elsewhere, as in the match lobby, that opens the menu.
#[derive(Component)]
pub(super) struct OpenKit;

const ROW_FILL: Color = Color::srgba(0.08, 0.11, 0.10, 0.96);
const ROW_LIT: Color = Color::srgba(0.20, 0.32, 0.26, 0.98);
/// A row under the pointer that is not picked: shaded, not selected.
const ROW_HOVER: Color = Color::srgba(0.12, 0.17, 0.15, 0.97);

fn label(text: &str, size: f32, color: Color) -> impl Bundle {
    (
        Text::new(text),
        TextFont {
            font_size: size,
            ..default()
        },
        TextColor(color),
    )
}

/// A button that opens the kit menu, for other panels.
pub(super) fn open_button() -> impl Bundle {
    (
        Button,
        OpenKit,
        Node {
            padding: UiRect::axes(px(14), px(8)),
            border: UiRect::all(px(1.5)),
            ..default()
        },
        BackgroundColor(ROW_FILL),
        BorderColor::all(scene::color(hud_style::ACCENT_NORMAL)),
        children![label("KIT", 13., Color::WHITE)],
    )
}

fn action_button(action: KitAction, text: &str, accent: Color) -> impl Bundle {
    (
        Button,
        action,
        Node {
            padding: UiRect::axes(px(14), px(8)),
            border: UiRect::all(px(1.5)),
            ..default()
        },
        BackgroundColor(ROW_FILL),
        BorderColor::all(accent),
        children![label(text, 13., Color::WHITE)],
    )
}

pub(super) fn setup(mut commands: Commands) {
    commands
        .spawn((
            Root,
            GlobalZIndex(46),
            Node {
                position_type: PositionType::Absolute,
                top: px(120),
                left: percent(50.),
                margin: UiRect::left(px(-230)),
                width: px(460),
                padding: UiRect::all(px(16)),
                flex_direction: FlexDirection::Column,
                row_gap: px(8),
                display: Display::None,
                ..default()
            },
            BackgroundColor(Color::srgba(0.02, 0.035, 0.03, 0.94)),
            hud_style::panel_outline(hud_style::BORDER_NORMAL),
        ))
        .with_children(|root| {
            root.spawn(label("KIT", 16., scene::color(0xffae53)));
            root.spawn((
                CurrentText,
                label("", 13., scene::color(hud_style::TEXT_PRIMARY)),
            ));
            for (i, kit) in options().into_iter().enumerate() {
                root.spawn((
                    Button,
                    KitRow(i),
                    Node {
                        padding: UiRect::axes(px(10), px(5)),
                        ..default()
                    },
                    BackgroundColor(ROW_FILL),
                    children![label(&row_label(kit), 13., Color::WHITE)],
                ));
            }
            root.spawn(Node {
                column_gap: px(8),
                margin: UiRect::top(px(4)),
                ..default()
            })
            .with_children(|buttons| {
                buttons.spawn(action_button(
                    KitAction::Apply,
                    "APPLY (Enter)",
                    scene::color(hud_style::ACCENT_NORMAL),
                ));
                buttons.spawn(action_button(
                    KitAction::Cancel,
                    "CANCEL (Esc)",
                    hud_style::BORDER_NORMAL,
                ));
            });
            root.spawn((
                HintText,
                label("", 12., scene::color(hud_style::TEXT_SECONDARY)),
            ));
        });
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn update(
    mut menu: ResMut<KitMenu>,
    mut link: Option<ResMut<net::Client>>,
    mut p: ResMut<Player>,
    prefs: Res<settings::Settings>,
    browser: Res<browser::Browser>,
    controls: Res<Controls>,
    keys: Res<ButtonInput<KeyCode>>,
    mut root: Single<&mut Node, With<Root>>,
    mut texts: ParamSet<(
        Single<&mut Text, With<CurrentText>>,
        Single<&mut Text, With<HintText>>,
    )>,
    rows: Query<(&Interaction, &KitRow), Changed<Interaction>>,
    actions: Query<(&Interaction, &KitAction), Changed<Interaction>>,
    openers: Query<&Interaction, (Changed<Interaction>, With<OpenKit>)>,
    mut fills: Query<(&KitRow, &Interaction, &mut BackgroundColor)>,
) {
    let was_open = menu.open;
    menu.just_closed = false;
    let link_ok = link
        .as_deref()
        .is_none_or(|l| l.error.is_none() && !l.retrying());
    let occluded = prefs.open
        || browser.open
        || controls.feedback
        || controls.draft.is_some()
        || controls.console.is_some()
        || !link_ok;
    let kit = (p.role, p.rifle);
    let mut chosen = None;
    if occluded {
        if menu.open {
            menu.close();
        }
    } else if !menu.open {
        let opener = openers.iter().any(|i| *i == Interaction::Pressed);
        if opener || prefs.just_pressed(&keys, KeyCode::KeyK) {
            menu.show(kit);
        }
    } else {
        let key = if keys.just_pressed(KeyCode::Escape) || prefs.just_pressed(&keys, KeyCode::KeyK)
        {
            Some(MenuKey::Cancel)
        } else if keys.any_just_pressed([KeyCode::Enter, KeyCode::NumpadEnter]) {
            Some(MenuKey::Confirm)
        } else if keys.just_pressed(KeyCode::ArrowUp) {
            Some(MenuKey::Up)
        } else if keys.just_pressed(KeyCode::ArrowDown) {
            Some(MenuKey::Down)
        } else {
            None
        };
        if let Some(key) = key {
            chosen = menu.press(key);
        }
        // A click picks the row; APPLY or Enter confirms it.
        for (interaction, row) in &rows {
            menu.pointer(row.0, *interaction);
        }
        for (interaction, action) in &actions {
            if *interaction == Interaction::Pressed {
                chosen = match action {
                    KitAction::Apply => menu.press(MenuKey::Confirm),
                    KitAction::Cancel => menu.press(MenuKey::Cancel),
                };
            }
        }
    }
    if let Some(choice) = chosen.filter(|&c| c != kit) {
        // The server validates the order and answers in chat when the
        // kit applies. Offline every listed kit is valid.
        match link.as_deref_mut() {
            Some(link) => link.say(order(choice)),
            None => {
                let (role, rifle) = choice;
                let _ = p.select_kit(role, rifle);
            }
        }
    }
    root.display = if menu.open {
        Display::Flex
    } else {
        Display::None
    };
    if !menu.open {
        return;
    }
    if !was_open || p.is_changed() {
        texts.p0().0 = current(&p);
    }
    texts.p1().0 = format!(
        "Click or Up/Down to choose, Enter to apply, Esc or {} to cancel.{}",
        prefs.label(KeyCode::KeyK),
        if link.is_some() {
            " The server answers in chat: at once, or from your next life while down."
        } else {
            ""
        }
    );
    for (row, interaction, mut fill) in &mut fills {
        fill.0 = if row.0 == menu.highlight {
            ROW_LIT
        } else if *interaction == Interaction::Hovered {
            ROW_HOVER
        } else {
            ROW_FILL
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_menu_lists_every_role_with_its_rifles_and_orders_them_by_chat() {
        let kits = options();
        assert_eq!(kits.len(), 8);
        let sniper: Vec<_> = kits
            .iter()
            .filter(|(role, _)| *role == UnitRole::Sniper)
            .map(|(_, rifle)| rifle.specs().label)
            .collect();
        assert_eq!(sniper, ["M24 SWS", "M82A1", "MK12"]);
        assert_eq!(
            order((UnitRole::Sniper, RifleVariant::SniperHeavy)),
            "/role sniper m82a1"
        );
        assert_eq!(
            order((UnitRole::Sniper, RifleVariant::SniperBolt)),
            "/role sniper m24sws"
        );
        // Each order names a kit the server's parsers read back.
        for kit in kits {
            let line = order(kit);
            let mut words = line.split_whitespace().skip(1);
            assert_eq!(words.next().and_then(UnitRole::parse), Some(kit.0));
            assert_eq!(words.next().and_then(RifleVariant::parse), Some(kit.1));
        }
        assert!(row_label((UnitRole::Grenadier, RifleVariant::Service)).contains("40mm"));
    }

    #[test]
    fn a_clicked_kit_stays_picked_while_the_pointer_crosses_other_rows() {
        let row = |kit: Kit| options().iter().position(|&k| k == kit).unwrap();
        let mk12 = row((UnitRole::Rifleman, RifleVariant::Marksman));
        let medic = row((UnitRole::Medic, RifleVariant::Carbine));
        let mut menu = KitMenu::default();
        menu.show((UnitRole::Rifleman, RifleVariant::Service));
        menu.pointer(mk12, Interaction::Pressed);
        menu.pointer(mk12, Interaction::Hovered);
        menu.pointer(mk12, Interaction::None);
        menu.pointer(medic, Interaction::Hovered);
        menu.pointer(medic, Interaction::None);
        assert_eq!(
            menu.press(MenuKey::Confirm),
            Some((UnitRole::Rifleman, RifleVariant::Marksman)),
            "APPLY takes the clicked kit, not the last row passed over"
        );
        menu.show((UnitRole::Rifleman, RifleVariant::Service));
        menu.pointer(mk12, Interaction::Pressed);
        menu.pointer(medic, Interaction::Pressed);
        assert_eq!(
            options()[menu.highlight],
            (UnitRole::Medic, RifleVariant::Carbine),
            "clicking another row changes the pick"
        );
        menu.press(MenuKey::Up);
        assert_ne!(menu.highlight, medic, "arrow keys still move the pick");
    }

    #[test]
    fn keys_move_wrap_confirm_and_cancel() {
        let mut menu = KitMenu::default();
        menu.show((UnitRole::Sniper, RifleVariant::SniperBolt));
        assert!(menu.open);
        assert_eq!(menu.press(MenuKey::Down), None);
        assert_eq!(
            menu.press(MenuKey::Confirm),
            Some((UnitRole::Sniper, RifleVariant::SniperHeavy))
        );
        assert!(!menu.open && menu.just_closed);
        menu.show((UnitRole::Rifleman, RifleVariant::Service));
        menu.press(MenuKey::Up);
        assert_eq!(
            options()[menu.highlight],
            (UnitRole::Medic, RifleVariant::Carbine)
        );
        menu.press(MenuKey::Down);
        assert_eq!(menu.press(MenuKey::Cancel), None, "cancel keeps the kit");
        assert!(!menu.open);
        let mut p = Player::default();
        assert!(current(&p).starts_with("In hand: RIFLEMAN with M16A4"));
        p.select_kit(UnitRole::Medic, RifleVariant::Carbine)
            .unwrap();
        assert!(current(&p).ends_with("medkits 3"));
    }
}
