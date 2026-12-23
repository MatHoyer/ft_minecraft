//! Just enough of HTTP to show the map.

use std::{
    fs,
    io::{self, Read, Write},
    net::{TcpListener, TcpStream},
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    thread,
    time::{Duration, Instant, UNIX_EPOCH},
};

use glam::{DVec3, IVec2};

const MAX_CONNECTIONS: usize = 32;
const MAX_REQUEST: usize = 8 * 1024;
/// To ask, then to read the answer.
const PATIENCE: Duration = Duration::from_secs(5);
const HTML: &str = include_str!("map.html");

#[derive(Clone)]
pub struct Page {
    pub folder: PathBuf,
    pub players: Arc<Mutex<Vec<(String, DVec3)>>>,
}

pub fn listen(listener: &TcpListener, page: Page, stop: &AtomicBool) {
    let connections = Arc::new(AtomicUsize::new(0));
    while !stop.load(Ordering::Relaxed) {
        let Ok((stream, _)) = listener.accept() else {
            thread::sleep(Duration::from_millis(20));
            continue;
        };
        if connections.fetch_add(1, Ordering::Relaxed) >= MAX_CONNECTIONS {
            connections.fetch_sub(1, Ordering::Relaxed);
            continue;
        }
        let (page, connections) = (page.clone(), Arc::clone(&connections));
        thread::spawn(move || {
            // Browsers often leave without waiting: nothing to say about it.
            let _ = page.serve(stream);
            connections.fetch_sub(1, Ordering::Relaxed);
        });
    }
}

impl Page {
    fn serve(&self, mut stream: TcpStream) -> io::Result<()> {
        stream.set_nonblocking(false)?;
        stream.set_read_timeout(Some(PATIENCE))?;
        stream.set_write_timeout(Some(PATIENCE))?;
        let request = read_request(&mut stream)?;
        let mut words = request.split_whitespace();
        let path = match (words.next(), words.next()) {
            // What follows the question mark is only for the browser's memory.
            (Some("GET"), Some(path)) => path.split('?').next().unwrap_or(path),
            _ => "",
        };
        let answer = match path {
            "/" => Some(("text/html; charset=utf-8", HTML.into())),
            "/players" => Some(("application/json", self.players().into())),
            "/regions" => Some(("application/json", self.regions()?.into())),
            _ => self.image(path).map(|image| ("image/bmp", image)),
        };
        let (status, (kind, body)) = match answer {
            Some(answer) => ("200 OK", answer),
            None => ("404 Not Found", ("text/plain", b"nothing here".to_vec())),
        };
        // The address of an image changes with it.
        let memory = if kind == "image/bmp" {
            "max-age=604800"
        } else {
            "no-store"
        };
        write!(
            stream,
            "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\n\
             Cache-Control: {memory}\r\nX-Content-Type-Options: nosniff\r\n\
             Connection: close\r\n\r\n",
            body.len()
        )?;
        stream.write_all(&body)
    }

    /// Names only have letters and digits, see `Game::free_name`.
    fn players(&self) -> String {
        let players = self.players.lock().map(|p| p.clone()).unwrap_or_default();
        let players = players.iter().map(|(name, position)| {
            let place = position.floor().as_ivec3();
            format!(r#"["{name}",{},{}]"#, place.x, place.z)
        });
        format!("[{}]", players.collect::<Vec<_>>().join(","))
    }

    /// Which images there are, and when each last changed.
    fn regions(&self) -> io::Result<String> {
        let mut regions = Vec::new();
        for file in fs::read_dir(&self.folder)? {
            let file = file?;
            let Some(region) = file.file_name().to_str().and_then(region_of) else {
                continue;
            };
            let changed = file.metadata()?.modified()?;
            let age = changed.duration_since(UNIX_EPOCH).unwrap_or_default();
            regions.push(format!("[{},{},{}]", region.x, region.y, age.as_millis()));
        }
        Ok(format!("[{}]", regions.join(",")))
    }

    fn image(&self, path: &str) -> Option<Vec<u8>> {
        // Made again from its numbers: no other file can be asked for.
        let region = region_of(path.strip_prefix("/region/")?)?;
        fs::read(super::image_path(&self.folder, region)).ok()
    }
}

fn region_of(name: &str) -> Option<IVec2> {
    let (x, z) = name.strip_suffix(".bmp")?.split_once('_')?;
    Some(IVec2::new(x.parse().ok()?, z.parse().ok()?))
}

fn read_request(stream: &mut TcpStream) -> io::Result<String> {
    let start = Instant::now();
    let mut request = Vec::new();
    let mut part = [0; 1024];
    while !request.windows(4).any(|end| end == b"\r\n\r\n") {
        let count = stream.read(&mut part)?;
        if count == 0 || request.len() > MAX_REQUEST || start.elapsed() > PATIENCE {
            return Err(io::ErrorKind::InvalidData.into());
        }
        request.extend(&part[..count]);
    }
    Ok(String::from_utf8_lossy(&request).into_owned())
}
