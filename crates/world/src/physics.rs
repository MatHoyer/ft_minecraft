use glam::{DVec3, IVec3};

use crate::{
    Block, World,
    shapes::{enter, shown_parts},
};

const GRAVITY: f64 = 30.0;
/// High enough to climb one block, not two.
const JUMP_SPEED: f64 = 8.6;
/// How fast those with `Effect::SlowFalling` fall.
const FLOAT_SPEED: f64 = 2.5;
/// Added by each level of `Effect::JumpBoost`.
const SPRING: f64 = 2.0;
const MAX_FALL_SPEED: f64 = 50.0;
const SWIM_SPEED: f64 = 3.0;
const SINK_SPEED: f64 = 0.7;
/// Of what water carries away.
const CURRENT_SPEED: f64 = 1.4;
const LAVA_SLOWDOWN: f64 = 0.35;
/// Of soul sand.
const SAND_SLOWDOWN: f64 = 0.5;
/// Of boats, in blocks per second.
const ROW_SPEED: f64 = 8.0;
/// Of boats too: ice is the fastest road.
const ICE_SPEED: f64 = 12.0;
const DRAG_SPEED: f64 = 1.2;
/// How deep the bottom of a boat is.
const DRAFT: f64 = 0.12;
/// Water slows walking down.
const WATER_SLOWDOWN: f64 = 0.7;
/// Of webs.
const WEB_SLOWDOWN: f64 = 0.2;
const BUSH_SLOWDOWN: f64 = 0.4;
const WEB_SPEED: f64 = 1.0;
/// Bigger moves are cut into pieces, or they would jump over walls.
const MAX_STEP: f64 = 0.4;
const CLIMB_SPEED: f64 = 2.8;
/// Up a slab, without jumping.
const STEP_HEIGHT: f64 = 0.6;
/// Keeps bodies from exactly touching blocks, where rounding decides.
const GAP: f64 = 1e-4;

/// Something that moves, falls and bumps into blocks.
#[derive(Clone, Copy, Debug)]
pub struct Body {
    /// Between the feet.
    pub position: DVec3,
    pub velocity: DVec3,
    pub half_width: f64,
    pub height: f64,
    pub on_ground: bool,
    pub in_water: bool,
    pub in_lava: bool,
    pub on_ladder: bool,
    pub in_web: bool,
    pub in_bush: bool,
    /// Walked into a wall during the last move.
    pub blocked: bool,
}

/// What a body tries to do.
#[derive(Clone, Copy, Debug, Default)]
pub struct Motion {
    /// Blocks per second. y only matters when flying.
    pub walk: DVec3,
    /// Or swim up.
    pub jump: bool,
    pub dive: bool,
    pub fly: bool,
    /// Where they look, with their wings open.
    pub glide: Option<DVec3>,
    /// Blocks per second, up. 0 to fall like everyone.
    pub lift: f64,
    /// The level of `Effect::JumpBoost`.
    pub spring: u8,
    /// With `Effect::SlowFalling`.
    pub floats: bool,
    /// Pushed by a rocket. Only when gliding.
    pub boost: bool,
    /// Not held by webs.
    pub weaves: bool,
}

impl Body {
    pub fn new(position: DVec3, half_width: f64, height: f64) -> Self {
        Self {
            position,
            velocity: DVec3::ZERO,
            half_width,
            height,
            on_ground: false,
            in_water: false,
            in_lava: false,
            on_ladder: false,
            in_web: false,
            in_bush: false,
            blocked: false,
        }
    }

    /// Finds which liquid it is in.
    pub fn soak(&mut self, world: &World) -> IVec3 {
        let middle = (self.position + DVec3::Y * self.height * 0.4)
            .floor()
            .as_ivec3();
        let block = world.block(middle);
        self.in_water = block.is_water();
        self.in_lava = block.is_lava();
        let feet = (self.position + DVec3::Y * 0.1).floor().as_ivec3();
        let ladder = match world.block(feet) {
            // The way out at the top of a ladder.
            hatch if hatch.is_open_trapdoor() => world.block(feet - IVec3::Y),
            block => block,
        };
        self.on_ladder = ladder.base() == Block::Ladder;
        self.in_bush = world.block(feet).has_thorns();
        self.in_web = [block, world.block(feet)].contains(&Block::Cobweb);
        middle
    }

