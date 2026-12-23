//! Trees that grow from saplings, and leaves that go away without their trunk.

use glam::IVec3;
use world::Block;

use super::Game;
use crate::nature;

/// How far leaves can be from a trunk.
const REACH: i32 = 5;

impl Game {
    /// A sapling that has light and room becomes a tree. Returns whether it did.
    pub(super) fn grow_tree(&mut self, sapling: IVec3) -> bool {
        let block = self.world.block(sapling);
        if !nature::is_lit(&self.world, sapling) {
            return false;
        }
        let tree = worldgen::tree(block, sapling, self.luck());
        let has_room = tree.iter().all(|(place, part)| {
            let there = self.world.block(*place);
            let has_to_fit = part.is_log() || part.is_chorus();
            place.y < sapling.y
                || *place == sapling
                || !has_to_fit
                || there.is_passable()
                || there.is_leaves()
        });
        if tree.is_empty() || !has_room {
            return false;
        }
        for (place, part) in tree {
            let there = self.world.block(place);
            let is_free = there == Block::Air || there.is_plant();
            if is_free || place == sapling || part.is_log() && there.is_leaves() {
                self.set_block(place, part);
            }
        }
        true
    }

    /// Around a trunk that is no longer there.
    // shortcut: forgotten when the server stops, and leaves placed by hand near
    // a cut tree go too. Needs a mark on leaves, when blocks have room for it.
    pub(super) fn wither(&mut self, trunk: IVec3) {
        let cube = |reach: i32| {
            let side = 2 * reach + 1;
            (0..side.pow(3)).map(move |i| {
                trunk + IVec3::new(i % side, i / side % side, i / side / side) - reach
            })
        };
        let logs: Vec<IVec3> = cube(2 * REACH)
            .filter(|place| self.world.block(*place).is_log())
            .collect();
        let is_lost = |leaf: &IVec3| {
            self.world.block(*leaf).is_leaves()
                && !logs
                    .iter()
                    .any(|log| (log - leaf).abs().max_element() <= REACH)
        };
        let lost: Vec<IVec3> = cube(REACH).filter(is_lost).collect();
        for leaf in lost {
            let seconds = 1.0 + (self.luck() % 140) as f64 / 10.0;
            self.withering.entry(leaf).or_insert(seconds);
        }
    }

    pub(super) fn drop_leaves(&mut self, seconds: f64) {
        let mut fallen = Vec::new();
        self.withering.retain(|leaf, left| {
            *left -= seconds;
            if *left <= 0.0 {
                fallen.push(*leaf);
            }
            *left > 0.0
        });
        for leaf in fallen {
            let block = self.world.block(leaf);
            if !block.is_leaves() {
                continue;
            }
            self.set_block(leaf, Block::Air);
            let luck = self.luck();
            for (block, count) in block.harvest(Block::Air, luck).into_iter().flatten() {
                self.drop(block, count, leaf.as_dvec3());
            }
        }
    }
}
