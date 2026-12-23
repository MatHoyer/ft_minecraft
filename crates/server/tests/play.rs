//! Plays on a real server, over the network.

use std::{
    net::TcpStream,
    path::PathBuf,
    time::{Duration, Instant},
};

use glam::{DVec3, IVec2, IVec3, Vec3Swizzles};
use protocol::{Click, EntityKind, MAX_SERVER_MESSAGE, NO_TARGET, ToClient, ToServer};
use server::Server;
use world::{Block, World};

/// An empty folder, deleted at the end.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("ft_minecraft_{name}_{}", std::process::id()));
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

struct Client {
    stream: TcpStream,
    id: u32,
    position: DVec3,
    world: World,
    names: Vec<String>,
    inventory: Vec<(Block, u32)>,
    others: Vec<protocol::Entity>,
    health: u8,
    biome: Option<u8>,
    /// Commands we were not allowed.
    refusals: u32,
}

impl Client {
    fn join(server: &Server, name: &str) -> Self {
        let stream = TcpStream::connect(server.address).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(8)))
            .unwrap();
        let mut client = Self {
            stream,
            id: 0,
            position: DVec3::ZERO,
            world: World::default(),
            names: Vec::new(),
            inventory: Vec::new(),
            others: Vec::new(),
            health: 0,
            biome: None,
            refusals: 0,
        };
        client.say(ToServer::Join {
            version: protocol::VERSION,
            name: name.into(),
        });
        client.wait("to be welcomed", |client| client.id != 0);
        client
    }

    fn say(&mut self, message: ToServer) {
        protocol::send(&mut self.stream, &message).unwrap();
    }

    /// Reads messages until something happens.
    fn wait(&mut self, what: &str, happened: impl Fn(&Self) -> bool) {
        let start = Instant::now();
        while !happened(self) {
            assert!(start.elapsed() < Duration::from_secs(8), "waited {what}");
            match protocol::receive(&mut self.stream, MAX_SERVER_MESSAGE).unwrap() {
                ToClient::Welcome { id, position } => (self.id, self.position) = (id, position),
                ToClient::Goodbye { reason } => panic!("thrown out: {reason}"),
                ToClient::Column { position, column } => {
                    self.world.columns.insert(position, column);
                }
                ToClient::Unload { position } => {
                    self.world.columns.remove(&position);
                }
                ToClient::Block { position, block } => {
                    assert!(self.world.set_block(position, block));
                }
                ToClient::Entities { mut entities } => {
                    // Animals live near the start, which is not what we test.
                    entities.retain(|e| {
                        matches!(e.kind, EntityKind::Player { .. } | EntityKind::Item { .. })
                    });
                    self.others = entities;
                }
                ToClient::Inventory { slots } => {
                    self.inventory = slots.iter().map(|s| (s.block, s.count)).collect();
                }
                ToClient::Health { health } => self.health = health,
                ToClient::Teleport { position } => self.position = position,
                ToClient::Push { .. } | ToClient::Sound { .. } | ToClient::Furnace { .. } => {}
                ToClient::Time { .. }
                | ToClient::Spawn { .. }
                | ToClient::Weather { .. }
                | ToClient::Lightning { .. }
                | ToClient::Hunger { .. }
                | ToClient::Mode { .. }
                | ToClient::Message { .. } => {}
                ToClient::Breath { .. }
                | ToClient::Burn { .. }
                | ToClient::Sign { .. }
                | ToClient::AskSign { .. }
                | ToClient::Ride { .. }
                | ToClient::Effects { .. }
                | ToClient::Splash { .. }
                | ToClient::Boss { .. } => {}
                ToClient::Offers { .. } | ToClient::Experience { .. } => {}
                ToClient::Said { line } => self.refusals += line.contains("operator") as u32,
                ToClient::Biome { number } => self.biome = Some(number),
                ToClient::Players { names } => self.names = names,
            }
        }
    }

    fn column(&self) -> IVec2 {
        world::split(self.position.as_ivec3()).0.xz()
    }

    /// The highest solid block one step away from the player.
    fn ground(&mut self) -> IVec3 {
        let column = self.column();
        self.wait("for the ground", |client| {
            client.world.neighbourhood(column).is_some()
        });
        let feet = self.position.floor().as_ivec3() + IVec3::X;
        (-3..4)
            .rev()
            .map(|y| feet + IVec3::Y * y)
            .find(|position| self.world.block(*position).is_breakable())
            .unwrap()
    }
}

#[test]
fn blocks_are_shared_picked_up_placed_and_saved() {
    let folder = Folder::new("blocks");
    let server = Server::start("127.0.0.1:0", &folder.0, 7).unwrap();
    let mut alice = Client::join(&server, "Alice");
    let mut bob = Client::join(&server, "Bob");
    let block = alice.ground();
    bob.ground();
    let kind = alice.world.block(block).drop();
    alice.wait("to know her biome", |c| c.biome.is_some());

    alice.say(ToServer::Break { block });
    alice.wait("to see the hole", |c| !c.world.block(block).is_solid());
    bob.wait("to see the hole", |c| !c.world.block(block).is_solid());
    // One of them takes it: they stand at the same place.
    let taken = |c: &Client| c.inventory.first().is_some_and(|slot| slot.1 == 1);
    alice.say(ToServer::Move {
        position: alice.position,
        yaw: 0.0,
        pitch: 0.0,
    });
    alice.wait("to pick it up", taken);
    assert_eq!(alice.inventory[0].0, kind);

    // Too far, then right.
    let far = block + IVec3::X * 20;
    alice.say(ToServer::Break { block: far });
    alice.say(ToServer::Place {
        block: far + IVec3::Y * 9,
        slot: 0,
        against: far,
        is_high: false,
    });
    alice.say(ToServer::Place {
        block,
        slot: 0,
        against: block - IVec3::Y,
        is_high: false,
    });
    bob.wait("to see the block", |c| c.world.block(block) == kind);
    alice.wait("to lose it", |c| c.inventory[0].1 == 0);
    alice.say(ToServer::Break { block });
    alice.wait("to pick it up again", taken);

    drop((alice, bob, server));
    let server = Server::start("127.0.0.1:0", &folder.0, 99).unwrap();
    let mut alice = Client::join(&server, "Alice");
    alice.wait("for her things", taken);
    let column = alice.column();
    alice.wait("for the ground", |c| c.world.columns.contains_key(&column));
    assert!(
        !alice.world.block(block).is_solid(),
        "the hole was forgotten"
    );
}

