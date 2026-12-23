//! What flies through the air: arrows, ender pearls and fireballs.

use glam::{DVec3, IVec3};
use protocol::{Entity, EntityKind, Stack};
use world::{Block, Body, World};

const GRAVITY: f64 = 20.0;
/// Share of the speed lost each second.
const DRAG: f64 = 0.2;
/// Of an arrow, with a bow drawn as far as possible.
pub const FULL_SPEED: f64 = 60.0;
const SECONDS_IN_WALL: f64 = 60.0;
/// It must have left the hands of who shot it.
const SECONDS_TO_LEAVE: f64 = 0.3;
const FORGOTTEN: f64 = 20.0;
/// For how long it moves.
pub const SECONDS_OF_EYE: f64 = 2.0;

#[derive(Debug, PartialEq)]
pub enum End {
    /// Still flying, or stuck in a wall.
    None,
    Wall,
    /// The number of who was hit.
    Hit(u32),
    Gone,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ShotKind {
    Arrow,
    Pearl,
    /// Of a chicken: sometimes there is a young one in it.
    Egg,
    /// Only pushes, but hurts blazes.
    Snowball,
    /// Of a blaze: sets fire.
    Ember,
    /// Of a ghast: explodes.
    Fireball,
    /// Of a wither: explodes too.
    Skull,
    /// Of the dragon: becomes a cloud.
    Breath,
    /// Of a shulker: follows its target.
    Bullet,
    /// An eye of ender: shows the way.
    Eye,
    /// A potion, and what was added to it.
    Splash(Block, u8),
    /// See `game::tridents`.
    Trident,
}

pub struct Shot {
    pub id: u32,
    pub kind: ShotKind,
    pub position: DVec3,
    pub velocity: DVec3,
    /// The number of who shot it.
    pub owner: u32,
    /// The number of who a bullet follows.
    pub target: u32,
    /// The level of `Power::Strength` of the bow.
    pub strength: u8,
    /// Of bows: the level of `Power::Punch`, and whether it sets fire.
    pub punch: u8,
    pub burns: bool,
    /// Of strays: slows down who it hits.
    pub slows: bool,
    /// How many more people it goes through, and the last one.
    pub pierces: u8,
    pub passed: u32,
    /// What was thrown, and whether it is on its way back.
    // shortcut: lost if the server stops while it is stuck, save it if someone complains.
    pub thing: Option<Stack>,
    pub returns: bool,
    /// Can be taken back.
    pub is_free: bool,
    age: f64,
    /// What it is stuck in.
    wall: Option<IVec3>,
}

impl Shot {
    pub fn new(id: u32, kind: ShotKind, position: DVec3, velocity: DVec3, owner: u32) -> Self {
        Self {
            id,
            kind,
            position,
            velocity,
            owner,
            target: 0,
            strength: 0,
            punch: 0,
            burns: false,
            slows: false,
            pierces: 0,
            passed: 0,
            thing: None,
            returns: false,
            is_free: false,
            age: 0.0,
            wall: None,
        }
    }

    pub fn is_stuck(&self) -> bool {
        self.wall.is_some()
    }

    /// Faster arrows hurt more.
    pub fn damage(&self) -> u8 {
        match self.kind {
            ShotKind::Ember | ShotKind::Pearl | ShotKind::Breath | ShotKind::Eye => 5,
            ShotKind::Splash(..) | ShotKind::Egg | ShotKind::Snowball => 0,
            ShotKind::Bullet => 4,
            ShotKind::Fireball => 6,
            ShotKind::Skull | ShotKind::Trident => 8,
            ShotKind::Arrow => {
                let bonus = match self.strength {
                    0 => 1.0,
                    level => 1.25 + level as f64 * 0.25,
                };
                (self.velocity.length() / 10.0 * bonus).ceil() as u8
            }
        }
    }

    /// Turns toward a place.
    pub fn follow(&mut self, place: DVec3, seconds: f64) {
        const SPEED: f64 = 6.0;
        let wanted = (place - self.position).normalize_or_zero() * SPEED;
        self.velocity += (wanted - self.velocity) * (1.0 - (-3.0 * seconds).exp());
    }

