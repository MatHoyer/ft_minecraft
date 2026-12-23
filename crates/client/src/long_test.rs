//! Plays alone for a long time, to see if memory grows or frames get slower.
//! LONG_TEST_SECONDS=3600 cargo test --release -p client long_session -- --ignored --nocapture

use std::time::{Duration, Instant};

use server::Server;
use winit::{event::MouseButton, keyboard::KeyCode};

use crate::{
    connection::Connection,
    game::Game,
    render_tests::{FORMAT, HEIGHT, WIDTH, new_renderer, open_gpu},
    renderer::Scene,
};

const FRAME: Duration = Duration::from_micros(16_667);

/// Megabytes used by this process: main memory, and that of the graphics card.
/// Only known on Linux, 0 elsewhere.
fn memory() -> (u64, u64) {
    let field = |text: &str, name: &str| -> Option<u64> {
        let line = text.lines().find(|line| line.starts_with(name))?;
        line.split_whitespace().nth(1)?.parse().ok()
    };
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    let card = std::fs::read_dir("/proc/self/fdinfo")
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|file| std::fs::read_to_string(file.path()).ok())
        .filter_map(|text| field(&text, "drm-memory-vram:"))
        .max();
    (
        field(&status, "VmRSS:").unwrap_or(0) / 1024,
        card.unwrap_or(0) / 1024,
    )
}

#[test]
#[ignore = "needs a graphics card, and time"]
fn a_long_session_stays_light_and_smooth() {
    let seconds = std::env::var("LONG_TEST_SECONDS")
        .ok()
        .and_then(|text| text.parse().ok())
        .unwrap_or(40.0);
    let folder = std::env::temp_dir().join(format!("ft_minecraft_long_{}", std::process::id()));
    let server = Server::start("127.0.0.1:0", &folder, 42).unwrap();
    let connection = Connection::join(&server.address.to_string(), "Tester", "", "").unwrap();
    let mut game = Game::new(connection);
    let (device, queue) = open_gpu();
    let mut renderer = new_renderer(&device, &queue);
    let image = device
        .create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d {
                width: WIDTH,
                height: HEIGHT,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
            texture_binding_view_dimension: None,
        })
        .create_view(&Default::default());

    let start = Instant::now();
    let mut last = start;
    let mut slowest = Duration::ZERO;
    let mut late = 0;
    let mut frames = 0u32;
    let mut reports = Vec::new();
    let every = seconds / 20.0;
    game.key(KeyCode::KeyW, true);
    game.key(KeyCode::ControlLeft, true);
    game.mouse_button(MouseButton::Left, true);
    let mut flies = false;
    while start.elapsed().as_secs_f64() < seconds {
        let begin = Instant::now();
        let elapsed = (begin - last).as_secs_f64().min(0.1);
        last = begin;
        let time = start.elapsed().as_secs_f64();
        // Flies far at full speed, then walks and digs for a while.
        let wants_to_fly = time % 40.0 < 30.0;
        if wants_to_fly != flies {
            flies = wants_to_fly;
            game.player.flying = flies;
        }
        game.key(
            KeyCode::Space,
            flies && game.player.body.position.y < 110.0 || !flies && time % 2.0 < 1.0,
        );
        game.player
            .camera
            .turn((time * 0.05).sin() as f32 * 0.002, 0.0);
        game.player.camera.pitch = if flies { -0.2 } else { -0.8 };

        game.update(&device, &mut renderer.chunks, elapsed);
        renderer.paint_map(&queue, std::mem::take(&mut game.map.painted));
        assert_eq!(game.take_lost(), None);
        let boxes = game.boxes();
        let ui = game.ui((WIDTH, HEIGHT), renderer.chunks.stats(), true);
        let mut encoder = device.create_command_encoder(&Default::default());
        let scene = Scene {
            camera: &game.player.camera,
            boxes: &boxes,
            under_water: game.is_under_water(),
            night_vision: game.has_night_vision(),
            gloom: game.weather.gloom,
            flash: game.weather.flash(),
            time: game.time,
            dials: game.dials(),
            ui: &ui,
        };
        renderer.draw(&device, &queue, &mut encoder, &image, &scene);
        queue.submit([encoder.finish()]);
        device.poll(wgpu::PollType::wait_indefinitely()).unwrap();

        let spent = begin.elapsed();
        frames += 1;
        slowest = slowest.max(spent);
        late += (spent > Duration::from_millis(40)) as u32;
        if time > every * (reports.len() + 1) as f64 {
            let (main, card) = memory();
            eprintln!(
                "{time:6.0} s: {main} MB, card {card} MB, slowest frame {:.1} ms, \
                 {late} of {frames} under 25 FPS, {:.0} blocks away",
                slowest.as_secs_f64() * 1000.0,
                game.player.body.position.length(),
            );
            reports.push((main, card));
            slowest = Duration::ZERO;
        }
        std::thread::sleep(FRAME.saturating_sub(begin.elapsed()));
    }
    drop(game);
    drop(server);
    let _ = std::fs::remove_dir_all(folder);

    assert!(late * 1000 <= frames, "{late} slow frames of {frames}");
    // Compared with the first quarter, when everything around is loaded.
    let most = |reports: &[(u64, u64)]| {
        let main = reports.iter().map(|r| r.0).max().unwrap_or(0);
        (main, reports.iter().map(|r| r.1).max().unwrap_or(0))
    };
    let (before, after) = (most(&reports[..5]), most(&reports[15..]));
    // Memory of the card is reserved by blocks of 256 MB: one more is fine.
    assert!(
        after.0 <= before.0 * 5 / 4 + 50 && after.1 <= before.1 + 300,
        "memory grows: {before:?} MB, then {after:?} MB"
    );
}
