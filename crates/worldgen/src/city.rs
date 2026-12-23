//! Towers of purpur on the outer islands of the End, and ships that float beside
//! them.

use glam::{IVec2, IVec3};
use world::{Block, CHUNK_SIZE, Realm};

use crate::{
    end::{OUTER, island},
    features::{Draft, Random},
};

/// There is at most one in each square of this many columns.
const SQUARE: i32 = 16;
/// From the tower to the far end of the ship.
const REACH: i32 = 48;
/// From the middle of the tower to its walls.
const HALF: i32 = 4;
/// From one floor to the next.
const STOREY: i32 = 6;
/// Of the room at the top.
const WIDE: i32 = 6;

pub struct City {
    /// The middle of the tower, on the ground.
    pub center: IVec3,
    /// Toward the ship.
    front: IVec3,
    storeys: i32,
    has_ship: bool,
}

impl City {
    /// The only one that can cross this column.
    pub fn near(seed: u32, column: IVec2) -> Option<Self> {
        let square = column.div_euclid(IVec2::splat(SQUARE));
        let mut random = Random::new(seed ^ 0x4a, square.x, 0, square.y);
        let size = SQUARE * CHUNK_SIZE;
        // All of it stays in its square.
        let mut along = |square: i32| square * size + random.range(REACH, size - 1 - REACH);
        // Most of the End is empty: look for ground at a few places.
        let center = (0..3).find_map(|_| {
            let (x, z) = (along(square.x), along(square.y));
            let away = ((x - Realm::End.center()) as f32).hypot(z as f32);
            // Not where gateways lead.
            if away < OUTER + 300.0 {
                return None;
            }
            let ground = |side_x, side_z| island(seed, x + side_x * HALF, z + side_z * HALF);
            let (_, top) = ground(0, 0)?;
            let is_flat = [(-1, -1), (-1, 1), (1, -1), (1, 1)]
                .into_iter()
                .all(|(x, z)| ground(x, z).is_some_and(|(_, y)| (y - top).abs() < 3));
            is_flat.then_some(IVec3::new(x, top, z))
        })?;
        Some(Self {
            center,
            front: world::FACINGS[random.range(0, 3) as usize],
            storeys: random.range(3, 5),
            has_ship: random.range(0, 2) > 0,
        })
    }

    /// The floor of the room at the top.
    fn top(&self) -> IVec3 {
        self.center + IVec3::Y * self.storeys * STOREY
    }

    fn across(&self) -> IVec3 {
        IVec3::new(self.front.z, 0, self.front.x)
    }

    /// The deck, under the mast.
    fn deck(&self) -> IVec3 {
        self.top() + self.front * 32
    }

    pub fn chests(&self) -> [IVec3; 2] {
        [-1, 1]
            .map(|side| self.top() - self.front * (WIDE - 1) + self.across() * side * 3 + IVec3::Y)
    }

    /// The one with the wings.
    pub fn ship_chest(&self) -> Option<IVec3> {
        let place = self.deck() + self.front * 8 + IVec3::Y;
        self.has_ship.then_some(place)
    }

    /// Where shulkers wait.
    pub fn guards(&self) -> Vec<IVec3> {
        let (up, across) = (IVec3::Y, self.across());
        let tower = (1..self.storeys).map(|storey| {
            let side = if storey % 2 == 0 { 1 } else { -1 };
            let corner = IVec3::new(-side, 0, side) * (HALF - 1);
            self.center + up * (storey * STOREY + 1) + corner
        });
        let room = [-1, 1].map(|side| self.top() + across * side * (WIDE - 1) + up);
        let ship = self.ship_chest().map(|chest| chest + across * 2);
        tower.chain(room).chain(ship).collect()
    }

    pub fn draw(&self, draft: &mut Draft) {
        let middle = draft.origin + CHUNK_SIZE / 2;
        let away = (middle - IVec2::new(self.center.x, self.center.z)).abs();
        if away.max_element() > REACH + CHUNK_SIZE / 2 {
            return;
        }
        self.draw_tower(draft);
        self.draw_room(draft);
        if self.has_ship {
            self.draw_ship(draft);
        }
    }

    fn draw_tower(&self, draft: &mut Draft) {
        let (up, square) = (IVec3::Y, |half: i32| IVec3::new(half, 0, half));
        let (low, high) = (self.center, self.top());
        // What it stands on, where the ground is lower.
        draft.fill(
            low - square(HALF) - up * 4,
            low + square(HALF),
            Block::EndStoneBrick,
        );
        draft.fill(low - square(HALF) + up, high + square(HALF), Block::Purpur);
        for storey in 0..self.storeys {
            let floor = low + up * (storey * STOREY);
            draft.fill(
                floor - square(HALF - 1) + up,
                floor + square(HALF - 1) + up * (STOREY - 1),
                Block::Air,
            );
            for side in world::FACINGS {
                let window = floor + side * HALF + up * 3;
                draft.fill(window, window + up, Block::Glass);
            }
            let lamp = floor + square(HALF - 1) + up;
            draft.fill(lamp, lamp, Block::EndRod);
        }
        for (x, z) in [(-1, -1), (-1, 1), (1, -1), (1, 1)] {
            let corner = IVec3::new(x, 0, z) * HALF;
            draft.fill(low + corner + up, high + corner, Block::PurpurPillar);
        }
        let door = low + self.front * HALF + up;
        draft.fill(door, door + up * 2, Block::Air);
        // Up to the last floor, against the wall opposite to the door.
        let ladder = low - self.front * (HALF - 1) + self.across() + up;
        let last = ladder.with_y(high.y);
        draft.fill(ladder, last, Block::Ladder.facing_to(self.front));
    }

