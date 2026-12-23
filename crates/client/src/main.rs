mod app;
mod camera;
mod chunks;
mod frustum;
mod gpu;
mod mesh;
#[cfg(test)]
mod render_tests;
mod terrain;
mod textures;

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
