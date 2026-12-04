//! A command handed over by another panel.

use crossterm::event::{KeyCode, KeyModifiers};
use sysdeck_panel::PanelView;

use super::tests::{opened, output_of, press};
use crate::pump::Kind;

#[test]
fn a_command_is_written_in_a_new_tab_once_the_shell_has_spoken_and_never_run() {
    let (mut terminal, record) = opened();
    assert_eq!(terminal.type_command("sudo pacman -Syu").unwrap().len(), 2);
    assert_eq!(terminal.workspace.tab_count(), 2);
    let tick = |last| Kind::Tick { last };
    output_of(&mut terminal, 2, 1, tick(false));
    output_of(&mut terminal, 2, 1, Kind::Output(b"greeting".to_vec()));
    output_of(&mut terminal, 2, 1, tick(false));
    assert!(record.lock().unwrap().written.is_empty(), "still starting");
    output_of(&mut terminal, 2, 1, tick(true));
    assert_eq!(record.lock().unwrap().written, b"sudo pacman -Syu");
    for bad in ["rm x\n", "a\rb", "a\x1b[A"] {
        assert!(terminal.type_command(bad).is_none(), "{bad:?}");
    }
    assert_eq!(terminal.workspace.tab_count(), 2);
}

#[test]
fn whoever_types_first_takes_over_and_a_silent_program_gets_nothing() {
    for typed in [true, false] {
        let (mut terminal, record) = opened();
        assert!(terminal.type_command("sudo pacman -Syu").is_some());
        if typed {
            output_of(&mut terminal, 2, 1, Kind::Output(b"$ ".to_vec()));
            press(&mut terminal, KeyCode::Char('x'), KeyModifiers::NONE);
        }
        output_of(&mut terminal, 2, 1, Kind::Tick { last: true });
        let expected: &[u8] = if typed { b"x" } else { b"" };
        assert_eq!(record.lock().unwrap().written, expected);
    }
}