    fn draw_room(&self, draft: &mut Draft) {
        let (up, square) = (IVec3::Y, |half: i32| IVec3::new(half, 0, half));
        let floor = self.top();
        let ladder = floor - self.front * (HALF - 1) + self.across();
        // A border around the tower, then walls.
        for i in 0..(2 * WIDE + 1).pow(2) {
            let side = IVec3::new(i % (2 * WIDE + 1), 0, i / (2 * WIDE + 1)) - square(WIDE);
            if floor + side != ladder {
                draft.fill(floor + side, floor + side, Block::EndStoneBrick);
            }
        }
        draft.fill(
            floor - square(WIDE) + up,
            floor + square(WIDE) + up * 5,
            Block::Purpur,
        );
        draft.fill(
            floor - square(WIDE - 1) + up,
            floor + square(WIDE - 1) + up * 4,
            Block::Air,
        );
        for (x, z) in [(-1, -1), (-1, 1), (1, -1), (1, 1)] {
            let corner = floor + IVec3::new(x, 0, z) * WIDE;
            draft.fill(corner + up, corner + up * 5, Block::PurpurPillar);
            draft.fill(corner + up * 6, corner + up * 6, Block::EndRod);
            let lamp = floor + IVec3::new(x, 0, z) * (WIDE - 1) + up;
            draft.fill(lamp, lamp, Block::EndRod);
        }
        for side in [-1, 1] {
            let window = floor + self.across() * side * WIDE + up * 2;
            draft.fill(window, window + up, Block::Glass);
        }
        for chest in self.chests() {
            draft.fill(chest, chest, Block::Chest.facing_to(self.front));
        }
        // A balcony toward the ship: there is a jump left to do.
        let door = floor + self.front * WIDE;
        draft.fill(
            door - self.across() + up,
            door + self.across() + up * 3,
            Block::Air,
        );
        let end = door + self.front * 10;
        draft.fill(door - self.across(), end + self.across(), Block::Purpur);
        for side in [-1, 1] {
            let lamp = end + self.across() * side + up;
            draft.fill(lamp, lamp, Block::EndRod);
        }
    }

    fn draw_ship(&self, draft: &mut Draft) {
        let (up, front, across) = (IVec3::Y, self.front, self.across());
        let deck = self.deck();
        // From the end that is close to the tower.
        for far in -10..=12i32 {
            // Pointed in front.
            let wide = (far + 11).min(4);
            for (down, less) in [(0, 0), (1, 0), (2, 1), (3, 2)] {
                let wide = wide - less;
                if wide < 0 || down == 3 && far > 10 {
                    continue;
                }
                let layer = deck + front * far - up * down;
                draft.fill(
                    layer - across * wide,
                    layer + across * wide,
                    Block::EndStoneBrick,
                );
            }
            for side in [-wide, wide] {
                let rail = deck + front * far + across * side + up;
                draft.fill(rail, rail, Block::Purpur);
            }
        }
        // The cabin at the back.
        let cabin = deck + front * 8;
        draft.fill(
            cabin - front * 4 - across * 4 + up,
            cabin + front * 4 + across * 4 + up * 5,
            Block::Purpur,
        );
        draft.fill(
            cabin - front * 3 - across * 3 + up,
            cabin + front * 3 + across * 3 + up * 4,
            Block::Air,
        );
        let door = cabin - front * 4 + up;
        draft.fill(door, door + up * 2, Block::Air);
        for (far, side) in [(-3, -3), (-3, 3), (3, -3), (3, 3)] {
            let lamp = cabin + front * far + across * side + up;
            draft.fill(lamp, lamp, Block::EndRod);
        }
        for side in [-1, 1] {
            let window = cabin + across * side * 4 + up * 2;
            draft.fill(window, window + up, Block::Glass);
        }
        let mast = deck - front * 2;
        draft.fill(mast + up, mast + up * 14, Block::PurpurPillar);
        draft.fill(
            mast - across * 3 + up * 11,
            mast + across * 3 + up * 11,
            Block::PurpurPillar,
        );
        draft.fill(mast + up * 15, mast + up * 15, Block::EndRod);
        if let Some(chest) = self.ship_chest() {
            draft.fill(chest, chest, Block::Chest.facing_to(-front));
        }
    }
}
