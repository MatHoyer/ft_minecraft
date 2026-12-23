//! Sheep, cows, pigs, chickens, wolves, cats and horses. They live in herds, and stay in the world for
//! good. And villagers, who mostly do the same.

use glam::{DVec3, IVec3};
use protocol::{Entity, EntityKind, Noise, Offer, Species, Wire};
use world::{Block, Body, COLORS, Motion, World};

use worldgen::JOBS;

const LIBRARIAN: u8 = JOBS - 1;

use crate::{game::Lead, trades};

const WALK_SPEED: f64 = 1.0;
const FLEE_SPEED: f64 = 3.6;
/// Of golems after a monster.
const GUARD_SPEED: f64 = 3.8;
/// Of wolves: as fast as someone who runs.
const WOLF_SPEED: f64 = 6.0;
/// One can run away from them.
const BEAR_SPEED: f64 = 5.0;
const HEALTH_OF_TAME_WOLVES: u8 = 20;
/// Of cats.
pub const CAT_COATS: u8 = 6;
/// Of the cats of witches.
pub const BLACK_COAT: u8 = 1;
const SECONDS_OF_FEAR: f64 = 5.0;
/// Sheep eat some grass this often, which gives them wool again.
const SECONDS_BETWEEN_MEALS: f64 = 50.0;
/// After being fed, they look for each other during this time.
const SECONDS_OF_LOVE: f64 = 30.0;
const SECONDS_BETWEEN_YOUNG: f64 = 300.0;
const SECONDS_TO_GROW_UP: f64 = 1200.0;
/// How far they see each other, and food in hands.
pub const SIGHT: f64 = 9.0;
const SECONDS_BETWEEN_CALLS: f64 = 40.0;
const SECONDS_BETWEEN_EGGS: f64 = 400.0;
/// Before villagers have everything again.
const SECONDS_BETWEEN_TRADES: f64 = 600.0;

/// Chickens fall slowly.
const FLUTTER_SPEED: f64 = 2.0;
/// Of fish: looks.
const FISH_COATS: u8 = 5;
const SWIM_SPEED: f64 = 1.5;
/// When they are afraid.
const DART_SPEED: f64 = 4.0;
const SECONDS_BETWEEN_WAYS: f64 = 3.0;
/// Out of water, they lose some health this often.
const SECONDS_TO_DRY: f64 = 4.0;
/// Of horses: looks, and speeds.
const COATS: u8 = 5;
const SPEEDS: u8 = 5;
/// Food doesn't make a wild one trust people more than this.
const SHYEST: u8 = 5;
/// Of a wild one with someone on it.
const BUCK_SPEED: f64 = 4.5;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AnimalKind {
    Sheep,
    Cow,
    Pig,
    Chicken,
    // See `job`.
    Farmer,
    Smith,
    Butcher,
    Fletcher,
    Cleric,
    /// Guards them.
    Golem,
    /// Wild, or with an owner: see `game::wolves`.
    Wolf,
    /// Wild, or with an owner: see `game::horses`.
    Horse,
    /// Wild, or with an owner, like wolves. Creepers fear them.
    Cat,
    /// Throws snowballs at monsters: see `game::golems`.
    SnowGolem,
    /// These two never leave water, see `game::sea`.
    Fish,
    Squid,
    /// A villager too.
    Librarian,
    /// See `game::wild`.
    PolarBear,
    Fox,
    /// See `game::bees`.
    Bee,
}

impl AnimalKind {
    pub const ALL: [Self; 20] = [
        Self::Sheep,
        Self::Cow,
        Self::Pig,
        Self::Chicken,
        Self::Farmer,
        Self::Smith,
        Self::Butcher,
        Self::Fletcher,
        Self::Cleric,
        Self::Golem,
        Self::Wolf,
        Self::Horse,
        Self::Cat,
        Self::SnowGolem,
        Self::Fish,
        Self::Squid,
        Self::Librarian,
        Self::PolarBear,
        Self::Fox,
        Self::Bee,
    ];
    /// The first of `ALL`, those who live in fields.
    pub const HERDS: usize = 4;

    pub fn with_job(job: u8) -> Self {
        // The last job came after other animals.
        match job % JOBS {
            LIBRARIAN => Self::Librarian,
            job => Self::ALL[Self::HERDS + job as usize],
        }
    }

    /// Only villagers have one.
    pub fn job(self) -> Option<u8> {
        if self == Self::Librarian {
            return Some(LIBRARIAN);
        }
        (self as u8)
            .checked_sub(Self::HERDS as u8)
            .filter(|job| *job < LIBRARIAN)
    }

    /// Stays around its home.
    pub fn has_home(self) -> bool {
        self.job().is_some() || matches!(self, Self::Golem | Self::Bee)
    }

    /// Follows its owner, or sits.
    pub fn is_pet(self) -> bool {
        matches!(self, Self::Wolf | Self::Cat)
    }

    /// Goes after who hurt it.
    pub fn fights(self) -> bool {
        matches!(self, Self::Wolf | Self::PolarBear | Self::Bee)
    }

