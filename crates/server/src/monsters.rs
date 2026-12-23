use glam::{DVec3, IVec3};
use protocol::{Armor, Entity, EntityKind, Gear, Noise, Stack};
use world::{Block, Body, Effect, Effects, Motion, PLAIN, World};
use worldgen::Biome;

const SIGHT: f64 = 16.0;
const WANDER_SPEED: f64 = 1.0;
const SECONDS_BETWEEN_HITS: f64 = 1.2;
const SECONDS_BETWEEN_ARROWS: f64 = 2.2;
/// Blazes shoot three times, then breathe.
const SECONDS_BETWEEN_EMBERS: f64 = 0.35;
const SECONDS_BETWEEN_VOLLEYS: f64 = 4.0;
const SECONDS_BETWEEN_FIREBALLS: f64 = 4.5;
const SECONDS_BETWEEN_BULLETS: f64 = 3.5;
/// Shulkers open this long before they shoot: the time to hit them.
const SECONDS_OPEN: f64 = 1.6;
/// Of phantoms.
const SECONDS_BETWEEN_DIVES: f64 = 9.0;
const SECONDS_BETWEEN_POTIONS: f64 = 3.0;
const SECONDS_TO_DRINK: f64 = 1.6;
/// Of a wither: while it grows, nothing hurts it.
const SECONDS_TO_GROW: f64 = 8.0;
const SECONDS_BETWEEN_SKULLS: f64 = 1.4;
const CLIMB_SPEED: f64 = 4.0;
/// From here, spiders jump on their prey.
const LEAP: std::ops::Range<f64> = 2.0..4.5;
/// A creeper this close starts to swell, and calms down further than twice that.
const CREEPER_REACH: f64 = 2.2;
const FUSE_SECONDS: f64 = 1.5;
/// Further than this from everyone, they disappear.
const FORGOTTEN: f64 = 90.0;

#[derive(Clone, Copy, PartialEq)]
pub enum MonsterKind {
    Zombie,
    Creeper,
    Skeleton,
    Spider,
    Enderman,
    Piglin,
    Ghast,
    Blaze,
    /// Never moves.
    Shulker,
    /// How big: 1, 2 or 4.
    Slime(u8),
    /// Throws potions, and drinks others.
    Witch,
    /// In fortresses.
    WitherSkeleton,
    Wither,
    /// Lives in bricks. See `Game::call_silverfish`.
    Silverfish,
    /// A skeleton in the snow: its arrows slow down.
    Stray,
    /// A zombie in the desert: the sun doesn't burn it.
    Husk,
    /// Small and poisonous, in mines.
    CaveSpider,
    /// A zombie of the sea, that swims after us.
    Drowned,
    /// Dives on those who don't sleep. See `Game::send_phantoms`.
    Phantom,
}

struct Traits {
    half_width: f64,
    height: f64,
    health: u8,
    /// A player walks at 4.3.
    speed: f64,
    reach: f64,
    damage: u8,
}

impl MonsterKind {
    fn traits(self) -> Traits {
        let (half_width, height, health, speed, reach, damage) = match self {
            Self::Zombie | Self::Husk | Self::Drowned => (0.3, 1.7, 20, 3.0, 1.3, 3),
            Self::Creeper => (0.3, 1.7, 20, 3.0, CREEPER_REACH, 0),
            Self::Skeleton | Self::Stray => (0.3, 1.7, 20, 3.0, 0.0, 0),
            Self::Spider => (0.6, 0.85, 16, 3.8, 1.6, 2),
            Self::CaveSpider => (0.35, 0.5, 12, 3.8, 1.4, 2),
            Self::Enderman => (0.3, 2.8, 40, 5.5, 1.8, 7),
            Self::Piglin => (0.3, 1.8, 20, 4.0, 1.4, 6),
            Self::Ghast => (1.9, 3.8, 10, 2.5, 0.0, 0),
            Self::Blaze => (0.3, 1.7, 20, 2.6, 0.0, 0),
            Self::Shulker => (0.5, 1.0, 30, 0.0, 0.0, 0),
            Self::Witch => (0.3, 1.95, 26, 3.2, 0.0, 0),
            Self::WitherSkeleton => (0.35, 2.3, 20, 3.6, 1.7, 7),
            Self::Wither => (0.9, 3.5, 250, 4.5, 0.0, 0),
            Self::Silverfish => (0.2, 0.3, 8, 3.6, 1.1, 1),
            Self::Phantom => (0.45, 0.5, 20, 7.0, 1.5, 4),
            Self::Slime(size) => {
                let half = size as f64 * 0.255;
                let damage = if size > 1 { size } else { 0 };
                (half, half * 2.0, size * size, 2.6, half + 0.9, damage)
            }
        };
        Traits {
            half_width,
            height,
            health,
            speed,
            reach,
            damage,
        }
    }

    fn flies(self) -> bool {
        matches!(
            self,
            Self::Ghast | Self::Blaze | Self::Wither | Self::Phantom
        )
    }

    /// How far it sees, and stops coming closer when it shoots.
    fn shooting(self) -> Option<(f64, std::ops::Range<f64>)> {
        match self {
            Self::Skeleton | Self::Stray => Some((SIGHT, 4.0..12.0)),
            Self::Ghast => Some((48.0, 12.0..34.0)),
            Self::Blaze => Some((32.0, 4.0..14.0)),
            Self::Shulker => Some((20.0, 0.0..20.0)),
            Self::Witch => Some((SIGHT, 3.0..10.0)),
            Self::Wither => Some((48.0, 5.0..20.0)),
            _ => None,
        }
    }

