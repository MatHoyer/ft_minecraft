use std::collections::HashSet;

use glam::DVec3;
use protocol::EYE_HEIGHT;
use winit::keyboard::KeyCode;
use world::{Block, Body, Motion, World};

use crate::camera::Camera;

/// Blocks per second, from the subject.
const WALK_SPEED: f64 = 1.0;
const SPRINT_MULTIPLIER: f64 = 2.0;
const FLY_MULTIPLIER: f64 = 20.0;

/// The person playing on this computer.
pub struct Player {
    pub body: Body,
    pub camera: Camera,
    pub flying: bool,
}

impl Player {
    pub fn new(position: DVec3) -> Self {
        Self {
            body: Body::new(position, 0.3, 1.8),
            camera: Camera::new(position + DVec3::Y * EYE_HEIGHT),
            flying: false,
        }
    }

    pub fn update(&mut self, world: &World, held_keys: &HashSet<KeyCode>, seconds: f64) {
        let held = |key| held_keys.contains(&key);
        let axis = |positive, negative| held(positive) as i8 as f64 - held(negative) as i8 as f64;
        let mut speed = WALK_SPEED;
        if held(KeyCode::ControlLeft) {
            speed *= SPRINT_MULTIPLIER;
        }
        let mut up = 0.0;
        if self.flying {
            speed *= FLY_MULTIPLIER;
            up = axis(KeyCode::Space, KeyCode::ShiftLeft);
        }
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
        };
        self.body.step(world, motion, seconds);
        self.camera.position = self.body.position + DVec3::Y * EYE_HEIGHT;
    }

    pub fn teleport(&mut self, position: DVec3) {
        self.body.position = position;
        self.body.velocity = DVec3::ZERO;
    }

    pub fn is_under_water(&self, world: &World) -> bool {
        world.block(self.camera.position.floor().as_ivec3()) == Block::Water
    }
}
