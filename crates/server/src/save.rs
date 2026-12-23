use std::{
    collections::{HashMap, HashSet},
    fs::{self, File, OpenOptions},
    io::{self, BufWriter, Write},
    path::{Path, PathBuf},
};

use glam::{DVec3, IVec2, IVec3, Vec3Swizzles};
use protocol::{Affected, CHEST_SLOTS, Stack, Wire};
use world::{Block, Column, DAY_SECONDS, Effect, Effects, MORNING, split};

use crate::{
    animals::Animal,
    boats::Boat,
    furnaces::Furnace,
    game::Display,
    game::{Boxes, Weather},
    hunger::{MOST, RESERVE},
    monsters::Monster,
    pockets::EMPTY,
    stands::Stand,
};

/// What is kept between two runs: the seed, the changed blocks, the players.
/// The rest of the world is generated again.
///
/// shortcut: all changed blocks stay in memory, about 30 bytes each. Load them
/// by region when worlds reach millions of changes.
pub struct Save {
    folder: PathBuf,
    pub seed: u32,
    edits: HashMap<IVec2, HashMap<IVec3, Block>>,
    /// Changes that are not in the log yet.
    late: HashSet<IVec3>,
    /// Changes are added at the end, so a power cut only loses the last ones.
    log: BufWriter<File>,
}

pub struct SavedPlayer {
    pub position: DVec3,
    pub health: u8,
    pub inventory: Vec<Stack>,
    /// Their bed.
    pub home: Option<IVec3>,
    /// And what they have in reserve.
    pub food: (u8, f32),
    /// Their level, and the points toward the next one.
    pub experience: (u32, u32),
    pub creative: bool,
    pub effects: Effects,
    /// Seconds since they slept.
    pub awake: f32,
}

/// What is remembered of the dragon.
pub struct Fight {
    pub health: u8,
    /// The pillars that still have their crystal, one bit each.
    pub standing: u32,
    pub kills: u8,
    /// Under the crystals that players put.
    pub placed: Vec<IVec3>,
    /// Where the shulkers that died were.
    pub dead_guards: Vec<IVec3>,
}

impl Save {
    /// `seed` is only used for a new world.
    pub fn open(folder: &Path, seed: u32) -> io::Result<Self> {
        fs::create_dir_all(folder.join("players"))?;
        fs::create_dir_all(folder.join("keys"))?;
        let seed_file = folder.join("seed");
        let seed = match fs::read_to_string(&seed_file) {
            Ok(text) => text
                .trim()
                .parse()
                .map_err(|_| io::Error::other(format!("{} is damaged", seed_file.display())))?,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                fs::write(&seed_file, seed.to_string())?;
                seed
            }
            Err(error) => return Err(error),
        };

