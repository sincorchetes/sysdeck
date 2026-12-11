use sysdeck_auth::prompt::{Key, Prompt};
use sysdeck_auth::{Ask, Challenge};
use sysdeck_look::{MOCHA, Rgb};
use tokio::sync::oneshot;

use super::*;

// The language is global: these tests read English, the one nothing else changes.
fn asking(echo: bool, typed: &str, message: &str) -> Prompt {
    let mut prompt = Prompt::default();
    prompt.apply(Ask::Begin(Challenge {
        action_id: "org.example.act".into(),
        message: message.into(),
        user: "alice".into(),
    }));
    let (reply, _answer) = oneshot::channel();
    prompt.apply(Ask::Prompt {
        text: "Password: ".into(),
        echo,
        reply,
    });
    for c in typed.chars() {
        prompt.handle_key(Key::Char(c));
    }
    prompt
}

fn texts(prompt: &Prompt) -> Vec<String> {
    let lines = words(prompt.request().unwrap());
    lines.into_iter().map(|(text, _)| text).collect()
}

#[test]
fn it_says_what_is_wanted_and_by_whom_without_showing_the_password() {
    let said = texts(&asking(false, "secret", "Needed to do it"));
    assert_eq!(
        said,
        [
            "Authentication required",
            "Needed to do it",
            "Authenticating as alice",
            "",
            "Password: ••••••▏",
            "",
            "Enter: accept · Esc: cancel",
        ]
    );
}

#[test]
fn what_may_be_seen_is_and_a_long_password_has_no_telling_length() {
    assert!(texts(&asking(true, "bob", "m")).contains(&"Password: bob▏".to_owned()));
    let long = texts(&asking(false, &"x".repeat(100), "m"));
    let line = format!("Password: {}▏", "•".repeat(MARKS));
    assert!(long.contains(&line));
}

#[test]
fn with_no_message_the_action_is_named_and_what_is_outside_is_cleaned() {
    assert_eq!(texts(&asking(false, "", ""))[1], "org.example.act");
    let cleaned = texts(&asking(
        false,
        "",
        &format!("a\u{1b}\nb{}", "c".repeat(999)),
    ));
    assert!(cleaned[1].starts_with("abc"));
    assert_eq!(cleaned[1].chars().count(), LONGEST);
}

#[test]
fn trouble_is_told_in_its_color() {
    let mut prompt = asking(false, "", "m");
    prompt.apply(Ask::Failed { attempts_left: 2 });
    prompt.apply(Ask::Notice {
        text: "caps lock".into(),
        error: false,
    });
    prompt.apply(Ask::Notice {
        text: "locked".into(),
        error: true,
    });
    let lines = words(prompt.request().unwrap());
    let role = |text: &str| lines.iter().find(|(t, _)| t == text).map(|(_, r)| *r);
    assert_eq!(role("caps lock"), Some(Role::Quiet));
    assert_eq!(role("locked"), Some(Role::Wrong));
    assert_eq!(role("Wrong password. Attempts left: 2"), Some(Role::Wrong));
}

#[test]
fn waiting_is_said_when_nothing_is_asked() {
    let mut prompt = Prompt::default();
    prompt.apply(Ask::Begin(Challenge {
        action_id: "a".into(),
        message: "m".into(),
        user: "u".into(),
    }));
    assert!(texts(&prompt).contains(&"Waiting for the system…".to_owned()));
}

#[test]
fn the_box_is_as_tall_as_its_lines_and_framed_in_the_accent() {
    let mut writer = Writer::monospace();
    let prompt = asking(false, "ab", "short");
    let mut sheet = Sheet::new(&mut writer, prompt.request().unwrap());
    let height = sheet.height();
    // The box less its border and padding at each side.
    assert_eq!(TEXT_WIDTH, 436);
    // Title 19, what 21, user 17, gap 8, typed 21, gap 8, help 17, and 40 around.
    assert_eq!(height, 139);

    let mut pixels = vec![0u8; (WIDTH * height * 4) as usize];
    sheet.draw(&mut writer, (&mut pixels, 1), MOCHA);
    let at = |x: u32, y: u32| {
        let start = ((y * WIDTH + x) * 4) as usize;
        pixels[start..start + 3].to_vec()
    };
    let bytes = |Rgb(red, green, blue): Rgb| vec![blue, green, red];
    assert_eq!(at(0, 0), bytes(MOCHA.base), "square");
    assert_eq!(at(400, 9), bytes(MOCHA.accent));
    assert_eq!(at(400, 15), bytes(MOCHA.base));
    // The words start at the padding, from the first line to the last, and stay inside.
    let ink = |x: u32, y: u32| at(x, y) != bytes(MOCHA.base);
    let rows = |from, to| (from..to).any(|y| (20..300).any(|x| ink(x, y)));
    assert!(
        (2..18).any(|y| (20..300).any(|x| at(x, y) != bytes(MOCHA.base))),
        "title"
    );
    assert!(rows(25, 46), "what");
    assert!(rows(100, 117), "help");
    let first = (12..300).find(|&x| (25..height - 10).any(|y| ink(x, y)));
    assert!(first.is_some_and(|x| (22..=26).contains(&x)), "{first:?}");

    let longer = asking(false, "", &"words ".repeat(60));
    let mut sheet = Sheet::new(&mut writer, longer.request().unwrap());
    let tall = sheet.height();
    assert!(tall > height, "{tall} {height}");
    let mut pixels = vec![0u8; (WIDTH * tall * 4) as usize];
    sheet.draw(&mut writer, (&mut pixels, 1), MOCHA);
    let surface = bytes(MOCHA.base);
    let at = |x: u32, y: u32| {
        let start = ((y * WIDTH + x) * 4) as usize;
        pixels[start..start + 3].to_vec()
    };
    // Wrapped to the box: nothing in the padding at the right, and words reach near it.
    let column = |x| (25..tall - 10).any(|y| at(x, y) != surface);
    assert!((WIDTH - 21..WIDTH - 9).all(|x| !column(x)));
    assert!((WIDTH - 90..WIDTH - 21).any(column));
}
