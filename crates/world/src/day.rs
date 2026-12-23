//! Time goes from 0, when the sun rises, to `DAY_SECONDS`.

/// The same as in Minecraft.
pub const DAY_SECONDS: f64 = 1200.0;
/// When new worlds start.
pub const MORNING: f64 = 187.0;

/// How high the sun is, from -1 to 1. Below 0, it is under the horizon.
pub fn sun_height(time: f64) -> f64 {
    (time / DAY_SECONDS * std::f64::consts::TAU).sin()
}

/// Dark enough for monsters.
pub fn is_night(time: f64) -> bool {
    sun_height(time) < -0.1
}
