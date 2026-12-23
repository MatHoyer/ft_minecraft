//! The ender dragon, and what fights on its side: crystals that heal it, and
//! clouds of its breath.

use glam::{DVec3, IVec3};
use protocol::{Entity, EntityKind};
use world::Body;

pub const MOST_HEALTH: u8 = 200;
/// From how far crystals heal it.
pub const HEALING_DISTANCE: f64 = 40.0;
const SECONDS_BETWEEN_HEALS: f64 = 0.5;
const SECONDS_BETWEEN_SPITS: f64 = 6.0;
const SECONDS_BETWEEN_BREATHS: f64 = 1.6;
const SECONDS_ON_PERCH: f64 = 10.0;
const SECONDS_TO_DIE: f64 = 6.0;
/// Of its flight around the island.
const RADIUS: f64 = 46.0;

#[derive(Debug, PartialEq)]
pub enum Act {
    Nothing,
    Roar,
    /// Toward this place.
    Spit(DVec3),
    /// A cloud, there.
    Breathe(DVec3),
    Boom(DVec3),
    Dead,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Phase {
    /// Around the island, for some seconds.
    Circle(f64),
    /// At the closest player.
    Charge(f64),
    Land,
    Perch(f64),
    Dying(f64),
}

pub struct Dragon {
    pub id: u32,
    pub position: DVec3,
    velocity: DVec3,
    yaw: f64,
    age: f64,
    phase: Phase,
    hurts: u8,
    until_spit: f64,
    until_heal: f64,
    /// Before it can knock someone away again.
    pub until_hit: f64,
}

fn yaw_to(line: DVec3) -> f64 {
    line.x.atan2(-line.z)
}

impl Dragon {
    pub fn new(id: u32, position: DVec3) -> Self {
        Self {
            id,
            position,
            velocity: DVec3::ZERO,
            yaw: 0.0,
            age: 0.0,
            phase: Phase::Circle(12.0),
            hurts: 0,
            until_spit: SECONDS_BETWEEN_SPITS,
            until_heal: 0.0,
            until_hit: 0.0,
        }
    }

    pub fn body(&self) -> Body {
        Body::new(self.position, 2.6, 3.2)
    }

    pub fn is_dying(&self) -> bool {
        matches!(self.phase, Phase::Dying(_))
    }

    pub fn is_charging(&self) -> bool {
        matches!(self.phase, Phase::Charge(_))
    }

    /// `health` is what is left.
    pub fn hurt(&mut self, health: u8) {
        self.hurts = self.hurts.wrapping_add(1);
        if health == 0 && !self.is_dying() {
            self.phase = Phase::Dying(SECONDS_TO_DIE);
        }
    }

    /// Whether a crystal nearby gives it one more point of health now.
    pub fn heals(&mut self, crystals: &[Crystal], seconds: f64) -> bool {
        self.until_heal -= seconds;
        let is_near = |crystal: &Crystal| self.is_near(crystal);
        if self.is_dying() || self.until_heal > 0.0 || !crystals.iter().any(is_near) {
            return false;
        }
        self.until_heal = SECONDS_BETWEEN_HEALS;
        true
    }

    pub fn is_near(&self, crystal: &Crystal) -> bool {
        crystal.position.distance(self.position) < HEALING_DISTANCE
    }

    /// It lands on `perch`. `luck` is any number.
    pub fn tick(&mut self, players: &[DVec3], perch: DVec3, luck: u32, seconds: f64) -> Act {
        self.age += seconds;
        self.until_hit -= seconds;
        self.until_spit -= seconds;
        let away = |player: &&DVec3| player.distance(self.position);
        let closest = players
            .iter()
            .min_by(|a, b| away(a).total_cmp(&away(b)))
            .copied();
        let line = self.position - perch;
        let circling = Phase::Circle(9.0 + (luck % 8) as f64);
        let mut act = Act::Nothing;
        let (goal, speed): (DVec3, f64) = match &mut self.phase {
            Phase::Circle(left) => {
                *left -= seconds;
                if *left < 0.0 {
                    act = Act::Roar;
                    self.phase = if luck.is_multiple_of(3) {
                        Phase::Land
                    } else {
                        Phase::Charge(7.0)
                    };
                } else if let Some(player) = closest.filter(|_| self.until_spit < 0.0) {
                    self.until_spit = SECONDS_BETWEEN_SPITS;
                    act = Act::Spit(player);
                }
                let turn = line.z.atan2(line.x) + 0.6;
                let up = 24.0 + 8.0 * (self.age * 0.4).sin();
                let side = DVec3::new(turn.cos(), 0.0, turn.sin()) * RADIUS;
                (perch + side + DVec3::Y * up, 16.0)
            }
            Phase::Charge(left) => {
                *left -= seconds;
                let goal = closest.unwrap_or(perch);
                if *left < 0.0 || goal.distance(self.position) < 2.0 {
                    self.phase = circling;
                }
                (goal, 22.0)
            }
            Phase::Land => {
                if line.length() < 2.5 {
                    self.phase = Phase::Perch(SECONDS_ON_PERCH);
                    self.until_spit = SECONDS_BETWEEN_BREATHS;
                }
                // From above, or it would go through the ground.
                let up = (line.with_y(0.0).length() * 0.4).min(20.0);
                (perch + DVec3::Y * up, 13.0)
            }
            Phase::Perch(left) => {
                *left -= seconds;
                if *left < 0.0 {
                    self.phase = circling;
                    self.until_spit = SECONDS_BETWEEN_SPITS;
                } else if self.until_spit < 0.0 {
                    self.until_spit = SECONDS_BETWEEN_BREATHS;
                    let ahead = DVec3::new(self.yaw.sin(), 0.0, -self.yaw.cos());
                    act = Act::Breathe(perch + ahead * 7.5);
                }
                (perch, 4.0)
            }
            Phase::Dying(left) => {
                let before = *left;
                *left -= seconds;
                if *left < 0.0 {
                    return Act::Dead;
                }
                self.position.y += 1.5 * seconds;
                let is_time = (before * 2.0) as i32 != (*left * 2.0) as i32;
                if is_time {
                    let part = |shift: u32| ((luck >> shift) % 7) as f64 - 3.0;
                    let side = DVec3::new(part(0), part(4) * 0.5 + 1.5, part(8));
                    return Act::Boom(self.position + side);
                }
                return Act::Nothing;
            }
        };
        let grip = 1.0 - (-1.8 * seconds).exp();
        let line = goal - self.position;
        let wanted = line.normalize_or_zero() * speed.min(line.length() * 2.0);
        self.velocity += (wanted - self.velocity) * grip;
        self.position += self.velocity * seconds;
        let ahead = match (self.phase, closest) {
            (Phase::Perch(_), Some(player)) => player - self.position,
            _ => self.velocity,
        };
        let turn = (yaw_to(ahead) - self.yaw + std::f64::consts::PI)
            .rem_euclid(std::f64::consts::TAU)
            - std::f64::consts::PI;
        self.yaw += turn * (1.0 - (-3.0 * seconds).exp());
        act
    }

