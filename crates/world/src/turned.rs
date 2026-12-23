//! Blocks that face a direction, and those made of two halves.

use glam::IVec3;

use crate::{Block, World};

/// In the order of the rows below. Each is a quarter of a turn after the last.
pub const FACINGS: [IVec3; 4] = [IVec3::Z, IVec3::X, IVec3::NEG_Z, IVec3::NEG_X];

const TURNED: [[Block; 4]; 117] = {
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
        // Toward where the power goes.
        [RedstoneRepeater, RepeaterEast, RepeaterNorth, RepeaterWest],
        [OnRepeater, OnRepeaterEast, OnRepeaterNorth, OnRepeaterWest],
        [Piston, PistonEast, PistonNorth, PistonWest],
        [
            StickyPiston,
            StickyPistonEast,
            StickyPistonNorth,
            StickyPistonWest,
        ],
        [PistonHead, PistonHeadEast, PistonHeadNorth, PistonHeadWest],
        [
            CobblestoneStairs,
            CobblestoneStairsEast,
            CobblestoneStairsNorth,
            CobblestoneStairsWest,
        ],
        [
            CobblestoneStairsTop,
            CobblestoneStairsTopEast,
            CobblestoneStairsTopNorth,
            CobblestoneStairsTopWest,
        ],
        [
            PlankStairs,
            PlankStairsEast,
            PlankStairsNorth,
            PlankStairsWest,
        ],
        [
            PlankStairsTop,
            PlankStairsTopEast,
            PlankStairsTopNorth,
            PlankStairsTopWest,
        ],
        [
            StoneBrickStairs,
            StoneBrickStairsEast,
            StoneBrickStairsNorth,
            StoneBrickStairsWest,
        ],
        [
            StoneBrickStairsTop,
            StoneBrickStairsTopEast,
            StoneBrickStairsTopNorth,
            StoneBrickStairsTopWest,
        ],
        [
            SandstoneStairs,
            SandstoneStairsEast,
            SandstoneStairsNorth,
            SandstoneStairsWest,
        ],
        [
            SandstoneStairsTop,
            SandstoneStairsTopEast,
            SandstoneStairsTopNorth,
            SandstoneStairsTopWest,
        ],
        [FenceGate, FenceGateEast, FenceGateNorth, FenceGateWest],
        [OpenGate, OpenGateEast, OpenGateNorth, OpenGateWest],
        [Ladder, LadderEast, LadderNorth, LadderWest],
        [WallTorch, WallTorchEast, WallTorchNorth, WallTorchWest],
        [WallLever, WallLeverEast, WallLeverNorth, WallLeverWest],
        [
            OnWallLever,
            OnWallLeverEast,
            OnWallLeverNorth,
            OnWallLeverWest,
        ],
        [
            WallStoneButton,
            WallStoneButtonEast,
            WallStoneButtonNorth,
            WallStoneButtonWest,
        ],
        [
            OnWallStoneButton,
            OnWallStoneButtonEast,
            OnWallStoneButtonNorth,
            OnWallStoneButtonWest,
        ],
        [
            WallRedstoneTorch,
            WallRedstoneTorchEast,
            WallRedstoneTorchNorth,
            WallRedstoneTorchWest,
        ],
        [
            OffWallRedstoneTorch,
            OffWallRedstoneTorchEast,
            OffWallRedstoneTorchNorth,
            OffWallRedstoneTorchWest,
        ],
        [Anvil, AnvilEast, AnvilNorth, AnvilWest],
        [
            CarvedPumpkin,
            CarvedPumpkinEast,
            CarvedPumpkinNorth,
            CarvedPumpkinWest,
        ],
        [
            JackOLantern,
            JackOLanternEast,
            JackOLanternNorth,
            JackOLanternWest,
        ],
        [Sign, SignEast, SignNorth, SignWest],
        [WallSign, WallSignEast, WallSignNorth, WallSignWest],
        [
            WhiteBedFoot,
            WhiteBedFootEast,
            WhiteBedFootNorth,
            WhiteBedFootWest,
        ],
        [
            WhiteBedHead,
            WhiteBedHeadEast,
            WhiteBedHeadNorth,
            WhiteBedHeadWest,
        ],
        [
            OrangeBedFoot,
            OrangeBedFootEast,
            OrangeBedFootNorth,
            OrangeBedFootWest,
        ],
        [
            OrangeBedHead,
            OrangeBedHeadEast,
            OrangeBedHeadNorth,
            OrangeBedHeadWest,
        ],
        [
            MagentaBedFoot,
            MagentaBedFootEast,
            MagentaBedFootNorth,
            MagentaBedFootWest,
        ],
        [
            MagentaBedHead,
            MagentaBedHeadEast,
            MagentaBedHeadNorth,
            MagentaBedHeadWest,
        ],
        [
            LightBlueBedFoot,
            LightBlueBedFootEast,
            LightBlueBedFootNorth,
            LightBlueBedFootWest,
        ],
        [
            LightBlueBedHead,
            LightBlueBedHeadEast,
            LightBlueBedHeadNorth,
            LightBlueBedHeadWest,
        ],
        [
            YellowBedFoot,
            YellowBedFootEast,
            YellowBedFootNorth,
            YellowBedFootWest,
        ],
        [
            YellowBedHead,
            YellowBedHeadEast,
            YellowBedHeadNorth,
            YellowBedHeadWest,
        ],
        [
            LimeBedFoot,
            LimeBedFootEast,
            LimeBedFootNorth,
            LimeBedFootWest,
        ],
        [
            LimeBedHead,
            LimeBedHeadEast,
            LimeBedHeadNorth,
            LimeBedHeadWest,
        ],
        [
            PinkBedFoot,
            PinkBedFootEast,
            PinkBedFootNorth,
            PinkBedFootWest,
        ],
        [
            PinkBedHead,
            PinkBedHeadEast,
            PinkBedHeadNorth,
            PinkBedHeadWest,
        ],
        [
            GrayBedFoot,
            GrayBedFootEast,
            GrayBedFootNorth,
            GrayBedFootWest,
        ],
        [
            GrayBedHead,
            GrayBedHeadEast,
            GrayBedHeadNorth,
            GrayBedHeadWest,
        ],
        [
            LightGrayBedFoot,
            LightGrayBedFootEast,
            LightGrayBedFootNorth,
            LightGrayBedFootWest,
        ],
        [
            LightGrayBedHead,
            LightGrayBedHeadEast,
            LightGrayBedHeadNorth,
            LightGrayBedHeadWest,
        ],
        [
            CyanBedFoot,
            CyanBedFootEast,
            CyanBedFootNorth,
            CyanBedFootWest,
        ],
        [
            CyanBedHead,
            CyanBedHeadEast,
            CyanBedHeadNorth,
            CyanBedHeadWest,
        ],
        [
            PurpleBedFoot,
            PurpleBedFootEast,
            PurpleBedFootNorth,
            PurpleBedFootWest,
        ],
        [
            PurpleBedHead,
            PurpleBedHeadEast,
            PurpleBedHeadNorth,
            PurpleBedHeadWest,
        ],
        [
            BlueBedFoot,
            BlueBedFootEast,
            BlueBedFootNorth,
            BlueBedFootWest,
        ],
        [
            BlueBedHead,
            BlueBedHeadEast,
            BlueBedHeadNorth,
            BlueBedHeadWest,
        ],
        [
            BrownBedFoot,
            BrownBedFootEast,
            BrownBedFootNorth,
            BrownBedFootWest,
        ],
        [
            BrownBedHead,
            BrownBedHeadEast,
            BrownBedHeadNorth,
            BrownBedHeadWest,
        ],
        [
            GreenBedFoot,
            GreenBedFootEast,
            GreenBedFootNorth,
            GreenBedFootWest,
        ],
        [
            GreenBedHead,
            GreenBedHeadEast,
            GreenBedHeadNorth,
            GreenBedHeadWest,
        ],
        [
            BlackBedFoot,
            BlackBedFootEast,
            BlackBedFootNorth,
            BlackBedFootWest,
        ],
        [
            BlackBedHead,
            BlackBedHeadEast,
            BlackBedHeadNorth,
            BlackBedHeadWest,
        ],
        [RailUp, RailUpEast, RailUpNorth, RailUpWest],
        [RailCurve, RailCurveEast, RailCurveNorth, RailCurveWest],
        [
            PoweredRailUp,
            PoweredRailUpEast,
            PoweredRailUpNorth,
            PoweredRailUpWest,
        ],
        [
            OnPoweredRailUp,
            OnPoweredRailUpEast,
            OnPoweredRailUpNorth,
            OnPoweredRailUpWest,
        ],
        [SideHopper, SideHopperEast, SideHopperNorth, SideHopperWest],
        [Comparator, ComparatorEast, ComparatorNorth, ComparatorWest],
        [
            OnComparator,
            OnComparatorEast,
            OnComparatorNorth,
            OnComparatorWest,
        ],
        [Subtractor, SubtractorEast, SubtractorNorth, SubtractorWest],
        [
            OnSubtractor,
            OnSubtractorEast,
            OnSubtractorNorth,
            OnSubtractorWest,
        ],
        [Observer, ObserverEast, ObserverNorth, ObserverWest],
        [OnObserver, OnObserverEast, OnObserverNorth, OnObserverWest],
        [Repeater2, Repeater2East, Repeater2North, Repeater2West],
        [
            OnRepeater2,
            OnRepeater2East,
            OnRepeater2North,
            OnRepeater2West,
        ],
        [Repeater3, Repeater3East, Repeater3North, Repeater3West],
        [
            OnRepeater3,
            OnRepeater3East,
            OnRepeater3North,
            OnRepeater3West,
        ],
        [Repeater4, Repeater4East, Repeater4North, Repeater4West],
        [
            OnRepeater4,
            OnRepeater4East,
            OnRepeater4North,
            OnRepeater4West,
        ],
        [
            DetectorRailUp,
            DetectorRailUpEast,
            DetectorRailUpNorth,
            DetectorRailUpWest,
        ],
        [
            OnDetectorRailUp,
            OnDetectorRailUpEast,
            OnDetectorRailUpNorth,
            OnDetectorRailUpWest,
        ],
        [
            PlacedSkull,
            PlacedSkullEast,
            PlacedSkullNorth,
            PlacedSkullWest,
        ],
        [
            QuartzStairs,
            QuartzStairsEast,
            QuartzStairsNorth,
            QuartzStairsWest,
        ],
        [
            QuartzStairsTop,
            QuartzStairsTopEast,
            QuartzStairsTopNorth,
            QuartzStairsTopWest,
        ],
        [
            ChippedAnvil,
            ChippedAnvilEast,
            ChippedAnvilNorth,
            ChippedAnvilWest,
        ],
        [
            DamagedAnvil,
            DamagedAnvilEast,
            DamagedAnvilNorth,
            DamagedAnvilWest,
        ],
        [CocoaGreen, CocoaGreenEast, CocoaGreenNorth, CocoaGreenWest],
        [
            CocoaYellow,
            CocoaYellowEast,
            CocoaYellowNorth,
            CocoaYellowWest,
        ],
        [CocoaRipe, CocoaRipeEast, CocoaRipeNorth, CocoaRipeWest],
        [Trapdoor, TrapdoorEast, TrapdoorNorth, TrapdoorWest],
        [
            TrapdoorTop,
            TrapdoorTopEast,
            TrapdoorTopNorth,
            TrapdoorTopWest,
        ],
        [
            OpenTrapdoor,
            OpenTrapdoorEast,
            OpenTrapdoorNorth,
            OpenTrapdoorWest,
        ],
        [
            OpenTrapdoorTop,
            OpenTrapdoorTopEast,
            OpenTrapdoorTopNorth,
            OpenTrapdoorTopWest,
        ],
        [
            IronTrapdoor,
            IronTrapdoorEast,
            IronTrapdoorNorth,
            IronTrapdoorWest,
        ],
        [
            IronTrapdoorTop,
            IronTrapdoorTopEast,
            IronTrapdoorTopNorth,
            IronTrapdoorTopWest,
        ],
        [
            OpenIronTrapdoor,
            OpenIronTrapdoorEast,
            OpenIronTrapdoorNorth,
            OpenIronTrapdoorWest,
        ],
        [
            OpenIronTrapdoorTop,
            OpenIronTrapdoorTopEast,
            OpenIronTrapdoorTopNorth,
            OpenIronTrapdoorTopWest,
        ],
        [
            BrickStairs,
            BrickStairsEast,
            BrickStairsNorth,
            BrickStairsWest,
        ],
        [
            BrickStairsTop,
            BrickStairsTopEast,
            BrickStairsTopNorth,
            BrickStairsTopWest,
        ],
        [
            NetherBrickStairs,
            NetherBrickStairsEast,
            NetherBrickStairsNorth,
            NetherBrickStairsWest,
        ],
        [
            NetherBrickStairsTop,
            NetherBrickStairsTopEast,
            NetherBrickStairsTopNorth,
            NetherBrickStairsTopWest,
        ],
        [Dispenser, DispenserEast, DispenserNorth, DispenserWest],
        [Dropper, DropperEast, DropperNorth, DropperWest],
        [Barrel, BarrelEast, BarrelNorth, BarrelWest],
        [Smoker, SmokerEast, SmokerNorth, SmokerWest],
        [LitSmoker, LitSmokerEast, LitSmokerNorth, LitSmokerWest],
        [
            BlastFurnace,
            BlastFurnaceEast,
            BlastFurnaceNorth,
            BlastFurnaceWest,
        ],
        [
            LitBlastFurnace,
            LitBlastFurnaceEast,
            LitBlastFurnaceNorth,
            LitBlastFurnaceWest,
        ],
        [
            ClosedIronDoor,
            ClosedIronDoorEast,
            ClosedIronDoorNorth,
            ClosedIronDoorWest,
        ],
        [
            OpenIronDoor,
            OpenIronDoorEast,
            OpenIronDoorNorth,
            OpenIronDoorWest,
        ],
        [BeeNest, BeeNestEast, BeeNestNorth, BeeNestWest],
        [
            FullBeeNest,
            FullBeeNestEast,
            FullBeeNestNorth,
            FullBeeNestWest,
        ],
        [Beehive, BeehiveEast, BeehiveNorth, BeehiveWest],
        [
            FullBeehive,
            FullBeehiveEast,
            FullBeehiveNorth,
            FullBeehiveWest,
        ],
    ]
};

