//! The three worlds. They are parts of the same one, millions of blocks away
//! from each other: everything works in all of them without knowing it.

use glam::{DVec3, IVec3};

use crate::WORLD_LIMIT;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Realm {
    Overworld,
    Nether,
    End,
}

/// A block in the Nether is worth this many above.
const NETHER_SCALE: i32 = 8;

impl Realm {
    /// Whoever falls this low is lost.
    pub const VOID: f64 = -40.0;

    pub fn at(x: i32) -> Self {
        match x {
            ..3_000_000 => Self::Overworld,
            3_000_000..4_500_000 => Self::Nether,
            _ => Self::End,
        }
    }

    /// Where its x is 0. On the corner of a chunk.
    pub const fn center(self) -> i32 {
        match self {
            Self::Overworld => 0,
            Self::Nether => 3_750_016,
            Self::End => 5_000_000,
        }
    }

    /// How far we can go from its center.
    fn limit(self) -> i32 {
        match self {
            Self::Overworld => WORLD_LIMIT,
            Self::Nether => WORLD_LIMIT / NETHER_SCALE,
            Self::End => 100_000,
        }
    }

    pub fn contains(self, position: IVec3) -> bool {
        let x = position.x - self.center();
        x.abs().max(position.z.abs()) <= self.limit()
    }

    /// For showing it: each realm counts from its own center.
    pub fn local(position: DVec3) -> DVec3 {
        position - DVec3::X * Self::at(position.x as i32).center() as f64
    }

    /// Where a portal at this place leads.
    pub fn through_portal(position: IVec3) -> IVec3 {
        let (from, to) = match Self::at(position.x) {
            Self::Nether => (Self::Nether, Self::Overworld),
            realm => (realm, Self::Nether),
        };
        let limit = to.limit() - 200;
        let scaled = |n: i32| {
            let there = match to {
                Self::Nether => n.div_euclid(NETHER_SCALE),
                _ => n.saturating_mul(NETHER_SCALE),
            };
            there.clamp(-limit, limit)
        };
        let x = scaled(position.x - from.center()) + to.center();
        IVec3::new(x, position.y, scaled(position.z))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn portals_lead_there_and_back() {
        let home = IVec3::new(-804, 70, 1605);
        assert_eq!(Realm::at(home.x), Realm::Overworld);
        let there = Realm::through_portal(home);
        assert_eq!(Realm::at(there.x), Realm::Nether);
        assert_eq!(
            there - IVec3::X * Realm::Nether.center(),
            IVec3::new(-101, 70, 200)
        );
        let back = Realm::through_portal(there);
        assert!((back - home).abs().max_element() < 8);
        for realm in [Realm::Overworld, Realm::Nether, Realm::End] {
            assert_eq!(realm.center() % crate::CHUNK_SIZE, 0);
            for x in [-realm.limit(), 0, realm.limit()] {
                let place = IVec3::new(realm.center() + x, 0, 0);
                assert!(Realm::at(place.x) == realm && realm.contains(place));
                let through = Realm::through_portal(place);
                assert!(Realm::at(through.x).contains(through));
            }
        }
    }
}
