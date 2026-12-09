//! Drawing the grid with the GPU into any texture: the window's, or one of a test's.
//!
//! Each different character is shaped once and placed at its cell, so the grid never drifts.
//! Backgrounds, underlines and the cursor are solid rectangles, drawn first.

use std::collections::HashMap;

use glyphon::{
    Attrs, Buffer, Cache, Color, ContentType, CustomGlyph, Family, FontSystem, Metrics,
    RasterizedCustomGlyph, Resolution, Shaping, Style, SwashCache, TextArea, TextAtlas, TextBounds,
    TextRenderer, Viewport, Weight,
};

use crate::{
    boxes,
    grid::{BACKGROUND, Cell, FOREGROUND, Rgb},
};

/// Most different characters kept shaped; past it the cache starts again.
const MAX_SHAPED: usize = 4096;

/// The size of one cell in pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CellSize {
    pub width: f32,
    pub height: f32,
}

type Key = (String, bool, bool);

pub struct Renderer {
    font_system: FontSystem,
    swash: SwashCache,
    viewport: Viewport,
    atlas: TextAtlas,
    text: TextRenderer,
    shaped: HashMap<Key, Buffer>,
    nothing: Buffer,
    font_size: f32,
    pub cell: CellSize,
}

fn color(rgb: Rgb) -> Color {
    Color::rgb(rgb[0], rgb[1], rgb[2])
}

