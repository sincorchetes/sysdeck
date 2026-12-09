//! What this crate declares against the real header of Linux-PAM.
//!
//! A wrong declaration is the one mistake no compiler sees: a field in the wrong place, or a value
//! that is not the one in `_pam_types.h`, would not fail to build, it would fail in a login. So
//! the test builds a few lines of C with `cc` against the header that is installed, which print
//! the size and the offsets of the three structs and the value of every constant this crate
//! uses, and compares them with ours. The program is made from the table below, so each name
//! is in one list and cannot be on one side only.

use std::{
    collections::BTreeMap,
    fmt::Write,
    mem::{offset_of, size_of},
    process::Command,
};

use crate::{
    MAX_SECRET,
    converse::{PamConv, PamMessage, PamResponse},
    failure::tests::KNOWN,
    ffi::{
        MAX_MSG_SIZE, MAX_NUM_MSG, PAM_ABORT, PAM_ACCT_EXPIRED, PAM_AUTH_ERR, PAM_BUF_ERR,
        PAM_CONV_ERR, PAM_DELETE_CRED, PAM_DISALLOW_NULL_AUTHTOK, PAM_ERROR_MSG,
        PAM_ESTABLISH_CRED, PAM_MAXTRIES, PAM_NEW_AUTHTOK_REQD, PAM_PERM_DENIED,
        PAM_PROMPT_ECHO_OFF, PAM_PROMPT_ECHO_ON, PAM_REINITIALIZE_CRED, PAM_SILENT, PAM_SUCCESS,
        PAM_SYSTEM_ERR, PAM_TEXT_INFO, PAM_TTY, PAM_USER, PAM_USER_UNKNOWN,
    },
    testing::Scratch,
};

fn number(value: usize) -> i64 {
    i64::try_from(value).unwrap()
}

/// Each C expression and the value this crate has for it.
fn ours() -> BTreeMap<String, i64> {
    let mut table = BTreeMap::new();
    let mut put = |expression: String, value: i64| {
        let before = table.insert(expression.clone(), value);
        assert!(
            before.is_none_or(|old| old == value),
            "{expression} is given two different values"
        );
    };

    let constants = [
        ("PAM_SUCCESS", PAM_SUCCESS),
        ("PAM_BUF_ERR", PAM_BUF_ERR),
        ("PAM_SYSTEM_ERR", PAM_SYSTEM_ERR),
        ("PAM_PERM_DENIED", PAM_PERM_DENIED),
        ("PAM_AUTH_ERR", PAM_AUTH_ERR),
        ("PAM_USER_UNKNOWN", PAM_USER_UNKNOWN),
        ("PAM_MAXTRIES", PAM_MAXTRIES),
        ("PAM_NEW_AUTHTOK_REQD", PAM_NEW_AUTHTOK_REQD),
        ("PAM_ACCT_EXPIRED", PAM_ACCT_EXPIRED),
        ("PAM_CONV_ERR", PAM_CONV_ERR),
        ("PAM_ABORT", PAM_ABORT),
        ("PAM_PROMPT_ECHO_OFF", PAM_PROMPT_ECHO_OFF),
        ("PAM_PROMPT_ECHO_ON", PAM_PROMPT_ECHO_ON),
        ("PAM_ERROR_MSG", PAM_ERROR_MSG),
        ("PAM_TEXT_INFO", PAM_TEXT_INFO),
        ("PAM_SILENT", PAM_SILENT),
        ("PAM_DISALLOW_NULL_AUTHTOK", PAM_DISALLOW_NULL_AUTHTOK),
        ("PAM_ESTABLISH_CRED", PAM_ESTABLISH_CRED),
        ("PAM_DELETE_CRED", PAM_DELETE_CRED),
        ("PAM_REINITIALIZE_CRED", PAM_REINITIALIZE_CRED),
        ("PAM_USER", PAM_USER),
        ("PAM_TTY", PAM_TTY),
    ];
    for (name, value) in constants {
        put(name.to_owned(), i64::from(value));
    }
    // The codes that the tests of the table of failures name, by number.
    for (code, name) in KNOWN {
        put(format!("PAM_{name}"), i64::from(code));
    }
    // The limits: ours are the same numbers, under other names.
    put("PAM_MAX_NUM_MSG".to_owned(), number(MAX_NUM_MSG));
    put("PAM_MAX_MSG_SIZE".to_owned(), number(MAX_MSG_SIZE));
    put("PAM_MAX_RESP_SIZE".to_owned(), number(MAX_SECRET));

    // The layouts, which are what PAM reads and writes through the pointers.
    put("sizeof(void *)".to_owned(), number(size_of::<*const u8>()));
    put(
        "sizeof(struct pam_message)".to_owned(),
        number(size_of::<PamMessage>()),
    );
    put(
        "offsetof(struct pam_message, msg_style)".to_owned(),
        number(offset_of!(PamMessage, msg_style)),
    );
    put(
        "offsetof(struct pam_message, msg)".to_owned(),
        number(offset_of!(PamMessage, msg)),
    );
    put(
        "sizeof(struct pam_response)".to_owned(),
        number(size_of::<PamResponse>()),
    );
    put(
        "offsetof(struct pam_response, resp)".to_owned(),
        number(offset_of!(PamResponse, resp)),
    );
    put(
        "offsetof(struct pam_response, resp_retcode)".to_owned(),
        number(offset_of!(PamResponse, resp_retcode)),
    );
    put(
        "sizeof(struct pam_conv)".to_owned(),
        number(size_of::<PamConv>()),
    );
    put(
        "offsetof(struct pam_conv, conv)".to_owned(),
        number(offset_of!(PamConv, conv)),
    );
    put(
        "offsetof(struct pam_conv, appdata_ptr)".to_owned(),
        number(offset_of!(PamConv, appdata_ptr)),
    );
    table
}

