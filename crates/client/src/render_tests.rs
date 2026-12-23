//! Draws into an image instead of a window, then reads the pixels back.
//! Set SAVE_FRAMES to a folder to look at the images.

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use glam::{DVec3, IVec3, Vec3Swizzles};
use world::{Block, CHUNK_SIZE, Chunk, World, columns_around};
use worldgen::Generator;

use crate::{
    camera::Camera, mesh::chunk_mesh, renderer::Renderer, sky_light::SkyLight, terrain::Terrain,
    ui::Ui,
};

const WIDTH: u32 = 1920;
const HEIGHT: u32 = 1080;
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

struct Image(Vec<u8>);

impl Image {
    fn pixel(&self, x: u32, y: u32) -> [u8; 3] {
        let i = ((y * WIDTH + x) * 4) as usize;
        [self.0[i], self.0[i + 1], self.0[i + 2]]
    }
}

fn open_gpu() -> (wgpu::Device, wgpu::Queue) {
    let instance =
        wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let adapter = pollster::block_on(instance.request_adapter(&Default::default())).unwrap();
    pollster::block_on(adapter.request_device(&Default::default())).unwrap()
}

fn new_renderer(device: &wgpu::Device, queue: &wgpu::Queue) -> Renderer {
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
    let mut ui = Ui::new(WIDTH, HEIGHT);
    ui.label(2.0, 2.0, name);
    renderer.draw(
        device,
        queue,
        &mut encoder,
        &image.create_view(&Default::default()),
        camera,
        &ui,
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
    let mesh = chunk_mesh(&world, chunk_position, &light);
    renderer.chunks.insert(&device, chunk_position, &mesh);
    let image = render(&device, &queue, &mut renderer, &camera, "block");
    let is_block = |x, y| {
        let [_, green, blue] = image.pixel(x, y);
        green > blue
    };
    assert!(is_block(WIDTH / 2, HEIGHT / 2), "block missing");
    assert!(!is_block(2, 2), "sky missing");
}

#[test]
#[ignore = "needs a graphics card"]
fn terrain_loads_around_the_camera_and_unloads_behind_it() {
    let (device, queue) = open_gpu();
    let mut renderer = new_renderer(&device, &queue);
    let mut terrain = Terrain::new(42);
    let mut camera;
    // In a tunnel below the origin's surroundings.
    let generator = Generator::new(42);
    let cave = (0..200_000)
        .map(|i| IVec3::new(i % 100, 20 + i / 10_000, i / 100 % 100))
        .find(|p| (-1..3).all(|y| generator.is_cave(p.x, p.y + y, p.z, generator.ground(p.x, p.z))))
        .unwrap();
    for (name, position, turn) in [
        ("terrain_near", DVec3::new(0.5, 130.0, 0.5), (0.5, -0.1)),
        ("cave", cave.as_dvec3() + 0.5, (0.0, 0.0)),
        ("sun", DVec3::new(0.5, 130.0, 0.5), (1.9, 0.6)),
        (
            "terrain_far",
            DVec3::new(2_400_000.5, 130.0, 0.5),
            (0.5, -0.4),
        ),
    ] {
        camera = Camera::new(position);
        camera.turn(turn.0, turn.1);
        let start = Instant::now();
        while !terrain.is_loaded(position) {
            assert!(
                start.elapsed() < Duration::from_secs(60),
                "loading is stuck"
            );
            terrain.update(&device, &mut renderer.chunks, position);
            std::thread::sleep(Duration::from_millis(1));
        }
        let loading = start.elapsed();
        let most = columns_around(world::VIEW_COLUMNS + 3).len();
        assert!(terrain.world.columns.len() <= most, "old columns kept");
        render(&device, &queue, &mut renderer, &camera, name);
        eprintln!("{name}: {loading:?}, {:?}", renderer.chunks.stats());
        assert!(renderer.chunks.stats().triangles > 1000, "nothing drawn");
    }
}
