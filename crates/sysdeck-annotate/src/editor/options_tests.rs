use super::*;

fn editor() -> Editor {
    Editor::new(100, 80, vec![[255, 0, 0], [0, 255, 0]]).unwrap()
}

#[test]
fn the_letters_choose_the_tools_and_options() {
    let mut e = editor();
    for tool in Tool::ALL {
        let letter = match tool {
            Tool::Line => 'L',
            Tool::Arrow => 'a',
            Tool::Rect => 'r',
            Tool::Ellipse => 'e',
            Tool::Free => 'p',
            Tool::Text => 't',
            Tool::Pixelate => 'x',
            Tool::Blur => 'b',
        };
        e.key(Key::Char(letter));
        assert_eq!(e.tool(), tool);
    }
    e.key(Key::Char('z'));
    assert_eq!(e.tool(), Tool::Blur);
    e.key(Key::Char('f'));
    assert!(e.filled());
    e.key(Key::Char('F'));
    assert!(!e.filled());
    e.key(Key::Char('c'));
    assert_eq!(e.color_index(), 1);
    e.key(Key::Char('c'));
    assert_eq!(e.color_index(), 0);
}

#[test]
fn the_width_steps_and_stops_at_both_ends() {
    let mut e = editor();
    assert_eq!(e.width(), 4);
    for letter in [']', '+'] {
        e.key(Key::Char(letter));
    }
    assert_eq!(e.width(), 10);
    e.thicker();
    assert_eq!(e.width(), 10);
    e.key(Key::Char('['));
    assert_eq!(e.width(), 6);
    e.key(Key::Char('-'));
    e.thinner();
    e.thinner();
    assert_eq!(e.width(), 2);
}

#[test]
fn a_color_is_one_of_the_palette() {
    let mut e = editor();
    e.set_color(1);
    assert_eq!(e.color_index(), 1);
    e.set_color(2);
    assert_eq!(e.color_index(), 1);
    e.set_color(usize::MAX);
    assert_eq!(e.color_index(), 1);
}
