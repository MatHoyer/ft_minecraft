//! Redstone: what gives power, what carries it, and what it moves.

use std::collections::{HashMap, HashSet, VecDeque};

use glam::IVec3;

use crate::{Block, FACINGS, World};

/// The most power there is: dust loses one per block.
pub const FULL_POWER: u32 = 15;
/// How many blocks a piston can push.
const MOST_PUSHED: usize = 12;

pub const AROUND: [IVec3; 6] = [
    IVec3::X,
    IVec3::NEG_X,
    IVec3::Y,
    IVec3::NEG_Y,
    IVec3::Z,
    IVec3::NEG_Z,
];

/// Off, then on.
const STATES: [[Block; 2]; 60] = {
    use Block::*;
    [
        [Redstone, LitRedstone],
        [OffRedstoneTorch, RedstoneTorch],
        [Lever, OnLever],
        [StoneButton, OnStoneButton],
        [StonePressurePlate, OnStonePressurePlate],
        [RedstoneLamp, LitRedstoneLamp],
        [RedstoneRepeater, OnRepeater],
        [RepeaterEast, OnRepeaterEast],
        [RepeaterNorth, OnRepeaterNorth],
        [RepeaterWest, OnRepeaterWest],
        [WallLever, OnWallLever],
        [WallLeverEast, OnWallLeverEast],
        [WallLeverNorth, OnWallLeverNorth],
        [WallLeverWest, OnWallLeverWest],
        [WallStoneButton, OnWallStoneButton],
        [WallStoneButtonEast, OnWallStoneButtonEast],
        [WallStoneButtonNorth, OnWallStoneButtonNorth],
        [WallStoneButtonWest, OnWallStoneButtonWest],
        [OffWallRedstoneTorch, WallRedstoneTorch],
        [OffWallRedstoneTorchEast, WallRedstoneTorchEast],
        [OffWallRedstoneTorchNorth, WallRedstoneTorchNorth],
        [OffWallRedstoneTorchWest, WallRedstoneTorchWest],
        [PoweredRail, OnPoweredRail],
        [PoweredRailEast, OnPoweredRailEast],
        [PoweredRailUp, OnPoweredRailUp],
        [PoweredRailUpEast, OnPoweredRailUpEast],
        [PoweredRailUpNorth, OnPoweredRailUpNorth],
        [PoweredRailUpWest, OnPoweredRailUpWest],
        [DetectorRail, OnDetectorRail],
        [DetectorRailEast, OnDetectorRailEast],
        [DetectorRailUp, OnDetectorRailUp],
        [DetectorRailUpEast, OnDetectorRailUpEast],
        [DetectorRailUpNorth, OnDetectorRailUpNorth],
        [DetectorRailUpWest, OnDetectorRailUpWest],
        [Repeater2, OnRepeater2],
        [Repeater2East, OnRepeater2East],
        [Repeater2North, OnRepeater2North],
        [Repeater2West, OnRepeater2West],
        [Repeater3, OnRepeater3],
        [Repeater3East, OnRepeater3East],
        [Repeater3North, OnRepeater3North],
        [Repeater3West, OnRepeater3West],
        [Repeater4, OnRepeater4],
        [Repeater4East, OnRepeater4East],
        [Repeater4North, OnRepeater4North],
        [Repeater4West, OnRepeater4West],
        [Comparator, OnComparator],
        [ComparatorEast, OnComparatorEast],
        [ComparatorNorth, OnComparatorNorth],
        [ComparatorWest, OnComparatorWest],
        [Subtractor, OnSubtractor],
        [SubtractorEast, OnSubtractorEast],
        [SubtractorNorth, OnSubtractorNorth],
        [SubtractorWest, OnSubtractorWest],
        [Observer, OnObserver],
        [ObserverEast, OnObserverEast],
        [ObserverNorth, OnObserverNorth],
        [ObserverWest, OnObserverWest],
        [ObserverUp, OnObserverUp],
        [ObserverDown, OnObserverDown],
    ]
};

