//! Asking PAM whether the password is the user's. This runs as the user: `pam_unix` checks it
//! through its own small privileged helper.

use sysdeck_pam::{Conversation, Reply, Secret, Service, Style, UserName};

/// Answers the one question a password is for.
struct Password(Option<Secret>);

impl Conversation for Password {
    fn ask(&mut self, style: Style, _text: &[u8]) -> Reply {
        match style {
            Style::Hidden => self.0.take().map_or(Reply::Cancel, Reply::Answer),
            // A code to be typed in the clear cannot be asked for here.
            Style::Visible => Reply::Cancel,
            Style::Info | Style::Error => Reply::Nothing,
        }
    }
}

/// True only if PAM accepts. Everything else, an error included, keeps the screen locked.
pub fn accepts(service: &Service, user: &UserName, password: Secret) -> bool {
    let conversation = Box::new(Password(Some(password)));
    sysdeck_pam::start(service, user, conversation)
        .and_then(|login| login.authenticate())
        .is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn secret() -> Secret {
        Secret::from_bytes(b"typed").unwrap()
    }

    #[test]
    fn a_service_nobody_wrote_accepts_no_password() {
        let service = Service::new("sysdeck-lock-nobody-has-this").unwrap();
        let user = UserName::new("nobody").unwrap();
        assert!(!accepts(&service, &user, secret()));
    }

    #[test]
    fn the_password_answers_one_hidden_question_and_nothing_else() {
        let mut password = Password(Some(secret()));
        assert!(matches!(password.ask(Style::Info, b""), Reply::Nothing));
        assert!(matches!(password.ask(Style::Error, b""), Reply::Nothing));
        assert!(matches!(password.ask(Style::Visible, b""), Reply::Cancel));
        let Reply::Answer(answer) = password.ask(Style::Hidden, b"") else {
            panic!("no answer");
        };
        assert_eq!(answer.as_bytes(), b"typed");
        assert!(matches!(password.ask(Style::Hidden, b""), Reply::Cancel));
    }
}
