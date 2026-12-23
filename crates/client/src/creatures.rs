use std::collections::HashMap;

use glam::{DVec3, IVec3, Vec3};
use protocol::{Entity, EntityKind, Species};
use world::Body;

/// How fast what we show catches up with what the server says.
const CATCH_UP: f64 = 14.0;
/// Arrows are too fast for that.
const ARROW_CATCH_UP: f64 = 40.0;
const SWING_SECONDS: f32 = 0.3;
const HURT_SECONDS: f32 = 0.35;
/// Legs move this much more for each block walked.
pub const STEPS_PER_BLOCK: f32 = 1.9;

/// Each half swing of the legs puts a foot down.
pub fn crosses_step(before: f32, after: f32) -> bool {
    let count = |step: f32| (step / std::f32::consts::PI) as i32;
    count(before) != count(after)
}

/// A player, monster or item, as we show it.
pub struct Creature {
    pub kind: EntityKind,
    pub position: DVec3,
    pub yaw: f32,
    pub pitch: f32,
    /// Where the legs are in their movement, and how far they go.
    pub step: f32,
    pub step_size: f32,
    /// From 0 to 1 while hitting, 0 otherwise.
    pub swing: f32,
    pub age: f32,
    pub burning: bool,
    hurt: f32,
    /// Its feet touched the ground since we last asked.
    stepped: bool,
    last: Entity,
}

impl Creature {
    /// Empty for most.
    pub fn name(&self) -> &str {
        &self.last.name
    }

    fn new(entity: Entity) -> Self {
        Self {
            kind: entity.kind.clone(),
            position: entity.position,
            yaw: entity.yaw,
            pitch: entity.pitch,
            step: 0.0,
            step_size: 0.0,
            swing: 0.0,
            age: 0.0,
            burning: entity.burning,
            hurt: 0.0,
            stepped: false,
            last: entity,
        }
    }

    pub fn is_hurt(&self) -> bool {
        self.hurt > 0.0
    }

    fn update(&mut self, seconds: f64) {
        let speed = match self.kind {
            EntityKind::Arrow {}
            | EntityKind::Fireball { .. }
            | EntityKind::Skull {}
            | EntityKind::Breath {} => ARROW_CATCH_UP,
            _ => CATCH_UP,
        };
        let part = 1.0 - (-speed * seconds).exp();
        let travel = (self.last.position - self.position) * part;
        self.position += travel;
        let turn = (self.last.yaw - self.yaw + std::f32::consts::PI)
            .rem_euclid(std::f32::consts::TAU)
            - std::f32::consts::PI;
        self.yaw += turn * part as f32;
        self.pitch += (self.last.pitch - self.pitch) * part as f32;

        let walked = travel.with_y(0.0).length() as f32;
        let seconds = seconds as f32;
        let speed = walked / seconds.max(1e-4);
        let before = self.step;
        self.step += walked.min(1.0) * STEPS_PER_BLOCK;
        self.stepped |= crosses_step(before, self.step);
        self.step_size += ((speed * 0.6).min(0.8) - self.step_size) * part as f32;
        self.age += seconds;
        self.hurt -= seconds;
        if self.swing > 0.0 {
            self.swing += seconds / SWING_SECONDS;
            if self.swing >= 1.0 {
                self.swing = 0.0;
            }
        }
    }