#[test]
fn five_players_see_each_other_fight_and_leave() {
    let folder = Folder::new("five");
    let server = Server::start("127.0.0.1:0", &folder.0, 7).unwrap();
    let mut clients: Vec<Client> = (0..5)
        .map(|_| Client::join(&server, "../Same name"))
        .collect();
    let first = clients[0].id;
    let mut last = clients.pop().unwrap();
    last.wait("for the others", |c| {
        c.others.len() == 4 && c.names.len() == 5
    });
    let mut names = last.names.clone();
    names.dedup();
    assert_eq!(names[0], "Samename");
    assert_eq!(names.len(), 5);
    assert!(matches!(last.others[0].kind, EntityKind::Player { .. }));

    last.say(ToServer::Swing { target: NO_TARGET });
    last.say(ToServer::Swing { target: first });
    let id = last.id;
    clients[0].wait("to be hit", |c| c.health == 16);
    clients[0].wait("to see the arm move", |c| {
        c.others
            .iter()
            .any(|other| other.id == id && other.swings == 2)
    });
    for _ in 0..4 {
        last.say(ToServer::Swing { target: first });
    }
    clients[0].wait("to die and come back", |c| c.health == 4);
    clients[0].wait("to die and come back", |c| c.health == 20);

    drop(clients);
    last.wait("for the others to leave", |c| c.names.len() == 1);
}

#[test]
fn cheaters_and_nonsense_change_nothing() {
    let folder = Folder::new("cheat");
    let server = Server::start("127.0.0.1:0", &folder.0, 7).unwrap();
    let mut good = Client::join(&server, "Good");
    let home = good.position;
    let far = home + DVec3::X * 5000.0;
    good.position = far;
    good.say(ToServer::Move {
        position: far,
        yaw: 0.0,
        pitch: 0.0,
    });
    good.wait("to be put back", |c| c.position == home);

    // Not even a valid message: only this client is thrown out.
    let mut bad = Client::join(&server, "Bad");
    std::io::Write::write_all(&mut bad.stream, &[255; 64]).unwrap();
    good.wait("for the bad one to come", |c| c.names.len() == 2);
    good.wait("for the bad one to go", |c| c.names.len() == 1);
    good.ground();
}

#[test]
fn things_are_held_thrown_and_taken_by_a_friend() {
    let folder = Folder::new("throw");
    let server = Server::start("127.0.0.1:0", &folder.0, 7).unwrap();
    let mut alice = Client::join(&server, "Alice");
    let block = alice.ground();
    let kind = alice.world.block(block).drop();
    alice.say(ToServer::Break { block });
    alice.wait("to pick it up", |c| {
        c.inventory.first().is_some_and(|slot| slot.1 == 1)
    });
    // Only then, or it could have been taken by Bob.
    let mut bob = Client::join(&server, "Bob");
    for slot in [0, 4] {
        let click = Click::Left {};
        alice.say(ToServer::Click { slot, click });
    }
    alice.say(ToServer::Hold { slot: 4 });
    bob.wait("to see what she holds", |c| {
        c.others
            .iter()
            .any(|other| matches!(other.kind, EntityKind::Player { held, .. } if held == kind))
    });
    alice.wait("to have moved it", |c| c.inventory[4] == (kind, 1));
    // Up: it falls back on both, who stand at the same place.
    alice.say(ToServer::Move {
        position: alice.position,
        yaw: 0.0,
        pitch: 1.5,
    });
    alice.say(ToServer::Drop { slot: 4 });
    alice.say(ToServer::Drop { slot: 4 });
    alice.say(ToServer::Drop { slot: 250 });
    alice.wait("to have thrown it", |c| c.inventory[4].1 == 0);
    drop(alice);
    bob.wait("to take it", |c| {
        c.inventory.first().is_some_and(|slot| *slot == (kind, 1))
    });
}

/// Tunnels make everyone look like they are on this computer.
#[test]
fn commands_are_free_alone_but_not_on_an_open_server() {
    for (address, is_free) in [("127.0.0.1:0", true), ("0.0.0.0:0", false)] {
        let folder = Folder::new(if is_free { "alone" } else { "open" });
        let mut server = Server::start(address, &folder.0, 7).unwrap();
        server.address.set_ip([127, 0, 0, 1].into());
        let has_diamond = |c: &Client| c.inventory.iter().any(|slot| slot.0 == Block::Diamond);
        let ask = |name: &str| {
            let mut client = Client::join(&server, name);
            let text = "/give diamond 1".into();
            client.say(ToServer::Say { text });
            client.wait("for an answer", |c| c.refusals > 0 || has_diamond(c));
            has_diamond(&client)
        };
        assert_eq!(ask("Bob"), is_free, "{address}");
        std::fs::write(folder.0.join("operators"), "Alice\n").unwrap();
        assert!(ask("Alice"));
    }
}