    fn is_spider(self) -> bool {
        matches!(self, Self::Spider | Self::CaveSpider)
    }

    /// What it is in this land, under the sky.
    pub fn at_home(self, biome: Biome) -> Self {
        match (self, biome) {
            (Self::Skeleton, Biome::SnowyForest) => Self::Stray,
            (Self::Zombie, Biome::Desert) => Self::Husk,
            _ => self,
        }
    }

    fn is_fireproof(self) -> bool {
        matches!(
            self,
            Self::Piglin | Self::Ghast | Self::Blaze | Self::WitherSkeleton | Self::Wither
        )
    }

    pub fn voice(self) -> Noise {
        match self {
            Self::Zombie | Self::Husk | Self::Drowned => Noise::Groan {},
            Self::Creeper => Noise::Hiss {},
            Self::Skeleton | Self::Stray | Self::WitherSkeleton => Noise::Rattle {},
            Self::Wither => Noise::Moan {},
            Self::Spider | Self::CaveSpider | Self::Silverfish => Noise::Chirp {},
            Self::Enderman => Noise::Warp {},
            Self::Piglin => Noise::Snort {},
            Self::Ghast | Self::Phantom => Noise::Moan {},
            Self::Blaze => Noise::Rattle {},
            Self::Shulker => Noise::Thud {},
            Self::Slime(_) => Noise::Squish {},
            Self::Witch => Noise::Cackle {},
        }
    }

    /// Potions do the opposite to them.
    pub fn is_undead(self) -> bool {
        matches!(
            self,
            Self::Zombie
                | Self::Husk
                | Self::Drowned
                | Self::Skeleton
                | Self::Stray
                | Self::Piglin
                | Self::WitherSkeleton
                | Self::Wither
                | Self::Phantom
        )
    }

    /// What it leaves behind. `luck` is any number.
    pub fn loot(self, luck: u32) -> [(Block, u32); 2] {
        let (some, more) = (luck % 3, luck / 3 % 3);
        match self {
            // The only way to get the first carrot.
            Self::Zombie | Self::Husk => [
                (Block::RottenFlesh, some),
                (Block::Carrot, luck.is_multiple_of(40) as u32),
            ],
            Self::Drowned => [
                (Block::RottenFlesh, some),
                match luck % 48 {
                    0..4 => (Block::Trident, 1),
                    4..8 => (Block::GoldIngot, 1),
                    _ => (Block::Air, 0),
                },
            ],
            Self::Creeper => [(Block::Gunpowder, some), (Block::Air, 0)],
            Self::Skeleton | Self::Stray => [(Block::Bone, some), (Block::Arrow, more)],
            Self::WitherSkeleton => [
                (Block::Coal, luck % 2),
                (Block::WitherSkull, luck.is_multiple_of(25) as u32),
            ],
            Self::Wither => [(Block::NetherStar, 1), (Block::Air, 0)],
            Self::Spider | Self::CaveSpider => {
                [(Block::String, some), (Block::SpiderEye, more % 2)]
            }
            Self::Enderman => [(Block::EnderPearl, luck % 2), (Block::Air, 0)],
            Self::Piglin => [(Block::RottenFlesh, luck % 2), (Block::GoldNugget, more)],
            Self::Ghast => [(Block::Gunpowder, some), (Block::GhastTear, more % 2)],
            Self::Blaze => [(Block::BlazeRod, luck % 2), (Block::Air, 0)],
            Self::Phantom => [(Block::PhantomMembrane, luck % 2), (Block::Air, 0)],
            Self::Slime(1) => [(Block::SlimeBall, some), (Block::Air, 0)],
            Self::Slime(_) | Self::Silverfish => [(Block::Air, 0); 2],
            Self::Shulker => [(Block::ShulkerShell, luck % 2), (Block::Air, 0)],
            Self::Witch => {
                let pick = |luck: u32| match luck % 8 {
                    0 => Block::GlowstoneDust,
                    1 => Block::Sugar,
                    2 => Block::Redstone,
                    3 => Block::SpiderEye,
                    4 => Block::GlassBottle,
                    5 => Block::Gunpowder,
                    _ => Block::Stick,
                };
                [(pick(luck / 9), some), (pick(luck / 72), more)]
            }
        }
    }
}

/// What a monster did during a tick.
#[derive(Debug, PartialEq)]
pub enum Deed {
    Nothing,
    Call,
    /// `player` is its place in the list of targets.
    Hit {
        player: usize,
        damage: u8,
    },
    /// An arrow, at this place in the list of targets.
    Shoot(usize),
    Explode {
        big: bool,
    },
    /// The same, and it stays.
    Wake,
    /// Breaks what is around it.
    Smash,
    /// Somewhere else, around.
    Teleport,
    /// Too far from everyone.
    Leave,
    Die,
}

pub struct Monster {
    pub id: u32,
    pub kind: MonsterKind,
    pub body: Body,
    yaw: f32,
    pitch: f32,
    health: u8,
    swings: u8,
    hurts: u8,
    until_hit: f64,
    /// Seconds spent swelling.
    fuse: f64,
    /// Of creepers and phantoms: where the cat they fear is.
    scare: Option<DVec3>,
    age: f64,
    /// Seconds spent in the sun, or in water for those who hate it.
    burnt: f64,
    /// Hunts, even when it usually leaves us alone.
    pub is_angry: bool,
    /// Of endermen: a block, and where it was.
    pub carried: Option<(Block, IVec3)>,
    /// Of creepers: lightning fell on it.
    pub is_charged: bool,
    /// Wants to be somewhere else.
    is_startled: bool,
    is_burning: bool,
    /// Seconds before the fire on it goes out.
    pub fire: f64,
    /// Of shulkers: about to shoot.
    is_open: bool,
    /// How many it shot.
    shots: u32,
    /// Of witches: a potion, and the seconds left to finish it.
    drink: Option<(Block, f64)>,
    pub effects: Effects,
    /// The level of `Power::Looting` of who hit it last, if somebody did.
    pub hunter: Option<u8>,
    /// What it wears, from head to feet, then what it holds.
    gear: [Block; 5],
    /// Small and fast.
    is_young: bool,
    /// From a name tag: it never leaves then.
    // shortcut: lost when the server stops, like all monsters.
    pub name: String,
}

