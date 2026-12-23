use std::{
    collections::{HashMap, HashSet, VecDeque},
    time::{Duration, Instant},
};

use glam::{DVec3, IVec3, Mat4, Vec3, Vec3Swizzles};
use protocol::{
    Click, HAND_SLOTS, INVENTORY_SLOTS, LONGEST_TEXT, MAX_HEALTH, NO_TARGET, Noise, OFF_HAND,
    Offer, REACH, SIGN_LINES, Stack, ToClient, ToServer, sign_text,
};
use winit::{event::MouseButton, keyboard::KeyCode};
use world::{Block, Body, DAY_SECONDS, Effects, Hit, MORNING, Power, Realm};

use crate::{
    audio::Audio,
    chunks::{Chunks, Stats},
    connection::Connection,
    creatures::{Creatures, STEPS_PER_BLOCK, crosses_step},
    hud,
    lamp_light::Light,
    map::Map,
    models::Boxes,
    particles::Particles,
    player::{Player, Ride},
    synth::Effect,
    terrain::Terrain,
    ui::Ui,
    weather::Weather,
};

/// Time between two hits, or placed blocks, while holding the button.
const SECONDS_PER_ACTION: f64 = 0.25;
/// Between a broken block and the start of the next one.
const SECONDS_AFTER_BREAK: f64 = 0.12;
const SWING_SECONDS: f64 = 0.3;
/// Pressing forward twice this fast sprints.
const DOUBLE_PRESS: Duration = Duration::from_millis(300);
const SECONDS_OF_NAME: f64 = 1.5;
const SECONDS_TO_EAT: f64 = 1.6;
const SECONDS_TO_DRAW: f64 = 1.0;
const SECONDS_PER_BITE: f64 = 0.32;
/// With this much food or less, we can't sprint.
const HUNGRY: u8 = 6;
const SECONDS_OF_MESSAGE: f64 = 4.0;
const TIME_OF_CHAT: Duration = Duration::from_secs(10);
const MOST_LINES: usize = 50;
/// Doors and beds are not drawn further than this.
const MODEL_DISTANCE: f64 = 96.0;
/// The letters of signs are too small further than this.
const READING_DISTANCE: f64 = 32.0;
const SECONDS_PER_MOVE: f64 = 1.0 / protocol::TICKS_PER_SECOND as f64;

/// The inventory screen.
struct Pockets {
    /// Where the mouse is, in screen pixels.
    mouse: (f32, f32),
    window: hud::Window,
    is_shift_held: bool,
    /// What we call the thing on the anvil.
    name: String,
}

/// Our letters are the English ones.
fn without_accent(letter: char) -> char {
    match letter {
        'à' | 'â' | 'ä' => 'a',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'î' | 'ï' => 'i',
        'ô' | 'ö' => 'o',
        'ù' | 'û' | 'ü' => 'u',
        'ç' => 'c',
        letter => letter,
    }
}

const SECONDS_OF_ROCKET: f64 = 1.2;

/// What happens on this computer. The server decides the rest.
pub struct Game {
    pub player: Player,
    connection: Connection,
    /// Why we can't play anymore.
    lost: Option<String>,
    terrain: Terrain,
    creatures: Creatures,
    audio: Audio,
    /// Like those of creatures, for the sound of our feet.
    step: f32,
    names: Vec<String>,
    inventory: Vec<Stack>,
    selected: usize,
    pockets: Option<Pockets>,
    /// Seconds left to show the name of what we hold.
    naming: f64,
    /// From the server, and for how many more seconds.
    message: (String, f64),
    /// What everyone said, and when.
    chat: VecDeque<(String, Instant)>,
    /// What we are writing to them.
    typed: Option<String>,
    /// The sign we are writing on, and what we wrote.
    writing: Option<(IVec3, String)>,
    /// What they say.
    signs: HashMap<IVec3, String>,
    health: u8,
    food: u8,
    /// Air left under water, out of 10.
    bubbles: u8,
    /// What is left of the dragon, up to 255. 0 without one.
    boss: (u8, bool),
    /// Our level, and how much of the next one is done, up to 255.
    experience: (u32, u8),
    /// Of the last villager we talked to.
    offers: Vec<Offer>,
    /// The offers are those of a beacon.
    is_at_beacon: bool,
    burning: bool,
    /// What the server knows.
    was_gliding: bool,
    effects: Effects,
    /// Seconds spent in a portal.
    portal: f64,
    /// Seconds spent chewing.
    eating: f64,
    /// Seconds since the sun rose.
    pub time: f64,
    /// Where compasses point.
    spawn: DVec3,
    pub map: Map,
    pub weather: Weather,
    /// Seconds left of the red flash after being hit.
    hurt: f64,
    /// Physical positions, so WASD is ZQSD on an AZERTY keyboard.
    held_keys: HashSet<KeyCode>,
    /// What the server knows: we push the minecart we are in.
    leans: bool,
    held_button: Option<MouseButton>,
    /// Seconds before the next one.
    until_action: f64,
    until_move: f64,
    /// The block we are breaking, and for how many seconds.
    digging: Option<(IVec3, f64)>,
    particles: Particles,
    last_forward: Option<Instant>,
    last_jump: Option<Instant>,
    /// Where the hand is because of our steps.
    sway: Vec3,
    /// Seconds left in the movement of our arm.
    swing: f64,
    show_stats: bool,
    /// Average over the last frames, or the number would be unreadable.
    frame_seconds: f32,
}

impl Game {
    pub fn new(connection: Connection) -> Self {
        Self {
            player: Player::new(connection.position),
            connection,
            lost: None,
            terrain: Terrain::new(),
            creatures: Creatures::default(),
            audio: Audio::new(),
            step: 0.0,
            names: Vec::new(),
            inventory: Vec::new(),
            selected: 0,
            pockets: None,
            naming: 0.0,
            message: (String::new(), 0.0),
            chat: VecDeque::new(),
            typed: None,
            writing: None,
            signs: HashMap::new(),
            health: MAX_HEALTH,
            food: MAX_HEALTH,
            bubbles: hud::BUBBLES,
            boss: (0, false),
            experience: (0, 0),
            offers: Vec::new(),
            is_at_beacon: false,
            burning: false,
            was_gliding: false,
            effects: Effects::default(),
            portal: 0.0,
            eating: 0.0,
            time: MORNING,
            spawn: DVec3::ZERO,
            map: Map::new(),
            weather: Weather::default(),
            hurt: 0.0,
            held_keys: HashSet::new(),
            leans: false,
            held_button: None,
            until_action: 0.0,
            until_move: 0.0,
            digging: None,
            particles: Particles::default(),
            last_forward: None,
            last_jump: None,
            sway: Vec3::ZERO,
            swing: 0.0,
            show_stats: true,
            frame_seconds: 1.0 / 60.0,
        }
    }

