//! Blocks that don't fill their place: slabs, stairs, fences, gates and ladders.

use glam::{DVec3, IVec3};

use crate::{Block, Dyed, FACINGS, World};

/// A box inside a block. From 0 to 16 on each axis, 24 for what can't be jumped
/// over.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Part {
    pub min: IVec3,
    pub max: IVec3,
}

const fn part(min: [i32; 3], max: [i32; 3]) -> Part {
    Part {
        min: IVec3::from_array(min),
        max: IVec3::from_array(max),
    }
}

impl Part {
    const FULL: Self = part([0, 0, 0], [16, 16, 16]);

    /// Turned like a block that faces this way, when it is made to face +z.
    fn facing(self, direction: IVec3) -> Self {
        let turn = |corner: IVec3| {
            let (x, z) = (corner.x - 8, corner.z - 8);
            // `direction` is where +z goes, and its right is where +x goes.
            let right = IVec3::new(direction.z, 0, -direction.x);
            (right * x + direction * z + 8).with_y(corner.y)
        };
        let (a, b) = (turn(self.min), turn(self.max));
        Self {
            min: a.min(b),
            max: a.max(b),
        }
    }

    /// What is in both.
    fn shared(self, other: Self) -> Self {
        Self {
            min: self.min.max(other.min),
            max: self.max.min(other.max),
        }
    }

    pub fn corners(self, place: IVec3) -> (DVec3, DVec3) {
        let corner = |offset: IVec3| place.as_dvec3() + offset.as_dvec3() / 16.0;
        (corner(self.min), corner(self.max))
    }
}

/// What it is made of, the thing in pockets, and the one at the top.
const SLABS: [(Block, Block, Block); 8] = {
    use Block::*;
    [
        (Stone, StoneSlab, StoneSlabTop),
        (Cobblestone, CobblestoneSlab, CobblestoneSlabTop),
        (Planks, PlankSlab, PlankSlabTop),
        (StoneBrick, StoneBrickSlab, StoneBrickSlabTop),
        (Sandstone, SandstoneSlab, SandstoneSlabTop),
        (QuartzBlock, QuartzSlab, QuartzSlabTop),
        (Bricks, BrickSlab, BrickSlabTop),
        (NetherBrick, NetherBrickSlab, NetherBrickSlabTop),
    ]
};
/// The same, for the ones that face +z. The last ones are upside down.
pub(crate) const STAIRS: [(Block, Block, Block); 7] = {
    use Block::*;
    [
        (Cobblestone, CobblestoneStairs, CobblestoneStairsTop),
        (Planks, PlankStairs, PlankStairsTop),
        (StoneBrick, StoneBrickStairs, StoneBrickStairsTop),
        (Sandstone, SandstoneStairs, SandstoneStairsTop),
        (QuartzBlock, QuartzStairs, QuartzStairsTop),
        (Bricks, BrickStairs, BrickStairsTop),
        (NetherBrick, NetherBrickStairs, NetherBrickStairsTop),
    ]
};

/// What it is made of, and the wall.
const WALLS: [(Block, Block); 7] = {
    use Block::*;
    [
        (Cobblestone, CobblestoneWall),
        (MossyCobblestone, MossyCobblestoneWall),
        (StoneBrick, StoneBrickWall),
        (Sandstone, SandstoneWall),
        (NetherBrick, NetherBrickWall),
        (Bricks, BrickWall),
        (EndStoneBrick, EndStoneBrickWall),
    ]
};

#[derive(Clone, Copy, PartialEq)]
enum Shape {
    Slab {
        is_top: bool,
    },
    Stairs {
        is_top: bool,
    },
    Fence,
    Wall,
    Lantern,
    Chain,
    Gate {
        is_open: bool,
    },
    Ladder,
    Anvil,
    Stem,
    Flower,
    Stand,
    Rod,
    Cake {
        eaten: i32,
    },
    Carpet,
    Hopper,
    Skull,
    Campfire,
    Pane,
    Trapdoor {
        is_open: bool,
        is_top: bool,
    },
    /// From 0 to 2.
    Cocoa(i32),
    /// Of snow, from 1 to 7.
    Layers(i32),
}

