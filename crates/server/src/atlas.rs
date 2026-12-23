//! The map of the world, for browsers: images of what players explored, and a
//! small web page that shows them.

mod web;

use std::{
    collections::{HashMap, HashSet},
    fs, io,
    net::{SocketAddr, TcpListener},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, Sender},
    },
    thread::{self, JoinHandle},
};

use glam::{DVec3, IVec2, IVec3};
use world::{Block, CHUNK_SIZE, Column, Realm, WORLD_HEIGHT, World};

use crate::save::replace_file;

/// Blocks per side of an image.
const REGION: i32 = 256;
const HEADER: usize = 54;
/// What nobody saw yet. Blue comes first in these images.
const UNKNOWN: [u8; 3] = [34, 28, 24];
const SECONDS_BETWEEN_PAINTINGS: f64 = 3.0;
const SECONDS_BETWEEN_PLAYERS: f64 = 1.0;

/// Seen from above.
struct Painting {
    column: IVec2,
    /// Three bytes for each block, x first.
    pixels: Vec<u8>,
}

/// A column to paint, and the one north of it for the shadows.
type Order = (IVec2, Column, Option<Column>);

/// Dropping it finishes the images and stops the page.
pub struct Atlas {
    pub address: SocketAddr,
    orders: Option<Sender<Order>>,
    painter: Option<JoinHandle<()>>,
    players: Arc<Mutex<Vec<(String, DVec3)>>>,
    stop: Arc<AtomicBool>,
    changed: HashSet<IVec2>,
    since_painting: f64,
    since_players: f64,
}

impl Atlas {
    /// The images go in `folder`.
    pub fn start(address: &str, folder: PathBuf) -> io::Result<Self> {
        fs::create_dir_all(&folder)?;
        let listener = TcpListener::bind(address)?;
        listener.set_nonblocking(true)?;
        let address = listener.local_addr()?;
        let stop = Arc::new(AtomicBool::new(false));
        let players = Arc::default();
        let (orders, queue) = mpsc::channel();
        let page = web::Page {
            folder: folder.clone(),
            players: Arc::clone(&players),
        };
        let stop_page = stop.clone();
        thread::spawn(move || web::listen(&listener, page, &stop_page));
        let painter = thread::spawn(move || paint_all(&queue, &folder));
        Ok(Self {
            address,
            orders: Some(orders),
            painter: Some(painter),
            players,
            stop,
            changed: HashSet::new(),
            since_painting: 0.0,
            since_players: SECONDS_BETWEEN_PLAYERS,
        })
    }

    /// This column has to be painted again.
    pub fn touch(&mut self, column: IVec2) {
        // Only the top of the overworld is worth seeing from above.
        if Realm::at(column.x * CHUNK_SIZE) == Realm::Overworld {
            self.changed.insert(column);
        }
    }

    pub fn tick<'a>(
        &mut self,
        world: &World,
        players: impl Iterator<Item = (&'a str, DVec3)>,
        seconds: f64,
    ) {
        self.since_players += seconds;
        if self.since_players >= SECONDS_BETWEEN_PLAYERS {
            self.since_players = 0.0;
            let visible = players
                .filter(|(_, position)| Realm::at(position.x as i32) == Realm::Overworld)
                .map(|(name, position)| (name.to_owned(), position))
                .collect();
            if let Ok(mut players) = self.players.lock() {
                *players = visible;
            }
        }
        self.since_painting += seconds;
        if self.since_painting >= SECONDS_BETWEEN_PAINTINGS {
            self.since_painting = 0.0;
            self.order(world);
        }
    }

    /// Asks for all that changed.
    pub fn order(&mut self, world: &World) {
        for position in self.changed.drain() {
            let north = world.columns.get(&(position - IVec2::Y)).cloned();
            if let (Some(column), Some(orders)) = (world.columns.get(&position), &self.orders) {
                let _ = orders.send((position, column.clone(), north));
            }
        }
    }
}

impl Drop for Atlas {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        self.orders = None;
        if let Some(painter) = self.painter.take()
            && painter.join().is_err()
        {
            log::error!("the map crashed");
        }
    }
}

fn paint_all(orders: &Receiver<Order>, folder: &Path) {
    while let Ok(first) = orders.recv() {
        // Many columns share an image: write it once.
        let mut regions: HashMap<IVec2, Vec<Painting>> = HashMap::new();
        for (column, blocks, north) in std::iter::once(first).chain(orders.try_iter()) {
            let region = (column * CHUNK_SIZE).div_euclid(IVec2::splat(REGION));
            regions.entry(region).or_default().push(Painting {
                column,
                pixels: paint(&blocks, north.as_ref()),
            });
        }
        for (region, paintings) in regions {
            if let Err(error) = update(&image_path(folder, region), region, &paintings) {
                log::error!("cannot draw the map: {error}");
            }
        }
    }
}