    /// Why we can't play anymore, if so.
    pub fn take_lost(&mut self) -> Option<String> {
        self.lost.take()
    }

    pub fn measure(&mut self, frame: Duration) {
        self.frame_seconds += (frame.as_secs_f32() - self.frame_seconds) * 0.05;
    }

    pub fn update(&mut self, device: &wgpu::Device, chunks: &mut Chunks, seconds: f64) {
        self.receive(chunks);
        self.creatures.update(seconds);
        if let Some(ride) = self.player.ride.as_ref().filter(|ride| !ride.rows)
            && let Some(boat) = self.creatures.0.get(&ride.boat)
        {
            self.player.follow(boat.position, boat.yaw);
            let leans = self.held_keys.contains(&KeyCode::KeyW);
            if leans != self.leans {
                self.leans = leans;
                self.connection.send(ToServer::Lean { forward: leans });
            }
        }
        let before = self.player.body.position;
        let blocks = self
            .player
            .update(&self.terrain.world, &self.held_keys, seconds) as f32;
        if self.player.gliding != self.was_gliding {
            self.was_gliding = self.player.gliding;
            let gliding = self.was_gliding;
            self.connection.send(ToServer::Glide { gliding });
        }
        if world::fall_damage(blocks) > 0 {
            self.connection.send(ToServer::Land { blocks });
        }
        if let Some(ride) = self.player.ride.as_ref().filter(|ride| ride.rows) {
            self.creatures
                .move_boat(ride.boat, ride.hull.position, ride.yaw);
        }
        self.play_steps(self.player.body.position - before);
        self.sway = self.player.bob(self.step, seconds);
        self.particles.update(&self.terrain.world, seconds);
        self.terrain
            .update(device, chunks, self.player.body.position);

        if self.has_map() {
            let center = self.player.camera.position;
            self.map.update(&self.terrain.world, center);
        }
        self.time = (self.time + seconds) % DAY_SECONDS;
        let eyes = self.player.camera.position;
        self.weather.update(eyes, seconds);
        let rain = self.weather.loudness(&self.terrain.world, eyes);
        self.audio.rain(rain);
        self.hurt -= seconds;
        self.effects.pass(seconds as f32);
        let feet = self.player.body.position.floor().as_ivec3();
        // Everything turns purple before we leave.
        self.portal = match self.terrain.world.block(feet).is_portal() {
            true => self.portal + seconds,
            false => 0.0,
        };
        self.naming -= seconds;
        self.message.1 -= seconds;
        self.swing -= seconds;
        self.until_action -= seconds;
        self.dig(seconds);
        self.eat(seconds);
        self.draw(seconds);
        if let Some(button) = self.held_button
            && self.until_action <= 0.0
        {
            self.until_action = SECONDS_PER_ACTION;
            self.act(button);
        }
        self.guard();
        self.until_move -= seconds;
        if self.until_move <= 0.0 {
            self.until_move = SECONDS_PER_MOVE;
            self.send_move();
        }
    }

    fn send_move(&self) {
        if let Some(ride) = self.player.ride.as_ref().filter(|ride| ride.rows) {
            self.connection.send(ToServer::Steer { yaw: ride.yaw });
        }
        self.connection.send(ToServer::Move {
            position: self.player.body.position,
            yaw: self.player.camera.yaw,
            pitch: self.player.camera.pitch,
        });
    }

    /// Holding the button with a bow draws it. Crossbows are loaded the same way.
    fn draw(&mut self, seconds: f64) {
        let has_arrow = || {
            let slots = self.inventory.iter().take(INVENTORY_SLOTS);
            slots.into_iter().any(|slot| slot.block == Block::Arrow)
        };
        let is_drawing = self.held_button == Some(MouseButton::Right)
            && match self.in_hand() {
                Block::Bow | Block::Crossbow => has_arrow(),
                held => held == Block::Trident,
            };
        self.player.drawn = if is_drawing {
            (self.player.drawn + seconds / self.seconds_to_draw()).min(1.0)
        } else {
            0.0
        };
        if self.player.drawn >= 1.0 && self.in_hand() == Block::Crossbow {
            // The next click shoots.
            self.player.drawn = 0.0;
            self.held_button = None;
            self.shoot(1.0);
        }
    }

    fn seconds_to_draw(&self) -> f64 {
        let held = self.inventory.get(self.selected);
        let level = held.map_or(0, |held| held.level(Power::QuickCharge));
        match self.in_hand() {
            Block::Crossbow => 1.25 - 0.25 * level as f64,
            _ => SECONDS_TO_DRAW,
        }
    }

    fn shoot(&mut self, power: f32) {
        // Exactly where we look now.
        self.send_move();
        self.connection.send(ToServer::Shoot { power });
    }

    fn play_steps(&mut self, travel: DVec3) {
        let camera = &self.player.camera;
        self.audio.listen_from(camera.position, camera.look());
        let body = &self.player.body;
        let before = self.step;
        if body.in_water {
            // Swimming up and down counts too, but strokes are slower than steps.
            self.step += travel.length().min(1.0) as f32 * STEPS_PER_BLOCK * 0.5;
        } else if body.on_ground {
            self.step += travel.with_y(0.0).length().min(1.0) as f32 * STEPS_PER_BLOCK;
        }
        if crosses_step(before, self.step) {
            let effect = if body.in_water {
                Effect::Swim
            } else {
                Effect::Step
            };
            self.audio.play(effect, None, 0.35);
        }
        for position in self.creatures.take_steps() {
            let feet = (position + DVec3::Y * 0.4).floor().as_ivec3();
            let is_wet = self.terrain.world.block(feet).is_water();
            let effect = if is_wet { Effect::Swim } else { Effect::Step };
            self.audio.play(effect, Some(position), 0.6);
        }
    }

    fn receive(&mut self, chunks: &mut Chunks) {
        while self.lost.is_none() {
            match self.connection.receive() {
                Ok(Some(message)) => self.apply(message, chunks),
                Ok(None) => return,
                Err(()) => self.lost = Some("Connection to the server lost".into()),
            }
        }
    }

