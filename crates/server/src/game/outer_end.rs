//! The dragon that comes back, and the ways to the outer islands of the End.

use glam::{DVec3, IVec3};
use protocol::Noise;
use world::{Block, Body, FACINGS, Realm, columns_around};

use super::Game;
use crate::dragon::{Crystal, MOST_HEALTH};

impl Game {
    /// Returns whether there was room for it.
    pub(super) fn put_crystal(&mut self, ground: IVec3) -> bool {
        let is_free = |y: i32| self.world.block(ground + IVec3::Y * y) == Block::Air;
        let is_taken = self.crystals.iter().any(|c| c.ground() == ground);
        if is_taken || !is_free(1) || !is_free(2) {
            return false;
        }
        let id = self.new_id();
        self.crystals.push(Crystal::on(ground, id, None));
        true
    }

    /// Four crystals around the way out bring the dragon back.
    pub(super) fn call_dragon(&mut self, exit: IVec3) -> bool {
        let grounds = FACINGS.map(|side| exit + side * 3);
        let is_there = |ground: &IVec3| self.crystals.iter().any(|c| c.ground() == *ground);
        if !grounds.iter().all(is_there) {
            return false;
        }
        self.crystals.retain(|c| !grounds.contains(&c.ground()));
        let pillars = worldgen::pillars(self.save.seed);
        for (pillar, (top, _)) in pillars.into_iter().enumerate() {
            let id = self.new_id();
            self.crystals.push(Crystal::on(top, id, Some(pillar)));
        }
        for place in worldgen::exit_portal(exit) {
            self.set_block(place, Block::Air);
        }
        self.make_noise(Noise::Explosion {}, exit.as_dvec3());
        self.dragon_health = MOST_HEALTH;
        true
    }

    /// One for each dragon that died.
    pub(super) fn open_gateways(&mut self) {
        for number in 0..self.dragon_kills.min(worldgen::GATEWAYS) {
            let place = worldgen::gateway(number);
            let is_loaded = self.world.chunk(world::split(place).0).is_some();
            if is_loaded && self.world.block(place) != Block::EndGateway {
                self.build_gateway(place);
            }
        }
    }

    fn build_gateway(&mut self, place: IVec3) {
        self.set_block(place, Block::EndGateway);
        self.set_block(place - IVec3::Y, Block::Bedrock);
        self.set_block(place + IVec3::Y, Block::Bedrock);
    }

    /// A gateway is solid: touching it is enough.
    pub(super) fn touched_gateway(&self, body: Body) -> Option<IVec3> {
        let feet = body.position.floor().as_ivec3();
        if Realm::at(feet.x) != Realm::End {
            return None;
        }
        let wide = Body::new(body.position, body.half_width + 0.1, body.height);
        columns_around(1)
            .into_iter()
            .flat_map(|side| (0..2).map(move |y| feet + IVec3::new(side.x, y, side.y)))
            .find(|place| {
                self.world.block(*place) == Block::EndGateway && wide.touches(wide.position, *place)
            })
    }

    /// To the outer islands, or back.
    pub(super) fn cross_gateway(&mut self, index: usize, gateway: IVec3) {
        let there = (0..worldgen::GATEWAYS)
            .find(|number| worldgen::gateway(*number) == gateway)
            .map_or(worldgen::ARRIVAL, |number| {
                worldgen::landing(self.save.seed, number).0
            });
        self.make_noise(Noise::Warp {}, gateway.as_dvec3());
        let player = &mut self.players[index];
        player.travel = Some(there);
        player.teleport(there.as_dvec3() + DVec3::new(0.5, 0.0, 0.5));
    }

    pub(super) fn build_way_back(&mut self, there: IVec3) {
        for y in 0..2 {
            // A plant may have grown there.
            self.set_block(there + IVec3::Y * y, Block::Air);
        }
        self.build_gateway(there + IVec3::X * 3);
    }

    /// Somewhere close, at random: what the fruits of the End do.
    pub(super) fn jump_around(&mut self, index: usize) {
        let from = self.players[index].body.position;
        for _ in 0..16 {
            let luck = self.luck();
            let side = |shift: u32| (luck >> shift) as i32 % 17 - 8;
            let near = from + IVec3::new(side(0), 0, side(8)).as_dvec3();
            if let Some(place) = self.floor_near(near) {
                self.players[index].teleport(place);
                return self.make_noise(Noise::Warp {}, place);
            }
        }
    }
}