/// Where each block is in `TURNED`: searching it all the time would be slow.
const PLACES: [u16; Block::ALL.len()] = {
    let mut places = [u16::MAX; Block::ALL.len()];
    let mut i = 0;
    while i < TURNED.len() * 4 {
        places[TURNED[i / 4][i % 4] as usize] = i as u16;
        i += 1;
    }
    places
};

/// Those that can also face up and down.
const UPRIGHT: [[Block; 3]; 8] = {
    use Block::*;
    [
        [Piston, PistonUp, PistonDown],
        [StickyPiston, StickyPistonUp, StickyPistonDown],
        [PistonHead, PistonHeadUp, PistonHeadDown],
        [Observer, ObserverUp, ObserverDown],
        [OnObserver, OnObserverUp, OnObserverDown],
        [Dispenser, DispenserUp, DispenserDown],
        [Dropper, DropperUp, DropperDown],
        [Barrel, BarrelUp, BarrelDown],
    ]
};

impl Block {
    fn row(self) -> Option<(&'static [Block; 4], usize)> {
        let place = PLACES[self as usize] as usize;
        TURNED.get(place / 4).map(|row| (row, place % 4))
    }

    /// The same, facing +z.
    pub(crate) fn flat(self) -> Self {
        self.row().map_or(self, |(row, _)| row[0])
    }

