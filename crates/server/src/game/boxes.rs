//! Shulker boxes: they keep what is in them when they are taken.

use std::collections::HashMap;

use glam::IVec3;
use protocol::{CHEST_SLOTS, Stack};

use super::Game;
use crate::pockets::EMPTY;

/// What is in the boxes that people carry. Those in the world are with the chests.
// shortcut: what was in a box that burned or disappeared stays here, look for the
// boxes that still exist when saving if the file gets big.
#[derive(Default)]
pub struct Boxes {
    /// The last number given. 0 is for new boxes. Never used twice.
    pub last: u32,
    pub full: HashMap<u32, Vec<Stack>>,
}

impl Game {
    /// Someone just put a box there, from this slot.
    pub(super) fn open_box(&mut self, index: usize, slot: u8, position: IVec3) {
        let number = self.players[index].pockets.stack(slot).box_number();
        // Taken out: a copy of the box, in creative mode, is empty.
        let stacks = number.and_then(|number| self.boxes.full.remove(&number));
        let mut stacks = stacks.unwrap_or_default();
        stacks.resize(CHEST_SLOTS, EMPTY);
        self.chests.insert(position, stacks);
    }

    /// The box that was there, with what is in it.
    pub(super) fn close_box(&mut self, position: IVec3) -> Stack {
        let stacks = self.chests.remove(&position).unwrap_or_default();
        if stacks.iter().all(|stack| stack.count == 0) {
            return Stack::boxed(0);
        }
        self.boxes.last += 1;
        self.boxes.full.insert(self.boxes.last, stacks);
        Stack::boxed(self.boxes.last)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        network::{Event, Outbox},
        save::Save,
    };
    use glam::{DVec3, IVec2};
    use protocol::{CHEST_START, Click, ToServer};
    use std::sync::Arc;
    use world::{Block, Chunk, Column};

    fn join(game: &mut Game) {
        let mut column: Column = std::array::from_fn(|_| Arc::new(Chunk::filled(Block::Air)));
        column[0] = Arc::new(Chunk::filled(Block::Stone));
        game.world.columns.insert(IVec2::ZERO, column);
        let (outbox, _messages) = Outbox::for_tests();
        game.handle(Event::Connected {
            client: 1,
            outbox,
            is_owner: false,
        });
        let message = ToServer::Join {
            version: protocol::VERSION,
            name: "Bob".into(),
        };
        game.handle(Event::Message { client: 1, message });
        game.players[0].body.position = DVec3::new(5.5, 32.0, 5.5);
    }

    fn put(game: &mut Game, slot: u8, block: IVec3) {
        let against = block - IVec3::Y;
        game.act(
            0,
            ToServer::Place {
                block,
                slot,
                against,
                is_high: false,
            },
        );
        assert_eq!(game.world.block(block), Block::ShulkerBox);
    }

    #[test]
    fn boxes_keep_everything_even_after_a_restart() {
        let folder =
            std::env::temp_dir().join(format!("ft_minecraft_boxes_{}", std::process::id()));
        let mut game = Game::new(Save::open(&folder, 1).unwrap());
        join(&mut game);
        let pockets = &mut game.players[0].pockets;
        let sword = Stack {
            wear: 7,
            levels: [3, 0, 0, 0, 0, 0, 0, 0],
            ..Stack::new(Block::IronSword, 1)
        };
        for stack in [Stack::boxed(0), sword.clone(), Stack::boxed(0)] {
            pockets.give(stack);
        }
        let place = IVec3::new(8, 32, 5);
        put(&mut game, 0, place);
        game.act(0, ToServer::Open { block: place });
        let click = |slot: u8, click| ToServer::Click { slot, click };
        game.act(0, click(1, Click::Shift {}));
        assert_eq!(game.chests[&place][0], sword);
        // The other box can't go in, one way or the other.
        game.act(0, click(2, Click::Shift {}));
        game.act(0, click(2, Click::Left {}));
        game.act(0, click(CHEST_START as u8 + 3, Click::Left {}));
        let count = |game: &Game| game.chests[&place].iter().filter(|s| s.count > 0).count();
        assert_eq!(count(&game), 1);
        game.act(0, click(2, Click::Left {}));
        game.act(0, ToServer::Close {});

        game.act(0, ToServer::Break { block: place });
        assert!(game.chests.is_empty());
        assert_eq!(game.items.len(), 1, "only the box falls");
        let boxed = game.items.remove(0).stack;
        assert_eq!(boxed.box_number(), Some(1));
        assert!(!boxed.is_enchanted());
        game.players[0].pockets.give(boxed.clone());
        assert_eq!(*game.players[0].pockets.stack(0), boxed);
        game.save();

        let mut game = Game::new(Save::open(&folder, 1).unwrap());
        join(&mut game);
        assert_eq!(*game.players[0].pockets.stack(0), boxed);
        put(&mut game, 0, place);
        assert_eq!(game.chests[&place][0], sword);
        assert_eq!(count(&game), 1);
        assert!(game.boxes.full.is_empty());
        // Explosions don't lose anything.
        game.explode(place.as_dvec3() + 0.5, 2);
        let boxes: Vec<_> = game
            .items
            .iter()
            .filter_map(|i| i.stack.box_number())
            .collect();
        assert_eq!(boxes, [2]);
        assert_eq!(game.boxes.full[&2][0], sword);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn numbers_survive_the_trip() {
        use protocol::Wire;
        for number in [0, 1, 4095, 4096, 0xabcdef, 0xffffff] {
            let mut bytes = Vec::new();
            Stack::boxed(number).write(&mut bytes);
            let stack = Stack::read(&mut bytes.as_slice()).unwrap();
            assert_eq!(stack.box_number(), Some(number));
        }
        assert_eq!(Stack::new(Block::Chest, 1).box_number(), None);
    }
}
