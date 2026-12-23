//! What villagers want, and what they give for it.

use protocol::{Offer, Stack};
use world::Block::{self, *};

use crate::animals::AnimalKind;

type Trade = ((Block, u32), (Block, u32));

/// How many times each one works before they need a rest.
pub const MOST_TRADES: u8 = 12;

/// Up to 4.
fn trades(kind: AnimalKind) -> &'static [Trade] {
    match kind {
        AnimalKind::Farmer => &[
            ((Wheat, 20), (Emerald, 1)),
            ((Carrot, 22), (Emerald, 1)),
            ((Emerald, 1), (Bread, 6)),
            ((Emerald, 1), (BoneMeal, 8)),
        ],
        AnimalKind::Smith => &[
            ((Coal, 15), (Emerald, 1)),
            ((IronIngot, 4), (Emerald, 1)),
            ((Emerald, 9), (IronChestplate, 1)),
            ((Emerald, 18), (DiamondPickaxe, 1)),
        ],
        AnimalKind::Butcher => &[
            ((RawPork, 7), (Emerald, 1)),
            ((RawBeef, 10), (Emerald, 1)),
            ((Emerald, 1), (CookedPork, 5)),
            ((Emerald, 3), (LeatherChestplate, 1)),
        ],
        AnimalKind::Fletcher => &[
            ((Stick, 32), (Emerald, 1)),
            ((String, 14), (Emerald, 1)),
            ((Emerald, 1), (Arrow, 16)),
            ((Emerald, 2), (Bow, 1)),
        ],
        AnimalKind::Cleric => &[
            ((RottenFlesh, 32), (Emerald, 1)),
            ((GoldIngot, 3), (Emerald, 1)),
            ((Emerald, 4), (Glowstone, 1)),
            ((Emerald, 5), (EnderPearl, 1)),
        ],
        // The price of the last one depends on what is in it.
        AnimalKind::Librarian => &[
            ((Book, 4), (Emerald, 1)),
            ((Emerald, 6), (Bookshelf, 1)),
            ((Emerald, 1), (Lantern, 1)),
            ((Emerald, 0), (EnchantedBook, 1)),
        ],
        AnimalKind::Sheep
        | AnimalKind::Cow
        | AnimalKind::Pig
        | AnimalKind::Chicken
        | AnimalKind::Golem
        | AnimalKind::SnowGolem
        | AnimalKind::Fish
        | AnimalKind::Squid
        | AnimalKind::Wolf
        | AnimalKind::PolarBear
        | AnimalKind::Fox
        | AnimalKind::Bee
        | AnimalKind::Cat
        | AnimalKind::Horse => &[],
    }
}

/// `done` counts how many times each one was used. `luck` is any number, always
/// the same for a villager.
pub fn offers(kind: AnimalKind, done: &[u8; 4], luck: u32) -> Vec<Offer> {
    let stack = |(block, count)| Stack::new(block, count);
    let all = trades(kind).iter().zip(done);
    let mut offers: Vec<Offer> = all
        .map(|((wants, gives), done)| Offer {
            wants: stack(*wants),
            gives: stack(*gives),
            levels: 0,
            left: MOST_TRADES.saturating_sub(*done),
        })
        .collect();
    for offer in &mut offers {
        if offer.gives.block == EnchantedBook {
            offer.gives.levels = world::random_book(luck);
            let powers = EnchantedBook.powers_at(offer.gives.levels);
            let level: u32 = powers.iter().map(|(_, level)| *level as u32).sum();
            // The best ones at their first level are not cheap.
            offer.wants.count = 8 + 6 * level + luck / 7 % 12;
        }
    }
    offers
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn librarians_sell_one_book_for_what_fits_in_a_slot() {
        for luck in 0..5000 {
            let offers = offers(AnimalKind::Librarian, &[0; 4], luck);
            let book = &offers[3];
            assert!(book.gives.is_enchanted());
            assert!((14..=64).contains(&book.wants.count));
        }
        assert_eq!(AnimalKind::with_job(5), AnimalKind::Librarian);
        assert_eq!(AnimalKind::Librarian.job(), Some(5));
        assert_eq!(AnimalKind::Golem.job(), None);
    }
}
