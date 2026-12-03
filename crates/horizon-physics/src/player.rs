use horizon_registry::Registry;
use horizon_world::World;

use crate::aabb::Aabb;
use crate::trig::{cos, sin, DEG_TO_RAD};

/// Fixed 1.16.5 tick rate: 20 TPS (50 ms per tick).
pub const TICKS_PER_SECOND: u32 = 20;
pub const TICK_DURATION_MS: u64 = 50;

/// Exact 1.16.5 player dimensions & physics constants.
pub const PLAYER_WIDTH: f64 = 0.6;
pub const PLAYER_HEIGHT_STANDING: f64 = 1.8;
pub const PLAYER_HEIGHT_SNEAKING: f64 = 1.5;
pub const EYE_HEIGHT_STANDING: f32 = 1.62;
pub const EYE_HEIGHT_SNEAKING: f32 = 1.27;
pub const STEP_HEIGHT: f64 = 0.6;

pub const GRAVITY: f64 = 0.08;
pub const VERTICAL_DRAG: f64 = 0.98_f32 as f64; // 0.9800000190734863
pub const AIR_HORIZONTAL_DRAG: f32 = 0.91;
pub const JUMP_VELOCITY: f32 = 0.42;
pub const SPRINT_JUMP_BOOST: f32 = 0.2;
pub const BASE_WALK_SPEED: f32 = 0.1;
pub const SPRINT_SPEED_MULTIPLIER: f32 = 1.3;
pub const VELOCITY_ZERO_THRESHOLD: f64 = 0.003;

/// Per-tick player control inputs.
#[derive(Debug, Clone, Copy, Default)]
pub struct PlayerInput {
    /// Forward/backward impulse in `[-1.0, 1.0]` (`+1.0` = W, `-1.0` = S).
    pub forward: f32,
    /// Left/right strafe impulse in `[-1.0, 1.0]` (`+1.0` = A, `-1.0` = D).
    pub strafe: f32,
    pub jump: bool,
    pub sprint: bool,
    pub sneak: bool,
    pub yaw: f32,
    pub pitch: f32,
}

/// Complete mutable player physics state for the 20-TPS tick loop.
#[derive(Debug, Clone, PartialEq)]
pub struct PlayerPhysics {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub vx: f64,
    pub vy: f64,
    pub vz: f64,
    pub yaw: f32,
    pub pitch: f32,
    pub on_ground: bool,
    pub horizontal_collision: bool,
    pub vertical_collision: bool,
    pub in_water: bool,
    pub is_climbing: bool,
    pub is_sneaking: bool,
    pub is_sprinting: bool,
    pub fall_distance: f32,
    pub jump_cooldown: u8,
}

impl PlayerPhysics {
    pub fn new(x: f64, y: f64, z: f64) -> Self {
        Self {
            x,
            y,
            z,
            vx: 0.0,
            vy: 0.0,
            vz: 0.0,
            yaw: 0.0,
            pitch: 0.0,
            on_ground: false,
            horizontal_collision: false,
            vertical_collision: false,
            in_water: false,
            is_climbing: false,
            is_sneaking: false,
            is_sprinting: false,
            fall_distance: 0.0,
            jump_cooldown: 0,
        }
    }

    #[inline]
    pub fn height(&self) -> f64 {
        if self.is_sneaking {
            PLAYER_HEIGHT_SNEAKING
        } else {
            PLAYER_HEIGHT_STANDING
        }
    }

    #[inline]
    pub fn eye_height(&self) -> f32 {
        if self.is_sneaking {
            EYE_HEIGHT_SNEAKING
        } else {
            EYE_HEIGHT_STANDING
        }
    }

    #[inline]
    pub fn eye_position(&self) -> [f64; 3] {
        [self.x, self.y + self.eye_height() as f64, self.z]
    }

    #[inline]
    pub fn aabb(&self) -> Aabb {
        Aabb::from_entity_feet(self.x, self.y, self.z, PLAYER_WIDTH, self.height())
    }

