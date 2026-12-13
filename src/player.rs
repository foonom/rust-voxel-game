//! First-person controls, collision-driven movement and block interaction.

use bevy::input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll};
use bevy::prelude::*;
use bevy::window::{CursorGrabMode, CursorOptions, PrimaryWindow};

use crate::app::{GameCamera, GameScreen, SaveState};
use crate::block::Block;
use crate::chunk::BlockPos;
use crate::physics::{self, PLAYER_EYE_HEIGHT};
use crate::raycast::BlockHit;
use crate::streaming::Streaming;
use crate::ui::HudState;

pub const REACH: f32 = 6.0;

const WALK_SPEED: f32 = 4.6;
const SPRINT_SPEED: f32 = 7.1;
const SWIM_SPEED: f32 = 3.5;
const FLY_SPEED: f32 = 12.5;
const GRAVITY: f32 = 26.0;
const JUMP_SPEED: f32 = 8.6;
const MOUSE_SENSITIVITY: f32 = 0.0022;

#[derive(Resource)]
pub struct PlayerState {
    pub feet: Vec3,
    pub velocity: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub flying: bool,
    pub on_ground: bool,
    pub in_water: bool,
    pub sprinting: bool,
    pub bob_time: f32,
    pub bob_offset: f32,
    pub jump_buffer: f32,
    pub coyote_time: f32,
    pub hotbar: [Block; 9],
    pub selected: usize,
}

impl PlayerState {
    pub fn new(spawn: [f32; 3]) -> Self {
        Self {
            feet: Vec3::from_array(spawn),
            velocity: Vec3::ZERO,
            yaw: -0.65,
            pitch: -0.12,
            flying: false,
            on_ground: false,
            in_water: false,
            sprinting: false,
            bob_time: 0.0,
            bob_offset: 0.0,
            jump_buffer: 0.0,
            coyote_time: 0.0,
            hotbar: Block::HOTBAR,
            selected: 0,
        }
    }

    pub fn eye(&self) -> Vec3 {
        self.feet + Vec3::Y * PLAYER_EYE_HEIGHT
    }

    pub fn look_direction(&self) -> Vec3 {
        let (sin_yaw, cos_yaw) = self.yaw.sin_cos();
        let (sin_pitch, cos_pitch) = self.pitch.sin_cos();
        Vec3::new(-sin_yaw * cos_pitch, sin_pitch, -cos_yaw * cos_pitch).normalize()
    }

    pub fn selected_block(&self) -> Block {
        self.hotbar[self.selected]
    }

    pub fn horizontal_speed(&self) -> f32 {
        Vec2::new(self.velocity.x, self.velocity.z).length()
    }
}

#[derive(Resource, Default)]
pub struct TargetBlock(pub Option<BlockHit>);

#[derive(Resource)]
pub struct ActionCooldown {
    pub break_timer: Timer,
    pub place_timer: Timer,
    /// Short window after closing a menu during which clicks are ignored, so
    /// the button press that resumed the game cannot also edit the world.
    pub menu_grace: Timer,
}

impl Default for ActionCooldown {
    fn default() -> Self {
        Self {
            break_timer: Timer::from_seconds(0.18, TimerMode::Repeating),
            place_timer: Timer::from_seconds(0.22, TimerMode::Repeating),
            menu_grace: Timer::from_seconds(0.25, TimerMode::Once),
        }
    }
}

fn approach(value: f32, target: f32, max_delta: f32) -> f32 {
    if value < target {
        (value + max_delta).min(target)
    } else {
        (value - max_delta).max(target)
    }
}

/// Slowly pan the camera over the generated world on the title screen.
pub fn title_camera(time: Res<Time>, screen: Res<GameScreen>, mut player: ResMut<PlayerState>) {
    if *screen == GameScreen::Title {
        player.yaw += time.delta_secs() * 0.055;
        player.pitch = -0.13;
    }
}