impl Block {
    /// Animals can be tied to it.
    pub fn is_fence(self) -> bool {
        self.shape() == Some(Shape::Fence)
    }

    fn shape(self) -> Option<Shape> {
        // Asked for each block of the world: the others must be quick.
        if (self as u16) < Self::StoneSlab as u16 || self.base() == Self::Torch {
            return None;
        }
        let flat = self.flat();
        if SLABS.iter().any(|(_, low, _)| *low == flat) {
            return Some(Shape::Slab { is_top: false });
        }
        if SLABS.iter().any(|(_, _, top)| *top == flat) {
            return Some(Shape::Slab { is_top: true });
        }
        match flat {
            Self::Fence | Self::NetherBrickFence => Some(Shape::Fence),
            Self::Lantern | Self::HangingLantern => Some(Shape::Lantern),
            Self::Chain => Some(Shape::Chain),
            _ if WALLS.iter().any(|(_, wall)| *wall == flat) => Some(Shape::Wall),
            Self::GlassPane | Self::IronBars => Some(Shape::Pane),
            _ if matches!(flat.dyed(), Some((Dyed::Pane, _))) => Some(Shape::Pane),
            _ if flat.is_trapdoor() => Some(Shape::Trapdoor {
                is_open: flat.is_open_trapdoor(),
                is_top: flat.raised() == flat,
            }),
            Self::FenceGate => Some(Shape::Gate { is_open: false }),
            Self::OpenGate => Some(Shape::Gate { is_open: true }),
            Self::Ladder => Some(Shape::Ladder),
            Self::Anvil | Self::ChippedAnvil | Self::DamagedAnvil => Some(Shape::Anvil),
            Self::ChorusPlant => Some(Shape::Stem),
            Self::ChorusFlower => Some(Shape::Flower),
            Self::BrewingStand => Some(Shape::Stand),
            Self::EndRod => Some(Shape::Rod),
            Self::Hopper | Self::SideHopper => Some(Shape::Hopper),
            Self::PlacedSkull => Some(Shape::Skull),
            Self::Campfire | Self::OffCampfire => Some(Shape::Campfire),
            Self::CocoaGreen => Some(Shape::Cocoa(0)),
            Self::CocoaYellow => Some(Shape::Cocoa(1)),
            Self::CocoaRipe => Some(Shape::Cocoa(2)),
            _ if flat.is_carpet() => Some(Shape::Carpet),
            _ if flat.layers() > 0 => Some(Shape::Layers(flat.layers())),
            _ if flat.bitten().is_some() => Some(Shape::Cake {
                eaten: flat as i32 - Self::Cake as i32,
            }),
            _ => STAIRS
                .iter()
                .find(|(_, low, top)| *low == flat || *top == flat)
                .map(|(_, _, top)| Shape::Stairs {
                    is_top: *top == flat,
                }),
        }
    }

    /// Doesn't fill its place, and is drawn with the ground.
    pub fn is_shaped(self) -> bool {
        self.shape().is_some()
    }

    /// Of stone, lower than a block but too high to jump over.
    pub fn is_wall(self) -> bool {
        self.shape() == Some(Shape::Wall)
    }

    /// Of glass, or bars.
    pub fn is_pane(self) -> bool {
        self.shape() == Some(Shape::Pane)
    }

    /// The whole block it looks like, or itself.
    pub fn material(self) -> Self {
        let base = self.base();
        if (base as u16) < Self::StoneSlab as u16 {
            return base;
        }
        if base.is_carpet() {
            return crate::COLORS[base.color().unwrap_or(0)].wool;
        }
        if base == Self::SnowLayer {
            return Self::Snow;
        }
        if let Some((material, _)) = WALLS.iter().find(|(_, wall)| *wall == base) {
            return *material;
        }
        if base == Self::NetherBrickFence {
            return Self::NetherBrick;
        }
        let made_of = SLABS.iter().chain(&STAIRS).find(|(_, low, _)| *low == base);
        match made_of {
            Some((material, ..)) => *material,
            None if matches!(base, Self::Fence | Self::FenceGate | Self::Ladder) => Self::Planks,
            None => base,
        }
    }