    /// Executes a single exact 1.16.5 physics tick (50 ms).
    pub fn tick(&mut self, input: PlayerInput, world: &World, registry: &Registry) {
        self.yaw = input.yaw;
        self.pitch = input.pitch;
        self.is_sneaking = input.sneak;
        self.is_sprinting = input.sprint && !input.sneak && input.forward > 0.0;

        if self.jump_cooldown > 0 {
            self.jump_cooldown -= 1;
        }

        // Clamp negligible velocity components (vanilla LivingEntity.aiStep)
        if self.vx.abs() < VELOCITY_ZERO_THRESHOLD {
            self.vx = 0.0;
        }
        if self.vy.abs() < VELOCITY_ZERO_THRESHOLD {
            self.vy = 0.0;
        }
        if self.vz.abs() < VELOCITY_ZERO_THRESHOLD {
            self.vz = 0.0;
        }

        // Update fluid & climbable state at player AABB
        self.update_environment_flags(world, registry);

        // Scale movement input (0.98 vanilla input multiplier, 0.3 when sneaking)
        let mut forward = input.forward * 0.98_f32;
        let mut strafe = input.strafe * 0.98_f32;
        if self.is_sneaking {
            forward *= 0.3_f32;
            strafe *= 0.3_f32;
        }

        // Jump handling
        if input.jump {
            if self.in_water {
                // Vanilla LivingEntity.jumpInLiquid: +0.04f
                self.vy += 0.03999999910593033_f64;
            } else if self.on_ground && self.jump_cooldown == 0 {
                let block_below = self.block_under_feet_physics(world, registry);
                self.vy = (JUMP_VELOCITY * block_below.jump_factor) as f64;
                if self.is_sprinting {
                    let yaw_rad = self.yaw * DEG_TO_RAD;
                    self.vx -= (sin(yaw_rad) * SPRINT_JUMP_BOOST) as f64;
                    self.vz += (cos(yaw_rad) * SPRINT_JUMP_BOOST) as f64;
                }
                self.jump_cooldown = 10;
            }
        } else {
            self.jump_cooldown = 0;
        }

        // Travel (water vs air/ground)
        if self.in_water {
            self.travel_in_water(strafe, forward, world, registry);
        } else {
            self.travel_in_air_or_ground(strafe, forward, world, registry);
        }
    }

    fn travel_in_water(
        &mut self,
        strafe: f32,
        forward: f32,
        world: &World,
        registry: &Registry,
    ) {
        let horiz_drag = if self.is_sprinting { 0.9_f32 } else { 0.8_f32 } as f64;
        self.move_relative(0.02_f32, strafe, forward);
        self.move_with_collisions(self.vx, self.vy, self.vz, world, registry);

        self.vx *= horiz_drag;
        self.vy *= 0.8_f64;
        self.vz *= horiz_drag;
        // Vanilla water gravity
        self.vy -= 0.02_f64;
    }

    fn travel_in_air_or_ground(
        &mut self,
        strafe: f32,
        forward: f32,
        world: &World,
        registry: &Registry,
    ) {
        let ground_phys = self.block_under_feet_physics(world, registry);
        let slipperiness = if self.on_ground {
            ground_phys.slipperiness
        } else {
            1.0_f32
        };
        let drag = slipperiness * AIR_HORIZONTAL_DRAG;

        let speed_factor = self.friction_influenced_speed(slipperiness);
        self.move_relative(speed_factor, strafe, forward);

        // Apply block speed factor (e.g. soul sand / honey block = 0.4)
        let current_block_phys = self.block_at_feet_physics(world, registry);
        let motion_x = self.vx * current_block_phys.speed_factor as f64;
        let motion_z = self.vz * current_block_phys.speed_factor as f64;

        self.move_with_collisions(motion_x, self.vy, motion_z, world, registry);

        // Vanilla gravity and drag order: subtract gravity first, then multiply vertical drag 0.98f
        self.vy -= GRAVITY;
        self.vy *= VERTICAL_DRAG;
        self.vx *= drag as f64;
        self.vz *= drag as f64;
    }