        let log_file = folder.join("edits");
        let bytes = match fs::read(&log_file) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => Vec::new(),
            result => result?,
        };
        let mut edits: HashMap<IVec2, HashMap<IVec3, Block>> = HashMap::new();
        let mut input = bytes.as_slice();
        // Stops at a change that was only half written.
        while let Some((position, block)) = read_edit(&mut input) {
            let column = edits.entry(split(position).0.xz()).or_default();
            column.insert(position, block);
        }

        // Start again without the changes that were replaced by later ones.
        let mut compact = Vec::new();
        for (position, block) in edits.values().flatten() {
            position.write(&mut compact);
            block.write(&mut compact);
        }
        replace_file(&log_file, &compact)?;
        let log = BufWriter::new(OpenOptions::new().append(true).open(&log_file)?);
        Ok(Self {
            folder: folder.to_owned(),
            seed,
            edits,
            late: HashSet::new(),
            log,
        })
    }

    pub fn record(&mut self, position: IVec3, block: Block) -> io::Result<()> {
        let column = self.edits.entry(split(position).0.xz()).or_default();
        column.insert(position, block);
        let mut bytes = Vec::new();
        position.write(&mut bytes);
        block.write(&mut bytes);
        self.log.write_all(&bytes)
    }

    /// For what blinks: only its last state is written, by `write_late`.
    pub fn record_late(&mut self, position: IVec3, block: Block) {
        let column = self.edits.entry(split(position).0.xz()).or_default();
        column.insert(position, block);
        self.late.insert(position);
    }

    pub fn write_late(&mut self) -> io::Result<()> {
        for position in std::mem::take(&mut self.late) {
            let column = self.edits.get(&split(position).0.xz());
            if let Some(block) = column.and_then(|edits| edits.get(&position)) {
                self.record(position, *block)?;
            }
        }
        Ok(())
    }

    /// The buttons and plates that were pressed when this column was left.
    pub fn placed(&self, column: IVec2, is_wanted: fn(Block) -> bool) -> Vec<IVec3> {
        let edits = self.edits.get(&column).into_iter().flatten();
        edits
            .filter(|(_, block)| is_wanted(**block))
            .map(|(position, _)| *position)
            .collect()
    }

    pub fn flush(&mut self) -> io::Result<()> {
        self.log.flush()
    }

    /// Puts the changes back in a freshly generated column.
    pub fn apply(&self, position: IVec2, column: &mut Column) {
        for (position, block) in self.edits.get(&position).into_iter().flatten() {
            let (chunk, local) = split(*position);
            if let Some(chunk) = column.get_mut(chunk.y as usize) {
                std::sync::Arc::make_mut(chunk).set(local, *block);
            }
        }
    }

    /// Whether the `operators` file has their name, on its own line.
    pub fn is_operator(&self, name: &str) -> bool {
        let names = fs::read_to_string(self.folder.join("operators")).unwrap_or_default();
        names
            .lines()
            .any(|line| line.trim().eq_ignore_ascii_case(name))
    }

    /// Whether it is what the `password` file has. Without one, everyone may join.
    /// Read each time: changing it needs no restart.
    pub fn is_password(&self, text: &str) -> bool {
        match fs::read_to_string(self.folder.join("password")) {
            Ok(wanted) => wanted.trim().is_empty() || wanted.trim() == text,
            Err(error) if error.kind() == io::ErrorKind::NotFound => true,
            Err(error) => {
                log::error!("cannot read the password, nobody can join: {error}");
                false
            }
        }
    }

    /// Whether this name is free, or belongs to whoever has this key.
    /// `name` must be safe to use as a file name.
    pub fn is_key(&self, name: &str, key: &str) -> bool {
        match fs::read_to_string(self.key_file(name)) {
            Ok(wanted) => wanted == key,
            Err(error) if error.kind() == io::ErrorKind::NotFound => true,
            Err(error) => {
                log::error!("cannot read the key of {name}, who can't join: {error}");
                false
            }
        }
    }

    /// Keeps the name for whoever has this key, if they have one.
    pub fn claim_name(&self, name: &str, key: &str) -> io::Result<()> {
        let file = self.key_file(name);
        if key.is_empty() || file.exists() {
            return Ok(());
        }
        replace_file(&file, key.as_bytes())
    }

    fn key_file(&self, name: &str) -> PathBuf {
        self.folder.join("keys").join(name.to_ascii_lowercase())
    }

    /// `name` must be safe to use as a file name.
    pub fn save_player(&self, name: &str, player: &SavedPlayer) -> io::Result<()> {
        let mut bytes = Vec::new();
        player.position.write(&mut bytes);
        player.health.write(&mut bytes);
        player.inventory.write(&mut bytes);
        Vec::from_iter(player.home).write(&mut bytes);
        player.food.0.write(&mut bytes);
        player.food.1.write(&mut bytes);
        player.experience.0.write(&mut bytes);
        player.experience.1.write(&mut bytes);
        player.creative.write(&mut bytes);
        affected(&player.effects).write(&mut bytes);
        player.awake.write(&mut bytes);
        replace_file(&self.folder.join("players").join(name), &bytes)
    }

    pub fn save_furnaces(&self, furnaces: &HashMap<IVec3, Furnace>) -> io::Result<()> {
        let mut bytes = Vec::new();
        for (position, furnace) in furnaces {
            position.write(&mut bytes);
            furnace.write(&mut bytes);
        }
        replace_file(&self.folder.join("furnaces"), &bytes)
    }

    pub fn load_furnaces(&self) -> HashMap<IVec3, Furnace> {
        let bytes = fs::read(self.folder.join("furnaces")).unwrap_or_default();
        let mut input = bytes.as_slice();
        std::iter::from_fn(|| Some((Wire::read(&mut input)?, Furnace::read(&mut input)?))).collect()
    }

    pub fn save_stands(&self, stands: &HashMap<IVec3, Stand>) -> io::Result<()> {
        let mut bytes = Vec::new();
        for (position, stand) in stands {
            position.write(&mut bytes);
            stand.write(&mut bytes);
        }
        replace_file(&self.folder.join("stands"), &bytes)
    }

    pub fn load_stands(&self) -> HashMap<IVec3, Stand> {
        let bytes = fs::read(self.folder.join("stands")).unwrap_or_default();
        let mut input = bytes.as_slice();
        std::iter::from_fn(|| Some((Wire::read(&mut input)?, Stand::read(&mut input)?))).collect()
    }

    pub fn save_chests(&self, chests: &HashMap<IVec3, Vec<Stack>>) -> io::Result<()> {
        let mut bytes = Vec::new();
        // Not those of minecarts, see `Boat::trunk`.
        for (position, stacks) in chests.iter().filter(|(place, _)| place.y >= 0) {
            position.write(&mut bytes);
            stacks.write(&mut bytes);
        }
        replace_file(&self.folder.join("chests"), &bytes)
    }

    pub fn load_chests(&self) -> HashMap<IVec3, Vec<Stack>> {
        let bytes = fs::read(self.folder.join("chests")).unwrap_or_default();
        let mut input = bytes.as_slice();
        let chest = || {
            let position = Wire::read(&mut input)?;
            let mut stacks: Vec<Stack> = Wire::read(&mut input)?;
            stacks.resize(CHEST_SLOTS, EMPTY);
            Some((position, stacks))
        };
        std::iter::from_fn(chest).collect()
    }

    pub fn save_boxes(&self, boxes: &Boxes) -> io::Result<()> {
        let mut bytes = Vec::new();
        boxes.last.write(&mut bytes);
        for (number, stacks) in &boxes.full {
            number.write(&mut bytes);
            stacks.write(&mut bytes);
        }
        replace_file(&self.folder.join("boxes"), &bytes)
    }

    pub fn load_boxes(&self) -> Boxes {
        let bytes = fs::read(self.folder.join("boxes")).unwrap_or_default();
        let mut input = bytes.as_slice();
        let last = Wire::read(&mut input).unwrap_or(0);
        let one = || Some((Wire::read(&mut input)?, Wire::read(&mut input)?));
        let full = std::iter::from_fn(one).collect();
        Boxes { last, full }
    }

    pub fn save_signs(&self, signs: &HashMap<IVec3, String>) -> io::Result<()> {
        let mut bytes = Vec::new();
        for (position, text) in signs {
            position.write(&mut bytes);
            text.write(&mut bytes);
        }
        replace_file(&self.folder.join("signs"), &bytes)
    }

    pub fn load_signs(&self) -> HashMap<IVec3, String> {
        let bytes = fs::read(self.folder.join("signs")).unwrap_or_default();
        let mut input = bytes.as_slice();
        std::iter::from_fn(|| Some((Wire::read(&mut input)?, Wire::read(&mut input)?))).collect()
    }

    pub fn save_campfires(&self, bytes: &[u8]) -> io::Result<()> {
        replace_file(&self.folder.join("campfires"), bytes)
    }

    pub fn load_campfires(&self) -> Vec<u8> {
        fs::read(self.folder.join("campfires")).unwrap_or_default()
    }

    pub fn save_displays(&self, displays: &[Display]) -> io::Result<()> {
        let mut bytes = Vec::new();
        for display in displays {
            display.write(&mut bytes);
        }
        replace_file(&self.folder.join("displays"), &bytes)
    }

    pub fn load_displays(&self, first_id: u32) -> Vec<Display> {
        let bytes = fs::read(self.folder.join("displays")).unwrap_or_default();
        let mut input = bytes.as_slice();
        (first_id..)
            .map_while(|id| Display::read(id, &mut input))
            .collect()
    }

    pub fn save_boats(&self, boats: &[Boat]) -> io::Result<()> {
        for (name, is_cart) in [("boats", false), ("minecarts", true)] {
            let mut bytes = Vec::new();
            let is_wanted = |boat: &&Boat| boat.is_cart == is_cart && !boat.has_chest;
            for boat in boats.iter().filter(is_wanted) {
                boat.body.position.write(&mut bytes);
                boat.yaw.write(&mut bytes);
            }
            replace_file(&self.folder.join(name), &bytes)?;
        }
        Ok(())
    }

    /// Where they are, and where they point.
    pub fn save_chest_carts(
        &self,
        boats: &[Boat],
        chests: &HashMap<IVec3, Vec<Stack>>,
    ) -> io::Result<()> {
        let mut bytes = Vec::new();
        for cart in boats.iter().filter(|boat| boat.has_chest) {
            cart.body.position.write(&mut bytes);
            cart.yaw.write(&mut bytes);
            let stacks = chests.get(&cart.trunk()).cloned().unwrap_or_default();
            stacks.write(&mut bytes);
        }
        replace_file(&self.folder.join("chest_minecarts"), &bytes)
    }

    pub fn load_chest_carts(&self) -> Vec<(DVec3, f32, Vec<Stack>)> {
        let bytes = fs::read(self.folder.join("chest_minecarts")).unwrap_or_default();
        let mut input = bytes.as_slice();
        let cart = || {
            let (position, yaw) = (Wire::read(&mut input)?, Wire::read(&mut input)?);
            let mut stacks: Vec<Stack> = Wire::read(&mut input)?;
            stacks.resize(CHEST_SLOTS, EMPTY);
            Some((position, yaw, stacks))
        };
        std::iter::from_fn(cart).collect()
    }

    pub fn save_beacons(&self, beacons: &HashMap<IVec3, u8>) -> io::Result<()> {
        let mut bytes = Vec::new();
        for (place, chosen) in beacons {
            place.write(&mut bytes);
            chosen.write(&mut bytes);
        }
        replace_file(&self.folder.join("beacons"), &bytes)
    }

    pub fn load_beacons(&self) -> HashMap<IVec3, u8> {
        let bytes = fs::read(self.folder.join("beacons")).unwrap_or_default();
        let mut input = bytes.as_slice();
        std::iter::from_fn(|| Some((Wire::read(&mut input)?, Wire::read(&mut input)?))).collect()
    }

    /// Where withers are, and their health.
    pub fn save_withers<'a>(&self, withers: impl Iterator<Item = &'a Monster>) -> io::Result<()> {
        let mut bytes = Vec::new();
        for wither in withers {
            wither.body.position.write(&mut bytes);
            wither.health().write(&mut bytes);
        }
        replace_file(&self.folder.join("withers"), &bytes)
    }

    pub fn load_withers(&self) -> Vec<(DVec3, u8)> {
        let bytes = fs::read(self.folder.join("withers")).unwrap_or_default();
        let mut input = bytes.as_slice();
        std::iter::from_fn(|| Some((Wire::read(&mut input)?, Wire::read(&mut input)?))).collect()
    }

    pub fn load_boats(&self) -> Vec<(DVec3, f32)> {
        self.load_places("boats")
    }

    pub fn load_carts(&self) -> Vec<(DVec3, f32)> {
        self.load_places("minecarts")
    }

    fn load_places(&self, name: &str) -> Vec<(DVec3, f32)> {
        let bytes = fs::read(self.folder.join(name)).unwrap_or_default();
        let mut input = bytes.as_slice();
        std::iter::from_fn(|| Some((Wire::read(&mut input)?, Wire::read(&mut input)?))).collect()
    }

    pub fn save_portals(&self, portals: &Vec<IVec3>) -> io::Result<()> {
        let mut bytes = Vec::new();
        portals.write(&mut bytes);
        replace_file(&self.folder.join("portals"), &bytes)
    }

    pub fn load_portals(&self) -> Vec<IVec3> {
        let bytes = fs::read(self.folder.join("portals")).unwrap_or_default();
        Wire::read(&mut bytes.as_slice()).unwrap_or_default()
    }

    /// The health of the dragon, and the pillars that still have a crystal: one
    /// bit each.
    pub fn save_dragon(&self, fight: &Fight) -> io::Result<()> {
        let mut bytes = Vec::new();
        fight.health.write(&mut bytes);
        fight.standing.write(&mut bytes);
        fight.kills.write(&mut bytes);
        fight.placed.write(&mut bytes);
        fight.dead_guards.write(&mut bytes);
        replace_file(&self.folder.join("dragon"), &bytes)
    }

    pub fn load_dragon(&self) -> Option<Fight> {
        let bytes = fs::read(self.folder.join("dragon")).ok()?;
        let input = &mut bytes.as_slice();
        let health = Wire::read(input)?;
        Some(Fight {
            health,
            standing: Wire::read(input)?,
            // Worlds of before 0.4 stop here.
            kills: Wire::read(input).unwrap_or((health == 0) as u8),
            placed: Wire::read(input).unwrap_or_default(),
            // Those of 0.4 here.
            dead_guards: Wire::read(input).unwrap_or_default(),
        })
    }

    /// Whether somebody changed this block.
    pub fn is_touched(&self, position: IVec3) -> bool {
        let column = self.edits.get(&split(position).0.xz());
        column.is_some_and(|edits| edits.contains_key(&position))
    }

    /// The animals, and the columns that already got theirs.
    pub fn save_animals(&self, herds: &HashSet<IVec2>, animals: &[Animal]) -> io::Result<()> {
        let mut bytes = Vec::new();
        Vec::from_iter(herds.iter().copied()).write(&mut bytes);
        for animal in animals.iter().filter(|animal| !animal.is_passing()) {
            animal.write(&mut bytes);
        }
        replace_file(&self.folder.join("animals"), &bytes)
    }

    pub fn load_animals(&self, first_id: u32) -> (HashSet<IVec2>, Vec<Animal>) {
        let bytes = fs::read(self.folder.join("animals")).unwrap_or_default();
        let mut input = bytes.as_slice();
        let herds: Vec<IVec2> = Wire::read(&mut input).unwrap_or_default();
        let animals = (first_id..).map_while(|id| Animal::read(id, &mut input));
        let animals = animals.collect();
        (herds.into_iter().collect(), animals)
    }

    pub fn save_time(&self, seconds: f64) -> io::Result<()> {
        replace_file(&self.folder.join("time"), seconds.to_string().as_bytes())
    }

    pub fn save_weather(&self, weather: Weather) -> io::Result<()> {
        let kind = match (weather.rains, weather.thunders) {
            (false, _) => "clear",
            (true, false) => "rain",
            (true, true) => "thunder",
        };
        let text = format!("{kind} {}", weather.left);
        replace_file(&self.folder.join("weather"), text.as_bytes())
    }

    /// Clear in worlds from before weather existed.
    pub fn load_weather(&self) -> Weather {
        let text = fs::read_to_string(self.folder.join("weather")).unwrap_or_default();
        let read = || {
            let (kind, left) = text.split_once(' ')?;
            let left = left.parse().ok().filter(|left: &f64| left.is_finite())?;
            Some(Weather {
                rains: kind != "clear",
                thunders: kind == "thunder",
                left,
            })
        };
        read().unwrap_or(Weather::clear())
    }

    /// Worlds from before days existed don't have it.
    pub fn load_time(&self) -> f64 {
        fs::read_to_string(self.folder.join("time"))
            .ok()
            .and_then(|text| text.parse().ok())
            .filter(|time| (0.0..DAY_SECONDS).contains(time))
            .unwrap_or(MORNING)
    }

    pub fn load_player(&self, name: &str) -> Option<SavedPlayer> {
        let bytes = fs::read(self.folder.join("players").join(name)).ok()?;
        let mut input = bytes.as_slice();
        Some(SavedPlayer {
            position: Wire::read(&mut input)?,
            health: Wire::read(&mut input)?,
            inventory: Wire::read(&mut input)?,
            // Not there in old worlds.
            home: Vec::read(&mut input).and_then(|homes| homes.first().copied()),
            food: (
                Wire::read(&mut input).unwrap_or(MOST),
                Wire::read(&mut input).unwrap_or(RESERVE),
            ),
            experience: (
                Wire::read(&mut input).unwrap_or(0),
                Wire::read(&mut input).unwrap_or(0),
            ),
            creative: Wire::read(&mut input).unwrap_or(false),
            effects: {
                let mut effects = Effects::default();
                let all: Vec<Affected> = Wire::read(&mut input).unwrap_or_default();
                for affected in all {
                    if let Some(effect) = Effect::ALL.get(affected.effect as usize) {
                        effects.add(*effect, affected.level, affected.seconds);
                    }
                }
                effects
            },
            awake: Wire::read(&mut input).unwrap_or(0.0),
        })
    }
}

/// As it is sent and saved.
pub fn affected(effects: &Effects) -> Vec<Affected> {
    let all = effects.all();
    all.map(|(effect, level, seconds)| Affected {
        effect: effect as u8,
        level,
        seconds,
    })
    .collect()
}

fn read_edit(input: &mut &[u8]) -> Option<(IVec3, Block)> {
    Some((Wire::read(input)?, Wire::read(input)?))
}

/// Never leaves a half written file, even if the power goes out.
pub fn replace_file(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let temporary = path.with_extension("tmp");
    let mut file = File::create(&temporary)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    fs::rename(temporary, path)
}