fn image_path(folder: &Path, region: IVec2) -> PathBuf {
    folder.join(format!("{}_{}.bmp", region.x, region.y))
}

fn update(path: &Path, region: IVec2, paintings: &[Painting]) -> io::Result<()> {
    let mut image = match fs::read(path) {
        Ok(image) if image.len() == empty_image().len() => image,
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
        _ => empty_image(),
    };
    let row = CHUNK_SIZE as usize * 3;
    for painting in paintings {
        let corner = painting.column * CHUNK_SIZE - region * REGION;
        for (z, pixels) in painting.pixels.chunks(row).enumerate() {
            let start =
                HEADER + ((corner.y as usize + z) * REGION as usize + corner.x as usize) * 3;
            image[start..start + row].copy_from_slice(pixels);
        }
    }
    replace_file(path, &image)
}

/// The simplest format that browsers show: no compression, rows from the top.
fn empty_image() -> Vec<u8> {
    let pixels = UNKNOWN.repeat((REGION * REGION) as usize);
    let mut image = Vec::with_capacity(HEADER + pixels.len());
    image.extend(b"BM");
    image.extend(((HEADER + pixels.len()) as u32).to_le_bytes());
    image.extend(0u32.to_le_bytes());
    image.extend((HEADER as u32).to_le_bytes());
    image.extend(40u32.to_le_bytes());
    image.extend(REGION.to_le_bytes());
    // Negative: the first row is the top one.
    image.extend((-REGION).to_le_bytes());
    image.extend(1u16.to_le_bytes());
    image.extend(24u16.to_le_bytes());
    image.extend([0; 24]);
    image.extend(pixels);
    image
}

fn paint(column: &Column, north: Option<&Column>) -> Vec<u8> {
    let mut pixels = Vec::with_capacity((CHUNK_SIZE * CHUNK_SIZE * 3) as usize);
    for z in 0..CHUNK_SIZE {
        for x in 0..CHUNK_SIZE {
            let (block, height, depth) = top(column, x, z);
            let behind = match z {
                0 => north.map(|north| top(north, x, CHUNK_SIZE - 1).1),
                _ => Some(top(column, x, z - 1).1),
            };
            let light = if depth > 0 {
                // Darker where it is deep.
                1.0 - depth.min(16) as f32 * 0.025
            } else {
                // Slopes that face north are in the light.
                1.0 + (height - behind.unwrap_or(height)).clamp(-3, 3) as f32 * 0.07
            };
            let [r, g, b] = color(block).map(|part| (part as f32 * light).min(255.0) as u8);
            pixels.extend([b, g, r]);
        }
    }
    pixels
}

/// The highest block that isn't air, how high it is, and how deep if it is water.
fn top(column: &Column, x: i32, z: i32) -> (Block, i32, i32) {
    let at = |y: i32| column[(y / CHUNK_SIZE) as usize].get(IVec3::new(x, y % CHUNK_SIZE, z));
    let mut y = WORLD_HEIGHT - 1;
    while y > 0 {
        if y % CHUNK_SIZE == CHUNK_SIZE - 1 && column[(y / CHUNK_SIZE) as usize].is_only(Block::Air)
        {
            y -= CHUNK_SIZE;
            continue;
        }
        let block = at(y);
        // Grass would hide the color of the ground.
        if block == Block::Air || block.is_plant() && !block.is_crop() {
            y -= 1;
            continue;
        }
        let depth = match block.is_water() {
            true => {
                (0..y)
                    .rev()
                    .take_while(|below| at(*below).is_water())
                    .count() as i32
                    + 1
            }
            false => 0,
        };
        return (block, y, depth);
    }
    (Block::Air, 0, 0)
}

