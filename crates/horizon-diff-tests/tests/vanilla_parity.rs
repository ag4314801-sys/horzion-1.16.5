use horizon_diff_tests::build_flat_world;
use horizon_physics::{
    attack_cooldown_strength, is_critical_hit, is_sweep_attack, raycast_blocks, raycast_entities,
    sprint_knockback_vector, trig, Aabb, CritContext, PlayerInput, PlayerPhysics,
    EYE_HEIGHT_SNEAKING, EYE_HEIGHT_STANDING,
};
use horizon_protocol::{BlockChangePacket, BlockPos};
use horizon_registry::{BlockStateId, Registry};

const EPS: f64 = 1.0e-7;

#[test]
fn diff_trig_lut_matches_vanilla_1_16_5_math_helper() {
    // Verify 65,536-entry LUT matches exact Java MathHelper indexing and f32 precision
    for deg in (-360..=360).step_by(15) {
        let rad = (deg as f32) * trig::DEG_TO_RAD;
        let idx_sin = ((rad * 10430.378_f32) as i32 as u16) as usize;
        let idx_cos = ((rad * 10430.378_f32 + 16384.0_f32) as i32 as u16) as usize;

        let ref_sin = ((idx_sin as f64) * std::f64::consts::PI * 2.0 / 65536.0).sin() as f32;
        let ref_cos = ((idx_cos as f64) * std::f64::consts::PI * 2.0 / 65536.0).sin() as f32;

        assert_eq!(trig::sin(rad).to_bits(), ref_sin.to_bits());
        assert_eq!(trig::cos(rad).to_bits(), ref_cos.to_bits());
    }
}

#[test]
fn diff_walking_and_sprint_jumping_match_vanilla_1_16_5() {
    let reg = Registry::global();
    let world = build_flat_world(4, BlockStateId(1)); // stone floor at Y=4 -> player stands at Y=5.0

    let mut player = PlayerPhysics::new(0.5, 5.0, 0.5);
    player.on_ground = true;

    // 1. Single-tick forward walk on stone (yaw=0 -> +Z)
    let walk_in = PlayerInput {
        forward: 1.0,
        yaw: 0.0,
        ..Default::default()
    };
    player.tick(walk_in, &world, reg);

    // Vanilla trace: slip=0.6, drag=0.546, accel=0.1*(0.21600002/0.216)=0.10000001f
    let expected_accel = 0.1_f32 * (0.21600002_f32 / (0.6_f32 * 0.6_f32 * 0.6_f32));
    let expected_dz = (0.98_f32 * expected_accel * trig::cos(0.0)) as f64;
    assert!((player.z - (0.5 + expected_dz)).abs() < EPS);
    assert!((player.vz - expected_dz * (0.6_f32 * 0.91_f32) as f64).abs() < EPS);

    // 2. Sprint-jump tick: +0.42f vertical, +0.2f horizontal along yaw=0 (+Z)
    let mut jumper = PlayerPhysics::new(0.5, 5.0, 0.5);
    jumper.on_ground = true;
    jumper.tick(
        PlayerInput {
            forward: 1.0,
            sprint: true,
            jump: true,
            yaw: 0.0,
            ..Default::default()
        },
        &world,
        reg,
    );

    let expected_y = 5.0 + 0.42_f32 as f64;
    let expected_vy = ((0.42_f32 as f64) - 0.08) * (0.98_f32 as f64);
    assert!((jumper.y - expected_y).abs() < EPS);
    assert!((jumper.vy - expected_vy).abs() < EPS);
    assert!(!jumper.on_ground);

    let sprint_accel = (0.1_f32 * 1.3_f32) * (0.21600002_f32 / (0.6_f32 * 0.6_f32 * 0.6_f32));
    let expected_jump_dz =
        (trig::cos(0.0) * 0.2_f32) as f64 + (0.98_f32 * sprint_accel * trig::cos(0.0)) as f64;
    assert!((jumper.z - (0.5 + expected_jump_dz)).abs() < EPS);
}

#[test]
fn diff_blue_ice_sliding_preserves_momentum() {
    let reg = Registry::global();
    let world = build_flat_world(4, BlockStateId(10200)); // blue_ice (slipperiness = 0.989)

    let mut player = PlayerPhysics::new(0.5, 5.0, 0.5);
    player.on_ground = true;
    player.vz = 0.5;

    player.tick(PlayerInput::default(), &world, reg);
    let expected_vz = 0.5 * (0.989_f32 * 0.91_f32) as f64;
    assert!((player.vz - expected_vz).abs() < EPS);
}

