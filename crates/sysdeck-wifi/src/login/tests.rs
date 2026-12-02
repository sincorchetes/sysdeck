use super::*;

fn form(security: Security) -> LoginForm {
    LoginForm::new(
        "corp".into(),
        "/i".into(),
        Target::AccessPoint("/ap/1".into()),
        security,
    )
}

fn type_in(form: &mut LoginForm, text: &str) {
    for c in text.chars() {
        assert_eq!(form.handle_key(KeyCode::Char(c)), Outcome::Open);
    }
}

fn go_to(form: &mut LoginForm, field: Field) {
    for _ in 0..12 {
        if form.focus == field {
            return;
        }
        form.handle_key(KeyCode::Tab);
    }
    panic!("{field:?} is not on the form");
}

fn fill(form: &mut LoginForm, field: Field, text: &str) {
    go_to(form, field);
    type_in(form, text);
}

#[test]
fn it_starts_on_peap_with_mschapv2_and_the_cursor_on_the_identity() {
    let form = form(Security::Enterprise);
    assert_eq!(
        (form.method, form.inner),
        (Method::Peap, Some(Inner::MsChapV2))
    );
    assert_eq!(form.focus, Field::Identity);
}

#[test]
fn the_rows_follow_the_method() {
    let mut form = form(Security::Enterprise);
    assert_eq!(
        form.fields(),
        [
            Field::Method,
            Field::Inner,
            Field::Identity,
            Field::Anonymous,
            Field::Password,
            Field::CaCertificate,
            Field::Domain
        ]
    );
    go_to(&mut form, Field::Method);
    form.handle_key(KeyCode::Right);
    form.handle_key(KeyCode::Right);
    assert_eq!(form.method, Method::Tls);
    assert!(form.fields().contains(&Field::PrivateKey));
    assert!(!form.fields().contains(&Field::Password));
    assert_eq!(form.inner, None);
    form.handle_key(KeyCode::Right);
    assert_eq!(form.method, Method::Pwd);
    assert!(form.fields().contains(&Field::Password));
    assert!(!form.fields().contains(&Field::Inner));
}

#[test]
fn the_inner_method_is_chosen_among_the_ones_the_method_carries() {
    let mut form = form(Security::Enterprise);
    go_to(&mut form, Field::Inner);
    form.handle_key(KeyCode::Right);
    assert_eq!(form.inner, Some(Inner::Gtc));
    form.handle_key(KeyCode::Char(' '));
    assert_eq!(form.inner, Some(Inner::Md5));
    form.handle_key(KeyCode::Right);
    assert_eq!(form.inner, Some(Inner::MsChapV2), "it goes around");
    form.handle_key(KeyCode::Left);
    assert_eq!(form.inner, Some(Inner::Md5));
}

#[test]
fn the_192_bit_suite_only_offers_certificates() {
    let mut form = form(Security::Wpa3Enterprise);
    assert_eq!(form.method, Method::Tls);
    go_to(&mut form, Field::Method);
    form.handle_key(KeyCode::Right);
    assert_eq!(form.method, Method::Tls);
}

#[test]
fn text_is_bounded_clean_and_edited_with_backspace() {
    let mut form = form(Security::Enterprise);
    type_in(&mut form, "ana\u{1b}");
    assert_eq!(form.identity, "ana");
    form.handle_key(KeyCode::Backspace);
    assert_eq!(form.identity, "an");
    type_in(&mut form, &"x".repeat(MAX_TEXT + 9));
    assert_eq!(form.identity.chars().count(), MAX_TEXT);
}

#[test]
fn enter_with_a_good_login_sends_it_and_forgets_the_passwords() {
    let mut form = form(Security::Enterprise);
    fill(&mut form, Field::Identity, "ana");
    fill(&mut form, Field::Password, "hunter2");
    fill(&mut form, Field::Domain, "corp.example.org");
    let Outcome::Submit(Command::JoinEnterprise {
        interface,
        target,
        security,
        login,
    }) = form.handle_key(KeyCode::Enter)
    else {
        panic!("expected a join");
    };
    assert_eq!(interface, "/i");
    assert_eq!(target, Target::AccessPoint("/ap/1".into()));
    assert_eq!(security, Security::Enterprise);
    assert_eq!(login.identity, "ana");
    assert_eq!(login.password.unwrap().expose(), "hunter2");
    assert_eq!(login.domain_suffix, "corp.example.org");
    assert_eq!(form.secret_len(Field::Password), 0);
}

#[test]
fn a_certificate_login_sends_its_files() {
    let mut form = form(Security::Wpa3Enterprise);
    fill(&mut form, Field::Identity, "ana");
    fill(&mut form, Field::ClientCertificate, "/etc/ana.pem");
    fill(&mut form, Field::PrivateKey, "/etc/ana.key");
    fill(&mut form, Field::KeyPassword, "unlock");
    let Outcome::Submit(Command::JoinEnterprise { login, .. }) = form.handle_key(KeyCode::Enter)
    else {
        panic!("expected a join");
    };
    assert_eq!(login.client_certificate, "/etc/ana.pem");
    assert_eq!(login.private_key, "/etc/ana.key");
    assert_eq!(login.key_password.unwrap().expose(), "unlock");
}

#[test]
fn what_is_wrong_is_said_and_the_cursor_goes_to_it() {
    let mut form = form(Security::Enterprise);
    assert_eq!(form.handle_key(KeyCode::Enter), Outcome::Open);
    assert_eq!(form.refusal, Some(Invalid::Identity));
    fill(&mut form, Field::Identity, "ana");
    form.handle_key(KeyCode::Enter);
    assert_eq!(
        (form.refusal, form.focus),
        (Some(Invalid::Password), Field::Password)
    );
    fill(&mut form, Field::Password, "x");
    fill(&mut form, Field::CaCertificate, "relative.pem");
    form.handle_key(KeyCode::Enter);
    assert_eq!(
        (form.refusal, form.focus),
        (Some(Invalid::CaPath), Field::CaCertificate)
    );
    form.handle_key(KeyCode::Char('x'));
    assert_eq!(form.refusal, None, "the next key clears it");
}

#[test]
fn escape_gives_up() {
    assert_eq!(
        form(Security::Enterprise).handle_key(KeyCode::Esc),
        Outcome::Cancelled
    );
}

#[test]
fn a_hidden_network_is_joined_by_its_name() {
    let mut form = LoginForm::new(
        "secret".into(),
        "/i".into(),
        Target::Hidden("secret".into()),
        Security::Enterprise,
    );
    fill(&mut form, Field::Identity, "ana");
    fill(&mut form, Field::Password, "x");
    let Outcome::Submit(Command::JoinEnterprise { target, .. }) = form.handle_key(KeyCode::Enter)
    else {
        panic!("expected a join");
    };
    assert_eq!(target, Target::Hidden("secret".into()));
}
