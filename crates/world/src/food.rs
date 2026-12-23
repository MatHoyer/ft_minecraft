use crate::Block;

/// What eating something gives.
pub struct Food {
    /// Out of 20.
    pub points: u8,
    /// Keeps hunger away for longer.
    pub reserve: f32,
}

impl Block {
    /// Even without being hungry.
    pub fn is_always_eaten(self) -> bool {
        self == Self::ChorusFruit || self.is_drink()
    }

    /// By holding the button.
    pub fn is_swallowed(self) -> bool {
        self.is_drink() || self.food().is_some()
    }

    /// None if it can't be eaten. The numbers are those of Minecraft.
    pub fn food(self) -> Option<Food> {
        use Block::*;
        let (points, reserve) = match self {
            RawMutton | RawChicken => (2, 1.2),
            RawFish => (2, 0.4),
            CookedFish => (5, 6.0),
            RawBeef | RawPork => (3, 1.8),
            CookedMutton => (6, 9.6),
            CookedChicken => (6, 7.2),
            CookedBeef | CookedPork => (8, 12.8),
            RottenFlesh => (4, 0.8),
            Bread => (5, 6.0),
            Carrot => (3, 3.6),
            Apple | ChorusFruit => (4, 2.4),
            GoldenCarrot => (6, 14.4),
            MelonSlice => (2, 1.2),
            SpiderEye => (2, 3.2),
            _ => return None,
        };
        Some(Food { points, reserve })
    }
}