impl Block {
    /// The same thing with or without power, if that changes how it is.
    pub fn switched(self, is_on: bool) -> Self {
        let states = STATES.iter().find(|states| states.contains(&self));
        states.map_or(self, |states| states[is_on as usize])
    }

    /// Between on and off, not to something else.
    pub fn is_switch_of(self, other: Self) -> bool {
        self != other && self.switched(false) == other.switched(false)
    }

    pub fn is_on(self) -> bool {
        STATES.iter().any(|[_, on]| *on == self)
    }

    /// Lies on the ground, and goes away with it.
    pub fn needs_floor(self) -> bool {
        self.is_plant()
            || self.is_on_floor()
            || self.is_rail()
            || self.is_carpet()
            || self.layers() > 0
            || self.flat() == Self::Sign
    }

    /// The flat parts of a circuit.
    pub(crate) fn is_on_floor(self) -> bool {
        !self.is_hung()
            && matches!(
                self.base(),
                Self::Redstone
                    | Self::Lever
                    | Self::StoneButton
                    | Self::StonePressurePlate
                    | Self::RedstoneRepeater
                    | Self::Comparator
            )
    }

    /// Drawn together with what is around it.
    pub fn is_circuit(self) -> bool {
        let is_switch = matches!(self.base(), Self::Lever | Self::StoneButton);
        let is_machine = self.is_piston() || self.is_piston_head() || self.base() == Self::Observer;
        self.is_on_floor() || is_switch || is_machine
    }

    /// Something happens when clicking on it with anything in hand.
    pub fn is_used_by_hand(self) -> bool {
        self.is_bed()
            || self.berries().is_some()
            || matches!(
                self.base(),
                Self::Door
                    | Self::Lever
                    | Self::StoneButton
                    | Self::FenceGate
                    | Self::Trapdoor
                    | Self::Sign
                    | Self::Cake
                    | Self::Comparator
                    | Self::RedstoneRepeater
                    | Self::NoteBlock
                    | Self::Jukebox
                    | Self::Campfire
            )
    }

    /// Works once each time power comes.
    pub fn is_rung(self) -> bool {
        matches!(
            self.base(),
            Self::Dispenser | Self::Dropper | Self::NoteBlock
        )
    }

    /// A comparator that subtracts if it compared, and the other way around.
    pub fn other_mode(self) -> Self {
        let other = match self.switched(false).flat() {
            Self::Comparator => Self::Subtractor,
            Self::Subtractor => Self::Comparator,
            _ => return self,
        };
        other.facing_to(self.facing()).switched(self.is_on())
    }

    /// How many steps a repeater waits. None for the rest.
    pub fn delay(self) -> Option<u32> {
        match self.switched(false).flat() {
            Self::RedstoneRepeater => Some(1),
            Self::Repeater2 => Some(2),
            Self::Repeater3 => Some(3),
            Self::Repeater4 => Some(4),
            _ => None,
        }
    }

    /// A repeater that waits one more step, or only one again after 4.
    pub fn next_delay(self) -> Self {
        let next = match self.delay() {
            Some(1) => Self::Repeater2,
            Some(2) => Self::Repeater3,
            Some(3) => Self::Repeater4,
            Some(_) => Self::RedstoneRepeater,
            None => return self,
        };
        next.facing_to(self.facing()).switched(self.is_on())
    }

    fn is_dust(self) -> bool {
        self.base() == Self::Redstone
    }

    /// Without what comes out of it.
    pub fn is_piston(self) -> bool {
        matches!(self.base(), Self::Piston | Self::StickyPiston) && !self.is_piston_head()
    }

    pub fn is_piston_head(self) -> bool {
        Self::PistonHead.facing_to(self.facing()) == self
    }
}