    /// Stops the light of the sky.
    pub fn is_roof(self) -> bool {
        self.is_opaque()
            || matches!(
                self.shape(),
                Some(Shape::Slab { .. } | Shape::Stairs { .. })
            )
    }

    /// Something can stand on it: its top is whole. Rails go over hoppers too,
    /// for these to empty minecarts.
    pub fn is_ground(self) -> bool {
        let is_top = matches!(
            self.shape(),
            Some(Shape::Slab { is_top: true } | Shape::Stairs { is_top: true })
        );
        self.is_opaque() || is_top || self.base() == Self::Hopper
    }

    /// Torches and lanterns stand on it: posts are enough.
    fn holds_lights(self) -> bool {
        self.is_ground() || matches!(self.shape(), Some(Shape::Fence | Shape::Wall))
    }

    /// Lanterns hang under it.
    fn holds_below(self) -> bool {
        self.is_opaque()
            || matches!(
                self.shape(),
                Some(
                    Shape::Slab { is_top: false }
                        | Shape::Stairs { .. }
                        | Shape::Fence
                        | Shape::Wall
                        | Shape::Chain
                )
            )
    }

    /// At the top of its place rather than at the bottom, for slabs and stairs.
    pub fn raised(self) -> Self {
        let trapdoor = match self.flat() {
            Self::Trapdoor => Some(Self::TrapdoorTop),
            Self::OpenTrapdoor => Some(Self::OpenTrapdoorTop),
            Self::IronTrapdoor => Some(Self::IronTrapdoorTop),
            Self::OpenIronTrapdoor => Some(Self::OpenIronTrapdoorTop),
            _ => None,
        };
        if let Some(top) = trapdoor {
            return top.facing_to(self.facing());
        }
        let turned = |(_, low, top): &(Self, Self, Self)| {
            (*low == self.flat()).then(|| top.facing_to(self.facing()))
        };
        SLABS.iter().chain(&STAIRS).find_map(turned).unwrap_or(self)
    }

    /// The whole block that two slabs make, or snow with one more layer. `held`
    /// is the second one.
    pub fn joined(self, held: Self) -> Option<Self> {
        if held == Self::SnowLayer && self.layers() > 0 {
            return match self {
                Self::SnowLayer7 => Some(Self::Snow),
                _ => Self::from_number(self as u16 + 1),
            };
        }
        let slab = SLABS.iter().find(|(_, low, _)| *low == held)?;
        (self.base() == held).then_some(slab.0)
    }

    /// Where the wall that holds it is, for ladders, cocoa and torches on walls.
    pub fn wall(self) -> Option<IVec3> {
        (self.is_hung() || self.is_cocoa() || self.flat() == Self::Ladder).then(|| -self.facing())
    }

    /// Small, on the side of another block.
    pub fn is_hung(self) -> bool {
        self as u16 >= Self::WallTorch as u16
            && matches!(
                self.flat(),
                Self::WallTorch
                    | Self::WallSign
                    | Self::WallLever
                    | Self::OnWallLever
                    | Self::WallStoneButton
                    | Self::OnWallStoneButton
                    | Self::WallRedstoneTorch
                    | Self::OffWallRedstoneTorch
            )
    }

    /// How it goes on a wall, if it can also stand on the ground.
    pub fn hung(self) -> Option<Self> {
        Some(match self {
            Self::Torch => Self::WallTorch,
            Self::Sign => Self::WallSign,
            Self::RedstoneTorch => Self::WallRedstoneTorch,
            Self::Lever => Self::WallLever,
            Self::StoneButton => Self::WallStoneButton,
            _ => return None,
        })
    }

    /// Goes away with what holds it, or when something else comes.
    pub fn is_fragile(self) -> bool {
        self.needs_floor() || self.is_hung()
    }
}

