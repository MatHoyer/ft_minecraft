mod beacons;
mod bees;
mod boats;
mod boxes;
mod campfires;
mod carts;
mod chat;
mod circuits;
mod dispensers;
mod displays;
mod endermen;
mod filling;
mod fires;
mod fishing;
mod golems;
mod guards;
mod hoppers;
mod horses;
mod jukeboxes;
mod leads;
mod names;
mod outer_end;
mod phantoms;
mod potions;
mod powers;
mod sea;
mod shields;
mod signs;
mod trees;
mod tridents;
mod weather;
mod wild;
mod withers;
mod wolves;

pub use displays::Display;

use std::collections::{HashMap, HashSet, VecDeque};

use glam::{DVec3, IVec2, IVec3, Vec3Swizzles};
use protocol::{
    CHEST_SLOTS, FURNACE_START, MAX_HEALTH, NO_TARGET, Noise, Offer, REACH, Stack, ToClient,
    ToServer,
};
use world::{
    Block, Body, Column, DAY_SECONDS, Effect, Effects, FACINGS, Pool, Power, Realm, Tool,
    VIEW_COLUMNS, World, background_threads, columns_around,
};
use worldgen::{
    ARRIVAL, Biome, City, Dungeon, Fall, Generator, LandmarkKind, Mineshaft, Stronghold,
};

use crate::{
    animals::{Act, Animal, AnimalKind, BLACK_COAT, SIGHT},
    atlas::Atlas,
    boats::Boat,
    dragon::{Act as DragonAct, Cloud, Crystal, Dragon, MOST_HEALTH},
    falling::{self, Falling},
    furnaces::{Furnace, OUTPUT},
    hunger::{Hunger, MOST, RESERVE},
    items::Item,
    monsters::{Deed, Monster, MonsterKind},
    nature,
    network::{Event, Outbox},
    orbs::{self, Orb},
    player::Player,
    pockets::{EMPTY, Window},
    save::{Fight, Save, SavedPlayer},
    shots::{End, FULL_SPEED, SECONDS_OF_EYE, Shot, ShotKind, aim},
    stands::{SLOTS, Stand},
};

pub use boxes::Boxes;
use campfires::Campfires;
use circuits::Circuits;
use fires::Fires;
use fishing::Bobber;
pub use leads::Lead;
pub use weather::Weather;

/// Columns are big: send only a few at a time, so that the rest isn't late.
const MAX_WAITING_COLUMNS: usize = 24;
const MAX_ITEMS: usize = 400;
/// From the closest point of the body, so that items in a hole can be reached.
const PICKUP_DISTANCE: f64 = 1.8;
/// Players are not told about things further than this.
const ENTITY_DISTANCE: f64 = 128.0;
const SECONDS_BETWEEN_TIMES: f64 = 10.0;
/// When sleepers wake up.
const SUNRISE: f64 = 20.0;
const SECONDS_BETWEEN_SAVES: f64 = 60.0;
const NOISE_DISTANCE: f64 = 48.0;
/// Monsters around each player.
const MAX_MONSTERS: usize = 5;
const SECONDS_BETWEEN_SPAWNS: f64 = 8.0;
const EXPLOSION_RADIUS: i32 = 3;
const TNT_RADIUS: i32 = 4;
const FIREBALL_RADIUS: i32 = 2;
/// Of what a wither shoots, and of its own explosion once it has grown.
const SKULL_RADIUS: i32 = 1;
const WAKING_RADIUS: i32 = 6;
/// To the dragon it was healing.
const CRYSTAL_DAMAGE: u8 = 10;
const DRAGON_DAMAGE: u8 = 8;
const DRAGON_POINTS: u32 = 12_000;
/// With each level of `Power::FireAspect`.
const SECONDS_OF_FIRE: f64 = 4.0;
const SECONDS_OF_FUSE: f64 = 4.0;
/// Before water, lava and sand move.
const SECONDS_TO_FLOW: f64 = 0.25;
const SECONDS_FOR_LAVA: f64 = 1.5;
/// Clients count from 1, everything else from here.
const FIRST_ENTITY_ID: u32 = 1 << 31;

struct Stranger {
    outbox: Outbox,
    /// The world is inside their own game.
    is_owner: bool,
    /// What they typed.
    password: String,
    /// What proves their name. Empty if they sent none.
    key: String,
}

/// Turns any text into a short name that is safe as a file name.
fn safe_name(wanted: &str) -> String {
    let letters = wanted.chars().filter(char::is_ascii_alphanumeric);
    let name: String = letters.take(16).collect();
    if name.is_empty() {
        "Player".into()
    } else {
        name
    }
}

pub struct Game {
    /// None when nobody wants a map.
    pub atlas: Option<Atlas>,
    world: World,
    save: Save,
    generator: Generator,
    pool: Pool<(IVec2, Column)>,
    generating: HashSet<IVec2>,
    /// What a player needs around them, nearest first.
    offsets: Vec<IVec2>,
    spawn: DVec3,
    /// Connected, but didn't say their name yet.
    strangers: HashMap<u32, Stranger>,
    players: Vec<Player>,
    items: Vec<Item>,
    monsters: Vec<Monster>,
    shots: Vec<Shot>,
    orbs: Vec<Orb>,
    falling: Vec<Falling>,
    /// Places where something changed nearby, and for how many seconds: water
    /// or sand may move there.
    stirred: HashMap<IVec3, f64>,
    circuits: Circuits,
    fires: Fires,
    /// Leaves without a trunk, and for how many seconds more.
    withering: HashMap<IVec3, f64>,
    animals: Vec<Animal>,
    /// Columns that already got their animals.
    herds: HashSet<IVec2>,
    until_fish: f64,
    furnaces: HashMap<IVec3, Furnace>,
    campfires: Campfires,
    stands: HashMap<IVec3, Stand>,
    chests: HashMap<IVec3, Vec<Stack>>,
    boxes: Boxes,
    signs: HashMap<IVec3, String>,
    /// What they do, for those that do something: see `world::BEACON_EFFECTS`.
    beacons: HashMap<IVec3, u8>,
    until_beacons: f64,
    /// The lowest corner of each one to the Nether.
    portals: Vec<IVec3>,
    dragon: Option<Dragon>,
    /// 0 once somebody won.
    dragon_health: u8,
    dragon_kills: u8,
    /// Where the shulkers that died were.
    dead_guards: HashSet<IVec3>,
    /// Seconds before we look for those who are missing.
    until_guards: f64,
    crystals: Vec<Crystal>,
    boats: Vec<Boat>,
    displays: Vec<Display>,
    bobbers: Vec<Bobber>,
    clouds: Vec<Cloud>,
    /// Seconds before each monster spawner makes some.
    spawners: HashMap<IVec3, f64>,
    /// Of the columns that someone came close to.
    dungeons: HashMap<IVec2, Option<Dungeon>>,
    /// By square, see `Mineshaft::square`.
    mines: HashMap<IVec2, Option<Mineshaft>>,
    next_id: u32,
    /// For what changes alone.
    random: u32,
    /// Seconds since the sun rose.
    time: f64,
    weather: Weather,
    until_time: f64,
    since_save: f64,
    until_hoppers: f64,
    /// What `/fill` still has to place.
    filling: VecDeque<(IVec3, Block)>,
    /// TNT that explodes as soon as there is time.
    blasts: VecDeque<DVec3>,
}

impl Game {
    pub fn new(save: Save) -> Self {
        let generator = Generator::new(save.seed);
        let fight = save.load_dragon().unwrap_or(Fight {
            health: MOST_HEALTH,
            standing: u32::MAX,
            kills: 0,
            placed: Vec::new(),
            dead_guards: Vec::new(),
        });
        let pillars = worldgen::pillars(save.seed);
        let standing = (0..pillars.len()).filter(|pillar| fight.standing >> pillar & 1 == 1);
        let mut crystals: Vec<Crystal> = standing
            .map(|pillar| Crystal::on(pillars[pillar].0, 0, Some(pillar)))
            .collect();
        crystals.extend(
            fight
                .placed
                .iter()
                .map(|place| Crystal::on(*place, 0, None)),
        );
        for (id, crystal) in (FIRST_ENTITY_ID..).zip(&mut crystals) {
            crystal.id = id;
        }
        let first_id = FIRST_ENTITY_ID + crystals.len() as u32;
        let (herds, animals) = save.load_animals(first_id);
        let id_of_boat = first_id + animals.len() as u32;
        let boats = save.load_boats().into_iter().map(|boat| (boat, false));
        let carts = save.load_carts().into_iter().map(|cart| (cart, true));
        let boats: Vec<Boat> = (id_of_boat..)
            .zip(boats.chain(carts))
            .map(|(id, ((position, yaw), is_cart))| Boat::new(id, position, yaw, is_cart))
            .collect();
        let id_of_display = id_of_boat + boats.len() as u32;
        let displays = save.load_displays(id_of_display);
        let mut game = Self {
            atlas: None,
            world: World::default(),
            generator,
            pool: Pool::new(background_threads()),
            generating: HashSet::new(),
            offsets: columns_around(VIEW_COLUMNS + 1),
            spawn: generator.spawn(),
            strangers: HashMap::new(),
            players: Vec::new(),
            items: Vec::new(),
            monsters: Vec::new(),
            shots: Vec::new(),
            orbs: Vec::new(),
            falling: Vec::new(),
            stirred: HashMap::new(),
            circuits: Circuits::default(),
            fires: Fires::default(),
            withering: HashMap::new(),
            furnaces: save.load_furnaces(),
            campfires: Campfires::new(),
            stands: save.load_stands(),
            chests: save.load_chests(),
            boxes: save.load_boxes(),
            signs: save.load_signs(),
            beacons: save.load_beacons(),
            until_beacons: 0.0,
            portals: save.load_portals(),
            dragon: None,
            dragon_health: fight.health,
            dragon_kills: fight.kills,
            dead_guards: HashSet::from_iter(fight.dead_guards),
            until_guards: 0.0,
            crystals,
            clouds: Vec::new(),
            spawners: HashMap::new(),
            dungeons: HashMap::new(),
            mines: HashMap::new(),
            next_id: id_of_display + displays.len() as u32,
            boats,
            displays,
            bobbers: Vec::new(),
            animals,
            herds,
            until_fish: 0.0,
            random: save.seed,
            time: save.load_time(),
            weather: save.load_weather(),
            until_time: 0.0,
            since_save: 0.0,
            until_hoppers: 0.0,
            filling: VecDeque::new(),
            blasts: VecDeque::new(),
            save,
        };
        game.load_withers();
        game.load_chest_carts();
        let campfires = game.save.load_campfires();
        game.load_campfires(&campfires);
        game
    }

    pub fn handle(&mut self, event: Event) {
        match event {
            Event::Connected {
                client,
                outbox,
                is_owner,
            } => {
                let stranger = Stranger {
                    outbox,
                    is_owner,
                    password: String::new(),
                    key: String::new(),
                };
                self.strangers.insert(client, stranger);
            }
            Event::Message {
                client,
                message: ToServer::Join { version, name },
            } => self.join(client, version, &name),
            Event::Message {
                client,
                message: ToServer::Password { text },
            } => {
                if let Some(stranger) = self.strangers.get_mut(&client) {
                    stranger.password = text;
                }
            }
            Event::Message {
                client,
                message: ToServer::Key { text },
            } => {
                if let Some(stranger) = self.strangers.get_mut(&client) {
                    stranger.key = text;
                }
            }
            Event::Message { client, message } => {
                if let Some(index) = self.players.iter().position(|p| p.id == client) {
                    self.act(index, message);
                }
            }
            Event::Disconnected { client } => {
                self.strangers.remove(&client);
                if let Some(player) = self.players.iter_mut().find(|p| p.id == client) {
                    player.gone = true;
                }
                self.remove_gone_players();
            }
        }
    }

    fn join(&mut self, client: u32, version: u32, name: &str) {
        let Some(stranger) = self.strangers.remove(&client) else {
            return;
        };
        let Stranger {
            outbox,
            is_owner,
            password,
            key,
        } = stranger;
        if version != protocol::VERSION {
            let reason = "this server runs another version of the game".into();
            let _ = outbox.send(ToClient::Goodbye { reason });
            return;
        }
        if !self.save.is_password(&password) {
            log::warn!("client {client} doesn't have the password");
            let reason = "this server needs a password, and this is not it".into();
            let _ = outbox.send(ToClient::Goodbye { reason });
            return;
        }
        let base = safe_name(name);
        let is_theirs = |name: &str| is_owner || self.save.is_key(name, &key);
        if !is_theirs(&base) {
            log::warn!("client {client} is not the {base} we know");
            let reason = format!("{base} is someone else here: take another name");
            let _ = outbox.send(ToClient::Goodbye { reason });
            return;
        }
        let name = self.free_name(base, is_theirs);
        // Alone, there is nobody to keep the name from.
        if !is_owner && let Err(error) = self.save.claim_name(&name, &key) {
            log::error!("cannot remember who {name} is: {error}");
        }
        let saved = self.save.load_player(&name).unwrap_or(SavedPlayer {
            position: self.spawn,
            health: MAX_HEALTH,
            inventory: Vec::new(),
            home: None,
            food: (MOST, RESERVE),
            experience: (0, 0),
            creative: false,
            effects: Effects::default(),
            awake: 0.0,
        });
        self.tell_all(&format!("{name} joined"));
        let mut player = Player::new(client, name, outbox, saved);
        player.is_operator = is_owner || self.save.is_operator(&player.name);
        player.send(ToClient::Welcome {
            id: client,
            position: player.body.position,
        });
        player.send(ToClient::Health {
            health: player.health,
        });
        player.send(ToClient::Mode {
            creative: player.creative,
        });
        player.send(ToClient::Time { seconds: self.time });
        player.send(ToClient::Spawn {
            position: self.spawn,
        });
        player.send(self.weather.message());
        player.send_effects();
        player.send_inventory();
        self.players.push(player);
        self.send_player_list();
    }

    /// Adds a number to a name if someone here has it.
    fn free_name(&self, base: String, is_theirs: impl Fn(&str) -> bool) -> String {
        let is_taken = |name: &str| {
            self.players
                .iter()
                .any(|p| p.name.eq_ignore_ascii_case(name))
        };
        std::iter::once(base.clone())
            .chain((2..).map(|number| format!("{base}{number}")))
            .find(|name| !is_taken(name) && is_theirs(name))
            .unwrap_or(base)
    }

    fn act(&mut self, index: usize, message: ToServer) {
        let player = &mut self.players[index];
        match message {
            ToServer::Join { .. } | ToServer::Password { .. } | ToServer::Key { .. } => {}
            ToServer::Move {
                position,
                yaw,
                pitch,
            } => {
                let is_steering = self.is_steering_horse(self.players[index].id);
                let player = &mut self.players[index];
                // Only whoever rows moves the boat.
                let is_passenger = player.seat.is_some()
                    && !is_steering
                    && !self
                        .boats
                        .iter()
                        .any(|b| !b.is_cart && b.riders.first() == Some(&player.id));
                let position = match is_passenger {
                    true => player.body.position,
                    false => position,
                };
                player.move_to(position, yaw, pitch);
                self.follow_rower(index, None);
            }
            ToServer::Steer { yaw } => self.follow_rower(index, Some(yaw)),
            ToServer::Write { block, text } => self.write_sign(index, block, &text),
            ToServer::Lean { forward } => player.leans = forward,
            ToServer::Leave {} => self.step_out(index),
            ToServer::Break { block } => {
                let kind = self.world.block(block);
                let is_hard = kind.seconds_to_break(player.in_hand()).is_infinite();
                if player.can_reach(block) && kind.is_breakable() && !is_hard && block.y > 0 {
                    let held = player.held().clone();
                    player.hunger.tire(0.005);
                    let (items, orbs) = (self.items.len(), self.orbs.len());
                    let is_creative = player.creative;
                    self.break_block(block, &held);
                    let is_empty = !kind.has_slots()
                        && !matches!(kind, Block::BrewingStand | Block::ShulkerBox)
                        && !kind.is_furnace();
                    if is_creative && is_empty {
                        // They have as many as they want.
                        self.items.truncate(items);
                        self.orbs.truncate(orbs);
                    }
                    if kind.seconds_to_break(Block::Air) > 0.0 {
                        let is_sword = matches!(held.block.tool(), Some((Tool::Sword, _)));
                        self.use_tool(index, 1 + is_sword as u16);
                    }
                }
            }
            ToServer::Pick { block, click } => {
                if player.creative && block.is_offered() {
                    player.pockets.pick(block, &click);
                    player.send_inventory();
                }
            }
            ToServer::Hold { slot } => player.hold(slot),
            ToServer::Click { slot, click } => {
                let output = |player: &Player| match player.pockets.window {
                    Window::Furnace(_) if slot as usize == FURNACE_START + OUTPUT => {
                        player.pockets.furnace()[OUTPUT].count
                    }
                    _ => 0,
                };
                let before = output(player);
                player.pockets.levels = match player.creative {
                    true => u32::MAX,
                    false => player.experience.0,
                };
                let mut used_anvil = None;
                if let Window::Anvil(anvil) = player.pockets.window
                    && !self.world.block(anvil).is_anvil()
                {
                    return self.close_pockets(index);
                }
                let thrown = player.pockets.click(slot, &click);
                let paid = std::mem::take(&mut player.pockets.paid);
                if paid > 0 && !player.creative {
                    player.experience.0 = player.experience.0.saturating_sub(paid);
                    player.send_experience();
                    if let Window::Anvil(anvil) = player.pockets.window {
                        used_anvil = Some(anvil);
                    }
                }
                let smelted = before.saturating_sub(output(player));
                if smelted > 0 {
                    player.earn(smelted.div_ceil(3));
                }
                match player.pockets.window {
                    Window::Furnace(position) => {
                        if let Some(furnace) = self.furnaces.get_mut(&position) {
                            furnace.slots = player.pockets.furnace();
                            self.show_furnace(position);
                        }
                    }
                    Window::Stand(position) => {
                        if let Some(stand) = self.stands.get_mut(&position) {
                            stand
                                .slots
                                .clone_from_slice(&player.pockets.chest()[..SLOTS]);
                            self.show_stand(position);
                        }
                    }
                    window @ (Window::Chest(..)
                    | Window::Box(_)
                    | Window::Hopper(_)
                    | Window::Dispenser(_)) => {
                        let halves = player.pockets.chest().as_chunks::<CHEST_SLOTS>().0;
                        for (chest, half) in window.chests().zip(halves) {
                            if let Some(stacks) = self.chests.get_mut(&chest) {
                                stacks.clone_from_slice(half);
                            }
                        }
                        window.chests().for_each(|chest| self.show_chest(chest));
                    }
                    Window::Inventory
                    | Window::Table
                    | Window::Anvil(_)
                    | Window::Trade(_)
                    | Window::Enchant(_)
                    | Window::Beacon(_) => {}
                }
                self.players[index].send_inventory();
                self.throw(index, thrown);
                if let Some(anvil) = used_anvil {
                    self.use_anvil(anvil);
                }
            }
            ToServer::Open { block } if player.can_reach(block) => {
                let kind = self.world.block(block);
                if matches!(
                    kind.base(),
                    Block::Door | Block::FenceGate | Block::Trapdoor
                ) {
                    self.toggle_door(block);
                } else if kind.is_bed() {
                    self.lie_down(index, block);
                } else if let Some(left) = kind.bitten() {
                    if player.hunger.eat(&world::SLICE_OF_CAKE) {
                        self.set_block(block, left);
                        self.make_noise(Noise::Eat {}, block.as_dvec3() + 0.5);
                    }
                } else if matches!(kind.base(), Block::Lever | Block::StoneButton) {
                    self.switch(block);
                } else if let Some(count) = kind.berries() {
                    let count = count + self.luck() % 2;
                    self.set_block(block, Block::BerryBush1);
                    self.drop(Block::SweetBerries, count, block.as_dvec3() + 0.5);
                    self.make_noise(Noise::Eat {}, block.as_dvec3() + 0.5);
                } else if kind.is_fence() {
                    self.use_fence(index, block);
                } else if kind.base() == Block::Jukebox {
                    self.use_jukebox(index, block);
                } else if kind.note().is_some() {
                    self.set_block(block, kind.next_note());
                    self.play_note(block);
                } else if matches!(kind.base(), Block::Comparator | Block::RedstoneRepeater) {
                    self.set_block(block, kind.other_mode().next_delay());
                    self.make_noise(Noise::Place {}, block.as_dvec3() + 0.5);
                } else if kind.is_sign() {
                    self.ask_sign(index, block);
                } else if kind == Block::Beacon {
                    player.pockets.window = Window::Beacon(block);
                    self.show_beacon(index, block);
                } else if kind == Block::EnchantingTable {
                    player.pockets.window = Window::Enchant(block);
                    self.show_enchantings(index, block);
                } else if kind == Block::CraftingTable {
                    player.pockets.window = Window::Table;
                } else if kind.is_anvil() {
                    player.pockets.window = Window::Anvil(block);
                } else if kind.base() == Block::Chest {
                    let (first, second) = world::chest_pair(&self.world, block);
                    player.pockets.window = Window::Chest(first, second);
                    self.fill_chest(first);
                    second.into_iter().for_each(|chest| self.fill_chest(chest));
                    self.show_chest(first);
                } else if kind == Block::ShulkerBox {
                    player.pockets.window = Window::Box(block);
                    self.fill_chest(block);
                    self.show_chest(block);
                } else if kind.base() == Block::Hopper {
                    player.pockets.window = Window::Hopper(block);
                    self.fill_chest(block);
                    self.show_chest(block);
                } else if kind.base() == Block::Barrel {
                    player.pockets.window = Window::Chest(block, None);
                    self.fill_chest(block);
                    self.show_chest(block);
                } else if kind.base() == Block::Campfire {
                    self.use_campfire(index, block);
                } else if kind.has_slots() {
                    player.pockets.window = Window::Dispenser(block);
                    self.fill_chest(block);
                    self.show_chest(block);
                } else if kind == Block::BrewingStand {
                    player.pockets.window = Window::Stand(block);
                    self.stands.entry(block).or_default();
                    self.show_stand(block);
                } else if kind.is_furnace() {
                    player.pockets.window = Window::Furnace(block);
                    self.furnaces.entry(block).or_default();
                    self.show_furnace(block);
                }
            }
            ToServer::Open { .. } => {}
            ToServer::Close {} => self.close_pockets(index),
            ToServer::Drop { slot } => {
                if player.pockets.block(slot).is_some() {
                    let stack = player.pockets.take_one(slot);
                    player.send_inventory();
                    self.throw(index, stack);
                }
            }
            ToServer::Place {
                block,
                slot,
                against,
                is_high,
            } => self.place(index, block, slot, against, is_high),
            ToServer::Use { target } => {
                if self.use_lead(index, target)
                    || self.name_creature(index, target)
                    || self.board(index, target)
                    || self.use_display(index, target)
                {
                    return;
                }
                let player = &mut self.players[index];
                let eyes = player.eyes();
                let Some(animal) = self.animals.iter_mut().find(|a| a.id == target) else {
                    return;
                };
                let position = animal.body.position;
                if eyes.distance(position) > REACH + 1.5 {
                    return;
                }
                let kind = animal.kind;
                if kind.is_pet() || kind == AnimalKind::Horse {
                    let place = self.animals.iter().position(|a| a.id == target);
                    match place {
                        Some(pet) if kind.is_pet() => self.pet(index, pet),
                        Some(horse) => self.touch_horse(index, horse),
                        None => {}
                    }
                    return;
                }
                if animal.kind.job().is_some() {
                    player.pockets.window = Window::Trade(target);
                    player.send(ToClient::Offers {
                        is_beacon: false,
                        offers: animal.offers(),
                    });
                    self.make_noise(Noise::Hum {}, position);
                } else if animal.feed(player.in_hand()) {
                    player.take_from_hand();
                    self.make_noise(Noise::Eat {}, position);
                } else if animal.dye(player.in_hand()) {
                    player.take_from_hand();
                    self.make_noise(Noise::Place {}, position);
                } else if player.in_hand() == Block::Bucket
                    && animal.kind == AnimalKind::Cow
                    && !animal.is_young()
                {
                    player.take_from_hand();
                    let left = player.pockets.give(Stack::new(Block::MilkBucket, 1));
                    player.send_inventory();
                    self.throw(index, left);
                    self.make_noise(Noise::Splash {}, position);
                } else if player.in_hand() == Block::Shears && animal.shear() {
                    let wool = animal.wool();
                    let count = 1 + self.luck() % 3;
                    self.drop(wool, count, position);
                    self.use_tool(index, 1);
                    self.make_noise(Noise::Break {}, position);
                }
            }
            ToServer::Rename { text } => {
                if matches!(player.pockets.window, Window::Anvil(_)) {
                    player.pockets.rename(&text);
                    player.send_inventory();
                }
            }
            ToServer::UseOn { block } if player.can_reach(block) => self.use_on(index, block),
            ToServer::UseOn { .. } => {}
            ToServer::Shoot { power } => self.shoot_from_hand(index, power),
            ToServer::Trade { offer } => self.trade(index, offer),
            ToServer::Eat { slot } if player.pockets.block(slot).is_some_and(Block::is_drink) => {
                self.drink(index, slot);
            }
            ToServer::Eat { slot } if player.pockets.block(slot) == Some(Block::MilkBucket) => {
                player.pockets.turn_into(slot, Block::Bucket);
                player.send_inventory();
                // Good and bad ones.
                player.effects = Effects::default();
                player.send_effects();
                let position = player.eyes();
                self.make_noise(Noise::Eat {}, position);
            }
            ToServer::Eat { slot } => {
                if let Some(block) = player.pockets.block(slot)
                    && let Some(food) = block.food()
                    && (player.hunger.eat(&food) || block.is_always_eaten())
                {
                    player.pockets.take_one(slot);
                    player.send_inventory();
                    let position = player.eyes();
                    self.make_noise(Noise::Eat {}, position);
                    if block == Block::ChorusFruit {
                        self.jump_around(index);
                    } else if block == Block::HoneyBottle {
                        let player = &mut self.players[index];
                        player.effects.end(Effect::Poison);
                        player.send_effects();
                        let left = player.pockets.give(Stack::new(Block::GlassBottle, 1));
                        player.send_inventory();
                        self.throw(index, left);
                    } else if block == Block::SpiderEye {
                        self.affect(index, Effect::Poison, world::PLAIN, 0.12);
                    } else if block == Block::GoldenApple {
                        let player = &mut self.players[index];
                        player.effects.add(Effect::Regeneration, 2, 5.0);
                        player.effects.add(Effect::Absorption, 4, 120.0);
                        player.send_effects();
                    }
                }
            }
            ToServer::Wear { slot } => {
                player.pockets.wear(slot);
                player.send_inventory();
                let position = player.eyes();
                self.make_noise(Noise::Place {}, position);
            }
            ToServer::SwapHands {} => {
                player.pockets.swap_hands(player.selected());
                player.send_inventory();
            }
            ToServer::Guard { up } => player.guards = up,
            ToServer::Land { blocks } => {
                let softer = player.pockets.armor_level(Power::FeatherFalling) as f32 * 0.12;
                let spring = player.effects.level(Effect::JumpBoost) as f32;
                // They may not have told yet where exactly they landed.
                let feet = player.body.position;
                let ground = self.world.trace(feet, DVec3::NEG_Y, 3.0, Block::is_solid);
                let is_hay = ground.is_some_and(|g| {
                    matches!(
                        self.world.block(g.block),
                        Block::HayBale | Block::HoneyBlock
                    )
                });
                let hay = if is_hay { 0.2 } else { 1.0 };
                let damage = world::fall_damage(blocks - spring) as f32 * (1.0 - softer) * hay;
                let damage = damage.ceil() as u8;
                let floats = player.effects.level(Effect::SlowFalling) > 0;
                if damage > 0 && !floats {
                    self.wound(index, damage);
                }
            }
            ToServer::Glide { gliding } => {
                player.gliding = gliding && player.pockets.wings().is_some();
            }
            ToServer::Say { text } => self.say(index, &text),
            ToServer::Swing { target } => {
                player.swings = player.swings.wrapping_add(1);
                let position = player.eyes();
                // Not while digging: it would repeat all the time.
                if target != NO_TARGET {
                    player.hunger.tire(0.1);
                    self.make_noise(Noise::Attack {}, position);
                    self.attack(index, target);
                }
            }
        }
    }