pub fn mouse_look(
    screen: Res<GameScreen>,
    motion: Res<AccumulatedMouseMotion>,
    mut player: ResMut<PlayerState>,
) {
    if *screen != GameScreen::Playing {
        return;
    }
    let delta = motion.delta;
    if delta == Vec2::ZERO {
        return;
    }
    player.yaw -= delta.x * MOUSE_SENSITIVITY;
    player.pitch = (player.pitch - delta.y * MOUSE_SENSITIVITY).clamp(
        -std::f32::consts::FRAC_PI_2 + 0.02,
        std::f32::consts::FRAC_PI_2 - 0.02,
    );
    if player.yaw > std::f32::consts::TAU {
        player.yaw -= std::f32::consts::TAU;
    } else if player.yaw < -std::f32::consts::TAU {
        player.yaw += std::f32::consts::TAU;
    }
}

pub fn move_player(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    screen: Res<GameScreen>,
    mut streaming: ResMut<Streaming>,
    mut player: ResMut<PlayerState>,
    mut hud: ResMut<HudState>,
) {
    if *screen != GameScreen::Playing {
        return;
    }

    let dt = time.delta_secs().min(0.05);
    if keys.just_pressed(KeyCode::KeyF) {
        player.flying = !player.flying;
        player.velocity.y = 0.0;
        hud.toast(if player.flying {
            "Flight enabled"
        } else {
            "Flight disabled"
        });
    }

    let respawn = keys.just_pressed(KeyCode::KeyR) || player.feet.y < -20.0;
    if respawn {
        respawn_player(&mut streaming, &mut player, &mut hud);
        return;
    }

    player.in_water = physics::body_in_water(&streaming.world, player.feet);
    let was_on_ground = player.on_ground;
    player.sprinting = (keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight))
        && !player.in_water
        && !player.flying;

    let (sin_yaw, cos_yaw) = player.yaw.sin_cos();
    let forward = Vec3::new(-sin_yaw, 0.0, -cos_yaw);
    let right = Vec3::new(cos_yaw, 0.0, -sin_yaw);
    let mut wish = Vec3::ZERO;
    if keys.pressed(KeyCode::KeyW) {
        wish += forward;
    }
    if keys.pressed(KeyCode::KeyS) {
        wish -= forward;
    }
    if keys.pressed(KeyCode::KeyD) {
        wish += right;
    }
    if keys.pressed(KeyCode::KeyA) {
        wish -= right;
    }
    if wish.length_squared() > 1.0 {
        wish = wish.normalize();
    }

    let horizontal_target = if player.flying {
        FLY_SPEED
    } else if player.in_water {
        SWIM_SPEED
    } else if player.sprinting {
        SPRINT_SPEED
    } else {
        WALK_SPEED
    };
    let target = wish * horizontal_target;
    let acceleration = if player.flying {
        38.0
    } else if player.in_water {
        12.0
    } else if player.on_ground {
        24.0
    } else {
        6.0
    };
    player.velocity.x = approach(player.velocity.x, target.x, acceleration * dt);
    player.velocity.z = approach(player.velocity.z, target.z, acceleration * dt);

    if keys.just_pressed(KeyCode::Space) {
        player.jump_buffer = 0.13;
    }
    player.jump_buffer = (player.jump_buffer - dt).max(0.0);
    if player.on_ground {
        player.coyote_time = 0.1;
    } else {
        player.coyote_time = (player.coyote_time - dt).max(0.0);
    }

    if player.flying {
        let vertical = if keys.pressed(KeyCode::Space) {
            8.5
        } else if keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight) {
            -8.5
        } else {
            0.0
        };
        player.velocity.y = approach(player.velocity.y, vertical, 30.0 * dt);
    } else if player.in_water {
        let vertical = if keys.pressed(KeyCode::Space) {
            4.2
        } else if keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight) {
            -4.2
        } else {
            -1.2
        };
        player.velocity.y = approach(player.velocity.y, vertical, 10.0 * dt);
        player.velocity.y = player.velocity.y.max(-5.0);
    } else {
        if player.jump_buffer > 0.0 && player.coyote_time > 0.0 {
            player.velocity.y = JUMP_SPEED;
            player.jump_buffer = 0.0;
            player.coyote_time = 0.0;
            player.on_ground = false;
        }
        player.velocity.y = (player.velocity.y - GRAVITY * dt).clamp(-52.0, 40.0);
    }

    let delta = player.velocity * dt;
    let result = physics::move_and_collide(&streaming.world, &mut player.feet, delta);
    player.on_ground = result.on_ground && !player.flying && !player.in_water;
    if result.hit_ceiling && player.velocity.y > 0.0 {
        player.velocity.y = 0.0;
    }
    if player.on_ground && player.velocity.y < 0.0 {
        player.velocity.y = 0.0;
    }
    if player.in_water {
        player.on_ground = false;
        player.coyote_time = 0.0;
    }

    // A small head bob that only appears while actually walking on the ground.
    let speed = player.horizontal_speed();
    if player.on_ground && speed > 0.6 {
        player.bob_time += dt * (5.0 + speed * 1.3);
        player.bob_offset = (player.bob_time).sin() * 0.035;
    } else {
        let blend = (dt * 12.0).min(1.0);
        player.bob_offset += (0.0 - player.bob_offset) * blend;
    }

    // Landing feedback for the camera.
    if !was_on_ground && player.on_ground {
        player.bob_time += 0.5;
    }
}

