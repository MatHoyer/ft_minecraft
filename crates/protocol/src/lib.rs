//! What the client and the server say to each other.

mod stack;
mod wire;

pub use stack::{Forged, Stack, forge, stack_name};

use glam::{DVec3, IVec2, IVec3};
use world::{Block, Column};

use wire::wire;
pub use wire::{Wire, receive, send};

/// Changes when old clients can't talk to new servers anymore.
pub const VERSION: u32 = 7;
pub const DEFAULT_PORT: u16 = 4242;
/// How often the server sends news, and the client its position.
pub const TICKS_PER_SECOND: u32 = 20;
/// How far players can touch blocks and hit others, in blocks.
pub const REACH: f64 = 5.0;
pub const EYE_HEIGHT: f64 = 1.62;
pub const INVENTORY_SLOTS: usize = 36;
/// The first ones can be held.
pub const HAND_SLOTS: usize = 9;
/// After the inventory come the 9 cells of the crafting grid, what it makes,
/// what the mouse carries, then the input, fuel and output of a furnace,
/// what is in a chest, the armor, from head to feet, and the other hand.
pub const GRID_START: usize = INVENTORY_SLOTS;
/// The two things on an anvil, in the crafting grid.
pub const FORGED_SLOTS: [usize; 2] = [GRID_START + 3, GRID_START + 5];
pub const RESULT_SLOT: usize = GRID_START + 9;
pub const CARRIED_SLOT: usize = RESULT_SLOT + 1;
pub const FURNACE_START: usize = CARRIED_SLOT + 1;
pub const CHEST_START: usize = FURNACE_START + 3;
pub const CHEST_SLOTS: usize = 27;
/// Two chests can be open together.
pub const ARMOR_START: usize = CHEST_START + 2 * CHEST_SLOTS;
pub const OFF_HAND: usize = ARMOR_START + 4;
pub const SHOWN_SLOTS: usize = OFF_HAND + 1;
/// A click next to the inventory: throws what the mouse carries.
pub const OUTSIDE: u8 = 255;
pub const MAX_HEALTH: u8 = 20;
/// In letters, of what someone says at once.
pub const LONGEST_TEXT: usize = 200;

/// The longest valid messages, in bytes.
pub const MAX_CLIENT_MESSAGE: u32 = 1024;
pub const MAX_SERVER_MESSAGE: u32 = 4 * 1024 * 1024;

