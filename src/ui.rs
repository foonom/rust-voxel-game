//! All HUD and menu UI: crosshair, hotbar, debug overlay, title and pause.

use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::ui::Pressed;
use bevy::ui_widgets::{Activate, Button, observe};

use crate::app::{GameScreen, SaveState};
use crate::assets::BlockAssets;
use crate::block::Block;
use crate::player::{ActionCooldown, PlayerState};
use crate::streaming::Streaming;
use crate::visuals::TimeOfDay;

const TEXT_PRIMARY: Color = Color::srgb(0.94, 0.97, 1.0);
const TEXT_SECONDARY: Color = Color::srgb(0.68, 0.75, 0.84);
const PANEL_BG: Color = Color::srgba(0.035, 0.05, 0.075, 0.94);
const PANEL_BORDER: Color = Color::srgba(1.0, 1.0, 1.0, 0.14);
const BUTTON_BG: Color = Color::srgb(0.11, 0.15, 0.21);
const BUTTON_HOVER: Color = Color::srgb(0.17, 0.24, 0.33);
const BUTTON_PRESSED: Color = Color::srgb(0.20, 0.43, 0.34);

#[derive(Resource)]
pub struct HudState {
    pub debug_visible: bool,
    pub target_name: Option<&'static str>,
    pub toast_text: String,
    pub toast_time: f32,
    pub fps: f32,
}

impl Default for HudState {
    fn default() -> Self {
        Self {
            debug_visible: false,
            target_name: None,
            toast_text: String::new(),
            toast_time: 0.0,
            fps: 60.0,
        }
    }
}

impl HudState {
    pub fn toast(&mut self, text: impl Into<String>) {
        self.toast_text = text.into();
        self.toast_time = 2.2;
    }
}

#[derive(Component)]
pub(crate) struct TitleRoot;

#[derive(Component)]
pub(crate) struct PauseRoot;

#[derive(Component)]
pub(crate) struct HudRoot;

#[derive(Component)]
pub(crate) struct DebugRoot;

#[derive(Component)]
pub(crate) struct ToastRoot;

#[derive(Component)]
pub(crate) struct HotbarName;

#[derive(Component)]
pub(crate) struct PauseStatus;

#[derive(Component)]
pub(crate) struct HotbarSlot(usize);

#[derive(Component)]
pub(crate) struct HotbarIcon(usize);

pub fn spawn_ui(commands: &mut Commands, assets: &BlockAssets, seed: u32) {
    spawn_hud(commands, assets);
    spawn_title(commands, seed);
    spawn_pause(commands);
}

fn fullscreen_node() -> Node {
    Node {
        position_type: PositionType::Absolute,
        width: Val::Percent(100.0),
        height: Val::Percent(100.0),
        ..default()
    }
}

fn label(text: impl Into<String>, size: f32, color: Color) -> impl Bundle {
    (
        Text::new(text),
        TextFont {
            font_size: FontSize::Px(size),
            ..default()
        },
        TextColor(color),
    )
}

fn menu_button(text: &str) -> impl Bundle {
    (
        Button,
        Hovered::default(),
        Node {
            width: Val::Percent(100.0),
            height: Val::Px(48.0),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            border: UiRect::all(Val::Px(1.0)),
            border_radius: BorderRadius::all(Val::Px(8.0)),
            ..default()
        },
        BackgroundColor(BUTTON_BG),
        BorderColor::all(Color::srgba(1.0, 1.0, 1.0, 0.16)),
        children![label(text, 19.0, TEXT_PRIMARY)],
    )
}

