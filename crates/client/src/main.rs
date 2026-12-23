mod app;
mod audio;
mod camera;
mod chunks;
mod connection;
mod creatures;
mod font;
mod frustum;
mod game;
mod gpu;
mod hud;
mod lamp_light;
#[cfg(test)]
mod long_test;
mod map;
mod menu;
mod mesh;
mod models;
mod particles;
mod player;
#[cfg(test)]
mod render_tests;
mod renderer;
mod sky;
mod sky_light;
mod synth;
mod terrain;
mod textures;
mod ui;
mod weather;

use std::process::ExitCode;

/// Usage: client [address[:port]] [name]
/// Without an address, starts with the menu.
fn main() -> ExitCode {
    env_logger::Builder::from_env(
        env_logger::Env::default().default_filter_or("warn,client=info,server=info"),
    )
    .init();
    let mut arguments = std::env::args().skip(1);
    let address = arguments.next();
    let name = arguments
        .next()
        .or_else(|| std::env::var("USER").ok())
        .or_else(|| std::env::var("USERNAME").ok())
        .unwrap_or("Player".into());
    match app::run(address, name) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            log::error!("{error}");
            // Started with a double click, the window would close before we can read.
            if cfg!(windows) {
                eprintln!("Press Enter to close");
                let _ = std::io::stdin().read_line(&mut String::new());
            }
            ExitCode::FAILURE
        }
    }
}
