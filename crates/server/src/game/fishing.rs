//! Fishing: throwing a line, waiting for something to bite, and pulling.

use glam::DVec3;
use protocol::{Entity, EntityKind, Noise, Stack};
use world::{Block, Body, Power};

use super::Game;
use crate::dragon::still;

/// The line breaks further than this.
const LONGEST_LINE: f64 = 32.0;
const SECONDS_OF_BITE: f64 = 1.2;

pub struct Bobber {
    id: u32,
    pub owner: u32,
    body: Body,
    /// Seconds before something bites. It is gone `SECONDS_OF_BITE` later.
    until_bite: f64,
}

impl Bobber {
    pub fn entity(&self) -> Entity {
        let kind = EntityKind::Bobber { owner: self.owner };
        still(self.id, kind, self.body.position)
    }

    fn is_bitten(&self) -> bool {
        self.until_bite <= 0.0
    }
}

/// What comes out of the water. `luck` is any number, `level` the one of
/// `Power::SeaLuck`.
fn catch(luck: u32, level: u8) -> Stack {
    let which = luck / 100;
    // Two more treasures of 100 with each level.
    let shift = 2 * level.min(3) as u32;
    match luck % 100 + shift {
        0..85 => Stack::new(Block::RawFish, 1),
        85..95 => {
            const LOST: [Block; 8] = [
                Block::InkSac,
                Block::Leather,
                Block::Bone,
                Block::String,
                Block::Stick,
                Block::RottenFlesh,
                Block::WaterBottle,
                Block::BoneMeal,
            ];
            let block = LOST[which as usize % LOST.len()];
            Stack::new(block, if block == Block::InkSac { 10 } else { 1 })
        }
        _ => match which % 4 {
            0 => Stack {
                levels: world::random_book(which / 4),
                ..Stack::new(Block::EnchantedBook, 1)
            },
            1 => Stack::new(Block::EnderPearl, 1),
            2 => Stack::new(Block::NameTag, 1),
            _ => Stack {
                levels: Block::Bow.enchanted(20, which),
                ..Stack::new(Block::Bow, 1)
            },
        },
    }
}

impl Game {
    /// For the rod of this player.
    fn seconds_to_bite(&mut self, owner: u32) -> f64 {
        const SECONDS_PER_LEVEL: f64 = 5.0;
        let rod = self.players.iter().find(|player| player.id == owner);
        let level = rod.map_or(0, |player| player.held().level(Power::Lure));
        let seconds = 5.0 + (self.luck() % 200) as f64 / 10.0;
        (seconds - level as f64 * SECONDS_PER_LEVEL).max(1.0)
    }

    /// Throws the line, or pulls it back.
    pub(super) fn fish(&mut self, index: usize) {
        let player = &self.players[index];
        let owner = player.id;
        if let Some(place) = self.bobbers.iter().position(|b| b.owner == owner) {
            let bobber = self.bobbers.remove(place);
            if !bobber.is_bitten() {
                return;
            }
            let level = self.players[index].held().level(Power::SeaLuck);
            let caught = catch(self.luck(), level);
            let player = &mut self.players[index];
            let left = player.pockets.give(caught);
            player.send_inventory();
            let position = player.body.position;
            self.throw(index, left);
            self.use_tool(index, 1);
            let points = 1 + self.luck() % 6;
            self.add_experience(points, position);
            self.make_noise(Noise::Splash {}, bobber.body.position);
            return self.make_noise(Noise::Pickup {}, position);
        }
        let mut body = Body::new(player.eyes(), 0.12, 0.25);
        body.velocity = player.look() * 15.0 + DVec3::Y * 3.0;
        let eyes = player.eyes();
        let (id, until_bite) = (self.new_id(), self.seconds_to_bite(owner));
        self.bobbers.push(Bobber {
            id,
            owner,
            body,
            until_bite,
        });
        self.make_noise(Noise::Shoot {}, eyes);
    }

