//! The 16 colors of wool and beds, and how to make them.

use crate::{Block, Recipe};

pub struct Color {
    /// What gives it. Brown only comes from sheep.
    pub dye: Option<Block>,
    pub wool: Block,
    pub bed: Block,
    pub light: [u8; 3],
}

const fn color(dye: Option<Block>, wool: Block, bed: Block, light: [u8; 3]) -> Color {
    Color {
        dye,
        wool,
        bed,
        light,
    }
}

pub const COLORS: [Color; 16] = {
    use Block::*;
    [
        color(Some(BoneMeal), Wool, WhiteBed, [236, 234, 228]),
        color(Some(OrangeDye), OrangeWool, OrangeBed, [222, 136, 66]),
        color(Some(MagentaDye), MagentaWool, MagentaBed, [184, 92, 172]),
        color(
            Some(LightBlueDye),
            LightBlueWool,
            LightBlueBed,
            [120, 172, 210],
        ),
        color(Some(YellowDye), YellowWool, YellowBed, [230, 198, 88]),
        color(Some(LimeDye), LimeWool, LimeBed, [136, 182, 72]),
        color(Some(PinkDye), PinkWool, PinkBed, [226, 152, 170]),
        color(Some(GrayDye), GrayWool, GrayBed, [88, 92, 98]),
        color(
            Some(LightGrayDye),
            LightGrayWool,
            LightGrayBed,
            [164, 164, 160],
        ),
        color(Some(CyanDye), CyanWool, CyanBed, [62, 136, 146]),
        color(Some(PurpleDye), PurpleWool, PurpleBed, [128, 76, 160]),
        color(Some(Lapis), BlueWool, BlueBed, [72, 84, 158]),
        color(None, BrownWool, BrownBed, [126, 88, 60]),
        color(Some(GreenDye), GreenWool, GreenBed, [96, 118, 54]),
        color(Some(RedDye), RedWool, Bed, [172, 70, 66]),
        color(Some(InkSac), BlackWool, BlackBed, [46, 46, 52]),
    ]
};

/// Two dyes make two of another.
const MIXES: [(Block, Block, Block); 9] = {
    use Block::*;
    [
        (RedDye, YellowDye, OrangeDye),
        (PurpleDye, PinkDye, MagentaDye),
        (Lapis, BoneMeal, LightBlueDye),
        (GreenDye, BoneMeal, LimeDye),
        (RedDye, BoneMeal, PinkDye),
        (InkSac, BoneMeal, GrayDye),
        (GrayDye, BoneMeal, LightGrayDye),
        (Lapis, GreenDye, CyanDye),
        (Lapis, RedDye, PurpleDye),
    ]
};

impl Block {
    pub fn is_wool(self) -> bool {
        let dyed = Self::OrangeWool as u16..=Self::BlackWool as u16;
        self == Self::Wool || dyed.contains(&(self as u16))
    }

    /// In pockets, or one of its halves.
    pub fn is_bed(self) -> bool {
        let dyed = Self::WhiteBed as u16..=Self::BlackBed as u16;
        let base = self.base();
        base == Self::Bed || dyed.contains(&(base as u16))
    }

    /// Of a half of a bed that isn't red: the bed.
    pub(crate) fn dyed_bed(self) -> Option<Self> {
        let place = (self as u16).checked_sub(Self::WhiteBedFoot as u16)?;
        let last = Self::BlackBedHeadWest as u16 - Self::WhiteBedFoot as u16;
        (place <= last).then(|| Self::ALL[(Self::WhiteBed as u16 + place / 8) as usize])
    }

    /// Its foot and its head, facing +z.
    pub fn bed_halves(self) -> Option<(Self, Self)> {
        if self == Self::Bed {
            return Some((Self::BedFoot, Self::BedHead));
        }
        if !self.is_bed() || self != self.base() {
            return None;
        }
        let foot = Self::WhiteBedFoot as usize + (self as usize - Self::WhiteBed as usize) * 8;
        Some((Self::ALL[foot], Self::ALL[foot + 4]))
    }

    /// Of wool and beds: its place in `COLORS`.
    pub fn color(self) -> Option<usize> {
        let base = self.base();
        COLORS.iter().position(|c| c.wool == base || c.bed == base)
    }

    /// The color that it gives to other things.
    pub fn dyes(self) -> Option<usize> {
        COLORS.iter().position(|c| c.dye == Some(self))
    }
}

