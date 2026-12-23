//! Note blocks: how high they sound, and like what.

use crate::Block;

/// How high the notes of a block go, from 0.
pub const HIGHEST_NOTE: u8 = 24;

/// What a note block sounds like. It depends on what it stands on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Instrument {
    Harp,
    Bass,
    Drum,
    Snare,
    Click,
    Bell,
    Flute,
    Guitar,
    Chime,
}

impl Instrument {
    pub const ALL: [Self; 9] = [
        Self::Harp,
        Self::Bass,
        Self::Drum,
        Self::Snare,
        Self::Click,
        Self::Bell,
        Self::Flute,
        Self::Guitar,
        Self::Chime,
    ];

    pub fn on(floor: Block) -> Self {
        use Block::*;
        match floor.material() {
            Planks | OakLog | JungleLog | SequoiaLog | AcaciaLog | CraftingTable | Bookshelf
            | Chest | NoteBlock => Self::Bass,
            Sand | RedSand | Gravel => Self::Snare,
            Glass | Glowstone => Self::Click,
            GoldBlock => Self::Bell,
            Clay => Self::Flute,
            PackedIce => Self::Chime,
            _ if floor.is_stained_glass() => Self::Click,
            _ if floor.is_wool() => Self::Guitar,
            _ if floor.needed_pickaxe().is_some() => Self::Drum,
            _ => Self::Harp,
        }
    }
}

impl Block {
    /// How high it sounds. None for what is not a note block.
    pub fn note(self) -> Option<u8> {
        if self == Self::NoteBlock {
            return Some(0);
        }
        let above = (self as u16).checked_sub(Self::Note1 as u16)?;
        (above < HIGHEST_NOTE as u16).then_some(above as u8 + 1)
    }

    /// One note higher, or the lowest again after the highest.
    pub fn next_note(self) -> Self {
        match self.note() {
            Some(HIGHEST_NOTE) => Self::NoteBlock,
            Some(note) => Self::from_number(Self::Note1 as u16 + note as u16).unwrap_or(self),
            None => self,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notes_go_up_and_around() {
        let notes = std::iter::successors(Some(Block::NoteBlock), |block| Some(block.next_note()));
        let notes: Vec<Block> = notes.take(26).collect();
        for (i, block) in notes.iter().enumerate() {
            assert_eq!(block.note(), Some(i as u8 % 25));
            assert_eq!(block.base(), Block::NoteBlock);
            assert_eq!(block.drop(), Block::NoteBlock);
        }
        assert_eq!(Block::Stone.note(), None);
        assert_eq!(Block::ALL.last().and_then(|block| block.note()), None);
        assert_eq!(Instrument::on(Block::Planks), Instrument::Bass);
        assert_eq!(Instrument::on(Block::Stone), Instrument::Drum);
        assert_eq!(Instrument::on(Block::Dirt), Instrument::Harp);
    }
}
