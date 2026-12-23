//! Bits that fly out of blocks when they are hit or broken.

use glam::{DVec3, IVec3};
use world::{Block, World};

use crate::lamp_light::Light;

const GRAVITY: f64 = 16.0;
/// An explosion breaks many blocks: don't draw thousands of bits.
const MOST: usize = 500;

pub struct Particle {
    pub position: DVec3,
    velocity: DVec3,
    pub block: Block,
    pub size: f32,
    pub light: Light,
    seconds_left: f64,
}

#[derive(Default)]
pub struct Particles {
    pub all: Vec<Particle>,
    made: u32,
}

impl Particles {
    /// 0 to 1.
    fn random(&mut self) -> f64 {
        self.made = self.made.wrapping_add(1);
        let mut h = self.made.wrapping_mul(0x9e37_79b1);
        h = (h ^ (h >> 15)).wrapping_mul(0x2c1b_3c6d);
        (h ^ (h >> 13)) as f64 / u32::MAX as f64
    }

    fn random_point(&mut self) -> DVec3 {
        DVec3::new(self.random(), self.random(), self.random())
    }

    /// The whole block flies apart.
    pub fn burst(&mut self, position: IVec3, block: Block, light: Light) {
        for _ in 0..24 {
            let place = self.random_point();
            let out = (place - 0.5) * 4.0 + DVec3::Y * 1.5;
            self.add(position.as_dvec3() + place, out, block, light);
        }
    }

    /// A few bits leave the face that is being hit.
    pub fn chip(&mut self, from: DVec3, out: DVec3, block: Block, light: Light) {
        for _ in 0..4 {
            let spread = self.random_point() - 0.5;
            self.add(from + spread * 0.3, out * 1.5 + spread * 2.0, block, light);
        }
    }

    fn add(&mut self, position: DVec3, velocity: DVec3, block: Block, light: Light) {
        let particle = Particle {
            position,
            velocity,
            block,
            size: 0.05 + 0.07 * self.random() as f32,
            light,
            seconds_left: 0.4 + 0.5 * self.random(),
        };
        if self.all.len() < MOST {
            self.all.push(particle);
        }
    }

    pub fn update(&mut self, world: &World, seconds: f64) {
        self.all.retain_mut(|particle| {
            particle.velocity.y -= GRAVITY * seconds;
            let next = particle.position + particle.velocity * seconds;
            if world.is_solid(next.floor().as_ivec3()) {
                particle.velocity = DVec3::ZERO;
            } else {
                particle.position = next;
            }
            particle.seconds_left -= seconds;
            particle.seconds_left > 0.0
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bits_disappear_and_never_pile_up() {
        let mut particles = Particles::default();
        for _ in 0..100 {
            particles.burst(IVec3::new(0, 300, 0), Block::Stone, Light::DAY);
        }
        assert_eq!(particles.all.len(), MOST);
        for _ in 0..60 {
            particles.update(&World::default(), 1.0 / 60.0);
        }
        assert!(particles.all.is_empty());
    }
}