/// What a grid of 3 x 3 makes, and how many.
pub fn crafted(grid: &[Block; 9]) -> Option<(Block, u32)> {
    let shaped = || Recipe::find(grid).map(|recipe| (recipe.makes, recipe.count));
    let things: Vec<Block> = grid.iter().copied().filter(|b| *b != Block::Air).collect();
    let made = match things[..] {
        [Block::RedFlower] => Some((Block::RedDye, 1)),
        [Block::YellowFlower] => Some((Block::YellowDye, 1)),
        [Block::BlueFlower] => Some((Block::LightBlueDye, 1)),
        [a, b] => dyed(a, b).or_else(|| dyed(b, a)),
        [_, _, _, _, _, _] => bed(grid),
        _ => None,
    };
    made.or_else(shaped)
}

fn dyed(dye: Block, thing: Block) -> Option<(Block, u32)> {
    let mix = MIXES.iter().find(|(a, b, _)| (*a, *b) == (dye, thing));
    if let Some((.., mixed)) = mix {
        return Some((*mixed, 2));
    }
    let color = &COLORS[dye.dyes()?];
    let after = match thing {
        _ if thing.is_wool() => color.wool,
        _ if thing.is_bed() => color.bed,
        _ => return None,
    };
    (after != thing).then_some((after, 1))
}

/// Three pieces of the same wool above three planks.
fn bed(grid: &[Block; 9]) -> Option<(Block, u32)> {
    let top = grid.iter().position(|block| *block != Block::Air)? / 3 * 3;
    let (wool, planks) = (grid.get(top..top + 3)?, grid.get(top + 3..top + 6)?);
    let is_bed = wool[0].is_wool()
        && wool.iter().all(|block| *block == wool[0])
        && planks.iter().all(|block| *block == Block::Planks);
    is_bed.then(|| (COLORS[wool[0].color().unwrap_or(0)].bed, 1))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::FACINGS;
    use Block::*;

    fn two(a: Block, b: Block) -> Option<(Block, u32)> {
        // In any place and order.
        let one = crafted(&[a, Air, Air, Air, b, Air, Air, Air, Air]);
        assert_eq!(one, crafted(&[Air, b, a, Air, Air, Air, Air, Air, Air]));
        one
    }

    #[test]
    fn every_color_can_be_made() {
        let mut have = vec![BoneMeal, Lapis, InkSac];
        have.extend(Cactus.smelts_to());
        for flower in [RedFlower, YellowFlower, BlueFlower] {
            let made = crafted(&[Air, Air, Air, Air, flower, Air, Air, Air, Air]);
            have.push(made.unwrap().0);
        }
        for _ in 0..3 {
            for (a, b, mixed) in MIXES {
                if have.contains(&a) && have.contains(&b) {
                    assert_eq!(two(a, b), Some((mixed, 2)));
                    have.push(mixed);
                }
            }
        }
        for (i, color) in COLORS.iter().enumerate() {
            let Some(dye) = color.dye else {
                continue;
            };
            assert!(have.contains(&dye), "{dye:?}");
            assert_eq!(dye.dyes(), Some(i));
            let before = &COLORS[(i + 1) % COLORS.len()];
            assert_eq!(two(dye, before.wool), Some((color.wool, 1)));
            assert_eq!(two(dye, before.bed), Some((color.bed, 1)));
            assert_eq!(two(dye, color.wool), None);
        }
        assert_eq!(two(RedDye, Stone), None);
    }

    #[test]
    fn beds_have_the_color_of_their_wool() {
        for (i, color) in COLORS.iter().enumerate() {
            let (w, p, o) = (color.wool, Planks, Air);
            assert!(w.is_wool() && !w.is_bed() && w.is_opaque());
            assert_eq!(w.color(), Some(i));
            for grid in [[w, w, w, p, p, p, o, o, o], [o, o, o, w, w, w, p, p, p]] {
                assert_eq!(crafted(&grid), Some((color.bed, 1)));
            }
            let (foot, head) = color.bed.bed_halves().unwrap();
            for side in FACINGS {
                let (foot, head) = (foot.facing_to(side), head.facing_to(side));
                assert_eq!((foot.facing(), head.facing()), (side, side));
                assert_eq!((foot.base(), head.base()), (color.bed, color.bed));
                assert_eq!(foot.other_half(), Some(side));
                assert_eq!(head.other_half(), Some(-side));
                assert!(foot.is_bed() && head.is_model() && foot.color() == Some(i));
            }
        }
        let other = crafted(&[Wool, Wool, RedWool, Planks, Planks, Planks, Air, Air, Air]);
        assert_eq!(other, None);
        assert_eq!(crafted(&[Wool; 9]), None);
    }
}
