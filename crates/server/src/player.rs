use std::collections::HashSet;

use glam::{DVec3, IVec2, IVec3};
use protocol::{Armor, Entity, EntityKind, HAND_SLOTS, MAX_HEALTH, REACH, Stack, ToClient};
use world::{Block, Body, Effect, Effects, FACINGS, Power, Realm, World};

use worldgen::Biome;

use crate::{
    hunger::{self, Hunger},
    network::Outbox,
    orbs::points_to_next,
    pockets::Pockets,
    save::{SavedPlayer, affected},
};

/// Fastest allowed move: flying and sprinting, plus some margin for the network.
const MAX_SPEED: f64 = 60.0;
/// Before the first monster comes.
const SECONDS_OF_PEACE: f64 = 20.0;
/// Per message about their position. Slower is walking, faster is flying.
const SPRINT_STEP: std::ops::Range<f64> = 0.26..0.45;
/// Going up this much in one message is a jump.
const JUMP_STEP: f64 = 0.3;

const SECONDS_OF_BREATH: f64 = 15.0;
const BUBBLES: u8 = 10;

pub struct Player {
    pub id: u32,
    /// Letters and digits only: it is also a file name.
    pub name: String,
    pub outbox: Outbox,
    pub body: Body,
    pub yaw: f32,
    pub pitch: f32,
    pub health: u8,
    pub pockets: Pockets,
    /// The bed where they come back after dying.
    pub home: Option<IVec3>,
    /// Where they lie, if they do.
    pub asleep: Option<DVec3>,
    /// Seconds since they last slept.
    pub awake: f32,
    /// The slot in hand.
    selected: u8,
    pub swings: u8,
    pub hurts: u8,
    /// Columns this player has.
    pub sent: HashSet<IVec2>,
    /// How far they may move before we find it suspicious.
    allowance: f64,
    pub hunger: Hunger,
    /// Their level, and the points toward the next one.
    pub experience: (u32, u32),
    /// Changes what tables offer.
    pub enchantings: u32,
    /// Seconds spent in a portal. Negative right after using one, until they
    /// leave it.
    pub in_portal: f64,
    /// Where they are going, until it is there.
    pub travel: Option<IVec3>,
    /// The last value they were told.
    shown_food: u8,
    is_rising: bool,
    /// Seconds of fire left.
    pub fire: f64,
    /// Seconds before the next wound from fire, lava or water.
    until_wound: f64,
    /// Where they were when thorns last hurt them, or could.
    pricked_at: DVec3,
    /// Seconds of air left.
    breath: f64,
    /// The last bubbles and fire they were told about.
    shown_air: (u8, bool),
    /// Seconds before one may appear nearby.
    pub until_monster: f64,
    /// What they know of the boss they fight, see `ToClient::Boss`.
    pub shown_boss: (u8, bool),
    /// The last one they were told about.
    pub biome: Option<Biome>,
    pub creative: bool,
    pub effects: Effects,
    pub gliding: bool,
    /// Seconds in the air since the wings last wore out.
    until_worn: f64,
    /// Can use commands.
    pub is_operator: bool,
    /// The connection is dead: remove them.
    /// In a boat: how far from its middle.
    pub seat: Option<DVec3>,
    /// Pushes the minecart they are in.
    pub leans: bool,
    /// Holds a shield up, if they have one.
    pub guards: bool,
    pub gone: bool,
}