    /// Follows who holds it, and breeds with it.
    pub fn eats(self, food: Block) -> bool {
        // Some eat nothing: empty hands are not food.
        food != Block::Air && (food == self.food() || self == Self::Bee && food.is_flower())
    }

    pub fn swims(self) -> bool {
        matches!(self, Self::Fish | Self::Squid)
    }

    fn health(self) -> u8 {
        match self {
            Self::Sheep | Self::Wolf => 8,
            Self::Cow | Self::Pig | Self::Cat | Self::Squid => 10,
            Self::Fish => 3,
            Self::Chicken | Self::SnowGolem => 4,
            Self::Farmer
            | Self::Smith
            | Self::Butcher
            | Self::Fletcher
            | Self::Cleric
            | Self::Librarian => 20,
            Self::PolarBear => 30,
            Self::Fox | Self::Bee => 10,
            Self::Golem => 100,
            Self::Horse => 24,
        }
    }

    /// What it follows, and what makes it breed.
    pub fn food(self) -> Block {
        match self {
            Self::Sheep | Self::Cow => Block::Wheat,
            Self::Pig => Block::Carrot,
            Self::Chicken => Block::Seeds,
            Self::Farmer
            | Self::Smith
            | Self::Butcher
            | Self::Fletcher
            | Self::Cleric
            | Self::Librarian => Block::Emerald,
            Self::Golem => Block::IronIngot,
            // Only makes friends. See `feed`.
            Self::Wolf => Block::Bone,
            Self::Horse => Block::GoldenCarrot,
            Self::Cat => Block::RawFish,
            // Only follows it. See `feed`.
            Self::SnowGolem => Block::Snowball,
            // Nothing: nobody can feed them.
            Self::Fox => Block::SweetBerries,
            // Or any other flower, see `eats`.
            Self::Bee => Block::RedFlower,
            Self::Fish | Self::Squid | Self::PolarBear => Block::Air,
        }
    }

    /// Half its width, and its height.
    fn size(self) -> (f64, f64) {
        match self {
            Self::Sheep => (0.45, 1.3),
            Self::Cow => (0.45, 1.4),
            Self::Pig => (0.45, 0.9),
            Self::Wolf => (0.3, 0.85),
            Self::PolarBear => (0.7, 1.4),
            Self::Fox => (0.3, 0.7),
            Self::Bee => (0.3, 0.5),
            Self::Chicken => (0.2, 0.7),
            Self::Farmer
            | Self::Smith
            | Self::Butcher
            | Self::Fletcher
            | Self::Cleric
            | Self::Librarian => (0.3, 1.9),
            Self::Golem => (0.6, 2.7),
            Self::Horse => (0.65, 1.6),
            Self::Cat => (0.25, 0.65),
            Self::SnowGolem => (0.35, 1.9),
            Self::Fish => (0.2, 0.3),
            Self::Squid => (0.35, 0.8),
        }
    }
}

/// What wolves eat.
const MEATS: [Block; 9] = [
    Block::RawBeef,
    Block::CookedBeef,
    Block::RawPork,
    Block::CookedPork,
    Block::RawMutton,
    Block::CookedMutton,
    Block::RawChicken,
    Block::CookedChicken,
    Block::RottenFlesh,
];

/// What an animal did during a tick.
#[derive(Debug, PartialEq)]
pub enum Act {
    Nothing,
    /// Makes its noise.
    Call,
    /// The grass there is gone.
    Eat(IVec3),
    /// An egg.
    Lay,
}

pub struct Animal {
    pub id: u32,
    pub kind: AnimalKind,
    pub body: Body,
    pub yaw: f32,
    pub health: u8,
    hurts: u8,
    pub is_shorn: bool,
    /// Of the wool or the collar, in `world::COLORS`. Of horses: their coat, and
    /// how fast they are, see `gallop`.
    color: u8,
    /// Of cats. Of foxes: 1 for white ones.
    pub coat: u8,
    until_meal: f64,
    /// Seconds left.
    love: f64,
    until_young: f64,
    /// Seconds before it is an adult.
    youth: f64,
    /// Seconds left running away, and from where.
    fear: f64,
    danger: DVec3,
    /// Of what swims: where it goes. Of bees: the place they want to be at.
    pub way: DVec3,
    age: f64,
    /// Villagers never go far from it.
    pub home: DVec3,
    /// How many times each of their trades was done.
    // shortcut: forgotten when the server stops, save them if people abuse it.
    trades: [u8; 4],
    /// Of golems and wolves: the number of who they are after, where what
    /// they run to is, and the seconds before they can hit again.
    pub enemy: Option<u32>,
    pub prey: Option<DVec3>,
    pub until_hit: f64,
    pub swings: u8,
    /// Of wolves and horses: a name, empty when wild.
    pub owner: String,
    pub is_sitting: bool,
    /// Of horses: the number of who is on it, how much it is used to people, and
    /// the seconds before it decides. Of bees: the seconds on their flower, or
    /// before the next one when negative.
    pub rider: Option<u32>,
    pub is_saddled: bool,
    /// Of horses: their armor, or air.
    pub barding: Block,
    pub temper: u8,
    pub doubt: f64,
    /// From a name tag, or empty.
    pub name: String,
    pub lead: Option<Lead>,
    /// Of bees: what they carry, the flower they go to, and whether they are in
    /// their hive, where nobody sees them.
    pub has_pollen: bool,
    pub flower: Option<IVec3>,
    pub is_inside: bool,
}

