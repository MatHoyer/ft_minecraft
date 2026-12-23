use crate::Block;

pub const SLICE_OF_CAKE: Food = Food {
    points: 2,
    reserve: 0.4,
};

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
        matches!(
            self,
            Self::ChorusFruit | Self::GoldenApple | Self::MilkBucket | Self::HoneyBottle
        ) || self.is_drink()
    }

    /// By holding the button.
    pub fn is_swallowed(self) -> bool {
        self.is_drink() || self == Self::MilkBucket || self.food().is_some()
    }

    /// A cake without one of its 7 slices. Air after the last one.
    pub fn bitten(self) -> Option<Self> {
        let slices = Self::Cake as u16..=Self::EatenCake6 as u16;
        slices.contains(&(self as u16)).then(|| {
            let next = Self::from_number(self as u16 + 1);
            next.filter(|_| self != Self::EatenCake6)
                .unwrap_or(Self::Air)
        })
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
            Cookie => (2, 0.4),
            Carrot => (3, 3.6),
            Apple | ChorusFruit => (4, 2.4),
            GoldenApple => (4, 9.6),
            GoldenCarrot => (6, 14.4),
            MelonSlice => (2, 1.2),
            SweetBerries => (2, 0.4),
            HoneyBottle => (6, 1.2),
            SpiderEye => (2, 3.2),
            _ => return None,
        };
        Some(Food { points, reserve })
    }
}
