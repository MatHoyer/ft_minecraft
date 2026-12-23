//! The first screen: who are we, and where do we play?

use std::{
    fs::{self, File},
    io::{self, Write},
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver, TryRecvError},
    thread,
};

use server::Server;
use winit::keyboard::KeyCode;

use crate::{connection::Connection, hud, ui::Ui};

const SEED: u32 = 42;
const NAME: usize = 0;
const ADDRESS: usize = 1;
const PASSWORD: usize = 2;
const LONGEST: [usize; 3] = [16, 60, 60];

/// A connection, and the server behind it when playing alone. The order
/// matters: we must leave before the server stops.
pub struct Session {
    pub connection: Connection,
    pub server: Option<Server>,
}

impl Session {
    /// With an empty address, plays alone on a server inside the game.
    pub fn start(address: &str, name: &str, password: &str) -> Result<Self, String> {
        let mut password = password.to_string();
        let (server, address) = if address.is_empty() {
            let folder = data_folder().join("save");
            // Our own world, which we may also open to others with the server.
            password = fs::read_to_string(folder.join("password")).unwrap_or_default();
            let server = Server::start("127.0.0.1:0", &folder, SEED)
                .map_err(|error| format!("Cannot open the world: {error}"))?;
            let address = server.address.to_string();
            (Some(server), address)
        } else {
            (None, with_port(address))
        };
        let key = our_key(&data_folder().join("key")).unwrap_or_else(|error| {
            log::warn!("cannot keep our name for us: {error}");
            String::new()
        });
        let connection = Connection::join(&address, name, password.trim(), &key)
            .map_err(|error| format!("Cannot join {address}: {error}"))?;
        Ok(Self { connection, server })
    }
}

fn with_port(address: &str) -> String {
    if address.contains(':') {
        address.into()
    } else {
        format!("{address}:{}", protocol::DEFAULT_PORT)
    }
}

/// Where the world is kept. A `save` in the current folder comes first.
fn data_folder() -> PathBuf {
    if Path::new("save").is_dir() {
        return PathBuf::new();
    }
    let variable = |name| std::env::var_os(name).map(PathBuf::from);
    let folder = if cfg!(windows) {
        variable("APPDATA")
    } else if cfg!(target_os = "macos") {
        variable("HOME").map(|home| home.join("Library/Application Support"))
    } else {
        variable("XDG_DATA_HOME").or_else(|| Some(variable("HOME")?.join(".local/share")))
    };
    folder.unwrap_or_default().join("ft_minecraft")
}

pub struct Menu {
    fields: [String; 3],
    selected: usize,
    /// Joining can take a while: it is done in the background.
    joining: Option<Receiver<Result<Session, String>>>,
    message: String,
}

impl Menu {
    pub fn new(name: String) -> Self {
        let saved = fs::read_to_string(settings_file()).unwrap_or_default();
        let mut lines = saved.lines().map(String::from);
        Self {
            fields: [
                lines.next().unwrap_or(name),
                lines.next().unwrap_or_default(),
                lines.next().unwrap_or_default(),
            ],
            selected: ADDRESS,
            joining: None,
            message: String::new(),
        }
    }

    pub fn say(&mut self, message: String) {
        self.message = message;
    }

    /// `text` is what the key writes on this keyboard.
    pub fn key(&mut self, key: KeyCode, text: Option<&str>) {
        if self.joining.is_some() {
            return;
        }
        let old_address = self.fields[ADDRESS].clone();
        let field = &mut self.fields[self.selected];
        match key {
            KeyCode::Enter | KeyCode::NumpadEnter => self.join(),
            KeyCode::Tab | KeyCode::ArrowDown => self.selected = (self.selected + 1) % 3,
            KeyCode::ArrowUp => self.selected = (self.selected + 2) % 3,
            KeyCode::Backspace => _ = field.pop(),
            _ => {
                let letters = text.unwrap_or("").chars().filter(char::is_ascii_graphic);
                let room = LONGEST[self.selected].saturating_sub(field.len());
                field.extend(letters.take(room));
            }
        }
        // The password of a server is not for another one.
        if self.fields[ADDRESS] != old_address {
            self.fields[PASSWORD].clear();
        }
    }

    fn join(&mut self) {
        let [name, address, password] = self.fields.clone();
        let file = settings_file();
        let saved = fs::create_dir_all(data_folder())
            .and_then(|()| write_private(&file, &format!("{name}\n{address}\n{password}\n")));
        if let Err(error) = saved {
            log::warn!("cannot remember the settings: {error}");
        }
        self.message = "Joining...".into();
        let (sender, receiver) = mpsc::channel();
        self.joining = Some(receiver);
        thread::spawn(move || _ = sender.send(Session::start(&address, &name, &password)));
    }

    /// Stops waiting. Returns false if there was nothing to stop.
    pub fn cancel(&mut self) -> bool {
        self.message.clear();
        self.joining.take().is_some()
    }

