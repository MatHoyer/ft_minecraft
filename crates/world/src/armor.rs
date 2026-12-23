//! What protects us.

use crate::Block;

/// Points of each piece, from head to feet. Those of Minecraft.
const POINTS: [[u8; 4]; 4] = [
    [1, 3, 2, 1], // Leather
    [2, 6, 5, 2], // Iron
    [2, 5, 3, 1], // Gold
    [3, 8, 6, 3], // Diamond
];

impl Block {
    /// Its material, then where it goes, both from 0 to 3.
    pub fn armor(self) -> Option<(usize, usize)> {
        let number = (self as usize).checked_sub(Self::LeatherHelmet as usize)?;
        (number < 16).then_some((number / 4, number % 4))
    }

    pub fn protection(self) -> u8 {
        self.armor()
            .map_or(0, |(material, place)| POINTS[material][place])
    }
}

/// What is left of some damage. Each point stops 4 %.
pub fn soften(damage: u8, points: u8) -> u8 {
    let part = 1.0 - points.min(20) as f32 * 0.04;
    (damage as f32 * part).round().max(1.0) as u8
}

/// What horses can wear.
pub const HORSE_ARMORS: [Block; 3] = [
    Block::IronHorseArmor,
    Block::GoldHorseArmor,
    Block::DiamondHorseArmor,
];

impl Block {
    /// Its place in `HORSE_ARMORS`, and how many points it gives, see `soften`.
    pub fn horse_armor(self) -> Option<(usize, u8)> {
        let place = HORSE_ARMORS.iter().position(|armor| *armor == self)?;
        Some((place, [5, 7, 11][place]))
    }
}

/// From falling this many blocks.
pub fn fall_damage(blocks: f32) -> u8 {
    (blocks - 3.0).ceil().clamp(0.0, 255.0) as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn better_armor_stops_more() {
        use Block::*;
        assert_eq!(LeatherHelmet.armor(), Some((0, 0)));
        assert_eq!(DiamondBoots.armor(), Some((3, 3)));
        assert_eq!(Gravel.armor(), None);
        let full: [u8; 4] = POINTS.map(|pieces| pieces.iter().sum());
        assert_eq!(full, [7, 15, 11, 20]);
        assert_eq!(full.map(|points| soften(10, points)), [7, 4, 6, 2]);
        assert_eq!(soften(1, 20), 1);
        let falls = [0.0, 3.0, 3.2, 10.0, f32::NAN].map(fall_damage);
        assert_eq!(falls, [0, 0, 1, 7, 0]);
    }
}
