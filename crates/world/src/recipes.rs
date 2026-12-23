//! What can be made on a crafting grid, from the shape of what is on it.

use crate::Block;

pub struct Recipe {
    pub makes: Block,
    pub count: u32,
    /// One letter per cell, see `matches`. All rows have the same length.
    rows: &'static [&'static str],
}

const fn recipe(count: u32, makes: Block, rows: &'static [&'static str]) -> Recipe {
    Recipe { makes, count, rows }
}

pub const RECIPES: &[Recipe] = &[
    recipe(4, Block::Planks, &["L"]),
    recipe(4, Block::Stick, &["P", "P"]),
    recipe(1, Block::CraftingTable, &["PP", "PP"]),
    recipe(1, Block::Chest, &["PPP", "P P", "PPP"]),
    recipe(3, Block::Door, &["PP", "PP", "PP"]),
    recipe(1, Block::WoodHoe, &["PP", " /", " /"]),
    recipe(1, Block::StoneHoe, &["CC", " /", " /"]),
    recipe(1, Block::IronHoe, &["II", " /", " /"]),
    recipe(1, Block::DiamondHoe, &["DD", " /", " /"]),
    recipe(1, Block::Bread, &["www"]),
    recipe(8, Block::Cookie, &["w-w"]),
    recipe(1, Block::LeatherHelmet, &["lll", "l l"]),
    recipe(1, Block::LeatherChestplate, &["l l", "lll", "lll"]),
    recipe(1, Block::LeatherLeggings, &["lll", "l l", "l l"]),
    recipe(1, Block::LeatherBoots, &["l l", "l l"]),
    recipe(1, Block::IronHelmet, &["III", "I I"]),
    recipe(1, Block::IronChestplate, &["I I", "III", "III"]),
    recipe(1, Block::IronLeggings, &["III", "I I", "I I"]),
    recipe(1, Block::IronBoots, &["I I", "I I"]),
    recipe(1, Block::GoldHelmet, &["GGG", "G G"]),
    recipe(1, Block::GoldChestplate, &["G G", "GGG", "GGG"]),
    recipe(1, Block::GoldLeggings, &["GGG", "G G", "G G"]),
    recipe(1, Block::GoldBoots, &["G G", "G G"]),
    recipe(1, Block::DiamondHelmet, &["DDD", "D D"]),
    recipe(1, Block::DiamondChestplate, &["D D", "DDD", "DDD"]),
    recipe(1, Block::DiamondLeggings, &["DDD", "D D", "D D"]),
    recipe(1, Block::DiamondBoots, &["D D", "D D"]),
    recipe(1, Block::Wool, &["ss", "ss"]),
    recipe(1, Block::Bow, &[" /s", "/ s", " /s"]),
    recipe(1, Block::Crossbow, &["/I/", "sIs", " / "]),
    recipe(4, Block::Arrow, &["f", "/", "v"]),
    recipe(3, Block::BoneMeal, &["b"]),
    recipe(1, Block::Bucket, &["I I", " I "]),
    recipe(1, Block::FlintAndSteel, &["I ", " f"]),
    recipe(1, Block::Tnt, &["gSg", "SgS", "gSg"]),
    recipe(1, Block::Snow, &["44", "44"]),
    recipe(6, Block::SnowLayer, &["777"]),
    recipe(1, Block::PackedIce, &["^^^", "^^^", "^^^"]),
    recipe(3, Block::Paper, &["ccc"]),
    recipe(1, Block::Book, &["aa", "al"]),
    recipe(1, Block::Bookshelf, &["PPP", "BBB", "PPP"]),
    recipe(1, Block::EnchantingTable, &[" B ", "DOD", "OOO"]),
    recipe(1, Block::RedstoneTorch, &["R", "/"]),
    recipe(1, Block::Lever, &["/", "C"]),
    recipe(1, Block::StoneButton, &["Q"]),
    recipe(1, Block::StonePressurePlate, &["QQ"]),
    recipe(1, Block::RedstoneRepeater, &["tRt", "QQQ"]),
    recipe(1, Block::Comparator, &[" t ", "tWt", "QQQ"]),
    recipe(1, Block::Observer, &["CCC", "RRW", "CCC"]),
    recipe(1, Block::Barrel, &["P]P", "P P", "P]P"]),
    recipe(1, Block::Smoker, &[" L ", "L(L", " L "]),
    recipe(1, Block::BlastFurnace, &["III", "I(I", "QQQ"]),
    recipe(1, Block::Campfire, &[" / ", "/o/", "LLL"]),
    recipe(1, Block::Dispenser, &["CCC", "C>C", "CRC"]),
    recipe(1, Block::Dropper, &["CCC", "C C", "CRC"]),
    recipe(1, Block::Jukebox, &["PPP", "PDP", "PPP"]),
    recipe(3, Block::IronDoor, &["II", "II", "II"]),
    recipe(2, Block::Lead, &["ss ", "sm ", "  s"]),
    recipe(1, Block::NoteBlock, &["PPP", "PRP", "PPP"]),
    recipe(1, Block::QuartzBlock, &["WW", "WW"]),
    recipe(1, Block::RedstoneLamp, &[" R ", "RYR", " R "]),
    recipe(1, Block::Piston, &["PPP", "CIC", "CRC"]),
    recipe(1, Block::StickyPiston, &["m", "i"]),
    recipe(6, Block::StoneSlab, &["QQQ"]),
    recipe(6, Block::CobblestoneSlab, &["CCC"]),
    recipe(6, Block::PlankSlab, &["PPP"]),
    recipe(6, Block::StoneBrickSlab, &["qqq"]),
    recipe(6, Block::SandstoneSlab, &["zzz"]),
    recipe(6, Block::QuartzSlab, &["%%%"]),
    recipe(4, Block::QuartzStairs, &["%  ", "%% ", "%%%"]),
    recipe(4, Block::CobblestoneStairs, &["C  ", "CC ", "CCC"]),
    recipe(4, Block::PlankStairs, &["P  ", "PP ", "PPP"]),
    recipe(4, Block::StoneBrickStairs, &["q  ", "qq ", "qqq"]),
    recipe(4, Block::SandstoneStairs, &["z  ", "zz ", "zzz"]),
    recipe(16, Block::GlassPane, &["hhh", "hhh"]),
    recipe(16, Block::IronBars, &["III", "III"]),
    recipe(3, Block::Fence, &["P/P", "P/P"]),
    recipe(6, Block::CobblestoneWall, &["CCC", "CCC"]),
    recipe(6, Block::MossyCobblestoneWall, &[",,,", ",,,"]),
    recipe(6, Block::StoneBrickWall, &["qqq", "qqq"]),
    recipe(6, Block::SandstoneWall, &["zzz", "zzz"]),
    recipe(6, Block::NetherBrickWall, &["!!!", "!!!"]),
    recipe(6, Block::EndStoneBrickWall, &["___", "___"]),
    recipe(6, Block::BrickWall, &["\"\"\"", "\"\"\""]),
    recipe(6, Block::BrickSlab, &["\"\"\""]),
    recipe(6, Block::NetherBrickSlab, &["!!!"]),
    recipe(4, Block::BrickStairs, &["\"  ", "\"\" ", "\"\"\""]),
    recipe(4, Block::NetherBrickStairs, &["!  ", "!! ", "!!!"]),
    recipe(1, Block::Clay, &["@@", "@@"]),
    recipe(1, Block::Bricks, &["||", "||"]),
    recipe(6, Block::NetherBrickFence, &["!/!", "!/!"]),
    recipe(1, Block::Lantern, &["...", ".Z.", "..."]),
    recipe(1, Block::Chain, &[".", "I", "."]),
    recipe(9, Block::IronNugget, &["I"]),
    recipe(1, Block::IronIngot, &["...", "...", "..."]),
    recipe(2, Block::Trapdoor, &["PPP", "PPP"]),
    recipe(1, Block::IronTrapdoor, &["II", "II"]),
    recipe(1, Block::FenceGate, &["/P/", "/P/"]),
    recipe(3, Block::Ladder, &["/ /", "///", "/ /"]),
    recipe(1, Block::IronBlock, &["III", "III", "III"]),
    recipe(1, Block::GoldBlock, &["GGG", "GGG", "GGG"]),
    recipe(1, Block::DiamondBlock, &["DDD", "DDD", "DDD"]),
    recipe(9, Block::IronIngot, &["1"]),
    recipe(9, Block::GoldIngot, &["2"]),
    recipe(9, Block::Diamond, &["3"]),
    recipe(1, Block::EmeraldBlock, &["+++", "+++", "+++"]),
    recipe(1, Block::LapisBlock, &[":::", ":::", ":::"]),
    recipe(1, Block::RedstoneBlock, &["RRR", "RRR", "RRR"]),
    recipe(1, Block::CoalBlock, &[";;;", ";;;", ";;;"]),
    recipe(1, Block::HayBale, &["www", "www", "www"]),
    recipe(1, Block::Beehive, &["PPP", ")))", "PPP"]),
    recipe(1, Block::HoneyBlock, &["}}", "}}"]),
    recipe(3, Block::Sugar, &["}"]),
    recipe(9, Block::Emerald, &["0"]),
    recipe(9, Block::Lapis, &["9"]),
    recipe(9, Block::Redstone, &["*"]),
    recipe(9, Block::Coal, &["#"]),
    recipe(9, Block::Wheat, &["="]),
    recipe(1, Block::Anvil, &["111", " I ", "III"]),
    recipe(1, Block::Sandstone, &["SS", "SS"]),
    recipe(4, Block::StoneBrick, &["QQ", "QQ"]),
    recipe(1, Block::Glowstone, &["yy", "yy"]),
    recipe(1, Block::GoldIngot, &["nnn", "nnn", "nnn"]),
    recipe(9, Block::GoldNugget, &["G"]),
    recipe(2, Block::BlazePowder, &["r"]),
    recipe(1, Block::EyeOfEnder, &["pe"]),
    recipe(1, Block::BrewingStand, &[" r ", "CCC"]),
    recipe(3, Block::GlassBottle, &["h h", " h "]),
    recipe(1, Block::Sugar, &["c"]),
    recipe(1, Block::FermentedSpiderEye, &["uk", "M "]),
    recipe(1, Block::MagmaCream, &["pm"]),
    recipe(1, Block::GlisteringMelon, &["nnn", "nNn", "nnn"]),
    recipe(1, Block::GoldenApple, &["GGG", "GAG", "GGG"]),
    recipe(1, Block::Cake, &["ddd", "uju", "www"]),
    recipe(1, Block::GoldenCarrot, &["nnn", "nKn", "nnn"]),
    recipe(1, Block::Melon, &["NNN", "NNN", "NNN"]),
    recipe(1, Block::MelonSeeds, &["N"]),
    recipe(4, Block::PumpkinSeeds, &["U"]),
    recipe(1, Block::JackOLantern, &["F", "Z"]),
    recipe(1, Block::EndCrystal, &["hhh", "hEh", "hTh"]),
    recipe(4, Block::Purpur, &["xx", "xx"]),
    recipe(2, Block::PurpurPillar, &["X", "X"]),
    recipe(4, Block::EndStoneBrick, &["VV", "VV"]),
    recipe(4, Block::EndRod, &["r", "x"]),
    recipe(3, Block::FireworkRocket, &["ag"]),
    recipe(1, Block::ShulkerBox, &["H", "J", "H"]),
    recipe(1, Block::FishingRod, &["  /", " /s", "/ s"]),
    recipe(3, Block::Sign, &["PPP", "PPP", " / "]),
    recipe(16, Block::Rail, &["I I", "I/I", "I I"]),
    recipe(6, Block::PoweredRail, &["G G", "G/G", "GRG"]),
    recipe(1, Block::Beacon, &["hhh", "h8h", "OOO"]),
    recipe(1, Block::Hopper, &["I I", "IJI", " I "]),
    recipe(1, Block::ChestMinecart, &["J", "6"]),
    recipe(6, Block::DetectorRail, &["I I", "I5I", "IRI"]),
    recipe(1, Block::Minecart, &["I I", "III"]),
    recipe(1, Block::Boat, &["P P", "PPP"]),
    recipe(1, Block::Saddle, &[" l ", "lIl"]),
    recipe(1, Block::Shield, &["PIP", "PPP", " P "]),
    recipe(1, Block::Compass, &[" I ", "IRI", " I "]),
    recipe(1, Block::Clock, &[" G ", "GRG", " G "]),
    recipe(1, Block::Map, &["aaa", "a<a", "aaa"]),
    recipe(1, Block::ItemFrame, &["///", "/l/", "///"]),
    recipe(1, Block::ArmorStand, &["///", " / ", "/[/"]),
    recipe(1, Block::Shears, &[" I", "I "]),
    recipe(1, Block::Furnace, &["CCC", "C C", "CCC"]),
    recipe(4, Block::Torch, &["o", "/"]),
    recipe(1, Block::WoodPickaxe, &["PPP", " / ", " / "]),
    recipe(1, Block::WoodAxe, &["PP", "P/", " /"]),
    recipe(1, Block::WoodShovel, &["P", "/", "/"]),
    recipe(1, Block::WoodSword, &["P", "P", "/"]),
    recipe(1, Block::StonePickaxe, &["CCC", " / ", " / "]),
    recipe(1, Block::StoneAxe, &["CC", "C/", " /"]),
    recipe(1, Block::StoneShovel, &["C", "/", "/"]),
    recipe(1, Block::StoneSword, &["C", "C", "/"]),
    recipe(1, Block::IronPickaxe, &["III", " / ", " / "]),
    recipe(1, Block::IronAxe, &["II", "I/", " /"]),
    recipe(1, Block::IronShovel, &["I", "/", "/"]),
    recipe(1, Block::IronSword, &["I", "I", "/"]),
    recipe(1, Block::DiamondPickaxe, &["DDD", " / ", " / "]),
    recipe(1, Block::DiamondAxe, &["DD", "D/", " /"]),
    recipe(1, Block::DiamondShovel, &["D", "/", "/"]),
    recipe(1, Block::DiamondSword, &["D", "D", "/"]),
];

