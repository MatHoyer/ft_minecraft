//! Sheep, cows, pigs and chickens. They live in herds, and stay in the world for good.

use glam::DVec3;
use protocol::{Entity, EntityKind, Noise, Wire};
use world::{Block, Body, Motion, World};

const WALK_SPEED: f64 = 1.0;
const FLEE_SPEED: f64 = 3.6;
const SECONDS_OF_FEAR: f64 = 5.0;
/// Of eating grass, before a shorn sheep has wool again.
const SECONDS_TO_GROW: f64 = 60.0;
const SECONDS_BETWEEN_CALLS: f64 = 40.0;

/// Chickens fall slowly.
const FLUTTER_SPEED: f64 = 2.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AnimalKind {
    Sheep,
    Cow,
    Pig,
    Chicken,
}

impl AnimalKind {
    pub const ALL: [Self; 4] = [Self::Sheep, Self::Cow, Self::Pig, Self::Chicken];

    fn health(self) -> u8 {
        match self {
            Self::Sheep => 8,
            Self::Cow | Self::Pig => 10,
            Self::Chicken => 4,
        }
    }

    /// Half its width, and its height.
    fn size(self) -> (f64, f64) {
        match self {
            Self::Sheep => (0.45, 1.3),
            Self::Cow => (0.45, 1.4),
            Self::Pig => (0.45, 0.9),
            Self::Chicken => (0.2, 0.7),
        }
    }
}

pub struct Animal {
    pub id: u32,
    kind: AnimalKind,
    pub body: Body,
    yaw: f32,
    pub health: u8,
    hurts: u8,
    pub is_shorn: bool,
    /// Seconds before the wool is back.
    until_wool: f64,
    /// Seconds left running away, and from where.
    fear: f64,
    danger: DVec3,
    age: f64,
}

impl Animal {
    pub fn new(id: u32, kind: AnimalKind, position: DVec3) -> Self {
        let (half_width, height) = kind.size();
        Self {
            id,
            kind,
            body: Body::new(position, half_width, height),
            yaw: 0.0,
            health: kind.health(),
            hurts: 0,
            is_shorn: false,
            until_wool: 0.0,
            fear: 0.0,
            danger: DVec3::ZERO,
            // Not all together.
            age: (id % 40) as f64,
        }
    }

    pub fn hurt(&mut self, damage: u8, from: DVec3) {
        self.health = self.health.saturating_sub(damage);
        self.hurts = self.hurts.wrapping_add(1);
        self.fear = SECONDS_OF_FEAR;
        self.danger = from;
        let away = (self.body.position - from).with_y(0.0).normalize_or_zero();
        self.body.velocity = away * 7.0 + DVec3::Y * 4.0;
    }

    /// Returns false if there is no wool to take.
    pub fn shear(&mut self) -> bool {
        let had_wool = self.kind == AnimalKind::Sheep && !self.is_shorn;
        if had_wool {
            self.is_shorn = true;
            self.until_wool = SECONDS_TO_GROW;
        }
        had_wool
    }

    /// What it leaves behind.
    pub fn loot(&self, luck: u32) -> [(Block, u32); 2] {
        let (few, many) = (luck % 3, 1 + luck / 3 % 3);
        match self.kind {
            AnimalKind::Sheep => [
                (Block::RawMutton, 1 + luck % 2),
                (Block::Wool, !self.is_shorn as u32),
            ],
            AnimalKind::Cow => [(Block::RawBeef, many), (Block::Leather, few)],
            AnimalKind::Pig => [(Block::RawPork, many), (Block::Air, 0)],
            AnimalKind::Chicken => [(Block::RawChicken, 1), (Block::Feather, few)],
        }
    }

    pub fn call(&self) -> Noise {
        match self.kind {
            AnimalKind::Sheep => Noise::Bleat {},
            AnimalKind::Cow => Noise::Moo {},
            AnimalKind::Pig => Noise::Oink {},
            AnimalKind::Chicken => Noise::Cluck {},
        }
    }

