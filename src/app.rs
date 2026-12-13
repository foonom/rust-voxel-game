//! Application plugin, screen flow, save handling and startup wiring.

use std::collections::HashMap;
use std::path::PathBuf;

use bevy::prelude::*;
use bevy::window::{PrimaryWindow, WindowCloseRequested};

use crate::assets::{self};
use crate::block::Block;
use crate::chunk::BlockPos;
use crate::generator::Generator;
use crate::physics;
use crate::player::{self, ActionCooldown, PlayerState, TargetBlock};
use crate::save;
use crate::streaming::{self, Streaming};
use crate::ui::{self, HudState};
use crate::visuals::{self, TimeOfDay};

pub const DEFAULT_SEED: u32 = 0x5EED_2A17;

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GameScreen {
    #[default]
    Title,
    Playing,
    Paused,
}

#[derive(Resource, Clone, Debug)]
pub struct Config {
    pub seed: u32,
    pub fresh: bool,
    pub save_path: PathBuf,
    /// Optional testing hook: quit automatically after this many seconds.
    pub exit_after: Option<f32>,
}

impl Config {
    pub fn from_env() -> Self {
        let mut seed: Option<u32> = std::env::var("VOXELCRAFT_SEED")
            .ok()
            .and_then(|value| value.parse().ok());
        let mut fresh = std::env::var("VOXELCRAFT_FRESH")
            .map(|value| value != "0" && !value.eq_ignore_ascii_case("false"))
            .unwrap_or(false);
        let mut save_path = PathBuf::from("saves/world.vxl");
        let mut exit_after: Option<f32> = std::env::var("VOXELCRAFT_EXIT_AFTER")
            .ok()
            .and_then(|value| value.parse().ok())
            .filter(|seconds: &f32| *seconds > 0.0);

        let mut args = std::env::args().skip(1);
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--fresh" => fresh = true,
                "--help" | "-h" => {
                    print_help();
                    std::process::exit(0);
                }
                "--seed" => {
                    if let Some(value) = args.next() {
                        seed = value.parse().ok();
                    }
                }
                "--save" => {
                    if let Some(value) = args.next() {
                        save_path = PathBuf::from(value);
                    }
                }
                "--exit-after" => {
                    if let Some(value) = args.next() {
                        exit_after = value.parse().ok().filter(|seconds: &f32| *seconds > 0.0);
                    }
                }
                other => {
                    if let Some(value) = other.strip_prefix("--seed=") {
                        seed = value.parse().ok();
                    } else if let Some(value) = other.strip_prefix("--save=") {
                        save_path = PathBuf::from(value);
                    } else if let Some(value) = other.strip_prefix("--exit-after=") {
                        exit_after = value.parse().ok().filter(|seconds: &f32| *seconds > 0.0);
                    } else {
                        eprintln!("voxelcraft: ignoring unknown argument '{other}'");
                    }
                }
            }
        }

        let seed = seed.unwrap_or(DEFAULT_SEED);
        Self {
            seed,
            fresh,
            save_path,
            exit_after,
        }
    }
}

fn print_help() {
    println!(
        "\
Voxelcraft - a small voxel sandbox built with Bevy

Usage: voxelcraft [OPTIONS]

Options:
  --seed <N>     Generate a world from integer seed N
  --save <path>  Use a custom save file (default: saves/world.vxl)
  --fresh        Ignore the existing save file and start clean
  --exit-after <S>  Quit automatically after S seconds (testing)
  -h, --help     Show this help

Environment:
  VOXELCRAFT_SEED        Same as --seed
  VOXELCRAFT_FRESH       Set to 1 to behave like --fresh
  VOXELCRAFT_EXIT_AFTER  Same as --exit-after

Controls:
  WASD            Move
  Space           Jump / swim up / fly up
  Shift           Sprint / swim down / fly down
  F               Toggle creative flight
  R               Return to world spawn
  Left mouse      Break block
  Right mouse     Place block
  Middle mouse    Pick block
  1-9 / wheel     Select hotbar slot
  F3              Debug overlay
  Escape          Pause
"
    );
}

#[derive(Resource)]
pub struct SaveState {
    pub path: PathBuf,
    pub dirty: bool,
    pub requested: bool,
    pub status: String,
    pub autosave: Timer,
}

impl SaveState {
    fn new(path: PathBuf) -> Self {
        Self {
            path,
            dirty: false,
            requested: false,
            status: "No changes yet".to_string(),
            autosave: Timer::from_seconds(40.0, TimerMode::Repeating),
        }
    }
}

#[derive(Resource)]
struct AutoExit(Timer);

#[derive(Component)]
pub struct GameCamera;

pub struct VoxelcraftPlugin;

impl Plugin for VoxelcraftPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<GameScreen>()
            .init_resource::<TimeOfDay>()
            .init_resource::<GlobalAmbientLight>()
            .insert_resource(ClearColor(Color::srgb(0.62, 0.78, 0.96)))
            .add_systems(Startup, setup_game)
            .add_systems(
                Update,
                (
                    (
                        toggle_pause,
                        auto_pause_on_focus_loss,
                        player::title_camera,
                        player::mouse_look,
                        player::hotbar_input,
                        player::move_player,
                        player::sync_camera,
                        visuals::update_target,
                        player::interact,
                        streaming::update_streaming,
                        visuals::draw_selection,
                        visuals::animate_sky,
                        visuals::update_fog,
                        player::update_cursor,
                    )
                        .chain(),
                    (
                        ui::sync_screen_visibility,
                        ui::update_button_styles,
                        ui::update_hotbar_display,
                        ui::update_toast,
                        ui::update_debug_overlay,
                        ui::update_pause_status,
                        detect_screen_changes,
                        process_save_requests,
                        auto_exit,
                    )
                        .chain(),
                )
                    .chain(),
            )
            .add_systems(Last, save_on_exit);
    }
}

