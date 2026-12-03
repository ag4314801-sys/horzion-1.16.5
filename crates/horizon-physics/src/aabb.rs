/// Axis-aligned bounding box in double-precision world coordinates (matching vanilla `AxisAlignedBB`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Aabb {
    pub min_x: f64,
    pub min_y: f64,
    pub min_z: f64,
    pub max_x: f64,
    pub max_y: f64,
    pub max_z: f64,
}

impl Aabb {
    pub const EPSILON: f64 = 1.0e-7;

    #[inline]
    pub const fn new(
        min_x: f64,
        min_y: f64,
        min_z: f64,
        max_x: f64,
        max_y: f64,
        max_z: f64,
    ) -> Self {
        Self {
            min_x,
            min_y,
            min_z,
            max_x,
            max_y,
            max_z,
        }
    }

    /// Constructs a centered entity AABB from foot position `(x, y, z)`, width, and height.
    #[inline]
    pub fn from_entity_feet(x: f64, y: f64, z: f64, width: f64, height: f64) -> Self {
        let half = width * 0.5;
        Self::new(x - half, y, z - half, x + half, y + height, z + half)
    }

    #[inline]
    pub fn offset(self, dx: f64, dy: f64, dz: f64) -> Self {
        Self::new(
            self.min_x + dx,
            self.min_y + dy,
            self.min_z + dz,
            self.max_x + dx,
            self.max_y + dy,
            self.max_z + dz,
        )
    }

    #[inline]
    pub fn expand_towards(self, dx: f64, dy: f64, dz: f64) -> Self {
        let mut b = self;
        if dx < 0.0 {
            b.min_x += dx;
        } else if dx > 0.0 {
            b.max_x += dx;
        }
        if dy < 0.0 {
            b.min_y += dy;
        } else if dy > 0.0 {
            b.max_y += dy;
        }
        if dz < 0.0 {
            b.min_z += dz;
        } else if dz > 0.0 {
            b.max_z += dz;
        }
        b
    }

    #[inline]
    pub fn inflate(self, amount: f64) -> Self {
        Self::new(
            self.min_x - amount,
            self.min_y - amount,
            self.min_z - amount,
            self.max_x + amount,
            self.max_y + amount,
            self.max_z + amount,
        )
    }

    #[inline]
    pub fn intersects(&self, other: &Self) -> bool {
        self.min_x < other.max_x
            && self.max_x > other.min_x
            && self.min_y < other.max_y
            && self.max_y > other.min_y
            && self.min_z < other.max_z
            && self.max_z > other.min_z
    }

    /// Clips movement `dy` of `moving` against static obstacle `self` along Y.
    #[inline]
    pub fn clip_y(&self, moving: &Self, mut dy: f64) -> f64 {
        if moving.max_x <= self.min_x + Self::EPSILON
            || moving.min_x >= self.max_x - Self::EPSILON
            || moving.max_z <= self.min_z + Self::EPSILON
            || moving.min_z >= self.max_z - Self::EPSILON
        {
            return dy;
        }
        if dy > 0.0 && moving.max_y <= self.min_y + Self::EPSILON {
            let diff = self.min_y - moving.max_y;
            if diff < dy {
                dy = diff;
            }
        } else if dy < 0.0 && moving.min_y >= self.max_y - Self::EPSILON {
            let diff = self.max_y - moving.min_y;
            if diff > dy {
                dy = diff;
            }
        }
        dy
    }

    /// Clips movement `dx` of `moving` against static obstacle `self` along X.
    #[inline]
    pub fn clip_x(&self, moving: &Self, mut dx: f64) -> f64 {
        if moving.max_y <= self.min_y + Self::EPSILON
            || moving.min_y >= self.max_y - Self::EPSILON
            || moving.max_z <= self.min_z + Self::EPSILON
            || moving.min_z >= self.max_z - Self::EPSILON
        {
            return dx;
        }
        if dx > 0.0 && moving.max_x <= self.min_x + Self::EPSILON {
            let diff = self.min_x - moving.max_x;
            if diff < dx {
                dx = diff;
            }
        } else if dx < 0.0 && moving.min_x >= self.max_x - Self::EPSILON {
            let diff = self.max_x - moving.min_x;
            if diff > dx {
                dx = diff;
            }
        }
        dx
    }

    /// Clips movement `dz` of `moving` against static obstacle `self` along Z.
    #[inline]
    pub fn clip_z(&self, moving: &Self, mut dz: f64) -> f64 {
        if moving.max_x <= self.min_x + Self::EPSILON
            || moving.min_x >= self.max_x - Self::EPSILON
            || moving.max_y <= self.min_y + Self::EPSILON
            || moving.min_y >= self.max_y - Self::EPSILON
        {
            return dz;
        }
        if dz > 0.0 && moving.max_z <= self.min_z + Self::EPSILON {
            let diff = self.min_z - moving.max_z;
            if diff < dz {
                dz = diff;
            }
        } else if dz < 0.0 && moving.min_z >= self.max_z - Self::EPSILON {
            let diff = self.max_z - moving.min_z;
            if diff > dz {
                dz = diff;
            }
        }
        dz
    }

    /// Ray-AABB slab intersection returning entry distance `t` in `[0.0, max_dist]`.
    pub fn raycast(&self, origin: [f64; 3], dir: [f64; 3], max_dist: f64) -> Option<f64> {
        let mut tmin = 0.0_f64;
        let mut tmax = max_dist;

        let mins = [self.min_x, self.min_y, self.min_z];
        let maxs = [self.max_x, self.max_y, self.max_z];

        for axis in 0..3 {
            if dir[axis].abs() < 1.0e-12 {
                if origin[axis] < mins[axis] || origin[axis] > maxs[axis] {
                    return None;
                }
            } else {
                let inv = 1.0 / dir[axis];
                let mut t1 = (mins[axis] - origin[axis]) * inv;
                let mut t2 = (maxs[axis] - origin[axis]) * inv;
                if t1 > t2 {
                    std::mem::swap(&mut t1, &mut t2);
                }
                tmin = tmin.max(t1);
                tmax = tmax.min(t2);
                if tmin > tmax {
                    return None;
                }
            }
        }

        Some(tmin)
    }
}