/// Where a fence or a wall goes, in the order of `FACINGS`.
fn rails(block: Block, block_beside: impl Fn(IVec3) -> Block) -> [bool; 4] {
    FACINGS.map(|side| {
        let beside = block_beside(side);
        match beside.shape() {
            Some(Shape::Fence) => beside == block,
            Some(Shape::Wall | Shape::Pane) => block.shape() == Some(Shape::Wall),
            Some(Shape::Gate { .. }) => beside.facing().abs() != side.abs(),
            _ => beside.is_opaque(),
        }
    })
}

/// Panes go to other panes, and to what is whole.
fn joins_panes(beside: Block) -> bool {
    beside.is_opaque()
        || beside == Block::Glass
        || beside.is_stained_glass()
        || matches!(beside.shape(), Some(Shape::Pane | Shape::Wall))
}

/// What is seen of a shaped block. `beside` gives its neighbours.
pub fn shown_parts(block: Block, beside: impl Fn(IVec3) -> Block) -> Vec<Part> {
    let half = |is_top: bool| match is_top {
        false => part([0, 0, 0], [16, 8, 16]),
        true => part([0, 8, 0], [16, 16, 16]),
    };
    let facing = block.facing();
    match block.shape() {
        None if let Some(ends) = block.rail_ends() => {
            let is_slope = ends[0].y > 0;
            vec![part([0, 0, 0], [16, if is_slope { 10 } else { 2 }, 16])]
        }
        None => vec![Part::FULL],
        Some(Shape::Slab { is_top }) => vec![half(is_top)],
        Some(Shape::Stairs { is_top }) => {
            let step = match is_top {
                false => part([0, 8, 8], [16, 16, 16]),
                true => part([0, 0, 8], [16, 8, 16]),
            };
            let ahead = step.facing(facing);
            // Where the stairs on that side go, if they make a corner with these.
            let corner = |side: IVec3| {
                let other = beside(side);
                let is_same_height = other.shape() == Some(Shape::Stairs { is_top });
                let turn = other.facing();
                (is_same_height && turn.dot(facing) == 0).then_some(turn)
            };
            // Not when these stairs go on straight there.
            let goes_on = |side: IVec3| {
                let other = beside(side);
                other.shape() == Some(Shape::Stairs { is_top }) && other.facing() == facing
            };
            if let Some(turn) = corner(facing)
                && !goes_on(-turn)
            {
                return vec![half(is_top), ahead.shared(step.facing(turn))];
            }
            if let Some(turn) = corner(-facing)
                && !goes_on(turn)
            {
                let back = step.facing(-facing).shared(step.facing(turn));
                return vec![half(is_top), ahead, back];
            }
            vec![half(is_top), ahead]
        }
        Some(Shape::Layers(count)) => vec![part([0, 0, 0], [16, 2 * count, 16])],
        Some(Shape::Cocoa(age)) => {
            let pod = part([6 - age, 7 - 2 * age, 1], [10 + age, 12, 5 + 2 * age]);
            let stem = part([7, 12, 0], [9, 14, 3 + age]);
            vec![pod.facing(facing), stem.facing(facing)]
        }
        // Open, it is against what it hangs on.
        Some(Shape::Trapdoor { is_open: true, .. }) => {
            vec![part([0, 0, 0], [16, 16, 3]).facing(facing)]
        }
        Some(Shape::Trapdoor { is_top, .. }) => {
            let low = if is_top { 13 } else { 0 };
            vec![part([0, low, 0], [16, low + 3, 16])]
        }
        Some(Shape::Ladder) => vec![part([0, 0, 0], [16, 16, 1]).facing(facing)],
        Some(Shape::Anvil) => {
            let parts = [
                part([2, 0, 2], [14, 4, 14]),
                part([3, 4, 4], [13, 5, 12]),
                part([4, 5, 6], [12, 10, 10]),
                part([0, 10, 3], [16, 16, 13]),
            ];
            parts.map(|part| part.facing(facing)).to_vec()
        }
        Some(Shape::Stand) => vec![
            part([7, 0, 7], [9, 14, 9]),
            part([9, 0, 5], [15, 2, 11]),
            part([1, 0, 1], [7, 2, 7]),
            part([1, 0, 9], [7, 2, 15]),
        ],
        Some(Shape::Rod) => vec![part([6, 0, 6], [10, 1, 10]), part([7, 1, 7], [9, 16, 9])],
        Some(Shape::Cake { eaten }) => vec![part([1 + 2 * eaten, 0, 1], [15, 8, 15])],
        Some(Shape::Carpet) => vec![part([0, 0, 0], [16, 1, 16])],
        Some(Shape::Flower) => vec![part([2, 0, 2], [14, 14, 14])],
        Some(Shape::Stem) => {
            let is_ground = |side| side == IVec3::NEG_Y && beside(side) == Block::EndStone;
            let sides = crate::AROUND.into_iter();
            let arm = |side: IVec3| Part {
                min: (side * 8 + 4).max(IVec3::ZERO),
                max: (side * 8 + 12).min(IVec3::splat(16)),
            };
            let joined = sides.filter(|side| beside(*side).is_chorus() || is_ground(*side));
            let middle = part([4, 4, 4], [12, 12, 12]);
            [middle].into_iter().chain(joined.map(arm)).collect()
        }
        // Two logs on two others, and ashes.
        Some(Shape::Campfire) => vec![
            part([1, 0, 0], [5, 4, 16]),
            part([11, 0, 0], [15, 4, 16]),
            part([0, 3, 1], [16, 7, 5]),
            part([0, 3, 11], [16, 7, 15]),
            part([5, 0, 0], [11, 1, 16]),
        ],
        Some(Shape::Skull) => vec![part([4, 0, 4], [12, 8, 12])],
        Some(Shape::Hopper) => {
            // A bowl, narrower under it, and where things come out.
            let spout = match block.pours_to() {
                Some(IVec3::NEG_Y) | None => part([6, 0, 6], [10, 4, 10]),
                Some(side) => part([6, 4, 12], [10, 8, 16]).facing(side),
            };
            vec![
                part([0, 10, 0], [16, 11, 16]),
                part([0, 11, 0], [2, 16, 16]),
                part([14, 11, 0], [16, 16, 16]),
                part([2, 11, 0], [14, 16, 2]),
                part([2, 11, 14], [14, 16, 16]),
                part([4, 4, 4], [12, 10, 12]),
                spout,
            ]
        }
        Some(Shape::Pane) => {
            // One piece from side to side: nothing is seen in the middle of a window.
            let goes = FACINGS.map(|side| joins_panes(beside(side)));
            let mut parts = Vec::new();
            for (i, side) in [IVec3::Z, IVec3::X].into_iter().enumerate() {
                match (goes[i], goes[i + 2]) {
                    (true, true) => parts.push(part([7, 0, 0], [9, 16, 16]).facing(side)),
                    (true, false) => parts.push(part([7, 0, 7], [9, 16, 16]).facing(side)),
                    (false, true) => parts.push(part([7, 0, 7], [9, 16, 16]).facing(-side)),
                    (false, false) => {}
                }
            }
            if parts.is_empty() {
                parts.push(part([7, 0, 7], [9, 16, 9]));
            }
            parts
        }
        Some(Shape::Wall) => {
            let is_under = !matches!(beside(IVec3::Y), Block::Air);
            let top = if is_under { 16 } else { 14 };
            let goes = rails(block, &beside);
            // No post in the middle of a line.
            for (i, side) in [IVec3::Z, IVec3::X].into_iter().enumerate() {
                if !is_under && goes[i] && goes[i + 2] && !goes[1 - i] && !goes[3 - i] {
                    return vec![part([5, 0, 0], [11, top, 16]).facing(side)];
                }
            }
            let sides = FACINGS.into_iter().zip(goes).filter(|(_, goes)| *goes);
            let arms = sides.map(|(side, _)| part([5, 0, 12], [11, top, 16]).facing(side));
            [part([4, 0, 4], [12, 16, 12])]
                .into_iter()
                .chain(arms)
                .collect()
        }
        Some(Shape::Chain) => vec![part([7, 0, 7], [9, 16, 9])],
        Some(Shape::Lantern) => {
            let ring = match block {
                Block::HangingLantern => 16,
                _ => 11,
            };
            vec![
                part([5, 0, 5], [11, 7, 11]),
                part([6, 7, 6], [10, 9, 10]),
                part([7, 9, 7], [9, ring, 9]),
            ]
        }
        Some(Shape::Fence) => {
            let mut parts = vec![part([6, 0, 6], [10, 16, 10])];
            let sides = FACINGS.into_iter().zip(rails(block, beside));
            for (side, _) in sides.filter(|(_, goes)| *goes) {
                for y in [6, 12] {
                    parts.push(part([7, y, 10], [9, y + 3, 16]).facing(side));
                }
            }
            parts
        }
        Some(Shape::Gate { is_open }) => {
            let mut parts = vec![part([0, 5, 7], [2, 16, 9]), part([14, 5, 7], [16, 16, 9])];
            for y in [6, 12] {
                if is_open {
                    parts.push(part([0, y, 9], [2, y + 3, 16]));
                    parts.push(part([14, y, 9], [16, y + 3, 16]));
                } else {
                    parts.push(part([2, y, 7], [14, y + 3, 9]));
                }
            }
            if !is_open {
                parts.push(part([6, 9, 7], [10, 12, 9]));
            }
            parts.iter().map(|part| part.facing(facing)).collect()
        }
    }
}