/// Added to the kind of those who have a name, which comes last: older worlds have none.
const NAMED: u8 = 0x80;
/// The same for those with a lead, which comes after the name.
const LED: u8 = 0x40;

impl Animal {
    pub fn new(id: u32, kind: AnimalKind, position: DVec3) -> Self {
        let (half_width, height) = kind.size();
        Self {
            id,
            kind,
            body: Body::new(position, half_width, height),
            yaw: 0.0,
            health: kind.health(),
            hurts: 0,
            is_shorn: false,
            color: 0,
            coat: 0,
            until_meal: SECONDS_BETWEEN_MEALS * (id % 8 + 1) as f64 / 8.0,
            love: 0.0,
            until_young: 0.0,
            youth: 0.0,
            fear: 0.0,
            danger: DVec3::ZERO,
            way: DVec3::ZERO,
            // Not all together.
            age: (id % 40) as f64,
            home: position,
            trades: [0; 4],
            enemy: None,
            prey: None,
            until_hit: 0.0,
            swings: 0,
            owner: String::new(),
            is_sitting: false,
            rider: None,
            is_saddled: false,
            barding: Block::Air,
            temper: 0,
            doubt: 0.0,
            name: String::new(),
            lead: None,
            has_pollen: false,
            flower: None,
            is_inside: false,
        }
    }

    /// Most sheep are white. `luck` is any number.
    pub fn with_luck(mut self, luck: u32) -> Self {
        if self.kind == AnimalKind::Sheep {
            let natural = match luck % 1000 {
                0..50 => Block::BlackWool,
                50..100 => Block::GrayWool,
                100..150 => Block::LightGrayWool,
                150..180 => Block::BrownWool,
                180..182 => Block::PinkWool,
                _ => Block::Wool,
            };
            self.color = natural.color().unwrap_or(0) as u8;
        } else if self.kind == AnimalKind::Horse {
            self.color = (luck % (COATS * SPEEDS) as u32) as u8;
        } else if self.kind == AnimalKind::Cat {
            self.coat = (luck % CAT_COATS as u32) as u8;
        } else if self.kind == AnimalKind::Fish {
            self.coat = (luck % FISH_COATS as u32) as u8;
        }
        self
    }

    /// Comes and goes with players, and is not saved.
    pub fn is_passing(&self) -> bool {
        self.kind.swims() && self.name.is_empty() && self.lead.is_none()
    }

    pub fn is_tame(&self) -> bool {
        !self.owner.is_empty()
    }

    /// Goes where its rider wants.
    pub fn is_steered(&self) -> bool {
        self.rider.is_some() && self.is_tame() && self.is_saddled
    }

    /// The speed of a horse, in blocks per second: some are faster.
    pub fn gallop(&self) -> f32 {
        8.0 + (self.color / COATS) as f32
    }

    pub fn wool(&self) -> Block {
        let color = COLORS.get(self.color as usize);
        color.map_or(Block::Wool, |color| color.wool)
    }

    /// Returns false if nothing changes.
    pub fn dye(&mut self, dye: Block) -> bool {
        let color = dye.dyes().map(|color| color as u8);
        let is_collar = self.kind.is_pet() && self.is_tame();
        let is_new = is_collar || self.kind == AnimalKind::Sheep && !self.is_shorn;
        match color.filter(|color| is_new && *color != self.color) {
            Some(color) => self.color = color,
            None => return false,
        }
        true
    }

    pub fn hurt(&mut self, damage: u8, from: DVec3) {
        let damage = match self.barding.horse_armor() {
            Some((_, points)) if damage > 0 => world::soften(damage, points),
            _ => damage,
        };
        self.health = self.health.saturating_sub(damage);
        self.hurts = self.hurts.wrapping_add(1);
        if self.kind == AnimalKind::Golem {
            // Too heavy, and afraid of nothing.
            return;
        }
        self.is_sitting = false;
        let is_brave = matches!(
            self.kind,
            AnimalKind::Wolf | AnimalKind::SnowGolem | AnimalKind::PolarBear | AnimalKind::Bee
        );
        if !is_brave || self.is_young() {
            self.fear = SECONDS_OF_FEAR;
            self.danger = from;
        }
        let away = (self.body.position - from).with_y(0.0).normalize_or_zero();
        self.body.velocity = away * 7.0 + DVec3::Y * 4.0;
    }

    /// Of wild cats: runs away from someone.
    pub fn avoid(&mut self, someone: DVec3) {
        self.fear = 1.0;
        self.danger = someone;
    }

    /// Once every few seconds of its life, `seconds` being the length of a tick.
    pub fn is_time(&self, every: f64, seconds: f64) -> bool {
        (self.age / every) as u64 != ((self.age + seconds) / every) as u64
    }