wire! {
    pub enum ToServer {
        /// First, unless there is a password.
        Join { version: u32, name: String },
        Move { position: DVec3, yaw: f32, pitch: f32 },
        Break { block: IVec3 },
        /// Puts a block from an inventory slot there, `against` the one that was
        /// clicked, on its upper half or not.
        Place { block: IVec3, slot: u8, against: IVec3, is_high: bool },
        /// Uses what is in hand on a block: a hoe, bone meal, an empty bucket,
        /// or a lighter on TNT.
        UseOn { block: IVec3 },
        /// An arrow with the bow in hand, drawn from 0 to 1, or an ender pearl.
        Shoot { power: f32 },
        /// Takes another slot in hand.
        Hold { slot: u8 },
        /// In the inventory screen.
        Click { slot: u8, click: Click },
        /// In creative mode: as many as fit, one, or straight to the inventory.
        Pick { block: Block, click: Click },
        /// Opens the screen of a crafting table, a furnace or a chest.
        /// Also opens and closes doors, and sleeps in beds.
        Open { block: IVec3 },
        /// Closes the inventory screen.
        Close { },
        /// Throws one away, for someone else to take.
        Drop { slot: u8 },
        /// Moves the arm. With a target, also hits it.
        Swing { target: u32 },
        /// Uses what is in hand on an animal, or talks to a villager.
        Use { target: u32 },
        /// With the villager, or the enchanting table, whose offers are shown.
        Trade { offer: u8 },
        /// Takes a bite of what is in a slot.
        Eat { slot: u8 },
        /// Puts on the armor in a slot.
        Wear { slot: u8 },
        /// Exchanges what is in both hands.
        SwapHands { },
        /// Holds their shield up, or not anymore.
        Guard { up: bool },
        /// Touched the ground after falling this many blocks.
        Land { blocks: f32 },
        /// Opened their wings, or closed them.
        Glide { gliding: bool },
        /// Where the boat they row points, before each move.
        Steer { yaw: f32 },
        /// Pushes the minecart they are in, or stops.
        Lean { forward: bool },
        /// Gets out of the boat.
        Leave { },
        /// On a sign.
        Write { block: IVec3, text: String },
        /// To everyone, or a command after a `/`.
        Say { text: String },
        /// Before joining, if the player typed one.
        Password { text: String },
        /// Before joining: proves that a name is ours. The first one seen with it wins.
        Key { text: String },
        /// What to call the thing on the anvil.
        Rename { text: String },
    }

    pub enum ToClient {
        /// Always first.
        Welcome { id: u32, position: DVec3 },
        /// Refused to join, or thrown out.
        Goodbye { reason: String },
        Column { position: IVec2, column: Column },
        Unload { position: IVec2 },
        Block { position: IVec3, block: Block },
        /// What a sign says.
        Sign { position: IVec3, text: String },
        /// They may write on this one now.
        AskSign { position: IVec3 },
        /// Everything that moves around the player.
        Entities { entities: Vec<Entity> },
        /// SHOWN_SLOTS of them.
        Inventory { slots: Vec<Stack> },
        /// Of the open furnace or brewing stand: the fire left and the work done, up to 255.
        Furnace { fire: u8, done: u8 },
        /// Of a villager: opens their screen.
        Offers { offers: Vec<Offer>, is_beacon: bool },
        Health { health: u8 },
        /// And how much of the next level is done, up to 255.
        Experience { level: u32, part: u8 },
        /// Out of 20 too.
        Hunger { food: u8 },
        /// Under water, out of 10.
        Breath { bubbles: u8 },
        /// All that works on the player.
        Effects { effects: Vec<Affected> },
        /// Broke there.
        Splash { position: IVec3, potion: Block },
        /// Whether the player is on fire.
        Burn { burning: bool },
        /// Puts the player somewhere else: after dying, or an impossible move.
        Teleport { position: DVec3 },
        /// In this boat or minecart or on this horse now, steering it or not, or out
        /// of it if there is `NO_TARGET`. `ahead` is for `seat`, and `height` above
        /// that. `speed` is the one of a horse, in blocks per second, or 0.
        Ride {
            boat: u32,
            rows: bool,
            ahead: f32,
            height: f32,
            speed: f32,
            position: DVec3,
            yaw: f32,
        },
        /// Adds speed to the player: they were hit.
        Push { velocity: DVec3 },
        Players { names: Vec<String> },
        Sound { noise: Noise, position: DVec3 },
        /// Something to show for a moment.
        Message { text: String },
        /// By someone, or about them.
        Said { line: String },
        /// Whether they can fly, and nothing hurts nor runs out.
        Mode { creative: bool },
        /// Seconds since the sun rose, now and then: clients count alone in between.
        Time { seconds: f64 },
        Weather { rains: bool, thunders: bool },
        Lightning { position: DVec3 },
        /// The biome the player is in now, for the music.
        Biome { number: u8 },
        /// What is left of the dragon or of a wither, up to 255. 0 without one.
        Boss { left: u8, is_wither: bool },
        /// Where the world starts, for compasses.
        Spawn { position: DVec3 },
    }

    pub enum Click {
        Left { },
        Right { },
        Shift { },
    }

    pub enum Noise {
        Break { },
        Place { },
        Pickup { },
        Attack { },
        Hurt { },
        Groan { },
        Hiss { },
        Explosion { },
        Bleat { },
        Bark { },
        Moo { },
        Oink { },
        Cluck { },
        Eat { },
        Shoot { },
        Thud { },
        Rattle { },
        Chirp { },
        Warp { },
        Moan { },
        Snort { },
        Squish { },
        Hum { },
        Chime { },
        Splash { },
        Roar { },
        Cackle { },
        Meow { },
        /// Of a note block, see `world::Instrument`.
        Note { note: u8, instrument: u8 },
    }

    pub enum Species {
        /// Its place in `world::COLORS`.
        Sheep { color: u8 },
        Cow { },
        Pig { },
        Chicken { },
        Villager { job: u8 },
        Golem { },
        /// `collar` is like the color of sheep, for tame ones. The tail shows
        /// their health.
        Wolf { tame: bool, sitting: bool, angry: bool, collar: u8, health: u8 },
        /// `coat` is a number up to 4.
        Horse { coat: u8, saddled: bool, armor: Block },
        /// `coat` is a number up to 5, `collar` is like the one of wolves.
        Cat { coat: u8, tame: bool, sitting: bool, collar: u8 },
        SnowGolem { },
        /// `coat` is a number up to 5.
        Fish { coat: u8 },
        Squid { },
        PolarBear { angry: bool },
        /// White ones live in the snow.
        Fox { white: bool },
        /// `pollen`: comes back from a flower.
        Bee { angry: bool, pollen: bool },
    }

    pub enum EntityKind {
        /// Only what they wear and hold is seen when they are hidden.
        Player {
            held: Block,
            other: Block,
            armor: Armor,
            guards: bool,
            hidden: bool,
            gliding: bool,
            sitting: bool,
        },
        Zombie { gear: Gear },
        /// Swells when about to explode.
        Creeper { swelling: bool, charged: bool },
        Skeleton { gear: Gear },
        /// Nothing in hand, or a potion while drinking.
        Witch { held: Block },
        Spider { },
        /// Air when it carries nothing.
        Enderman { angry: bool, held: Block },
        Piglin { angry: bool },
        Ghast { shooting: bool },
        Blaze { },
        Slime { size: u8 },
        Shulker { open: bool },
        /// Of a shulker: follows who it is for.
        Bullet { },
        Fireball { big: bool },
        Dragon { },
        /// Heals the dragon.
        Crystal { },
        Boat { },
        Minecart { },
        /// At the end of the line of this player.
        Bobber { owner: u32 },
        /// Of the dragon: flies, then becomes a cloud.
        Breath { },
        Cloud { },
        Orb { },
        Arrow { },
        Item { block: Block },
        /// A whole one, that falls.
        Block { block: Block },
        Animal { species: Species, shorn: bool, young: bool, loving: bool },
        WitherSkeleton { },
        /// Nothing hurts it while it grows.
        Wither { growing: bool },
        /// Of a wither: explodes.
        Skull { },
        ChestMinecart { },
        Silverfish { },
        /// A skeleton of the snow, a zombie of the desert, and a spider of mines.
        Stray { gear: Gear },
        Husk { gear: Gear },
        CaveSpider { },
        /// On a wall. `turn` is in eighths.
        Frame { held: Block, turn: u8 },
        ArmorStand { held: Block, armor: Armor },
        Drowned { gear: Gear },
        Trident { },
        /// From an animal to who holds it, 0 for a fence. It is where they are.
        Lead { animal: u32, holder: u32 },
        Phantom { },
    }
}