    fn trade(&mut self, index: usize, offer: u8) {
        let player = &mut self.players[index];
        let villager = match player.pockets.window {
            Window::Trade(villager) => villager,
            Window::Enchant(table) => return self.enchant(index, table, offer),
            Window::Beacon(beacon) => return self.choose_effect(index, beacon, offer),
            _ => return,
        };
        let Some(villager) = self.animals.iter_mut().find(|a| a.id == villager) else {
            return;
        };
        let position = villager.body.position;
        let offers = villager.offers();
        let Some(chosen) = offers.get(offer as usize).filter(|offer| offer.left > 0) else {
            return;
        };
        let is_close = player.eyes().distance(position) < REACH * 2.0;
        if !is_close || !player.pockets.pay(&chosen.wants) {
            return;
        }
        villager.count_trade(offer as usize);
        let left = player.pockets.give(chosen.gives.clone());
        player.send(ToClient::Offers {
            is_beacon: false,
            offers: villager.offers(),
        });
        player.send_inventory();
        self.throw(index, left);
        self.make_noise(Noise::Hum {}, position);
        let points = 3 + self.luck() % 4;
        self.add_experience(points, position);
    }

    /// What the table makes of the thing in hand: three choices, better with
    /// bookshelves around.
    fn enchantings(&self, index: usize, table: IVec3) -> Vec<Offer> {
        const MOST_SHELVES: usize = 15;
        let player = &self.players[index];
        let held = player.held();
        let made = match held.block {
            Block::Book => Stack::new(Block::EnchantedBook, 1),
            _ => held.clone(),
        };
        if !held.block.can_be_enchanted() || held.is_enchanted() {
            return Vec::new();
        }
        // The square two blocks away, corners too.
        let shelves = (-2..=2)
            .flat_map(|x| (-2..=2).map(move |z| (x, z)))
            .filter(|(x, z): &(i32, i32)| x.abs().max(z.abs()) == 2)
            .flat_map(|(x, z)| [0, 1].map(|y| table + IVec3::new(x, y, z)))
            .filter(|place| self.world.block(*place) == Block::Bookshelf)
            .count();
        let best = (2 + 2 * shelves.min(MOST_SHELVES) as u32).min(30);
        [(best / 3).max(1), (best * 2 / 3).max(1), best]
            .into_iter()
            .zip(1..)
            .map(|(levels, price)| {
                let mixed = (player.enchantings * 4 + price).wrapping_mul(0x9e37_79b9);
                let luck = (mixed ^ (mixed >> 15)).wrapping_mul(0x2c1b_3c6d);
                Offer {
                    wants: Stack::new(Block::Lapis, price),
                    gives: Stack {
                        levels: held.block.enchanted(levels, luck),
                        ..made.clone()
                    },
                    levels,
                    left: 1,
                }
            })
            .collect()
    }

    fn show_enchantings(&mut self, index: usize, table: IVec3) {
        let offers = self.enchantings(index, table);
        let is_beacon = false;
        self.players[index].send(ToClient::Offers { offers, is_beacon });
    }

    fn enchant(&mut self, index: usize, table: IVec3, offer: u8) {
        let offers = self.enchantings(index, table);
        let Some(chosen) = offers.into_iter().nth(offer as usize) else {
            return;
        };
        let is_table = self.world.block(table) == Block::EnchantingTable;
        let player = &mut self.players[index];
        let is_able = player.experience.0 >= chosen.levels && player.can_reach(table);
        if !is_table || !is_able || !player.pockets.pay(&chosen.wants) {
            return;
        }
        // The price is the same in levels.
        player.experience = (player.experience.0 - chosen.wants.count, 0);
        player.enchantings = player.enchantings.wrapping_mul(31).wrapping_add(7) % 1_000_000;
        player.send_experience();
        if chosen.gives.block == Block::EnchantedBook {
            // One of those in hand.
            player.pockets.take_one(player.selected());
            let left = player.pockets.give(chosen.gives);
            player.send_inventory();
            self.throw(index, left);
        } else {
            player.replace_held(chosen.gives);
        }
        self.show_enchantings(index, table);
        self.make_noise(Noise::Chime {}, table.as_dvec3() + 0.5);
    }

    /// Wears what is in hand.
    fn use_tool(&mut self, index: usize, uses: u16) {
        let luck = self.luck();
        if self.players[index].use_tool(uses, luck) {
            self.make_noise(Noise::Break {}, self.players[index].eyes());
        }
    }

    /// As a few lights that someone has to take.
    fn add_experience(&mut self, points: u32, position: DVec3) {
        const MOST_ORBS: usize = 200;
        const PER_ORB: u32 = 5;
        let count = points.div_ceil(PER_ORB).min(12);
        for i in 0..count {
            let points = points / count + (i < points % count) as u32;
            if self.orbs.len() < MOST_ORBS {
                let id = self.new_id();
                self.orbs
                    .push(Orb::new(id, points, position + DVec3::Y * 0.3));
            }
        }
    }

    fn move_orbs(&mut self, seconds: f64) {
        let players: Vec<DVec3> = self.players.iter().map(|p| p.body.position).collect();
        let mut taken = Vec::new();
        self.orbs
            .retain_mut(|orb| match orb.tick(&self.world, &players, seconds) {
                orbs::End::None => true,
                orbs::End::Gone => false,
                orbs::End::Taken(index) => {
                    taken.push((index, orb.points));
                    false
                }
            });
        for (index, points) in taken {
            let player = &mut self.players[index];
            let selected = player.selected();
            let left = player.pockets.mend(selected, points);
            if left < points {
                player.send_inventory();
            }
            player.earn(left);
            self.make_noise(Noise::Chime {}, self.players[index].eyes());
        }
    }

    fn use_on(&mut self, index: usize, position: IVec3) {
        let held = self.players[index].in_hand();
        let block = self.world.block(position);
        let above = self.world.block(position + IVec3::Y);
        if held.is_hoe() && block.can_be_tilled() && !above.is_opaque() {
            // The grass on it goes away.
            if above.needs_floor() {
                self.break_block(position + IVec3::Y, &EMPTY);
            }
            self.set_block(position, Block::Farmland);
            self.use_tool(index, 1);
        } else if held == Block::FlintAndSteel && block == Block::Tnt {
            self.light(position, SECONDS_OF_FUSE);
            self.use_tool(index, 1);
        } else if held == Block::Bucket
            && let Some(full) = block.in_bucket()
        {
            self.set_block(position, Block::Air);
            let player = &mut self.players[index];
            player.take_from_hand();
            let left = player.pockets.give(Stack::new(full, 1));
            player.send_inventory();
            self.throw(index, left);
        } else if held == Block::Shears && block == Block::Pumpkin {
            let side = self.players[index].side();
            self.set_block(position, Block::CarvedPumpkin.facing_to(side));
            self.drop(Block::PumpkinSeeds, 4, position.as_dvec3());
            self.use_tool(index, 1);
        } else if block.has_honey() && matches!(held, Block::Shears | Block::GlassBottle) {
            return self.take_honey(index, position);
        } else if held == Block::GlassBottle && block.is_water() {
            let player = &mut self.players[index];
            player.take_from_hand();
            let left = player.pockets.give(Stack::new(Block::WaterBottle, 1));
            player.send_inventory();
            self.throw(index, left);
        } else if held == Block::EyeOfEnder && block == Block::EndFrame {
            self.set_block(position, Block::FullEndFrame);
            self.players[index].take_from_hand();
            if let Some(middle) = world::end_portal(&self.world, position) {
                for side in columns_around(1) {
                    let place = middle + IVec3::new(side.x, 0, side.y);
                    self.set_block(place, Block::EndPortal);
                }
                self.make_noise(Noise::Warp {}, middle.as_dvec3());
            }
        } else if held == Block::EndCrystal && matches!(block, Block::Obsidian | Block::Bedrock) {
            if !self.put_crystal(position) {
                return;
            }
            self.players[index].take_from_hand();
        } else if held == Block::Boat {
            if !self.put_boat(position, self.players[index].yaw) {
                return;
            }
            self.players[index].take_from_hand();
        } else if matches!(held, Block::Minecart | Block::ChestMinecart) {
            let yaw = self.players[index].yaw;
            if !self.put_cart(position, yaw, held == Block::ChestMinecart) {
                return;
            }
            self.players[index].take_from_hand();
        } else if held == Block::BoneMeal && self.feed_plant(position) {
            self.players[index].take_from_hand();
        } else {
            return;
        }
        self.make_noise(Noise::Place {}, position.as_dvec3() + 0.5);
    }

    /// With bone meal. Returns whether something can grow there.
    fn feed_plant(&mut self, position: IVec3) -> bool {
        let block = self.world.block(position);
        if block.is_sapling() {
            // Often more than one is needed.
            if self.luck() % 100 < 45 {
                self.grow_tree(position);
            }
            return true;
        }
        let grows = block.grown().is_some() || block.is_grass();
        if grows {
            self.fertilize(position);
        }
        grows
    }

    /// Crops grow a few times, and plants come out of grass.
    fn fertilize(&mut self, position: IVec3) {
        let luck = self.luck();
        if let Some(mut crop) = self.world.block(position).grown() {
            for _ in 0..1 + luck % 4 {
                crop = crop.grown().unwrap_or(crop);
            }
            self.set_block(position, crop);
            return;
        }
        for _ in 0..24 {
            let luck = self.luck();
            let pick = |shift: u32| (luck >> shift) as i32 % 7 - 3;
            let ground = position + IVec3::new(pick(0), pick(4) / 2, pick(8));
            let grass = self.world.block(ground);
            if grass.is_grass() && self.world.block(ground + IVec3::Y) == Block::Air {
                let plant = match (luck >> 12) % 20 {
                    0 => Block::RedFlower,
                    1 => Block::YellowFlower,
                    2 => Block::BlueFlower,
                    _ if grass == Block::SavannaGrass => Block::DryGrass,
                    _ => Block::TallGrass,
                };
                self.set_block(ground + IVec3::Y, plant);
            }
        }
    }

    /// Out of a player's hands, where they look.
    fn throw(&mut self, index: usize, stack: Stack) {
        if stack.count == 0 {
            return;
        }
        if self.items.len() >= MAX_ITEMS {
            // The oldest one: what was just thrown matters more.
            self.items.remove(0);
        }
        let id = self.new_id();
        let player = &self.players[index];
        let from = player.eyes() - DVec3::Y * 0.3;
        self.items
            .push(Item::thrown(id, stack, from, player.look()));
    }

    fn close_pockets(&mut self, index: usize) {
        let refused = self.players[index].pockets.close();
        self.players[index].send_inventory();
        refused
            .into_iter()
            .for_each(|stack| self.throw(index, stack));
    }

    fn break_block(&mut self, position: IVec3, tool: &Stack) {
        let held = tool.block;
        let block = self.world.block(position);
        if block.is_piston_head() {
            return self.break_block(position - block.facing(), tool);
        }
        if block.base() == Block::Chest {
            // Nobody opened it yet: what is in it falls.
            self.fill_chest(position);
        }
        let has_silk = tool.level(Power::SilkTouch) > 0;
        let melts =
            block == Block::Ice && !has_silk && self.world.block(position - IVec3::Y) != Block::Air;
        let left = if melts { Block::Water } else { Block::Air };
        self.set_block(position, left);
        self.make_noise(Noise::Break {}, position.as_dvec3() + 0.5);
        if block.is_hive() {
            self.anger_bees(position);
        }
        let luck = self.luck();
        let is_box = block == Block::ShulkerBox;
        let is_whole = !is_box && !block.is_farmland() && !block.is_crop() && !block.is_furnace();
        // As many times more as the level, at best.
        let times = match block.is_multiplied() {
            true => 1 + (luck >> 9) % (tool.level(Power::Fortune) as u32 + 1),
            false => 1,
        };
        if block == Block::InfestedStoneBrick {
            let id = self.new_id();
            let place = position.as_dvec3() + DVec3::new(0.5, 0.0, 0.5);
            self.monsters
                .push(Monster::new(id, MonsterKind::Silverfish, place));
        } else if tool.level(Power::SilkTouch) > 0 && is_whole && block.drops_with(held) {
            if block != Block::Spawner {
                let whole = block.with_honey(false).unwrap_or(block);
                self.drop(whole.base(), 1, position.as_dvec3());
            }
        } else if let Some(harvest) = block.harvest(held, luck) {
            for (block, count) in harvest.map(|(block, count)| (block, count * times)) {
                self.drop(block, count, position.as_dvec3());
            }
        } else if block == Block::ShulkerBox {
            // It fell with what is in it, see `set_block`.
        } else if block.drops_with(held) && block.drop() != Block::Air {
            self.drop(block.drop(), times, position.as_dvec3());
        }
        if held != Block::Air && tool.level(Power::SilkTouch) == 0 && block.drops_with(held) {
            let points = block.experience(luck >> 4);
            self.add_experience(points, position.as_dvec3() + 0.5);
        }
        // Doors can't float.
        let above = self.world.block(position + IVec3::Y);
        if above.other_half() == Some(IVec3::Y) {
            self.break_block(position + IVec3::Y, tool);
        }
        self.drop_floating(position);
    }

    /// Chests that come with the world have something in them.
    fn fill_chest(&mut self, position: IVec3) {
        if self.chests.contains_key(&position) {
            return;
        }
        let mut stacks = vec![EMPTY; CHEST_SLOTS];
        let is_new = !self.save.is_touched(position);
        if is_new && self.world.block(position).base() == Block::Dispenser {
            // The traps of temples.
            stacks[0] = Stack::new(Block::Arrow, 3 + self.luck() % 6);
        } else if is_new {
            for _ in 0..4 + self.luck() % 4 {
                let slot = (self.luck() >> 5) as usize % CHEST_SLOTS;
                let column = world::split(position).0.xz();
                let dungeon = self.dungeon(column);
                let is_in_dungeon = dungeon.is_some_and(|d| d.chests().contains(&position))
                    || self
                        .mine(column)
                        .is_some_and(|mine| mine.chests().any(|chest| chest == position));
                let landmark = self.generator.landmark(column);
                let landmark = landmark.filter(|mark| mark.chests().contains(&position));
                let landmark = landmark.map(|mark| mark.kind);
                stacks[slot] = treasure(position, is_in_dungeon, landmark, self.luck());
            }
            let column = world::split(position).0.xz();
            let city =
                City::near(self.save.seed, column).filter(|_| Realm::at(position.x) == Realm::End);
            if city.and_then(|city| city.ship_chest()) == Some(position) {
                stacks[CHEST_SLOTS / 2] = Stack::new(Block::Elytra, 1);
            }
        }
        self.chests.insert(position, stacks);
    }

    fn drop_item(&mut self, stack: Stack, place: IVec3) {
        if self.items.len() < MAX_ITEMS {
            let id = self.new_id();
            self.items.push(Item::new(id, stack, place));
        }
    }

    fn new_id(&mut self) -> u32 {
        self.next_id = self.next_id.checked_add(1).unwrap_or(FIRST_ENTITY_ID);
        self.next_id
    }

    fn place(&mut self, index: usize, position: IVec3, slot: u8, against: IVec3, is_high: bool) {
        let player = &self.players[index];
        let Some(held) = player.pockets.block(slot) else {
            return;
        };
        if matches!(held, Block::ItemFrame | Block::ArmorStand) {
            if slot == player.selected() {
                self.put_display(index, position, against);
            }
            return;
        }
        let Some(block) = held.placed() else {
            return;
        };
        let below = self.world.block(position - IVec3::Y);
        if block.is_crop() && !below.feeds(block) {
            return;
        }
        let side = player.side();
        let out = position.wrapping_sub(against);
        let is_on_wall = FACINGS.contains(&out) && self.world.block(against).is_opaque();
        let joined = self.world.block(position).joined(block);
        let parts = match block {
            _ if let Some(whole) = joined => vec![(position, whole)],
            _ if is_on_wall && let Some(hung) = block.hung() => {
                vec![(position, hung.facing_to(out))]
            }
            Block::Ladder | Block::CocoaGreen => vec![(position, block.facing_to(out))],
            Block::WitherSkull => vec![(position, Block::PlacedSkull.facing_to(side))],
            // Toward what was clicked.
            Block::Hopper if FACINGS.contains(&out) => {
                vec![(position, Block::SideHopper.facing_to(-out))]
            }
            Block::Lantern => {
                // Under what was clicked, or where it can.
                let ways = match out.y {
                    -1 => [Block::HangingLantern, block],
                    _ => [block, Block::HangingLantern],
                };
                let held = ways
                    .into_iter()
                    .find(|way| self.world.holds(*way, position));
                let Some(way) = held else {
                    return;
                };
                vec![(position, way)]
            }
            _ if block.is_shaped() => {
                // Trapdoors hang on what was clicked.
                let hangs = block.is_trapdoor() && FACINGS.contains(&out);
                let turned = block.facing_to(if hangs { out } else { -side });
                let placed = if is_high { turned.raised() } else { turned };
                vec![(position, placed)]
            }
            Block::Door => vec![
                (position, Block::ClosedDoor.facing_to(side)),
                (position + IVec3::Y, Block::ClosedDoorTop),
            ],
            Block::IronDoor => vec![
                (position, Block::ClosedIronDoor.facing_to(side)),
                (position + IVec3::Y, Block::ClosedIronDoorTop),
            ],
            _ if let Some((foot, head)) = block.bed_halves() => vec![
                (position, foot.facing_to(-side)),
                (position - side, head.facing_to(-side)),
            ],
            Block::RedstoneRepeater | Block::Comparator => {
                vec![(position, block.facing_to(-side))]
            }
            // It looks where the player does.
            Block::Observer => vec![(position, block.facing_to(-player.closest_side()))],
            // Toward them.
            Block::Piston
            | Block::StickyPiston
            | Block::Dispenser
            | Block::Dropper
            | Block::Barrel => {
                vec![(position, block.facing_to(player.closest_side()))]
            }
            _ => vec![(position, block.facing_to(side))],
        };
        let has_room = parts.iter().all(|(place, block)| {
            self.world.chunk(world::split(*place).0).is_some()
                && (joined.is_some() || self.world.block(*place).is_replaceable())
                && !(block.is_solid() && self.is_someone_in(*place))
        });
        if block == Block::SugarCane && !world::can_hold_cane(&self.world, position) {
            return;
        }
        if block.is_sapling() && !world::can_hold_sapling(&self.world, position) {
            return;
        }
        if block.is_cocoa() && self.world.block(against) != Block::JungleLog {
            return;
        }
        if block.is_chorus() && below != Block::EndStone {
            return;
        }
        let placed = parts[0].1;
        let needs_floor = placed.needs_floor() && block != Block::SugarCane || block.is_door();
        let is_fed = block == Block::Fire && world::fuel_around(&self.world, position) > 0;
        let is_held =
            (!needs_floor || is_fed || self.world.holds(placed, position) || below.is_ground())
                && (placed.wall().is_none() || is_on_wall);
        if player.can_reach(position) && has_room && is_held {
            for (place, block) in parts {
                self.set_block(place, block);
            }
            if block == Block::ShulkerBox {
                self.open_box(index, slot, position);
            } else if block == Block::WitherSkull {
                self.wake_wither(position);
            } else if block.has_slots() && block != Block::Chest {
                self.fill_chest(position);
            } else if block == Block::Sign {
                self.ask_sign(index, position);
            }
            self.wake_golem(position);
            if block.is_rail() {
                self.lay_rail(position, side);
            }
            if block == Block::Fire {
                self.open_portal(position);
            } else if block == Block::Water && Realm::at(position.x) == Realm::Nether {
                // Far too hot.
                self.set_block(position, Block::Air);
                self.make_noise(Noise::Hiss {}, position.as_dvec3() + 0.5);
            }
            let player = &mut self.players[index];
            match held.left_over() {
                _ if player.creative => {}
                Some(block) if block == held => {
                    player.pockets.wear_down(slot, 1, 0);
                }
                Some(block) => player.pockets.turn_into(slot, block),
                None => {
                    player.pockets.take_one(slot);
                }
            }
            player.send_inventory();
            self.make_noise(Noise::Place {}, position.as_dvec3() + 0.5);
        }
    }

    /// If there is a frame around this fire.
    fn open_portal(&mut self, fire: IVec3) {
        let (portal, inside) = world::open_portal(&self.world, fire);
        let Some(corner) = inside.first().copied() else {
            return;
        };
        if Realm::at(fire.x) == Realm::End {
            return;
        }
        for place in inside {
            self.set_block(place, portal);
        }
        self.portals.push(corner);
        self.make_noise(Noise::Warp {}, fire.as_dvec3() + 0.5);
    }

    /// Standing in a portal for a while leads to the other side.
    fn cross_portals(&mut self, seconds: f64) {
        const SECONDS_TO_CROSS: f64 = 3.0;
        for index in 0..self.players.len() {
            let player = &mut self.players[index];
            if player.travel.is_some() {
                self.arrive(index);
                continue;
            }
            let body = player.body;
            let place = body.position.floor().as_ivec3();
            if let Some(gateway) = self.touched_gateway(body) {
                self.cross_gateway(index, gateway);
                continue;
            }
            if self.world.block(place) == Block::EndPortal {
                self.cross_end_portal(index);
                continue;
            }
            let player = &mut self.players[index];
            if !self.world.block(place).is_portal() {
                player.in_portal = 0.0;
                continue;
            }
            if player.in_portal < 0.0 {
                continue;
            }
            player.in_portal += seconds;
            if player.in_portal > SECONDS_TO_CROSS {
                let there = self.other_side(place);
                let player = &mut self.players[index];
                player.travel = Some(there);
                player.teleport(there.as_dvec3() + DVec3::new(0.5, 0.0, 0.5));
                self.make_noise(Noise::Warp {}, place.as_dvec3());
            }
        }
    }

    /// To the End, or home.
    fn cross_end_portal(&mut self, index: usize) {
        let player = &self.players[index];
        let from = player.body.position;
        let (travel, there) = match Realm::at(from.x as i32) {
            Realm::End => (None, self.home(player)),
            _ => (
                Some(ARRIVAL),
                ARRIVAL.as_dvec3() + DVec3::new(0.5, 0.0, 0.5),
            ),
        };
        self.make_noise(Noise::Warp {}, from);
        let player = &mut self.players[index];
        player.travel = travel;
        player.teleport(there);
    }

    /// Something to stand on, on the edge of the End.
    fn build_platform(&mut self) {
        for side in columns_around(2) {
            for y in -1..3 {
                let place = ARRIVAL + IVec3::new(side.x, y, side.y);
                let block = if y < 0 { Block::Obsidian } else { Block::Air };
                if self.world.block(place) != block {
                    self.set_block(place, block);
                }
            }
        }
    }

    /// The closest portal over there, or the place for a new one.
    fn other_side(&self, place: IVec3) -> IVec3 {
        let there = Realm::through_portal(place);
        let realm = Realm::at(there.x);
        let range = if realm == Realm::Nether { 16 } else { 128 };
        let away = |portal: &IVec3| (portal - there).with_y(0).abs().max_element();
        let known = self
            .portals
            .iter()
            .filter(|portal| Realm::at(portal.x) == realm && away(portal) <= range)
            .min_by_key(|portal| away(portal));
        let height = match realm {
            Realm::Overworld => self.generator.surface(there.x, there.z).ground + 1,
            Realm::Nether | Realm::End => 64,
        };
        known.copied().unwrap_or(there.with_y(height))
    }

    /// Once the land around is there, in front of a portal.
    fn arrive(&mut self, index: usize) {
        let Some(there) = self.players[index].travel else {
            return;
        };
        let column = world::split(there).0.xz();
        let is_ready = columns_around(1)
            .iter()
            .all(|side| self.world.columns.contains_key(&(column + side)));
        if !is_ready {
            return;
        }
        let is_outer = Realm::at(there.x) == Realm::End && there != ARRIVAL;
        let corner = if is_outer {
            self.build_way_back(there);
            there
        } else if self.world.block(there).is_portal() {
            there
        } else if there == ARRIVAL {
            self.build_platform();
            there
        } else {
            self.build_portal(there)
        };
        let player = &mut self.players[index];
        player.travel = None;
        player.in_portal = -1.0;
        player.teleport(corner.as_dvec3() + DVec3::new(0.5, 0.01, 0.5));
        self.make_noise(Noise::Warp {}, corner.as_dvec3());
    }