/// Toward what it stands or hangs on.
fn holder(block: Block) -> IVec3 {
    block.wall().unwrap_or(IVec3::NEG_Y)
}

/// Whether what is at `from` powers what is at `to`, beside it. Not for dust.
fn sends(world: &World, from: IVec3, to: IVec3) -> bool {
    let block = world.block(from);
    match block.base() {
        Block::RedstoneBlock => true,
        _ if !block.is_on() => false,
        Block::RedstoneTorch => to != from + holder(block),
        Block::Lever | Block::StoneButton | Block::StonePressurePlate | Block::DetectorRail => true,
        Block::RedstoneRepeater | Block::Comparator => to == from + block.facing(),
        // Behind it.
        Block::Observer => to == from - block.facing(),
        _ => false,
    }
}

/// How much power what is on there gives. Not for dust.
fn strength(world: &World, place: IVec3) -> u32 {
    match world.block(place).base() {
        Block::Comparator => world.comparators.get(&place).copied().unwrap_or(0),
        _ => FULL_POWER,
    }
}

/// The same, into a whole block, which then powers all that touches it.
fn fills(world: &World, from: IVec3, to: IVec3) -> bool {
    let block = world.block(from);
    match block.base() {
        // Only what touches it.
        Block::RedstoneBlock => false,
        Block::RedstoneTorch => block.is_on() && to == from + IVec3::Y,
        Block::Lever | Block::StoneButton | Block::StonePressurePlate | Block::DetectorRail => {
            block.is_on() && to == from + holder(block)
        }
        _ => sends(world, from, to),
    }
}

fn is_filled(world: &World, place: IVec3) -> bool {
    world.block(place).is_opaque() && AROUND.iter().any(|side| fills(world, place + side, place))
}

/// How much power a whole block gets, dust aside.
fn filling(world: &World, place: IVec3) -> u32 {
    if !world.block(place).is_opaque() {
        return 0;
    }
    let sides = AROUND.map(|side| place + side).into_iter();
    let filling = sides.filter(|from| fills(world, *from, place));
    filling.map(|from| strength(world, from)).max().unwrap_or(0)
}

/// Dust also powers whole blocks, but not enough for other dust.
fn is_charged(world: &World, place: IVec3) -> bool {
    is_filled(world, place)
        || world.block(place) == Block::RedstoneBlock
        || world.block(place).is_opaque()
            && AROUND
                .iter()
                .any(|side| dust_reaches(world, place + side, place))
}

fn dust_reaches(world: &World, dust: IVec3, to: IVec3) -> bool {
    if world.block(dust) != Block::LitRedstone {
        return false;
    }
    let side = FACINGS.iter().position(|side| dust + side == to);
    to == dust - IVec3::Y || side.is_some_and(|side| dust_arms(world, dust)[side])
}

fn gives(world: &World, from: IVec3, to: IVec3) -> bool {
    sends(world, from, to) || dust_reaches(world, from, to) || is_charged(world, from)
}

fn dust_level(world: &World, dust: IVec3) -> u32 {
    network(world, dust)[&dust]
}

/// The same as `gives`, with how much.
fn given(world: &World, from: IVec3, to: IVec3) -> u32 {
    let by_dust = |dust, to| match dust_reaches(world, dust, to) {
        true => dust_level(world, dust),
        false => 0,
    };
    if sends(world, from, to) {
        return strength(world, from);
    }
    if !world.block(from).is_opaque() {
        return by_dust(from, to);
    }
    let dust = AROUND.map(|side| by_dust(from + side, from));
    dust.into_iter().fold(filling(world, from), u32::max)
}

