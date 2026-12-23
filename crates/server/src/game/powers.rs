//! What the powers of weapons and armor do to others.

use glam::DVec3;
use protocol::ToClient;
use world::Power;

use super::Game;
use crate::{animals::AnimalKind, monsters::MonsterKind};

impl Game {
    /// Sets fire to a monster or to a player.
    // shortcut: animals don't burn, and give raw meat.
    pub(super) fn ignite(&mut self, target: u32, seconds: f64) {
        if let Some(monster) = self.monsters.iter_mut().find(|m| m.id == target) {
            monster.fire = monster.fire.max(seconds);
        } else if let Some(player) = self.players.iter_mut().find(|p| p.id == target)
            && !player.creative
        {
            player.fire = player.fire.max(seconds);
        }
    }

    /// Further than a hit does, by a level of knockback.
    pub(super) fn push_back(&mut self, target: u32, from: DVec3, level: u8) {
        const SPEED: f64 = 5.0;
        let push = |place: DVec3| {
            let away = (place - from).with_y(0.0).normalize_or_zero();
            away * SPEED * level as f64
        };
        if level == 0 {
        } else if let Some(monster) = self.monsters.iter_mut().find(|m| m.id == target) {
            if monster.kind != MonsterKind::Wither {
                monster.body.velocity += push(monster.body.position);
            }
        } else if let Some(animal) = self.animals.iter_mut().find(|a| a.id == target) {
            if animal.kind != AnimalKind::Golem {
                animal.body.velocity += push(animal.body.position);
            }
        } else if let Some(player) = self.players.iter_mut().find(|p| p.id == target)
            && !player.creative
        {
            let velocity = push(player.body.position);
            player.send(ToClient::Push { velocity });
        }
    }

    /// Whoever hits thorns may be hurt by them.
    pub(super) fn prick(&mut self, victim: u32, attacker: u32) {
        let luck = self.luck();
        let Some(player) = self.players.iter().find(|p| p.id == victim) else {
            return;
        };
        let level = player.pockets.armor_level(Power::Thorns) as u32;
        if luck % 100 < level * 15 {
            let from = player.body.position;
            self.strike(attacker, 1 + (luck / 100 % 4) as u8, from);
        }
    }
}

#[cfg(test)]
mod tests {
    use protocol::{Stack, ToServer};
    use world::Block;

    use super::*;
    use crate::{
        monsters::Monster,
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
    fn swords_burn_and_push_thorns_hurt_and_points_repair() {
        let folder =
            std::env::temp_dir().join(format!("ft_minecraft_powers_{}", std::process::id()));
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
        let mut speed_after = |sword: Stack, fire: bool| {
            game.players[0].replace_held(sword);
            let place = game.players[0].body.position + DVec3::X;
            game.monsters = vec![Monster::new(50, MonsterKind::Zombie, place)];
            game.attack(0, 50);
            assert_eq!(game.monsters[0].fire > 0.0, fire);
            game.monsters[0].body.velocity.x
        };
        let plain = speed_after(Stack::new(Block::IronSword, 1), false);
        let strong = speed_after(with(Block::IronSword, Power::Knockback, 2), false);
        assert!(plain > 0.0 && strong > plain + 9.0, "{plain} {strong}");
        speed_after(with(Block::IronSword, Power::FireAspect, 1), true);

        let before = game.monsters[0].health();
        for _ in 0..40 {
            game.prick(1, 50);
        }
        assert_eq!(game.monsters[0].health(), before, "no thorns");
        let chest = with(Block::IronChestplate, Power::Thorns, 3);
        game.players[0].replace_held(chest);
        let slot = game.players[0].selected();
        game.act(0, ToServer::Wear { slot });
        assert_eq!(game.players[0].pockets.armor_level(Power::Thorns), 3);
        for _ in 0..40 {
            game.prick(1, 50);
        }
        assert!(game.monsters[0].health() < before);

        let mut sword = with(Block::IronSword, Power::Mending, 1);
        sword.wear = 11;
        game.players[0].replace_held(sword);
        assert_eq!(game.players[0].pockets.mend(slot, 4), 0);
        assert_eq!(game.players[0].held().wear, 3);
        assert_eq!(game.players[0].pockets.mend(slot, 10), 8);
        assert_eq!(game.players[0].held().wear, 0);
        std::fs::remove_dir_all(folder).unwrap();
    }
}