impl Monster {
    pub fn new(id: u32, kind: MonsterKind, position: DVec3) -> Self {
        Self {
            id,
            kind,
            body: Body::new(position, kind.traits().half_width, kind.traits().height),
            yaw: 0.0,
            pitch: 0.0,
            health: kind.traits().health,
            swings: 0,
            hurts: 0,
            // They circle before their first dive.
            until_hit: if kind == MonsterKind::Phantom {
                4.0
            } else {
                0.0
            },
            fuse: 0.0,
            scare: None,
            age: 0.0,
            burnt: 0.0,
            is_angry: false,
            is_charged: false,
            carried: None,
            is_startled: false,
            is_burning: false,
            fire: 0.0,
            is_open: false,
            shots: 0,
            drink: None,
            effects: Effects::default(),
            hunter: None,
            gear: [Block::Air; 5],
            is_young: false,
            name: String::new(),
        }
    }

    /// A few zombies and skeletons have armor, or something in hand, and some
    /// zombies are young. `luck` is any number.
    pub fn with_gear(mut self, luck: u32) -> Self {
        let is_zombie = matches!(
            self.kind,
            MonsterKind::Zombie | MonsterKind::Husk | MonsterKind::Drowned
        );
        if !is_zombie && !matches!(self.kind, MonsterKind::Skeleton | MonsterKind::Stray) {
            return self;
        }
        let pick = |shift: u32, among: u32| (luck.rotate_right(shift)) % among;
        if is_zombie && pick(0, 20) == 0 {
            self.is_young = true;
            self.body.half_width = 0.2;
            self.body.height = 0.9;
        }
        if is_zombie && pick(5, 20) == 0 {
            self.gear[4] = match pick(9, 3) {
                0 => Block::IronSword,
                _ => Block::IronShovel,
            };
        }
        if self.kind == MonsterKind::Drowned && pick(5, 7) == 1 {
            self.gear[4] = Block::Trident;
        }
        if pick(11, 8) == 0 {
            // Leather, iron, gold or diamond. Often the whole of it.
            let material = match pick(14, 100) {
                0..37 => 0,
                37..86 => 2,
                86..98 => 1,
                _ => 3,
            };
            for piece in 0..1 + pick(18, 4) as u16 {
                let number = Block::LeatherHelmet as u16 + material * 4 + piece;
                self.gear[piece as usize] = Block::from_number(number).unwrap_or(Block::Air);
            }
        }
        self
    }

    /// Of its things, those that are left when it dies: few, and worn.
    pub fn spoils(&self) -> Vec<Stack> {
        let mut spoils = Vec::new();
        for (i, thing) in self.gear.into_iter().enumerate() {
            let luck = (self.id + i as u32).wrapping_mul(0x9e37_79b9) >> 8;
            if let Some(most) = thing.durability()
                && luck.is_multiple_of(11)
            {
                let wear = most / 4 + (luck >> 5) as u16 % (most / 2);
                spoils.push(Stack {
                    wear,
                    ..Stack::new(thing, 1)
                });
            }
        }
        spoils
    }

    /// Saved with this health.
    pub fn old_wither(id: u32, position: DVec3, health: u8) -> Self {
        Self {
            health,
            age: SECONDS_TO_GROW,
            ..Self::new(id, MonsterKind::Wither, position)
        }
    }

    fn is_growing(&self) -> bool {
        self.kind == MonsterKind::Wither && self.age < SECONDS_TO_GROW
    }

    pub fn health(&self) -> u8 {
        self.health
    }

    /// Of its health, up to 255.
    pub fn left(&self) -> u8 {
        let part = match self.is_growing() {
            true => self.age / SECONDS_TO_GROW,
            false => self.health as f64 / self.kind.traits().health as f64,
        };
        (part * 255.0) as u8
    }

    /// Withers, once hurt enough.
    pub fn stops_arrows(&self) -> bool {
        self.kind == MonsterKind::Wither && self.left() < 128
    }

    pub fn hurt(&mut self, damage: u8, from: DVec3) {
        if self.is_growing() {
            return;
        }
        let is_closed = self.kind == MonsterKind::Shulker && !self.is_open;
        let damage = if is_closed {
            world::soften(damage, 20)
        } else {
            damage
        };
        let points = self.gear.iter().map(|piece| piece.protection()).sum();
        let damage = match damage {
            0 => 0,
            _ => world::soften(damage, points),
        };
        self.health = self.health.saturating_sub(damage);
        self.hurts = self.hurts.wrapping_add(1);
        self.is_angry = true;
        self.is_startled = matches!(self.kind, MonsterKind::Enderman | MonsterKind::Wither);
        if self.kind == MonsterKind::Phantom {
            self.until_hit = SECONDS_BETWEEN_DIVES;
        }
        if self.kind != MonsterKind::Wither {
            let away = (self.body.position - from).with_y(0.0).normalize_or_zero();
            self.body.velocity = away * 7.0 + DVec3::Y * 4.0;
        }
    }

