//! What potions do, and what makes them.

use crate::Block;

/// In the order of the potions in `Block`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    Speed,
    Strength,
    /// At once, like `Harming`.
    Healing,
    Regeneration,
    Poison,
    FireResistance,
    NightVision,
    Weakness,
    Slowness,
    Harming,
    Invisibility,
    /// Goes up. No potion does it.
    Levitation,
    /// Health on top of the rest, gone first: as much as its level. Of golden
    /// apples.
    Absorption,
    /// Hurts like poison, but kills. Of withers and their skeletons.
    Wither,
    /// These three are only from beacons.
    Haste,
    Resistance,
    JumpBoost,
    SlowFalling,
}

/// What was added to a potion.
pub const PLAIN: u8 = 0;
pub const LONG: u8 = 1;
pub const STRONG: u8 = 2;

impl Effect {
    pub const COUNT: usize = 18;
    pub const ALL: [Self; Self::COUNT] = [
        Self::Speed,
        Self::Strength,
        Self::Healing,
        Self::Regeneration,
        Self::Poison,
        Self::FireResistance,
        Self::NightVision,
        Self::Weakness,
        Self::Slowness,
        Self::Harming,
        Self::Invisibility,
        Self::Levitation,
        Self::Absorption,
        Self::Wither,
        Self::Haste,
        Self::Resistance,
        Self::JumpBoost,
        Self::SlowFalling,
    ];

    /// The potion to drink, or something to show it.
    pub fn potion(self) -> Block {
        match self {
            Self::Levitation => return Block::PoppedChorusFruit,
            Self::Absorption => return Block::GoldenApple,
            Self::Wither => return Block::WitherSkull,
            Self::Haste => return Block::DiamondPickaxe,
            Self::Resistance => return Block::IronChestplate,
            Self::JumpBoost => return Block::Feather,
            Self::SlowFalling => return Block::SlowFallingPotion,
            _ => {}
        }
        let number = Block::SpeedPotion as u16 + self as u16;
        Block::from_number(number).unwrap_or(Block::WaterBottle)
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Speed => "Speed",
            Self::Strength => "Strength",
            Self::Healing => "Healing",
            Self::Regeneration => "Regeneration",
            Self::Poison => "Poison",
            Self::FireResistance => "Fire resistance",
            Self::NightVision => "Night vision",
            Self::Weakness => "Weakness",
            Self::Slowness => "Slowness",
            Self::Harming => "Harming",
            Self::Invisibility => "Invisibility",
            Self::Levitation => "Levitation",
            Self::Absorption => "Absorption",
            Self::Wither => "Wither",
            Self::Haste => "Haste",
            Self::Resistance => "Resistance",
            Self::JumpBoost => "Jump boost",
            Self::SlowFalling => "Slow falling",
        }
    }

    /// Doesn't last.
    pub fn is_instant(self) -> bool {
        matches!(self, Self::Healing | Self::Harming)
    }

    /// How long a potion lasts. The numbers are those of Minecraft.
    pub fn seconds(self, power: u8) -> f32 {
        let all = match self {
            Self::Healing | Self::Harming => return 0.0,
            Self::Regeneration => [45.0, 90.0, 22.5],
            Self::Poison => [45.0, 90.0, 21.6],
            Self::Wither => [10.0; 3],
            Self::Weakness | Self::SlowFalling => [90.0, 240.0, 90.0],
            Self::Slowness => [90.0, 240.0, 20.0],
            _ => [180.0, 480.0, 90.0],
        };
        all[power.min(STRONG) as usize]
    }

    pub fn level(self, power: u8) -> u8 {
        match (self, power) {
            (Self::Slowness, STRONG) => 4,
            (_, STRONG) => 2,
            _ => 1,
        }
    }

    fn can_be(self, power: u8) -> bool {
        match power {
            LONG => !self.is_instant(),
            STRONG => !matches!(
                self,
                Self::FireResistance
                    | Self::NightVision
                    | Self::Weakness
                    | Self::Invisibility
                    | Self::SlowFalling
            ),
            _ => true,
        }
    }
}

impl Block {
    /// Of a potion, to drink or to throw.
    pub fn effect(self) -> Option<Effect> {
        if !self.is_bottled() {
            return None;
        }
        if matches!(
            self,
            Self::SlowFallingPotion | Self::SplashSlowFallingPotion
        ) {
            return Some(Effect::SlowFalling);
        }
        let first = match self.is_splash() {
            true => Self::SplashSpeedPotion,
            false => Self::SpeedPotion,
        };
        let number = (self as u16).checked_sub(first as u16)?;
        Effect::ALL.get(number as usize).copied()
    }