fn color(block: Block) -> [u8; 3] {
    use Block::*;
    match block.material() {
        _ if block.is_water() => [62, 108, 176],
        _ if block.is_lava() => [226, 116, 40],
        _ if block.is_crop() => [186, 172, 84],
        Air => [24, 28, 34],
        Grass => [108, 148, 82],
        JungleGrass => [88, 142, 72],
        SwampGrass => [98, 112, 70],
        SavannaGrass => [168, 158, 98],
        OakLeaves => [74, 110, 56],
        JungleLeaves => [56, 104, 46],
        SequoiaLeaves => [54, 84, 62],
        AcaciaLeaves => [108, 122, 64],
        Dirt | Farmland | WetFarmland => [134, 104, 78],
        Mud | SoulSand => [92, 78, 66],
        Sand | Sandstone | EndStone => [216, 204, 164],
        RedSand => [190, 124, 82],
        RedClay => [158, 84, 62],
        OrangeClay => [186, 118, 70],
        PaleClay => [204, 176, 152],
        _ if block.material() == QuartzBlock => [236, 230, 222],
        EmeraldBlock => [84, 196, 122],
        LapisBlock => [62, 88, 176],
        RedstoneBlock => [178, 48, 40],
        CoalBlock => [38, 38, 42],
        HayBale => [204, 172, 72],
        Snow => [240, 244, 246],
        Ice | PackedIce => [168, 200, 232],
        Cactus => [86, 126, 70],
        OakLog | JungleLog | SequoiaLog | AcaciaLog => [112, 86, 58],
        Planks | CraftingTable | Chest | Door | Bookshelf => [176, 142, 98],
        _ if let Some(color) = block.color() => world::COLORS[color].light,
        _ if let Some((_, color)) = block.dyed() => world::COLORS[color].light,
        Clay => [160, 166, 178],
        _ if block.material() == Bricks => [150, 90, 76],
        Terracotta => [154, 96, 70],
        Tnt => [172, 70, 66],
        Obsidian | EnchantingTable => [44, 36, 60],
        Glowstone | LitFurnace => [240, 200, 116],
        Glass => [190, 214, 220],
        _ => [130, 130, 132],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{Read, Write},
        net::TcpStream,
    };
    use world::Chunk;

    fn ask(address: SocketAddr, path: &str) -> (String, Vec<u8>) {
        let mut stream = TcpStream::connect(address).unwrap();
        write!(stream, "GET {path} HTTP/1.1\r\nHost: map\r\n\r\n").unwrap();
        let mut answer = Vec::new();
        stream.read_to_end(&mut answer).unwrap();
        let end = answer.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
        let head = String::from_utf8(answer[..end].to_vec()).unwrap();
        (head, answer[end + 4..].to_vec())
    }

    #[test]
    fn explored_land_is_shown_with_its_players() {
        let folder = std::env::temp_dir().join(format!("ft_minecraft_map_{}", std::process::id()));
        let mut atlas = Atlas::start("127.0.0.1:0", folder.join("map")).unwrap();
        let mut world = World::default();
        let mut column: Column = std::array::from_fn(|_| Arc::new(Chunk::filled(Block::Air)));
        column[0] = Arc::new(Chunk::filled(Block::Sand));
        let position = IVec2::new(-1, 2);
        world.columns.insert(position, column);
        world.set_block(IVec3::new(-32, 32, 65), Block::Water);
        world.set_block(IVec3::new(-31, 32, 65), Block::TallGrass);
        atlas.touch(position);
        let nether = Realm::Nether.center() as f64;
        let players = [
            ("Steve", DVec3::new(-5.5, 33.0, 70.0)),
            ("Alex", DVec3::X * nether),
        ];
        atlas.tick(&world, players.into_iter(), SECONDS_BETWEEN_PAINTINGS);
        // The image comes a bit later.
        let list = (0..200)
            .find_map(|_| {
                thread::sleep(std::time::Duration::from_millis(10));
                let list = String::from_utf8(ask(atlas.address, "/regions").1).unwrap();
                (list != "[]").then_some(list)
            })
            .unwrap();
        assert!(list.starts_with("[[-1,0,"), "{list}");
        let (head, image) = ask(atlas.address, "/region/-1_0.bmp");
        assert!(head.starts_with("HTTP/1.1 200"), "{head}");
        let pixel = |x: usize, z: usize| {
            let start = HEADER + (z * 256 + x) * 3;
            [image[start + 2], image[start + 1], image[start]]
        };
        assert_eq!(pixel(225, 65), color(Block::Sand), "the grass is left out");
        assert!(pixel(224, 65)[2] > pixel(224, 65)[0], "water is blue");
        assert_eq!(pixel(0, 0), [24, 28, 34], "not seen yet");
        let players = String::from_utf8(ask(atlas.address, "/players").1).unwrap();
        assert_eq!(players, r#"[["Steve",-6,70]]"#);
        assert!(ask(atlas.address, "/").1.starts_with(b"<!doctype html>"));
        for wrong in [
            "/region/../seed",
            "/region/1_1.bmp",
            "/region/1_1/../../seed",
            "/x",
        ] {
            assert!(
                ask(atlas.address, wrong).0.starts_with("HTTP/1.1 404"),
                "{wrong}"
            );
        }
        drop(atlas);
        fs::remove_dir_all(folder).unwrap();
    }
}
