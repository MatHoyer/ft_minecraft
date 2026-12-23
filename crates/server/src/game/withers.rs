//! Withers: called with skulls on soul sand, they fly around and shoot at
//! everyone.

use glam::{DVec3, IVec3};
use protocol::{Noise, ToClient};
use world::{Block, FACINGS};

use super::Game;
use crate::{
    dragon::MOST_HEALTH,
    monsters::{Monster, MonsterKind},
    pockets::EMPTY,
};

/// How far someone sees its health from.
const SHOWN: f64 = 80.0;

impl Game {
    /// Three skulls on a T of soul sand, the last one just put at `skull`.
    pub(super) fn wake_wither(&mut self, skull: IVec3) {
        let is = |place: IVec3, block: Block| self.world.block(place).base() == block;
        let whole = FACINGS[..2].iter().find_map(|side| {
            (-1..=1).map(|i| skull + side * i).find_map(|middle| {
                let heads = [middle, middle + side, middle - side];
                let chest = middle - IVec3::Y;
                let body = [chest, chest + side, chest - side, chest - IVec3::Y];
                let is_whole = heads.iter().all(|head| is(*head, Block::WitherSkull))
                    && body.iter().all(|place| is(*place, Block::SoulSand));
                is_whole.then_some((heads, body))
            })
        });
        let Some((heads, body)) = whole else {
            return;
        };
        for place in heads.into_iter().chain(body) {
            self.set_block(place, Block::Air);
        }
        let feet = body[3].as_dvec3() + DVec3::new(0.5, 0.01, 0.5);
        self.make_noise(Noise::Roar {}, feet);
        let id = self.new_id();
        self.monsters
            .push(Monster::new(id, MonsterKind::Wither, feet));
    }

    /// Those that were there when the world was closed.
    pub(super) fn load_withers(&mut self) {
        for (place, health) in self.save.load_withers() {
            let id = self.new_id();
            self.monsters.push(Monster::old_wither(id, place, health));
        }
    }

    pub(super) fn withers(&self) -> impl Iterator<Item = &Monster> {
        let is_wither = |monster: &&Monster| monster.kind == MonsterKind::Wither;
        self.monsters.iter().filter(is_wither)
    }

    /// Breaks what is around it.
    pub(super) fn smash(&mut self, feet: DVec3) {
        let low = (feet - DVec3::new(1.0, 0.0, 1.0)).floor().as_ivec3();
        for i in 0..3 * 3 * 4 {
            let place = low + IVec3::new(i % 3, i / 9, i / 3 % 3);
            let block = self.world.block(place);
            if block.is_breakable() && !block.is_blast_proof() {
                self.break_block(place, &EMPTY);
            }
        }
    }

    /// What is left of the boss each player fights.
    pub(super) fn show_bosses(&mut self) {
        let withers: Vec<(DVec3, u8)> = self
            .withers()
            .map(|wither| (wither.body.position, wither.left()))
            .collect();
        let dragon = (self.dragon_health as u32 * 255 / MOST_HEALTH as u32) as u8;
        for player in &mut self.players {
            let place = player.body.position;
            let near = withers.iter().find(|(at, _)| at.distance(place) < SHOWN);
            let shown = match near {
                Some((_, left)) => (*left, true),
                None if player.fights_dragon() => (dragon, false),
                None => (0, false),
            };
            if player.shown_boss != shown {
                player.shown_boss = shown;
                let (left, is_wither) = shown;
                player.send(ToClient::Boss { left, is_wither });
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
    use glam::IVec2;
    use protocol::ToServer;
    use std::sync::Arc;
    use world::{Chunk, Column, Effect};

    #[test]
    fn a_wither_is_called_fights_and_leaves_a_star() {
        let folder =
            std::env::temp_dir().join(format!("ft_minecraft_wither_{}", std::process::id()));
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
        game.players[0].body.position = DVec3::new(28.5, 32.0, 10.5);

        let foot = IVec3::new(10, 32, 10);
        let (up, side) = (IVec3::Y, IVec3::X);
        for place in [foot, foot + up, foot + up + side, foot + up - side] {
            game.set_block(place, Block::SoulSand);
        }
        let head = foot + up * 2;
        for skull in [head + side, head, head - side] {
            assert_eq!(game.withers().count(), 0);
            game.set_block(skull, Block::PlacedSkull);
            game.wake_wither(skull);
        }
        assert_eq!(game.withers().count(), 1);
        assert_eq!(game.world.block(foot), Block::Air);
        let id = game.withers().next().unwrap().id;

        // Nothing hurts it while it grows, then it blows up what is around.
        game.set_block(foot + side * 3, Block::Planks);
        game.move_monsters(0.05);
        game.show_bosses();
        assert!(game.players[0].shown_boss.0 < 20 && game.players[0].shown_boss.1);
        game.strike(id, 100, DVec3::ZERO);
        let mut seconds = 0.0;
        while game.world.block(foot + side * 3) != Block::Air {
            game.move_monsters(0.05);
            seconds += 0.05;
            assert!(seconds < 15.0, "it never wakes");
        }
        assert!(seconds > 5.0, "{seconds}");
        game.show_bosses();
        assert_eq!(game.players[0].shown_boss, (255, true));

        // It shoots at the one it sees.
        let mut has_shot = false;
        for _ in 0..20 * 10 {
            game.players[0].health = 20;
            game.players[0].body.position = DVec3::new(28.5, 32.0, 10.5);
            game.move_monsters(0.05);
            has_shot |= !game.shots.is_empty();
            game.move_shots(0.05);
        }
        assert!(has_shot);
        game.affect(0, Effect::Wither, world::PLAIN, 1.0);
        game.players[0].health = 2;
        let mut lost = 0;
        for _ in 0..20 * 9 {
            let player = &mut game.players[0];
            player.tick(0.05);
            lost += player.endure(&game.world, 0.05);
        }
        assert_eq!(lost, 4);

        // Hurt, it breaks its way out. It is there again after a restart.
        let place = game.withers().next().unwrap().body.position;
        let inside = place.floor().as_ivec3() + IVec3::Y;
        game.set_block(inside, Block::Stone);
        game.strike(id, 100, DVec3::ZERO);
        game.move_monsters(0.05);
        assert_eq!(game.world.block(inside), Block::Air);
        game.save();
        let other = Game::new(Save::open(&folder, 1).unwrap());
        let left = other.withers().next().unwrap().left();
        assert!((100..200).contains(&left), "{left}");
        drop(other);

        for _ in 0..3 {
            game.strike(id, 100, DVec3::ZERO);
        }
        game.items.clear();
        game.move_monsters(0.05);
        assert_eq!(game.withers().count(), 0);
        let stars = game.items.iter().map(|item| &item.stack);
        let stars: Vec<u32> = stars
            .filter(|stack| stack.block == Block::NetherStar)
            .map(|stack| stack.count)
            .collect();
        assert_eq!(stars, [1]);
        drop(game);
        std::fs::remove_dir_all(folder).unwrap();
    }
}
