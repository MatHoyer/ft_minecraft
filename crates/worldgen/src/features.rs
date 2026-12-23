//! What is added to the ground: ores, trees, plants. A tree can cross the border
//! of a column, so each column also draws the trees of its neighbours, and only
//! keeps its own blocks.

use glam::{IVec2, IVec3};
use std::sync::Arc;
use world::{
    Block, CHUNK_SIZE, CHUNK_VOLUME, COLUMN_CHUNKS, Chunk, Column, SEA_LEVEL, WORLD_HEIGHT,
};

use crate::{
    Generator,
    biome::{Biome, Surface},
    noise::hash,
};

/// A column being made.
pub struct Draft {
    pub origin: IVec2,
    pub chunks: [Box<[Block; CHUNK_VOLUME]>; COLUMN_CHUNKS],
}

impl Draft {
    pub fn new(position: IVec2) -> Self {
        Self {
            origin: position * CHUNK_SIZE,
            chunks: std::array::from_fn(|_| Box::new([Block::Air; CHUNK_VOLUME])),
        }
    }

    pub fn finish(self) -> Column {
        self.chunks
            .map(|blocks| Arc::new(Chunk::from_blocks(blocks)))
    }

    /// None if it is in another column.
    pub fn at(&mut self, position: IVec3) -> Option<&mut Block> {
        let (x, z) = (position.x - self.origin.x, position.z - self.origin.y);
        let inside = 0..CHUNK_SIZE;
        if !inside.contains(&x) || !inside.contains(&z) || !(0..WORLD_HEIGHT).contains(&position.y)
        {
            return None;
        }
        let index = (position.y % CHUNK_SIZE * CHUNK_SIZE + z) * CHUNK_SIZE + x;
        Some(&mut self.chunks[(position.y / CHUNK_SIZE) as usize][index as usize])
    }

    /// A box, both corners included.
    pub fn fill(&mut self, from: IVec3, to: IVec3, block: Block) {
        let origin = IVec3::new(self.origin.x, 0, self.origin.y);
        let last = IVec3::new(CHUNK_SIZE, WORLD_HEIGHT, CHUNK_SIZE) - 1;
        let (low, high) = (from.min(to).max(origin), from.max(to).min(origin + last));
        for y in low.y..=high.y {
            for z in low.z..=high.z {
                for x in low.x..=high.x {
                    if let Some(place) = self.at(IVec3::new(x, y, z)) {
                        *place = block;
                    }
                }
            }
        }
    }

    /// A pillar, down to the ground.
    pub fn fill_down(&mut self, mut top: IVec3, block: Block) {
        while let Some(place) = self.at(top)
            && !place.is_opaque()
        {
            *place = block;
            top.y -= 1;
        }
    }

    pub fn put_in_air(&mut self, position: IVec3, block: Block) {
        if let Some(place) = self.at(position)
            && (*place == Block::Air || place.is_plant())
        {
            *place = block;
        }
    }

    fn put_trunk(&mut self, position: IVec3, block: Block) {
        if let Some(place) = self.at(position)
            && !place.is_opaque()
        {
            *place = block;
        }
    }
}

/// Endless random numbers, always the same for a given start.
pub struct Random(u32);

impl Random {
    pub fn new(seed: u32, x: i32, y: i32, z: i32) -> Self {
        Self(hash(seed, x, y, z))
    }

    fn next(&mut self) -> u32 {
        self.0 = hash(self.0, 1, 2, 3);
        self.0
    }

    /// From `low` to `high`, included.
    pub fn range(&mut self, low: i32, high: i32) -> i32 {
        low + (self.next() % (high - low + 1) as u32) as i32
    }

    /// From 0 to 1.
    fn part(&mut self) -> f32 {
        self.next() as f32 / u32::MAX as f32
    }
}

struct Ore {
    block: Block,
    /// Clusters per column.
    clusters: i32,
    size: (i32, i32),
    highest: i32,
}

