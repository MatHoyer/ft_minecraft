//! Draws into an image instead of a window, then reads the pixels back.
//! Set SAVE_FRAMES to a folder to look at the images.

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use glam::{DVec3, IVec3, Vec3Swizzles};
use world::{Block, CHUNK_SIZE, Chunk, World, columns_around};

use crate::{camera::Camera, chunks::Chunks, gpu, mesh::chunk_mesh, terrain::Terrain};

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

fn render(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    chunks: &mut Chunks,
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
    chunks.look_from(queue, camera, WIDTH as f32 / HEIGHT as f32);
    let mut encoder = device.create_command_encoder(&Default::default());
    chunks.draw(&mut gpu::begin_pass(
        &mut encoder,
        &image.create_view(&Default::default()),
        &gpu::create_depth(device, WIDTH, HEIGHT),
    ));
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

    let mut chunks = Chunks::new(&device, &queue, FORMAT);
    chunks.insert(&device, chunk_position, &chunk_mesh(&world, chunk_position));
    let image = render(&device, &queue, &mut chunks, &camera, "block");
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
    let mut chunks = Chunks::new(&device, &queue, FORMAT);
    let mut terrain = Terrain::new(42);
    let mut camera = Camera::new(DVec3::ZERO);
    for (name, position) in [
        ("terrain_near", DVec3::new(0.5, 130.0, 0.5)),
        ("terrain_far", DVec3::new(2_400_000.5, 130.0, 0.5)),
    ] {
        camera.position = position;
        camera.turn(0.5, -0.1);
        let start = Instant::now();
        while !terrain.is_loaded(position) {
            assert!(
                start.elapsed() < Duration::from_secs(60),
                "loading is stuck"
            );
            terrain.update(&device, &mut chunks, position);
            std::thread::sleep(Duration::from_millis(1));
        }
        eprintln!("{name}: {:?}, {:?}", start.elapsed(), chunks.stats());
        let most = columns_around(world::VIEW_COLUMNS + 3).len();
        assert!(terrain.world.columns.len() <= most, "old columns kept");
        let image = render(&device, &queue, &mut chunks, &camera, name);
        let [red, _, blue] = image.pixel(WIDTH / 2, HEIGHT - 5);
        assert!(red.abs_diff(blue) < 60 || red > blue, "ground missing");
    }
}
