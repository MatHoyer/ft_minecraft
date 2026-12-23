//! Where the sun and the moon are, and the light they give.

use glam::{DVec3, Vec3};
use world::{DAY_SECONDS, sun_height};

/// Their path leans to the side, or noon would have no shadows.
const TILT: f64 = 0.577;

pub struct Sky {
    pub sun: Vec3,
    /// Toward the sun or the moon, whichever is up.
    pub light_direction: DVec3,
    pub light_color: Vec3,
    /// 0 at night, 1 during the day.
    pub daylight: f32,
    /// 1 when the sun crosses the horizon.
    pub glow: f32,
}

impl Sky {
    /// Where there is no sun.
    pub fn none() -> Self {
        Self {
            sun: Vec3::NEG_Y,
            light_direction: DVec3::new(0.0, 1.0, TILT).normalize(),
            light_color: Vec3::ZERO,
            daylight: 0.0,
            glow: 0.0,
        }
    }

    pub fn at(time: f64) -> Self {
        // One step per second: shadows would shimmer if they always moved.
        let angle = time.floor() / DAY_SECONDS * std::f64::consts::TAU;
        let height = sun_height(time) as f32;
        let sun = DVec3::new(angle.cos(), angle.sin(), TILT).normalize();
        // The light goes away before it jumps to the other side.
        let strength = smooth(0.02, 0.2, height.abs());
        let color = if height > 0.0 {
            Vec3::new(1.0, 0.5, 0.25).lerp(Vec3::new(1.0, 0.93, 0.78), smooth(0.0, 0.45, height))
                * 0.85
        } else {
            Vec3::new(0.07, 0.1, 0.17)
        };
        Self {
            sun: sun.as_vec3(),
            light_direction: if angle.sin() >= 0.0 {
                sun
            } else {
                DVec3::new(-sun.x, -sun.y, sun.z)
            },
            light_color: color * strength,
            daylight: smooth(-0.2, 0.25, height),
            glow: 1.0 - smooth(0.0, 0.35, height.abs()),
        }
    }
}

fn smooth(from: f32, to: f32, value: f32) -> f32 {
    let t = ((value - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_light_never_comes_from_below_nor_jumps() {
        let mut before = Sky::at(0.0);
        for second in 1..=DAY_SECONDS as i32 {
            let sky = Sky::at(second as f64);
            assert!(sky.light_direction.y >= 0.0);
            assert!((sky.light_color - before.light_color).length() < 0.05);
            let turned = sky.light_direction.distance(before.light_direction) > 0.1;
            assert!(!turned || sky.light_color.length() < 0.01, "at {second}");
            before = sky;
        }
        assert_eq!(Sky::at(DAY_SECONDS * 0.25).daylight, 1.0);
        assert_eq!(Sky::at(DAY_SECONDS * 0.75).daylight, 0.0);
    }
}