    fn apply(&mut self, message: ToClient, chunks: &mut Chunks) {
        match message {
            ToClient::Welcome { .. } => {}
            ToClient::Goodbye { reason } => self.lost = Some(reason),
            ToClient::Column { position, column } => {
                self.terrain.insert(position, column);
                // What they say comes next.
                self.signs
                    .retain(|place, _| world::split(*place).0.xz() != position);
            }
            ToClient::Sign { position, text } => _ = self.signs.insert(position, text),
            ToClient::AskSign { position } => {
                self.release_everything();
                let text = self.signs.get(&position).cloned().unwrap_or_default();
                self.writing = Some((position, text));
            }
            ToClient::Unload { position } => self.terrain.remove(chunks, position),
            ToClient::Block { position, block } => {
                let before = self.terrain.world.block(position);
                if before.is_breakable() && !block.is_breakable() {
                    self.particles
                        .burst(position, before, self.light_at(position.as_dvec3()));
                }
                if !block.is_sign() {
                    self.signs.remove(&position);
                }
                if before.played() != block.played() {
                    self.audio.play_disc(position, block.played());
                }
                self.terrain.set_block(position, block);
            }
            ToClient::Entities { entities } => self.creatures.receive(entities),
            ToClient::Inventory { slots } => {
                let back = slots.get(protocol::ARMOR_START + 1);
                self.player.has_wings = back.is_some_and(Stack::can_glide);
                let on_anvil = protocol::FORGED_SLOTS[0];
                if let (Some(pockets), Some(new)) = (&mut self.pockets, slots.get(on_anvil))
                    && self.inventory.get(on_anvil) != Some(new)
                {
                    pockets.name = new.name.clone();
                }
                self.inventory = slots;
            }
            ToClient::Furnace { fire, done } => {
                if let Some(pockets) = &mut self.pockets {
                    pockets.window = match pockets.window {
                        hud::Window::Furnace { .. } => hud::Window::Furnace { fire, done },
                        hud::Window::Stand { .. } => hud::Window::Stand { fuel: fire, done },
                        window => window,
                    };
                }
            }
            ToClient::Health { health } => {
                if health < self.health {
                    self.hurt = 0.3;
                }
                self.health = health;
            }
            ToClient::Hunger { food } => {
                self.food = food;
                self.player.can_sprint = food > HUNGRY;
            }
            ToClient::Breath { bubbles } => self.bubbles = bubbles,
            ToClient::Burn { burning } => self.burning = burning,
            ToClient::Effects { effects } => {
                self.effects = Effects::default();
                for affected in effects {
                    if let Some(effect) = world::Effect::ALL.get(affected.effect as usize) {
                        self.effects.add(*effect, affected.level, affected.seconds);
                    }
                }
                self.player.haste = self.effects.speed();
                self.player.lift = self.effects.level(world::Effect::Levitation) as f64;
                self.player.spring = self.effects.level(world::Effect::JumpBoost);
                self.player.floats = self.effects.level(world::Effect::SlowFalling) > 0;
            }
            ToClient::Splash { position, potion } => {
                let light = self.light_at(position.as_dvec3());
                self.particles.burst(position, potion, light);
            }
            ToClient::Teleport { position } => self.player.teleport(position),
            ToClient::Ride {
                boat,
                rows,
                ahead,
                height,
                speed,
                position,
                yaw,
            } => {
                self.leans = false;
                let ride = Ride {
                    boat,
                    rows,
                    ahead,
                    height,
                    speed,
                    hull: if speed > 0.0 {
                        Body::new(position, 0.65, 1.6)
                    } else {
                        Body::new(position, 0.69, 0.56)
                    },
                    yaw,
                };
                self.player.sit((boat != NO_TARGET).then_some(ride));
            }
            ToClient::Push { velocity } => self.player.body.velocity += velocity,
            ToClient::Players { names } => self.names = names,
            ToClient::Message { text } => self.message = (text, SECONDS_OF_MESSAGE),
            ToClient::Said { line } => {
                self.chat.push_back((line, Instant::now()));
                if self.chat.len() > MOST_LINES {
                    self.chat.pop_front();
                }
            }
            ToClient::Mode { creative } => {
                self.player.creative = creative;
                self.player.flying &= creative;
            }
            ToClient::Time { seconds } => self.time = seconds,
            ToClient::Spawn { position } => self.spawn = position,
            ToClient::Offers { offers, is_beacon } => {
                self.offers = offers;
                self.is_at_beacon = is_beacon;
                if self.pockets.is_none() {
                    self.open_pockets(hud::Window::Trade);
                }
            }
            ToClient::Experience { level, part } => self.experience = (level, part),
            ToClient::Boss { left, is_wither } => self.boss = (left, is_wither),
            ToClient::Biome { number } => {
                self.weather.biome = number;
                self.audio.enter_biome(number);
            }
            ToClient::Weather { rains, thunders } => {
                (self.weather.rains, self.weather.thunders) = (rains, thunders);
            }
            ToClient::Lightning { position } => {
                const FURTHEST: f64 = 200.0;
                let away = position.distance(self.player.camera.position) / FURTHEST;
                if away < 1.0 {
                    self.weather.strike(position);
                    let volume = 1.0 - away as f32 * 0.8;
                    self.audio.play(Effect::Thunder, None, volume);
                }
            }
            ToClient::Sound { noise, position } => {
                let effect = match noise {
                    Noise::Break {} => Effect::Break,
                    Noise::Place {} => Effect::Place,
                    Noise::Pickup {} => Effect::Pickup,
                    Noise::Attack {} => Effect::Attack,
                    Noise::Hurt {} => Effect::Hurt,
                    Noise::Groan {} => Effect::Groan,
                    Noise::Hiss {} => Effect::Hiss,
                    Noise::Explosion {} => Effect::Explosion,
                    Noise::Bleat {} => Effect::Bleat,
                    Noise::Bark {} => Effect::Bark,
                    Noise::Moo {} => Effect::Moo,
                    Noise::Oink {} => Effect::Oink,
                    Noise::Cluck {} => Effect::Cluck,
                    Noise::Eat {} => Effect::Eat,
                    Noise::Shoot {} => Effect::Shoot,
                    Noise::Thud {} => Effect::Thud,
                    Noise::Rattle {} => Effect::Rattle,
                    Noise::Chirp {} => Effect::Chirp,
                    Noise::Warp {} => Effect::Warp,
                    Noise::Moan {} => Effect::Moan,
                    Noise::Snort {} => Effect::Snort,
                    Noise::Squish {} => Effect::Squish,
                    Noise::Roar {} => Effect::Roar,
                    Noise::Hum {} => Effect::Hum,
                    Noise::Cackle {} => Effect::Cackle,
                    Noise::Meow {} => Effect::Meow,
                    Noise::Chime {} => Effect::Chime,
                    Noise::Splash {} => Effect::Swim,
                    Noise::Note { note, instrument } => {
                        self.audio.play_note(note, instrument, position);
                        return;
                    }
                };
                self.audio.play(effect, Some(position), 0.8);
            }
        }
    }