impl World {
    /// Calls `each` with the corners of all that stops bodies at this place.
    pub(crate) fn walls(&self, place: IVec3, mut each: impl FnMut(DVec3, DVec3)) {
        if !self.is_solid(place) {
            return;
        }
        let block = self.block(place);
        let beside = |side: IVec3| self.block(place + side);
        // Too high to jump over.
        const HIGH: i32 = 24;
        let mut each = |part: Part| {
            let (min, max) = part.corners(place);
            each(min, max);
        };
        match block.shape() {
            None => each(Part::FULL),
            Some(Shape::Fence) => {
                each(part([6, 0, 6], [10, HIGH, 10]));
                let sides = FACINGS.into_iter().zip(rails(block, beside));
                for (side, _) in sides.filter(|(_, goes)| *goes) {
                    each(part([6, 0, 10], [10, HIGH, 16]).facing(side));
                }
            }
            Some(Shape::Wall) => {
                for mut part in shown_parts(block, beside) {
                    part.max.y = HIGH;
                    each(part);
                }
            }
            Some(Shape::Gate { .. }) => {
                each(part([0, 0, 6], [16, HIGH, 10]).facing(block.facing()));
            }
            // We sink a bit into snow.
            Some(Shape::Layers(count)) => each(part([0, 0, 0], [16, 2 * count - 2, 16])),
            Some(_) => shown_parts(block, beside).into_iter().for_each(each),
        }
    }

