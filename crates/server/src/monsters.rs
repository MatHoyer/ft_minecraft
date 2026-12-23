use glam::DVec3;
use protocol::{Entity, EntityKind};
use world::{Body, Motion, World};

const SIGHT: f64 = 16.0;
/// Slower than a walking player: they are only dangerous to those who stop.
const CHASE_SPEED: f64 = 3.0;
const WANDER_SPEED: f64 = 1.0;
const HEALTH: u8 = 20;
const ZOMBIE_REACH: f64 = 1.3;
const ZOMBIE_DAMAGE: u8 = 3;
const SECONDS_BETWEEN_HITS: f64 = 1.2;
/// A creeper this close starts to swell, and calms down further than twice that.
const CREEPER_REACH: f64 = 2.2;
const FUSE_SECONDS: f64 = 1.5;
/// Further than this from everyone, they disappear.
const FORGOTTEN: f64 = 90.0;

#[derive(Clone, Copy, PartialEq)]
pub enum MonsterKind {
    Zombie,
    Creeper,
}

/// What a monster did during a tick.
#[derive(Debug, PartialEq)]
pub enum Deed {
    Nothing,
    Groan,
    Hiss,
    /// `player` is its place in the list of targets.
    Hit {
        player: usize,
        damage: u8,
    },
    Explode,
    /// Too far from everyone.
    Leave,
    /// A zombie leaves something behind.
    Die,
}

pub struct Monster {
    pub id: u32,
    kind: MonsterKind,
    pub body: Body,
    yaw: f32,
    pitch: f32,
    health: u8,
    swings: u8,
    hurts: u8,
    until_hit: f64,
    /// Seconds spent swelling.
    fuse: f64,
    age: f64,
    /// Seconds spent in the sun.
    burnt: f64,
}

impl Monster {
    pub fn new(id: u32, kind: MonsterKind, position: DVec3) -> Self {
        Self {
            id,
            kind,
            body: Body::new(position, 0.3, 1.7),
            yaw: 0.0,
            pitch: 0.0,
            health: HEALTH,
            swings: 0,
            hurts: 0,
            until_hit: 0.0,
            fuse: 0.0,
            age: 0.0,
            burnt: 0.0,
        }
    }

    pub fn hurt(&mut self, damage: u8, from: DVec3) {
        self.health = self.health.saturating_sub(damage);
        self.hurts = self.hurts.wrapping_add(1);
        let away = (self.body.position - from).with_y(0.0).normalize_or_zero();
        self.body.velocity = away * 7.0 + DVec3::Y * 4.0;
    }

    pub fn tick(&mut self, world: &World, targets: &[DVec3], seconds: f64) -> Deed {
        let position = self.body.position;
        let closest = targets
            .iter()
            .enumerate()
            .map(|(index, target)| (index, *target, target.distance(position)))
            .min_by(|a, b| a.2.total_cmp(&b.2));
        let Some((player, target, distance)) = closest else {
            return Deed::Leave;
        };
        if self.health == 0 && self.kind == MonsterKind::Zombie {
            return Deed::Die;
        }
        if self.health == 0 || distance > FORGOTTEN {
            return Deed::Leave;
        }

        let before = self.age;
        self.age += seconds;
        self.until_hit -= seconds;
        let sees = distance < SIGHT;
        let swells = self.kind == MonsterKind::Creeper && self.fuse > 0.0;
        let walk = if swells {
            DVec3::ZERO
        } else if sees {
            let toward = target - position;
            let flat = toward.with_y(0.0);
            self.pitch = (toward.y as f32).atan2(flat.length() as f32);
            // Close enough: don't walk into the player.
            if flat.length() > 0.7 {
                flat.normalize() * CHASE_SPEED
            } else {
                DVec3::ZERO
            }
        } else {
            // Another direction, or a pause, every 4 seconds.
            self.pitch = 0.0;
            let choice = (self.id as u64 * 7 + (self.age / 4.0) as u64 * 5) % 11;
            let angle = choice as f64 * 0.9;
            match choice {
                0..5 => DVec3::ZERO,
                _ => DVec3::new(angle.cos(), 0.0, angle.sin()) * WANDER_SPEED,
            }
        };
        if walk != DVec3::ZERO {
            self.yaw = (walk.x as f32).atan2(-walk.z as f32);
        }
        let motion = Motion {
            walk,
            // Over the obstacle, or up to the surface.
            jump: self.body.in_water || self.body.blocked && walk != DVec3::ZERO,
            ..Default::default()
        };
        self.body.step(world, motion, seconds);

        match self.kind {
            MonsterKind::Zombie if distance < ZOMBIE_REACH && self.until_hit <= 0.0 => {
                self.until_hit = SECONDS_BETWEEN_HITS;
                self.swings = self.swings.wrapping_add(1);
                Deed::Hit {
                    player,
                    damage: ZOMBIE_DAMAGE,
                }
            }
            MonsterKind::Zombie if sees && (before / 5.0) as u32 != (self.age / 5.0) as u32 => {
                Deed::Groan
            }
            MonsterKind::Creeper if distance < CREEPER_REACH || swells => {
                let starts = self.fuse == 0.0;
                self.fuse += seconds;
                if distance > CREEPER_REACH * 2.0 {
                    self.fuse = 0.0;
                    Deed::Nothing
                } else if self.fuse > FUSE_SECONDS {
                    Deed::Explode
                } else if starts {
                    Deed::Hiss
                } else {
                    Deed::Nothing
                }
            }
            _ => Deed::Nothing,
        }
    }