    /// Holding the button on a block ends up breaking it.
    // shortcut: the server trusts how long we took, check it there when cheating matters.
    fn dig(&mut self, seconds: f64) {
        let target = match self.held_button {
            Some(MouseButton::Left) if self.pointed_creature().is_none() => self.pointed_block(),
            _ => None,
        };
        let Some(hit) = target else {
            self.digging = None;
            return;
        };
        let spent = match self.digging {
            Some((block, spent)) if block == hit.block => spent + seconds,
            _ => seconds,
        };
        self.digging = Some((hit.block, spent));
        let block = self.terrain.world.block(hit.block);
        if spent >= self.seconds_to_dig(block) {
            self.connection.send(ToServer::Break { block: hit.block });
            // Negative: a short pause, during which the server answers.
            self.digging = Some((hit.block, -SECONDS_AFTER_BREAK));
        }
    }

    /// Nothing happens when clicking with it.
    fn is_hand_free(&self) -> bool {
        let held = self.in_hand();
        held == Block::Air || held.tool().is_some() && !held.is_hoe()
    }

    fn in_other_hand(&self) -> Block {
        let slot = self.inventory.get(OFF_HAND);
        slot.map_or(Block::Air, |slot| slot.block)
    }

    /// The slot that the right button eats from or builds with, and what is in it.
    fn used(&self) -> (u8, Block) {
        match self.in_other_hand() {
            other if self.is_hand_free() && other != Block::Air => (OFF_HAND as u8, other),
            _ => (self.selected as u8, self.in_hand()),
        }
    }

    /// See `Scene::dials`.
    pub fn dials(&self) -> [f32; 2] {
        let camera = &self.player.camera;
        if Realm::at(camera.position.x as i32) != Realm::Overworld {
            // Lost.
            return [self.time * 5.0, self.time * -7.0].map(|angle| angle as f32);
        }
        let way = self.spawn - camera.position;
        let bearing = (way.x as f32).atan2(-way.z as f32);
        // The middle of the day is a quarter after sunrise.
        let day = (self.time / DAY_SECONDS - 0.25) * std::f64::consts::TAU;
        [bearing - camera.yaw, day as f32]
    }

    fn has_map(&self) -> bool {
        let other = self.inventory.get(OFF_HAND).map(|stack| stack.block);
        self.in_hand() == Block::Map || other == Some(Block::Map)
    }

    fn has_shield(&self) -> bool {
        self.in_hand() == Block::Shield || self.used().1 == Block::Shield
    }

    fn guard(&mut self) {
        let is_held = self.held_button == Some(MouseButton::Right);
        let guards = is_held && self.has_shield() && self.pockets.is_none();
        if guards != self.player.guards {
            self.player.guards = guards;
            self.connection.send(ToServer::Guard { up: guards });
        }
    }

    /// Something that a click works on, before a shield.
    fn is_at_something(&self) -> bool {
        let creature = self.pointed_creature();
        let creature = creature.and_then(|id| self.creatures.0.get(&id));
        let is_tame = |kind: &protocol::EntityKind| {
            use protocol::EntityKind::*;
            matches!(
                kind,
                Animal { .. }
                    | Boat {}
                    | Minecart {}
                    | ChestMinecart {}
                    | Frame { .. }
                    | ArmorStand { .. }
            )
        };
        let block = self.pointed_block();
        let block = block.map(|hit| self.terrain.world.block(hit.block));
        creature.is_some_and(|creature| is_tame(&creature.kind))
            || matches!(block, Some(Block::EnchantingTable | Block::Beacon))
            || block.is_some_and(Block::is_used_by_hand)
            || self.is_at_window()
    }

    /// Carrots go in the ground rather than in our mouth.
    fn can_plant(&self) -> bool {
        let ground = self
            .pointed_block()
            .map(|hit| self.terrain.world.block(hit.block));
        let crop = self.used().1.planted();
        crop.is_some_and(|crop| ground.is_some_and(|ground| ground.feeds(crop)))
    }

    /// Holding the button with food in hand ends up eating it.
    fn eat(&mut self, seconds: f64) {
        let (slot, food) = self.used();
        let is_eating = self.held_button == Some(MouseButton::Right)
            && (self.food < MAX_HEALTH || food.is_always_eaten())
            && food.is_swallowed()
            && !self.can_plant()
            && self.pockets.is_none();
        if !is_eating {
            self.eating = 0.0;
            return;
        }
        let bite = |eating: f64| (eating / SECONDS_PER_BITE) as u32;
        let before = bite(self.eating);
        self.eating += seconds;
        if self.eating >= SECONDS_TO_EAT {
            self.eating = 0.0;
            self.connection.send(ToServer::Eat { slot });
        } else if bite(self.eating) != before {
            self.swing = SWING_SECONDS;
            self.audio.play(Effect::Eat, None, 0.7);
        }
    }

    /// The screen that opens with a right click on a block.
    fn window_of(&self, block: IVec3) -> Option<hud::Window> {
        match self.terrain.world.block(block) {
            Block::CraftingTable => Some(hud::Window::Table),
            Block::BrewingStand => Some(hud::Window::Stand { fuel: 0, done: 0 }),
            kind if kind.is_anvil() => Some(hud::Window::Anvil),
            kind if kind.base() == Block::Chest => {
                let (_, other) = world::chest_pair(&self.terrain.world, block);
                let is_double = other.is_some();
                Some(hud::Window::Chest { is_double })
            }
            Block::ShulkerBox => Some(hud::Window::Box),
            kind if kind.base() == Block::Hopper => Some(hud::Window::Hopper),
            kind if kind.base() == Block::Barrel => Some(hud::Window::Barrel),
            kind if kind.base() == Block::Dispenser => Some(hud::Window::Dispenser),
            kind if kind.base() == Block::Dropper => Some(hud::Window::Dropper),
            kind if kind.is_furnace() => Some(hud::Window::Furnace { fire: 0, done: 0 }),
            _ => None,
        }
    }