    /// The smallest box around what is seen there.
    pub fn bounds(&self, place: IVec3) -> Part {
        let parts = shown_parts(self.block(place), |side| self.block(place + side));
        parts.into_iter().fold(
            Part {
                min: IVec3::splat(16),
                max: IVec3::ZERO,
            },
            |all, part| Part {
                min: all.min.min(part.min),
                max: all.max.max(part.max),
            },
        )
    }

    /// Whether what stands or hangs there still has something to do it on.
    pub fn is_held(&self, place: IVec3) -> bool {
        self.holds(self.block(place), place)
    }

    /// The same for a block that may not be there yet.
    pub fn holds(&self, block: Block, place: IVec3) -> bool {
        if let Some(wall) = block.wall() {
            let holder = self.block(place + wall);
            return match block.is_cocoa() {
                true => holder == Block::JungleLog,
                false => holder.is_opaque(),
            };
        }
        match block {
            Block::Fire if fuel_around(self, place) > 0 => true,
            Block::Torch | Block::RedstoneTorch | Block::OffRedstoneTorch | Block::Lantern => {
                self.block(place - IVec3::Y).holds_lights()
            }
            Block::HangingLantern => self.block(place + IVec3::Y).holds_below(),
            Block::SugarCane => crate::can_hold_cane(self, place),
            // Trees are white in the snow.
            _ if block.layers() > 0 && self.block(place - IVec3::Y).is_leaves() => true,
            _ if block.is_chorus() => crate::farming::can_hold_chorus(self, place),
            _ => !block.needs_floor() || self.block(place - IVec3::Y).is_ground(),
        }
    }
}

