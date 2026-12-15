use super::*;
use crate::Wish;

/// The monitors as the compositor lists them: the laptop first.
fn seen(on: &[bool], sides: &[Option<Side>]) -> Vec<Entry> {
    ["eDP-1", "HDMI-A-1", "DP-1"]
        .iter()
        .zip(on.iter().zip(sides))
        .map(|(name, (on, side))| {
            let wish = Wish {
                on: *on,
                side: *side,
                ..Wish::default()
            };
            Entry::wanted(name, wish)
        })
        .collect()
}

#[test]
fn how_the_screens_are_used_is_read_from_what_is_on_and_which_are_mirrors() {
    let none = [None, None, None];
    assert_eq!(
        Projection::of(&seen(&[true, true], &none)),
        Projection::Extend
    );
    assert_eq!(
        Projection::of(&seen(&[true, false], &none)),
        Projection::FirstOnly
    );
    assert_eq!(
        Projection::of(&seen(&[false, true], &none)),
        Projection::OthersOnly
    );
    let mirror = [None, Some(Side::Same)];
    assert_eq!(
        Projection::of(&seen(&[true, true], &mirror)),
        Projection::Duplicate
    );
    // A mirror that is off is not one that is in use.
    assert_eq!(
        Projection::of(&seen(&[true, false], &mirror)),
        Projection::FirstOnly
    );
    assert_eq!(Projection::of(&[]), Projection::Extend);
    assert_eq!(Projection::of(&seen(&[true], &none)), Projection::FirstOnly);
}

#[test]
fn the_ways_go_round_and_come_back() {
    let mut way = Projection::Extend;
    let mut told = Vec::new();
    for _ in 0..4 {
        way = way.next();
        told.push(way);
    }
    assert_eq!(
        told,
        [
            Projection::Duplicate,
            Projection::OthersOnly,
            Projection::FirstOnly,
            Projection::Extend
        ]
    );
}

#[test]
fn each_way_saves_what_makes_the_screens_be_used_so() {
    let screens = seen(&[true, true, true], &[None, None, None]);
    let saved_of = |way: Projection, before: Vec<Entry>| {
        let after = way.apply(&screens, before);
        // What `of` says of what was saved, as the compositor will list it afterwards.
        let listed: Vec<Entry> = screens
            .iter()
            .map(|monitor| Entry::wanted(&monitor.name, wish_of(&after, &monitor.name)))
            .collect();
        (Projection::of(&listed), after)
    };
    for way in [
        Projection::Extend,
        Projection::Duplicate,
        Projection::OthersOnly,
        Projection::FirstOnly,
    ] {
        assert_eq!(saved_of(way, Vec::new()).0, way);
    }
}

#[test]
fn leaving_a_mirror_puts_the_screen_beside_but_keeps_every_other_choice() {
    let screens = seen(&[true, true], &[None, None]);
    let chosen = Wish {
        size: Some((1920, 1080)),
        scale: Some(150),
        side: Some(Side::Same),
        ..Wish::default()
    };
    let saved = vec![Entry::wanted("HDMI-A-1", chosen)];
    let back = Projection::Extend.apply(&screens, saved);
    let wish = wish_of(&back, "HDMI-A-1");
    assert_eq!(
        (wish.size, wish.scale, wish.side),
        (Some((1920, 1080)), Some(150), None)
    );
    // A side the user chose is not touched when nothing is mirrored.
    let left = Wish {
        side: Some(Side::Left),
        ..Wish::default()
    };
    let kept = Projection::FirstOnly.apply(&screens, vec![Entry::wanted("HDMI-A-1", left)]);
    assert_eq!(wish_of(&kept, "HDMI-A-1").side, Some(Side::Left));
}
