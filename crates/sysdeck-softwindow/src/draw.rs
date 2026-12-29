//! What the window shows: the size the compositor gives, the buffers, and what is painted into them.

use sysdeck_canvas::Canvas;
use sysdeck_grid::BACKGROUND;
use sysdeck_softgrid::Rect;
use sysdeck_terminal::host::Size;
use sysdeck_wayland::compositor::request_frame;
use sysdeck_wayland::shm::PixelFormat;

use crate::app::{App, BUFFERS, FALLBACK, cells};
use crate::program::{self, Output};

/// The size in pixels, as the protocol says it: a signed number.
fn signed(number: u32) -> i32 {
    i32::try_from(number).unwrap_or(i32::MAX)
}

/// Where all of the surface is owed, the rest is part of it: one rectangle says it.
fn whole_or_parts(owed: &mut Vec<Rect>, (width, height): (u32, u32)) {
    let covers = |rect: &&Rect| {
        rect.left == 0 && rect.top == 0 && rect.width >= width && rect.height >= height
    };
    if let Some(whole) = owed.iter().find(covers).copied() {
        *owed = vec![whole];
    }
}

impl App {
    /// The compositor says how big the window is. `0` in a side is left to the window: it keeps
    /// the size it had, or takes `FALLBACK`.
    pub(crate) fn configured(&mut self, (width, height): (u32, u32)) {
        let (kept_width, kept_height) = self.surface.unwrap_or(FALLBACK);
        let size = (
            if width == 0 { kept_width } else { width },
            if height == 0 { kept_height } else { height },
        );
        if self.surface == Some(size) {
            return;
        }
        if let Err(refused) = self.frames.resize(size) {
            self.fail(format!(
                "a window of {}x{} pixels: {refused:?}",
                size.0, size.1
            ));
            return;
        }
        if let Err(error) = self.make_buffers(size) {
            self.fail(format!("the buffers of the window: {error}"));
            return;
        }
        // The strip that the cells do not reach is the background, and all of the new surface is shown.
        let [red, green, blue] = BACKGROUND;
        self.frames.fill([blue, green, red, u8::MAX]);
        self.owed = vec![Rect {
            left: 0,
            top: 0,
            width: size.0,
            height: size.1,
        }];
        self.surface = Some(size);
        self.fit(size);
        self.frame_pending = false;
        self.dirty = true;
    }

    fn make_buffers(
        &mut self,
        (width, height): (u32, u32),
    ) -> Result<(), sysdeck_wayland::shm::Error> {
        let (width, height) = (signed(width), signed(height));
        let stride = width.checked_mul(4).unwrap_or(i32::MAX);
        let mut made = Vec::with_capacity(BUFFERS);
        for _ in 0..BUFFERS {
            // `Xrgb8888`: the surface has no alpha, and what is painted leaves the fourth byte alone.
            let buffer =
                self.pool
                    .buffer(width, height, stride, PixelFormat::Xrgb8888, &self.queue)?;
            made.push(buffer);
        }
        // The buffers that were there are let go once the new ones are made.
        self.buffers = made;
        Ok(())
    }

    /// Tells the program and the screen how many cells the window holds, and starts the program the
    /// first time, so that what it draws first is the size it will have.
    fn fit(&mut self, size: (u32, u32)) {
        let (columns, rows) = self.soft.fits(size);
        let cells_of = Size::clamped(rows, columns);
        self.screen
            .screen_mut()
            .set_size(cells(cells_of.rows), cells(cells_of.cols));
        if let Some(session) = self.session.as_mut() {
            let _ = session.resize(cells_of);
            return;
        }
        match program::start(self.spawner.as_ref(), cells_of) {
            Ok(started) => {
                self.session = Some(started.session);
                let token = self.events.insert_source(started.output, |event, (), app| {
                    use sysdeck_wayland::reexports::calloop::channel::Event;
                    match event {
                        Event::Msg(Output::Chunk(bytes)) => app.output(&bytes),
                        Event::Msg(Output::Ended) | Event::Closed => app.stop(),
                    }
                });
                if let Err(error) = token {
                    self.fail(format!("the output of the program: {error}"));
                }
            }
            Err(error) => {
                let name = self.mode.program();
                self.fail(format!("could not start {name}: {error}"));
            }
        }
    }

