//! Leads: animals follow who holds them, or stay near a fence.

use glam::{DVec3, IVec3, Vec3Swizzles};
use protocol::{Entity, EntityKind, Noise};
use world::Block;

use super::{Game, REACH};
use crate::{
    animals::{Animal, AnimalKind},
    dragon::still,
};

/// It breaks when it is longer.
const LONGEST: f64 = 10.0;
/// From there it pulls.
const TIGHT: f64 = 5.0;
/// From there animals walk by themselves.
const LOOSE: f64 = 3.0;
/// Added to the number of an animal, for its lead: they start at `1 << 31`.
const NUMBERS: u32 = 1 << 30;

/// What is at the other end.
#[derive(Clone, Debug, PartialEq)]
pub struct Lead {
    /// The name of a player, or empty when it is on a fence.
    pub holder: String,
    pub fence: IVec3,
}

fn can_be_led(kind: AnimalKind) -> bool {
    kind.job().is_none() && kind != AnimalKind::Fish
}

impl Game {
    /// Ties an animal, or lets it go. Returns false if this click is for
    /// something else.
    pub(super) fn use_lead(&mut self, index: usize, target: u32) -> bool {
        let player = &mut self.players[index];
        let Some(animal) = self.animals.iter_mut().find(|a| a.id == target) else {
            return false;
        };
        let position = animal.body.position;
        if player.eyes().distance(position) > REACH + 1.5 {
            return false;
        }
        match &animal.lead {
            Some(lead) if lead.holder == player.name => {
                animal.lead = None;
                self.drop(Block::Lead, 1, position);
            }
            None if player.in_hand() == Block::Lead && can_be_led(animal.kind) => {
                animal.lead = Some(Lead {
                    holder: player.name.clone(),
                    fence: IVec3::ZERO,
                });
                player.take_from_hand();
            }
            _ => return false,
        }
        self.make_noise(Noise::Place {}, position);
        true
    }

    /// The animals of this player stay there, or those that are there follow.
    pub(super) fn use_fence(&mut self, index: usize, fence: IVec3) {
        let name = &self.players[index].name;
        let middle = fence.as_dvec3() + 0.5;
        let leads = self.animals.iter_mut().filter(|animal| {
            // Too far, it would break.
            animal.body.position.distance(middle) < LONGEST
        });
        let mut leads: Vec<&mut Lead> = leads.filter_map(|a| a.lead.as_mut()).collect();
        let is_holding = leads.iter().any(|lead| lead.holder == *name);
        let mut is_used = false;
        for lead in &mut leads {
            if is_holding && lead.holder == *name {
                lead.holder.clear();
                lead.fence = fence;
                is_used = true;
            } else if !is_holding && lead.holder.is_empty() && lead.fence == fence {
                lead.holder = name.clone();
                is_used = true;
            }
        }
        if is_used {
            self.make_noise(Noise::Place {}, middle);
        }
    }

    /// Where it is held, and the number of the player. None if nothing holds it.
    fn end_of(&self, lead: &Lead) -> Option<(DVec3, u32)> {
        if !lead.holder.is_empty() {
            let mut players = self.players.iter();
            let holder = players.find(|player| player.name == lead.holder)?;
            return Some((holder.body.position, holder.id));
        }
        let column = world::split(lead.fence).0.xz();
        let is_there =
            !self.world.columns.contains_key(&column) || self.world.block(lead.fence).is_fence();
        is_there.then(|| (lead.fence.as_dvec3() + DVec3::new(0.5, 0.0, 0.5), 0))
    }

    /// Where an animal with a lead should walk to.
    pub(super) fn led_to(&self, animal: &Animal) -> Option<DVec3> {
        let (end, _) = self.end_of(animal.lead.as_ref()?)?;
        Some(end).filter(|end| end.distance(animal.body.position) > LOOSE && !animal.is_sitting)
    }

    pub(super) fn pull_leads(&mut self) {
        for index in 0..self.animals.len() {
            let animal = &self.animals[index];
            let Some(lead) = &animal.lead else {
                continue;
            };
            let position = animal.body.position;
            // Time stops for those far from everyone.
            if !self.world.columns.contains_key(&super::column_of(position)) {
                continue;
            }
            let end = self.end_of(lead).map(|(end, _)| end - position);
            let animal = &mut self.animals[index];
            match end {
                Some(way) if way.length() <= LONGEST => {
                    let toward = way.normalize_or_zero();
                    let wanted = (way.length() - TIGHT) * 4.0;
                    let speed = animal.body.velocity.dot(toward);
                    if wanted > speed.max(0.0) {
                        animal.body.velocity += toward * (wanted - speed);
                    }
                }
                _ => {
                    animal.lead = None;
                    self.drop(Block::Lead, 1, position);
                }
            }
        }
    }

