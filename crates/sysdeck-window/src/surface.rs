//! The GPU side of the window.

use std::sync::Arc;

use winit::{event_loop::ActiveEventLoop, window::Window};

use crate::{
    grid::Cell,
    render::{CellSize, Renderer},
    zoom,
};

pub struct Surface {
    instance: wgpu::Instance,
    device: wgpu::Device,
    queue: wgpu::Queue,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    renderer: Renderer,
    /// `SYSDECK_WINDOW_TRACE` is set: stderr says which GPU is used and what a resize costs.
    trace: bool,
    // Last, so it is dropped after the surface that points to it.
    pub window: Arc<Window>,
}

fn reason(error: impl std::fmt::Display) -> String {
    format!("the GPU could not be used: {error}")
}

/// `Mailbox` when the surface offers it, else `Fifo`. With `Fifo` each picture waits for a
/// refresh of the screen (the compositor releases its `wp_fifo` barriers at the vblank), and
/// resizing the window with the pointer felt slow (measured 2026-12-14). `SYSDECK_WINDOW_PRESENT`
/// (`fifo`, `mailbox` or `immediate`) chooses another one the surface offers.
fn present_mode(offered: &[wgpu::PresentMode]) -> wgpu::PresentMode {
    let asked = match std::env::var("SYSDECK_WINDOW_PRESENT").as_deref() {
        Ok("fifo") => wgpu::PresentMode::Fifo,
        Ok("immediate") => wgpu::PresentMode::Immediate,
        _ => wgpu::PresentMode::Mailbox,
    };
    if offered.contains(&asked) {
        asked
    } else {
        wgpu::PresentMode::Fifo
    }
}

fn pixels_for(points: f32, window: &Window) -> f32 {
    (points * window.scale_factor() as f32).round()
}

impl Surface {
    pub fn new(window: Arc<Window>, event_loop: &ActiveEventLoop) -> Result<Self, String> {
        let descriptor = wgpu::InstanceDescriptor::new_with_display_handle(Box::new(
            event_loop.owned_display_handle(),
        ));
        let instance = wgpu::Instance::new(descriptor);
        let surface = instance.create_surface(window.clone()).map_err(reason)?;
        let options = wgpu::RequestAdapterOptions {
            compatible_surface: Some(&surface),
            // A terminal does not need the discrete card.
            power_preference: wgpu::PowerPreference::LowPower,
            ..Default::default()
        };
        let adapter = pollster::block_on(instance.request_adapter(&options)).map_err(reason)?;
        let trace = std::env::var_os("SYSDECK_WINDOW_TRACE").is_some();
        if trace {
            let info = adapter.get_info();
            eprintln!(
                "sysdeck-window: {} ({:?}, {:?})",
                info.name, info.device_type, info.backend
            );
        }
        let device_descriptor = wgpu::DeviceDescriptor::default();
        let (device, queue) =
            pollster::block_on(adapter.request_device(&device_descriptor)).map_err(reason)?;
        let size = window.inner_size();
        let formats = surface.get_capabilities(&adapter).formats;
        let format = formats
            .iter()
            .copied()
            .find(wgpu::TextureFormat::is_srgb)
            .or_else(|| formats.first().copied())
            .ok_or_else(|| reason("it offers no format"))?;
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: size.width.max(1),
            height: size.height.max(1),
            present_mode: present_mode(&surface.get_capabilities(&adapter).present_modes),
            alpha_mode: wgpu::CompositeAlphaMode::Auto,
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
            color_space: wgpu::SurfaceColorSpace::Auto,
        };
        surface.configure(&device, &config);
        let font_size = pixels_for(zoom::DEFAULT_POINTS, &window);
        let renderer = Renderer::new(&device, &queue, format, font_size);
        Ok(Self {
            instance,
            device,
            queue,
            surface,
            config,
            renderer,
            trace,
            window,
        })
    }

    /// Sizes the text for these points on the monitor the window is on now.
    pub fn set_font_points(&mut self, points: f32) {
        let font_size = pixels_for(points, &self.window);
        self.renderer.set_font_size(font_size);
    }

    pub fn pixels(&self) -> (u32, u32) {
        (self.config.width, self.config.height)
    }

    pub fn cell(&self) -> CellSize {
        self.renderer.cell
    }

    /// Configures the surface for this size. `false` when it already had it.
    pub fn resize(&mut self, width: u32, height: u32) -> bool {
        let size = (width.max(1), height.max(1));
        if size == self.pixels() {
            return false;
        }
        (self.config.width, self.config.height) = size;
        let started = std::time::Instant::now();
        self.surface.configure(&self.device, &self.config);
        if self.trace {
            eprintln!(
                "sysdeck-window: configure {size:?} took {:?}",
                started.elapsed()
            );
        }
        true
    }

    pub fn draw(&mut self, cells: &[Cell], cursor: Option<(u16, u16)>) -> Result<(), String> {
        use wgpu::CurrentSurfaceTexture as Current;
        let started = std::time::Instant::now();
        // A suboptimal frame is still drawn, and the surface is configured again only once
        // it is presented: wgpu refuses to configure while a frame of it is alive.
        let (frame, suboptimal) = match self.surface.get_current_texture() {
            Current::Success(frame) => (frame, false),
            Current::Suboptimal(frame) => (frame, true),
            Current::Timeout | Current::Occluded => return Ok(()),
            Current::Outdated => {
                self.surface.configure(&self.device, &self.config);
                self.window.request_redraw();
                return Ok(());
            }
            Current::Lost => {
                self.surface = self
                    .instance
                    .create_surface(self.window.clone())
                    .map_err(reason)?;
                self.surface.configure(&self.device, &self.config);
                self.window.request_redraw();
                return Ok(());
            }
            Current::Validation => return Err(reason("a validation error")),
        };
        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let size = self.pixels();
        self.renderer
            .draw(&self.device, &self.queue, &view, size, cells, cursor)?;
        self.queue.present(frame);
        if self.trace {
            eprintln!("sysdeck-window: frame took {:?}", started.elapsed());
        }
        if suboptimal {
            self.surface.configure(&self.device, &self.config);
        }
        Ok(())
    }
}