    /// The program wrote this.
    pub(crate) fn output(&mut self, bytes: &[u8]) {
        self.screen.process(bytes);
        let answers = self.screen.callbacks_mut().take();
        if !answers.is_empty() {
            self.send(&answers);
        }
        self.dirty = true;
    }

    /// Paints what changed and tells the compositor, if there is something to tell and a frame can be
    /// shown: never while a frame that was asked for has not come.
    pub(crate) fn draw_if_dirty(&mut self) {
        let Some(size) = self.surface else {
            return;
        };
        if !self.dirty || self.frame_pending {
            return;
        }
        let view = self.screen.screen();
        let cursor = sysdeck_grid::cursor(view).filter(|_| !self.focused || self.blink_on);
        let (pixels, width) = self.frames.pixels();
        let mut canvas = Canvas::new(pixels, width);
        let damage = self.soft.draw(&mut canvas, size, view, cursor);
        self.frames.changed(&damage);
        self.owed.extend(damage);
        whole_or_parts(&mut self.owed, size);
        if self.owed.is_empty() {
            self.dirty = false;
            return;
        }
        // With no buffer free it stays owed, and it is tried again when one is let go.
        let Some(free) = self.buffers.iter().position(|buffer| !buffer.is_held()) else {
            return;
        };
        if let Err(reason) = self.show(free) {
            self.fail(reason);
        }
    }

    /// Writes what the buffer lacks, attaches it with the damage that is owed, and commits.
    fn show(&mut self, free: usize) -> Result<(), String> {
        let Some(buffer) = self.buffers.get(free) else {
            return Ok(());
        };
        for range in self.frames.due(free) {
            let bytes = self.frames.shadow().get(range.clone()).unwrap_or_default();
            self.pool
                .write(buffer, range.start, bytes)
                .map_err(|error| format!("writing the buffer: {error}"))?;
        }
        self.frames.wrote(free);
        let surface = self.window.wl_surface();
        buffer.attach_to(surface);
        for rect in self.owed.drain(..) {
            let (left, top) = (signed(rect.left), signed(rect.top));
            surface.damage_buffer(left, top, signed(rect.width), signed(rect.height));
        }
        request_frame(surface, &self.queue);
        self.window.commit();
        self.frame_pending = true;
        self.dirty = false;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: (u32, u32) = (800, 400);

    fn rect(left: u32, top: u32, width: u32, height: u32) -> Rect {
        Rect {
            left,
            top,
            width,
            height,
        }
    }

    #[test]
    fn where_all_of_the_surface_is_owed_one_rectangle_says_it() {
        let whole = rect(0, 0, 800, 400);
        let mut owed = vec![rect(0, 0, 800, 26), whole, rect(0, 52, 800, 26)];
        whole_or_parts(&mut owed, SIZE);
        assert_eq!(owed, [whole]);
        // A rectangle that is bigger than the surface covers it too.
        let mut owed = vec![rect(0, 0, 900, 500), rect(0, 0, 10, 10)];
        whole_or_parts(&mut owed, SIZE);
        assert_eq!(owed, [rect(0, 0, 900, 500)]);
    }

    #[test]
    fn a_rectangle_that_misses_one_side_of_the_surface_is_a_part() {
        for part in [
            rect(1, 0, 800, 400),
            rect(0, 1, 800, 400),
            rect(0, 0, 799, 400),
            rect(0, 0, 800, 399),
            rect(0, 0, 800, 26),
        ] {
            let mut owed = vec![part, rect(0, 52, 800, 26)];
            whole_or_parts(&mut owed, SIZE);
            assert_eq!(owed.len(), 2, "{part:?}");
        }
        let mut nothing: Vec<Rect> = Vec::new();
        whole_or_parts(&mut nothing, SIZE);
        assert!(nothing.is_empty());
    }

    #[test]
    fn a_number_that_is_too_big_for_the_protocol_is_the_most_it_says() {
        assert_eq!(signed(5), 5);
        assert_eq!(signed(u32::MAX), i32::MAX);
    }
}