    /// Creepers and phantoms fear them.
    pub fn mind_cats(&mut self, cats: &[DVec3]) {
        let fear = match self.kind {
            MonsterKind::Creeper => 6.0,
            // From high above.
            MonsterKind::Phantom => 18.0,
            _ => return,
        };
        let place = self.body.position;
        let is_near = |cat: &&DVec3| cat.distance(place) < fear;
        self.scare = cats.iter().find(is_near).copied();
        if self.scare.is_some() {
            self.fuse = 0.0;
        }
    }

    pub fn heal(&mut self, health: u8) {
        self.health = self
            .health
            .saturating_add(health)
            .min(self.kind.traits().health);
    }

    pub fn eyes(&self) -> DVec3 {
        self.body.position + DVec3::Y * self.body.height * 0.9
    }

    /// Against what hurts it.
    fn drink(&mut self, is_time: bool, seconds: f64) {
        if let Some((potion, left)) = &mut self.drink {
            *left -= seconds;
            if *left > 0.0 {
                return;
            }
            match *potion {
                Block::FireResistancePotion => {
                    let effect = Effect::FireResistance;
                    self.effects.add(effect, 1, effect.seconds(PLAIN));
                }
                _ => self.heal(4),
            }
            self.drink = None;
        } else if is_time && self.is_burning {
            self.drink = Some((Block::FireResistancePotion, SECONDS_TO_DRINK));
        } else if is_time && self.health < self.kind.traits().health {
            self.drink = Some((Block::HealingPotion, SECONDS_TO_DRINK));
        }
    }

