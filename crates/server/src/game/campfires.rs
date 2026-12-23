//! Campfires cook up to four things at once, without fuel.

use std::collections::HashMap;

use glam::{DVec3, IVec3};
use protocol::{Entity, EntityKind, Noise, Stack, Wire};
use world::{Block, Tool};

use super::{Game, Item};
use crate::{dragon::still, pockets::take};

/// The same as in Minecraft: slower than a furnace.
const SECONDS_TO_COOK: f64 = 30.0;
const MOST_MEALS: usize = 4;

pub struct Meal {
    id: u32,
    stack: Stack,
    seconds_left: f64,
}

pub type Campfires = HashMap<IVec3, Vec<Meal>>;

pub fn write(campfires: &Campfires) -> Vec<u8> {
    let mut bytes = Vec::new();
    for (place, meals) in campfires {
        for meal in meals {
            place.write(&mut bytes);
            meal.stack.write(&mut bytes);
            meal.seconds_left.write(&mut bytes);
        }
    }
    bytes
}

impl Game {
    pub(super) fn load_campfires(&mut self, bytes: &[u8]) {
        let mut input = bytes;
        let mut read = || {
            let (place, stack) = (IVec3::read(&mut input)?, Stack::read(&mut input)?);
            Some((place, stack, f64::read(&mut input)?))
        };
        while let Some((place, stack, seconds_left)) = read() {
            let id = self.new_id();
            self.campfires.entry(place).or_default().push(Meal {
                id,
                stack,
                seconds_left,
            });
        }
    }

    /// Something to cook goes on it. Shovels put it out, and flint lights it.
    pub(super) fn use_campfire(&mut self, index: usize, place: IVec3) {
        let is_lit = self.world.block(place) == Block::Campfire;
        let held = self.players[index].in_hand();
        let middle = place.as_dvec3() + 0.5;
        if is_lit && matches!(held.tool(), Some((Tool::Shovel, _))) {
            self.set_block(place, Block::OffCampfire);
            self.use_tool(index, 1);
            self.make_noise(Noise::Hiss {}, middle);
        } else if !is_lit && held == Block::FlintAndSteel {
            self.set_block(place, Block::Campfire);
            self.use_tool(index, 1);
            self.make_noise(Noise::Place {}, middle);
        } else if held.cooks_to().is_some() {
            let id = self.new_id();
            let meals = self.campfires.entry(place).or_default();
            if meals.len() >= MOST_MEALS {
                return;
            }
            let player = &mut self.players[index];
            let mut stack = Stack {
                count: 1,
                ..player.held().clone()
            };
            meals.push(Meal {
                id,
                stack: take(&mut stack, 1),
                seconds_left: SECONDS_TO_COOK,
            });
            player.take_from_hand();
            player.send_inventory();
            self.make_noise(Noise::Place {}, middle);
        }
    }

    pub(super) fn tick_campfires(&mut self, seconds: f64) {
        let mut done = Vec::new();
        for (place, meals) in &mut self.campfires {
            // Neither those far from everyone, nor those that are out.
            if self.world.block(*place) != Block::Campfire {
                continue;
            }
            meals.retain_mut(|meal| {
                meal.seconds_left -= seconds;
                let cooked = meal.stack.block.cooks_to();
                let is_done = meal.seconds_left <= 0.0;
                if let Some(cooked) = cooked.filter(|_| is_done) {
                    done.push((*place, cooked));
                }
                !is_done
            });
        }
        self.campfires.retain(|_, meals| !meals.is_empty());
        for (place, cooked) in done {
            let id = self.new_id();
            let stack = Stack::new(cooked, 1);
            self.items.push(Item::new(id, stack, place + IVec3::Y));
        }
    }

    /// What broke with it falls.
    pub(super) fn clear_campfire(&mut self, place: IVec3) {
        if let Some(meals) = self.campfires.remove(&place) {
            self.empty(place, meals.into_iter().map(|meal| meal.stack).collect());
        }
    }

    pub(super) fn meals(&self) -> impl Iterator<Item = Entity> {
        self.campfires.iter().flat_map(|(place, meals)| {
            meals.iter().enumerate().map(|(i, meal)| {
                let (x, z) = ((i % 2) as f64, (i / 2) as f64);
                let corner = DVec3::new(0.25 + x * 0.5, 0.3, 0.25 + z * 0.5);
                let block = meal.stack.block;
                still(
                    meal.id,
                    EntityKind::Item { block },
                    place.as_dvec3() + corner,
                )
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use protocol::ToServer;

    use super::*;
    use crate::{
        network::{Event, Outbox},
        save::Save,
    };
    use glam::IVec2;
    use std::sync::Arc;
    use world::{Chunk, Column};

    #[test]
    fn campfires_cook_four_things_and_can_be_put_out() {
        let name = format!("ft_minecraft_campfires_{}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        _ = std::fs::remove_dir_all(&folder);
        let mut game = Game::new(Save::open(&folder, 1).unwrap());
        let mut column: Column = std::array::from_fn(|_| Arc::new(Chunk::filled(Block::Air)));
        column[0] = Arc::new(Chunk::filled(Block::Stone));
        game.world.columns.insert(IVec2::ZERO, column.clone());
        let (outbox, _messages) = Outbox::for_tests();
        game.handle(Event::Connected {
            client: 1,
            outbox,
            is_owner: true,
        });
        let message = ToServer::Join {
            version: protocol::VERSION,
            name: "Bob".into(),
        };
        game.handle(Event::Message { client: 1, message });
        game.players[0].body.position = DVec3::new(5.5, 32.0, 5.5);
        let place = IVec3::new(5, 32, 7);
        game.set_block(place, Block::Campfire);
        let click = |game: &mut Game, block, count| {
            game.players[0].replace_held(Stack::new(block, count));
            for _ in 0..count {
                game.act(0, ToServer::Open { block: place });
            }
            game.players[0].held().count
        };
        assert_eq!(click(&mut game, Block::RawBeef, 6), 2, "4 at most");
        assert_eq!(click(&mut game, Block::IronOre, 1), 1);
        assert_eq!(game.meals().count(), 4);
        for _ in 0..20 * 20 {
            game.tick_campfires(0.05);
        }
        assert!(game.items.is_empty());

        // Out, nothing cooks. It is still there after a restart.
        click(&mut game, Block::IronShovel, 1);
        assert_eq!(game.world.block(place), Block::OffCampfire);
        for _ in 0..20 * 20 {
            game.tick_campfires(0.05);
        }
        assert!(game.items.is_empty());
        game.save();
        let mut game = Game::new(Save::open(&folder, 1).unwrap());
        game.world.columns.insert(IVec2::ZERO, column);
        game.set_block(place, Block::Campfire);
        assert_eq!(game.meals().count(), 4);
        for _ in 0..20 * 11 {
            game.tick_campfires(0.05);
        }
        let is_cooked = |item: &Item| item.stack.block == Block::CookedBeef;
        assert_eq!(game.items.iter().filter(|item| is_cooked(item)).count(), 4);
        std::fs::remove_dir_all(folder).unwrap();
    }
}