    pub fn is_young(&self) -> bool {
        self.youth > 0.0
    }

    pub fn when_young(mut self) -> Self {
        self.youth = SECONDS_TO_GROW_UP;
        self
    }

    pub fn tame(&mut self, owner: &str) {
        self.owner = owner.into();
        self.is_sitting = true;
        if self.kind == AnimalKind::Wolf {
            self.health = HEALTH_OF_TAME_WOLVES;
        }
        self.color = Block::RedWool.color().unwrap_or(0) as u8;
    }

    /// Returns false if it doesn't want this.
    pub fn feed(&mut self, food: Block) -> bool {
        if self.kind == AnimalKind::Horse && matches!(food, Block::Wheat | Block::Apple) {
            let is_hurt = self.health < self.kind.health();
            let is_shy = !self.is_tame() && self.temper < SHYEST;
            self.health = (self.health + 3).min(self.kind.health());
            self.temper += is_shy as u8;
            return is_hurt || is_shy;
        }
        if self.kind == AnimalKind::Horse && food == Block::HayBale {
            let is_hurt = self.health < self.kind.health();
            self.health = (self.health + 20).min(self.kind.health());
            return is_hurt;
        }
        if self.kind == AnimalKind::Horse && !self.is_tame() {
            return false;
        }
        if self.kind == AnimalKind::Cat && food == self.kind.food() {
            if !self.is_tame() {
                return false;
            }
            if self.health < self.kind.health() {
                self.health = (self.health + 2).min(self.kind.health());
                return true;
            }
        }
        if self.kind == AnimalKind::Wolf {
            let is_meat = MEATS.contains(&food) && !self.owner.is_empty();
            let Some(food) = food.food().filter(|_| is_meat) else {
                return false;
            };
            if self.health < HEALTH_OF_TAME_WOLVES {
                self.health = (self.health + food.points).min(HEALTH_OF_TAME_WOLVES);
                return true;
            }
        } else if !self.kind.eats(food)
            || self.kind.job().is_some()
            || self.kind == AnimalKind::SnowGolem
        {
            return false;
        }
        if self.kind == AnimalKind::Golem {
            let is_hurt = self.health < self.kind.health();
            self.health = (self.health + 25).min(self.kind.health());
            return is_hurt;
        }
        if self.is_young() {
            self.youth *= 0.9;
            return true;
        }
        let is_ready = self.until_young <= 0.0 && self.love <= 0.0;
        if is_ready {
            self.love = SECONDS_OF_LOVE;
        }
        is_ready
    }

    pub fn offers(&self) -> Vec<Offer> {
        // Where they live decides which book they sell: always the same.
        let home = self.home.floor().as_ivec3();
        let luck = home.x.wrapping_mul(73_856_093) ^ home.z.wrapping_mul(19_349_663);
        trades::offers(self.kind, &self.trades, luck as u32 >> 4)
    }

    pub fn count_trade(&mut self, offer: usize) {
        if let Some(done) = self.trades.get_mut(offer) {
            *done += 1;
        }
    }

    pub fn is_loving(&self) -> bool {
        self.love > 0.0
    }

    pub fn is_looking_for(&self, other: &Self) -> bool {
        self.love > 0.0 && other.love > 0.0 && self.kind == other.kind && self.id != other.id
    }

    /// The young of two animals close to each other.
    pub fn child_with(&mut self, other: &mut Self, id: u32) -> Option<Self> {
        let is_close = self.body.position.distance(other.body.position) < 1.8;
        if !self.is_looking_for(other) || !is_close {
            return None;
        }
        let other_color = other.color;
        for parent in [&mut *self, &mut *other] {
            parent.love = 0.0;
            parent.until_young = SECONDS_BETWEEN_YOUNG;
        }
        let mut child = Self::new(id, self.kind, self.body.position);
        child.color = if id.is_multiple_of(2) {
            self.color
        } else {
            other_color
        };
        child.owner = self.owner.clone();
        child.coat = if id.is_multiple_of(4) {
            self.coat
        } else {
            other.coat
        };
        child.youth = SECONDS_TO_GROW_UP;
        Some(child)
    }

    /// Returns false if there is no wool to take.
    pub fn shear(&mut self) -> bool {
        let had_wool = self.kind == AnimalKind::Sheep && !self.is_shorn && !self.is_young();
        if had_wool {
            self.is_shorn = true;
        }
        had_wool
    }

