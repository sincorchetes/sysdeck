//! The boxes over a panel say what can be clicked in them, and a click stands for the keys that
//! would do the same: through the public API, as the shell sees them.

use crossterm::event::KeyCode;
use ratatui::{Frame, Terminal, backend::TestBackend, layout::Rect};
use sysdeck_core::netconf::IpConfig;
use sysdeck_panel::{
    IpForm, LineForm, LoginForm, SecretForm,
    click::{self, Region},
};

fn drawn(height: u16, draw: impl Fn(&mut Frame, Rect)) -> Vec<Region> {
    let mut terminal = Terminal::new(TestBackend::new(100, height)).unwrap();
    click::clear();
    terminal.draw(|f| draw(f, f.area())).unwrap();
    click::take()
}

fn keys(regions: &[Region]) -> Vec<Vec<KeyCode>> {
    regions.iter().map(|r| r.keys.clone()).collect()
}

#[test]
fn the_line_form_offers_its_two_keys() {
    let form = LineForm::new("Filter", "Name?");

    let regions = drawn(14, |f, area| form.draw(f, area));

    let keys = keys(&regions);
    assert!(keys.contains(&vec![KeyCode::Enter]), "{keys:?}");
    assert!(keys.contains(&vec![KeyCode::Esc]), "{keys:?}");
}

#[test]
fn the_secret_form_offers_its_keys_and_each_row_moves_the_cursor() {
    let form = SecretForm::new("work", None, vec!["password".into(), "pin".into()]);

    let regions = drawn(14, |f, area| form.draw(f, area));

    let keys = keys(&regions);
    assert!(
        keys.contains(&vec![KeyCode::Down]),
        "the second row: {keys:?}"
    );
    assert!(keys.contains(&vec![KeyCode::Enter]), "{keys:?}");
    assert!(keys.contains(&vec![KeyCode::Esc]), "{keys:?}");
}

#[test]
fn the_ip_form_rows_and_keys_can_be_clicked() {
    let form = IpForm::new("eth0", &IpConfig::default());

    let regions = drawn(20, |f, area| form.draw(f, area));

    let keys = keys(&regions);
    assert!(
        keys.contains(&vec![KeyCode::Right]),
        "the protocol under the cursor flips: {keys:?}"
    );
    assert!(
        keys.contains(&vec![KeyCode::Down, KeyCode::Right]),
        "{keys:?}"
    );
    assert!(keys.contains(&vec![KeyCode::Enter]), "{keys:?}");
}

#[test]
fn the_ip_form_question_is_answered_by_clicking_yes_or_no() {
    let mut form = IpForm::new("eth0", &IpConfig::default());
    form.handle_key(KeyCode::Enter);

    let regions = drawn(20, |f, area| form.draw(f, area));

    let keys = keys(&regions);
    assert!(keys.contains(&vec![KeyCode::Char('y')]), "{keys:?}");
    assert!(keys.contains(&vec![KeyCode::Char('n')]), "{keys:?}");
}

#[test]
fn the_login_form_rows_and_keys_can_be_clicked() {
    let form = LoginForm::new("Login to corp".into(), false);

    let regions = drawn(24, |f, area| form.draw(f, area));

    let keys = keys(&regions);
    assert!(
        keys.iter().any(|k| k.last() == Some(&KeyCode::Right)),
        "a click on a choice changes it: {keys:?}"
    );
    assert!(
        keys.iter().any(|k| k.len() > 1 && k[0] == KeyCode::Down),
        "and a click on a row below moves down to it: {keys:?}"
    );
    assert!(keys.contains(&vec![KeyCode::Enter]), "{keys:?}");
    assert!(keys.contains(&vec![KeyCode::Esc]), "{keys:?}");
}
