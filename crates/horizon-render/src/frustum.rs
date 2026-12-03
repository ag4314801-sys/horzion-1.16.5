use glam::{Mat4, Vec3, Vec4};

/// CPU-side view frustum extracted from a `view_proj` matrix (zero GPU compute required).
#[derive(Debug, Clone, Copy)]
pub struct Frustum {
    /// Six normalized inward-facing planes `(a, b, c, d)` where `ax + by + cz + d >= 0` is inside.
    planes: [Vec4; 6],
}

impl Frustum {
    /// Extracts Left, Right, Bottom, Top, Near, Far planes via Gribb-Hartmann method.
    pub fn from_view_proj(vp: Mat4) -> Self {
        let r0 = vp.row(0);
        let r1 = vp.row(1);
        let r2 = vp.row(2);
        let r3 = vp.row(3);

        let raw = [
            r3 + r0, // Left
            r3 - r0, // Right
            r3 + r1, // Bottom
            r3 - r1, // Top
            r2,      // Near (wgpu [0, 1] depth range)
            r3 - r2, // Far
        ];

        let mut planes = [Vec4::ZERO; 6];
        for (i, p) in raw.into_iter().enumerate() {
            let len = Vec3::new(p.x, p.y, p.z).length();
            planes[i] = if len > 1.0e-6 { p / len } else { p };
        }
        Self { planes }
    }

    /// Returns `true` if the AABB `[min, max]` intersects or lies inside the frustum.
    #[inline]
    pub fn intersects_aabb(&self, min: Vec3, max: Vec3) -> bool {
        for p in &self.planes {
            let px = if p.x >= 0.0 { max.x } else { min.x };
            let py = if p.y >= 0.0 { max.y } else { min.y };
            let pz = if p.z >= 0.0 { max.z } else { min.z };
            if p.x * px + p.y * py + p.z * pz + p.w < 0.0 {
                return false;
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cpu_frustum_culls_behind_camera_and_keeps_in_front() {
        let view = Mat4::look_at_rh(Vec3::ZERO, Vec3::new(0.0, 0.0, -1.0), Vec3::Y);
        let proj = Mat4::perspective_rh(70.0_f32.to_radians(), 16.0 / 9.0, 0.1, 256.0);
        let frustum = Frustum::from_view_proj(proj * view);

        // Box directly ahead at Z = -32..-16
        assert!(frustum.intersects_aabb(Vec3::new(-8.0, -8.0, -32.0), Vec3::new(8.0, 8.0, -16.0)));
        // Box behind camera at Z = +16..+32
        assert!(!frustum.intersects_aabb(Vec3::new(-8.0, -8.0, 16.0), Vec3::new(8.0, 8.0, 32.0)));
    }
}
