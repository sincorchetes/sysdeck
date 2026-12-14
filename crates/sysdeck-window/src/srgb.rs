//! Colors as the GPU takes them.

use glyphon::Color;

use crate::grid::Rgb;

/// A color as the text renderer takes it.
pub fn color(rgb: Rgb) -> Color {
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