fn matches(letter: u8, block: Block) -> bool {
    use Block::*;
    match letter {
        b' ' => block == Air,
        b'L' => matches!(block, OakLog | JungleLog | SequoiaLog | AcaciaLog),
        b'R' => block == Redstone,
        b't' => block == RedstoneTorch,
        b'Y' => block == Glowstone,
        b'W' => block == Quartz,
        b'8' => block == NetherStar,
        b'6' => block == Minecart,
        b'1' => block == IronBlock,
        b'+' => block == Emerald,
        b':' => block == Lapis,
        b';' => block == Coal,
        b'0' => block == EmeraldBlock,
        b'9' => block == LapisBlock,
        b'*' => block == RedstoneBlock,
        b'#' => block == CoalBlock,
        b'=' => block == HayBale,
        b')' => block == Honeycomb,
        b'}' => block == HoneyBottle,
        b'%' => block == QuartzBlock,
        b'4' => block == Snowball,
        b'7' => block == Snow,
        b'^' => block == Ice,
        b'<' => block == Compass,
        b'>' => block == Bow,
        b']' => block == PlankSlab,
        b'(' => block == Furnace,
        b'[' => block == StoneSlab,
        b'@' => block == ClayBall,
        b'|' => block == Brick,
        b'"' => block == Bricks,
        b',' => block == MossyCobblestone,
        b'!' => block == NetherBrick,
        b'_' => block == EndStoneBrick,
        b'.' => block == IronNugget,
        b'5' => block == StonePressurePlate,
        b'2' => block == GoldBlock,
        b'3' => block == DiamondBlock,
        b'q' => block == StoneBrick,
        b'z' => block == Sandstone,
        b'm' => block == SlimeBall,
        b'i' => block == Piston,
        b'g' => block == Gunpowder,
        b'S' => matches!(block, Sand | RedSand),
        b'c' => block == SugarCane,
        b'a' => block == Paper,
        b'B' => block == Book,
        b'O' => block == Obsidian,
        b'Q' => block == Stone,
        b'y' => block == GlowstoneDust,
        b'n' => block == GoldNugget,
        b'h' => block == Glass,
        b'u' => block == Sugar,
        b'k' => block == SpiderEye,
        b'M' => block == BrownMushroom,
        b'N' => block == MelonSlice,
        b'U' => block == Pumpkin,
        b'F' => block == CarvedPumpkin,
        b'Z' => block == Torch,
        b'K' => block == Carrot,
        b'A' => block == Apple,
        b'd' => block == MilkBucket,
        b'j' => block == Egg,
        b'E' => block == EyeOfEnder,
        b'T' => block == GhastTear,
        b'x' => block == PoppedChorusFruit,
        b'X' => block == Purpur,
        b'H' => block == ShulkerShell,
        b'J' => block == Chest,
        b'V' => block == EndStone,
        b'r' => block == BlazeRod,
        b'p' => block == BlazePowder,
        b'e' => block == EnderPearl,
        b's' => block == String,
        b'f' => block == Flint,
        b'v' => block == Feather,
        b'b' => block == Bone,
        b'w' => block == Wheat,
        b'-' => block == CocoaBeans,
        b'P' => block == Planks,
        b'/' => block == Stick,
        b'C' => block == Cobblestone,
        b'l' => block == Leather,
        b'G' => block == GoldIngot,
        b'I' => block == IronIngot,
        b'D' => block == Diamond,
        b'o' => matches!(block, Coal | Charcoal),
        _ => false,
    }
}

