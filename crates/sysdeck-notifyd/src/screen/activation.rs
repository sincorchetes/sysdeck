//! Letting the program of a clicked notification come forward (`xdg-activation`): the
//! compositor gives a token for the click, and the program is handed it with the action.

use sysdeck_client_toolkit::activation::{ActivationHandler, RequestDataExt};
use sysdeck_client_toolkit::delegate_activation;
use sysdeck_client_toolkit::reexports::client::protocol::{wl_seat, wl_surface};
use sysdeck_client_toolkit::shell::WaylandSurface;

use super::{Place, Screen};
use crate::bus::Outcome;
use crate::paint;
use crate::store::Why;

/// Which notification a token was asked for, and the click that asked.
pub struct Click {
    pub id: u32,
    pub seat_and_serial: Option<(wl_seat::WlSeat, u32)>,
    pub surface: wl_surface::WlSurface,
}

impl RequestDataExt for Click {
    fn app_id(&self) -> Option<&str> {
        None
    }

    fn seat_and_serial(&self) -> Option<(&wl_seat::WlSeat, u32)> {
        let (seat, serial) = self.seat_and_serial.as_ref()?;
        Some((seat, *serial))
    }

    fn surface(&self) -> Option<&wl_surface::WlSurface> {
        Some(&self.surface)
    }
}

impl Screen {
    /// A click at `y` on the pile closes the box there. Only a click that `go_to_program` (the
    /// left button) tells the program, so that it comes forward; the other one only closes it.
    pub fn click(
        &mut self,
        surface: &wl_surface::WlSurface,
        y: f64,
        serial: u32,
        go_to_program: bool,
    ) {
        let pile = self
            .surfaces
            .iter()
            .any(|s| s.place == Place::Pile && s.layer.wl_surface() == surface);
        let spans: Vec<_> = self.shown.iter().map(|(span, ..)| *span).collect();
        let found = paint::at(&spans, y).filter(|_| pile);
        let Some(&(_, id, clickable)) = found.and_then(|at| self.shown.get(at)) else {
            return;
        };
        if self.store.remove(id) {
            if opens_program(clickable, go_to_program) {
                let seat = self.seats.seats().next();
                self.clicked(Click {
                    id,
                    seat_and_serial: seat.map(|seat| (seat, serial)),
                    surface: surface.clone(),
                });
            } else {
                self.tell(Outcome::Closed(id, Why::Dismissed));
            }
            self.dirty = true;
        }
    }

    /// A notification with something to do was clicked: its program is told, with a token if
    /// the compositor gives one, and then that it is gone.
    pub fn clicked(&mut self, click: Click) {
        match &self.activation {
            Some(activation) => activation.request_token_with_data(&self.queue, click),
            None => self.acted(click.id, None),
        }
    }

    fn acted(&mut self, id: u32, token: Option<String>) {
        self.tell(Outcome::Clicked(id, token));
        self.tell(Outcome::Closed(id, Why::Dismissed));
    }
}

impl ActivationHandler for Screen {
    type RequestData = Click;

    fn new_token(&mut self, token: String, data: &Click) {
        self.acted(data.id, Some(token));
    }
}

/// Whether a click takes the user to the program: only the left button does, and only if the
/// program asked to be told. The other button only sends the notification away.
fn opens_program(clickable: bool, left_button: bool) -> bool {
    clickable && left_button
}

delegate_activation!(Screen, Click);

#[cfg(test)]
mod tests {
    use super::opens_program;

    #[test]
    fn only_the_left_button_on_a_notification_that_asked_takes_to_the_program() {
        assert!(opens_program(true, true));
        assert!(
            !opens_program(true, false),
            "the right button only closes it"
        );
        assert!(!opens_program(false, true));
        assert!(!opens_program(false, false));
    }
}