/// A C program that prints `expression=value` for each expression.
fn program(expressions: impl Iterator<Item = String>) -> String {
    let mut source = String::from(
        "#include <security/pam_appl.h>\n#include <stddef.h>\n#include <stdio.h>\nint main(void) {\n",
    );
    for expression in expressions {
        writeln!(
            source,
            "    printf(\"%s=%lld\\n\", \"{expression}\", (long long)({expression}));"
        )
        .unwrap();
    }
    source.push_str("    return 0;\n}\n");
    source
}

/// What the installed header says, by compiling and running the program.
fn real(source: &str) -> BTreeMap<String, i64> {
    let scratch = Scratch::new("layout");
    let file = scratch.write("check.c", source, 0o644);
    let binary = scratch.root().join("check");
    let built = Command::new("cc")
        .arg(&file)
        .arg("-o")
        .arg(&binary)
        .output()
        .expect("`cc` is needed to check the layouts against the header");
    assert!(
        built.status.success(),
        "the check against the header did not build:\n{}",
        String::from_utf8_lossy(&built.stderr)
    );
    let run = Command::new(&binary).output().unwrap();
    assert!(run.status.success());
    String::from_utf8(run.stdout)
        .unwrap()
        .lines()
        .map(|line| {
            let (expression, value) = line.rsplit_once('=').unwrap();
            (expression.to_owned(), value.parse().unwrap())
        })
        .collect()
}

#[test]
fn every_declaration_and_every_value_is_the_one_of_the_installed_header() {
    let ours = ours();
    let real = real(&program(ours.keys().cloned()));

    let different: Vec<String> = ours
        .iter()
        .filter(|(expression, value)| real.get(*expression) != Some(*value))
        .map(|(expression, value)| {
            format!(
                "{expression}: ours {value}, the header {:?}",
                real.get(expression)
            )
        })
        .collect();
    assert!(
        different.is_empty(),
        "not the header's:\n{}",
        different.join("\n")
    );
    assert_eq!(
        real.len(),
        ours.len(),
        "the program printed something that is not in the table"
    );
}

#[test]
fn the_check_would_notice_a_wrong_value() {
    // The harness itself: a table with a wrong number is told apart from the header's.
    let real = real(&program(["PAM_AUTH_ERR".to_owned()].into_iter()));
    assert_eq!(real.get("PAM_AUTH_ERR"), Some(&7));
    assert_ne!(real.get("PAM_AUTH_ERR"), Some(&8));
}