    /// What it leaves behind.
    pub fn loot(&self, luck: u32) -> [(Block, u32); 2] {
        if self.is_young() {
            return [(Block::Air, 0); 2];
        }
        let (few, many) = (luck % 3, 1 + luck / 3 % 3);
        match self.kind {
            AnimalKind::Sheep => [
                (Block::RawMutton, 1 + luck % 2),
                (self.wool(), !self.is_shorn as u32),
            ],
            AnimalKind::Cow => [(Block::RawBeef, many), (Block::Leather, few)],
            AnimalKind::Pig => [(Block::RawPork, many), (Block::Air, 0)],
            AnimalKind::Chicken => [(Block::RawChicken, 1), (Block::Feather, few)],
            AnimalKind::Cat => [(Block::String, few), (Block::Air, 0)],
            AnimalKind::SnowGolem => [(Block::Snowball, luck % 16), (Block::Air, 0)],
            AnimalKind::Fish => [
                (Block::RawFish, 1),
                (Block::Bone, luck.is_multiple_of(20) as u32),
            ],
            AnimalKind::Squid => [(Block::InkSac, many), (Block::Air, 0)],
            AnimalKind::PolarBear => [(Block::RawFish, few), (Block::Air, 0)],
            AnimalKind::Golem => [(Block::IronIngot, 2 + many), (Block::RedFlower, few)],
            AnimalKind::Horse => [
                (Block::Leather, few),
                (Block::Saddle, self.is_saddled as u32),
            ],
            _ => [(Block::Air, 0); 2],
        }
    }

    pub fn call(&self) -> Noise {
        match self.kind {
            AnimalKind::Sheep => Noise::Bleat {},
            AnimalKind::Cow => Noise::Moo {},
            AnimalKind::Pig => Noise::Oink {},
            AnimalKind::Chicken => Noise::Cluck {},
            AnimalKind::Golem | AnimalKind::SnowGolem => Noise::Thud {},
            AnimalKind::Wolf | AnimalKind::Fox => Noise::Bark {},
            AnimalKind::Cat => Noise::Meow {},
            AnimalKind::Horse | AnimalKind::PolarBear => Noise::Snort {},
            AnimalKind::Fish | AnimalKind::Squid => Noise::Splash {},
            _ => Noise::Hum {},
        }
    }

    /// In any direction, as long as there is water ahead.
    fn swim(&mut self, world: &World, changes: bool) -> DVec3 {
        let middle = self.body.position + DVec3::Y * self.body.height * 0.5;
        if self.fear > 0.0 {
            let away = (self.body.position - self.danger).normalize_or(DVec3::X);
            self.way = away.with_y(away.y.clamp(-0.4, 0.4));
        } else if changes || self.way == DVec3::ZERO {
            let choice = self.id as f64 * 7.3 + (self.age / SECONDS_BETWEEN_WAYS).floor() * 2.4;
            let rise = (choice * 1.7).sin() * 0.35;
            self.way = DVec3::new(choice.cos(), rise, choice.sin());
        }
        let far = self.body.half_width + 0.6;
        let is_open = |way: DVec3| {
            let ahead = middle + way * far;
            world.block(ahead.floor().as_ivec3()).is_water()
        };
        // Around until there is a way.
        for _ in 0..4 {
            if is_open(self.way) {
                let speed = if self.fear > 0.0 {
                    DART_SPEED
                } else {
                    SWIM_SPEED
                };
                return self.way * speed;
            }
            self.way = glam::DQuat::from_rotation_y(1.9) * self.way.with_y(-self.way.y);
        }
        // At the surface, or at the bottom.
        let up = if is_open(DVec3::Y) { 0.5 } else { -0.5 };
        DVec3::Y * up
    }

    /// Of bees: toward someone, a flower or their hive, or around it.
    fn hover(&self, goal: Option<DVec3>) -> DVec3 {
        let is_angry = self.prey.is_some();
        let turn = self.age * 0.5 + self.id as f64;
        let around = self.home + DVec3::new(turn.cos() * 3.0, 1.0, turn.sin() * 3.0);
        let wanted = Some(self.way).filter(|way| *way != DVec3::ZERO);
        let above = |place: DVec3| place + DVec3::Y;
        let goal = self.prey.or(goal).map(above).or(wanted).unwrap_or(around);
        let toward = goal - self.body.position;
        let speed: f64 = if is_angry { 6.0 } else { 2.5 };
        let bob = DVec3::Y * (self.age * 3.0 + self.id as f64).sin() * 0.25;
        // Over what is in the way.
        let climb = if self.body.blocked { 2.5 } else { 0.0 };
        toward.normalize_or_zero() * speed.min(toward.length() * 3.0) + bob + DVec3::Y * climb
    }

