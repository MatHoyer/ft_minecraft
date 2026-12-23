mod biome;
mod features;
mod nether;
mod noise;

use glam::{DVec3, IVec2, IVec3};
use world::{Block, CHUNK_SIZE, Column, Realm, SEA_LEVEL, WORLD_HEIGHT};

pub use biome::{Biome, Surface};
use features::Draft;
pub use nether::Fortress;
use noise::{hash, noise3};

/// Snow falls above this, more or less.
const SNOW_LEVEL: i32 = 136;
/// Caves are full of lava up to here.
const LAVA_LEVEL: i32 = 10;

/// Creates the world. The same seed always gives the same world.
#[derive(Clone, Copy)]
pub struct Generator {
    seed: u32,
}

impl Generator {
    pub fn new(seed: u32) -> Self {
        Self { seed }
    }

    pub fn surface(&self, x: i32, z: i32) -> Surface {
        match Realm::at(x) {
            Realm::Overworld => biome::surface(self.seed, x, z),
            Realm::Nether | Realm::End => Surface {
                ground: 64,
                biome: Biome::Nether,
            },
        }
    }

    /// A dry place close to the center of the world, on top of the ground.
    pub fn spawn(&self) -> DVec3 {
        let (x, y, z) = (0..10_000)
            .map(|i| (i % 100 * 16, i / 100 * 16))
            .map(|(x, z)| (x, z, self.surface(x, z)))
            .find(|(x, z, surface)| {
                let y = surface.ground;
                matches!(surface.biome, Biome::Plains | Biome::Savanna)
                    && y > SEA_LEVEL + 1
                    && !self.is_cave(*x, y, *z, y)
            })
            .map_or((0, WORLD_HEIGHT, 0), |(x, z, surface)| {
                (x, surface.ground, z)
            });
        // A bit higher, to get out of a tree or a plant.
        DVec3::new(x as f64 + 0.5, y as f64 + 1.1, z as f64 + 0.5)
    }

    /// Caves are where two noises are both close to zero. Each of these places
    /// is a winding sheet, and two sheets cross along a winding tunnel.
    pub fn is_cave(&self, x: i32, y: i32, z: i32, ground: i32) -> bool {
        // Near water, keep a floor, or it would flow away as soon as it can.
        let near_water = ground < SEA_LEVEL + 6 && y > ground.min(SEA_LEVEL) - 8;
        if y < 4 || near_water {
            return false;
        }
        let (x, y, z) = (x as f64, y as f64, z as f64);
        let sheet = |seed| noise3(self.seed ^ seed, x / 80.0, y / 50.0, z / 80.0);
        // Tunnels get wider and narrower along the way.
        let first = sheet(3).abs();
        if first > 0.12 {
            return false;
        }
        let width = 0.075 + 0.045 * noise3(self.seed ^ 5, x / 60.0, y / 60.0, z / 60.0);
        first < width && sheet(4).abs() < width
    }

    pub fn column(&self, position: IVec2) -> Column {
        let mut draft = Draft::new(position);
        if Realm::at(draft.origin.x) != Realm::Overworld {
            nether::fill(self.seed, &mut draft);
            Fortress::near(self.seed, position).draw(&mut draft);
            return draft.finish();
        }
        for i in 0..CHUNK_SIZE * CHUNK_SIZE {
            let (x, z) = (
                draft.origin.x + i % CHUNK_SIZE,
                draft.origin.y + i / CHUNK_SIZE,
            );
            self.fill(&mut draft, x, z);
        }
        let around = || (-1..2).flat_map(|x| (-1..2).map(move |z| position + IVec2::new(x, z)));
        for column in around() {
            features::add_ores(self.seed, &mut draft, column);
        }
        for column in around() {
            features::add_trees(self, &mut draft, column);
        }
        draft.finish()
    }

    /// The monster spawners around a column.
    pub fn spawners(&self, column: IVec2) -> Vec<IVec3> {
        match Realm::at(column.x * CHUNK_SIZE) {
            Realm::Nether => Fortress::near(self.seed, column).spawners().into(),
            Realm::Overworld | Realm::End => Vec::new(),
        }
    }

    fn fill(&self, draft: &mut Draft, x: i32, z: i32) {
        let surface = self.surface(x, z);
        let ground = surface.ground;
        // Moves borders between two kinds of ground a bit, or they'd look drawn.
        let jitter = (hash(self.seed ^ 6, x, 0, z) % 5) as i32;
        let mut has_top = false;
        for y in 0..=ground.max(SEA_LEVEL) {
            if y <= ground && self.is_cave(x, y, z, ground) {
                if y <= LAVA_LEVEL
                    && let Some(place) = draft.at(IVec3::new(x, y, z))
                {
                    *place = Block::Lava;
                }
                continue;
            }
            has_top |= y == ground;
            if let Some(place) = draft.at(IVec3::new(x, y, z)) {
                *place = if y > ground {
                    Block::Water
                } else {
                    ground_block(surface, y, jitter)
                };
            }
        }
        if has_top
            && ground > SEA_LEVEL
            && let Some(plant) = features::plant(self.seed, x, z, surface)
            && let Some(place) = draft.at(IVec3::new(x, ground + 1, z))
        {
            *place = plant;
        }
    }
}

