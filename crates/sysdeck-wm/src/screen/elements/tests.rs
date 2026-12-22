use sysdeck_look::MOCHA;

use super::*;

#[test]
fn each_state_of_a_border_has_a_color_of_its_own() {
    let colors = [
        Border::Ringing.color(MOCHA),
        Border::Resizing.color(MOCHA),
        Border::Focused.color(MOCHA),
        Border::Quiet.color(MOCHA),
    ];
    assert_eq!(colors, [MOCHA.warn, MOCHA.good, MOCHA.accent, MOCHA.muted]);
}
