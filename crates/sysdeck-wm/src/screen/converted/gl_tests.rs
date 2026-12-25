//! `Converted` on a real GL context (the software device of EGL), drawn off screen into a half float
//! texture and compared with `Conversion::apply`. Nothing here is skipped for lack of a device except what
//! the device cannot do (half floats).

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing
)]

use sysdeck_compositor::backend::allocator::Fourcc;
use sysdeck_compositor::backend::renderer::colorspace::{ColorSpace, Primaries, Transfer};
use sysdeck_compositor::backend::renderer::gles::{GlesError, GlesTexture, software_renderer};
use sysdeck_compositor::backend::renderer::{
    Bind, Color32F, ExportMem, Frame, ImportMem, Offscreen,
};
use sysdeck_compositor::utils::Size;

use super::*;

fn pixel_area() -> Rectangle<i32, Physical> {
    Rectangle::from_size((1, 1).into())
}

/// One texel, drawn as a texture with whatever program the frame has on.
struct Texel {
    id: Id,
    texture: GlesTexture,
    fails_after_drawing: bool,
}

impl Element for Texel {
    fn id(&self) -> &Id {
        &self.id
    }
    fn current_commit(&self) -> CommitCounter {
        CommitCounter::default()
    }
    fn src(&self) -> Rectangle<f64, Buffer> {
        Rectangle::from_size((1.0, 1.0).into())
    }
    fn geometry(&self, _: Scale<f64>) -> Rectangle<i32, Physical> {
        pixel_area()
    }
}

impl RenderElement<GlesRenderer> for Texel {
    fn draw(
        &self,
        frame: &mut GlesFrame<'_, '_>,
        src: Rectangle<f64, Buffer>,
        dst: Rectangle<i32, Physical>,
        damage: &[Rectangle<i32, Physical>],
        opaque_regions: &[Rectangle<i32, Physical>],
        _: Option<&UserDataMap>,
    ) -> Result<(), GlesError> {
        frame.render_texture_from_to(
            &self.texture,
            src,
            dst,
            damage,
            opaque_regions,
            Transform::Normal,
            1.0,
            None,
            &[],
        )?;
        if self.fails_after_drawing {
            return Err(GlesError::ShaderCompileError);
        }
        Ok(())
    }
}

fn texel(renderer: &mut GlesRenderer, bytes: [u8; 4], fails_after_drawing: bool) -> Texel {
    let texture = renderer
        .import_memory(&bytes, Fourcc::Abgr8888, (1, 1).into(), false)
        .unwrap();
    Texel {
        id: Id::new(),
        texture,
        fails_after_drawing,
    }
}

/// A half precision float, as the renderer reads it back
fn half(bits: u16) -> f32 {
    let sign = if bits & 0x8000 != 0 { -1.0 } else { 1.0 };
    let exponent = i32::from((bits >> 10) & 0x1f);
    let fraction = f32::from(bits & 0x3ff);
    match exponent {
        0 => sign * fraction * 2f32.powi(-24),
        31 => sign * f32::INFINITY,
        _ => sign * (1.0 + fraction / 1024.0) * 2f32.powi(exponent - 15),
    }
}

/// What `draws` leave in a pixel that was cleared; `None` if the device cannot render to half floats.
fn pixel(
    renderer: &mut GlesRenderer,
    draws: impl FnOnce(&mut GlesFrame<'_, '_>),
) -> Option<[f32; 4]> {
    let size: Size<i32, Buffer> = (1, 1).into();
    let Ok(mut target) =
        Offscreen::<GlesTexture>::create_buffer(renderer, Fourcc::Abgr16161616f, size)
    else {
        return None;
    };
    {
        let mut framebuffer = renderer.bind(&mut target).unwrap();
        let mut frame = renderer
            .render(&mut framebuffer, (1, 1).into(), Transform::Normal)
            .unwrap();
        frame.clear(Color32F::TRANSPARENT, &[pixel_area()]).unwrap();
        draws(&mut frame);
        let sync = frame.finish().unwrap();
        renderer.wait(&sync).unwrap();
    }
    let mapping = renderer
        .copy_texture(&target, Rectangle::from_size(size), Fourcc::Abgr16161616f)
        .unwrap();
    let data = renderer.map_texture(&mapping).unwrap();
    let mut pixel = [0.0; 4];
    for (channel, bytes) in pixel.iter_mut().zip(data.as_chunks::<2>().0) {
        *channel = half(u16::from_le_bytes(*bytes));
    }
    Some(pixel)
}

fn conversion(from: ColorSpace, to: ColorSpace) -> Conversion {
    Conversion::new(from, to, 203.0).unwrap()
}

/// What `Conversion::apply` gives for opaque bytes
fn expected(conversion: &Conversion, [r, g, b]: [u8; 3]) -> [f32; 4] {
    let [r, g, b] = conversion.apply([r, g, b].map(|byte| f32::from(byte) / 255.0));
    [r, g, b, 1.0]
}

/// Half floats keep about three digits, so what is big is allowed to be off by more.
fn assert_close(actual: [f32; 4], wanted: [f32; 4], what: &str) {
    for (a, w) in actual.iter().zip(wanted) {
        assert!(
            (a - w).abs() <= 6e-3 + 6e-3 * w.abs(),
            "{what}: {actual:?} is not {wanted:?}"
        );
    }
}