fn spawn_hud(commands: &mut Commands, assets: &BlockAssets) {
    let mut hud = commands.spawn((fullscreen_node(), HudRoot, Visibility::Hidden));

    hud.with_children(|root| {
        // Crosshair: black backing bars with white bars on top.
        root.spawn((
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                ..default()
            },
            Pickable::IGNORE,
        ))
        .with_children(|center| {
            center
                .spawn((
                    Node {
                        width: Val::Px(22.0),
                        height: Val::Px(22.0),
                        ..default()
                    },
                    Pickable::IGNORE,
                ))
                .with_children(|crosshair| {
                    let bars = [
                        (1.0, 9.0, 20.0, 4.0, Color::srgba(0.0, 0.0, 0.0, 0.7)),
                        (9.0, 1.0, 4.0, 20.0, Color::srgba(0.0, 0.0, 0.0, 0.7)),
                        (2.0, 10.0, 18.0, 2.0, Color::WHITE),
                        (10.0, 2.0, 2.0, 18.0, Color::WHITE),
                    ];
                    for (left, top, width, height, color) in bars {
                        crosshair.spawn((
                            Node {
                                position_type: PositionType::Absolute,
                                left: Val::Px(left),
                                top: Val::Px(top),
                                width: Val::Px(width),
                                height: Val::Px(height),
                                ..default()
                            },
                            BackgroundColor(color),
                            Pickable::IGNORE,
                        ));
                    }
                });
        });

        // Hotbar.
        root.spawn((
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(0.0),
                right: Val::Px(0.0),
                bottom: Val::Px(12.0),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                row_gap: Val::Px(7.0),
                ..default()
            },
            Pickable::IGNORE,
        ))
        .with_children(|hotbar| {
            hotbar.spawn((
                Text::new("Grass"),
                TextFont {
                    font_size: FontSize::Px(16.0),
                    ..default()
                },
                TextColor(TEXT_PRIMARY),
                TextShadow::default(),
                HotbarName,
                Pickable::IGNORE,
            ));
            hotbar
                .spawn((
                    Node {
                        flex_direction: FlexDirection::Row,
                        column_gap: Val::Px(5.0),
                        ..default()
                    },
                    Pickable::IGNORE,
                ))
                .with_children(|row| {
                    for index in 0..9 {
                        let block = Block::HOTBAR[index];
                        let icon_tile = block.icon_tile() as usize;
                        let selected = index == 0;
                        let mut slot = row.spawn((
                            Node {
                                width: Val::Px(52.0),
                                height: Val::Px(52.0),
                                align_items: AlignItems::Center,
                                justify_content: JustifyContent::Center,
                                border: UiRect::all(Val::Px(2.0)),
                                border_radius: BorderRadius::all(Val::Px(5.0)),
                                ..default()
                            },
                            BackgroundColor(if selected {
                                Color::srgba(0.18, 0.24, 0.34, 0.92)
                            } else {
                                Color::srgba(0.04, 0.05, 0.08, 0.82)
                            }),
                            BorderColor::all(if selected {
                                Color::srgb(0.95, 0.97, 1.0)
                            } else {
                                Color::srgba(1.0, 1.0, 1.0, 0.18)
                            }),
                            HotbarSlot(index),
                            Pickable::IGNORE,
                        ));
                        slot.with_children(|slot| {
                            slot.spawn((
                                ImageNode::from_atlas_image(
                                    assets.atlas.clone(),
                                    TextureAtlas {
                                        layout: assets.atlas_layout.clone(),
                                        index: icon_tile,
                                    },
                                ),
                                Node {
                                    width: Val::Px(40.0),
                                    height: Val::Px(40.0),
                                    ..default()
                                },
                                HotbarIcon(index),
                                Pickable::IGNORE,
                            ));
                            slot.spawn((
                                Text::new(format!("{}", index + 1)),
                                TextFont {
                                    font_size: FontSize::Px(10.0),
                                    ..default()
                                },
                                TextColor(Color::srgba(1.0, 1.0, 1.0, 0.55)),
                                Node {
                                    position_type: PositionType::Absolute,
                                    right: Val::Px(3.0),
                                    bottom: Val::Px(1.0),
                                    ..default()
                                },
                                Pickable::IGNORE,
                            ));
                        });
                    }
                });
        });

        // Toast.
        root.spawn((
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(0.0),
                right: Val::Px(0.0),
                bottom: Val::Px(118.0),
                ..default()
            },
            Text::new(""),
            TextFont {
                font_size: FontSize::Px(17.0),
                ..default()
            },
            TextColor(TEXT_PRIMARY),
            TextShadow::default(),
            TextLayout::justify(Justify::Center),
            ToastRoot,
            Visibility::Hidden,
            Pickable::IGNORE,
        ));

        // Debug overlay.
        root.spawn((
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(12.0),
                top: Val::Px(12.0),
                padding: UiRect::all(Val::Px(10.0)),
                border: UiRect::all(Val::Px(1.0)),
                border_radius: BorderRadius::all(Val::Px(6.0)),
                ..default()
            },
            BackgroundColor(Color::srgba(0.02, 0.03, 0.05, 0.72)),
            BorderColor::all(Color::srgba(1.0, 1.0, 1.0, 0.1)),
            Text::new(""),
            TextFont {
                font_size: FontSize::Px(13.0),
                ..default()
            },
            TextColor(Color::srgb(0.9, 0.95, 0.9)),
            TextShadow::default(),
            DebugRoot,
            Visibility::Hidden,
            Pickable::IGNORE,
        ));

        // Keyboard reminder, top-right.
        root.spawn((
            Node {
                position_type: PositionType::Absolute,
                right: Val::Px(14.0),
                top: Val::Px(12.0),
                ..default()
            },
            Text::new("Esc  pause     F3  debug     F  fly"),
            TextFont {
                font_size: FontSize::Px(13.0),
                ..default()
            },
            TextColor(Color::srgba(1.0, 1.0, 1.0, 0.55)),
            TextShadow::default(),
            Pickable::IGNORE,
        ));
    });
}

