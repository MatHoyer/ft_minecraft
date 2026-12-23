use std::collections::{HashMap, HashSet};

use glam::{DVec3, IVec2, IVec3, Vec3Swizzles};
use protocol::{MAX_HEALTH, NO_TARGET, REACH, ToClient, ToServer};
use world::{Block, Column, Pool, VIEW_COLUMNS, World, background_threads, columns_around};
use worldgen::Generator;

use crate::{
    items::Item,
    network::{Event, Outbox},
    player::Player,
    save::{Save, SavedPlayer},
};

/// Columns are big: send only a few at a time, so that the rest isn't late.
const MAX_WAITING_COLUMNS: usize = 24;
const MAX_ITEMS: usize = 400;
/// From the closest point of the body, so that items in a hole can be reached.
const PICKUP_DISTANCE: f64 = 1.8;
/// Players are not told about things further than this.
const ENTITY_DISTANCE: f64 = 128.0;
const SECONDS_BETWEEN_SAVES: f64 = 60.0;
const PLAYER_DAMAGE: u8 = 4;
/// Clients count from 1, everything else from here.
const FIRST_ENTITY_ID: u32 = 1 << 31;

pub struct Game {
    world: World,
    save: Save,
    generator: Generator,
    pool: Pool<(IVec2, Column)>,
    generating: HashSet<IVec2>,
    /// What a player needs around them, nearest first.
    offsets: Vec<IVec2>,
    spawn: DVec3,
    /// Connected, but didn't say their name yet.
    strangers: HashMap<u32, Outbox>,
    players: Vec<Player>,
    items: Vec<Item>,
    next_id: u32,
    since_save: f64,
}

impl Game {
    pub fn new(save: Save) -> Self {
        let generator = Generator::new(save.seed);
        Self {
            world: World::default(),
            generator,
            pool: Pool::new(background_threads()),
            generating: HashSet::new(),
            offsets: columns_around(VIEW_COLUMNS + 1),
            spawn: generator.spawn(),
            strangers: HashMap::new(),
            players: Vec::new(),
            items: Vec::new(),
            next_id: FIRST_ENTITY_ID,
            since_save: 0.0,
            save,
        }
    }