    /// Half width and height, for hitting it.
    pub fn size(&self) -> (f64, f64) {
        match self.kind {
            _ if self.kind.gear().is_some_and(|gear| gear.young) => (0.3, 0.95),
            EntityKind::Player { .. }
            | EntityKind::Zombie { .. }
            | EntityKind::Husk { .. }
            | EntityKind::Drowned { .. }
            | EntityKind::Skeleton { .. }
            | EntityKind::Stray { .. } => (0.4, 1.8),
            EntityKind::Witch { .. } => (0.4, 1.95),
            EntityKind::WitherSkeleton {} => (0.45, 2.35),
            EntityKind::Wither { .. } => (0.95, 3.5),
            EntityKind::Spider {} => (0.7, 0.9),
            EntityKind::CaveSpider {} => (0.45, 0.6),
            EntityKind::Phantom {} => (0.6, 0.6),
            EntityKind::Silverfish {} => (0.3, 0.35),
            EntityKind::Piglin { .. } | EntityKind::Blaze {} => (0.4, 1.8),
            EntityKind::Ghast { .. } => (2.0, 4.0),
            EntityKind::Slime { size } => (size as f64 * 0.26, size as f64 * 0.52),
            EntityKind::Shulker { .. } => (0.5, 1.0),
            // Hitting it breaks it.
            EntityKind::Bullet {} => (0.35, 0.7),
            // Hitting it sends it back.
            EntityKind::Fireball { big: true } => (0.7, 1.4),
            EntityKind::Enderman { .. } => (0.4, 2.8),
            EntityKind::Dragon {} => (2.6, 3.2),
            EntityKind::Crystal {} => (1.0, 2.0),
            EntityKind::Boat {} => (0.75, 0.6),
            EntityKind::Frame { .. } => (0.375, 0.75),
            EntityKind::ArmorStand { .. } => (0.3, 1.9),
            EntityKind::Minecart {} => (0.5, 0.7),
            EntityKind::ChestMinecart {} => (0.5, 1.1),
            EntityKind::Creeper { .. } => (0.4, 1.6),
            EntityKind::Animal {
                species: Species::Chicken {},
                ..
            } => (0.3, 0.8),
            EntityKind::Animal {
                species: Species::Pig {} | Species::Wolf { .. },
                ..
            } => (0.5, 0.9),
            EntityKind::Animal {
                species: Species::Cat { .. } | Species::Fox { .. } | Species::Bee { .. },
                ..
            } => (0.35, 0.7),
            EntityKind::Animal {
                species: Species::PolarBear { .. },
                ..
            } => (0.75, 1.45),
            EntityKind::Animal {
                species: Species::Villager { .. },
                ..
            } => (0.4, 1.95),
            EntityKind::Animal {
                species: Species::SnowGolem {},
                ..
            } => (0.45, 1.95),
            EntityKind::Animal {
                species: Species::Golem {},
                ..
            } => (0.75, 2.75),
            EntityKind::Animal {
                species: Species::Horse { .. },
                ..
            } => (0.7, 1.7),
            EntityKind::Animal {
                species: Species::Fish { .. },
                ..
            } => (0.3, 0.4),
            EntityKind::Animal {
                species: Species::Squid {},
                ..
            } => (0.45, 0.9),
            EntityKind::Animal { .. } => (0.5, 1.35),
            EntityKind::Item { .. }
            | EntityKind::Skull {}
            | EntityKind::Fireball { .. }
            | EntityKind::Block { .. }
            | EntityKind::Orb {}
            | EntityKind::Breath {}
            | EntityKind::Cloud {}
            | EntityKind::Bobber { .. }
            | EntityKind::Lead { .. }
            | EntityKind::Trident {}
            | EntityKind::Arrow {} => (0.0, 0.0),
        }
    }
}

/// Everything that moves around us.
#[derive(Default)]
pub struct Creatures(pub HashMap<u32, Creature>);

impl Creatures {
    /// The full list from the server: those not in it are gone.
    pub fn receive(&mut self, entities: Vec<Entity>) {
        let mut before = std::mem::take(&mut self.0);
        for entity in entities {
            let id = entity.id;
            let creature = match before.remove(&id) {
                Some(mut creature) => {
                    if creature.last.swings != entity.swings {
                        creature.swing = f32::EPSILON;
                    }
                    if creature.last.hurts != entity.hurts {
                        creature.hurt = HURT_SECONDS;
                    }
                    // Too far to have walked: don't slide through the world.
                    if creature.position.distance(entity.position) > 12.0 {
                        creature.position = entity.position;
                    }
                    creature.kind = entity.kind.clone();
                    creature.burning = entity.burning;
                    creature.last = entity;
                    creature
                }
                None => Creature::new(entity),
            };
            self.0.insert(id, creature);
        }
    }

    pub fn update(&mut self, seconds: f64) {
        for creature in self.0.values_mut() {
            creature.update(seconds);
        }
    }

    /// The crystals that heal a dragon, and where it is.
    pub fn healers(&self) -> impl Iterator<Item = (DVec3, DVec3)> {
        const FURTHEST: f64 = 40.0;
        let is_dragon = |c: &&Creature| matches!(c.kind, EntityKind::Dragon {});
        let is_crystal = |c: &&Creature| matches!(c.kind, EntityKind::Crystal {});
        self.0.values().filter(is_dragon).flat_map(move |dragon| {
            let crystals = self.0.values().filter(is_crystal);
            crystals
                .map(|crystal| (crystal.position, dragon.position))
                .filter(|(from, to)| from.distance(*to) < FURTHEST)
        })
    }

    /// Whether a click on the fence there is for animals: ours, or those there.
    pub fn is_lead_for(&self, fence: IVec3) -> bool {
        self.0.values().any(|lead| match lead.kind {
            EntityKind::Lead { holder: 0, .. } => lead.position.floor().as_ivec3() == fence,
            // We are not in the list.
            EntityKind::Lead { holder, .. } => !self.0.contains_key(&holder),
            _ => false,
        })
    }

    /// The lines of those who fish: from their hand to the bobber. `ours` starts
    /// at our hand. And those of leads.
    pub fn lines(&self, ours: DVec3) -> impl Iterator<Item = (DVec3, DVec3)> {
        self.0.values().filter_map(move |bobber| {
            let (owner, end) = match bobber.kind {
                EntityKind::Bobber { owner } => (owner, bobber.position + DVec3::Y * 0.2),
                EntityKind::Lead { animal, holder } => {
                    let animal = self.0.get(&animal)?;
                    let neck = animal.position + DVec3::Y * animal.size().1 * 0.65;
                    if holder == 0 {
                        return Some((bobber.position + DVec3::Y * 0.6, neck));
                    }
                    (holder, neck)
                }
                _ => return None,
            };
            // We are not in the list.
            let hand = self.0.get(&owner).map_or(ours, |owner| {
                let (sin, cos) = (owner.yaw as f64).sin_cos();
                owner.position + DVec3::new(cos * 0.35 + sin * 0.75, 1.25, sin * 0.35 - cos * 0.75)
            });
            Some((hand, end))
        })
    }