wire! {
    pub struct Entity {
        pub id: u32,
        pub kind: EntityKind,
        pub position: DVec3,
        pub yaw: f32,
        pub pitch: f32,
        /// These two go up by one each time it happens.
        pub swings: u8,
        pub hurts: u8,
        pub burning: bool,
        /// Shown above it, or empty.
        pub name: String,
    }

    /// Air for what isn't there.
    pub struct Armor {
        pub helmet: Block,
        pub chestplate: Block,
        pub leggings: Block,
        pub boots: Block,
    }

    /// Of a monster. Small ones are young.
    pub struct Gear {
        pub held: Block,
        pub armor: Armor,
        pub young: bool,
    }

    /// By a potion.
    pub struct Affected {
        /// Its place in `world::Effect::ALL`.
        pub effect: u8,
        pub level: u8,
        pub seconds: f32,
    }

    pub struct Offer {
        pub wants: Stack,
        pub gives: Stack,
        /// Of experience. Only enchanting needs some.
        pub levels: u32,
        /// How many times it can still be done.
        pub left: u8,
    }
}

pub const SIGN_LINES: usize = 4;
pub const SIGN_LETTERS: usize = 15;

/// What fits on a sign.
pub fn sign_text(text: &str) -> String {
    let lines = text.split('\n').take(SIGN_LINES).map(|line| {
        let letters = line.chars().filter(|letter| (' '..='~').contains(letter));
        letters.take(SIGN_LETTERS).collect::<String>()
    });
    lines.collect::<Vec<_>>().join("\n")
}

