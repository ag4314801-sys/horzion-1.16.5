mod config;
mod session;
mod ui;

use std::collections::HashSet;
use std::sync::Arc;
use std::time::{Duration, Instant};

use glam::{Mat4, Vec3};
use horizon_physics::{trig, PlayerInput, PlayerPhysics, TICK_DURATION_MS};
use horizon_protocol::{
    ChunkDataPacket, PlayS2CPacket, PlayerPositionAndRotationPacket, EMPTY_NBT_COMPOUND,
};
use horizon_registry::{BlockStateId, Registry};
use horizon_render::{
    draw_hud, mesh_sections_parallel, HudState, TextureAtlas, WorldRenderer,
};
use horizon_world::{ChunkPos, ChunkSection, World, BIOME_ARRAY_LEN, CHUNK_SECTIONS};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{DeviceEvent, DeviceId, ElementState, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{CursorGrabMode, Window, WindowId};

use crate::config::LauncherConfig;
use crate::session::{NetworkSession, SessionEvent};
use crate::ui::{draw_launcher_ui, LauncherAction, LauncherUiState};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AppMode {
    Launcher,
    Playing,
}

struct GpuContext {
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    surface_config: wgpu::SurfaceConfiguration,
    device: wgpu::Device,
    queue: wgpu::Queue,
    world_renderer: WorldRenderer,
    egui_ctx: egui::Context,
    egui_state: egui_winit::State,
    egui_renderer: egui_wgpu::Renderer,
}

struct HorizonApp {
    mode: AppMode,
    config: LauncherConfig,
    ui_state: LauncherUiState,
    gpu: Option<GpuContext>,
    atlas: TextureAtlas,

    // Live 3D game state
    world: World,
    player: PlayerPhysics,
    hud: HudState,
    session: Option<NetworkSession>,
    dirty_sections: HashSet<(ChunkPos, usize)>,
    pressed_keys: HashSet<KeyCode>,
    cursor_locked: bool,

    // Fixed 20-TPS accumulator & FPS timing
    last_frame: Instant,
    tick_accumulator: Duration,
    fps_smooth: f32,
}

impl HorizonApp {
    fn new() -> Self {
        Self {
            mode: AppMode::Launcher,
            config: LauncherConfig::load_or_default(),
            ui_state: LauncherUiState::default(),
            gpu: None,
            atlas: TextureAtlas::builtin_fallback(),
            world: World::new(),
            player: PlayerPhysics::new(0.5, 5.0, 0.5),
            hud: HudState::default(),
            session: None,
            dirty_sections: HashSet::new(),
            pressed_keys: HashSet::new(),
            cursor_locked: false,
            last_frame: Instant::now(),
            tick_accumulator: Duration::ZERO,
            fps_smooth: 60.0,
        }
    }

    fn reload_resource_pack(&mut self) {
        let path = self.config.resource_pack_path.trim();
        let new_atlas = if path.is_empty() {
            self.ui_state.is_error = false;
            self.ui_state.status_message = "Loaded built-in fallback block textures.".to_owned();
            TextureAtlas::builtin_fallback()
        } else {
            match TextureAtlas::load_from_zip(path) {
                Ok(a) => {
                    self.ui_state.is_error = false;
                    self.ui_state.status_message = format!("Loaded resource pack: {path}");
                    a
                }
                Err(err) => {
                    self.ui_state.is_error = true;
                    self.ui_state.status_message = format!("Failed to load resource pack: {err}");
                    return;
                }
            }
        };

        if let Some(gpu) = &mut self.gpu {
            gpu.world_renderer
                .reload_atlas(&gpu.device, &gpu.queue, &new_atlas);
        }
        self.atlas = new_atlas;
    }

    fn start_local_sandbox(&mut self) {
        self.disconnect_session();
        self.world = World::new();
        self.dirty_sections.clear();

        let mut sec = ChunkSection::empty();
        for x in 0..16 {
            for z in 0..16 {
                sec.set_block(x, 4, z, BlockStateId(9)); // grass_block
                sec.set_block(x, 3, z, BlockStateId(10)); // dirt
                sec.set_block(x, 2, z, BlockStateId(1)); // stone
                sec.set_block(x, 1, z, BlockStateId(33)); // bedrock
            }
        }
        let mut sec_bytes = Vec::new();
        sec.encode(&mut sec_bytes).unwrap();

        let radius = (self.config.render_distance as i32).min(4);
        for cx in -radius..=radius {
            for cz in -radius..=radius {
                let pkt = ChunkDataPacket {
                    chunk_x: cx,
                    chunk_z: cz,
                    full_chunk: true,
                    primary_bit_mask: 1,
                    heightmaps_nbt: EMPTY_NBT_COMPOUND.to_vec(),
                    biomes: Some(vec![1i32; BIOME_ARRAY_LEN]),
                    data: sec_bytes.clone(),
                    block_entities_nbt: vec![],
                };
                let _ = self.world.apply_chunk_data(&pkt);
                self.dirty_sections.insert((ChunkPos::new(cx, cz), 0));
            }
        }

        self.player = PlayerPhysics::new(0.5, 5.0, 0.5);
        self.player.on_ground = true;
        self.mode = AppMode::Playing;
        self.set_cursor_lock(true);
    }

    fn connect_selected_server(&mut self) {
        let Some(srv) = self.config.active_server().cloned() else {
            self.ui_state.is_error = true;
            self.ui_state.status_message = "No server selected.".to_owned();
            return;
        };

        self.disconnect_session();
        self.world = World::new();
        self.dirty_sections.clear();
        self.player = PlayerPhysics::new(0.5, 64.0, 0.5);

        self.ui_state.is_error = false;
        self.ui_state.status_message =
            format!("Connecting to {}:{} as {}...", srv.host, srv.port, self.config.username);
        self.session = Some(NetworkSession::connect_offline(
            srv.host,
            srv.port,
            self.config.username.clone(),
        ));
    }

    fn disconnect_session(&mut self) {
        if let Some(sess) = self.session.take() {
            sess.disconnect();
        }
    }

    fn set_cursor_lock(&mut self, locked: bool) {
        self.cursor_locked = locked;
        if let Some(gpu) = &self.gpu {
            if locked {
                let _ = gpu
                    .window
                    .set_cursor_grab(CursorGrabMode::Confined)
                    .or_else(|_| gpu.window.set_cursor_grab(CursorGrabMode::Locked));
                gpu.window.set_cursor_visible(false);
            } else {
                let _ = gpu.window.set_cursor_grab(CursorGrabMode::None);
                gpu.window.set_cursor_visible(true);
            }
        }
    }

    fn poll_network_events(&mut self) {
        let mut disconnect_msg: Option<String> = None;
        let mut should_lock_cursor = false;

        if let Some(sess) = &self.session {
            while let Ok(ev) = sess.rx.try_recv() {
                match ev {
                    SessionEvent::Connected { uuid, username } => {
                        self.ui_state.is_error = false;
                        self.ui_state.status_message =
                            format!("Logged in as {username} ({uuid}). Entering Play...");
                        self.mode = AppMode::Playing;
                        should_lock_cursor = true;
                    }
                    SessionEvent::Packet(pkt) => match pkt {
                        PlayS2CPacket::ChunkData(chunk_pkt) => {
                            if self.world.apply_chunk_data(&chunk_pkt).is_ok() {
                                let cpos = ChunkPos::new(chunk_pkt.chunk_x, chunk_pkt.chunk_z);
                                for sy in 0..CHUNK_SECTIONS {
                                    if (chunk_pkt.primary_bit_mask as u32 & (1 << sy)) != 0 {
                                        self.dirty_sections.insert((cpos, sy));
                                    }
                                }
                            }
                        }
                        PlayS2CPacket::UpdateLight(light_pkt) => {
                            self.world.apply_update_light(&light_pkt);
                            let cpos = ChunkPos::new(light_pkt.chunk_x, light_pkt.chunk_z);
                            for sy in 0..CHUNK_SECTIONS {
                                self.dirty_sections.insert((cpos, sy));
                            }
                        }
                        PlayS2CPacket::UnloadChunk(unload) => {
                            self.world.unload_chunk(&unload);
                            if let Some(gpu) = &mut self.gpu {
                                gpu.world_renderer
                                    .unload_chunk(ChunkPos::new(unload.chunk_x, unload.chunk_z));
                            }
                        }
                        PlayS2CPacket::BlockChange(bc) => {
                            self.world.apply_block_change(&bc);
                            if (0..256).contains(&bc.pos.y) {
                                self.dirty_sections.insert((
                                    ChunkPos::from_block(bc.pos.x, bc.pos.z),
                                    (bc.pos.y >> 4) as usize,
                                ));
                            }
                        }
                        PlayS2CPacket::PlayerPositionAndLook(pos) => {
                            self.player.x = if (pos.flags & 0x01) != 0 {
                                self.player.x + pos.x
                            } else {
                                pos.x
                            };
                            self.player.y = if (pos.flags & 0x02) != 0 {
                                self.player.y + pos.y
                            } else {
                                pos.y
                            };
                            self.player.z = if (pos.flags & 0x04) != 0 {
                                self.player.z + pos.z
                            } else {
                                pos.z
                            };
                            self.player.yaw = if (pos.flags & 0x08) != 0 {
                                self.player.yaw + pos.yaw
                            } else {
                                pos.yaw
                            };
                            self.player.pitch = if (pos.flags & 0x10) != 0 {
                                self.player.pitch + pos.pitch
                            } else {
                                pos.pitch
                            };
                        }
                        _ => {}
                    },
                    SessionEvent::Disconnected(reason) => {
                        disconnect_msg = Some(reason);
                    }
                }
            }
        }

        if should_lock_cursor {
            self.set_cursor_lock(true);
        }

        if let Some(reason) = disconnect_msg {
            self.session = None;
            self.mode = AppMode::Launcher;
            self.set_cursor_lock(false);
            self.ui_state.is_error = true;
            self.ui_state.status_message = format!("Disconnected: {reason}");
        }
    }

    fn step_physics(&mut self, dt: Duration) {
        if self.mode != AppMode::Playing {
            return;
        }
        self.tick_accumulator += dt.min(Duration::from_millis(250));
        let tick_dt = Duration::from_millis(TICK_DURATION_MS);
        let reg = Registry::global();

        while self.tick_accumulator >= tick_dt {
            self.tick_accumulator -= tick_dt;

            let forward = (i32::from(self.pressed_keys.contains(&KeyCode::KeyW))
                - i32::from(self.pressed_keys.contains(&KeyCode::KeyS))) as f32;
            let strafe = (i32::from(self.pressed_keys.contains(&KeyCode::KeyA))
                - i32::from(self.pressed_keys.contains(&KeyCode::KeyD))) as f32;

            let input = PlayerInput {
                forward,
                strafe,
                jump: self.pressed_keys.contains(&KeyCode::Space),
                sprint: self.pressed_keys.contains(&KeyCode::ControlLeft),
                sneak: self.pressed_keys.contains(&KeyCode::ShiftLeft),
                yaw: self.player.yaw,
                pitch: self.player.pitch,
            };

            self.player.tick(input, &self.world, reg);

            if let Some(sess) = &self.session {
                sess.send_position(PlayerPositionAndRotationPacket {
                    x: self.player.x,
                    y: self.player.y,
                    z: self.player.z,
                    yaw: self.player.yaw,
                    pitch: self.player.pitch,
                    on_ground: self.player.on_ground,
                });
            }
        }
    }

    fn rebuild_dirty_meshes(&mut self) {
        if self.dirty_sections.is_empty() {
            return;
        }
        // Cap per-frame uploads so Intel HD 3000 maintains smooth frame pacing
        let batch: Vec<(ChunkPos, usize)> = self.dirty_sections.iter().take(16).copied().collect();
        for key in &batch {
            self.dirty_sections.remove(key);
        }

        let reg = Registry::global();
        let meshes = mesh_sections_parallel(&batch, &self.world, reg, &self.atlas);
        if let Some(gpu) = &mut self.gpu {
            for mesh in &meshes {
                gpu.world_renderer.upload_section_mesh(&gpu.device, mesh);
            }
        }
    }

    fn render_frame(&mut self) {
        let now = Instant::now();
        let dt = now.saturating_duration_since(self.last_frame);
        self.last_frame = now;
        let inst_fps = if dt.as_secs_f32() > 0.0 {
            1.0 / dt.as_secs_f32()
        } else {
            60.0
        };
        self.fps_smooth = self.fps_smooth * 0.9 + inst_fps * 0.1;

        self.poll_network_events();
        self.step_physics(dt);
        self.rebuild_dirty_meshes();

        let mut pending_action = LauncherAction::None;

        {
            let Some(gpu) = &mut self.gpu else {
                return;
            };

            let frame = match gpu.surface.get_current_texture() {
                Ok(f) => f,
                Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                    gpu.surface.configure(&gpu.device, &gpu.surface_config);
                    return;
                }
                Err(_) => return,
            };
            let view = frame
                .texture
                .create_view(&wgpu::TextureViewDescriptor::default());

            let mut encoder = gpu
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("horizon-frame-encoder"),
                });

            // 1. 3D World Render Pass (only when playing)
            if self.mode == AppMode::Playing {
                let eye = self.player.eye_position();
                let eye_vec = Vec3::new(eye[0] as f32, eye[1] as f32, eye[2] as f32);
                let look = trig::view_vector(self.player.yaw, self.player.pitch);
                let look_vec = Vec3::new(look[0] as f32, look[1] as f32, look[2] as f32);

                let aspect = gpu.surface_config.width as f32
                    / gpu.surface_config.height.max(1) as f32;
                let view_mat = Mat4::look_to_rh(eye_vec, look_vec, Vec3::Y);
                let proj_mat =
                    Mat4::perspective_rh(self.config.fov.to_radians(), aspect, 0.05, 512.0);
                let vp = proj_mat * view_mat;

                let stats = gpu.world_renderer.render_world(
                    &mut encoder,
                    &gpu.queue,
                    &view,
                    vp,
                    eye_vec,
                    self.config.render_distance,
                );

                self.hud.fps = self.fps_smooth;
                self.hud.player_pos = [self.player.x, self.player.y, self.player.z];
                self.hud.yaw = self.player.yaw;
                self.hud.pitch = self.player.pitch;
                self.hud.loaded_chunks = self.world.chunk_count();
                self.hud.rendered_sections = stats.rendered_sections;
                self.hud.culled_sections = stats.culled_sections;
                self.hud.gpu_backend = gpu.world_renderer.adapter_info.clone();
            }

            // 2. 2D egui Pass (Launcher UI or In-Game HUD)
            let raw_input = gpu.egui_state.take_egui_input(&gpu.window);
            let adapter_info = gpu.world_renderer.adapter_info.clone();
            let mode = self.mode;
            let hud_snapshot = self.hud.clone();
            let config = &mut self.config;
            let ui_state = &mut self.ui_state;

            let full_output = gpu.egui_ctx.run(raw_input, |ctx| match mode {
                AppMode::Launcher => {
                    pending_action = draw_launcher_ui(ctx, config, ui_state, &adapter_info);
                }
                AppMode::Playing => {
                    draw_hud(ctx, &hud_snapshot);
                }
            });

            gpu.egui_state
                .handle_platform_output(&gpu.window, full_output.platform_output);
            let tris = gpu
                .egui_ctx
                .tessellate(full_output.shapes, full_output.pixels_per_point);

            for (id, delta) in &full_output.textures_delta.set {
                gpu.egui_renderer
                    .update_texture(&gpu.device, &gpu.queue, *id, delta);
            }

            let screen_desc = egui_wgpu::ScreenDescriptor {
                size_in_pixels: [gpu.surface_config.width, gpu.surface_config.height],
                pixels_per_point: full_output.pixels_per_point,
            };
            gpu.egui_renderer.update_buffers(
                &gpu.device,
                &gpu.queue,
                &mut encoder,
                &tris,
                &screen_desc,
            );

            {
                let load_op = if self.mode == AppMode::Launcher {
                    wgpu::LoadOp::Clear(wgpu::Color {
                        r: 0.08,
                        g: 0.09,
                        b: 0.11,
                        a: 1.0,
                    })
                } else {
                    wgpu::LoadOp::Load
                };
                let mut rpass = encoder
                    .begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: Some("horizon-egui-pass"),
                        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                            view: &view,
                            resolve_target: None,
                            ops: wgpu::Operations {
                                load: load_op,
                                store: wgpu::StoreOp::Store,
                            },
                        })],
                        depth_stencil_attachment: None,
                        timestamp_writes: None,
                        occlusion_query_set: None,
                    })
                    .forget_lifetime();

                gpu.egui_renderer.render(&mut rpass, &tris, &screen_desc);
            }

            for id in &full_output.textures_delta.free {
                gpu.egui_renderer.free_texture(id);
            }

            gpu.queue.submit(std::iter::once(encoder.finish()));
            frame.present();
        }

        match pending_action {
            LauncherAction::None => {}
            LauncherAction::ConnectSelectedServer => self.connect_selected_server(),
            LauncherAction::EnterLocalSandbox => self.start_local_sandbox(),
            LauncherAction::ReloadResourcePack => self.reload_resource_pack(),
        }
    }
}