impl Player {
    pub fn new(id: u32, name: String, outbox: Outbox, saved: SavedPlayer) -> Self {
        Self {
            id,
            name,
            outbox,
            body: Body::new(saved.position, 0.3, 1.8),
            yaw: 0.0,
            pitch: 0.0,
            health: saved.health.clamp(1, MAX_HEALTH),
            pockets: Pockets::new(saved.inventory),
            home: saved.home,
            asleep: None,
            awake: saved.awake,
            selected: 0,
            swings: 0,
            hurts: 0,
            sent: HashSet::new(),
            allowance: MAX_SPEED,
            hunger: Hunger::new(saved.food.0, saved.food.1),
            experience: saved.experience,
            enchantings: id,
            in_portal: 0.0,
            travel: None,
            shown_food: u8::MAX,
            is_rising: false,
            fire: 0.0,
            until_wound: 0.0,
            pricked_at: saved.position,
            breath: SECONDS_OF_BREATH,
            shown_air: (BUBBLES, false),
            until_monster: SECONDS_OF_PEACE,
            shown_boss: (0, false),
            biome: None,
            creative: saved.creative,
            effects: saved.effects,
            gliding: false,
            until_worn: 1.0,
            is_operator: false,
            seat: None,
            leans: false,
            guards: false,
            gone: false,
        }
    }

    pub fn send(&mut self, message: ToClient) {
        self.gone |= !self.outbox.send(message);
    }

    pub fn tick(&mut self, seconds: f64) {
        self.allowance = (self.allowance + MAX_SPEED * seconds).min(MAX_SPEED);
        let (won, lost, _) = self.effects.pulse(seconds as f32);
        if self.effects.pass(seconds as f32) {
            self.send_effects();
        }
        self.gliding &= self.pockets.wings().is_some();
        if self.creative {
            return;
        }
        if self.gliding {
            self.until_worn -= seconds;
            if self.until_worn <= 0.0 {
                self.until_worn = 1.0;
                self.pockets.wear_wings_down();
                self.send_inventory();
            }
        }
        if won > 0 {
            self.heal(won);
        }
        // Poison alone doesn't kill.
        if lost > 0 && self.health > 1 {
            self.health -= 1;
            self.hurts = self.hurts.wrapping_add(1);
            let health = self.health;
            self.send(ToClient::Health { health });
        }
        let is_hurt = self.health < MAX_HEALTH;
        let health = match self.hunger.tick(is_hurt, seconds as f32) {
            hunger::Effect::Nothing => self.health,
            hunger::Effect::Heal => self.health + 1,
            // Hunger alone doesn't kill.
            hunger::Effect::Starve => self.health.saturating_sub(1).max(1),
        };
        if health != self.health {
            self.health = health;
            self.send(ToClient::Health { health });
        }
        let food = self.hunger.food;
        if food != self.shown_food {
            self.shown_food = food;
            self.send(ToClient::Hunger { food });
        }
    }

    pub fn heal(&mut self, health: u8) {
        self.health = (self.health + health).min(MAX_HEALTH);
        let health = self.health;
        self.send(ToClient::Health { health });
    }

    pub fn send_effects(&mut self) {
        let effects = affected(&self.effects);
        self.send(ToClient::Effects { effects });
    }

    /// In the End, but not on the outer islands.
    pub fn fights_dragon(&self) -> bool {
        let place = self.body.position;
        let is_in_end = Realm::at(place.x as i32) == Realm::End;
        let away = Realm::local(place).with_y(0.0).length();
        self.travel.is_none() && is_in_end && away < 500.0
    }

    /// By a cactus beside or under them, or a bush where they move.
    fn is_stung(&mut self, world: &World) -> bool {
        const REACH: f64 = 0.36;
        let place = self.body.position;
        let moved = place.distance(self.pricked_at) > 0.02;
        if self.body.in_bush && moved {
            self.pricked_at = place;
            return true;
        }
        let sides = [DVec3::X, DVec3::NEG_X, DVec3::Z, DVec3::NEG_Z];
        let is_cactus = |at: DVec3| world.block(at.floor().as_ivec3()) == Block::Cactus;
        is_cactus(place - DVec3::Y * 0.1)
            || sides.into_iter().any(|side| {
                let beside = place + side * REACH;
                is_cactus(beside + DVec3::Y * 0.2) || is_cactus(beside + DVec3::Y * 1.5)
            })
    }