    fn is_on_ice(&self, world: &World) -> bool {
        let ground = (self.position - DVec3::Y * 0.1).floor().as_ivec3();
        matches!(world.block(ground), Block::Ice | Block::PackedIce)
    }

    pub fn step(&mut self, world: &World, motion: Motion, seconds: f64) {
        let middle = self.soak(world);
        let in_liquid = self.in_water || self.in_lava;
        let before_all = self.velocity;
        let mut motion = motion;
        if self.in_water && !motion.fly {
            motion.walk =
                motion.walk * WATER_SLOWDOWN + crate::current(world, middle) * CURRENT_SPEED;
        } else if self.in_lava && !motion.fly {
            motion.walk *= LAVA_SLOWDOWN;
        } else if self.on_ground {
            let ground = (self.position - DVec3::Y * 0.1).floor().as_ivec3();
            if matches!(world.block(ground), Block::SoulSand | Block::HoneyBlock) {
                motion.walk *= SAND_SLOWDOWN;
            }
        }

        let in_web = self.in_web && !motion.fly && !motion.weaves;
        if in_web {
            motion.walk *= WEB_SLOWDOWN;
            motion.glide = None;
        }

        if self.in_bush && !motion.fly {
            motion.walk *= BUSH_SLOWDOWN;
        }

        // Quickly reach the wanted speed, but let knockback be felt.
        // In the air there is less to push on: jumps keep their speed.
        let hold = if self.on_ground && !motion.fly && self.is_on_ice(world) {
            2.5
        } else if self.on_ground || in_liquid || motion.fly {
            12.0
        } else {
            5.0
        };
        let grip = 1.0 - (-hold * seconds).exp();
        self.velocity.x += (motion.walk.x - self.velocity.x) * grip;
        self.velocity.z += (motion.walk.z - self.velocity.z) * grip;

        let mut travel_y = None;
        if motion.fly {
            self.velocity.y += (motion.walk.y - self.velocity.y) * grip;
        } else if motion.lift > 0.0 {
            self.velocity.y += (motion.lift - self.velocity.y) * (1.0 - (-4.5 * seconds).exp());
        } else if in_liquid {
            let wanted = match (motion.jump, motion.dive) {
                // Climb out of the water onto the shore.
                (true, _) if self.blocked => JUMP_SPEED * 0.7,
                (true, _) => SWIM_SPEED,
                (_, true) => -SWIM_SPEED,
                _ => -SINK_SPEED,
            };
            self.velocity.y += (wanted - self.velocity.y) * (1.0 - (-6.0 * seconds).exp());
        } else {
            if motion.jump && self.on_ground {
                self.velocity.y = JUMP_SPEED + SPRING * motion.spring as f64;
            }
            if self.on_ladder {
                let weight = GRAVITY * seconds;
                self.velocity.y = match (motion.jump || self.blocked, motion.dive) {
                    (true, _) => CLIMB_SPEED + weight,
                    // Holding on.
                    (_, true) => weight,
                    _ => self.velocity.y.max(weight - CLIMB_SPEED),
                };
            }
            let before = self.velocity.y;
            let fastest = if motion.floats {
                FLOAT_SPEED
            } else {
                MAX_FALL_SPEED
            };
            self.velocity.y = (before - GRAVITY * seconds).max(-fastest);
            // The average speed, or slow computers would jump lower.
            travel_y = Some((before + self.velocity.y) / 2.0 * seconds);
        }

        if let Some(look) = motion.glide {
            self.velocity = glide(before_all, look, motion.boost, seconds);
            travel_y = None;
        }
        if in_web {
            self.velocity.y = self.velocity.y.clamp(-WEB_SPEED, WEB_SPEED);
            travel_y = None;
        }
        let mut travel = self.velocity * seconds;
        travel.y = travel_y.unwrap_or(travel.y);
        self.travel(world, travel);
    }

