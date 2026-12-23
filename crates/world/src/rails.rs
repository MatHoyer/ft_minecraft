//! Rails: which way they go, and how minecarts roll on them.

use glam::{DVec3, IVec3};

use crate::{Block, FACINGS, World};

/// How far power goes along powered rails.
const REACH: usize = 8;
/// Above the ground.
const HEIGHT: f64 = 1.0 / 16.0;
/// Of minecarts, in blocks per second.
const FASTEST: f64 = 8.0;
/// What someone inside can do without any power.
const NUDGED: f64 = 2.5;
/// Along the slope.
const GRAVITY: f64 = 5.0;
const POWER: f64 = 14.0;
/// What each second does to the speed: empty ones stop soon.
const FRICTION: f64 = 0.06;
const FRICTION_WHEN_EMPTY: f64 = 0.8;
const BRAKES: f64 = 12.0;

impl Block {
    pub fn is_rail(self) -> bool {
        self as u16 >= Self::Rail as u16
            && matches!(
                self.base(),
                Self::Rail | Self::PoweredRail | Self::DetectorRail
            )
    }

    /// The two sides it joins. One above goes up to the next block.
    pub fn rail_ends(self) -> Option<[IVec3; 2]> {
        use Block::*;
        let facing = self.facing();
        Some(match self.flat() {
            Rail | PoweredRail | OnPoweredRail | DetectorRail | OnDetectorRail => {
                [IVec3::Z, IVec3::NEG_Z]
            }
            RailEast | PoweredRailEast | OnPoweredRailEast | DetectorRailEast
            | OnDetectorRailEast => [IVec3::X, IVec3::NEG_X],
            RailUp | PoweredRailUp | OnPoweredRailUp | DetectorRailUp | OnDetectorRailUp => {
                [facing + IVec3::Y, -facing]
            }
            RailCurve => [facing, FACINGS[(self.turn()? + 1) % 4]],
            _ => return None,
        })
    }

    /// The same rail, joining these sides.
    fn joining(self, ends: [IVec3; 2]) -> Self {
        let [along_z, along_x, slope] = match self.base() {
            Self::PoweredRail => [
                Self::PoweredRail,
                Self::PoweredRailEast,
                Self::PoweredRailUp,
            ],
            Self::DetectorRail => [
                Self::DetectorRail,
                Self::DetectorRailEast,
                Self::DetectorRailUp,
            ],
            _ => [Self::Rail, Self::RailEast, Self::RailUp],
        };
        let up = ends.into_iter().find(|end| end.y > 0);
        let sides = ends.map(flat);
        let shape = if let Some(up) = up {
            slope.facing_to(flat(up))
        } else if sides[0] == -sides[1] {
            if sides[0].x != 0 { along_x } else { along_z }
        } else {
            let turn = (0..4).find(|turn| {
                let curve = [FACINGS[*turn], FACINGS[(turn + 1) % 4]];
                curve.iter().all(|side| sides.contains(side))
            });
            Self::RailCurve.facing_to(FACINGS[turn.unwrap_or(0)])
        };
        shape.switched(self.is_on())
    }
}

fn flat(end: IVec3) -> IVec3 {
    end.with_y(0)
}

/// The rail on the other side of this end, if they meet, with its own end there.
fn next_rail(world: &World, rail: IVec3, end: IVec3) -> Option<(IVec3, IVec3)> {
    [rail + end, rail + end - IVec3::Y]
        .into_iter()
        .find_map(|next| {
            let ends = world.block(next).rail_ends()?;
            let meets =
                |other: &IVec3| flat(*other) == -flat(end) && next.y + other.y == rail.y + end.y;
            ends.into_iter().find(meets).map(|other| (next, other))
        })
}

/// The ends of a rail that join another one.
fn joined(world: &World, rail: IVec3) -> Vec<IVec3> {
    let ends = world.block(rail).rail_ends().into_iter().flatten();
    ends.filter(|end| next_rail(world, rail, *end).is_some())
        .collect()
}

