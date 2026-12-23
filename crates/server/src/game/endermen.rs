//! Endermen take blocks, and put them down somewhere else.

use glam::IVec3;
use protocol::Noise;
use world::{AROUND, Block};

use super::Game;
use crate::monsters::MonsterKind;

/// On average, between two looks at a block around.
const SECONDS_TO_TAKE: f64 = 2.0;
/// The pace of Minecraft.
const SECONDS_TO_PUT: f64 = 100.0;

/// Only what the world is made of: houses are safe.
fn is_taken(block: Block) -> bool {
    use Block::*;
    block.is_grass()
        || matches!(block, Dirt | Mud | Sand | RedSand | Gravel | Clay | Tnt)
        || matches!(block, RedFlower | YellowFlower | BlueFlower)
        || matches!(block, RedMushroom | BrownMushroom | Melon | Pumpkin)
}

impl Game {
    // shortcut: monsters aren't saved, so what they carry is lost when the world
    // closes, until they are.
    pub(super) fn tick_endermen(&mut self, seconds: f64) {
        for index in 0..self.monsters.len() {
            let monster = &self.monsters[index];
            if monster.kind != MonsterKind::Enderman || monster.is_angry {
                continue;
            }
            let (carried, feet) = (monster.carried, monster.body.position.floor().as_ivec3());
            let pause = match carried {
                Some(_) => SECONDS_TO_PUT,
                None => SECONDS_TO_TAKE,
            };
            let luck = self.luck();
            if !luck.is_multiple_of(((pause / seconds) as u32).max(1)) {
                continue;
            }
            let luck = self.luck();
            let side = |shift: u32| (luck >> shift) as i32 % 5 - 2;
            // From the ground up to its hands.
            let place = feet + IVec3::new(side(0), (luck >> 16) as i32 % 4 - 1, side(8));
            if let Some((block, _)) = carried {
                if self.put_down(block, place) {
                    self.monsters[index].carried = None;
                }
                continue;
            }
            let block = self.world.block(place);
            let is_seen = AROUND
                .iter()
                .any(|side| !self.world.block(place + side).is_opaque());
            if is_taken(block) && is_seen {
                self.monsters[index].carried = Some((block, place));
                self.set_block(place, Block::Air);
                self.drop_floating(place);
                self.make_noise(Noise::Place {}, place.as_dvec3() + 0.5);
            }
        }
    }

    /// Returns whether there was room.
    pub(super) fn put_down(&mut self, block: Block, place: IVec3) -> bool {
        let is_free = self.world.chunk(world::split(place).0).is_some()
            && self.world.block(place) == Block::Air
            && self.world.block(place - IVec3::Y).is_opaque()
            && !self.is_someone_in(place);
        if is_free {
            self.set_block(place, block);
            self.make_noise(Noise::Place {}, place.as_dvec3() + 0.5);
        }
        is_free
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{monsters::Monster, save::Save};
    use glam::{DVec3, IVec2};
    use std::sync::Arc;
    use world::{Chunk, Column};

    #[test]
    fn an_enderman_moves_the_ground_but_not_houses() {
        let folder =
            std::env::temp_dir().join(format!("ft_minecraft_endermen_{}", std::process::id()));
        let mut game = Game::new(Save::open(&folder, 1).unwrap());
        let mut column: Column = std::array::from_fn(|_| Arc::new(Chunk::filled(Block::Air)));
        column[0] = Arc::new(Chunk::filled(Block::Planks));
        game.world.columns.insert(IVec2::ZERO, column);
        let feet = DVec3::new(10.5, 32.0, 10.5);
        game.monsters
            .push(Monster::new(900, MonsterKind::Enderman, feet));
        let run = |game: &mut Game, seconds: u32| {
            (0..seconds * 20).for_each(|_| game.tick_endermen(0.05));
        };
        run(&mut game, 300);
        assert_eq!(game.monsters[0].carried, None);
        let home = IVec3::new(11, 31, 10);
        game.set_block(home, Block::Grass);
        run(&mut game, 1200);
        // Taken, then put down at least once.
        let grass = |game: &Game| {
            let around = (0..7 * 7 * 6).map(|i| IVec3::new(7 + i % 7, 30 + i / 49, 7 + i / 7 % 7));
            let found = around.filter(|place| game.world.block(*place) == Block::Grass);
            found.collect::<Vec<_>>()
        };
        let there = grass(&game);
        let carried = game.monsters[0].carried;
        assert_eq!(there.len() + carried.is_some() as usize, 1);
        assert_ne!(there, [home]);
        assert_eq!(game.world.block(home), Block::Air);

        // Far from everyone, it puts it back before it leaves.
        for place in there {
            game.set_block(place, Block::Air);
        }
        let place = IVec3::new(20, 32, 20);
        game.monsters[0].carried = Some((Block::Sand, place));
        game.move_monsters(0.05);
        assert!(game.monsters.is_empty());
        assert_eq!(game.world.block(place), Block::Sand);
        drop(game);
        std::fs::remove_dir_all(folder).unwrap();
    }
}
