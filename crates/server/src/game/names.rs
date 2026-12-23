//! Name tags: named on an anvil, then used on an animal or a monster.

use protocol::Noise;
use world::Block;

use super::{Game, REACH};

impl Game {
    /// Returns false if there is nothing to name, or nothing to call it.
    pub(super) fn name_creature(&mut self, index: usize, target: u32) -> bool {
        let player = &mut self.players[index];
        let name = player.held().name.clone();
        if player.in_hand() != Block::NameTag || name.is_empty() {
            return false;
        }
        let animals = self.animals.iter_mut();
        let animals = animals.map(|a| (a.id, a.body.position, &mut a.name));
        let monsters = self.monsters.iter_mut();
        let monsters = monsters.map(|m| (m.id, m.body.position, &mut m.name));
        let found = animals.chain(monsters).find(|(id, ..)| *id == target);
        let Some((_, position, old)) = found else {
            return false;
        };
        if player.eyes().distance(position) > REACH + 1.5 || *old == name {
            return false;
        }
        *old = name;
        player.take_from_hand();
        self.make_noise(Noise::Place {}, position);
        true
    }
}

#[cfg(test)]
mod tests {
    use glam::DVec3;
    use protocol::{Stack, ToServer};

    use super::*;
    use crate::{
        animals::{Animal, AnimalKind},
        monsters::{Deed, Monster, MonsterKind},
        network::{Event, Outbox},
        save::Save,
    };

    #[test]
    fn names_stay_on_animals_and_keep_monsters_there() {
        let folder =
            std::env::temp_dir().join(format!("ft_minecraft_names_{}", std::process::id()));
        _ = std::fs::remove_dir_all(&folder);
        let mut game = Game::new(Save::open(&folder, 42).unwrap());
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
        assert_eq!(game.players[0].entity().name, "Bob");
        let place = game.players[0].body.position + DVec3::X;
        game.animals.push(Animal::new(50, AnimalKind::Horse, place));
        let zombie = Monster::new(51, MonsterKind::Zombie, place);
        game.monsters.push(zombie);
        let mut tags = Stack::new(Block::NameTag, 3);
        game.players[0].replace_held(tags.clone());
        assert!(!game.name_creature(0, 50), "it says nothing");
        tags.name = "Rex".into();
        game.players[0].replace_held(tags);
        for target in [50, 51, 51] {
            game.act(0, ToServer::Use { target });
        }
        assert_eq!(game.players[0].held().count, 1, "once each");

        let mut bytes = Vec::new();
        for name in ["Rex", ""] {
            game.animals[0].name = name.into();
            game.animals[0].write(&mut bytes);
        }
        let mut input = &bytes[..];
        for name in ["Rex", ""] {
            let saved = Animal::read(52, &mut input).unwrap();
            assert_eq!(
                (saved.entity().name.as_str(), saved.kind),
                (name, AnimalKind::Horse)
            );
        }
        let zombie = &mut game.monsters[0];
        assert_eq!(zombie.entity().name, "Rex");
        assert_eq!(zombie.tick(&game.world, &[], false, 0.05), Deed::Nothing);
        zombie.name.clear();
        assert_eq!(zombie.tick(&game.world, &[], false, 0.05), Deed::Leave);
        drop(game);
        std::fs::remove_dir_all(folder).unwrap();
    }
}
