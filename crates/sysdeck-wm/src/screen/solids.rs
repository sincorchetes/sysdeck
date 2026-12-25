//! The rectangles of one color: frames and backdrops. Their buffers are kept from one frame to
//! the next, so what did not change is not drawn again by the card.

use sysdeck_compositor::backend::renderer::element::Kind;
use sysdeck_compositor::backend::renderer::element::solid::{
    SolidColorBuffer, SolidColorRenderElement,
};
use sysdeck_compositor::utils::{Logical, Rectangle, Scale};

#[derive(Default)]
pub struct Solids {
    buffers: Vec<SolidColorBuffer>,
    used: usize,
}

impl Solids {
    /// Starts a frame: the rectangles are asked for again, in the same order.
    pub fn restart(&mut self) {
        self.used = 0;
    }

    pub fn next(
        &mut self,
        area: Rectangle<i32, Logical>,
        scale: Scale<f64>,
        color: [f32; 4],
    ) -> Option<SolidColorRenderElement> {
        if self.used == self.buffers.len() {
            self.buffers.push(SolidColorBuffer::new(area.size, color));
        }
        let buffer = self.buffers.get_mut(self.used)?;
        // Counts as a change only if it is one.
        buffer.update(area.size, color);
        self.used = self.used.saturating_add(1);
        Some(SolidColorRenderElement::from_buffer(
            buffer,
            area.loc.to_f64().to_physical(scale).to_i32_round(),
            scale,
            1.0,
            Kind::Unspecified,
        ))
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use sysdeck_compositor::backend::renderer::element::Element;

    use super::*;

    const RED: [f32; 4] = [1.0, 0.0, 0.0, 1.0];
    const BLUE: [f32; 4] = [0.0, 0.0, 1.0, 1.0];

    fn asked(solids: &mut Solids, width: i32, color: [f32; 4]) -> SolidColorRenderElement {
        solids.restart();
        let area = Rectangle::new((0, 0).into(), (width, 2).into());
        solids.next(area, 1.0.into(), color).unwrap()
    }

    #[test]
    fn the_same_rectangle_again_is_not_a_change() {
        let mut solids = Solids::default();
        let first = asked(&mut solids, 10, RED);
        let same = asked(&mut solids, 10, RED);
        assert_eq!(first.id(), same.id());
        assert_eq!(first.current_commit(), same.current_commit());
        let wider = asked(&mut solids, 11, RED);
        let blue = asked(&mut solids, 11, BLUE);
        assert_ne!(same.current_commit(), wider.current_commit());
        assert_ne!(wider.current_commit(), blue.current_commit());
    }

    #[test]
    fn two_rectangles_of_a_frame_are_told_apart() {
        let mut solids = Solids::default();
        let first = asked(&mut solids, 10, RED);
        let area = Rectangle::new((0, 5).into(), (10, 2).into());
        let second = solids.next(area, 1.0.into(), RED).unwrap();
        assert_ne!(first.id(), second.id());
    }
}
