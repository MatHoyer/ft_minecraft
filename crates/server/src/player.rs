use std::collections::HashSet;

use glam::{DVec3, IVec2, IVec3};
use protocol::{
    Entity, EntityKind, HAND_SLOTS, INVENTORY_SLOTS, MAX_HEALTH, REACH, Stack, ToClient,
};
use world::{Block, Body, Recipe};

use worldgen::Biome;

use crate::{network::Outbox, save::SavedPlayer};

/// Fastest allowed move: flying and sprinting, plus some margin for the network.
const MAX_SPEED: f64 = 60.0;
/// Before the first monster comes.
const SECONDS_OF_PEACE: f64 = 20.0;
const MAX_STACK: u32 = 999;
const SECONDS_PER_HEART: f64 = 4.0;

pub struct Player {
    pub id: u32,
    /// Letters and digits only: it is also a file name.
    pub name: String,
    pub outbox: Outbox,
    pub body: Body,
    pub yaw: f32,
    pub pitch: f32,
    pub health: u8,
    pub inventory: Vec<Stack>,
    /// The slot in hand.
    selected: u8,
    pub swings: u8,
    pub hurts: u8,
    /// Columns this player has.
    pub sent: HashSet<IVec2>,
    /// How far they may move before we find it suspicious.
    allowance: f64,
    healing: f64,
    /// Seconds before one may appear nearby.
    pub until_monster: f64,
    /// The last one they were told about.
    pub biome: Option<Biome>,
    /// The connection is dead: remove them.
    pub gone: bool,
}

impl Player {
    pub fn new(id: u32, name: String, outbox: Outbox, saved: SavedPlayer) -> Self {
        let mut inventory = saved.inventory;
        inventory.resize(INVENTORY_SLOTS, EMPTY);
        Self {
            id,
            name,
            outbox,
            body: Body::new(saved.position, 0.3, 1.8),
            yaw: 0.0,
            pitch: 0.0,
            health: saved.health.clamp(1, MAX_HEALTH),
            inventory,
            selected: 0,
            swings: 0,
            hurts: 0,
            sent: HashSet::new(),
            allowance: MAX_SPEED,
            healing: 0.0,
            until_monster: SECONDS_OF_PEACE,
            biome: None,
            gone: false,
        }
    }

    pub fn send(&mut self, message: ToClient) {
        self.gone |= !self.outbox.send(message);
    }

    pub fn tick(&mut self, seconds: f64) {
        self.allowance = (self.allowance + MAX_SPEED * seconds).min(MAX_SPEED);
        self.healing += seconds;
        if self.healing > SECONDS_PER_HEART {
            self.healing = 0.0;
            if self.health < MAX_HEALTH {
                self.health += 1;
                self.send(ToClient::Health {
                    health: self.health,
                });
            }
        }
    }

    pub fn move_to(&mut self, position: DVec3, yaw: f32, pitch: f32) {
        self.yaw = if yaw.is_finite() { yaw } else { 0.0 };
        self.pitch = if pitch.is_finite() { pitch } else { 0.0 };
        let distance = position.distance(self.body.position);
        let limit = world::WORLD_LIMIT as f64 + 2.0;
        if distance > self.allowance || position.x.abs() > limit || position.z.abs() > limit {
            self.send(ToClient::Teleport {
                position: self.body.position,
            });
            return;
        }
        self.allowance -= distance;
        self.body.position = position;
    }

    pub fn teleport(&mut self, position: DVec3) {
        self.body.position = position;
        self.send(ToClient::Teleport { position });
    }

    /// Same as in camera.rs.
    pub fn look(&self) -> DVec3 {
        let (yaw, pitch) = (self.yaw as f64, self.pitch as f64);
        DVec3::new(
            yaw.sin() * pitch.cos(),
            pitch.sin(),
            -yaw.cos() * pitch.cos(),
        )
    }

    pub fn eyes(&self) -> DVec3 {
        self.body.position + DVec3::Y * protocol::EYE_HEIGHT
    }

    /// With some margin, because our idea of their position is a bit late.
    pub fn can_reach(&self, block: IVec3) -> bool {
        let eyes = self.eyes();
        let closest = eyes.clamp(block.as_dvec3(), block.as_dvec3() + 1.0);
        eyes.distance(closest) < REACH + 1.5
    }

    /// Returns false if there is no room.
    pub fn give(&mut self, block: Block) -> bool {
        let is_given = self.add(block);
        if is_given {
            self.send_inventory();
        }
        is_given
    }

    fn add(&mut self, block: Block) -> bool {
        let same = |slot: &Stack| slot.block == block && slot.count < MAX_STACK;
        let slot = self
            .inventory
            .iter()
            .position(same)
            .or_else(|| self.inventory.iter().position(|slot| slot.count == 0));
        let Some(slot) = slot else { return false };
        let count = self.inventory[slot].count + 1;
        self.inventory[slot] = Stack { block, count };
        true
    }

