//! The form where the login of a network that uses 802.1X ("Enterprise") is typed:
//! the method, the inner method, who logs in and what the network is checked against.

use crossterm::event::KeyCode;
use sysdeck_core::eap::{Eap, Inner, Invalid, MAX_PATH, MAX_TEXT, Method, Password, validate};

/// What a key did to the form.
#[derive(Debug, PartialEq, Eq)]
pub enum LoginOutcome {
    /// Still on screen.
    Open,
    Cancelled,
    /// A login that passed the checks.
    Submit(Eap),
}

use LoginOutcome as Outcome;

/// `at` moved by one step (`delta` is 1 or -1) in a ring of `len` places.
fn around(at: usize, delta: isize, len: usize) -> usize {
    (at + len).saturating_add_signed(delta) % len
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Field {
    Method,
    Inner,
    Identity,
    Anonymous,
    Password,
    CaCertificate,
    Domain,
    ClientCertificate,
    PrivateKey,
    KeyPassword,
}

impl Field {
    /// Whether what is typed there is secret.
    pub(crate) fn is_secret(self) -> bool {
        matches!(self, Self::Password | Self::KeyPassword)
    }

    pub(crate) fn is_choice(self) -> bool {
        matches!(self, Self::Method | Self::Inner)
    }

    fn limit(self) -> usize {
        match self {
            Self::CaCertificate | Self::ClientCertificate | Self::PrivateKey => MAX_PATH,
            _ => MAX_TEXT,
        }
    }

    /// The field a refusal is about.
    fn of(invalid: Invalid) -> Self {
        match invalid {
            Invalid::Identity | Invalid::NoUser => Self::Identity,
            Invalid::Anonymous => Self::Anonymous,
            Invalid::Password => Self::Password,
            Invalid::Inner => Self::Inner,
            Invalid::CaPath => Self::CaCertificate,
            Invalid::Domain | Invalid::NoDomain => Self::Domain,
            Invalid::ClientCert => Self::ClientCertificate,
            Invalid::PrivateKey => Self::PrivateKey,
        }
    }
}

pub struct LoginForm {
    /// What is being logged in to, for the title.
    pub(crate) title: String,
    certificate_only: bool,
    pub(crate) method: Method,
    pub(crate) inner: Option<Inner>,
    pub(crate) identity: String,
    pub(crate) anonymous: String,
    password: String,
    pub(crate) ca_certificate: String,
    pub(crate) domain: String,
    pub(crate) client_certificate: String,
    pub(crate) private_key: String,
    key_password: String,
    pub(crate) focus: Field,
    pub(crate) refusal: Option<Invalid>,
}

impl LoginForm {
    /// `title` names what is being logged in to; `certificate_only` offers only the method
    /// that logs in with certificates.
    pub fn new(title: String, certificate_only: bool) -> Self {
        let method = Self::methods_for(certificate_only)[0];
        Self {
            title,
            certificate_only,
            method,
            inner: method.inner().first().copied(),
            identity: String::new(),
            anonymous: String::new(),
            password: String::new(),
            ca_certificate: String::new(),
            domain: String::new(),
            client_certificate: String::new(),
            private_key: String::new(),
            key_password: String::new(),
            focus: Field::Identity,
            refusal: None,
        }
    }

    /// The methods that can be chosen: with `certificate_only` (the 192-bit suite of WPA3)
    /// only the one that logs in with certificates.
    fn methods_for(certificate_only: bool) -> &'static [Method] {
        if certificate_only {
            &[Method::Tls]
        } else {
            &Method::ALL
        }
    }

    /// How many characters of a secret field were typed; the secret itself is never shown.
    pub(crate) fn secret_len(&self, field: Field) -> usize {
        self.text_of(field).chars().count()
    }

    /// The rows on screen, which depend on the method.
    pub(crate) fn fields(&self) -> Vec<Field> {
        let mut fields = vec![Field::Method];
        if self.method.has_phase2() {
            fields.push(Field::Inner);
        }
        fields.push(Field::Identity);
        if self.method.has_phase2() {
            fields.push(Field::Anonymous);
        }
        if self.method.needs_password() {
            fields.push(Field::Password);
        }
        fields.extend([Field::CaCertificate, Field::Domain]);
        if self.method == Method::Tls {
            fields.extend([
                Field::ClientCertificate,
                Field::PrivateKey,
                Field::KeyPassword,
            ]);
        }
        fields
    }

    pub(crate) fn text_of(&self, field: Field) -> &str {
        match field {
            Field::Identity => &self.identity,
            Field::Anonymous => &self.anonymous,
            Field::Password => &self.password,
            Field::CaCertificate => &self.ca_certificate,
            Field::Domain => &self.domain,
            Field::ClientCertificate => &self.client_certificate,
            Field::PrivateKey => &self.private_key,
            Field::KeyPassword => &self.key_password,
            Field::Method | Field::Inner => "",
        }
    }

    fn text_mut(&mut self, field: Field) -> Option<&mut String> {
        Some(match field {
            Field::Identity => &mut self.identity,
            Field::Anonymous => &mut self.anonymous,
            Field::Password => &mut self.password,
            Field::CaCertificate => &mut self.ca_certificate,
            Field::Domain => &mut self.domain,
            Field::ClientCertificate => &mut self.client_certificate,
            Field::PrivateKey => &mut self.private_key,
            Field::KeyPassword => &mut self.key_password,
            Field::Method | Field::Inner => return None,
        })
    }

    /// Draws the form, in a box in the middle of `area`.
    pub fn draw(&self, frame: &mut ratatui::Frame, area: ratatui::layout::Rect) {
        crate::login_form_draw::draw(self, frame, area);
    }

    pub fn handle_key(&mut self, code: KeyCode) -> Outcome {
        self.refusal = None;
        match code {
            KeyCode::Enter => return self.submit(),
            KeyCode::Esc => return Outcome::Cancelled,
            KeyCode::Tab | KeyCode::Down => self.move_focus(1),
            KeyCode::BackTab | KeyCode::Up => self.move_focus(-1),
            KeyCode::Right => self.choose(1),
            KeyCode::Left => self.choose(-1),
            KeyCode::Char(' ') if self.focus.is_choice() => self.choose(1),
            KeyCode::Char(c) => self.type_char(c),
            KeyCode::Backspace => {
                let focus = self.focus;
                if let Some(text) = self.text_mut(focus) {
                    text.pop();
                }
            }
            _ => {}
        }
        Outcome::Open
    }

    fn move_focus(&mut self, delta: isize) {
        let fields = self.fields();
        let at = fields.iter().position(|f| *f == self.focus).unwrap_or(0);
        self.focus = fields[around(at, delta, fields.len())];
    }

    fn choose(&mut self, delta: isize) {
        match self.focus {
            Field::Method => {
                let methods = Self::methods_for(self.certificate_only);
                let at = methods.iter().position(|m| *m == self.method).unwrap_or(0);
                self.method = methods[around(at, delta, methods.len())];
                self.inner = self.method.inner().first().copied();
            }
            Field::Inner => {
                let inner = self.method.inner();
                let at = inner
                    .iter()
                    .position(|i| Some(*i) == self.inner)
                    .unwrap_or(0);
                self.inner = inner.get(around(at, delta, inner.len())).copied();
            }
            _ => {}
        }
    }

    fn type_char(&mut self, c: char) {
        let focus = self.focus;
        if c.is_control() {
            return;
        }
        if let Some(text) = self.text_mut(focus)
            && text.chars().count() < focus.limit()
        {
            text.push(c);
        }
    }

    fn submit(&mut self) -> Outcome {
        let mut login = Eap::new(self.method);
        login.inner = self.inner;
        login.identity.clone_from(&self.identity);
        login.anonymous_identity.clone_from(&self.anonymous);
        login.password = Password::new(&self.password);
        login.ca_certificate.clone_from(&self.ca_certificate);
        login.domain_suffix.clone_from(&self.domain);
        if self.method == Method::Tls {
            login
                .client_certificate
                .clone_from(&self.client_certificate);
            login.private_key.clone_from(&self.private_key);
            login.key_password = Password::new(&self.key_password);
        }
        if let Err(invalid) = validate(&login) {
            self.refusal = Some(invalid);
            self.focus = Field::of(invalid);
            return Outcome::Open;
        }
        // What was typed is not kept once it has been sent.
        self.password.clear();
        self.key_password.clear();
        Outcome::Submit(login)
    }
}

#[cfg(test)]
mod tests;