    #[inline]
    fn friction_influenced_speed(&self, slipperiness: f32) -> f32 {
        if self.on_ground {
            let base = if self.is_sprinting {
                BASE_WALK_SPEED * SPRINT_SPEED_MULTIPLIER
            } else {
                BASE_WALK_SPEED
            };
            base * (0.21600002_f32 / (slipperiness * slipperiness * slipperiness))
        } else if self.is_sprinting {
            0.025999999_f32 // 0.02 + 0.006 vanilla sprint air control
        } else {
            0.02_f32
        }
    }

    /// Exact 1.16.5 `Entity.moveRelative(float friction, Vector3d input)`.
    #[inline]
    fn move_relative(&mut self, friction: f32, strafe: f32, forward: f32) {
        let dist_sq = strafe * strafe + forward * forward;
        if dist_sq < 1.0e-4_f32 {
            return;
        }
        let mut dist = dist_sq.sqrt();
        if dist < 1.0_f32 {
            dist = 1.0_f32;
        }
        let scale = friction / dist;
        let s = strafe * scale;
        let f = forward * scale;

        let yaw_rad = self.yaw * DEG_TO_RAD;
        let sin_yaw = sin(yaw_rad);
        let cos_yaw = cos(yaw_rad);

        self.vx += (s * cos_yaw - f * sin_yaw) as f64;
        self.vz += (f * cos_yaw + s * sin_yaw) as f64;
    }

    /// Resolves AABB sweep collision with exact 1.16.5 `0.6`-block step-up.
    fn move_with_collisions(
        &mut self,
        dx: f64,
        dy: f64,
        dz: f64,
        world: &World,
        registry: &Registry,
    ) {
        let start_box = self.aabb();
        let search_box = start_box.expand_towards(dx, dy, dz).inflate(1.0);
        let obstacles = collect_world_aabbs(world, registry, search_box);

        let (mut cx, mut cy, mut cz) = collide_sweep(start_box, dx, dy, dz, &obstacles);

        let hit_x = (dx - cx).abs() > Aabb::EPSILON;
        let hit_z = (dz - cz).abs() > Aabb::EPSILON;
        let hit_y = (dy - cy).abs() > Aabb::EPSILON;
        let grounded_or_landing = self.on_ground || (hit_y && dy < 0.0);

        // Vanilla 0.6-block step-up
        if grounded_or_landing && (hit_x || hit_z) {
            let step_obstacles = collect_world_aabbs(
                world,
                registry,
                start_box.expand_towards(dx, STEP_HEIGHT, dz).inflate(1.0),
            );
            let (sx, sy_up, sz) = collide_sweep(start_box, dx, STEP_HEIGHT, dz, &step_obstacles);
            let (_, sy_only, _) = collide_sweep(start_box, 0.0, STEP_HEIGHT, 0.0, &step_obstacles);

            let (best_sx, best_sy, best_sz) = if sy_only < STEP_HEIGHT {
                let lifted = start_box.offset(0.0, sy_only, 0.0);
                let (hx, _, hz) = collide_sweep(lifted, dx, 0.0, dz, &step_obstacles);
                if hx * hx + hz * hz > sx * sx + sz * sz {
                    (hx, sy_only, hz)
                } else {
                    (sx, sy_up, sz)
                }
            } else {
                (sx, sy_up, sz)
            };

            if best_sx * best_sx + best_sz * best_sz > cx * cx + cz * cz {
                let stepped_box = start_box.offset(best_sx, best_sy, best_sz);
                let (_, down_y, _) =
                    collide_sweep(stepped_box, 0.0, -best_sy + dy, 0.0, &step_obstacles);
                cx = best_sx;
                cy = best_sy + down_y;
                cz = best_sz;
            }
        }

        self.x += cx;
        self.y += cy;
        self.z += cz;

        self.horizontal_collision = (dx - cx).abs() > Aabb::EPSILON || (dz - cz).abs() > Aabb::EPSILON;
        self.vertical_collision = (dy - cy).abs() > Aabb::EPSILON;
        self.on_ground = self.vertical_collision && dy < 0.0;

        if self.on_ground {
            self.fall_distance = 0.0;
        } else if cy < 0.0 {
            self.fall_distance += (-cy) as f32;
        }

        if (dx - cx).abs() > Aabb::EPSILON {
            self.vx = 0.0;
        }
        if (dy - cy).abs() > Aabb::EPSILON {
            self.vy = 0.0;
        }
        if (dz - cz).abs() > Aabb::EPSILON {
            self.vz = 0.0;
        }
    }

