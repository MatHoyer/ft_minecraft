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
        AnimalKind::Sheep
        | AnimalKind::Cow
        | AnimalKind::Pig
        | AnimalKind::Chicken
        | AnimalKind::Golem
        | AnimalKind::SnowGolem
        | AnimalKind::Fish
        | AnimalKind::Squid
        | AnimalKind::Wolf
        | AnimalKind::Cat
        | AnimalKind::Horse => &[],
    }
}

/// `done` counts how many times each one was used.
pub fn offers(kind: AnimalKind, done: &[u8; 4]) -> Vec<Offer> {
    let stack = |(block, count)| Stack::new(block, count);
    let all = trades(kind).iter().zip(done);
    all.map(|((wants, gives), done)| Offer {
        wants: stack(*wants),
        gives: stack(*gives),
        levels: 0,
        left: MOST_TRADES.saturating_sub(*done),
    })
    .collect()
}