    /// The game to play, once it is ready.
    pub fn joined(&mut self) -> Option<Session> {
        let result = match self.joining.as_ref()?.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => Err("Cannot start the game".into()),
        };
        self.joining = None;
        self.message.clear();
        result.map_err(|error| self.message = error).ok()
    }

    pub fn ui(&self, (width, height): (u32, u32)) -> Ui {
        let mut ui = Ui::new(width, height);
        let line = |index: usize, label: &str, hint: &str| {
            let text = match index {
                PASSWORD => &"*".repeat(self.fields[index].len()),
                _ => &self.fields[index],
            };
            let cursor = if index == self.selected { "_" } else { "" };
            let hint = if text.is_empty() { hint } else { "" };
            format!("{label}: {text}{cursor} {hint}")
        };
        let lines = [
            "ft_minecraft".into(),
            String::new(),
            line(NAME, "Name", ""),
            line(ADDRESS, "Server", "(empty: play alone)"),
            line(PASSWORD, "Password", "(if the server has one)"),
            String::new(),
            "Enter: play   Tab: next line   Escape: quit".into(),
            String::new(),
            self.message.clone(),
        ];
        hud::centered(&mut ui, 100.0, &lines);
        ui
    }
}

/// What proves to servers that our name is ours, made the first time.
///
/// shortcut: every server gets the same one, so a dishonest host could pass for
/// us elsewhere. Sign a challenge instead if strangers ever host.
fn our_key(file: &Path) -> io::Result<String> {
    match fs::read_to_string(file) {
        Ok(key) if !key.trim().is_empty() => return Ok(key.trim().into()),
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
        _ => {}
    }
    let mut bytes = [0; 16];
    getrandom::fill(&mut bytes).map_err(io::Error::other)?;
    let key = format!("{:032x}", u128::from_le_bytes(bytes));
    if let Some(folder) = file.parent() {
        fs::create_dir_all(folder)?;
    }
    write_private(file, &key)?;
    Ok(key)
}

/// Writes what the other users of this computer should not read.
fn write_private(path: &Path, text: &str) -> io::Result<()> {
    let mut file = File::create(path)?;
    #[cfg(unix)]
    file.set_permissions(std::os::unix::fs::PermissionsExt::from_mode(0o600))?;
    file.write_all(text.as_bytes())
}

fn settings_file() -> PathBuf {
    data_folder().join("settings")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn menu() -> Menu {
        Menu {
            fields: Default::default(),
            selected: ADDRESS,
            joining: None,
            message: String::new(),
        }
    }

    #[test]
    fn typing_fills_the_selected_line() {
        let mut menu = menu();
        for letter in ["a", ".", "b", " ", "\u{e9}", "c"] {
            menu.key(KeyCode::KeyA, Some(letter));
        }
        menu.key(KeyCode::Backspace, Some("\u{8}"));
        menu.key(KeyCode::ArrowUp, None);
        for _ in 0..50 {
            menu.key(KeyCode::KeyA, Some("x"));
        }
        assert_eq!(menu.fields[ADDRESS], "a.b");
        assert_eq!(menu.fields[NAME], "x".repeat(16));
        menu.key(KeyCode::ArrowUp, None);
        menu.key(KeyCode::KeyA, Some("p"));
        assert_eq!(menu.fields[PASSWORD], "p");
        menu.key(KeyCode::Tab, Some("\t"));
        assert_eq!(menu.selected, NAME);
    }

    #[test]
    fn failing_to_join_comes_back_with_a_reason() {
        let mut menu = menu();
        let (sender, receiver) = mpsc::channel();
        menu.joining = Some(receiver);
        assert!(menu.joined().is_none() && menu.joining.is_some());
        let _ = sender.send(Err("nobody there".into()));
        assert!(menu.joined().is_none() && menu.joining.is_none());
        assert_eq!(menu.message, "nobody there");
        assert!(!menu.cancel());
    }

    #[test]
    fn our_key_is_made_once() {
        let folder = std::env::temp_dir().join(format!("ft_minecraft_key_{}", std::process::id()));
        let file = folder.join("key");
        let key = our_key(&file).unwrap();
        assert_eq!(key.len(), 32);
        assert_eq!(our_key(&file).unwrap(), key);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = file.metadata().unwrap().permissions().mode();
            assert_eq!(mode & 0o077, 0, "only for us");
        }
        assert_ne!(our_key(&folder.join("other")).unwrap(), key);
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_password_is_only_for_its_server() {
        let mut menu = menu();
        menu.fields = ["Bob", "a.b", "s3cret"].map(String::from);
        menu.key(KeyCode::ArrowUp, None);
        menu.key(KeyCode::KeyA, Some("y"));
        assert_eq!(menu.fields[PASSWORD], "s3cret");
        menu.key(KeyCode::Tab, None);
        menu.key(KeyCode::KeyA, Some("c"));
        assert_eq!(menu.fields[PASSWORD], "");
    }

    #[test]
    fn the_port_is_optional() {
        assert_eq!(with_port("example.org"), "example.org:4242");
        assert_eq!(with_port("10.0.0.1:99"), "10.0.0.1:99");
    }
}
