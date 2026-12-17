use super::*;

const KEY: &str = "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=";

fn type_in(form: &mut WireGuard, text: &str) {
    for c in text.chars() {
        form.handle_key(KeyCode::Char(c));
    }
}

/// Types into the rows in order, `None` leaving a row as it is.
fn fill(form: &mut WireGuard, values: &[Option<&str>]) {
    for value in values {
        if let Some(text) = value {
            type_in(form, text);
        }
        form.handle_key(KeyCode::Tab);
    }
}

fn valid() -> [Option<&'static str>; 10] {
    [
        Some(KEY),
        Some("10.0.0.2/32"),
        Some("10.0.0.1"),
        None,
        None,
        Some(KEY),
        None,
        Some("vpn.example.org:51820"),
        None,
        Some("25"),
    ]
}

fn filled(values: &[Option<&str>]) -> WireGuard {
    let mut form = WireGuard::new("home");
    fill(&mut form, values);
    form
}

#[test]
fn the_whole_tunnel_is_what_it_starts_with() {
    let form = WireGuard::new("home");
    assert_eq!(form.form.typed(8), "0.0.0.0/0, ::/0");
    assert_eq!(form.form.typed(0), "");
}

#[test]
fn what_is_filled_in_becomes_a_configuration_in_the_order_of_a_file() {
    let mut form = filled(&valid());
    let Outcome::Apply(config) = form.handle_key(KeyCode::Enter) else {
        panic!("it is complete");
    };
    let expected = format!(
        "[Interface]\nPrivateKey = {KEY}\nAddress = 10.0.0.2/32\nDNS = 10.0.0.1\n\
         [Peer]\nPublicKey = {KEY}\nEndpoint = vpn.example.org:51820\n\
         AllowedIPs = 0.0.0.0/0, ::/0\nPersistentKeepalive = 25\n"
    );
    assert_eq!(config.0, expected);
    assert!(vpn_import::wireguard("home", &config.0).is_ok());
}

#[test]
fn what_is_needed_is_asked_for_on_its_row() {
    for (row, name) in [(0, "private key"), (1, "address"), (5, "peer key")] {
        let mut values = valid();
        values[row] = None;
        let mut form = WireGuard::new("home");
        for (at, value) in values.iter().enumerate() {
            if at != row {
                type_in_row(&mut form, at, value.unwrap_or(""));
            }
        }
        assert_eq!(form.handle_key(KeyCode::Enter), Outcome::Open, "{name}");
        assert_eq!(form.form.focus_row(), row, "{name}");
    }
}

fn type_in_row(form: &mut WireGuard, row: usize, text: &str) {
    while form.form.focus_row() != row {
        form.handle_key(KeyCode::Tab);
    }
    type_in(form, text);
}

#[test]
fn a_value_that_is_not_valid_is_refused_on_its_own_row() {
    for (row, bad) in [(0, "short"), (1, "nope"), (7, "no port"), (9, "many")] {
        let mut form = filled(&valid());
        while form.form.focus_row() != row {
            form.handle_key(KeyCode::Tab);
        }
        for _ in 0..80 {
            form.handle_key(KeyCode::Backspace);
        }
        type_in(&mut form, bad);
        assert_eq!(form.handle_key(KeyCode::Enter), Outcome::Open, "{bad}");
        assert_eq!(form.form.focus_row(), row, "{bad}");
    }
}

#[test]
fn escape_leaves_without_saving() {
    let mut form = filled(&valid());
    assert_eq!(form.handle_key(KeyCode::Esc), Outcome::Cancelled);
}

#[test]
fn the_keys_are_never_printed() {
    let mut form = filled(&valid());
    let outcome = form.handle_key(KeyCode::Enter);
    assert!(!format!("{outcome:?}").contains(KEY));
    let command = crate::nm::Command::CreateWireGuard {
        name: "home".into(),
        config: Config(format!("PrivateKey = {KEY}")),
    };
    assert!(!format!("{command:?}").contains(KEY));
}

#[test]
fn the_title_and_the_labels_are_drawn() {
    let screen = drawn(&filled(&valid()));
    assert!(screen.contains("home") && screen.contains("Private key"));
}

#[test]
fn the_configuration_says_nothing_of_itself_when_printed() {
    assert_eq!(
        format!("{:?}", Config("PrivateKey = x".into())),
        "Config(..)"
    );
}

#[test]
fn the_addresses_sent_through_the_vpn_are_needed_too() {
    let mut form = filled(&valid());
    while form.form.focus_row() != 8 {
        form.handle_key(KeyCode::Tab);
    }
    for _ in 0..40 {
        form.handle_key(KeyCode::Backspace);
    }
    assert_eq!(form.handle_key(KeyCode::Enter), Outcome::Open);
    assert_eq!(form.form.focus_row(), 8);
}