const ORES: [Ore; 7] = [
    Ore {
        block: Block::CoalOre,
        clusters: 26,
        size: (8, 20),
        highest: 130,
    },
    Ore {
        block: Block::IronOre,
        clusters: 18,
        size: (5, 12),
        highest: 80,
    },
    Ore {
        block: Block::GoldOre,
        clusters: 6,
        size: (4, 9),
        highest: 40,
    },
    Ore {
        block: Block::DiamondOre,
        clusters: 4,
        size: (3, 8),
        highest: 22,
    },
    Ore {
        block: Block::Gravel,
        clusters: 10,
        size: (30, 70),
        highest: 120,
    },
    Ore {
        block: Block::LapisOre,
        clusters: 5,
        size: (4, 9),
        highest: 34,
    },
    Ore {
        block: Block::RedstoneOre,
        clusters: 8,
        size: (4, 9),
        highest: 20,
    },
];

/// Each cluster is a little walk through the stone, one block at a time.
pub fn add_ores(seed: u32, draft: &mut Draft, column: IVec2) {
    let mut random = Random::new(seed ^ 0x0e, column.x, 0, column.y);
    let origin = column * CHUNK_SIZE;
    for ore in &ORES {
        add_ore(&mut random, draft, origin, ore, Block::Stone);
    }
    // At the bottom of rivers and lakes.
    const CLAY: Ore = Ore {
        block: Block::Clay,
        clusters: 16,
        size: (30, 60),
        highest: world::SEA_LEVEL - 1,
    };
    add_ore(&mut random, draft, origin, &CLAY, Block::Sand);
}

pub fn add_quartz(seed: u32, draft: &mut Draft) {
    const QUARTZ: Ore = Ore {
        block: Block::NetherQuartzOre,
        clusters: 20,
        size: (6, 16),
        highest: 118,
    };
    let origin = draft.origin;
    let mut random = Random::new(seed ^ 0x25, origin.x, 0, origin.y);
    add_ore(&mut random, draft, origin, &QUARTZ, Block::Netherrack);
}

fn add_ore(random: &mut Random, draft: &mut Draft, origin: IVec2, ore: &Ore, rock: Block) {
    for _ in 0..ore.clusters {
        let mut position = IVec3::new(
            origin.x + random.range(0, CHUNK_SIZE - 1),
            random.range(3, ore.highest),
            origin.y + random.range(0, CHUNK_SIZE - 1),
        );
        for _ in 0..random.range(ore.size.0, ore.size.1) {
            if let Some(place) = draft.at(position)
                && *place == rock
            {
                *place = ore.block;
            }
            let step = if random.range(0, 1) == 0 { 1 } else { -1 };
            position[random.range(0, 2) as usize] += step;
        }
    }
}

/// Small plants, one block each, so no neighbour is needed.
pub fn plant(seed: u32, x: i32, z: i32, surface: Surface) -> Option<Block> {
    use Block::*;
    let mut random = Random::new(seed ^ 0xf1, x, 0, z);
    // Flowers and mushrooms grow in groups.
    let group = crate::noise::noise2(seed ^ 0xf2, x as f64 / 14.0, z as f64 / 14.0);
    let (density, common, rare): (f32, &[Block], &[Block]) = match surface.biome {
        Biome::Islands => (0.12, &[TallGrass], &[RedFlower]),
        Biome::Plains => (0.22, &[TallGrass], &[RedFlower, YellowFlower, BlueFlower]),
        Biome::Desert => (0.008, &[DeadBush], &[DeadBush]),
        Biome::Canyon => (0.006, &[DeadBush], &[DeadBush]),
        Biome::Savanna => (0.35, &[DryGrass], &[YellowFlower]),
        Biome::Jungle => (0.4, &[TallGrass, Fern, Fern], &[RedFlower, RedMushroom]),
        Biome::Swamp => (0.2, &[TallGrass, Fern], &[BrownMushroom, BlueFlower]),
        Biome::SequoiaForest => (0.25, &[Fern], &[BrownMushroom, RedMushroom]),
        Biome::Mountains => (0.05, &[TallGrass], &[BlueFlower]),
        // The rest is under the snow.
        Biome::SnowyForest if group > 0.45 => (0.12, &[BerryBush3], &[BerryBush3]),
        Biome::SnowyForest | Biome::Nether | Biome::End => return None,
    };
    if surface.biome == Biome::Jungle && hash(seed ^ 0xf3, x, 0, z).is_multiple_of(900) {
        return Some(Melon);
    }
    if matches!(surface.biome, Biome::Plains | Biome::SequoiaForest)
        && hash(seed ^ 0xf4, x, 0, z).is_multiple_of(1600)
    {
        return Some(Pumpkin);
    }
    if surface.biome == Biome::SequoiaForest && group > 0.4 && random.part() < 0.1 {
        // Already ripe: new land doesn't change.
        return Some(BerryBush3);
    }
    if random.part() > density {
        return None;
    }
    let choices = if group > 0.35 && random.part() < 0.5 {
        rare
    } else {
        common
    };
    Some(choices[random.next() as usize % choices.len()])
}

