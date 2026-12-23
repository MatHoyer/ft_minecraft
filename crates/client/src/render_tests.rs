//! Draws into an image instead of a window, then reads the pixels back.
//! Set SAVE_FRAMES to a folder to look at the images.

use std::{
    sync::{Arc, LazyLock, Mutex},
    time::{Duration, Instant},
};

use glam::{DVec3, IVec2, IVec3, Vec3Swizzles};
use protocol::{Armor, Entity, EntityKind, Gear, Species};
use world::{Block, CHUNK_SIZE, Chunk, Dyed, World, columns_around};
use worldgen::Generator;

use crate::{
    camera::Camera,
    creatures::Creatures,
    gpu,
    lamp_light::{LampLight, Light},
    mesh::chunk_mesh,
    models::Boxes,
    particles::Particles,
    renderer::{Renderer, Scene},
    sky_light::SkyLight,
    terrain::Terrain,
    ui::Ui,
    weather::Weather,
};

pub const WIDTH: u32 = 1920;
pub const HEIGHT: u32 = 1080;
pub const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

struct Image(Vec<u8>);

impl Image {
    fn pixel(&self, x: u32, y: u32) -> [u8; 3] {
        let i = ((y * WIDTH + x) * 4) as usize;
        [self.0[i], self.0[i + 1], self.0[i + 2]]
    }
}

pub fn open_gpu() -> (wgpu::Device, wgpu::Queue) {
    // Only one: Vulkan sometimes crashes when many tests make theirs at once.
    // And one at a time: looking for cards also tries OpenGL, which stays on one thread.
    static INSTANCE: LazyLock<Mutex<wgpu::Instance>> = LazyLock::new(|| {
        let needs = wgpu::InstanceDescriptor::new_without_display_handle_from_env();
        Mutex::new(wgpu::Instance::new(needs))
    });
    let instance = INSTANCE.lock().unwrap();
    let adapter = pollster::block_on(instance.request_adapter(&Default::default())).unwrap();
    pollster::block_on(adapter.request_device(&crate::gpu::device_needs())).unwrap()
}

pub fn new_renderer(device: &wgpu::Device, queue: &wgpu::Queue) -> Renderer {
    let config = wgpu::SurfaceConfiguration {
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        format: FORMAT,
        width: WIDTH,
        height: HEIGHT,
        present_mode: Default::default(),
        desired_maximum_frame_latency: 2,
        alpha_mode: Default::default(),
        view_formats: Vec::new(),
        color_space: Default::default(),
    };
    Renderer::new(device, queue, &config)
}

fn render(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    renderer: &mut Renderer,
    camera: &Camera,
    boxes: &Boxes,
    name: &str,
) -> Image {
    let mut ui = Ui::new(WIDTH, HEIGHT);
    ui.label(2.0, 2.0, name);
    render_with(device, queue, renderer, camera, boxes, &ui, name)
}

fn render_with(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    renderer: &mut Renderer,
    camera: &Camera,
    boxes: &Boxes,
    ui: &Ui,
    name: &str,
) -> Image {
    let size = wgpu::Extent3d {
        width: WIDTH,
        height: HEIGHT,
        depth_or_array_layers: 1,
    };
    let image = device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    let pixels = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: (WIDTH * HEIGHT * 4) as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&Default::default());
    renderer.draw(
        device,
        queue,
        &mut encoder,
        &image.create_view(&Default::default()),
        &Scene {
            camera,
            boxes,
            ui,
            under_water: name == "under_water",
            night_vision: name == "night_vision",
            gloom: match name {
                "rain" | "snow" => 0.7,
                "storm" => 1.0,
                _ => 0.0,
            },
            flash: if name == "storm" { 0.6 } else { 0.0 },
            time: match name {
                "night" => world::DAY_SECONDS * 0.7,
                "sunset" => world::DAY_SECONDS * 0.495,
                _ => world::MORNING,
            },
            dials: [0.8, 2.0],
        },
    );
    encoder.copy_texture_to_buffer(
        image.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &pixels,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(WIDTH * 4),
                rows_per_image: None,
            },
        },
        size,
    );
    queue.submit([encoder.finish()]);
    pixels
        .slice(..)
        .map_async(wgpu::MapMode::Read, |result| result.unwrap());
    device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    let data = pixels.slice(..).get_mapped_range().unwrap().to_vec();

    if let Ok(folder) = std::env::var("SAVE_FRAMES") {
        let rgb = data.chunks(4).flat_map(|p| [p[0], p[1], p[2]]);
        let ppm = format!("P6 {WIDTH} {HEIGHT} 255\n").into_bytes();
        let path = format!("{folder}/{name}.ppm");
        std::fs::write(path, ppm.into_iter().chain(rgb).collect::<Vec<_>>()).unwrap();
    }
    Image(data)
}

#[test]
#[ignore = "needs a graphics card"]
fn block_is_visible_at_the_edge_of_the_world() {
    let (device, queue) = open_gpu();
    // With the camera in another chunk than the block.
    let chunk_position = IVec3::new(78_000, 2, -78_000);
    let corner = chunk_position * CHUNK_SIZE;
    let mut camera = Camera::new(corner.as_dvec3() + DVec3::new(-0.7, 1.8, 2.2));
    camera.turn(0.6, -0.6);
    let mut world = World::default();
    let air = std::array::from_fn(|_| Arc::new(Chunk::filled(Block::Air)));
    world.columns.insert(chunk_position.xz(), air);
    world.set_block(corner, Block::Grass);

    let mut renderer = new_renderer(&device, &queue);
    let light = SkyLight::new(&world, chunk_position.xz());
    let mesh = chunk_mesh(&world, chunk_position, &light, &LampLight::default());
    renderer.chunks.insert(&device, chunk_position, &mesh);
    let image = render(
        &device,
        &queue,
        &mut renderer,
        &camera,
        &Boxes::default(),
        "block",
    );
    let is_block = |x, y| {
        let [_, green, blue] = image.pixel(x, y);
        green > blue
    };
    assert!(is_block(WIDTH / 2, HEIGHT / 2), "block missing");
    assert!(!is_block(2, 2), "sky missing");
}

