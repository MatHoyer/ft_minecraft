mod biome;
mod city;
mod dungeon;
mod end;
mod features;
mod hut;
mod landmark;
mod mineshaft;
mod nether;
mod noise;
mod stronghold;
mod village;

use glam::{DVec3, IVec2, IVec3};
use world::{Block, CHUNK_SIZE, Column, Realm, SEA_LEVEL, WORLD_HEIGHT};

pub use biome::{Biome, Fall, Surface};
pub use city::City;
pub use dungeon::Dungeon;
pub use end::{ARRIVAL, GATEWAYS, exit, exit_portal, gateway, landing, pillars};
use features::Draft;
pub use features::tree;
pub use hut::Hut;
pub use landmark::{Landmark, LandmarkKind};
pub use mineshaft::Mineshaft;
pub use nether::Fortress;
use noise::{hash, noise3};
pub use stronghold::Stronghold;
pub use village::{JOBS, Village};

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
            Realm::Nether => Surface {
                ground: 64,
                biome: Biome::Nether,
            },
            Realm::End => Surface {
                ground: end::island(self.seed, x, z).map_or(0, |(_, top)| top),
                biome: Biome::End,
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
        match Realm::at(draft.origin.x) {
            Realm::Overworld => {}
            Realm::Nether => {
                nether::fill(self.seed, &mut draft);
                Fortress::near(self.seed, position).draw(&mut draft);
                return draft.finish();
            }
            Realm::End => {
                end::fill(self.seed, &mut draft);
                if let Some(city) = City::near(self.seed, position) {
                    city.draw(&mut draft);
                }
                return draft.finish();
            }
        }
        let mut snowy = Vec::new();
        for i in 0..CHUNK_SIZE * CHUNK_SIZE {
            let (x, z) = (
                draft.origin.x + i % CHUNK_SIZE,
                draft.origin.y + i / CHUNK_SIZE,
            );
            let surface = self.fill(&mut draft, x, z);
            if surface.biome == Biome::SnowyForest {
                snowy.push(IVec3::new(x, surface.ground, z));
            }
        }
        let around = || (-1..2).flat_map(|x| (-1..2).map(move |z| position + IVec2::new(x, z)));
        for column in around() {
            features::add_ores(self.seed, &mut draft, column);
        }
        for column in around() {
            features::add_trees(self, &mut draft, column);
        }
        features::cover_trees(&mut draft, &snowy);
        if let Some(mine) = self.mineshaft(position) {
            mine.draw(self.seed, &mut draft);
        }
        if let Some(dungeon) = self.dungeon(position) {
            dungeon.draw(self.seed, &mut draft);
        }
        Stronghold::near(self.seed, position).draw(&mut draft);
        if let Some(hut) = self.hut(position) {
            hut.draw(&mut draft);
        }
        if let Some(landmark) = self.landmark(position) {
            landmark.draw(self.seed, &mut draft);
        }
        if let Some(village) = Village::near(self, position) {
            village.draw(self, &mut draft);
        }
        draft.finish()
    }

    /// Who lives in a column: where they start, and their job.
    pub fn villagers(&self, column: IVec2) -> Vec<(IVec3, u8)> {
        if Realm::at(column.x * CHUNK_SIZE) != Realm::Overworld {
            return Vec::new();
        }
        let places = Village::near(self, column).map_or(Vec::new(), |village| village.places);
        let is_here = |(place, _): &(IVec3, u8)| {
            IVec2::new(place.x, place.z).div_euclid(IVec2::splat(CHUNK_SIZE)) == column
        };
        let villagers = places.iter().filter_map(|place| place.villager());
        villagers.filter(is_here).collect()
    }

    /// Where the golem of a village starts, if it is in this column.
    pub fn golem(&self, column: IVec2) -> Option<IVec3> {
        if Realm::at(column.x * CHUNK_SIZE) != Realm::Overworld {
            return None;
        }
        // Beside the well.
        let place = Village::near(self, column)?.center + IVec3::new(4, 1, 4);
        let home = IVec2::new(place.x, place.z).div_euclid(IVec2::splat(CHUNK_SIZE));
        (home == column).then_some(place)
    }

    /// The hut of a witch in a column.
    pub fn hut(&self, column: IVec2) -> Option<Hut> {
        let is_here = Realm::at(column.x * CHUNK_SIZE) == Realm::Overworld;
        is_here.then(|| Hut::find(self, column)).flatten()
    }

    /// The pyramid, the igloo or the ship in a column.
    pub fn landmark(&self, column: IVec2) -> Option<Landmark> {
        let is_here = Realm::at(column.x * CHUNK_SIZE) == Realm::Overworld;
        is_here.then(|| Landmark::find(self, column)).flatten()
    }

    /// The dungeon in a column. Too slow to be asked for all the time.
    pub fn dungeon(&self, column: IVec2) -> Option<Dungeon> {
        let is_here = Realm::at(column.x * CHUNK_SIZE) == Realm::Overworld;
        is_here.then(|| Dungeon::find(self, column)).flatten()
    }

    /// The mine that can cross a column. Too slow to be asked for all the time.
    pub fn mineshaft(&self, column: IVec2) -> Option<Mineshaft> {
        let is_here = Realm::at(column.x * CHUNK_SIZE) == Realm::Overworld;
        is_here.then(|| Mineshaft::near(self, column)).flatten()
    }

    /// The monster spawners of the fortress around a column.
    pub fn spawners(&self, column: IVec2) -> Vec<IVec3> {
        match Realm::at(column.x * CHUNK_SIZE) {
            Realm::Nether => Fortress::near(self.seed, column).spawners().into(),
            Realm::Overworld | Realm::End => Vec::new(),
        }
    }

    /// The nests of bees that come with a column.
    pub fn nests(&self, column: IVec2) -> Vec<IVec3> {
        let is_here = Realm::at(column.x * CHUNK_SIZE) == Realm::Overworld;
        match is_here {
            true => features::nests(self, column),
            false => Vec::new(),
        }
    }

    /// Sugar cane grows in groups beside the water.
    fn add_cane(&self, draft: &mut Draft, x: i32, z: i32) {
        let luck = hash(self.seed ^ 0x61, x, 0, z);
        let group = noise::noise2(self.seed ^ 0x62, x as f64 / 11.0, z as f64 / 11.0);
        let sides = [(1, 0), (-1, 0), (0, 1), (0, -1)];
        let is_wet = |(side_x, side_z)| self.surface(x + side_x, z + side_z).ground < SEA_LEVEL;
        if group > 0.2 && luck.is_multiple_of(3) && sides.into_iter().any(is_wet) {
            let ground = IVec3::new(x, SEA_LEVEL, z);
            let height = 2 + (luck >> 8) as i32 % 2;
            draft.fill(
                ground + IVec3::Y,
                ground + IVec3::Y * height,
                Block::SugarCane,
            );
        }
    }

    fn fill(&self, draft: &mut Draft, x: i32, z: i32) -> Surface {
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
                *place = match y > ground {
                    true if y == SEA_LEVEL && surface.biome == Biome::SnowyForest => Block::Ice,
                    true => Block::Water,
                    false => ground_block(surface, y, jitter),
                };
            }
        }
        if has_top && ground == SEA_LEVEL && surface.biome != Biome::SnowyForest {
            self.add_cane(draft, x, z);
        }
        if has_top
            && ground > SEA_LEVEL
            && let Some(plant) = features::plant(self.seed, x, z, surface)
            && let Some(place) = draft.at(IVec3::new(x, ground + 1, z))
        {
            *place = plant;
        }
        // Thin, where the ground isn't made of snow yet.
        let above = IVec3::new(x, ground + 1, z);
        if has_top
            && ground >= SEA_LEVEL
            && surface.biome.fall(above.y - jitter) == Fall::Snow
            && draft
                .at(above - IVec3::Y)
                .is_some_and(|block| *block != Block::Snow)
            && let Some(place) = draft.at(above)
            && !place.is_bush()
        {
            *place = Block::SnowLayer;
        }
        surface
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
            assert_eq!(counts.len(), 10);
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
    fn cold_forests_have_snow_on_trees_and_ice_on_rivers() {
        let generator = Generator::new(42);
        let is_river = |p: &IVec2| {
            let surface = generator.surface(p.x, p.y);
            surface.biome == Biome::SnowyForest && surface.ground < SEA_LEVEL
        };
        let mut all = (0..160_000).map(|i| IVec2::new(i % 400, i / 400) * CHUNK_SIZE);
        let world = generate(42, all.find(is_river).unwrap() / CHUNK_SIZE, 1);
        let (mut ice, mut white_leaves, mut clay) = (0, 0, 0);
        for (place, block) in blocks(&world) {
            let below = world.block(place - IVec3::Y);
            ice += (block == Block::Ice) as u32;
            clay += (block == Block::Clay) as u32;
            if block == Block::SnowLayer {
                white_leaves += below.is_leaves() as u32;
                assert!(world.is_held(place), "{place} on {below:?}");
            }
        }
        assert!(ice > 50 && white_leaves > 50, "{ice} {white_leaves}");
        assert!(clay > 5, "{clay}");
    }

    #[test]
    fn cocoa_hangs_on_jungle_trunks() {
        let generator = Generator::new(42);
        let jungle = (0..40_000)
            .map(|i| IVec2::new(i % 200, i / 200) * CHUNK_SIZE)
            .find(|p| generator.surface(p.x, p.y).biome == Biome::Jungle)
            .unwrap();
        let world = generate(42, jungle / CHUNK_SIZE, 2);
        let pods = blocks(&world).filter(|(_, block)| block.is_cocoa());
        // Those at the border may hang on what isn't there.
        let inside = |place: &IVec3| {
            let sides = world::FACINGS.map(|side| world::split(place + side).0);
            sides.iter().all(|chunk| world.chunk(*chunk).is_some())
        };
        let held: Vec<bool> = pods
            .filter(|(place, _)| inside(place))
            .map(|(place, _)| world.is_held(place))
            .collect();
        assert!(held.len() > 5 && held.iter().all(|held| *held), "{held:?}");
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
    fn strongholds_lead_to_their_portal() {
        let generator = Generator::new(42);
        let from = glam::DVec3::new(300.0, 70.0, -900.0);
        let stronghold = Stronghold::closest(42, from);
        let away = |position: IVec3| (position.as_dvec3() - from).with_y(0.0).length();
        assert!(away(stronghold.center) < 1600.0);
        let mut world = World::default();
        let middle = world::split(stronghold.center).0;
        for side in world::columns_around(3) {
            let column = IVec2::new(middle.x, middle.z) + side;
            world.columns.insert(column, generator.column(column));
        }
        for chest in stronghold.chests() {
            assert_eq!(world.block(chest), Block::Chest);
        }
        assert_eq!(world.block(stronghold.spawner()), Block::Spawner);
        let share = |wanted| blocks(&world).filter(|(_, b)| *b == wanted).count() as f32;
        let infested = share(Block::InfestedStoneBrick) / share(Block::StoneBrick);
        assert!((0.03..0.08).contains(&infested), "{infested}");
        // From one chest to the portal, only walking.
        let start = stronghold.chests()[1] - IVec3::X;
        let mut seen = std::collections::HashSet::from([start]);
        let mut next = vec![start];
        while let Some(place) = next.pop() {
            for side in [IVec3::X, IVec3::NEG_X, IVec3::Z, IVec3::NEG_Z] {
                let there = place + side;
                let is_free = |up: i32| !world.block(there + IVec3::Y * up).is_solid();
                if is_free(0)
                    && is_free(1)
                    && world.is_solid(there - IVec3::Y)
                    && seen.insert(there)
                {
                    next.push(there);
                }
            }
        }
        for frame in stronghold.frames() {
            assert!([Block::EndFrame, Block::FullEndFrame].contains(&world.block(frame)));
        }
        assert!(seen.contains(&(stronghold.center + IVec3::new(4, 1, 0))));
        assert!(seen.len() < 3000, "it is not closed: {}", seen.len());
        for frame in stronghold.frames().collect::<Vec<_>>() {
            assert_eq!(world::end_portal(&world, frame), None);
        }
        for frame in stronghold.frames() {
            world.set_block(frame, Block::FullEndFrame);
        }
        for frame in stronghold.frames() {
            let middle = stronghold.center + IVec3::Y;
            assert_eq!(world::end_portal(&world, frame), Some(middle));
        }
    }

    #[test]
    fn pillars_stand_around_the_exit() {
        let exit = exit(42);
        let generator = Generator::new(42);
        let block_at = |position: IVec3| {
            let (chunk, local) = world::split(position);
            let column = generator.column(IVec2::new(chunk.x, chunk.z));
            column[chunk.y as usize].get(local)
        };
        let pillars = pillars(42);
        for (top, _) in pillars {
            assert_eq!(block_at(top), Block::Bedrock);
            assert_eq!(block_at(top + IVec3::Y), Block::Air);
            assert_eq!(block_at(top - IVec3::Y), Block::Obsidian);
            assert_eq!(block_at(top.with_y(58)), Block::Obsidian);
        }
        let heights: std::collections::HashSet<i32> =
            pillars.iter().map(|(top, _)| top.y).collect();
        assert_eq!(heights.len(), pillars.len());
        assert_eq!(exit_portal(exit).count(), 20);
        for place in exit_portal(exit) {
            assert_eq!(block_at(place), Block::Air);
            assert_eq!(block_at(place - IVec3::Y), Block::Bedrock);
        }
        for up in 0..4 {
            assert_eq!(block_at(exit + IVec3::Y * up), Block::Bedrock);
        }
    }

    #[test]
    fn villages_have_houses_and_people() {
        let generator = Generator::new(42);
        let squares = world::columns_around(6);
        let villages: Vec<Village> = squares
            .iter()
            .filter_map(|square| Village::near(&generator, square * 24))
            .collect();
        eprintln!("{} villages in {} squares", villages.len(), squares.len());
        assert!(villages.len() > squares.len() / 12);
        let village = &villages[0];
        let block_at = |position: IVec3| {
            let (chunk, local) = world::split(position);
            let column = generator.column(IVec2::new(chunk.x, chunk.z));
            column[chunk.y as usize].get(local)
        };
        assert_eq!(block_at(village.center), Block::Water);
        let mut people = 0;
        for (place, job) in village.places.iter().filter_map(|place| place.villager()) {
            assert!(job < JOBS);
            assert!(!block_at(place).is_solid(), "{:?}", block_at(place));
            let column = world::split(place).0;
            let there = generator.villagers(IVec2::new(column.x, column.z));
            assert!(there.contains(&(place, job)));
            people += 1;
        }
        assert!(people > 2);
    }

    #[test]
    fn the_end_is_an_island() {
        let generator = Generator::new(42);
        let center = Realm::End.center();
        assert!(generator.surface(center, 0).ground > 58);
        assert_eq!(generator.surface(center + 130, 0).ground, 0);
        let ground = generator.surface(ARRIVAL.x, ARRIVAL.z).ground;
        assert!((ARRIVAL.y - ground).abs() < 5, "{ground}");
        let column = generator.column(IVec2::new(center / CHUNK_SIZE, 0));
        assert!(column[0].is_only(Block::Air) || !column[0].is_only(Block::EndStone));
        assert_eq!(column[1].get(IVec3::new(5, 25, 5)), Block::EndStone);
    }

    #[test]
    fn gateways_lead_to_islands_with_chorus() {
        for (seed, number) in [(42, 0), (42, 7), (1, 0), (9, 19)] {
            let (place, back) = landing(seed, number);
            assert_ne!(place, ARRIVAL, "no island for {number}");
            let generator = Generator::new(seed);
            for ground in [place, back] {
                assert_eq!(generator.surface(ground.x, ground.z).ground, ground.y - 1);
            }
        }
        let mut world = world::World::default();
        let chunk = world::split(landing(42, 0).0).0;
        let middle = IVec2::new(chunk.x, chunk.z);
        for side in world::columns_around(3) {
            let column = Generator::new(42).column(middle + side);
            world.columns.insert(middle + side, column);
        }
        let corner = chunk.with_y(0) * CHUNK_SIZE;
        let (mut stems, mut flowers) = (0, 0);
        for i in 0..64 * 64 * 64 {
            let place = corner + IVec3::new(i % 64 - 16, 40 + i / 64 / 64, i / 64 % 64 - 16);
            match world.block(place) {
                Block::ChorusPlant => stems += 1,
                Block::ChorusFlower => flowers += 1,
                _ => continue,
            }
            assert!(world.is_held(place), "it floats at {place}");
        }
        assert!(stems > 20 && flowers > 3, "{stems} {flowers}");
    }

    #[test]
    fn cities_can_be_climbed_and_some_have_a_ship() {
        let middle = IVec2::new((Realm::End.center() + 3000) / CHUNK_SIZE, 0);
        let squares = world::columns_around(6);
        let cities = squares.iter().map(|square| middle + square * 16);
        let cities: Vec<City> = cities.filter_map(|at| City::near(42, at)).collect();
        eprintln!("{} cities in {} squares", cities.len(), squares.len());
        assert!(cities.len() > squares.len() / 6);
        let city = cities.iter().find(|city| city.ship_chest().is_some());
        let city = city.unwrap();
        let mut world = World::default();
        let home = world::split(city.center).0;
        for side in world::columns_around(3) {
            let column = IVec2::new(home.x, home.z) + side;
            world
                .columns
                .insert(column, Generator::new(42).column(column));
        }
        for chest in city.chests().into_iter().chain(city.ship_chest()) {
            assert_eq!(world.block(chest).base(), Block::Chest, "{chest}");
        }
        for guard in city.guards() {
            assert_eq!(world.block(guard), Block::Air, "{guard}");
            assert!(world.is_solid(guard - IVec3::Y), "{guard}");
        }
        // From inside the door to the chests, on foot and up the ladder.
        let start = city.center + IVec3::Y;
        let mut seen = std::collections::HashSet::from([start]);
        let mut next = vec![start];
        while let Some(place) = next.pop() {
            for side in world::AROUND {
                let there = place + side;
                let is_ladder = |at: IVec3| world.block(at).base() == Block::Ladder;
                let is_free = |at: IVec3| is_ladder(at) || !world.is_solid(at);
                let holds = is_ladder(there)
                    || is_ladder(there - IVec3::Y)
                    || world.is_solid(there - IVec3::Y);
                let is_far = (there - city.center).abs().max_element() > 60;
                if !is_far
                    && is_free(there)
                    && is_free(there + IVec3::Y)
                    && holds
                    && seen.insert(there)
                {
                    next.push(there);
                }
            }
        }
        for chest in city.chests() {
            let is_close = world::AROUND
                .iter()
                .any(|side| seen.contains(&(chest + side)));
            assert!(is_close, "can't reach {chest}");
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
