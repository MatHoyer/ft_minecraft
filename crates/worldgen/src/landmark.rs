//! What is left of those who came before: pyramids in deserts, igloos in the
//! snow, temples in jungles, and ships at the bottom of the sea. There are chests in all of them.

use glam::{IVec2, IVec3};
use world::{Block, CHUNK_SIZE, FACINGS, SEA_LEVEL, WORLD_HEIGHT};

use crate::{
    Biome, Generator, Village,
    features::{Draft, Random},
    noise::hash,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LandmarkKind {
    Pyramid,
    Igloo,
    Wreck,
    Temple,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Landmark {
    pub kind: LandmarkKind,
    /// The middle of its floor.
    pub center: IVec3,
    /// Toward its door, or its bow.
    pub front: IVec3,
}

/// From the middle of a pyramid to its sides. It is as high.
const PYRAMID: i32 = 10;
/// From its floor to the one of the hidden room.
const PIT: i32 = 12;
/// Of the snow of an igloo.
const DOME: i32 = 4;
/// From its floor to the one of its cellar.
const CELLAR: i32 = 9;
/// Half of the length of a ship.
const SHIP: i32 = 8;
/// From the middle of a temple to its front, and from its floor to the one
/// under it.
const TEMPLE: i32 = 6;
const VAULT: i32 = 6;

impl Landmark {
    /// The one in this column, if there is one. All of it is inside.
    pub(crate) fn find(generator: &Generator, column: IVec2) -> Option<Self> {
        const RARITY: i32 = 22;
        /// Between the highest and the lowest ground under it.
        const STEEPEST: i32 = 5;
        let mut random = Random::new(generator.seed ^ 0xe3, column.x, 0, column.y);
        if random.range(1, RARITY) > 1 {
            return None;
        }
        let origin = column * CHUNK_SIZE;
        let margin = PYRAMID + 2;
        let mut along = |origin: i32| origin + random.range(margin, CHUNK_SIZE - 1 - margin);
        let (x, z) = (along(origin.x), along(origin.y));
        let surface = generator.surface(x, z);
        let ground = surface.ground;
        let (kind, half) = match surface.biome {
            // Deep enough to hide its deck.
            _ if ground < SEA_LEVEL - 7 => (LandmarkKind::Wreck, SHIP),
            Biome::Desert if ground > SEA_LEVEL + 1 => (LandmarkKind::Pyramid, PYRAMID),
            Biome::SnowyForest if ground > SEA_LEVEL + 1 => (LandmarkKind::Igloo, DOME),
            Biome::Jungle if ground > SEA_LEVEL + 1 => (LandmarkKind::Temple, TEMPLE),
            _ => return None,
        };
        let corners = [(-1, -1), (-1, 1), (1, -1), (1, 1)];
        let is_flat = corners.into_iter().all(|(side_x, side_z)| {
            let corner = generator.surface(x + side_x * half, z + side_z * half);
            (corner.ground - ground).abs() <= STEEPEST
        });
        let center = IVec3::new(x, ground, z);
        let is_alone = Village::near(generator, column).is_none_or(|village| {
            let away = (village.center - center).with_y(0);
            away.abs().max_element() > 70
        });
        (is_flat && is_alone).then(|| Self {
            kind,
            center,
            front: FACINGS[random.range(0, 3) as usize],
        })
    }

    fn across(&self) -> IVec3 {
        IVec3::new(self.front.z, 0, self.front.x)
    }

    pub fn chests(&self) -> Vec<IVec3> {
        let (center, front, across, up) = (self.center, self.front, self.across(), IVec3::Y);
        match self.kind {
            LandmarkKind::Pyramid => {
                let sides = FACINGS.map(|side| center - up * (PIT - 1) + side * 2);
                sides.into()
            }
            LandmarkKind::Igloo => vec![center - up * (CELLAR - 1) + front * 2 + across],
            LandmarkKind::Wreck => [5, -5].map(|along| center + front * along + up).into(),
            // The second one is behind a wall.
            LandmarkKind::Temple => [(2, -4), (-2, -3)]
                .map(|(along, side)| center + front * along + across * side - up * (VAULT - 1))
                .into(),
        }
    }

    pub(crate) fn draw(&self, seed: u32, draft: &mut Draft) {
        match self.kind {
            LandmarkKind::Pyramid => self.draw_pyramid(draft),
            LandmarkKind::Igloo => self.draw_igloo(draft),
            LandmarkKind::Wreck => self.draw_wreck(seed, draft),
            LandmarkKind::Temple => self.draw_temple(seed, draft),
        }
        for chest in self.chests() {
            // Toward the middle, or the walls would hide their front.
            let away = (self.center - chest).with_y(0);
            let longest = away.abs().max_element();
            let facing = match away.x.abs() == longest {
                true => IVec3::X * away.x.signum(),
                false => IVec3::Z * away.z.signum(),
            };
            draft.fill(chest, chest, Block::Chest.facing_to(facing));
        }
    }

    fn draw_pyramid(&self, draft: &mut Draft) {
        let (center, front, across, up) = (self.center, self.front, self.across(), IVec3::Y);
        let square = |half: i32, y: i32| {
            let side = IVec3::new(half, 0, half);
            (center - side + up * y, center + side + up * y)
        };
        for x in -PYRAMID..=PYRAMID {
            for z in -PYRAMID..=PYRAMID {
                let base = center + IVec3::new(x, -1, z);
                draft.fill_down(base, Block::Sandstone);
            }
        }
        for y in 0..=PYRAMID {
            let (low, high) = square(PYRAMID - y, y);
            draft.fill(low, high, Block::Sandstone);
        }
        for y in 1..PYRAMID {
            let (low, high) = square(PYRAMID - y - 1, y);
            draft.fill(low, high, Block::Air);
        }
        // The way in, free of sand, with a frame.
        let gate = |along: i32, side: i32, y: i32| center + front * along + across * side + up * y;
        draft.fill(gate(6, -2, 1), gate(PYRAMID, 2, 4), Block::Sandstone);
        draft.fill(gate(6, -1, 1), gate(PYRAMID + 1, 1, 3), Block::Air);
        draft.fill(
            gate(PYRAMID, 0, 4),
            gate(PYRAMID, 0, 4),
            Block::OrangeTerracotta,
        );
        for side in [-2, 2] {
            let post = gate(PYRAMID, side, 2);
            draft.fill(post, post, Block::OrangeTerracotta);
        }
        // Pillars, and a drawing on the floor: the middle hides the pit.
        for corner in [front + across, front - across] {
            for corner in [corner * 5, corner * -5] {
                let foot = center + corner + up;
                draft.fill(foot, foot + up * 3, Block::Sandstone);
                draft.fill(foot + up, foot + up, Block::OrangeTerracotta);
            }
        }
        for side in FACINGS {
            let other = IVec3::new(side.z, 0, side.x);
            for place in [side * 2, side * 3, side + other, side * 2 + other * 2] {
                draft.fill(center + place, center + place, Block::OrangeTerracotta);
            }
        }
        draft.fill(center, center, Block::BlueTerracotta);

        // Sealed, so that caves and sand don't open it.
        let bottom = center - up * PIT;
        let around = IVec3::new(3, 0, 3);
        draft.fill(
            bottom - around - up * 2,
            bottom + around + up * 4,
            Block::Sandstone,
        );
        let shaft = IVec3::new(2, 0, 2);
        draft.fill(bottom - shaft, center + shaft - up, Block::Sandstone);
        let inside = IVec3::new(1, 0, 1);
        draft.fill(bottom - inside + up, center + inside - up, Block::Air);
        for side in FACINGS {
            let niche = bottom + side * 2 + up;
            draft.fill(niche, niche + up, Block::Air);
        }
        draft.fill(bottom - inside - up, bottom + inside - up, Block::Tnt);
        draft.fill(bottom + up, bottom + up, Block::StonePressurePlate);
    }

    fn draw_igloo(&self, draft: &mut Draft) {
        let (center, front, across, up) = (self.center, self.front, self.across(), IVec3::Y);
        let side = IVec3::new(DOME, 0, DOME);
        // No tree goes through it, nor stays in the air above.
        let top = (center + side).with_y(WORLD_HEIGHT - 1);
        draft.fill(center - side + up, top, Block::Air);
        let balls = |radius: i32| {
            let places = (-DOME..=DOME)
                .flat_map(|x| (0..=DOME).map(move |y| (x, y)))
                .flat_map(|(x, y)| (-DOME..=DOME).map(move |z| IVec3::new(x, y, z)));
            // A bit more than the radius: rounder.
            places.filter(move |place| place.length_squared() <= radius * radius + radius)
        };
        for place in balls(DOME) {
            if place.y == 0 {
                draft.fill_down(center + place - up, Block::Dirt);
            }
            draft.fill(center + place, center + place, Block::Snow);
        }
        for place in balls(DOME - 1).filter(|place| place.y > 0) {
            draft.fill(center + place, center + place, Block::Air);
        }
        // A door that keeps the wind out.
        let gate = |along: i32, side: i32, y: i32| center + front * along + across * side + up * y;
        draft.fill(gate(3, -1, 0), gate(DOME + 1, 1, 3), Block::Snow);
        draft.fill(gate(3, 0, 1), gate(DOME + 1, 0, 2), Block::Air);
        draft.fill(gate(DOME + 2, 0, 1), gate(DOME + 2, 0, 2), Block::Air);

        let mut put = |place: IVec3, block: Block| draft.fill(place, place, block);
        put(gate(1, 2, 1), Block::BedFoot.facing_to(-front));
        put(gate(0, 2, 1), Block::BedHead.facing_to(-front));
        put(gate(1, -2, 1), Block::Furnace.facing_to(across));
        put(gate(0, -2, 1), Block::CraftingTable);
        put(gate(-1, -2, 1), Block::Torch);

        // Down there, someone was making potions.
        let floor = -CELLAR;
        draft.fill(
            gate(-3, -3, floor),
            gate(3, 3, floor + 4),
            Block::StoneBrick,
        );
        draft.fill(gate(-2, -2, floor + 1), gate(2, 2, floor + 3), Block::Air);
        draft.fill(gate(-3, -1, floor + 4), gate(-1, 1, -1), Block::StoneBrick);
        for y in floor + 1..0 {
            let rung = gate(-2, 0, y);
            draft.fill(rung, rung, Block::Ladder.facing_to(front));
        }
        let mut put = |place: IVec3, block: Block| draft.fill(place, place, block);
        put(gate(-2, 0, 0), Block::TrapdoorTop.facing_to(front));
        put(gate(2, -1, floor + 1), Block::BrewingStand);
        put(gate(2, 2, floor + 1), Block::Bookshelf);
        put(gate(2, -2, floor + 1), Block::Bookshelf);
        put(gate(1, 2, floor + 1), Block::Torch);
        put(gate(-2, 2, floor + 3), Block::Cobweb);
    }

    fn draw_temple(&self, seed: u32, draft: &mut Draft) {
        let (center, front, across, up) = (self.center, self.front, self.across(), IVec3::Y);
        let at = |along: i32, side: i32, y: i32| center + front * along + across * side + up * y;
        // No tree goes through it.
        let around = front * (TEMPLE + 1) + across * TEMPLE;
        let top = (center + around).with_y(WORLD_HEIGHT - 1);
        draft.fill(center - around + up, top, Block::Air);
        let mut build = |from: IVec3, to: IVec3| {
            for place in between(from, to) {
                let luck = hash(seed ^ 0xe5, place.x, place.y, place.z);
                let block = match luck % 5 {
                    0..3 => Block::MossyCobblestone,
                    _ => Block::Cobblestone,
                };
                draft.fill(place, place, block);
            }
        };
        build(at(-TEMPLE, -5, -VAULT - 1), at(TEMPLE, 5, 5));
        build(at(-4, -3, 6), at(4, 3, 9));
        // Steps on its roof, and around the door.
        for (along, side) in [(-6, -5), (-6, 5), (6, -5), (6, 5)] {
            build(at(along, side, 6), at(along, side, 6));
        }
        for side in [-2, 2] {
            build(at(TEMPLE + 1, side, 0), at(TEMPLE + 1, side, 2));
        }
        for place in between(at(-TEMPLE, -5, -VAULT - 2), at(TEMPLE, 5, -VAULT - 2)) {
            draft.fill_down(place, Block::Cobblestone);
        }
        let mut dig = |from: IVec3, to: IVec3| draft.fill(from, to, Block::Air);
        dig(at(-5, -4, 1), at(5, 4, 4));
        dig(at(-3, -2, 5), at(3, 2, 8));
        dig(at(TEMPLE, -1, 1), at(TEMPLE + 1, 1, 3));
        for along in [-2, 2] {
            // Windows of the upper room.
            dig(at(along, -3, 7), at(along, 3, 7));
        }
        // A corridor, then another one, and the room at its end.
        let floor = 1 - VAULT;
        dig(at(-4, 3, floor), at(4, 3, floor + 1));
        dig(at(4, -4, floor), at(4, 3, floor + 1));
        dig(at(2, -4, floor), at(4, -2, floor + 1));
        dig(at(-2, -3, floor), at(-1, -2, floor + 1));
        dig(at(-4, 3, floor), at(-4, 3, 0));
        for y in floor..=0 {
            let rung = at(-4, 3, y);
            draft.fill(rung, rung, Block::Ladder.facing_to(front));
        }
        // Plates that shoot arrows, where they turn.
        for (plate, trap, facing) in [
            (at(4, 3, floor), at(5, 3, floor), -front),
            (at(4, -4, floor), at(4, -5, floor), across),
        ] {
            draft.fill(plate, plate, Block::StonePressurePlate);
            draft.fill(trap, trap, Block::Dispenser.facing_to(facing));
        }
    }

    fn draw_wreck(&self, seed: u32, draft: &mut Draft) {
        let (center, front, across, up) = (self.center, self.front, self.across(), IVec3::Y);
        let at = |along: i32, side: i32, y: i32| center + front * along + across * side + up * y;
        // The sea took some of its planks.
        let is_lost = |place: IVec3| hash(seed ^ 0xe4, place.x, place.y, place.z).is_multiple_of(8);
        for along in -SHIP..=SHIP {
            let half: i32 = match along {
                SHIP => 0,
                7 => 1,
                _ if along == -SHIP => 2,
                _ => 3,
            };
            for side in -half..=half {
                let is_side = side.abs() == half || along.abs() == SHIP;
                for y in 0..=4 {
                    // Narrower at the bottom.
                    let is_hull = match y {
                        0 => side.abs() < half.max(1),
                        4 => is_side,
                        _ => is_side || y == 3 && !(along.abs() <= 1 && side.abs() <= 1),
                    };
                    let place = at(along, side, y);
                    let is_whole = y == 0 || !is_lost(place);
                    if is_hull && is_whole {
                        draft.fill(place, place, Block::Planks);
                    } else if y > 0 {
                        draft.fill(place, place, Block::Water);
                    }
                }
            }
        }
        // Its mast broke, and lies on the deck.
        draft.fill(at(3, 0, 1), at(3, 0, 6), Block::OakLog);
        draft.fill(at(-6, 2, 4), at(0, 2, 4), Block::OakLog);
        for (along, side) in [(-3, 1), (-3, -1)] {
            draft.fill(at(along, side, 1), at(along, side, 1), Block::Barrel);
        }
    }
}

/// All the places of a box.
fn between(from: IVec3, to: IVec3) -> impl Iterator<Item = IVec3> {
    let (low, high) = (from.min(to), from.max(to));
    (low.y..=high.y).flat_map(move |y| {
        (low.z..=high.z).flat_map(move |z| (low.x..=high.x).map(move |x| IVec3::new(x, y, z)))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn landmarks_are_rare_whole_and_can_be_searched() {
        let generator = Generator::new(42);
        let all: Vec<(IVec2, Landmark)> = (0..40_000)
            .map(|i| IVec2::new(i % 200 - 100, i / 200 - 100))
            .filter_map(|column| Some((column, generator.landmark(column)?)))
            .collect();
        for kind in [
            LandmarkKind::Pyramid,
            LandmarkKind::Igloo,
            LandmarkKind::Wreck,
            LandmarkKind::Temple,
        ] {
            let same: Vec<_> = all.iter().filter(|(_, mark)| mark.kind == kind).collect();
            println!("{} {kind:?} in 40000 columns", same.len());
            assert!((8..900).contains(&same.len()), "{kind:?}: {}", same.len());
            for (column, mark) in same.iter().take(6) {
                let mut world = world::World::default();
                world.columns.insert(*column, generator.column(*column));
                for chest in mark.chests() {
                    assert_eq!(world.block(chest).base(), Block::Chest, "{mark:?}");
                }
                if kind == LandmarkKind::Wreck {
                    assert!(mark.center.y + 4 < SEA_LEVEL);
                    continue;
                }
                // From the door to the middle, then down.
                for along in 1..=5 {
                    for y in 1..=2 {
                        let place = mark.center + mark.front * along + IVec3::Y * y;
                        assert!(!world.is_solid(place), "{mark:?} {along} {y}");
                    }
                }
                assert!(world.is_solid(mark.center));
                if kind == LandmarkKind::Temple {
                    let across = mark.across();
                    let plate = mark.center + mark.front * 4 + across * 3 - IVec3::Y * (VAULT - 1);
                    for (plate, trap) in [
                        (plate, plate + mark.front),
                        (plate - across * 7, plate - across * 8),
                    ] {
                        assert_eq!(world.block(trap).base(), Block::Dispenser);
                        assert_eq!(world.block(trap + world.block(trap).facing()), {
                            Block::StonePressurePlate
                        });
                        assert!(!world::is_powered(&world, trap));
                        world.set_block(plate, Block::OnStonePressurePlate);
                        assert!(world::is_powered(&world, trap));
                    }
                    let ladder = mark.center - mark.front * 4 + across * 3;
                    for y in 0..VAULT {
                        assert!(world.is_held(ladder - IVec3::Y * y));
                        assert_eq!(world.block(ladder - IVec3::Y * y).base(), Block::Ladder);
                    }
                } else if kind == LandmarkKind::Pyramid {
                    let plate = mark.center - IVec3::Y * (PIT - 1);
                    assert_eq!(world.block(plate), Block::StonePressurePlate);
                    world.set_block(plate, Block::OnStonePressurePlate);
                    let trap = plate - IVec3::Y * 2;
                    assert_eq!(world.block(trap), Block::Tnt);
                    assert!(world::is_powered(&world, trap));
                    for y in 1..PIT - 1 {
                        assert_eq!(world.block(mark.center - IVec3::Y * y), Block::Air);
                    }
                } else {
                    let hatch = mark.center - mark.front * 2;
                    assert!(world.block(hatch).is_trapdoor());
                    for y in 1..CELLAR {
                        let rung = hatch - IVec3::Y * y;
                        assert_eq!(world.block(rung).base(), Block::Ladder);
                        assert!(world.is_held(rung));
                    }
                }
            }
        }
    }
}