    /// How many quarters of a turn it made.
    pub fn turn(self) -> Option<usize> {
        self.row().map(|(_, turn)| turn)
    }

    pub fn facing(self) -> IVec3 {
        match self {
            Self::PistonUp | Self::StickyPistonUp | Self::PistonHeadUp => IVec3::Y,
            Self::ObserverUp | Self::OnObserverUp => IVec3::Y,
            Self::DispenserUp | Self::DropperUp | Self::BarrelUp => IVec3::Y,
            Self::DispenserDown | Self::DropperDown | Self::BarrelDown => IVec3::NEG_Y,
            Self::ObserverDown | Self::OnObserverDown => IVec3::NEG_Y,
            Self::PistonDown | Self::StickyPistonDown | Self::PistonHeadDown => IVec3::NEG_Y,
            _ => FACINGS[self.turn().unwrap_or(0)],
        }
    }

    /// The same block, facing another direction if it can.
    pub fn facing_to(self, direction: IVec3) -> Self {
        let turn = FACINGS.iter().position(|facing| *facing == direction);
        let flat = self.flat();
        let upright = UPRIGHT.iter().find(|row| row.contains(&flat));
        let flat = upright.map_or(flat, |row| row[0]);
        match (flat.row(), turn, upright) {
            (Some((row, _)), Some(turn), _) => row[turn],
            (_, None, Some(row)) => row[if direction.y > 0 { 1 } else { 2 }],
            _ => self,
        }
    }

