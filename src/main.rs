//! Voxelcraft: a small Minecraft-like voxel sandbox built with Bevy.

use bevy::prelude::*;
use bevy::window::{PresentMode, WindowResolution};

use voxelcraft::app::{Config, VoxelcraftPlugin};

fn main() {
    let config = Config::from_env();

    App::new()
        .insert_resource(ClearColor(Color::srgb(0.62, 0.78, 0.96)))
        .insert_resource(config)
        .add_plugins(
            DefaultPlugins
                .set(ImagePlugin::default_nearest())
                .set(WindowPlugin {
                    primary_window: Some(Window {
                        title: "Voxelcraft".to_string(),
                        resolution: WindowResolution::new(1280, 720),
                        present_mode: PresentMode::AutoVsync,
                        resizable: true,
                        ..default()
                    }),
                    ..default()
                }),
        )
        .add_plugins(VoxelcraftPlugin)
        .run();
}