type DrawTree = fn(&mut Draft, IVec3, &mut Random);

/// One that starts in a column.
struct Tree {
    base: IVec3,
    seed: u32,
    biome: Biome,
    draw: DrawTree,
}

impl Tree {
    /// Some oaks of plains have one, facing out.
    fn nest(&self, seed: u32) -> Option<(IVec3, Block)> {
        let luck = hash(seed ^ 0xbee, self.base.x, 0, self.base.z);
        let has_one = self.biome == Biome::Plains && luck.is_multiple_of(16);
        let out = world::FACINGS[(luck >> 8) as usize % 4];
        let place = self.base + IVec3::Y * 2 + out;
        has_one.then(|| (place, Block::BeeNest.facing_to(out)))
    }
}

/// The nests of bees that come with a column.
pub fn nests(generator: &Generator, column: IVec2) -> Vec<IVec3> {
    trees(generator, column)
        .iter()
        .filter_map(|tree| tree.nest(generator.seed))
        .map(|(place, _)| place)
        .collect()
}

/// Draws all trees that start in a column.
pub fn add_trees(generator: &Generator, draft: &mut Draft, column: IVec2) {
    for tree in trees(generator, column) {
        // Before the leaves, that go around it.
        if let Some((place, nest)) = tree.nest(generator.seed) {
            draft.put_in_air(place, nest);
        }
        (tree.draw)(draft, tree.base, &mut Random(tree.seed));
        if tree.biome == Biome::Jungle {
            hang_cocoa(draft, tree.base, &mut Random(tree.seed ^ 0xc0));
        }
    }
}

fn trees(generator: &Generator, column: IVec2) -> Vec<Tree> {
    const MAX_TREES: i32 = 14;
    let mut random = Random::new(generator.seed ^ 0x7e, column.x, 0, column.y);
    let origin = column * CHUNK_SIZE;
    let mut roots: Vec<IVec2> = Vec::new();
    let mut trees = Vec::new();
    for _ in 0..MAX_TREES {
        let root = origin
            + IVec2::new(
                random.range(0, CHUNK_SIZE - 1),
                random.range(0, CHUNK_SIZE - 1),
            );
        let (chance, seed) = (random.part(), random.next());
        if roots
            .iter()
            .any(|other| (other - root).length_squared() < 16)
        {
            continue;
        }
        let surface = generator.surface(root.x, root.y);
        let (share, draw): (f32, DrawTree) = match surface.biome {
            Biome::Islands => (0.3, palm),
            Biome::Plains => (0.12, oak),
            Biome::Desert => (0.35, cactus),
            Biome::Canyon => (0.05, cactus),
            Biome::Savanna => (0.15, acacia),
            Biome::Jungle => (0.95, jungle_tree),
            Biome::Swamp => (0.35, swamp_oak),
            Biome::SequoiaForest | Biome::SnowyForest => (0.7, sequoia),
            Biome::Mountains if surface.ground < 115 => (0.25, sequoia),
            Biome::Mountains | Biome::Nether | Biome::End => continue,
        };
        let is_wet = surface.ground <= SEA_LEVEL;
        if chance > share
            || is_wet
            || generator.is_cave(root.x, surface.ground, root.y, surface.ground)
        {
            continue;
        }
        roots.push(root);
        trees.push(Tree {
            base: IVec3::new(root.x, surface.ground + 1, root.y),
            seed,
            biome: surface.biome,
            draw,
        });
    }
    trees
}

/// On one jungle trunk out of 5, low enough to be reached. Always ripe: those
/// that grow would make new land change.
fn hang_cocoa(draft: &mut Draft, base: IVec3, random: &mut Random) {
    if random.range(0, 4) > 0 {
        return;
    }
    for y in 2..5 {
        for side in world::FACINGS {
            if random.range(0, 3) == 0 {
                let pod = Block::CocoaRipe.facing_to(side);
                draft.put_in_air(base + IVec3::Y * y + side, pod);
            }
        }
    }
}

