use std::{
    collections::HashSet,
    error::Error,
    sync::Arc,
    time::{Duration, Instant},
};

use glam::{DVec3, Vec3};
use winit::{
    application::ApplicationHandler,
    event::{DeviceEvent, DeviceId, ElementState, KeyEvent, MouseButton, WindowEvent},
    event_loop::{ActiveEventLoop, EventLoop},
    keyboard::{KeyCode, PhysicalKey},
    window::{CursorGrabMode, Fullscreen, Window, WindowId},
};

use crate::{camera::Camera, gpu::Gpu, renderer::Renderer, terrain::Terrain, ui::Ui};

const SEED: u32 = 42;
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
    renderer: Renderer,
    terrain: Terrain,
    camera: Camera,
    /// Physical positions, so WASD is ZQSD on an AZERTY keyboard.
    held_keys: HashSet<KeyCode>,
    mouse_captured: bool,
    show_stats: bool,
    /// Average over the last frames, or the number would be unreadable.
    frame_seconds: f32,
    last_frame: Instant,
}

impl Game {
    fn new(event_loop: &ActiveEventLoop) -> Result<Self, Box<dyn Error>> {
        let attributes = Window::default_attributes()
            .with_title("ft_minecraft")
            .with_inner_size(winit::dpi::PhysicalSize::new(1920, 1080))
            .with_fullscreen(Some(Fullscreen::Borderless(None)));
        let window = Arc::new(event_loop.create_window(attributes)?);
        let gpu = Gpu::new(window.clone())?;
        let renderer = Renderer::new(&gpu.device, &gpu.queue, &gpu.config);
        window.request_redraw();
        Ok(Self {
            window,
            gpu,
            renderer,
            terrain: Terrain::new(SEED),
            camera: Camera::new(DVec3::new(0.5, 120.0, 0.5)),
            held_keys: HashSet::new(),
            mouse_captured: false,
            show_stats: true,
            frame_seconds: 1.0 / 60.0,
            last_frame: Instant::now(),
        })
    }

    fn frame(&mut self) {
        let elapsed = self.last_frame.elapsed();
        self.last_frame = Instant::now();
        self.frame_seconds += (elapsed.as_secs_f32() - self.frame_seconds) * 0.05;
        self.move_camera(elapsed.min(MAX_FRAME_TIME).as_secs_f32());
        self.terrain.update(
            &self.gpu.device,
            &mut self.renderer.chunks,
            self.camera.position,
        );

        let ui = self.ui();
        let Gpu { device, queue, .. } = &self.gpu;
        let drawn = self.gpu.draw(&self.window, |encoder, target| {
            self.renderer
                .draw(device, queue, encoder, target, &self.camera, &ui);
        });
        if !drawn {
            // Hidden window: vsync no longer slows us down, so don't burn the CPU.
            std::thread::sleep(Duration::from_millis(10));
        }
        self.window.request_redraw();
    }

    fn ui(&self) -> Ui {
        let mut ui = Ui::new(self.gpu.config.width, self.gpu.config.height);
        if self.show_stats {
            let stats = self.renderer.chunks.stats();
            let position = self.camera.position.floor();
            let lines = [
                format!("{:.0} FPS", 1.0 / self.frame_seconds),
                format!("{} triangles", stats.triangles),
                format!("{} cubes", stats.cubes),
                format!("{} chunks", stats.chunks),
                format!("x {} y {} z {}", position.x, position.y, position.z),
            ];
            for (i, line) in lines.iter().enumerate() {
                ui.label(2.0, 2.0 + i as f32 * 10.0, line);
            }
        }
        ui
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
            KeyCode::F3 => self.show_stats = !self.show_stats,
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
            WindowEvent::Resized(size) => {
                game.gpu.resize(size);
                game.renderer.resize(&game.gpu.device, &game.gpu.config);
            }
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