fn respawn_player(streaming: &mut Streaming, player: &mut PlayerState, hud: &mut HudState) {
    let spawn = streaming.generator.find_spawn();
    let block_pos = BlockPos::from_f32(spawn[0], spawn[1], spawn[2]);
    streaming.ensure_loaded_around(block_pos);
    let mut feet = Vec3::from_array(spawn);
    for _ in 0..6 {
        if !physics::collides(&streaming.world, feet) {
            break;
        }
        feet.y += 1.0;
    }
    player.feet = feet;
    player.velocity = Vec3::ZERO;
    player.flying = false;
    player.on_ground = false;
    player.jump_buffer = 0.0;
    player.coyote_time = 0.0;
    hud.toast("Returned to world spawn");
}

pub fn sync_camera(
    time: Res<Time>,
    player: Res<PlayerState>,
    mut camera: Single<(&mut Transform, &mut Projection), With<GameCamera>>,
) {
    let eye = player.eye() + Vec3::Y * player.bob_offset;
    let (transform, projection) = &mut *camera;
    transform.translation = eye;
    transform.rotation = Quat::from_euler(EulerRot::YXZ, player.yaw, player.pitch, 0.0);

    if let Projection::Perspective(perspective) = &mut **projection {
        let target = if player.sprinting && player.horizontal_speed() > 5.0 {
            80.0_f32.to_radians()
        } else if player.flying {
            77.0_f32.to_radians()
        } else {
            74.0_f32.to_radians()
        };
        perspective.fov = approach(
            perspective.fov,
            target,
            time.delta_secs() * 55.0_f32.to_radians(),
        );
    }
}

pub fn update_cursor(
    screen: Res<GameScreen>,
    window: Single<&Window, With<PrimaryWindow>>,
    mut cursor: Single<&mut CursorOptions>,
) {
    let grab = *screen == GameScreen::Playing && window.focused;
    cursor.visible = !grab;
    cursor.grab_mode = if grab {
        CursorGrabMode::Locked
    } else {
        CursorGrabMode::None
    };
}

pub fn hotbar_input(
    screen: Res<GameScreen>,
    keys: Res<ButtonInput<KeyCode>>,
    scroll: Res<AccumulatedMouseScroll>,
    mut player: ResMut<PlayerState>,
    mut hud: ResMut<HudState>,
) {
    if *screen != GameScreen::Playing {
        return;
    }
    let digits = [
        KeyCode::Digit1,
        KeyCode::Digit2,
        KeyCode::Digit3,
        KeyCode::Digit4,
        KeyCode::Digit5,
        KeyCode::Digit6,
        KeyCode::Digit7,
        KeyCode::Digit8,
        KeyCode::Digit9,
    ];
    for (index, key) in digits.into_iter().enumerate() {
        if keys.just_pressed(key) {
            player.selected = index;
            hud.toast(player.selected_block().display_name());
        }
    }

    let wheel = scroll.delta.y;
    if wheel > 0.0 {
        player.selected = (player.selected + 8) % 9;
        hud.toast(player.selected_block().display_name());
    } else if wheel < 0.0 {
        player.selected = (player.selected + 1) % 9;
        hud.toast(player.selected_block().display_name());
    }
}

