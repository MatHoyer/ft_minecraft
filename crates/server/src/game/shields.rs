//! Shields: held up, they stop what comes from ahead.

use glam::DVec3;
use protocol::{Noise, OFF_HAND};
use world::Block;

use super::Game;

impl Game {
    /// Returns whether a shield took it instead of its owner.
    pub(super) fn is_blocked(&mut self, index: usize, damage: u8, from: DVec3) -> bool {
        let luck = self.luck();
        let player = &mut self.players[index];
        let slot = match player.in_hand() {
            Block::Shield => player.selected(),
            _ => OFF_HAND as u8,
        };
        let yaw = player.yaw as f64;
        let ahead = DVec3::new(yaw.sin(), 0.0, -yaw.cos());
        let is_ahead = (from - player.body.position).dot(ahead) > 0.0;
        if !player.guards || !is_ahead || player.pockets.block(slot) != Some(Block::Shield) {
            return false;
        }
        let place = player.eyes();
        let is_broken = player.pockets.wear_down(slot, damage as u16 + 1, luck);
        player.send_inventory();
        self.make_noise(Noise::Thud {}, place);
        if is_broken {
            self.make_noise(Noise::Break {}, place);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        network::{Event, Outbox},
        save::Save,
    };
    use protocol::{MAX_HEALTH, Stack, ToServer};

    #[test]
    fn a_shield_stops_what_comes_from_ahead() {
        let folder =
            std::env::temp_dir().join(format!("ft_minecraft_shield_{}", std::process::id()));
        let mut game = Game::new(Save::open(&folder, 1).unwrap());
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
        game.players[0]
            .pockets
            .give(Stack::new(Block::IronSword, 1));
        game.players[0].pockets.give(Stack::new(Block::Shield, 1));
        // In the other hand, with the sword in this one.
        game.act(0, ToServer::Hold { slot: 1 });
        game.act(0, ToServer::SwapHands {});
        game.act(0, ToServer::Hold { slot: 0 });
        let player = &mut game.players[0];
        assert_eq!(player.pockets.block(OFF_HAND as u8), Some(Block::Shield));
        assert_eq!(player.pockets.block(1), None);
        // Toward -z.
        player.yaw = 0.0;
        let (ahead, behind) = (
            player.body.position - DVec3::Z * 3.0,
            player.body.position + DVec3::Z * 3.0,
        );
        game.act(0, ToServer::Guard { up: true });
        game.hurt_player(0, 6, ahead);
        assert_eq!(game.players[0].health, MAX_HEALTH);
        assert_eq!(game.players[0].pockets.stack(OFF_HAND as u8).wear, 7);
        game.hurt_player(0, 6, behind);
        assert_eq!(game.players[0].health, MAX_HEALTH - 6);
        game.act(0, ToServer::Guard { up: false });
        game.hurt_player(0, 6, ahead);
        assert_eq!(game.players[0].health, MAX_HEALTH - 12);
        // It ends up broken.
        game.act(0, ToServer::Guard { up: true });
        for _ in 0..50 {
            game.is_blocked(0, 6, ahead);
        }
        assert_eq!(game.players[0].pockets.block(OFF_HAND as u8), None);
        assert!(!game.is_blocked(0, 6, ahead));
        drop(game);
        std::fs::remove_dir_all(folder).unwrap();
    }
}