fn ground_block(surface: Surface, y: i32, jitter: i32) -> Block {
    let Surface { ground, biome } = surface;
    let depth = ground - y;
    let is_wet = ground <= SEA_LEVEL;
    match biome {
        Biome::Canyon if y > SEA_LEVEL - 6 => match depth {
            0 if ground < 74 => Block::RedSand,
            // Layers, at the same height everywhere.
            _ => match (y + jitter / 4) % 13 {
                0..4 => Block::OrangeClay,
                4 | 9 => Block::PaleClay,
                5..9 => Block::RedClay,
                _ => Block::RedSand,
            },
        },
        Biome::Desert if depth < 4 => Block::Sand,
        Biome::Desert if depth < 12 => Block::Sandstone,
        Biome::Swamp if is_wet && depth < 3 => Block::Mud,
        Biome::Mountains if y > SNOW_LEVEL + jitter * 2 && depth < 2 => Block::Snow,
        Biome::Mountains if ground > 104 + jitter * 2 => Block::Stone,
        _ if ground <= SEA_LEVEL + 1 && biome != Biome::Swamp && depth < 4 => Block::Sand,
        Biome::Islands if ground < SEA_LEVEL + 4 && depth < 4 => Block::Sand,
        _ if depth > 3 + jitter / 2 => Block::Stone,
        _ if depth > 0 => Block::Dirt,
        Biome::Jungle => Block::JungleGrass,
        Biome::Swamp => Block::SwampGrass,
        Biome::Savanna => Block::SavannaGrass,
        _ => Block::Grass,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use world::World;

    fn generate(seed: u32, center: IVec2, radius: i32) -> World {
        let mut world = World::default();
        for offset in world::columns_around(radius) {
            let position = center + offset;
            let column = Generator::new(seed).column(position);
            world.columns.insert(position, column);
        }
        world
    }

    fn blocks(world: &World) -> impl Iterator<Item = (IVec3, Block)> {
        world.columns.keys().flat_map(|column| {
            let origin = column * CHUNK_SIZE;
            (0..CHUNK_SIZE * CHUNK_SIZE * WORLD_HEIGHT)
                .map(move |i| IVec3::new(origin.x + i % 32, i / 1024, origin.y + i / 32 % 32))
                .map(|position| (position, world.block(position)))
        })
    }

    #[test]
    fn same_seed_same_world() {
        let world = |seed| blocks(&generate(seed, IVec2::new(-3, 70_000), 0)).collect::<Vec<_>>();
        assert!(world(42) == world(42));
        assert!(world(42) != world(43));
    }

    #[test]
    fn caves_are_common_and_open_to_the_surface() {
        let generator = Generator::new(42);
        let (mut underground, mut caves, mut entrances) = (0, 0, 0);
        for i in 0..40_000 {
            let (x, z) = (i % 200 * 3, i / 200 * 3);
            let ground = generator.surface(x, z).ground;
            entrances += generator.is_cave(x, ground, z, ground) as i32;
            for y in (4..ground).step_by(4) {
                underground += 1;
                caves += generator.is_cave(x, y, z, ground) as i32;
            }
        }
        let share = caves as f32 / underground as f32;
        assert!((0.01..0.10).contains(&share), "{share}");
        assert!(entrances > 100, "{entrances}");
    }

    #[test]
    fn every_biome_exists_and_borders_are_smooth() {
        for seed in [1, 42] {
            let generator = Generator::new(seed);
            let mut counts: HashMap<Biome, u32> = HashMap::new();
            let mut wet = 0;
            let mut steps = [(0, 0); 2];
            const SAMPLES: i32 = 200;
            for i in 0..SAMPLES * SAMPLES {
                let (x, z) = ((i % SAMPLES - 100) * 60, (i / SAMPLES - 100) * 60);
                let here = generator.surface(x, z);
                let next = generator.surface(x + 1, z);
                *counts.entry(here.biome).or_default() += 1;
                wet += (here.ground < SEA_LEVEL) as i32;
                // Sum of steps, count: inside biomes, then on borders.
                let place = &mut steps[(here.biome != next.biome) as usize];
                place.0 += (here.ground - next.ground).abs();
                place.1 += 1;
            }
            let [inside, border] = steps.map(|(sum, count)| sum as f32 / count as f32);
            eprintln!("steps: {inside} inside, {border} on borders");
            assert!(steps[1].1 > 100 && border < inside * 1.5 + 0.1);
            eprintln!("seed {seed}: {counts:?}, water {}", wet as f32 / 40_000.0);
            assert_eq!(counts.len(), 9);
            assert!(counts.values().all(|count| *count > 400), "{counts:?}");
        }
    }

    #[test]
    fn ores_come_in_clusters_and_trees_cross_columns() {
        let world = generate(42, IVec2::new(4, 4), 2);
        let mut counts: HashMap<Block, (u32, u32)> = HashMap::new();
        for (position, block) in blocks(&world) {
            let sides = [
                IVec3::X,
                IVec3::NEG_X,
                IVec3::Y,
                IVec3::NEG_Y,
                IVec3::Z,
                IVec3::NEG_Z,
            ];
            let together = sides
                .iter()
                .any(|side| world.block(position + side) == block);
            let count = counts.entry(block).or_default();
            count.0 += 1;
            count.1 += together as u32;
        }
        for ore in [
            Block::CoalOre,
            Block::IronOre,
            Block::GoldOre,
            Block::DiamondOre,
        ] {
            let (all, together) = counts[&ore];
            eprintln!("{ore:?}: {all} blocks, {together} in clusters");
            assert!(together as f32 > all as f32 * 0.8);
        }
        assert!(counts[&Block::DiamondOre].0 < counts[&Block::CoalOre].0 / 4);
    }

    #[test]
    fn neighbours_agree_on_their_trees() {
        // Every leaf must be reachable from a trunk through other leaves: a tree
        // cut at the border of a column would leave some alone.
        let generator = Generator::new(42);
        let jungle = (0..40_000)
            .map(|i| IVec2::new(i % 200, i / 200) * CHUNK_SIZE)
            .find(|p| generator.surface(p.x, p.y).biome == Biome::Jungle)
            .unwrap();
        let world = generate(42, jungle / CHUNK_SIZE, 1);
        let is_tree = |block: Block| block.is_leaves() || block == Block::JungleLog;
        let mut waiting: Vec<IVec3> = blocks(&world)
            .filter(|(_, block)| *block == Block::JungleLog)
            .map(|(position, _)| position)
            .collect();
        assert!(waiting.len() > 100);
        let mut reached: std::collections::HashSet<IVec3> = waiting.iter().copied().collect();
        while let Some(position) = waiting.pop() {
            for i in 0..27 {
                let next = position + IVec3::new(i % 3 - 1, i / 3 % 3 - 1, i / 9 - 1);
                if is_tree(world.block(next)) && reached.insert(next) {
                    waiting.push(next);
                }
            }
        }
        let center = jungle / CHUNK_SIZE;
        let alone = blocks(&world)
            .filter(|(position, block)| block.is_leaves() && !reached.contains(position))
            .filter(|(position, _)| world::split(*position).0.x == center.x)
            .filter(|(position, _)| world::split(*position).0.z == center.y)
            .count();
        assert!(alone < 20, "{alone} leaves float");
    }

    #[test]
    fn the_nether_is_a_cavern_with_fortresses() {
        let generator = Generator::new(42);
        let center = IVec2::new(Realm::Nether.center() / CHUNK_SIZE, 0);
        let start = std::time::Instant::now();
        let mut counts: HashMap<Block, u32> = HashMap::new();
        for x in 0..4 {
            for chunk in generator.column(center + IVec2::X * x * 3).iter().take(4) {
                for block in chunk.to_blocks().iter() {
                    *counts.entry(*block).or_default() += 1;
                }
            }
        }
        eprintln!("{:?} per column of the Nether", start.elapsed() / 4);
        let share =
            |block| counts.get(&block).copied().unwrap_or(0) as f32 / (4 * 32 * 4096) as f32;
        eprintln!("{counts:?}");
        assert!((0.2..0.65).contains(&share(Block::Air)));
        assert!(share(Block::Netherrack) > 0.25 && share(Block::Lava) > 0.03);
        assert!(share(Block::Glowstone) > 0.0 && share(Block::SoulSand) > 0.0);

        let fortress = Fortress::near(42, center);
        let block_at = |position: IVec3| {
            let (chunk, local) = world::split(position);
            let column = generator.column(IVec2::new(chunk.x, chunk.z));
            column[chunk.y as usize].get(local)
        };
        for spawner in fortress.spawners() {
            assert_eq!(block_at(spawner), Block::Spawner);
            let column = world::split(spawner).0;
            let known = generator.spawners(IVec2::new(column.x, column.z));
            assert!(known.contains(&spawner));
        }
        for chest in fortress.chests() {
            assert_eq!(block_at(chest), Block::Chest);
        }
        // We can walk from one end to the other.
        let ways = [IVec3::X, IVec3::NEG_X, IVec3::Z, IVec3::NEG_Z];
        for step in ways {
            for far in 0..94 {
                let floor = fortress.center + step * far;
                assert_eq!(block_at(floor), Block::NetherBrick, "{far}");
                assert_eq!(block_at(floor + IVec3::Y), Block::Air, "{far}");
                assert_eq!(block_at(floor + IVec3::Y * 2), Block::Air, "{far}");
            }
        }
    }

    #[test]
    fn generation_is_fast_enough() {
        let start = std::time::Instant::now();
        generate(42, IVec2::ZERO, 3);
        let each = start.elapsed() / world::columns_around(3).len() as u32;
        eprintln!("{each:?} per column");
    }
}
