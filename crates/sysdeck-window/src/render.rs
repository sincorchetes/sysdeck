//! Drawing the grid with the GPU into any texture: the window's, or one of a test's.
//!
//! Each different character is shaped once and placed at its cell, so the grid never drifts.
//! Backgrounds, underlines and the cursor are solid rectangles, drawn first.

use std::collections::HashMap;

use glyphon::{
    Attrs, Buffer, Cache, ContentType, Family, FontSystem, Metrics, RasterizedCustomGlyph,
    Resolution, Shaping, Style, SwashCache, TextArea, TextAtlas, TextBounds, TextRenderer,
    Viewport, Weight,
};

use crate::{
    boxes,
    grid::{BACKGROUND, FOREGROUND, Row},
    rects::Rectangles,
    srgb::{color, linear},
};

/// Most different characters kept shaped; past it the cache starts again.
const MAX_SHAPED: usize = 4096;

/// The size of one cell in pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CellSize {
    pub width: f32,
    pub height: f32,
}

/// Which of the four faces a cell is drawn in: regular, bold, italic or both.
fn face(bold: bool, italic: bool) -> usize {
    usize::from(bold) * 2 + usize::from(italic)
}

/// What was shaped, a map for each face, so a lookup borrows the text of the cell.
type Shaped = [HashMap<String, Buffer>; 4];

pub struct Renderer {
    font_system: FontSystem,
    swash: SwashCache,
    viewport: Viewport,
    atlas: TextAtlas,
    text: TextRenderer,
    shaped: Shaped,
    rects: Rectangles,
    nothing: Buffer,
    font_size: f32,
    pub cell: CellSize,
}

fn shape(
    font_system: &mut FontSystem,
    (text, bold, italic): (&str, bool, bool),
    size: f32,
    cell: CellSize,
) -> Buffer {
    let mut attrs = Attrs::new().family(Family::Monospace);
    if bold {
        attrs = attrs.weight(Weight::BOLD);
    }
    if italic {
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
    let buffer = shape(font_system, ("M", false, false), size, probe);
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
            shaped: Shaped::default(),
            rects: Rectangles::default(),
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
        self.shaped.iter_mut().for_each(HashMap::clear);
    }

    fn shape_missing(&mut self, rows: &[Row]) {
        if self.shaped.iter().map(HashMap::len).sum::<usize>() > MAX_SHAPED {
            self.shaped.iter_mut().for_each(HashMap::clear);
        }
        let cells = rows.iter().flat_map(|row| &row.cells);
        for cell in cells.filter(|c| !c.text.trim().is_empty()) {
            let faces = &mut self.shaped[face(cell.bold, cell.italic)];
            if !faces.contains_key(&*cell.text) {
                let key = (&*cell.text, cell.bold, cell.italic);
                let buffer = shape(&mut self.font_system, key, self.font_size, self.cell);
                faces.insert(cell.text.to_string(), buffer);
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
        rows: &[Row],
        cursor: Option<(u16, u16)>,
    ) -> Result<(), String> {
        self.shape_missing(rows);
        self.viewport.update(
            queue,
            Resolution {
                width: size.0,
                height: size.1,
            },
        );
        let rectangles = self.rects.of(rows, self.cell, cursor);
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
        let backgrounds = area(&self.nothing, 0.0, 0.0, FOREGROUND, rectangles);
        let characters = rows.iter().flat_map(|row| &row.cells).filter_map(|cell| {
            if boxes::is_drawn(&cell.text) {
                return None;
            }
            let buffer = self.shaped[face(cell.bold, cell.italic)].get(&*cell.text)?;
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
