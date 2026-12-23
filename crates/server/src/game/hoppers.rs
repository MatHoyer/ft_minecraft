//! Hoppers: they take what is above them, one thing at a time, and put it in
//! what they point to.

use glam::{DVec3, IVec3};
use protocol::Stack;
use world::Block;

use super::Game;
use crate::{
    furnaces::{FUEL, INPUT, OUTPUT},
    pockets::{DISPENSER_SLOTS, HOPPER_SLOTS, pour, take},
    stands,
};

/// The same as in Minecraft.
const SECONDS_PER_THING: f64 = 0.4;

/// A slot of what stands there.
type Slot = (IVec3, usize);

impl Game {
    pub(super) fn tick_hoppers(&mut self, seconds: f64) {
        self.until_hoppers -= seconds;
        if self.until_hoppers > 0.0 {
            return;
        }
        self.until_hoppers += SECONDS_PER_THING;
        // Those far from everyone are not loaded: time stops there.
        let hoppers = self.chests.keys().filter_map(|place| {
            let side = self.world.block(*place).pours_to()?;
            let is_stopped = world::is_powered(&self.world, *place);
            (!is_stopped).then_some((*place, side))
        });
        for (place, side) in hoppers.collect::<Vec<_>>() {
            for slot in 0..HOPPER_SLOTS {
                if self.push((place, slot), place + side, side) {
                    break;
                }
            }
            let above = place + IVec3::Y;
            let sources = self.outputs(above);
            let has_source = !sources.is_empty();
            for source in sources {
                if self.push(source, place, IVec3::NEG_Y) {
                    break;
                }
            }
            if !has_source && !self.world.block(above).is_opaque() {
                self.swallow(place);
            }
        }
    }

    /// One thing from a slot into what is at `to`, which comes by this side.
    pub(super) fn push(&mut self, from: Slot, to: IVec3, side: IVec3) -> bool {
        let Some(stack) = self.slot(from).filter(|stack| stack.count > 0) else {
            return false;
        };
        let mut one = Stack {
            count: 1,
            ..stack.clone()
        };
        for target in self.inputs(to, side, one.block) {
            let Some(slot) = self.slot(target) else {
                continue;
            };
            if pour(&mut one, slot, 1) {
                if let Some(stack) = self.slot(from) {
                    take(stack, 1);
                }
                self.show(from.0);
                self.show(target.0);
                return true;
            }
        }
        false
    }

    /// Things that lie in it or fall into it.
    fn swallow(&mut self, hopper: IVec3) {
        let low = hopper.as_dvec3() + DVec3::Y * 0.5;
        let high = low + DVec3::new(1.0, 1.5, 1.0);
        let mut has_changed = false;
        for index in 0..self.items.len() {
            let position = self.items[index].body.position;
            if !position.cmpge(low).all() || !position.cmple(high).all() {
                continue;
            }
            let Some(slots) = self.chests.get_mut(&hopper) else {
                return;
            };
            for slot in &mut slots[..HOPPER_SLOTS] {
                has_changed |= pour(&mut self.items[index].stack, slot, u32::MAX);
            }
        }
        if has_changed {
            self.items.retain(|item| item.stack.count > 0);
            self.show(hopper);
        }
    }

    fn slot(&mut self, (place, index): Slot) -> Option<&mut Stack> {
        if let Some(furnace) = self.furnaces.get_mut(&place) {
            return furnace.slots.get_mut(index);
        }
        if let Some(stand) = self.stands.get_mut(&place) {
            return stand.slots.get_mut(index);
        }
        self.chests.get_mut(&place)?.get_mut(index)
    }

    /// A chest and its other half, or the minecart that is there, with how many slots each has.
    pub(super) fn containers(&mut self, place: IVec3) -> Vec<(IVec3, usize)> {
        let block = self.world.block(place);
        let (places, slots) = match block.base() {
            Block::Chest => {
                let (first, second) = world::chest_pair(&self.world, place);
                let places = [Some(first), second].into_iter().flatten().collect();
                (places, protocol::CHEST_SLOTS)
            }
            Block::ShulkerBox | Block::Barrel => (vec![place], protocol::CHEST_SLOTS),
            Block::Hopper => (vec![place], HOPPER_SLOTS),
            Block::Dispenser | Block::Dropper => (vec![place], DISPENSER_SLOTS),
            _ => {
                let trunk = self.trunk_at(place).into_iter();
                return trunk.map(|t| (t, protocol::CHEST_SLOTS)).collect();
            }
        };
        places.iter().for_each(|place| self.fill_chest(*place));
        places.into_iter().map(|place| (place, slots)).collect()
    }

    /// Whether something can be put in what stands there.
    pub(super) fn is_container(&mut self, place: IVec3) -> bool {
        let block = self.world.block(place);
        block.is_furnace() || block == Block::BrewingStand || !self.containers(place).is_empty()
    }

    /// What a hopper under it can take.
    fn outputs(&mut self, place: IVec3) -> Vec<Slot> {
        let block = self.world.block(place);
        if block.is_furnace() {
            return vec![(place, OUTPUT)];
        }
        if block == Block::BrewingStand {
            // Not before they are done.
            let is_done = |stand: &stands::Stand| stand.slots[stands::INGREDIENT].count == 0;
            let is_ready = self.stands.get(&place).is_some_and(is_done);
            let bottles = 0..if is_ready { stands::INGREDIENT } else { 0 };
            return bottles.map(|bottle| (place, bottle)).collect();
        }
        let all = self.containers(place).into_iter();
        all.flat_map(|(place, count)| (0..count).map(move |slot| (place, slot)))
            .collect()
    }

