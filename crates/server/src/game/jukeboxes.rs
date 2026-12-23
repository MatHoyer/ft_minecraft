//! Jukeboxes: what they play is in the block itself, players make the music.

use glam::{DVec3, IVec3};
use world::{Block, DISCS};

use super::Game;
use crate::monsters::MonsterKind;

impl Game {
    /// Puts the disc in hand in it, or takes the one inside out.
    pub(super) fn use_jukebox(&mut self, index: usize, place: IVec3) {
        if self.world.block(place).played().is_some() {
            // The disc comes out, see `set_block`.
            self.set_block(place, Block::Jukebox);
        } else if let Some(disc) = self.players[index].in_hand().disc() {
            self.set_block(place, DISCS[disc][1]);
            let player = &mut self.players[index];
            player.take_from_hand();
            player.send_inventory();
        }
    }

    pub(super) fn random_disc(&mut self) -> Block {
        DISCS[self.luck() as usize % DISCS.len()][0]
    }

    /// Where a creeper that is alive stands, if a skeleton is shooting at it:
    /// it leaves a disc if it dies from it.
    pub(super) fn creeper_shot_by_skeleton(&self, target: u32, shooter: u32) -> Option<DVec3> {
        let find = |id| self.monsters.iter().find(|monster| monster.id == id);
        let is_skeleton = matches!(
            find(shooter)?.kind,
            MonsterKind::Skeleton | MonsterKind::Stray
        );
        let creeper = find(target).filter(|m| m.kind == MonsterKind::Creeper && m.health() > 0)?;
        is_skeleton.then_some(creeper.body.position)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use glam::IVec2;
    use protocol::{Stack, ToServer};
    use world::{Chunk, Column};

    use super::*;
    use crate::{
        monsters::Monster,
        network::{Event, Outbox},
        save::Save,
        shots::{Shot, ShotKind},
    };

    #[test]
    fn jukeboxes_keep_a_disc_and_creepers_leave_some() {
        let name = format!("ft_minecraft_jukeboxes_{}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        _ = std::fs::remove_dir_all(&folder);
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
        game.players[0].body.position = DVec3::new(5.5, 32.0, 5.5);
        let place = IVec3::new(5, 32, 7);
        game.set_block(place, Block::Jukebox);
        let click = |game: &mut Game| game.act(0, ToServer::Open { block: place });
        let discs = |game: &Game| {
            let is_disc = |item: &&super::super::Item| item.stack.block.disc().is_some();
            game.items.iter().filter(is_disc).count()
        };

        game.players[0].replace_held(Stack::new(Block::Dirt, 1));
        click(&mut game);
        assert_eq!(game.world.block(place), Block::Jukebox, "not a disc");
        game.players[0].replace_held(Stack::new(Block::DiscWaltz, 1));
        click(&mut game);
        assert_eq!(game.world.block(place), Block::JukeboxWaltz);
        assert_eq!(game.players[0].held().count, 0);
        assert_eq!(discs(&game), 0);
        click(&mut game);
        assert_eq!(game.world.block(place), Block::Jukebox);
        assert_eq!(discs(&game), 1);
        // Broken with one inside: nothing is lost.
        game.set_block(place, Block::JukeboxNight);
        game.set_block(place, Block::Air);
        assert_eq!(discs(&game), 2);

        // A creeper killed by a player leaves nothing, by a skeleton it does.
        for (shooter, expected) in [(1, 2), (50, 3)] {
            game.monsters.clear();
            let there = DVec3::new(20.5, 32.0, 20.5);
            let mut creeper = Monster::new(51, MonsterKind::Creeper, there);
            creeper.hurt(19, there);
            game.monsters.push(creeper);
            let archer = there + DVec3::X * 8.0;
            game.monsters
                .push(Monster::new(50, MonsterKind::Skeleton, archer));
            let (start, speed) = (there + DVec3::new(3.0, 1.0, 0.0), DVec3::NEG_X * 30.0);
            game.shots
                .push(Shot::new(60, ShotKind::Arrow, start, speed, shooter));
            for _ in 0..10 {
                game.move_shots(0.05);
            }
            assert_eq!(discs(&game), expected);
        }
        std::fs::remove_dir_all(folder).unwrap();
    }
}
