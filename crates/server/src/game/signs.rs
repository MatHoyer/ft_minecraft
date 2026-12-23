//! What signs say.

use glam::{IVec2, IVec3, Vec3Swizzles};
use protocol::{ToClient, sign_text};

use super::Game;

impl Game {
    /// Lets someone write on it.
    pub(super) fn ask_sign(&mut self, index: usize, position: IVec3) {
        self.players[index].send(ToClient::AskSign { position });
    }

    pub(super) fn write_sign(&mut self, index: usize, position: IVec3, text: &str) {
        let is_sign = self.world.block(position).is_sign();
        if !is_sign || !self.players[index].can_reach(position) {
            return;
        }
        let text = sign_text(text);
        self.signs.insert(position, text.clone());
        let column = world::split(position).0.xz();
        for player in &mut self.players {
            if player.sent.contains(&column) {
                let text = text.clone();
                player.send(ToClient::Sign { position, text });
            }
        }
    }

    /// The signs of a column that someone just received.
    pub(super) fn show_signs(&mut self, index: usize, column: IVec2) {
        for (position, text) in &self.signs {
            if world::split(*position).0.xz() == column {
                self.players[index].send(ToClient::Sign {
                    position: *position,
                    text: text.clone(),
                });
            }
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
    use glam::DVec3;
    use protocol::{Stack, ToServer};
    use std::sync::Arc;
    use world::{Block, Chunk, Column};

    #[test]
    fn signs_stand_or_hang_and_remember_what_they_say() {
        let folder =
            std::env::temp_dir().join(format!("ft_minecraft_signs_{}", std::process::id()));
        let mut game = Game::new(Save::open(&folder, 1).unwrap());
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
        // Looks toward -z.
        game.players[0].body.position = DVec3::new(5.5, 32.0, 5.5);
        game.players[0].pockets.give(Stack::new(Block::Sign, 3));
        let put = |game: &mut Game, block: IVec3, against: IVec3| {
            game.act(
                0,
                ToServer::Place {
                    block,
                    slot: 0,
                    against,
                    is_high: false,
                },
            );
            game.world.block(block)
        };
        let standing = IVec3::new(5, 32, 3);
        let block = put(&mut game, standing, standing - IVec3::Y);
        assert_eq!(block, Block::Sign.facing_to(IVec3::Z), "toward us");
        let wall = IVec3::new(7, 33, 4);
        game.set_block(wall, Block::Stone);
        let hung = wall + IVec3::Z;
        assert_eq!(
            put(&mut game, hung, wall),
            Block::WallSign.facing_to(IVec3::Z)
        );

        let write = |block, text: &str| ToServer::Write {
            block,
            text: text.into(),
        };
        game.act(0, write(standing, "Bob's house\nkeep out"));
        game.act(0, write(hung, "mine"));
        // Not a sign, and too far.
        game.act(0, write(wall, "no"));
        game.players[0].body.position.x = 25.0;
        game.act(0, write(standing, "no"));
        assert_eq!(game.signs.len(), 2);
        game.save();
        let mut game = Game::new(Save::open(&folder, 1).unwrap());
        assert_eq!(game.signs[&standing], "Bob's house\nkeep out");

        // Nothing holds it anymore: what it said is forgotten.
        let mut column: Column = std::array::from_fn(|_| Arc::new(Chunk::filled(Block::Air)));
        game.save.apply(IVec2::ZERO, &mut column);
        game.world.columns.insert(IVec2::ZERO, column);
        game.break_block(wall, &crate::pockets::EMPTY);
        assert_eq!(game.world.block(hung), Block::Air);
        assert!(!game.signs.contains_key(&hung));
        assert!(
            game.items
                .iter()
                .any(|item| item.stack.block == Block::Sign)
        );
        std::fs::remove_dir_all(folder).unwrap();
    }
}