    /// Moves a boat, `push` being from 0 to 1 long.
    pub fn float(&mut self, world: &World, push: DVec3, seconds: f64) {
        let here = self.position.floor().as_ivec3();
        let water = world.block(here);
        let above = world.block(here + IVec3::Y);
        self.in_water = water.is_water();
        self.in_lava = false;
        let (wanted, hold) = if self.in_water {
            let surface = match above.is_water() {
                true => 2.0,
                false => water.fullness() as f64,
            };
            let left = here.y as f64 + surface - DRAFT - self.position.y;
            let rise = (left * 8.0).clamp(-2.0, 4.0);
            self.velocity.y += (rise - self.velocity.y) * (1.0 - (-10.0 * seconds).exp());
            let current = crate::current(world, here) * CURRENT_SPEED;
            (push * ROW_SPEED + current, 1.2)
        } else {
            self.velocity.y = (self.velocity.y - GRAVITY * seconds).max(-MAX_FALL_SPEED);
            match self.on_ground {
                true if self.is_on_ice(world) => (push * ICE_SPEED, 0.8),
                true => (push * DRAG_SPEED, 6.0),
                false => (self.velocity, 0.0),
            }
        };
        let grip = 1.0 - (-hold * seconds).exp();
        self.velocity.x += (wanted.x - self.velocity.x) * grip;
        self.velocity.z += (wanted.z - self.velocity.z) * grip;
        self.travel(world, self.velocity * seconds);
    }

    /// Goes there, up to the first walls.
    fn travel(&mut self, world: &World, travel: DVec3) {
        let pieces = (travel.abs().max_element() / MAX_STEP).ceil().max(1.0);
        self.on_ground = false;
        self.blocked = false;
        for _ in 0..pieces as u32 {
            for axis in [1, 0, 2] {
                self.slide(world, axis, travel[axis] / pieces);
            }
        }
    }

    /// Moves along one axis, up to the first wall.
    fn slide(&mut self, world: &World, axis: usize, distance: f64) {
        if self.velocity[axis] == 0.0 {
            return;
        }
        let mut target = self.position;
        target[axis] += distance;
        let (below, above) = self.extent(axis);
        let mut top = None::<f64>;
        // What we are already stuck in must not stop us from leaving it.
        self.touched_walls(world, target, |min, max| {
            if self.is_in(self.position, min, max) {
                return;
            }
            target[axis] = if distance > 0.0 {
                target[axis].min(min[axis] - above - GAP)
            } else {
                target[axis].max(max[axis] + below + GAP)
            };
            top = Some(top.unwrap_or(max.y).max(max.y));
        });
        if let Some(top) = top {
            if axis != 1 && self.on_ground && self.climbs(world, axis, distance, top) {
                return;
            }
            self.velocity[axis] = 0.0;
            if axis == 1 {
                self.on_ground = distance < 0.0;
            } else {
                self.blocked = true;
            }
        }
        self.position = target;
    }

    /// Walks up something low. Returns whether it did.
    fn climbs(&mut self, world: &World, axis: usize, distance: f64, top: f64) -> bool {
        let mut target = self.position.with_y(top + GAP);
        if !(0.0..=STEP_HEIGHT).contains(&(top - self.position.y)) {
            return false;
        }
        target[axis] += distance;
        let mut is_free = true;
        self.touched_walls(world, target, |_, _| is_free = false);
        if is_free {
            self.position = target;
        }
        is_free
    }

    fn is_in(&self, position: DVec3, min: DVec3, max: DVec3) -> bool {
        let side = DVec3::new(self.half_width, 0.0, self.half_width);
        (position - side).cmplt(max).all()
            && (position + side + DVec3::Y * self.height).cmpgt(min).all()
    }

    fn touched_walls(&self, world: &World, position: DVec3, mut each: impl FnMut(DVec3, DVec3)) {
        // Fences are higher than their block.
        let lower = position - DVec3::Y * 0.5;
        let low = lower.y.floor() as i32;
        let below = self
            .touched_blocks(lower)
            .filter(|block| block.y == low && low < position.y.floor() as i32);
        for block in self.touched_blocks(position).chain(below) {
            world.walls(block, |min, max| {
                if self.is_in(position, min, max) {
                    each(min, max);
                }
            });
        }
    }

