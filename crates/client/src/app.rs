use std::{
    error::Error,
    path::Path,
    sync::Arc,
    time::{Duration, Instant},
};

use winit::{
    application::ApplicationHandler,
    event::{
        DeviceEvent, DeviceId, ElementState, KeyEvent, MouseButton, MouseScrollDelta, WindowEvent,
    },
    event_loop::{ActiveEventLoop, EventLoop},
    keyboard::{KeyCode, PhysicalKey},
    window::{CursorGrabMode, Fullscreen, Window, WindowId},
};

use server::Server;

use crate::{
    connection::Connection,
    game::Game,
    gpu::Gpu,
    renderer::{Renderer, Scene},
};

const SAVE_FOLDER: &str = "save";
const SEED: u32 = 42;
/// Radians per unit of mouse movement.
const MOUSE_SENSITIVITY: f32 = 0.002;
/// After a freeze, don't jump forward by the whole missed time.
const MAX_FRAME_TIME: Duration = Duration::from_millis(100);

/// Without an address, plays alone on a server inside the game.
pub fn run(address: Option<String>, name: &str) -> Result<(), Box<dyn Error>> {
    let (server, address) = match address {
        Some(address) if address.contains(':') => (None, address),
        Some(host) => (None, format!("{host}:{}", protocol::DEFAULT_PORT)),
        None => {
            let server = Server::start("127.0.0.1:0", Path::new(SAVE_FOLDER), SEED)?;
            let address = server.address.to_string();
            (Some(server), address)
        }
    };
    let connection = Connection::join(&address, name)
        .map_err(|error| format!("cannot join {address}: {error}"))?;
    let mut app = App {
        game: Some(Game::new(connection)),
        screen: None,
        error: None,
    };
    EventLoop::new()?.run_app(&mut app)?;
    // Leave before the server stops, so that it saves us.
    app.game = None;
    drop(server);
    app.error.map_or(Ok(()), Err)
}

/// winit only lets us create the window once the event loop runs, hence the Options.
struct App {
    /// Moves into the screen when it opens.
    game: Option<Game>,
    screen: Option<Screen>,
    error: Option<Box<dyn Error>>,
}

struct Screen {
    window: Arc<Window>,
    gpu: Gpu,
    renderer: Renderer,
    game: Game,
    mouse_captured: bool,
    last_frame: Instant,
}

impl Screen {
    fn open(event_loop: &ActiveEventLoop, game: Game) -> Result<Self, Box<dyn Error>> {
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
            game,
            mouse_captured: false,
            last_frame: Instant::now(),
        })
    }

    fn frame(&mut self) {
        let elapsed = self.last_frame.elapsed();
        self.last_frame = Instant::now();
        self.game.measure(elapsed);
        self.game.update(
            &self.gpu.device,
            &mut self.renderer.chunks,
            elapsed.min(MAX_FRAME_TIME).as_secs_f64(),
        );

        let size = (self.gpu.config.width, self.gpu.config.height);
        let boxes = self.game.boxes();
        let ui = self
            .game
            .ui(size, self.renderer.chunks.stats(), self.mouse_captured);
        let Gpu { device, queue, .. } = &self.gpu;
        let scene = Scene {
            camera: &self.game.player.camera,
            boxes: &boxes,
            under_water: self.game.is_under_water(),
            ui: &ui,
        };
        let drawn = self.gpu.draw(&self.window, |encoder, target| {
            self.renderer.draw(device, queue, encoder, target, &scene);
        });
        if !drawn {
            // Hidden window: vsync no longer slows us down, so don't burn the CPU.
            std::thread::sleep(Duration::from_millis(10));
        }
        self.window.request_redraw();
    }

    fn toggle_fullscreen(&self) {
        let fullscreen = match self.window.fullscreen() {
            Some(_) => None,
            None => Some(Fullscreen::Borderless(None)),
        };
        self.window.set_fullscreen(fullscreen);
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
        if !capture {
            self.game.release_everything();
        }
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        let Some(game) = self.game.take() else {
            return;
        };
        match Screen::open(event_loop, game) {
            Ok(screen) => self.screen = Some(screen),
            Err(error) => {
                self.error = Some(error);
                event_loop.exit();
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let Some(screen) = &mut self.screen else {
            return;
        };
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => {
                screen.gpu.resize(size);
                screen
                    .renderer
                    .resize(&screen.gpu.device, &screen.gpu.config);
            }
            WindowEvent::RedrawRequested => screen.frame(),
            // We won't be told about keys released while in another window.
            WindowEvent::Focused(false) => screen.capture_mouse(false),
            WindowEvent::MouseInput { state, button, .. } => {
                let pressed = state == ElementState::Pressed;
                if screen.mouse_captured {
                    screen.game.mouse_button(button, pressed);
                } else if pressed && button == MouseButton::Left {
                    screen.capture_mouse(true);
                }
            }
            WindowEvent::MouseWheel { delta, .. } => screen.game.scroll(match delta {
                MouseScrollDelta::LineDelta(_, y) => y,
                MouseScrollDelta::PixelDelta(position) => position.y as f32 / 40.0,
            }),
            WindowEvent::KeyboardInput {
                event:
                    KeyEvent {
                        physical_key: PhysicalKey::Code(key),
                        state,
                        repeat: false,
                        ..
                    },
                ..
            } => match key {
                KeyCode::Escape if state.is_pressed() => {
                    if screen.mouse_captured {
                        screen.capture_mouse(false);
                    } else {
                        event_loop.exit();
                    }
                }
                KeyCode::F11 if state.is_pressed() => screen.toggle_fullscreen(),
                _ => screen.game.key(key, state.is_pressed()),
            },
            _ => {}
        }
    }

    fn device_event(&mut self, _: &ActiveEventLoop, _: DeviceId, event: DeviceEvent) {
        if let (Some(screen), DeviceEvent::MouseMotion { delta: (x, y) }) =
            (&mut self.screen, event)
            && screen.mouse_captured
        {
            screen
                .game
                .player
                .camera
                .turn(x as f32 * MOUSE_SENSITIVITY, -y as f32 * MOUSE_SENSITIVITY);
        }
    }
}
