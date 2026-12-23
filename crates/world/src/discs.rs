//! Discs, and the jukeboxes that play them.

use crate::Block;

/// Each disc, and a jukebox with it inside.
pub const DISCS: [[Block; 2]; 4] = [
    [Block::DiscMeadow, Block::JukeboxMeadow],
    [Block::DiscWaltz, Block::JukeboxWaltz],
    [Block::DiscFair, Block::JukeboxFair],
    [Block::DiscNight, Block::JukeboxNight],
];

impl Block {
    /// Of a disc: its place in `DISCS`.
    pub fn disc(self) -> Option<usize> {
        DISCS.iter().position(|[disc, _]| *disc == self)
    }

    /// Of a jukebox: the place in `DISCS` of what it plays.
    pub fn played(self) -> Option<usize> {
        DISCS.iter().position(|[_, jukebox]| *jukebox == self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_jukebox_with_a_disc_is_still_a_jukebox() {
        for [disc, jukebox] in DISCS {
            assert!(disc.is_item() && disc.most_in_slot() == 1);
            assert_eq!(jukebox.base(), Block::Jukebox);
            assert_eq!(jukebox.drop(), Block::Jukebox);
            assert_eq!(disc.disc(), jukebox.played());
        }
        assert_eq!(
            (Block::Jukebox.played(), Block::Jukebox.disc()),
            (None, None)
        );
    }
}