    /// Where a block that comes from this side can go: what melts comes from
    /// above, what burns from the sides.
    fn inputs(&mut self, place: IVec3, side: IVec3, thing: Block) -> Vec<Slot> {
        let block = self.world.block(place);
        let is_from_above = side == IVec3::NEG_Y;
        if block.is_furnace() {
            self.furnaces.entry(place).or_default();
            let slot = match is_from_above {
                true => block.makes(thing).map(|_| INPUT),
                false => thing.seconds_of_fire().map(|_| FUEL),
            };
            return slot.into_iter().map(|slot| (place, slot)).collect();
        }
        if block == Block::BrewingStand {
            let stand = self.stands.entry(place).or_default();
            let slots = match is_from_above {
                true => stands::INGREDIENT..stands::FUEL,
                false => 0..stands::SLOTS,
            };
            let is_free =
                |slot: &usize| *slot >= stands::INGREDIENT || stand.slots[*slot].count == 0;
            let fits = |slot: &usize| {
                let is_beside = !is_from_above && *slot == stands::INGREDIENT;
                stands::fits(*slot, thing) && !is_beside
            };
            return slots
                .filter(|slot| fits(slot) && is_free(slot))
                .map(|slot| (place, slot))
                .collect();
        }
        // A box in a box could hold everything.
        if block == Block::ShulkerBox && thing == Block::ShulkerBox {
            return Vec::new();
        }
        let all = self.containers(place).into_iter();
        all.flat_map(|(place, count)| (0..count).map(move |slot| (place, slot)))
            .collect()
    }

    /// To those who look into it.
    fn show(&mut self, place: IVec3) {
        let block = self.world.block(place);
        if block.is_furnace() {
            self.show_furnace(place);
        } else if block == Block::BrewingStand {
            self.show_stand(place);
        } else {
            self.show_chest(place);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        network::{Event, Outbox},
        save::Save,
    };
    use glam::IVec2;
    use protocol::ToServer;
    use std::sync::Arc;
    use world::{Chunk, Column};

    #[test]
    fn hoppers_feed_a_furnace_and_empty_it() {
        let folder =
            std::env::temp_dir().join(format!("ft_minecraft_hoppers_{}", std::process::id()));
        let mut game = Game::new(Save::open(&folder, 1).unwrap());
        let mut column: Column = std::array::from_fn(|_| Arc::new(Chunk::filled(Block::Air)));
        column[0] = Arc::new(Chunk::filled(Block::Stone));
        game.world.columns.insert(IVec2::ZERO, column);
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
        game.players[0].body.position = DVec3::new(5.5, 34.0, 5.5);
        game.players[0].pockets.give(Stack::new(Block::Hopper, 9));
        let put = |game: &mut Game, block: IVec3, against: IVec3| {
            let (slot, is_high) = (0, false);
            let message = ToServer::Place {
                block,
                slot,
                against,
                is_high,
            };
            game.act(0, message);
            game.world.block(block)
        };
        // Over the furnace, beside it, and under it with a chest at the end.
        let furnace = IVec3::new(5, 34, 8);
        let (up, side) = (IVec3::Y, IVec3::X);
        game.set_block(furnace, Block::Furnace);
        game.set_block(furnace - up * 2, Block::Chest);
        assert_eq!(put(&mut game, furnace + up, furnace), Block::Hopper);
        let beside = put(&mut game, furnace + side, furnace);
        assert_eq!(beside.pours_to(), Some(-side));
        assert_eq!(beside.base(), Block::Hopper);
        put(&mut game, furnace - up, furnace - up * 2);
        assert_eq!(game.players[0].pockets.stack(0).count, 6);

        // One falls in, the other comes from a chest.
        let id = game.new_id();
        let ore = Stack::new(Block::IronOre, 3);
        game.items
            .push(super::super::Item::new(id, ore, furnace + up * 2));
        game.set_block(furnace + side + up, Block::Chest);
        game.fill_chest(furnace + side + up);
        let coals = game.chests.get_mut(&(furnace + side + up)).unwrap();
        coals[20] = Stack::new(Block::Coal, 2);
        for _ in 0..20 * 45 {
            game.items.retain_mut(|item| item.tick(&game.world, 0.05));
            game.tick_hoppers(0.05);
            game.tick_furnaces(0.05);
        }
        assert!(game.items.is_empty());
        let made = &game.chests[&(furnace - up * 2)][0];
        assert_eq!((made.block, made.count), (Block::IronIngot, 3));

        // Power stops it, and breaking it gives back what it holds.
        let hopper = furnace + up;
        game.chests.get_mut(&hopper).unwrap()[4] = Stack::new(Block::IronOre, 7);
        game.set_block(hopper + side, Block::RedstoneTorch);
        for _ in 0..40 {
            game.tick_hoppers(0.05);
        }
        assert_eq!(game.chests[&hopper][4].count, 7);
        game.set_block(hopper + side, Block::Air);
        for _ in 0..16 {
            game.tick_hoppers(0.05);
        }
        assert_eq!(game.chests[&hopper][4].count, 5);
        game.set_block(hopper, Block::Air);
        assert!(game.items.iter().any(|item| item.stack.count == 5));
        assert!(!game.chests.contains_key(&hopper));
        drop(game);
        std::fs::remove_dir_all(folder).unwrap();
    }
}
