//! The calculator on the screen: with room, a display over the keys; with none, the line and what it
//! gives as text. `layout` decides which, so what is drawn is what a click would find.

use ratatui::{Frame, layout::Rect};

use crate::layout::{Tier, layout};
use crate::state::Calculator;
use crate::ui::Ui;

mod keypad;
mod text;

pub fn draw(frame: &mut Frame, area: Rect, calculator: &Calculator, ui: &mut Ui) {
    let view = calculator.view();
    let places = layout(area.width, area.height, view);
    // What a click and the arrows find is what was drawn: the same view and the same blocks.
    ui.set_view(view);
    ui.set_arrangement(places.arrangement);
    ui.set_shown(places.tier != Tier::Text);
    ui.set_area(area);
    match places.tier {
        Tier::Text => text::draw(frame, area, calculator),
        Tier::Compact | Tier::Roomy => keypad::draw(frame, area, calculator, ui, &places),
    }
}
