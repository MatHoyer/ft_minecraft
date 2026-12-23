use glam::{Mat4, Vec3, Vec4};

/// The part of space that ends up on the screen.
/// Each plane is (direction pointing inside, distance).
#[derive(Default)]
pub struct Frustum([Vec4; 6]);

impl Frustum {
    pub fn new(to_screen: Mat4) -> Self {
        // A point is on screen when -w <= x <= w, -w <= y <= w and 0 <= z <= w.
        let [x, y, z, w] = [0, 1, 2, 3].map(|i| to_screen.row(i));
        Self([w + x, w - x, w + y, w - y, z, w - z])
    }

    /// May say yes for a box just outside a corner, never no for a visible one.
    pub fn sees_box(&self, min: Vec3, max: Vec3) -> bool {
        self.0.iter().all(|plane| {
            // The corner of the box that is the furthest inside.
            let inside = Vec3::select(plane.truncate().cmpge(Vec3::ZERO), max, min);
            plane.dot(inside.extend(1.0)) >= 0.0
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::camera::Camera;
    use glam::DVec3;

    #[test]
    fn sees_ahead_but_not_behind_or_far_to_the_side() {
        let frustum = Frustum::new(Camera::new(DVec3::ZERO).matrix_for(DVec3::ZERO, 1.0));
        let sees = |x: f32, y: f32, z: f32| {
            let corner = Vec3::new(x, y, z);
            frustum.sees_box(corner, corner + 1.0)
        };
        assert!(sees(0.0, 0.0, -10.0));
        assert!(sees(-0.5, -0.5, -0.5), "the box we are in");
        assert!(sees(8.0, 0.0, -10.0));
        assert!(!sees(0.0, 0.0, 10.0));
        assert!(!sees(20.0, 0.0, -10.0));
        assert!(!sees(0.0, -20.0, -10.0));
    }
}