    /// Returns true when it makes its noise.
    pub fn tick(&mut self, world: &World, seconds: f64) -> bool {
        let before = self.age;
        self.age += seconds;
        self.fear -= seconds;
        let walk = if self.fear > 0.0 {
            let away = (self.body.position - self.danger).with_y(0.0);
            // Not in a straight line.
            let angle = (self.age * 1.5).sin() * 0.6;
            glam::DQuat::from_rotation_y(angle) * away.normalize_or(DVec3::X) * FLEE_SPEED
        } else {
            // Another direction, or some grass to eat, every 5 seconds.
            let choice = (self.id as u64 * 7 + (self.age / 5.0) as u64 * 13) % 17;
            let angle = choice as f64 * 0.9;
            match choice {
                0..11 => DVec3::ZERO,
                _ => DVec3::new(angle.cos(), 0.0, angle.sin()) * WALK_SPEED,
            }
        };
        if walk != DVec3::ZERO {
            self.yaw = (walk.x as f32).atan2(-walk.z as f32);
        }
        let motion = Motion {
            walk,
            jump: self.body.in_water || self.body.blocked && walk != DVec3::ZERO,
            ..Default::default()
        };
        self.body.step(world, motion, seconds);
        if self.kind == AnimalKind::Chicken {
            self.body.velocity.y = self.body.velocity.y.max(-FLUTTER_SPEED);
        }

        let ground = (self.body.position - DVec3::Y * 0.5).floor().as_ivec3();
        if self.is_shorn && world.block(ground).is_grass() {
            self.until_wool -= seconds;
            self.is_shorn = self.until_wool > 0.0;
        }
        let calls = |age: f64| (age / SECONDS_BETWEEN_CALLS) as u64;
        calls(before) != calls(self.age)
    }

    pub fn entity(&self) -> Entity {
        Entity {
            id: self.id,
            kind: match self.kind {
                AnimalKind::Sheep => EntityKind::Sheep {
                    shorn: self.is_shorn,
                },
                AnimalKind::Cow => EntityKind::Cow {},
                AnimalKind::Pig => EntityKind::Pig {},
                AnimalKind::Chicken => EntityKind::Chicken {},
            },
            position: self.body.position,
            yaw: self.yaw,
            pitch: 0.0,
            swings: 0,
            hurts: self.hurts,
        }
    }

    pub fn write(&self, out: &mut Vec<u8>) {
        (self.kind as u8).write(out);
        self.body.position.write(out);
        self.health.write(out);
        self.is_shorn.write(out);
    }

    pub fn read(id: u32, input: &mut &[u8]) -> Option<Self> {
        let kind = *AnimalKind::ALL.get(u8::read(input)? as usize)?;
        let mut animal = Self::new(id, kind, Wire::read(input)?);
        animal.health = Wire::read(input)?;
        animal.is_shorn = Wire::read(input)?;
        animal.until_wool = SECONDS_TO_GROW;
        Some(animal)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::{IVec2, IVec3};
    use std::sync::Arc;
    use world::Chunk;

    #[test]
    fn a_shorn_sheep_flees_then_grows_wool_on_grass_only() {
        let mut world = World::default();
        for x in -3..4 {
            for z in -3..4 {
                let mut column: world::Column =
                    std::array::from_fn(|_| Arc::new(Chunk::filled(Block::Air)));
                column[0] = Arc::new(Chunk::filled(Block::Stone));
                world.columns.insert(IVec2::new(x, z), column);
            }
        }
        let start = DVec3::new(16.5, 32.0, 16.5);
        let mut sheep = Animal::new(3, AnimalKind::Sheep, start);
        assert!(sheep.shear() && !sheep.shear());
        sheep.hurt(4, start + DVec3::X);
        for _ in 0..20 * 5 {
            sheep.tick(&world, 0.05);
        }
        assert!(sheep.body.position.distance(start) > 8.0);
        assert!(sheep.body.position.x < start.x);
        for _ in 0..20 * 70 {
            sheep.tick(&world, 0.05);
        }
        assert!(sheep.is_shorn, "no grass here");
        for column in world.columns.values_mut() {
            column[0] = Arc::new(Chunk::filled(Block::Grass));
        }
        let mut bytes = Vec::new();
        sheep.write(&mut bytes);
        let mut sheep = Animal::read(5, &mut bytes.as_slice()).unwrap();
        assert!(sheep.is_shorn && sheep.health == 4);
        for _ in 0..20 * 61 {
            sheep.tick(&world, 0.05);
        }
        assert!(!sheep.is_shorn);
        assert_eq!(world.block(IVec3::new(0, 5, 0)), Block::Grass);
    }
}