    pub fn tick(&mut self, world: &World, bodies: &[(u32, Body)], seconds: f64) -> End {
        self.age += seconds;
        if self.kind == ShotKind::Eye {
            // Through anything, then it waits a bit.
            if self.age < SECONDS_OF_EYE {
                self.position += self.velocity * seconds;
            }
            return match self.age < SECONDS_OF_EYE + 1.0 {
                true => End::None,
                false => End::Gone,
            };
        }
        if let Some(wall) = self.wall {
            if self.age > SECONDS_IN_WALL {
                return End::Gone;
            }
            if world.is_solid(wall) {
                return End::None;
            }
            // Somebody broke it: down again.
            self.wall = None;
            self.velocity = DVec3::ZERO;
            self.age = SECONDS_TO_LEAVE;
        }
        if self.age > FORGOTTEN {
            return End::Gone;
        }
        let falls = matches!(
            self.kind,
            ShotKind::Arrow
                | ShotKind::Trident
                | ShotKind::Pearl
                | ShotKind::Egg
                | ShotKind::Snowball
                | ShotKind::Splash(..)
        );
        if falls {
            self.velocity.y -= GRAVITY * seconds;
            self.velocity *= 1.0 - DRAG * seconds;
        }
        let travel = self.velocity * seconds;
        let (length, direction) = (travel.length(), travel.normalize_or_zero());
        let wall = world.trace(self.position, direction, length, Block::is_solid);
        let free = wall.map_or(length, |hit| hit.distance);
        let hit = bodies
            .iter()
            .filter(|(id, _)| *id != self.owner || self.age > SECONDS_TO_LEAVE)
            .filter(|(id, _)| *id != self.passed)
            .filter_map(|(id, body)| Some((*id, body.enter(self.position, direction)?)))
            .filter(|(_, distance)| *distance <= free)
            .min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((id, distance)) = hit {
            self.position += direction * distance;
            return End::Hit(id);
        }
        self.position += direction * free;
        if let Some(hit) = wall {
            self.wall = Some(hit.block);
            self.age = 0.0;
            return End::Wall;
        }
        End::None
    }

    pub fn entity(&self) -> Entity {
        let flat = self.velocity.with_y(0.0).length();
        Entity {
            id: self.id,
            kind: match self.kind {
                ShotKind::Arrow => EntityKind::Arrow {},
                ShotKind::Trident => EntityKind::Trident {},
                ShotKind::Pearl => EntityKind::Item {
                    block: Block::EnderPearl,
                },
                ShotKind::Egg => EntityKind::Item { block: Block::Egg },
                ShotKind::Snowball => EntityKind::Item {
                    block: Block::Snowball,
                },
                ShotKind::Eye => EntityKind::Item {
                    block: Block::EyeOfEnder,
                },
                ShotKind::Splash(block, _) => EntityKind::Item { block },
                ShotKind::Breath => EntityKind::Breath {},
                ShotKind::Bullet => EntityKind::Bullet {},
                ShotKind::Ember => EntityKind::Fireball { big: false },
                ShotKind::Fireball => EntityKind::Fireball { big: true },
                ShotKind::Skull => EntityKind::Skull {},
            },
            position: self.position,
            yaw: self.velocity.x.atan2(-self.velocity.z) as f32,
            pitch: self.velocity.y.atan2(flat) as f32,
            swings: 0,
            hurts: 0,
            burning: false,
            name: String::new(),
        }
    }
}

/// The speed to give to reach a target: higher than it, because arrows fall.
pub fn aim(from: DVec3, target: DVec3, speed: f64) -> DVec3 {
    // The air slows it down.
    let slowed = (1.0 - from.distance(target) * DRAG / speed).max(0.1);
    let seconds = -slowed.ln() / DRAG;
    let fall = GRAVITY * seconds * seconds / 2.0 * (1.0 + DRAG * seconds / 3.0);
    let above = target + DVec3::Y * fall;
    (above - from).normalize_or_zero() * speed
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::IVec2;
    use std::sync::Arc;
    use world::Chunk;

    #[test]
    fn arrows_hit_the_first_thing_and_stay_in_walls() {
        let mut world = World::default();
        let air: world::Column = std::array::from_fn(|_| Arc::new(Chunk::filled(Block::Air)));
        world.columns.insert(IVec2::ZERO, air);
        let wall = IVec3::new(25, 40, 5);
        for y in -2..3 {
            world.set_block(wall + IVec3::Y * y, Block::Stone);
        }
        let from = DVec3::new(2.5, 40.5, 5.5);
        let body = |x| Body::new(DVec3::new(x, 39.5, 5.5), 0.3, 2.8);
        let bodies = [(1, body(2.5)), (2, body(20.5)), (3, body(15.5))];
        let shoot = |bodies: &[(u32, Body)]| {
            let speed = aim(from, DVec3::new(25.0, 40.5, 5.5), 32.0);
            let mut arrow = Shot::new(9, ShotKind::Arrow, from, speed, 1);
            for _ in 0..40 {
                match arrow.tick(&world, bodies, 0.05) {
                    End::None => {}
                    end => return (end, arrow),
                }
            }
            panic!("it never stops");
        };
        assert_eq!(shoot(&bodies).0, End::Hit(3));
        assert_eq!(shoot(&bodies[..2]).0, End::Hit(2));
        let (end, mut arrow) = shoot(&bodies[..1]);
        assert_eq!(end, End::Wall);
        assert!((arrow.position.y - 40.5).abs() < 0.6, "{}", arrow.position);
        assert_eq!(arrow.tick(&world, &bodies, 0.05), End::None);
        assert!(arrow.is_stuck());
        world.set_block(wall, Block::Air);
        arrow.tick(&world, &[], 0.05);
        assert!(!arrow.is_stuck());
    }
}
