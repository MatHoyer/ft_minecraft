use std::collections::HashSet;

use glam::{DVec3, IVec2, IVec3};
use protocol::{Entity, EntityKind, HAND_SLOTS, MAX_HEALTH, REACH, ToClient};
use world::{Block, Body, FACINGS};

use worldgen::Biome;

use crate::{network::Outbox, pockets::Pockets, save::SavedPlayer};

/// Fastest allowed move: flying and sprinting, plus some margin for the network.
const MAX_SPEED: f64 = 60.0;
/// Before the first monster comes.
const SECONDS_OF_PEACE: f64 = 20.0;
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
    pub pockets: Pockets,
    /// The bed where they come back after dying.
    pub home: Option<IVec3>,
    /// Where they lie, if they do.
    pub asleep: Option<DVec3>,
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
        Self {
            id,
            name,
            outbox,
            body: Body::new(saved.position, 0.3, 1.8),
            yaw: 0.0,
            pitch: 0.0,
            health: saved.health.clamp(1, MAX_HEALTH),
            pockets: Pockets::new(saved.inventory),
            home: saved.home,
            asleep: None,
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

    /// The side of the player, for a block they place.
    pub fn side(&self) -> IVec3 {
        let look = self.look();
        FACINGS
            .into_iter()
            .min_by(|a, b| a.as_dvec3().dot(look).total_cmp(&b.as_dvec3().dot(look)))
            .unwrap_or(IVec3::Z)
    }

    pub fn tell(&mut self, text: &str) {
        self.send(ToClient::Message { text: text.into() });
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

    pub fn hold(&mut self, slot: u8) {
        if (slot as usize) < HAND_SLOTS {
            self.selected = slot;
        }
    }

    /// Air if their hand is empty.
    pub fn in_hand(&self) -> Block {
        self.pockets.block(self.selected).unwrap_or(Block::Air)
    }

    pub fn send_inventory(&mut self) {
        self.send(ToClient::Inventory {
            slots: self.pockets.shown(),
        });
    }

    pub fn saved(&self) -> SavedPlayer {
        SavedPlayer {
            position: self.body.position,
            health: self.health,
            inventory: self.pockets.saved(),
            home: self.home,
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
