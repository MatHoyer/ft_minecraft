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
mod mesh;
mod models;
mod player;
#[cfg(test)]
mod render_tests;
mod renderer;
mod sky_light;
mod synth;
mod terrain;
mod textures;
mod ui;

use std::process::ExitCode;

/// Usage: client [address[:port]] [name]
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
        .unwrap_or("Player".into());
    match app::run(address, &name) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            log::error!("{error}");
            ExitCode::FAILURE
        }
    }
}
