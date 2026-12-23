use std::{
    error::Error,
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

use glam::DVec3;
use server::Server;

use crate::{
    camera::Camera,
    game::Game,
    gpu::Gpu,
    menu::{Menu, Session},
    models::Boxes,
    renderer::{Renderer, Scene},
};

/// Radians per unit of mouse movement.
const MOUSE_SENSITIVITY: f32 = 0.002;
/// After a freeze, don't jump forward by the whole missed time.
const MAX_FRAME_TIME: Duration = Duration::from_millis(100);

/// Without an address, starts with the menu.
pub fn run(address: Option<String>, name: String) -> Result<(), Box<dyn Error>> {
    let page = match address {
        Some(address) => Page::play(Session::start(&address, &name, "")?),
        None => Page::Menu(Menu::new(name.clone())),
    };
    let mut app = App {
        page: Some(page),
        name,
        screen: None,
        error: None,
    };
    EventLoop::new()?.run_app(&mut app)?;
    app.error.map_or(Ok(()), Err)
}

enum Page {
    Menu(Menu),
    Game {
        game: Box<Game>,
        /// After the game: we must leave before the server stops.
        _server: Option<Server>,
    },
}

impl Page {
    fn play(session: Session) -> Self {
        Self::Game {
            game: Box::new(Game::new(session.connection)),
            _server: session.server,
        }
    }
}

/// winit only lets us create the window once the event loop runs, hence the Options.
struct App {
    /// Moves into the screen when it opens.
    page: Option<Page>,
    name: String,
    screen: Option<Screen>,
    error: Option<Box<dyn Error>>,
}

struct Screen {
    window: Arc<Window>,
    gpu: Gpu,
    renderer: Renderer,
    page: Page,
    name: String,
    mouse_captured: bool,
    last_frame: Instant,
}

impl Screen {
    fn open(
        event_loop: &ActiveEventLoop,
        page: Page,
        name: String,
    ) -> Result<Self, Box<dyn Error>> {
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
            page,
            name,
            mouse_captured: false,
            last_frame: Instant::now(),
        })
    }

    fn frame(&mut self) {
        let elapsed = self.last_frame.elapsed();
        self.last_frame = Instant::now();
        let size = (self.gpu.config.width, self.gpu.config.height);
        let drawn = match &mut self.page {
            Page::Menu(menu) => {
                let ui = menu.ui(size);
                let session = menu.joined();
                // Only the sky and its clouds.
                let mut camera = Camera::new(DVec3::Y * 150.0);
                camera.turn(0.0, 0.3);
                let scene = Scene {
                    camera: &camera,
                    boxes: &Boxes::default(),
                    under_water: false,
                    night_vision: false,
                    gloom: 0.0,
                    flash: 0.0,
                    time: world::MORNING,
                    dials: [0.0; 2],
                    ui: &ui,
                };
                let drawn = draw(&self.gpu, &self.window, &mut self.renderer, &scene);
                if let Some(session) = session {
                    self.page = Page::play(session);
                }
                drawn
            }
            Page::Game { game, .. } => {
                game.measure(elapsed);
                game.update(
                    &self.gpu.device,
                    &mut self.renderer.chunks,
                    elapsed.min(MAX_FRAME_TIME).as_secs_f64(),
                );
                self.renderer
                    .paint_map(&self.gpu.queue, std::mem::take(&mut game.map.painted));
                let lost = game.take_lost();
                let needs_mouse = game.has_pockets_open() && self.mouse_captured;
                let boxes = game.boxes();
                let ui = game.ui(size, self.renderer.chunks.stats(), self.mouse_captured);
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
                let drawn = draw(&self.gpu, &self.window, &mut self.renderer, &scene);
                if let Some(reason) = lost {
                    self.open_menu(reason);
                } else if needs_mouse {
                    self.capture_mouse(false);
                }
                drawn
            }
        };
        if !drawn {
            // Hidden window: vsync no longer slows us down, so don't burn the CPU.
            std::thread::sleep(Duration::from_millis(10));
        }
        self.window.request_redraw();
    }

    /// Leaves the game, and saves the world if we were alone.
    fn open_menu(&mut self, message: String) {
        self.capture_mouse(false);
        let mut menu = Menu::new(self.name.clone());
        menu.say(message);
        self.page = Page::Menu(menu);
        self.renderer.chunks.clear();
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
        if !capture && let Page::Game { game, .. } = &mut self.page {
            game.release_everything();
        }
    }
}

