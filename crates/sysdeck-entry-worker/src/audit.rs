//! What the worker writes to the journal (its standard error): who tried and how PAM answered,
//! with the code that the greeter is never told. **Never an answer**: this sees only the name.

use std::io::Write;

use sysdeck_pam::{Conversation, UserName};

use crate::{Pam, Refusal};

/// The most characters of a name written down: it is whatever was typed.
const MAX_SHOWN: usize = 64;

/// Writes one line. A journal that cannot be written to must not stop a login.
pub fn note(journal: &mut impl Write, line: &str) {
    let _ = writeln!(journal, "{line}");
}

/// A PAM whose every attempt is written down.
pub struct Audited<P, W> {
    pam: P,
    journal: W,
}

impl<P, W> Audited<P, W> {
    pub fn new(pam: P, journal: W) -> Self {
        Self { pam, journal }
    }
}

impl<P: Pam, W: Write> Pam for Audited<P, W> {
    type Login = P::Login;

    fn authorize(
        &mut self,
        user: &UserName,
        conversation: Box<dyn Conversation>,
    ) -> Result<Self::Login, Refusal> {
        let result = self.pam.authorize(user, conversation);
        let outcome = match &result {
            Ok(_) => "accepted by PAM".to_owned(),
            Err(Refusal::Authentication(failure)) => {
                format!("refused at authentication (PAM code {})", failure.code())
            }
            Err(Refusal::Account(failure)) => {
                format!("refused at the account (PAM code {})", failure.code())
            }
        };
        // Quoted and cut: a name cannot pass for another line or fill the journal.
        let name: String = user.as_str().chars().take(MAX_SHOWN).collect();
        note(&mut self.journal, &format!("login of {name:?}: {outcome}"));
        result
    }
}

#[cfg(test)]
mod tests;