    /// What it is in pockets, whatever its direction and its half.
    pub fn base(self) -> Self {
        use Block::*;
        match self.row().map_or(self, |(row, _)| row[0]) {
            ClosedDoor | OpenDoor | ClosedDoorTop | OpenDoorTop => Door,
            ClosedIronDoor | OpenIronDoor | ClosedIronDoorTop | OpenIronDoorTop => IronDoor,
            BedFoot | BedHead => Bed,
            LitRedstone => Redstone,
            OffRedstoneTorch | WallRedstoneTorch | OffWallRedstoneTorch => RedstoneTorch,
            OnLever | WallLever | OnWallLever => Lever,
            OnStoneButton | WallStoneButton | OnWallStoneButton => StoneButton,
            OnStonePressurePlate => StonePressurePlate,
            _ if self.layers() > 0 => SnowLayer,
            LitRedstoneLamp => RedstoneLamp,
            OnRepeater | Repeater2 | OnRepeater2 | Repeater3 | OnRepeater3 | Repeater4
            | OnRepeater4 => RedstoneRepeater,
            OnComparator | Subtractor | OnSubtractor => Comparator,
            OnObserver | ObserverUp | ObserverDown | OnObserverUp | OnObserverDown => Observer,
            PistonUp | PistonDown | PistonHead | PistonHeadUp | PistonHeadDown => Piston,
            StickyPistonUp | StickyPistonDown => StickyPiston,
            DispenserUp | DispenserDown => Dispenser,
            DropperUp | DropperDown => Dropper,
            BarrelUp | BarrelDown => Barrel,
            OffCampfire => Campfire,
            LoadedCrossbow => Crossbow,
            block if block.note().is_some() => NoteBlock,
            block if block.played().is_some() => Jukebox,
            StoneSlabTop => StoneSlab,
            CobblestoneSlabTop => CobblestoneSlab,
            PlankSlabTop => PlankSlab,
            StoneBrickSlabTop => StoneBrickSlab,
            SandstoneSlabTop => SandstoneSlab,
            QuartzSlabTop => QuartzSlab,
            BrickSlabTop => BrickSlab,
            NetherBrickSlabTop => NetherBrickSlab,
            CobblestoneStairsTop => CobblestoneStairs,
            PlankStairsTop => PlankStairs,
            StoneBrickStairsTop => StoneBrickStairs,
            SandstoneStairsTop => SandstoneStairs,
            QuartzStairsTop => QuartzStairs,
            BrickStairsTop => BrickStairs,
            NetherBrickStairsTop => NetherBrickStairs,
            OpenGate => FenceGate,
            TrapdoorTop | OpenTrapdoor | OpenTrapdoorTop => Trapdoor,
            IronTrapdoorTop | OpenIronTrapdoor | OpenIronTrapdoorTop => IronTrapdoor,
            WallTorch => Torch,
            HangingLantern => Lantern,
            WallSign => Sign,
            SideHopper => Hopper,
            CocoaGreen | CocoaYellow | CocoaRipe => CocoaBeans,
            PlacedSkull => WitherSkull,
            EatenCake1 | EatenCake2 | EatenCake3 | EatenCake4 | EatenCake5 | EatenCake6 => Cake,
            RailEast | RailUp | RailCurve => Rail,
            PoweredRailEast | PoweredRailUp | OnPoweredRail | OnPoweredRailEast
            | OnPoweredRailUp => PoweredRail,
            DetectorRailEast | DetectorRailUp | OnDetectorRail | OnDetectorRailEast
            | OnDetectorRailUp => DetectorRail,
            base => base.dyed_bed().unwrap_or(base),
        }
    }