    /// Fire, lava, water, thorns and withers. Returns how much they hurt.
    pub fn endure(&mut self, world: &World, seconds: f64) -> u8 {
        self.body.soak(world);
        if self.creative {
            return 0;
        }
        let feet = world.block(self.body.position.floor().as_ivec3());
        let is_under = world.block(self.eyes().floor().as_ivec3()).is_water();
        self.fire -= seconds;
        if self.body.in_lava {
            self.fire = 15.0;
        } else if self.body.in_water {
            self.fire = 0.0;
        } else if feet == Block::Fire {
            self.fire = self.fire.max(8.0);
        }
        let longer = self.pockets.armor_level(Power::Respiration) as f64;
        self.breath = match is_under {
            true => (self.breath - seconds / (1.0 + longer)).max(0.0),
            false => SECONDS_OF_BREATH,
        };
        let bubbles = (self.breath / SECONDS_OF_BREATH * BUBBLES as f64).ceil() as u8;
        let air = (bubbles, self.fire > 0.0);
        if air != self.shown_air {
            self.shown_air = air;
            self.send(ToClient::Breath { bubbles });
            self.send(ToClient::Burn { burning: air.1 });
        }
        self.until_wound -= seconds;
        let (_, _, withered) = self.effects.pulse(seconds as f32);
        let burns = self.effects.level(Effect::FireResistance) == 0;
        let is_hot = self.fire > 0.0 || feet == Block::Campfire;
        let (in_lava, on_fire) = (self.body.in_lava && burns, is_hot && burns);
        let (damage, pause) = match (in_lava, bubbles == 0, on_fire) {
            (true, ..) => (4, 0.5),
            (_, true, _) => (2, 1.0),
            (.., true) => (1, 1.0),
            _ if self.is_stung(world) => (1, 0.5),
            _ => return withered,
        };
        if self.until_wound > 0.0 {
            return withered;
        }
        self.until_wound = pause;
        damage + withered
    }

    pub fn move_to(&mut self, position: DVec3, yaw: f32, pitch: f32) {
        self.yaw = if yaw.is_finite() { yaw } else { 0.0 };
        self.pitch = if pitch.is_finite() { pitch } else { 0.0 };
        let distance = position.distance(self.body.position);
        // Walls stop us before the last block.
        let block = position.floor().as_ivec3();
        let is_inside = Realm::at(block.x).contains(block);
        // The new place isn't ready.
        if self.travel.is_some() {
            return;
        }
        if distance > self.allowance || !is_inside {
            self.send(ToClient::Teleport {
                position: self.body.position,
            });
            return;
        }
        self.allowance -= distance;
        if self.seat.is_some() {
            self.body.position = position;
            return;
        }
        let travel = position - self.body.position;
        let flat = travel.with_y(0.0).length();
        let sprints = SPRINT_STEP.contains(&(flat / self.effects.speed().max(0.1)));
        if sprints {
            self.hunger.tire(flat as f32 * 0.1);
        }
        let rises = travel.y > JUMP_STEP;
        // Not when flying up.
        if rises && !self.is_rising && travel.y < 0.5 {
            self.hunger.tire(if sprints { 0.2 } else { 0.05 });
        }
        self.is_rising = rises;
        self.body.position = position;
    }

    pub fn teleport(&mut self, position: DVec3) {
        self.body.position = position;
        self.send(ToClient::Teleport { position });
    }

    /// Same as in camera.rs.
    pub fn look(&self) -> DVec3 {
        let (yaw, pitch) = (self.yaw as f64, self.pitch as f64);
        DVec3::new(
            yaw.sin() * pitch.cos(),
            pitch.sin(),
            -yaw.cos() * pitch.cos(),
        )
    }

    /// The side of the player, for a block they place.
    pub fn side(&self) -> IVec3 {
        let look = self.look();
        FACINGS
            .into_iter()
            .min_by(|a, b| a.as_dvec3().dot(look).total_cmp(&b.as_dvec3().dot(look)))
            .unwrap_or(IVec3::Z)
    }

