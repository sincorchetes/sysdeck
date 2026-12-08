//! The window: its surface, the program inside and the events between them.

use std::{
    sync::{Arc, mpsc::TryRecvError},
    time::Instant,
};

use sysdeck_terminal::host::{Screen, Size};
use winit::{
    application::ApplicationHandler,
    dpi::{LogicalSize, PhysicalPosition},
    event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent},
    event_loop::{ActiveEventLoop, EventLoopProxy},
    keyboard::ModifiersState,
    window::{Window, WindowId},
};

use crate::{
    grid,
    input::{self, Mouse},
    program::{self, Program},
    surface::Surface,
};

/// Output taken before drawing again, so a flood does not freeze the window.
const CHUNKS_PER_TURN: usize = 64;

struct Running {
    surface: Surface,
    program: Program,
    screen: Screen,
    modifiers: ModifiersState,
    pointer: (u16, u16),
    held: Option<u8>,
    last_draw: Instant,
}

pub struct App {
    proxy: EventLoopProxy<()>,
    running: Option<Running>,
    /// Why it could not start, to be told after the loop ends.
    pub failure: Option<String>,
}

/// The cells that fit in this many pixels.
fn size_for(surface: &Surface) -> Size {
    let (width, height) = surface.pixels();
    let cell = surface.cell();
    let cells = |pixels: u32, each: f32| (pixels as f32 / each) as u16;
    Size::clamped(cells(height, cell.height), cells(width, cell.width))
}

impl Running {
    fn send(&mut self, bytes: &[u8]) {
        // A failed write means the program is gone, which its output will tell.
        let _ = self.program.session.write_all(bytes);
    }

    fn resize(&mut self, width: u32, height: u32) {
        self.surface.resize(width, height);
        let size = size_for(&self.surface);
        self.screen.resize(size);
        let _ = self.program.session.resize(size);
        self.surface.window.request_redraw();
    }

    fn mouse(&mut self, event: Mouse) {
        let view = self.screen.view();
        let report = input::mouse(
            event,
            self.pointer.0,
            self.pointer.1,
            view.mouse_protocol_mode(),
            view.mouse_protocol_encoding(),
        );
        if let Some(bytes) = report {
            self.send(&bytes);
        }
    }

    fn moved(&mut self, position: PhysicalPosition<f64>) {
        let cell = self.surface.cell();
        let size = self.screen.size();
        let index = |pixels: f64, each: f32, last: u16| {
            ((pixels.max(0.0) / f64::from(each)) as u16).min(last.saturating_sub(1))
        };
        let pointer = (
            index(position.y, cell.height, size.rows),
            index(position.x, cell.width, size.cols),
        );
        if pointer != self.pointer {
            self.pointer = pointer;
            if let Some(button) = self.held {
                self.mouse(Mouse::Drag(button));
            }
        }
    }

    fn button(&mut self, button: MouseButton, state: ElementState) {
        let number = match button {
            MouseButton::Left => 0,
            MouseButton::Middle => 1,
            MouseButton::Right => 2,
            _ => return,
        };
        if state == ElementState::Pressed {
            self.held = Some(number);
            self.mouse(Mouse::Press(number));
        } else {
            self.held = None;
            self.mouse(Mouse::Release(number));
        }
    }

    fn redraw(&mut self) {
        let view = self.screen.view();
        let cells = grid::cells(view);
        if let Err(reason) = self.surface.draw(&cells, grid::cursor(view)) {
            eprintln!("sysdeck-window: {reason}");
        }
        self.last_draw = Instant::now();
    }

    /// Takes the program's output. `false` once it has ended.
    fn read(&mut self) -> bool {
        for _ in 0..CHUNKS_PER_TURN {
            match self.program.output.try_recv() {
                Ok(bytes) => self.screen.feed(&bytes),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => return false,
            }
        }
        self.surface.window.request_redraw();
        true
    }
}

impl App {
    pub fn new(proxy: EventLoopProxy<()>) -> Self {
        Self {
            proxy,
            running: None,
            failure: None,
        }
    }

    fn start(&self, event_loop: &ActiveEventLoop) -> Result<Running, String> {
        let attributes = Window::default_attributes()
            .with_title("sysdeck")
            .with_inner_size(LogicalSize::new(1100.0, 720.0));
        let window = event_loop
            .create_window(attributes)
            .map_err(|e| e.to_string())?;
        let surface = Surface::new(Arc::new(window), event_loop)?;
        let size = size_for(&surface);
        let proxy = self.proxy.clone();
        let program = program::start(size, move || {
            // It fails only when the window is closing.
            let _ = proxy.send_event(());
        })
        .map_err(|e| format!("could not start sysdeck: {e}"))?;
        Ok(Running {
            screen: Screen::new(size),
            surface,
            program,
            modifiers: ModifiersState::empty(),
            pointer: (0, 0),
            held: None,
            last_draw: Instant::now(),
        })
    }
}

impl ApplicationHandler<()> for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.running.is_some() {
            return;
        }
        match self.start(event_loop) {
            Ok(running) => self.running = Some(running),
            Err(reason) => {
                self.failure = Some(reason);
                event_loop.exit();
            }
        }
    }

    /// There is output from the program.
    fn user_event(&mut self, event_loop: &ActiveEventLoop, (): ()) {
        if self.running.as_mut().is_some_and(|r| !r.read()) {
            event_loop.exit();
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let Some(running) = &mut self.running else {
            return;
        };
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => running.resize(size.width, size.height),
            WindowEvent::RedrawRequested => running.redraw(),
            WindowEvent::ModifiersChanged(modifiers) => running.modifiers = modifiers.state(),
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                let application = running.screen.view().application_cursor();
                let text = event.text.as_deref();
                let bytes = input::key(&event.logical_key, text, running.modifiers, application);
                if let Some(bytes) = bytes {
                    running.send(&bytes);
                }
            }
            WindowEvent::CursorMoved { position, .. } => running.moved(position),
            WindowEvent::MouseInput { button, state, .. } => running.button(button, state),
            WindowEvent::MouseWheel { delta, .. } => {
                let up = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(p) => p.y as f32,
                };
                if up != 0.0 {
                    let wheel = if up > 0.0 {
                        Mouse::WheelUp
                    } else {
                        Mouse::WheelDown
                    };
                    running.mouse(wheel);
                }
            }
            _ => {}
        }
    }
}