    /// `goal` is another animal to join, or food in someone's hand.
    pub fn tick(&mut self, world: &World, goal: Option<DVec3>, seconds: f64) -> Act {
        let before = self.age;
        for left in [&mut self.love, &mut self.until_young, &mut self.youth] {
            *left = (*left - seconds).max(0.0);
        }
        self.age += seconds;
        self.fear -= seconds;
        let walk = if self.is_steered() {
            DVec3::ZERO
        } else if self.rider.is_some() && !self.is_tame() {
            let angle = (self.age * 2.3).sin() * 2.5 + self.id as f64;
            DVec3::new(angle.cos(), 0.0, angle.sin()) * BUCK_SPEED
        } else if self.fear > 0.0 {
            let away = (self.body.position - self.danger).with_y(0.0);
            // Not in a straight line.
            let angle = (self.age * 1.5).sin() * 0.6;
            glam::DQuat::from_rotation_y(angle) * away.normalize_or(DVec3::X) * FLEE_SPEED
        } else if let Some(prey) = self.prey {
            let toward = (prey - self.body.position).with_y(0.0);
            self.yaw = (toward.x as f32).atan2(-toward.z as f32);
            let speed = match self.kind {
                AnimalKind::Wolf | AnimalKind::Fox => WOLF_SPEED,
                AnimalKind::PolarBear => BEAR_SPEED,
                _ => GUARD_SPEED,
            };
            // Close enough to throw something.
            let is_near = match self.kind {
                AnimalKind::SnowGolem => 7.0,
                _ => 1.4,
            };
            match toward.length() > is_near {
                true => toward.normalize() * speed,
                false => DVec3::ZERO,
            }
        } else if let Some(goal) = goal {
            let toward = (goal - self.body.position).with_y(0.0);
            let slow = WALK_SPEED * 1.5;
            let speed = match self.kind {
                // Runs when its owner is far.
                AnimalKind::Wolf | AnimalKind::Cat => toward.length().clamp(slow, WOLF_SPEED),
                _ => slow,
            };
            // Not into it.
            match toward.length() > 1.3 {
                true => toward.normalize() * speed,
                false => DVec3::ZERO,
            }
        } else if !self.owner.is_empty() {
            // Waits.
            DVec3::ZERO
        } else {
            // Another direction, or some grass to eat, every 5 seconds.
            let choice = (self.id as u64 * 7 + (self.age / 5.0) as u64 * 13) % 17;
            let angle = choice as f64 * 0.9;
            match choice {
                0..11 => DVec3::ZERO,
                _ => DVec3::new(angle.cos(), 0.0, angle.sin()) * WALK_SPEED,
            }
        };
        let passes = |every: f64| (before / every) as u64 != (self.age / every) as u64;
        let (turns, flops) = (passes(SECONDS_BETWEEN_WAYS), passes(0.6));
        let swims = self.kind.swims() && self.body.in_water;
        let walk = match self.kind.swims() {
            true if swims => self.swim(world, turns),
            true => DVec3::ZERO,
            false if self.kind == AnimalKind::Bee => self.hover(goal),
            false => walk,
        };
        if self.kind.swims() && !swims && flops && self.body.on_ground {
            self.body.velocity.y = 4.0;
        }
        if walk.with_y(0.0) != DVec3::ZERO {
            self.yaw = (walk.x as f32).atan2(-walk.z as f32);
        }
        let motion = Motion {
            walk,
            fly: swims || self.kind == AnimalKind::Bee,
            jump: self.body.in_water || self.body.blocked && walk != DVec3::ZERO,
            ..Default::default()
        };
        if self.is_steered() {
            self.body.soak(world);
        } else {
            self.body.step(world, motion, seconds);
        }
        if self.kind == AnimalKind::Chicken {
            self.body.velocity.y = self.body.velocity.y.max(-FLUTTER_SPEED);
        }

        let passes = |every: f64| (before / every) as u64 != (self.age / every) as u64;
        if self.body.in_lava && passes(0.5) {
            self.health = self.health.saturating_sub(4);
            self.hurts = self.hurts.wrapping_add(1);
        }
        if self.kind.swims() && !self.body.in_water && passes(SECONDS_TO_DRY) {
            self.health = self.health.saturating_sub(1);
            self.hurts = self.hurts.wrapping_add(1);
        }
        if passes(SECONDS_BETWEEN_TRADES) {
            self.trades = [0; 4];
        }
        let ground = (self.body.position - DVec3::Y * 0.5).floor().as_ivec3();
        self.until_meal -= seconds;
        if self.kind == AnimalKind::Sheep
            && self.until_meal <= 0.0
            && world.block(ground).is_grass()
        {
            self.until_meal = SECONDS_BETWEEN_MEALS;
            self.is_shorn = false;
            return Act::Eat(ground);
        }
        if self.kind == AnimalKind::Chicken && !self.is_young() && passes(SECONDS_BETWEEN_EGGS) {
            Act::Lay
        } else if passes(SECONDS_BETWEEN_CALLS) {
            Act::Call
        } else {
            Act::Nothing
        }
    }