    /// In front of something that opens.
    fn is_at_window(&self) -> bool {
        let hit = self.pointed_block();
        hit.is_some_and(|hit| self.window_of(hit.block).is_some())
    }

    pub fn has_night_vision(&self) -> bool {
        self.effects.level(world::Effect::NightVision) > 0
    }

    fn act(&mut self, button: MouseButton) {
        let creature = self.pointed_creature();
        let is_at_block = || {
            let hit = self.pointed_block();
            let block = hit.map(|hit| self.terrain.world.block(hit.block));
            self.is_at_window() || block.is_some_and(Block::is_used_by_hand)
        };
        if button == MouseButton::Right
            && matches!(
                self.in_hand(),
                Block::Bow | Block::Crossbow | Block::LoadedCrossbow | Block::Trident
            )
            && !is_at_block()
        {
            if self.in_hand() == Block::LoadedCrossbow {
                self.held_button = None;
                self.shoot(1.0);
            }
            return;
        }
        if button == MouseButton::Right && self.has_shield() && !self.is_at_something() {
            return;
        }
        if button == MouseButton::Right
            && (matches!(
                self.in_hand(),
                Block::EnderPearl | Block::EyeOfEnder | Block::Egg | Block::Snowball
            ) || (self.in_hand().is_splash() || self.in_hand() == Block::FishingRod)
                && !self.is_at_window())
        {
            self.swing = SWING_SECONDS;
            // Once per press.
            self.held_button = None;
            if self.in_hand() == Block::EyeOfEnder
                && let Some(hit) = self.pointed_block()
                && self.terrain.world.block(hit.block) == Block::EndFrame
            {
                return self.connection.send(ToServer::UseOn { block: hit.block });
            }
            return self.shoot(1.0);
        }
        if button == MouseButton::Right
            && matches!(self.in_hand(), Block::Shears | Block::GlassBottle)
            && let Some(hit) = self.pointed_block()
            && self.terrain.world.block(hit.block).has_honey()
        {
            self.swing = SWING_SECONDS;
            self.held_button = None;
            return self.connection.send(ToServer::UseOn { block: hit.block });
        }
        if button == MouseButton::Right
            && matches!(self.in_hand(), Block::Bucket | Block::GlassBottle)
            && let Some(hit) = self.pointed_source()
        {
            self.swing = SWING_SECONDS;
            self.held_button = None;
            return self.connection.send(ToServer::UseOn { block: hit.block });
        }
        if button == MouseButton::Right && self.in_hand() == Block::FireworkRocket {
            self.held_button = None;
            if self.player.gliding {
                self.player.boost = SECONDS_OF_ROCKET;
                self.shoot(1.0);
            }
            return;
        }
        let is_worn = self.in_hand().armor().is_some() || self.in_hand() == Block::Elytra;
        // Given to a stand rather than worn.
        let is_at_display = creature.is_some_and(|id| {
            use protocol::EntityKind::*;
            let kind = self.creatures.0.get(&id).map(|creature| &creature.kind);
            matches!(kind, Some(Frame { .. } | ArmorStand { .. }))
        });
        if button == MouseButton::Right && is_worn && !is_at_display {
            self.held_button = None;
            let slot = self.selected as u8;
            return self.connection.send(ToServer::Wear { slot });
        }
        if button == MouseButton::Right
            && let Some(target) = creature
        {
            self.swing = SWING_SECONDS;
            // Once per press.
            self.held_button = None;
            self.connection.send(ToServer::Use { target });
            let creature = self.creatures.0.get(&target);
            let has_chest = |c: &crate::creatures::Creature| {
                matches!(c.kind, protocol::EntityKind::ChestMinecart {})
            };
            if creature.is_some_and(has_chest) {
                self.open_pockets(hud::Window::Chest { is_double: false });
            }
            return;
        }
        if button == MouseButton::Right
            && self.in_hand() == Block::Boat
            && let Some(hit) = self.pointed_source()
        {
            self.swing = SWING_SECONDS;
            self.held_button = None;
            return self.connection.send(ToServer::UseOn { block: hit.block });
        }
        if button == MouseButton::Right
            && let Some(hit) = self.pointed_block()
            && matches!(
                self.terrain.world.block(hit.block),
                Block::EnchantingTable | Block::Beacon
            )
        {
            // The offers that come back open the screen.
            self.held_button = None;
            return self.connection.send(ToServer::Open { block: hit.block });
        }
        if button == MouseButton::Right
            && let Some(hit) = self.pointed_block()
            && let Some(window) = self.window_of(hit.block)
        {
            self.connection.send(ToServer::Open { block: hit.block });
            return self.open_pockets(window);
        }
        if button == MouseButton::Right
            && let Some(hit) = self.pointed_block()
            && (self.terrain.world.block(hit.block).is_used_by_hand()
                || self.terrain.world.block(hit.block).is_fence()
                    && self.creatures.is_lead_for(hit.block))
        {
            self.swing = SWING_SECONDS;
            // Once per press.
            self.held_button = None;
            self.connection.send(ToServer::Open { block: hit.block });
            return;
        }
        match (button, self.pointed_block()) {
            (MouseButton::Left, hit) => {
                self.swing = SWING_SECONDS;
                self.connection.send(ToServer::Swing {
                    target: creature.unwrap_or(NO_TARGET),
                });
                if let (None, Some(hit)) = (creature, hit) {
                    let out = (hit.before - hit.block).as_dvec3();
                    let face = hit.block.as_dvec3() + 0.5 + out * 0.55;
                    let block = self.terrain.world.block(hit.block);
                    let light = self.light_at(hit.before.as_dvec3());
                    self.particles.chip(face, out, block, light);
                    self.audio.play(Effect::Step, Some(face), 0.7);
                }
            }
            (MouseButton::Right, _) if self.used().1.is_swallowed() && !self.can_plant() => {}
            (MouseButton::Right, Some(hit))
                if self.in_hand().is_hoe()
                    || matches!(
                        self.in_hand(),
                        Block::BoneMeal
                            | Block::EndCrystal
                            | Block::Boat
                            | Block::Minecart
                            | Block::ChestMinecart
                    )
                    || self.in_hand() == Block::Shears
                        && self.terrain.world.block(hit.block) == Block::Pumpkin
                    || self.in_hand() == Block::FlintAndSteel
                        && self.terrain.world.block(hit.block) == Block::Tnt =>
            {
                self.swing = SWING_SECONDS;
                self.connection.send(ToServer::UseOn { block: hit.block });
            }
            (MouseButton::Right, Some(hit)) => {
                self.swing = SWING_SECONDS;
                let (slot, held) = self.used();
                if held.left_over().is_some() {
                    self.held_button = None;
                }
                // Plants are replaced, not built upon.
                let there = self.terrain.world.block(hit.block);
                let out = hit.before - hit.block;
                // The other half of a slab, clicked where it is missing.
                let joins =
                    there.joined(held).is_some() && out.y == if there.is_ground() { -1 } else { 1 };
                let camera = &self.player.camera;
                let height = camera.position.y + camera.look().y as f64 * hit.distance;
                self.connection.send(ToServer::Place {
                    block: match joins || there.is_replaceable() {
                        true => hit.block,
                        false => hit.before,
                    },
                    slot,
                    against: hit.block,
                    is_high: match out.y {
                        0 => height.rem_euclid(1.0) > 0.5,
                        y => y < 0,
                    },
                });
            }
            _ => {}
        }
    }