    /// Distance from the position to each side of the body.
    fn extent(&self, axis: usize) -> (f64, f64) {
        if axis == 1 {
            (0.0, self.height)
        } else {
            (self.half_width, self.half_width)
        }
    }

    fn corners(&self, position: DVec3) -> (IVec3, IVec3) {
        let side = DVec3::new(self.half_width, 0.0, self.half_width);
        (
            (position - side).floor().as_ivec3(),
            (position + side + DVec3::Y * self.height)
                .floor()
                .as_ivec3(),
        )
    }

    fn touched_blocks(&self, position: DVec3) -> impl Iterator<Item = IVec3> + use<> {
        let (min, max) = self.corners(position);
        (min.y..=max.y).flat_map(move |y| {
            (min.z..=max.z).flat_map(move |z| (min.x..=max.x).map(move |x| IVec3::new(x, y, z)))
        })
    }

    /// How far a line goes before it enters this body. `direction` has length 1.
    pub fn enter(&self, start: DVec3, direction: DVec3) -> Option<f64> {
        let per_block = direction.recip();
        let side = DVec3::new(self.half_width, 0.0, self.half_width);
        let near = (self.position - side - start) * per_block;
        let far = (self.position + side + DVec3::Y * self.height - start) * per_block;
        let enter = near.min(far).max_element().max(0.0);
        let leave = near.max(far).min_element();
        (enter <= leave).then_some(enter)
    }

    pub fn touches(&self, position: DVec3, block: IVec3) -> bool {
        let (min, max) = self.corners(position);
        block.cmpge(min).all() && block.cmple(max).all()
    }
}

/// The new speed of someone with open wings. The numbers are those of Minecraft,
/// which counts in blocks per tick.
fn glide(velocity: DVec3, look: DVec3, boost: bool, seconds: f64) -> DVec3 {
    const TICKS: f64 = 20.0;
    let ticks = seconds * TICKS;
    let mut speed = velocity / TICKS;
    let flat = look.with_y(0.0);
    let ahead = flat.normalize_or_zero();
    let lift = flat.length_squared();
    let along = speed.with_y(0.0).length();
    speed.y += 0.08 * (0.75 * lift - 1.0) * ticks;
    // Falling pushes forward.
    if speed.y < 0.0 {
        let push = speed.y * -0.1 * lift * ticks;
        speed += ahead * push + DVec3::Y * push;
    }
    // Looking up trades speed for height.
    if look.y > 0.0 {
        let push = along * look.y * 0.04 * ticks;
        speed += DVec3::Y * push * 3.2 - ahead * push;
    }
    // Turns toward where we look.
    let turn = (0.1 * ticks).min(1.0);
    speed.x += (ahead.x * along - speed.x) * turn;
    speed.z += (ahead.z * along - speed.z) * turn;
    if boost {
        speed += (look * 0.1 + (look * 1.5 - speed) * 0.5) * ticks.min(1.0);
    }
    speed *= DVec3::new(0.99, 0.98, 0.99).map(|kept| kept.powf(ticks));
    (speed * TICKS).clamp_length_max(MAX_FALL_SPEED)
}

/// What a ray hits first.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    pub block: IVec3,
    /// The empty place in front of the face that was hit.
    pub before: IVec3,
    pub distance: f64,
}

impl World {
    /// Unloaded places are solid, so that nothing falls out of the world, and so
    /// is everything past the edge: an invisible wall.
    pub fn is_solid(&self, position: IVec3) -> bool {
        let realm = crate::Realm::at(position.x);
        !realm.contains(position)
            || match position.y {
                // The End floats in the void.
                ..0 => realm != crate::Realm::End,
                crate::WORLD_HEIGHT.. => false,
                _ => self
                    .chunk(crate::split(position).0)
                    .is_none_or(|chunk| chunk.get(crate::split(position).1).is_solid()),
            }
    }