/// On the highest leaves above each of these places, on the ground.
pub fn cover_trees(draft: &mut Draft, places: &[IVec3]) {
    const TALLEST: i32 = 40;
    for place in places {
        let above = (1..TALLEST).rev().map(|y| place + IVec3::Y * y);
        let is_there = |at: &IVec3| draft.at(*at).is_some_and(|block| *block != Block::Air);
        if let Some(top) = above.into_iter().find(is_there)
            && draft.at(top).is_some_and(|block| block.is_leaves())
        {
            draft.put_in_air(top + IVec3::Y, Block::SnowLayer);
        }
    }
}

/// The tree a sapling grows into, from its lowest trunk. Empty for the rest.
pub fn tree(sapling: Block, base: IVec3, seed: u32) -> Vec<(IVec3, Block)> {
    let draw: fn(&mut Draft, IVec3, &mut Random) = match sapling {
        Block::ChorusFlower => return crate::end::chorus(base, seed),
        Block::OakSapling => oak,
        Block::JungleSapling => jungle_tree,
        Block::SequoiaSapling => sequoia,
        Block::AcaciaSapling => acacia,
        _ => return Vec::new(),
    };
    // In the middle of an empty column.
    let middle = IVec3::new(CHUNK_SIZE / 2, 4, CHUNK_SIZE / 2);
    let mut draft = Draft::new(IVec2::ZERO);
    draw(&mut draft, middle, &mut Random(seed));
    (0..CHUNK_SIZE * CHUNK_SIZE * CHUNK_SIZE * 2)
        .filter_map(|i| {
            let (y, z) = (i / CHUNK_SIZE / CHUNK_SIZE, i / CHUNK_SIZE % CHUNK_SIZE);
            let place = IVec3::new(i % CHUNK_SIZE, y, z);
            let block = *draft.at(place)?;
            (block != Block::Air).then_some((base + place - middle, block))
        })
        .collect()
}

/// A ball of leaves, more or less flat, with holes near its surface.
fn leaves(draft: &mut Draft, center: IVec3, radius: IVec3, block: Block, density: f32, salt: u32) {
    for y in -radius.y..=radius.y {
        for z in -radius.z..=radius.z {
            for x in -radius.x..=radius.x {
                let offset = IVec3::new(x, y, z);
                let distance = (offset.as_vec3() / (radius.as_vec3() + 0.4)).length();
                let position = center + offset;
                let luck = hash(salt, position.x, position.y, position.z) as f32 / u32::MAX as f32;
                if distance < 0.6 || distance <= 1.0 && luck < density {
                    draft.put_in_air(position, block);
                }
            }
        }
    }
}

fn oak(draft: &mut Draft, base: IVec3, random: &mut Random) {
    let height = random.range(4, 8);
    let wide = random.range(2, 3);
    let radius = IVec3::new(wide, random.range(2, 3), wide);
    let density = 0.55 + random.part() * 0.45;
    let top = base + IVec3::Y * height;
    leaves(draft, top, radius, Block::OakLeaves, density, random.next());
    for y in 0..height {
        draft.put_trunk(base + IVec3::Y * y, Block::OakLog);
    }
}

fn swamp_oak(draft: &mut Draft, base: IVec3, random: &mut Random) {
    let height = random.range(4, 6);
    let wide = random.range(3, 5);
    let top = base + IVec3::Y * height;
    let salt = random.next();
    leaves(
        draft,
        top,
        IVec3::new(wide, 1, wide),
        Block::OakLeaves,
        0.75,
        salt,
    );
    // Vines hang from the edge.
    for _ in 0..random.range(6, 14) {
        let (x, z) = (random.range(-wide, wide), random.range(-wide, wide));
        if x * x + z * z <= wide * wide && x * x + z * z > 3 {
            for y in 1..=random.range(1, 3) {
                draft.put_in_air(top + IVec3::new(x, -y, z), Block::OakLeaves);
            }
        }
    }
    for y in 0..height {
        draft.put_trunk(base + IVec3::Y * y, Block::OakLog);
    }
}

