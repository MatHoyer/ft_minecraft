use std::{path::Path, process::ExitCode, sync::mpsc};

use protocol::DEFAULT_PORT;
use server::Server;

/// Usage: server [port] [folder] [seed]
fn main() -> ExitCode {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
    let mut arguments = std::env::args().skip(1);
    let port = arguments
        .next()
        .map_or(Ok(DEFAULT_PORT), |port| port.parse());
    let folder = arguments.next().unwrap_or("save".into());
    let seed = arguments.next().map_or(Ok(42), |seed| seed.parse());
    let (Ok(port), Ok(seed)) = (port, seed) else {
        log::error!("usage: server [port] [folder] [seed]");
        return ExitCode::FAILURE;
    };
    match Server::start(&format!("0.0.0.0:{port}"), Path::new(&folder), seed) {
        Ok(server) => {
            log::info!("listening on port {}", server.address.port());
            // Ctrl+C, or Docker stopping us.
            let (stop, stopped) = mpsc::channel();
            if let Err(error) = ctrlc::set_handler(move || _ = stop.send(())) {
                log::error!("cannot stop properly: {error}");
                std::thread::park();
            }
            let _ = stopped.recv();
            log::info!("saving");
            drop(server);
            ExitCode::SUCCESS
        }
        Err(error) => {
            log::error!("cannot start: {error}");
            ExitCode::FAILURE
        }
    }
}
