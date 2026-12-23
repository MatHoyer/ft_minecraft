//! Wolves: a bone or a few make one a friend, who follows and defends its owner.
//! And cats, who like fish, and only follow.

use glam::DVec3;
use protocol::Noise;
use world::{Block, Realm};

use super::Game;
use crate::{
    animals::{Animal, AnimalKind},
    monsters::MonsterKind,
    player::Player,
};

/// How far they fight.
const SIGHT: f64 = 20.0;
const REACH: f64 = 2.0;
const BITE: u8 = 4;
/// Less: they come in packs, and nothing protects between two bites.
const WILD_BITE: u8 = 3;
/// From their owner: they walk to them, then appear next to them.
const FAR: f64 = 3.5;
const TOO_FAR: f64 = 12.0;

impl Game {
    /// The right button on a wolf or a cat.
    pub(super) fn pet(&mut self, index: usize, wolf: usize) {
        const TRIES: u32 = 3;
        let luck = self.luck();
        let player = &mut self.players[index];
        let wolf = &mut self.animals[wolf];
        let held = player.in_hand();
        let noise = if wolf.owner.is_empty() {
            if held != wolf.kind.food() || wolf.enemy.is_some() {
                return;
            }
            player.take_from_hand();
            if luck.is_multiple_of(TRIES) {
                wolf.tame(&player.name);
                wolf.call()
            } else {
                Noise::Eat {}
            }
        } else if wolf.feed(held) {
            player.take_from_hand();
            Noise::Eat {}
        } else if wolf.owner != player.name {
            return;
        } else if wolf.dye(held) {
            player.take_from_hand();
            Noise::Place {}
        } else {
            wolf.is_sitting = !wolf.is_sitting;
            wolf.enemy = None;
            return;
        };
        let place = wolf.body.position;
        self.make_noise(noise, place);
    }

    /// `attacker` hurt `target`: the wolves of both have something to say.
    pub(super) fn rouse(&mut self, attacker: u32, target: u32) {
        let name = |id| {
            let player = self.players.iter().find(|player| player.id == id);
            player.map(|player| player.name.clone())
        };
        let (attacker_name, target_name) = (name(attacker), name(target));
        let victim = self.animals.iter().find(|animal| animal.id == target);
        // Their friends don't fight each other, nor those of the village.
        let owner = victim.map(|animal| animal.owner.clone());
        let is_guarded = victim.is_some_and(|animal| animal.kind.has_home());
        let pack = victim
            .filter(|animal| animal.kind.fights() && animal.owner.is_empty())
            .map(|animal| (animal.kind, animal.body.position));
        for wolf in &mut self.animals {
            if !wolf.kind.fights() || wolf.is_sitting || wolf.is_young() {
                continue;
            }
            if wolf.owner.is_empty() {
                let is_near = pack.is_some_and(|(kind, at)| {
                    kind == wolf.kind && at.distance(wolf.body.position) < SIGHT
                });
                if is_near && wolf.id != attacker {
                    wolf.enemy = Some(attacker);
                }
                continue;
            }
            let is_owner = |name: &Option<String>| name.as_ref() == Some(&wolf.owner);
            if (is_owner(&target_name) || wolf.id == target) && !is_owner(&attacker_name) {
                wolf.enemy = Some(attacker);
            } else if is_owner(&attacker_name) && !is_owner(&owner) && !is_guarded {
                wolf.enemy = Some(target);
            }
        }
    }

    /// Wild cats only let those with fish come close.
    pub(super) fn scare_cats(&mut self, people: &[(DVec3, Block)]) {
        const SHY: f64 = 5.0;
        let cats = self.animals.iter_mut();
        for cat in cats.filter(|cat| cat.kind == AnimalKind::Cat && !cat.is_tame()) {
            let place = cat.body.position;
            let mut feared = people.iter().filter(|(_, held)| *held != cat.kind.food());
            if let Some((someone, _)) = feared.find(|(at, _)| at.distance(place) < SHY) {
                cat.avoid(*someone);
            }
        }
    }

    /// Where the one they fight is, if they still can.
    fn foe(&self, id: u32) -> Option<DVec3> {
        let is_there = |player: &&Player| player.id == id && player.travel.is_none();
        let player = self.players.iter().find(is_there);
        let monster = self.monsters.iter().find(|monster| monster.id == id);
        let animal = self.animals.iter().find(|animal| animal.id == id);
        player
            .filter(|player| !player.creative)
            .map(|player| player.body.position)
            // They know what creepers do.
            .or(monster
                .filter(|monster| monster.kind != MonsterKind::Creeper)
                .map(|monster| monster.body.position))
            .or(animal.map(|animal| animal.body.position))
    }

