use std::collections::HashSet;

use glam::{DVec3, Vec3};
use protocol::EYE_HEIGHT;
use winit::keyboard::KeyCode;
use world::{Body, Motion, World};

use crate::camera::{Camera, FOV_DEGREES};

/// Blocks per second.
const WALK_SPEED: f64 = 4.3;
const SPRINT_SPEED: f64 = 6.2;
const DRAWN_SPEED: f64 = 1.4;
const FLY_SPEED: f64 = 20.0;
const FAST_FLY_SPEED: f64 = 40.0;
/// How far the head moves while walking, in blocks.
const BOB: f64 = 0.05;
/// We see wider while sprinting: it feels faster.
const SPRINT_FOV: f32 = 8.0;
/// And closer while aiming.
const DRAWN_FOV: f32 = -14.0;

/// The person playing on this computer.
pub struct Player {
    pub body: Body,
    pub camera: Camera,
    pub flying: bool,
    /// Can fly.
    pub creative: bool,
    /// Pressed forward twice.
    pub sprinting: bool,
    /// Not when hungry.
    pub can_sprint: bool,
    /// Of potions: how many times faster we walk.
    pub haste: f64,
    /// Of shulkers: how fast we go up, in blocks per second.
    pub lift: f64,
    /// Wears wings that work.
    pub has_wings: bool,
    pub gliding: bool,
    /// Seconds left of the push of a rocket.
    pub boost: f64,
    /// The highest place since we left the ground.
    top: f64,
    /// How far our bow is drawn, from 0 to 1. We walk slowly then.
    pub drawn: f64,
    /// From 0, standing still, to 1.
    bob: f64,
    /// How far the head still has to go up, after a step.
    climb: f64,
}

impl Player {
    pub fn new(position: DVec3) -> Self {
        Self {
            body: Body::new(position, 0.3, 1.8),
            camera: Camera::new(position + DVec3::Y * EYE_HEIGHT),
            flying: false,
            creative: false,
            sprinting: false,
            can_sprint: true,
            haste: 1.0,
            lift: 0.0,
            has_wings: false,
            gliding: false,
            boost: 0.0,
            top: position.y,
            drawn: 0.0,
            bob: 0.0,
            climb: 0.0,
        }
    }

    /// Returns how far we just fell, when we touch the ground.
    pub fn update(&mut self, world: &World, held_keys: &HashSet<KeyCode>, seconds: f64) -> f64 {
        let held = |key| held_keys.contains(&key);
        let axis = |positive, negative| held(positive) as i8 as f64 - held(negative) as i8 as f64;
        let wants = self.sprinting || held(KeyCode::ControlLeft);
        let sprints = wants && (self.can_sprint || self.flying);
        let speed = match (self.flying, sprints) {
            (true, false) => FLY_SPEED,
            (true, true) => FAST_FLY_SPEED,
            _ if self.drawn > 0.0 => DRAWN_SPEED * self.haste,
            (false, false) => WALK_SPEED * self.haste,
            (false, true) => SPRINT_SPEED * self.haste,
        };
        let up = if self.flying {
            axis(KeyCode::Space, KeyCode::ShiftLeft)
        } else {
            0.0
        };
        let direction = self.camera.direction_of(DVec3::new(
            axis(KeyCode::KeyD, KeyCode::KeyA),
            up,
            axis(KeyCode::KeyW, KeyCode::KeyS),
        ));
        let motion = Motion {
            walk: direction * speed,
            jump: held(KeyCode::Space),
            dive: held(KeyCode::ShiftLeft),
            fly: self.flying,
            glide: self.gliding.then(|| self.camera.look().as_dvec3()),
            boost: self.boost > 0.0,
            lift: self.lift,
        };
        self.boost -= seconds;
        let (was_on_ground, before) = (self.body.on_ground, self.body.position.y);
        let velocity = self.body.velocity;
        self.body.step(world, motion, seconds);
        let mut crash = 0.0;
        if self.gliding {
            // Into a wall: what we lose of our speed hurts like a fall.
            if self.body.blocked {
                crash = (velocity.with_y(0.0).length() - self.body.velocity.with_y(0.0).length())
                    .max(0.0)
                    * 0.5;
            }
            // Going down slowly is not falling.
            if velocity.y > -10.0 {
                self.top = self.body.position.y;
            }
            self.gliding = self.can_glide();
        }
        if was_on_ground && self.body.on_ground {
            self.climb += (self.body.position.y - before).max(0.0);
        }
        self.climb *= (-14.0 * seconds).exp();
        let is_fast = sprints && direction != DVec3::ZERO && self.drawn == 0.0;
        let fov =
            FOV_DEGREES + if is_fast { SPRINT_FOV } else { 0.0 } + DRAWN_FOV * self.drawn as f32;
        self.camera.fov_degrees +=
            (fov - self.camera.fov_degrees) * (1.0 - (-10.0 * seconds).exp()) as f32;
        self.camera.position = self.body.position + DVec3::Y * (EYE_HEIGHT - self.climb);
        self.top = self.top.max(self.body.position.y);
        let fallen = self.top - self.body.position.y;
        let is_held = self.body.in_water || self.body.in_lava || self.body.on_ladder;
        if self.body.on_ground || is_held || self.flying || self.lift > 0.0 {
            self.top = self.body.position.y;
        }
        if self.body.on_ground {
            fallen.max(crash)
        } else {
            crash
        }
    }

