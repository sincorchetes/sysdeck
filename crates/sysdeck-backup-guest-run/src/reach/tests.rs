use super::*;
use crate::fake::FakeHost;

fn dev(minor: u32) -> Dev {
    Dev::new(253, minor)
}

/// A chain `dev(0)` made of `dev(1)`, made of `dev(2)` ... up to `dev(last)`.
fn chain(last: u32) -> FakeHost {
    (0..last).fold(FakeHost::new(), |host, n| {
        host.made_of(dev(n), &[dev(n + 1)])
    })
}

#[test]
fn the_device_itself_is_found_without_looking_at_anything() {
    let host = FakeHost::new().unreadable(dev(1));
    assert_eq!(reaches(&host, dev(1), dev(1)), Reach::Yes);
}

#[test]
fn a_device_made_of_another_is_found_through_what_it_is_made_of() {
    let host = chain(3);
    assert_eq!(reaches(&host, dev(0), dev(3)), Reach::Yes);
    assert_eq!(reaches(&host, dev(0), dev(9)), Reach::No);
}

#[test]
fn a_device_under_two_others_is_looked_at_once_and_is_no_loop() {
    let host = FakeHost::new()
        .made_of(dev(0), &[dev(1), dev(2)])
        .made_of(dev(1), &[dev(3)])
        .made_of(dev(2), &[dev(3)]);
    assert_eq!(reaches(&host, dev(0), dev(9)), Reach::No);
    assert_eq!(reaches(&host, dev(0), dev(3)), Reach::Yes);
}

#[test]
fn the_depth_is_exact_and_what_is_deeper_is_not_known_and_not_no() {
    // `wanted` is looked for before the limit is: at the 8th level it is still found.
    assert_eq!(
        reaches(&chain(MAX_DEPTH as u32), dev(0), dev(MAX_DEPTH as u32)),
        Reach::Yes
    );
    // A device that ends the chain at the 7th level was looked at whole.
    assert_eq!(
        reaches(&chain(MAX_DEPTH as u32 - 1), dev(0), dev(99)),
        Reach::No
    );
    // One at the 8th is not expanded, so nothing is known of what is under it.
    assert_eq!(
        reaches(&chain(MAX_DEPTH as u32), dev(0), dev(99)),
        Reach::Unknown
    );
    assert_eq!(
        reaches(&chain(MAX_DEPTH as u32 + 5), dev(0), dev(99)),
        Reach::Unknown
    );
    // And what is under the limit is never found.
    assert_eq!(
        reaches(
            &chain(MAX_DEPTH as u32 + 5),
            dev(0),
            dev(MAX_DEPTH as u32 + 5)
        ),
        Reach::Unknown
    );
}

#[test]
fn the_number_of_devices_is_exact_and_more_is_not_known_and_not_no() {
    let wide = |children: u32| {
        let under: Vec<Dev> = (1..=children).map(dev).collect();
        FakeHost::new().made_of(dev(0), &under)
    };
    // The root and 63 children are 64 devices.
    assert_eq!(
        reaches(&wide(MAX_NODES as u32 - 1), dev(0), dev(999)),
        Reach::No
    );
    assert_eq!(
        reaches(&wide(MAX_NODES as u32), dev(0), dev(999)),
        Reach::Unknown
    );
    assert_eq!(reaches(&wide(500), dev(0), dev(999)), Reach::Unknown);
}

#[test]
fn a_loop_is_not_known() {
    let host = FakeHost::new()
        .made_of(dev(0), &[dev(1)])
        .made_of(dev(1), &[dev(2)])
        .made_of(dev(2), &[dev(0)]);
    assert_eq!(reaches(&host, dev(0), dev(9)), Reach::Unknown);
    let own = FakeHost::new().made_of(dev(0), &[dev(0)]);
    assert_eq!(reaches(&own, dev(0), dev(9)), Reach::Unknown);
}

#[test]
fn a_device_that_cannot_be_read_is_not_known() {
    let host = FakeHost::new()
        .made_of(dev(0), &[dev(1), dev(2)])
        .unreadable(dev(1));
    assert_eq!(reaches(&host, dev(0), dev(9)), Reach::Unknown);
    assert_eq!(reaches(&host, dev(7), dev(9)), Reach::No);
    assert_eq!(
        reaches(&host.clone().unreadable(dev(7)), dev(7), dev(9)),
        Reach::Unknown
    );
}

#[test]
fn finding_it_elsewhere_wins_over_a_branch_that_could_not_be_read() {
    let host = FakeHost::new()
        .made_of(dev(0), &[dev(1), dev(2)])
        .unreadable(dev(1));
    assert_eq!(reaches(&host, dev(0), dev(2)), Reach::Yes);
}