    /// As close as possible. Returns its lowest inner corner.
    fn build_portal(&mut self, wanted: IVec3) -> IVec3 {
        const FURTHEST: i32 = 20;
        let has_room = |corner: IVec3| {
            (0..4 * 3).all(|i| {
                let floor = corner + IVec3::new(i % 4 - 1, -1, i / 4 - 1);
                let is_free = |y: i32| {
                    let block = self.world.block(floor + IVec3::Y * y);
                    !block.is_solid() && !block.is_liquid()
                };
                self.world.block(floor).is_opaque() && (1..5).all(is_free)
            })
        };
        let spot = columns_around(FURTHEST)
            .into_iter()
            .flat_map(|side| (-40..40).map(move |y| wanted + IVec3::new(side.x, y, side.y)))
            .filter(|place| (5..120).contains(&place.y) && has_room(*place))
            .min_by_key(|place| (place - wanted).length_squared());
        let corner = spot.unwrap_or_else(|| {
            // Nowhere to stand: dig, over a small floor.
            let corner = wanted.with_y(wanted.y.clamp(40, 110));
            for i in 0..4 * 3 * 5 {
                let place = corner + IVec3::new(i % 4 - 1, i / 12 - 1, i / 4 % 3 - 1);
                let block = if i < 12 { Block::Obsidian } else { Block::Air };
                self.set_block(place, block);
            }
            corner
        });
        // First the frame: a portal without it closes.
        let mut blocks: Vec<_> = world::portal_blocks(corner).collect();
        blocks.sort_by_key(|(_, block)| block.is_portal());
        for (place, block) in blocks {
            self.set_block(place, block);
        }
        self.portals.push(corner);
        corner
    }

    fn is_someone_in(&self, place: IVec3) -> bool {
        self.players
            .iter()
            .any(|p| p.body.touches(p.body.position, place))
    }

    fn toggle_door(&mut self, position: IVec3) {
        let door = self.world.block(position);
        let halves = [Some(IVec3::ZERO), door.other_half()];
        let halves = halves.into_iter().flatten().map(|half| position + half);
        // A door can't close on someone.
        if door.is_open_door()
            && !door.is_trapdoor()
            && halves.clone().any(|half| self.is_someone_in(half))
        {
            return;
        }
        for half in halves {
            let toggled = self.world.block(half).toggled();
            self.set_block(half, toggled);
        }
        self.make_noise(Noise::Place {}, position.as_dvec3() + 0.5);
    }

    fn lie_down(&mut self, index: usize, bed: IVec3) {
        const MONSTERS_NEAR: f64 = 8.0;
        let is_night = world::is_night(self.time) || self.weather.thunders;
        let is_watched = self
            .monsters
            .iter()
            .any(|m| m.body.position.distance(bed.as_dvec3()) < MONSTERS_NEAR);
        let player = &mut self.players[index];
        if Realm::at(bed.x) != Realm::Overworld {
            return player.tell("You can't sleep here");
        }
        player.home = Some(bed);
        if !is_night {
            player.tell("You will come back here. You can only sleep at night, or during a storm");
        } else if is_watched {
            player.tell("You can't sleep, there are monsters nearby");
        } else {
            player.asleep = Some(player.body.position);
            let count = self.players.iter().filter(|p| p.asleep.is_some()).count();
            let text = format!("{count} of {} asleep", self.players.len());
            self.players
                .iter_mut()
                .for_each(|player| player.tell(&text));
        }
    }

    /// Once everyone sleeps, the sun rises.
    fn sleep(&mut self) {
        for player in &mut self.players {
            let position = player.body.position;
            // Walking away wakes up.
            player.asleep = player.asleep.filter(|bed| bed.distance(position) < 1.0);
        }
        if self.players.is_empty() || self.players.iter().any(|p| p.asleep.is_none()) {
            return;
        }
        if world::is_night(self.time) {
            self.time = SUNRISE;
            self.until_time = 0.0;
        }
        if self.weather.rains {
            self.set_weather(false, false);
        }
        for player in &mut self.players {
            player.asleep = None;
            player.awake = 0.0;
            player.tell("Good morning");
        }
    }

    /// Where a player comes back after dying: on their bed if it is still there.
    fn home(&self, player: &Player) -> DVec3 {
        let Some(bed) = player.home else {
            return self.spawn;
        };
        let is_loaded = self.world.chunk(world::split(bed).0).is_some();
        let is_there = !is_loaded || self.world.block(bed).is_bed();
        let is_free = !(1..3).any(|y| self.world.block(bed + IVec3::Y * y).is_solid());
        if is_there && is_free {
            bed.as_dvec3() + DVec3::new(0.5, 1.01, 0.5)
        } else {
            self.spawn
        }
    }

    /// Tells those who look into it.
    fn show_furnace(&mut self, position: IVec3) {
        let Some(furnace) = self.furnaces.get(&position) else {
            return;
        };
        let (fire, done) = furnace.progress();
        for player in &mut self.players {
            if player.pockets.window == Window::Furnace(position) {
                player.pockets.show_furnace(&furnace.slots);
                player.send_inventory();
                player.send(ToClient::Furnace { fire, done });
            }
        }
    }

    /// Tells those who look into it: friends can share one.
    fn show_chest(&mut self, position: IVec3) {
        for player in &mut self.players {
            let window = player.pockets.window;
            if !window.chests().any(|chest| chest == position) {
                continue;
            }
            let stacks: Vec<Stack> = window
                .chests()
                .filter_map(|chest| self.chests.get(&chest))
                .flatten()
                .cloned()
                .collect();
            player.pockets.show_chest(&stacks);
            player.send_inventory();
        }
    }

    fn tick_furnaces(&mut self, seconds: f64) {
        let mut changes = Vec::new();
        for (position, furnace) in &mut self.furnaces {
            // Far from everyone, time stops.
            let block = self.world.block(*position);
            if !block.is_furnace() {
                continue;
            }
            let before = furnace.progress();
            if furnace.tick(block, seconds as f32) || furnace.progress() != before {
                changes.push(*position);
            }
            if block != block.with_fire(furnace.is_lit()) {
                changes.push(*position);
            }
        }
        for position in changes {
            self.show_furnace(position);
            let is_lit = self.furnaces.get(&position).is_some_and(Furnace::is_lit);
            let before = self.world.block(position);
            let block = before.with_fire(is_lit);
            if before != block {
                self.set_block(position, block);
            }
        }
    }

    /// What was in a furnace or a chest falls on the ground.
    fn empty(&mut self, position: IVec3, stacks: Vec<Stack>) {
        for index in 0..self.players.len() {
            let is_there = match self.players[index].pockets.window {
                Window::Furnace(place) | Window::Stand(place) => place == position,
                window => window.chests().any(|chest| chest == position),
            };
            if is_there {
                self.close_pockets(index);
            }
        }
        for stack in stacks.into_iter().filter(|stack| stack.count > 0) {
            // Even when there are many items already: these must not be lost.
            let id = self.new_id();
            self.items.push(Item::new(id, stack, position));
        }
    }

    /// Changes the world for everyone, and forever.
    fn set_block(&mut self, position: IVec3, block: Block) -> bool {
        let before = self.world.block(position);
        if !self.world.set_block(position, block) {
            return false;
        }
        if before.is_portal() && !block.is_portal() {
            self.portals.retain(|portal| *portal != position);
        }
        if before.is_piston() && !block.is_piston() {
            let head = position + before.facing();
            if self.world.block(head) == Block::PistonHead.facing_to(before.facing()) {
                self.set_block(head, Block::Air);
            }
        }
        if before.is_log() && !block.is_log() {
            self.wither(position);
        }
        // Half a door or half a bed can't stay alone.
        if let Some(half) = before.other_half().map(|half| position + half)
            && block.base() != before.base()
            && self.world.block(half).base() == before.base()
        {
            self.set_block(half, Block::Air);
        }
        if let Some(disc) = before.played() {
            self.empty(position, vec![Stack::new(world::DISCS[disc][0], 1)]);
        }
        if !block.is_furnace()
            && let Some(furnace) = self.furnaces.remove(&position)
        {
            self.empty(position, furnace.slots.into());
        }
        if block != Block::BrewingStand
            && let Some(stand) = self.stands.remove(&position)
        {
            self.empty(position, stand.slots.into());
        }
        if block != Block::Beacon {
            self.beacons.remove(&position);
        }
        if block.base() != Block::Campfire {
            self.clear_campfire(position);
        }
        if !block.is_sign() {
            self.signs.remove(&position);
        }
        if before == Block::ShulkerBox && block != before {
            let boxed = self.close_box(position);
            self.empty(position, vec![boxed]);
        }
        if !block.has_slots()
            && let Some(stacks) = self.chests.remove(&position)
        {
            self.empty(position, stacks);
        }
        if before.is_switch_of(block) {
            self.save.record_late(position, block);
        } else if let Err(error) = self.save.record(position, block) {
            log::error!("cannot save a block: {error}");
        }
        self.circuits.changed.insert(position);
        if block.base() == Block::Comparator {
            self.world.comparators.entry(position).or_insert(0);
        } else {
            self.world.comparators.remove(&position);
        }
        self.fires.changed(position, block);
        self.stirred.entry(position).or_insert(0.0);
        for side in [IVec3::X, IVec3::Y, IVec3::Z] {
            self.stirred.entry(position + side).or_insert(0.0);
            self.stirred.entry(position - side).or_insert(0.0);
        }
        let column = world::split(position).0.xz();
        if let Some(atlas) = &mut self.atlas
            && !before.is_switch_of(block)
        {
            atlas.touch(column);
        }
        for player in &mut self.players {
            if player.sent.contains(&column) {
                player.send(ToClient::Block { position, block });
            }
        }
        true
    }

    /// Water, lava and sand move, some time after what is around them changed.
    fn flow(&mut self, seconds: f64) {
        let mut changes = Vec::new();
        self.stirred.retain(|position, age| {
            *age += seconds;
            if *age < SECONDS_TO_FLOW {
                return true;
            }
            let block = self.world.block(*position);
            let below = self.world.block(position - IVec3::Y);
            if block.is_loose() && below.is_passable() {
                changes.push((*position, block, Block::Air));
                return false;
            }
            let Some(next) = world::flow(&self.world, *position) else {
                return false;
            };
            let is_slow = next.is_lava() || block.is_lava() && next == Block::Air;
            if is_slow && *age < SECONDS_FOR_LAVA {
                return true;
            }
            changes.push((*position, block, next));
            false
        });
        for (position, before, next) in changes {
            if before.is_loose() && next == Block::Air {
                self.set_block(position, Block::Air);
                self.let_fall(before, position, None);
                continue;
            }
            // Washed away.
            if before.is_fragile() && next.is_water() {
                self.break_block(position, &EMPTY);
            }
            self.set_block(position, next);
            if before.is_liquid() && next.is_solid() {
                self.make_noise(Noise::Hiss {}, position.as_dvec3() + 0.5);
            }
        }
    }

    fn let_fall(&mut self, block: Block, position: IVec3, fuse: Option<f64>) {
        let id = self.new_id();
        self.falling.push(Falling::new(id, block, position, fuse));
    }

    /// TNT jumps a little, then explodes.
    fn light(&mut self, position: IVec3, fuse: f64) {
        self.set_block(position, Block::Air);
        self.let_fall(Block::Tnt, position, Some(fuse));
        if let Some(tnt) = self.falling.last_mut() {
            tnt.body.velocity.y = 4.0;
        }
        self.make_noise(Noise::Hiss {}, position.as_dvec3() + 0.5);
    }

    fn move_falling(&mut self, seconds: f64) {
        let mut ends = Vec::new();
        self.falling.retain_mut(|falling| {
            let end = falling.tick(&self.world, seconds);
            let is_falling = matches!(end, falling::End::Falling);
            if !is_falling {
                let fallen = falling.start - falling.body.position.y;
                ends.push((end, falling.block, falling.body.position, fallen));
            }
            is_falling
        });
        for (end, mut block, position, fallen) in ends {
            if block.is_anvil() {
                block = self.land_anvil(block, position, fallen);
            }
            match end {
                falling::End::Falling => {}
                falling::End::Explodes => self.blasts.push_back(position + DVec3::Y * 0.5),
                falling::End::Landed(place) => {
                    let there = self.world.block(place);
                    if there.is_passable() {
                        if there.is_fragile() {
                            self.break_block(place, &EMPTY);
                        }
                        // Powder may have taken the place of all the water.
                        let block = match block.hardened() {
                            Some(concrete) if there.is_water() => concrete,
                            _ => block,
                        };
                        self.set_block(place, block);
                    } else {
                        self.drop(block, 1, position);
                    }
                }
            }
        }
        self.tick_blasts();
    }

    /// Hurts who is under it. Returns what is left of it.
    fn land_anvil(&mut self, anvil: Block, position: DVec3, fallen: f64) -> Block {
        let fallen = fallen.round().max(0.0) as u32;
        self.make_noise(Noise::Thud {}, position);
        let damage = (fallen.saturating_sub(1) * 2).min(40) as u8;
        if damage > 0 {
            let players = self.players.iter().map(|p| (p.id, p.body));
            let monsters = self.monsters.iter().map(|m| (m.id, m.body));
            let animals = self.animals.iter().map(|a| (a.id, a.body));
            let is_under = |body: &Body| {
                let line = (body.position - position).abs();
                line.x.max(line.z) < 0.5 + body.half_width && line.y < body.height
            };
            let all = players.chain(monsters).chain(animals);
            let hurt: Vec<u32> = all
                .filter(|(_, body)| is_under(body))
                .map(|(id, _)| id)
                .collect();
            for id in hurt {
                self.strike(id, damage, position);
            }
        }
        match self.luck() % 20 < fallen {
            // shortcut: the last fall never destroys it, until falling blocks can.
            true => anvil.chipped().unwrap_or(anvil),
            false => anvil,
        }
    }

    /// Now and then, it wears out.
    fn use_anvil(&mut self, place: IVec3) {
        let anvil = self.world.block(place);
        if !anvil.is_anvil() || self.luck() % 100 >= 12 {
            return;
        }
        self.make_noise(Noise::Break {}, place.as_dvec3() + 0.5);
        self.set_block(place, anvil.chipped().unwrap_or(Block::Air));
    }

    fn endure(&mut self, seconds: f64) {
        for index in 0..self.players.len() {
            if self.players[index].body.position.y < Realm::VOID {
                self.wound(index, u8::MAX);
                continue;
            }
            let damage = self.players[index].endure(&self.world, seconds);
            if damage > 0 {
                self.wound(index, damage);
            }
        }
    }

    fn attack(&mut self, attacker: usize, target: u32) {
        let player = &self.players[attacker];
        let (from, held) = (player.body.position, player.held());
        let sharpness = held.level(Power::Sharpness);
        let damage = held.block.damage() + sharpness.div_ceil(2) + (sharpness > 0) as u8;
        let damage = player.effects.strike(damage);
        let looting = held.level(Power::Looting);
        let knockback = held.level(Power::Knockback);
        let fire = held.level(Power::FireAspect);
        // Swords are made for this.
        let uses = match held.block.tool() {
            Some((Tool::Sword, _)) => 1,
            Some(_) => 2,
            None => 0,
        };
        // Fireballs can be sent back.
        let ball = self.shots.iter_mut().find(|shot| shot.id == target);
        if let Some(ball) = ball.filter(|ball| ball.position.distance(from) < REACH + 2.5) {
            if ball.kind == ShotKind::Bullet {
                let position = ball.position;
                self.shots.retain(|shot| shot.id != target);
                return self.make_noise(Noise::Break {}, position);
            }
            ball.velocity = player.look() * ball.velocity.length() * 1.5;
            ball.owner = player.id;
            return;
        }
        let players = self.players.iter().map(|p| (p.id, p.body.position));
        let monsters = self.monsters.iter().map(|m| (m.id, m.body.position));
        let animals = self.animals.iter().map(|a| (a.id, a.body.position));
        let crystals = self.crystals.iter().map(|c| (c.id, c.position));
        let boats = self.boats.iter().map(|b| (b.id, b.body.position));
        let mut all = players
            .chain(monsters)
            .chain(animals)
            .chain(crystals)
            .chain(boats)
            .chain(self.displays.iter().map(|d| (d.id, d.position())));
        let is_dragon = self.dragon.as_ref().is_some_and(|dragon| {
            dragon.id == target && from.distance(dragon.position) < REACH + 5.0
        });
        let is_close =
            is_dragon || all.any(|(id, place)| id == target && from.distance(place) < REACH + 1.5);
        if is_close && target != player.id {
            if let Some(monster) = self.monsters.iter_mut().find(|m| m.id == target) {
                monster.hunter = Some(looting);
            }
            let is_guarded = |animal: &Animal| {
                // Bees defend themselves.
                let is_bee = animal.kind == AnimalKind::Bee;
                animal.id == target && animal.kind.has_home() && !is_bee
            };
            if self.animals.iter().any(is_guarded) {
                self.anger_golems(self.players[attacker].id, from);
            }
            if self.break_boat(target) || self.hit_display(target) {
                return;
            }
            self.use_tool(attacker, uses);
            let attacker = self.players[attacker].id;
            self.rouse(attacker, target);
            self.ignite(target, fire as f64 * SECONDS_OF_FIRE);
            self.strike(target, damage, from);
            self.push_back(target, from, knockback);
            self.prick(target, attacker);
        }
    }

    /// Hurts anyone, whatever it is.
    fn strike(&mut self, target: u32, damage: u8, from: DVec3) {
        if let Some(monster) = self.monsters.iter_mut().find(|m| m.id == target) {
            monster.hurt(damage, from);
            let (position, kind) = (monster.body.position, monster.kind);
            if kind == MonsterKind::Piglin {
                const FRIENDS: f64 = 20.0;
                let is_friend = |m: &&mut Monster| {
                    m.kind == kind && m.body.position.distance(position) < FRIENDS
                };
                let friends = self.monsters.iter_mut().filter(is_friend);
                friends.for_each(|friend| friend.is_angry = true);
            }
            self.make_noise(Noise::Hurt {}, position);
            if kind == MonsterKind::Silverfish {
                self.call_silverfish(position);
            }
        } else if let Some(index) = self.animals.iter().position(|a| a.id == target) {
            let animal = &mut self.animals[index];
            let position = animal.body.position;
            animal.hurt(damage, from);
            if animal.health == 0 {
                let points = 1 + self.luck() % 3;
                self.add_experience(points, position);
                let animal = self.animals.swap_remove(index);
                self.drop_loot(&animal);
            }
            self.make_noise(Noise::Hurt {}, position);
        } else if self.dragon.as_ref().is_some_and(|d| d.id == target) {
            self.hurt_dragon(damage);
        } else if let Some(index) = self.crystals.iter().position(|c| c.id == target) {
            let crystal = self.crystals.remove(index);
            self.explode(crystal.position, EXPLOSION_RADIUS);
            if self.dragon.as_ref().is_some_and(|d| d.is_near(&crystal)) {
                self.hurt_dragon(CRYSTAL_DAMAGE);
            }
        } else if let Some(victim) = self.players.iter().position(|p| p.id == target) {
            self.hurt_player(victim, damage, from);
        }
    }

    /// A few of those in the bricks around come to help.
    fn call_silverfish(&mut self, place: DVec3) {
        const MOST: usize = 2;
        let center = place.floor().as_ivec3();
        let is_home = |place: &IVec3| self.world.block(*place) == Block::InfestedStoneBrick;
        let around = (0..11 * 7 * 11)
            .map(|i| center + IVec3::new(i % 11 - 5, i / 121 - 3, i / 11 % 11 - 5))
            .filter(is_home);
        for home in around.take(MOST).collect::<Vec<_>>() {
            self.break_block(home, &EMPTY);
        }
    }

    fn drop(&mut self, block: Block, count: u32, position: DVec3) {
        for _ in 0..count {
            self.drop_item(Stack::new(block, 1), position.floor().as_ivec3());
        }
    }

    /// A different number each time.
    fn luck(&mut self) -> u32 {
        let mixed = self.new_id().wrapping_mul(0x9e37_79b9);
        (mixed ^ (mixed >> 15)).wrapping_mul(0x2c1b_3c6d) >> 8
    }

    fn drop_loot(&mut self, animal: &Animal) {
        let luck = self.luck();
        for (block, count) in animal.loot(luck) {
            self.drop(block, count, animal.body.position);
        }
        if animal.barding != Block::Air {
            self.drop(animal.barding, 1, animal.body.position);
        }
        if animal.lead.is_some() {
            self.drop(Block::Lead, 1, animal.body.position);
        }
    }

    /// Some columns with grass get a few animals, and houses their people, only
    /// once.
    fn settle(&mut self, column: IVec2) {
        const HERDS: u32 = 10;
        if Realm::at(column.x * world::CHUNK_SIZE) != Realm::Overworld {
            return;
        }
        let mixed = (column.x as u32).wrapping_mul(0x9e37_79b1)
            ^ (column.y as u32).wrapping_mul(0x85eb_ca77)
            ^ self.save.seed;
        let luck = (mixed ^ (mixed >> 15)).wrapping_mul(0x2c1b_3c6d) >> 8;
        let villagers = self.generator.villagers(column);
        let golem = self.generator.golem(column);
        let has_herd = luck.is_multiple_of(HERDS);
        let hut = self.generator.hut(column);
        let nests = self.generator.nests(column);
        let is_empty = villagers.is_empty() && golem.is_none() && hut.is_none() && nests.is_empty();
        if !has_herd && is_empty || !self.herds.insert(column) {
            return;
        }
        for nest in nests {
            self.settle_bees(nest);
        }
        for (place, job) in villagers {
            let place = self.floor_near(place.as_dvec3());
            if let Some(place) = place {
                let id = self.new_id();
                self.animals
                    .push(Animal::new(id, AnimalKind::with_job(job), place));
            }
        }
        if let Some(place) = golem.and_then(|place| self.floor_near(place.as_dvec3())) {
            let id = self.new_id();
            self.animals.push(Animal::new(id, AnimalKind::Golem, place));
            for i in 0..3 {
                let id = self.new_id();
                let place = place + DVec3::X * i as f64;
                let cat = Animal::new(id, AnimalKind::Cat, self.floor_near(place).unwrap_or(place));
                let cat = cat.with_luck(self.luck());
                self.animals.push(cat);
            }
        }
        if let Some(hut) = hut {
            let id = self.new_id();
            let place = hut.center.as_dvec3() + DVec3::new(0.5, 1.0, 0.5);
            let mut cat = Animal::new(id, AnimalKind::Cat, place);
            cat.coat = BLACK_COAT;
            self.animals.push(cat);
        }
        if !has_herd {
            return;
        }
        let corner = column * world::CHUNK_SIZE;
        let middle = corner + world::CHUNK_SIZE / 2;
        let biome = self.generator.surface(middle.x, middle.y).biome;
        let kind = match (luck >> 16) as usize {
            luck if biome == Biome::SnowyForest && luck.is_multiple_of(4) => AnimalKind::PolarBear,
            luck if matches!(biome, Biome::SequoiaForest | Biome::SnowyForest) && luck % 4 == 1 => {
                AnimalKind::Fox
            }
            // Half of the other herds there.
            luck if matches!(biome, Biome::SequoiaForest | Biome::SnowyForest)
                && luck & 16 == 0 =>
            {
                AnimalKind::Wolf
            }
            luck if matches!(biome, Biome::Plains | Biome::Savanna) && luck % 3 == 0 => {
                AnimalKind::Horse
            }
            luck => AnimalKind::ALL[luck % AnimalKind::HERDS],
        };
        for i in 0..2 + luck / HERDS % 3 {
            let place = |shift: u32| 6 + (luck >> (4 + shift)) as i32 % 16 + i as i32 * 2;
            let (x, z) = (corner.x + place(0), corner.y + place(5));
            let top = IVec3::new(x, self.generator.surface(x, z).ground + 1, z);
            if let Some(place) = self.floor_near(top.as_dvec3())
                && self
                    .world
                    .block(place.floor().as_ivec3() - IVec3::Y)
                    .is_grass()
            {
                let id = self.new_id();
                let mut animal = Animal::new(id, kind, place).with_luck(self.luck());
                if kind == AnimalKind::Fox && biome == Biome::SnowyForest {
                    animal.coat = 1;
                }
                // The last one of a family.
                if kind == AnimalKind::PolarBear && i > 1 {
                    animal = animal.when_young();
                }
                self.animals.push(animal);
            }
        }
    }

    fn move_animals(&mut self, seconds: f64) {
        let lures: Vec<(DVec3, Block)> = self
            .players
            .iter()
            .map(|player| (player.body.position, player.in_hand()))
            .collect();
        self.guard(seconds);
        self.throw_snow(seconds);
        self.prowl(&lures);
        self.tend_bees(seconds);
        self.hunt(seconds);
        self.bring_pets();
        self.pull_leads();
        self.scare_cats(&lures);
        let mut acts = Vec::new();
        for index in 0..self.animals.len() {
            let animal = &self.animals[index];
            // Far from everyone, time stops.
            let place = column_of(animal.body.position);
            if !self.world.columns.contains_key(&place) || animal.is_inside {
                continue;
            }
            let goal = self.goal(animal, &lures);
            let animal = &mut self.animals[index];
            let act = animal.tick(&self.world, goal, seconds);
            acts.push((act, animal.call(), animal.body.position));
        }
        // Without leaving anything: they fell in lava.
        self.animals.retain(|animal| animal.health > 0);
        for (act, noise, position) in acts {
            match act {
                Act::Nothing => {}
                Act::Call => self.make_noise(noise, position),
                Act::Lay => {
                    self.drop(Block::Egg, 1, position);
                    self.make_noise(noise, position);
                }
                Act::Eat(grass) => {
                    self.set_block(grass, Block::Dirt);
                }
            }
        }
        self.breed();
    }

    /// Where an animal wants to go.
    fn goal(&self, animal: &Animal, lures: &[(DVec3, Block)]) -> Option<DVec3> {
        const FAR_FROM_HOME: f64 = 14.0;
        let position = animal.body.position;
        if animal.kind.swims() {
            return None;
        }
        if let Some(end) = self.led_to(animal) {
            return Some(end);
        }
        if animal.kind.has_home() {
            let is_far = animal.home.distance(position) > FAR_FROM_HOME;
            if is_far || animal.kind != AnimalKind::Bee {
                return is_far.then_some(animal.home);
            }
        }
        if let Some(owner) = self.owner_to_join(animal).filter(|_| !animal.is_loving()) {
            return Some(owner);
        }
        if animal.is_sitting || animal.kind == AnimalKind::Wolf && !animal.is_loving() {
            return None;
        }
        let food = lures.iter().filter(|(_, held)| animal.kind.eats(*held));
        // Only those in love have to look at all the others.
        let others = if animal.is_loving() {
            &self.animals[..]
        } else {
            &[]
        };
        others
            .iter()
            .filter(|other| animal.is_looking_for(other))
            .map(|other| other.body.position)
            .chain(food.map(|(place, _)| *place))
            .find(|place| place.distance(position) < SIGHT)
    }