#[allow(clippy::too_many_arguments)]
pub fn interact(
    time: Res<Time>,
    screen: Res<GameScreen>,
    mouse: Res<ButtonInput<MouseButton>>,
    target: Res<TargetBlock>,
    mut player: ResMut<PlayerState>,
    mut streaming: ResMut<Streaming>,
    mut cooldown: ResMut<ActionCooldown>,
    mut save: ResMut<SaveState>,
    mut hud: ResMut<HudState>,
) {
    if *screen != GameScreen::Playing {
        return;
    }

    if !cooldown.menu_grace.is_finished() {
        cooldown.menu_grace.tick(time.delta());
        return;
    }

    if mouse.just_pressed(MouseButton::Middle)
        && let Some(hit) = target.0
        && hit.block.is_solid()
    {
        if let Some(index) = player.hotbar.iter().position(|block| *block == hit.block) {
            player.selected = index;
        } else {
            let slot = player.selected;
            player.hotbar[slot] = hit.block;
        }
        hud.toast(hit.block.display_name());
    }

    if mouse.pressed(MouseButton::Left) {
        cooldown.break_timer.tick(time.delta());
        let trigger = mouse.just_pressed(MouseButton::Left) || cooldown.break_timer.just_finished();
        if trigger {
            cooldown.break_timer.reset();
            if let Some(hit) = target.0 {
                if hit.block.is_breakable() {
                    if streaming.world.set_block(hit.pos, Block::Air) {
                        streaming.mark_block_dirty(hit.pos);
                        save.dirty = true;
                    }
                } else {
                    hud.toast("Bedrock cannot be broken");
                }
            }
        }
    } else {
        cooldown.break_timer.reset();
    }

    if mouse.pressed(MouseButton::Right) {
        cooldown.place_timer.tick(time.delta());
        let trigger =
            mouse.just_pressed(MouseButton::Right) || cooldown.place_timer.just_finished();
        if trigger {
            cooldown.place_timer.reset();
            if let Some(hit) = target.0 {
                let normal = hit.normal;
                let placement = hit.pos.offset(normal.x, normal.y, normal.z);
                let block = player.selected_block();
                let replaceable = streaming.world.get_block(placement).is_replaceable();
                let inside_player = physics::block_intersects_player(placement, player.feet);
                if replaceable
                    && placement.in_world()
                    && block.is_solid()
                    && !inside_player
                    && streaming.world.set_block(placement, block)
                {
                    streaming.mark_block_dirty(placement);
                    save.dirty = true;
                }
            }
        }
    } else {
        cooldown.place_timer.reset();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn look_direction_matches_yaw_and_pitch() {
        let mut player = PlayerState::new([0.0, 60.0, 0.0]);
        player.yaw = 0.0;
        player.pitch = 0.0;
        assert!(player.look_direction().abs_diff_eq(Vec3::NEG_Z, 1e-5));

        player.yaw = std::f32::consts::FRAC_PI_2;
        assert!(player.look_direction().abs_diff_eq(Vec3::NEG_X, 1e-5));

        player.pitch = std::f32::consts::FRAC_PI_2 - 0.01;
        assert!(player.look_direction().y > 0.99);
    }

    #[test]
    fn hotbar_selection_is_bounded() {
        let player = PlayerState::new([0.0, 60.0, 0.0]);
        assert_eq!(player.selected, 0);
        assert_eq!(player.selected_block(), Block::Grass);
        assert_eq!(player.hotbar.len(), 9);
    }
}