    /// The same, or up when looking down.
    pub fn closest_side(&self) -> IVec3 {
        match self.look().y {
            ..-0.75 => IVec3::Y,
            0.75.. => IVec3::NEG_Y,
            _ => self.side(),
        }
    }

    /// In the chat.
    pub fn answer(&mut self, line: String) {
        self.send(ToClient::Said { line });
    }

    pub fn tell(&mut self, text: &str) {
        self.send(ToClient::Message { text: text.into() });
    }

    pub fn eyes(&self) -> DVec3 {
        self.body.position + DVec3::Y * protocol::EYE_HEIGHT
    }

    /// With some margin, because our idea of their position is a bit late.
    pub fn can_reach(&self, block: IVec3) -> bool {
        let eyes = self.eyes();
        let closest = eyes.clamp(block.as_dvec3(), block.as_dvec3() + 1.0);
        eyes.distance(closest) < REACH + 1.5
    }

    pub fn hold(&mut self, slot: u8) {
        if (slot as usize) < HAND_SLOTS {
            self.selected = slot;
        }
    }

    /// Air if their hand is empty.
    pub fn in_hand(&self) -> Block {
        self.pockets.block(self.selected).unwrap_or(Block::Air)
    }

    pub fn selected(&self) -> u8 {
        self.selected
    }

    pub fn held(&self) -> &Stack {
        self.pockets.stack(self.selected)
    }

    pub fn replace_held(&mut self, stack: Stack) {
        self.pockets.replace(self.selected, stack);
        self.send_inventory();
    }

    /// Whether what is in hand broke after being used.
    pub fn use_tool(&mut self, uses: u16, luck: u32) -> bool {
        if self.creative || self.in_hand().durability().is_none() {
            return false;
        }
        let is_broken = self.pockets.wear_down(self.selected, uses, luck);
        self.send_inventory();
        is_broken
    }

    pub fn earn(&mut self, points: u32) {
        let (level, have) = &mut self.experience;
        *have = have.saturating_add(points);
        while *have >= points_to_next(*level) {
            *have -= points_to_next(*level);
            *level += 1;
        }
        self.send_experience();
    }

    pub fn send_experience(&mut self) {
        let (level, points) = self.experience;
        let part = (points as u64 * 255 / points_to_next(level) as u64) as u8;
        self.send(ToClient::Experience { level, part });
    }

    /// Uses one of what is in hand.
    pub fn take_from_hand(&mut self) {
        if !self.creative {
            self.pockets.take_one(self.selected);
        }
        self.send_inventory();
    }

    pub fn send_inventory(&mut self) {
        self.send(ToClient::Inventory {
            slots: self.pockets.shown(),
        });
    }

    pub fn saved(&self) -> SavedPlayer {
        SavedPlayer {
            position: self.body.position,
            health: self.health,
            inventory: self.pockets.saved(),
            home: self.home,
            experience: self.experience,
            creative: self.creative,
            effects: self.effects.clone(),
            awake: self.awake,
            food: (self.hunger.food, self.hunger.reserve),
        }
    }

    pub fn entity(&self) -> Entity {
        let [helmet, chestplate, leggings, boots] = self.pockets.armor();
        let is_hidden = self.effects.level(Effect::Invisibility) > 0;
        Entity {
            id: self.id,
            kind: EntityKind::Player {
                held: self.in_hand(),
                other: self
                    .pockets
                    .block(protocol::OFF_HAND as u8)
                    .unwrap_or(Block::Air),
                guards: self.guards,
                gliding: self.gliding,
                sitting: self.seat.is_some(),
                hidden: is_hidden,
                armor: Armor {
                    helmet,
                    chestplate,
                    leggings,
                    boots,
                },
            },
            position: self.body.position + self.seat.unwrap_or_default(),
            yaw: self.yaw,
            pitch: self.pitch,
            swings: self.swings,
            hurts: self.hurts,
            burning: self.fire > 0.0,
            name: if is_hidden {
                String::new()
            } else {
                self.name.clone()
            },
        }
    }
}
