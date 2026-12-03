/// 2048-byte nibble array storing 4096 4-bit light levels (0..=15) for a 16x16x16 section.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NibbleArray {
    data: Box<[u8; 2048]>,
}

impl NibbleArray {
    pub fn filled(level: u8) -> Self {
        let clamped = level & 0x0F;
        let byte = clamped | (clamped << 4);
        Self {
            data: Box::new([byte; 2048]),
        }
    }

    pub fn from_bytes(bytes: [u8; 2048]) -> Self {
        Self {
            data: Box::new(bytes),
        }
    }

    #[inline]
    pub fn index(x: usize, y: usize, z: usize) -> usize {
        ((y & 15) << 8) | ((z & 15) << 4) | (x & 15)
    }

    #[inline]
    pub fn get(&self, x: usize, y: usize, z: usize) -> u8 {
        let idx = Self::index(x, y, z);
        let byte = self.data[idx >> 1];
        if (idx & 1) == 0 {
            byte & 0x0F
        } else {
            (byte >> 4) & 0x0F
        }
    }

    #[inline]
    pub fn set(&mut self, x: usize, y: usize, z: usize, level: u8) {
        let idx = Self::index(x, y, z);
        let clamped = level & 0x0F;
        let slot = &mut self.data[idx >> 1];
        if (idx & 1) == 0 {
            *slot = (*slot & 0xF0) | clamped;
        } else {
            *slot = (*slot & 0x0F) | (clamped << 4);
        }
    }

    #[inline]
    pub fn as_bytes(&self) -> &[u8; 2048] {
        &self.data
    }
}
