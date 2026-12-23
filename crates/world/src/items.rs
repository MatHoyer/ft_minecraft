//! Tools, and how to make things.

use crate::Block;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Pickaxe,
    Axe,
    Shovel,
    Sword,
}

/// How many times faster than by hand, for wood, stone, iron and diamond.
const TOOL_SPEEDS: [f64; 4] = [2.5, 4.0, 6.0, 9.0];

pub struct Recipe {
    pub makes: Block,
    pub count: u32,
    pub needs: &'static [(Block, u32)],
}

macro_rules! recipes {
    ($($count:literal $makes:ident: $($need_count:literal $need:ident),+;)*) => {
        &[$(Recipe {
            makes: Block::$makes,
            count: $count,
            needs: &[$((Block::$need, $need_count)),+],
        }),*]
    };
}

/// Their places are sent over the network.
pub const RECIPES: &[Recipe] = recipes! {
    4 Planks: 1 OakLog;
    4 Planks: 1 JungleLog;
    4 Planks: 1 SequoiaLog;
    4 Planks: 1 AcaciaLog;
    4 Stick: 2 Planks;
    1 WoodPickaxe: 3 Planks, 2 Stick;
    1 WoodAxe: 3 Planks, 2 Stick;
    1 WoodShovel: 1 Planks, 2 Stick;
    1 WoodSword: 2 Planks, 1 Stick;
    1 StonePickaxe: 3 Stone, 2 Stick;
    1 StoneAxe: 3 Stone, 2 Stick;
    1 StoneShovel: 1 Stone, 2 Stick;
    1 StoneSword: 2 Stone, 1 Stick;
    1 IronPickaxe: 3 IronOre, 2 Stick;
    1 IronAxe: 3 IronOre, 2 Stick;
    1 IronShovel: 1 IronOre, 2 Stick;
    1 IronSword: 2 IronOre, 1 Stick;
    1 DiamondPickaxe: 3 DiamondOre, 2 Stick;
    1 DiamondAxe: 3 DiamondOre, 2 Stick;
    1 DiamondShovel: 1 DiamondOre, 2 Stick;
    1 DiamondSword: 2 DiamondOre, 1 Stick;
};

impl Block {
    /// Lives in pockets and hands, never in the world.
    pub fn is_item(self) -> bool {
        self as u8 >= Self::Stick as u8
    }

    /// Which tool it is, and how good: from 1, wood, to 4, diamond.
    pub fn tool(self) -> Option<(Tool, u8)> {
        let number = (self as u8).checked_sub(Self::WoodPickaxe as u8)?;
        let tool = match number % 4 {
            0 => Tool::Pickaxe,
            1 => Tool::Axe,
            2 => Tool::Shovel,
            _ => Tool::Sword,
        };
        (number < 16).then_some((tool, number / 4 + 1))
    }

    fn best_tool(self) -> Option<Tool> {
        use Block::*;
        match self {
            Stone | Sandstone | RedClay | OrangeClay | PaleClay | CoalOre | IronOre | GoldOre
            | DiamondOre => Some(Tool::Pickaxe),
            OakLog | JungleLog | SequoiaLog | AcaciaLog | Planks => Some(Tool::Axe),
            Dirt | Grass | JungleGrass | SwampGrass | SavannaGrass | Mud | Sand | RedSand
            | Snow => Some(Tool::Shovel),
            _ => None,
        }
    }

    /// Seconds to break it while holding something.
    pub fn seconds_to_break(self, held: Block) -> f64 {
        let speed = match held.tool() {
            Some((tool, level)) if Some(tool) == self.best_tool() => {
                TOOL_SPEEDS[level as usize - 1]
            }
            _ => 1.0,
        };
        self.hardness() / speed
    }

    /// The worst pickaxe that gets something out of it.
    pub fn needed_pickaxe(self) -> Option<Block> {
        match self {
            Self::IronOre | Self::GoldOre => Some(Self::StonePickaxe),
            Self::DiamondOre => Some(Self::IronPickaxe),
            _ => None,
        }
    }

    /// Whether breaking it with this gives something.
    pub fn drops_with(self, held: Block) -> bool {
        let Some((_, needed)) = self.needed_pickaxe().and_then(Self::tool) else {
            return true;
        };
        matches!(held.tool(), Some((Tool::Pickaxe, level)) if level >= needed)
    }

    /// Out of 20, when hitting someone with it.
    pub fn damage(self) -> u8 {
        match self.tool() {
            Some((Tool::Sword, level)) => 5 + level * 2 - 1,
            Some((Tool::Axe, level)) => 4 + level,
            _ => 4,
        }
    }

    /// "WoodPickaxe" becomes "Wood pickaxe".
    pub fn name(self) -> String {
        let mut name = String::new();
        for letter in format!("{self:?}").chars() {
            if letter.is_uppercase() && !name.is_empty() {
                name.push(' ');
                name.push(letter.to_ascii_lowercase());
            } else {
                name.push(letter);
            }
        }
        name
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn better_tools_dig_faster_and_deeper() {
        use Block::*;
        assert_eq!(DiamondSword.tool(), Some((Tool::Sword, 4)));
        assert_eq!(Stick.tool(), None);
        assert_eq!(IronAxe.name(), "Iron axe");
        let times = [Air, WoodPickaxe, StonePickaxe, IronPickaxe, DiamondPickaxe]
            .map(|held| Stone.seconds_to_break(held));
        assert!(times.is_sorted_by(|a, b| a > b), "{times:?}");
        assert_eq!(
            Dirt.seconds_to_break(DiamondPickaxe),
            Dirt.seconds_to_break(Air)
        );
        assert!(Stone.drops_with(Air) && !IronOre.drops_with(WoodPickaxe));
        assert!(IronOre.drops_with(StonePickaxe) && !DiamondOre.drops_with(StonePickaxe));
        assert!(DiamondOre.drops_with(IronPickaxe) && !DiamondOre.drops_with(DiamondShovel));
    }

    /// Starting with bare hands, everything must be possible to make.
    #[test]
    fn every_recipe_can_be_reached() {
        let mut have: Vec<Block> = vec![Block::Air];
        for _ in 0..10 {
            for block in Block::ALL {
                let is_natural = !block.is_item() && block != Block::Planks;
                if is_natural && have.iter().any(|held| block.drops_with(*held)) {
                    have.push(block);
                }
            }
            for recipe in RECIPES {
                if recipe.needs.iter().all(|(block, _)| have.contains(block)) {
                    have.push(recipe.makes);
                }
            }
            have.sort_by_key(|block| *block as u8);
            have.dedup();
        }
        for recipe in RECIPES {
            assert!(have.contains(&recipe.makes), "{:?}", recipe.makes);
        }
    }
}