    fn can_glide(&self) -> bool {
        let is_held = self.body.in_water || self.body.in_lava || self.body.on_ladder;
        self.has_wings && !self.body.on_ground && !is_held && !self.flying
    }

    /// Opens the wings, in the air.
    pub fn open_wings(&mut self) {
        self.gliding |= self.can_glide();
    }

    /// Moves the head with the steps. Returns how the hand moves, on the screen.
    pub fn bob(&mut self, step: f32, seconds: f64) -> Vec3 {
        let speed = self.body.velocity.with_y(0.0).length();
        let wanted = if self.body.on_ground && !self.flying {
            (speed / SPRINT_SPEED).min(1.0)
        } else {
            0.0
        };
        self.bob += (wanted - self.bob) * (1.0 - (-8.0 * seconds).exp());
        // Down when a foot lands, and from one foot to the other.
        let (side, up) = (step.cos() as f64, step.sin().abs() as f64);
        let offset = DVec3::new(side * 0.6, up, 0.0) * BOB * self.bob;
        let right = self.camera.direction_of(DVec3::X);
        self.camera.position += right * offset.x + DVec3::Y * offset.y;
        Vec3::new(side as f32, -up as f32, 0.0) * 0.025 * self.bob as f32
    }

    pub fn teleport(&mut self, position: DVec3) {
        self.body.position = position;
        self.body.velocity = DVec3::ZERO;
        self.gliding = false;
        self.top = position.y;
    }

    pub fn is_under_water(&self, world: &World) -> bool {
        world
            .block(self.camera.position.floor().as_ivec3())
            .is_water()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::{IVec2, IVec3};
    use std::sync::Arc;
    use world::{Block, Chunk};

    #[test]
    fn wings_open_in_the_air_and_only_hurt_when_we_crash() {
        let mut world = World::default();
        let mut column: world::Column =
            std::array::from_fn(|_| Arc::new(Chunk::filled(Block::Air)));
        column[0] = Arc::new(Chunk::filled(Block::Stone));
        for x in 0..6 {
            world.columns.insert(IVec2::X * x, column.clone());
        }
        let fly = |world: &World, pitch: f32| {
            let mut player = Player::new(DVec3::new(2.5, 60.0, 5.5));
            player.open_wings();
            assert!(!player.gliding, "without wings");
            player.has_wings = true;
            player.open_wings();
            player.camera.yaw = std::f32::consts::FRAC_PI_2;
            player.camera.pitch = pitch;
            let keys = HashSet::new();
            let mut worst = 0.0f64;
            while player.gliding {
                worst = worst.max(player.update(world, &keys, 1.0 / 60.0));
            }
            (worst, player.body.position)
        };
        let (fallen, end) = fly(&world, -0.35);
        assert!(end.x > 25.0 && fallen < 3.0, "{fallen} {end}");
        assert!(fly(&world, -1.5).0 > 10.0, "head first");
        for i in 0..32 * 30 {
            world.set_block(IVec3::new(30, 32 + i / 32, i % 32), Block::Stone);
        }
        assert!(fly(&world, -0.35).0 > 3.0, "into a wall");
    }

    #[test]
    fn falls_are_measured_from_the_top_unless_something_stops_them() {
        let mut world = World::default();
        let mut column: world::Column =
            std::array::from_fn(|_| Arc::new(Chunk::filled(Block::Air)));
        column[0] = Arc::new(Chunk::filled(Block::Stone));
        world.columns.insert(IVec2::ZERO, column);
        let start = DVec3::new(5.5, 42.0, 5.5);
        let fall = |world: &World, player: &mut Player| {
            let keys = HashSet::new();
            let all = (0..300).map(|_| player.update(world, &keys, 1.0 / 60.0));
            all.fold(0.0, f64::max)
        };
        let mut player = Player::new(start);
        assert!((fall(&world, &mut player) - 10.0).abs() < 0.01);
        assert!(fall(&world, &mut player) < 0.01, "counted twice");
        player.teleport(start);
        player.flying = true;
        assert_eq!(fall(&world, &mut player), 0.0);
        player.flying = false;
        for y in 32..34 {
            world.set_block(IVec3::new(5, y, 5), Block::Water);
        }
        assert!(fall(&world, &mut player) < 2.0, "through water");
    }
}
