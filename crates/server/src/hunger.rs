//! How hungry a player is. The numbers are those of Minecraft.

use world::Food;

pub const MOST: u8 = 20;
/// At the start.
pub const RESERVE: f32 = 5.0;
/// Being tired by this much costs one point.
const EFFORT_PER_POINT: f32 = 4.0;
const EFFORT_TO_HEAL: f32 = 6.0;
const SECONDS_PER_HEAL: f32 = 4.0;
const SECONDS_PER_QUICK_HEAL: f32 = 0.5;
/// From this much food, wounds heal.
const HEALS_FROM: u8 = 18;

pub struct Hunger {
    pub food: u8,
    /// Used before the food itself.
    pub reserve: f32,
    effort: f32,
    waited: f32,
}

/// What happens to the health.
#[derive(Debug, PartialEq)]
pub enum Effect {
    Nothing,
    Heal,
    Starve,
}

impl Hunger {
    pub fn new(food: u8, reserve: f32) -> Self {
        let food = food.min(MOST);
        let reserve = if reserve.is_finite() { reserve } else { 0.0 };
        Self {
            food,
            reserve: reserve.clamp(0.0, food as f32),
            effort: 0.0,
            waited: 0.0,
        }
    }

    pub fn tire(&mut self, effort: f32) {
        self.effort += effort;
        while self.effort >= EFFORT_PER_POINT {
            self.effort -= EFFORT_PER_POINT;
            if self.reserve > 0.0 {
                self.reserve = (self.reserve - 1.0).max(0.0);
            } else {
                self.food = self.food.saturating_sub(1);
            }
        }
    }

    /// Returns false when full.
    pub fn eat(&mut self, food: &Food) -> bool {
        let is_hungry = self.food < MOST;
        if is_hungry {
            self.food = (self.food + food.points).min(MOST);
            self.reserve = (self.reserve + food.reserve).min(self.food as f32);
        }
        is_hungry
    }

    pub fn tick(&mut self, is_hurt: bool, seconds: f32) -> Effect {
        let (every, effect) = match self.food {
            0 => (SECONDS_PER_HEAL, Effect::Starve),
            MOST if is_hurt && self.reserve > 0.0 => (SECONDS_PER_QUICK_HEAL, Effect::Heal),
            HEALS_FROM.. if is_hurt => (SECONDS_PER_HEAL, Effect::Heal),
            _ => {
                self.waited = 0.0;
                return Effect::Nothing;
            }
        };
        self.waited += seconds;
        if self.waited < every {
            return Effect::Nothing;
        }
        self.waited = 0.0;
        if effect == Effect::Heal {
            self.tire(EFFORT_TO_HEAL);
        }
        effect
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use world::Block;

    #[test]
    fn effort_makes_hungry_and_food_heals() {
        let mut hunger = Hunger::new(20, 5.0);
        let meat = Block::CookedBeef.food().unwrap();
        assert!(!hunger.eat(&meat), "full");
        hunger.tire(20.0);
        assert_eq!((hunger.food, hunger.reserve), (20, 0.0));
        hunger.tire(12.0);
        assert_eq!(hunger.food, 17);
        assert_eq!(
            hunger.tick(true, 10.0),
            Effect::Nothing,
            "too hungry to heal"
        );
        assert!(hunger.eat(&meat));
        assert_eq!(hunger.food, 20);
        assert_eq!(hunger.tick(true, 0.6), Effect::Heal);
        assert_eq!(hunger.tick(false, 9.0), Effect::Nothing);
        hunger.tire(400.0);
        assert_eq!(hunger.food, 0);
        assert_eq!(hunger.tick(true, 4.1), Effect::Starve);
    }
}
