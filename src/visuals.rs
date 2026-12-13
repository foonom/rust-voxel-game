//! Camera, sky, celestial lighting and the block selection outline.

use std::f32::consts::TAU;

use bevy::asset::RenderAssetUsages;
use bevy::light::{CascadeShadowConfigBuilder, NotShadowCaster};
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;

use crate::app::{GameCamera, GameScreen};
use crate::chunk::BlockPos;
use crate::physics::{PLAYER_EYE_HEIGHT, eye_in_water};
use crate::player::{PlayerState, REACH, TargetBlock};
use crate::raycast::raycast;
use crate::streaming::Streaming;

const DAY_LENGTH_SECONDS: f32 = 600.0;
const SKY_RADIUS: f32 = 460.0;
const SUN_DISTANCE: f32 = 340.0;

#[derive(Resource)]
pub struct TimeOfDay {
    /// 0.0 is sunrise, 0.25 noon, 0.5 sunset, 0.75 midnight.
    pub time: f32,
}

impl Default for TimeOfDay {
    fn default() -> Self {
        Self { time: 0.24 }
    }
}

#[derive(Component)]
pub(crate) enum SkyPart {
    Root,
    Sun,
    Moon,
}

#[derive(Component)]
pub struct CelestialLight;

#[derive(Resource)]
pub struct SceneHandles {
    pub sky_material: Handle<StandardMaterial>,
}

pub fn spawn_scene(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    feet: Vec3,
) -> SceneHandles {
    let eye = feet + Vec3::Y * PLAYER_EYE_HEIGHT;
    commands.spawn((
        Camera3d::default(),
        Projection::Perspective(PerspectiveProjection {
            fov: 74.0_f32.to_radians(),
            near: 0.05,
            far: 700.0,
            ..default()
        }),
        Transform::from_translation(eye),
        DistanceFog {
            color: Color::srgb(0.62, 0.78, 0.96),
            falloff: FogFalloff::Linear {
                start: 56.0,
                end: 108.0,
            },
            ..default()
        },
        GameCamera,
        IsDefaultUiCamera,
    ));

    commands.spawn((
        DirectionalLight {
            color: Color::srgb(1.0, 0.97, 0.9),
            illuminance: 11_000.0,
            shadow_maps_enabled: true,
            shadow_depth_bias: 0.03,
            shadow_normal_bias: 2.0,
            ..default()
        },
        Transform::from_xyz(80.0, 120.0, 40.0).looking_at(Vec3::ZERO, Vec3::Y),
        CascadeShadowConfigBuilder {
            num_cascades: 2,
            minimum_distance: 0.5,
            maximum_distance: 128.0,
            first_cascade_far_bound: 40.0,
            overlap_proportion: 0.15,
        }
        .build(),
        CelestialLight,
    ));

    let sky_material = materials.add(StandardMaterial {
        base_color: Color::srgb(0.62, 0.78, 0.96),
        unlit: true,
        fog_enabled: false,
        cull_mode: None,
        double_sided: true,
        ..default()
    });
    let sky_mesh = meshes.add(build_sky_mesh());
    commands
        .spawn((
            Mesh3d(sky_mesh),
            MeshMaterial3d(sky_material.clone()),
            Transform::from_translation(eye),
            SkyPart::Root,
            NotShadowCaster,
        ))
        .with_children(|parent| {
            parent.spawn((
                Mesh3d(meshes.add(Sphere::new(10.0))),
                MeshMaterial3d(materials.add(StandardMaterial {
                    base_color: Color::srgb(1.0, 0.93, 0.62),
                    unlit: true,
                    fog_enabled: false,
                    ..default()
                })),
                Transform::from_translation(Vec3::new(0.0, SUN_DISTANCE, 0.0)),
                SkyPart::Sun,
                NotShadowCaster,
            ));
            parent.spawn((
                Mesh3d(meshes.add(Sphere::new(7.0))),
                MeshMaterial3d(materials.add(StandardMaterial {
                    base_color: Color::srgb(0.82, 0.87, 1.0),
                    unlit: true,
                    fog_enabled: false,
                    ..default()
                })),
                Transform::from_translation(Vec3::new(0.0, -SUN_DISTANCE, 0.0)),
                SkyPart::Moon,
                NotShadowCaster,
            ));
        });

    SceneHandles { sky_material }
}

