use std::{
    collections::HashSet,
    error::Error,
    sync::Arc,
    time::{Duration, Instant},
};

use glam::{DVec3, IVec3, Vec3};
use winit::{
    application::ApplicationHandler,
    event::{DeviceEvent, DeviceId, ElementState, KeyEvent, MouseButton, WindowEvent},
    event_loop::{ActiveEventLoop, EventLoop},
    keyboard::{KeyCode, PhysicalKey},
    window::{CursorGrabMode, Fullscreen, Window, WindowId},
};

use world::{Block, CHUNK_SIZE, Chunk, World};

use crate::{camera::Camera, chunks::Chunks, gpu::Gpu};

/// Cubes per second, from the ft_vox subject.
const SPEED: f32 = 1.0;
const FAST_MULTIPLIER: f32 = 20.0;
/// Radians per unit of mouse movement.
const MOUSE_SENSITIVITY: f32 = 0.002;
/// After a freeze, don't jump the camera forward by the whole missed time.
const MAX_FRAME_TIME: Duration = Duration::from_millis(100);

pub fn run() -> Result<(), Box<dyn Error>> {
    let mut app = App {
        game: None,
        error: None,
    };
    EventLoop::new()?.run_app(&mut app)?;
    app.error.map_or(Ok(()), Err)
}

/// winit only lets us create the window once the event loop runs, hence the Option.
struct App {
    game: Option<Game>,
    error: Option<Box<dyn Error>>,
}

struct Game {
    window: Arc<Window>,
    gpu: Gpu,
    chunks: Chunks,
    camera: Camera,
    /// Physical positions, so WASD is ZQSD on an AZERTY keyboard.
    held_keys: HashSet<KeyCode>,
    mouse_captured: bool,
    last_frame: Instant,
}

impl Game {
    fn new(event_loop: &ActiveEventLoop) -> Result<Self, Box<dyn Error>> {
        let attributes = Window::default_attributes()
            .with_title("ft_minecraft")
            .with_inner_size(winit::dpi::PhysicalSize::new(1920, 1080));
        let window = Arc::new(event_loop.create_window(attributes)?);
        let gpu = Gpu::new(window.clone())?;
        let mut chunks = Chunks::new(&gpu.device, &gpu.queue, gpu.config.format);
        let world = placeholder_world();
        for position in world.chunks.keys() {
            chunks.update(&gpu.device, &world, *position);
        }
        window.request_redraw();
        Ok(Self {
            window,
            gpu,
            chunks,
            camera: Camera::new(DVec3::new(0.5, 50.0, 60.0)),
            held_keys: HashSet::new(),
            mouse_captured: false,
            last_frame: Instant::now(),
        })
    }

    fn frame(&mut self) {
        let elapsed = self.last_frame.elapsed().min(MAX_FRAME_TIME);
        self.last_frame = Instant::now();
        self.move_camera(elapsed.as_secs_f32());

        self.chunks
            .look_from(&self.gpu.queue, &self.camera, self.gpu.aspect());
        if !self.gpu.draw(&self.window, |pass| self.chunks.draw(pass)) {
            // Hidden window: vsync no longer slows us down, so don't burn the CPU.
            std::thread::sleep(Duration::from_millis(10));
        }
        self.window.request_redraw();
    }

    fn move_camera(&mut self, seconds: f32) {
        let axis = |positive, negative| {
            self.held_keys.contains(&positive) as i8 as f32
                - self.held_keys.contains(&negative) as i8 as f32
        };
        let direction = Vec3::new(
            axis(KeyCode::KeyD, KeyCode::KeyA),
            axis(KeyCode::Space, KeyCode::ShiftLeft),
            axis(KeyCode::KeyW, KeyCode::KeyS),
        );
        let fast = self.held_keys.contains(&KeyCode::ControlLeft);
        let speed = if fast { SPEED * FAST_MULTIPLIER } else { SPEED };
        self.camera.travel(direction, speed * seconds);
    }

    fn key(&mut self, key: KeyCode, pressed: bool) {
        if !pressed {
            self.held_keys.remove(&key);
            return;
        }
        if !self.held_keys.insert(key) {
            return; // Key repeat.
        }
        match key {
            KeyCode::Escape => self.capture_mouse(false),
            KeyCode::F11 => {
                let fullscreen = match self.window.fullscreen() {
                    Some(_) => None,
                    None => Some(Fullscreen::Borderless(None)),
                };
                self.window.set_fullscreen(fullscreen);
            }
            _ => {}
        }
    }

    fn capture_mouse(&mut self, capture: bool) {
        let result = if capture {
            // Not every system supports Locked; Confined is the fallback.
            self.window
                .set_cursor_grab(CursorGrabMode::Locked)
                .or_else(|_| self.window.set_cursor_grab(CursorGrabMode::Confined))
        } else {
            self.window.set_cursor_grab(CursorGrabMode::None)
        };
        if let Err(error) = result {
            log::warn!("cannot change mouse capture: {error}");
        }
        self.window.set_cursor_visible(!capture);
        self.mouse_captured = capture;
    }
}

/// Small hills. Placeholder until the terrain generator.
fn placeholder_world() -> World {
    let mut world = World::default();
    for (x, y, z) in (-4..4).flat_map(|x| (0..2).flat_map(move |y| (-4..4).map(move |z| (x, y, z))))
    {
        let position = IVec3::new(x, y, z);
        let mut chunk = Chunk::empty();
        for x in 0..CHUNK_SIZE {
            for z in 0..CHUNK_SIZE {
                let column = position * CHUNK_SIZE + IVec3::new(x, 0, z);
                let hills = (column.x as f32 / 13.0).sin() + (column.z as f32 / 17.0).cos();
                let ground = 32 + (hills * 6.0) as i32;
                for y in 0..CHUNK_SIZE {
                    let block = match ground - (column.y + y) {
                        ..0 => Block::Air,
                        0 => Block::Grass,
                        1..4 => Block::Dirt,
                        _ => Block::Stone,
                    };
                    chunk.set(IVec3::new(x, y, z), block);
                }
            }
        }
        world.chunks.insert(position, chunk);
    }
    world
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.game.is_some() {
            return;
        }
        match Game::new(event_loop) {
            Ok(game) => self.game = Some(game),
            Err(error) => {
                self.error = Some(error);
                event_loop.exit();
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let Some(game) = &mut self.game else { return };
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => game.gpu.resize(size),
            WindowEvent::RedrawRequested => game.frame(),
            WindowEvent::Focused(false) => {
                // We won't be told about keys released while in another window.
                game.held_keys.clear();
                game.capture_mouse(false);
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Left,
                ..
            } => game.capture_mouse(true),
            WindowEvent::KeyboardInput {
                event:
                    KeyEvent {
                        physical_key: PhysicalKey::Code(key),
                        state,
                        ..
                    },
                ..
            } => game.key(key, state.is_pressed()),
            _ => {}
        }
    }

    fn device_event(&mut self, _: &ActiveEventLoop, _: DeviceId, event: DeviceEvent) {
        if let (Some(game), DeviceEvent::MouseMotion { delta: (x, y) }) = (&mut self.game, event)
            && game.mouse_captured
        {
            game.camera
                .turn(x as f32 * MOUSE_SENSITIVITY, -y as f32 * MOUSE_SENSITIVITY);
        }
    }
}
