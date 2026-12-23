//! Drinking potions, throwing them, and the stands that make them.

use glam::{DVec3, IVec3};
use protocol::{Noise, Stack, ToClient};
use world::{Block, Effect};

use super::Game;
use crate::{monsters::MonsterKind, pockets::Window};

/// How far a thrown potion goes.
const SPLASH: f64 = 4.0;

/// Health that comes or goes at once.
fn amount(effect: Effect, level: u8, share: f64) -> u8 {
    let whole = if effect == Effect::Healing { 4 } else { 6 };
    ((whole << (level - 1)) as f64 * share).round() as u8
}

impl Game {
    pub(super) fn drink(&mut self, index: usize, slot: u8) {
        let player = &mut self.players[index];
        let potion = player.pockets.take_one(slot);
        let left = player.pockets.give(Stack::new(Block::GlassBottle, 1));
        player.send_inventory();
        let place = player.eyes();
        self.throw(index, left);
        self.make_noise(Noise::Eat {}, place);
        if let Some(effect) = potion.block.effect() {
            self.affect(index, effect, potion.levels[0], 1.0);
        }
    }

    /// `share` is 1 for all of it.
    pub(super) fn affect(&mut self, index: usize, effect: Effect, power: u8, share: f64) {
        let level = effect.level(power);
        let player = &mut self.players[index];
        match effect {
            Effect::Healing => player.heal(amount(effect, level, share)),
            Effect::Harming => _ = self.wound(index, amount(effect, level, share)),
            _ => {
                let seconds = effect.seconds(power) * share as f32;
                if seconds > 1.0 {
                    player.effects.add(effect, level, seconds);
                    player.send_effects();
                }
            }
        }
    }

    /// What a witch throws at someone. `player` is their place in the list of
    /// targets: wolves come after the players.
    pub(super) fn pick_potion(&self, witch: DVec3, player: usize, luck: u32) -> Block {
        let Some(player) = self.players.get(player) else {
            return Block::SplashHarmingPotion;
        };
        let has = |effect| player.effects.level(effect) > 0;
        let away = player.body.position.distance(witch);
        if away >= 8.0 && !has(Effect::Slowness) {
            Block::SplashSlownessPotion
        } else if player.health >= 8 && !has(Effect::Poison) {
            Block::SplashPoisonPotion
        } else if away <= 3.0 && !has(Effect::Weakness) && luck.is_multiple_of(4) {
            Block::SplashWeaknessPotion
        } else {
            Block::SplashHarmingPotion
        }
    }

    /// A thrown potion breaks.
    pub(super) fn splash(&mut self, place: DVec3, potion: Block, power: u8) {
        self.make_noise(Noise::Break {}, place);
        let position = place.floor().as_ivec3();
        for player in &mut self.players {
            if player.body.position.distance(place) < super::NOISE_DISTANCE {
                player.send(ToClient::Splash { position, potion });
            }
        }
        let Some(effect) = potion.effect() else {
            return;
        };
        // From the middle of the body.
        let share = |position: DVec3, height: f64| {
            let away = (position + DVec3::Y * height / 2.0).distance(place) - 0.8;
            (1.0 - away.max(0.0) / SPLASH).max(0.0)
        };
        for index in 0..self.players.len() {
            let body = self.players[index].body;
            let share = share(body.position, body.height);
            if share > 0.0 {
                self.affect(index, effect, power, share);
            }
        }
        for monster in &mut self.monsters {
            let share = share(monster.body.position, monster.body.height);
            // They are used to it.
            let share = match (monster.kind, effect) {
                (MonsterKind::Witch, Effect::Harming) => share * 0.15,
                _ => share,
            };
            let level = effect.level(power);
            // The dead are healed by what kills the others.
            let effect = match (effect, monster.kind.is_undead()) {
                (Effect::Healing, true) => Effect::Harming,
                (Effect::Harming, true) => Effect::Healing,
                (Effect::Poison | Effect::Regeneration, true) => continue,
                (effect, _) => effect,
            };
            match effect {
                _ if share <= 0.0 => {}
                Effect::Healing => monster.heal(amount(effect, level, share)),
                Effect::Harming => {
                    monster.hurt(amount(effect, level, share), place);
                    monster.hunter = monster.hunter.or(Some(0));
                }
                _ => {
                    let seconds = effect.seconds(power) * share as f32;
                    monster.effects.add(effect, level, seconds);
                }
            }
        }
        // shortcut: only what is instant works on animals, the rest when they
        // have effects of their own.
        let near: Vec<(u32, f64)> = self
            .animals
            .iter()
            .map(|animal| (animal.id, share(animal.body.position, animal.body.height)))
            .filter(|(_, share)| *share > 0.0)
            .collect();
        if effect == Effect::Harming {
            for (id, share) in near {
                self.strike(id, amount(effect, effect.level(power), share), place);
            }
        }
    }