/// How much power a comparator gives. `held` is for how full the chest behind it
/// is, if there is one.
pub fn compare(world: &World, place: IVec3, held: Option<u32>) -> u32 {
    let block = world.block(place);
    let facing = block.facing();
    let behind = held.unwrap_or_else(|| given(world, place - facing, place));
    let side = IVec3::new(facing.z, 0, facing.x);
    let beside = [place + side, place - side].map(|from| match world.block(from).base() {
        Block::Redstone => dust_level(world, from),
        Block::RedstoneRepeater | Block::Comparator if sends(world, from, place) => {
            strength(world, from)
        }
        _ => 0,
    });
    let beside = beside[0].max(beside[1]);
    match block.switched(false).flat() {
        Block::Subtractor => behind.saturating_sub(beside),
        _ if behind < beside => 0,
        _ => behind,
    }
}

/// Whether a door, a lamp, TNT or a piston works there. Pistons don't look in
/// front of them.
pub fn is_powered(world: &World, place: IVec3) -> bool {
    let block = world.block(place);
    let front = block.is_piston().then(|| block.facing());
    AROUND
        .into_iter()
        .filter(|side| Some(*side) != front)
        .any(|side| gives(world, place + side, place))
}

/// The dust that this one continues to, up and down steps too.
fn next_dust(world: &World, dust: IVec3) -> impl Iterator<Item = (usize, IVec3)> {
    let is_dust = |place: IVec3| world.block(place).is_dust();
    let is_covered = world.block(dust + IVec3::Y).is_opaque();
    FACINGS
        .into_iter()
        .enumerate()
        .filter_map(move |(turn, side)| {
            let beside = dust + side;
            let is_wall = world.block(beside).is_opaque();
            let (up, down) = (beside + IVec3::Y, beside - IVec3::Y);
            let next = if is_dust(beside) {
                beside
            } else if is_wall && !is_covered && is_dust(up) {
                up
            } else if !is_wall && is_dust(down) {
                down
            } else {
                return None;
            };
            Some((turn, next))
        })
}

/// Where dust goes, in the order of `FACINGS`: toward more dust and what works
/// with it. Alone, it goes everywhere.
pub fn dust_arms(world: &World, dust: IVec3) -> [bool; 4] {
    let mut arms = FACINGS.map(|side| {
        let block = world.block(dust + side);
        match block.base() {
            Block::RedstoneTorch
            | Block::Lever
            | Block::StoneButton
            | Block::StonePressurePlate
            | Block::DetectorRail
            | Block::Comparator => true,
            Block::RedstoneRepeater => block.facing().abs() == side.abs(),
            Block::Observer => block.facing() == side,
            _ => false,
        }
    });
    for (turn, _) in next_dust(world, dust) {
        arms[turn] = true;
    }
    let mut goes = (0..4).filter(|turn| arms[*turn]);
    match (goes.next(), goes.next()) {
        (None, _) => [true; 4],
        // A line has two ends.
        (Some(only), None) => {
            arms[(only + 2) % 4] = true;
            arms
        }
        _ => arms,
    }
}

/// All the dust joined to this one, with how much power it gets.
fn network(world: &World, start: IVec3) -> HashMap<IVec3, u32> {
    let mut levels = HashMap::from([(start, 0)]);
    let mut waiting = vec![start];
    let mut fed = VecDeque::new();
    while let Some(dust) = waiting.pop() {
        let sides = AROUND.map(|side| match dust + side {
            from if sends(world, from, dust) => strength(world, from),
            from => filling(world, from),
        });
        let level = sides.into_iter().fold(0, u32::max);
        if level > 0 {
            levels.insert(dust, level);
            fed.push_back(dust);
        }
        for (_, next) in next_dust(world, dust) {
            levels.entry(next).or_insert_with(|| {
                waiting.push(next);
                0
            });
        }
    }
    // Nearest first: the first time is the strongest.
    while let Some(dust) = fed.pop_front() {
        let left = levels[&dust] - 1;
        for (_, next) in next_dust(world, dust) {
            if left > levels[&next] {
                levels.insert(next, left);
                fed.push_back(next);
            }
        }
    }
    levels
}