    fn pointed_block(&self) -> Option<Hit> {
        let camera = &self.player.camera;
        let look = camera.look().as_dvec3();
        self.terrain.world.raycast(camera.position, look, REACH)
    }

    /// The water or lava that a bucket would take.
    fn pointed_source(&self) -> Option<Hit> {
        let camera = &self.player.camera;
        let look = camera.look().as_dvec3();
        let stops = |block: Block| block.is_breakable() || block.is_source();
        let hit = self
            .terrain
            .world
            .trace(camera.position, look, REACH, stops)?;
        let is_source = self.terrain.world.block(hit.block).is_source();
        is_source.then_some(hit)
    }

    /// Only if no block is in front.
    fn pointed_creature(&self) -> Option<u32> {
        let camera = &self.player.camera;
        let reach = self.pointed_block().map_or(REACH, |hit| hit.distance);
        let ours = self.player.ride.as_ref().map(|ride| ride.boat);
        let pointed = self
            .creatures
            .pointed(camera.position, camera.look(), reach, ours);
        pointed.map(|(id, _)| id)
    }

    pub fn mouse_button(&mut self, button: MouseButton, pressed: bool) {
        if pressed && !self.is_typing() {
            self.held_button = Some(button);
            self.until_action = 0.0;
        } else if self.held_button == Some(button) {
            let drawn = self.player.drawn as f32;
            self.player.drawn = 0.0;
            if drawn > 0.1 && self.in_hand() != Block::Crossbow {
                // Slow at first, like in Minecraft.
                self.shoot((drawn * drawn + drawn * 2.0) / 3.0);
            }
            self.held_button = None;
        }
    }

    pub fn scroll(&mut self, amount: f32) {
        if let Some(pockets) = &mut self.pockets {
            if let hud::Window::Creative { row } = &mut pockets.window
                && amount != 0.0
            {
                *row = match amount > 0.0 {
                    true => row.saturating_sub(1),
                    false => (*row + 1).min(hud::last_row()),
                };
            }
            return;
        }
        let step = if amount > 0.0 { HAND_SLOTS - 1 } else { 1 };
        if amount != 0.0 {
            self.select((self.selected + step) % HAND_SLOTS);
        }
    }

    fn select(&mut self, slot: usize) {
        self.selected = slot;
        self.digging = None;
        self.naming = SECONDS_OF_NAME;
        self.connection.send(ToServer::Hold { slot: slot as u8 });
    }

    fn seconds_to_dig(&self, block: Block) -> f64 {
        let held = self.inventory.get(self.selected);
        let efficiency = held.map_or(0, |held| held.level(Power::Efficiency));
        let seconds = block.seconds_to_dig(self.in_hand(), efficiency) / self.effects.digging();
        match self.player.creative && seconds.is_finite() {
            true => 0.0,
            false => seconds,
        }
    }

    /// Air if our hand is empty.
    fn in_hand(&self) -> Block {
        self.inventory
            .get(self.selected)
            .filter(|slot| slot.count > 0)
            .map_or(Block::Air, |slot| slot.block)
    }

    pub fn has_pockets_open(&self) -> bool {
        self.pockets.is_some()
    }

    pub fn open_pockets(&mut self, window: hud::Window) {
        self.release_everything();
        self.pockets = Some(Pockets {
            mouse: (0.0, 0.0),
            window,
            is_shift_held: false,
            name: String::new(),
        });
    }

    /// With the key, not by clicking on something.
    pub fn open_inventory(&mut self) {
        self.open_pockets(match self.player.creative {
            true => hud::Window::Creative { row: 0 },
            false => hud::Window::Inventory,
        });
    }

    pub fn close_pockets(&mut self) {
        self.pockets = None;
        self.connection.send(ToServer::Close {});
    }

    pub fn move_mouse(&mut self, x: f32, y: f32) {
        if let Some(pockets) = &mut self.pockets {
            pockets.mouse = (x, y);
        }
    }

    /// In the inventory screen.
    pub fn click(&mut self, button: MouseButton, (width, height): (u32, u32)) {
        let Some(pockets) = &self.pockets else {
            return;
        };
        let click = match button {
            MouseButton::Left if pockets.is_shift_held => Click::Shift {},
            MouseButton::Left => Click::Left {},
            MouseButton::Right => Click::Right {},
            _ => return,
        };
        let ui = Ui::new(width, height);
        let mouse = ui.to_big_pixels(pockets.mouse);
        if pockets.window == hud::Window::Trade
            && let Some(offer) = hud::offer_at(&ui, &self.offers, mouse)
        {
            return self.connection.send(ToServer::Trade { offer });
        }
        if let hud::Window::Creative { row } = pockets.window {
            if hud::is_on_link(&ui, mouse) {
                return self.open_pockets(hud::Window::Inventory);
            }
            if let Some(block) = hud::offered_at(&ui, row, mouse) {
                return self.connection.send(ToServer::Pick { block, click });
            }
        }
        if let Some(slot) = hud::slot_at(&ui, pockets.window, mouse) {
            self.connection.send(ToServer::Click { slot, click });
        }
    }

    /// Throws one of what we hold.
    fn throw(&mut self) {
        let slot = self.selected as u8;
        self.connection.send(ToServer::Drop { slot });
    }