    fn update_environment_flags(&mut self, world: &World, registry: &Registry) {
        let aabb = self.aabb();
        let min_x = aabb.min_x.floor() as i32;
        let max_x = aabb.max_x.floor() as i32;
        let min_y = aabb.min_y.floor() as i32;
        let max_y = aabb.max_y.floor() as i32;
        let min_z = aabb.min_z.floor() as i32;
        let max_z = aabb.max_z.floor() as i32;

        let mut in_water = false;
        let mut is_climbing = false;
        for bx in min_x..=max_x {
            for by in min_y..=max_y {
                for bz in min_z..=max_z {
                    let phys = registry.block_state_physics(world.get_block(bx, by, bz));
                    if phys.is_liquid {
                        in_water = true;
                    }
                    if phys.is_climbable {
                        is_climbing = true;
                    }
                }
            }
        }
        self.in_water = in_water;
        self.is_climbing = is_climbing;
    }

    /// Vanilla 1.16.5 `Entity.getBlockPosBelowThatAffectsMyMovement()` uses `y - 0.5000001`.
    fn block_under_feet_physics(
        &self,
        world: &World,
        registry: &Registry,
    ) -> horizon_registry::BlockPhysics {
        let bx = self.x.floor() as i32;
        let by = (self.y - 0.5000001).floor() as i32;
        let bz = self.z.floor() as i32;
        registry.block_state_physics(world.get_block(bx, by, bz))
    }

    fn block_at_feet_physics(
        &self,
        world: &World,
        registry: &Registry,
    ) -> horizon_registry::BlockPhysics {
        let bx = self.x.floor() as i32;
        let by = self.y.floor() as i32;
        let bz = self.z.floor() as i32;
        registry.block_state_physics(world.get_block(bx, by, bz))
    }
}

fn collect_world_aabbs(world: &World, registry: &Registry, area: Aabb) -> Vec<Aabb> {
    let min_x = area.min_x.floor() as i32;
    let max_x = area.max_x.ceil() as i32;
    let min_y = (area.min_y.floor() as i32).max(0);
    let max_y = (area.max_y.ceil() as i32).min(255);
    let min_z = area.min_z.floor() as i32;
    let max_z = area.max_z.ceil() as i32;

    let mut out = Vec::new();
    for bx in min_x..=max_x {
        for by in min_y..=max_y {
            for bz in min_z..=max_z {
                let state = world.get_block(bx, by, bz);
                if state.0 == 0 {
                    continue;
                }
                let phys = registry.block_state_physics(state);
                for local in phys.collision_shape.boxes() {
                    out.push(Aabb::new(
                        bx as f64 + local[0] as f64,
                        by as f64 + local[1] as f64,
                        bz as f64 + local[2] as f64,
                        bx as f64 + local[3] as f64,
                        by as f64 + local[4] as f64,
                        bz as f64 + local[5] as f64,
                    ));
                }
            }
        }
    }
    out
}

/// Vanilla 1.16.5 `Entity.collideBoundingBox`: Y first, then Z/X ordered by smaller magnitude.
fn collide_sweep(mut bbox: Aabb, mut dx: f64, mut dy: f64, mut dz: f64, obstacles: &[Aabb]) -> (f64, f64, f64) {
    if dy != 0.0 {
        for obs in obstacles {
            dy = obs.clip_y(&bbox, dy);
        }
        bbox = bbox.offset(0.0, dy, 0.0);
    }

    let z_first = dx.abs() < dz.abs();
    if z_first && dz != 0.0 {
        for obs in obstacles {
            dz = obs.clip_z(&bbox, dz);
        }
        bbox = bbox.offset(0.0, 0.0, dz);
    }

    if dx != 0.0 {
        for obs in obstacles {
            dx = obs.clip_x(&bbox, dx);
        }
        bbox = bbox.offset(dx, 0.0, 0.0);
    }

    if !z_first && dz != 0.0 {
        for obs in obstacles {
            dz = obs.clip_z(&bbox, dz);
        }
    }

    (dx, dy, dz)
}
