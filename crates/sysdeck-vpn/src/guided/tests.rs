use super::*;

fn options(pairs: &[(&str, &str)]) -> Options {
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect()
}

fn keys(form: &mut Guided, codes: &[KeyCode]) -> Vec<Outcome> {
    codes.iter().map(|code| form.handle_key(*code)).collect()
}

fn type_in(form: &mut Guided, text: &str) {
    for c in text.chars() {
        form.handle_key(KeyCode::Char(c));
    }
}

fn openconnect(original: &[(&str, &str)]) -> Guided {
    Guided::new("Work", "openconnect", &options(original)).unwrap()
}

#[test]
fn a_plugin_without_rows_has_no_form() {
    assert!(Guided::new("x", "strongswan", &[]).is_none());
}

#[test]
fn the_rows_start_with_what_the_profile_has() {
    let form = openconnect(&[("gateway", "vpn.example"), ("protocol", "gp")]);
    assert_eq!(form.form.typed(1), "vpn.example");
    assert_eq!(form.form.chosen(0), 2);
}

#[test]
fn a_gateway_is_asked_for_and_nothing_is_saved_without_it() {
    let mut form = openconnect(&[]);
    assert_eq!(form.handle_key(KeyCode::Enter), Outcome::Open);
    assert_eq!(
        form.form.focus_row(),
        1,
        "the cursor goes to the missing row"
    );
    keys(&mut form, &[KeyCode::Char(' ')]);
    assert_eq!(form.handle_key(KeyCode::Enter), Outcome::Open);
}

#[test]
fn the_chosen_protocol_and_the_typed_gateway_are_what_is_saved() {
    let mut form = openconnect(&[]);
    keys(&mut form, &[KeyCode::Right, KeyCode::Right, KeyCode::Tab]);
    type_in(&mut form, "vpn.example.org");
    keys(&mut form, &[KeyCode::Tab]);
    type_in(&mut form, "/ca.pem");
    let outcome = form.handle_key(KeyCode::Enter);
    assert_eq!(
        outcome,
        Outcome::Apply(options(&[
            ("protocol", "gp"),
            ("gateway", "vpn.example.org"),
            ("cacert", "/ca.pem"),
        ]))
    );
}

#[test]
fn what_the_rows_do_not_show_is_kept() {
    let mut form = openconnect(&[("gateway", "g"), ("lasttoken", "t")]);
    let Outcome::Apply(saved) = form.handle_key(KeyCode::Enter) else {
        panic!("the gateway is there");
    };
    assert!(saved.contains(&("lasttoken".to_owned(), "t".to_owned())));
    assert!(saved.contains(&("gateway".to_owned(), "g".to_owned())));
}

#[test]
fn escape_leaves_without_saving() {
    let mut form = openconnect(&[]);
    assert_eq!(form.handle_key(KeyCode::Esc), Outcome::Cancelled);
}

#[test]
fn a_switch_is_turned_with_space() {
    let mut form = Guided::new("V", "openvpn", &options(&[("remote", "a")])).unwrap();
    keys(
        &mut form,
        &[KeyCode::Tab, KeyCode::Tab, KeyCode::Tab, KeyCode::Char(' ')],
    );
    let Outcome::Apply(saved) = form.handle_key(KeyCode::Enter) else {
        panic!("the gateway is there");
    };
    assert!(saved.contains(&("proto-tcp".to_owned(), "yes".to_owned())));
}

#[test]
fn a_value_is_never_longer_than_what_can_be_stored() {
    let mut form = openconnect(&[]);
    keys(&mut form, &[KeyCode::Tab]);
    type_in(&mut form, &"x".repeat(vpn_options::MAX_VALUE + 5));
    let Outcome::Apply(saved) = form.handle_key(KeyCode::Enter) else {
        panic!("a long gateway is still a gateway");
    };
    let gateway = saved.iter().find(|(key, _)| key == "gateway").unwrap();
    assert_eq!(gateway.1.len(), vpn_options::MAX_VALUE);
}

#[test]
fn a_control_character_is_not_typed() {
    let mut form = openconnect(&[]);
    keys(&mut form, &[KeyCode::Tab]);
    type_in(&mut form, "a\u{7}b");
    assert_eq!(form.form.typed(1), "ab");
}

fn drawn(form: &Guided) -> String {
    use ratatui::{Terminal, backend::TestBackend};
    let mut terminal = Terminal::new(TestBackend::new(100, 30)).unwrap();
    terminal.draw(|f| form.draw(f, f.area())).unwrap();
    let buffer = terminal.backend().buffer();
    (0..30)
        .flat_map(|y| (0..100).map(move |x| (x, y)))
        .map(|(x, y)| buffer[(x, y)].symbol().to_string())
        .collect()
}

#[test]
fn the_rows_are_drawn_with_their_labels() {
    let screen = drawn(&openconnect(&[("gateway", "vpn.example")]));
    for wanted in [
        "Work",
        "Protocol",
        "Gateway",
        "vpn.example",
        "Cisco AnyConnect",
    ] {
        assert!(screen.contains(wanted), "{wanted}");
    }
}
