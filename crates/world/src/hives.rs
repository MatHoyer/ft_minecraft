//! Where bees live, and what they make.

use crate::Block;

/// Empty, and full of honey.
const HIVES: [(Block, Block); 2] = [
    (Block::BeeNest, Block::FullBeeNest),
    (Block::Beehive, Block::FullBeehive),
];

impl Block {
    /// The same one, full or empty. None if it isn't one.
    pub fn with_honey(self, is_full: bool) -> Option<Self> {
        let base = self.base();
        let (empty, full) = HIVES
            .into_iter()
            .find(|(empty, full)| [*empty, *full].contains(&base))?;
        Some(if is_full { full } else { empty }.facing_to(self.facing()))
    }

    pub fn is_hive(self) -> bool {
        self.with_honey(true).is_some()
    }

    pub fn has_honey(self) -> bool {
        self.with_honey(true) == Some(self)
    }

    /// Bees like it.
    pub fn is_flower(self) -> bool {
        matches!(
            self,
            Self::RedFlower | Self::YellowFlower | Self::BlueFlower
        )
    }
}

#[cfg(test)]
mod tests {
    use crate::{Block::*, FACINGS};

    #[test]
    fn hives_are_filled_and_emptied() {
        for facing in FACINGS {
            let hive = Beehive.facing_to(facing);
            let full = hive.with_honey(true).unwrap();
            assert_eq!((full.base(), full.facing()), (FullBeehive, facing));
            assert!(full.has_honey() && full.is_hive() && !hive.has_honey());
            assert_eq!(full.with_honey(false), Some(hive));
            assert_eq!((full.drop(), hive.drop()), (Beehive, Beehive));
        }
        assert_eq!((BeeNest.drop(), Stone.with_honey(true)), (Air, None));
        assert!(!FullBeeNest.is_offered() && BeeNest.is_offered());
        assert!(!Stone.has_honey() && RedFlower.is_flower());
    }
}
