//! Experience: little green lights that fly to whoever is close.

use glam::DVec3;
use protocol::{Entity, EntityKind};
use world::{Body, Motion, Realm, World};

const LIFETIME: f64 = 300.0;
/// From how far they come.
const PULL: f64 = 7.0;
const PICKUP: f64 = 1.2;
const SPEED: f64 = 9.0;

/// Points to go from this level to the next one, as in Minecraft.
pub fn points_to_next(level: u32) -> u32 {
    match level {
        0..16 => 2 * level + 7,
        16..31 => 5 * level - 38,
        _ => 9 * level.min(100_000) - 158,
    }
}

pub struct Orb {
    pub id: u32,
    pub points: u32,
    pub body: Body,
    age: f64,
}

pub enum End {
    None,
    Gone,
    /// The place in the list of who gets it.
    Taken(usize),
}

impl Orb {
    pub fn new(id: u32, points: u32, position: DVec3) -> Self {
        let mut body = Body::new(position, 0.1, 0.2);
        let angle = id as f64 * 2.4;
        body.velocity = DVec3::new(angle.cos() * 2.0, 4.0, angle.sin() * 2.0);
        Self {
            id,
            points,
            body,
            age: 0.0,
        }
    }

    pub fn tick(&mut self, world: &World, players: &[DVec3], seconds: f64) -> End {
        self.age += seconds;
        let line = |player: &DVec3| *player + DVec3::Y * 0.9 - self.body.position;
        let closest = players
            .iter()
            .enumerate()
            .map(|(index, player)| (index, line(player)))
            .min_by(|a, b| a.1.length().total_cmp(&b.1.length()));
        // First it jumps out.
        let pull = closest.filter(|(_, line)| line.length() < PULL && self.age > 0.5);
        if let Some((index, line)) = pull {
            if line.length() < PICKUP {
                return End::Taken(index);
            }
            let motion = Motion {
                walk: line.normalize() * SPEED * (1.2 - line.length() / PULL),
                fly: true,
                ..Default::default()
            };
            self.body.step(world, motion, seconds);
        } else {
            self.body.step(world, Motion::default(), seconds);
        }
        let is_lost = self.body.in_lava || self.body.position.y < Realm::VOID;
        match self.age > LIFETIME || is_lost {
            true => End::Gone,
            false => End::None,
        }
    }

    pub fn entity(&self) -> Entity {
        Entity {
            id: self.id,
            kind: EntityKind::Orb {},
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
