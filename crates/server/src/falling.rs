//! Sand and gravel on their way down, and TNT about to explode.

use glam::{DVec3, IVec3};
use protocol::{Entity, EntityKind};
use world::{Block, Body, Motion, World};

const LONGEST: f64 = 30.0;

pub enum End {
    Falling,
    /// On the ground, there.
    Landed(IVec3),
    Explodes,
}

pub struct Falling {
    pub id: u32,
    pub block: Block,
    pub body: Body,
    age: f64,
    /// How high it was at first.
    pub start: f64,
    /// Seconds before it explodes, for TNT.
    fuse: Option<f64>,
}

impl Falling {
    pub fn new(id: u32, block: Block, place: IVec3, fuse: Option<f64>) -> Self {
        let middle = place.as_dvec3() + DVec3::new(0.5, 0.0, 0.5);
        Self {
            id,
            block,
            // A bit smaller, to go through holes.
            body: Body::new(middle, 0.48, 0.96),
            age: 0.0,
            start: middle.y,
            fuse,
        }
    }

    pub fn tick(&mut self, world: &World, seconds: f64) -> End {
        self.age += seconds;
        let motion = Motion {
            // Heavy.
            dive: true,
            ..Default::default()
        };
        self.body.step(world, motion, seconds);
        match self.fuse {
            Some(fuse) if self.age > fuse => End::Explodes,
            Some(_) => End::Falling,
            None if self.body.on_ground || self.age > LONGEST => {
                End::Landed((self.body.position + DVec3::Y * 0.1).floor().as_ivec3())
            }
            None => End::Falling,
        }
    }

    pub fn entity(&self) -> Entity {
        Entity {
            id: self.id,
            kind: EntityKind::Block { block: self.block },
            position: self.body.position,
            yaw: 0.0,
            pitch: 0.0,
            swings: 0,
            // TNT flashes twice per second.
            hurts: self.fuse.map_or(0, |_| (self.age * 2.0) as u8),
            burning: false,
            name: String::new(),
        }
    }
}