/// What a change there can reach: power goes through one block.
pub fn near(changes: &HashSet<IVec3>) -> HashSet<IVec3> {
    let mut all = HashSet::new();
    for change in changes {
        for side in AROUND {
            all.extend(AROUND.map(|next| change + side + next));
            all.insert(change + side);
        }
    }
    all
}

/// The dust that lights up or goes out, all at once, after some changes. Also
/// the comparators near dust that may have more or less power.
pub fn settle_dust(world: &World, near: &HashSet<IVec3>) -> (Vec<(IVec3, Block)>, HashSet<IVec3>) {
    let mut comparators = HashSet::new();
    let mut seen = HashSet::new();
    let mut changes = Vec::new();
    for place in near {
        if !world.block(*place).is_dust() || seen.contains(place) {
            continue;
        }
        for (dust, level) in network(world, *place) {
            let before = world.block(dust);
            let after = before.switched(level > 0);
            if !seen.insert(dust) {
                continue;
            }
            if before != after {
                changes.push((dust, after));
            }
            if !world.comparators.is_empty() {
                let near = self::near(&HashSet::from([dust]));
                comparators.extend(near.iter().filter(|p| world.comparators.contains_key(p)));
            }
        }
    }
    (changes, comparators)
}

/// Of a repeater: whether another one, or a comparator, sends power into its
/// side. It stays as it is until that ends.
pub fn is_locked(world: &World, place: IVec3) -> bool {
    let facing = world.block(place).facing();
    let side = IVec3::new(facing.z, 0, facing.x);
    world.block(place).delay().is_some()
        && [place + side, place - side].into_iter().any(|from| {
            let base = world.block(from).base();
            matches!(base, Block::RedstoneRepeater | Block::Comparator) && sends(world, from, place)
        })
}

/// What a torch, a repeater, a lamp or a rail becomes. None if it stays.
pub fn react(world: &World, place: IVec3) -> Option<Block> {
    let block = world.block(place);
    let is_on = match block.base() {
        Block::RedstoneTorch => !is_charged(world, place + holder(block)),
        Block::RedstoneRepeater if is_locked(world, place) => return None,
        Block::RedstoneRepeater => gives(world, place - block.facing(), place),
        Block::RedstoneLamp => is_powered(world, place),
        Block::PoweredRail => crate::rails::is_rail_powered(world, place),
        _ => return None,
    };
    let after = block.switched(is_on);
    (after != block).then_some(after)
}

pub fn is_extended(world: &World, piston: IVec3) -> bool {
    let facing = world.block(piston).facing();
    world.block(piston + facing) == Block::PistonHead.facing_to(facing)
}

/// What a piston pushes, nearest first. None when it is too much.
pub fn pushed(world: &World, piston: IVec3) -> Option<Vec<IVec3>> {
    let facing = world.block(piston).facing();
    let mut line = Vec::new();
    loop {
        let place = piston + facing * (line.len() as i32 + 1);
        world.chunk(crate::split(place).0)?;
        let block = world.block(place);
        if block.is_passable() {
            return Some(line);
        }
        if line.len() == MOST_PUSHED || !can_be_pushed(world, place) {
            return None;
        }
        line.push(place);
    }
}

/// What a sticky piston takes back with it, given where that is.
pub fn is_pulled(world: &World, place: IVec3) -> bool {
    !world.block(place).is_passable() && can_be_pushed(world, place)
}

