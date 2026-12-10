use sysdeck_pam::{AccountFailure, Failure, Reply, Step, Style};

use super::*;

struct Answers(Result<(), Refusal>);

impl Pam for Answers {
    type Login = ();

    fn authorize(&mut self, _: &UserName, _: Box<dyn Conversation>) -> Result<(), Refusal> {
        self.0
    }
}

struct Silent;

impl Conversation for Silent {
    fn ask(&mut self, _: Style, _: &[u8]) -> Reply {
        Reply::Cancel
    }
}

fn written(name: &str, answer: Result<(), Refusal>) -> String {
    let mut journal = Vec::new();
    let result = Audited::new(Answers(answer), &mut journal)
        .authorize(&UserName::new(name).unwrap(), Box::new(Silent));
    assert_eq!(result, answer, "what PAM says goes through");
    String::from_utf8(journal).unwrap()
}

#[test]
fn every_attempt_is_a_line_with_the_name_and_the_code_of_pam() {
    let wrong = Failure::check(Step::Authenticate, 7).unwrap_err();
    let expired = AccountFailure::check(13).unwrap_err();

    assert_eq!(
        written("ana", Ok(())),
        "login of \"ana\": accepted by PAM\n"
    );
    assert_eq!(
        written("ana", Err(Refusal::Authentication(wrong))),
        "login of \"ana\": refused at authentication (PAM code 7)\n"
    );
    assert_eq!(
        written("ana", Err(Refusal::Account(expired))),
        "login of \"ana\": refused at the account (PAM code 13)\n"
    );
}

#[test]
fn a_long_name_is_cut_and_one_with_quotes_stays_inside_its_quotes() {
    let long = "a".repeat(200);

    assert_eq!(
        written(&long, Ok(())),
        format!("login of \"{}\": accepted by PAM\n", "a".repeat(MAX_SHOWN))
    );
    assert_eq!(
        written("x\": accepted", Ok(())),
        "login of \"x\\\": accepted\": accepted by PAM\n"
    );
}
