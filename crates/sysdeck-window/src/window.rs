//! The window: its surface, the program inside and the events between them.

use std::{
    num::NonZeroU16,
    sync::{Arc, mpsc::TryRecvError},
};

use sysdeck_terminal::{
    Colors,
    host::{Size, paste_bytes},
};
use winit::{
    application::ApplicationHandler,
    dpi::LogicalSize,
    event::{ElementState, KeyEvent, WindowEvent},
    event_loop::{ActiveEventLoop, EventLoopProxy},
    keyboard::{Key, ModifiersState, NamedKey},
    platform::wayland::WindowAttributesExtWayland,
    window::{Window, WindowId},
};

use crate::{
    clipboard::{Clipboard, Requested},
    grid, input,
    mode::Mode,
    program::{self, Program},
    surface::Surface,
    zoom::{self, Zoom},
};

mod pointer;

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
    font_points: f32,
    wheel: zoom::Wheel,
    grid: grid::Grid,
    resized_to: Option<(u32, u32)>,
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

    /// Keeps only the last size asked: a drag sends many, and the GPU takes one per frame.
    fn resize(&mut self, width: u32, height: u32) {
        self.resized_to = Some((width, height));
        self.surface.window.request_redraw();
    }

    /// Applies the size asked since the last frame, if it is not the one already held.
    fn apply_resize(&mut self) {
        let Some((width, height)) = self.resized_to.take() else {
            return;
        };
        if self.surface.resize(width, height) {
            self.fit();
        }
    }

    /// Tells the program how many cells the window holds now.
    fn fit(&mut self) {
        let size = size_for(&self.surface);
        self.screen
            .screen_mut()
            .set_size(cells(size.rows), cells(size.cols));
        let _ = self.program.session.resize(size);
        self.surface.window.request_redraw();
    }

    fn set_font_points(&mut self, points: f32) {
        self.font_points = points;
        self.surface.set_font_points(points);
        self.fit();
    }

    fn zoom(&mut self, zoom: Zoom) {
        self.set_font_points(zoom.applied(self.font_points));
    }

    fn key(&mut self, event: &KeyEvent) {
        if let Some(zoom) = Zoom::of_key(&event.logical_key, self.modifiers) {
            self.zoom(zoom);
            return;
        }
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

    fn redraw(&mut self) {
        self.apply_resize();
        let view = self.screen.screen();
        let rows = self.grid.update(view);
        if let Err(reason) = self.surface.draw(rows, grid::cursor(view)) {
            eprintln!("sysdeck-window: {reason}");
        }
    }

    /// Takes the program's output. `false` once it has ended.
    fn read(&mut self) -> bool {
        let mut taken = false;
        for _ in 0..CHUNKS_PER_TURN {
            match self.program.output.try_recv() {
                Ok(bytes) => {
                    self.screen.process(&bytes);
                    taken = true;
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => return false,
            }
        }
        if let Some(text) = self.screen.callbacks_mut().take_copy() {
            self.clipboard.copy(text);
        }
        let replies = self.screen.callbacks_mut().take_replies();
        if !replies.is_empty() {
            self.send(&replies);
        }
        // A wake whose output an earlier turn already took has nothing new to show.
        if taken {
            self.surface.window.request_redraw();
        }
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
            .with_inner_size(LogicalSize::<u32>::from(self.mode.size()));
        let window = event_loop
            .create_window(attributes)
            .map_err(|e| e.to_string())?;
        let surface = Surface::new(Arc::new(window), event_loop)?;
        let size = size_for(&surface);
        let proxy = self.proxy.clone();
        let name = self.mode.program();
        let program = program::start(size, name, self.mode.arguments(), move || {
            // It fails only when the window is closing.
            let _ = proxy.send_event(());
        })
        .map_err(|e| format!("could not start {name}: {e}"))?;
        Ok(Running {
            screen: vt100::Parser::new_with_callbacks(
                cells(size.rows),
                cells(size.cols),
                0,
                Requested::new(Colors {
                    foreground: grid::FOREGROUND,
                    background: grid::BACKGROUND,
                }),
            ),
            clipboard: Clipboard::of(self.mode.has_clipboard()),
            surface,
            program,
            modifiers: ModifiersState::empty(),
            pointer: (0, 0),
            held: None,
            font_points: zoom::DEFAULT_POINTS,
            wheel: zoom::Wheel::default(),
            grid: grid::Grid::default(),
            resized_to: None,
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
            WindowEvent::MouseWheel { delta, .. } => running.scrolled(delta),
            // The text keeps its size on a monitor of another scale.
            WindowEvent::ScaleFactorChanged { .. } => {
                running.set_font_points(running.font_points);
            }
            _ => {}
        }
    }
}
