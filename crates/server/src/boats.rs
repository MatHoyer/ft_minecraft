//! Boats: two people cross the water in them. And minecarts, for one.

use glam::DVec3;
use protocol::{BACK_SEAT, Entity, EntityKind, FRONT_SEAT};
use world::{Block, Body, World};

use crate::dragon::still;

pub struct Boat {
    pub id: u32,
    pub body: Body,
    /// Like the one of players.
    pub yaw: f32,
    /// Players. The first one rows.
    pub riders: Vec<u32>,
    /// A minecart: nobody rows it.
    pub is_cart: bool,
    pub pitch: f32,
}

impl Boat {
    pub fn new(id: u32, position: DVec3, yaw: f32, is_cart: bool) -> Self {
        let half_width = if is_cart { 0.49 } else { 0.69 };
        Self {
            id,
            body: Body::new(position, half_width, 0.56),
            yaw,
            riders: Vec::new(),
            is_cart,
            pitch: 0.0,
        }
    }

    pub fn seats(&self) -> usize {
        if self.is_cart { 1 } else { 2 }
    }

    pub fn item(&self) -> Block {
        if self.is_cart {
            Block::Minecart
        } else {
            Block::Boat
        }
    }

    /// See `protocol::seat`.
    pub fn ahead(&self, place: usize) -> f32 {
        match place {
            // Their legs need room.
            _ if self.is_cart => -0.2,
            0 => FRONT_SEAT,
            _ => BACK_SEAT,
        }
    }

    pub fn seat(&self, place: usize) -> DVec3 {
        protocol::seat(self.yaw, self.ahead(place))
    }

    /// Points along the rail below, without turning back.
    pub fn follow_rail(&mut self, world: &World) {
        use std::f32::consts::{PI, TAU};
        let rail = world::rail_under(world, self.body.position);
        let Some(line) = rail.and_then(|rail| world::rail_line(world, rail)) else {
            return;
        };
        let yaw = (line.x as f32).atan2(-line.z as f32);
        let turn = (yaw - self.yaw + PI).rem_euclid(TAU) - PI;
        let is_backward = turn.abs() > PI / 2.0;
        self.yaw += turn - if is_backward { PI.copysign(turn) } else { 0.0 };
        let rise = (line.y as f32).asin();
        self.pitch = if is_backward { -rise } else { rise };
    }

    pub fn entity(&self) -> Entity {
        let kind = if self.is_cart {
            EntityKind::Minecart {}
        } else {
            EntityKind::Boat {}
        };
        let mut entity = still(self.id, kind, self.body.position);
        (entity.yaw, entity.pitch) = (self.yaw, self.pitch);
        entity
    }
}