    fn breed(&mut self) {
        let loving: Vec<usize> = (0..self.animals.len())
            .filter(|index| self.animals[*index].is_loving())
            .collect();
        for (i, first) in loving.iter().enumerate() {
            for second in &loving[i + 1..] {
                let id = self.new_id();
                // `second` is always further in the list.
                let (before, after) = self.animals.split_at_mut(*second);
                if let Some(child) = before[*first].child_with(&mut after[0], id) {
                    self.animals.push(child);
                }
            }
        }
    }

    /// A few blocks around each player get a chance to change.
    fn grow(&mut self) {
        const NEAR: i32 = 4;
        /// The same share as in Minecraft: 3 per 16 x 16 x 16 blocks.
        const TRIES: usize = 24;
        let centers: Vec<IVec2> = self
            .players
            .iter()
            .map(|player| column_of(player.body.position))
            .collect();
        let (mut changes, mut saplings) = (Vec::new(), Vec::new());
        for (column, chunks) in &self.world.columns {
            let is_far = |center: &IVec2| (center - column).abs().max_element() > NEAR;
            if centers.iter().all(is_far) {
                continue;
            }
            for (y, chunk) in chunks.iter().enumerate() {
                if chunk.is_only(Block::Air) || chunk.is_only(Block::Stone) {
                    continue;
                }
                for _ in 0..TRIES {
                    self.random = self
                        .random
                        .wrapping_mul(1_664_525)
                        .wrapping_add(1_013_904_223);
                    let (place, luck) = (self.random >> 17, self.random >> 3);
                    let local = IVec3::new(place as i32, place as i32 >> 5, place as i32 >> 10)
                        & IVec3::splat(world::CHUNK_SIZE - 1);
                    if !chunk.get(local).changes_alone() {
                        continue;
                    }
                    let corner = IVec3::new(column.x, y as i32, column.y) * world::CHUNK_SIZE;
                    let block = chunk.get(local);
                    if block.is_farmland() && self.is_rained_on(corner + local + IVec3::Y) {
                        changes.push((corner + local, Block::WetFarmland));
                        continue;
                    }
                    if (block.is_sapling() || block == Block::ChorusFlower)
                        && luck.is_multiple_of(14)
                    {
                        saplings.push(corner + local);
                    }
                    changes.extend(nature::change(&self.world, corner + local, luck));
                }
            }
        }
        for (position, block) in changes {
            self.set_block(position, block);
        }
        for sapling in saplings {
            self.grow_tree(sapling);
        }
    }

    fn hurt_player(&mut self, index: usize, damage: u8, from: DVec3) {
        let player = &self.players[index];
        if player.creative || self.is_blocked(index, damage, from) {
            return;
        }
        let player = &self.players[index];
        let points = player.pockets.armor().map(Block::protection).iter().sum();
        let damage_left = world::soften(damage, points);
        let magic = player.pockets.armor_level(Power::Protection);
        let damage_left = world::soften(damage_left, magic);
        let luck = self.luck();
        let player = &mut self.players[index];
        let has_broken = player
            .pockets
            .wear_armor_down((damage as u16 / 4).max(1), luck);
        player.send_inventory();
        if has_broken {
            self.make_noise(Noise::Break {}, from);
        }
        if self.wound(index, damage_left) {
            let player = &mut self.players[index];
            let away = (player.body.position - from)
                .with_y(0.0)
                .normalize_or_zero();
            player.send(ToClient::Push {
                velocity: away * 7.0 + DVec3::Y * 4.0,
            });
        }
    }

    /// Whatever they wear. Returns whether they are still alive.
    fn wound(&mut self, index: usize, damage: u8) -> bool {
        // Only the void hurts them.
        if self.players[index].creative && damage < u8::MAX {
            return true;
        }
        self.make_noise(Noise::Hurt {}, self.players[index].body.position);
        let player = &mut self.players[index];
        player.hurts = player.hurts.wrapping_add(1);
        player.hunger.tire(0.1);
        let damage = match damage {
            u8::MAX => damage,
            _ => player.effects.resist(damage),
        };
        let left = player.effects.absorb(damage);
        if left < damage {
            player.send_effects();
        }
        player.health = player.health.saturating_sub(left);
        let is_alive = player.health > 0;
        if !is_alive {
            self.die(index);
        }
        let player = &mut self.players[index];
        player.send(ToClient::Health {
            health: player.health,
        });
        is_alive
    }

    /// They start again from their bed, and what they had stays there.
    fn die(&mut self, index: usize) {
        let home = self.home(&self.players[index]);
        self.close_pockets(index);
        self.leave_boat(index);
        let player = &mut self.players[index];
        let place = player.body.position;
        let things = player.pockets.empty();
        let (level, _) = std::mem::take(&mut player.experience);
        player.health = MAX_HEALTH;
        player.hunger = Hunger::new(MOST, RESERVE);
        player.fire = 0.0;
        player.effects = Effects::default();
        player.send_effects();
        player.asleep = None;
        player.awake = 0.0;
        player.teleport(home);
        player.send_inventory();
        player.send_experience();
        let name = player.name.clone();
        for stack in things {
            if self.items.len() >= MAX_ITEMS {
                self.items.remove(0);
            }
            let id = self.new_id();
            self.items
                .push(Item::new(id, stack, place.floor().as_ivec3()));
        }
        self.add_experience(level.saturating_mul(7).min(100), place);
        self.tell_all(&format!("{name} died"));
        let place = Realm::local(place.floor());
        let line = format!(
            "Your things are at x {} y {} z {}, for 5 minutes",
            place.x, place.y, place.z
        );
        self.players[index].answer(line);
    }

    fn make_noise(&mut self, noise: Noise, position: DVec3) {
        for player in &mut self.players {
            if player.body.position.distance(position) < NOISE_DISTANCE {
                player.send(ToClient::Sound {
                    noise: noise.clone(),
                    position,
                });
            }
        }
    }

    fn move_monsters(&mut self, seconds: f64) {
        // Too far to be seen: nobody hunts those who can't be hurt.
        // Nor those who can't be seen.
        let is_hidden = |player: &Player| {
            let is_bare = player.pockets.armor() == [Block::Air; 4];
            is_bare && player.effects.level(Effect::Invisibility) > 0
        };
        let place = |player: &Player| match player.creative || is_hidden(player) {
            true => DVec3::splat(1e9),
            false => player.body.position,
        };
        let mut targets: Vec<DVec3> = self.players.iter().map(place).collect();
        // After the players.
        let wolves = self.fighting_wolves();
        targets.extend(wolves.iter().map(|(_, place)| *place));
        let is_night = world::is_night(self.time);
        self.mind_stares();
        let cats = self.animals.iter().filter(|a| a.kind == AnimalKind::Cat);
        let cats: Vec<DVec3> = cats.map(|cat| cat.body.position).collect();
        let mut deeds = Vec::new();
        let mut left = Vec::new();
        let mut spoils = Vec::new();
        self.monsters.retain_mut(|monster| {
            let place = monster.body.position.floor().as_ivec3();
            let is_wet = || {
                let falls = self.weather.falls_on(&self.world, &self.generator, place);
                falls != Fall::Nothing
            };
            let is_sunny = !is_night && self.world.sees_sky(place) && !is_wet();
            monster.mind_cats(&cats);
            let deed = monster.tick(&self.world, &targets, is_sunny, seconds);
            let is_lost = monster.body.position.y < Realm::VOID;
            let leaves = is_lost || matches!(deed, Deed::Leave | Deed::Die | Deed::Explode { .. });
            if leaves && let Some(carried) = monster.carried {
                let is_dead = deed == Deed::Die;
                left.push((carried, is_dead.then_some(monster.body.position)));
            }
            if deed == Deed::Die && monster.hunter.is_some() {
                let spoils_here = monster.spoils().into_iter();
                spoils.extend(spoils_here.map(|stack| (stack, place)));
            }
            if deed != Deed::Nothing {
                let position = monster.body.position;
                deeds.push((deed, monster.id, monster.kind, position, monster.hunter));
            }
            !leaves
        });
        for (stack, place) in spoils {
            self.drop_item(stack, place);
        }
        for ((block, home), death) in left {
            match death {
                Some(place) => self.drop(block.drop(), 1, place),
                None => _ = self.put_down(block, home),
            }
        }
        self.tick_endermen(seconds);
        for (deed, id, kind, position, hunter) in deeds {
            match deed {
                Deed::Nothing | Deed::Leave => {}
                Deed::Die => {
                    if let MonsterKind::Slime(size) = kind {
                        self.split_slime(size, position);
                    }
                    if kind == MonsterKind::Shulker {
                        self.remember_guard(position);
                    }
                    let luck = self.luck();
                    let more = (luck >> 7) % (hunter.unwrap_or(0) as u32 + 1);
                    if hunter.is_some() {
                        let points = match kind {
                            MonsterKind::Blaze => 10,
                            MonsterKind::Wither => 50,
                            MonsterKind::Slime(size) => size as u32,
                            _ => 5,
                        };
                        self.add_experience(points, position);
                    }
                    for (block, count) in kind.loot(luck) {
                        let is_one = count == 0 || kind == MonsterKind::Wither;
                        let more = if is_one { 0 } else { more };
                        self.drop(block, count + more, position);
                    }
                }
                Deed::Call => self.make_noise(kind.voice(), position),
                Deed::Hit { player, damage } => {
                    self.make_noise(Noise::Attack {}, position);
                    let wolf = player.checked_sub(self.players.len());
                    let target = match wolf.and_then(|wolf| wolves.get(wolf)) {
                        Some((wolf, _)) => *wolf,
                        None => self.players[player].id,
                    };
                    self.rouse(id, target);
                    self.strike(target, damage, position);
                    self.prick(target, id);
                    if kind == MonsterKind::WitherSkeleton && wolf.is_none() {
                        self.affect(player, Effect::Wither, world::PLAIN, 1.0);
                    } else if kind == MonsterKind::CaveSpider && wolf.is_none() {
                        self.affect(player, Effect::Poison, world::PLAIN, 0.15);
                    } else if kind == MonsterKind::Husk && wolf.is_none() {
                        // They make hungry.
                        self.players[player].hunger.tire(8.0);
                    }
                }
                Deed::Shoot(player) => {
                    const SPEED: f64 = 32.0;
                    let from = position + DVec3::Y * 1.4;
                    let luck = self.luck();
                    if kind == MonsterKind::Shulker {
                        // Not at wolves.
                        if player < self.players.len() {
                            self.shoot_bullet(position, player, id);
                        }
                        continue;
                    }
                    // They miss sometimes.
                    let miss = |shift: u32| ((luck >> shift) % 100) as f64 / 100.0 - 0.5;
                    let target = targets[player] + DVec3::new(miss(0), 1.2 + miss(7), miss(14));
                    let ahead = (target - from).normalize_or_zero();
                    match kind {
                        MonsterKind::Ghast => {
                            let mouth = position + DVec3::Y * 1.6 + ahead * 2.5;
                            let speed = (target - mouth).normalize_or_zero() * 14.0;
                            self.shoot(ShotKind::Fireball, mouth, speed, id);
                        }
                        MonsterKind::Wither => {
                            let mouth = position + DVec3::Y * 2.9 + ahead * 1.5;
                            let speed = (target - mouth).normalize_or_zero() * 16.0;
                            self.shoot(ShotKind::Skull, mouth, speed, id);
                        }
                        MonsterKind::Blaze => self.shoot(ShotKind::Ember, from, ahead * 18.0, id),
                        MonsterKind::Witch => {
                            let potion = self.pick_potion(position, player, luck >> 21);
                            let speed = aim(from, target, 15.0);
                            self.shoot(ShotKind::Splash(potion, world::PLAIN), from, speed, id);
                        }
                        _ => {
                            self.shoot(ShotKind::Arrow, from, aim(from, target, SPEED), id);
                            if let Some(arrow) = self.shots.last_mut() {
                                arrow.slows = kind == MonsterKind::Stray;
                            }
                        }
                    }
                }
                Deed::Explode { big } => {
                    let times = if big { 2 } else { 1 };
                    self.explode(position, EXPLOSION_RADIUS * times);
                }
                Deed::Wake => {
                    self.make_noise(Noise::Roar {}, position);
                    self.explode(position + DVec3::Y * 1.5, WAKING_RADIUS);
                }
                Deed::Smash => self.smash(position),
                Deed::Teleport => self.warp(id),
            }
        }
    }

    /// Into a few that are half as big.
    fn split_slime(&mut self, size: u8, position: DVec3) {
        if size < 2 {
            return;
        }
        for i in 0..2 + self.luck() % 3 {
            let side = DVec3::new((i % 2) as f64 - 0.5, 0.2, (i / 2) as f64 - 0.5);
            let id = self.new_id();
            let place = position + side * size as f64 * 0.25;
            self.monsters
                .push(Monster::new(id, MonsterKind::Slime(size / 2), place));
        }
    }

    /// In swamps, and deep under some places.
    fn has_slimes(&self, place: DVec3) -> bool {
        const DEEP: f64 = 40.0;
        let block = place.floor().as_ivec3();
        if place.y < DEEP {
            let column = world::split(block).0;
            let mixed = (column.x.wrapping_mul(0x1f12_3bb5) ^ column.z.wrapping_mul(0x5f35_6495))
                as u32
                ^ self.save.seed;
            return (mixed.wrapping_mul(0x9e37_79b9) >> 16).is_multiple_of(10);
        }
        self.generator.surface(block.x, block.z).biome == Biome::Swamp
    }

    /// Enough room for the biggest slimes.
    fn is_wide(&self, feet: DVec3) -> bool {
        let block = feet.floor().as_ivec3();
        (0..27)
            .map(|i| block + IVec3::new(i % 3 - 1, i / 9, i / 3 % 3 - 1))
            .all(|place| !self.world.is_solid(place))
    }

    /// Endermen hate being looked at.
    fn mind_stares(&mut self) {
        const FURTHEST: f64 = 40.0;
        let mut offended = Vec::new();
        for monster in &mut self.monsters {
            if monster.kind != MonsterKind::Enderman || monster.is_angry {
                continue;
            }
            let is_stared_at = self.players.iter().any(|player| {
                let line = monster.eyes() - player.eyes();
                let (direction, length) = (line.normalize_or_zero(), line.length());
                length < FURTHEST
                    && player.look().dot(direction) > 1.0 - 0.025 / length.max(0.1)
                    && self
                        .world
                        .trace(player.eyes(), direction, length, Block::is_opaque)
                        .is_none()
            });
            if is_stared_at {
                monster.is_angry = true;
                offended.push(monster.body.position);
            }
        }
        for position in offended {
            self.make_noise(Noise::Warp {}, position);
        }
    }

    /// Puts an enderman somewhere else, close by.
    fn warp(&mut self, id: u32) {
        const FURTHEST: f64 = 12.0;
        for _ in 0..8 {
            let luck = self.luck();
            let part = |shift: u32| ((luck >> shift) % 256) as f64 / 128.0 - 1.0;
            let Some(monster) = self.monsters.iter().find(|m| m.id == id) else {
                return;
            };
            let place = monster.body.position + DVec3::new(part(0), 0.0, part(8)) * FURTHEST;
            let Some(place) = self.floor_near(place).filter(|place| self.is_high(*place)) else {
                continue;
            };
            self.make_noise(Noise::Warp {}, place);
            if let Some(monster) = self.monsters.iter_mut().find(|m| m.id == id) {
                monster.body.position = place;
            }
            return;
        }
    }

    /// Enough room for an enderman.
    fn is_high(&self, feet: DVec3) -> bool {
        !self.world.is_solid(feet.floor().as_ivec3() + IVec3::Y * 2)
    }

    fn shoot(&mut self, kind: ShotKind, from: DVec3, velocity: DVec3, owner: u32) {
        const MAX_SHOTS: usize = 200;
        if self.shots.len() >= MAX_SHOTS {
            self.shots.remove(0);
        }
        let id = self.new_id();
        self.shots.push(Shot::new(id, kind, from, velocity, owner));
        self.make_noise(Noise::Shoot {}, from);
    }

    /// With what the player holds. `power` goes from 0 to 1.
    fn shoot_from_hand(&mut self, index: usize, power: f32) {
        const PEARL_SPEED: f64 = 30.0;
        const EYE_STEP: f64 = 12.0;
        let player = &mut self.players[index];
        let (id, eyes, look) = (player.id, player.eyes(), player.look());
        match player.in_hand() {
            Block::Bow => {
                let Some(slot) = player.pockets.find(Block::Arrow) else {
                    return;
                };
                let strength = player.held().level(Power::Strength);
                let is_endless = player.held().level(Power::Infinity) > 0;
                let punch = player.held().level(Power::Punch);
                let burns = player.held().level(Power::Flame) > 0;
                if !is_endless {
                    player.pockets.take_one(slot);
                }
                player.send_inventory();
                let speed = power.clamp(0.1, 1.0) as f64 * FULL_SPEED;
                self.shoot(ShotKind::Arrow, eyes, look * speed, id);
                if let Some(shot) = self.shots.last_mut() {
                    shot.is_free = !is_endless;
                    shot.strength = strength;
                    (shot.punch, shot.burns) = (punch, burns);
                }
                self.use_tool(index, 1);
            }
            Block::Crossbow => self.load_crossbow(index),
            Block::LoadedCrossbow => self.shoot_crossbow(index),
            Block::Trident => self.throw_trident(index, power),
            Block::FishingRod => self.fish(index),
            Block::EyeOfEnder if Realm::at(eyes.x as i32) == Realm::Overworld => {
                player.take_from_hand();
                let goal = Stronghold::closest(self.save.seed, eyes).center.as_dvec3();
                let line = (goal - eyes).with_y(0.0);
                // Down once we are above it.
                let step = match line.length() > EYE_STEP {
                    true => line.normalize_or_zero() * EYE_STEP + DVec3::Y * 6.0,
                    false => goal - eyes,
                };
                self.shoot(ShotKind::Eye, eyes, step / SECONDS_OF_EYE, id);
            }
            potion if potion.is_splash() => {
                let power = player.held().levels[0];
                player.take_from_hand();
                let speed = look * 14.0 + DVec3::Y * 3.0;
                self.shoot(ShotKind::Splash(potion, power), eyes, speed, id);
            }
            Block::FireworkRocket if player.gliding => {
                player.take_from_hand();
                self.make_noise(Noise::Shoot {}, eyes);
            }
            Block::Egg => {
                player.take_from_hand();
                self.make_noise(Noise::Shoot {}, eyes);
                self.shoot(ShotKind::Egg, eyes, look * PEARL_SPEED, id);
            }
            Block::Snowball => {
                player.take_from_hand();
                self.shoot(ShotKind::Snowball, eyes, look * PEARL_SPEED, id);
            }
            Block::EnderPearl => {
                player.take_from_hand();
                self.shoot(ShotKind::Pearl, eyes, look * PEARL_SPEED, id);
            }
            _ => {}
        }
    }

    fn move_shots(&mut self, seconds: f64) {
        if self.shots.is_empty() {
            return;
        }
        let players = self.players.iter().map(|p| (p.id, p.body));
        let monsters = self.monsters.iter().map(|m| (m.id, m.body));
        let animals = self.animals.iter().map(|a| (a.id, a.body));
        let crystals = self.crystals.iter().map(|c| (c.id, c.body()));
        let dragon = self.dragon.iter().map(|d| (d.id, d.body()));
        let bodies: Vec<_> = players
            .chain(monsters)
            .chain(animals)
            .chain(crystals)
            .chain(dragon)
            .collect();
        let mut kept = Vec::new();
        for mut shot in std::mem::take(&mut self.shots) {
            if shot.returns {
                kept.extend(self.bring_back(shot, seconds));
                continue;
            }
            self.guide(&mut shot, seconds);
            let end = shot.tick(&self.world, &bodies, seconds);
            match end {
                End::Gone if shot.kind == ShotKind::Eye => {
                    // Some break.
                    if self.luck().is_multiple_of(5) {
                        self.make_noise(Noise::Break {}, shot.position);
                    } else {
                        self.drop(Block::EyeOfEnder, 1, shot.position);
                    }
                }
                End::Gone => self.drop_shot(&mut shot),
                End::Wall
                    if shot.kind == ShotKind::Pearl
                        && let Some(gateway) =
                            self.touched_gateway(Body::new(shot.position, 0.3, 0.3))
                        && let Some(index) =
                            self.players.iter().position(|p| p.id == shot.owner) =>
                {
                    self.cross_gateway(index, gateway);
                }
                End::Hit(_) | End::Wall if shot.kind == ShotKind::Pearl => self.land_pearl(&shot),
                End::Hit(_) | End::Wall if shot.kind == ShotKind::Egg => {
                    if let End::Hit(id) = end {
                        self.rouse(shot.owner, id);
                        self.strike(id, 0, shot.position - shot.velocity);
                    }
                    self.hatch(shot.position - shot.velocity.normalize_or_zero() * 0.3);
                }
                End::Hit(_) | End::Wall if shot.kind == ShotKind::Snowball => {
                    if let End::Hit(id) = end {
                        let monster = self.monsters.iter().find(|m| m.id == id);
                        let is_blaze = monster.is_some_and(|m| m.kind == MonsterKind::Blaze);
                        let damage = if is_blaze { 3 } else { 0 };
                        self.rouse(shot.owner, id);
                        self.strike(id, damage, shot.position - shot.velocity);
                    }
                    self.make_noise(Noise::Thud {}, shot.position);
                }
                End::Hit(_) | End::Wall if let ShotKind::Splash(potion, power) = shot.kind => {
                    self.splash(shot.position, potion, power);
                }
                End::Hit(_) | End::Wall if shot.kind == ShotKind::Breath => {
                    self.add_cloud(shot.position);
                }
                End::Hit(_) | End::Wall if shot.kind == ShotKind::Fireball => {
                    if let End::Hit(id) = end {
                        self.strike(id, shot.damage(), shot.position - shot.velocity);
                    }
                    self.explode(shot.position, FIREBALL_RADIUS);
                }
                End::Hit(_) | End::Wall if shot.kind == ShotKind::Skull => {
                    if let End::Hit(id) = end
                        && id != shot.owner
                    {
                        self.strike(id, shot.damage(), shot.position - shot.velocity);
                        if let Some(index) = self.players.iter().position(|p| p.id == id) {
                            self.affect(index, Effect::Wither, world::PLAIN, 1.0);
                        }
                    }
                    self.explode(shot.position, SKULL_RADIUS);
                }
                End::Wall if shot.kind == ShotKind::Ember => {
                    let before = shot.position - shot.velocity.normalize_or_zero() * 0.1;
                    let place = before.floor().as_ivec3();
                    if self.world.block(place) == Block::Air
                        && self.world.block(place - IVec3::Y).is_opaque()
                    {
                        self.set_block(place, Block::Fire);
                    }
                }
                End::Wall if shot.kind == ShotKind::Bullet => {
                    self.make_noise(Noise::Thud {}, shot.position);
                }
                // Those who shoot don't hurt themselves.
                End::Hit(id) if shot.kind == ShotKind::Bullet && id == shot.owner => {}
                End::Hit(id) => {
                    if shot.kind == ShotKind::Bullet {
                        self.lift(id);
                    }
                    let monster = self.monsters.iter().find(|m| m.id == id);
                    if monster.is_some_and(|m| m.kind == MonsterKind::Enderman) {
                        // Too quick for arrows.
                        self.warp(id);
                        kept.push(shot);
                        continue;
                    }
                    if monster.is_some_and(Monster::stops_arrows) {
                        kept.extend(self.land_trident(shot, false));
                        continue;
                    }
                    let from = shot.position - shot.velocity;
                    let is_player = self.players.iter().any(|p| p.id == shot.owner);
                    let monster = self.monsters.iter_mut().find(|m| m.id == id && is_player);
                    if let Some(monster) = monster {
                        monster.hunter = monster.hunter.or(Some(0));
                    }
                    self.rouse(shot.owner, id);
                    let mut damage = shot.damage();
                    if shot.kind == ShotKind::Trident {
                        damage += self.pierce_wet(&shot, id);
                    }
                    let creeper = self.creeper_shot_by_skeleton(id, shot.owner);
                    self.strike(id, damage, from);
                    let is_dead = |m: &Monster| m.id == id && m.health() == 0;
                    if let Some(place) = creeper.filter(|_| self.monsters.iter().any(is_dead)) {
                        let disc = self.random_disc();
                        self.drop(disc, 1, place);
                    }
                    self.push_back(id, from, shot.punch);
                    if shot.burns {
                        self.ignite(id, SECONDS_OF_FIRE + 1.0);
                    }
                    let player = self.players.iter().position(|p| p.id == id);
                    if let Some(player) = player.filter(|_| shot.slows) {
                        self.affect(player, Effect::Slowness, world::PLAIN, 0.33);
                    }
                    let burns = shot.kind == ShotKind::Ember;
                    if let Some(player) = self.players.iter_mut().find(|p| p.id == id && burns) {
                        player.fire = player.fire.max(5.0);
                    }
                    if shot.pierces > 0 {
                        shot.pierces -= 1;
                        shot.passed = id;
                        kept.push(shot);
                    } else {
                        kept.extend(self.land_trident(shot, false));
                    }
                }
                End::Wall => {
                    self.make_noise(Noise::Thud {}, shot.position);
                    match shot.kind {
                        ShotKind::Trident => kept.extend(self.land_trident(shot, true)),
                        _ => kept.push(shot),
                    }
                }
                End::None if shot.is_stuck() && shot.is_free => {
                    if !self.take_back(&shot) {
                        kept.push(shot);
                    }
                }
                End::None => kept.push(shot),
            }
        }
        self.shots = kept;
    }

    /// Someone close takes the arrow out of the wall.
    fn take_back(&mut self, shot: &Shot) -> bool {
        let near = |player: &&mut Player| {
            let middle = player.body.position + DVec3::Y;
            middle.distance(shot.position) < PICKUP_DISTANCE
        };
        let Some(player) = self.players.iter_mut().find(near) else {
            return false;
        };
        let arrow = || Stack::new(Block::Arrow, 1);
        let thing = shot.thing.clone().unwrap_or_else(arrow);
        if player.pockets.give(thing).count > 0 {
            return false;
        }
        player.send_inventory();
        self.make_noise(Noise::Pickup {}, shot.position);
        true
    }

    /// An egg broke there.
    fn hatch(&mut self, place: DVec3) {
        const TRIES: u32 = 8;
        self.make_noise(Noise::Break {}, place);
        if self.luck().is_multiple_of(TRIES) {
            let id = self.new_id();
            let chick = Animal::new(id, AnimalKind::Chicken, place).when_young();
            self.animals.push(chick);
        }
    }

