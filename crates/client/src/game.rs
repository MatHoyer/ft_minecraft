use std::{collections::HashSet, time::Duration};

use glam::{DVec3, IVec3};
use protocol::{INVENTORY_SLOTS, MAX_HEALTH, NO_TARGET, Noise, REACH, Stack, ToClient, ToServer};
use winit::{event::MouseButton, keyboard::KeyCode};
use world::{Block, Hit};

use crate::{
    audio::Audio,
    chunks::{Chunks, Stats},
    connection::Connection,
    creatures::{Creatures, STEPS_PER_BLOCK, crosses_step},
    hud,
    models::Boxes,
    player::Player,
    synth::Effect,
    terrain::Terrain,
    ui::Ui,
};

/// Time between two broken or placed blocks while holding the button.
const SECONDS_PER_ACTION: f64 = 0.25;
const SWING_SECONDS: f64 = 0.3;
const SECONDS_PER_MOVE: f64 = 1.0 / protocol::TICKS_PER_SECOND as f64;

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
    health: u8,
    /// Seconds left of the red flash after being hit.
    hurt: f64,
    /// Physical positions, so WASD is ZQSD on an AZERTY keyboard.
    held_keys: HashSet<KeyCode>,
    held_button: Option<MouseButton>,
    /// Seconds before the next one.
    until_action: f64,
    until_move: f64,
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
            health: MAX_HEALTH,
            hurt: 0.0,
            held_keys: HashSet::new(),
            held_button: None,
            until_action: 0.0,
            until_move: 0.0,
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
        let before = self.player.body.position;
        self.player
            .update(&self.terrain.world, &self.held_keys, seconds);
        self.creatures.update(seconds);
        self.play_steps(self.player.body.position - before);
        self.terrain
            .update(device, chunks, self.player.body.position);

        self.hurt -= seconds;
        self.swing -= seconds;
        self.until_action -= seconds;
        if let Some(button) = self.held_button
            && self.until_action <= 0.0
        {
            self.until_action = SECONDS_PER_ACTION;
            self.act(button);
        }
        self.until_move -= seconds;
        if self.until_move <= 0.0 {
            self.until_move = SECONDS_PER_MOVE;
            self.connection.send(ToServer::Move {
                position: self.player.body.position,
                yaw: self.player.camera.yaw,
                pitch: self.player.camera.pitch,
            });
        }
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
            let is_wet = self.terrain.world.block(feet) == Block::Water;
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
            ToClient::Column { position, column } => self.terrain.insert(position, column),
            ToClient::Unload { position } => self.terrain.remove(chunks, position),
            ToClient::Block { position, block } => self.terrain.set_block(position, block),
            ToClient::Entities { entities } => self.creatures.receive(entities),
            ToClient::Inventory { slots } => self.inventory = slots,
            ToClient::Health { health } => {
                if health < self.health {
                    self.hurt = 0.3;
                }
                self.health = health;
            }
            ToClient::Teleport { position } => self.player.teleport(position),
            ToClient::Push { velocity } => self.player.body.velocity += velocity,
            ToClient::Players { names } => self.names = names,
            ToClient::Biome { number } => self.audio.enter_biome(number),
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
                };
                self.audio.play(effect, Some(position), 0.8);
            }
        }
    }

    fn act(&mut self, button: MouseButton) {
        let creature = self.pointed_creature();
        match (button, self.pointed_block()) {
            (MouseButton::Left, hit) => {
                self.swing = SWING_SECONDS;
                self.connection.send(ToServer::Swing {
                    target: creature.unwrap_or(NO_TARGET),
                });
                if let (None, Some(hit)) = (creature, hit) {
                    self.connection.send(ToServer::Break { block: hit.block });
                }
            }
            (MouseButton::Right, Some(hit)) => {
                self.swing = SWING_SECONDS;
                // Plants are replaced, not built upon.
                let replaces = self.terrain.world.block(hit.block).is_replaceable();
                self.connection.send(ToServer::Place {
                    block: if replaces { hit.block } else { hit.before },
                    slot: self.selected as u8,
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

    /// Only if no block is in front.
    fn pointed_creature(&self) -> Option<u32> {
        let camera = &self.player.camera;
        let reach = self.pointed_block().map_or(REACH, |hit| hit.distance);
        let pointed = self
            .creatures
            .pointed(camera.position, camera.look(), reach);
        pointed.map(|(id, _)| id)
    }

    pub fn mouse_button(&mut self, button: MouseButton, pressed: bool) {
        if pressed {
            self.held_button = Some(button);
            self.until_action = 0.0;
        } else if self.held_button == Some(button) {
            self.held_button = None;
        }
    }

    pub fn scroll(&mut self, amount: f32) {
        let step = if amount > 0.0 { INVENTORY_SLOTS - 1 } else { 1 };
        if amount != 0.0 {
            self.selected = (self.selected + step) % INVENTORY_SLOTS;
        }
    }

    pub fn key(&mut self, key: KeyCode, pressed: bool) {
        if !pressed {
            self.held_keys.remove(&key);
            return;
        }
        self.held_keys.insert(key);
        const DIGITS: [KeyCode; INVENTORY_SLOTS] = [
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
            KeyCode::KeyF => self.player.flying = !self.player.flying,
            KeyCode::F3 => self.show_stats = !self.show_stats,
            _ => {
                if let Some(slot) = DIGITS.iter().position(|digit| *digit == key) {
                    self.selected = slot;
                }
            }
        }
    }

    pub fn release_everything(&mut self) {
        self.held_keys.clear();
        self.held_button = None;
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
            boxes.outline(hit.block, corner);
        }
        let held = self
            .inventory
            .get(self.selected)
            .filter(|slot| slot.count > 0)
            .map(|slot| slot.block);
        let swing = 1.0 - (self.swing.max(0.0) / SWING_SECONDS) as f32;
        boxes.hand(
            camera.eyes_matrix(),
            held,
            swing,
            self.sky_at(camera.position),
        );
        boxes.start_shadows();
        for creature in self.creatures.0.values() {
            boxes.creature(creature, corner, self.sky_at(creature.position));
        }
        boxes
    }

    /// Light for things that move: dark with a roof above, bright otherwise.
    fn sky_at(&self, position: DVec3) -> u8 {
        let block = position.floor().as_ivec3();
        let is_covered = (1..40)
            .map(|y| block + IVec3::Y * y)
            .any(|above| self.terrain.world.block(above).is_opaque());
        if is_covered { 90 } else { 255 }
    }

    pub fn ui(&self, (width, height): (u32, u32), stats: Stats, playing: bool) -> Ui {
        let mut ui = Ui::new(width, height);
        if self.hurt > 0.0 {
            ui.rectangle(0.0, 0.0, ui.width, ui.height, [200, 0, 0, 90]);
        }
        hud::crosshair(&mut ui);
        hud::inventory(&mut ui, &self.inventory, self.selected);
        hud::health(&mut ui, self.health, self.inventory.len());
        if self.show_stats {
            let position = self.player.body.position.floor();
            let lines = [
                format!("{:.0} FPS", 1.0 / self.frame_seconds),
                format!("{} triangles", stats.triangles),
                format!("{} cubes", stats.cubes),
                format!("{} chunks", stats.chunks),
                format!("x {} y {} z {}", position.x, position.y, position.z),
            ];
            hud::lines(&mut ui, &lines);
        }
        if self.held_keys.contains(&KeyCode::Tab) {
            hud::players(&mut ui, &self.names);
        }
        if !playing {
            hud::message(&mut ui, "Click to play, Escape for the menu");
        }
        ui
    }
}