    /// Of a hopper: where it puts things.
    pub fn pours_to(self) -> Option<IVec3> {
        match self.flat() {
            Self::Hopper => Some(IVec3::NEG_Y),
            Self::SideHopper => Some(self.facing()),
            _ => None,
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
            ClosedIronDoor => OpenIronDoor.facing_to(self.facing()),
            OpenIronDoor => ClosedIronDoor.facing_to(self.facing()),
            ClosedIronDoorTop => OpenIronDoorTop,
            OpenIronDoorTop => ClosedIronDoorTop,
            FenceGate => OpenGate.facing_to(self.facing()),
            OpenGate => FenceGate.facing_to(self.facing()),
            Trapdoor => OpenTrapdoor.facing_to(self.facing()),
            TrapdoorTop => OpenTrapdoorTop.facing_to(self.facing()),
            OpenTrapdoor => Trapdoor.facing_to(self.facing()),
            OpenTrapdoorTop => TrapdoorTop.facing_to(self.facing()),
            IronTrapdoor => OpenIronTrapdoor.facing_to(self.facing()),
            IronTrapdoorTop => OpenIronTrapdoorTop.facing_to(self.facing()),
            OpenIronTrapdoor => IronTrapdoor.facing_to(self.facing()),
            OpenIronTrapdoorTop => IronTrapdoorTop.facing_to(self.facing()),
            _ => self,
        }
    }

