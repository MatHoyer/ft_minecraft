//! Iron golems: they guard villages, or whoever builds them.

use glam::{DVec3, IVec3};
use protocol::Noise;
use world::{Block, FACINGS};

use super::Game;
use crate::{
    animals::{Animal, AnimalKind},
    monsters::MonsterKind,
};

/// How far golems see.
const SIGHT: f64 = 16.0;
const REACH: f64 = 2.8;

impl Game {
    /// A head on a body of iron wakes up.
    pub(super) fn wake_golem(&mut self, head: IVec3) {
        let head_block = self.world.block(head).base();
        if !matches!(head_block, Block::CarvedPumpkin | Block::JackOLantern) {
            return;
        }
        let is_iron = |place: &IVec3| self.world.block(*place) == Block::IronBlock;
        let chest = head - IVec3::Y;
        let body = FACINGS[..2]
            .iter()
            .map(|side| [chest, chest - IVec3::Y, chest + side, chest - side])
            .find(|body| body.iter().all(is_iron));
        let Some(body) = body else {
            return;
        };
        for place in body.into_iter().chain([head]) {
            self.set_block(place, Block::Air);
        }
        self.make_noise(Noise::Thud {}, head.as_dvec3());
        let feet = (chest - IVec3::Y).as_dvec3() + DVec3::new(0.5, 0.01, 0.5);
        let id = self.new_id();
        self.animals.push(Animal::new(id, AnimalKind::Golem, feet));
    }

    /// Someone hurt a villager or a golem: the golems around saw it.
    // shortcut: also those that this player built, until golems remember who did.
    pub(super) fn anger_golems(&mut self, player: u32, place: DVec3) {
        for golem in self
            .animals
            .iter_mut()
            .filter(|a| a.kind == AnimalKind::Golem)
        {
            if golem.body.position.distance(place) < SIGHT {
                golem.enemy = Some(player);
            }
        }
    }

    /// Finds who each golem runs after, and hits those within reach.
    pub(super) fn guard(&mut self, seconds: f64) {
        let mut hits = Vec::new();
        for golem in &mut self.animals {
            if golem.kind != AnimalKind::Golem {
                continue;
            }
            let place = golem.body.position;
            let enemy = self.players.iter().find(|player| {
                golem.enemy == Some(player.id)
                    && !player.creative
                    && player.travel.is_none()
                    && player.body.position.distance(place) < 1.5 * SIGHT
            });
            golem.enemy = enemy.map(|player| player.id);
            // Creepers would blow up the village.
            let monsters = self
                .monsters
                .iter()
                .filter(|monster| monster.kind != MonsterKind::Creeper)
                .map(|monster| (monster.id, monster.body.position))
                .filter(|(_, there)| there.distance(place) < SIGHT)
                .min_by(|a, b| a.1.distance(place).total_cmp(&b.1.distance(place)));
            let target = monsters.or(enemy.map(|player| (player.id, player.body.position)));
            golem.prey = target.map(|(_, there)| there);
            golem.until_hit -= seconds;
            if let Some((id, there)) = target
                && golem.until_hit <= 0.0
                && there.distance(place) < REACH
            {
                golem.until_hit = 1.0;
                golem.swings = golem.swings.wrapping_add(1);
                hits.push((id, place));
            }
        }
        for (id, from) in hits {
            let damage = 7 + (self.luck() % 15) as u8;
            self.make_noise(Noise::Attack {}, from);
            self.strike(id, damage, from);
            // Into the air.
            if let Some(monster) = self.monsters.iter_mut().find(|m| m.id == id) {
                monster.body.velocity.y = 9.0;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{monsters::Monster, save::Save};
    use glam::IVec2;
    use std::sync::Arc;
    use world::{Chunk, Column};

    #[test]
    fn a_golem_is_built_and_kills_zombies() {
        let folder =
            std::env::temp_dir().join(format!("ft_minecraft_golem_{}", std::process::id()));
        let mut game = Game::new(Save::open(&folder, 1).unwrap());
        let mut column: Column = std::array::from_fn(|_| Arc::new(Chunk::filled(Block::Air)));
        column[0] = Arc::new(Chunk::filled(Block::Stone));
        game.world.columns.insert(IVec2::ZERO, column);
        let feet = IVec3::new(10, 32, 10);
        let chest = feet + IVec3::Y;
        let head = chest + IVec3::Y;
        for place in [feet, chest, chest + IVec3::X] {
            game.set_block(place, Block::IronBlock);
        }
        game.set_block(head, Block::CarvedPumpkin.facing_to(IVec3::X));
        game.wake_golem(head);
        assert!(game.animals.is_empty(), "one arm is missing");
        game.set_block(chest - IVec3::X, Block::IronBlock);
        game.wake_golem(head);
        assert_eq!(game.animals[0].kind, AnimalKind::Golem);
        assert_eq!(game.world.block(chest), Block::Air);

        let zombie = DVec3::new(18.5, 32.0, 10.5);
        game.monsters
            .push(Monster::new(900, MonsterKind::Zombie, zombie));
        let creeper = DVec3::new(12.5, 32.0, 14.5);
        game.monsters
            .push(Monster::new(901, MonsterKind::Creeper, creeper));
        // Someone to hunt, far enough: monsters leave without anybody.
        let targets = [DVec3::new(28.5, 32.0, 28.5)];
        for _ in 0..15 * 20 {
            game.move_animals(0.05);
            let world = &game.world;
            game.monsters.retain_mut(|monster| {
                let deed = monster.tick(world, &targets, false, 0.05);
                deed != crate::monsters::Deed::Die
            });
        }
        let left: Vec<u32> = game.monsters.iter().map(|monster| monster.id).collect();
        assert_eq!(left, [901]);
        assert_eq!(game.animals[0].health, 100);
        // It is saved like the others, and iron repairs it.
        let mut bytes = Vec::new();
        game.animals[0].write(&mut bytes);
        let mut golem = Animal::read(5, &mut bytes.as_slice()).unwrap();
        assert!(!golem.feed(Block::IronIngot), "nothing to repair");
        golem.hurt(30, DVec3::ZERO);
        assert!(golem.feed(Block::IronIngot) && golem.health == 95);
        drop(game);
        std::fs::remove_dir_all(folder).unwrap();
    }
}