#[test]
fn diff_water_physics_drag_and_buoyancy() {
    let reg = Registry::global();
    let mut world = build_flat_world(4, BlockStateId(1));
    for x in -2..=2 {
        for z in -2..=2 {
            world.apply_block_change(&BlockChangePacket {
                pos: BlockPos::new(x, 5, z),
                block_state_id: 34, // minecraft:water
            });
        }
    }

    let mut swimmer = PlayerPhysics::new(0.5, 5.0, 0.5);
    swimmer.on_ground = true;
    swimmer.tick(
        PlayerInput {
            forward: 1.0,
            jump: true,
            yaw: 0.0,
            ..Default::default()
        },
        &world,
        reg,
    );

    assert!(swimmer.in_water);
    let expected_vy = 0.03999999910593033_f64 * 0.8 - 0.02;
    assert!((swimmer.vy - expected_vy).abs() < EPS);
}

#[test]
fn diff_aabb_step_up_0_6_blocks_climbs_bottom_slab() {
    let reg = Registry::global();
    let mut world = build_flat_world(4, BlockStateId(1));
    // Place oak_slab (bottom, height 0.5 <= 0.6 step height) runway at z = 1..=3
    for z in 1..=3 {
        world.apply_block_change(&BlockChangePacket {
            pos: BlockPos::new(0, 5, z),
            block_state_id: 8343,
        });
    }

    let mut player = PlayerPhysics::new(0.5, 5.0, 0.5);
    player.on_ground = true;

    for _ in 0..8 {
        player.tick(
            PlayerInput {
                forward: 1.0,
                yaw: 0.0,
                ..Default::default()
            },
            &world,
            reg,
        );
    }

    // Player must smoothly step up onto the 0.5-tall slab (Y = 5.5) without jumping
    assert!((player.y - 5.5).abs() < EPS, "expected Y=5.5, got {}", player.y);
    assert!(player.on_ground);
}

#[test]
fn diff_eye_heights_and_raycast_reach_match_1_16_5() {
    let reg = Registry::global();
    let mut world = build_flat_world(4, BlockStateId(1));
    world.apply_block_change(&BlockChangePacket {
        pos: BlockPos::new(0, 6, 4),
        block_state_id: 1,
    });

    let mut player = PlayerPhysics::new(0.5, 5.0, 0.5);
    assert!((player.eye_height() - EYE_HEIGHT_STANDING).abs() < 1e-7);
    player.is_sneaking = true;
    assert!((player.eye_height() - EYE_HEIGHT_SNEAKING).abs() < 1e-7);
    player.is_sneaking = false;

    let eye = player.eye_position();
    let bhit = raycast_blocks(&world, reg, eye, 0.0, 0.0, false).expect("block within 4.5 reach");
    assert_eq!(bhit.block_pos, [0, 6, 4]);
    assert!((bhit.distance - 3.5).abs() < EPS);

    let near_entity = Aabb::from_entity_feet(0.5, 5.0, 3.2, 0.6, 1.8);
    let far_entity = Aabb::from_entity_feet(0.5, 5.0, 4.0, 0.6, 1.8);

    let ehit = raycast_entities(eye, 0.0, 0.0, false, &[(10, near_entity)]).unwrap();
    assert_eq!(ehit.entity_id, 10);
    assert!((ehit.distance - 2.4).abs() < EPS);

    assert!(raycast_entities(eye, 0.0, 0.0, false, &[(11, far_entity)]).is_none());
    assert!(raycast_entities(eye, 0.0, 0.0, true, &[(11, far_entity)]).is_some());
}

#[test]
fn diff_combat_knockback_crit_and_sweep_cooldown_match_1_16_5() {
    let kb = sprint_knockback_vector(90.0);
    let expected_x = -(trig::sin(90.0 * trig::DEG_TO_RAD) as f64) * 0.4;
    let expected_z = (trig::cos(90.0 * trig::DEG_TO_RAD) as f64) * 0.4;
    assert!((kb[0] - expected_x).abs() < EPS);
    assert!((kb[1] - 0.4).abs() < EPS);
    assert!((kb[2] - expected_z).abs() < EPS);

    let strength_6 = attack_cooldown_strength(6, 1.6);
    assert!((strength_6 - (6.5_f32 / 12.5_f32)).abs() < 1e-7);
    let strength_12 = attack_cooldown_strength(12, 1.6);
    assert!((strength_12 - 1.0_f32).abs() < 1e-7);

    let valid_crit = CritContext {
        attack_strength: strength_12,
        fall_distance: 0.25,
        on_ground: false,
        is_climbing: false,
        in_water: false,
        has_blindness: false,
        is_riding: false,
        is_sprinting: false,
    };
    assert!(is_critical_hit(valid_crit));
    assert!(!is_critical_hit(CritContext { on_ground: true, ..valid_crit }));
    assert!(!is_critical_hit(CritContext { in_water: true, ..valid_crit }));
    assert!(!is_critical_hit(CritContext { is_climbing: true, ..valid_crit }));
    assert!(!is_critical_hit(CritContext { is_sprinting: true, ..valid_crit }));

    assert!(is_sweep_attack(strength_12, false, false, true, 0.05, 0.1, true));
    assert!(!is_sweep_attack(strength_6, false, false, true, 0.05, 0.1, true));
    assert!(!is_sweep_attack(strength_12, true, false, true, 0.05, 0.1, true));
}