/// How the rail there turns to join those around it. It keeps what it joins.
fn settled(world: &World, rail: IVec3) -> Block {
    let block = world.block(rail);
    let mut ends = joined(world, rail);
    let is_curved = block.base() == Block::Rail;
    let others = FACINGS.into_iter().filter_map(|side| {
        // On the same level, one step up, or one step down.
        let height = [0, 1, -1].into_iter().find(|height| {
            let other = rail + side + IVec3::Y * *height;
            let Some(its_ends) = world.block(other).rail_ends() else {
                return false;
            };
            let kept = joined(world, other);
            let can_turn = match kept[..] {
                [] => true,
                [one] => world.block(other).base() == Block::Rail || flat(one) == side,
                _ => false,
            };
            can_turn || its_ends.iter().any(|end| flat(*end) == -side)
        })?;
        Some(side + IVec3::Y * height.max(0))
    });
    let others: Vec<IVec3> = others.collect();
    // Straight if possible.
    for is_straight in [true, false] {
        for other in &others {
            let is_new = ends.iter().all(|end| flat(*end) != flat(*other));
            let fits = ends.first().is_none_or(|end| {
                let is_opposite = flat(*end) == -flat(*other);
                is_opposite || !is_straight && is_curved && end.y == 0 && other.y == 0
            });
            // The first one must leave room for a straight line.
            let has_opposite = others.iter().any(|end| flat(*end) == -flat(*other));
            let is_good_start = !ends.is_empty() || has_opposite || !is_straight;
            if ends.len() < 2 && is_new && fits && is_good_start {
                ends.push(*other);
            }
        }
    }
    match ends[..] {
        [] => block,
        [only] => block.joining([only, -flat(only)]),
        // It can't go up on both sides.
        [a, b, ..] if a.y > 0 && b.y > 0 => block.joining([a, flat(b)]),
        [a, b, ..] => block.joining([a, b]),
    }
}

/// Joins a new rail to those around. `side` is where whoever put it looks.
pub fn lay_rail(world: &mut World, rail: IVec3, side: IVec3) -> Vec<(IVec3, Block)> {
    let block = world.block(rail).joining([side, -side]);
    world.set_block(rail, block);
    let mut changes = vec![(rail, settled(world, rail))];
    world.set_block(rail, changes[0].1);
    for end in changes[0].1.rail_ends().into_iter().flatten() {
        for other in [rail + end, rail + end - IVec3::Y] {
            if world.block(other).is_rail() {
                let block = settled(world, other);
                world.set_block(other, block);
                changes.push((other, block));
            }
        }
    }
    changes
}

/// Whether a powered rail works: one close enough on the same line has power.
pub(crate) fn is_rail_powered(world: &World, rail: IVec3) -> bool {
    let ends = world.block(rail).rail_ends().into_iter().flatten();
    crate::is_powered(world, rail)
        || ends.into_iter().any(|end| {
            let (mut rail, mut end) = (rail, end);
            for _ in 0..REACH {
                let Some((next, back)) = next_rail(world, rail, end) else {
                    return false;
                };
                let block = world.block(next);
                if block.base() != Block::PoweredRail {
                    return false;
                }
                if crate::is_powered(world, next) {
                    return true;
                }
                (rail, end) = (next, other_end(block, back));
            }
            false
        })
}

fn other_end(rail: Block, end: IVec3) -> IVec3 {
    let ends = rail.rail_ends().unwrap_or_default();
    if ends[0] == end { ends[1] } else { ends[0] }
}

/// The direction of a rail, of length 1.
pub fn rail_line(world: &World, rail: IVec3) -> Option<DVec3> {
    let [from, to] = world.block(rail).rail_ends()?;
    Some((gate(rail, to) - gate(rail, from)).normalize())
}

/// Where minecarts go in and out of a rail.
fn gate(rail: IVec3, end: IVec3) -> DVec3 {
    let bottom = rail.as_dvec3() + DVec3::new(0.5, HEIGHT, 0.5);
    bottom + flat(end).as_dvec3() * 0.5 + DVec3::Y * end.y as f64
}

/// The rail that something at this place rolls on.
pub fn rail_under(world: &World, position: DVec3) -> Option<IVec3> {
    let place = position.floor().as_ivec3();
    [place, place - IVec3::Y]
        .into_iter()
        .find(|place| world.block(*place).is_rail())
}

/// Who is in a minecart.
#[derive(Clone, Copy)]
pub struct Rider {
    pub look: DVec3,
    /// Pushes forward.
    pub leans: bool,
}