fn setup_game(
    mut commands: Commands,
    config: Res<Config>,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut layouts: ResMut<Assets<TextureAtlasLayout>>,
) {
    let block_assets = assets::create_block_assets(&mut images, &mut layouts, &mut materials);

    let edits: HashMap<BlockPos, Block> = if config.fresh {
        HashMap::new()
    } else {
        match save::load(config.seed, &config.save_path) {
            Ok(edits) => {
                if !edits.is_empty() {
                    println!(
                        "Loaded {} block edits from {}",
                        edits.len(),
                        config.save_path.display()
                    );
                }
                edits
            }
            Err(error) => {
                eprintln!("Could not load {}: {error}", config.save_path.display());
                HashMap::new()
            }
        }
    };

    let generator = Generator::new(config.seed);
    let spawn = generator.find_spawn();
    let streaming = Streaming::new(config.seed, edits, spawn);

    let mut feet = Vec3::from_array(spawn);
    for _ in 0..8 {
        if !physics::collides(&streaming.world, feet) {
            break;
        }
        feet.y += 1.0;
    }
    let player = PlayerState::new(feet.to_array());

    let scene = visuals::spawn_scene(&mut commands, &mut meshes, &mut materials, feet);

    ui::spawn_ui(&mut commands, &block_assets, config.seed);

    commands.insert_resource(block_assets);
    commands.insert_resource(scene);
    commands.insert_resource(player);
    commands.insert_resource(TargetBlock::default());
    commands.insert_resource(ActionCooldown::default());
    commands.insert_resource(HudState::default());
    commands.insert_resource(SaveState::new(config.save_path.clone()));
    if let Some(seconds) = config.exit_after {
        commands.insert_resource(AutoExit(Timer::from_seconds(seconds, TimerMode::Once)));
    }
    commands.insert_resource(streaming);

    println!(
        "Voxelcraft world ready. seed={} spawn=({:.1}, {:.1}, {:.1}) save={}",
        config.seed,
        feet.x,
        feet.y,
        feet.z,
        config.save_path.display()
    );
}

fn toggle_pause(
    keys: Res<ButtonInput<KeyCode>>,
    mut screen: ResMut<GameScreen>,
    mut save: ResMut<SaveState>,
) {
    if !keys.just_pressed(KeyCode::Escape) {
        return;
    }
    match *screen {
        GameScreen::Playing => {
            *screen = GameScreen::Paused;
            save.requested = true;
        }
        GameScreen::Paused => {
            *screen = GameScreen::Playing;
        }
        GameScreen::Title => {}
    }
}

fn auto_pause_on_focus_loss(
    window: Query<&Window, (With<PrimaryWindow>, Changed<Window>)>,
    mut screen: ResMut<GameScreen>,
    mut save: ResMut<SaveState>,
) {
    let Ok(window) = window.single() else {
        return;
    };
    if *screen == GameScreen::Playing && !window.focused {
        *screen = GameScreen::Paused;
        save.requested = true;
    }
}

fn detect_screen_changes(
    screen: Res<GameScreen>,
    mut save: ResMut<SaveState>,
    mut previous: Local<Option<GameScreen>>,
) {
    match *previous {
        None => *previous = Some(*screen),
        Some(old) => {
            if old != *screen {
                if old == GameScreen::Playing {
                    save.requested = true;
                }
                *previous = Some(*screen);
            }
        }
    }
}

fn process_save_requests(
    time: Res<Time>,
    streaming: Res<Streaming>,
    mut save: ResMut<SaveState>,
    mut hud: ResMut<HudState>,
) {
    save.autosave.tick(time.delta());
    if save.dirty && save.autosave.just_finished() {
        save.requested = true;
    }
    if !save.requested {
        return;
    }
    save.requested = false;
    match save::save(streaming.world.seed(), &save.path, streaming.world.edits()) {
        Ok(()) => {
            save.dirty = false;
            save.status = "World saved".to_string();
            save.autosave.reset();
            hud.toast("World saved");
        }
        Err(error) => {
            save.status = format!("Save failed: {error}");
            eprintln!("Could not save world: {error}");
            hud.toast("Save failed - see console");
        }
    }
}

fn auto_exit(time: Res<Time>, timer: Option<ResMut<AutoExit>>, mut exits: MessageWriter<AppExit>) {
    let Some(mut timer) = timer else {
        return;
    };
    timer.0.tick(time.delta());
    if timer.0.just_finished() {
        println!("Auto-exit timer elapsed; writing the world and quitting.");
        exits.write(AppExit::Success);
    }
}

fn save_on_exit(
    mut exits: MessageReader<AppExit>,
    mut closing: MessageReader<WindowCloseRequested>,
    streaming: Res<Streaming>,
    save: Res<SaveState>,
) {
    let exiting = exits.read().next().is_some();
    let closing = closing.read().next().is_some();
    if !exiting && !closing {
        return;
    }
    if let Err(error) = save::save(streaming.world.seed(), &save.path, streaming.world.edits()) {
        eprintln!("Could not save world on exit: {error}");
    }
}
