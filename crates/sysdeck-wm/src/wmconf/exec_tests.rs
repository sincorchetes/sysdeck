#![allow(clippy::unwrap_used)]

use super::*;

fn conf(text: &str) -> WmConf {
    WmConf::parse(text).unwrap()
}

#[test]
fn the_programs_of_the_start_are_kept_in_the_order_of_the_file_with_their_arguments() {
    let file = conf(
        "exec notify-tool\n# a comment\nexec foot --title \"my term\"\nexec sh -c 'echo hi'\n",
    );
    assert_eq!(
        file.startup(),
        [
            vec!["notify-tool".to_owned()],
            ["foot", "--title", "my term"].map(str::to_owned).to_vec(),
            ["sh", "-c", "'echo", "hi'"].map(str::to_owned).to_vec(),
        ],
        "single quotes are not quotes: only double ones are"
    );
}

#[test]
fn nothing_is_expanded_and_the_program_is_the_first_word() {
    let file = conf("exec ~/bin/tool $HOME *.txt\n");
    assert_eq!(
        file.startup(),
        [["~/bin/tool", "$HOME", "*.txt"].map(str::to_owned).to_vec()]
    );
}

#[test]
fn exec_without_a_program_or_past_the_limit_is_a_mistake() {
    let found = |text: &str| WmConf::parse(text).unwrap_err().remove(0);
    assert!(found("exec\n").what.contains("needs a program"));
    let many: String = (0..=MOST_STARTUP).map(|n| format!("exec p{n}\n")).collect();
    let problem = found(&many);
    assert_eq!(problem.line, MOST_STARTUP + 1);
    assert!(problem.what.contains("more than"));
    let fits: String = (0..MOST_STARTUP).map(|n| format!("exec p{n}\n")).collect();
    assert_eq!(conf(&fits).startup().len(), MOST_STARTUP);
}

#[test]
fn a_binding_that_starts_a_program_is_not_a_program_of_the_start() {
    let file = conf("bind mod+Return exec foot\nexec notify-tool\n");
    assert_eq!(file.startup(), [vec!["notify-tool".to_owned()]]);
    assert_eq!(file.command(0).unwrap(), ["foot".to_owned()]);
}

#[test]
fn a_file_with_a_mistake_starts_nothing() {
    assert!(WmConf::parse("exec notify-tool\nexec \"unclosed\n").is_err());
}

#[test]
fn the_clipboard_box_is_an_action_of_its_own_and_takes_nothing_more() {
    use sysdeck_compositor::input::keyboard::{Keysym, ModifiersState};

    let alt = ModifiersState {
        alt: true,
        ..ModifiersState::default()
    };
    let found = conf("bind mod+x clipboard").find(&alt, false, Keysym::x);
    assert_eq!(found, Found::Bound(Action::Clipboard));
    assert!(WmConf::parse("bind mod+x clipboard now").is_err());
}
