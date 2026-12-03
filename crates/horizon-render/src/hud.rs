use egui::{Align2, Color32, Context, FontId, Pos2, Rect, Rounding, Stroke, Vec2};

/// Live game HUD state updated every frame from the ECS / physics state.
#[derive(Debug, Clone)]
pub struct HudState {
    pub fps: f32,
    pub player_pos: [f64; 3],
    pub yaw: f32,
    pub pitch: f32,
    pub health: f32,       // 0.0..=20.0
    pub hunger: u8,        // 0..=20
    pub armor: u8,         // 0..=20
    pub selected_slot: u8, // 0..=8
    pub hotbar_labels: [String; 9],
    pub show_f3_debug: bool,
    pub loaded_chunks: usize,
    pub rendered_sections: usize,
    pub culled_sections: usize,
    pub gpu_backend: String,
}

impl Default for HudState {
    fn default() -> Self {
        Self {
            fps: 60.0,
            player_pos: [0.0, 64.0, 0.0],
            yaw: 0.0,
            pitch: 0.0,
            health: 20.0,
            hunger: 20,
            armor: 0,
            selected_slot: 0,
            hotbar_labels: std::array::from_fn(|_| String::new()),
            show_f3_debug: true,
            loaded_chunks: 0,
            rendered_sections: 0,
            culled_sections: 0,
            gpu_backend: "Unknown".to_owned(),
        }
    }
}

/// Draws the 2D Minecraft 1.16.5 HUD (crosshair, hotbar, health/hunger/armor, F3 debug overlay).
pub fn draw_hud(ctx: &Context, state: &HudState) {
    let screen = ctx.screen_rect();
    let painter = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Foreground,
        egui::Id::new("horizon_hud"),
    ));

    // 1. Center Crosshair
    let center = screen.center();
    let cross_len = 8.0_f32;
    let cross_stroke = Stroke::new(2.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 210));
    painter.line_segment(
        [
            Pos2::new(center.x - cross_len, center.y),
            Pos2::new(center.x + cross_len, center.y),
        ],
        cross_stroke,
    );
    painter.line_segment(
        [
            Pos2::new(center.x, center.y - cross_len),
            Pos2::new(center.x, center.y + cross_len),
        ],
        cross_stroke,
    );

    // 2. Bottom Hotbar (9 slots)
    let slot_size = 40.0_f32;
    let hotbar_w = slot_size * 9.0_f32;
    let hotbar_left = center.x - hotbar_w * 0.5_f32;
    let hotbar_top = screen.bottom() - slot_size - 12.0_f32;

    let bar_rect = Rect::from_min_size(
        Pos2::new(hotbar_left, hotbar_top),
        Vec2::new(hotbar_w, slot_size),
    );
    painter.rect_filled(
        bar_rect,
        Rounding::ZERO,
        Color32::from_rgba_unmultiplied(20, 20, 20, 185),
    );

    for i in 0..9u8 {
        let r = Rect::from_min_size(
            Pos2::new(hotbar_left + (i as f32) * slot_size, hotbar_top),
            Vec2::splat(slot_size),
        );
        let selected = i == state.selected_slot;
        painter.rect_stroke(
            r,
            Rounding::ZERO,
            Stroke::new(
                if selected { 2.5_f32 } else { 1.0_f32 },
                if selected {
                    Color32::WHITE
                } else {
                    Color32::from_gray(110)
                },
            ),
        );
        let label = &state.hotbar_labels[i as usize];
        if !label.is_empty() {
            painter.text(
                r.center(),
                Align2::CENTER_CENTER,
                label,
                FontId::monospace(10.0),
                Color32::WHITE,
            );
        }
    }

    // 3. Health, Armor, and Hunger Bars above the hotbar
    let bar_y = hotbar_top - 16.0_f32;
    let half_w = hotbar_w * 0.46_f32;

    let hp_frac = (state.health / 20.0_f32).clamp(0.0, 1.0);
    draw_status_bar(
        &painter,
        Rect::from_min_size(Pos2::new(hotbar_left, bar_y), Vec2::new(half_w, 10.0)),
        hp_frac,
        Color32::from_rgb(220, 45, 45),
        &format!("HP {:.0}/20", state.health),
    );

    if state.armor > 0 {
        let armor_frac = (state.armor as f32 / 20.0_f32).clamp(0.0, 1.0);
        draw_status_bar(
            &painter,
            Rect::from_min_size(
                Pos2::new(hotbar_left, bar_y - 14.0),
                Vec2::new(half_w, 10.0),
            ),
            armor_frac,
            Color32::from_rgb(175, 190, 210),
            &format!("ARM {}/20", state.armor),
        );
    }

    let hunger_frac = (state.hunger as f32 / 20.0_f32).clamp(0.0, 1.0);
    draw_status_bar(
        &painter,
        Rect::from_min_size(
            Pos2::new(hotbar_left + hotbar_w - half_w, bar_y),
            Vec2::new(half_w, 10.0),
        ),
        hunger_frac,
        Color32::from_rgb(200, 130, 50),
        &format!("FOOD {}/20", state.hunger),
    );

    // 4. F3 Debug Overlay (top-left)
    if state.show_f3_debug {
        let cx = (state.player_pos[0].floor() as i32) >> 4;
        let cz = (state.player_pos[2].floor() as i32) >> 4;
        let lines = [
            format!("Horizon 1.16.5 (Protocol 754) | {:.0} FPS", state.fps),
            format!(
                "XYZ: {:.3} / {:.5} / {:.3}",
                state.player_pos[0], state.player_pos[1], state.player_pos[2]
            ),
            format!(
                "Chunk: ({cx}, {cz}) | Facing: yaw {:.1} / pitch {:.1}",
                state.yaw, state.pitch
            ),
            format!(
                "Chunks: {} | Sections: {} rendered, {} culled",
                state.loaded_chunks, state.rendered_sections, state.culled_sections
            ),
            format!("GPU: {}", state.gpu_backend),
        ];

        let mut y = 10.0_f32;
        for line in lines {
            let text_pos = Pos2::new(10.0, y);
            painter.rect_filled(
                Rect::from_min_size(Pos2::new(6.0, y - 2.0), Vec2::new(420.0, 16.0)),
                Rounding::ZERO,
                Color32::from_rgba_unmultiplied(0, 0, 0, 130),
            );
            painter.text(
                text_pos,
                Align2::LEFT_TOP,
                line,
                FontId::monospace(12.0),
                Color32::WHITE,
            );
            y += 18.0_f32;
        }
    }
}

fn draw_status_bar(
    painter: &egui::Painter,
    rect: Rect,
    fraction: f32,
    fill: Color32,
    label: &str,
) {
    painter.rect_filled(
        rect,
        Rounding::ZERO,
        Color32::from_rgba_unmultiplied(15, 15, 15, 190),
    );
    let filled = Rect::from_min_size(rect.min, Vec2::new(rect.width() * fraction, rect.height()));
    painter.rect_filled(filled, Rounding::ZERO, fill);
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::monospace(9.0),
        Color32::WHITE,
    );
}