    pub fn handle(&mut self, event: Event) {
        match event {
            Event::Connected { client, outbox } => {
                self.strangers.insert(client, outbox);
            }
            Event::Message {
                client,
                message: ToServer::Join { version, name },
            } => self.join(client, version, &name),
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
        let Some(outbox) = self.strangers.remove(&client) else {
            return;
        };
        if version != protocol::VERSION {
            let reason = "this server runs another version of the game".into();
            let _ = outbox.send(ToClient::Goodbye { reason });
            return;
        }
        let name = self.free_name(name);
        let saved = self.save.load_player(&name).unwrap_or(SavedPlayer {
            position: self.spawn,
            health: MAX_HEALTH,
            inventory: Vec::new(),
        });
        log::info!("{name} joined");
        let mut player = Player::new(client, name, outbox, saved);
        player.send(ToClient::Welcome {
            id: client,
            position: player.body.position,
        });
        player.send(ToClient::Health {
            health: player.health,
        });
        player.send_inventory();
        self.players.push(player);
        self.send_player_list();
    }

    /// Turns any text into a short, unique name that is safe as a file name.
    fn free_name(&self, wanted: &str) -> String {
        let mut base: String = wanted
            .chars()
            .filter(char::is_ascii_alphanumeric)
            .take(16)
            .collect();
        if base.is_empty() {
            base = "Player".into();
        }
        let is_taken = |name: &str| {
            self.players
                .iter()
                .any(|p| p.name.eq_ignore_ascii_case(name))
        };
        std::iter::once(base.clone())
            .chain((2..).map(|number| format!("{base}{number}")))
            .find(|name| !is_taken(name))
            .unwrap_or(base)
    }

    fn act(&mut self, index: usize, message: ToServer) {
        let player = &mut self.players[index];
        match message {
            ToServer::Join { .. } => {}
            ToServer::Move {
                position,
                yaw,
                pitch,
            } => player.move_to(position, yaw, pitch),
            ToServer::Break { block } => {
                if player.can_reach(block) && self.world.block(block).is_breakable() && block.y > 0
                {
                    self.break_block(block);
                }
            }
            ToServer::Place { block, slot } => self.place(index, block, slot),
            ToServer::Swing { target } => {
                player.swings = player.swings.wrapping_add(1);
                if target != NO_TARGET {
                    self.attack(index, target);
                }
            }
        }
    }

    fn break_block(&mut self, position: IVec3) {
        let block = self.world.block(position);
        // Water doesn't flow, but it fills the holes next to it.
        let around = [IVec3::Y, IVec3::X, IVec3::NEG_X, IVec3::Z, IVec3::NEG_Z];
        let floods = around
            .iter()
            .any(|side| self.world.block(position + side) == Block::Water);
        self.set_block(position, if floods { Block::Water } else { Block::Air });
        self.drop_item(block, position);
        // Plants can't float.
        if self.world.block(position + IVec3::Y).is_plant() {
            self.break_block(position + IVec3::Y);
        }
    }

    fn drop_item(&mut self, block: Block, place: IVec3) {
        if self.items.len() < MAX_ITEMS {
            let id = self.new_id();
            self.items.push(Item::new(id, block, place));
        }
    }

    fn new_id(&mut self) -> u32 {
        self.next_id = self.next_id.checked_add(1).unwrap_or(FIRST_ENTITY_ID);
        self.next_id
    }

    fn place(&mut self, index: usize, position: IVec3, slot: u8) {
        let player = &self.players[index];
        let Some(block) = player.held(slot) else {
            return;
        };
        let below = self.world.block(position - IVec3::Y);
        let in_the_way = block.is_solid()
            && self
                .players
                .iter()
                .any(|p| p.body.touches(p.body.position, position));
        if player.can_reach(position)
            && self.world.block(position).is_replaceable()
            && !in_the_way
            && (!block.is_plant() || below.is_opaque())
            && self.set_block(position, block)
        {
            self.players[index].take(slot);
        }
    }

    /// Changes the world for everyone, and forever.
    fn set_block(&mut self, position: IVec3, block: Block) -> bool {
        if !self.world.set_block(position, block) {
            return false;
        }
        if let Err(error) = self.save.record(position, block) {
            log::error!("cannot save a block: {error}");
        }
        let column = world::split(position).0.xz();
        for player in &mut self.players {
            if player.sent.contains(&column) {
                player.send(ToClient::Block { position, block });
            }
        }
        true
    }

    fn attack(&mut self, attacker: usize, target: u32) {
        let from = self.players[attacker].body.position;
        let Some(victim) = self.players.iter().position(|p| p.id == target) else {
            return;
        };
        let distance = from.distance(self.players[victim].body.position);
        if victim != attacker && distance < REACH + 1.5 {
            self.hurt_player(victim, PLAYER_DAMAGE, from);
        }
    }

    fn hurt_player(&mut self, index: usize, damage: u8, from: DVec3) {
        let spawn = self.spawn;
        let player = &mut self.players[index];
        player.hurts = player.hurts.wrapping_add(1);
        player.health = player.health.saturating_sub(damage);
        if player.health == 0 {
            log::info!("{} died", player.name);
            player.health = MAX_HEALTH;
            player.teleport(spawn);
        } else {
            let away = (player.body.position - from)
                .with_y(0.0)
                .normalize_or_zero();
            player.send(ToClient::Push {
                velocity: away * 7.0 + DVec3::Y * 4.0,
            });
        }
        player.send(ToClient::Health {
            health: player.health,
        });
    }

    pub fn tick(&mut self, seconds: f64) {
        while let Some((position, mut column)) = self.pool.finished() {
            self.generating.remove(&position);
            self.save.apply(position, &mut column);
            self.world.columns.insert(position, column);
        }
        for player in &mut self.players {
            player.tick(seconds);
        }
        self.items
            .retain_mut(|item| item.tick(&self.world, seconds));
        self.pick_up_items();
        self.send_entities();
        self.send_columns();
        self.unload_columns();
        self.remove_gone_players();

        if let Err(error) = self.save.flush() {
            log::error!("cannot save the world: {error}");
        }
        self.since_save += seconds;
        if self.since_save > SECONDS_BETWEEN_SAVES {
            self.save();
        }
    }

    fn pick_up_items(&mut self) {
        self.items.retain(|item| {
            let close = |player: &&mut Player| {
                let feet = player.body.position;
                let height = (item.body.position.y - feet.y).clamp(0.0, player.body.height);
                let closest = feet + DVec3::Y * height;
                closest.distance(item.body.position) < PICKUP_DISTANCE
            };
            !(item.can_be_picked_up()
                && self
                    .players
                    .iter_mut()
                    .filter(close)
                    .any(|player| player.give(item.block)))
        });
    }

    fn send_entities(&mut self) {
        let all: Vec<_> = self
            .players
            .iter()
            .map(Player::entity)
            .chain(self.items.iter().map(Item::entity))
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
        for player in &mut self.players {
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
                    }
                } else if !self.pool.is_full() && self.generating.insert(position) {
                    let generator = self.generator;
                    self.pool
                        .run(move || (position, generator.column(position)));
                }
            }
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
    }

    fn remove_gone_players(&mut self) {
        let gone: Vec<Player> = self.players.extract_if(.., |player| player.gone).collect();
        for player in &gone {
            log::info!("{} left", player.name);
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
        self.players
            .iter()
            .for_each(|player| self.save_player(player));
        if let Err(error) = self.save.flush() {
            log::error!("cannot save the world: {error}");
        }
    }
}

fn column_of(position: DVec3) -> IVec2 {
    world::split(position.floor().as_ivec3()).0.xz()
}

/// A bit more than what we send, so that walking back and forth over a border
/// doesn't send the same columns again and again.
fn is_near(position: IVec2, center: IVec2) -> bool {
    (position - center).length_squared() <= (VIEW_COLUMNS + 3).pow(2)
}