    /// Who threw it is there now, a bit hurt.
    fn land_pearl(&mut self, shot: &Shot) {
        const DAMAGE: u8 = 5;
        let Some(index) = self.players.iter().position(|p| p.id == shot.owner) else {
            return;
        };
        let place = shot.position - shot.velocity.normalize_or_zero() * 0.5;
        let feet = place.floor().as_ivec3();
        let has_room = !self.world.is_solid(feet) && !self.world.is_solid(feet + IVec3::Y);
        let place = if has_room {
            Some(place)
        } else {
            self.floor_near(place)
        };
        if let Some(place) = place {
            self.players[index].teleport(place);
            self.make_noise(Noise::Warp {}, place);
            self.hurt_player(index, DAMAGE, place);
        }
    }

    /// Returns how many blocks it changed.
    fn explode(&mut self, center: DVec3, reach: i32) -> usize {
        let mut changed = 0;
        self.make_noise(Noise::Explosion {}, center);
        let middle = center.floor().as_ivec3();
        for i in 0..(2 * reach + 1).pow(3) {
            let side = 2 * reach + 1;
            let offset = IVec3::new(i % side, i / side % side, i / side / side) - reach;
            let position = middle + offset;
            if offset.length_squared() <= reach * reach
                && position.y > 0
                && self.world.block(position).is_breakable()
            {
                changed += 1;
                match self.world.block(position) {
                    block if block.is_blast_proof() => changed -= 1,
                    // One after the other.
                    Block::Tnt => {
                        let fuse = 0.5 + (self.luck() % 10) as f64 * 0.1;
                        self.light(position, fuse);
                    }
                    _ => {
                        self.set_block(position, Block::Air);
                        self.drop_floating(position);
                    }
                }
            }
        }
        let power = 7.0 + 3.0 * reach as f64;
        let damage_at = |place: DVec3| (power - place.distance(center) * 3.0).max(0.0) as u8;
        // Withers would kill themselves.
        let monsters = self
            .monsters
            .iter()
            .filter(|m| m.kind != MonsterKind::Wither)
            .map(|m| (m.id, m.body.position));
        let animals = self.animals.iter().map(|a| (a.id, a.body.position));
        let hurt: Vec<(u32, u8)> = monsters
            .chain(animals)
            .map(|(id, place)| (id, damage_at(place)))
            .filter(|(_, damage)| *damage > 0)
            .collect();
        for (id, damage) in hurt {
            self.strike(id, damage, center);
        }
        for index in 0..self.players.len() {
            let damage = damage_at(self.players[index].body.position);
            if damage > 0 {
                self.hurt_player(index, damage, center);
            }
        }
        changed
    }

    /// Once in a while, somewhere around each player: in caves, or outside at night.
    fn spawn_monsters(&mut self, seconds: f64) {
        for index in 0..self.players.len() {
            let player = &mut self.players[index];
            player.until_monster -= seconds;
            if player.until_monster > 0.0 {
                continue;
            }
            player.until_monster = SECONDS_BETWEEN_SPAWNS;
            let position = player.body.position;
            let around = |m: &&Monster| m.body.position.distance(position) < NOISE_DISTANCE;
            if self.monsters.iter().filter(around).count() >= MAX_MONSTERS {
                continue;
            }
            // The numbers of entities follow each other: spread them.
            let id = self.new_id();
            let luck = id.wrapping_mul(0x9e37_79b9) >> 8;
            let angle = luck as f64 * 0.01;
            let distance = 16.0 + (luck % 16) as f64;
            let place = position + DVec3::new(angle.cos(), 0.0, angle.sin()) * distance;
            if Realm::at(place.x as i32) == Realm::Nether {
                self.spawn_in_nether(id, luck, place);
                continue;
            }
            if Realm::at(place.x as i32) == Realm::End {
                if let Some(place) = self.floor_near(place).filter(|place| self.is_high(*place)) {
                    self.monsters
                        .push(Monster::new(id, MonsterKind::Enderman, place));
                }
                continue;
            }
            if let Some(place) = self.floor_near(place).filter(|place| self.is_dark(*place)) {
                let kind = match luck % 20 {
                    0..8 if self.has_slimes(place) => MonsterKind::Slime(1 << (luck >> 5 & 1)),
                    8..12 if self.has_slimes(place) && self.is_wide(place) => MonsterKind::Slime(4),
                    0 if self.is_high(place) => MonsterKind::Enderman,
                    0..4 => MonsterKind::Creeper,
                    4..8 => MonsterKind::Spider,
                    // Mostly in swamps.
                    19 if self.has_slimes(place) => MonsterKind::Witch,
                    18 if (luck / 20).is_multiple_of(5) => MonsterKind::Witch,
                    8..13 => MonsterKind::Skeleton,
                    _ => MonsterKind::Zombie,
                };
                let block = place.floor().as_ivec3();
                let kind = match self.world.sees_sky(block) {
                    true => kind.at_home(self.generator.surface(block.x, block.z).biome),
                    false => kind,
                };
                let monster = Monster::new(id, kind, place).with_gear(self.luck());
                self.monsters.push(monster);
            }
        }
    }

    fn spawn_in_nether(&mut self, id: u32, luck: u32, place: DVec3) {
        if luck % 10 < 3 {
            // In the air, with enough room.
            let place = place + DVec3::Y * 6.0;
            let corner = place.floor().as_ivec3() - IVec3::new(2, 0, 2);
            let is_free = (0..5 * 5 * 5).all(|i| {
                let offset = IVec3::new(i % 5, i / 25, i / 5 % 5);
                self.world.block(corner + offset) == Block::Air
            });
            if is_free {
                self.monsters
                    .push(Monster::new(id, MonsterKind::Ghast, place));
            }
        } else if let Some(place) = self.floor_near(place) {
            let floor = (place - DVec3::Y * 0.5).floor().as_ivec3();
            let is_fortress = self.world.block(floor) == Block::NetherBrick;
            let kind = match is_fortress && luck % 10 < 8 {
                true => MonsterKind::WitherSkeleton,
                false => MonsterKind::Piglin,
            };
            self.monsters.push(Monster::new(id, kind, place));
        }
    }

    fn hurt_dragon(&mut self, damage: u8) {
        let Some(dragon) = self.dragon.as_mut().filter(|dragon| !dragon.is_dying()) else {
            return;
        };
        self.dragon_health = self.dragon_health.saturating_sub(damage);
        dragon.hurt(self.dragon_health);
        let position = dragon.position;
        self.make_noise(Noise::Hurt {}, position);
    }

    fn add_cloud(&mut self, position: DVec3) {
        let place = self.floor_near(position).unwrap_or(position);
        let id = self.new_id();
        self.clouds.push(Cloud {
            id,
            position: place,
            age: 0.0,
        });
    }

    /// The fight in the End. It waits when nobody is there.
    fn tick_dragon(&mut self, seconds: f64) {
        let there: Vec<usize> = (0..self.players.len())
            .filter(|index| self.players[*index].fights_dragon())
            .collect();
        self.show_bosses();
        if there.is_empty() {
            self.clouds.clear();
            if self.dragon_health > 0 {
                self.dragon = None;
            }
            return;
        }
        self.tick_clouds(&there, seconds);
        let exit = worldgen::exit(self.save.seed);
        let perch = exit.as_dvec3() + DVec3::new(0.5, 4.0, 0.5);
        self.open_gateways();
        if self.dragon_health == 0 && self.dragon.is_none() {
            if self.call_dragon(exit) {
                return;
            }
            return self.open_exit(exit);
        }
        if self.dragon.is_none() {
            let id = self.new_id();
            self.dragon = Some(Dragon::new(id, perch + DVec3::Y * 30.0));
            self.roar(&there);
        }
        let luck = self.luck();
        let targets: Vec<DVec3> = there
            .iter()
            .map(|index| self.players[*index].body.position)
            .collect();
        let Some(dragon) = &mut self.dragon else {
            return;
        };
        if self.dragon_health < MOST_HEALTH && dragon.heals(&self.crystals, seconds) {
            self.dragon_health += 1;
        }
        let act = dragon.tick(&targets, perch, luck, seconds);
        let (id, from, body) = (dragon.id, dragon.position, dragon.body());
        let can_hit = dragon.until_hit < 0.0 && !dragon.is_dying();
        if dragon.is_charging() {
            self.crush(&body);
        }
        match act {
            DragonAct::Nothing => {}
            DragonAct::Roar => self.roar(&there),
            DragonAct::Spit(target) => {
                let mouth = from + DVec3::Y * 2.0 + (target - from).normalize_or_zero() * 4.0;
                let speed = (target - mouth).normalize_or_zero() * 20.0;
                self.shoot(ShotKind::Breath, mouth, speed, id);
            }
            DragonAct::Breathe(place) => {
                self.make_noise(Noise::Hiss {}, place);
                self.add_cloud(place);
            }
            DragonAct::Boom(place) => self.make_noise(Noise::Explosion {}, place),
            DragonAct::Dead => {
                self.dragon = None;
                self.crystals.retain(|crystal| crystal.pillar.is_none());
                self.dragon_kills = self.dragon_kills.saturating_add(1);
                let is_first = self.dragon_kills == 1;
                let points = if is_first {
                    DRAGON_POINTS
                } else {
                    DRAGON_POINTS / 24
                };
                self.add_experience(points, perch);
                self.roar(&there);
                for player in &mut self.players {
                    player.tell("The ender dragon is dead! The way home is open");
                }
                self.open_exit(exit);
                self.save();
            }
        }
        // Its wings push everyone away.
        let is_touched = |place: DVec3| {
            let line = (place - body.position).abs();
            can_hit
                && line.x.max(line.z) < body.half_width + 1.0
                && (-2.0..body.height + 0.5).contains(&(place.y - body.position.y))
        };
        for (index, place) in there.into_iter().zip(targets) {
            if is_touched(place) {
                self.hurt_player(index, DRAGON_DAMAGE, from);
                if let Some(dragon) = &mut self.dragon {
                    dragon.until_hit = 1.0;
                }
            }
        }
    }

    /// Everyone in the End hears it, however far.
    fn roar(&mut self, there: &[usize]) {
        for index in there {
            let player = &mut self.players[*index];
            let position = player.eyes() + DVec3::Y * 8.0;
            let noise = Noise::Roar {};
            player.send(ToClient::Sound { noise, position });
        }
    }

    /// The dragon goes through anything that isn't from the End.
    fn crush(&mut self, body: &Body) {
        let low = (body.position - DVec3::new(body.half_width, 0.0, body.half_width)).floor();
        let size = IVec3::new(6, 4, 6);
        for i in 0..size.element_product() {
            let offset = IVec3::new(i % size.x, i / size.x / size.z, i / size.x % size.z);
            let place = low.as_ivec3() + offset;
            let block = self.world.block(place);
            if block.is_breakable() && block != Block::EndStone && !block.is_blast_proof() {
                self.break_block(place, &EMPTY);
            }
        }
    }

    fn tick_clouds(&mut self, there: &[usize], seconds: f64) {
        const DAMAGE: u8 = 3;
        let mut hurt = Vec::new();
        for cloud in &mut self.clouds {
            let before = cloud.age;
            cloud.age += seconds;
            // Once per second.
            if before as i32 != cloud.age as i32 {
                let holds = |index: &&usize| cloud.holds(self.players[**index].body.position);
                hurt.extend(there.iter().filter(holds).copied());
            }
        }
        self.clouds.retain(|cloud| cloud.age < Cloud::SECONDS);
        hurt.sort_unstable();
        hurt.dedup();
        for index in hurt {
            self.wound(index, DAMAGE);
        }
    }

    /// The way home, with the egg on top.
    fn open_exit(&mut self, exit: IVec3) {
        let is_ready = self.world.chunk(world::split(exit).0).is_some();
        let is_open = |place| self.world.block(place) == Block::EndPortal;
        if !is_ready || worldgen::exit_portal(exit).all(is_open) {
            return;
        }
        for place in worldgen::exit_portal(exit) {
            self.set_block(place, Block::EndPortal);
        }
        if self.dragon_kills <= 1 {
            self.set_block(exit + IVec3::Y * 4, Block::DragonEgg);
        }
    }

    /// Finds it only once.
    fn dungeon(&mut self, column: IVec2) -> Option<Dungeon> {
        let generator = &self.generator;
        let find = || generator.dungeon(column);
        *self.dungeons.entry(column).or_insert_with(find)
    }

    /// Finds it only once.
    fn mine(&mut self, column: IVec2) -> Option<&Mineshaft> {
        let generator = &self.generator;
        let find = || generator.mineshaft(column);
        let square = Mineshaft::square(column);
        self.mines.entry(square).or_insert_with(find).as_ref()
    }

    /// Cages that make monsters while someone is near.
    fn tick_spawners(&mut self, seconds: f64) {
        const NEAR: f64 = 16.0;
        const MOST: usize = 4;
        const PAUSE: f64 = 12.0;
        let columns: Vec<IVec2> = self
            .players
            .iter()
            .map(|p| column_of(p.body.position))
            .collect();
        let mut near: HashMap<IVec3, MonsterKind> = columns
            .iter()
            .flat_map(|column| self.generator.spawners(*column))
            .map(|place| (place, MonsterKind::Blaze))
            .collect();
        for column in columns {
            for side in columns_around(1) {
                if let Some(dungeon) = self.dungeon(column + side) {
                    let kind = match dungeon.luck % 4 {
                        0 | 1 => MonsterKind::Zombie,
                        2 => MonsterKind::Skeleton,
                        _ => MonsterKind::Spider,
                    };
                    near.insert(dungeon.spawner(), kind);
                }
                if let Some(mine) = self.mine(column + side) {
                    near.extend(
                        mine.spawners()
                            .map(|place| (place, MonsterKind::CaveSpider)),
                    );
                }
            }
        }
        for player in &self.players {
            let place = player.body.position;
            if Realm::at(place.x as i32) == Realm::Overworld {
                let stronghold = Stronghold::near(self.save.seed, column_of(place));
                near.insert(stronghold.spawner(), MonsterKind::Silverfish);
            }
        }
        for (position, kind) in near {
            let middle = position.as_dvec3() + 0.5;
            let is_close = |place: DVec3| place.distance(middle) < NEAR;
            let is_awake = self.world.block(position) == Block::Spawner
                && self.players.iter().any(|p| is_close(p.body.position));
            if !is_awake {
                continue;
            }
            let until = self.spawners.entry(position).or_insert(1.0);
            *until -= seconds;
            if *until > 0.0 {
                continue;
            }
            *until = PAUSE;
            let around = self
                .monsters
                .iter()
                .filter(|m| m.kind == kind && is_close(m.body.position))
                .count();
            for _ in around..MOST.min(around + 2) {
                let (id, luck) = (self.new_id(), self.luck());
                let offset = DVec3::new((luck % 7) as f64 - 3.0, 0.0, (luck / 7 % 7) as f64 - 3.0);
                // Torches stop the others.
                let place = self.floor_near(middle + offset).filter(|place| {
                    matches!(kind, MonsterKind::Blaze | MonsterKind::Silverfish)
                        || self.is_dark(*place)
                });
                if let Some(place) = place {
                    let monster = Monster::new(id, kind, place).with_gear(self.luck());
                    self.monsters.push(monster);
                }
            }
        }
    }

    /// A witch lives in each hut, and another one comes a while after its death.
    fn tick_huts(&mut self, seconds: f64) {
        const NEAR: f64 = 60.0;
        const PAUSE: f64 = 300.0;
        let places: Vec<DVec3> = self.players.iter().map(|p| p.body.position).collect();
        let mut columns = HashSet::new();
        for place in &places {
            let center = column_of(*place);
            columns.extend(columns_around(2).into_iter().map(|side| center + side));
        }
        let huts = columns.into_iter().filter_map(|c| self.generator.hut(c));
        for hut in huts.collect::<Vec<_>>() {
            let home = hut.center.as_dvec3() + DVec3::new(0.5, 1.0, 0.5);
            let is_near = places.iter().any(|place| place.distance(home) < NEAR);
            let is_witch = |m: &Monster| m.kind == MonsterKind::Witch;
            let mut witches = self.monsters.iter().filter(|m| is_witch(m));
            let has_one = witches.any(|m| m.body.position.distance(home) < NEAR);
            let until = self.spawners.entry(hut.center).or_insert(0.0);
            if has_one {
                *until = PAUSE;
                continue;
            }
            *until -= seconds;
            // Players may have built something else there.
            let is_free = self.world.block(hut.center).is_opaque()
                && !self.world.is_solid(hut.center + IVec3::Y);
            if *until <= 0.0 && is_near && is_free {
                let id = self.new_id();
                self.monsters
                    .push(Monster::new(id, MonsterKind::Witch, home));
            }
        }
    }

    /// Monsters stay away from the day and from torches.
    fn is_dark(&self, position: DVec3) -> bool {
        const NEAR: i32 = 8;
        let is_day = !world::is_night(self.time) && !self.weather.thunders;
        if is_day && self.world.sees_sky(position.floor().as_ivec3()) {
            return false;
        }
        let (center, side) = (position.floor().as_ivec3(), 2 * NEAR + 1);
        !(0..side.pow(3))
            .map(|i| IVec3::new(i % side, i / side % side, i / side / side) - NEAR)
            .any(|offset| self.world.block(center + offset).light() > 0)
    }

    /// Dry ground with enough room above, as close as possible in height.
    fn floor_near(&self, position: DVec3) -> Option<DVec3> {
        let block = position.floor().as_ivec3();
        let is_floor = |feet: &IVec3| {
            let is_free = |place| {
                let block = self.world.block(place);
                !block.is_solid() && !block.is_liquid()
            };
            self.world.block(feet - IVec3::Y).is_opaque()
                && is_free(*feet)
                && is_free(feet + IVec3::Y)
        };
        (0..20)
            .flat_map(|y| [y, -y])
            .map(|y| block + IVec3::Y * y)
            .find(is_floor)
            .map(|feet| feet.as_dvec3() + DVec3::new(0.5, 0.01, 0.5))
    }

    fn pass_time(&mut self, seconds: f64) {
        self.time = (self.time + seconds) % DAY_SECONDS;
        self.until_time -= seconds;
        if self.until_time <= 0.0 {
            self.until_time = SECONDS_BETWEEN_TIMES;
            for player in &mut self.players {
                player.send(ToClient::Time { seconds: self.time });
            }
        }
    }

    fn tell_biomes(&mut self) {
        for player in &mut self.players {
            let block = player.body.position.floor().as_ivec3();
            let biome = self.generator.surface(block.x, block.z).biome;
            if player.biome != Some(biome) {
                player.biome = Some(biome);
                player.send(ToClient::Biome {
                    number: biome as u8,
                });
            }
        }
    }

    pub fn tick(&mut self, seconds: f64) {
        while let Some((position, mut column)) = self.pool.finished() {
            self.generating.remove(&position);
            self.save.apply(position, &mut column);
            self.world.columns.insert(position, column);
            self.settle(position);
            self.wake_circuits(position);
            if let Some(atlas) = &mut self.atlas {
                atlas.touch(position);
            }
        }
        self.sleep();
        self.pass_time(seconds);
        self.tick_weather(seconds);
        for player in &mut self.players {
            player.tick(seconds);
        }
        self.items
            .retain_mut(|item| item.tick(&self.world, seconds));
        self.pick_up_items();
        self.tick_furnaces(seconds);
        self.tick_campfires(seconds);
        self.tick_hoppers(seconds);
        self.tick_filling();
        self.tick_beacons(seconds);
        self.tick_stands(seconds);
        self.move_monsters(seconds);
        self.move_shots(seconds);
        self.move_orbs(seconds);
        self.flow(seconds);
        self.tick_circuits(seconds);
        self.move_falling(seconds);
        self.endure(seconds);
        self.move_animals(seconds);
        self.move_boats(seconds);
        self.move_displays(seconds);
        self.move_bobbers(seconds);
        self.grow();
        self.tick_fires(seconds);
        self.drop_leaves(seconds);
        self.spawn_monsters(seconds);
        self.send_phantoms(seconds);
        self.fill_sea(seconds);
        self.tick_spawners(seconds);
        self.tick_huts(seconds);
        self.call_guards(seconds);
        self.cross_portals(seconds);
        self.tick_dragon(seconds);
        self.tell_biomes();
        self.send_entities();
        self.send_columns();
        self.unload_columns();
        self.remove_gone_players();

        if let Some(atlas) = &mut self.atlas {
            let players = self.players.iter();
            let players = players.map(|p| (p.name.as_str(), p.body.position));
            atlas.tick(&self.world, players, seconds);
        }
        if let Err(error) = self.save.flush() {
            log::error!("cannot save the world: {error}");
        }
        self.since_save += seconds;
        if self.since_save > SECONDS_BETWEEN_SAVES {
            self.save();
        }
    }

    fn pick_up_items(&mut self) {
        let mut taken = Vec::new();
        self.items.retain_mut(|item| {
            let is_close = |player: &&mut Player| {
                let feet = player.body.position;
                let height = (item.body.position.y - feet.y).clamp(0.0, player.body.height);
                let closest = feet + DVec3::Y * height;
                closest.distance(item.body.position) < PICKUP_DISTANCE
            };
            if !item.can_be_picked_up() {
                return true;
            }
            let before = item.stack.count;
            for player in self.players.iter_mut().filter(is_close) {
                let count = item.stack.count;
                item.stack = player.pockets.give(item.stack.clone());
                if item.stack.count < count {
                    player.send_inventory();
                }
            }
            if item.stack.count < before {
                taken.push(item.body.position);
            }
            item.stack.count > 0
        });
        for position in taken {
            self.make_noise(Noise::Pickup {}, position);
        }
    }

    fn send_entities(&mut self) {
        let all: Vec<_> = self
            .players
            .iter()
            .map(Player::entity)
            .chain(self.items.iter().map(Item::entity))
            .chain(self.monsters.iter().map(Monster::entity))
            .chain(self.shots.iter().map(Shot::entity))
            .chain(self.orbs.iter().map(Orb::entity))
            .chain(self.falling.iter().map(Falling::entity))
            .chain(
                self.animals
                    .iter()
                    .filter(|a| !a.is_inside)
                    .map(Animal::entity),
            )
            .chain(self.dragon.iter().map(Dragon::entity))
            .chain(self.crystals.iter().map(Crystal::entity))
            .chain(self.boats.iter().map(Boat::entity))
            .chain(self.displays.iter().map(Display::entity))
            .chain(self.meals())
            .chain(self.leads())
            .chain(self.bobbers.iter().map(Bobber::entity))
            .chain(self.clouds.iter().map(Cloud::entity))
            .collect();
        for player in &mut self.players {
            let position = player.body.position;
            let entities = all
                .iter()
                .filter(|entity| entity.id != player.id)
                .filter(|entity| entity.position.distance(position) < ENTITY_DISTANCE)
                .cloned()
                .collect();
            player.send(ToClient::Entities { entities });
        }
    }

    fn send_columns(&mut self) {
        let mut shown = Vec::new();
        for (index, player) in self.players.iter_mut().enumerate() {
            let center = column_of(player.body.position);
            let far: Vec<IVec2> = player
                .sent
                .extract_if(|position| !is_near(*position, center))
                .collect();
            for position in far {
                player.send(ToClient::Unload { position });
            }
            for offset in &self.offsets {
                let position = center + offset;
                if player.sent.contains(&position) {
                    continue;
                }
                if let Some(column) = self.world.columns.get(&position) {
                    if player.outbox.waiting() < MAX_WAITING_COLUMNS {
                        player.sent.insert(position);
                        player.send(ToClient::Column {
                            position,
                            column: column.clone(),
                        });
                        shown.push((index, position));
                    }
                } else if !self.pool.is_full() && self.generating.insert(position) {
                    let generator = self.generator;
                    self.pool
                        .run(move || (position, generator.column(position)));
                }
            }
        }
        for (index, column) in shown {
            self.show_signs(index, column);
        }
    }

    fn unload_columns(&mut self) {
        let centers: Vec<IVec2> = self
            .players
            .iter()
            .map(|player| column_of(player.body.position))
            .collect();
        self.world
            .columns
            .retain(|position, _| centers.iter().any(|center| is_near(*position, *center)));
        let columns = &self.world.columns;
        self.world
            .comparators
            .retain(|place, _| columns.contains_key(&world::split(*place).0.xz()));
    }

    fn remove_gone_players(&mut self) {
        for index in 0..self.players.len() {
            if self.players[index].gone {
                self.close_pockets(index);
                self.leave_boat(index);
            }
        }
        let gone: Vec<Player> = self.players.extract_if(.., |player| player.gone).collect();
        for player in &gone {
            self.tell_all(&format!("{} left", player.name));
            self.save_player(player);
        }
        if !gone.is_empty() {
            self.send_player_list();
        }
    }

    fn send_player_list(&mut self) {
        let names: Vec<String> = self.players.iter().map(|p| p.name.clone()).collect();
        for player in &mut self.players {
            player.send(ToClient::Players {
                names: names.clone(),
            });
        }
    }

    fn save_player(&self, player: &Player) {
        if let Err(error) = self.save.save_player(&player.name, &player.saved()) {
            log::error!("cannot save {}: {error}", player.name);
        }
    }

    pub fn save(&mut self) {
        self.since_save = 0.0;
        if let Some(atlas) = &mut self.atlas {
            atlas.order(&self.world);
        }
        self.players
            .iter()
            .for_each(|player| self.save_player(player));
        if let Err(error) = self.save.write_late() {
            log::error!("cannot save the circuits: {error}");
        }
        if let Err(error) = self.save.save_time(self.time) {
            log::error!("cannot save the time: {error}");
        }
        if let Err(error) = self.save.save_weather(self.weather) {
            log::error!("cannot save the weather: {error}");
        }
        if let Err(error) = self.save.save_animals(&self.herds, &self.animals) {
            log::error!("cannot save the animals: {error}");
        }
        if let Err(error) = self.save.save_chests(&self.chests) {
            log::error!("cannot save the chests: {error}");
        }
        if let Err(error) = self.save.save_boxes(&self.boxes) {
            log::error!("cannot save the boxes: {error}");
        }
        if let Err(error) = self.save.save_withers(self.withers()) {
            log::error!("cannot save the withers: {error}");
        }
        if let Err(error) = self.save.save_beacons(&self.beacons) {
            log::error!("cannot save the beacons: {error}");
        }
        if let Err(error) = self.save.save_signs(&self.signs) {
            log::error!("cannot save the signs: {error}");
        }
        if let Err(error) = self.save.save_chest_carts(&self.boats, &self.chests) {
            log::error!("cannot save what is in the minecarts: {error}");
        }
        if let Err(error) = self.save.save_displays(&self.displays) {
            log::error!("cannot save the frames and the stands: {error}");
        }
        if let Err(error) = self.save.save_boats(&self.boats) {
            log::error!("cannot save the boats: {error}");
        }
        let placed = self.crystals.iter().filter(|c| c.pillar.is_none());
        let fight = Fight {
            health: self.dragon_health,
            standing: self
                .crystals
                .iter()
                .filter_map(|c| c.pillar)
                .map(|pillar| 1 << pillar)
                .sum(),
            kills: self.dragon_kills,
            placed: placed.map(Crystal::ground).collect(),
            dead_guards: Vec::from_iter(self.dead_guards.iter().copied()),
        };
        if let Err(error) = self.save.save_dragon(&fight) {
            log::error!("cannot save the dragon: {error}");
        }
        if let Err(error) = self.save.save_portals(&self.portals) {
            log::error!("cannot save the portals: {error}");
        }
        if let Err(error) = self.save.save_stands(&self.stands) {
            log::error!("cannot save the brewing stands: {error}");
        }
        if let Err(error) = self.save.save_campfires(&campfires::write(&self.campfires)) {
            log::error!("cannot save the campfires: {error}");
        }
        if let Err(error) = self.save.save_furnaces(&self.furnaces) {
            log::error!("cannot save the furnaces: {error}");
        }
        if let Err(error) = self.save.flush() {
            log::error!("cannot save the world: {error}");
        }
    }
}