    /// Those who fight, and where: monsters fight back.
    pub(super) fn fighting_wolves(&self) -> Vec<(u32, DVec3)> {
        self.animals
            .iter()
            .filter(|animal| animal.kind == AnimalKind::Wolf && animal.prey.is_some())
            .map(|wolf| (wolf.id, wolf.body.position))
            .collect()
    }

    pub(super) fn hunt(&mut self, seconds: f64) {
        let mut bites = Vec::new();
        for index in 0..self.animals.len() {
            let wolf = &self.animals[index];
            if !wolf.kind.fights() && wolf.kind != AnimalKind::Fox {
                continue;
            }
            let place = wolf.body.position;
            let foe = wolf
                .enemy
                .and_then(|id| Some((id, self.foe(id)?)))
                .filter(|(_, there)| there.distance(place) < SIGHT && !wolf.is_sitting);
            let wolf = &mut self.animals[index];
            wolf.enemy = foe.map(|(id, _)| id);
            wolf.prey = foe.map(|(_, there)| there);
            wolf.until_hit -= seconds;
            if let Some((id, there)) = foe
                && wolf.until_hit <= 0.0
                && there.distance(place) < REACH
            {
                wolf.until_hit = 1.0;
                let bite = match wolf.kind {
                    AnimalKind::PolarBear => 6,
                    AnimalKind::Fox | AnimalKind::Bee => 2,
                    _ if wolf.owner.is_empty() => WILD_BITE,
                    _ => BITE,
                };
                bites.push((wolf.id, id, place, bite, !wolf.owner.is_empty()));
            }
        }
        for (wolf, target, from, bite, is_tame) in bites {
            self.make_noise(Noise::Attack {}, from);
            let monster = self.monsters.iter_mut().find(|m| m.id == target);
            if let Some(monster) = monster.filter(|_| is_tame) {
                // What it leaves is for the owner.
                monster.hunter = monster.hunter.or(Some(0));
            }
            self.strike(target, bite, from);
            self.rouse(wolf, target);
            self.lose_sting(wolf, target);
        }
    }

    /// Where the owner of this wolf or cat is, when it has to join them.
    pub(super) fn owner_to_join(&self, wolf: &Animal) -> Option<DVec3> {
        if !wolf.kind.is_pet() || wolf.owner.is_empty() || wolf.is_sitting || wolf.lead.is_some() {
            return None;
        }
        let is_owner = |player: &&Player| player.name == wolf.owner && player.travel.is_none();
        let owner = self.players.iter().find(is_owner)?.body.position;
        let position = wolf.body.position;
        let is_same = Realm::at(owner.x as i32) == Realm::at(position.x as i32);
        (is_same && owner.distance(position) > FAR).then_some(owner)
    }

