//! Many blocks at once: `/fill`, and TNT that sets off more TNT. A few of them
//! per tick, or too many messages would wait for players and they would be
//! disconnected.

use glam::{DVec3, IVec3};
use world::Block;

use super::{Game, TNT_RADIUS, chat::find};

/// How many blocks one command can place.
const MOST: usize = 4096;
const BLOCKS_PER_TICK: usize = 256;
/// Explosions wait for the next tick after this many blocks.
const BLASTED_PER_TICK: usize = 256;
const HELP: &str = "/fill NAME WIDTH HEIGHT DEPTH, for example: /fill tnt 5 3 5";

impl Game {
    /// A box of blocks on the floor in front of the player. What to answer.
    pub(super) fn fill(&mut self, index: usize, order: &str) -> String {
        let mut words: Vec<&str> = order.split_whitespace().collect();
        let sizes = words.split_off(words.len().saturating_sub(3));
        let sizes: Vec<i32> = sizes.iter().filter_map(|size| size.parse().ok()).collect();
        let (name, &[width, height, depth]) = (words.join(" "), sizes.as_slice()) else {
            return HELP.into();
        };
        let block = match find(&name) {
            _ if name.eq_ignore_ascii_case("air") => Block::Air,
            Some(block) => block,
            None => return format!("There is no {name}"),
        };
        if block.is_item()
            || block.is_door()
            || block.is_bed()
            || block.is_portal()
            || block == Block::EndPortal
        {
            return format!("{} can't fill anything", block.name());
        }
        let most = 1..=MOST as i32;
        let count = [width, height, depth]
            .into_iter()
            .try_fold(1, |count: i32, size| {
                count.checked_mul(size).filter(|_| most.contains(&size))
            });
        let Some(count) = count.filter(|count| most.contains(count)) else {
            return format!("From 1 to {MOST} blocks at once");
        };
        let player = &self.players[index];
        let (sin, cos) = player.yaw.sin_cos();
        let ahead = match sin.abs() > cos.abs() {
            true => IVec3::X * sin.signum() as i32,
            false => IVec3::NEG_Z * cos.signum() as i32,
        };
        let right = IVec3::new(-ahead.z, 0, ahead.x);
        // Not on the player.
        let feet = (player.body.position + DVec3::Y * 0.1).floor().as_ivec3();
        let corner = feet + ahead * 2 - right * (width / 2);
        for up in 0..height {
            for far in 0..depth {
                for side in 0..width {
                    let place = corner + right * side + ahead * far + IVec3::Y * up;
                    self.filling.push_back((place, block));
                }
            }
        }
        format!("{count} times {}", block.name())
    }

    pub(super) fn tick_filling(&mut self) {
        let count = self.filling.len().min(BLOCKS_PER_TICK);
        for (place, block) in self.filling.drain(..count).collect::<Vec<_>>() {
            let before = self.world.block(place);
            if before != Block::Bedrock && !before.is_portal() && before != Block::EndPortal {
                self.set_block(place, block);
            }
        }
    }

    /// Every TNT whose time has come, or as many as one tick can take.
    pub(super) fn tick_blasts(&mut self) {
        let mut blasted = 0;
        while blasted < BLASTED_PER_TICK
            && let Some(place) = self.blasts.pop_front()
        {
            blasted += 1 + self.explode(place, TNT_RADIUS);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use glam::IVec2;
    use protocol::ToServer;
    use world::{Chunk, Column};

    use super::*;
    use crate::{
        network::{Event, Outbox},
        save::Save,
    };

    #[test]
    fn a_lot_of_tnt_explodes_without_flooding_players() {
        let name = format!("ft_minecraft_filling_{}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        _ = std::fs::remove_dir_all(&folder);
        let mut game = Game::new(Save::open(&folder, 1).unwrap());
        let mut column: Column = std::array::from_fn(|_| Arc::new(Chunk::filled(Block::Air)));
        column[0] = Arc::new(Chunk::filled(Block::Stone));
        game.world.columns.insert(IVec2::ZERO, column);
        let (outbox, messages) = Outbox::for_tests();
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
        game.players[0].creative = true;
        game.players[0].sent.insert(IVec2::ZERO);
        // Looks to the north: the box is there, on the floor.
        game.players[0].body.position = DVec3::new(16.5, 32.0, 28.5);
        for wrong in [
            "",
            "tnt",
            "tnt 5 5",
            "tnt 0 1 1",
            "tnt -1 -1 1",
            "tnt 99 99 99",
            "tnt 65536 65536 1",
            "stick 1 1 1",
            "door 1 1 1",
            "nothing 1 1 1",
        ] {
            game.fill(0, wrong);
            assert!(game.filling.is_empty(), "{wrong}");
        }
        let count = |game: &Game, block: Block| {
            let all = (0..32 * 32 * 64).map(|i| IVec3::new(i % 32, i / 1024, i / 32 % 32));
            all.filter(|place| game.world.block(*place) == block)
                .count()
        };
        messages.try_iter().for_each(drop);
        game.fill(0, "tnt 16 16 16");
        for _ in 0..4096 / BLOCKS_PER_TICK {
            game.tick_filling();
            assert!(messages.try_iter().count() <= BLOCKS_PER_TICK);
        }
        assert_eq!(count(&game, Block::Tnt), 4096);
        assert_eq!(game.world.block(IVec3::new(8, 32, 26)), Block::Tnt);
        assert_eq!(game.world.block(IVec3::new(8, 32, 27)), Block::Air);

        game.light(IVec3::new(16, 40, 20), 0.1);
        let mut ticks = 0;
        while !game.falling.is_empty() || !game.blasts.is_empty() {
            game.move_falling(0.05);
            let waiting = messages.try_iter().count();
            assert!(waiting < 1200, "{waiting} messages at once");
            ticks += 1;
            assert!(ticks < 20 * 60, "it never ends");
        }
        // What is lit falls before it explodes: some of the highest is out of reach.
        assert!(count(&game, Block::Tnt) < 2048);
        assert!(count(&game, Block::Stone) < 32 * 32 * 32 - 2000);

        // What is not wanted any more goes away the same way.
        game.fill(0, "stone slab 3 2 1");
        game.tick_filling();
        assert_eq!(count(&game, Block::StoneSlab), 6);
        game.fill(0, "air 3 2 1");
        game.tick_filling();
        assert_eq!(count(&game, Block::StoneSlab), 0);
        assert!(!game.players[0].gone);
        drop(game);
        std::fs::remove_dir_all(folder).unwrap();
    }
}