/// What the server would send, without a server.
fn load(terrain: &mut Terrain, generator: Generator, camera: DVec3) {
    let center = world::split(camera.floor().as_ivec3()).0.xz();
    let offsets = columns_around(world::VIEW_COLUMNS + 1);
    std::thread::scope(|scope| {
        let jobs: Vec<_> = offsets
            .chunks(offsets.len().div_ceil(4))
            .map(|part| {
                scope.spawn(move || {
                    let position = |offset| center + offset;
                    part.iter()
                        .map(|offset| (position(*offset), generator.column(position(*offset))))
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        for (position, column) in jobs.into_iter().flat_map(|job| job.join().unwrap()) {
            terrain.insert(position, column);
        }
    });
}

/// Average time of a whole frame, on both the processor and the graphics card.
fn frame_time(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    renderer: &mut Renderer,
    camera: &Camera,
) -> Duration {
    const FRAMES: u32 = 60;
    let image = gpu::create_target(device, "test", (WIDTH, HEIGHT), 1, FORMAT);
    let target = image.create_view(&Default::default());
    let start = Instant::now();
    for _ in 0..FRAMES {
        let mut encoder = device.create_command_encoder(&Default::default());
        let scene = Scene {
            camera,
            boxes: &Boxes::default(),
            ui: &Ui::new(WIDTH, HEIGHT),
            under_water: false,
            night_vision: false,
            gloom: 0.0,
            flash: 0.0,
            time: world::MORNING,
            dials: [0.0; 2],
        };
        renderer.draw(device, queue, &mut encoder, &target, &scene);
        queue.submit([encoder.finish()]);
        device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    }
    start.elapsed() / FRAMES
}

fn build(terrain: &mut Terrain, device: &wgpu::Device, renderer: &mut Renderer, camera: DVec3) {
    let start = Instant::now();
    while !terrain.is_ready(camera) {
        assert!(
            start.elapsed() < Duration::from_secs(20),
            "loading is stuck"
        );
        terrain.update(device, &mut renderer.chunks, camera);
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[test]
#[ignore = "needs a graphics card"]
fn the_world_is_drawn_from_everywhere() {
    let (device, queue) = open_gpu();
    let generator = Generator::new(42);
    // In a tunnel.
    let cave = (0..200_000)
        .map(|i| IVec3::new(i % 100, 20 + i / 10_000, i / 100 % 100))
        .find(|p| {
            let ground = generator.surface(p.x, p.z).ground;
            (-1..3).all(|y| generator.is_cave(p.x, p.y + y, p.z, ground))
        })
        .unwrap();
    let lake = (0..40_000)
        .map(|i| IVec3::new(i % 200 * 16, 61, i / 200 * 16))
        .find(|p| generator.surface(p.x, p.z).ground < 57)
        .unwrap();
    let mut renderer = new_renderer(&device, &queue);
    let mut terrain = Terrain::new();
    let mut loaded = None;
    for (name, position, turn) in [
        ("terrain_near", DVec3::new(0.5, 130.0, 0.5), (0.5, -0.1)),
        ("sun", DVec3::new(0.5, 130.0, 0.5), (1.9, 0.6)),
        ("night", DVec3::new(0.5, 90.0, 0.5), (0.5, 0.1)),
        // Toward the sun.
        ("sunset", DVec3::new(0.5, 100.0, 0.5), (-2.1, 0.0)),
        ("cave", cave.as_dvec3() + 0.5, (0.0, 0.0)),
        ("night_vision", cave.as_dvec3() + 0.5, (0.0, 0.0)),
        ("under_water", lake.as_dvec3() + 0.5, (0.5, -0.1)),
        (
            "terrain_far",
            DVec3::new(2_400_000.5, 130.0, 0.5),
            (0.5, -0.4),
        ),
    ] {
        let mut camera = Camera::new(position);
        camera.turn(turn.0, turn.1);
        // Loading is slow: only once for those at the same place.
        let column = world::split(position.floor().as_ivec3()).0.xz();
        if loaded.replace(column) != Some(column) {
            renderer = new_renderer(&device, &queue);
            terrain = Terrain::new();
            load(&mut terrain, generator, position);
        }
        build(&mut terrain, &device, &mut renderer, position);
        let boxes = Boxes::default();
        render(&device, &queue, &mut renderer, &camera, &boxes, name);
        assert!(renderer.chunks.stats().triangles > 1000, "nothing drawn");
        eprintln!("{name}: {:?}", renderer.chunks.stats());
    }
}

/// In several tests, for them to run at the same time.
#[test]
#[ignore = "needs a graphics card"]
fn warm_biomes_are_drawn() {
    use worldgen::Biome::*;
    draw_biomes(&[Islands, Desert, Canyon]);
}

#[test]
#[ignore = "needs a graphics card"]
fn green_biomes_are_drawn() {
    use worldgen::Biome::*;
    draw_biomes(&[Plains, Savanna, Jungle, Swamp]);
}

#[test]
#[ignore = "needs a graphics card"]
fn cold_biomes_are_drawn() {
    use worldgen::Biome::*;
    draw_biomes(&[SequoiaForest, SnowyForest, Mountains]);
}

/// One image for each biome, from above its trees.
fn draw_biomes(biomes: &[worldgen::Biome]) {
    let (device, queue) = open_gpu();
    let generator = Generator::new(42);
    let mut renderer = new_renderer(&device, &queue);
    for &biome in biomes {
        // A place with the same biome all around.
        let (x, z) = (0..250_000)
            .map(|i| (i % 500 * 32 - 8000, i / 500 * 32 - 8000))
            .find(|(x, z)| {
                [(0, 0), (90, 0), (-90, 0), (0, 90), (0, -90), (0, -180)]
                    .iter()
                    .all(|(dx, dz)| generator.surface(x + dx, z + dz).biome == biome)
                    // Where snow starts.
                    && (biome != worldgen::Biome::Mountains || generator.surface(*x, *z).ground > 115)
            })
            .unwrap();
        let ground = generator.surface(x, z).ground.max(world::SEA_LEVEL);
        let position = IVec3::new(x, ground + 22, z).as_dvec3();
        let mut camera = Camera::new(position);
        camera.turn(0.0, -0.25);
        let mut terrain = Terrain::new();
        load(&mut terrain, generator, position);
        build(&mut terrain, &device, &mut renderer, position);
        let name = format!("biome_{biome:?}");
        render(
            &device,
            &queue,
            &mut renderer,
            &camera,
            &Boxes::default(),
            &name,
        );
        let time = frame_time(&device, &queue, &mut renderer, &camera);
        eprintln!("{name}: {time:?} per frame, {:?}", renderer.chunks.stats());
    }
}

#[test]
#[ignore = "needs a graphics card"]
fn creatures_and_broken_blocks_are_drawn() {
    let (device, queue) = open_gpu();
    let generator = Generator::new(42);
    let mut renderer = new_renderer(&device, &queue);
    let mut terrain = Terrain::new();
    let spawn = generator.spawn();
    let mut camera = Camera::new(spawn + DVec3::Y * 1.62);
    camera.turn(0.0, -0.25);
    load(&mut terrain, generator, spawn);
    build(&mut terrain, &device, &mut renderer, spawn);
    let before = renderer.chunks.stats();

    let ground = spawn.floor().as_ivec3() - IVec3::Y;
    for x in -4..5 {
        for z in -9..1 {
            for y in 0..6 {
                let block = if y == 0 { Block::Sandstone } else { Block::Air };
                terrain.set_block(ground + IVec3::new(x, y, z), block);
            }
        }
    }
    build(&mut terrain, &device, &mut renderer, spawn);

    // A small field.
    for x in 0..7 {
        let soil = [Block::WetFarmland, Block::Farmland][x as usize / 4];
        terrain.set_block(ground + IVec3::new(x - 4, 0, -3), soil);
        let crops = [
            Block::WheatStage1,
            Block::WheatStage4,
            Block::WheatStage7,
            Block::CarrotStage1,
            Block::CarrotStage3,
            Block::MelonStem3,
            Block::NetherWartStage2,
            Block::Air,
        ];
        terrain.set_block(ground + IVec3::new(x - 4, 1, -3), crops[x as usize]);
    }
    build(&mut terrain, &device, &mut renderer, spawn);

    let animal = |species, young| EntityKind::Animal {
        species,
        shorn: false,
        young,
        loving: young,
    };
    let cat = |coat, sitting| {
        let species = Species::Cat {
            coat,
            tame: sitting,
            sitting,
            collar: Block::RedWool.color().unwrap() as u8,
        };
        animal(species, false)
    };
    let wolf = |tame, sitting| {
        let species = Species::Wolf {
            tame,
            sitting,
            angry: !tame,
            collar: Block::RedWool.color().unwrap() as u8,
            health: 20,
        };
        animal(species, false)
    };
    let kinds = [
        EntityKind::Player {
            hidden: false,
            gliding: false,
            sitting: false,
            held: Block::IronPickaxe,
            other: Block::Shield,
            guards: true,
            armor: Armor {
                helmet: Block::IronHelmet,
                chestplate: Block::DiamondChestplate,
                leggings: Block::GoldLeggings,
                boots: Block::LeatherBoots,
            },
        },
        EntityKind::Zombie {
            gear: Gear::default(),
        },
        EntityKind::Creeper {
            swelling: false,
            charged: false,
        },
        EntityKind::Item {
            block: Block::Shears,
        },
        animal(Species::Sheep { color: 6 }, false),
        animal(Species::Cow {}, true),
        animal(Species::Pig {}, false),
        animal(Species::Chicken {}, false),
        animal(Species::Villager { job: 0 }, false),
        animal(Species::Villager { job: 5 }, false),
        animal(Species::Golem {}, false),
        EntityKind::Skeleton {
            gear: Gear::default(),
        },
        EntityKind::Spider {},
        EntityKind::Slime { size: 2 },
        EntityKind::Enderman {
            angry: true,
            held: Block::Air,
        },
        EntityKind::Arrow {},
        wolf(false, false),
        wolf(true, true),
        wolf(true, false),
        EntityKind::Witch {
            held: Block::HealingPotion,
        },
        EntityKind::Witch { held: Block::Air },
        cat(0, true),
        cat(1, false),
        cat(3, true),
        cat(5, false),
        cat(4, false),
        animal(Species::SnowGolem {}, false),
        EntityKind::Silverfish {},
        EntityKind::Creeper {
            swelling: false,
            charged: true,
        },
        EntityKind::Enderman {
            angry: false,
            held: Block::Grass,
        },
    ];
    let entity = |(i, kind): (usize, &EntityKind), moved: f64| Entity {
        id: i as u32,
        kind: kind.clone(),
        // The last ones behind the others.
        position: spawn
            + if i < 16 {
                DVec3::new(
                    (i % 8) as f64 * 1.15 - 3.6 + (i / 8) as f64 * 1.8,
                    (i / 8) as f64 * 0.01 + (i / 11) as f64,
                    -4.0 - (i / 8) as f64 * 2.5 + moved,
                )
            } else if i > 26 {
                // On the block, and far on the left.
                [
                    DVec3::new(0.1, 0.02, -1.6 + moved),
                    DVec3::new(-3.6, 0.0, -2.6 + moved),
                    DVec3::new(-1.3, 0.0, -3.0 + moved),
                ][i - 27]
            } else if i > 25 {
                DVec3::new(2.7, 0.0, -2.6 + moved)
            } else if i > 20 {
                // The cats, closer than everyone.
                DVec3::new((i - 21) as f64 * 0.55 - 1.1, 0.35, -1.2 + moved)
            } else {
                // The wolves, closer.
                DVec3::new((i - 16) as f64 * 0.9 - 2.0, 0.0, -2.0 + moved)
            },
        yaw: 2.7,
        pitch: 0.0,
        swings: 0,
        hurts: (i == 1) as u8,
        burning: i == 9,
        name: match i {
            16 => "Rex".into(),
            _ if matches!(kind, EntityKind::Player { .. }) => "Alice".into(),
            _ => String::new(),
        },
    };
    let mut creatures = Creatures::default();
    creatures.receive(kinds.iter().enumerate().map(|k| entity(k, -0.4)).collect());
    creatures.receive(kinds.iter().enumerate().map(|k| entity(k, 0.0)).collect());
    for _ in 0..8 {
        creatures.update(1.0 / 60.0);
    }
    let mut boxes = Boxes::default();
    for creature in creatures.0.values() {
        boxes.creature(creature, camera.chunk_corner(), Light::DAY);
    }
    let whole = |x| {
        terrain
            .world
            .bounds(ground)
            .corners(ground + IVec3::new(x, 0, -2))
    };
    boxes.outline(whole(0), camera.chunk_corner());
    let corner = camera.chunk_corner();
    boxes.cracks(whole(0), corner, 0.9, Light::DAY);
    boxes.cracks(whole(-1), corner, 0.3, Light::DAY);
    let mut particles = Particles::default();
    particles.burst(ground + IVec3::new(-1, 1, -3), Block::Dirt, Light::DAY);
    for particle in &particles.all {
        boxes.particle(particle, corner);
    }
    boxes.hand(
        camera.eyes_matrix(),
        Some(Block::Grass),
        0.0,
        false,
        Light::DAY,
    );
    boxes.other_hand(camera.eyes_matrix(), Block::Shield, false, Light::DAY);
    let mut ui = Ui::new(WIDTH, HEIGHT);
    crate::hud::names(&mut ui, &camera, &terrain.world, &creatures);
    render_with(
        &device,
        &queue,
        &mut renderer,
        &camera,
        &boxes,
        &ui,
        "creatures",
    );
    assert_ne!(before.cubes, renderer.chunks.stats().cubes);
}

#[test]
#[ignore = "needs a graphics card"]
fn torches_light_a_closed_room() {
    let (device, queue) = open_gpu();
    let mut renderer = new_renderer(&device, &queue);
    let mut terrain = Terrain::new();
    let place = DVec3::new(0.5, 21.6, 0.5);
    for offset in columns_around(world::VIEW_COLUMNS + 1) {
        let stone = std::array::from_fn(|_| Arc::new(Chunk::filled(Block::Stone)));
        terrain.insert(offset, stone);
    }
    for x in -6..7 {
        for z in -12..3 {
            for y in 20..25 {
                terrain.set_block(IVec3::new(x, y, z), Block::Air);
            }
        }
    }
    let mut camera = Camera::new(place);
    camera.turn(0.0, -0.1);
    let mut brightness = |terrain: &mut Terrain, boxes: &Boxes, name| {
        build(terrain, &device, &mut renderer, place);
        let image = render(&device, &queue, &mut renderer, &camera, boxes, name);
        image.pixel(WIDTH / 2, HEIGHT * 3 / 4)[0]
    };
    let dark = brightness(&mut terrain, &Boxes::default(), "dark");
    for (x, z, block) in [
        (-2, -4, Block::Torch),
        (3, -9, Block::LitFurnace),
        (1, -9, Block::Furnace),
        (5, -5, Block::Torch),
        (-1, -9, Block::Glass),
        (-3, -9, Block::CraftingTable),
        (0, -6, Block::Chest),
        (4, -9, Block::FurnaceEast),
        (-4, -7, Block::ChestEast),
        (3, -5, Block::Lava),
        (3, -4, Block::LavaFlow3),
        (3, -3, Block::LavaFlow2),
        (2, -10, Block::Obsidian),
        (-2, -10, Block::Tnt),
        (-5, -9, Block::Fire),
        (-4, -5, Block::Water),
        (-4, -4, Block::WaterFlow7),
        (-4, -3, Block::WaterFlow5),
    ] {
        terrain.set_block(IVec3::new(x, 20, z), block);
    }
    let mut boxes = Boxes::default();
    let light = Light { sky: 25, lamp: 180 };
    boxes.hand(camera.eyes_matrix(), Some(Block::Torch), 0.0, false, light);
    let corner = camera.chunk_corner();
    let mut furniture = |block, turn, x, y, z| {
        let light = Light { sky: 25, lamp: 180 };
        boxes.furniture(block, turn, IVec3::new(x, y, z), corner, light);
    };
    for (x, door, top, turn) in [
        (2, Block::ClosedDoor, Block::ClosedDoorTop, 0),
        (4, Block::OpenDoor, Block::OpenDoorTop, 0),
        (0, Block::ClosedIronDoor, Block::ClosedIronDoorTop, 0),
    ] {
        furniture(door, turn, x, 20, -7);
        furniture(top, turn, x, 21, -7);
    }
    furniture(Block::BedFootWest, 3, -2, 20, -6);
    furniture(Block::BedHeadWest, 3, -3, 20, -6);
    furniture(Block::BedFootNorth, 2, 1, 20, -4);
    furniture(Block::BedHeadNorth, 2, 1, 20, -5);
    let lit = brightness(&mut terrain, &boxes, "torches");
    assert!(lit > dark + 50, "{dark} without torches, {lit} with");
    assert!(terrain.lamp_at(IVec3::new(0, 21, -1)) > 100);
}

#[test]
#[ignore = "needs a graphics card"]
fn the_nether_is_drawn() {
    let (device, queue) = open_gpu();
    let mut renderer = new_renderer(&device, &queue);
    let generator = Generator::new(42);
    let column = glam::IVec2::new(world::Realm::Nether.center() / 32, 0);
    let fortress = worldgen::Fortress::near(42, column);
    let mut terrain = Terrain::new();
    // Beside a bridge, where there is the most room.
    let room = |place: IVec3| {
        (0..512)
            .filter(|i| {
                let at = place + (IVec3::new(i % 8, i / 64, i / 8 % 8) - 4) * IVec3::new(4, 3, 4);
                let (chunk, local) = world::split(at);
                let column = generator.column(glam::IVec2::new(chunk.x, chunk.z));
                column[chunk.y as usize].get(local) == Block::Air
            })
            .count()
    };
    let place = (-7..0)
        .map(|far| fortress.center + IVec3::new(far * 12, 8, 13))
        .max_by_key(|place| room(*place))
        .unwrap()
        .as_dvec3();
    load(&mut terrain, generator, place);
    build(&mut terrain, &device, &mut renderer, place);
    let mut camera = Camera::new(place);
    camera.turn(std::f32::consts::FRAC_PI_2 - 0.5, -0.3);
    let kinds = [
        EntityKind::Piglin { angry: true },
        EntityKind::Blaze {},
        EntityKind::Ghast { shooting: true },
        EntityKind::Fireball { big: true },
        EntityKind::Phantom {},
    ];
    let ahead = camera.look().as_dvec3().with_y(0.0).normalize();
    let right = ahead.cross(DVec3::Y);
    let entities = kinds.into_iter().enumerate().map(|(i, kind)| {
        let (far, side) = [
            (5.0, -2.0),
            (5.0, 0.5),
            (14.0, 5.0),
            (7.0, 2.6),
            (3.2, -0.6),
        ][i];
        Entity {
            id: i as u32,
            kind,
            position: place + ahead * far + right * side - DVec3::Y * 1.8,
            yaw: camera.yaw + std::f32::consts::PI,
            pitch: 0.0,
            swings: 0,
            hurts: 0,
            burning: false,
            name: String::new(),
        }
    });
    let mut creatures = Creatures::default();
    creatures.receive(entities.collect());
    let mut boxes = Boxes::default();
    let corner = camera.chunk_corner();
    for creature in creatures.0.values() {
        boxes.creature(creature, corner, Light { sky: 25, lamp: 90 });
    }
    let door = (place + ahead * 6.0 - right * 4.5).floor().as_ivec3() - IVec3::Y;
    for y in 0..3 {
        for x in 0..2 {
            let at = door + IVec3::new(0, y, x);
            boxes.furniture(Block::PortalAlongZ, 0, at, corner, Light::FULL);
        }
    }
    render(&device, &queue, &mut renderer, &camera, &boxes, "nether");
}

#[test]
#[ignore = "needs a graphics card"]
fn a_dungeon_is_drawn() {
    let (device, queue) = open_gpu();
    let mut renderer = new_renderer(&device, &queue);
    let generator = Generator::new(42);
    let dungeon = world::columns_around(12)
        .into_iter()
        .find_map(|column| generator.dungeon(column))
        .expect("a dungeon near the start");
    let mut terrain = Terrain::new();
    let corner = DVec3::new(
        0.5 - dungeon.half.x as f64,
        2.8,
        0.5 + dungeon.half.y as f64,
    );
    let place = dungeon.center.as_dvec3() + corner;
    load(&mut terrain, generator, place);
    for side in [IVec3::new(-2, 1, -1), IVec3::new(1, 1, 2)] {
        terrain.set_block(dungeon.center + side, Block::Torch);
    }
    build(&mut terrain, &device, &mut renderer, place);
    let mut camera = Camera::new(place);
    camera.turn(std::f32::consts::FRAC_PI_4, -0.35);
    let mut boxes = Boxes::default();
    for chest in dungeon.chests() {
        let corner = camera.chunk_corner();
        boxes.furniture(Block::Chest, 0, chest, corner, Light { sky: 0, lamp: 160 });
    }
    render(&device, &queue, &mut renderer, &camera, &boxes, "dungeon");
}

#[test]
#[ignore = "needs a graphics card"]
fn bad_weather_is_drawn() {
    let (device, queue) = open_gpu();
    let mut renderer = new_renderer(&device, &queue);
    let generator = Generator::new(42);
    let place = generator.spawn() + DVec3::Y * 1.7;
    let mut terrain = Terrain::new();
    load(&mut terrain, generator, place);
    build(&mut terrain, &device, &mut renderer, place);
    let mut camera = Camera::new(place);
    camera.turn(2.6, 0.0);
    // Only the biome decides that snow falls.
    let mountains = worldgen::Biome::Mountains as u8;
    for (name, biome, up) in [
        ("rain", 1, 0.0),
        ("storm", 1, 0.0),
        ("snow", mountains, 60.0),
    ] {
        let mut weather = Weather::default();
        (weather.rains, weather.biome) = (true, biome);
        let eyes = place + DVec3::Y * up;
        for _ in 0..80 {
            weather.update(eyes, 0.1);
        }
        camera.position = eyes;
        let mut boxes = Boxes::default();
        let corner = camera.chunk_corner();
        let start = Instant::now();
        let drops = weather.drops(&terrain.world, eyes);
        let count = drops.len();
        for (drop, is_snow) in drops {
            boxes.raindrop(drop, is_snow, corner);
        }
        println!("{count} drops of {name} in {:?}", start.elapsed());
        if name == "storm" {
            let far = camera.look().as_dvec3().with_y(0.0).normalize() * 70.0;
            boxes.bolt(place + far, corner);
        }
        render(&device, &queue, &mut renderer, &camera, &boxes, name);
    }
}

#[test]
#[ignore = "needs a graphics card"]
fn a_hut_is_drawn() {
    let (device, queue) = open_gpu();
    let mut renderer = new_renderer(&device, &queue);
    let generator = Generator::new(42);
    let hut = world::columns_around(50)
        .into_iter()
        .find_map(|column| generator.hut(column))
        .expect("a swamp near the start");
    let mut terrain = Terrain::new();
    let across = IVec3::new(hut.front.z, 0, hut.front.x);
    let place = (hut.center + hut.front * 11 + across * 7).as_dvec3() + DVec3::new(0.5, 3.0, 0.5);
    load(&mut terrain, generator, place);
    build(&mut terrain, &device, &mut renderer, place);
    let mut camera = Camera::new(place);
    let toward = hut.center.as_dvec3() - place;
    camera.turn((toward.x as f32).atan2(-toward.z as f32), -0.1);
    let mut creatures = Creatures::default();
    let home = hut.center.as_dvec3() + DVec3::new(0.5, 1.0, 0.5);
    let ahead = hut.front.as_dvec3();
    let entity = |id, kind, ahead| Entity {
        id,
        kind,
        position: home + ahead,
        yaw: (hut.front.x as f32).atan2(-hut.front.z as f32),
        pitch: 0.0,
        swings: 0,
        hurts: 0,
        burning: false,
        name: String::new(),
    };
    let species = Species::Cat {
        coat: 1,
        tame: false,
        sitting: false,
        collar: 0,
    };
    let cat = EntityKind::Animal {
        species,
        shorn: false,
        young: false,
        loving: false,
    };
    creatures.receive(vec![
        entity(1, EntityKind::Witch { held: Block::Air }, ahead * 3.0),
        entity(2, cat, ahead * 3.6 + across.as_dvec3() * 1.2),
    ]);
    let mut boxes = Boxes::default();
    for creature in creatures.0.values() {
        boxes.creature(creature, camera.chunk_corner(), Light::DAY);
    }
    render(&device, &queue, &mut renderer, &camera, &boxes, "hut");
}

#[test]
#[ignore = "needs a graphics card"]
fn landmarks_are_drawn() {
    use worldgen::LandmarkKind::{Igloo, Pyramid, Temple, Wreck};
    let (device, queue) = open_gpu();
    let generator = Generator::new(42);
    let all: Vec<_> = world::columns_around(60)
        .into_iter()
        .filter_map(|column| generator.landmark(column))
        .collect();
    for (kind, name, ahead, aside, up, tilt) in [
        (Pyramid, "pyramid", 24, 12, 9.0, -0.25),
        (Igloo, "igloo", 11, 5, 4.0, -0.25),
        (Wreck, "wreck", 9, 11, 7.0, -0.4),
        (Temple, "temple", 14, 5, 5.0, -0.1),
    ] {
        let mark = all.iter().find(|mark| mark.kind == kind).expect(name);
        let mut renderer = new_renderer(&device, &queue);
        let mut terrain = Terrain::new();
        let across = IVec3::new(mark.front.z, 0, mark.front.x);
        let place = mark.center + mark.front * ahead + across * aside;
        let place = place.as_dvec3() + DVec3::new(0.5, up, 0.5);
        let center = world::split(place.floor().as_ivec3()).0.xz();
        let air: world::Column = std::array::from_fn(|_| Arc::new(Chunk::filled(Block::Air)));
        // Only what is close is worth the wait.
        for offset in columns_around(world::VIEW_COLUMNS + 1) {
            let column = match offset.abs().max_element() < 4 {
                true => generator.column(center + offset),
                false => air.clone(),
            };
            terrain.insert(center + offset, column);
        }
        build(&mut terrain, &device, &mut renderer, place);
        let mut camera = Camera::new(place);
        let toward = mark.center.as_dvec3() - place;
        camera.turn((toward.x as f32).atan2(-toward.z as f32), tilt);
        let mut boxes = Boxes::default();
        if kind == Igloo {
            let mut creatures = Creatures::default();
            let animals = [
                (Species::PolarBear { angry: false }, false, 7.6, 1.8, -0.7),
                (Species::PolarBear { angry: false }, true, 8.6, 3.0, 0.3),
                (Species::Fox { white: true }, false, 8.9, 4.2, 0.9),
                (Species::Fox { white: false }, false, 9.0, 5.4, 1.8),
                (
                    Species::Bee {
                        angry: false,
                        pollen: true,
                    },
                    false,
                    9.6,
                    3.4,
                    0.6,
                ),
            ];
            let animals = animals.into_iter().enumerate();
            let animals = animals.map(|(i, (species, young, ahead, aside, turn))| {
                let place = mark.front.as_dvec3() * ahead + across.as_dvec3() * aside;
                let place = mark.center.as_dvec3() + DVec3::new(0.5, 0.0, 0.5) + place;
                let place = (0..6)
                    .map(|up| place + DVec3::Y * up as f64)
                    .find(|place| !terrain.world.is_solid(place.floor().as_ivec3()));
                Entity {
                    id: i as u32,
                    kind: EntityKind::Animal {
                        species,
                        shorn: false,
                        young,
                        loving: false,
                    },
                    position: place.unwrap(),
                    yaw: (mark.front.x as f32).atan2(-mark.front.z as f32) + turn,
                    pitch: 0.0,
                    swings: 0,
                    hurts: 0,
                    burning: false,
                    name: String::new(),
                }
            });
            creatures.receive(animals.collect());
            for creature in creatures.0.values() {
                boxes.creature(creature, camera.chunk_corner(), Light::DAY);
            }
        }
        render(&device, &queue, &mut renderer, &camera, &boxes, name);
    }
}

#[test]
#[ignore = "needs a graphics card"]
fn a_wither_is_drawn() {
    let (device, queue) = open_gpu();
    let mut renderer = new_renderer(&device, &queue);
    let mut terrain = Terrain::new();
    for offset in columns_around(world::VIEW_COLUMNS + 1) {
        let mut column: world::Column =
            std::array::from_fn(|_| Arc::new(Chunk::filled(Block::Air)));
        column[0] = Arc::new(Chunk::filled(Block::Netherrack));
        terrain.insert(offset, column);
    }
    let ground = |x: i32, y: i32, z: i32| IVec3::new(x, world::CHUNK_SIZE + y, z);
    // Another one, about to be called.
    for (x, y) in [(-4, 0), (-5, 1), (-4, 1), (-3, 1)] {
        terrain.set_block(ground(x, y, -7), Block::SoulSand);
    }
    for x in [-5, -4] {
        terrain.set_block(ground(x, 2, -7), Block::PlacedSkull);
    }
    // A beacon behind them, with one square of gold.
    let beacon = ground(8, 1, -9);
    for i in 0..9 {
        terrain.set_block(
            beacon + IVec3::new(i % 3 - 1, -1, i / 3 - 1),
            Block::GoldBlock,
        );
    }
    terrain.set_block(beacon, Block::Beacon);
    assert_eq!(world::beacon_level(&terrain.world, beacon), 1);
    let mut camera = Camera::new(ground(0, 2, 0).as_dvec3());
    camera.turn(0.0, -0.05);
    build(&mut terrain, &device, &mut renderer, camera.position);
    let small = Gear {
        held: Block::IronSword,
        young: true,
        ..Gear::default()
    };
    let knight = Gear {
        held: Block::Trident,
        armor: Armor {
            helmet: Block::GoldHelmet,
            chestplate: Block::IronChestplate,
            leggings: Block::Air,
            boots: Block::LeatherBoots,
        },
        young: false,
    };
    let swimmer = |species| EntityKind::Animal {
        species,
        shorn: false,
        young: false,
        loving: false,
    };
    let entity = |id, kind, x: f64, z: f64| Entity {
        id,
        kind,
        position: ground(0, 0, 0).as_dvec3() + DVec3::new(x, 0.0, z),
        yaw: 2.8,
        pitch: 0.0,
        swings: 0,
        hurts: 0,
        burning: false,
        name: String::new(),
    };
    let mut creatures = Creatures::default();
    creatures.receive(vec![
        entity(1, EntityKind::Wither { growing: false }, 0.0, -6.0),
        entity(2, EntityKind::Wither { growing: true }, 4.5, -9.0),
        entity(3, EntityKind::WitherSkeleton {}, 2.5, -5.0),
        entity(
            4,
            EntityKind::Skeleton {
                gear: knight.clone(),
            },
            3.8,
            -5.0,
        ),
        entity(5, EntityKind::Skull {}, -1.0, -3.0),
        entity(
            6,
            EntityKind::Stray {
                gear: Gear::default(),
            },
            -1.4,
            -4.0,
        ),
        entity(
            7,
            EntityKind::Husk {
                gear: Gear::default(),
            },
            -2.4,
            -4.0,
        ),
        entity(8, EntityKind::CaveSpider {}, 0.4, -3.2),
        entity(9, EntityKind::Spider {}, 1.7, -3.8),
        entity(
            10,
            EntityKind::Drowned {
                gear: knight.clone(),
            },
            -3.4,
            -4.4,
        ),
        entity(15, EntityKind::Zombie { gear: small }, -2.6, -3.0),
        entity(14, EntityKind::Trident {}, -1.6, -2.4),
        entity(11, swimmer(Species::Squid {}), 1.0, -2.6),
        entity(12, swimmer(Species::Fish { coat: 0 }), -0.35, -2.7),
        entity(13, swimmer(Species::Fish { coat: 2 }), 0.2, -3.0),
    ]);
    let mut boxes = Boxes::default();
    for creature in creatures.0.values() {
        boxes.creature(creature, camera.chunk_corner(), Light::DAY);
    }
    let corner = camera.chunk_corner();
    boxes.furniture(Block::Beacon, 0, beacon, corner, Light::DAY);
    boxes.sky_beam(beacon, corner);
    let mut ui = Ui::new(WIDTH, HEIGHT);
    use crate::hud;
    use protocol::Stack;
    let items = [
        Block::WitherSkull,
        Block::Crossbow,
        Block::LoadedCrossbow,
        Block::Trident,
        Block::DiscMeadow,
        Block::EnchantedBook,
        Block::Lead,
        Block::IronDoor,
        Block::Jukebox,
    ];
    hud::inventory(&mut ui, &items.map(|block| Stack::new(block, 1)), 0);
    hud::boss(&mut ui, 200, true);
    render_with(
        &device,
        &queue,
        &mut renderer,
        &camera,
        &boxes,
        &ui,
        "wither",
    );
}

#[test]
#[ignore = "needs a graphics card"]
fn a_mine_is_drawn() {
    let (device, queue) = open_gpu();
    let mut renderer = new_renderer(&device, &queue);
    let generator = Generator::new(42);
    let mine = world::columns_around(2)
        .into_iter()
        .find_map(|square| generator.mineshaft(square * 20))
        .expect("a mine near the start");
    let nest = mine.spawners().next().expect("spiders");
    let mut terrain = Terrain::new();
    load(&mut terrain, generator, nest.as_dvec3());
    let open = |side: &IVec3| {
        let free = |far: i32| !terrain.world.block(nest + *side * far).is_opaque();
        (1..=8).filter(|far| free(*far)).count()
    };
    let back = world::FACINGS.into_iter().max_by_key(open).unwrap();
    for far in [3, 9] {
        terrain.set_block(nest + back * far + IVec3::Y * 2, Block::Glowstone);
    }
    let place = (nest + back * 8).as_dvec3() + DVec3::new(0.5, 0.7, 0.5);
    build(&mut terrain, &device, &mut renderer, place);
    let mut camera = Camera::new(place);
    camera.turn((-back.x as f32).atan2(back.z as f32), 0.0);
    let mut boxes = Boxes::default();
    let corner = camera.chunk_corner();
    for (place, block) in terrain.models() {
        let turn = block.turn().unwrap_or(0);
        boxes.furniture(block, turn, place, corner, Light { sky: 0, lamp: 160 });
    }
    render(&device, &queue, &mut renderer, &camera, &boxes, "mine");
}

#[test]
#[ignore = "needs a graphics card"]
fn the_way_to_the_end_is_drawn() {
    let (device, queue) = open_gpu();
    let mut renderer = new_renderer(&device, &queue);
    let center = worldgen::Stronghold::closest(42, DVec3::ZERO).center;
    let mut terrain = Terrain::new();
    let place = center.as_dvec3() + DVec3::new(-5.0, 5.2, 5.5);
    load(&mut terrain, Generator::new(42), place);
    for side in world::END_FRAMES {
        terrain.set_block(center + IVec3::Y + side, Block::FullEndFrame);
    }
    for side in world::columns_around(1) {
        let portal = center + IVec3::new(side.x, 1, side.y);
        terrain.set_block(portal, Block::EndPortal);
    }
    build(&mut terrain, &device, &mut renderer, place);
    let mut camera = Camera::new(place);
    camera.turn(std::f32::consts::FRAC_PI_4, -0.6);
    let mut boxes = Boxes::default();
    for side in world::columns_around(1) {
        let portal = center + IVec3::new(side.x, 1, side.y);
        let corner = camera.chunk_corner();
        boxes.furniture(Block::EndPortal, 0, portal, corner, Light::FULL);
    }
    render(
        &device,
        &queue,
        &mut renderer,
        &camera,
        &boxes,
        "stronghold",
    );

    let mut terrain = Terrain::new();
    let place = worldgen::ARRIVAL.as_dvec3() + DVec3::new(-14.0, 22.0, 30.0);
    load(&mut terrain, Generator::new(42), place);
    build(&mut terrain, &device, &mut renderer, place);
    let mut camera = Camera::new(place);
    camera.turn(-std::f32::consts::FRAC_PI_4 * 1.3, -0.25);
    let still = |id, kind, position, yaw| Entity {
        id,
        kind,
        position,
        yaw,
        pitch: 0.0,
        swings: 0,
        hurts: 0,
        burning: false,
        name: String::new(),
    };
    let ahead = camera.look().as_dvec3();
    let right = ahead.cross(DVec3::Y).normalize();
    let mut entities = vec![
        still(
            0,
            EntityKind::Dragon {},
            place + ahead * 17.0,
            camera.yaw + 2.5,
        ),
        still(
            1,
            EntityKind::Breath {},
            place + ahead * 7.0 + right * 3.0,
            0.0,
        ),
        still(
            2,
            EntityKind::Cloud {},
            place + ahead * 9.0 - right * 4.0 - DVec3::Y * 3.0,
            0.0,
        ),
    ];
    for (i, (top, _)) in worldgen::pillars(42).into_iter().enumerate() {
        let position = top.as_dvec3() + DVec3::new(0.5, 1.0, 0.5);
        entities.push(still(3 + i as u32, EntityKind::Crystal {}, position, 0.0));
    }
    let mut creatures = Creatures::default();
    creatures.receive(entities);
    let mut boxes = Boxes::default();
    let corner = camera.chunk_corner();
    for creature in creatures.0.values() {
        boxes.creature(creature, corner, Light::DAY);
    }
    let beams: Vec<_> = creatures.healers().collect();
    assert!(!beams.is_empty());
    for (from, to) in beams {
        boxes.beam(from, to, corner);
    }
    render(&device, &queue, &mut renderer, &camera, &boxes, "end");
}

#[test]
#[ignore = "needs a graphics card"]
fn an_outer_island_is_drawn() {
    let (device, queue) = open_gpu();
    let mut renderer = new_renderer(&device, &queue);
    let (landing, back) = worldgen::landing(42, 0);
    let place = landing.as_dvec3() + DVec3::new(-7.0, 6.0, 9.0);
    let mut terrain = Terrain::new();
    load(&mut terrain, Generator::new(42), place);
    terrain.set_block(back, Block::EndGateway);
    for y in [-1, 1] {
        terrain.set_block(back + IVec3::Y * y, Block::Bedrock);
    }
    build(&mut terrain, &device, &mut renderer, place);
    let mut camera = Camera::new(place);
    camera.turn(std::f32::consts::FRAC_PI_4, -0.3);
    let boxes = Boxes::default();
    render(&device, &queue, &mut renderer, &camera, &boxes, "outer_end");
}

#[test]
#[ignore = "needs a graphics card"]
fn minecarts_are_drawn() {
    use crate::hud;
    use protocol::Stack;
    let (device, queue) = open_gpu();
    let mut renderer = new_renderer(&device, &queue);
    let mut terrain = Terrain::new();
    for square in columns_around(world::VIEW_COLUMNS + 1) {
        let air: world::Column = std::array::from_fn(|_| Arc::new(Chunk::filled(Block::Air)));
        terrain.insert(square, air);
    }
    for (x, z) in (-40..40).flat_map(|x| (-50..30).map(move |z| (x, z))) {
        terrain.set_block(IVec3::new(x, 19, z), Block::Grass);
    }
    let east = |block: Block| block.facing_to(IVec3::X);
    for x in 1..5 {
        for y in 20..20 + x.min(2) {
            terrain.set_block(IVec3::new(x, y, -5), Block::Stone);
        }
    }
    for (x, y, z, block) in [
        (-4, 20, -3, Block::Rail),
        (-4, 20, -2, Block::RailCurve.facing_to(IVec3::X)),
        (-4, 20, -4, Block::Rail),
        (-4, 20, -5, Block::RailCurve),
        (-3, 20, -5, Block::RailEast),
        (-2, 20, -5, Block::OnPoweredRailEast),
        (-1, 20, -5, Block::OnPoweredRailEast),
        (0, 20, -5, east(Block::RailUp)),
        (1, 21, -5, east(Block::OnPoweredRailUp)),
        (2, 22, -5, Block::RailEast),
        (3, 22, -5, Block::RailEast),
        (-3, 20, -2, Block::DetectorRailEast),
        (-2, 20, -2, Block::OnDetectorRailEast),
        (-1, 20, -2, Block::PoweredRailEast),
        (0, 20, -2, Block::PoweredRailEast),
        (1, 20, -2, Block::RailEast),
        (2, 20, -2, Block::RailCurve.facing_to(IVec3::NEG_X)),
        (2, 20, -1, Block::Rail),
    ] {
        terrain.set_block(IVec3::new(x, y, z), block);
    }
    let mut camera = Camera::new(DVec3::new(0.0, 24.6, 1.5));
    camera.turn(0.0, -0.75);
    build(&mut terrain, &device, &mut renderer, camera.position);
    let half = std::f32::consts::FRAC_PI_2;
    let entity = |id, kind, position, pitch| Entity {
        id,
        kind,
        position,
        yaw: half,
        pitch,
        swings: 0,
        hurts: 0,
        burning: false,
        name: String::new(),
    };
    let friend = EntityKind::Player {
        hidden: false,
        gliding: false,
        sitting: true,
        held: Block::Air,
        other: Block::Air,
        guards: false,
        armor: Armor {
            helmet: Block::Air,
            chestplate: Block::Air,
            leggings: Block::Air,
            boots: Block::Air,
        },
    };
    let ridden = DVec3::new(-1.2, 20.0625, -1.5);
    let mut creatures = Creatures::default();
    creatures.receive(vec![
        entity(1, EntityKind::Minecart {}, ridden, 0.0),
        entity(2, friend.clone(), ridden + protocol::seat(half, -0.2), 0.0),
        entity(
            3,
            EntityKind::ChestMinecart {},
            DVec3::new(0.5, 20.5625, -4.5),
            half / 2.0,
        ),
    ]);
    let mut boxes = Boxes::default();
    for creature in creatures.0.values() {
        boxes.creature(creature, camera.chunk_corner(), Light::DAY);
    }
    let mut ui = Ui::new(WIDTH, HEIGHT);
    let items = [
        Block::Rail,
        Block::PoweredRail,
        Block::DetectorRail,
        Block::Minecart,
        Block::ChestMinecart,
    ];
    hud::inventory(&mut ui, &items.map(|block| Stack::new(block, 1)), 0);
    render_with(
        &device,
        &queue,
        &mut renderer,
        &camera,
        &boxes,
        &ui,
        "minecarts",
    );

    let mut camera = Camera::new(DVec3::new(20.0, 22.0, 4.0));
    camera.turn(0.0, -0.25);
    build(&mut terrain, &device, &mut renderer, camera.position);
    let mut creatures = Creatures::default();
    let horse = |i: u32| {
        let species = Species::Horse {
            coat: i as u8,
            saddled: i == 1,
            armor: match i {
                0 => Block::GoldHorseArmor,
                1 => Block::DiamondHorseArmor,
                2 => Block::IronHorseArmor,
                _ => Block::Air,
            },
        };
        let kind = EntityKind::Animal {
            species,
            shorn: false,
            young: i == 4,
            loving: false,
        };
        let x = 15.6 + i as f64 * 2.2;
        entity(i, kind, DVec3::new(x, 20.0, -0.5 - (i % 2) as f64), 0.0)
    };
    let mut herd: Vec<Entity> = (0..5).map(horse).collect();
    let up = protocol::seat(half, -0.1) + DVec3::Y * 1.1;
    herd.push(entity(9, friend, herd[1].position + up, 0.0));
    for (i, one) in herd.iter_mut().enumerate() {
        one.yaw = if i == 1 || i == 5 { half } else { 2.6 };
    }
    creatures.receive(herd);
    let mut boxes = Boxes::default();
    for creature in creatures.0.values() {
        boxes.creature(creature, camera.chunk_corner(), Light::DAY);
    }
    let mut ui = Ui::new(WIDTH, HEIGHT);
    let things = [Block::Saddle, Block::DiamondHorseArmor].map(|block| Stack::new(block, 1));
    hud::inventory(&mut ui, &things, 0);
    render_with(
        &device,
        &queue,
        &mut renderer,
        &camera,
        &boxes,
        &ui,
        "horses",
    );
}

#[test]
#[ignore = "needs a graphics card"]
fn frames_and_stands_are_drawn() {
    let (device, queue) = open_gpu();
    let mut renderer = new_renderer(&device, &queue);
    let mut terrain = Terrain::new();
    for square in columns_around(world::VIEW_COLUMNS + 1) {
        let air: world::Column = std::array::from_fn(|_| Arc::new(Chunk::filled(Block::Air)));
        terrain.insert(square, air);
    }
    for (x, z) in (-20..20).flat_map(|x| (-20..20).map(move |z| (x, z))) {
        terrain.set_block(IVec3::new(x, 19, z), Block::Planks);
        if z == -4 {
            for y in 20..24 {
                terrain.set_block(IVec3::new(x, y, z), Block::StoneBrick);
            }
        }
    }
    let mut camera = Camera::new(DVec3::new(0.5, 21.6, 0.6));
    camera.turn(0.0, -0.15);
    build(&mut terrain, &device, &mut renderer, camera.position);
    let entity = |id, kind, position, yaw| Entity {
        id,
        kind,
        position,
        yaw,
        pitch: 0.0,
        swings: 0,
        hurts: 0,
        burning: false,
        name: String::new(),
    };
    let mut entities = Vec::new();
    let shown = [
        (Block::Diamond, 0),
        (Block::DiamondSword, 1),
        (Block::Air, 0),
        (Block::Chest, 0),
        (Block::Compass, 0),
        (Block::Clock, 0),
    ];
    for (i, (held, turn)) in shown.into_iter().enumerate() {
        let place = DVec3::new(i as f64 - 1.5, 22.125, -2.94);
        let kind = EntityKind::Frame { held, turn };
        entities.push(entity(i as u32 + 1, kind, place, std::f32::consts::PI));
    }
    let stands = [
        [Block::Air; 5],
        [
            Block::IronHelmet,
            Block::DiamondChestplate,
            Block::IronLeggings,
            Block::LeatherBoots,
            Block::DiamondSword,
        ],
    ];
    for (i, things) in stands.into_iter().enumerate() {
        let [helmet, chestplate, leggings, boots, held] = things;
        let armor = Armor {
            helmet,
            chestplate,
            leggings,
            boots,
        };
        let kind = EntityKind::ArmorStand { held, armor };
        let place = DVec3::new(i as f64 * 1.6 - 0.3, 20.0, -2.0);
        entities.push(entity(i as u32 + 20, kind, place, 3.5));
    }
    let mut creatures = Creatures::default();
    creatures.receive(entities);
    let mut boxes = Boxes::default();
    for creature in creatures.0.values() {
        boxes.creature(creature, camera.chunk_corner(), Light::DAY);
    }
    render(&device, &queue, &mut renderer, &camera, &boxes, "displays");
}

#[test]
#[ignore = "needs a graphics card"]
fn a_map_is_drawn() {
    let (device, queue) = open_gpu();
    let generator = Generator::new(42);
    let mut renderer = new_renderer(&device, &queue);
    let mut terrain = Terrain::new();
    let spawn = generator.spawn();
    let mut camera = Camera::new(spawn + DVec3::Y * 1.62);
    camera.turn(0.8, -0.1);
    load(&mut terrain, generator, spawn);
    build(&mut terrain, &device, &mut renderer, spawn);
    let mut map = crate::map::Map::new();
    for _ in 0..crate::textures::MAP_TILES {
        map.update(&terrain.world, spawn);
    }
    renderer.paint_map(&queue, std::mem::take(&mut map.painted));
    let mut ui = Ui::new(WIDTH, HEIGHT);
    let friends = [
        ("Alice", DVec3::new(-60.0, 0.0, 30.0)),
        ("Bob", DVec3::X * 900.0),
    ];
    let friends = friends.map(|(name, away)| (name, spawn + away));
    let start = Some(spawn - DVec3::Z * 40.0);
    map.draw(&mut ui, (spawn, camera.yaw), start, friends.into_iter());
    let boxes = Boxes::default();
    render_with(&device, &queue, &mut renderer, &camera, &boxes, &ui, "map");
}

#[test]
#[ignore = "needs a graphics card"]
fn boats_are_drawn() {
    let (device, queue) = open_gpu();
    let mut renderer = new_renderer(&device, &queue);
    let mut terrain = Terrain::new();
    for square in columns_around(world::VIEW_COLUMNS + 1) {
        let air: world::Column = std::array::from_fn(|_| Arc::new(Chunk::filled(Block::Air)));
        terrain.insert(square, air);
    }
    for (x, z) in (-40..40).flat_map(|x| (-50..30).map(move |z| (x, z))) {
        terrain.set_block(IVec3::new(x, 18, z), Block::Sand);
        terrain.set_block(IVec3::new(x, 19, z), Block::Water);
        terrain.set_block(IVec3::new(x, 20, z), Block::Water);
    }
    let mut camera = Camera::new(DVec3::new(0.5, 22.6, 1.0));
    camera.turn(0.0, -0.4);
    build(&mut terrain, &device, &mut renderer, camera.position);
    let entity = |id, kind, position, yaw| Entity {
        id,
        kind,
        position,
        yaw,
        pitch: 0.0,
        swings: 0,
        hurts: 0,
        burning: false,
        name: String::new(),
    };
    let friend = |leggings| EntityKind::Player {
        hidden: false,
        gliding: false,
        sitting: true,
        held: Block::Air,
        other: Block::Air,
        guards: false,
        armor: Armor {
            helmet: Block::Air,
            chestplate: Block::Air,
            leggings,
            boots: leggings,
        },
    };
    let full = (DVec3::new(-0.8, 20.76, -3.0), 1.9);
    let mut creatures = Creatures::default();
    creatures.receive(vec![
        entity(1, EntityKind::Boat {}, full.0, full.1),
        entity(
            2,
            friend(Block::Air),
            full.0 + protocol::seat(full.1, protocol::FRONT_SEAT),
            full.1,
        ),
        entity(
            3,
            friend(Block::IronLeggings),
            full.0 + protocol::seat(full.1, protocol::BACK_SEAT),
            full.1,
        ),
        entity(4, EntityKind::Boat {}, DVec3::new(2.4, 20.76, -4.0), 0.5),
        entity(
            5,
            EntityKind::Bobber { owner: 2 },
            DVec3::new(2.6, 20.76, -1.6),
            0.0,
        ),
        entity(
            7,
            EntityKind::Animal {
                species: Species::Cow {},
                shorn: false,
                young: false,
                loving: false,
            },
            DVec3::new(-2.6, 20.9, -5.0),
            2.2,
        ),
        entity(
            8,
            EntityKind::Lead {
                animal: 7,
                holder: 0,
            },
            DVec3::new(0.5, 20.9, -5.5),
            0.0,
        ),
        entity(
            6,
            EntityKind::Bobber { owner: 9 },
            DVec3::new(0.6, 20.76, -1.6),
            0.0,
        ),
    ]);
    let mut boxes = Boxes::default();
    for creature in creatures.0.values() {
        boxes.creature(creature, camera.chunk_corner(), Light::DAY);
    }
    let hand = camera.rod_tip();
    for (hand, bobber) in creatures.lines(hand) {
        boxes.line(hand, bobber, camera.chunk_corner(), Light::DAY);
    }
    boxes.hand(
        camera.eyes_matrix(),
        Some(Block::FishingRod),
        0.0,
        false,
        Light::DAY,
    );
    boxes.other_hand(camera.eyes_matrix(), Block::Shield, true, Light::DAY);
    render(&device, &queue, &mut renderer, &camera, &boxes, "boats");
}

#[test]
#[ignore = "needs a graphics card"]
fn a_city_of_the_end_is_drawn() {
    let (device, queue) = open_gpu();
    let mut renderer = new_renderer(&device, &queue);
    let far = IVec2::new((world::Realm::End.center() + 3000) / CHUNK_SIZE, 0);
    let city = columns_around(6)
        .into_iter()
        .filter_map(|square| worldgen::City::near(42, far + square * 16))
        .find(|city| city.ship_chest().is_some())
        .unwrap();
    let ship = city.ship_chest().unwrap().as_dvec3();
    let line = (ship - city.center.as_dvec3()).with_y(0.0) / 2.0;
    let aside = DVec3::new(line.z, 0.0, -line.x).normalize() * 44.0;
    let middle = city.center.as_dvec3() + line;
    let place = middle + aside + DVec3::Y * 26.0;
    let mut terrain = Terrain::new();
    load(&mut terrain, Generator::new(42), place);
    build(&mut terrain, &device, &mut renderer, place);
    let mut camera = Camera::new(place);
    let look = -aside;
    camera.turn((look.x as f32).atan2(-look.z as f32), -0.2);
    let mut creatures = Creatures::default();
    let right = line.normalize();
    let flyer = |i: u32, side: f64, gliding| Entity {
        id: i,
        kind: EntityKind::Player {
            hidden: false,
            gliding,
            sitting: false,
            held: Block::FireworkRocket,
            other: Block::Air,
            guards: false,
            armor: Armor {
                helmet: Block::Air,
                chestplate: Block::Elytra,
                leggings: Block::Air,
                boots: Block::Air,
            },
        },
        position: place - aside.normalize() * 4.0 + right * side - DVec3::Y * 2.0,
        yaw: camera.yaw + 0.5,
        pitch: 0.0,
        swings: 0,
        hurts: 0,
        burning: false,
        name: String::new(),
    };
    let other = |i: u32, side: f64, kind| Entity {
        kind,
        ..flyer(i, side, false)
    };
    creatures.receive(vec![
        flyer(1, -1.5, true),
        flyer(2, 1.8, false),
        other(3, -0.3, EntityKind::Shulker { open: false }),
        other(4, 0.9, EntityKind::Shulker { open: true }),
        other(5, 0.3, EntityKind::Bullet {}),
    ]);
    let mut boxes = Boxes::default();
    for creature in creatures.0.values() {
        boxes.creature(creature, camera.chunk_corner(), Light::DAY);
    }
    render(&device, &queue, &mut renderer, &camera, &boxes, "city");
}

#[test]
#[ignore = "needs a graphics card"]
fn a_village_is_drawn() {
    let (device, queue) = open_gpu();
    let mut renderer = new_renderer(&device, &queue);
    let generator = Generator::new(42);
    let village = world::columns_around(6)
        .iter()
        .find_map(|square| worldgen::Village::near(&generator, square * 24))
        .unwrap();
    let mut terrain = Terrain::new();
    let place = village.center.as_dvec3() + DVec3::new(-30.0, 24.0, 30.0);
    load(&mut terrain, generator, place);
    build(&mut terrain, &device, &mut renderer, place);
    let mut camera = Camera::new(place);
    camera.turn(std::f32::consts::FRAC_PI_4, -0.55);
    let mut boxes = Boxes::default();
    let corner = camera.chunk_corner();
    for (place, block) in terrain.models() {
        let bottom = terrain.world.block(place - IVec3::Y);
        let turn = block.turn().or(bottom.turn()).unwrap_or(0);
        boxes.furniture(block, turn, place, corner, Light::DAY);
    }
    render(&device, &queue, &mut renderer, &camera, &boxes, "village");
}

#[test]
#[ignore = "needs a graphics card"]
fn new_screens_are_drawn() {
    use crate::hud;
    use protocol::{Offer, Stack};
    let (device, queue) = open_gpu();
    let mut renderer = new_renderer(&device, &queue);
    let mut slots = vec![Stack::new(Block::Air, 0); protocol::SHOWN_SLOTS];
    slots[0] = Stack::new(Block::DiamondPickaxe, 1);
    slots[0].wear = 900;
    slots[0].levels = [4, 2, 0, 1, 0, 0, 1, 0];
    slots[protocol::OFF_HAND] = Stack::new(Block::Shield, 1);
    for (i, block) in [
        Block::Lapis,
        Block::Book,
        Block::MilkBucket,
        Block::Egg,
        Block::Snowball,
        Block::SnowLayer,
        Block::Cake,
    ]
    .into_iter()
    .chain([
        Block::OakSapling,
        Block::SequoiaSapling,
        Block::AcaciaSapling,
    ])
    .chain([Block::Bookshelf, Block::GoldenApple, Block::Apple])
    .take(protocol::HAND_SLOTS + 2)
    .enumerate()
    {
        slots[i + 1] = Stack::new(block, 9 + i as u32);
    }
    let offers = [10, 20, 30].map(|levels| Offer {
        wants: Stack::new(Block::Lapis, levels / 10),
        gives: slots[0].clone(),
        levels,
        left: 1,
    });
    let mut ui = Ui::new(1920, 1080);
    let mouse = (ui.width / 2.0 + 10.0, ui.height / 2.0 - 50.0);
    hud::inventory(&mut ui, &slots, 0);
    hud::health(&mut ui, 17, 3);
    hud::hunger(&mut ui, 12);
    hud::experience(&mut ui, (24, 140));
    hud::boss(&mut ui, 170, false);
    hud::pockets(&mut ui, &slots, hud::Window::Trade, mouse);
    hud::offers(&mut ui, &slots, &offers, false, 24, mouse);
    let camera = Camera::new(DVec3::new(0.0, 100.0, 0.0));
    render_with(
        &device,
        &queue,
        &mut renderer,
        &camera,
        &Boxes::default(),
        &ui,
        "screens",
    );
    let mut ui = Ui::new(WIDTH, HEIGHT);
    hud::pockets(&mut ui, &slots, hud::Window::Inventory, mouse);
    render_with(
        &device,
        &queue,
        &mut renderer,
        &camera,
        &Boxes::default(),
        &ui,
        "inventory",
    );
    let mut ui = Ui::new(WIDTH, HEIGHT);
    let window = hud::Window::Creative { row: 11 };
    hud::pockets(&mut ui, &slots, window, mouse);
    let boxes = Boxes::default();
    render_with(
        &device,
        &queue,
        &mut renderer,
        &camera,
        &boxes,
        &ui,
        "creative",
    );
    let mut ui = Ui::new(WIDTH, HEIGHT);
    let window = hud::Window::Chest { is_double: true };
    for (i, slot) in slots[protocol::CHEST_START..].iter_mut().enumerate() {
        *slot = Stack::new(Block::Lapis, i as u32 + 1);
    }
    hud::pockets(&mut ui, &slots, window, mouse);
    render_with(
        &device,
        &queue,
        &mut renderer,
        &camera,
        &boxes,
        &ui,
        "chests",
    );
    let mut ui = Ui::new(WIDTH, HEIGHT);
    let [first, second] = protocol::FORGED_SLOTS;
    slots[first] = Stack {
        wear: 200,
        ..Stack::new(Block::IronPickaxe, 1)
    };
    slots[second] = Stack::new(Block::IronIngot, 7);
    slots[protocol::RESULT_SLOT] = Stack::new(Block::IronPickaxe, 1);
    hud::pockets(&mut ui, &slots, hud::Window::Anvil, mouse);
    hud::anvil(&mut ui, &slots, 5, "Bob's old digger, the 3rd one");
    render_with(
        &device,
        &queue,
        &mut renderer,
        &camera,
        &boxes,
        &ui,
        "anvil",
    );
    let mut ui = Ui::new(WIDTH, HEIGHT);
    let brewed = [
        Block::AwkwardPotion,
        Block::Air,
        Block::SplashHealingPotion,
        Block::NetherWart,
        Block::BlazePowder,
    ];
    for (i, block) in brewed.into_iter().enumerate() {
        let count = if block == Block::Air { 0 } else { 1 };
        slots[protocol::CHEST_START + i] = Stack::new(block, count);
    }
    let window = hud::Window::Stand {
        fuel: 180,
        done: 120,
    };
    hud::pockets(&mut ui, &slots, window, mouse);
    let mut effects = world::Effects::default();
    effects.add(world::Effect::Speed, 2, 83.0);
    effects.add(world::Effect::NightVision, 1, 480.0);
    hud::effects(&mut ui, &effects);
    render_with(
        &device,
        &queue,
        &mut renderer,
        &camera,
        &boxes,
        &ui,
        "stand",
    );
    let mut ui = Ui::new(WIDTH, HEIGHT);
    let window = hud::Window::Creative {
        row: hud::last_row(),
    };
    hud::pockets(&mut ui, &slots, window, mouse);
    render_with(
        &device,
        &queue,
        &mut renderer,
        &camera,
        &boxes,
        &ui,
        "potions",
    );
    let mut menu = crate::menu::Menu::new("Alice".into());
    menu.key(winit::keyboard::KeyCode::Tab, None);
    for letter in ["s", "e", "c", "r"] {
        menu.key(winit::keyboard::KeyCode::KeyA, Some(letter));
    }
    let ui = menu.ui((WIDTH, HEIGHT));
    render_with(&device, &queue, &mut renderer, &camera, &boxes, &ui, "menu");
}

#[test]
#[ignore = "needs a graphics card"]
fn redstone_is_drawn() {
    use crate::hud;
    use protocol::Stack;
    let (device, queue) = open_gpu();
    let mut renderer = new_renderer(&device, &queue);
    let mut terrain = Terrain::new();
    let mut camera = Camera::new(DVec3::new(0.5, 25.5, 1.5));
    camera.turn(0.0, -0.75);
    for offset in columns_around(world::VIEW_COLUMNS + 1) {
        let air: world::Column = std::array::from_fn(|_| Arc::new(Chunk::filled(Block::Air)));
        terrain.insert(offset, air);
    }
    for i in 0..60 * 60 {
        terrain.set_block(IVec3::new(i % 60 - 30, 19, i / 60 - 40), Block::StoneBrick);
    }
    let side = Block::Piston.facing_to(IVec3::NEG_X);
    for (x, y, z, block) in [
        (-5, 20, -2, Block::OnLever),
        (-4, 20, -2, Block::LitRedstone),
        (-3, 20, -2, Block::OnRepeaterEast),
        (-2, 20, -2, Block::LitRedstone),
        (-1, 20, -2, Block::LitRedstone),
        (-1, 20, -3, Block::LitRedstone),
        (0, 20, -2, Block::Stone),
        (0, 21, -2, Block::LitRedstone),
        (1, 21, -2, Block::LitRedstoneLamp),
        (4, 20, -2, Block::Lever),
        (4, 20, -3, Block::Redstone),
        (3, 20, -3, Block::Redstone),
        (5, 20, -3, Block::Repeater4East),
        (5, 20, -2, Block::OnRepeaterNorth),
        (6, 20, -3, Block::RedstoneLamp),
        (-5, 20, -5, Block::StonePressurePlate),
        (-4, 20, -5, Block::OnStonePressurePlate),
        (-3, 20, -5, Block::StoneButton),
        (-2, 20, -5, Block::OnStoneButton),
        (0, 20, -5, Block::RedstoneTorch),
        (1, 20, -5, Block::OffRedstoneTorch),
        (3, 20, -5, Block::PistonUp),
        (8, 20, -4, Block::Stone),
        (8, 21, -4, Block::Stone),
        (8, 20, -3, Block::WallLever),
        (8, 21, -3, Block::OnWallLever),
        (7, 20, -4, Block::WallStoneButton.facing_to(IVec3::NEG_X)),
        (7, 21, -4, Block::WallRedstoneTorch.facing_to(IVec3::NEG_X)),
        (9, 21, -4, Block::OffWallRedstoneTorch.facing_to(IVec3::X)),
        (5, 20, -6, side),
        (4, 20, -6, Block::PistonHead.facing_to(IVec3::NEG_X)),
        (7, 20, -6, Block::Piston),
        (0, 20, -7, Block::RedstoneOre),
        (-1, 20, -7, Block::NetherQuartzOre),
        (1, 20, -7, Block::QuartzBlock),
        (-2, 20, -1, Block::OnComparator.facing_to(IVec3::NEG_Z)),
        (0, 20, -1, Block::Subtractor.facing_to(IVec3::X)),
        (2, 20, -1, Block::Observer),
        (4, 20, -1, Block::OnObserver.facing_to(IVec3::NEG_Z)),
        (5, 20, -1, Block::ObserverUp),
        (-5, 20, -4, Block::Dispenser),
        (-6, 20, -4, Block::Dropper),
        (-7, 20, -4, Block::DispenserUp),
        (-8, 20, -4, Block::NoteBlock),
        (-9, 20, -4, Block::JukeboxFair),
        (-6, 20, -8, Block::StickyPiston),
        (-6, 20, -7, Block::PistonHead),
        (-6, 20, -6, Block::Planks),
        (-3, 20, -8, Block::PistonUp),
        (-3, 21, -8, Block::PistonHeadUp),
    ] {
        terrain.set_block(IVec3::new(x, y, z), block);
    }
    build(&mut terrain, &device, &mut renderer, camera.position);
    let mut boxes = Boxes::default();
    for (place, block) in terrain.models() {
        if !block.is_circuit() {
            let turn = block.turn().unwrap_or(0);
            boxes.furniture(block, turn, place, camera.chunk_corner(), Light::DAY);
            continue;
        }
        boxes.circuit(&terrain.world, place, camera.chunk_corner(), Light::DAY);
    }
    let mut ui = Ui::new(WIDTH, HEIGHT);
    let items = [
        Block::Redstone,
        Block::RedstoneTorch,
        Block::Lever,
        Block::StoneButton,
        Block::StonePressurePlate,
        Block::RedstoneRepeater,
        Block::Comparator,
        Block::Observer,
        Block::Quartz,
        Block::StickyPiston,
    ];
    hud::inventory(&mut ui, &items.map(|block| Stack::new(block, 5)), 0);
    render_with(
        &device,
        &queue,
        &mut renderer,
        &camera,
        &boxes,
        &ui,
        "redstone",
    );
}

#[test]
#[ignore = "needs a graphics card"]
fn shapes_are_drawn() {
    use crate::hud;
    use protocol::Stack;
    let (device, queue) = open_gpu();
    let mut renderer = new_renderer(&device, &queue);
    let mut terrain = Terrain::new();
    let mut camera = Camera::new(DVec3::new(0.5, 24.0, 2.5));
    camera.turn(0.0, -0.5);
    for offset in columns_around(world::VIEW_COLUMNS + 1) {
        let air: world::Column = std::array::from_fn(|_| Arc::new(Chunk::filled(Block::Air)));
        terrain.insert(offset, air);
    }
    for i in 0..60 * 60 {
        terrain.set_block(IVec3::new(i % 60 - 30, 19, i / 60 - 40), Block::Grass);
    }
    // A small house: stairs for the roof, slabs on its top.
    for x in -6..=-1 {
        for z in -10..=-6 {
            for y in 20..23 {
                let is_wall = x == -6 || x == -1 || z == -10 || z == -6;
                if is_wall && !(x == -3 && z == -6 && y < 22) {
                    terrain.set_block(IVec3::new(x, y, z), Block::StoneBrick);
                }
            }
        }
        for step in 0..3 {
            for (z, facing) in [(-5 - step, IVec3::NEG_Z), (-11 + step, IVec3::Z)] {
                let stairs = Block::PlankStairs.facing_to(facing);
                terrain.set_block(IVec3::new(x, 22 + step, z), stairs);
            }
        }
        terrain.set_block(IVec3::new(x, 25, -8), Block::PlankSlab);
    }
    let stairs = Block::CobblestoneStairs;
    for (x, y, z, block) in [
        (-4, 20, -5, Block::Air),
        (-5, 21, -5, Block::WallTorch),
        (-3, 20, -5, stairs.facing_to(IVec3::NEG_Z)),
        (1, 20, -4, Block::StoneSlab),
        (2, 20, -4, Block::StoneSlab),
        (3, 20, -4, Block::StoneSlabTop),
        (1, 20, -6, stairs.facing_to(IVec3::X)),
        (2, 20, -6, stairs.facing_to(IVec3::NEG_X).raised()),
        (-8, 20, -4, stairs.facing_to(IVec3::NEG_X)),
        (-8, 20, -5, stairs.facing_to(IVec3::NEG_X)),
        (-8, 20, -3, stairs.facing_to(IVec3::Z)),
        (-7, 20, -3, stairs.facing_to(IVec3::Z)),
        (-10, 20, -3, stairs.facing_to(IVec3::NEG_Z)),
        (-11, 20, -3, stairs.facing_to(IVec3::X)),
        (-11, 20, -2, stairs.facing_to(IVec3::X)),
        (4, 20, -6, Block::Sandstone),
        (4, 21, -6, Block::Sandstone),
        (4, 20, -5, Block::Ladder),
        (4, 21, -5, Block::Ladder),
        (5, 21, -6, Block::WallTorch.facing_to(IVec3::X)),
        (-1, 20, 0, Block::JungleLog),
        (-1, 21, 0, Block::JungleLog),
        (-1, 21, 1, Block::CocoaRipe),
        (0, 21, 0, Block::CocoaYellow.facing_to(IVec3::X)),
        (-2, 21, 0, Block::CocoaGreen.facing_to(IVec3::NEG_X)),
        (1, 20, -8, Block::Fence),
        (-1, 20, -4, Block::Anvil),
        (0, 20, -5, Block::DamagedAnvil.facing_to(IVec3::X)),
        (-2, 20, -3, Block::IronBlock),
        (-3, 20, -4, Block::BrewingStand),
        (3, 20, 0, Block::SideHopper.facing_to(IVec3::NEG_X)),
        (4, 20, 0, Block::Hopper),
        (-3, 20, -5, Block::Melon),
        (2, 20, -1, Block::ShulkerBox),
        (3, 20, -2, Block::Sign),
        (4, 20, -2, Block::Sign.facing_to(IVec3::NEG_X)),
        (6, 20, -3, Block::CyanBedFoot),
        (6, 20, -2, Block::CyanBedHead),
        (7, 20, -3, Block::BedFoot),
        (7, 20, -2, Block::BedHead),
        (0, 21, -5, Block::Air),
        (-1, 21, -5, Block::WallSign),
        (1, 20, -1, Block::Pumpkin),
        (8, 20, -5, Block::Cake),
        (7, 20, -5, Block::EatenCake3),
        (0, 20, -1, Block::CarvedPumpkin.facing_to(IVec3::Z)),
        (-1, 20, -1, Block::JackOLantern.facing_to(IVec3::Z)),
        (-1, 20, -2, Block::GoldBlock),
        (-1, 21, -2, Block::BerryBush1),
        (-5, 21, -2, Block::FullBeeNest.facing_to(IVec3::Z)),
        (-6, 21, -2, Block::Beehive.facing_to(IVec3::Z)),
        (-4, 21, -2, Block::HoneyBlock),
        (0, 21, -1, Block::BerryBush2),
        (1, 21, -1, Block::BerryBush3),
        (0, 20, -3, Block::DiamondBlock),
        (2, 20, -8, Block::Fence),
        (2, 20, -10, Block::GlassPane),
        (2, 21, -10, Block::RedStainedGlassPane),
        (3, 20, -10, Block::YellowStainedGlassPane),
        (3, 21, -10, Block::CyanStainedGlassPane),
        (4, 20, -10, Block::GlassPane),
        (4, 21, -10, Block::GlassPane),
        (6, 20, -10, Block::IronBars),
        (6, 21, -10, Block::IronBars),
        (7, 20, -10, Block::IronBars),
        (7, 21, -10, Block::IronBars),
        (8, 20, -10, Block::IronBars),
        (8, 21, -10, Block::IronBars),
        (2, 20, -9, Block::GlassPane),
        (8, 20, -7, Block::Trapdoor),
        (8, 20, -8, Block::Stone),
        (8, 21, -7, Block::OpenTrapdoor),
        (7, 20, -7, Block::IronTrapdoorTop),
        (7, 21, -7, Block::OpenIronTrapdoor),
        (7, 21, -8, Block::Stone),
        (8, 21, -8, Block::Stone),
        (8, 20, -9, Block::IronBars),
        (3, 20, -8, Block::FenceGate),
        (4, 20, -8, Block::Fence),
        (5, 20, -8, Block::OpenGate),
        (6, 20, -8, Block::Fence),
        (6, 20, -7, Block::Fence),
        (6, 20, -6, Block::Fence),
        (-6, 20, -4, Block::CobblestoneWall),
        (-5, 20, -4, Block::CobblestoneWall),
        (-4, 20, -4, Block::CobblestoneWall),
        (-6, 20, -5, Block::MossyCobblestoneWall),
        (-6, 21, -4, Block::Lantern),
        (-4, 21, -4, Block::Torch),
        (5, 20, -4, Block::NetherBrickFence),
        (5, 21, -4, Block::NetherBrickFence),
        (5, 22, -4, Block::NetherBrickFence),
        (4, 22, -4, Block::NetherBrickFence),
        (4, 21, -4, Block::HangingLantern),
        (-2, 20, -3, Block::Campfire),
        (0, 20, -2, Block::OffCampfire),
        (1, 20, -4, Block::Barrel),
        (1, 21, -4, Block::BarrelUp),
        (2, 20, -5, Block::LitSmoker),
        (3, 20, -5, Block::LitBlastFurnace),
    ] {
        terrain.set_block(IVec3::new(x, y, z), block);
    }
    let minerals = [
        Block::EmeraldBlock,
        Block::LapisBlock,
        Block::RedstoneBlock,
        Block::CoalBlock,
        Block::HayBale,
        Block::QuartzStairs.facing_to(IVec3::NEG_Z),
        Block::QuartzSlab,
    ];
    for (i, block) in minerals.into_iter().enumerate() {
        terrain.set_block(IVec3::new(i as i32 - 9, 20, -2), block);
    }
    // Colors, behind the rest: glass is in front of the others.
    for color in 0..16 {
        let kinds = [Dyed::Glass, Dyed::Terracotta, Dyed::Concrete, Dyed::Powder];
        for (i, kind) in kinds.into_iter().enumerate() {
            let (i, x) = (i as i32, color as i32 - 9);
            let place = IVec3::new(x, 21 + i * 2, -14 - i.min(1));
            terrain.set_block(place, kind.of(color));
        }
    }
    let bricks = [Block::Clay, Block::Terracotta, Block::Bricks];
    for (i, block) in bricks.into_iter().enumerate() {
        terrain.set_block(IVec3::new(6 + i as i32, 20, -4), block);
    }
    let layers = Block::ALL.into_iter().filter(|block| block.layers() > 0);
    for block in layers {
        terrain.set_block(IVec3::new(block.layers() - 9, 20, -1), block);
    }
    for (i, color) in world::COLORS.iter().enumerate() {
        let i = i as i32;
        terrain.set_block(IVec3::new(8 + i % 8, 20 + i / 8, -14), color.wool);
        let carpet = IVec3::new(9 + i % 4, 20, -6 - i / 4);
        terrain.set_block(carpet, color.carpet);
    }
    build(&mut terrain, &device, &mut renderer, camera.position);
    let mut boxes = Boxes::default();
    let corner = camera.chunk_corner();
    for (place, block) in terrain.models() {
        if block.is_sign() {
            let text = "Alice's house\nabcgjpqy ABC 09\n!?&#+-=/\nmind the gap :)";
            boxes.sign(block, place, text, corner, Light::DAY);
            continue;
        }
        let turn = block.turn().unwrap_or(0);
        boxes.furniture(block, turn, place, corner, Light::DAY);
    }
    let slab = IVec3::new(2, 20, -4);
    boxes.outline(terrain.world.bounds(slab).corners(slab), corner);
    let mut ui = Ui::new(WIDTH, HEIGHT);
    let long = "<Alice> this one is so long that it can't be on one line. ".repeat(4);
    let lines = ["Bob joined", &long, "<Bob> nice house!"];
    hud::chat(&mut ui, &lines, Some("/give oak log 20"));
    let items = [
        Block::SweetBerries,
        Block::Honeycomb,
        Block::HoneyBottle,
        Block::SandstoneStairs,
        Block::Fence,
        Block::CobblestoneWall,
        Block::Lantern,
        Block::Campfire,
        Block::Brick,
        Block::RedStainedGlass,
    ];
    hud::inventory(&mut ui, &items.map(|block| Stack::new(block, 5)), 0);
    hud::sign(&mut ui, "Bob's house\nkeep o");
    render_with(
        &device,
        &queue,
        &mut renderer,
        &camera,
        &boxes,
        &ui,
        "shapes",
    );
}