/// How much what is around burns, up to 100: nothing for 0.
pub fn fuel_around(world: &World, place: IVec3) -> u32 {
    let around = crate::AROUND.map(|side| world.block(place + side).burning());
    around.into_iter().max().unwrap_or(0)
}

/// Where a line enters a box, and through which side. `direction` has length 1.
pub(crate) fn enter(
    (min, max): (DVec3, DVec3),
    start: DVec3,
    direction: DVec3,
) -> Option<(f64, IVec3)> {
    let per_block = direction.recip();
    let (a, b) = ((min - start) * per_block, (max - start) * per_block);
    let near = a.min(b);
    let axis = near.max_position();
    let (enters, leaves) = (near[axis], a.max(b).min_element());
    let mut side = IVec3::ZERO;
    side[axis] = -direction[axis].signum() as i32;
    (enters <= leaves && leaves >= 0.0).then_some((enters.max(0.0), side))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trapdoors_open_against_their_wall_and_remember_their_half() {
        for block in [Block::Trapdoor, Block::IronTrapdoor] {
            for (closed, low) in [(block, 0), (block.raised(), 13)] {
                let closed = closed.facing_to(IVec3::X);
                let parts = |block| shown_parts(block, |_| Block::Air);
                assert_eq!(parts(closed), [part([0, low, 0], [16, low + 3, 16])]);
                let open = closed.toggled();
                assert_eq!(parts(open), [part([0, 0, 0], [3, 16, 16])]);
                assert!(open.is_open_door() && !closed.is_open_door());
                assert_eq!((open.toggled(), open.drop()), (closed, block));
                assert!(open.raised().is_open_door());
            }
        }
        assert!(Block::OpenTrapdoor.is_used_by_hand());
        assert!(!Block::IronTrapdoor.is_used_by_hand(), "needs power");
    }

    #[test]
    fn walls_have_posts_where_they_turn() {
        let wall = Block::CobblestoneWall;
        let with = |sides: &[IVec3], block| {
            shown_parts(wall, |side| match sides.contains(&side) {
                true => block,
                false => Block::Air,
            })
        };
        let post = part([4, 0, 4], [12, 16, 12]);
        assert_eq!(with(&[], wall), [post]);
        for other in [
            wall,
            Block::NetherBrickWall,
            Block::Stone,
            Block::RedStainedGlassPane,
        ] {
            let line = with(&[IVec3::X, IVec3::NEG_X], other);
            assert_eq!(line, [part([0, 0, 5], [16, 14, 11])]);
            let corner = with(&[IVec3::X, IVec3::Z], other);
            assert!(corner.len() == 3 && corner.contains(&post));
        }
        assert_eq!(with(&[IVec3::X, IVec3::NEG_X, IVec3::Y], wall).len(), 3);
        assert_eq!(with(&[IVec3::X], Block::Fence), [post], "not with wood");
        let fence = shown_parts(Block::Fence, |_| Block::NetherBrickFence);
        assert_eq!(fence.len(), 1);
        assert_eq!(wall.material(), Block::Cobblestone);
    }

    #[test]
    fn panes_go_to_what_is_beside_them() {
        let with = |sides: &[IVec3], block| {
            shown_parts(Block::GlassPane, |side| match sides.contains(&side) {
                true => block,
                false => Block::Air,
            })
        };
        assert_eq!(with(&[], Block::Air), [part([7, 0, 7], [9, 16, 9])]);
        for block in [Block::Stone, Block::Glass, Block::IronBars] {
            let line = with(&[IVec3::X, IVec3::NEG_X], block);
            assert_eq!(line, [part([0, 0, 7], [16, 16, 9])]);
        }
        let corner = with(&[IVec3::X, IVec3::NEG_Z], Block::GlassPane);
        let arms = [part([7, 0, 0], [9, 16, 9]), part([7, 0, 7], [16, 16, 9])];
        assert_eq!(corner, arms);
        assert_eq!(with(&[IVec3::X], Block::Torch).len(), 1, "alone");
    }

    #[test]
    fn shapes_turn_join_and_keep_their_material() {
        let stairs = Block::PlankStairs.facing_to(IVec3::X);
        let parts = shown_parts(stairs, |_| Block::Air);
        assert_eq!(parts[1], part([8, 8, 0], [16, 16, 16]), "high toward +x");
        let top = stairs.raised();
        assert_eq!((top.facing(), top.base()), (IVec3::X, Block::PlankStairs));
        assert_eq!(top.material(), Block::Planks);
        assert!(top.is_ground() && !stairs.is_ground() && stairs.is_roof());
        for (material, low, top) in SLABS {
            assert_eq!((low.raised(), top.base()), (top, low));
            assert_eq!(low.joined(low), Some(material));
            assert_eq!(top.joined(low), Some(material));
            assert_eq!(low.material(), material);
            assert_eq!(material.joined(low), None);
        }
        assert_eq!(Block::Stone.raised(), Block::Stone);
        // High toward +x, then a neighbour that turns.
        let with = |side: IVec3, turn: IVec3| {
            let other = Block::CobblestoneStairs.facing_to(turn);
            let beside = |at| if at == side { other } else { Block::Air };
            shown_parts(stairs, beside)
        };
        let outer = with(IVec3::X, IVec3::Z);
        assert_eq!(outer[1..], [part([8, 8, 8], [16, 16, 16])]);
        let inner = with(IVec3::NEG_X, IVec3::Z);
        assert_eq!(inner[2..], [part([0, 8, 8], [8, 16, 16])]);
        assert_eq!(with(IVec3::X, IVec3::X).len(), 2);
        assert_eq!(with(IVec3::Z, IVec3::Z).len(), 2);
        for block in Block::ALL {
            let hung = block.hung().map(|hung| hung.facing_to(IVec3::X));
            if let Some(hung) = hung {
                assert_eq!((hung.base(), hung.wall()), (block, Some(IVec3::NEG_X)));
                assert!(hung.is_model() && !hung.is_solid() && hung.is_passable());
                assert!(!hung.needs_floor() && !hung.is_replaceable());
                assert_eq!(hung.switched(true).wall(), Some(IVec3::NEG_X));
            }
        }
        let ladder = Block::Ladder.facing_to(IVec3::NEG_X);
        assert_eq!(ladder.wall(), Some(IVec3::X));
        let parts = shown_parts(ladder, |_| Block::Air);
        assert_eq!(parts, [part([15, 0, 0], [16, 16, 16])], "against its wall");
        let alone = shown_parts(Block::Fence, |_| Block::Air).len();
        assert_eq!(
            (alone, shown_parts(Block::Fence, |_| Block::Fence).len()),
            (1, 9)
        );
        let layers: Vec<Block> = Block::ALL.into_iter().filter(|b| b.layers() > 0).collect();
        for (index, layer) in layers.iter().enumerate() {
            let next = layers.get(index + 1).unwrap_or(&Block::Snow);
            assert_eq!(layer.joined(Block::SnowLayer), Some(*next));
            assert_eq!((layer.base(), layer.material()), (layers[0], Block::Snow));
            assert_eq!(layer.is_solid(), index > 0);
            assert_eq!(layer.harvest(Block::Air, 0), Some([(Block::Air, 0); 2]));
            let dug = layer.harvest(Block::WoodShovel, 0).unwrap()[0];
            assert_eq!(dug, (Block::Snowball, index as u32 + 1));
        }
        for block in Block::ALL {
            assert!(!(block.is_shaped() && (block.is_opaque() || block.is_model())));
        }
    }
}