    /// `is_sunny`: the sun shines on it.
    pub fn tick(&mut self, world: &World, targets: &[DVec3], is_sunny: bool, seconds: f64) -> Deed {
        let position = self.body.position;
        let closest = targets
            .iter()
            .enumerate()
            .map(|(index, target)| (index, *target, target.distance(position)))
            .min_by(|a, b| a.2.total_cmp(&b.2));
        if self.health == 0 {
            return Deed::Die;
        }
        let is_wither = self.kind == MonsterKind::Wither;
        if self.is_growing() {
            self.age += seconds;
            let is_over = !self.is_growing();
            return if is_over { Deed::Wake } else { Deed::Nothing };
        }
        let closest = closest.filter(|(_, _, distance)| *distance < FORGOTTEN);
        let Some((player, target, distance)) = closest else {
            // Withers wait, and those with a name.
            return if is_wither || !self.name.is_empty() {
                Deed::Nothing
            } else {
                Deed::Leave
            };
        };

        self.burn(is_sunny, seconds);
        let (won, lost, _) = self.effects.pulse(seconds as f32);
        self.effects.pass(seconds as f32);
        self.heal(won);
        if lost > 0 && self.health > 1 {
            self.health -= 1;
            self.hurts = self.hurts.wrapping_add(1);
        }
        if std::mem::take(&mut self.is_startled) {
            return if is_wither {
                Deed::Smash
            } else {
                Deed::Teleport
            };
        }
        let before = self.age;
        self.age += seconds;
        self.until_hit -= seconds;
        let passes = |every: f64, now: f64| (before / every) as u32 != (now / every) as u32;
        if self.kind == MonsterKind::Phantom {
            return match self.swoop(world, player, target, seconds) {
                Deed::Nothing if passes(6.0, self.age) => Deed::Call,
                deed => deed,
            };
        }
        if self.kind == MonsterKind::Witch {
            self.drink(passes(3.0, self.age), seconds);
        }
        if is_wither && passes(1.0, self.age) {
            self.heal(1);
        }
        let mut traits = self.kind.traits();
        if self.is_young {
            traits.speed *= 1.45;
        }
        if self.gear[4] != Block::Air {
            traits.damage += self.gear[4].damage().saturating_sub(4) / 2;
        }
        let is_calm = match self.kind {
            kind if kind.is_spider() => is_sunny && !self.is_angry,
            MonsterKind::Creeper => self.scare.is_some(),
            MonsterKind::Enderman | MonsterKind::Piglin => !self.is_angry,
            _ => false,
        };
        // Those who are angry don't lose us so easily.
        let shooting = self.kind.shooting();
        let sight = match &shooting {
            Some((sight, _)) => *sight,
            None if self.is_angry => SIGHT * 2.0,
            None => SIGHT,
        };
        self.is_angry &= distance < sight;
        let sees = distance < sight && !is_calm;
        let range = shooting.map(|(_, range)| range).unwrap_or_default();
        let can_shoot = !range.is_empty() && sees && {
            let line = target + DVec3::Y * 1.4 - self.eyes();
            let (direction, length) = (line.normalize_or_zero(), line.length());
            let wall = world.trace(self.eyes(), direction, length, Block::is_solid);
            wall.is_none()
        };
        if self.kind == MonsterKind::Shulker {
            self.is_open = can_shoot && self.until_hit < SECONDS_OPEN;
            let shoots = can_shoot && self.until_hit <= 0.0;
            if shoots {
                self.until_hit = SECONDS_BETWEEN_BULLETS;
            } else if !can_shoot {
                // Time to come closer.
                self.until_hit = self.until_hit.max(SECONDS_OPEN);
            }
            return if shoots {
                Deed::Shoot(player)
            } else {
                Deed::Nothing
            };
        }
        let swells = self.kind == MonsterKind::Creeper && self.fuse > 0.0;
        let walk = if swells {
            DVec3::ZERO
        } else if let Some(cat) = self.scare {
            (position - cat).with_y(0.0).normalize_or(DVec3::X) * traits.speed
        } else if sees {
            let toward = target - position;
            let flat = toward.with_y(0.0);
            self.pitch = (toward.y as f32).atan2(flat.length() as f32);
            // Close enough: don't walk into the player.
            let slowed = if self.drink.is_some() { 0.5 } else { 1.0 };
            let speed = traits.speed * self.effects.speed() * slowed;
            let forward = flat.normalize_or_zero() * speed;
            self.yaw = (toward.x as f32).atan2(-toward.z as f32);
            if can_shoot && distance < range.start {
                -forward
            } else if flat.length() < 0.7 || can_shoot && distance < range.end {
                DVec3::ZERO
            } else {
                forward
            }
        } else {
            // Another direction, or a pause, every 4 seconds.
            self.pitch = 0.0;
            let choice = (self.id as u64 * 7 + (self.age / 4.0) as u64 * 5) % 11;
            let angle = choice as f64 * 0.9;
            match choice {
                0..5 => DVec3::ZERO,
                _ => DVec3::new(angle.cos(), 0.0, angle.sin()) * WANDER_SPEED,
            }
        };
        if walk != DVec3::ZERO && !sees {
            self.yaw = (walk.x as f32).atan2(-walk.z as f32);
        }
        let passes = |every: f64| passes(every, self.age);
        // They only move by jumping.
        let is_slime = matches!(self.kind, MonsterKind::Slime(_));
        let hops = is_slime && passes(if sees { 0.9 } else { 2.0 });
        let is_resting = is_slime && self.body.on_ground && !hops;
        let walk = if is_resting { DVec3::ZERO } else { walk };
        let flies = self.kind.flies();
        // A bit above us, up and down.
        let above = match sees {
            true => target.y + traits.height - position.y,
            false => 0.0,
        };
        // The drowned walk on the bottom, and only swim up to reach someone.
        let stays_low = self.kind == MonsterKind::Drowned && !(sees && target.y > position.y + 0.5);
        let sway = (self.age * 0.8 + self.id as f64).sin() * 0.6;
        let rise = above.clamp(-1.5, 1.5) + sway;
        let motion = Motion {
            walk: if flies { walk.with_y(rise) } else { walk },
            fly: flies,
            // Over the obstacle, or up to the surface.
            jump: hops && walk != DVec3::ZERO
                || self.body.in_water && !stays_low
                || self.body.in_lava
                || self.body.blocked && walk != DVec3::ZERO && !is_slime,
            dive: stays_low && sees,
            weaves: self.kind.is_spider(),
            ..Default::default()
        };
        self.body.step(world, motion, seconds);
        if self.kind.is_spider() && walk != DVec3::ZERO {
            if self.body.blocked {
                self.body.velocity.y = CLIMB_SPEED;
            } else if sees && self.body.on_ground && LEAP.contains(&distance) && passes(1.0) {
                self.body.velocity = walk * 1.8 + DVec3::Y * 6.0;
            }
        }

        let is_ready = sees && self.until_hit <= 0.0;
        match self.kind {
            // Potions don't go far.
            MonsterKind::Witch if can_shoot && is_ready && distance < range.end => {
                if self.drink.is_some() {
                    return Deed::Nothing;
                }
                self.until_hit = SECONDS_BETWEEN_POTIONS;
                Deed::Shoot(player)
            }
            MonsterKind::Skeleton
            | MonsterKind::Stray
            | MonsterKind::Ghast
            | MonsterKind::Blaze
            | MonsterKind::Wither
                if can_shoot && is_ready =>
            {
                self.shots += 1;
                self.until_hit = match self.kind {
                    MonsterKind::Blaze if !self.shots.is_multiple_of(3) => SECONDS_BETWEEN_EMBERS,
                    MonsterKind::Blaze => SECONDS_BETWEEN_VOLLEYS,
                    MonsterKind::Ghast => SECONDS_BETWEEN_FIREBALLS,
                    MonsterKind::Wither => SECONDS_BETWEEN_SKULLS,
                    _ => SECONDS_BETWEEN_ARROWS,
                };
                Deed::Shoot(player)
            }
            MonsterKind::Zombie
            | MonsterKind::Husk
            | MonsterKind::Drowned
            | MonsterKind::Spider
            | MonsterKind::CaveSpider
            | MonsterKind::Enderman
            | MonsterKind::Piglin
            | MonsterKind::WitherSkeleton
            | MonsterKind::Silverfish
            | MonsterKind::Slime(2..)
                if is_ready && distance < traits.reach =>
            {
                self.until_hit = SECONDS_BETWEEN_HITS;
                self.swings = self.swings.wrapping_add(1);
                Deed::Hit {
                    player,
                    damage: self.effects.strike(traits.damage),
                }
            }
            MonsterKind::Creeper if sees && distance < CREEPER_REACH || swells => {
                let starts = self.fuse == 0.0;
                self.fuse += seconds;
                if distance > CREEPER_REACH * 2.0 {
                    self.fuse = 0.0;
                    Deed::Nothing
                } else if self.fuse > FUSE_SECONDS {
                    Deed::Explode {
                        big: self.is_charged,
                    }
                } else if starts {
                    Deed::Call
                } else {
                    Deed::Nothing
                }
            }
            MonsterKind::Creeper | MonsterKind::Enderman => Deed::Nothing,
            _ if sees && passes(5.0) => Deed::Call,
            _ => Deed::Nothing,
        }
    }