    /// Where feet touched the ground since the last call.
    pub fn take_steps(&mut self) -> Vec<DVec3> {
        self.0
            .values_mut()
            .filter_map(|creature| {
                let has_feet = !matches!(
                    creature.kind,
                    EntityKind::Item { .. }
                        | EntityKind::Block { .. }
                        | EntityKind::Arrow {}
                        | EntityKind::Fireball { .. }
                        | EntityKind::Skull {}
                        | EntityKind::Wither { .. }
                        | EntityKind::Ghast { .. }
                        | EntityKind::Blaze {}
                        | EntityKind::Phantom {}
                        | EntityKind::Slime { .. }
                        | EntityKind::Dragon {}
                        | EntityKind::Crystal {}
                        | EntityKind::Boat {}
                        | EntityKind::Frame { .. }
                        | EntityKind::ArmorStand { .. }
                        | EntityKind::Minecart {}
                        | EntityKind::ChestMinecart {}
                        | EntityKind::Bobber { .. }
                        | EntityKind::Lead { .. }
                        | EntityKind::Player { sitting: true, .. }
                        | EntityKind::Orb {}
                        | EntityKind::Breath {}
                        | EntityKind::Cloud {}
                        | EntityKind::Shulker { .. }
                        | EntityKind::Bullet {}
                );
                let stepped = std::mem::take(&mut creature.stepped);
                (stepped && has_feet).then_some(creature.position)
            })
            .collect()
    }

    /// We know better than the server where the boat that we row is, and who is in it.
    pub fn move_boat(&mut self, id: u32, position: DVec3, yaw: f32) {
        let Some(boat) = self.0.get_mut(&id) else {
            return;
        };
        let known = boat.last.position;
        (boat.position, boat.yaw) = (position, yaw);
        if !matches!(boat.kind, EntityKind::Boat {}) {
            return;
        }
        for creature in self.0.values_mut() {
            let is_sitting = matches!(creature.kind, EntityKind::Player { sitting: true, .. });
            if is_sitting && creature.last.position.distance(known) < 1.0 {
                creature.position = position + protocol::seat(yaw, protocol::BACK_SEAT);
            }
        }
    }

    /// The first one along a line, and its distance. Not `ours`, the boat we are in.
    pub fn pointed(
        &self,
        start: DVec3,
        look: Vec3,
        reach: f64,
        ours: Option<u32>,
    ) -> Option<(u32, f64)> {
        self.0
            .iter()
            .filter(|(id, _)| Some(**id) != ours)
            .filter_map(|(id, creature)| {
                let (half_width, height) = creature.size();
                let body = Body::new(creature.position, half_width, height);
                let enter = body.enter(start, look.as_dvec3())?;
                (height > 0.0 && enter <= reach).then_some((*id, enter))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn zombie(id: u32, x: f64) -> Entity {
        Entity {
            id,
            kind: EntityKind::Zombie {
                gear: Default::default(),
            },
            position: DVec3::new(x, 0.0, 0.0),
            yaw: 0.0,
            pitch: 0.0,
            swings: 0,
            hurts: 0,
            burning: false,
            name: String::new(),
        }
    }

    #[test]
    fn points_at_the_closest_one_in_front() {
        let mut creatures = Creatures::default();
        creatures.receive(vec![zombie(1, 3.0), zombie(2, 2.0), zombie(3, -1.0)]);
        let eyes = DVec3::new(0.0, 1.6, 0.0);
        let (id, distance) = creatures.pointed(eyes, Vec3::X, 5.0, None).unwrap();
        assert_eq!(id, 2);
        assert!((distance - 1.6).abs() < 1e-6);
        assert!(creatures.pointed(eyes, Vec3::X, 1.0, None).is_none());
        assert!(creatures.pointed(eyes, Vec3::X, 1.7, Some(2)).is_none());
    }

    #[test]
    fn follows_the_server_and_forgets_those_who_left() {
        let mut creatures = Creatures::default();
        creatures.receive(vec![zombie(1, 0.0), zombie(2, 0.0)]);
        creatures.receive(vec![zombie(1, 1.0)]);
        for _ in 0..60 {
            creatures.update(1.0 / 60.0);
        }
        assert_eq!(creatures.0.len(), 1);
        assert!((creatures.0[&1].position.x - 1.0).abs() < 0.01);
        assert!(creatures.0[&1].step > 1.0, "legs didn't move");
    }
}
