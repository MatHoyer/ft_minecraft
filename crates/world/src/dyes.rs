//! The 16 colors of wool, carpets and beds, and how to make them.

use crate::{Block, Recipe};

pub struct Color {
    /// What gives it. Brown only comes from sheep.
    pub dye: Option<Block>,
    pub wool: Block,
    pub carpet: Block,
    pub bed: Block,
    pub light: [u8; 3],
}

const fn color(
    dye: Option<Block>,
    wool: Block,
    carpet: Block,
    bed: Block,
    light: [u8; 3],
) -> Color {
    Color {
        dye,
        wool,
        carpet,
        bed,
        light,
    }
}

pub const COLORS: [Color; 16] = {
    use Block::*;
    [
        color(Some(BoneMeal), Wool, WhiteCarpet, WhiteBed, [236, 234, 228]),
        color(
            Some(OrangeDye),
            OrangeWool,
            OrangeCarpet,
            OrangeBed,
            [222, 136, 66],
        ),
        color(
            Some(MagentaDye),
            MagentaWool,
            MagentaCarpet,
            MagentaBed,
            [184, 92, 172],
        ),
        color(
            Some(LightBlueDye),
            LightBlueWool,
            LightBlueCarpet,
            LightBlueBed,
            [120, 172, 210],
        ),
        color(
            Some(YellowDye),
            YellowWool,
            YellowCarpet,
            YellowBed,
            [230, 198, 88],
        ),
        color(Some(LimeDye), LimeWool, LimeCarpet, LimeBed, [136, 182, 72]),
        color(
            Some(PinkDye),
            PinkWool,
            PinkCarpet,
            PinkBed,
            [226, 152, 170],
        ),
        color(Some(GrayDye), GrayWool, GrayCarpet, GrayBed, [88, 92, 98]),
        color(
            Some(LightGrayDye),
            LightGrayWool,
            LightGrayCarpet,
            LightGrayBed,
            [164, 164, 160],
        ),
        color(Some(CyanDye), CyanWool, CyanCarpet, CyanBed, [62, 136, 146]),
        color(
            Some(PurpleDye),
            PurpleWool,
            PurpleCarpet,
            PurpleBed,
            [128, 76, 160],
        ),
        color(Some(Lapis), BlueWool, BlueCarpet, BlueBed, [72, 84, 158]),
        color(
            Some(CocoaBeans),
            BrownWool,
            BrownCarpet,
            BrownBed,
            [126, 88, 60],
        ),
        color(
            Some(GreenDye),
            GreenWool,
            GreenCarpet,
            GreenBed,
            [96, 118, 54],
        ),
        color(Some(RedDye), RedWool, RedCarpet, Bed, [172, 70, 66]),
        color(Some(InkSac), BlackWool, BlackCarpet, BlackBed, [46, 46, 52]),
    ]
};

/// What else can have the 16 colors.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Dyed {
    Terracotta,
    /// Falls, and becomes concrete in water.
    Powder,
    Concrete,
    Glass,
    Pane,
}

impl Dyed {
    /// The first color of each.
    const ALL: [(Self, Block); 5] = [
        (Self::Terracotta, Block::WhiteTerracotta),
        (Self::Powder, Block::WhiteConcretePowder),
        (Self::Concrete, Block::WhiteConcrete),
        (Self::Glass, Block::WhiteStainedGlass),
        (Self::Pane, Block::WhiteStainedGlassPane),
    ];

    pub fn of(self, color: usize) -> Block {
        Block::ALL[Self::ALL[self as usize].1 as usize + color]
    }
}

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

    pub fn is_carpet(self) -> bool {
        (Self::WhiteCarpet as u16..=Self::BlackCarpet as u16).contains(&(self as u16))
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

    /// Of wool, carpets and beds: its place in `COLORS`.
    pub fn color(self) -> Option<usize> {
        let base = self.base();
        COLORS
            .iter()
            .position(|c| [c.wool, c.carpet, c.bed].contains(&base))
    }

    /// What it is, and its place in `COLORS`.
    pub fn dyed(self) -> Option<(Dyed, usize)> {
        Dyed::ALL.into_iter().find_map(|(dyed, first)| {
            let color = (self as usize).checked_sub(first as usize)?;
            (color < COLORS.len()).then_some((dyed, color))
        })
    }

    pub fn is_stained_glass(self) -> bool {
        matches!(self.dyed(), Some((Dyed::Glass, _)))
    }

    /// Of powder: the concrete it becomes in water.
    pub fn hardened(self) -> Option<Self> {
        match self.dyed()? {
            (Dyed::Powder, color) => Some(Dyed::Concrete.of(color)),
            _ => None,
        }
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
        [a, b] => dyed(a, b).or_else(|| dyed(b, a)).or_else(|| carpet(grid)),
        [_, _, _, _, _, _] => bed(grid).or_else(|| panes(grid)),
        [_, _, _, _, _, _, _, _, _] => eight_dyed(&things),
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
        _ if thing.is_carpet() => color.carpet,
        _ if thing.is_bed() => color.bed,
        _ => return None,
    };
    (after != thing).then_some((after, 1))
}

