use super::*;

#[test]
fn a_connected_output_says_its_mode() {
    let line = output_line("HDMI-A-1", "connected", Some((3840, 2160, 60)), true);
    assert_eq!(line, "* HDMI-A-1     connected     3840x2160 at 60 Hz");
}

#[test]
fn an_output_with_nothing_plugged_in_has_no_mode_and_no_mark() {
    let line = output_line("eDP-1", "disconnected", None, false);
    assert!(line.starts_with("  eDP-1"));
    assert!(line.contains("disconnected"));
    assert!(!line.contains(" at "));
}

#[test]
fn the_cpu_line_gives_the_total_and_each_part() {
    let line = cpu_line(Some(Share {
        user: 0.95,
        system: 6.84,
    }));
    assert_eq!(
        line,
        "cpu          7.79 % of one core (user 0.95 %, system 6.84 %)"
    );
}

#[test]
fn an_unknown_cpu_is_said() {
    assert_eq!(cpu_line(None), "cpu          unknown");
}

#[test]
fn a_key_is_said_with_its_code_its_state_and_its_time() {
    use crate::keys::Key;
    let key = |pressed| Key {
        code: 30,
        pressed,
        time: 1234,
    };
    assert_eq!(
        key_line(Outcome::Forward(key(true))),
        "key          30 pressed at 1234 ms"
    );
    assert_eq!(
        key_line(Outcome::Forward(key(false))),
        "key          30 released at 1234 ms"
    );
}

#[test]
fn a_request_for_a_console_and_the_end_of_one_are_said_apart_from_the_keys() {
    assert_eq!(key_line(Outcome::Switch(3)), "console      3 asked for");
    assert!(key_line(Outcome::Dropped).starts_with("dropped"));
}