    /// Breaks where it lands.
    pub fn is_splash(self) -> bool {
        (Self::SplashSpeedPotion as u16..=Self::SplashInvisibilityPotion as u16)
            .contains(&(self as u16))
            || self == Self::SplashSlowFallingPotion
    }

    /// Of a potion to drink: the one to throw.
    fn splashed(self) -> Option<Self> {
        if self == Self::SlowFallingPotion {
            return Some(Self::SplashSlowFallingPotion);
        }
        let shift = Self::SplashSpeedPotion as u16 - Self::SpeedPotion as u16;
        Self::from_number(self as u16 + shift)
    }

    /// Leaves an empty bottle.
    pub fn is_drink(self) -> bool {
        (Self::WaterBottle as u16..=Self::InvisibilityPotion as u16).contains(&(self as u16))
            || self == Self::SlowFallingPotion
    }

    /// Goes at the bottom of a brewing stand.
    pub fn is_bottled(self) -> bool {
        self.is_drink() || self.is_splash()
    }

    /// Goes at the top of it.
    pub fn is_ingredient(self) -> bool {
        use Block::*;
        matches!(
            self,
            NetherWart
                | Sugar
                | BlazePowder
                | GlisteringMelon
                | GhastTear
                | SpiderEye
                | MagmaCream
                | GoldenCarrot
                | FermentedSpiderEye
                | Redstone
                | GlowstoneDust
                | Gunpowder
                | PhantomMembrane
        )
    }
}

/// What a potion and its power become with an ingredient, if anything.
pub fn brew((potion, power): (Block, u8), ingredient: Block) -> Option<(Block, u8)> {
    use Block::*;
    let effect = potion.effect();
    let change = |effect: Effect| {
        let turned = effect.potion();
        let turned = match potion.is_splash() {
            true => turned.splashed()?,
            false => turned,
        };
        let power = if effect.can_be(power) { power } else { PLAIN };
        Some((turned, power))
    };
    match (potion, ingredient) {
        (WaterBottle, NetherWart) => Some((AwkwardPotion, PLAIN)),
        (WaterBottle, FermentedSpiderEye) => change(Effect::Weakness),
        (AwkwardPotion, Sugar) => change(Effect::Speed),
        (AwkwardPotion, BlazePowder) => change(Effect::Strength),
        (AwkwardPotion, GlisteringMelon) => change(Effect::Healing),
        (AwkwardPotion, GhastTear) => change(Effect::Regeneration),
        (AwkwardPotion, SpiderEye) => change(Effect::Poison),
        (AwkwardPotion, MagmaCream) => change(Effect::FireResistance),
        (AwkwardPotion, GoldenCarrot) => change(Effect::NightVision),
        (AwkwardPotion, PhantomMembrane) => change(Effect::SlowFalling),
        (_, FermentedSpiderEye) => match effect? {
            Effect::Speed => change(Effect::Slowness),
            Effect::Healing | Effect::Poison => change(Effect::Harming),
            Effect::NightVision => change(Effect::Invisibility),
            _ => None,
        },
        (_, Redstone) if power == PLAIN && effect?.can_be(LONG) => Some((potion, LONG)),
        (_, GlowstoneDust) if power == PLAIN && effect?.can_be(STRONG) => Some((potion, STRONG)),
        (_, Gunpowder) if !potion.is_splash() => {
            effect?;
            Some((potion.splashed()?, power))
        }
        _ => None,
    }
}

/// What works on someone now: a level, and the seconds left, for each effect.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Effects([(u8, f32); Effect::COUNT]);

impl Effects {
    /// 0 without it.
    pub fn level(&self, effect: Effect) -> u8 {
        self.0[effect as usize].0
    }

    /// A weaker one changes nothing.
    pub fn add(&mut self, effect: Effect, level: u8, seconds: f32) {
        let now = &mut self.0[effect as usize];
        if level > now.0 || level == now.0 && seconds > now.1 {
            *now = (level, seconds);
        }
    }

    pub fn end(&mut self, effect: Effect) {
        self.0[effect as usize] = (0, 0.0);
    }

    /// What is left of some damage after `Effect::Absorption`.
    pub fn absorb(&mut self, damage: u8) -> u8 {
        let shield = &mut self.0[Effect::Absorption as usize];
        let absorbed = damage.min(shield.0);
        shield.0 -= absorbed;
        damage - absorbed
    }

    pub fn all(&self) -> impl Iterator<Item = (Effect, u8, f32)> {
        let all = Effect::ALL.into_iter().zip(self.0);
        all.filter(|(_, (level, _))| *level > 0)
            .map(|(effect, (level, seconds))| (effect, level, seconds))
    }

    /// Returns whether one of them is over.
    pub fn pass(&mut self, seconds: f32) -> bool {
        let mut is_over = false;
        for effect in self.0.iter_mut().filter(|(level, _)| *level > 0) {
            effect.1 -= seconds;
            if effect.1 <= 0.0 {
                *effect = (0, 0.0);
                is_over = true;
            }
        }
        is_over
    }

