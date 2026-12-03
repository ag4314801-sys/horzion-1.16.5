use serde::{Deserialize, Serialize};

/// Minecraft: Java Edition 1.16.5 wire protocol version.
pub const PROTOCOL_VERSION: i32 = 754;

/// Minecraft: Java Edition 1.16.5 data version.
pub const DATA_VERSION: i32 = 2586;

/// Target vanilla version string.
pub const MC_VERSION: &str = "1.16.5";

macro_rules! define_id {
    ($name:ident, $doc:expr) => {
        #[doc = $doc]
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize)]
        #[repr(transparent)]
        pub struct $name(pub u16);

        impl $name {
            #[inline]
            pub const fn as_u16(self) -> u16 {
                self.0
            }

            #[inline]
            pub const fn as_usize(self) -> usize {
                self.0 as usize
            }

            #[inline]
            pub const fn as_i32(self) -> i32 {
                self.0 as i32
            }
        }
    };
}

define_id!(BlockId, "Protocol ID for a 1.16.5 block type (minecraft:block).");
define_id!(BlockStateId, "Global palette ID for a 1.16.5 blockstate (0..17111).");
define_id!(ItemId, "Protocol ID for a 1.16.5 item type (minecraft:item).");
define_id!(EntityTypeId, "Protocol ID for a 1.16.5 entity type (minecraft:entity_type).");
define_id!(BiomeId, "Protocol ID for a 1.16.5 biome (stored as i32 in 1024-int chunk biome arrays).");
define_id!(SoundEventId, "Protocol ID for a 1.16.5 sound event (minecraft:sound_event).");