fn spawn_title(commands: &mut Commands, seed: u32) {
    let mut root = commands.spawn((
        Node {
            position_type: PositionType::Absolute,
            width: Val::Percent(100.0),
            height: Val::Percent(100.0),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            ..default()
        },
        BackgroundColor(Color::srgba(0.01, 0.02, 0.035, 0.55)),
        TitleRoot,
        GlobalZIndex(10),
    ));

    root.with_children(|root| {
        root.spawn((
            Node {
                width: Val::Px(600.0),
                max_width: Val::Percent(90.0),
                padding: UiRect::all(Val::Px(30.0)),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                row_gap: Val::Px(12.0),
                border: UiRect::all(Val::Px(1.0)),
                border_radius: BorderRadius::all(Val::Px(14.0)),
                ..default()
            },
            BackgroundColor(PANEL_BG),
            BorderColor::all(PANEL_BORDER),
        ))
        .with_children(|panel| {
            panel.spawn((
                Text::new("VOXELCRAFT"),
                TextFont {
                    font_size: FontSize::Px(56.0),
                    ..default()
                },
                TextColor(Color::srgb(0.98, 0.9, 0.7)),
                TextShadow::default(),
            ));
            panel.spawn((
                Text::new("A little world made of blocks"),
                TextFont {
                    font_size: FontSize::Px(18.0),
                    ..default()
                },
                TextColor(TEXT_SECONDARY),
            ));
            panel.spawn((
                Node {
                    width: Val::Percent(100.0),
                    height: Val::Px(1.0),
                    margin: UiRect::vertical(Val::Px(6.0)),
                    ..default()
                },
                BackgroundColor(Color::srgba(1.0, 1.0, 1.0, 0.12)),
            ));
            panel.spawn((
                Text::new(
                    "WASD  move      Space  jump / swim\n\
                     Shift  sprint / descend      F  creative flight\n\
                     Left click  break      Right click  place\n\
                     Middle click  pick      Wheel / 1-9  hotbar\n\
                     R  respawn      F3  debug      Esc  pause",
                ),
                TextFont {
                    font_size: FontSize::Px(14.0),
                    ..default()
                },
                TextColor(Color::srgb(0.8, 0.86, 0.94)),
                TextLayout::justify(Justify::Center),
            ));
            panel.spawn((
                Text::new(format!("seed 0x{seed:08X}   |   world saves automatically")),
                TextFont {
                    font_size: FontSize::Px(13.0),
                    ..default()
                },
                TextColor(TEXT_SECONDARY),
                Node {
                    margin: UiRect::bottom(Val::Px(4.0)),
                    ..default()
                },
            ));
            panel.spawn((
                menu_button("Play"),
                observe(
                    |_: On<Activate>,
                     mut screen: ResMut<GameScreen>,
                     mut cooldown: ResMut<ActionCooldown>| {
                        cooldown.menu_grace.reset();
                        *screen = GameScreen::Playing;
                    },
                ),
            ));
        });
    });
}

