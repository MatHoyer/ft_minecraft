use std::{
    collections::HashSet,
    time::{Duration, Instant},
};

use glam::{DVec3, IVec3, Mat4, Vec3};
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
    particles::Particles,
    player::Player,
    synth::Effect,
    terrain::Terrain,
    ui::Ui,
};

/// Time between two hits, or placed blocks, while holding the button.
const SECONDS_PER_ACTION: f64 = 0.25;
/// Between a broken block and the start of the next one.
const SECONDS_AFTER_BREAK: f64 = 0.12;
const SWING_SECONDS: f64 = 0.3;
/// Pressing forward twice this fast sprints.
const DOUBLE_PRESS: Duration = Duration::from_millis(300);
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
    /// The block we are breaking, and for how many seconds.
    digging: Option<(IVec3, f64)>,
    particles: Particles,
    last_forward: Option<Instant>,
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
            health: MAX_HEALTH,
            hurt: 0.0,
            held_keys: HashSet::new(),
            held_button: None,
            until_action: 0.0,
            until_move: 0.0,
            digging: None,
            particles: Particles::default(),
            last_forward: None,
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
        let before = self.player.body.position;
        self.player
            .update(&self.terrain.world, &self.held_keys, seconds);
        self.creatures.update(seconds);
        self.play_steps(self.player.body.position - before);
        self.sway = self.player.bob(self.step, seconds);
        self.particles.update(&self.terrain.world, seconds);
        self.terrain
            .update(device, chunks, self.player.body.position);

        self.hurt -= seconds;
        self.swing -= seconds;
        self.until_action -= seconds;
        self.dig(seconds);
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
            ToClient::Block { position, block } => {
                let before = self.terrain.world.block(position);
                if before.is_breakable() && !block.is_breakable() {
                    self.particles
                        .burst(position, before, self.sky_at(position.as_dvec3()));
                }
                self.terrain.set_block(position, block);
            }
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
        if spent >= self.terrain.world.block(hit.block).hardness() {
            self.connection.send(ToServer::Break { block: hit.block });
            // Negative: a short pause, during which the server answers.
            self.digging = Some((hit.block, -SECONDS_AFTER_BREAK));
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
                    let out = (hit.before - hit.block).as_dvec3();
                    let face = hit.block.as_dvec3() + 0.5 + out * 0.55;
                    let block = self.terrain.world.block(hit.block);
                    let sky = self.sky_at(hit.before.as_dvec3());
                    self.particles.chip(face, out, block, sky);
                    self.audio.play(Effect::Step, Some(face), 0.7);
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
            if key == KeyCode::KeyW {
                self.player.sprinting = false;
            }
            return;
        }
        self.held_keys.insert(key);
        if key == KeyCode::KeyW {
            let now = Instant::now();
            let last = self.last_forward.replace(now);
            self.player.sprinting = last.is_some_and(|last| now - last < DOUBLE_PRESS);
        }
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
            KeyCode::F4 => self.player.subject_speeds = !self.player.subject_speeds,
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
            boxes.outline(hit.block, corner);
            if let Some((block, spent)) = self.digging
                && block == hit.block
                && spent > 0.0
            {
                let broken = spent / self.terrain.world.block(block).hardness();
                boxes.cracks(block, corner, broken, self.sky_at(hit.before.as_dvec3()));
            }
        }
        let held = self
            .inventory
            .get(self.selected)
            .filter(|slot| slot.count > 0)
            .map(|slot| slot.block);
        let swing = 1.0 - (self.swing.max(0.0) / SWING_SECONDS) as f32;
        boxes.hand(
            camera.eyes_matrix() * Mat4::from_translation(self.sway),
            held,
            swing,
            self.sky_at(camera.position),
        );
        for particle in &self.particles.all {
            boxes.particle(particle, corner);
        }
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