    /// Circles above its prey, and dives on it once in a while.
    fn swoop(&mut self, world: &World, player: usize, target: DVec3, seconds: f64) -> Deed {
        const HIGH: f64 = 11.0;
        const FAR: f64 = 9.0;
        const DIVE_SPEED: f64 = 11.0;
        /// Then it gives up: we are under a roof.
        const SECONDS_OF_DIVE: f64 = 5.0;
        let traits = self.kind.traits();
        if self.until_hit < -SECONDS_OF_DIVE {
            self.until_hit = SECONDS_BETWEEN_DIVES;
        }
        let dives = self.until_hit <= 0.0 && self.scare.is_none();
        let (goal, speed) = if dives {
            (target + DVec3::Y, DIVE_SPEED)
        } else {
            let turn = self.age * 0.6 + self.id as f64;
            let side = DVec3::new(turn.cos() * FAR, HIGH, turn.sin() * FAR);
            (target + side, traits.speed)
        };
        let toward = goal - self.body.position;
        let walk = toward.normalize_or_zero() * speed.min(toward.length() * 3.0);
        self.yaw = (walk.x as f32).atan2(-walk.z as f32);
        self.pitch = (walk.y as f32).atan2(walk.with_y(0.0).length() as f32);
        let motion = Motion {
            walk,
            fly: true,
            ..Default::default()
        };
        self.body.step(world, motion, seconds);
        if !dives || goal.distance(self.body.position) > traits.reach {
            return Deed::Nothing;
        }
        self.until_hit = SECONDS_BETWEEN_DIVES;
        self.swings = self.swings.wrapping_add(1);
        Deed::Hit {
            player,
            damage: self.effects.strike(traits.damage),
        }
    }

    /// A heart per second: everyone in lava, the undead in the sun, endermen
    /// in water.
    fn burn(&mut self, is_sunny: bool, seconds: f64) {
        let is_undead = matches!(
            self.kind,
            MonsterKind::Zombie
                | MonsterKind::Skeleton
                | MonsterKind::Stray
                | MonsterKind::Drowned
                | MonsterKind::Phantom
        );
        let resists = self.effects.level(Effect::FireResistance) > 0;
        if self.kind.is_fireproof() || resists {
            self.is_burning = false;
            return;
        }
        self.fire = match self.body.in_water {
            true => 0.0,
            false => (self.fire - seconds).max(0.0),
        };
        // Helmets are good against the sun.
        let is_shaded = self.body.in_water || self.gear[0] != Block::Air;
        let is_lit = is_undead && is_sunny && !is_shaded || self.fire > 0.0;
        self.is_burning = self.body.in_lava || is_lit;
        let is_melting = self.kind == MonsterKind::Enderman && self.body.in_water;
        if !self.is_burning && !is_melting {
            return;
        }
        self.burnt += seconds;
        if self.burnt >= 1.0 {
            self.burnt = 0.0;
            self.health = self.health.saturating_sub(2);
            self.hurts = self.hurts.wrapping_add(1);
            self.is_startled = self.kind == MonsterKind::Enderman;
        }
    }

