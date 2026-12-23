use std::{path::Path, process::ExitCode, sync::mpsc};

use protocol::DEFAULT_PORT;
use server::Server;

/// Usage: server [port] [folder] [seed] [port of the map]
fn main() -> ExitCode {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
    let mut arguments = std::env::args().skip(1);
    let port = arguments
        .next()
        .map_or(Ok(DEFAULT_PORT), |port| port.parse());
    let folder = arguments.next().unwrap_or("save".into());
    let seed = arguments.next().map_or(Ok(42), |seed| seed.parse());
    let map = arguments.next().map(|port| port.parse::<u16>()).transpose();
    let (Ok(port), Ok(seed), Ok(map)) = (port, seed, map) else {
        log::error!("usage: server [port] [folder] [seed] [port of the map]");
        return ExitCode::FAILURE;
    };
    let address = |port: u16| format!("0.0.0.0:{port}");
    let map_address = map.map(address);
    let folder = Path::new(&folder);
    match Server::start_with_map(&address(port), map_address.as_deref(), folder, seed) {
        Ok(server) => {
            log::info!("listening on port {}", server.address.port());
            if !folder.join("password").exists() {
                log::info!(
                    "no `password` file in {}: anyone can join",
                    folder.display()
                );
            }
            if !folder.join("operators").exists() {
                log::info!("no `operators` file there: nobody can use commands");
            }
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