    pub fn entity(&self) -> Entity {
        let flat = self.velocity.with_y(0.0).length().max(6.0);
        let mut entity = still(self.id, EntityKind::Dragon {}, self.position);
        entity.yaw = self.yaw as f32;
        entity.pitch = (self.velocity.y.atan2(flat) * 0.6) as f32;
        entity.hurts = self.hurts;
        entity
    }
}

pub struct Crystal {
    pub id: u32,
    /// Which pillar it is on. None if someone put it there.
    pub pillar: Option<usize>,
    pub position: DVec3,
}

impl Crystal {
    /// On top of a block.
    pub fn on(block: IVec3, id: u32, pillar: Option<usize>) -> Self {
        let position = block.as_dvec3() + DVec3::new(0.5, 1.0, 0.5);
        Self {
            id,
            pillar,
            position,
        }
    }

    /// The block it is on.
    pub fn ground(&self) -> IVec3 {
        self.position.floor().as_ivec3() - IVec3::Y
    }

    pub fn body(&self) -> Body {
        Body::new(self.position, 1.0, 2.0)
    }

    pub fn entity(&self) -> Entity {
        still(self.id, EntityKind::Crystal {}, self.position)
    }
}

/// Purple, and bad for the lungs.
pub struct Cloud {
    pub id: u32,
    pub position: DVec3,
    pub age: f64,
}

impl Cloud {
    pub const SECONDS: f64 = 5.0;
    const RADIUS: f64 = 2.8;

    pub fn holds(&self, player: DVec3) -> bool {
        let line = player - self.position;
        line.with_y(0.0).length() < Self::RADIUS && line.y.abs() < 2.5
    }

    pub fn entity(&self) -> Entity {
        still(self.id, EntityKind::Cloud {}, self.position)
    }
}

pub fn still(id: u32, kind: EntityKind, position: DVec3) -> Entity {
    Entity {
        id,
        kind,
        position,
        yaw: 0.0,
        pitch: 0.0,
        swings: 0,
        hurts: 0,
        burning: false,
        name: String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_flies_around_charges_lands_and_dies() {
        let perch = DVec3::new(0.5, 65.0, 0.5);
        let players = [DVec3::new(30.0, 60.0, -12.0)];
        let mut dragon = Dragon::new(1, perch + DVec3::Y * 30.0);
        let (mut spits, mut breaths, mut closest) = (0, 0, f64::MAX);
        for i in 0..240 * 20_u32 {
            match dragon.tick(&players, perch, i, 0.05) {
                Act::Spit(place) => {
                    assert_eq!(place, players[0]);
                    spits += 1;
                }
                Act::Breathe(place) => {
                    let toward = (players[0] - perch).with_y(0.0).normalize();
                    assert!((place - perch).dot(toward) > 5.0, "not at the player");
                    breaths += 1;
                }
                _ => {}
            }
            closest = closest.min(dragon.position.distance(players[0]));
            assert!(dragon.position.distance(perch) < 90.0, "it left");
        }
        assert!(spits > 5 && breaths > 3, "{spits} {breaths}");
        assert!(closest < 3.0, "{closest}");
        dragon.hurt(0);
        let acts: Vec<Act> = (0..7 * 20)
            .map(|i| dragon.tick(&players, perch, i, 0.05))
            .take_while(|act| *act != Act::Dead)
            .collect();
        assert!((110..130).contains(&acts.len()));
        assert!(acts.iter().any(|act| matches!(act, Act::Boom(_))));
    }
}