    /// In the light of the day, zombies lose a heart per second.
    pub fn burn(&mut self, seconds: f64) {
        if self.kind != MonsterKind::Zombie || self.body.in_water {
            return;
        }
        self.burnt += seconds;
        if self.burnt >= 1.0 {
            self.burnt = 0.0;
            self.health = self.health.saturating_sub(2);
            self.hurts = self.hurts.wrapping_add(1);
        }
    }

    pub fn entity(&self) -> Entity {
        Entity {
            id: self.id,
            kind: match self.kind {
                MonsterKind::Zombie => EntityKind::Zombie {},
                MonsterKind::Creeper => EntityKind::Creeper {
                    swelling: self.fuse > 0.0,
                },
            },
            position: self.body.position,
            yaw: self.yaw,
            pitch: self.pitch,
            swings: self.swings,
            hurts: self.hurts,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::{IVec2, IVec3};
    use std::sync::Arc;
    use world::{Block, Chunk};

    /// Ground at y = 32, with a step to climb at x = 16.
    fn world() -> World {
        let mut world = World::default();
        let mut column: world::Column =
            std::array::from_fn(|_| Arc::new(Chunk::filled(Block::Air)));
        column[0] = Arc::new(Chunk::filled(Block::Stone));
        world.columns.insert(IVec2::ZERO, column);
        for i in 0..16 * 32 {
            world.set_block(IVec3::new(16 + i % 16, 32, i / 16), Block::Stone);
        }
        world
    }

    fn zombie(x: f64) -> Monster {
        Monster::new(1, MonsterKind::Zombie, DVec3::new(x, 32.0, 16.5))
    }

    #[test]
    fn a_zombie_climbs_to_its_target_and_hits() {
        let world = world();
        let mut zombie = zombie(10.5);
        let target = DVec3::new(20.5, 33.0, 16.5);
        let hits = (0..300)
            .map(|_| zombie.tick(&world, &[DVec3::splat(500.0), target], 0.05))
            .filter(|deed| matches!(deed, Deed::Hit { player: 1, .. }))
            .count();
        assert!((8..=11).contains(&hits), "{hits}");
        assert!(zombie.body.position.distance(target) < 1.5);
    }

    #[test]
    fn it_ignores_far_players_and_dies() {
        let world = world();
        let mut zombie = zombie(10.5);
        let far = DVec3::new(50.0, 32.0, 16.5);
        for _ in 0..40 {
            assert_eq!(zombie.tick(&world, &[far], 0.05), Deed::Nothing);
        }
        assert!(zombie.body.position.x < 14.0);
        for _ in 0..5 {
            assert_ne!(zombie.tick(&world, &[far], 0.05), Deed::Leave);
            zombie.hurt(4, far);
        }
        assert_eq!(zombie.tick(&world, &[far], 0.05), Deed::Die);
    }

    #[test]
    fn running_away_calms_a_creeper() {
        let world = world();
        let start = DVec3::new(8.5, 32.0, 16.5);
        let mut creeper = Monster::new(1, MonsterKind::Creeper, start);
        assert_eq!(creeper.tick(&world, &[start + DVec3::X], 0.05), Deed::Hiss);
        for _ in 0..60 {
            let deed = creeper.tick(&world, &[start + DVec3::X * 10.0], 0.05);
            assert_eq!(deed, Deed::Nothing);
        }
        assert_eq!(creeper.fuse, 0.0);
    }
}