/// One dye for eight blocks, in any order.
fn eight_dyed(things: &[Block]) -> Option<(Block, u32)> {
    let color = things.iter().find_map(|thing| thing.dyes())?;
    let count = |thing| things.iter().filter(|other| **other == thing).count();
    let sand = count(Block::Sand) + count(Block::RedSand);
    let made = match (count(Block::Terracotta), count(Block::Glass)) {
        _ if count(Block::GlassPane) == 8 => Dyed::Pane,
        (8, _) => Dyed::Terracotta,
        (_, 8) => Dyed::Glass,
        _ if (sand, count(Block::Gravel)) == (4, 4) => Dyed::Powder,
        _ => return None,
    };
    Some((made.of(color), 8))
}

/// Two pieces of the same wool, side by side.
fn carpet(grid: &[Block; 9]) -> Option<(Block, u32)> {
    let left = grid.iter().position(|block| *block != Block::Air)?;
    let wool = grid[left];
    let is_carpet = wool.is_wool() && left % 3 < 2 && grid[left + 1] == wool;
    is_carpet.then(|| (COLORS[wool.color().unwrap_or(0)].carpet, 3))
}

/// Two rows of the same glass.
fn panes(grid: &[Block; 9]) -> Option<(Block, u32)> {
    let first = grid.iter().position(|block| *block != Block::Air)?;
    let (Dyed::Glass, color) = grid[first].dyed()? else {
        return None;
    };
    let rows = grid.get(first..first + 6)?;
    let is_panes = first % 3 == 0 && rows.iter().all(|block| *block == grid[first]);
    is_panes.then(|| (Dyed::Pane.of(color), 16))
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
        let mut have = vec![BoneMeal, Lapis, InkSac, CocoaBeans];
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
            assert_eq!(two(dye, before.carpet), Some((color.carpet, 1)));
            assert_eq!(two(dye, color.wool), None);
        }
        assert_eq!(two(RedDye, Stone), None);
    }

    #[test]
    fn stained_panes_are_made_in_two_ways() {
        let (r, p, a) = (RedStainedGlass, GlassPane, Air);
        let made = Some((RedStainedGlassPane, 16));
        assert_eq!(crafted(&[r, r, r, r, r, r, a, a, a]), made);
        assert_eq!(crafted(&[a, a, a, r, r, r, r, r, r]), made);
        assert_eq!(crafted(&[r, r, a, r, r, a, r, r, a]), None);
        assert_eq!(crafted(&[r, r, r, r, r, Glass, a, a, a]), None);
        let made = crafted(&[p, p, p, p, InkSac, p, p, p, p]);
        assert_eq!(made, Some((BlackStainedGlassPane, 8)));
        assert!(RedStainedGlassPane.is_pane() && !RedStainedGlassPane.is_opaque());
        assert_eq!(RedStainedGlassPane.drop(), Air);
    }

    #[test]
    fn a_dye_colors_eight_blocks() {
        let (d, t, g) = (LightBlueDye, Terracotta, Glass);
        let made = crafted(&[t, t, t, t, d, t, t, t, t]);
        assert_eq!(made, Some((LightBlueTerracotta, 8)));
        let made = crafted(&[g, g, g, g, g, g, g, g, InkSac]);
        assert_eq!(made, Some((BlackStainedGlass, 8)));
        let (s, r) = (Sand, Gravel);
        let made = crafted(&[BoneMeal, s, s, r, r, r, s, RedSand, r]);
        assert_eq!(made, Some((WhiteConcretePowder, 8)));
        assert_eq!(crafted(&[t, t, t, t, d, d, t, t, t]), None);
        assert_eq!(crafted(&[g, t, t, t, d, t, t, t, t]), None);
        assert_eq!(BlackConcretePowder.hardened(), Some(BlackConcrete));
        assert_eq!(BlackStainedGlass.dyed(), Some((Dyed::Glass, 15)));
        for (dyed, first) in Dyed::ALL {
            assert_eq!((dyed.of(0), first.dyed()), (first, Some((dyed, 0))));
        }
        assert_eq!((Terracotta.dyed(), BrickStairs.dyed()), (None, None));
        assert!(!RedStainedGlass.is_opaque() && RedConcrete.is_opaque());
    }

    #[test]
    fn beds_have_the_color_of_their_wool() {
        for (i, color) in COLORS.iter().enumerate() {
            let (w, p, o) = (color.wool, Planks, Air);
            assert!(w.is_wool() && !w.is_bed() && w.is_opaque());
            assert_eq!(w.color(), Some(i));
            let carpet = color.carpet;
            assert_eq!(crafted(&[o, w, w, o, o, o, o, o, o]), Some((carpet, 3)));
            assert_eq!(crafted(&[o, o, w, w, o, o, o, o, o]), None, "two rows");
            assert!(carpet.is_shaped() && carpet.needs_floor() && !carpet.is_solid());
            assert_eq!((carpet.color(), carpet.material()), (Some(i), w));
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