    /// The health won and lost during the next `seconds`, then the health lost
    /// that can kill. Before `pass`.
    pub fn pulse(&self, seconds: f32) -> (u8, u8, u8) {
        let beats = |effect: Effect, every: f32| {
            let (level, left) = self.0[effect as usize];
            let every = every / 2_f32.powi(level as i32 - 1);
            level > 0 && (left / every).floor() != ((left - seconds) / every).floor()
        };
        (
            beats(Effect::Regeneration, 2.5) as u8,
            beats(Effect::Poison, 1.25) as u8,
            beats(Effect::Wither, 2.0) as u8,
        )
    }

    /// How many times faster it makes us.
    pub fn speed(&self) -> f64 {
        let (fast, slow) = (self.level(Effect::Speed), self.level(Effect::Slowness));
        (1.0 + 0.2 * fast as f64) * (1.0 - 0.15 * slow as f64).max(0.0)
    }

    /// How many times faster it makes us dig.
    pub fn digging(&self) -> f64 {
        1.0 + 0.2 * self.level(Effect::Haste) as f64
    }

    /// What is left of some damage.
    pub fn resist(&self, damage: u8) -> u8 {
        let left = 5_u32.saturating_sub(self.level(Effect::Resistance) as u32);
        (damage as u32 * left).div_ceil(5) as u8
    }

    /// What a hit becomes.
    pub fn strike(&self, damage: u8) -> u8 {
        let more = 3 * self.level(Effect::Strength);
        (damage + more).saturating_sub(4 * self.level(Effect::Weakness))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Block::*;

    #[test]
    fn potions_are_brewed_step_by_step() {
        let make = |ingredients: &[Block]| {
            let start = (WaterBottle, PLAIN);
            let mut steps = ingredients.iter();
            steps.try_fold(start, |potion, ingredient| brew(potion, *ingredient))
        };
        assert_eq!(make(&[NetherWart, Sugar]), Some((SpeedPotion, PLAIN)));
        assert_eq!(make(&[Sugar]), None);
        let all = [NetherWart, SpiderEye, GlowstoneDust, Gunpowder];
        assert_eq!(make(&all), Some((SplashPoisonPotion, STRONG)));
        assert_eq!(make(&[NetherWart, Sugar, Redstone, GlowstoneDust]), None);
        // It stays long, but what is instant can't be.
        let long = |last| make(&[NetherWart, last, Redstone, FermentedSpiderEye]);
        assert_eq!(long(GoldenCarrot), Some((InvisibilityPotion, LONG)));
        assert_eq!(long(SpiderEye), Some((HarmingPotion, PLAIN)));
        let slow = make(&[NetherWart, PhantomMembrane, Redstone, Gunpowder]);
        assert_eq!(slow, Some((SplashSlowFallingPotion, LONG)));
        for potion in [SlowFallingPotion, SplashSlowFallingPotion] {
            assert_eq!(potion.effect(), Some(Effect::SlowFalling));
            assert!(potion.is_item() && potion.is_splash() != potion.is_drink());
        }
        let brewed = Effect::ALL
            .into_iter()
            .filter(|effect| (*effect as usize) < Effect::Levitation as usize);
        for (i, effect) in brewed.enumerate() {
            assert_eq!(
                (effect as usize, effect.potion().effect()),
                (i, Some(effect))
            );
            let splash = brew((effect.potion(), PLAIN), Gunpowder).unwrap().0;
            assert!(splash.is_splash() && splash.is_item() && !splash.is_drink());
            assert_eq!(splash.effect(), Some(effect));
            assert_eq!(
                splash.name().to_lowercase(),
                format!("splash {}", effect.potion().name().to_lowercase())
            );
        }
        assert_eq!((AwkwardPotion.effect(), Stick.effect()), (None, None));
    }

    #[test]
    fn effects_end_and_strong_ones_stay() {
        let mut effects = Effects::default();
        effects.add(Effect::Poison, 1, 45.0);
        effects.add(Effect::Speed, 2, 10.0);
        effects.add(Effect::Speed, 1, 100.0);
        assert!((effects.speed() - 1.4).abs() < 1e-9);
        let mut lost = 0;
        let mut ends = 0;
        for _ in 0..46 * 20 {
            lost += effects.pulse(0.05).1;
            ends += effects.pass(0.05) as u32;
        }
        assert!((35..=37).contains(&lost), "{lost}");
        assert_eq!((ends, effects), (2, Effects::default()));
        let mut weak = Effects::default();
        weak.add(Effect::Weakness, 1, 5.0);
        assert_eq!((weak.strike(3), weak.strike(9)), (0, 5));
    }
}