    pub fn entity(&self) -> Entity {
        let [helmet, chestplate, leggings, boots, held] = self.gear;
        let gear = Gear {
            held,
            armor: Armor {
                helmet,
                chestplate,
                leggings,
                boots,
            },
            young: self.is_young,
        };
        Entity {
            id: self.id,
            kind: match self.kind {
                MonsterKind::Zombie => EntityKind::Zombie { gear },
                MonsterKind::Creeper => EntityKind::Creeper {
                    swelling: self.fuse > 0.0,
                    charged: self.is_charged,
                },
                MonsterKind::Skeleton => EntityKind::Skeleton { gear },
                MonsterKind::Stray => EntityKind::Stray { gear },
                MonsterKind::Husk => EntityKind::Husk { gear },
                MonsterKind::Drowned => EntityKind::Drowned { gear },
                MonsterKind::CaveSpider => EntityKind::CaveSpider {},
                MonsterKind::WitherSkeleton => EntityKind::WitherSkeleton {},
                MonsterKind::Wither => EntityKind::Wither {
                    growing: self.is_growing(),
                },
                MonsterKind::Spider => EntityKind::Spider {},
                MonsterKind::Silverfish => EntityKind::Silverfish {},
                MonsterKind::Piglin => EntityKind::Piglin {
                    angry: self.is_angry,
                },
                MonsterKind::Ghast => EntityKind::Ghast {
                    shooting: self.shots > 0 && self.until_hit > SECONDS_BETWEEN_FIREBALLS - 0.7,
                },
                MonsterKind::Blaze => EntityKind::Blaze {},
                MonsterKind::Phantom => EntityKind::Phantom {},
                MonsterKind::Shulker => EntityKind::Shulker { open: self.is_open },
                MonsterKind::Slime(size) => EntityKind::Slime { size },
                MonsterKind::Witch => EntityKind::Witch {
                    held: self.drink.map_or(Block::Air, |(potion, _)| potion),
                },
                MonsterKind::Enderman => EntityKind::Enderman {
                    held: self.carried.map_or(Block::Air, |(block, _)| block),
                    angry: self.is_angry,
                },
            },
            position: self.body.position,
            yaw: self.yaw,
            pitch: self.pitch,
            swings: self.swings,
            hurts: self.hurts,
            burning: self.is_burning,
            name: self.name.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::IVec2;
    use std::sync::Arc;
    use world::Chunk;

    /// Ground at y = 32, with a step to climb at x = 16.
    fn world() -> World {
        let mut world = World::default();
        let mut column: world::Column =
            std::array::from_fn(|_| Arc::new(Chunk::filled(Block::Air)));
        column[0] = Arc::new(Chunk::filled(Block::Stone));
        world.columns.insert(IVec2::ZERO, column);
        for i in 0..16 * 32 {
            world.set_block(IVec3::new(16 + i % 16, 32, i / 16), Block::Stone);
        }
        world
    }

    fn zombie(x: f64) -> Monster {
        Monster::new(1, MonsterKind::Zombie, DVec3::new(x, 32.0, 16.5))
    }

    #[test]
    fn some_zombies_have_armor_and_some_are_small() {
        let all: Vec<Monster> = (0..4000u32)
            .map(|i| zombie(10.5).with_gear(i.wrapping_mul(0x9e37_79b9)))
            .collect();
        let count = |is: &dyn Fn(&Monster) -> bool| all.iter().filter(|m| is(m)).count();
        assert!((120..280).contains(&count(&|m| m.is_young)));
        assert!((400..600).contains(&count(&|m| m.gear[0] != Block::Air)));
        assert!((120..280).contains(&count(&|m| m.gear[4] != Block::Air)));
        for monster in &all {
            for (i, piece) in monster.gear[..4].iter().enumerate() {
                assert!(*piece == Block::Air || piece.armor().unwrap().1 == i);
            }
        }
        let mut knight = zombie(10.5);
        knight.gear = [
            Block::DiamondHelmet,
            Block::DiamondChestplate,
            Block::DiamondLeggings,
            Block::DiamondBoots,
            Block::IronSword,
        ];
        knight.hurt(10, DVec3::ZERO);
        assert_eq!(knight.health(), 18);
        // The sun does nothing to it.
        knight.burn(true, 2.0);
        assert_eq!(knight.health(), 18);
        let mut plain = zombie(10.5);
        plain.burn(true, 2.0);
        assert_eq!(plain.health(), 18);
        let spoils = |id| Monster { id, ..zombie(1.0) };
        let kept = (0..1000).map(|id| {
            let monster = Monster {
                gear: knight.gear,
                ..spoils(id)
            };
            monster.spoils().len()
        });
        assert!((300..620).contains(&kept.sum::<usize>()));
    }

    #[test]
    fn a_zombie_climbs_to_its_target_and_hits() {
        let world = world();
        let mut zombie = zombie(10.5);
        let target = DVec3::new(20.5, 33.0, 16.5);
        let hits = (0..300)
            .map(|_| zombie.tick(&world, &[DVec3::splat(500.0), target], false, 0.05))
            .filter(|deed| matches!(deed, Deed::Hit { player: 1, .. }))
            .count();
        assert!((8..=11).contains(&hits), "{hits}");
        assert!(zombie.body.position.distance(target) < 1.5);
    }

    #[test]
    fn slimes_hop_to_us_and_only_big_ones_hurt() {
        let world = world();
        for (size, hurts) in [(1, false), (2, true)] {
            let mut slime = Monster::new(1, MonsterKind::Slime(size), DVec3::new(4.0, 32.0, 4.0));
            let target = [DVec3::new(11.0, 32.0, 4.0)];
            let (mut hits, mut hops, mut was_down) = (0, 0, true);
            for _ in 0..20 * 12 {
                let deed = slime.tick(&world, &target, false, 0.05);
                hits += matches!(deed, Deed::Hit { .. }) as u32;
                hops += (was_down && !slime.body.on_ground) as u32;
                was_down = slime.body.on_ground;
            }
            assert!(slime.body.position.distance(target[0]) < 2.0);
            assert_eq!(hits > 0, hurts, "size {size}");
            assert!(hops > 4, "{hops}");
        }
    }

    #[test]
    fn a_witch_drinks_and_throws_only_nearby() {
        let world = world();
        let start = DVec3::new(4.5, 32.0, 4.5);
        let mut witch = Monster::new(1, MonsterKind::Witch, start);
        let far = [start + DVec3::X * 40.0];
        witch.hurt(20, start);
        assert_eq!(witch.health, 6);
        let mut drinks = 0;
        for _ in 0..20 * 60 {
            assert!(!matches!(
                witch.tick(&world, &far, false, 0.05),
                Deed::Shoot(_)
            ));
            drinks += (witch.drink.is_some()) as u32;
        }
        assert_eq!(witch.health, 26);
        assert!((5 * 31..=5 * 33).contains(&drinks), "5 potions: {drinks}");
        let near = [witch.body.position + DVec3::Z * 9.0];
        let shots = (0..20 * 12)
            .filter(|_| matches!(witch.tick(&world, &near, false, 0.05), Deed::Shoot(0)))
            .count();
        assert!((4..=5).contains(&shots), "{shots}");
    }

    #[test]
    fn it_ignores_far_players_and_dies() {
        let world = world();
        let mut zombie = zombie(10.5);
        let far = DVec3::new(50.0, 32.0, 16.5);
        for _ in 0..40 {
            assert_eq!(zombie.tick(&world, &[far], false, 0.05), Deed::Nothing);
        }
        assert!(zombie.body.position.x < 14.0);
        for _ in 0..5 {
            assert_ne!(zombie.tick(&world, &[far], false, 0.05), Deed::Leave);
            zombie.hurt(4, far);
        }
        assert_eq!(zombie.tick(&world, &[far], false, 0.05), Deed::Die);
    }

    #[test]
    fn running_away_calms_a_creeper() {
        let world = world();
        let start = DVec3::new(8.5, 32.0, 16.5);
        let mut creeper = Monster::new(1, MonsterKind::Creeper, start);
        assert_eq!(
            creeper.tick(&world, &[start + DVec3::X], false, 0.05),
            Deed::Call
        );
        for _ in 0..60 {
            let deed = creeper.tick(&world, &[start + DVec3::X * 10.0], false, 0.05);
            assert_eq!(deed, Deed::Nothing);
        }
        assert_eq!(creeper.fuse, 0.0);
    }

    #[test]
    fn skeletons_shoot_from_afar_and_only_what_they_see() {
        let mut world = world();
        let start = DVec3::new(3.5, 32.0, 16.5);
        let target = DVec3::new(12.5, 32.0, 16.5);
        let mut skeleton = Monster::new(1, MonsterKind::Skeleton, start);
        let shots = |world: &World, skeleton: &mut Monster| {
            (0..100)
                .filter(|_| skeleton.tick(world, &[target], false, 0.05) == Deed::Shoot(0))
                .count()
        };
        assert!((2..4).contains(&shots(&world, &mut skeleton)));
        assert!(
            skeleton.body.position.distance(start) < 0.5,
            "it came closer"
        );
        for i in 0..32 * 8 {
            world.set_block(IVec3::new(8, 32 + i / 32, i % 32), Block::Stone);
        }
        assert_eq!(shots(&world, &mut skeleton), 0, "through a wall");
    }

    #[test]
    fn spiders_climb_and_sleep_in_the_sun() {
        let mut world = world();
        for i in 0..32 * 4 {
            world.set_block(IVec3::new(8, 32 + i / 32, i % 32), Block::Stone);
        }
        let start = DVec3::new(4.5, 32.0, 16.5);
        let target = DVec3::new(12.5, 32.0, 16.5);
        let mut spider = Monster::new(1, MonsterKind::Spider, start);
        let hits = |spider: &mut Monster, is_sunny| {
            (0..200)
                .filter(|_| {
                    let deed = spider.tick(&world, &[target], is_sunny, 0.05);
                    matches!(deed, Deed::Hit { .. })
                })
                .count()
        };
        assert_eq!(hits(&mut spider, true), 0);
        assert!(hits(&mut spider, false) > 2, "{}", spider.body.position);
    }

    #[test]
    fn endermen_only_mind_those_who_bother_them() {
        let world = world();
        let start = DVec3::new(8.5, 32.0, 16.5);
        let mut enderman = Monster::new(1, MonsterKind::Enderman, start);
        let target = [start + DVec3::X];
        assert_eq!(enderman.tick(&world, &target, true, 0.05), Deed::Nothing);
        enderman.hurt(4, start);
        assert_eq!(enderman.tick(&world, &target, true, 0.05), Deed::Teleport);
        let hits = (0..60).filter(|_| {
            let near = [enderman.body.position + DVec3::X];
            matches!(enderman.tick(&world, &near, true, 0.05), Deed::Hit { .. })
        });
        assert!(hits.count() > 1);
    }

    #[test]
    fn blazes_shoot_three_times_and_piglins_leave_us_alone() {
        let world = world();
        let start = DVec3::new(4.5, 33.0, 16.5);
        let target = [DVec3::new(12.5, 32.0, 16.5)];
        let mut blaze = Monster::new(1, MonsterKind::Blaze, start);
        let shots: Vec<u32> = (0..60)
            .filter(|_| blaze.tick(&world, &target, false, 0.05) == Deed::Shoot(0))
            .collect();
        assert_eq!(shots.len(), 3);
        assert!(shots[2] - shots[0] < 20, "{shots:?}");
        assert!(blaze.body.position.y > 32.5, "it fell");
        let mut piglin = Monster::new(2, MonsterKind::Piglin, target[0]);
        let hits = |piglin: &mut Monster| {
            (0..60)
                .filter(|_| matches!(piglin.tick(&world, &target, false, 0.05), Deed::Hit { .. }))
                .count()
        };
        assert_eq!(hits(&mut piglin), 0);
        piglin.is_angry = true;
        assert!(hits(&mut piglin) > 1);
    }

    #[test]
    fn phantoms_circle_then_dive_but_not_near_cats() {
        let world = world();
        let target = [DVec3::new(8.5, 32.0, 16.5)];
        let hits = |cats: &[DVec3], sunny: bool| {
            let mut phantom = Monster::new(1, MonsterKind::Phantom, target[0] + DVec3::Y * 20.0);
            let mut hits = 0;
            for _ in 0..20 * 30 {
                phantom.mind_cats(cats);
                hits +=
                    matches!(phantom.tick(&world, &target, sunny, 0.05), Deed::Hit { .. }) as u32;
            }
            (hits, phantom.health())
        };
        let (count, health) = hits(&[], false);
        assert!((2..=4).contains(&count) && health == 20, "{count}");
        assert_eq!(hits(&target, false).0, 0);
        assert_eq!(hits(&[], true).1, 0, "the sun burns it");
    }

    #[test]
    fn each_land_has_its_own() {
        let (stray, husk) = (MonsterKind::Stray, MonsterKind::Husk);
        assert!(MonsterKind::Skeleton.at_home(Biome::SnowyForest) == stray);
        assert!(MonsterKind::Zombie.at_home(Biome::Desert) == husk);
        assert!(MonsterKind::Zombie.at_home(Biome::SnowyForest) == MonsterKind::Zombie);
        let world = world();
        let start = DVec3::new(4.5, 32.0, 16.5);
        let far = [start + DVec3::X * 60.0];
        for (kind, burns) in [(stray, true), (husk, false), (MonsterKind::Zombie, true)] {
            let mut monster = Monster::new(1, kind, start);
            for _ in 0..60 {
                monster.tick(&world, &far, true, 0.05);
            }
            assert_eq!(monster.entity().burning, burns);
            assert_eq!(monster.health() < 20, burns);
        }
    }
}