fn jungle_tree(draft: &mut Draft, base: IVec3, random: &mut Random) {
    let height = random.range(7, 24);
    let wide = 2 + height / 7 + random.range(0, 1);
    let density = 0.6 + random.part() * 0.4;
    let salt = random.next();
    let mut crown = |center, wide| {
        let radius = IVec3::new(wide, 2, wide);
        leaves(draft, center, radius, Block::JungleLeaves, density, salt);
    };
    crown(base + IVec3::Y * height, wide);
    // Tall ones have branches on the way up.
    let mut branches = Vec::new();
    for y in (height / 2..height - 3).step_by(4) {
        let side = IVec3::new(random.range(-3, 3), 0, random.range(-3, 3));
        crown(base + IVec3::Y * y + side, 2);
        branches.push((y - 1, side));
    }
    for (y, side) in branches {
        for step in 0..=3 {
            draft.put_trunk(base + IVec3::Y * y + side * step / 3, Block::JungleLog);
        }
    }
    for y in 0..height {
        draft.put_trunk(base + IVec3::Y * y, Block::JungleLog);
    }
}

fn sequoia(draft: &mut Draft, base: IVec3, random: &mut Random) {
    let height = random.range(12, 34);
    let bare = height / random.range(3, 5);
    let widest = 2.0 + height as f32 / 9.0 + random.part();
    let density = 0.65 + random.part() * 0.35;
    let salt = random.next();
    for y in bare..height + 2 {
        // A cone, with branches that go out and in again.
        let up = (y - bare) as f32 / (height + 2 - bare) as f32;
        let wave = if y % 3 == 0 { 1.0 } else { 0.55 };
        let radius = (widest * (1.0 - up) * wave).round() as i32;
        let center = base + IVec3::Y * y;
        let disk = IVec3::new(radius, 0, radius);
        leaves(draft, center, disk, Block::SequoiaLeaves, density, salt);
    }
    // Tall ones have a trunk of 4 blocks, that goes down on slopes.
    let trunk = if height > 20 { 2 } else { 1 };
    for y in -3..height {
        for i in 0..trunk * trunk {
            let place = base + IVec3::new(i % trunk, y, i / trunk);
            draft.put_trunk(place, Block::SequoiaLog);
        }
    }
}

fn acacia(draft: &mut Draft, base: IVec3, random: &mut Random) {
    let height = random.range(5, 8);
    let bend = random.range(2, height - 2);
    let lean = [IVec3::X, IVec3::NEG_X, IVec3::Z, IVec3::NEG_Z][random.range(0, 3) as usize];
    let wide = random.range(3, 5);
    let mut position = base;
    for y in 0..height {
        draft.put_trunk(position, Block::AcaciaLog);
        if y >= bend {
            position += lean;
            draft.put_trunk(position, Block::AcaciaLog);
        }
        position += IVec3::Y;
    }
    let salt = random.next();
    leaves(
        draft,
        position,
        IVec3::new(wide, 0, wide),
        Block::AcaciaLeaves,
        0.9,
        salt,
    );
    let above = IVec3::new(wide - 2, 0, wide - 2);
    leaves(
        draft,
        position + IVec3::Y,
        above,
        Block::AcaciaLeaves,
        0.9,
        salt,
    );
}

fn palm(draft: &mut Draft, base: IVec3, random: &mut Random) {
    let height = random.range(5, 9);
    let lean = IVec3::new(random.range(-1, 1), 0, random.range(-1, 1));
    let place = |y: i32| base + IVec3::Y * y + lean * (y * 2 / height);
    for y in 0..height {
        draft.put_trunk(place(y), Block::JungleLog);
    }
    let top = place(height - 1) + IVec3::Y;
    draft.put_in_air(top, Block::JungleLeaves);
    let length = random.range(3, 4);
    for side in [
        IVec3::new(1, 0, 0),
        IVec3::new(-1, 0, 0),
        IVec3::new(0, 0, 1),
        IVec3::new(0, 0, -1),
        IVec3::new(1, 0, 1),
        IVec3::new(-1, 0, 1),
        IVec3::new(1, 0, -1),
        IVec3::new(-1, 0, -1),
    ] {
        for step in 1..=length {
            // Leaves fall at their end.
            let down = if step == length {
                IVec3::Y
            } else {
                IVec3::ZERO
            };
            draft.put_in_air(top + side * step - down, Block::JungleLeaves);
        }
    }
}

fn cactus(draft: &mut Draft, base: IVec3, random: &mut Random) {
    for y in 0..random.range(1, 4) {
        draft.put_in_air(base + IVec3::Y * y, Block::Cactus);
    }
}
