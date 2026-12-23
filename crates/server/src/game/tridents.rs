//! Crossbows, and tridents that come back.

use glam::{DQuat, DVec3};
use protocol::{Noise, Stack};
use world::{Block, Power};

use super::{Game, Item};
use crate::{
    pockets::wear_down,
    shots::{Shot, ShotKind},
};

const BOLT_SPEED: f64 = 63.0;
const THROW_SPEED: f64 = 45.0;
const RETURN_SPEED: f64 = 14.0;
/// A trident that was not held long enough stays in hand.
const LEAST_POWER: f32 = 0.4;
/// Between the three arrows of `Power::Multishot`.
const SPREAD: f64 = 0.17;

impl Game {
    /// The arrow stays in it until the next click.
    pub(super) fn load_crossbow(&mut self, index: usize) {
        let player = &mut self.players[index];
        let Some(slot) = player.pockets.find(Block::Arrow) else {
            return;
        };
        player.pockets.take_one(slot);
        let loaded = Stack {
            block: Block::LoadedCrossbow,
            ..player.held().clone()
        };
        player.replace_held(loaded);
        let position = player.eyes();
        self.make_noise(Noise::Place {}, position);
    }

    pub(super) fn shoot_crossbow(&mut self, index: usize) {
        let player = &mut self.players[index];
        let (id, eyes, look) = (player.id, player.eyes(), player.look());
        let held = player.held().clone();
        player.replace_held(Stack {
            block: Block::Crossbow,
            ..held.clone()
        });
        let angles = match held.level(Power::Multishot) {
            0 => &[0.0][..],
            _ => &[0.0, -SPREAD, SPREAD],
        };
        for angle in angles {
            let way = DQuat::from_rotation_y(*angle) * look;
            self.shoot(ShotKind::Arrow, eyes, way * BOLT_SPEED, id);
            if let Some(shot) = self.shots.last_mut() {
                shot.is_free = *angle == 0.0;
                shot.pierces = held.level(Power::Piercing);
            }
        }
        self.use_tool(index, 1);
    }

    pub(super) fn throw_trident(&mut self, index: usize, power: f32) {
        if power < LEAST_POWER {
            return;
        }
        let luck = self.luck();
        let player = &mut self.players[index];
        let (id, eyes, look) = (player.id, player.eyes(), player.look());
        let mut thing = player.held().clone();
        let impaling = thing.level(Power::Impaling);
        let is_creative = player.creative;
        if !is_creative {
            player.take_from_hand();
            player.send_inventory();
            wear_down(&mut thing, 1, luck);
        }
        self.shoot(ShotKind::Trident, eyes, look * THROW_SPEED, id);
        if let Some(shot) = self.shots.last_mut() {
            shot.strength = impaling;
            shot.thing = Some(thing).filter(|thing| !is_creative && thing.count > 0);
            shot.is_free = shot.thing.is_some();
        }
    }

    /// How much more it hurts someone in water. It also calls lightning on them.
    pub(super) fn pierce_wet(&mut self, shot: &Shot, id: u32) -> u8 {
        let monsters = self.monsters.iter().map(|m| (m.id, m.body));
        let animals = self.animals.iter().map(|a| (a.id, a.body));
        let players = self.players.iter().map(|p| (p.id, p.body));
        let body = monsters
            .chain(animals)
            .chain(players)
            .find(|(other, _)| *other == id)
            .map(|(_, body)| body);
        let calls = |thing: &Stack| thing.level(Power::Channeling) > 0;
        if let Some(body) = body
            && self.weather.thunders
            && shot.thing.as_ref().is_some_and(calls)
        {
            let place = body.position.floor().as_ivec3();
            self.strike_lightning(place.x, place.z);
        }
        match body {
            Some(body) if body.in_water => shot.strength * 2,
            _ => 0,
        }
    }

    /// It hit someone or a wall. Returns it if it stays in the air.
    pub(super) fn land_trident(&mut self, mut shot: Shot, is_in_wall: bool) -> Option<Shot> {
        let thing = shot.thing.as_ref()?;
        if thing.level(Power::Loyalty) > 0 {
            shot.returns = true;
            return Some(shot);
        }
        if is_in_wall {
            return Some(shot);
        }
        self.drop_shot(&mut shot);
        None
    }

    /// What was thrown lies there.
    pub(super) fn drop_shot(&mut self, shot: &mut Shot) {
        if let Some(thing) = shot.thing.take() {
            let id = self.new_id();
            let back = -shot.velocity.normalize_or_zero();
            let from = shot.position + back * 0.4;
            let mut item = Item::thrown(id, thing, from, DVec3::ZERO);
            item.body.velocity = DVec3::Y * 2.0;
            self.items.push(item);
        }
    }