/// What can be in the chests of a fortress, a stronghold, a mine or a house. `luck` is any number.
fn treasure(chest: IVec3, is_in_dungeon: bool, landmark: Option<LandmarkKind>, luck: u32) -> Stack {
    use Block::*;
    let fortress = [
        (GoldIngot, 5),
        (GoldIngot, 5),
        (IronIngot, 6),
        (IronIngot, 6),
        (Diamond, 3),
        (Obsidian, 4),
        (FlintAndSteel, 1),
        (GoldChestplate, 1),
        (IronSword, 1),
        (EnderPearl, 2),
        (GoldNugget, 12),
        (NetherWart, 5),
    ];
    let stronghold = [
        (Bread, 4),
        (Bread, 4),
        (Coal, 9),
        (Arrow, 12),
        (IronIngot, 6),
        (IronIngot, 6),
        (GoldIngot, 4),
        (Diamond, 2),
        (GoldenApple, 1),
        (IronChestplate, 1),
        (IronPickaxe, 1),
        (EnderPearl, 3),
        (EnchantedBook, 1),
        (EnchantedBook, 1),
    ];
    let house = [
        (Bread, 3),
        (Bread, 3),
        (Wheat, 8),
        (Carrot, 6),
        (Coal, 5),
        (Seeds, 8),
        (Stick, 8),
        (Wool, 3),
        (Leather, 3),
        (IronIngot, 2),
        (Emerald, 2),
    ];
    let city = [
        (GoldIngot, 7),
        (IronIngot, 8),
        (Diamond, 6),
        (Diamond, 6),
        (Emerald, 6),
        (EnderPearl, 4),
        (FireworkRocket, 12),
        (FireworkRocket, 12),
        (DiamondSword, 1),
        (DiamondPickaxe, 1),
        (DiamondHelmet, 1),
        (DiamondBoots, 1),
    ];
    let dungeon = [
        (Bread, 2),
        (Wheat, 4),
        (Bucket, 1),
        (Redstone, 4),
        (Coal, 4),
        (Bone, 8),
        (Gunpowder, 8),
        (String, 8),
        (IronIngot, 4),
        (GoldIngot, 3),
        (MelonSeeds, 3),
        (PumpkinSeeds, 3),
        (Rail, 8),
        (Saddle, 1),
        (NameTag, 1),
        (IronHorseArmor, 1),
        (GoldHorseArmor, 1),
        (GoldenApple, 1),
        // Any of them.
        (DiscMeadow, 1),
        (EnchantedBook, 1),
    ];
    let pyramid = [
        (Bone, 6),
        (Bone, 6),
        (RottenFlesh, 7),
        (String, 8),
        (Gunpowder, 8),
        (SpiderEye, 3),
        (Sand, 8),
        (IronIngot, 5),
        (GoldIngot, 7),
        (GoldIngot, 7),
        (Emerald, 3),
        (Diamond, 3),
        (Saddle, 1),
        (GoldHorseArmor, 1),
        (DiamondHorseArmor, 1),
        (EnchantedBook, 1),
        (GoldenApple, 1),
    ];
    let igloo = [
        (Apple, 3),
        (Coal, 4),
        (Coal, 4),
        (GoldNugget, 3),
        (RottenFlesh, 3),
        (Wheat, 3),
        (StoneAxe, 1),
        (Emerald, 1),
        (GoldenApple, 1),
    ];
    let temple = [
        (Bone, 6),
        (Bone, 6),
        (RottenFlesh, 7),
        (RottenFlesh, 7),
        (IronIngot, 5),
        (GoldIngot, 7),
        (GoldIngot, 7),
        (Emerald, 3),
        (Diamond, 3),
        (Saddle, 1),
        (IronHorseArmor, 1),
        (GoldHorseArmor, 1),
        (DiamondHorseArmor, 1),
        (EnchantedBook, 1),
    ];
    let wreck = [
        (Wheat, 12),
        (Carrot, 8),
        (Gunpowder, 5),
        (Tnt, 2),
        (Map, 1),
        (Compass, 1),
        (Clock, 1),
        (Book, 5),
        (Feather, 5),
        (LeatherChestplate, 1),
        (IronNugget, 10),
        (IronIngot, 5),
        (GoldIngot, 5),
        (Lapis, 10),
        (Emerald, 5),
        (Diamond, 1),
        (EnchantedBook, 1),
    ];
    let all = match Realm::at(chest.x) {
        Realm::Nether => &fortress[..],
        Realm::End => &city,
        _ if let Some(kind) = landmark => match kind {
            LandmarkKind::Pyramid => &pyramid[..],
            LandmarkKind::Igloo => &igloo,
            LandmarkKind::Wreck => &wreck,
            LandmarkKind::Temple => &temple,
        },
        _ if is_in_dungeon => &dungeon,
        // Under the sea level.
        _ if chest.y < 60 => &stronghold,
        _ => &house,
    };
    let (block, most) = all[luck as usize % all.len()];
    let count = 1 + (luck >> 6) % most;
    let block = match block.disc() {
        Some(_) => world::DISCS[(luck >> 6) as usize % world::DISCS.len()][0],
        None => block,
    };
    let mut stack = Stack::new(block, count);
    if block == EnchantedBook {
        stack.levels = world::random_book(luck >> 6);
    }
    stack
}

fn column_of(position: DVec3) -> IVec2 {
    world::split(position.floor().as_ivec3()).0.xz()
}