/// Build an inward-facing, vertex-coloured sky sphere. The horizon is white so
/// that multiplying by the animated material colour matches the fog exactly.
fn build_sky_mesh() -> Mesh {
    const SEGMENTS: usize = 32;
    const RINGS: usize = 20;
    let mut positions = Vec::with_capacity((SEGMENTS + 1) * (RINGS + 1));
    let mut normals = Vec::with_capacity((SEGMENTS + 1) * (RINGS + 1));
    let mut colors = Vec::with_capacity((SEGMENTS + 1) * (RINGS + 1));
    let mut indices = Vec::new();

    for ring in 0..=RINGS {
        let v = ring as f32 / RINGS as f32;
        let latitude = (v - 0.5) * std::f32::consts::PI;
        let y = latitude.sin();
        let radius = latitude.cos();
        for segment in 0..=SEGMENTS {
            let u = segment as f32 / SEGMENTS as f32;
            let longitude = u * TAU;
            let position =
                Vec3::new(radius * longitude.cos(), y, radius * longitude.sin()) * SKY_RADIUS;
            positions.push(position.to_array());
            normals.push((-position.normalize_or_zero()).to_array());

            let zenith = Vec3::new(0.52, 0.66, 0.98);
            let horizon = Vec3::new(1.0, 1.0, 1.0);
            let below = Vec3::new(0.16, 0.18, 0.22);
            let color = if y >= 0.0 {
                horizon.lerp(zenith, y.powf(0.55))
            } else {
                horizon.lerp(below, (-y).powf(0.4))
            };
            colors.push([color.x, color.y, color.z, 1.0]);
        }
    }

    let stride = SEGMENTS + 1;
    for ring in 0..RINGS {
        for segment in 0..SEGMENTS {
            let a = (ring * stride + segment) as u32;
            let b = a + 1;
            let c = a + stride as u32;
            let d = c + 1;
            indices.extend_from_slice(&[a, c, b, b, c, d]);
        }
    }

    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    );
    let _ = mesh.try_insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    let _ = mesh.try_insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    let _ = mesh.try_insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
    mesh.insert_indices(Indices::U32(indices));
    mesh
}

type CelestialLightParams<'w, 's> = Single<
    'w,
    's,
    (&'static mut DirectionalLight, &'static mut Transform),
    (With<CelestialLight>, Without<SkyPart>, Without<GameCamera>),
>;
type CameraTransform<'w, 's> = Single<
    'w,
    's,
    &'static Transform,
    (With<GameCamera>, Without<SkyPart>, Without<CelestialLight>),
>;
type SkyPartTransforms<'w, 's> = Query<
    'w,
    's,
    (&'static mut Transform, &'static SkyPart),
    (Without<GameCamera>, Without<CelestialLight>),
>;

#[allow(clippy::too_many_arguments)]
pub(crate) fn animate_sky(
    time: Res<Time>,
    screen: Res<GameScreen>,
    mut time_of_day: ResMut<TimeOfDay>,
    handles: Res<SceneHandles>,
    streaming: Res<Streaming>,
    player: Res<PlayerState>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut clear_color: ResMut<ClearColor>,
    mut ambient: ResMut<GlobalAmbientLight>,
    mut light: CelestialLightParams,
    camera: CameraTransform,
    mut sky_parts: SkyPartTransforms,
) {
    if *screen != GameScreen::Paused {
        time_of_day.time = (time_of_day.time + time.delta_secs() / DAY_LENGTH_SECONDS).fract();
    }

    let angle = time_of_day.time * TAU;
    let sun_dir = Vec3::new(angle.cos(), angle.sin(), 0.32).normalize();
    let daylight = smoothstep(-0.10, 0.22, sun_dir.y);
    let twilight = 1.0 - smoothstep(0.0, 0.32, sun_dir.y.abs());

    let night_horizon = Vec3::new(0.018, 0.030, 0.070);
    let day_horizon = Vec3::new(0.62, 0.78, 0.96);
    let sunset = Vec3::new(0.96, 0.52, 0.26);
    let mut horizon = night_horizon.lerp(day_horizon, daylight);
    horizon = horizon.lerp(sunset, twilight * 0.62);

    let underwater = eye_in_water(&streaming.world, player.feet);
    let fog_color = if underwater {
        Color::srgb(0.05, 0.22, 0.34)
    } else {
        Color::srgb(horizon.x, horizon.y, horizon.z)
    };

    clear_color.0 = fog_color;

    if let Some(mut material) = materials.get_mut(&handles.sky_material) {
        material.base_color = Color::srgb(horizon.x, horizon.y, horizon.z);
    }

    ambient.color = Color::srgb(0.55, 0.66, 0.9);
    ambient.brightness = 22.0 + 215.0 * daylight;

    let sun_above = sun_dir.y > -0.03;
    let light_dir = if sun_above { sun_dir } else { -sun_dir };
    let warm = Vec3::new(1.0, 0.86, 0.68).lerp(Vec3::new(1.0, 0.55, 0.32), twilight);
    let day_color = warm.lerp(Vec3::new(1.0, 0.97, 0.92), daylight * 0.7);
    let night_color = Vec3::new(0.42, 0.52, 0.82);
    let light_color = if sun_above { day_color } else { night_color };
    light.0.color = Color::srgb(light_color.x, light_color.y, light_color.z);
    light.0.illuminance = if sun_above {
        350.0 + 10_500.0 * daylight
    } else {
        85.0
    };
    *light.1 = Transform::from_translation(light_dir * 140.0).looking_at(Vec3::ZERO, Vec3::Y);

    let camera_position = camera.translation;
    let sun_position = sun_dir * SUN_DISTANCE;
    let moon_position = -sun_dir * SUN_DISTANCE;
    for (mut transform, part) in &mut sky_parts {
        match part {
            SkyPart::Root => transform.translation = camera_position,
            SkyPart::Sun => transform.translation = sun_position,
            SkyPart::Moon => transform.translation = moon_position,
        }
    }

    // Fog belongs to the camera and is swapped to a short underwater range.
    // It is updated by the player-effects system in this same module.
    let _ = fog_color;
}