    pub fn key(&mut self, key: KeyCode, pressed: bool) {
        if let (Some(pockets), KeyCode::ShiftLeft) = (&mut self.pockets, key) {
            pockets.is_shift_held = pressed;
        }
        if !pressed {
            self.held_keys.remove(&key);
            if key == KeyCode::KeyW {
                self.player.sprinting = false;
            }
            return;
        }
        if self.pockets.is_none() {
            self.held_keys.insert(key);
        }
        if key == KeyCode::KeyW {
            let now = Instant::now();
            let last = self.last_forward.replace(now);
            self.player.sprinting = last.is_some_and(|last| now - last < DOUBLE_PRESS);
        }
        const DIGITS: [KeyCode; HAND_SLOTS] = [
            KeyCode::Digit1,
            KeyCode::Digit2,
            KeyCode::Digit3,
            KeyCode::Digit4,
            KeyCode::Digit5,
            KeyCode::Digit6,
            KeyCode::Digit7,
            KeyCode::Digit8,
            KeyCode::Digit9,
        ];
        match key {
            KeyCode::ShiftLeft if self.player.ride.is_some() && self.pockets.is_none() => {
                self.connection.send(ToServer::Leave {});
            }
            KeyCode::KeyF => self.connection.send(ToServer::SwapHands {}),
            KeyCode::Space if self.pockets.is_none() => {
                let now = Instant::now();
                let last = self.last_jump.replace(now);
                let is_double = last.is_some_and(|last| now - last < DOUBLE_PRESS);
                if self.player.creative && self.player.ride.is_none() && is_double {
                    self.last_jump = None;
                    self.player.flying = !self.player.flying;
                }
                self.player.open_wings();
            }
            KeyCode::KeyQ => self.throw(),
            KeyCode::F3 => self.show_stats = !self.show_stats,
            _ => {
                if let Some(slot) = DIGITS.iter().position(|digit| *digit == key) {
                    self.select(slot);
                }
            }
        }
    }

    pub fn is_typing(&self) -> bool {
        self.typed.is_some() || self.writing.is_some()
    }

    /// Something is on the anvil: what we type is its name.
    pub fn is_naming(&self) -> bool {
        let on_anvil = self.inventory.get(protocol::FORGED_SLOTS[0]);
        let is_open = |pockets: &Pockets| pockets.window == hud::Window::Anvil;
        self.pockets.as_ref().is_some_and(is_open) && on_anvil.is_some_and(|stack| stack.count > 0)
    }

    pub fn type_name(&mut self, key: KeyCode, text: Option<&str>) {
        let Some(pockets) = &mut self.pockets else {
            return;
        };
        if key == KeyCode::Backspace {
            pockets.name.pop();
        } else {
            let letters = text.unwrap_or("").chars().map(without_accent);
            pockets.name.extend(letters);
            pockets.name = protocol::stack_name(&pockets.name);
        }
        let text = pockets.name.clone();
        self.connection.send(ToServer::Rename { text });
    }

    pub fn start_typing(&mut self, text: &str) {
        self.release_everything();
        self.typed = Some(text.into());
    }

    pub fn type_key(&mut self, key: KeyCode, text: Option<&str>) {
        if let Some((block, sign)) = &mut self.writing {
            let is_full = sign.split('\n').count() == SIGN_LINES;
            match key {
                KeyCode::Enter | KeyCode::NumpadEnter if !is_full => sign.push('\n'),
                KeyCode::Escape | KeyCode::Enter | KeyCode::NumpadEnter => {
                    let (block, text) = (*block, std::mem::take(sign));
                    self.writing = None;
                    self.connection.send(ToServer::Write { block, text });
                }
                KeyCode::Backspace => _ = sign.pop(),
                _ => {
                    let letters = text.unwrap_or("").chars().map(without_accent);
                    sign.extend(letters.filter(|letter| (' '..='~').contains(letter)));
                    *sign = sign_text(sign);
                }
            }
            return;
        }
        let Some(typed) = &mut self.typed else {
            return;
        };
        match key {
            KeyCode::Escape => self.typed = None,
            KeyCode::Enter | KeyCode::NumpadEnter => {
                let text = self.typed.take().unwrap_or_default();
                self.connection.send(ToServer::Say { text });
            }
            KeyCode::Backspace => _ = typed.pop(),
            _ => {
                let letters = text.unwrap_or("").chars().map(without_accent);
                let letters = letters.filter(|letter| (' '..='~').contains(letter));
                typed.extend(letters.take(LONGEST_TEXT.saturating_sub(typed.len())));
            }
        }
    }

    pub fn release_everything(&mut self) {
        self.held_keys.clear();
        self.held_button = None;
        self.player.sprinting = false;
    }

    pub fn is_under_water(&self) -> bool {
        self.player.is_under_water(&self.terrain.world)
    }

