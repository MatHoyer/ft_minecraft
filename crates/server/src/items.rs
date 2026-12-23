use glam::{DVec3, IVec3};
use protocol::{Entity, EntityKind, Stack};
use world::{Body, Motion, Realm, World};

/// So that players see it fall before it jumps in their pocket.
const PICKUP_DELAY: f64 = 0.4;
const LIFETIME: f64 = 300.0;

/// Things lying on the ground.
pub struct Item {
    pub id: u32,
    pub stack: Stack,
    pub body: Body,
    pub age: f64,
}

impl Item {
    pub fn new(id: u32, stack: Stack, place: IVec3) -> Self {
        let mut body = Body::new(place.as_dvec3() + DVec3::new(0.5, 0.3, 0.5), 0.125, 0.25);
        // A little jump in a direction that differs for each item.
        let angle = id as f64 * 2.4;
        body.velocity = DVec3::new(angle.cos() * 1.5, 4.0, angle.sin() * 1.5);
        Self {
            id,
            stack,
            body,
            age: 0.0,
        }
    }

    /// Leaves someone's hands.
    pub fn thrown(id: u32, stack: Stack, from: DVec3, direction: DVec3) -> Self {
        let mut item = Self::new(id, stack, IVec3::ZERO);
        item.body.position = from;
        item.body.velocity = direction * 9.0 + DVec3::Y * 2.0;
        // Longer before it can be taken, or they would take it back.
        item.age = -1.0;
        item
    }

    /// Returns false when it is time to disappear.
    pub fn tick(&mut self, world: &World, seconds: f64) -> bool {
        self.age += seconds;
        self.body.step(world, Motion::default(), seconds);
        self.age < LIFETIME && !self.body.in_lava && self.body.position.y > Realm::VOID
    }

    pub fn can_be_picked_up(&self) -> bool {
        self.age > PICKUP_DELAY
    }

    pub fn entity(&self) -> Entity {
        Entity {
            id: self.id,
            kind: EntityKind::Item {
                block: self.stack.block,
            },
            position: self.body.position,
            yaw: 0.0,
            pitch: 0.0,
            swings: 0,
            hurts: 0,
            burning: false,
            name: String::new(),
        }
    }
}
