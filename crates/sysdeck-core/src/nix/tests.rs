use super::*;

#[test]
fn a_string_is_escaped_the_way_nix_reads_it() {
    assert_eq!(string("plain"), "\"plain\"");
    assert_eq!(string("a\"b\\c"), r#""a\"b\\c""#);
    assert_eq!(string("${evil}"), r#""\${evil}""#);
    assert_eq!(string("$notinterpolation"), "\"$notinterpolation\"");
    assert_eq!(string("a\nb\tc\rd"), r#""a\nb\tc\rd""#);
    assert_eq!(string("a\x1b[31mb\0"), "\"a?[31mb?\"");
}

#[test]
fn what_is_written_can_never_close_the_string_or_start_an_expression() {
    for hostile in [
        "\";rm",
        "\\\"",
        "${builtins.exec}",
        "''${x}''",
        "a${",
        "$${x}",
    ] {
        let text = string(hostile);
        let inner = &text[1..text.len() - 1];
        let mut escaped = false;
        for (at, c) in inner.char_indices() {
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else {
                assert_ne!(c, '"', "{hostile}: {text}");
                assert!(
                    !(c == '$' && inner[at + 1..].starts_with('{')),
                    "{hostile}: {text}"
                );
            }
        }
    }
}

#[test]
fn settings_are_lines_with_their_values() {
    let mut config = Config::default();
    config.comment("From this machine");
    assert!(config.set("networking.hostName", Value::Text("box".into())));
    assert!(config.set("services.timesyncd.enable", Value::Bool(true)));
    assert!(config.set("x.y", Value::Int(-3)));
    assert!(config.set(
        "z",
        Value::List(vec![Value::Text("a".into()), Value::Bool(false)])
    ));
    assert_eq!(
        config.render(),
        "# From this machine\n\
         networking.hostName = \"box\";\n\
         services.timesyncd.enable = true;\n\
         x.y = -3;\n\
         z = [ \"a\" false ];\n"
    );
}

#[test]
fn a_path_that_is_not_plain_names_is_refused_and_nothing_is_written() {
    let mut config = Config::default();
    for bad in ["", "a..b", "a.b c", "a = 1; b", "1a", "a.\"b\"", "a;"] {
        assert!(!config.set(bad, Value::Bool(true)), "{bad:?}");
    }
    assert!(config.is_empty());
}

#[test]
fn a_comment_cannot_carry_a_second_line() {
    let mut config = Config::default();
    config.comment("one\nnetworking.hostName = \"x\";");
    assert_eq!(config.render().lines().count(), 1);
    assert!(config.is_empty(), "a comment alone is nothing to show");
}

#[test]
fn a_set_is_written_with_quoted_names_where_they_are_not_plain() {
    let value = Value::Attrs(vec![
        ("node.name".into(), Value::Text("alsa_output.x".into())),
        ("plain".into(), Value::Bool(true)),
        ("a\"b".into(), Value::Int(1)),
    ]);
    let mut config = Config::default();
    assert!(config.set("x", value));
    assert_eq!(
        config.render(),
        "x = { \"node.name\" = \"alsa_output.x\"; plain = true; \"a\\\"b\" = 1; };\n"
    );
}

#[test]
fn a_path_with_dots_in_its_parts_is_quoted_part_by_part() {
    let mut config = Config::default();
    assert!(config.set_in(
        &["services", "pipewire", "monitor.alsa.rules"],
        Value::List(vec![])
    ));
    assert!(!config.set_in(&[], Value::Bool(true)));
    assert_eq!(
        config.render(),
        "services.pipewire.\"monitor.alsa.rules\" = [  ];\n"
    );
}

#[test]
fn a_hostile_part_or_name_stays_inside_its_quotes() {
    let mut config = Config::default();
    config.set_in(
        &["a", "x\" = 1; evil = \"y"],
        Value::Attrs(vec![("${n}".into(), Value::Bool(true))]),
    );
    let text = config.render();
    assert!(text.contains(r#""x\" = 1; evil = \"y""#), "{text}");
    assert!(text.contains(r#""\${n}""#), "{text}");
}