    pub(super) fn tick_stands(&mut self, seconds: f64) {
        let mut changes = Vec::new();
        for (position, stand) in &mut self.stands {
            // Far from everyone, time stops.
            if self.world.block(*position) != Block::BrewingStand {
                continue;
            }
            let before = stand.progress();
            if stand.tick(seconds as f32) || stand.progress() != before {
                changes.push(*position);
            }
        }
        for position in changes {
            self.show_stand(position);
        }
    }

    /// Tells those who look into it.
    pub(super) fn show_stand(&mut self, position: IVec3) {
        let Some(stand) = self.stands.get(&position) else {
            return;
        };
        let (fire, done) = stand.progress();
        for player in &mut self.players {
            if player.pockets.window == Window::Stand(position) {
                player.pockets.show_chest(&stand.slots);
                player.send_inventory();
                player.send(ToClient::Furnace { fire, done });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        hunger::{MOST, RESERVE},
        monsters::Monster,
        network::{Event, Outbox},
        player::Player,
        save::{Save, SavedPlayer},
        shots::ShotKind,
        stands::{FUEL, INGREDIENT},
    };
    use glam::IVec2;
    use protocol::{CHEST_START, Click, MAX_HEALTH, ToServer};
    use std::sync::Arc;
    use world::{Chunk, Column, Effects, LONG, PLAIN, STRONG};

    #[test]
    fn potions_are_brewed_drunk_and_thrown() {
        let folder =
            std::env::temp_dir().join(format!("ft_minecraft_potions_{}", std::process::id()));
        let mut game = Game::new(Save::open(&folder, 1).unwrap());
        let mut column: Column = std::array::from_fn(|_| Arc::new(Chunk::filled(Block::Air)));
        column[0] = Arc::new(Chunk::filled(Block::Stone));
        game.world.columns.insert(IVec2::ZERO, column);
        let (outbox, _messages) = Outbox::for_tests();
        let mut splash = Stack::new(Block::SplashHarmingPotion, 1);
        splash.levels[0] = STRONG;
        let inventory = vec![
            Stack::new(Block::GlassBottle, 1),
            splash,
            Stack::new(Block::Sugar, 3),
            Stack::new(Block::BlazePowder, 2),
        ];
        let saved = SavedPlayer {
            position: DVec3::new(4.5, 32.0, 4.5),
            health: MAX_HEALTH,
            inventory,
            home: None,
            food: (MOST, RESERVE),
            experience: (0, 0),
            creative: false,
            effects: Effects::default(),
            awake: 0.0,
        };
        game.players
            .push(Player::new(1, "Steve".into(), outbox, saved));

        // Water, then a stand.
        let (water, stand) = (IVec3::new(6, 32, 4), IVec3::new(4, 32, 6));
        game.world.set_block(water, Block::Water);
        game.act(0, ToServer::UseOn { block: water });
        assert_eq!(game.players[0].in_hand(), Block::WaterBottle);
        game.world.set_block(stand, Block::BrewingStand);
        game.act(0, ToServer::Open { block: stand });
        for slot in 0..4 {
            let click = Click::Shift {};
            game.act(0, ToServer::Click { slot, click });
        }
        let slots = |game: &Game| game.stands[&stand].slots.clone().map(|slot| slot.block);
        assert_eq!(
            slots(&game)[INGREDIENT..=FUEL],
            [Block::Sugar, Block::BlazePowder]
        );
        assert_eq!(slots(&game)[0], Block::WaterBottle);
        // Nothing but a bottle goes at the bottom.
        let (left, bottle) = (|| Click::Left {}, CHEST_START as u8);
        game.act(
            0,
            ToServer::Click {
                slot: bottle + 3,
                click: left(),
            },
        );
        game.act(
            0,
            ToServer::Click {
                slot: bottle + 2,
                click: left(),
            },
        );
        assert_eq!(slots(&game)[2], Block::Air);
        game.act(
            0,
            ToServer::Click {
                slot: bottle + 3,
                click: left(),
            },
        );
        let mut awkward = Stack::new(Block::AwkwardPotion, 1);
        awkward.levels[0] = PLAIN;
        game.stands.get_mut(&stand).unwrap().slots[0] = awkward;
        for _ in 0..21 * 20 {
            game.tick_stands(0.05);
        }
        assert_eq!(slots(&game)[0], Block::SpeedPotion);
        let taken = Click::Shift {};
        game.act(
            0,
            ToServer::Click {
                slot: bottle,
                click: taken,
            },
        );
        game.act(0, ToServer::Close {});

        // Drunk, it works, leaves a bottle, and is remembered.
        let slot = game.players[0].pockets.find(Block::SpeedPotion).unwrap();
        game.act(0, ToServer::Eat { slot });
        assert_eq!(game.players[0].effects.level(Effect::Speed), 1);
        assert_eq!(
            game.players[0].pockets.block(slot),
            Some(Block::GlassBottle)
        );
        game.affect(0, Effect::FireResistance, LONG, 1.0);
        game.save();
        let saved = game.save.load_player("Steve").unwrap();
        assert_eq!(saved.effects, game.players[0].effects);
        game.players[0].body.in_lava = true;
        game.players[0].fire = 9.0;
        for _ in 0..60 {
            game.endure(0.05);
        }
        assert_eq!(game.players[0].health, MAX_HEALTH);

        // Poison never kills, and harming hurts monsters but heals the dead.
        game.affect(0, Effect::Poison, STRONG, 1.0);
        for _ in 0..60 * 20 {
            let player = &mut game.players[0];
            player.hunger.food = 10;
            player.tick(0.05);
        }
        assert_eq!(game.players[0].health, 1);
        let place = DVec3::new(20.5, 32.0, 20.5);
        for (id, kind) in [(90, MonsterKind::Creeper), (91, MonsterKind::Zombie)] {
            let mut monster = Monster::new(id, kind, place + DVec3::X * (id - 90) as f64);
            monster.hurt(10, place);
            game.monsters.push(monster);
        }
        let from = place + DVec3::new(0.5, 6.0, 0.0);
        let shot = ShotKind::Splash(Block::SplashHarmingPotion, STRONG);
        game.shoot(shot, from, DVec3::NEG_Y * 5.0, 1);
        for _ in 0..30 {
            game.move_shots(0.05);
        }
        let targets = [DVec3::new(28.5, 32.0, 28.5)];
        let ends = game
            .monsters
            .iter_mut()
            .map(|monster| monster.tick(&game.world, &targets, false, 0.05))
            .map(|deed| deed == crate::monsters::Deed::Die);
        assert_eq!(ends.collect::<Vec<_>>(), [true, false]);
        drop(game);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn strays_slow_down_and_cave_spiders_poison() {
        let folder =
            std::env::temp_dir().join(format!("ft_minecraft_strays_{}", std::process::id()));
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
        let bob = DVec3::new(5.5, 32.0, 5.5);
        for (kind, far, effect) in [
            (MonsterKind::Skeleton, 6.0, None),
            (MonsterKind::Stray, 6.0, Some(Effect::Slowness)),
            (MonsterKind::Spider, 1.0, None),
            (MonsterKind::CaveSpider, 1.0, Some(Effect::Poison)),
        ] {
            game.monsters.clear();
            game.monsters
                .push(Monster::new(90, kind, bob + DVec3::X * far));
            game.players[0].effects = Effects::default();
            let is_touched = |game: &Game| {
                let effects = &game.players[0].effects;
                [Effect::Slowness, Effect::Poison].map(|effect| effects.level(effect) > 0)
            };
            for _ in 0..20 * 15 {
                // It is night for them, and Bob never dies.
                game.time = world::DAY_SECONDS * 0.75;
                (game.players[0].health, game.players[0].body.position) = (MAX_HEALTH, bob);
                game.move_monsters(0.05);
                game.move_shots(0.05);
                if is_touched(&game) != [false; 2] {
                    break;
                }
            }
            let wanted = [Effect::Slowness, Effect::Poison].map(|e| Some(e) == effect);
            assert_eq!(is_touched(&game), wanted);
        }
        drop(game);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn witches_pick_potions_and_throw_them_at_us() {
        let folder =
            std::env::temp_dir().join(format!("ft_minecraft_witch_{}", std::process::id()));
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
        let bob = DVec3::new(5.5, 32.0, 5.5);
        game.players[0].body.position = bob;
        let (near, far) = (bob + DVec3::X * 2.0, bob + DVec3::X * 9.0);
        assert_eq!(game.pick_potion(far, 0, 1), Block::SplashSlownessPotion);
        assert_eq!(game.pick_potion(near, 0, 1), Block::SplashPoisonPotion);
        game.affect(0, Effect::Poison, PLAIN, 1.0);
        assert_eq!(game.pick_potion(near, 0, 1), Block::SplashHarmingPotion);
        assert_eq!(game.pick_potion(near, 0, 4), Block::SplashWeaknessPotion);
        assert_eq!(game.pick_potion(near, 9, 4), Block::SplashHarmingPotion);

        let (id, kind) = (90, MonsterKind::Witch);
        game.monsters.push(Monster::new(id, kind, far));
        for _ in 0..20 * 3 {
            game.move_monsters(0.05);
            game.move_shots(0.05);
        }
        assert!(game.players[0].effects.level(Effect::Slowness) > 0);
        drop(game);
        std::fs::remove_dir_all(folder).unwrap();
    }
}
