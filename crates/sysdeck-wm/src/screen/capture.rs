//! Composing once more, into memory instead of the screen, and reading it back. The pointer is
//! not part of it.

use std::error::Error;

use smithay::backend::allocator::Fourcc;
use smithay::backend::renderer::damage::OutputDamageTracker;
use smithay::backend::renderer::gles::{GlesRenderer, GlesTexture};
use smithay::backend::renderer::{Bind, ExportMem, Offscreen};
use smithay::utils::{Buffer, Rectangle, Size, Transform};

use super::{Painter, background};
use crate::state::State;

/// Takes the shot that was asked for, if one was.
pub fn if_asked(renderer: &mut GlesRenderer, painter: &mut Painter, state: &mut State) {
    let Some(shot) = state.shot.take() else {
        return;
    };
    match compose(renderer, painter, state) {
        Ok((width, height, pixels)) => state.take_shot(shot, width, height, &pixels),
        Err(error) => eprintln!("sysdeck-wm: no screenshot: {error}"),
    }
}

fn compose(
    renderer: &mut GlesRenderer,
    painter: &mut Painter,
    state: &State,
) -> Result<(u32, u32, Vec<u8>), Box<dyn Error>> {
    let output = state.current_output().ok_or("there is no screen")?;
    // The picture has the pixels of the screen, whatever its scale.
    let mode = output.current_mode().ok_or("there is no screen")?;
    let (width, height) = (mode.size.w, mode.size.h);
    let size: Size<i32, Buffer> = (width, height).into();
    let scale = output.current_scale().fractional_scale();
    let elements = painter.elements(renderer, state, output)?;
    let mut target: GlesTexture = renderer.create_buffer(Fourcc::Abgr8888, size)?;
    let mut framebuffer = renderer.bind(&mut target)?;
    OutputDamageTracker::new((width, height), scale, Transform::Normal).render_output(
        renderer,
        &mut framebuffer,
        0,
        &elements,
        background(state),
    )?;
    let mapping =
        renderer.copy_framebuffer(&framebuffer, Rectangle::from_size(size), Fourcc::Abgr8888)?;
    let pixels = renderer.map_texture(&mapping)?.to_vec();
    Ok((u32::try_from(width)?, u32::try_from(height)?, pixels))
}
