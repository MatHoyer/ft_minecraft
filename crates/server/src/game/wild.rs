//! Polar bears, who only fight for their young, and foxes, who hunt chickens.

use glam::DVec3;
use world::Block;

use super::Game;
use crate::animals::AnimalKind;

/// From a cub to its parents, and to who comes too close.
const FAMILY: f64 = 12.0;
const TOO_CLOSE: f64 = 6.0;
/// How far a fox sees a chicken, and how close it lets people come.
const SMELL: f64 = 10.0;
const SHY: f64 = 6.0;

impl Game {
    /// Gives an enemy to those who have a reason to fight, see `hunt`.
    pub(super) fn prowl(&mut self, people: &[(DVec3, Block)]) {
        let places = |kind, is_young: Option<bool>| -> Vec<(u32, DVec3)> {
            let same = self.animals.iter().filter(|animal| {
                animal.kind == kind && is_young.is_none_or(|young| animal.is_young() == young)
            });
            same.map(|animal| (animal.id, animal.body.position))
                .collect()
        };
        let cubs = places(AnimalKind::PolarBear, Some(true));
        let chickens = places(AnimalKind::Chicken, None);
        let players = self.players.iter();
        let players: Vec<(u32, DVec3)> = players
            .filter(|player| !player.creative && player.travel.is_none())
            .map(|player| (player.id, player.body.position))
            .collect();
        for animal in &mut self.animals {
            let place = animal.body.position;
            if animal.enemy.is_some() || animal.is_young() || animal.lead.is_some() {
                continue;
            }
            if animal.kind == AnimalKind::PolarBear {
                let threat = players.iter().find(|(_, someone)| {
                    let mut cubs = cubs.iter().filter(|(_, cub)| cub.distance(place) < FAMILY);
                    cubs.any(|(_, cub)| cub.distance(*someone) < TOO_CLOSE)
                });
                animal.enemy = threat.map(|(id, _)| *id);
            } else if animal.kind == AnimalKind::Fox {
                // Berries make them forget it.
                let mut close = people.iter().filter(|(at, held)| {
                    *held != AnimalKind::Fox.food() && at.distance(place) < SHY
                });
                if let Some((someone, _)) = close.next() {
                    animal.avoid(*someone);
                    continue;
                }
                let prey = chickens
                    .iter()
                    .filter(|(_, at)| at.distance(place) < SMELL)
                    .min_by(|a, b| a.1.distance(place).total_cmp(&b.1.distance(place)));
                animal.enemy = prey.map(|(id, _)| *id);
            }
        }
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
        animals::Animal,
        network::{Event, Outbox},
        save::Save,
    };

    #[test]
    fn bears_defend_their_young_and_foxes_eat_chickens() {
        let name = format!("ft_minecraft_wild_{}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        _ = std::fs::remove_dir_all(&folder);
        let mut game = Game::new(Save::open(&folder, 1).unwrap());
        let mut column: Column = std::array::from_fn(|_| Arc::new(Chunk::filled(Block::Air)));
        column[0] = Arc::new(Chunk::filled(Block::Stone));
        for x in -1..3 {
            game.world.columns.insert(IVec2::new(x, 0), column.clone());
        }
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
        let place = DVec3::new(16.5, 32.0, 16.5);
        game.players[0].body.position = place;
        let animal = |id, kind, x: f64| Animal::new(id, kind, place + DVec3::X * x);
        // Not longer: a bear needs four bites.
        let wait = |game: &mut Game| {
            for _ in 0..20 * 2 {
                game.move_animals(0.05);
            }
        };
        let health = game.players[0].health;

        game.animals = vec![animal(50, AnimalKind::PolarBear, 5.0)];
        wait(&mut game);
        assert_eq!(game.players[0].health, health, "it is quiet");
        game.animals
            .push(animal(51, AnimalKind::PolarBear, 4.0).when_young());
        wait(&mut game);
        assert!(game.players[0].health < health);

        // One that is hurt fights back, even alone.
        game.players[0].health = health;
        game.animals = vec![animal(52, AnimalKind::PolarBear, 2.0)];
        game.attack(0, 52);
        wait(&mut game);
        assert!(game.players[0].health < health);

        // Empty hands are not food.
        game.animals = vec![animal(53, AnimalKind::Fox, 12.0)];
        game.act(0, ToServer::Use { target: 53 });
        assert!(!game.animals[0].is_loving());
        game.animals.push(animal(54, AnimalKind::Chicken, 15.0));
        wait(&mut game);
        assert!(game.animals.iter().all(|a| a.kind == AnimalKind::Fox));
        // It runs away from people.
        game.players[0].body.position = game.animals[0].body.position - DVec3::X * 3.0;
        wait(&mut game);
        let away = game.players[0].body.position;
        assert!(game.animals[0].body.position.distance(away) > SHY);

        // Except with berries, and then two of them have a young one.
        game.players[0]
            .pockets
            .give(Stack::new(Block::SweetBerries, 2));
        assert_eq!(game.players[0].in_hand(), Block::SweetBerries);
        game.animals = vec![
            animal(55, AnimalKind::Fox, 2.0),
            animal(56, AnimalKind::Fox, 3.0),
        ];
        game.players[0].body.position = place;
        for id in [55, 56] {
            game.act(0, ToServer::Use { target: id });
        }
        assert!(game.animals.iter().all(|fox| fox.is_loving()));
        for _ in 0..20 * 8 {
            game.move_animals(0.05);
            game.breed();
        }
        assert_eq!(game.animals.len(), 3);

        // Bushes: berries are taken, thorns hurt those who move.
        let bush = place.floor().as_ivec3();
        game.players[0].health = health;
        game.world.set_block(bush, Block::BerryBush3);
        game.players[0].endure(&game.world, 2.0);
        assert_eq!(game.players[0].endure(&game.world, 2.0), 0, "it is still");
        game.players[0].body.position.x += 0.2;
        assert_eq!(game.players[0].endure(&game.world, 2.0), 1);
        game.act(0, ToServer::Open { block: bush });
        assert_eq!(game.world.block(bush), Block::BerryBush1);
        assert!(!game.items.is_empty());
        game.act(0, ToServer::Open { block: bush });
        assert_eq!(game.world.block(bush), Block::BerryBush1);
        std::fs::remove_dir_all(folder).unwrap();
    }
}
