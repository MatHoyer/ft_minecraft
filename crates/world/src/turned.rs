//! Blocks that face a direction, and those made of two halves.

use glam::IVec3;

use crate::Block;

/// In the order of the rows below. Each is a quarter of a turn after the last.
pub const FACINGS: [IVec3; 4] = [IVec3::Z, IVec3::X, IVec3::NEG_Z, IVec3::NEG_X];

const TURNED: [[Block; 4]; 7] = {
    use Block::*;
    [
        [Furnace, FurnaceEast, FurnaceNorth, FurnaceWest],
        [LitFurnace, LitFurnaceEast, LitFurnaceNorth, LitFurnaceWest],
        [Chest, ChestEast, ChestNorth, ChestWest],
        [ClosedDoor, ClosedDoorEast, ClosedDoorNorth, ClosedDoorWest],
        [OpenDoor, OpenDoorEast, OpenDoorNorth, OpenDoorWest],
        // Beds face their pillow.
        [BedFoot, BedFootEast, BedFootNorth, BedFootWest],
        [BedHead, BedHeadEast, BedHeadNorth, BedHeadWest],
    ]
};

impl Block {
    fn row(self) -> Option<(&'static [Block; 4], usize)> {
        TURNED.iter().find_map(|row| {
            let turn = row.iter().position(|block| *block == self)?;
            Some((row, turn))
        })
    }

    /// How many quarters of a turn it made.
    pub fn turn(self) -> Option<usize> {
        self.row().map(|(_, turn)| turn)
    }

    pub fn facing(self) -> IVec3 {
        FACINGS[self.turn().unwrap_or(0)]
    }

    /// The same block, facing another direction if it can.
    pub fn facing_to(self, direction: IVec3) -> Self {
        let turn = FACINGS.iter().position(|facing| *facing == direction);
        match (self.row(), turn) {
            (Some((row, _)), Some(turn)) => row[turn],
            _ => self,
        }
    }

    /// What it is in pockets, whatever its direction and its half.
    pub fn base(self) -> Self {
        use Block::*;
        match self.row().map_or(self, |(row, _)| row[0]) {
            ClosedDoor | OpenDoor | ClosedDoorTop | OpenDoorTop => Door,
            BedFoot | BedHead => Bed,
            base => base,
        }
    }

    /// Opened if it is a closed door, and the other way around.
    pub fn toggled(self) -> Self {
        use Block::*;
        match self.row().map_or(self, |(row, _)| row[0]) {
            ClosedDoor => OpenDoor.facing_to(self.facing()),
            OpenDoor => ClosedDoor.facing_to(self.facing()),
            ClosedDoorTop => OpenDoorTop,
            OpenDoorTop => ClosedDoorTop,
            _ => self,
        }
    }

    pub fn is_open_door(self) -> bool {
        self.base() == Self::Door && !self.is_solid()
    }

    /// Where its other half is.
    pub fn other_half(self) -> Option<IVec3> {
        use Block::*;
        match self.row().map_or(self, |(row, _)| row[0]) {
            ClosedDoor | OpenDoor => Some(IVec3::Y),
            ClosedDoorTop | OpenDoorTop => Some(IVec3::NEG_Y),
            BedFoot => Some(self.facing()),
            BedHead => Some(-self.facing()),
            _ => None,
        }
    }

    /// Drawn with a few boxes, not as a cube.
    pub fn is_model(self) -> bool {
        matches!(self.base(), Self::Door | Self::Bed | Self::EndPortal) || self.is_portal()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turning_and_opening_keep_the_block() {
        for block in Block::ALL {
            for facing in FACINGS {
                let turned = block.facing_to(facing);
                assert_eq!(turned.base(), block.base());
                assert!(block.turn().is_none() || turned.facing() == facing);
                assert_eq!(turned.toggled().toggled(), turned);
                assert_eq!(turned.toggled().facing(), turned.facing());
            }
        }
        assert!(Block::ClosedDoorWest.is_solid() && Block::OpenDoorWest.is_open_door());
        assert_eq!(Block::ChestWest.name(), "Chest");
        assert_eq!(Block::OpenDoorTop.drop(), Block::Door);
        assert_eq!(Block::LitFurnaceEast.drop(), Block::Furnace);
        assert_eq!(Block::LitFurnaceEast.light(), Block::LitFurnace.light());
    }
}
