use std::collections::HashSet;

use glam::{DVec3, IVec2, IVec3};
use protocol::{Entity, EntityKind, INVENTORY_SLOTS, MAX_HEALTH, REACH, Stack, ToClient};
use world::{Block, Body};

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
        let same = |slot: &Stack| slot.block == block && slot.count < MAX_STACK;
        let slot = self
            .inventory
            .iter()
            .position(same)
            .or_else(|| self.inventory.iter().position(|slot| slot.count == 0));
        let Some(slot) = slot else { return false };
        let count = self.inventory[slot].count + 1;
        self.inventory[slot] = Stack { block, count };
        self.send_inventory();
        true
    }

    /// The block in a slot, if there is one.
    pub fn held(&self, slot: u8) -> Option<Block> {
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
            kind: EntityKind::Player {},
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
