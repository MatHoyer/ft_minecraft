//! Boats: two people cross the water in them.

use glam::DVec3;
use protocol::{Entity, EntityKind};
use world::Body;

use crate::dragon::still;

pub const SEATS: usize = 2;

pub struct Boat {
    pub id: u32,
    pub body: Body,
    /// Like the one of players.
    pub yaw: f32,
    /// Players. The first one rows.
    pub riders: Vec<u32>,
}

impl Boat {
    pub fn new(id: u32, position: DVec3, yaw: f32) -> Self {
        Self {
            id,
            body: Body::new(position, 0.69, 0.56),
            yaw,
            riders: Vec::new(),
        }
    }

    pub fn entity(&self) -> Entity {
        let mut entity = still(self.id, EntityKind::Boat {}, self.body.position);
        entity.yaw = self.yaw;
        entity
    }
}