    pub fn entity(&self) -> Entity {
        Entity {
            id: self.id,
            kind: EntityKind::Animal {
                species: match self.kind {
                    AnimalKind::Sheep => Species::Sheep { color: self.color },
                    AnimalKind::Cow => Species::Cow {},
                    AnimalKind::Pig => Species::Pig {},
                    AnimalKind::Chicken => Species::Chicken {},
                    AnimalKind::Golem => Species::Golem {},
                    AnimalKind::SnowGolem => Species::SnowGolem {},
                    AnimalKind::Fish => Species::Fish { coat: self.coat },
                    AnimalKind::Squid => Species::Squid {},
                    AnimalKind::PolarBear => Species::PolarBear {
                        angry: self.enemy.is_some(),
                    },
                    AnimalKind::Bee => Species::Bee {
                        angry: self.enemy.is_some(),
                        pollen: self.has_pollen,
                    },
                    AnimalKind::Fox => Species::Fox {
                        white: self.coat > 0,
                    },
                    AnimalKind::Wolf => Species::Wolf {
                        tame: !self.owner.is_empty(),
                        sitting: self.is_sitting,
                        angry: self.enemy.is_some(),
                        collar: self.color,
                        health: self.health,
                    },
                    AnimalKind::Horse => Species::Horse {
                        coat: self.color % COATS,
                        saddled: self.is_saddled,
                        armor: self.barding,
                    },
                    AnimalKind::Cat => Species::Cat {
                        coat: self.coat,
                        tame: self.is_tame(),
                        sitting: self.is_sitting,
                        collar: self.color,
                    },
                    kind => Species::Villager {
                        job: kind.job().unwrap_or(0),
                    },
                },
                shorn: self.is_shorn,
                young: self.is_young(),
                loving: self.love > 0.0,
            },
            position: self.body.position,
            yaw: self.yaw,
            pitch: 0.0,
            swings: self.swings,
            hurts: self.hurts,
            burning: self.body.in_lava,
            name: self.name.clone(),
        }
    }

    pub fn write(&self, out: &mut Vec<u8>) {
        let named = if self.name.is_empty() { 0 } else { NAMED };
        let led = if self.lead.is_some() { LED } else { 0 };
        (self.kind as u8 | named | led).write(out);
        self.body.position.write(out);
        self.health.write(out);
        // Together: worlds from before colors only have the first bit.
        (self.is_shorn as u8 | self.color << 1).write(out);
        self.until_young.write(out);
        self.youth.write(out);
        if self.kind.has_home() {
            self.home.write(out);
        }
        if self.kind.is_pet() {
            self.owner.write(out);
            self.is_sitting.write(out);
        }
        if matches!(self.kind, AnimalKind::Cat | AnimalKind::Fox) {
            self.coat.write(out);
        }
        if self.kind == AnimalKind::Horse {
            self.owner.write(out);
            // Together: older worlds only have the first bit.
            let worn = self.barding.horse_armor().map_or(0, |(place, _)| place + 1);
            (self.is_saddled as u8 | (worn as u8) << 1).write(out);
            self.temper.write(out);
        }
        if !self.name.is_empty() {
            self.name.write(out);
        }
        if let Some(lead) = &self.lead {
            lead.holder.write(out);
            lead.fence.write(out);
        }
    }