    /// The first breakable block along a line. `direction` has length 1.
    pub fn raycast(&self, start: DVec3, direction: DVec3, max_distance: f64) -> Option<Hit> {
        self.trace(start, direction, max_distance, Block::is_breakable)
    }

    /// The first block along a line that stops it.
    pub fn trace(
        &self,
        start: DVec3,
        direction: DVec3,
        max_distance: f64,
        stops: impl Fn(Block) -> bool,
    ) -> Option<Hit> {
        let mut block = start.floor().as_ivec3();
        let step = direction.signum().as_ivec3();
        let per_block = direction.recip().abs();
        // Distance along the ray to the next block border, on each axis.
        let mut next = DVec3::from_array(std::array::from_fn(|i| {
            let inside = start[i] - block[i] as f64;
            let left = if step[i] > 0 { 1.0 - inside } else { inside };
            if direction[i] == 0.0 {
                f64::INFINITY
            } else {
                left * per_block[i]
            }
        }));
        let mut before = block;
        let mut distance = 0.0;
        while distance <= max_distance {
            let kind = self.block(block);
            if stops(kind) && block.y >= 0 && (kind.is_shaped() || kind.is_rail()) {
                // The line may go through its empty side.
                let parts = shown_parts(kind, |side| self.block(block + side));
                let hit = parts
                    .into_iter()
                    .filter_map(|part| enter(part.corners(block), start, direction))
                    .min_by(|a, b| a.0.total_cmp(&b.0));
                if let Some((distance, side)) = hit {
                    return (distance <= max_distance).then_some(Hit {
                        block,
                        before: block + side,
                        distance,
                    });
                }
            } else if stops(kind) && block.y >= 0 {
                return Some(Hit {
                    block,
                    before,
                    distance,
                });
            }
            let axis = next.min_position();
            before = block;
            distance = next[axis];
            block[axis] += step[axis];
            next[axis] += per_block[axis];
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Chunk;
    use glam::IVec2;
    use std::sync::Arc;

    /// Flat ground whose top is at y = 10.
    fn flat_world() -> World {
        let mut world = World::default();
        let air = std::array::from_fn(|_| Arc::new(Chunk::filled(Block::Air)));
        world.columns.insert(IVec2::ZERO, air);
        for i in 0..32 * 32 {
            world.set_block(IVec3::new(i % 32, 9, i / 32), Block::Stone);
        }
        world
    }

    fn simulate(body: &mut Body, world: &World, motion: Motion, seconds: f64) {
        for _ in 0..(seconds * 60.0) as u32 {
            body.step(world, motion, 1.0 / 60.0);
        }
    }

    fn walk(x: f64) -> Motion {
        Motion {
            walk: DVec3::X * x,
            ..Default::default()
        }
    }

    #[test]
    fn boats_float_are_rowed_and_stop_at_the_shore() {
        let mut world = flat_world();
        for i in 0..24 * 32 {
            for y in [7, 8, 9] {
                world.set_block(IVec3::new(i % 24, y, i / 24), Block::Water);
            }
        }
        for per_second in [20.0, 60.0] {
            // Dropped from above, and from under water.
            for y in [14.0, 7.2] {
                let mut boat = Body::new(DVec3::new(3.0, y, 16.0), 0.69, 0.56);
                for _ in 0..(4.0 * per_second) as u32 {
                    boat.float(&world, DVec3::ZERO, 1.0 / per_second);
                }
                assert!((boat.position.y - 9.76).abs() < 0.02, "{}", boat.position);
                for _ in 0..(2.0 * per_second) as u32 {
                    boat.float(&world, DVec3::X, 1.0 / per_second);
                }
                let far = boat.position.x - 3.0;
                assert!((7.0..14.0).contains(&far), "{far}");
                for _ in 0..(6.0 * per_second) as u32 {
                    boat.float(&world, DVec3::X, 1.0 / per_second);
                }
                assert!((boat.position.x - 23.31).abs() < 0.01, "{}", boat.position);
            }
        }
        // Hard to move on the ground.
        let mut boat = Body::new(DVec3::new(26.0, 10.0, 16.0), 0.69, 0.56);
        for _ in 0..60 {
            boat.float(&world, DVec3::Z, 1.0 / 60.0);
        }
        assert!((16.3..17.3).contains(&boat.position.z), "{}", boat.position);
    }

    #[test]
    fn wings_carry_far_and_rockets_lift() {
        let fly = |pitch: f64, boost: bool, frames: u32, per_second: f64| {
            let mut velocity = DVec3::new(4.0, -2.0, 0.0);
            let mut travel = DVec3::ZERO;
            let look = DVec3::new(pitch.cos(), pitch.sin(), 0.0);
            for _ in 0..frames {
                velocity = glide(velocity, look, boost, 1.0 / per_second);
                travel += velocity / per_second;
            }
            (travel, velocity)
        };
        let (travel, velocity) = fly(-0.05, false, 60 * 20, 60.0);
        let ratio = travel.x / -travel.y;
        assert!(
            (6.0..14.0).contains(&ratio),
            "{ratio} blocks for each one down"
        );
        assert!(velocity.x > 5.0 && velocity.y < 0.0, "{velocity}");
        // The same on slow computers.
        let (slow, _) = fly(-0.05, false, 20 * 20, 20.0);
        assert!(
            slow.distance(travel) < travel.length() * 0.1,
            "{slow} {travel}"
        );
        let (travel, velocity) = fly(0.6, true, 60, 60.0);
        assert!(travel.y > 8.0 && velocity.length() > 25.0, "{travel}");
        let (_, velocity) = fly(-1.5, false, 60 * 20, 60.0);
        assert!(velocity.length() <= MAX_FALL_SPEED + 0.01);
    }

    #[test]
    fn falls_then_walks_at_the_asked_speed_until_a_wall() {
        let mut world = flat_world();
        for y in 10..12 {
            world.set_block(IVec3::new(20, y, 5), Block::Stone);
        }
        let mut body = Body::new(DVec3::new(5.5, 15.0, 5.5), 0.3, 1.8);
        simulate(&mut body, &world, Motion::default(), 2.0);
        assert!(body.on_ground && (body.position.y - 10.0).abs() < 0.01);
        simulate(&mut body, &world, walk(1.0), 5.0);
        assert!((body.position.x - 10.5).abs() < 0.2, "{}", body.position);
        simulate(&mut body, &world, walk(4.0), 5.0);
        assert!((body.position.x - 19.7).abs() < 0.01 && body.blocked);
    }

    #[test]
    fn fast_and_slow_computers_never_cross_walls() {
        let world = flat_world();
        for seconds in [0.001, 0.02, 0.1] {
            let mut body = Body::new(DVec3::new(5.5, 200.0, 5.5), 0.3, 1.8);
            for _ in 0..(20.0 / seconds) as u32 {
                body.step(&world, Motion::default(), seconds);
            }
            assert!((body.position.y - 10.0).abs() < 0.01, "{}", body.position);
        }
    }

    #[test]
    fn ice_is_slippery_and_boats_like_it() {
        let slide = |ground| {
            let mut world = flat_world();
            for i in 0..32 * 32 {
                world.set_block(IVec3::new(i % 32, 9, i / 32), ground);
            }
            let mut body = Body::new(DVec3::new(2.5, 10.0, 5.5), 0.3, 1.8);
            simulate(&mut body, &world, walk(4.0), 2.0);
            let before = body.position.x;
            simulate(&mut body, &world, Motion::default(), 2.0);
            let mut boat = Body::new(DVec3::new(2.5, 10.0, 5.5), 0.7, 0.6);
            for _ in 0..60 {
                boat.float(&world, DVec3::X, 1.0 / 60.0);
            }
            (body.position.x - before, boat.position.x - 2.5)
        };
        let ([stone, ice], [on_stone, on_ice]) = {
            let (a, b) = (slide(Block::Stone), slide(Block::PackedIce));
            ([a.0, b.0], [a.1, b.1])
        };
        assert!(stone < 0.5 && ice > 1.0, "{stone} {ice}");
        assert!(on_ice > on_stone * 2.0, "{on_stone} {on_ice}");
    }

    #[test]
    fn jumps_one_block_but_not_two() {
        let mut world = flat_world();
        world.set_block(IVec3::new(8, 10, 5), Block::Stone);
        let jump = Motion {
            jump: true,
            ..walk(1.0)
        };
        let mut body = Body::new(DVec3::new(7.0, 10.1, 5.5), 0.3, 1.8);
        simulate(&mut body, &world, jump, 1.5);
        assert!(body.position.x > 8.0, "{}", body.position);

        world.set_block(IVec3::new(8, 11, 5), Block::Stone);
        let mut body = Body::new(DVec3::new(7.0, 10.1, 5.5), 0.3, 1.8);
        simulate(&mut body, &world, jump, 5.0);
        assert!(body.position.x < 8.0, "{}", body.position);
    }

    #[test]
    fn jumps_as_high_on_slow_computers() {
        let world = flat_world();
        for seconds in [0.005, 0.05, 0.1] {
            let mut body = Body::new(DVec3::new(5.5, 10.0, 5.5), 0.3, 1.8);
            body.step(&world, Motion::default(), seconds);
            let mut top: f64 = 0.0;
            for _ in 0..(1.0 / seconds) as u32 {
                let jump = Motion {
                    jump: true,
                    ..Default::default()
                };
                body.step(&world, jump, seconds);
                top = top.max(body.position.y - 10.0);
            }
            assert!((1.15..1.3).contains(&top), "{top} at {seconds}");
        }
    }

    #[test]
    fn swims_up_and_dives() {
        let mut world = flat_world();
        for i in 0..32 * 32 * 10 {
            world.set_block(IVec3::new(i % 32, 10 + i / 1024, i / 32 % 32), Block::Water);
        }
        let mut body = Body::new(DVec3::new(5.5, 12.0, 5.5), 0.3, 1.8);
        simulate(
            &mut body,
            &world,
            Motion {
                jump: true,
                ..walk(0.0)
            },
            6.0,
        );
        assert!(body.position.y > 18.5, "{}", body.position);
        simulate(
            &mut body,
            &world,
            Motion {
                dive: true,
                ..walk(0.0)
            },
            6.0,
        );
        assert!(body.position.y < 10.1, "{}", body.position);
    }

    #[test]
    fn leaves_the_world_neither_down_nor_sideways() {
        let world = flat_world();
        let mut body = Body::new(DVec3::new(5.5, 12.0, 5.5), 0.3, 1.8);
        let fly = Motion {
            fly: true,
            ..walk(-40.0)
        };
        simulate(&mut body, &world, fly, 3.0);
        assert!((body.position.x - 0.3).abs() < 0.01, "{}", body.position);
    }

    #[test]
    fn stairs_are_walked_up_and_fences_are_not_jumped() {
        let mut world = flat_world();
        world.set_block(IVec3::new(8, 10, 5), Block::PlankSlab);
        world.set_block(IVec3::new(9, 10, 5), Block::PlankStairs.facing_to(IVec3::X));
        world.set_block(IVec3::new(10, 11, 5), Block::StoneSlab);
        world.set_block(IVec3::new(10, 10, 5), Block::Stone);
        let mut body = Body::new(DVec3::new(6.5, 10.1, 5.5), 0.3, 1.8);
        simulate(&mut body, &world, walk(3.0), 1.2);
        assert!((body.position.y - 11.5).abs() < 0.01, "{}", body.position);
        assert!(body.on_ground && !body.blocked);

        for z in 14..18 {
            world.set_block(IVec3::new(8, 10, z), Block::Fence);
            world.set_block(IVec3::new(4, 10, z), Block::StoneBrickWall);
        }
        let jump = Motion {
            jump: true,
            ..walk(4.0)
        };
        for z in [15.0, 15.5, 16.2] {
            let mut body = Body::new(DVec3::new(6.5, 10.1, z), 0.3, 1.8);
            simulate(&mut body, &world, jump, 4.0);
            let x = body.position.x;
            assert!((x - (8.375 - 0.3)).abs() < 0.01, "{x} at {z}");
        }
        let mut body = Body::new(DVec3::new(2.5, 10.1, 15.5), 0.3, 1.8);
        simulate(&mut body, &world, jump, 4.0);
        let x = body.position.x;
        assert!((x - (4.3125 - 0.3)).abs() < 0.01, "{x} at a wall");
        // From above, we stand on it.
        let mut body = Body::new(DVec3::new(8.5, 14.0, 15.5), 0.3, 1.8);
        simulate(&mut body, &world, walk(0.0), 2.0);
        assert!((body.position.y - 11.5).abs() < 0.01, "{}", body.position);
    }

    #[test]
    fn webs_hold_all_but_spiders() {
        let mut world = flat_world();
        for y in 1..9 {
            world.set_block(IVec3::new(4, y, 4), Block::Cobweb);
        }
        let fall = |weaves: bool| {
            let mut body = Body::new(DVec3::new(4.5, 7.0, 4.5), 0.3, 1.8);
            let motion = Motion {
                weaves,
                ..Default::default()
            };
            (0..60).for_each(|_| body.step(&world, motion, 1.0 / 60.0));
            7.0 - body.position.y
        };
        assert!((0.5..1.2).contains(&fall(false)), "{}", fall(false));
        assert!(fall(true) > 4.0, "{}", fall(true));
    }

    #[test]
    fn ladders_are_climbed_and_slow_the_fall() {
        let mut world = flat_world();
        for y in 10..16 {
            world.set_block(IVec3::new(9, y, 5), Block::Stone);
            let ladder = Block::Ladder.facing_to(IVec3::NEG_X);
            world.set_block(IVec3::new(8, y, 5), ladder);
        }
        for x in 10..20 {
            world.set_block(IVec3::new(x, 15, 5), Block::Stone);
        }
        let mut body = Body::new(DVec3::new(8.0, 10.1, 5.5), 0.3, 1.8);
        simulate(&mut body, &world, walk(2.0), 4.0);
        assert!(
            body.position.y > 15.9 && body.position.x > 9.0,
            "{}",
            body.position
        );
        let mut body = Body::new(DVec3::new(8.5, 15.0, 5.5), 0.3, 1.8);
        simulate(&mut body, &world, walk(0.0), 1.0);
        assert!((11.8..12.6).contains(&body.position.y), "{}", body.position);
    }

    #[test]
    fn rays_go_over_slabs() {
        let mut world = flat_world();
        let slab = IVec3::new(8, 10, 5);
        world.set_block(slab, Block::StoneSlab);
        world.set_block(slab + IVec3::X, Block::Stone);
        let hit = |y| {
            world
                .raycast(DVec3::new(6.5, y, 5.5), DVec3::X, 5.0)
                .unwrap()
        };
        assert_eq!((hit(10.2).block, hit(10.2).distance), (slab, 1.5));
        assert_eq!(hit(10.7).block, slab + IVec3::X);
        assert_eq!(hit(10.7).before, slab);
        let down = world
            .raycast(DVec3::new(8.5, 12.0, 5.5), DVec3::NEG_Y, 5.0)
            .unwrap();
        assert_eq!((down.before, down.distance), (slab + IVec3::Y, 1.5));
    }

    #[test]
    fn rays_find_the_block_and_the_place_in_front() {
        let world = flat_world();
        let start = DVec3::new(5.5, 12.0, 5.5);
        let hit = world.raycast(start, DVec3::NEG_Y, 5.0).unwrap();
        assert_eq!(hit.block, IVec3::new(5, 9, 5));
        assert_eq!(hit.before, IVec3::new(5, 10, 5));
        assert_eq!(hit.distance, 2.0);
        assert_eq!(world.raycast(start, DVec3::NEG_Y, 1.5), None);
        assert_eq!(world.raycast(start, DVec3::Y, 50.0), None);
        let slanted = DVec3::new(1.0, -1.0, 0.0).normalize();
        assert_eq!(world.raycast(start, slanted, 5.0).unwrap().before.y, 10);
    }
}