/// A color as the GPU clears with it: the target is sRGB, so it takes linear light.
pub fn linear(rgb: Rgb) -> wgpu::Color {
    let channel = |v: u8| {
        let v = f64::from(v) / 255.0;
        if v <= 0.040_45 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    wgpu::Color {
        r: channel(rgb[0]),
        g: channel(rgb[1]),
        b: channel(rgb[2]),
        a: 1.0,
    }
}

fn shape(font_system: &mut FontSystem, key: &Key, size: f32, cell: CellSize) -> Buffer {
    let (text, bold, italic) = key;
    let mut attrs = Attrs::new().family(Family::Monospace);
    if *bold {
        attrs = attrs.weight(Weight::BOLD);
    }
    if *italic {
        attrs = attrs.style(Style::Italic);
    }
    let mut buffer = Buffer::new(font_system, Metrics::new(size, cell.height));
    buffer.set_size(None, Some(cell.height));
    buffer.set_text(text, &attrs, Shaping::Advanced, None);
    buffer.shape_until_scroll(font_system, false);
    buffer
}

/// The width a monospace character takes at this size.
fn advance(font_system: &mut FontSystem, size: f32, height: f32) -> f32 {
    let probe = CellSize {
        width: size,
        height,
    };
    let buffer = shape(font_system, &("M".to_owned(), false, false), size, probe);
    let width = buffer
        .layout_runs()
        .flat_map(|run| run.glyphs.iter().map(|g| g.w))
        .next();
    width.unwrap_or(size * 0.6).max(1.0)
}

fn cell_size(font_system: &mut FontSystem, font_size: f32) -> CellSize {
    let height = (font_size * 1.3).round();
    CellSize {
        width: advance(font_system, font_size, height),
        height,
    }
}

fn rectangle(left: f32, top: f32, width: f32, height: f32, rgb: Rgb) -> CustomGlyph {
    CustomGlyph {
        id: 0,
        left,
        top,
        width,
        height,
        color: Some(color(rgb)),
        snap_to_physical_pixel: true,
        metadata: 0,
    }
}

impl Renderer {
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        format: wgpu::TextureFormat,
        font_size: f32,
    ) -> Self {
        let mut font_system = FontSystem::new();
        let cache = Cache::new(device);
        let mut atlas = TextAtlas::new(device, queue, &cache, format);
        let text = TextRenderer::new(&mut atlas, device, wgpu::MultisampleState::default(), None);
        let cell = cell_size(&mut font_system, font_size);
        let nothing = Buffer::new(&mut font_system, Metrics::new(font_size, cell.height));
        Self {
            swash: SwashCache::new(),
            viewport: Viewport::new(device, &cache),
            atlas,
            text,
            shaped: HashMap::new(),
            nothing,
            font_size,
            font_system,
            cell,
        }
    }

    /// Changes the size of the text; what was shaped at the old one is forgotten.
    pub fn set_font_size(&mut self, font_size: f32) {
        self.font_size = font_size;
        self.cell = cell_size(&mut self.font_system, font_size);
        self.shaped.clear();
    }

    fn rectangles(&self, cells: &[Cell], cursor: Option<(u16, u16)>) -> Vec<CustomGlyph> {
        let CellSize { width, height } = self.cell;
        let at = |row: u16, col: u16| (f32::from(col) * width, f32::from(row) * height);
        let mut found = Vec::new();
        for cell in cells {
            let (left, top) = at(cell.row, cell.col);
            let across = width * f32::from(cell.width);
            if cell.background != BACKGROUND {
                // A pixel more, so neighbors leave no seam between them.
                found.push(rectangle(left, top, across + 1.0, height, cell.background));
            }
            if cell.underline {
                let line = top + height - 2.0;
                found.push(rectangle(left, line, across, 1.0, cell.foreground));
            }
        }
        for cell in cells {
            let Some(parts) = boxes::parts(&cell.text, width, height) else {
                continue;
            };
            let (left, top) = at(cell.row, cell.col);
            for (x, y, across, tall) in parts {
                let (x, y) = (left + x * width, top + y * height);
                let (across, tall) = ((across * width).ceil(), (tall * height).ceil());
                found.push(rectangle(x, y, across, tall, cell.foreground));
            }
        }
        if let Some((row, col)) = cursor {
            let (left, top) = at(row, col);
            found.push(rectangle(left, top + height - 3.0, width, 3.0, FOREGROUND));
        }
        found
    }

    fn shape_missing(&mut self, cells: &[Cell]) {
        if self.shaped.len() > MAX_SHAPED {
            self.shaped.clear();
        }
        for cell in cells.iter().filter(|c| !c.text.trim().is_empty()) {
            let key = (cell.text.clone(), cell.bold, cell.italic);
            if !self.shaped.contains_key(&key) {
                let buffer = shape(&mut self.font_system, &key, self.font_size, self.cell);
                self.shaped.insert(key, buffer);
            }
        }
    }

    /// Draws one frame of `size` pixels into `target`.
    pub fn draw(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        target: &wgpu::TextureView,
        size: (u32, u32),
        cells: &[Cell],
        cursor: Option<(u16, u16)>,
    ) -> Result<(), String> {
        self.shape_missing(cells);
        self.viewport.update(
            queue,
            Resolution {
                width: size.0,
                height: size.1,
            },
        );
        let rectangles = self.rectangles(cells, cursor);
        let bounds = TextBounds {
            left: 0,
            top: 0,
            right: i32::try_from(size.0).unwrap_or(i32::MAX),
            bottom: i32::try_from(size.1).unwrap_or(i32::MAX),
        };
        let area = |buffer, left, top, rgb, custom_glyphs| TextArea {
            buffer,
            left,
            top,
            scale: 1.0,
            bounds,
            default_color: color(rgb),
            custom_glyphs,
        };
        let backgrounds = area(&self.nothing, 0.0, 0.0, FOREGROUND, &rectangles[..]);
        let characters = cells.iter().filter_map(|cell| {
            let key = (cell.text.clone(), cell.bold, cell.italic);
            if boxes::parts(&cell.text, self.cell.width, self.cell.height).is_some() {
                return None;
            }
            let buffer = self.shaped.get(&key)?;
            let left = f32::from(cell.col) * self.cell.width;
            let top = f32::from(cell.row) * self.cell.height;
            Some(area(buffer, left, top, cell.foreground, &[]))
        });
        self.text
            .prepare_with_custom(
                device,
                queue,
                &mut self.font_system,
                &mut self.atlas,
                &self.viewport,
                std::iter::once(backgrounds).chain(characters),
                &mut self.swash,
                |request| {
                    Some(RasterizedCustomGlyph {
                        data: vec![255; usize::from(request.width) * usize::from(request.height)],
                        content_type: ContentType::Mask,
                    })
                },
            )
            .map_err(|e| e.to_string())?;
        self.submit(device, queue, target)?;
        self.atlas.trim();
        Ok(())
    }

    fn submit(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        target: &wgpu::TextureView,
    ) -> Result<(), String> {
        let mut encoder =
            device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(linear(BACKGROUND)),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            self.text
                .render(&self.atlas, &self.viewport, &mut pass)
                .map_err(|e| e.to_string())?;
        }
        queue.submit(Some(encoder.finish()));
        Ok(())
    }
}