/// `bytes` drawn through `Converted` with `conversion`; the result of the draw is given too.
fn converted_pixel(
    renderer: &mut GlesRenderer,
    conversion: Conversion,
    bytes: [u8; 4],
    fails: bool,
) -> Option<[f32; 4]> {
    let shader = renderer.program().unwrap();
    let element =
        Converted::<GlesRenderer, _>::new(texel(renderer, bytes, fails), shader, conversion);
    pixel(renderer, |frame| {
        let outcome = element.draw(
            frame,
            element.src(),
            pixel_area(),
            &[pixel_area()],
            &[],
            None,
        );
        assert_eq!(outcome.is_err(), fails);
    })
}

#[test]
fn colors_come_out_as_the_reference_says() {
    let mut renderer = software_renderer().expect("Mesa provides the software device");
    let to_hdr = conversion(ColorSpace::SRGB, ColorSpace::HDR10);
    for color in [
        [255, 255, 255],
        [128, 128, 128],
        [255, 0, 0],
        [16, 64, 200],
        [250, 180, 30],
    ] {
        let bytes = [color[0], color[1], color[2], 255];
        let Some(drawn) = converted_pixel(&mut renderer, to_hdr, bytes, false) else {
            return;
        };
        assert_close(drawn, expected(&to_hdr, color), &format!("{color:?}"));
    }
}

#[test]
fn black_is_exactly_black_in_pq_and_what_is_next_to_it_is_not() {
    let mut renderer = software_renderer().expect("Mesa provides the software device");
    let to_hdr = conversion(ColorSpace::SRGB, ColorSpace::HDR10);
    let Some(black) = converted_pixel(&mut renderer, to_hdr, [0, 0, 0, 255], false) else {
        return;
    };
    assert_eq!(black, [0.0, 0.0, 0.0, 1.0]);
    for near in [[1, 1, 1], [2, 0, 0], [0, 3, 0]] {
        let bytes = [near[0], near[1], near[2], 255];
        let drawn = converted_pixel(&mut renderer, to_hdr, bytes, false).unwrap();
        assert_close(drawn, expected(&to_hdr, near), &format!("{near:?}"));
        assert!(drawn[..3].iter().any(|v| *v > 0.0), "{near:?} is not black");
    }
}

#[test]
fn what_the_output_cannot_show_is_cut_as_in_the_reference() {
    let mut renderer = software_renderer().expect("Mesa provides the software device");
    let to_srgb = conversion(ColorSpace::HDR10, ColorSpace::SRGB);
    // the green of BT.2020 is outside sRGB: red and blue come out black
    let Some(drawn) = converted_pixel(&mut renderer, to_srgb, [0, 200, 0, 255], false) else {
        return;
    };
    assert_eq!((drawn[0], drawn[2]), (0.0, 0.0));
    assert_close(drawn, expected(&to_srgb, [0, 200, 0]), "out of gamut");
}

#[test]
fn the_pair_of_primaries_and_curves_of_the_conversion_is_the_one_that_is_drawn() {
    let mut renderer = software_renderer().expect("Mesa provides the software device");
    let p3 = ColorSpace {
        primaries: Primaries::DISPLAY_P3,
        transfer: Transfer::Gamma22,
    };
    let wide = conversion(p3, ColorSpace::SRGB);
    let Some(drawn) = converted_pixel(&mut renderer, wide, [30, 220, 90, 255], false) else {
        return;
    };
    assert_close(drawn, expected(&wide, [30, 220, 90]), "P3 on sRGB");
}

/// What a texel that comes after a converted one is drawn as: its own bytes.
fn after(renderer: &mut GlesRenderer, fails: bool) -> Option<[f32; 4]> {
    let to_hdr = conversion(ColorSpace::SRGB, ColorSpace::HDR10);
    let shader = renderer.program().unwrap();
    let first = Converted::<GlesRenderer, _>::new(
        texel(renderer, [255, 128, 0, 255], fails),
        shader,
        to_hdr,
    );
    let plain = texel(renderer, [51, 102, 204, 255], false);
    pixel(renderer, |frame| {
        let _ = first.draw(frame, first.src(), pixel_area(), &[pixel_area()], &[], None);
        plain
            .draw(frame, plain.src(), pixel_area(), &[pixel_area()], &[], None)
            .unwrap();
    })
}

#[test]
fn the_element_after_a_converted_one_is_drawn_as_it_is() {
    let mut renderer = software_renderer().expect("Mesa provides the software device");
    let Some(drawn) = after(&mut renderer, false) else {
        return;
    };
    assert_close(drawn, [0.2, 0.4, 0.8, 1.0], "after a converted element");
}

#[test]
fn the_element_after_a_converted_one_that_failed_is_drawn_as_it_is_too() {
    let mut renderer = software_renderer().expect("Mesa provides the software device");
    let Some(drawn) = after(&mut renderer, true) else {
        return;
    };
    assert_close(
        drawn,
        [0.2, 0.4, 0.8, 1.0],
        "after a converted element that failed",
    );
}

#[test]
fn the_shader_is_compiled_once_for_each_renderer() {
    let mut renderer = software_renderer().expect("Mesa provides the software device");
    let (first, second) = (renderer.program().unwrap(), renderer.program().unwrap());
    assert!(Rc::ptr_eq(&first.0, &second.0));
    let mut other = software_renderer().expect("Mesa provides the software device");
    assert!(!Rc::ptr_eq(&first.0, &other.program().unwrap().0));
}
