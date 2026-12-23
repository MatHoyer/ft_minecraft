use glam::{
    DVec3, Mat4, Vec3,
    camera::rh::{proj::directx::perspective_infinite_reverse, view::look_to_mat4},
};

/// Required by the ft_vox subject.
const FOV_DEGREES: f32 = 80.0;
const NEAR: f32 = 0.05;
/// Looking exactly straight up would make "forward" parallel to "up".
const MAX_PITCH: f32 = 89.9 * std::f32::consts::PI / 180.0;

pub struct Camera {
    /// f64, because f32 is only precise to half a cube 5 million cubes away.
    pub position: DVec3,
    yaw: f32,
    pitch: f32,
}

impl Camera {
    pub fn new(position: DVec3) -> Self {
        Self {
            position,
            yaw: 0.0,
            pitch: 0.0,
        }
    }

    /// Positive yaw turns right, positive pitch looks up. Radians.
    pub fn turn(&mut self, yaw: f32, pitch: f32) {
        self.yaw = (self.yaw + yaw).rem_euclid(std::f32::consts::TAU);
        self.pitch = (self.pitch + pitch).clamp(-MAX_PITCH, MAX_PITCH);
    }

    /// Moves relative to where the camera faces: x = right, y = up, z = forward.
    /// Going forward stays horizontal even when looking up or down.
    pub fn travel(&mut self, direction: Vec3, distance: f32) {
        let forward = Vec3::new(self.yaw.sin(), 0.0, -self.yaw.cos());
        let right = Vec3::new(self.yaw.cos(), 0.0, self.yaw.sin());
        let step = right * direction.x + Vec3::Y * direction.y + forward * direction.z;
        self.position += (step.normalize_or_zero() * distance).as_dvec3();
    }

    /// World to screen, for an object placed at `origin` in the world.
    /// The subtraction happens in f64, so the GPU only sees small numbers.
    pub fn matrix_for(&self, origin: DVec3, aspect: f32) -> Mat4 {
        let look = Vec3::new(
            self.yaw.sin() * self.pitch.cos(),
            self.pitch.sin(),
            -self.yaw.cos() * self.pitch.cos(),
        );
        perspective_infinite_reverse(FOV_DEGREES.to_radians(), aspect, NEAR)
            * look_to_mat4(Vec3::ZERO, look, Vec3::Y)
            * Mat4::from_translation((origin - self.position).as_vec3())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turning_right_then_going_forward_moves_along_x() {
        let mut camera = Camera::new(DVec3::ZERO);
        camera.turn(std::f32::consts::FRAC_PI_2, 1.0);
        camera.travel(Vec3::Z, 3.0);
        assert!(camera.position.distance(DVec3::new(3.0, 0.0, 0.0)) < 1e-5);
    }

    #[test]
    fn far_from_the_origin_looks_the_same_as_near_it() {
        let offset = DVec3::new(0.3, 0.1, -4.0);
        let far = DVec3::new(5_000_000.0, 64.0, -5_000_000.0);
        let near_matrix = Camera::new(DVec3::ZERO).matrix_for(offset, 1.5);
        let far_matrix = Camera::new(far).matrix_for(far + offset, 1.5);
        assert!(near_matrix.abs_diff_eq(far_matrix, 1e-5));
    }
}