    pub fn is_trapdoor(self) -> bool {
        matches!(self.base(), Self::Trapdoor | Self::IronTrapdoor)
    }

    pub fn is_open_trapdoor(self) -> bool {
        use Block::*;
        matches!(
            self.flat(),
            OpenTrapdoor | OpenTrapdoorTop | OpenIronTrapdoor | OpenIronTrapdoorTop
        )
    }

    pub fn is_open_door(self) -> bool {
        self.is_open_trapdoor()
            || (self.is_door() || self.base() == Self::FenceGate) && !self.is_solid()
    }

    pub fn is_door(self) -> bool {
        matches!(self.base(), Self::Door | Self::IronDoor)
    }

    /// Where its other half is.
    pub fn other_half(self) -> Option<IVec3> {
        use Block::*;
        match self.row().map_or(self, |(row, _)| row[0]) {
            ClosedDoor | OpenDoor | ClosedIronDoor | OpenIronDoor => Some(IVec3::Y),
            ClosedDoorTop | OpenDoorTop | ClosedIronDoorTop | OpenIronDoorTop => Some(IVec3::NEG_Y),
            BedFoot => Some(self.facing()),
            BedHead => Some(-self.facing()),
            flat if flat.dyed_bed().is_some() => {
                let is_foot = (flat as u16 - WhiteBedFoot as u16).is_multiple_of(8);
                Some(if is_foot {
                    self.facing()
                } else {
                    -self.facing()
                })
            }
            _ => None,
        }
    }

    pub fn is_sign(self) -> bool {
        self.base() == Self::Sign
    }

    /// Drawn with a few boxes, not as a cube.
    pub fn is_model(self) -> bool {
        self.is_on_floor()
            || self.is_portal()
            || self.is_hung()
            || self.is_piston()
            || self.is_piston_head()
            || matches!(self.base(), Self::Observer | Self::Beacon)
            || self.is_sign()
            || self.is_bed()
            || self.is_door()
            || self == Self::EndPortal
    }
}

/// Chests side by side that face the same way open together, two by two.
/// Returns the first of them, then the other if there is one.
pub fn chest_pair(world: &World, chest: IVec3) -> (IVec3, Option<IVec3>) {
    let block = world.block(chest);
    let facing = block.facing();
    let right = IVec3::new(facing.z, 0, -facing.x);
    let is_same = |place: IVec3| block.base() == Block::Chest && world.block(place) == block;
    let before = (1..).take_while(|i| is_same(chest - right * *i)).count();
    if before % 2 == 1 {
        return (chest - right, Some(chest));
    }
    (chest, Some(chest + right).filter(|other| is_same(*other)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chests_go_two_by_two() {
        let mut world = World::default();
        let air = std::array::from_fn(|_| std::sync::Arc::new(crate::Chunk::filled(Block::Air)));
        world.columns.insert(glam::IVec2::ZERO, air);
        let place = |x| IVec3::new(x, 40, 5);
        for x in 5..8 {
            world.set_block(place(x), Block::Chest);
        }
        world.set_block(place(8), Block::ChestEast);
        for x in [5, 6] {
            assert_eq!(chest_pair(&world, place(x)), (place(5), Some(place(6))));
        }
        for x in [7, 8] {
            assert_eq!(chest_pair(&world, place(x)), (place(x), None));
        }
        world.set_block(place(5), Block::Air);
        assert_eq!(chest_pair(&world, place(7)), (place(6), Some(place(7))));
    }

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
        for facing in [IVec3::Y, IVec3::NEG_Y] {
            let head = Block::PistonHeadWest.facing_to(facing);
            assert!(head.is_piston_head() && head.facing() == facing);
            assert_eq!(head.facing_to(IVec3::X), Block::PistonHeadEast);
            assert_eq!(Block::ChestWest.facing_to(facing), Block::ChestWest);
        }
        assert_eq!(Block::OpenDoorTop.drop(), Block::Door);
        assert!(Block::ClosedIronDoorWest.is_solid() && Block::OpenIronDoorWest.is_open_door());
        assert_eq!(Block::OpenIronDoorTop.drop(), Block::IronDoor);
        assert!(!Block::ClosedIronDoor.is_used_by_hand(), "needs power");
        assert_eq!(Block::LitFurnaceEast.drop(), Block::Furnace);
        assert_eq!(Block::LitFurnaceEast.light(), Block::LitFurnace.light());
    }
}