/// Returns false if the window can't be drawn to right now.
fn draw(gpu: &Gpu, window: &Window, renderer: &mut Renderer, scene: &Scene) -> bool {
    gpu.draw(window, |encoder, target| {
        renderer.draw(&gpu.device, &gpu.queue, encoder, target, scene);
    })
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        let Some(page) = self.page.take() else {
            return;
        };
        match Screen::open(event_loop, page, self.name.clone()) {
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
            WindowEvent::KeyboardInput {
                event:
                    KeyEvent {
                        physical_key: PhysicalKey::Code(key),
                        state,
                        repeat,
                        text,
                        ..
                    },
                ..
            } => {
                let pressed = state.is_pressed();
                match (&mut screen.page, key) {
                    (_, KeyCode::F11) if pressed && !repeat => screen.toggle_fullscreen(),
                    (Page::Menu(menu), KeyCode::Escape) => {
                        if pressed && !repeat && !menu.cancel() {
                            event_loop.exit();
                        }
                    }
                    (Page::Menu(menu), _) if pressed => menu.key(key, text.as_deref()),
                    (Page::Game { game, .. }, _) if game.is_typing() => {
                        if pressed {
                            game.type_key(key, text.as_deref());
                        }
                    }
                    (Page::Game { game, .. }, _)
                        if game.is_naming()
                            && !matches!(key, KeyCode::Escape | KeyCode::ShiftLeft) =>
                    {
                        if pressed {
                            game.type_name(key, text.as_deref());
                        }
                    }
                    (Page::Game { game, .. }, _)
                        if pressed
                            && !repeat
                            && screen.mouse_captured
                            && !game.has_pockets_open()
                            && (key == KeyCode::KeyT || text.as_deref() == Some("/")) =>
                    {
                        // The key itself isn't part of it, but the start of a command is.
                        game.start_typing(if key == KeyCode::KeyT { "" } else { "/" });
                    }
                    (Page::Game { game, .. }, KeyCode::KeyE)
                        if pressed
                            && !repeat
                            && (screen.mouse_captured || game.has_pockets_open()) =>
                    {
                        // Once open, the next frame lets go of the mouse.
                        if game.has_pockets_open() {
                            game.close_pockets();
                            screen.capture_mouse(true);
                        } else {
                            game.open_inventory();
                        }
                    }
                    (Page::Game { game, .. }, KeyCode::Escape)
                        if pressed && !repeat && game.has_pockets_open() =>
                    {
                        game.close_pockets();
                        screen.capture_mouse(true);
                    }
                    (Page::Game { .. }, KeyCode::Escape) if pressed && !repeat => {
                        if screen.mouse_captured {
                            screen.capture_mouse(false);
                        } else {
                            screen.open_menu(String::new());
                        }
                    }
                    (Page::Game { game, .. }, _) if !repeat => game.key(key, pressed),
                    _ => {}
                }
            }
            WindowEvent::MouseInput { state, button, .. } => {
                let pressed = state == ElementState::Pressed;
                if let Page::Game { game, .. } = &mut screen.page {
                    if game.has_pockets_open() {
                        if pressed {
                            let config = &screen.gpu.config;
                            game.click(button, (config.width, config.height));
                        }
                    } else if screen.mouse_captured {
                        game.mouse_button(button, pressed);
                    } else if pressed && button == MouseButton::Left {
                        screen.capture_mouse(true);
                    }
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                if let Page::Game { game, .. } = &mut screen.page {
                    game.move_mouse(position.x as f32, position.y as f32);
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                if let Page::Game { game, .. } = &mut screen.page {
                    game.scroll(match delta {
                        MouseScrollDelta::LineDelta(_, y) => y,
                        MouseScrollDelta::PixelDelta(position) => position.y as f32 / 40.0,
                    });
                }
            }
            _ => {}
        }
    }

    fn device_event(&mut self, _: &ActiveEventLoop, _: DeviceId, event: DeviceEvent) {
        if let (Some(screen), DeviceEvent::MouseMotion { delta: (x, y) }) =
            (&mut self.screen, event)
            && screen.mouse_captured
            && let Page::Game { game, .. } = &mut screen.page
        {
            game.player
                .camera
                .turn(x as f32 * MOUSE_SENSITIVITY, -y as f32 * MOUSE_SENSITIVITY);
        }
    }
}
