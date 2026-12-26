//! Letting the program of a clicked notification come forward (`xdg-activation`): the
//! compositor gives a token for the click, and the program is handed it with the action.

use sysdeck_wayland::activation::{ActivationHandler, Request};
use sysdeck_wayland::delegate_activation;
use sysdeck_wayland::reexports::wayland_client::protocol::wl_surface;
use sysdeck_wayland::seat::Seat;

use super::{Place, Screen};
use crate::bus::Outcome;
use crate::paint;
use crate::store::Why;

impl Screen {
    /// A click at `y` on the pile closes the box there. Only a click that `go_to_program` (the
    /// left button) tells the program, so that it comes forward; the other one only closes it.
    pub fn click(
        &mut self,
        seat: &Seat,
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
                let request = Request {
                    app_id: None,
                    seat_and_serial: Some((seat.as_proxy().clone(), serial)),
                    surface: Some(surface.clone()),
                };
                self.clicked(id, request);
            } else {
                self.tell(Outcome::Closed(id, Why::Dismissed));
            }
            self.dirty = true;
        }
    }

    /// A notification with something to do was clicked: its program is told, with a token if
    /// the compositor gives one, and then that it is gone.
    pub fn clicked(&mut self, id: u32, request: Request) {
        let asked = self
            .activation
            .as_ref()
            .map(|activation| activation.request_token(request, id, &self.queue));
        if !matches!(asked, Some(Ok(()))) {
            self.acted(id, None);
        }
    }

    fn acted(&mut self, id: u32, token: Option<String>) {
        self.tell(Outcome::Clicked(id, token));
        self.tell(Outcome::Closed(id, Why::Dismissed));
    }
}

impl ActivationHandler for Screen {
    type Tag = u32;

    fn token(&mut self, id: &u32, token: Option<String>) {
        self.acted(*id, token);
    }
}

/// Whether a click takes the user to the program: only the left button does, and only if the
/// program asked to be told. The other button only sends the notification away.
fn opens_program(clickable: bool, left_button: bool) -> bool {
    clickable && left_button
}

delegate_activation!(Screen, tag: u32);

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