    pub(super) fn move_bobbers(&mut self, seconds: f64) {
        for mut bobber in std::mem::take(&mut self.bobbers) {
            let holds = self.players.iter().any(|player| {
                player.id == bobber.owner
                    && player.in_hand() == Block::FishingRod
                    && player.eyes().distance(bobber.body.position) < LONGEST_LINE
            });
            let chunk = world::split(bobber.body.position.floor().as_ivec3()).0;
            if !holds || self.world.chunk(chunk).is_none() {
                continue;
            }
            let was_in_water = bobber.body.in_water;
            bobber.body.float(&self.world, DVec3::ZERO, seconds);
            if bobber.body.in_water {
                // It doesn't slide on the water.
                bobber.body.velocity.x *= 0.5;
                bobber.body.velocity.z *= 0.5;
                if !was_in_water {
                    self.make_noise(Noise::Splash {}, bobber.body.position);
                }
                let was_bitten = bobber.is_bitten();
                bobber.until_bite -= seconds;
                if bobber.is_bitten() && !was_bitten {
                    self.make_noise(Noise::Splash {}, bobber.body.position);
                }
                if bobber.is_bitten() {
                    bobber.body.velocity.y = -1.6;
                }
                if bobber.until_bite < -SECONDS_OF_BITE {
                    bobber.until_bite = self.seconds_to_bite(bobber.owner);
                }
            }
            self.bobbers.push(bobber);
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
    use glam::{IVec2, IVec3};
    use protocol::ToServer;
    use std::sync::Arc;
    use world::{Chunk, Column};

    #[test]
    fn a_fish_is_caught_only_when_it_bites() {
        let folder = std::env::temp_dir().join(format!("ft_minecraft_fish_{}", std::process::id()));
        let mut game = Game::new(Save::open(&folder, 1).unwrap());
        let mut column: Column = std::array::from_fn(|_| Arc::new(Chunk::filled(Block::Air)));
        column[0] = Arc::new(Chunk::filled(Block::Stone));
        game.world.columns.insert(IVec2::ZERO, column);
        for i in 0..32 * 32 {
            for y in [30, 31] {
                let place = IVec3::new(i % 32, y, i / 32);
                game.world.set_block(place, Block::Water);
            }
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
        let player = &mut game.players[0];
        player.body.position = DVec3::new(5.5, 32.0, 16.5);
        player.yaw = std::f32::consts::FRAC_PI_2;
        player.pockets.give(Stack::new(Block::FishingRod, 1));
        let throw = || ToServer::Shoot { power: 1.0 };
        let has_more = |game: &Game| game.players[0].pockets.block(1).is_some();

        // Too early.
        game.act(0, throw());
        for _ in 0..60 {
            game.move_bobbers(0.05);
        }
        let place = game.bobbers[0].body.position;
        assert!((place.y - 31.76).abs() < 0.05 && place.x > 8.0, "{place}");
        game.act(0, throw());
        assert!(game.bobbers.is_empty() && !has_more(&game));
        assert_eq!(game.players[0].held().wear, 0);

        game.act(0, throw());
        let mut waited = 0;
        while !game.bobbers[0].is_bitten() {
            game.move_bobbers(0.05);
            waited += 1;
            assert!(waited < 30 * 20, "nothing bites");
        }
        for _ in 0..5 {
            game.move_bobbers(0.05);
        }
        let place = game.bobbers[0].body.position;
        assert!(place.y < 31.6, "it goes down: {place}");
        game.act(0, throw());
        assert!(has_more(&game));
        assert_eq!(game.players[0].held().wear, 1);

        // With something else in hand there is no line.
        game.act(0, throw());
        game.act(0, ToServer::Hold { slot: 5 });
        game.move_bobbers(0.05);
        assert!(game.bobbers.is_empty());
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn mostly_fish_come_out_of_the_water() {
        let all: Vec<_> = (0..70_000).map(|luck| catch(luck, 0)).collect();
        let count = |block| all.iter().filter(|stack| stack.block == block).count();
        assert_eq!(count(Block::RawFish), 59_500);
        assert!(count(Block::Bone) > 500 && count(Block::EnchantedBook) > 500);
        let is_better = |stack: &Stack| stack.is_enchanted();
        assert!(all.iter().any(is_better));
        let tags = |level| {
            (0..70_000)
                .filter(|luck| catch(*luck, level).block == Block::NameTag)
                .count()
        };
        assert!(tags(3) > tags(0) * 2);
    }
}
