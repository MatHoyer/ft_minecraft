//! Phantoms come at night for those who didn't sleep for three days.

use glam::DVec3;
use world::{Block, DAY_SECONDS, Realm};

use super::Game;
use crate::monsters::{Monster, MonsterKind};

const TIRED: f32 = 3.0 * DAY_SECONDS as f32;
const SECONDS_BETWEEN_VISITS: f32 = 60.0;
const HIGH: f64 = 22.0;
const MOST_NEAR: usize = 4;

impl Game {
    pub(super) fn send_phantoms(&mut self, seconds: f64) {
        let is_night = world::is_night(self.time);
        for index in 0..self.players.len() {
            let player = &mut self.players[index];
            let place = player.body.position;
            if player.creative || Realm::at(place.x as i32) != Realm::Overworld {
                continue;
            }
            let visits = (player.awake / SECONDS_BETWEEN_VISITS) as u32;
            player.awake += seconds as f32;
            let comes = (player.awake / SECONDS_BETWEEN_VISITS) as u32 != visits;
            let eyes = player.eyes().floor().as_ivec3();
            if !comes || !is_night || player.awake < TIRED || !self.world.sees_sky(eyes) {
                continue;
            }
            let near = self.monsters.iter().filter(|m| {
                m.kind == MonsterKind::Phantom && m.body.position.distance(place) < HIGH * 3.0
            });
            let room = MOST_NEAR.saturating_sub(near.count()) as u32;
            for i in 0..(1 + self.luck() % 3).min(room) {
                let above = place + DVec3::new(i as f64 * 2.0 - 2.0, HIGH, 0.0);
                if self.world.block(above.floor().as_ivec3()) == Block::Air {
                    let id = self.new_id();
                    self.monsters
                        .push(Monster::new(id, MonsterKind::Phantom, above));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        game::{Event, Outbox},
        save::Save,
    };
    use glam::IVec2;
    use protocol::ToServer;
    use std::sync::Arc;
    use world::{Chunk, Column, Effect};

    #[test]
    fn those_who_do_not_sleep_get_visits() {
        let folder =
            std::env::temp_dir().join(format!("ft_minecraft_phantoms_{}", std::process::id()));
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
        game.players[0].body.position = DVec3::new(16.5, 32.0, 16.5);
        game.time = DAY_SECONDS * 0.75;
        let wait = |game: &mut Game| {
            for _ in 0..61 {
                game.send_phantoms(1.0);
            }
            game.monsters.len()
        };
        assert_eq!(wait(&mut game), 0);
        game.players[0].awake = TIRED;
        game.players[0].creative = true;
        assert_eq!(wait(&mut game), 0);
        game.players[0].creative = false;
        assert!((1..=3).contains(&wait(&mut game)));
        for _ in 0..5 {
            wait(&mut game);
        }
        assert_eq!(game.monsters.len(), MOST_NEAR);

        // It is remembered, and sleeping ends it.
        let saved = game.players[0].saved();
        game.save.save_player("Bob", &saved).unwrap();
        assert!(game.save.load_player("Bob").unwrap().awake > TIRED);
        game.players[0].asleep = Some(game.players[0].body.position);
        game.sleep();
        assert_eq!(game.players[0].awake, 0.0);

        let health = game.players[0].health;
        game.players[0].effects.add(Effect::SlowFalling, 1, 9.0);
        game.act(0, ToServer::Land { blocks: 9.0 });
        assert_eq!(game.players[0].health, health);
        game.players[0].effects = Default::default();
        game.act(0, ToServer::Land { blocks: 9.0 });
        assert!(game.players[0].health < health);
        std::fs::remove_dir_all(folder).unwrap();
    }
}