/// How far ahead of the middle of a boat people sit.
pub const FRONT_SEAT: f32 = 0.1;
pub const BACK_SEAT: f32 = -0.65;

/// From the middle of a boat or a minecart to someone in it.
pub fn seat(yaw: f32, ahead: f32) -> DVec3 {
    DVec3::new(yaw.sin() as f64, 0.0, -yaw.cos() as f64) * ahead as f64
}

/// Nobody: a swing that hits nothing.
pub const NO_TARGET: u32 = 0;

impl EntityKind {
    /// Of the monsters that can have some.
    pub fn gear(&self) -> Option<&Gear> {
        match self {
            Self::Zombie { gear }
            | Self::Husk { gear }
            | Self::Drowned { gear }
            | Self::Skeleton { gear }
            | Self::Stray { gear } => Some(gear),
            _ => None,
        }
    }
}

impl Default for Gear {
    fn default() -> Self {
        Self {
            held: Block::Air,
            armor: Armor {
                helmet: Block::Air,
                chestplate: Block::Air,
                leggings: Block::Air,
                boots: Block::Air,
            },
            young: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use world::Chunk;

    fn round_trip<T: Wire>(message: &T) -> T {
        let mut bytes = Vec::new();
        send(&mut bytes, message).unwrap();
        receive(&mut bytes.as_slice(), MAX_SERVER_MESSAGE).unwrap()
    }

    #[test]
    fn signs_only_have_what_fits() {
        assert_eq!(sign_text("Bob's\nhouse"), "Bob's\nhouse");
        assert_eq!(sign_text("a line that is too long\n"), "a line that is \n");
        assert_eq!(sign_text("1\n2\n\u{e9}\t3\n4\n5\n6"), "1\n2\n3\n4");
    }

    #[test]
    fn columns_survive_the_trip() {
        let mut column: Column = std::array::from_fn(|_| Arc::new(Chunk::filled(Block::Stone)));
        let place = IVec3::new(3, 4, 5);
        Arc::make_mut(&mut column[2]).set(place, Block::Fern);
        let sent = ToClient::Column {
            position: IVec2::new(-7, 9),
            column: column.clone(),
        };
        let ToClient::Column {
            position,
            column: received,
        } = round_trip(&sent)
        else {
            panic!("became another message");
        };
        assert_eq!(position, IVec2::new(-7, 9));
        for (a, b) in column.iter().zip(&received) {
            assert!(a.to_blocks() == b.to_blocks());
        }
    }

    #[test]
    fn nonsense_is_refused_without_crashing() {
        let mut random = 1u32;
        for length in 0..2000 {
            let bytes: Vec<u8> = (0..length)
                .map(|_| {
                    random = random.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    (random >> 24) as u8 % 12
                })
                .collect();
            let _ = ToServer::read(&mut bytes.as_slice());
            let _ = ToClient::read(&mut bytes.as_slice());
        }
        let far_too_long = u32::MAX.to_le_bytes();
        assert!(receive::<ToServer>(&mut far_too_long.as_slice(), 1024).is_err());
        let mut bytes = Vec::new();
        let position = DVec3::new(f64::NAN, 0.0, 0.0);
        send(
            &mut bytes,
            &ToServer::Move {
                position,
                yaw: 0.0,
                pitch: 0.0,
            },
        )
        .unwrap();
        assert!(receive::<ToServer>(&mut bytes.as_slice(), 1024).is_err());
    }
}