fn can_be_pushed(world: &World, place: IVec3) -> bool {
    let block = world.block(place);
    let is_stuck = matches!(
        block.base(),
        Block::ShulkerBox
            | Block::BrewingStand
            | Block::Beacon
            | Block::Sign
            | Block::Door
            | Block::IronDoor
            | Block::Jukebox
            | Block::EnchantingTable
            | Block::Spawner
            | Block::Ladder
    );
    !is_stuck
        && !block.has_slots()
        && !block.is_bed()
        && !block.is_furnace()
        && !block.is_blast_proof()
        && !block.is_portal()
        && block != Block::EndPortal
        && !block.is_piston_head()
        && !(block.is_piston() && is_extended(world, place))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Chunk, Column};
    use glam::IVec2;
    use std::sync::Arc;

    /// Stone up to y = 9.
    fn floor() -> World {
        let mut world = World::default();
        let air: Column = std::array::from_fn(|_| Arc::new(Chunk::filled(Block::Air)));
        world.columns.insert(IVec2::ZERO, air);
        for i in 0..32 * 32 {
            world.set_block(IVec3::new(i % 32, 9, i / 32), Block::Stone);
        }
        world
    }

    fn at(x: i32, z: i32) -> IVec3 {
        IVec3::new(x, 10, z)
    }

    /// One step for everything. Returns how many things changed.
    fn step(world: &mut World) -> usize {
        let all: HashSet<IVec3> = (0..32 * 32 * 6)
            .map(|i| IVec3::new(i % 32, 8 + i / 1024, i / 32 % 32))
            .collect();
        let (dust, _) = settle_dust(world, &all);
        for (place, block) in &dust {
            world.set_block(*place, *block);
        }
        let changes: Vec<_> = all
            .iter()
            .filter_map(|p| Some((*p, react(world, *p)?)))
            .collect();
        let comparators = all.iter().filter_map(|place| {
            let is_one = world.block(*place).base() == Block::Comparator;
            let level = is_one.then(|| compare(world, *place, None))?;
            (world.comparators.get(place) != Some(&level)).then_some((*place, level))
        });
        for (place, level) in comparators.collect::<Vec<_>>() {
            world.comparators.insert(place, level);
            world.set_block(place, world.block(place).switched(level > 0));
        }
        for (place, block) in &changes {
            world.set_block(*place, *block);
        }
        dust.len() + changes.len()
    }

    fn wait(world: &mut World) {
        assert!((0..60).any(|_| step(world) == 0), "it never settles");
    }

    #[test]
    fn a_block_of_redstone_powers_what_touches_it_only() {
        let mut world = floor();
        for (x, block) in [
            (4, Block::RedstoneLamp),
            (5, Block::RedstoneBlock),
            (6, Block::Stone),
            (7, Block::RedstoneLamp),
        ] {
            world.set_block(at(x, 5), block);
        }
        for z in 6..25 {
            world.set_block(at(5, z), Block::Redstone);
        }
        let torch = at(5, 5) + IVec3::Y;
        world.set_block(torch, Block::RedstoneTorch);
        wait(&mut world);
        assert_eq!(world.block(at(4, 5)), Block::LitRedstoneLamp);
        assert_eq!(world.block(at(7, 5)), Block::RedstoneLamp);
        assert_eq!(world.block(torch), Block::OffRedstoneTorch);
        let is_lit = |world: &World, z| world.block(at(5, z)) == Block::LitRedstone;
        assert!((6..25).all(|z| is_lit(&world, z) == (z <= 20)));
        world.set_block(at(5, 5), Block::Air);
        wait(&mut world);
        assert!((6..25).all(|z| !is_lit(&world, z)));
        assert_eq!(world.block(at(4, 5)), Block::RedstoneLamp);
    }

    #[test]
    fn dust_carries_power_15_blocks_and_repeaters_make_it_last() {
        let mut world = floor();
        for x in 2..30 {
            world.set_block(at(x, 5), Block::Redstone);
        }
        world.set_block(at(1, 5), Block::OnLever);
        wait(&mut world);
        let is_lit = |world: &World, x: i32| world.block(at(x, 5)) == Block::LitRedstone;
        assert!((2..=16).all(|x| is_lit(&world, x)));
        assert!((17..30).all(|x| !is_lit(&world, x)));
        let repeater = Block::RedstoneRepeater.facing_to(IVec3::X);
        world.set_block(at(15, 5), repeater);
        wait(&mut world);
        assert!((2..30).all(|x| x == 15 || is_lit(&world, x)));
        // Not the other way.
        world.set_block(at(15, 5), repeater.facing_to(IVec3::NEG_X));
        wait(&mut world);
        assert!(!is_lit(&world, 16) && is_lit(&world, 14));
        world.set_block(at(1, 5), Block::Lever);
        wait(&mut world);
        assert!((2..30).all(|x| !is_lit(&world, x)));
    }

    #[test]
    fn switches_and_torches_on_walls_work_through_them() {
        let mut world = floor();
        // A lever, its wall, then a torch on the other side.
        world.set_block(at(5, 5), Block::Stone);
        let lever = Block::WallLever.facing_to(IVec3::NEG_X);
        world.set_block(at(4, 5), lever);
        let torch = Block::WallRedstoneTorch.facing_to(IVec3::X);
        world.set_block(at(6, 5), torch);
        world.set_block(at(5, 6), Block::RedstoneLamp);
        world.set_block(at(7, 5), Block::RedstoneLamp);
        wait(&mut world);
        let is_lit = |world: &World, x, z| world.block(at(x, z)).is_on();
        assert!(is_lit(&world, 7, 5) && !is_lit(&world, 5, 6));
        world.set_block(at(4, 5), lever.switched(true));
        wait(&mut world);
        assert!(!is_lit(&world, 7, 5) && is_lit(&world, 5, 6));
        assert_eq!(world.block(at(6, 5)), torch.switched(false));
    }

    #[test]
    fn dust_climbs_steps_and_lights_what_it_points_at() {
        let mut world = floor();
        world.set_block(at(1, 5), Block::OnLever);
        world.set_block(at(2, 5), Block::Redstone);
        world.set_block(at(3, 5), Block::Stone);
        world.set_block(at(3, 5) + IVec3::Y, Block::Redstone);
        world.set_block(at(4, 5), Block::Stone);
        world.set_block(at(4, 5) + IVec3::Y, Block::Redstone);
        world.set_block(at(5, 5) + IVec3::Y, Block::RedstoneLamp);
        // Beside the line, not at its end.
        world.set_block(at(4, 6) + IVec3::Y, Block::RedstoneLamp);
        wait(&mut world);
        let lamp = |world: &World, x, z| world.block(at(x, z) + IVec3::Y).is_on();
        assert!(lamp(&world, 5, 5) && !lamp(&world, 4, 6));
        // Cut by a block over the step.
        world.set_block(at(2, 5) + IVec3::Y, Block::Stone);
        wait(&mut world);
        assert!(!lamp(&world, 5, 5));
    }

    #[test]
    fn torches_are_the_opposite_of_what_holds_them() {
        let mut world = floor();
        world.set_block(at(5, 5), Block::Stone);
        world.set_block(at(5, 5) + IVec3::Y, Block::RedstoneTorch);
        world.set_block(at(5, 5) + IVec3::Y * 2, Block::RedstoneLamp);
        world.set_block(at(4, 5), Block::Redstone);
        world.set_block(at(3, 5), Block::Lever);
        wait(&mut world);
        let lamp = at(5, 5) + IVec3::Y * 2;
        assert!(world.block(lamp).is_on());
        world.set_block(at(3, 5), Block::OnLever);
        wait(&mut world);
        assert!(!world.block(lamp).is_on());
        assert_eq!(world.block(lamp - IVec3::Y), Block::OffRedstoneTorch);
    }

    #[test]
    fn comparators_keep_the_strength_and_subtract() {
        let mut world = floor();
        // Power of 11 behind, and of 14 or less beside.
        world.set_block(at(1, 5), Block::OnLever);
        for x in 2..7 {
            world.set_block(at(x, 5), Block::Redstone);
        }
        let comparator = Block::Comparator.facing_to(IVec3::X);
        world.set_block(at(7, 5), comparator);
        for x in 8..25 {
            world.set_block(at(x, 5), Block::Redstone);
        }
        wait(&mut world);
        assert_eq!(world.comparators[&at(7, 5)], 11);
        assert!(world.block(at(18, 5)).is_on() && !world.block(at(19, 5)).is_on());
        // Something stronger beside it stops it.
        world.set_block(at(7, 4), Block::Redstone);
        world.set_block(at(7, 3), Block::Redstone);
        world.set_block(at(7, 2), Block::Lever);
        wait(&mut world);
        assert_eq!(world.comparators[&at(7, 5)], 11);
        world.set_block(at(7, 2), Block::OnLever);
        wait(&mut world);
        assert_eq!(world.comparators[&at(7, 5)], 0);
        assert_eq!(world.block(at(7, 5)), comparator);
        // The other mode, with 9 beside.
        world.set_block(at(7, 2), Block::Air);
        for x in 8..13 {
            world.set_block(at(x, 3), Block::Redstone);
        }
        world.set_block(at(13, 3), Block::OnLever);
        world.set_block(at(7, 5), comparator.other_mode());
        wait(&mut world);
        assert_eq!(world.comparators[&at(7, 5)], 11 - 9);
        assert!(world.block(at(9, 5)).is_on() && !world.block(at(10, 5)).is_on());
        assert_eq!(
            world.block(at(7, 5)).other_mode(),
            comparator.switched(true)
        );
    }

    #[test]
    fn a_torch_that_turns_itself_off_is_a_clock() {
        let mut world = floor();
        world.set_block(at(5, 5), Block::Stone);
        world.set_block(at(5, 5) + IVec3::Y, Block::RedstoneTorch);
        // Down from beside the torch, and around to the block it stands on.
        world.set_block(at(6, 5), Block::Stone);
        world.set_block(at(6, 5) + IVec3::Y, Block::Redstone);
        for (x, z) in [(7, 5), (7, 6), (7, 7), (6, 7), (5, 7), (5, 6)] {
            world.set_block(at(x, z), Block::Redstone);
        }
        let torch = at(5, 5) + IVec3::Y;
        let mut seen = Vec::new();
        for _ in 0..8 {
            step(&mut world);
            seen.push(world.block(torch).is_on());
        }
        assert!(
            seen.windows(2).filter(|pair| pair[0] != pair[1]).count() > 4,
            "{seen:?}"
        );
    }

    #[test]
    fn pistons_push_12_blocks_but_not_obsidian() {
        let mut world = floor();
        let piston = at(2, 5);
        world.set_block(piston, Block::Piston.facing_to(IVec3::X));
        world.set_block(at(3, 5), Block::Lever.switched(true));
        assert!(!is_powered(&world, piston), "nothing from the front");
        world.set_block(at(2, 6), Block::OnLever);
        assert!(is_powered(&world, piston));
        for x in 3..15 {
            world.set_block(at(x, 5), Block::Stone);
        }
        assert_eq!(pushed(&world, piston).map(|line| line.len()), Some(12));
        world.set_block(at(15, 5), Block::Stone);
        assert_eq!(pushed(&world, piston), None);
        world.set_block(at(5, 5), Block::Air);
        assert_eq!(pushed(&world, piston).map(|line| line.len()), Some(2));
        for heavy in [Block::Obsidian, Block::SideHopper, Block::Beacon] {
            world.set_block(at(4, 5), heavy);
            assert_eq!(pushed(&world, piston), None);
        }
        let up = Block::Piston.facing_to(IVec3::Y);
        assert!(up.is_piston() && up.facing() == IVec3::Y);
        assert!(!is_extended(&world, piston));
        world.set_block(at(3, 5), Block::PistonHead.facing_to(IVec3::X));
        assert!(is_extended(&world, piston));
    }
}