/// Moves a minecart along its rails. Returns false when it isn't on any.
pub fn roll(
    world: &World,
    position: &mut DVec3,
    velocity: &mut DVec3,
    rider: Option<Rider>,
    seconds: f64,
) -> bool {
    let Some(mut rail) = rail_under(world, *position) else {
        return false;
    };
    let block = world.block(rail);
    let Some([from, to]) = block.rail_ends() else {
        return false;
    };
    let line = (gate(rail, to) - gate(rail, from)).normalize();
    let mut speed = velocity.dot(line);
    speed -= line.y * GRAVITY * seconds;
    let friction = match rider {
        Some(_) => FRICTION,
        None => FRICTION_WHEN_EMPTY,
    };
    speed *= (-friction * seconds).exp();
    let look = rider.map_or(0.0, |rider| rider.look.dot(line));
    if rider.is_some_and(|rider| rider.leans) && speed * look.signum() < NUDGED {
        speed += look * 4.0 * seconds;
    }
    if block.is_on() {
        let is_wall = |end: IVec3| world.block(rail + flat(end)).is_opaque() && end.y == 0;
        let way = match (is_wall(from), is_wall(to)) {
            _ if speed.abs() > 0.1 => speed.signum(),
            (true, false) => 1.0,
            (false, true) => -1.0,
            _ if look.abs() > 0.1 => look.signum(),
            _ => 0.0,
        };
        speed += way * POWER * seconds;
    } else if block.base() == Block::PoweredRail {
        speed *= (-BRAKES * seconds).exp();
        if speed.abs() < 0.5 {
            speed = 0.0;
        }
    }
    speed = speed.clamp(-FASTEST, FASTEST);
    if speed.abs() < 0.02 && line.y == 0.0 {
        speed = 0.0;
    }

    let along = (*position - gate(rail, from)).dot(line);
    let length = gate(rail, from).distance(gate(rail, to));
    let along = along.clamp(0.0, length);
    *position = gate(rail, from) + line * along;
    let mut way = line * speed.signum();
    let mut end = if speed < 0.0 { from } else { to };
    let mut left = speed.abs() * seconds;
    // Never more than a few rails at once.
    for _ in 0..8 {
        let next = next_rail(world, rail, end);
        let goal = gate(rail, end);
        let distance = goal.distance(*position);
        let is_stopped = next.is_none() && !world.block(rail + end).is_passable();
        if is_stopped && left > distance - 0.5 {
            // Its front touches the wall.
            *position += way * (distance - 0.5).max(0.0);
            speed = 0.0;
            break;
        }
        if left < distance {
            *position += way * left;
            break;
        }
        left -= distance;
        let Some((next, back)) = next else {
            // Out of the rails.
            *position = goal + way * (left + 0.02);
            break;
        };
        rail = next;
        end = other_end(world.block(rail), back);
        *position = goal;
        way = (gate(rail, end) - goal).normalize();
    }
    *velocity = way * speed.abs();
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Chunk, Column};
    use glam::IVec2;
    use std::sync::Arc;

    fn floor() -> World {
        let mut world = World::default();
        let mut column: Column = std::array::from_fn(|_| Arc::new(Chunk::filled(Block::Air)));
        column[0] = Arc::new(Chunk::filled(Block::Stone));
        world.columns.insert(IVec2::ZERO, column);
        world
    }

    fn at(x: i32, z: i32) -> IVec3 {
        IVec3::new(x, 32, z)
    }

    fn lay(world: &mut World, rail: IVec3, block: Block) {
        world.set_block(rail, block);
        lay_rail(world, rail, IVec3::Z);
    }

    #[test]
    fn every_shape_is_found_from_its_ends() {
        let rails = Block::ALL.into_iter().filter(|block| block.is_rail());
        let mut count = 0;
        for block in rails {
            let ends = block.rail_ends().unwrap();
            assert_eq!(block.joining(ends), block);
            assert_eq!(block.joining([ends[1], ends[0]]), block);
            assert!(!block.is_solid() && block.needs_floor() && !block.is_model());
            count += 1;
        }
        assert_eq!(count, 10 + 6 * 4);
    }

    #[test]
    fn rails_turn_to_join_and_climb() {
        let mut world = floor();
        lay(&mut world, at(5, 5), Block::Rail);
        assert_eq!(world.block(at(5, 5)), Block::Rail);
        lay(&mut world, at(6, 5), Block::Rail);
        assert_eq!(world.block(at(5, 5)), Block::RailEast, "it was alone");
        assert_eq!(world.block(at(6, 5)), Block::RailEast);
        lay(&mut world, at(6, 6), Block::Rail);
        let ends = world.block(at(6, 5)).rail_ends().unwrap();
        assert!(ends.contains(&IVec3::NEG_X) && ends.contains(&IVec3::Z));
        assert_eq!(world.block(at(6, 6)), Block::Rail);
        // A third one doesn't change what is joined.
        let before = world.block(at(6, 5));
        lay(&mut world, at(7, 5), Block::Rail);
        assert_eq!(world.block(at(6, 5)), before);
        // Up a step, whichever comes first.
        world.set_block(at(4, 5), Block::Stone);
        lay(&mut world, at(4, 5) + IVec3::Y, Block::Rail);
        assert_eq!(world.block(at(5, 5)), Block::RailUp.facing_to(IVec3::NEG_X));
        assert_eq!(world.block(at(4, 5) + IVec3::Y), Block::RailEast);
        // Powered ones never turn.
        lay(&mut world, at(10, 10), Block::PoweredRail);
        lay(&mut world, at(11, 10), Block::PoweredRail);
        lay(&mut world, at(11, 11), Block::Rail);
        assert_eq!(world.block(at(11, 10)), Block::PoweredRailEast);
    }

    fn ride(world: &World, start: DVec3, velocity: DVec3, seconds: f64) -> (DVec3, DVec3) {
        let (mut position, mut velocity) = (start, velocity);
        let rider = Rider {
            look: DVec3::X,
            leans: false,
        };
        for _ in 0..(seconds * 20.0) as usize {
            assert!(roll(world, &mut position, &mut velocity, Some(rider), 0.05));
        }
        (position, velocity)
    }

    #[test]
    fn carts_go_around_over_hills_and_stop_at_walls() {
        // A loop.
        let mut world = floor();
        let loop_of = (2..9).map(|x| at(x, 2)).chain((3..9).map(|z| at(8, z)));
        let back = (2..8).rev().map(|x| at(x, 8));
        let last = (3..8).rev().map(|z| at(2, z));
        for rail in loop_of.chain(back).chain(last) {
            lay(&mut world, rail, Block::Rail);
        }
        let start = DVec3::new(4.5, 32.1, 2.5);
        let (position, velocity) = ride(&world, start, DVec3::X * 6.0, 20.0);
        assert!(rail_under(&world, position).is_some());
        let speed = velocity.length();
        assert!((1.0..4.0).contains(&speed), "{speed}");

        // Over a hill, to a wall. It needs speed for it.
        let mut world = floor();
        for x in 2..28 {
            let height = match x {
                12 | 14 => 1,
                13 => 2,
                _ => 0,
            };
            for y in 0..height {
                world.set_block(at(x, 5) + IVec3::Y * y, Block::Stone);
            }
            lay(&mut world, at(x, 5) + IVec3::Y * height, Block::Rail);
        }
        world.set_block(at(28, 5), Block::Stone);
        let start = DVec3::new(3.5, 32.1, 5.5);
        let (position, velocity) = ride(&world, start, DVec3::X * 7.0, 8.0);
        assert!((position.x - 27.5).abs() < 0.01, "{position}");
        assert!((position.y - 32.0625).abs() < 0.01 && velocity == DVec3::ZERO);
        let (position, _) = ride(&world, start, DVec3::X * 3.0, 3.0);
        assert!(position.x < 13.0, "too slow: {position}");
        let (_, velocity) = ride(&world, start, DVec3::X * 3.0, 6.0);
        assert!(velocity.x < 0.0, "rolls back: {velocity}");
    }

    #[test]
    fn power_goes_along_rails_starts_carts_and_brakes_them() {
        let mut world = floor();
        for x in 2..22 {
            lay(&mut world, at(x, 5), Block::PoweredRail);
        }
        world.set_block(at(2, 6), Block::OnLever);
        let settle = |world: &mut World| {
            for _ in 0..25 {
                for x in 2..22 {
                    if let Some(block) = crate::react(world, at(x, 5)) {
                        world.set_block(at(x, 5), block);
                    }
                }
            }
            (2..22).filter(|x| world.block(at(*x, 5)).is_on()).count()
        };
        assert_eq!(settle(&mut world), REACH + 1);
        // Away from the wall behind.
        world.set_block(at(1, 5), Block::Stone);
        let start = DVec3::new(2.5, 32.1, 5.5);
        let mut going = (start, DVec3::ZERO);
        assert!(roll(&world, &mut going.0, &mut going.1, None, 0.05));
        assert!(going.1.x > 0.0);
        let (position, velocity) = ride(&world, start, DVec3::ZERO, 6.0);
        assert!((10.5..13.0).contains(&position.x), "{position}");
        assert_eq!(velocity, DVec3::ZERO, "those without power brake");
        world.set_block(at(2, 6), Block::Lever);
        assert_eq!(settle(&mut world), 0);
    }
}