fn spawn_pause(commands: &mut Commands) {
    let mut root = commands.spawn((
        Node {
            position_type: PositionType::Absolute,
            width: Val::Percent(100.0),
            height: Val::Percent(100.0),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            ..default()
        },
        BackgroundColor(Color::srgba(0.01, 0.02, 0.035, 0.62)),
        PauseRoot,
        Visibility::Hidden,
        GlobalZIndex(20),
    ));

    root.with_children(|root| {
        root.spawn((
            Node {
                width: Val::Px(420.0),
                max_width: Val::Percent(90.0),
                padding: UiRect::all(Val::Px(26.0)),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                row_gap: Val::Px(10.0),
                border: UiRect::all(Val::Px(1.0)),
                border_radius: BorderRadius::all(Val::Px(14.0)),
                ..default()
            },
            BackgroundColor(PANEL_BG),
            BorderColor::all(PANEL_BORDER),
        ))
        .with_children(|panel| {
            panel.spawn((
                Text::new("Paused"),
                TextFont {
                    font_size: FontSize::Px(40.0),
                    ..default()
                },
                TextColor(TEXT_PRIMARY),
                TextShadow::default(),
            ));
            panel.spawn((
                Text::new("Take a breath. The world will wait."),
                TextFont {
                    font_size: FontSize::Px(14.0),
                    ..default()
                },
                TextColor(TEXT_SECONDARY),
                Node {
                    margin: UiRect::bottom(Val::Px(8.0)),
                    ..default()
                },
            ));

            panel.spawn((
                menu_button("Resume"),
                observe(
                    |_: On<Activate>,
                     mut screen: ResMut<GameScreen>,
                     mut cooldown: ResMut<ActionCooldown>| {
                        cooldown.menu_grace.reset();
                        *screen = GameScreen::Playing;
                    },
                ),
            ));
            panel.spawn((
                menu_button("Save world"),
                observe(|_: On<Activate>, mut save: ResMut<SaveState>| {
                    save.requested = true;
                }),
            ));
            panel.spawn((
                menu_button("Quit to title"),
                observe(
                    |_: On<Activate>,
                     mut screen: ResMut<GameScreen>,
                     mut save: ResMut<SaveState>| {
                        save.requested = true;
                        *screen = GameScreen::Title;
                    },
                ),
            ));
            panel.spawn((
                menu_button("Quit game"),
                observe(
                    |_: On<Activate>,
                     streaming: Res<Streaming>,
                     save: Res<SaveState>,
                     mut commands: Commands| {
                        if let Err(error) = crate::save::save(
                            streaming.world.seed(),
                            &save.path,
                            streaming.world.edits(),
                        ) {
                            eprintln!("Could not save world: {error}");
                        }
                        commands.write_message(AppExit::Success);
                    },
                ),
            ));

            panel.spawn((
                Text::new("No changes yet"),
                TextFont {
                    font_size: FontSize::Px(12.0),
                    ..default()
                },
                TextColor(TEXT_SECONDARY),
                Node {
                    margin: UiRect::top(Val::Px(4.0)),
                    ..default()
                },
                PauseStatus,
            ));
        });
    });
}

type ScreenRoots<'w, 's> = Query<
    'w,
    's,
    (
        &'static mut Visibility,
        Has<TitleRoot>,
        Has<PauseRoot>,
        Has<HudRoot>,
    ),
    Or<(With<TitleRoot>, With<PauseRoot>, With<HudRoot>)>,
>;

