use glam::{
    DVec3, Mat4, Vec2, Vec3,
    camera::rh::{proj::directx::perspective_infinite_reverse, view::look_to_mat4},
};

pub const FOV_DEGREES: f32 = 80.0;
const NEAR: f32 = 0.05;
/// Looking exactly straight up would make "forward" parallel to "up".
const MAX_PITCH: f32 = 89.9 * std::f32::consts::PI / 180.0;

pub struct Camera {
    /// f64, because f32 is only precise to half a cube 5 million cubes away.
    pub position: DVec3,
    pub yaw: f32,
    pub pitch: f32,
    /// How wide we see, from bottom to top.
    pub fov_degrees: f32,
}

impl Camera {
    pub fn new(position: DVec3) -> Self {
        Self {
            position,
            yaw: 0.0,
            pitch: 0.0,
            fov_degrees: FOV_DEGREES,
        }
    }

    /// Positive yaw turns right, positive pitch looks up. Radians.
    pub fn turn(&mut self, yaw: f32, pitch: f32) {
        self.yaw = (self.yaw + yaw).rem_euclid(std::f32::consts::TAU);
        self.pitch = (self.pitch + pitch).clamp(-MAX_PITCH, MAX_PITCH);
    }

    /// Turns a direction relative to where the camera faces (x = right, y = up,
    /// z = forward) into one in the world, of length 1 or 0.
    /// Forward stays horizontal even when looking up or down.
    pub fn direction_of(&self, relative: DVec3) -> DVec3 {
        let (sin, cos) = (self.yaw as f64).sin_cos();
        let forward = DVec3::new(sin, 0.0, -cos);
        let right = DVec3::new(cos, 0.0, sin);
        (right * relative.x + DVec3::Y * relative.y + forward * relative.z).normalize_or_zero()
    }

    /// The end of the fishing rod that we hold.
    pub fn rod_tip(&self) -> DVec3 {
        let tip = self
            .eyes_matrix()
            .transform_point3(Vec3::new(0.57, 0.05, -1.1));
        self.chunk_corner() + tip.as_dvec3()
    }

    /// What the center of the screen points at. Length 1.
    pub fn look(&self) -> Vec3 {
        Vec3::new(
            self.yaw.sin() * self.pitch.cos(),
            self.pitch.sin(),
            -self.yaw.cos() * self.pitch.cos(),
        )
    }

    /// The corner of the chunk the camera is in. The graphics card counts from
    /// there, to only see small numbers.
    pub fn chunk_corner(&self) -> DVec3 {
        let size = world::CHUNK_SIZE as f64;
        (self.position / size).floor() * size
    }

    /// From positions relative to our eyes (x = right, y = up, z = backward) to
    /// positions relative to `chunk_corner`.
    pub fn eyes_matrix(&self) -> Mat4 {
        Mat4::from_translation((self.position - self.chunk_corner()).as_vec3())
            * Mat4::from_rotation_y(-self.yaw)
            * Mat4::from_rotation_x(self.pitch)
    }

    /// World to screen, for an object placed at `origin` in the world.
    /// The subtraction happens in f64, so the GPU only sees small numbers.
    pub fn matrix_for(&self, origin: DVec3, aspect: f32) -> Mat4 {
        perspective_infinite_reverse(self.fov_degrees.to_radians(), aspect, NEAR)
            * look_to_mat4(Vec3::ZERO, self.look(), Vec3::Y)
            * Mat4::from_translation((origin - self.position).as_vec3())
    }

    /// Where it is on the screen, from -1 to 1, up being positive. None behind us.
    pub fn on_screen(&self, place: DVec3, aspect: f32) -> Option<Vec2> {
        let corner = self.matrix_for(place, aspect).w_axis;
        (corner.w > 0.0).then(|| corner.truncate().truncate() / corner.w)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turning_right_then_going_forward_goes_along_x() {
        let mut camera = Camera::new(DVec3::ZERO);
        camera.turn(std::f32::consts::FRAC_PI_2, 1.0);
        assert!(camera.direction_of(DVec3::Z).distance(DVec3::X) < 1e-6);
    }

    #[test]
    fn what_is_seen_has_a_place_on_the_screen() {
        let camera = Camera::new(DVec3::new(7.0, 40.0, -3.0));
        let at = |offset| camera.on_screen(camera.position + offset, 1.5);
        assert!(at(DVec3::NEG_Z * 5.0).unwrap().length() < 1e-5);
        let up_right = at(DVec3::new(1.0, 1.0, -5.0)).unwrap();
        assert!(up_right.x > 0.0 && up_right.y > up_right.x);
        assert_eq!(at(DVec3::Z * 5.0), None);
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
