//! The window: its surface, the program inside and the events between them.

use std::{
    num::NonZeroU16,
    sync::{Arc, mpsc::TryRecvError},
    time::Instant,
};

use sysdeck_terminal::host::{Size, paste_bytes};
use winit::{
    application::ApplicationHandler,
    dpi::{LogicalSize, PhysicalPosition},
    event::{ElementState, KeyEvent, MouseButton, MouseScrollDelta, WindowEvent},
    event_loop::{ActiveEventLoop, EventLoopProxy},
    keyboard::{Key, ModifiersState, NamedKey},
    platform::wayland::WindowAttributesExtWayland,
    window::{Window, WindowId},
};

use crate::{
    clipboard::{Clipboard, Requested},
    grid,
    input::{self, Mouse},
    mode::Mode,
    program::{self, Program},
    surface::Surface,
};

/// Output taken before drawing again, so a flood does not freeze the window.
const CHUNKS_PER_TURN: usize = 64;

struct Running {
    surface: Surface,
    program: Program,
    screen: vt100::Parser<Requested>,
    clipboard: Clipboard,
    modifiers: ModifiersState,
    pointer: (u16, u16),
    held: Option<u8>,
    last_draw: Instant,
}

pub struct App {
    proxy: EventLoopProxy<()>,
    running: Option<Running>,
    mode: Mode,
    /// Why it could not start, to be told after the loop ends.
    pub failure: Option<String>,
}

fn cells(n: u16) -> NonZeroU16 {
    NonZeroU16::new(n).unwrap_or(NonZeroU16::MIN)
}

/// `Ctrl+Shift+V` or `Shift+Insert`, as terminals paste: `Ctrl+V` belongs to the program.
fn is_paste(key: &Key, modifiers: ModifiersState) -> bool {
    match key {
        Key::Character(c) => {
            modifiers.control_key() && modifiers.shift_key() && c.eq_ignore_ascii_case("v")
        }
        Key::Named(NamedKey::Insert) => modifiers.shift_key(),
        _ => false,
    }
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
        self.screen
            .screen_mut()
            .set_size(cells(size.rows), cells(size.cols));
        let _ = self.program.session.resize(size);
        self.surface.window.request_redraw();
    }

    fn key(&mut self, event: &KeyEvent) {
        if is_paste(&event.logical_key, self.modifiers) {
            if let Some(text) = self.clipboard.text() {
                let bracketed = self.screen.screen().bracketed_paste();
                self.send(&paste_bytes(&text, bracketed));
            }
            return;
        }
        let application = self.screen.screen().application_cursor();
        let text = event.text.as_deref();
        if let Some(bytes) = input::key(&event.logical_key, text, self.modifiers, application) {
            self.send(&bytes);
        }
    }

    fn mouse(&mut self, event: Mouse) {
        let view = self.screen.screen();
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
        let (rows, cols) = self.screen.screen().size();
        let index = |pixels: f64, each: f32, last: u16| {
            ((pixels.max(0.0) / f64::from(each)) as u16).min(last.saturating_sub(1))
        };
        let pointer = (
            index(position.y, cell.height, rows.get()),
            index(position.x, cell.width, cols.get()),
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
        let view = self.screen.screen();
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
                Ok(bytes) => self.screen.process(&bytes),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => return false,
            }
        }
        if let Some(text) = self.screen.callbacks_mut().0.take() {
            self.clipboard.copy(text);
        }
        self.surface.window.request_redraw();
        true
    }
}

impl App {
    pub fn new(proxy: EventLoopProxy<()>, mode: Mode) -> Self {
        Self {
            proxy,
            mode,
            running: None,
            failure: None,
        }
    }

    fn start(&self, event_loop: &ActiveEventLoop) -> Result<Running, String> {
        let attributes = Window::default_attributes()
            .with_title(self.mode.title())
            // The name of its desktop file, so the desktop knows which entry this is.
            .with_name(self.mode.app_id(), self.mode.app_id())
            .with_inner_size(LogicalSize::new(1100.0, 720.0));
        let window = event_loop
            .create_window(attributes)
            .map_err(|e| e.to_string())?;
        let surface = Surface::new(Arc::new(window), event_loop)?;
        let size = size_for(&surface);
        let proxy = self.proxy.clone();
        let program = program::start(size, self.mode.arguments(), move || {
            // It fails only when the window is closing.
            let _ = proxy.send_event(());
        })
        .map_err(|e| format!("could not start sysdeck: {e}"))?;
        Ok(Running {
            screen: vt100::Parser::new_with_callbacks(
                cells(size.rows),
                cells(size.cols),
                0,
                Requested::default(),
            ),
            clipboard: Clipboard::new(),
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
                running.key(&event);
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