    /// Back to who threw it, through everything. None once it is there.
    pub(super) fn bring_back(&mut self, mut shot: Shot, seconds: f64) -> Option<Shot> {
        let Some(owner) = self.players.iter_mut().find(|p| p.id == shot.owner) else {
            self.drop_shot(&mut shot);
            return None;
        };
        let line = owner.eyes() - DVec3::Y * 0.3 - shot.position;
        let loyalty = shot.thing.as_ref().map_or(1, |t| t.level(Power::Loyalty));
        let step = RETURN_SPEED * loyalty.max(1) as f64 * seconds;
        if line.length() > step + 0.5 {
            shot.velocity = line.normalize_or_zero() * RETURN_SPEED;
            shot.position += line.normalize_or_zero() * step;
            return Some(shot);
        }
        let position = owner.eyes();
        if let Some(thing) = shot.thing.take() {
            let left = owner.pockets.give(thing);
            owner.send_inventory();
            shot.thing = Some(left).filter(|left| left.count > 0);
        }
        self.make_noise(Noise::Pickup {}, position);
        self.drop_shot(&mut shot);
        None
    }
}

#[cfg(test)]
mod tests {
    use glam::{IVec2, IVec3};
    use protocol::ToServer;
    use std::sync::Arc;
    use world::{Chunk, Column};

    use super::*;
    use crate::{
        monsters::{Monster, MonsterKind},
        network::{Event, Outbox},
        save::Save,
    };

    fn with(block: Block, power: Power, level: u8) -> Stack {
        let mut stack = Stack::new(block, 1);
        let place = block.powers().iter().position(|p| *p == Some(power));
        stack.levels[place.unwrap()] = level;
        stack
    }

    #[test]
    fn crossbows_wait_loaded_and_tridents_come_back() {
        let name = format!("ft_minecraft_tridents_{}", std::process::id());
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
        // Looks toward -z, at two zombies in a line.
        game.players[0].body.position = DVec3::new(5.5, 32.0, 20.5);
        (game.players[0].yaw, game.players[0].pitch) = (0.0, 0.0);
        let zombie = |id, z| Monster::new(id, MonsterKind::Zombie, DVec3::new(5.5, 32.0, z));
        game.monsters = vec![zombie(90, 16.5), zombie(91, 13.5)];
        let health = |game: &Game| [0, 1].map(|i| game.monsters[i].health());
        let shoot = |game: &mut Game| {
            game.act(0, ToServer::Shoot { power: 1.0 });
        };
        let wait = |game: &mut Game, ticks| {
            for _ in 0..ticks {
                game.move_shots(0.05);
            }
        };

        game.players[0].replace_held(with(Block::Crossbow, Power::Piercing, 1));
        shoot(&mut game);
        assert_eq!(game.players[0].in_hand(), Block::Crossbow, "no arrow");
        game.players[0].pockets.give(Stack::new(Block::Arrow, 1));
        shoot(&mut game);
        assert_eq!(game.players[0].in_hand(), Block::LoadedCrossbow);
        assert!(game.shots.is_empty());
        shoot(&mut game);
        assert_eq!(game.players[0].in_hand(), Block::Crossbow);
        assert_eq!(game.players[0].held().level(Power::Piercing), 1);
        wait(&mut game, 10);
        assert!(health(&game).iter().all(|health| *health < 20), "through");

        let before = health(&game);
        game.players[0].replace_held(with(Block::Trident, Power::Loyalty, 1));
        game.act(0, ToServer::Shoot { power: 0.1 });
        assert_eq!(game.players[0].in_hand(), Block::Trident, "too short");
        shoot(&mut game);
        assert_eq!(game.players[0].in_hand(), Block::Air);
        wait(&mut game, 40);
        assert!(health(&game)[0] < before[0]);
        assert_eq!(game.players[0].in_hand(), Block::Trident);
        assert_eq!(game.players[0].held().wear, 1);

        // Without it, it stays in the wall until someone comes.
        game.monsters.clear();
        for y in 32..36 {
            game.set_block(IVec3::new(5, y, 10), Block::Stone);
        }
        game.players[0].replace_held(Stack::new(Block::Trident, 1));
        shoot(&mut game);
        wait(&mut game, 40);
        assert_eq!(game.players[0].in_hand(), Block::Air);
        assert!(game.shots[0].is_stuck());
        game.players[0].body.position.z = 11.5;
        wait(&mut game, 2);
        assert_eq!(game.players[0].in_hand(), Block::Trident);
        std::fs::remove_dir_all(folder).unwrap();
    }
}
