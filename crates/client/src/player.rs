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

/// How fast a boat turns, in radians per second.
const STEER_SPEED: f32 = 1.7;
const BACKWARD: f64 = 0.35;
/// Of someone sitting in a boat.
const SEATED_EYES: f64 = 1.2;
/// Of a horse, high enough for two blocks.
const HORSE_JUMP: f64 = 11.8;

/// The boat we are in, or the horse we are on.
pub struct Ride {
    pub boat: u32,
    /// We move it. If not, it is where the server says.
    pub rows: bool,
    /// See `protocol::seat`.
    pub ahead: f32,
    pub height: f32,
    /// Of a horse, in blocks per second. 0 for the others.
    pub speed: f32,
    pub hull: Body,
    pub yaw: f32,
}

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
    /// The level of `Effect::JumpBoost`.
    pub spring: u8,
    /// With `Effect::SlowFalling`.
    pub floats: bool,
    /// Wears wings that work.
    pub has_wings: bool,
    pub gliding: bool,
    /// Seconds left of the push of a rocket.
    pub boost: f64,
    /// The highest place since we left the ground.
    top: f64,
    /// How far our bow is drawn, from 0 to 1. We walk slowly then.
    pub drawn: f64,
    /// Holds a shield up, which is as slow.
    pub guards: bool,
    /// From 0, standing still, to 1.
    bob: f64,
    /// How far the head still has to go up, after a step.
    climb: f64,
    pub ride: Option<Ride>,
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
            floats: false,
            spring: 0,
            has_wings: false,
            gliding: false,
            boost: 0.0,
            top: position.y,
            drawn: 0.0,
            guards: false,
            bob: 0.0,
            climb: 0.0,
            ride: None,
        }
    }

    /// Returns how far we just fell, when we touch the ground.
    pub fn update(&mut self, world: &World, held_keys: &HashSet<KeyCode>, seconds: f64) -> f64 {
        let held = |key| held_keys.contains(&key);
        let axis = |positive, negative| held(positive) as i8 as f64 - held(negative) as i8 as f64;
        if self.ride.is_some() {
            let turn = axis(KeyCode::KeyD, KeyCode::KeyA) as f32;
            let ahead = axis(KeyCode::KeyW, KeyCode::KeyS);
            if self.ride.as_ref().is_some_and(|ride| ride.speed > 0.0) {
                self.gallop(world, turn as f64, ahead, held(KeyCode::Space), seconds);
            }
            self.row(world, turn, ahead, seconds);
            return 0.0;
        }
        let wants = self.sprinting || held(KeyCode::ControlLeft);
        let sprints = wants && (self.can_sprint || self.flying);
        let speed = match (self.flying, sprints) {
            (true, false) => FLY_SPEED,
            (true, true) => FAST_FLY_SPEED,
            _ if self.drawn > 0.0 || self.guards => DRAWN_SPEED * self.haste,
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
            spring: self.spring,
            floats: self.floats,
            weaves: false,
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
        let is_fast = sprints && direction != DVec3::ZERO && self.drawn == 0.0 && !self.guards;
        let fov =
            FOV_DEGREES + if is_fast { SPRINT_FOV } else { 0.0 } + DRAWN_FOV * self.drawn as f32;
        self.camera.fov_degrees +=
            (fov - self.camera.fov_degrees) * (1.0 - (-10.0 * seconds).exp()) as f32;
        self.camera.position = self.body.position + DVec3::Y * (EYE_HEIGHT - self.climb);
        self.top = self.top.max(self.body.position.y);
        let fallen = self.top - self.body.position.y;
        let body = &self.body;
        let is_held = body.in_water || body.in_lava || body.on_ladder || body.in_web;
        if self.body.on_ground || is_held || self.flying || self.lift > 0.0 || self.floats {
            self.top = self.body.position.y;
        }
        if self.body.on_ground {
            fallen.max(crash)
        } else {
            crash
        }
    }

    /// A horse goes where we look, and jumps over what is low by itself.
    fn gallop(&mut self, world: &World, side: f64, ahead: f64, jumps: bool, seconds: f64) {
        let direction = self.camera.direction_of(DVec3::new(side * 0.5, 0.0, ahead));
        let Some(ride) = self.ride.as_mut().filter(|ride| ride.rows) else {
            return;
        };
        ride.yaw = self.camera.yaw;
        let slow = if ahead < 0.0 { BACKWARD } else { 1.0 };
        let hull = &mut ride.hull;
        if jumps && hull.on_ground {
            hull.velocity.y = HORSE_JUMP;
        }
        // Not against what is too high.
        let ahead = hull.position + direction.normalize_or_zero() + DVec3::Y * 1.1;
        let climbs = hull.blocked
            && direction != DVec3::ZERO
            && !jumps
            && !world.is_solid(ahead.floor().as_ivec3());
        let motion = Motion {
            walk: direction * ride.speed as f64 * slow,
            jump: hull.in_water || climbs,
            ..Default::default()
        };
        hull.step(world, motion, seconds);
    }

    fn row(&mut self, world: &World, turn: f32, ahead: f64, seconds: f64) {
        let Some(ride) = &mut self.ride else {
            return;
        };
        if ride.rows && ride.speed == 0.0 {
            let turn = turn * STEER_SPEED * seconds as f32;
            ride.yaw += turn;
            self.camera.turn(turn, 0.0);
            let (sin, cos) = (ride.yaw as f64).sin_cos();
            let ahead = if ahead < 0.0 { -BACKWARD } else { ahead };
            let push = DVec3::new(sin, 0.0, -cos) * ahead;
            ride.hull.float(world, push, seconds);
        }
        self.body.position = ride.hull.position;
        self.body.velocity = ride.hull.velocity;
        self.body.in_water = ride.hull.in_water;
        self.body.on_ground = false;
        self.top = self.body.position.y;
        let seat = protocol::seat(ride.yaw, ride.ahead);
        self.camera.position =
            self.body.position + seat + DVec3::Y * (SEATED_EYES + ride.height as f64);
    }

    /// In a boat, or out of it.
    pub fn sit(&mut self, ride: Option<Ride>) {
        self.gliding = false;
        self.flying = false;
        self.body.velocity = DVec3::ZERO;
        self.ride = ride;
    }

    /// The boat that someone else moves is there now.
    pub fn follow(&mut self, position: DVec3, yaw: f32) {
        if let Some(ride) = &mut self.ride {
            self.camera.turn(yaw - ride.yaw, 0.0);
            ride.yaw = yaw;
            ride.hull.position = position;
        }
    }

    fn can_glide(&self) -> bool {
        let body = &self.body;
        let is_held = body.in_water || body.in_lava || body.on_ladder || body.in_web;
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
        if let Some(ride) = &mut self.ride {
            ride.hull.position = position;
            ride.hull.velocity = DVec3::ZERO;
        }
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
    fn a_boat_takes_us_where_it_points() {
        let mut world = World::default();
        let lake = std::array::from_fn(|_| Arc::new(Chunk::filled(Block::Air)));
        world.columns.insert(IVec2::ZERO, lake);
        for i in 0..32 * 32 {
            world.set_block(IVec3::new(i % 32, 9, i / 32), Block::Water);
        }
        let start = DVec3::new(6.0, 9.76, 16.0);
        let ride = |rows| Ride {
            boat: 1,
            rows,
            ahead: 0.0,
            height: 0.0,
            speed: 0.0,
            hull: Body::new(start, 0.69, 0.56),
            yaw: std::f32::consts::FRAC_PI_2,
        };
        let mut player = Player::new(start);
        player.sit(Some(ride(true)));
        for _ in 0..120 {
            let fallen = player.update(&world, &HashSet::from([KeyCode::KeyW]), 1.0 / 60.0);
            assert_eq!(fallen, 0.0);
        }
        assert!(player.body.position.x > 12.0, "{}", player.body.position);
        assert!((player.body.position.z - 16.0).abs() < 0.1);
        let looked = player.camera.yaw;
        player.update(&world, &HashSet::from([KeyCode::KeyD]), 0.1);
        assert!(player.camera.yaw > looked, "we turn with the boat");

        // The second one only follows.
        player.sit(Some(ride(false)));
        player.follow(start + DVec3::X, 2.0);
        player.update(&world, &HashSet::from([KeyCode::KeyW]), 0.1);
        assert_eq!(player.body.position, start + DVec3::X);
        player.sit(None);
        player.update(&world, &HashSet::from([KeyCode::KeyW]), 0.1);
        assert_ne!(player.body.position, start + DVec3::X);
    }

    #[test]
    fn a_horse_goes_where_we_look_and_over_walls() {
        let mut world = World::default();
        let mut column: world::Column =
            std::array::from_fn(|_| Arc::new(Chunk::filled(Block::Air)));
        column[0] = Arc::new(Chunk::filled(Block::Stone));
        world.columns.insert(IVec2::ZERO, column);
        // One to climb, then a fence of two to jump over.
        for z in 0..32 {
            world.set_block(IVec3::new(9, 32, z), Block::Stone);
            world.set_block(IVec3::new(20, 32, z), Block::Stone);
            world.set_block(IVec3::new(20, 33, z), Block::Stone);
        }
        let start = DVec3::new(3.5, 32.0, 16.5);
        let mut player = Player::new(start);
        player.camera.yaw = std::f32::consts::FRAC_PI_2;
        player.sit(Some(Ride {
            boat: 1,
            rows: true,
            ahead: 0.0,
            height: 1.0,
            speed: 10.0,
            hull: Body::new(start, 0.65, 1.6),
            yaw: 0.0,
        }));
        let mut run = |keys: &[KeyCode], seconds: f64| {
            let keys = HashSet::from_iter(keys.iter().copied());
            for _ in 0..(seconds * 60.0) as u32 {
                player.update(&world, &keys, 1.0 / 60.0);
            }
            player.body.position
        };
        let place = run(&[KeyCode::KeyW], 4.0);
        assert!((18.0..19.4).contains(&place.x), "stopped by two: {place}");
        let place = run(&[KeyCode::KeyW, KeyCode::Space], 1.0);
        assert!(place.x > 21.0, "{place}");
        assert!((place.z - 16.5).abs() < 0.1);
    }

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