    /// Those left behind appear next to their owner.
    pub(super) fn bring_pets(&mut self) {
        for index in 0..self.animals.len() {
            let wolf = &self.animals[index];
            if !wolf.kind.is_pet() || wolf.prey.is_some() {
                continue;
            }
            let position = wolf.body.position;
            let Some(owner) = self
                .owner_to_join(wolf)
                .filter(|owner| owner.distance(position) > TOO_FAR)
            else {
                continue;
            };
            let angle = wolf.id as f64;
            let side = DVec3::new(angle.cos(), 0.0, angle.sin()) * 2.0;
            let place = self.floor_near(owner + side);
            // Not at the bottom of the cliff they fly over.
            if let Some(place) = place.filter(|place| place.distance(owner) < TOO_FAR / 2.0) {
                let body = &mut self.animals[index].body;
                body.position = place;
                body.velocity = DVec3::ZERO;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        monsters::Monster,
        network::Outbox,
        save::{Save, SavedPlayer},
    };
    use glam::{IVec2, IVec3};
    use protocol::{MAX_HEALTH, Stack, ToServer};
    use std::sync::Arc;
    use world::{Chunk, Column, Effects};

    #[test]
    fn a_tame_wolf_follows_fights_and_sits() {
        let folder = std::env::temp_dir().join(format!("ft_minecraft_wolf_{}", std::process::id()));
        let mut game = Game::new(Save::open(&folder, 1).unwrap());
        for x in 0..4 {
            let mut column: Column = std::array::from_fn(|_| Arc::new(Chunk::filled(Block::Air)));
            column[0] = Arc::new(Chunk::filled(Block::Stone));
            game.world.columns.insert(IVec2::new(x, 0), column);
        }
        let place = DVec3::new(10.5, 32.0, 10.5);
        let mut keep = Vec::new();
        for (i, name) in ["Steve", "Alex"].into_iter().enumerate() {
            let (outbox, messages) = Outbox::for_tests();
            keep.push(messages);
            let saved = SavedPlayer {
                position: place + DVec3::Z * i as f64,
                health: MAX_HEALTH,
                inventory: vec![
                    Stack::new(Block::Bone, 60),
                    Stack::new(Block::RawBeef, 9),
                    Stack::new(Block::Lapis, 1),
                ],
                home: None,
                food: (20, 0.0),
                experience: (0, 0),
                creative: false,
                effects: Effects::default(),
                awake: 0.0,
            };
            let id = i as u32 + 1;
            game.players
                .push(Player::new(id, name.into(), outbox, saved));
        }
        let wolf = |id, at| Animal::new(id, AnimalKind::Wolf, at);
        game.animals.push(wolf(50, place + DVec3::X));
        let hold = |game: &mut Game, player, slot| game.act(player, ToServer::Hold { slot });
        let touch = |game: &mut Game, player| game.act(player, ToServer::Use { target: 50 });

        hold(&mut game, 0, 1);
        touch(&mut game, 0);
        assert!(!game.animals[0].is_sitting, "wild ones don't care");
        hold(&mut game, 0, 0);
        for _ in 0..60 {
            if game.animals[0].owner.is_empty() {
                touch(&mut game, 0);
            }
        }
        let tame = &game.animals[0];
        assert!(tame.owner == "Steve" && tame.is_sitting && tame.health == 20);
        touch(&mut game, 1);
        assert!(game.animals[0].is_sitting, "it only listens to its owner");
        hold(&mut game, 0, 2);
        touch(&mut game, 0);
        let blue = Block::BlueWool.color().unwrap() as u8;
        assert!(matches!(
            game.animals[0].entity().kind,
            protocol::EntityKind::Animal { species: protocol::Species::Wolf { collar, .. }, .. }
                if collar == blue
        ));
        // Hungry only when hurt, or to have young.
        game.animals[0].health = 10;
        hold(&mut game, 1, 1);
        touch(&mut game, 1);
        assert_eq!(game.animals[0].health, 13);

        // It waits there, until told otherwise.
        let run = |game: &mut Game, seconds: usize| {
            for _ in 0..seconds * 20 {
                game.move_animals(0.05);
                game.move_monsters(0.05);
            }
        };
        let apart = |game: &Game| {
            let there = game.players[0].body.position;
            game.animals[0].body.position.distance(there)
        };
        game.players[0].body.position.x += 9.0;
        run(&mut game, 4);
        assert!(apart(&game) > 7.0);
        touch(&mut game, 0);
        assert!(game.animals[0].is_sitting, "too far to touch it");
        game.animals[0].is_sitting = false;
        run(&mut game, 4);
        assert!(apart(&game) < 4.0);
        game.players[0].body.position.x += 40.0;
        run(&mut game, 1);
        assert!(apart(&game) < 5.0, "left behind");

        // What hurts its owner, or what its owner hurts.
        game.time = world::DAY_SECONDS * 0.75;
        let there = game.players[0].body.position;
        let zombie = Monster::new(900, MonsterKind::Zombie, there + DVec3::X * 1.5);
        game.monsters.push(zombie);
        let creeper = Monster::new(901, MonsterKind::Creeper, there + DVec3::Z * 15.0);
        game.monsters.push(creeper);
        game.rouse(1, 901);
        game.move_animals(0.05);
        assert_eq!(game.animals[0].prey, None, "not creepers");
        game.monsters.pop();
        run(&mut game, 14);
        // Not killed by the sun: only then does it leave experience.
        assert!(game.monsters.is_empty() && !game.orbs.is_empty());
        assert!(!game.animals.is_empty(), "it won");

        // Saved with its owner.
        let mut bytes = Vec::new();
        game.animals[0].is_sitting = true;
        game.animals[0].write(&mut bytes);
        let mut input = bytes.as_slice();
        let read = Animal::read(5, &mut input).unwrap();
        assert!(input.is_empty() && read.is_sitting && read.owner == "Steve");

        // Wild ones fight together, not against those who can't be hurt.
        game.animals.clear();
        let there = game.players[0].body.position;
        for i in 0..3 {
            let at = there + DVec3::new(-3.0, 0.0, i as f64);
            game.animals.push(wolf(60 + i, at));
        }
        game.strike(60, 1, there);
        game.rouse(1, 60);
        assert!(game.animals.iter().all(|wolf| wolf.enemy == Some(1)));
        game.players[0].health = MAX_HEALTH;
        run(&mut game, 1);
        assert!(game.players[0].health < MAX_HEALTH);
        game.players[0].creative = true;
        run(&mut game, 1);
        assert!(game.animals.iter().all(|wolf| wolf.enemy.is_none()));
        assert_eq!(game.world.block(IVec3::new(10, 31, 10)), Block::Stone);
        drop(game);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn wolves_live_in_forests_of_sequoias() {
        let folder = std::env::temp_dir().join(format!("ft_minecraft_pack_{}", std::process::id()));
        let mut game = Game::new(Save::open(&folder, 42).unwrap());
        let is_forest = |game: &Game, column: &IVec2| {
            let middle = column * world::CHUNK_SIZE + world::CHUNK_SIZE / 2;
            game.generator.surface(middle.x, middle.y).biome == worldgen::Biome::SequoiaForest
        };
        let all = (-60..60).flat_map(|x| (-60..60).map(move |z| IVec2::new(x, z)));
        let forest: Vec<IVec2> = all.filter(|c| is_forest(&game, c)).take(150).collect();
        for column in &forest {
            let blocks = game.generator.column(*column);
            game.world.columns.insert(*column, blocks);
            game.settle(*column);
        }
        let is_wolf = |animal: &&Animal| animal.kind == AnimalKind::Wolf;
        let wolves = game.animals.iter().filter(is_wolf).count();
        println!("{wolves} wolves in {} columns", forest.len());
        assert!((2..100).contains(&wolves));
        drop(game);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_cat_is_shy_then_ours_and_scares_creepers() {
        let folder = std::env::temp_dir().join(format!("ft_minecraft_cat_{}", std::process::id()));
        let mut game = Game::new(Save::open(&folder, 1).unwrap());
        for x in 0..4 {
            let mut column: Column = std::array::from_fn(|_| Arc::new(Chunk::filled(Block::Air)));
            column[0] = Arc::new(Chunk::filled(Block::Stone));
            game.world.columns.insert(IVec2::new(x, 0), column);
        }
        let place = DVec3::new(40.5, 32.0, 16.5);
        let (outbox, _messages) = Outbox::for_tests();
        let saved = SavedPlayer {
            position: place,
            health: MAX_HEALTH,
            inventory: vec![Stack::new(Block::Bone, 1), Stack::new(Block::RawFish, 60)],
            home: None,
            food: (20, 0.0),
            experience: (0, 0),
            creative: false,
            effects: Effects::default(),
            awake: 0.0,
        };
        let steve = Player::new(1, "Steve".into(), outbox, saved);
        game.players.push(steve);
        let cat = Animal::new(50, AnimalKind::Cat, place + DVec3::X * 2.0).with_luck(3);
        game.animals.push(cat);
        let apart = |game: &Game| game.animals[0].body.position.distance(place);
        for _ in 0..20 * 3 {
            game.move_animals(0.05);
        }
        assert!(apart(&game) > 4.5, "{}", apart(&game));
        // Fish brings it back.
        game.act(0, ToServer::Hold { slot: 1 });
        game.animals[0].body.position = place + DVec3::X * 6.0;
        for _ in 0..20 * 6 {
            game.move_animals(0.05);
        }
        assert!(apart(&game) < 2.0, "{}", apart(&game));
        for _ in 0..60 {
            if !game.animals[0].is_tame() {
                game.act(0, ToServer::Use { target: 50 });
            }
        }
        assert!(game.animals[0].is_tame() && game.animals[0].is_sitting);
        let mut bytes = Vec::new();
        game.animals[0].write(&mut bytes);
        let copy = Animal::read(51, &mut bytes.as_slice()).unwrap();
        assert_eq!((copy.owner.as_str(), copy.coat), ("Steve", 3));

        // At night, a creeper comes until it sees the cat.
        game.time = world::DAY_SECONDS * 0.75;
        let start = place - DVec3::X * 12.0;
        game.monsters
            .push(Monster::new(900, MonsterKind::Creeper, start));
        let closest = (0..20 * 15).map(|_| {
            game.move_monsters(0.05);
            game.monsters[0].body.position.distance(place)
        });
        let closest = closest.fold(f64::MAX, f64::min);
        assert!((3.5..8.0).contains(&closest), "{closest}");
        assert_eq!(game.players[0].health, MAX_HEALTH);
        drop(game);
        std::fs::remove_dir_all(folder).unwrap();
    }
}