    pub fn hold(&mut self, slot: u8) {
        if (slot as usize) < HAND_SLOTS {
            self.selected = slot;
        }
    }

    /// Air if their hand is empty.
    pub fn in_hand(&self) -> Block {
        self.in_slot(self.selected).unwrap_or(Block::Air)
    }

    pub fn swap(&mut self, from: u8, to: u8) {
        let (from, to) = (from as usize, to as usize);
        if from.max(to) < self.inventory.len() && from != to {
            let sum = self.inventory[from].count + self.inventory[to].count;
            if self.inventory[from].block == self.inventory[to].block && sum <= MAX_STACK {
                self.inventory[to].count = sum;
                self.inventory[from] = EMPTY;
            } else {
                self.inventory.swap(from, to);
            }
        }
        self.send_inventory();
    }

    /// Returns what didn't fit in their pockets.
    pub fn craft(&mut self, recipe: &Recipe) -> u32 {
        let has = |(block, count): &(Block, u32)| {
            let same = self.inventory.iter().filter(|slot| slot.block == *block);
            same.map(|slot| slot.count).sum::<u32>() >= *count
        };
        if !recipe.needs.iter().all(has) {
            return 0;
        }
        for (block, count) in recipe.needs {
            let mut left = *count;
            for slot in self.inventory.iter_mut().filter(|s| s.block == *block) {
                let taken = left.min(slot.count);
                left -= taken;
                slot.count -= taken;
                if slot.count == 0 {
                    *slot = EMPTY;
                }
            }
        }
        let refused = (0..recipe.count)
            .filter(|_| !self.add(recipe.makes))
            .count();
        self.send_inventory();
        refused as u32
    }

    /// The block in a slot, if there is one.
    pub fn in_slot(&self, slot: u8) -> Option<Block> {
        let slot = self.inventory.get(slot as usize)?;
        (slot.count > 0).then_some(slot.block)
    }

    pub fn take(&mut self, slot: u8) {
        if let Some(stack) = self.inventory.get_mut(slot as usize) {
            stack.count = stack.count.saturating_sub(1);
            if stack.count == 0 {
                *stack = EMPTY;
            }
        }
        self.send_inventory();
    }

    pub fn send_inventory(&mut self) {
        self.send(ToClient::Inventory {
            slots: self.inventory.clone(),
        });
    }

    pub fn saved(&self) -> SavedPlayer {
        SavedPlayer {
            position: self.body.position,
            health: self.health,
            inventory: self.inventory.clone(),
        }
    }

    pub fn entity(&self) -> Entity {
        Entity {
            id: self.id,
            kind: EntityKind::Player {
                held: self.in_hand(),
            },
            position: self.body.position,
            yaw: self.yaw,
            pitch: self.pitch,
            swings: self.swings,
            hurts: self.hurts,
        }
    }
}

pub const EMPTY: Stack = Stack {
    block: Block::Air,
    count: 0,
};

#[cfg(test)]
mod tests {
    use super::*;
    use world::RECIPES;

    #[test]
    fn makes_a_pickaxe_from_a_log_and_sorts_pockets() {
        let (outbox, _messages) = Outbox::for_tests();
        let saved = SavedPlayer {
            position: DVec3::ZERO,
            health: MAX_HEALTH,
            inventory: Vec::new(),
        };
        let mut player = Player::new(1, "Steve".into(), outbox, saved);
        let recipe = |makes| RECIPES.iter().find(|recipe| recipe.makes == makes).unwrap();
        assert_eq!(player.craft(recipe(Block::Planks)), 0);
        assert!(player.inventory.iter().all(|slot| slot.count == 0));

        (0..2).for_each(|_| assert!(player.give(Block::OakLog)));
        for makes in [
            Block::Planks,
            Block::Planks,
            Block::Stick,
            Block::WoodPickaxe,
        ] {
            assert_eq!(player.craft(recipe(makes)), 0);
        }
        let count = |player: &Player, block| {
            let same = player.inventory.iter().filter(|slot| slot.block == block);
            same.map(|slot| slot.count).sum::<u32>()
        };
        assert_eq!(count(&player, Block::OakLog), 0);
        assert_eq!(count(&player, Block::Planks), 3);
        assert_eq!(count(&player, Block::Stick), 2);

        let place = |player: &Player, block| {
            let found = player.inventory.iter().position(|slot| slot.block == block);
            found.unwrap() as u8
        };
        let from = place(&player, Block::WoodPickaxe);
        player.swap(from, 5);
        player.swap(200, 5);
        player.hold(5);
        player.hold(200);
        assert_eq!(player.in_hand(), Block::WoodPickaxe);

        // The same things in two places become one stack.
        let from = place(&player, Block::Planks);
        player.swap(from, 30);
        assert!(player.give(Block::Planks));
        let total = count(&player, Block::Planks);
        player.inventory[7] = player.inventory[30].clone();
        player.swap(7, 30);
        assert_eq!(player.inventory[7].count, 0);
        assert_eq!(count(&player, Block::Planks), total * 2);
    }
}
