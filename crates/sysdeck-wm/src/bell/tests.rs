use super::*;

#[test]
fn the_border_flashes_for_the_window_that_rang_and_for_a_moment() {
    let then = Instant::now();
    let rung = Some((WindowId(1), then));
    assert!(ringing(rung, WindowId(1), then));
    assert!(ringing(
        rung,
        WindowId(1),
        then + FLASH - Duration::from_millis(1)
    ));
    assert!(!ringing(rung, WindowId(1), then + FLASH));
    assert!(!ringing(rung, WindowId(1), then + FLASH * 2));
}

#[test]
fn another_window_or_none_that_rang_does_not_flash() {
    let then = Instant::now();
    assert!(!ringing(Some((WindowId(1), then)), WindowId(2), then));
    assert!(!ringing(None, WindowId(1), then));
}

#[test]
fn a_clock_that_went_back_does_not_make_it_flash_for_ever() {
    let then = Instant::now() + Duration::from_secs(10);
    assert!(ringing(
        Some((WindowId(1), then)),
        WindowId(1),
        Instant::now()
    ));
}