    pub fn read(id: u32, input: &mut &[u8]) -> Option<Self> {
        let number = u8::read(input)?;
        let kind = *AnimalKind::ALL.get((number & !NAMED & !LED) as usize)?;
        let mut animal = Self::new(id, kind, Wire::read(input)?);
        animal.health = Wire::read(input)?;
        let wool = u8::read(input)?;
        (animal.is_shorn, animal.color) = (wool & 1 == 1, wool >> 1);
        animal.until_young = Wire::read(input)?;
        animal.youth = Wire::read(input)?;
        if kind.has_home() {
            animal.home = Wire::read(input)?;
        }
        if kind.is_pet() {
            animal.owner = Wire::read(input)?;
            animal.is_sitting = Wire::read(input)?;
        }
        if matches!(kind, AnimalKind::Cat | AnimalKind::Fox) {
            animal.coat = Wire::read(input)?;
        }
        if kind == AnimalKind::Horse {
            animal.owner = Wire::read(input)?;
            let worn = u8::read(input)?;
            animal.is_saddled = worn & 1 == 1;
            let armor = (worn as usize >> 1).checked_sub(1);
            let armor = armor.and_then(|place| world::HORSE_ARMORS.get(place));
            animal.barding = armor.copied().unwrap_or(Block::Air);
            animal.temper = Wire::read(input)?;
        }
        if number & NAMED != 0 {
            animal.name = Wire::read(input)?;
        }
        if number & LED != 0 {
            animal.lead = Some(Lead {
                holder: Wire::read(input)?,
                fence: Wire::read(input)?,
            });
        }
        Some(animal)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::IVec2;
    use std::sync::Arc;
    use world::Chunk;

    #[test]
    fn fish_stay_in_water_and_dry_outside() {
        let mut world = World::default();
        let mut column: world::Column =
            std::array::from_fn(|_| Arc::new(Chunk::filled(Block::Air)));
        column[0] = Arc::new(Chunk::filled(Block::Stone));
        world.columns.insert(IVec2::ZERO, column);
        // A pool of 8 x 8 blocks, 3 deep.
        for i in 0..8 * 8 * 3 {
            let place = IVec3::new(4 + i % 8, 29 + i / 64, 4 + i / 8 % 8);
            world.set_block(place, Block::Water);
        }
        for kind in [AnimalKind::Fish, AnimalKind::Squid] {
            let middle = DVec3::new(8.0, 30.0, 8.0);
            let mut animal = Animal::new(7, kind, middle);
            let mut furthest = 0.0f64;
            for tick in 0..20 * 120 {
                if tick == 20 * 60 {
                    animal.hurt(1, middle);
                }
                animal.tick(&world, None, 0.05);
                let place = animal.body.position;
                assert!(place.y > 28.9 && place.y < 32.0, "{kind:?} {place}");
                furthest = furthest.max(place.distance(middle));
            }
            assert!(furthest > 2.0, "{kind:?} never moved");
            assert_eq!(animal.health, kind.health() - 1);
            assert!(!animal.feed(Block::Air) && !animal.feed(Block::Wheat));
        }
        let mut fish = Animal::new(7, AnimalKind::Fish, DVec3::new(20.5, 32.0, 20.5));
        for _ in 0..20 * 13 {
            fish.tick(&world, None, 0.05);
        }
        assert_eq!(fish.health, 0);
    }

    #[test]
    fn sheep_keep_their_color_and_give_it() {
        let place = DVec3::new(5.0, 10.0, 5.0);
        let sheep = |id| Animal::new(id, AnimalKind::Sheep, place);
        let all = (0..1000).map(|luck| sheep(1).with_luck(luck).wool());
        let white = all.filter(|wool| *wool == Block::Wool).count();
        assert_eq!(white, 818);

        let mut dyed = sheep(2);
        assert!(!dyed.dye(Block::BoneMeal) && !dyed.dye(Block::Stick));
        assert!(dyed.dye(Block::Lapis) && !dyed.dye(Block::Lapis));
        assert!(dyed.loot(0).contains(&(Block::BlueWool, 1)));
        let read = |bytes: &[u8]| Animal::read(3, &mut &bytes[..]).unwrap();
        let mut bytes = Vec::new();
        dyed.write(&mut bytes);
        assert_eq!(read(&bytes).wool(), Block::BlueWool);
        dyed.shear();
        assert!(!dyed.dye(Block::InkSac), "no wool to dye");
        // The young has the color of one of its parents.
        let mut other = sheep(4);
        (dyed.love, other.love) = (1.0, 1.0);
        let child = dyed.child_with(&mut other, 6).unwrap();
        assert_eq!(child.wool(), Block::BlueWool);
        // From a world without colors.
        let mut bytes = Vec::new();
        other.write(&mut bytes);
        let wool = 1 + 3 * 8 + 1;
        for old in [0, 1] {
            bytes[wool] = old;
            let sheep = read(&bytes);
            assert_eq!((sheep.wool(), sheep.is_shorn), (Block::Wool, old == 1));
        }
    }

    #[test]
    fn a_shorn_sheep_flees_then_eats_grass_to_grow_wool() {
        let mut world = World::default();
        for x in -3..4 {
            for z in -3..4 {
                let mut column: world::Column =
                    std::array::from_fn(|_| Arc::new(Chunk::filled(Block::Air)));
                column[0] = Arc::new(Chunk::filled(Block::Stone));
                world.columns.insert(IVec2::new(x, z), column);
            }
        }
        let start = DVec3::new(16.5, 32.0, 16.5);
        let mut sheep = Animal::new(3, AnimalKind::Sheep, start);
        assert!(sheep.shear() && !sheep.shear());
        sheep.hurt(4, start + DVec3::X);
        for _ in 0..20 * 5 {
            sheep.tick(&world, None, 0.05);
        }
        assert!(sheep.body.position.distance(start) > 8.0);
        assert!(sheep.body.position.x < start.x);
        for _ in 0..20 * 70 {
            sheep.tick(&world, None, 0.05);
        }
        assert!(sheep.is_shorn, "no grass here");
        for column in world.columns.values_mut() {
            column[0] = Arc::new(Chunk::filled(Block::Grass));
        }
        let mut bytes = Vec::new();
        sheep.write(&mut bytes);
        let mut sheep = Animal::read(5, &mut bytes.as_slice()).unwrap();
        assert!(sheep.is_shorn && sheep.health == 4);
        let meals = (0..20 * 61)
            .filter(|_| matches!(sheep.tick(&world, None, 0.05), Act::Eat(_)))
            .count();
        assert!(!sheep.is_shorn && (1..3).contains(&meals), "{meals}");
    }

    #[test]
    fn two_fed_animals_have_a_young_one() {
        let world = World::default();
        let place = DVec3::new(0.0, 50.0, 0.0);
        let mut cow = Animal::new(1, AnimalKind::Cow, place);
        let mut other = Animal::new(2, AnimalKind::Cow, place + DVec3::X);
        assert!(!cow.feed(Block::Seeds) && cow.feed(Block::Wheat) && !cow.feed(Block::Wheat));
        assert!(cow.child_with(&mut other, 3).is_none());
        assert!(other.feed(Block::Wheat));
        let mut calf = cow.child_with(&mut other, 3).unwrap();
        assert!(calf.is_young() && calf.loot(5)[0].1 == 0);
        assert!(!cow.feed(Block::Wheat), "too soon");
        assert!(calf.feed(Block::Wheat), "grows faster");
        let mut bytes = Vec::new();
        calf.write(&mut bytes);
        let mut calf = Animal::read(4, &mut bytes.as_slice()).unwrap();
        for _ in 0..1100 {
            calf.tick(&world, None, 1.0);
        }
        assert!(!calf.is_young() && calf.feed(Block::Wheat));
    }
}