impl Recipe {
    /// Finds what a grid of 3 x 3 makes. The shape can be anywhere on it, and
    /// seen in a mirror.
    pub fn find(grid: &[Block; 9]) -> Option<&'static Self> {
        let is_used = |x: usize, y: usize| grid[y * 3 + x] != Block::Air;
        let used = |along: &dyn Fn(usize) -> bool| {
            let first = (0..3).find(|i| along(i.to_owned()))?;
            let last = (0..3).rev().find(|i| along(i.to_owned()))?;
            Some((first, last - first + 1))
        };
        let (left, width) = used(&|x| (0..3).any(|y| is_used(x, y)))?;
        let (top, height) = used(&|y| (0..3).any(|x| is_used(x, y)))?;
        RECIPES.iter().find(|recipe| {
            let fits = |is_mirrored: bool| {
                (0..width * height).all(|i| {
                    let (x, y) = (i % width, i / width);
                    let column = if is_mirrored { width - 1 - x } else { x };
                    let letter = recipe.rows[y].as_bytes()[column];
                    matches(letter, grid[(top + y) * 3 + left + x])
                })
            };
            let same_size = recipe.rows.len() == height && recipe.rows[0].len() == width;
            same_size && (fits(false) || fits(true))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Block::*;

    fn made(grid: [Block; 9]) -> Option<Block> {
        Recipe::find(&grid).map(|recipe| recipe.makes)
    }

    #[test]
    fn shapes_work_anywhere_and_mirrored() {
        let (o, p, s) = (Air, Planks, Stick);
        assert_eq!(made([o; 9]), None);
        for i in 0..9 {
            let mut grid = [o; 9];
            grid[i] = SequoiaLog;
            assert_eq!(made(grid), Some(Planks));
        }
        assert_eq!(made([o, o, o, o, p, p, o, p, p]), Some(CraftingTable));
        assert_eq!(made([p, p, p, o, s, o, o, s, o]), Some(WoodPickaxe));
        assert_eq!(made([p, p, o, p, s, o, o, s, o]), Some(WoodAxe));
        assert_eq!(made([o, p, p, o, s, p, o, s, o]), Some(WoodAxe));
        assert_eq!(made([o, p, o, o, p, o, o, s, o]), Some(WoodSword));
        assert_eq!(made([p, p, Cobblestone, o, s, o, o, s, o]), None);
        assert_eq!(made([p, o, p, o, p, o, o, s, o]), None);
    }

    /// Starting with bare hands, everything must be possible to make.
    #[test]
    fn every_recipe_is_valid_and_can_be_reached() {
        let mut have = vec![
            Air,
            Wool,
            Wheat,
            String,
            Flint,
            Feather,
            Bone,
            Leather,
            Gunpowder,
            GlowstoneDust,
            NetherStar,
            BlazeRod,
            EnderPearl,
            SlimeBall,
            Obsidian,
            GhastTear,
            ChorusFruit,
            EndStone,
            ShulkerShell,
            SpiderEye,
            Carrot,
            CarvedPumpkin,
            Apple,
            MilkBucket,
            Egg,
            Snowball,
            Emerald,
            CocoaBeans,
            Netherrack,
            ClayBall,
            Honeycomb,
            HoneyBottle,
            // In dungeons.
            MossyCobblestone,
            // With silk touch.
            Ice,
        ];
        for _ in 0..10 {
            for block in Block::ALL.into_iter().filter(|block| block.is_natural()) {
                if have.iter().any(|held| block.drops_with(*held)) {
                    have.push(block.drop());
                }
            }
            if have.contains(&Furnace) {
                let melted = have.iter().filter_map(|block| block.smelts_to());
                have.extend(melted.collect::<Vec<_>>());
            }
            for recipe in RECIPES {
                let mut letters = recipe.rows.iter().flat_map(|row| row.bytes());
                if letters.all(|letter| have.iter().any(|block| matches(letter, *block))) {
                    have.push(recipe.makes);
                }
            }
            have.sort_by_key(|block| *block as u16);
            have.dedup();
        }
        for recipe in RECIPES {
            assert!(have.contains(&recipe.makes), "{:?}", recipe.makes);
            assert!(recipe.rows.len() <= 3 && recipe.rows[0].len() <= 3);
            let is_even = |row: &&str| row.len() == recipe.rows[0].len();
            assert!(recipe.rows.iter().all(is_even), "{:?}", recipe.makes);
        }
    }
}
