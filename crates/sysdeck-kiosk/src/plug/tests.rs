use super::*;

const LAPTOP: Key = (31, (1920, 1080), 60);
const MONITOR: Key = (33, (3840, 2160), 30);

#[test]
fn the_same_outputs_are_no_change_however_often_they_are_looked_at() {
    let mut plug = Plug::new(vec![LAPTOP]);
    for _ in 0..3 {
        assert!(!plug.changed(vec![LAPTOP]));
    }
}

#[test]
fn an_output_that_comes_is_a_change_once_and_one_that_goes_is_another() {
    let mut plug = Plug::new(vec![LAPTOP]);
    assert!(plug.changed(vec![LAPTOP, MONITOR]));
    assert!(
        !plug.changed(vec![LAPTOP, MONITOR]),
        "the change is told once"
    );
    assert!(plug.changed(vec![LAPTOP]));
    assert!(!plug.changed(vec![LAPTOP]));
}

#[test]
fn none_is_a_state_like_any_other_and_a_return_from_it_is_a_change() {
    let mut plug = Plug::new(vec![LAPTOP]);
    assert!(plug.changed(Vec::new()));
    assert!(!plug.changed(Vec::new()));
    assert!(plug.changed(vec![LAPTOP]));
}

#[test]
fn a_mode_or_a_connector_that_is_another_is_a_change() {
    let mut plug = Plug::new(vec![LAPTOP]);
    assert!(plug.changed(vec![(31, (1280, 720), 60)]), "the size");
    assert!(
        plug.changed(vec![(31, (1280, 720), 50)]),
        "the refresh rate"
    );
    assert!(plug.changed(vec![(32, (1280, 720), 50)]), "the connector");
}

#[test]
fn the_order_of_the_outputs_is_part_of_what_is_seen() {
    // The card lists its connectors in an order that does not change, so a different order is a different set.
    let mut plug = Plug::new(vec![LAPTOP, MONITOR]);
    assert!(plug.changed(vec![MONITOR, LAPTOP]));
}
