//! Drawing the strip of one screen: what each part of the bar says, and the buffer it goes in.

use std::error::Error;

use smithay_client_toolkit::reexports::client::protocol::wl_shm;
use smithay_client_toolkit::shell::WaylandSurface;
use sysdeck_canvas::Canvas;

use super::Bar;
use crate::picture::{Button, HEIGHT, Said};
use crate::tray;

impl Bar {
    pub(super) fn draw(&mut self, at: usize) -> Result<(), Box<dyn Error>> {
        let Some(strip) = self.strips.get(at) else {
            return Ok(());
        };
        let Some(width) = strip.width else {
            return Ok(());
        };
        let scale = strip.scale;
        let (wide, high) = (
            i32::try_from(width.saturating_mul(scale))?,
            i32::try_from(HEIGHT.saturating_mul(scale))?,
        );
        let stride = wide.checked_mul(4).ok_or("too wide")?;
        let (buffer, canvas) =
            self.pool
                .create_buffer(wide, high, stride, wl_shm::Format::Argb8888)?;
        let buttons: Vec<_> = self
            .workspaces
            .of(&strip.output)
            .into_iter()
            .flat_map(|workspaces| workspaces.shown())
            .map(|workspace| Button {
                name: &workspace.name,
                active: workspace.active,
            })
            .collect();
        let mut canvas = Canvas::scaled(canvas, width, scale);
        let song = self.song.as_deref();
        let notice = self.capturing.words();
        let icons: Vec<_> = self.tray.shown().map(tray::icon_of).collect();
        let marks = self.indicators.icons();
        let said = Said {
            words: &self.words,
            song,
            notice: notice.as_deref(),
            icons: &icons,
            marks: &marks,
        };
        self.painter.paint(&mut canvas, &buttons, said);
        let surface = strip.layer.wl_surface();
        surface.set_buffer_scale(i32::try_from(scale)?);
        buffer.attach_to(surface)?;
        surface.damage_buffer(0, 0, wide, high);
        surface.commit();
        Ok(())
    }
}
