//! Beacons: they help everyone around, once someone chose how.

use glam::IVec3;
use protocol::{Noise, Offer, Stack, ToClient};
use world::{BEACON_EFFECTS, BEACON_PRICES};

use super::Game;

const SECONDS_BETWEEN_PULSES: f64 = 4.0;

impl Game {
    /// What this one can do, in the order of `BEACON_EFFECTS`.
    fn beacon_offers(&self, index: usize, beacon: IVec3) -> Vec<Offer> {
        let level = world::beacon_level(&self.world, beacon);
        let pockets = &self.players[index].pockets;
        let mut prices = BEACON_PRICES.into_iter();
        let price = prices.find(|price| pockets.find(*price).is_some());
        let price = price.unwrap_or(BEACON_PRICES[0]);
        let chosen = self.beacons.get(&beacon).map(|chosen| *chosen as usize);
        let possible = BEACON_EFFECTS.iter().filter(|(_, needed)| *needed <= level);
        possible
            .enumerate()
            .map(|(i, (effect, _))| Offer {
                wants: Stack::new(price, 1),
                gives: Stack::new(effect.potion(), 1),
                levels: 0,
                left: (chosen != Some(i)) as u8,
            })
            .collect()
    }

    pub(super) fn show_beacon(&mut self, index: usize, beacon: IVec3) {
        let offers = self.beacon_offers(index, beacon);
        let is_beacon = true;
        self.players[index].send(ToClient::Offers { offers, is_beacon });
    }

    pub(super) fn choose_effect(&mut self, index: usize, beacon: IVec3, offer: u8) {
        let offers = self.beacon_offers(index, beacon);
        let Some(chosen) = offers.get(offer as usize).filter(|offer| offer.left > 0) else {
            return;
        };
        let player = &mut self.players[index];
        if !player.can_reach(beacon) || !player.pockets.pay(&chosen.wants) {
            return;
        }
        player.send_inventory();
        self.beacons.insert(beacon, offer);
        self.until_beacons = 0.0;
        self.show_beacon(index, beacon);
        self.make_noise(Noise::Chime {}, beacon.as_dvec3() + 0.5);
    }

    pub(super) fn tick_beacons(&mut self, seconds: f64) {
        self.until_beacons -= seconds;
        if self.until_beacons > 0.0 {
            return;
        }
        self.until_beacons = SECONDS_BETWEEN_PULSES;
        for (beacon, chosen) in &self.beacons {
            let level = world::beacon_level(&self.world, *beacon);
            let Some((effect, needed)) = BEACON_EFFECTS.get(*chosen as usize) else {
                continue;
            };
            if level < *needed {
                continue;
            }
            let reach = 10.0 + 10.0 * level as f64;
            // Twice as strong with everything under it.
            let is_strong = level == 4 && *effect != world::Effect::Regeneration;
            for player in &mut self.players {
                let away = player.body.position - beacon.as_dvec3();
                // As high as one can go.
                if away.with_y(0.0).abs().max_element() < reach && away.y > -reach {
                    let seconds = 9.0 + 2.0 * level as f32;
                    player.effects.add(*effect, 1 + is_strong as u8, seconds);
                    player.send_effects();
                }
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
    use glam::{DVec3, IVec2};
    use protocol::ToServer;
    use std::sync::Arc;
    use world::{Block, Chunk, Column, Effect};

    #[test]
    fn a_beacon_helps_those_around() {
        let folder =
            std::env::temp_dir().join(format!("ft_minecraft_beacon_{}", std::process::id()));
        let mut game = Game::new(Save::open(&folder, 1).unwrap());
        let mut column: Column = std::array::from_fn(|_| Arc::new(Chunk::filled(Block::Air)));
        column[0] = Arc::new(Chunk::filled(Block::IronBlock));
        game.world.columns.insert(IVec2::ZERO, column.clone());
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
        let beacon = IVec3::new(12, 32, 12);
        game.players[0].body.position = DVec3::new(10.5, 32.0, 12.5);
        game.set_block(beacon, Block::Beacon);
        game.act(0, ToServer::Open { block: beacon });
        assert_eq!(game.beacon_offers(0, beacon).len(), 6);
        // Nothing to pay with.
        game.act(0, ToServer::Trade { offer: 2 });
        assert!(game.beacons.is_empty());
        game.players[0].pockets.give(Stack::new(Block::Emerald, 2));
        game.act(0, ToServer::Trade { offer: 2 });
        assert_eq!(game.beacons[&beacon], 2);
        game.tick_beacons(0.05);
        assert_eq!(game.players[0].effects.level(Effect::Resistance), 2);
        // The same again costs nothing.
        game.act(0, ToServer::Trade { offer: 2 });
        assert_eq!(game.players[0].pockets.stack(0).count, 1);
        // Two levels out of five less.
        let health = game.players[0].health;
        game.wound(0, 10);
        assert_eq!(game.players[0].health, health - 6);

        // Only whole, and it is saved.
        game.save();
        let other = Game::new(Save::open(&folder, 1).unwrap());
        assert_eq!(other.beacons[&beacon], 2);
        drop(other);
        game.set_block(beacon - IVec3::Y, Block::Stone);
        assert!(game.beacon_offers(0, beacon).is_empty());
        game.set_block(beacon, Block::Air);
        assert!(game.beacons.is_empty());
        drop(game);
        std::fs::remove_dir_all(folder).unwrap();
    }
}
