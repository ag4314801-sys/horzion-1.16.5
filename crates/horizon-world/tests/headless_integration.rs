use horizon_protocol::{
    offline_player_uuid, packet_id, ChunkDataPacket, HandshakePacket, HorizonClient,
    JoinGamePacket, KeepAlivePacket, LoginStartPacket, LoginSuccessPacket, PacketFramer,
    PlayS2CPacket, PlayerPositionAndLookPacket, SetCompressionPacket, TeleportConfirmPacket,
    UpdateLightPacket, EMPTY_NBT_COMPOUND,
};
use horizon_registry::{BiomeId, BlockStateId, PROTOCOL_VERSION};
use horizon_world::{ChunkSection, World, BIOME_ARRAY_LEN};
use tokio::net::TcpListener;

#[tokio::test]
async fn headless_handshake_login_play_and_world_decode() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();

    // Spawn mock 1.16.5 (Protocol 754) server
    let server = tokio::spawn(async move {
        let (mut sock, _) = listener.accept().await.unwrap();
        let mut framer = PacketFramer::new();

        // 1. Expect Handshake (0x00)
        let (id, payload) = framer.read_packet(&mut sock).await.unwrap();
        assert_eq!(id, packet_id::C2S_HANDSHAKE);
        let hs = HandshakePacket::decode(&payload).unwrap();
        assert_eq!(hs.protocol_version, PROTOCOL_VERSION);
        assert_eq!(hs.next_state, 2);

        // 2. Expect Login Start (0x00)
        let (id, payload) = framer.read_packet(&mut sock).await.unwrap();
        assert_eq!(id, packet_id::C2S_LOGIN_START);
        let login = LoginStartPacket::decode(&payload).unwrap();
        assert_eq!(login.username, "HorizonTester");

        // 3. Enable Zlib compression (threshold = 64)
        let comp = SetCompressionPacket { threshold: 64 };
        framer
            .write_packet(&mut sock, packet_id::S2C_SET_COMPRESSION, &comp.encode().unwrap())
            .await
            .unwrap();
        framer.set_compression_threshold(64);

        // 4. Send Login Success (0x02) with Offline UUID v3
        let expected_uuid = offline_player_uuid(&login.username);
        let success = LoginSuccessPacket {
            uuid: expected_uuid,
            username: login.username.clone(),
        };
        framer
            .write_packet(&mut sock, packet_id::S2C_LOGIN_SUCCESS, &success.encode().unwrap())
            .await
            .unwrap();

        // 5. Send Join Game (0x24)
        let join = JoinGamePacket {
            entity_id: 42,
            is_hardcore: false,
            gamemode: 0,
            previous_gamemode: -1,
            world_names: vec!["minecraft:overworld".into()],
            dimension_codec_nbt: EMPTY_NBT_COMPOUND.to_vec(),
            dimension_nbt: EMPTY_NBT_COMPOUND.to_vec(),
            world_name: "minecraft:overworld".into(),
            hashed_seed: 0x1234_5678,
            max_players: 20,
            view_distance: 8,
            reduced_debug_info: false,
            enable_respawn_screen: true,
            is_debug: false,
            is_flat: true,
        };
        framer
            .write_packet(&mut sock, packet_id::S2C_JOIN_GAME, &join.encode().unwrap())
            .await
            .unwrap();

        // 6. Send Chunk Data (0x20) at (0, 0) with section Y=0 containing stone & blue_ice
        let mut sec0 = ChunkSection::empty();
        sec0.set_block(2, 4, 6, BlockStateId(1)); // stone
        sec0.set_block(5, 4, 5, BlockStateId(10200)); // blue_ice
        let mut sec_bytes = Vec::new();
        sec0.encode(&mut sec_bytes).unwrap();

        let mut biomes = vec![1i32; BIOME_ARRAY_LEN]; // plains
        biomes[0] = 2; // desert at (0..4, 0..4, 0..4)

        let chunk_pkt = ChunkDataPacket {
            chunk_x: 0,
            chunk_z: 0,
            full_chunk: true,
            primary_bit_mask: 0b1, // section 0 only
            heightmaps_nbt: EMPTY_NBT_COMPOUND.to_vec(),
            biomes: Some(biomes),
            data: sec_bytes,
            block_entities_nbt: vec![],
        };
        framer
            .write_packet(&mut sock, packet_id::S2C_CHUNK_DATA, &chunk_pkt.encode().unwrap())
            .await
            .unwrap();

        // 7. Send Update Light (0x23) for chunk (0, 0), section 0 (bit 1 in 18-bit mask)
        let light_pkt = UpdateLightPacket {
            chunk_x: 0,
            chunk_z: 0,
            trust_edges: true,
            sky_light_mask: 1 << 1,   // section 0
            block_light_mask: 1 << 1, // section 0
            empty_sky_light_mask: 0,
            empty_block_light_mask: 0,
            sky_light_arrays: vec![[0xFF; 2048]],   // sky light 15 everywhere
            block_light_arrays: vec![[0xCC; 2048]], // block light 12 everywhere
        };
        framer
            .write_packet(&mut sock, packet_id::S2C_UPDATE_LIGHT, &light_pkt.encode().unwrap())
            .await
            .unwrap();

        // 8. Send Player Position And Look (0x34) & verify Teleport Confirm (0x00)
        let pos_pkt = PlayerPositionAndLookPacket {
            x: 2.5,
            y: 5.0,
            z: 6.5,
            yaw: 90.0,
            pitch: 0.0,
            flags: 0,
            teleport_id: 77,
        };
        framer
            .write_packet(
                &mut sock,
                packet_id::S2C_PLAYER_POSITION_AND_LOOK,
                &pos_pkt.encode().unwrap(),
            )
            .await
            .unwrap();

        let (id, payload) = framer.read_packet(&mut sock).await.unwrap();
        assert_eq!(id, packet_id::C2S_TELEPORT_CONFIRM);
        assert_eq!(TeleportConfirmPacket::decode(&payload).unwrap().teleport_id, 77);

        // 9. Send Keep Alive (0x1F) & verify C2S Keep Alive (0x10)
        let ka = KeepAlivePacket { id: 999_888_777 };
        framer
            .write_packet(&mut sock, packet_id::S2C_KEEP_ALIVE, &ka.encode())
            .await
            .unwrap();

        let (id, payload) = framer.read_packet(&mut sock).await.unwrap();
        assert_eq!(id, packet_id::C2S_KEEP_ALIVE);
        assert_eq!(KeepAlivePacket::decode(&payload).unwrap().id, 999_888_777);
    });

    // Connect headless client
    let (mut client, login_success) =
        HorizonClient::connect_offline("127.0.0.1", addr.port(), "HorizonTester")
            .await
            .unwrap();
    assert_eq!(login_success.uuid, offline_player_uuid("HorizonTester"));

    let mut world = World::new();

    // Receive Join Game (0x24)
    match client.recv_play().await.unwrap() {
        PlayS2CPacket::JoinGame(j) => {
            assert_eq!(j.entity_id, 42);
            assert_eq!(j.world_name, "minecraft:overworld");
        }
        other => panic!("expected JoinGame, got {other:?}"),
    }

    // Receive Chunk Data (0x20)
    match client.recv_play().await.unwrap() {
        PlayS2CPacket::ChunkData(c) => world.apply_chunk_data(&c).unwrap(),
        other => panic!("expected ChunkData, got {other:?}"),
    }

    // Receive Update Light (0x23)
    match client.recv_play().await.unwrap() {
        PlayS2CPacket::UpdateLight(l) => world.apply_update_light(&l),
        other => panic!("expected UpdateLight, got {other:?}"),
    }

    // Verify decoded world blocks, biomes, and nibble light
    assert_eq!(world.get_block(2, 4, 6), BlockStateId(1));
    assert_eq!(world.get_block(5, 4, 5), BlockStateId(10200));
    assert_eq!(world.get_biome(0, 0, 0), BiomeId(2));
    assert_eq!(world.get_biome(8, 0, 8), BiomeId(1));
    assert_eq!(world.get_sky_light(2, 4, 6), 15);
    assert_eq!(world.get_block_light(2, 4, 6), 12);

    // Receive Player Position And Look (0x34) -> reply Teleport Confirm (0x00)
    match client.recv_play().await.unwrap() {
        PlayS2CPacket::PlayerPositionAndLook(p) => {
            assert_eq!(p.teleport_id, 77);
            client.send_teleport_confirm(p.teleport_id).await.unwrap();
        }
        other => panic!("expected PlayerPositionAndLook, got {other:?}"),
    }

    // Receive Keep Alive (0x1F) -> reply Keep Alive (0x10)
    match client.recv_play().await.unwrap() {
        PlayS2CPacket::KeepAlive(k) => {
            assert_eq!(k.id, 999_888_777);
            client.send_keep_alive(k.id).await.unwrap();
        }
        other => panic!("expected KeepAlive, got {other:?}"),
    }

    server.await.unwrap();
}
