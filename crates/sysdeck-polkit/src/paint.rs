//! The words of the window: the same as in the dashboard. How they are drawn is in
//! `sysdeck-overlay`.

use rust_i18n::t;
use sysdeck_auth::prompt::Request;
use sysdeck_overlay::Role;

const MASK: char = '•';
const CURSOR: char = '▏';
/// The most of what is typed that is drawn: how long a long password is stays untold.
const MARKS: usize = 32;
/// What polkit and PAM say is cut here.
const LONGEST: usize = 300;

/// The lines of a request, from the top.
pub fn words(request: &Request) -> Vec<(String, Role)> {
    let challenge = &request.challenge;
    let what = match challenge.message.as_str() {
        "" => &challenge.action_id,
        message => message,
    };
    let mut lines = vec![
        (t!("auth.title").into_owned(), Role::Title),
        (clean(what), Role::What),
        (
            t!("auth.as_user", user = clean(&challenge.user)).into_owned(),
            Role::Quiet,
        ),
        (String::new(), Role::Gap),
    ];
    for notice in &request.notices {
        let role = if notice.error {
            Role::Wrong
        } else {
            Role::Quiet
        };
        lines.push((clean(&notice.text), role));
    }
    if let Some(count) = request.attempts_left {
        lines.push((
            t!("auth.attempts_left", count = count).into_owned(),
            Role::Wrong,
        ));
    }
    lines.push(match &request.question {
        Some(question) => {
            let typed = if question.echo {
                clean(&request.typed)
            } else {
                MASK.to_string()
                    .repeat(request.typed.chars().count().min(MARKS))
            };
            (
                format!("{}{typed}{CURSOR}", clean(&question.text)),
                Role::Typed,
            )
        }
        None => (t!("auth.waiting").into_owned(), Role::Quiet),
    });
    lines.push((String::new(), Role::Gap));
    lines.push((t!("auth.help").into_owned(), Role::Quiet));
    lines
}

/// What comes from outside has no control characters and an end.
fn clean(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_control())
        .take(LONGEST)
        .collect()
}

#[cfg(test)]
mod tests;