pub(crate) fn sync_screen_visibility(screen: Res<GameScreen>, mut roots: ScreenRoots) {
    for (mut visibility, title, pause, hud) in &mut roots {
        let visible = if title {
            *screen == GameScreen::Title
        } else if pause {
            *screen == GameScreen::Paused
        } else if hud {
            *screen == GameScreen::Playing
        } else {
            true
        };
        *visibility = if visible {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
    }
}

pub(crate) fn update_button_styles(
    mut buttons: Query<
        (
            &Hovered,
            Has<Pressed>,
            &mut BackgroundColor,
            &mut BorderColor,
        ),
        With<Button>,
    >,
) {
    for (hovered, pressed, mut background, mut border) in &mut buttons {
        if pressed {
            background.0 = BUTTON_PRESSED;
            border.set_all(Color::srgb(0.65, 0.92, 0.74));
        } else if hovered.get() {
            background.0 = BUTTON_HOVER;
            border.set_all(Color::srgba(1.0, 1.0, 1.0, 0.34));
        } else {
            background.0 = BUTTON_BG;
            border.set_all(Color::srgba(1.0, 1.0, 1.0, 0.16));
        }
    }
}

pub(crate) fn update_hotbar_display(
    player: Res<PlayerState>,
    mut name_query: Query<&mut Text, With<HotbarName>>,
    mut slots: Query<(&HotbarSlot, &mut BackgroundColor, &mut BorderColor)>,
    mut icons: Query<(&HotbarIcon, &mut ImageNode)>,
) {
    if let Ok(mut text) = name_query.single_mut() {
        let name = player.selected_block().display_name();
        if text.as_str() != name {
            **text = name.to_string();
        }
    }

    for (slot, mut background, mut border) in &mut slots {
        let selected = slot.0 == player.selected;
        background.0 = if selected {
            Color::srgba(0.18, 0.24, 0.34, 0.92)
        } else {
            Color::srgba(0.04, 0.05, 0.08, 0.82)
        };
        border.set_all(if selected {
            Color::srgb(0.95, 0.97, 1.0)
        } else {
            Color::srgba(1.0, 1.0, 1.0, 0.18)
        });
    }

    for (icon, mut image) in &mut icons {
        let tile = player.hotbar[icon.0].icon_tile() as usize;
        if let Some(atlas) = &mut image.texture_atlas
            && atlas.index != tile
        {
            atlas.index = tile;
        }
    }
}

pub(crate) fn update_toast(
    time: Res<Time>,
    screen: Res<GameScreen>,
    mut hud: ResMut<HudState>,
    mut toast: Query<(&mut Text, &mut Visibility), With<ToastRoot>>,
) {
    hud.toast_time = (hud.toast_time - time.delta_secs()).max(0.0);
    let visible = hud.toast_time > 0.0 && *screen == GameScreen::Playing;
    if let Ok((mut text, mut visibility)) = toast.single_mut() {
        *visibility = if visible {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
        if visible && text.as_str() != hud.toast_text {
            **text = hud.toast_text.clone();
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn update_debug_overlay(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    screen: Res<GameScreen>,
    player: Res<PlayerState>,
    streaming: Res<Streaming>,
    time_of_day: Res<TimeOfDay>,
    mut hud: ResMut<HudState>,
    mut debug: Query<(&mut Text, &mut Visibility), With<DebugRoot>>,
) {
    let dt = time.delta_secs();
    if dt > 0.0 {
        hud.fps = hud.fps * 0.92 + (1.0 / dt) * 0.08;
    }
    if *screen == GameScreen::Playing && keys.just_pressed(KeyCode::F3) {
        hud.debug_visible = !hud.debug_visible;
    }
    let visible = hud.debug_visible && *screen == GameScreen::Playing;
    let Ok((mut text, mut visibility)) = debug.single_mut() else {
        return;
    };
    *visibility = if visible {
        Visibility::Visible
    } else {
        Visibility::Hidden
    };
    if !visible {
        return;
    }

    let wx = player.feet.x.floor() as i32;
    let wz = player.feet.z.floor() as i32;
    let biome = streaming.generator.biome_at(wx, wz).name();
    let chunk = crate::chunk::BlockPos::from_f32(player.feet.x, 0.0, player.feet.z).chunk();
    let facing = {
        let angle = (-player.yaw).rem_euclid(std::f32::consts::TAU);
        let index = ((angle / (std::f32::consts::TAU / 8.0)).round() as usize) % 8;
        ["N", "NE", "E", "SE", "S", "SW", "W", "NW"][index]
    };
    let hours = (time_of_day.time * 24.0 + 6.0) % 24.0;
    let minutes = (hours.fract() * 60.0) as u32;
    let mode = if player.flying {
        "creative flight"
    } else if player.in_water {
        "swimming"
    } else if player.on_ground {
        "walking"
    } else {
        "airborne"
    };

    let target = hud.target_name.unwrap_or("-");
    let new_text = format!(
        "Voxelcraft | {:.0} fps\n\
         position  {:.1} / {:.1} / {:.1}\n\
         chunk     {} {}    biome  {}\n\
         facing    {}    time  {:02}:{:02}\n\
         state     {}    mode  {}\n\
         chunks    {} loaded | {} rendered | {} pending\n\
         meshes    {} sections | {} dirty\n\
         edits     {}    seed  0x{:08X}\n\
         looking at  {}\n\
         F3 debug | F fly | R respawn | Esc pause",
        hud.fps,
        player.feet.x,
        player.feet.y,
        player.feet.z,
        chunk.x,
        chunk.z,
        biome,
        facing,
        hours.floor() as u32,
        minutes,
        if player.sprinting {
            "sprinting"
        } else {
            "idle"
        },
        mode,
        streaming.world.chunk_count(),
        streaming.visual_section_count(),
        streaming.pending_count(),
        streaming.visual_section_count(),
        streaming.dirty_count(),
        streaming.world.edit_count(),
        streaming.world.seed(),
        target,
    );
    if text.as_str() != new_text {
        **text = new_text;
    }
}

pub(crate) fn update_pause_status(
    save: Res<SaveState>,
    mut status: Query<&mut Text, With<PauseStatus>>,
) {
    if let Ok(mut text) = status.single_mut() {
        let new_status = if save.dirty {
            "Unsaved changes".to_string()
        } else {
            save.status.clone()
        };
        if text.as_str() != new_status {
            **text = new_status;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hotbar_blocks_have_icons() {
        for block in Block::HOTBAR {
            assert!(block.icon_tile() < 64);
        }
    }

    #[test]
    fn hud_toast_sets_a_visible_timer() {
        let mut hud = HudState::default();
        assert_eq!(hud.toast_time, 0.0);
        hud.toast("Saved");
        assert!(hud.toast_time > 2.0);
        assert_eq!(hud.toast_text, "Saved");
    }
}