impl ApplicationHandler for HorizonApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.gpu.is_some() {
            return;
        }

        let attrs = Window::default_attributes()
            .with_title("Horizon 1.16.5")
            .with_inner_size(LogicalSize::new(1280.0, 720.0));
        let window = Arc::new(
            event_loop
                .create_window(attrs)
                .expect("failed to create native window"),
        );

        let instance = WorldRenderer::create_legacy_instance();
        let surface = instance
            .create_surface(window.clone())
            .expect("failed to create wgpu surface");

        let (adapter, device, queue) =
            pollster::block_on(WorldRenderer::request_legacy_device(&instance, Some(&surface)))
                .expect("failed to initialize GL/DX12 GPU adapter");

        let size = window.inner_size();
        let surface_config = surface
            .get_default_config(&adapter, size.width.max(1), size.height.max(1))
            .expect("surface unsupported by adapter");
        surface.configure(&device, &surface_config);

        let world_renderer = WorldRenderer::new(
            &adapter,
            &device,
            &queue,
            surface_config.format,
            surface_config.width,
            surface_config.height,
            &self.atlas,
        );

        let egui_ctx = egui::Context::default();
        let egui_state = egui_winit::State::new(
            egui_ctx.clone(),
            egui::ViewportId::ROOT,
            window.as_ref(),
            Some(window.scale_factor() as f32),
            None,
            None,
        );
        let egui_renderer =
            egui_wgpu::Renderer::new(&device, surface_config.format, None, 1, false);

        self.gpu = Some(GpuContext {
            window,
            surface,
            surface_config,
            device,
            queue,
            world_renderer,
            egui_ctx,
            egui_state,
            egui_renderer,
        });
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        if let Some(gpu) = &mut self.gpu {
            let resp = gpu.egui_state.on_window_event(&gpu.window, &event);
            if resp.consumed && self.mode == AppMode::Launcher {
                return;
            }
        }

        match event {
            WindowEvent::CloseRequested => {
                self.disconnect_session();
                self.config.save();
                event_loop.exit();
            }
            WindowEvent::Resized(new_size) => {
                if let Some(gpu) = &mut self.gpu {
                    if new_size.width > 0 && new_size.height > 0 {
                        gpu.surface_config.width = new_size.width;
                        gpu.surface_config.height = new_size.height;
                        gpu.surface.configure(&gpu.device, &gpu.surface_config);
                        gpu.world_renderer
                            .resize(&gpu.device, new_size.width, new_size.height);
                    }
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if let PhysicalKey::Code(code) = event.physical_key {
                    let pressed = event.state == ElementState::Pressed;
                    if pressed {
                        self.pressed_keys.insert(code);
                        if self.mode == AppMode::Playing {
                            match code {
                                KeyCode::F3 => {
                                    self.hud.show_f3_debug = !self.hud.show_f3_debug;
                                }
                                KeyCode::Escape => {
                                    self.disconnect_session();
                                    self.mode = AppMode::Launcher;
                                    self.set_cursor_lock(false);
                                }
                                KeyCode::Digit1 => self.hud.selected_slot = 0,
                                KeyCode::Digit2 => self.hud.selected_slot = 1,
                                KeyCode::Digit3 => self.hud.selected_slot = 2,
                                KeyCode::Digit4 => self.hud.selected_slot = 3,
                                KeyCode::Digit5 => self.hud.selected_slot = 4,
                                KeyCode::Digit6 => self.hud.selected_slot = 5,
                                KeyCode::Digit7 => self.hud.selected_slot = 6,
                                KeyCode::Digit8 => self.hud.selected_slot = 7,
                                KeyCode::Digit9 => self.hud.selected_slot = 8,
                                _ => {}
                            }
                        }
                    } else {
                        self.pressed_keys.remove(&code);
                    }
                }
            }
            WindowEvent::RedrawRequested => {
                self.render_frame();
            }
            _ => {}
        }
    }

    fn device_event(
        &mut self,
        _event_loop: &ActiveEventLoop,
        _device_id: DeviceId,
        event: DeviceEvent,
    ) {
        if self.mode == AppMode::Playing && self.cursor_locked {
            if let DeviceEvent::MouseMotion { delta: (dx, dy) } = event {
                let sensitivity = 0.15_f32;
                self.player.yaw = (self.player.yaw + (dx as f32) * sensitivity) % 360.0;
                self.player.pitch =
                    (self.player.pitch + (dy as f32) * sensitivity).clamp(-90.0, 90.0);
            }
        }
    }

    fn about_to_wait(&mut self, _event_loop: &ActiveEventLoop) {
        if let Some(gpu) = &self.gpu {
            gpu.window.request_redraw();
        }
    }
}

fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    let event_loop = EventLoop::new().expect("failed to create event loop");
    let mut app = HorizonApp::new();
    event_loop.run_app(&mut app).expect("event loop error");
}
