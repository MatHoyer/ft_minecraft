//! Decides everything that happens in the world.

mod animals;
mod atlas;
mod boats;
mod dragon;
mod falling;
mod furnaces;
mod game;
mod hunger;
mod items;
mod monsters;
mod nature;
mod network;
mod orbs;
mod player;
mod pockets;
mod save;
mod shots;
mod stands;
mod trades;

use std::{
    io,
    net::{SocketAddr, TcpListener},
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, RecvTimeoutError},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use atlas::Atlas;
use game::Game;
use network::Event;
use save::Save;

const TICK: Duration = Duration::from_millis(1000 / protocol::TICKS_PER_SECOND as u64);

/// A running server. Dropping it saves the world and stops it.
pub struct Server {
    pub address: SocketAddr,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Server {
    /// `seed` is only used if there is no world in `folder` yet.
    pub fn start(address: &str, folder: &Path, seed: u32) -> io::Result<Self> {
        Self::start_with_map(address, None, folder, seed)
    }

    /// Browsers see the explored land and the players at the address `map`.
    pub fn start_with_map(
        address: &str,
        map: Option<&str>,
        folder: &Path,
        seed: u32,
    ) -> io::Result<Self> {
        let save = Save::open(folder, seed)?;
        let mut game = Game::new(save);
        game.atlas = map
            .map(|address| Atlas::start(address, folder.join("map")))
            .transpose()?;
        if let Some(atlas) = &game.atlas {
            log::info!("the map is on http://localhost:{}", atlas.address.port());
        }
        let listener = TcpListener::bind(address)?;
        listener.set_nonblocking(true)?;
        let address = listener.local_addr()?;
        let stop = Arc::new(AtomicBool::new(false));
        let (sender, events) = mpsc::channel();
        let stop_listening = stop.clone();
        thread::spawn(move || network::listen(listener, sender, stop_listening));
        let stop_game = stop.clone();
        let thread = thread::spawn(move || run(game, &events, &stop_game));
        Ok(Self {
            address,
            stop,
            thread: Some(thread),
        })
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if self
            .thread
            .take()
            .is_some_and(|thread| thread.join().is_err())
        {
            log::error!("the server crashed");
        }
    }
}

fn run(mut game: Game, events: &mpsc::Receiver<Event>, stop: &AtomicBool) {
    let mut next_tick = Instant::now();
    while !stop.load(Ordering::Relaxed) {
        let now = Instant::now();
        if now >= next_tick {
            game.tick(TICK.as_secs_f64());
            // After a freeze, don't try to catch up.
            next_tick = (next_tick + TICK).max(now);
        }
        // Answering right away, not at the next tick, makes the game feel lively.
        match events.recv_timeout(next_tick.saturating_duration_since(now)) {
            Ok(event) => game.handle(event),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => thread::sleep(TICK),
        }
    }
    game.save();
}
