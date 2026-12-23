mod app;
mod camera;
mod chunks;
mod font;
mod frustum;
mod gpu;
mod mesh;
mod player;
#[cfg(test)]
mod render_tests;
mod renderer;
mod sky_light;
mod terrain;
mod textures;
mod ui;

use std::process::ExitCode;

fn main() -> ExitCode {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn,client=info"))
        .init();
    match app::run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            log::error!("{error}");
            ExitCode::FAILURE
        }
    }
}