/// A bit more than what we send, so that walking back and forth over a border
/// doesn't send the same columns again and again.
fn is_near(position: IVec2, center: IVec2) -> bool {
    (position - center).length_squared() <= (VIEW_COLUMNS + 3).pow(2)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use world::{Chunk, MORNING};

    #[test]
    fn zombies_burn_at_dawn_and_only_come_back_in_the_dark() {
        let folder = std::env::temp_dir().join(format!("ft_minecraft_dawn_{}", std::process::id()));
        let mut game = Game::new(Save::open(&folder, 1).unwrap());
        let mut column: Column = std::array::from_fn(|_| Arc::new(Chunk::filled(Block::Air)));
        column[0] = Arc::new(Chunk::filled(Block::Stone));
        game.world.columns.insert(IVec2::ZERO, column);
        let (outbox, _messages) = Outbox::for_tests();
        let saved = SavedPlayer {
            position: DVec3::new(1.5, 32.0, 1.5),
            health: MAX_HEALTH,
            inventory: Vec::new(),
            home: None,
            food: (MOST, RESERVE),
            experience: (0, 0),
            creative: false,
            effects: Effects::default(),
            awake: 0.0,
        };
        game.players
            .push(Player::new(1, "Steve".into(), outbox, saved));
        let place = DVec3::new(28.5, 32.0, 28.5);
        let zombie = || Monster::new(9, MonsterKind::Zombie, place);
        for (time, survivors, is_dark) in [(DAY_SECONDS * 0.75, 1, true), (MORNING, 0, false)] {
            game.time = time;
            game.monsters = vec![zombie()];
            assert_eq!(game.is_dark(place), is_dark);
            for _ in 0..15 * 20 {
                game.move_monsters(0.05);
            }
            assert_eq!(game.monsters.len(), survivors, "at {time}");
        }
        for i in 0..32 * 32 {
            let roof = IVec3::new(i % 32, 40, i / 32);
            game.world.set_block(roof, Block::Stone);
        }
        assert!(game.is_dark(place), "under a roof");
        game.world.set_block(IVec3::new(25, 32, 28), Block::Torch);
        assert!(!game.is_dark(place), "next to a torch");
        game.save();
        assert_eq!(game.save.load_time(), MORNING);
        drop(game);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn bows_need_arrows_and_pearls_carry_their_owner() {
        let folder = std::env::temp_dir().join(format!("ft_minecraft_bow_{}", std::process::id()));
        let mut game = Game::new(Save::open(&folder, 1).unwrap());
        let mut column: Column = std::array::from_fn(|_| Arc::new(Chunk::filled(Block::Air)));
        column[0] = Arc::new(Chunk::filled(Block::Stone));
        game.world.columns.insert(IVec2::ZERO, column);
        let (outbox, _messages) = Outbox::for_tests();
        let one = |block| Stack::new(block, 1);
        let start = DVec3::new(4.5, 32.0, 16.5);
        let saved = SavedPlayer {
            position: start,
            health: MAX_HEALTH,
            inventory: [Block::Bow, Block::EnderPearl, Block::Arrow]
                .map(one)
                .into(),
            home: None,
            food: (MOST, RESERVE),
            experience: (0, 0),
            creative: false,
            effects: Effects::default(),
            awake: 0.0,
        };
        game.players
            .push(Player::new(1, "Steve".into(), outbox, saved));
        // Toward +x.
        game.players[0].yaw = std::f32::consts::FRAC_PI_2;
        // Down to where the pig is.
        game.players[0].pitch = -0.1;
        let pig = Animal::new(7, AnimalKind::Pig, DVec3::new(14.5, 32.0, 16.5));
        let health = pig.health;
        game.animals.push(pig);
        for _ in 0..2 {
            game.act(0, ToServer::Shoot { power: 1.0 });
        }
        assert_eq!(game.shots.len(), 1, "only one arrow");
        for _ in 0..20 {
            game.move_shots(0.05);
        }
        assert!(game.shots.is_empty());
        assert!(game.animals[0].health < health);
        game.animals.clear();
        game.players[0].pitch = 0.0;
        game.act(0, ToServer::Hold { slot: 1 });
        game.act(0, ToServer::Shoot { power: 1.0 });
        for _ in 0..40 {
            game.move_shots(0.05);
        }
        let player = &game.players[0];
        assert!(player.body.position.x > start.x + 8.0);
        assert_eq!(player.health, MAX_HEALTH - 5);
        drop(game);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_bucket_carries_water_that_flows_and_sand_falls() {
        let folder = std::env::temp_dir().join(format!("ft_minecraft_flow_{}", std::process::id()));
        let mut game = Game::new(Save::open(&folder, 1).unwrap());
        let mut column: Column = std::array::from_fn(|_| Arc::new(Chunk::filled(Block::Air)));
        column[0] = Arc::new(Chunk::filled(Block::Stone));
        game.world.columns.insert(IVec2::ZERO, column);
        let (outbox, _messages) = Outbox::for_tests();
        let one = |block| Stack::new(block, 1);
        let saved = SavedPlayer {
            position: DVec3::new(4.5, 32.0, 4.5),
            health: MAX_HEALTH,
            inventory: [Block::WaterBucket, Block::FlintAndSteel].map(one).into(),
            home: None,
            food: (MOST, RESERVE),
            experience: (0, 0),
            creative: false,
            effects: Effects::default(),
            awake: 0.0,
        };
        game.players
            .push(Player::new(1, "Steve".into(), outbox, saved));
        let source = IVec3::new(7, 32, 4);
        let wait = |game: &mut Game, seconds: f64| {
            for _ in 0..(seconds * 20.0) as u32 {
                game.flow(0.05);
                game.move_falling(0.05);
                game.endure(0.05);
            }
        };
        let seed = source + IVec3::Z * 2;
        game.set_block(seed, Block::TallGrass);
        game.place(0, source, 0, source - IVec3::Y, false);
        assert_eq!(game.players[0].in_hand(), Block::Bucket);
        wait(&mut game, 3.0);
        assert!(game.world.block(seed).is_water(), "grass is washed away");
        assert!(game.world.block(source + IVec3::X * 7).is_water());
        // It falls through water.
        game.set_block(source + IVec3::Y * 6, Block::Gravel);
        wait(&mut game, 4.0);
        assert_eq!(game.world.block(source), Block::Gravel);
        assert!(game.falling.is_empty());
        assert_eq!(game.players[0].in_hand(), Block::Bucket);
        game.set_block(source, Block::Water);
        game.act(0, ToServer::UseOn { block: source });
        assert_eq!(game.players[0].in_hand(), Block::WaterBucket);
        wait(&mut game, 5.0);
        assert!(!game.world.block(source + IVec3::X * 3).is_liquid(), "dry");
        assert!(game.stirred.is_empty());

        // Powder hardens in it.
        for (at, block) in [
            (source, Block::Water),
            (source + IVec3::Y * 6, Block::RedConcretePowder),
        ] {
            game.set_block(at, block);
        }
        wait(&mut game, 4.0);
        assert_eq!(game.world.block(source), Block::RedConcrete);
        game.set_block(source, Block::Air);
        wait(&mut game, 5.0);

        // Lava burns, and TNT digs.
        game.set_block(IVec3::new(4, 32, 4), Block::Lava);
        game.set_block(IVec3::new(4, 33, 4), Block::Lava);
        wait(&mut game, 1.2);
        assert!(game.players[0].health <= MAX_HEALTH - 8);
        assert!(game.players[0].entity().burning);
        let tnt = IVec3::new(5, 32, 8);
        game.set_block(tnt, Block::Tnt);
        game.act(0, ToServer::Hold { slot: 1 });
        game.act(0, ToServer::UseOn { block: tnt });
        wait(&mut game, SECONDS_OF_FUSE + 0.2);
        assert_eq!(game.world.block(tnt - IVec3::Y), Block::Air);
        drop(game);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_portal_leads_to_the_nether_and_back() {
        let folder =
            std::env::temp_dir().join(format!("ft_minecraft_portal_{}", std::process::id()));
        let mut game = Game::new(Save::open(&folder, 1).unwrap());
        let (outbox, _messages) = Outbox::for_tests();
        let one = |block| Stack::new(block, 1);
        let home = game.spawn;
        let saved = SavedPlayer {
            position: home,
            health: MAX_HEALTH,
            inventory: vec![one(Block::FlintAndSteel)],
            home: None,
            food: (MOST, RESERVE),
            experience: (0, 0),
            creative: false,
            effects: Effects::default(),
            awake: 0.0,
        };
        game.players
            .push(Player::new(1, "Steve".into(), outbox, saved));
        // Only the columns around the player, or this would take long.
        let load = |game: &mut Game| {
            let center = column_of(game.players[0].body.position);
            for side in columns_around(1) {
                let generator = &game.generator;
                let columns = &mut game.world.columns;
                columns
                    .entry(center + side)
                    .or_insert_with(|| generator.column(center + side));
            }
        };
        load(&mut game);
        let corner = home.floor().as_ivec3() + IVec3::new(0, 3, 2);
        for (place, block) in world::portal_blocks(corner) {
            let is_frame = block == Block::Obsidian;
            game.set_block(place, if is_frame { block } else { Block::Air });
        }
        game.place(0, corner, 0, corner - IVec3::Y, false);
        assert_eq!(game.world.block(corner + IVec3::Y), Block::Portal);
        assert_eq!(game.players[0].in_hand(), Block::FlintAndSteel);

        let cross = |game: &mut Game| {
            for _ in 0..3 * 20 + 2 {
                if game.players[0].travel.is_none() {
                    game.cross_portals(0.05);
                }
            }
            assert!(game.players[0].travel.is_some());
            load(game);
            game.cross_portals(0.05);
            assert!(game.players[0].travel.is_none());
            let place = game.players[0].body.position.floor().as_ivec3();
            assert!(game.world.block(place).is_portal());
            // Not again right away.
            for _ in 0..5 * 20 {
                game.cross_portals(0.05);
            }
            assert!(game.players[0].travel.is_none());
            Realm::at(place.x)
        };
        game.players[0].body.position = corner.as_dvec3() + DVec3::new(0.5, 0.0, 0.5);
        assert_eq!(cross(&mut game), Realm::Nether);
        assert_eq!(game.portals.len(), 2);
        game.flow(1.0);
        let there = game.players[0].body.position;
        assert!(game.world.block(there.floor().as_ivec3()).is_portal());
        game.players[0].in_portal = 0.0;
        assert_eq!(cross(&mut game), Realm::Overworld);
        assert_eq!(game.portals.len(), 2, "back to the same one");
        assert!(game.players[0].body.position.distance(corner.as_dvec3()) < 2.0);
        game.set_block(corner - IVec3::X, Block::Air);
        for _ in 0..30 {
            game.flow(0.05);
        }
        assert_eq!(game.world.block(corner), Block::Air);
        assert_eq!(game.portals.len(), 1);
        drop(game);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn eyes_open_the_way_to_the_end() {
        let folder = std::env::temp_dir().join(format!("ft_minecraft_end_{}", std::process::id()));
        let mut game = Game::new(Save::open(&folder, 1).unwrap());
        let (outbox, _messages) = Outbox::for_tests();
        let stronghold = Stronghold::closest(game.save.seed, game.spawn);
        let middle = stronghold.center + IVec3::Y;
        let saved = SavedPlayer {
            position: game.spawn,
            health: MAX_HEALTH,
            inventory: vec![Stack::new(Block::EyeOfEnder, 13)],
            home: None,
            food: (MOST, RESERVE),
            experience: (0, 0),
            creative: false,
            effects: Effects::default(),
            awake: 0.0,
        };
        game.players
            .push(Player::new(1, "Steve".into(), outbox, saved));
        let load = |game: &mut Game| {
            let center = column_of(game.players[0].body.position);
            for side in columns_around(1) {
                let column = game.generator.column(center + side);
                game.world.columns.insert(center + side, column);
            }
        };
        // The eye flies toward it, then falls or breaks.
        load(&mut game);
        let away = |place: DVec3| (place - middle.as_dvec3()).with_y(0.0).length();
        game.shoot_from_hand(0, 1.0);
        for _ in 0..2 * 20 {
            game.move_shots(0.05);
        }
        assert!(away(game.shots[0].position) < away(game.spawn) - 10.0);
        for _ in 0..2 * 20 {
            game.move_shots(0.05);
        }
        assert!(game.shots.is_empty());

        let feet = middle.as_dvec3() + DVec3::new(0.5, 0.5, 0.5);
        game.players[0].body.position = feet;
        load(&mut game);
        assert_eq!(game.world.block(middle), Block::Air);
        for frame in stronghold.frames() {
            game.use_on(0, frame);
        }
        assert_eq!(game.world.block(middle), Block::EndPortal);
        game.cross_portals(0.05);
        assert_eq!(game.players[0].travel, Some(ARRIVAL));
        load(&mut game);
        game.cross_portals(0.05);
        assert_eq!(game.players[0].travel, None);
        let position = game.players[0].body.position;
        assert_eq!(Realm::at(position.x as i32), Realm::End);
        let floor = position.floor().as_ivec3() - IVec3::Y;
        assert_eq!(game.world.block(floor), Block::Obsidian);

        // Falling into the void is deadly.
        game.players[0].body.position.y = Realm::VOID - 1.0;
        game.endure(0.05);
        assert_eq!(game.players[0].body.position, game.spawn);
        drop(game);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn the_dragon_can_be_beaten() {
        let folder =
            std::env::temp_dir().join(format!("ft_minecraft_dragon_{}", std::process::id()));
        let mut game = Game::new(Save::open(&folder, 1).unwrap());
        let (outbox, _messages) = Outbox::for_tests();
        let exit = worldgen::exit(1);
        let position = exit.as_dvec3() + DVec3::new(10.5, 0.0, 0.5);
        let saved = SavedPlayer {
            position,
            health: MAX_HEALTH,
            inventory: vec![Stack::new(Block::Bow, 1)],
            home: None,
            food: (MOST, RESERVE),
            experience: (0, 0),
            creative: false,
            effects: Effects::default(),
            awake: 0.0,
        };
        game.players
            .push(Player::new(1, "Steve".into(), outbox, saved));
        for side in columns_around(2) {
            let column = column_of(position) + side;
            let blocks = game.generator.column(column);
            game.world.columns.insert(column, blocks);
        }
        game.tick_dragon(0.05);
        let dragon = game.dragon.as_ref().unwrap().id;
        assert_eq!(game.players[0].shown_boss, (255, false));
        assert_eq!(game.crystals.len(), 10);

        // An arrow breaks a crystal, and hurts the dragon above it.
        let crystal = game.crystals[0].position;
        game.dragon.as_mut().unwrap().position = crystal + DVec3::Y * 12.0;
        let from = crystal + DVec3::new(-8.0, 1.0, 0.0);
        game.shoot(ShotKind::Arrow, from, DVec3::X * 50.0, 1);
        for _ in 0..10 {
            game.move_shots(0.05);
        }
        assert_eq!(game.crystals.len(), 9);
        assert_eq!(game.dragon_health, MOST_HEALTH - CRYSTAL_DAMAGE);
        for _ in 0..20 {
            game.tick_dragon(0.05);
        }
        assert!(
            game.dragon_health > MOST_HEALTH - CRYSTAL_DAMAGE,
            "no healing"
        );
        // It is remembered.
        game.save();
        let fight = game.save.load_dragon().unwrap();
        assert_eq!(
            (fight.health, fight.standing.count_ones()),
            (game.dragon_health, 9)
        );

        game.players[0].body.position = position;
        game.strike(dragon, 150, position);
        game.strike(dragon, 150, position);
        assert_eq!(game.dragon_health, 0);
        let portal = worldgen::exit_portal(exit).next().unwrap();
        assert_eq!(game.world.block(portal), Block::Air);
        for _ in 0..7 * 20 {
            game.tick_dragon(0.05);
        }
        assert!(game.dragon.is_none());
        assert_eq!(game.players[0].shown_boss, (0, false));
        assert_eq!(game.world.block(portal), Block::EndPortal);
        assert_eq!(game.world.block(exit + IVec3::Y * 4), Block::DragonEgg);
        game.players[0].body.position = portal.as_dvec3() + DVec3::new(0.5, 0.2, 0.5);
        game.cross_portals(0.05);
        assert_eq!(game.players[0].body.position, game.spawn);

        // A pearl in the gateway leads to the outer islands.
        let load = |game: &mut Game, place: IVec3| {
            for side in columns_around(2) {
                let column = world::split(place).0.xz() + side;
                if !game.world.columns.contains_key(&column) {
                    let blocks = game.generator.column(column);
                    game.world.columns.insert(column, blocks);
                }
            }
        };
        let gateway = worldgen::gateway(0);
        load(&mut game, gateway);
        game.players[0].body.position = position;
        game.tick_dragon(0.05);
        assert_eq!(game.world.block(gateway), Block::EndGateway);
        let from = gateway.as_dvec3() + DVec3::new(-5.0, 0.6, 0.5);
        game.shoot(ShotKind::Pearl, from, DVec3::X * 30.0, 1);
        for _ in 0..10 {
            game.move_shots(0.05);
        }
        let (landing, back) = worldgen::landing(1, 0);
        assert_eq!(game.players[0].travel, Some(landing));
        load(&mut game, landing);
        game.cross_portals(0.05);
        let there = game.players[0].body.position;
        assert_eq!(there.floor().as_ivec3(), landing);
        game.cross_portals(0.05);
        assert_eq!(game.players[0].body.position, there, "sent back at once");
        game.players[0].body.position = back.as_dvec3() + DVec3::new(-0.35, 0.0, 0.5);
        game.cross_portals(0.05);
        assert_eq!(game.players[0].travel, Some(ARRIVAL));
        game.players[0].travel = None;

        // Fruits lead somewhere close.
        game.players[0].body.position = there;
        game.jump_around(0);
        let jump = game.players[0].body.position - there;
        assert!(jump != DVec3::ZERO && jump.with_y(0.0).length() < 13.0);

        // Four crystals bring it back, and it leaves no second egg.
        game.players[0].body.position = position;
        game.set_block(exit + IVec3::Y * 4, Block::Air);
        for (i, side) in FACINGS.into_iter().enumerate() {
            game.tick_dragon(0.05);
            assert_eq!((game.dragon.is_none(), game.crystals.len()), (true, i));
            assert!(game.put_crystal(exit + side * 3) && !game.put_crystal(exit + side * 3));
        }
        game.save();
        assert_eq!(game.save.load_dragon().unwrap().placed.len(), 4);
        game.tick_dragon(0.05);
        game.tick_dragon(0.05);
        assert_eq!(game.crystals.len(), 10);
        assert_eq!(game.dragon_health, MOST_HEALTH);
        assert_eq!(game.world.block(portal), Block::Air);
        let dragon = game.dragon.as_ref().unwrap().id;
        game.strike(dragon, 200, position);
        for _ in 0..7 * 20 {
            game.tick_dragon(0.05);
        }
        assert_eq!((game.dragon_kills, game.dragon.is_none()), (2, true));
        assert_eq!(game.world.block(portal), Block::EndPortal);
        assert_eq!(game.world.block(exit + IVec3::Y * 4), Block::Air);
        drop(game);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn villagers_trade_until_they_are_tired() {
        let folder =
            std::env::temp_dir().join(format!("ft_minecraft_trade_{}", std::process::id()));
        let mut game = Game::new(Save::open(&folder, 1).unwrap());
        let (outbox, _messages) = Outbox::for_tests();
        let place = DVec3::new(4.5, 80.0, 4.5);
        let stack = |block, count| Stack::new(block, count);
        let saved = SavedPlayer {
            position: place,
            health: MAX_HEALTH,
            // One trade needs both.
            inventory: vec![stack(Block::Wheat, 15), stack(Block::Wheat, 45)],
            home: None,
            food: (MOST, RESERVE),
            experience: (0, 0),
            creative: false,
            effects: Effects::default(),
            awake: 0.0,
        };
        game.players
            .push(Player::new(1, "Steve".into(), outbox, saved));
        let farmer = AnimalKind::with_job(0);
        assert_eq!(farmer, AnimalKind::Farmer);
        game.animals.push(Animal::new(50, farmer, place + DVec3::X));
        let count = |game: &Game, block| -> u32 {
            let stacks = game.players[0].pockets.saved();
            let same = stacks.iter().filter(|stack| stack.block == block);
            same.map(|stack| stack.count).sum()
        };
        game.act(0, ToServer::Trade { offer: 0 });
        assert_eq!(count(&game, Block::Emerald), 0, "without talking first");
        game.act(0, ToServer::Use { target: 50 });
        for left in [40, 20, 0, 0] {
            game.act(0, ToServer::Trade { offer: 0 });
            assert_eq!(count(&game, Block::Wheat), left);
        }
        assert_eq!(count(&game, Block::Emerald), 3);
        game.act(0, ToServer::Trade { offer: 2 });
        assert_eq!(count(&game, Block::Bread), 6);
        assert_eq!(count(&game, Block::Emerald), 2);
        game.players[0].pockets.give(stack(Block::Emerald, 60));
        for _ in 0..20 {
            game.act(0, ToServer::Trade { offer: 2 });
        }
        assert_eq!(count(&game, Block::Bread), 6 * 12);
        game.act(0, ToServer::Trade { offer: 200 });
        // They are saved with their home.
        game.save();
        let (_, animals) = game.save.load_animals(1);
        assert_eq!(animals[0].kind, farmer);
        assert_eq!(animals[0].home, place + DVec3::X);
        drop(game);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn anvils_fall_on_heads_and_wear_out() {
        let folder =
            std::env::temp_dir().join(format!("ft_minecraft_anvil_{}", std::process::id()));
        let mut game = Game::new(Save::open(&folder, 1).unwrap());
        let mut column: Column = std::array::from_fn(|_| Arc::new(Chunk::filled(Block::Air)));
        column[0] = Arc::new(Chunk::filled(Block::Stone));
        game.world.columns.insert(IVec2::ZERO, column);
        let floor = IVec3::new(5, 32, 5);
        let place = floor.as_dvec3() + DVec3::new(0.5, 0.0, 0.5);
        for (id, x) in [(900, 0.0), (901, 3.0)] {
            let place = place + DVec3::X * x;
            game.monsters
                .push(Monster::new(id, MonsterKind::Zombie, place));
        }
        game.set_block(floor + IVec3::Y * 6, Block::AnvilEast);
        for _ in 0..60 {
            game.flow(0.05);
            game.move_falling(0.05);
        }
        let landed = game.world.block(floor);
        assert!(landed.is_anvil() && landed.facing() == IVec3::X);
        assert_eq!(game.monsters[0].health(), 20 - 2 * 5);
        assert_eq!(game.monsters[1].health(), 20);

        let uses = (1..500).find(|_| {
            game.use_anvil(floor);
            game.world.block(floor) == Block::Air
        });
        assert!((3..100).contains(&uses.unwrap()), "{uses:?}");
        drop(game);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn silverfish_come_out_of_bricks_and_call_others() {
        let folder =
            std::env::temp_dir().join(format!("ft_minecraft_silverfish_{}", std::process::id()));
        let mut game = Game::new(Save::open(&folder, 1).unwrap());
        let mut column: Column = std::array::from_fn(|_| Arc::new(Chunk::filled(Block::Air)));
        column[0] = Arc::new(Chunk::filled(Block::Stone));
        game.world.columns.insert(IVec2::ZERO, column);
        let bricks = [3, 5, 7, 30].map(|x| IVec3::new(x, 32, 5));
        for place in bricks {
            game.set_block(place, Block::InfestedStoneBrick);
        }
        let left = |game: &Game| {
            let is_there = |place: &&IVec3| game.world.block(**place) != Block::Air;
            bricks.iter().filter(is_there).count()
        };
        game.break_block(bricks[0], &EMPTY);
        assert!(game.items.is_empty());
        assert_eq!((game.monsters.len(), left(&game)), (1, 3));
        let (id, place) = (game.monsters[0].id, game.monsters[0].body.position);
        assert!(game.monsters[0].kind == MonsterKind::Silverfish);
        game.strike(id, 1, place + DVec3::X);
        assert_eq!((game.monsters.len(), left(&game)), (3, 1), "one is too far");
        drop(game);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn saplings_become_trees_and_leaves_fall_without_a_trunk() {
        let folder =
            std::env::temp_dir().join(format!("ft_minecraft_trees_{}", std::process::id()));
        let mut game = Game::new(Save::open(&folder, 1).unwrap());
        let mut column: Column = std::array::from_fn(|_| Arc::new(Chunk::filled(Block::Air)));
        column[0] = Arc::new(Chunk::filled(Block::Dirt));
        game.world.columns.insert(IVec2::ZERO, column);
        let place = IVec3::new(16, 32, 16);
        let count = |game: &Game, wanted: fn(Block) -> bool| {
            let all = (0..32 * 32 * 60).map(|i| IVec3::new(i % 32, 32 + i / 1024, i / 32 % 32));
            all.filter(|place| wanted(game.world.block(*place))).count()
        };
        for sapling in [
            Block::OakSapling,
            Block::JungleSapling,
            Block::SequoiaSapling,
            Block::AcaciaSapling,
        ] {
            game.set_block(place, sapling);
            // Under a roof there is no room.
            game.set_block(place + IVec3::Y * 2, Block::Glass);
            assert!(!game.grow_tree(place));
            game.set_block(place + IVec3::Y * 2, Block::Air);
            assert!(game.grow_tree(place), "{sapling:?}");
            let leaves = count(&game, Block::is_leaves);
            assert!(count(&game, Block::is_log) > 3 && leaves > 20);
            // From the bottom: what is left still holds the leaves.
            game.break_block(place, &EMPTY);
            game.drop_leaves(20.0);
            for i in 0..32 * 32 * 60 {
                let log = IVec3::new(i % 32, 32 + i / 1024, i / 32 % 32);
                if game.world.block(log).is_log() {
                    game.break_block(log, &EMPTY);
                }
            }
            game.drop_leaves(20.0);
            let left = count(&game, Block::is_leaves);
            assert!(left * 10 <= leaves, "{sapling:?}: {left} of {leaves} left");
            for i in 0..32 * 32 * 60 {
                let place = IVec3::new(i % 32, 32 + i / 1024, i / 32 % 32);
                game.world.set_block(place, Block::Air);
            }
        }
        drop(game);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn redstone_opens_doors_pushes_and_explodes() {
        let folder =
            std::env::temp_dir().join(format!("ft_minecraft_redstone_{}", std::process::id()));
        let mut game = Game::new(Save::open(&folder, 1).unwrap());
        let mut column: Column = std::array::from_fn(|_| Arc::new(Chunk::filled(Block::Air)));
        column[0] = Arc::new(Chunk::filled(Block::Stone));
        game.world.columns.insert(IVec2::ZERO, column);
        let at = |x, z| IVec3::new(x, 32, z);
        let wait = |game: &mut Game, seconds: f64| {
            for _ in 0..(seconds * 20.0).round() as u32 {
                game.tick_circuits(0.05);
            }
        };
        // A lever, dust, then a door and a piston that pushes a flower's ground.
        game.set_block(at(5, 5), Block::Lever);
        for x in 6..9 {
            game.set_block(at(x, 5), Block::Redstone);
        }
        let door = at(9, 5);
        game.set_block(door, Block::ClosedDoor);
        game.set_block(door + IVec3::Y, Block::ClosedDoorTop);
        game.set_block(at(7, 4), Block::Redstone);
        let piston = at(7, 3);
        game.set_block(piston, Block::Piston.facing_to(IVec3::NEG_Z));
        game.set_block(at(7, 2), Block::Dirt);
        game.set_block(at(7, 2) + IVec3::Y, Block::RedFlower);
        game.set_block(at(7, 1), Block::StonePressurePlate);
        let (outbox, _messages) = Outbox::for_tests();
        let saved = SavedPlayer {
            position: at(7, 1).as_dvec3() + DVec3::new(0.5, 0.0, 0.5),
            health: MAX_HEALTH,
            inventory: Vec::new(),
            home: None,
            food: (MOST, RESERVE),
            experience: (0, 0),
            creative: false,
            effects: Effects::default(),
            awake: 0.0,
        };
        game.players
            .push(Player::new(1, "Alex".into(), outbox, saved));
        wait(&mut game, 0.5);
        assert_eq!(game.world.block(at(7, 1)), Block::OnStonePressurePlate);
        assert!(!game.world.block(door).is_open_door());
        game.switch(at(5, 5));
        wait(&mut game, 0.5);
        assert!(game.world.block(door).is_open_door());
        assert_eq!(game.world.block(at(7, 1)), Block::Dirt);
        assert!(game.world.block(at(7, 2)).is_piston_head());
        assert_eq!(game.world.block(at(7, 2) + IVec3::Y), Block::Air);
        assert_eq!(game.players[0].body.position.z, 0.5, "pushed");
        assert_eq!(game.items.len(), 2, "the flower and the plate");
        // By hand, a door stays as it is.
        game.switch(at(5, 5));
        wait(&mut game, 0.5);
        assert!(!game.world.block(door).is_open_door());
        assert_eq!(game.world.block(at(7, 2)), Block::Air);
        game.toggle_door(door);
        wait(&mut game, 0.5);
        assert!(game.world.block(door).is_open_door());
        // A sticky one takes back what it pushed.
        let sticky = at(20, 5);
        game.set_block(sticky, Block::StickyPiston.facing_to(IVec3::X));
        game.set_block(sticky + IVec3::X, Block::Sand);
        game.set_block(sticky - IVec3::X, Block::OnLever);
        wait(&mut game, 0.5);
        assert_eq!(game.world.block(sticky + IVec3::X * 2), Block::Sand);
        game.switch(sticky - IVec3::X);
        wait(&mut game, 0.5);
        assert_eq!(game.world.block(sticky + IVec3::X), Block::Sand);
        assert_eq!(game.world.block(sticky + IVec3::X * 2), Block::Air);
        // Big slimes become smaller ones.
        game.split_slime(4, DVec3::new(10.0, 33.0, 20.0));
        assert!((2..5).contains(&game.monsters.len()));
        assert!(
            game.monsters
                .iter()
                .all(|m| m.kind == MonsterKind::Slime(2))
        );
        game.monsters.clear();
        // The two parts of a piston go together.
        game.switch(at(5, 5));
        wait(&mut game, 0.5);
        game.break_block(at(7, 2), &EMPTY);
        assert_eq!(game.world.block(piston), Block::Air);
        assert_eq!(game.world.block(at(7, 2)), Block::Air);
        // A button comes back up, even when the world was closed meanwhile.
        let button = at(20, 20);
        game.set_block(button, Block::StoneButton);
        game.set_block(button + IVec3::X, Block::Tnt);
        game.switch(button);
        game.save();
        drop(game);
        let mut game = Game::new(Save::open(&folder, 1).unwrap());
        let mut column: Column = std::array::from_fn(|_| Arc::new(Chunk::filled(Block::Air)));
        game.save.apply(IVec2::ZERO, &mut column);
        game.world.columns.insert(IVec2::ZERO, column);
        assert_eq!(game.world.block(button), Block::OnStoneButton);
        assert_eq!(game.world.block(at(8, 5)), Block::LitRedstone);
        game.wake_circuits(IVec2::ZERO);
        wait(&mut game, 0.5);
        assert_eq!(game.falling.len(), 1, "TNT");
        wait(&mut game, 1.0);
        assert_eq!(game.world.block(button), Block::StoneButton);
        drop(game);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn tools_wear_and_a_table_makes_them_better() {
        let folder =
            std::env::temp_dir().join(format!("ft_minecraft_enchant_{}", std::process::id()));
        let mut game = Game::new(Save::open(&folder, 1).unwrap());
        let air: Column = std::array::from_fn(|_| Arc::new(Chunk::filled(Block::Air)));
        game.world.columns.insert(IVec2::ZERO, air);
        let (outbox, _messages) = Outbox::for_tests();
        let saved = SavedPlayer {
            position: DVec3::new(8.5, 32.0, 8.5),
            health: MAX_HEALTH,
            inventory: vec![
                Stack::new(Block::DiamondPickaxe, 1),
                Stack::new(Block::Lapis, 5),
            ],
            home: None,
            food: (MOST, RESERVE),
            experience: (0, 0),
            creative: false,
            effects: Effects::default(),
            awake: 0.0,
        };
        game.players
            .push(Player::new(1, "Steve".into(), outbox, saved));
        // Diamonds give points.
        let ore = IVec3::new(9, 32, 10);
        game.set_block(ore, Block::DiamondOre);
        game.act(0, ToServer::Break { block: ore });
        assert_eq!(game.players[0].held().wear, 1);
        assert!(!game.orbs.is_empty());
        for _ in 0..3 * 20 {
            game.move_orbs(0.05);
        }
        assert!(game.orbs.is_empty());
        // 7 are enough for a level.
        assert!(game.players[0].experience > (0, 2));

        let table = IVec3::new(10, 32, 8);
        game.set_block(table, Block::EnchantingTable);
        game.act(0, ToServer::Open { block: table });
        let strengths = |game: &Game| -> Vec<u32> {
            let offers = game.enchantings(0, table);
            offers.iter().map(|offer| offer.levels).collect()
        };
        assert_eq!(strengths(&game), [1, 1, 2]);
        for i in -2..=2 {
            for side in [(i, -2), (i, 2), (-2, i), (2, i)] {
                let place = table + IVec3::new(side.0, 0, side.1);
                game.set_block(place, Block::Bookshelf);
            }
        }
        assert_eq!(strengths(&game), [10, 20, 30]);
        game.act(0, ToServer::Trade { offer: 2 });
        assert!(!game.players[0].held().is_enchanted(), "not enough levels");
        game.players[0].earn(1395);
        assert_eq!(game.players[0].experience.0, 30);
        game.act(0, ToServer::Trade { offer: 2 });
        let held = game.players[0].held().clone();
        assert_eq!((held.wear, held.level(Power::Efficiency)), (1, 5));
        assert_eq!(game.players[0].experience, (27, 0));
        assert_eq!(game.players[0].pockets.stack(1).count, 2);
        assert_eq!(strengths(&game), [0; 0], "once is enough");
        // One book at a time.
        let pickaxe = game.players[0].held().clone();
        game.players[0].replace_held(Stack::new(Block::Book, 3));
        game.act(0, ToServer::Trade { offer: 0 });
        assert_eq!(game.players[0].held(), &Stack::new(Block::Book, 2));
        let book = game.players[0].pockets.stack(2).clone();
        assert!(book.block == Block::EnchantedBook && book.is_enchanted());
        assert_eq!(game.players[0].experience, (26, 0));
        game.players[0].replace_held(pickaxe);
        // All of it is saved.
        game.save();
        let saved = game.save.load_player("Steve").unwrap();
        assert_eq!(saved.inventory[0], held);
        assert_eq!(saved.inventory[2], book);
        assert_eq!(saved.experience, (26, 0));
        drop(game);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_field_is_tilled_planted_and_harvested() {
        let folder =
            std::env::temp_dir().join(format!("ft_minecraft_field_{}", std::process::id()));
        let mut game = Game::new(Save::open(&folder, 1).unwrap());
        let mut column: Column = std::array::from_fn(|_| Arc::new(Chunk::filled(Block::Air)));
        column[0] = Arc::new(Chunk::filled(Block::Dirt));
        game.world.columns.insert(IVec2::ZERO, column);
        let (outbox, _messages) = Outbox::for_tests();
        let one = |block| Stack::new(block, 1);
        let saved = SavedPlayer {
            position: DVec3::new(4.5, 32.0, 4.5),
            health: MAX_HEALTH,
            inventory: vec![one(Block::WoodHoe), one(Block::Seeds)],
            home: None,
            food: (MOST, RESERVE),
            experience: (0, 0),
            creative: false,
            effects: Effects::default(),
            awake: 0.0,
        };
        game.players
            .push(Player::new(1, "Steve".into(), outbox, saved));
        let (soil, crop) = (IVec3::new(6, 31, 4), IVec3::new(6, 32, 4));
        let seeds = 1;
        game.place(0, crop, seeds, crop - IVec3::Y, false);
        assert_eq!(game.world.block(crop), Block::Air, "not on dirt");
        game.act(0, ToServer::UseOn { block: soil });
        assert_eq!(game.world.block(soil), Block::Farmland);
        game.place(0, crop, seeds, crop - IVec3::Y, false);
        assert_eq!(game.world.block(crop), Block::WheatStage0);
        assert_eq!(game.players[0].pockets.block(seeds), None);
        game.set_block(crop, Block::WheatStage7);
        game.items.clear();
        // Without the ground, the crop falls too.
        game.break_block(soil, &EMPTY);
        assert_eq!(game.world.block(crop), Block::Air);
        let mut fallen: Vec<Block> = game.items.iter().map(|item| item.stack.block).collect();
        fallen.sort_by_key(|block| *block as u16);
        // The number of seeds is random.
        fallen.dedup();
        assert_eq!(fallen, [Block::Dirt, Block::Seeds, Block::Wheat]);
        drop(game);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn friends_share_a_chest_and_it_spills_when_broken() {
        let folder =
            std::env::temp_dir().join(format!("ft_minecraft_chest_{}", std::process::id()));
        let mut game = Game::new(Save::open(&folder, 1).unwrap());
        let air: Column = std::array::from_fn(|_| Arc::new(Chunk::filled(Block::Air)));
        game.world.columns.insert(IVec2::ZERO, air);
        let block = IVec3::new(5, 32, 5);
        game.set_block(block, Block::Chest);
        let mut keep = Vec::new();
        for id in 1..3 {
            let (outbox, messages) = Outbox::for_tests();
            keep.push(messages);
            let saved = SavedPlayer {
                position: DVec3::new(4.5, 32.0, 4.5),
                health: MAX_HEALTH,
                inventory: vec![Stack::new(Block::Diamond, 5)],
                home: None,
                food: (MOST, RESERVE),
                experience: (0, 0),
                creative: false,
                effects: Effects::default(),
                awake: 0.0,
            };
            let player = Player::new(id, format!("Steve{id}"), outbox, saved);
            game.players.push(player);
        }
        let chest = protocol::CHEST_START as u8;
        let click = |slot, click| ToServer::Click { slot, click };
        // Not open yet: moves inside the inventory.
        game.act(0, click(0, protocol::Click::Shift {}));
        game.act(0, click(9, protocol::Click::Shift {}));
        for index in 0..2 {
            game.act(index, ToServer::Open { block });
            game.act(index, click(0, protocol::Click::Shift {}));
        }
        assert_eq!(game.chests[&block][0].count, 10);
        game.act(0, click(chest, protocol::Click::Left {}));
        game.act(1, click(chest, protocol::Click::Left {}));
        assert_eq!(game.chests[&block][0].count, 0);
        assert_eq!(game.players[1].pockets.saved()[0].count, 0, "taken twice");
        game.act(0, click(chest + 26, protocol::Click::Left {}));
        game.save();
        assert_eq!(game.save.load_chests()[&block][26].count, 10);

        // With another one next to it, they open together. Each keeps its things.
        let other = block + IVec3::X;
        game.set_block(other, Block::Chest);
        for index in 0..2 {
            game.act(index, ToServer::Open { block: other });
        }
        game.act(0, click(chest + 26, protocol::Click::Left {}));
        game.act(0, click(chest + 53, protocol::Click::Left {}));
        assert_eq!(game.players[1].pockets.chest()[53].count, 10);
        assert_eq!(game.chests[&other][26].count, 10);
        game.act(1, click(chest + 53, protocol::Click::Left {}));
        game.act(1, click(chest + 26, protocol::Click::Left {}));
        assert_eq!(game.chests[&block][26].count, 10);
        game.set_block(other, Block::Air);
        assert!(game.items.is_empty());
        assert_eq!(game.players[0].pockets.window, Window::Inventory);
        game.act(0, ToServer::Open { block });

        game.set_block(block, Block::Air);
        assert!(game.chests.is_empty());
        assert_eq!(game.items.len(), 1);
        assert_eq!(game.items[0].stack.count, 10);
        assert_eq!(game.players[0].pockets.window, Window::Inventory);
        drop(game);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn ships_of_the_end_have_wings_that_wear_out() {
        let folder =
            std::env::temp_dir().join(format!("ft_minecraft_wings_{}", std::process::id()));
        let mut game = Game::new(Save::open(&folder, 42).unwrap());
        let far = IVec2::new((Realm::End.center() + 3000) / world::CHUNK_SIZE, 0);
        let chest = world::columns_around(6)
            .into_iter()
            .filter_map(|square| City::near(42, far + square * 16))
            .find_map(|city| city.ship_chest())
            .unwrap();
        game.fill_chest(chest);
        let wings = game.chests[&chest]
            .iter()
            .find(|s| s.block == Block::Elytra);
        let wings = wings.unwrap().clone();
        assert!(wings.can_glide());

        let (outbox, _messages) = Outbox::for_tests();
        game.handle(Event::Connected {
            client: 1,
            outbox,
            is_owner: false,
        });
        let hello = ToServer::Join {
            version: protocol::VERSION,
            name: "Bob".into(),
        };
        game.handle(Event::Message {
            client: 1,
            message: hello,
        });
        let player = &mut game.players[0];
        player.pockets.give(Stack::new(Block::FireworkRocket, 5));
        player.pockets.give(wings);
        let glide = |game: &mut Game| game.act(0, ToServer::Glide { gliding: true });
        glide(&mut game);
        assert!(!game.players[0].gliding, "not on the back");
        game.act(0, ToServer::Shoot { power: 1.0 });
        assert_eq!(game.players[0].pockets.stack(0).count, 5, "on the ground");
        game.act(0, ToServer::Wear { slot: 1 });
        glide(&mut game);
        game.act(0, ToServer::Shoot { power: 1.0 });
        assert_eq!(game.players[0].pockets.stack(0).count, 4);
        for _ in 0..10 * 20 {
            game.players[0].tick(0.05);
        }
        let worn = game.players[0].pockets.wings().unwrap().wear;
        assert!((9..=10).contains(&worn), "{worn}");
        // They stop working, but stay.
        for _ in 0..450 * 20 {
            game.players[0].tick(0.05);
        }
        assert!(!game.players[0].gliding);
        assert_eq!(game.players[0].pockets.armor()[1], Block::Elytra);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_witch_and_her_cat_live_in_a_hut() {
        let folder = std::env::temp_dir().join(format!("ft_minecraft_hut_{}", std::process::id()));
        let mut game = Game::new(Save::open(&folder, 42).unwrap());
        let mut columns = columns_around(50).into_iter();
        let hut = columns.find_map(|c| game.generator.hut(c)).unwrap();
        let home = hut.center.as_dvec3() + DVec3::new(0.5, 1.0, 0.5);
        let column = column_of(home);
        game.world
            .columns
            .insert(column, game.generator.column(column));
        game.settle(column);
        let cats = game.animals.iter().filter(|a| a.kind == AnimalKind::Cat);
        assert_eq!(cats.count(), 1);

        let (outbox, _messages) = Outbox::for_tests();
        game.handle(Event::Connected {
            client: 1,
            outbox,
            is_owner: true,
        });
        let version = protocol::VERSION;
        let name = "Bob".into();
        let message = ToServer::Join { version, name };
        game.handle(Event::Message { client: 1, message });
        game.players[0].body.position = home + DVec3::Y * 200.0;
        game.tick_huts(1.0);
        assert!(game.monsters.is_empty(), "nobody is near");
        game.players[0].body.position = home + DVec3::X * 20.0;
        game.tick_huts(1.0);
        game.tick_huts(1.0);
        assert_eq!(game.monsters.len(), 1);
        assert!(game.monsters[0].kind == MonsterKind::Witch);
        game.monsters.clear();
        game.tick_huts(200.0);
        assert!(game.monsters.is_empty(), "not so soon");
        game.tick_huts(200.0);
        assert_eq!(game.monsters.len(), 1);
        drop(game);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn only_those_with_the_password_join() {
        let folder =
            std::env::temp_dir().join(format!("ft_minecraft_password_{}", std::process::id()));
        let mut game = Game::new(Save::open(&folder, 1).unwrap());
        let mut client = 0;
        let mut joins = |typed: Option<&str>| {
            client += 1;
            let (outbox, queue) = Outbox::for_tests();
            game.handle(Event::Connected {
                client,
                outbox,
                is_owner: true,
            });
            let password = typed.map(|text| ToServer::Password { text: text.into() });
            let hello = ToServer::Join {
                version: protocol::VERSION,
                name: "Bob".into(),
            };
            for message in password.into_iter().chain([hello]) {
                game.handle(Event::Message { client, message });
            }
            let is_in = game.players.iter().any(|player| player.id == client);
            let first = queue.try_recv().unwrap();
            assert_eq!(is_in, matches!(first, ToClient::Welcome { .. }));
            assert_eq!(!is_in, matches!(first, ToClient::Goodbye { .. }));
            is_in
        };
        assert!(joins(None) && joins(Some("useless")));
        let file = folder.join("password");
        std::fs::write(&file, "s3cret\n").unwrap();
        assert!(joins(Some("s3cret")));
        assert!(
            !joins(None) && !joins(Some("")) && !joins(Some("s3cre")) && !joins(Some("S3cret"))
        );
        // Can't be read: better nobody than everyone.
        std::fs::remove_file(&file).unwrap();
        std::fs::create_dir(&file).unwrap();
        assert!(!joins(Some("s3cret")));
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_name_stays_with_whoever_used_it_first() {
        let folder = std::env::temp_dir().join(format!("ft_minecraft_keys_{}", std::process::id()));
        let mut game = Game::new(Save::open(&folder, 1).unwrap());
        let mut queues = Vec::new();
        let mut joins = |name: &str, key: &str, is_owner| {
            let client = queues.len() as u32 + 1;
            let (outbox, queue) = Outbox::for_tests();
            queues.push(queue);
            game.handle(Event::Connected {
                client,
                outbox,
                is_owner,
            });
            let version = protocol::VERSION;
            let (text, name) = (key.into(), name.into());
            for message in [ToServer::Key { text }, ToServer::Join { version, name }] {
                game.handle(Event::Message { client, message });
            }
            let player = game.players.iter().find(|player| player.id == client);
            let name = player.map(|player| player.name.clone());
            game.handle(Event::Disconnected { client });
            name
        };
        // Without a key, or alone, a name stays free.
        assert_eq!(joins("Bob", "", false).unwrap(), "Bob");
        assert_eq!(joins("Bob", "alone", true).unwrap(), "Bob");
        assert_eq!(joins("Bob", "his", false).unwrap(), "Bob");
        assert_eq!(joins("Bob", "his", false).unwrap(), "Bob");
        for (name, key) in [
            ("Bob", "hers"),
            ("bOB", "hers"),
            ("B.o.b", ""),
            ("Bob", "hi"),
        ] {
            assert_eq!(joins(name, key, false), None, "{name} {key}");
        }
        assert_eq!(joins("Alice", "hers", false).unwrap(), "Alice");
        assert_eq!(joins("Bob", "", true).unwrap(), "Bob", "their own world");
        // Can't be read: better nobody than anyone.
        let file = folder.join("keys").join("bob");
        std::fs::remove_file(&file).unwrap();
        std::fs::create_dir(&file).unwrap();
        assert_eq!(joins("Bob", "his", false), None);
        // The host gives the name back.
        std::fs::remove_dir(&file).unwrap();
        assert_eq!(joins("Bob", "hers", false).unwrap(), "Bob");
        assert_eq!(joins("Bob", "his", false), None);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn commands_need_the_right_and_dying_costs_everything() {
        let folder = std::env::temp_dir().join(format!("ft_minecraft_chat_{}", std::process::id()));
        let mut game = Game::new(Save::open(&folder, 1).unwrap());
        std::fs::write(folder.join("operators"), "someone\nbob\n").unwrap();
        let mut column: Column = std::array::from_fn(|_| Arc::new(Chunk::filled(Block::Air)));
        column[0] = Arc::new(Chunk::filled(Block::Stone));
        game.world.columns.insert(IVec2::ZERO, column);
        let mut queues = Vec::new();
        for (client, name) in [(1, "Alice"), (2, "Bob")] {
            let (outbox, queue) = Outbox::for_tests();
            queues.push(queue);
            game.handle(Event::Connected {
                client,
                outbox,
                is_owner: false,
            });
            let version = protocol::VERSION;
            let name = name.to_string();
            let message = ToServer::Join { version, name };
            game.handle(Event::Message { client, message });
        }
        let say = |game: &mut Game, index, text: &str| -> Vec<Vec<String>> {
            game.act(index, ToServer::Say { text: text.into() });
            let said = |message| match message {
                ToClient::Said { line } => Some(line),
                _ => None,
            };
            let lines = |queue: &std::sync::mpsc::Receiver<_>| {
                queue.try_iter().filter_map(said).collect::<Vec<_>>()
            };
            queues.iter().map(lines).collect()
        };
        assert_eq!(say(&mut game, 0, "\n")[0], ["Bob joined"]);
        let heard = say(&mut game, 0, " hi\u{7} there ");
        assert_eq!(heard, [["<Alice> hi there"], ["<Alice> hi there"]]);
        let heard = say(&mut game, 0, "/give diamond 3");
        assert!(heard[1].is_empty() && game.players[0].pockets.block(0).is_none());
        say(&mut game, 1, "/give diamond 3");
        say(&mut game, 1, "/give iron helmet");
        assert_eq!(game.players[1].pockets.stack(0).count, 3);
        say(&mut game, 1, "/time night");
        assert!(world::is_night(game.time));
        say(&mut game, 1, "/time day");
        assert!(!world::is_night(game.time));

        let place = DVec3::new(10.5, 33.0, 10.5);
        game.players[1].body.position = place;
        game.players[1].experience = (4, 1);
        say(&mut game, 0, "/tp bob");
        assert_ne!(game.players[0].body.position, place, "not allowed");
        let diamonds = |game: &Game| game.players[1].pockets.stack(1).count;
        let pick = |game: &mut Game, block| {
            let click = protocol::Click::Shift {};
            game.act(1, ToServer::Pick { block, click });
        };
        pick(&mut game, Block::Bone);
        assert_eq!(game.players[1].pockets.find(Block::Bone), None);
        say(&mut game, 1, "/mode creative");
        pick(&mut game, Block::Bedrock);
        assert_eq!(game.players[1].pockets.find(Block::Bedrock), None);
        pick(&mut game, Block::Bone);
        assert!(game.players[1].pockets.find(Block::Bone).is_some());
        assert_eq!(diamonds(&game), 1);
        assert!(game.wound(1, MAX_HEALTH) && game.players[1].saved().creative);
        game.players[1].take_from_hand();
        assert_eq!(
            game.players[1].pockets.stack(0).count,
            3,
            "they never run out"
        );
        say(&mut game, 1, "/mode survival");
        assert!(!game.wound(1, MAX_HEALTH));
        let bob = &game.players[1];
        assert_eq!((bob.health, bob.experience), (MAX_HEALTH, (0, 0)));
        assert!(bob.pockets.saved().iter().all(|stack| stack.count == 0));
        let fallen = |block| {
            let same = game.items.iter().filter(|item| item.stack.block == block);
            same.map(|item| item.stack.count).sum::<u32>()
        };
        assert_eq!((fallen(Block::Diamond), fallen(Block::IronHelmet)), (3, 1));
        assert!(game.items[0].body.position.distance(place) < 2.0);
        assert_eq!(game.orbs.iter().map(|orb| orb.points).sum::<u32>(), 28);
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn fire_eats_wood_but_not_stone_and_ends() {
        let folder = std::env::temp_dir().join(format!("ft_minecraft_fire_{}", std::process::id()));
        let mut game = Game::new(Save::open(&folder, 1).unwrap());
        let mut column: Column = std::array::from_fn(|_| Arc::new(Chunk::filled(Block::Air)));
        column[0] = Arc::new(Chunk::filled(Block::Stone));
        game.world.columns.insert(IVec2::ZERO, column);
        let planks: Vec<_> = (0..64)
            .map(|i| IVec3::new(10 + i % 4, 33 + i / 16, 10 + i / 4 % 4))
            .collect();
        for place in &planks {
            game.set_block(*place, Block::Planks);
        }
        let mut left = planks.clone();
        // A lone flame may go out before the wood catches: light it again.
        for _ in 0..30 {
            if left.len() < 32 {
                break;
            }
            let mut around = left
                .iter()
                .flat_map(|p| world::AROUND.map(|side| *p + side));
            let start = around.find(|p| game.world.block(*p) == Block::Air);
            game.set_block(start.unwrap(), Block::Fire);
            for _ in 0..20 * 60 * 10 {
                game.tick_fires(0.05);
            }
            left.retain(|p| game.world.block(*p) == Block::Planks);
        }
        assert!(left.len() < 32, "{} left", left.len());
        let all = (0..32 * 32 * 20).map(|i| IVec3::new(i % 32, 31 + i / 1024, i / 32 % 32));
        assert!(
            !all.clone().any(|p| game.world.block(p) == Block::Fire),
            "it ends"
        );
        assert!(all.take(1024).all(|p| game.world.block(p) == Block::Stone));
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn shaped_blocks_follow_the_click_and_hang_on_walls() {
        let folder =
            std::env::temp_dir().join(format!("ft_minecraft_shapes_{}", std::process::id()));
        let mut game = Game::new(Save::open(&folder, 1).unwrap());
        let mut column: Column = std::array::from_fn(|_| Arc::new(Chunk::filled(Block::Air)));
        column[0] = Arc::new(Chunk::filled(Block::Stone));
        game.world.columns.insert(IVec2::ZERO, column);
        let (outbox, _messages) = Outbox::for_tests();
        let held = [
            Block::PlankSlab,
            Block::PlankStairs,
            Block::Torch,
            Block::Ladder,
            Block::FenceGate,
            Block::CocoaBeans,
            Block::Trapdoor,
            Block::Lantern,
        ];
        let saved = SavedPlayer {
            position: DVec3::new(10.5, 32.0, 10.5),
            health: MAX_HEALTH,
            inventory: held.map(|block| Stack::new(block, 5)).to_vec(),
            home: None,
            food: (MOST, RESERVE),
            experience: (0, 0),
            creative: false,
            effects: Effects::default(),
            awake: 0.0,
        };
        let player = Player::new(1, "Steve".to_string(), outbox, saved);
        game.players.push(player);
        let place = |game: &mut Game, block: IVec3, slot, against, is_high| {
            let message = ToServer::Place {
                block,
                slot,
                against,
                is_high,
            };
            game.act(0, message);
            game.world.block(block)
        };
        let slab = IVec3::new(12, 32, 9);
        let floor = slab - IVec3::Y;
        assert_eq!(place(&mut game, slab, 0, floor, false), Block::PlankSlab);
        assert_eq!(place(&mut game, slab, 0, slab, false), Block::Planks);
        assert_eq!(game.players[0].pockets.take_one(0).count, 1);
        assert_eq!(game.players[0].pockets.take_one(0).count, 1);
        assert!(game.players[0].pockets.block(0).is_some());
        // Looking toward -z.
        let stairs = Block::PlankStairs.facing_to(IVec3::NEG_Z);
        let step = slab - IVec3::Z;
        assert_eq!(place(&mut game, step, 1, slab, true), stairs.raised());

        let wall = IVec3::new(9, 33, 8);
        game.world.set_block(wall, Block::Stone);
        let front = wall + IVec3::Z;
        let torch = Block::WallTorch.facing_to(IVec3::Z);
        assert_eq!(place(&mut game, front, 2, wall, false), torch);
        let ladder = Block::Ladder.facing_to(IVec3::X);
        let side = wall + IVec3::X;
        assert_eq!(place(&mut game, side, 3, wall, false), ladder);
        let nowhere = wall + IVec3::X * 2;
        assert_eq!(place(&mut game, nowhere, 3, side, false), Block::Air);
        let trunk = wall - IVec3::Y;
        let pod = trunk - IVec3::X;
        for (wood, grows) in [(Block::OakLog, false), (Block::JungleLog, true)] {
            game.world.set_block(trunk, wood);
            let there = place(&mut game, pod, 5, trunk, false);
            assert_eq!(there == Block::CocoaGreen.facing_to(IVec3::NEG_X), grows);
        }
        game.break_block(wall, &EMPTY);
        assert_eq!(game.world.block(front), Block::Air);
        assert_eq!(game.world.block(side), Block::Air);
        let count = |kind| {
            game.items
                .iter()
                .filter(|item| item.stack.block == kind)
                .count()
        };
        assert_eq!((count(Block::Torch), count(Block::Ladder)), (1, 1));

        let hatch = wall - IVec3::X;
        game.world.set_block(wall, Block::Stone);
        for (is_high, closed) in [(false, Block::Trapdoor), (true, Block::TrapdoorTop)] {
            game.world.set_block(hatch, Block::Air);
            let closed = closed.facing_to(IVec3::NEG_X);
            assert_eq!(place(&mut game, hatch, 6, wall, is_high), closed);
            game.act(0, ToServer::Open { block: hatch });
            assert_eq!(game.world.block(hatch), closed.toggled());
        }
        game.world.set_block(wall, Block::Air);

        // On a post, under a block, and nowhere.
        let post = IVec3::new(12, 32, 12);
        let (on, high) = (post + IVec3::Y, post + IVec3::Y * 2);
        game.world.set_block(post, Block::CobblestoneWall);
        assert_eq!(place(&mut game, on, 2, post, false), Block::Torch);
        game.world.set_block(on, Block::Air);
        assert_eq!(place(&mut game, on, 7, post, false), Block::Lantern);
        game.break_block(post, &EMPTY);
        assert_eq!(game.world.block(on), Block::Air);
        assert_eq!(place(&mut game, on, 7, post, false), Block::Air);
        game.world.set_block(high, Block::Chain);
        assert_eq!(place(&mut game, on, 7, high, false), Block::HangingLantern);
        game.break_block(high, &EMPTY);
        assert_eq!(game.world.block(on), Block::Air);

        let gate = IVec3::new(10, 32, 8);
        assert!(place(&mut game, gate, 4, gate - IVec3::Y, false).is_solid());
        for is_solid in [false, true] {
            game.act(0, ToServer::Open { block: gate });
            assert_eq!(game.world.is_solid(gate), is_solid);
        }
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn doors_and_beds_have_two_halves_and_sleeping_ends_the_night() {
        let folder = std::env::temp_dir().join(format!("ft_minecraft_bed_{}", std::process::id()));
        let mut game = Game::new(Save::open(&folder, 1).unwrap());
        let mut column: Column = std::array::from_fn(|_| Arc::new(Chunk::filled(Block::Air)));
        column[0] = Arc::new(Chunk::filled(Block::Stone));
        game.world.columns.insert(IVec2::ZERO, column);
        let mut keep = Vec::new();
        for id in 1..3 {
            let (outbox, messages) = Outbox::for_tests();
            keep.push(messages);
            let stack = |block| Stack::new(block, 5);
            let saved = SavedPlayer {
                position: DVec3::new(10.5, 32.0, 10.5),
                health: MAX_HEALTH,
                inventory: vec![stack(Block::Door), stack(Block::Bed), stack(Block::Chest)],
                home: None,
                food: (MOST, RESERVE),
                experience: (0, 0),
                creative: false,
                effects: Effects::default(),
                awake: 0.0,
            };
            let player = Player::new(id, format!("Steve{id}"), outbox, saved);
            game.players.push(player);
        }
        // They look toward -z: things face +z.
        let door = IVec3::new(10, 32, 8);
        game.act(
            0,
            ToServer::Place {
                block: door,
                slot: 0,
                against: door - IVec3::Y,
                is_high: false,
            },
        );
        assert_eq!(game.world.block(door), Block::ClosedDoor);
        assert!(game.world.is_solid(door + IVec3::Y));
        game.act(
            0,
            ToServer::Open {
                block: door + IVec3::Y,
            },
        );
        assert!(!game.world.is_solid(door) && !game.world.is_solid(door + IVec3::Y));
        game.players[1].body.position = door.as_dvec3() + DVec3::new(0.5, 0.0, 0.5);
        game.act(0, ToServer::Open { block: door });
        assert!(!game.world.is_solid(door), "closed on someone");
        game.players[1].body.position = DVec3::new(10.5, 32.0, 10.5);
        // Without a floor, it falls, once.
        game.break_block(door - IVec3::Y, &Stack::new(Block::WoodPickaxe, 1));
        assert_eq!(game.world.block(door), Block::Air);
        assert_eq!(game.world.block(door + IVec3::Y), Block::Air);
        let doors = |game: &Game| {
            let doors = game.items.iter().filter(|i| i.stack.block == Block::Door);
            doors.count()
        };
        assert_eq!(doors(&game), 1);

        let bed = IVec3::new(12, 32, 9);
        game.act(
            0,
            ToServer::Place {
                block: bed,
                slot: 1,
                against: bed - IVec3::Y,
                is_high: false,
            },
        );
        assert_eq!(game.world.block(bed), Block::BedFootNorth);
        assert_eq!(game.world.block(bed - IVec3::Z), Block::BedHeadNorth);
        game.time = DAY_SECONDS * 0.75;
        game.act(0, ToServer::Open { block: bed });
        game.sleep();
        assert!(world::is_night(game.time), "the other one is awake");
        game.act(1, ToServer::Open { block: bed });
        game.sleep();
        assert_eq!(game.time, SUNRISE);

        game.hurt_player(0, MAX_HEALTH, DVec3::ZERO);
        assert_eq!(
            game.players[0].body.position.floor().as_ivec3(),
            bed + IVec3::Y
        );
        game.save();
        let saved = game.save.load_player("Steve1").unwrap();
        assert_eq!(saved.home, Some(bed));
        game.set_block(bed - IVec3::Z, Block::Air);
        assert_eq!(game.world.block(bed), Block::Air);
        assert_eq!(game.home(&game.players[0]), game.spawn);
        drop(game);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn golden_apples_milk_eggs_and_cakes() {
        let folder = std::env::temp_dir().join(format!("ft_minecraft_cake_{}", std::process::id()));
        let mut game = Game::new(Save::open(&folder, 1).unwrap());
        let mut column: Column = std::array::from_fn(|_| Arc::new(Chunk::filled(Block::Air)));
        column[0] = Arc::new(Chunk::filled(Block::Stone));
        game.world.columns.insert(IVec2::ZERO, column);
        let (outbox, _messages) = Outbox::for_tests();
        let place = DVec3::new(10.5, 32.0, 10.5);
        let held = [
            (Block::GoldenApple, 1),
            (Block::Bucket, 2),
            (Block::Cake, 1),
            (Block::Egg, 16),
        ];
        let saved = SavedPlayer {
            position: place,
            health: 10,
            inventory: held.map(|(block, count)| Stack::new(block, count)).to_vec(),
            home: None,
            food: (MOST, RESERVE),
            experience: (0, 0),
            creative: false,
            effects: Effects::default(),
            awake: 0.0,
        };
        game.players
            .push(Player::new(1, "Steve".into(), outbox, saved));

        // Even without being hungry. Its yellow hearts go first.
        game.act(0, ToServer::Eat { slot: 0 });
        let shield = |game: &Game| game.players[0].effects.level(Effect::Absorption);
        assert_eq!(shield(&game), 4);
        game.wound(0, 3);
        assert_eq!((shield(&game), game.players[0].health), (1, 10));
        game.wound(0, 3);
        assert_eq!((shield(&game), game.players[0].health), (0, 8));

        let cow = Animal::new(50, AnimalKind::Cow, place + DVec3::X);
        game.animals.push(cow);
        game.act(0, ToServer::Hold { slot: 1 });
        game.act(0, ToServer::Use { target: 50 });
        let find = |game: &Game, block| {
            let pockets = &game.players[0].pockets;
            (0..protocol::INVENTORY_SLOTS as u8).find(|slot| pockets.block(*slot) == Some(block))
        };
        let slot = find(&game, Block::MilkBucket).expect("no milk");
        assert_eq!(find(&game, Block::Bucket), Some(1), "one is left");
        assert!(game.players[0].effects.level(Effect::Regeneration) > 0);
        game.act(0, ToServer::Eat { slot });
        assert_eq!(game.players[0].effects.all().count(), 0);
        assert_eq!(game.players[0].pockets.block(slot), Some(Block::Bucket));

        let cake = IVec3::new(12, 32, 10);
        game.act(
            0,
            ToServer::Place {
                block: cake,
                slot: 2,
                against: cake - IVec3::Y,
                is_high: false,
            },
        );
        let open = ToServer::Open { block: cake };
        game.act(0, open.clone());
        assert_eq!(game.world.block(cake), Block::Cake, "not hungry");
        for slices in 1..=7 {
            assert_ne!(game.world.block(cake), Block::Air, "{slices}");
            game.players[0].hunger = Hunger::new(10, 0.0);
            game.act(0, open.clone());
            assert_eq!(game.players[0].hunger.food, 12);
        }
        assert_eq!(game.world.block(cake), Block::Air);

        // Eggs, and what is in some of them.
        game.animals.clear();
        for _ in 0..200 {
            game.hatch(place);
        }
        let chicks = game.animals.len();
        assert!((8..50).contains(&chicks), "{chicks}");
        assert!(game.animals.iter().all(Animal::is_young));
        let hen = Animal::new(60, AnimalKind::Chicken, place);
        game.animals = vec![hen];
        game.items.clear();
        for _ in 0..500 {
            game.move_animals(1.0);
        }
        let eggs = game.items.iter().filter(|i| i.stack.block == Block::Egg);
        assert!((1..=2).contains(&eggs.count()));
        drop(game);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn dungeons_wake_up_in_the_dark_and_have_chests() {
        let folder =
            std::env::temp_dir().join(format!("ft_minecraft_dungeon_{}", std::process::id()));
        let mut game = Game::new(Save::open(&folder, 42).unwrap());
        let column = (0..900)
            .map(|i| IVec2::new(i % 30 - 15, i / 30 - 15))
            .find(|column| game.dungeon(*column).is_some())
            .unwrap();
        let dungeon = game.dungeon(column).unwrap();
        for side in columns_around(1) {
            let blocks = game.generator.column(column + side);
            game.world.columns.insert(column + side, blocks);
        }
        let (outbox, _messages) = Outbox::for_tests();
        let spawner = dungeon.spawner();
        let saved = SavedPlayer {
            position: (spawner + IVec3::X * 2).as_dvec3() + DVec3::new(0.5, 0.0, 0.5),
            health: MAX_HEALTH,
            inventory: Vec::new(),
            home: None,
            food: (MOST, RESERVE),
            experience: (0, 0),
            creative: false,
            effects: Effects::default(),
            awake: 0.0,
        };
        game.players
            .push(Player::new(1, "Steve".into(), outbox, saved));
        let torch = spawner + IVec3::Z * 2;
        game.set_block(torch, Block::Torch);
        game.tick_spawners(2.0);
        assert!(game.monsters.is_empty(), "there is light");
        game.set_block(torch, Block::Air);
        for _ in 0..5 {
            game.tick_spawners(13.0);
        }
        assert!((2..=4).contains(&game.monsters.len()));
        let kind = game.monsters[0].kind;
        assert!(game.monsters.iter().all(|monster| monster.kind == kind));

        let chest = dungeon.chests()[0];
        game.fill_chest(chest);
        let things = game.chests[&chest].iter().filter(|stack| stack.count > 0);
        assert!(things.count() >= 2);
        game.set_block(spawner, Block::Air);
        game.monsters.clear();
        game.tick_spawners(13.0);
        assert!(game.monsters.is_empty(), "it was broken");
        drop(game);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn mines_have_spiders_and_chests() {
        let folder = std::env::temp_dir().join(format!("ft_minecraft_mine_{}", std::process::id()));
        let mut game = Game::new(Save::open(&folder, 42).unwrap());
        let square = columns_around(2)
            .into_iter()
            .find(|square| game.mine(*square * 20).is_some())
            .unwrap();
        let mine = game.mine(square * 20).unwrap().clone();
        let spawner = mine.spawners().next().unwrap();
        for side in columns_around(1) {
            let column = world::split(spawner).0.xz() + side;
            game.world
                .columns
                .insert(column, game.generator.column(column));
        }
        let (outbox, _messages) = Outbox::for_tests();
        let saved = SavedPlayer {
            position: spawner.as_dvec3() + DVec3::new(0.5, 1.0, 0.5),
            health: MAX_HEALTH,
            inventory: Vec::new(),
            home: None,
            food: (MOST, RESERVE),
            experience: (0, 0),
            creative: false,
            effects: Effects::default(),
            awake: 0.0,
        };
        game.players
            .push(Player::new(1, "Steve".into(), outbox, saved));
        for _ in 0..5 {
            game.tick_spawners(13.0);
        }
        let is_spider = |monster: &Monster| monster.kind == MonsterKind::CaveSpider;
        assert!(!game.monsters.is_empty() && game.monsters.iter().all(is_spider));
        let chest = mine.chests().next().unwrap();
        game.fill_chest(chest);
        assert!(game.chests[&chest].iter().any(|stack| stack.count > 0));
        drop(game);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn herds_settle_once_and_give_wool() {
        let folder = std::env::temp_dir().join(format!("ft_minecraft_herd_{}", std::process::id()));
        let mut game = Game::new(Save::open(&folder, 42).unwrap());
        let columns: Vec<IVec2> = columns_around(12)
            .into_iter()
            .map(|offset| offset + column_of(game.spawn))
            .collect();
        for column in &columns {
            let blocks = game.generator.column(*column);
            game.world.columns.insert(*column, blocks);
            game.settle(*column);
        }
        let count = game.animals.len();
        assert!((10..120).contains(&count), "{count} animals");
        for _ in 0..20 {
            game.move_animals(0.05);
        }
        game.save();
        drop(game);

        let mut game = Game::new(Save::open(&folder, 42).unwrap());
        columns.iter().for_each(|column| game.settle(*column));
        assert_eq!(game.animals.len(), count, "came twice");
        let (outbox, _messages) = Outbox::for_tests();
        let sheep = |game: &Game| {
            let mut all = game.animals.iter();
            all.position(|a| a.kind == AnimalKind::Sheep && a.wool() == Block::Wool)
        };
        let first = sheep(&game).expect("no sheep");
        let target = game.animals[first].id;
        assert!(target != game.new_id());
        let saved = SavedPlayer {
            position: game.animals[first].body.position,
            health: MAX_HEALTH,
            inventory: [Block::Shears, Block::CookedBeef]
                .map(|block| Stack::new(block, 1))
                .to_vec(),
            home: None,
            food: (6, 0.0),
            experience: (0, 0),
            creative: false,
            effects: Effects::default(),
            awake: 0.0,
        };
        game.players
            .push(Player::new(1, "Steve".into(), outbox, saved));
        for _ in 0..2 {
            game.act(0, ToServer::Use { target });
        }
        let count_of = |game: &Game, block| {
            let items = game.items.iter();
            items.filter(|item| item.stack.block == block).count()
        };
        let wool = count_of(&game, Block::Wool);
        assert!((1..=3).contains(&wool), "{wool}");
        for _ in 0..2 {
            game.act(0, ToServer::Swing { target });
        }
        assert_eq!(game.animals.len(), count - 1);
        assert_eq!(count_of(&game, Block::Wool), wool, "it was shorn");
        assert!((1..=2).contains(&count_of(&game, Block::RawMutton)));

        // Shears can't be eaten.
        for slot in [0, 1, 1] {
            game.act(0, ToServer::Eat { slot });
        }
        assert_eq!(game.players[0].hunger.food, 14);
        assert_eq!(game.players[0].pockets.block(1), None);
        assert_eq!(game.players[0].saved().food.0, 14);
        drop(game);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_creeper_explosion_hurts_and_digs_for_everyone() {
        let folder = std::env::temp_dir().join(format!("ft_minecraft_boom_{}", std::process::id()));
        let mut game = Game::new(Save::open(&folder, 1).unwrap());
        let mut column: Column = std::array::from_fn(|_| Arc::new(Chunk::filled(Block::Air)));
        column[0] = Arc::new(Chunk::filled(Block::Stone));
        game.world.columns.insert(IVec2::ZERO, column);
        let (outbox, messages) = Outbox::for_tests();
        let saved = SavedPlayer {
            position: DVec3::new(16.5, 32.0, 16.5),
            health: MAX_HEALTH,
            inventory: Vec::new(),
            home: None,
            food: (MOST, RESERVE),
            experience: (0, 0),
            creative: false,
            effects: Effects::default(),
            awake: 0.0,
        };
        let mut player = Player::new(1, "Steve".into(), outbox, saved);
        player.sent.insert(IVec2::ZERO);
        game.players.push(player);
        let place = DVec3::new(18.5, 32.0, 16.5);
        game.monsters
            .push(Monster::new(9, MonsterKind::Creeper, place));
        for _ in 0..60 {
            game.move_monsters(0.05);
        }
        assert!(game.monsters.is_empty(), "still there");
        assert!(game.players[0].health < MAX_HEALTH);
        assert_eq!(game.world.block(IVec3::new(18, 30, 16)), Block::Air);
        assert_eq!(game.world.block(IVec3::new(18, 26, 16)), Block::Stone);
        let told = messages
            .try_iter()
            .filter(|message| matches!(message, ToClient::Block { .. }));
        assert!(told.count() > 10);
        drop(game);
        std::fs::remove_dir_all(folder).unwrap();
    }
}