    pub(super) fn leads(&self) -> impl Iterator<Item = Entity> {
        self.animals.iter().filter_map(|animal| {
            let (end, holder) = self.end_of(animal.lead.as_ref()?)?;
            let kind = EntityKind::Lead {
                animal: animal.id,
                holder,
            };
            Some(still(animal.id | NUMBERS, kind, end))
        })
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use glam::IVec2;
    use protocol::{Stack, ToServer};
    use world::{Chunk, Column};

    use super::*;
    use crate::{
        network::{Event, Outbox},
        save::Save,
    };

    #[test]
    fn led_animals_follow_and_stay_at_fences() {
        let name = format!("ft_minecraft_leads_{}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        _ = std::fs::remove_dir_all(&folder);
        let mut game = Game::new(Save::open(&folder, 1).unwrap());
        let mut column: Column = std::array::from_fn(|_| Arc::new(Chunk::filled(Block::Air)));
        column[0] = Arc::new(Chunk::filled(Block::Stone));
        for x in 0..3 {
            game.world.columns.insert(IVec2::new(x, 0), column.clone());
        }
        let (outbox, _messages) = Outbox::for_tests();
        game.handle(Event::Connected {
            client: 1,
            outbox,
            is_owner: true,
        });
        let message = ToServer::Join {
            version: protocol::VERSION,
            name: "Bob".into(),
        };
        game.handle(Event::Message { client: 1, message });
        let start = DVec3::new(5.5, 32.0, 15.5);
        game.players[0].body.position = start;
        let leads = |game: &Game| {
            let is_lead = |item: &&super::super::Item| item.stack.block == Block::Lead;
            game.items.iter().filter(is_lead).count()
        };
        for (id, kind) in [(50, AnimalKind::Cow), (51, AnimalKind::Farmer)] {
            game.animals
                .push(Animal::new(id, kind, start + DVec3::X * 2.0));
        }
        game.players[0].replace_held(Stack::new(Block::Lead, 2));
        assert!(!game.use_lead(0, 51), "not people");
        game.act(0, ToServer::Use { target: 50 });
        assert_eq!(game.players[0].held().count, 1);
        assert_eq!(game.leads().count(), 1);

        // It keeps up with someone who runs.
        for _ in 0..20 * 5 {
            game.players[0].body.position.x += 5.6 * 0.05;
            game.move_animals(0.05);
        }
        let away = |game: &Game, place: DVec3| game.animals[0].body.position.distance(place);
        let place = game.players[0].body.position;
        assert!(place.x > 33.0 && away(&game, place) < LONGEST - 1.0);

        // Tied, it stays there even when it is afraid, and after a restart.
        let fence = place.floor().as_ivec3() + IVec3::Z * 2;
        game.set_block(fence, Block::Fence);
        game.act(0, ToServer::Open { block: fence });
        assert_eq!(game.animals[0].lead.as_ref().unwrap().fence, fence);
        game.players[0].body.position = start;
        game.animals[0].hurt(1, fence.as_dvec3());
        for _ in 0..20 * 8 {
            game.move_animals(0.05);
            assert!(away(&game, fence.as_dvec3()) < LONGEST);
        }
        game.save();
        let (_, copies) = game.save.load_animals(1);
        assert_eq!(copies[0].lead, game.animals[0].lead);
        assert_eq!(copies[1].kind, AnimalKind::Farmer);
        assert_eq!(leads(&game), 0);

        // Back in hand, then tied again. Without the fence nothing holds it.
        game.players[0].body.position = place;
        game.act(0, ToServer::Open { block: fence });
        assert_eq!(game.animals[0].lead.as_ref().unwrap().holder, "Bob");
        game.act(0, ToServer::Open { block: fence });
        game.set_block(fence, Block::Air);
        game.move_animals(0.05);
        assert_eq!((game.leads().count(), leads(&game)), (0, 1));
        std::fs::remove_dir_all(folder).unwrap();
    }
}