/// Update the camera fog, keeping the sky and distance haze consistent and
/// adding the underwater tint.
pub fn update_fog(
    streaming: Res<Streaming>,
    player: Res<PlayerState>,
    screen: Res<GameScreen>,
    mut fog: Single<&mut DistanceFog, With<GameCamera>>,
    scene: Res<SceneHandles>,
    materials: Res<Assets<StandardMaterial>>,
    clear_color: Res<ClearColor>,
) {
    if *screen == GameScreen::Paused {
        return;
    }
    let underwater = eye_in_water(&streaming.world, player.feet);
    let sky_color = materials
        .get(&scene.sky_material)
        .map(|material| material.base_color)
        .unwrap_or(clear_color.0);
    if underwater {
        fog.color = Color::srgb(0.05, 0.22, 0.34);
        fog.falloff = FogFalloff::Linear {
            start: 1.0,
            end: 20.0,
        };
    } else {
        fog.color = sky_color;
        fog.falloff = FogFalloff::Linear {
            start: 56.0,
            end: 108.0,
        };
    }
}

/// Draw a subtle wireframe cube around the block under the crosshair.
pub fn draw_selection(screen: Res<GameScreen>, target: Res<TargetBlock>, mut gizmos: Gizmos) {
    if *screen != GameScreen::Playing {
        return;
    }
    let Some(hit) = target.0 else {
        return;
    };
    let center = Vec3::new(
        hit.pos.x as f32 + 0.5,
        hit.pos.y as f32 + 0.5,
        hit.pos.z as f32 + 0.5,
    );
    gizmos.primitive_3d(
        &Cuboid::new(1.006, 1.006, 1.006),
        Isometry3d::new(center, Quat::IDENTITY),
        Color::srgba(0.03, 0.03, 0.03, 0.75),
    );
}

/// Raycast from the camera once per frame and cache the result for the
/// interaction and outline systems.
pub fn update_target(
    screen: Res<GameScreen>,
    player: Res<PlayerState>,
    streaming: Res<Streaming>,
    mut target: ResMut<TargetBlock>,
    mut hud: ResMut<crate::ui::HudState>,
) {
    if *screen != GameScreen::Playing {
        target.0 = None;
        hud.target_name = None;
        return;
    }
    let hit = raycast(
        &streaming.world,
        player.eye(),
        player.look_direction(),
        REACH,
    );
    hud.target_name = hit.map(|hit| hit.block.display_name());
    target.0 = hit;
}

/// Small helper shared with other visual modules.
pub fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    crate::noise::smoothstep(edge0, edge1, x)
}

/// Re-export for tests or future tooling.
pub fn block_center(pos: BlockPos) -> Vec3 {
    Vec3::new(pos.x as f32 + 0.5, pos.y as f32 + 0.5, pos.z as f32 + 0.5)
}
