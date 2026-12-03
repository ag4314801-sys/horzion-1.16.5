use std::sync::OnceLock;

/// Exact vanilla 1.16.5 `MathHelper` radians-per-degree constant (`PI / 180.0` as `f32`).
pub const DEG_TO_RAD: f32 = 0.017453292_f32;

/// Vanilla 1.16.5 `MathHelper` 65,536-entry `f32` sine lookup table scale factor.
const LUT_SCALE: f32 = 10430.378_f32;

static SIN_TABLE: OnceLock<Box<[f32; 65536]>> = OnceLock::new();

#[inline]
fn table() -> &'static [f32; 65536] {
    SIN_TABLE.get_or_init(|| {
        let mut arr = Box::new([0.0_f32; 65536]);
        for i in 0..65536 {
            arr[i] = ((i as f64) * std::f64::consts::PI * 2.0 / 65536.0).sin() as f32;
        }
        arr
    })
}

/// Exact replica of Minecraft 1.16.5 `MathHelper.sin(float)`.
#[inline]
pub fn sin(val: f32) -> f32 {
    let idx = ((val * LUT_SCALE) as i32 as u16) as usize;
    table()[idx]
}

/// Exact replica of Minecraft 1.16.5 `MathHelper.cos(float)`.
#[inline]
pub fn cos(val: f32) -> f32 {
    let idx = ((val * LUT_SCALE + 16384.0_f32) as i32 as u16) as usize;
    table()[idx]
}

/// Computes vanilla 1.16.5 `Entity.getViewVector(yaw, pitch)` using the 32-bit LUT.
#[inline]
pub fn view_vector(yaw_deg: f32, pitch_deg: f32) -> [f64; 3] {
    let f = pitch_deg * DEG_TO_RAD;
    let g = -yaw_deg * DEG_TO_RAD;
    let h = cos(g);
    let i = sin(g);
    let j = cos(f);
    let k = sin(f);
    [(i * j) as f64, (-k) as f64, (h * j) as f64]
}