#[test]
fn both_keys_are_stars_and_nothing_else_is() {
    use ratatui::{Terminal, backend::TestBackend};
    let mut values = valid();
    values[0] = Some("QQQQQQQQQQQQQQQQQQQQQQQQQQQQQQQQQQQQQQQQQQQ=");
    values[6] = Some("MMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMM=");
    let mut form = filled(&values);
    while form.form.focus_row() != 0 {
        form.handle_key(KeyCode::Tab);
    }
    let mut terminal = Terminal::new(TestBackend::new(120, 30)).unwrap();
    terminal.draw(|f| form.draw(f, f.area())).unwrap();
    let buffer = terminal.backend().buffer();
    let screen: String = (0..30)
        .flat_map(|y| (0..120).map(move |x| (x, y)))
        .map(|(x, y)| buffer[(x, y)].symbol().to_string())
        .collect();
    assert!(!screen.contains("QQQQQQQQ"), "the private key");
    assert!(!screen.contains("MMMMMMMM"), "the preshared key");
    assert!(screen.contains("vpn.example.org"), "a plain row is shown");
}

#[test]
fn a_control_character_is_not_typed() {
    let mut form = WireGuard::new("home");
    type_in(&mut form, "a\u{7}b");
    assert_eq!(form.form.typed(0), "ab");
    form.handle_key(KeyCode::Tab);
    type_in(&mut form, "c\u{7}d");
    assert_eq!(form.form.typed(1), "cd");
}

#[test]
fn f2_makes_a_private_key_and_shows_the_public_one_that_goes_with_it() {
    let mut form = WireGuard::new("home");
    assert_eq!(form.handle_key(KeyCode::F(2)), Outcome::Open);
    let private = form.form.typed(0).to_owned();
    assert_eq!(private.len(), 44);
    let public = wgkey::public_of(&private).unwrap();
    assert!(drawn(&form).contains(&public));
    assert!(
        !drawn(&form).contains(&private),
        "the private one stays hidden"
    );
    form.handle_key(KeyCode::F(2));
    assert_ne!(form.form.typed(0), private, "each time a new one");
}

#[test]
fn a_private_key_that_is_typed_shows_its_public_key_too() {
    let mut form = WireGuard::new("home");
    type_in(&mut form, "dwdtCnMYpX08FsFyUbJmRd9ML4frwJkqsXf7pR25LCo=");
    assert!(drawn(&form).contains("hSDwCYkwp1R0i33ctD73Wg2/Og0mOBr066SpjqqbTmo="));
    for _ in 0..3 {
        form.handle_key(KeyCode::Backspace);
    }
    assert!(
        !drawn(&form).contains("hSDwCYkwp1R0"),
        "a key that is not whole shows none"
    );
}

#[test]
fn a_new_key_is_a_key_the_form_accepts() {
    let mut form = WireGuard::new("home");
    form.handle_key(KeyCode::F(2));
    form.handle_key(KeyCode::Tab);
    type_in(&mut form, "10.0.0.2/32");
    while form.form.focus_row() != 5 {
        form.handle_key(KeyCode::Tab);
    }
    type_in(&mut form, KEY);
    assert!(matches!(form.handle_key(KeyCode::Enter), Outcome::Apply(_)));
}

fn drawn(form: &WireGuard) -> String {
    use ratatui::{Terminal, backend::TestBackend};
    let mut terminal = Terminal::new(TestBackend::new(140, 30)).unwrap();
    terminal.draw(|f| form.draw(f, f.area())).unwrap();
    let buffer = terminal.backend().buffer();
    (0..30)
        .flat_map(|y| (0..140).map(move |x| (x, y)))
        .map(|(x, y)| buffer[(x, y)].symbol().to_string())
        .collect()
}

#[test]
fn the_row_of_the_preshared_key_is_the_one_f3_fills() {
    assert_eq!(ROWS[PRESHARED_ROW].name, "PresharedKey");
    assert!(ROWS[PRESHARED_ROW].section == Section::Peer);
    assert!(ROWS[PRESHARED_ROW].secret);
}

#[test]
fn f3_makes_a_preshared_key_and_leaves_the_private_one_alone() {
    let mut form = WireGuard::new("home");
    form.handle_key(KeyCode::F(2));
    let private = form.form.typed(0).to_owned();
    assert_eq!(form.handle_key(KeyCode::F(3)), Outcome::Open);
    let psk = form.form.typed(PRESHARED_ROW).to_owned();
    assert_eq!(psk.len(), 44);
    assert_eq!(form.form.typed(0), private);
    assert!(!drawn(&form).contains(&psk), "a secret is stars");
    form.handle_key(KeyCode::F(3));
    assert_ne!(form.form.typed(PRESHARED_ROW), psk, "each time a new one");
    assert_eq!(form.form.typed(0), private);
}

#[test]
fn a_form_with_a_made_preshared_key_is_saved_with_it() {
    let mut form = WireGuard::new("home");
    form.handle_key(KeyCode::F(2));
    form.handle_key(KeyCode::F(3));
    let psk = form.form.typed(PRESHARED_ROW).to_owned();
    form.handle_key(KeyCode::Tab);
    type_in(&mut form, "10.0.0.2/32");
    while form.form.focus_row() != 5 {
        form.handle_key(KeyCode::Tab);
    }
    type_in(&mut form, KEY);
    let Outcome::Apply(Config(text)) = form.handle_key(KeyCode::Enter) else {
        panic!("it is to be saved");
    };
    assert!(text.contains(&format!("PresharedKey = {psk}")), "{text}");
}