    /// Creatures, the outline of the block we point at, and our hand.
    pub fn boxes(&self) -> Boxes {
        let mut boxes = Boxes::default();
        let camera = &self.player.camera;
        let corner = camera.chunk_corner();
        if let Some(hit) = self.pointed_block() {
            let bounds = self.terrain.world.bounds(hit.block);
            boxes.outline(bounds.corners(hit.block), corner);
            if let Some((block, spent)) = self.digging
                && block == hit.block
                && spent > 0.0
                && !self.terrain.world.block(block).is_model()
            {
                let kind = self.terrain.world.block(block);
                let broken = spent / self.seconds_to_dig(kind);
                let light = self.light_at(hit.before.as_dvec3());
                boxes.cracks(bounds.corners(block), corner, broken, light);
            }
        }
        // Toward our eye.
        let drawn = Vec3::new(-0.2, 0.08, 0.12) * self.player.drawn as f32;
        let held = Some(self.in_hand()).filter(|block| *block != Block::Air);
        let swing = 1.0 - (self.swing.max(0.0) / SWING_SECONDS) as f32;
        boxes.hand(
            camera.eyes_matrix() * Mat4::from_translation(self.sway + drawn),
            held,
            swing,
            self.player.guards,
            self.light_at(camera.position),
        );
        boxes.other_hand(
            camera.eyes_matrix() * Mat4::from_translation(self.sway),
            self.in_other_hand(),
            self.player.guards && self.in_hand() != Block::Shield,
            self.light_at(camera.position),
        );
        for particle in &self.particles.all {
            boxes.particle(particle, corner);
        }
        for (place, is_snow) in self.weather.drops(&self.terrain.world, camera.position) {
            boxes.raindrop(place, is_snow, corner);
        }
        for bolt in self.weather.bolts() {
            boxes.bolt(bolt, corner);
        }
        boxes.start_shadows();
        for (place, block) in self.terrain.models() {
            // Seen from very far.
            if block == Block::Beacon && world::beacon_level(&self.terrain.world, place) > 0 {
                boxes.sky_beam(place, corner);
            }
            let distance = place.as_dvec3().distance(camera.position);
            if distance < MODEL_DISTANCE {
                // The top of a door turns with its bottom.
                let bottom = self.terrain.world.block(place - IVec3::Y);
                let turn = block.turn().or(bottom.turn()).unwrap_or(0);
                let light = self.light_at(place.as_dvec3());
                if block.is_circuit() {
                    boxes.circuit(&self.terrain.world, place, corner, light);
                    continue;
                }
                if block.is_sign() {
                    let text = self
                        .signs
                        .get(&place)
                        .filter(|_| distance < READING_DISTANCE);
                    let text = text.map_or("", String::as_str);
                    boxes.sign(block, place, text, corner, light);
                    continue;
                }
                boxes.furniture(block, turn, place, corner, light);
            }
        }
        for creature in self.creatures.0.values() {
            boxes.creature(creature, corner, self.light_at(creature.position));
        }
        for (crystal, dragon) in self.creatures.healers() {
            boxes.beam(crystal, dragon, corner);
        }
        let hand = camera.rod_tip();
        for (hand, bobber) in self.creatures.lines(hand) {
            boxes.line(hand, bobber, corner, self.light_at(bobber));
        }
        boxes
    }

    /// For things that move: dark with a roof above, bright otherwise.
    fn light_at(&self, position: DVec3) -> Light {
        let block = position.floor().as_ivec3();
        Light {
            sky: if self.terrain.world.sees_sky(block) {
                255
            } else {
                90
            },
            lamp: self.terrain.lamp_at(block),
        }
    }

    pub fn ui(&self, (width, height): (u32, u32), stats: Stats, playing: bool) -> Ui {
        let mut ui = Ui::new(width, height);
        if self.hurt > 0.0 {
            ui.rectangle(0.0, 0.0, ui.width, ui.height, [200, 0, 0, 90]);
        }
        let eyes = self.player.camera.position.floor().as_ivec3();
        if self.terrain.world.block(eyes).is_lava() {
            ui.rectangle(0.0, 0.0, ui.width, ui.height, [214, 84, 20, 225]);
        }
        if self.burning {
            hud::flames(&mut ui, self.time);
        }
        if self.portal > 0.0 {
            let strength = (self.portal * 60.0).min(180.0) as u8;
            ui.rectangle(0.0, 0.0, ui.width, ui.height, [92, 24, 160, strength]);
        }
        let camera = &self.player.camera;
        hud::names(&mut ui, camera, &self.terrain.world, &self.creatures);
        hud::crosshair(&mut ui);
        hud::inventory(&mut ui, &self.inventory, self.selected);
        let shield = self.effects.level(world::Effect::Absorption);
        hud::health(&mut ui, self.health, shield);
        hud::hunger(&mut ui, self.food);
        hud::armor(&mut ui, &self.inventory);
        hud::breath(&mut ui, self.bubbles);
        hud::effects(&mut ui, &self.effects);
        if self.has_map() {
            let is_above = Realm::at(camera.position.x as i32) == Realm::Overworld;
            let others = self.creatures.0.values().filter_map(|creature| {
                let is_player = matches!(creature.kind, protocol::EntityKind::Player { .. });
                is_player.then_some((creature.name(), creature.position))
            });
            let start = is_above.then_some(self.spawn);
            let here = (camera.position, camera.yaw);
            self.map.draw(&mut ui, here, start, others);
        }
        hud::boss(&mut ui, self.boss.0, self.boss.1);
        hud::experience(&mut ui, self.experience);
        if self.show_stats {
            let position = Realm::local(self.player.body.position.floor());
            let lines = [
                format!("{:.0} FPS", 1.0 / self.frame_seconds),
                format!("{} triangles", stats.triangles),
                format!("{} cubes", stats.cubes),
                format!("{} chunks", stats.chunks),
                format!("x {} y {} z {}", position.x, position.y, position.z),
            ];
            hud::lines(&mut ui, &lines);
        }
        let is_shown = |said: &Instant| self.is_typing() || said.elapsed() < TIME_OF_CHAT;
        let lines = self.chat.iter().filter(|(_, said)| is_shown(said));
        let lines: Vec<&str> = lines.map(|(line, _)| line.as_str()).collect();
        hud::chat(&mut ui, &lines, self.typed.as_deref());
        if self.held_keys.contains(&KeyCode::Tab) {
            hud::players(&mut ui, &self.names);
        }
        let digging = self
            .digging
            .map(|(block, _)| self.terrain.world.block(block));
        match digging.and_then(|block| Some((block, block.needed_pickaxe()?))) {
            Some((block, pickaxe)) if !block.drops_with(self.in_hand()) => {
                let text = format!("{} needs: {}", block.name(), pickaxe.name());
                hud::hint(&mut ui, &text);
            }
            _ if self.naming > 0.0 && self.in_hand() != Block::Air => {
                hud::hint(&mut ui, &self.inventory[self.selected].title());
            }
            _ => {}
        }
        if let Some((_, text)) = &self.writing {
            hud::sign(&mut ui, text);
        } else if let Some(pockets) = &self.pockets {
            let mouse = ui.to_big_pixels(pockets.mouse);
            hud::pockets(&mut ui, &self.inventory, pockets.window, mouse);
            if pockets.window == hud::Window::Anvil {
                let levels = match self.player.creative {
                    true => u32::MAX,
                    false => self.experience.0,
                };
                hud::anvil(&mut ui, &self.inventory, levels, &pockets.name);
            }
            if pockets.window == hud::Window::Trade {
                hud::offers(
                    &mut ui,
                    &self.inventory,
                    &self.offers,
                    self.is_at_beacon,
                    self.experience.0,
                    mouse,
                );
            }
        } else if !playing {
            hud::message(&mut ui, "Click to play, Escape for the menu");
        } else if self.message.1 > 0.0 {
            hud::message(&mut ui, &self.message.0);
        }
        ui
    }
}
