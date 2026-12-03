use horizon_registry::Registry;
use horizon_world::World;

use crate::aabb::Aabb;
use crate::trig::{cos, sin, view_vector, DEG_TO_RAD};

/// Exact 1.16.5 reach distances in blocks.
pub const SURVIVAL_ENTITY_REACH: f64 = 3.0;
pub const CREATIVE_ENTITY_REACH: f64 = 6.0;
pub const SURVIVAL_BLOCK_REACH: f64 = 4.5;
pub const CREATIVE_BLOCK_REACH: f64 = 5.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EntityHit {
    pub entity_id: i32,
    pub distance: f64,
    pub hit_pos: [f64; 3],
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BlockHit {
    pub block_pos: [i32; 3],
    pub distance: f64,
    pub hit_pos: [f64; 3],
}

/// Raycasts against candidate entity AABBs using the 1.16.5 32-bit LUT look vector.
pub fn raycast_entities(
    eye_pos: [f64; 3],
    yaw_deg: f32,
    pitch_deg: f32,
    creative: bool,
    candidates: &[(i32, Aabb)],
) -> Option<EntityHit> {
    let max_reach = if creative {
        CREATIVE_ENTITY_REACH
    } else {
        SURVIVAL_ENTITY_REACH
    };
    let dir = view_vector(yaw_deg, pitch_deg);

    let mut best: Option<EntityHit> = None;
    for &(entity_id, aabb) in candidates {
        let limit = best.map(|b| b.distance).unwrap_or(max_reach);
        if let Some(dist) = aabb.raycast(eye_pos, dir, limit) {
            best = Some(EntityHit {
                entity_id,
                distance: dist,
                hit_pos: [
                    eye_pos[0] + dir[0] * dist,
                    eye_pos[1] + dir[1] * dist,
                    eye_pos[2] + dir[2] * dist,
                ],
            });
        }
    }
    best
}

/// Raycasts against solid blocks in `World` up to 4.5 (survival) or 5.0 (creative) blocks.
pub fn raycast_blocks(
    world: &World,
    registry: &Registry,
    eye_pos: [f64; 3],
    yaw_deg: f32,
    pitch_deg: f32,
    creative: bool,
) -> Option<BlockHit> {
    let max_reach = if creative {
        CREATIVE_BLOCK_REACH
    } else {
        SURVIVAL_BLOCK_REACH
    };
    let dir = view_vector(yaw_deg, pitch_deg);

    let min_x = (eye_pos[0].min(eye_pos[0] + dir[0] * max_reach)).floor() as i32;
    let max_x = (eye_pos[0].max(eye_pos[0] + dir[0] * max_reach)).floor() as i32;
    let min_y = (eye_pos[1].min(eye_pos[1] + dir[1] * max_reach)).floor() as i32;
    let max_y = (eye_pos[1].max(eye_pos[1] + dir[1] * max_reach)).floor() as i32;
    let min_z = (eye_pos[2].min(eye_pos[2] + dir[2] * max_reach)).floor() as i32;
    let max_z = (eye_pos[2].max(eye_pos[2] + dir[2] * max_reach)).floor() as i32;

    let mut best: Option<BlockHit> = None;
    for bx in min_x..=max_x {
        for by in min_y.max(0)..=max_y.min(255) {
            for bz in min_z..=max_z {
                let state = world.get_block(bx, by, bz);
                let phys = registry.block_state_physics(state);
                for local in phys.collision_shape.boxes() {
                    let aabb = Aabb::new(
                        bx as f64 + local[0] as f64,
                        by as f64 + local[1] as f64,
                        bz as f64 + local[2] as f64,
                        bx as f64 + local[3] as f64,
                        by as f64 + local[4] as f64,
                        bz as f64 + local[5] as f64,
                    );
                    let limit = best.map(|b| b.distance).unwrap_or(max_reach);
                    if let Some(dist) = aabb.raycast(eye_pos, dir, limit) {
                        best = Some(BlockHit {
                            block_pos: [bx, by, bz],
                            distance: dist,
                            hit_pos: [
                                eye_pos[0] + dir[0] * dist,
                                eye_pos[1] + dir[1] * dist,
                                eye_pos[2] + dir[2] * dist,
                            ],
                        });
                    }
                }
            }
        }
    }
    best
}

/// Exact 1.16.5 attack cooldown strength: `clamp((ticksSinceLastAttack + 0.5) / attackCooldownTicks, 0.0, 1.0)`.
#[inline]
pub fn attack_cooldown_strength(ticks_since_last_attack: u32, attack_speed: f32) -> f32 {
    let cooldown_ticks = 20.0_f32 / attack_speed;
    ((ticks_since_last_attack as f32 + 0.5_f32) / cooldown_ticks).clamp(0.0_f32, 1.0_f32)
}

/// Exact 1.16.5 sprint-knockback impulse vector `[vx, vy, vz]` applied to a target hit by a sprinting player.
/// Horizontal impulse is `0.4` along attacker yaw; vertical impulse is `0.4`.
#[inline]
pub fn sprint_knockback_vector(attacker_yaw_deg: f32) -> [f64; 3] {
    let rad = attacker_yaw_deg * DEG_TO_RAD;
    let dx = -sin(rad) as f64;
    let dz = cos(rad) as f64;
    [dx * 0.4, 0.4, dz * 0.4]
}

/// Exact 1.16.5 critical-hit condition check (`PlayerEntity.attack`).
#[derive(Debug, Clone, Copy, Default)]
pub struct CritContext {
    pub attack_strength: f32,
    pub fall_distance: f32,
    pub on_ground: bool,
    pub is_climbing: bool,
    pub in_water: bool,
    pub has_blindness: bool,
    pub is_riding: bool,
    pub is_sprinting: bool,
}

#[inline]
pub fn is_critical_hit(ctx: CritContext) -> bool {
    ctx.attack_strength > 0.9_f32
        && ctx.fall_distance > 0.0_f32
        && !ctx.on_ground
        && !ctx.is_climbing
        && !ctx.in_water
        && !ctx.has_blindness
        && !ctx.is_riding
        && !ctx.is_sprinting
}

/// Exact 1.16.5 sweep-attack condition check (`PlayerEntity.attack`).
#[inline]
pub fn is_sweep_attack(
    attack_strength: f32,
    is_crit: bool,
    is_sprinting: bool,
    on_ground: bool,
    horizontal_delta: f32,
    walk_speed: f32,
    holding_sword: bool,
) -> bool {
    attack_strength > 0.9_f32
        && !is_crit
        && !is_sprinting
        && on_ground
        && horizontal_delta < walk_speed
        && holding_sword
}
