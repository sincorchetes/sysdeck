use super::{
    protocol::{Request, decode_reply, encode_reply},
    *,
};

fn rule(action: &str, port: &str, protocol: &str, from: &str) -> Result<NewRule, Invalid> {
    NewRule::parse(action, "in", port, protocol, from)
}

#[test]
fn a_rule_becomes_the_arguments_of_ufw() {
    let args = rule("allow", "22", "tcp", "10.0.0.0/8").unwrap().args();
    assert_eq!(
        args.join(" "),
        "allow in proto tcp from 10.0.0.0/8 to any port 22"
    );
    let args = rule("deny", "6000-6010", "udp", "").unwrap().args();
    assert_eq!(
        args.join(" "),
        "deny in proto udp from any to any port 6000:6010"
    );
    let args = rule("limit", "53", "any", "fe80::1").unwrap().args();
    assert_eq!(args.join(" "), "limit in from fe80::1/128 to any port 53");
}

#[test]
fn what_is_wrong_is_told_by_part() {
    let wrong = [
        (rule("--force", "22", "tcp", ""), Invalid::Action),
        (
            NewRule::parse("allow", "up", "22", "tcp", ""),
            Invalid::Direction,
        ),
        (rule("allow", "0", "tcp", ""), Invalid::Port),
        (rule("allow", "70000", "tcp", ""), Invalid::Port),
        (rule("allow", "90:80", "tcp", ""), Invalid::Port),
        (rule("allow", "22", "icmp", ""), Invalid::Protocol),
        (rule("allow", "80:90", "any", ""), Invalid::Protocol),
        (rule("allow", "22", "tcp", "example.org"), Invalid::Source),
        (rule("allow", "22", "tcp", "10.0.0.0/33"), Invalid::Source),
    ];
    for (got, want) in wrong {
        assert_eq!(got, Err(want));
    }
}

#[test]
fn only_what_keeps_ssh_out_is_warned_of() {
    assert!(rule("deny", "22", "tcp", "").unwrap().shuts_ssh_out());
    assert!(rule("reject", "1:100", "tcp", "").unwrap().shuts_ssh_out());
    assert!(!rule("allow", "22", "tcp", "").unwrap().shuts_ssh_out());
    assert!(!rule("deny", "22", "udp", "").unwrap().shuts_ssh_out());
    assert!(lets_ssh_in("allow 22/tcp"));
    assert!(lets_ssh_in("limit OpenSSH comment 'x'"));
    assert!(!lets_ssh_in("deny 22/tcp"));
    assert!(!lets_ssh_in("allow 2222/tcp"));
}

#[test]
fn the_listed_rules_are_the_ufw_lines() {
    let output = "Added user rules (see 'ufw status' for running firewall):\n\
                  ufw allow 22/tcp\nufw deny from 1.2.3.4\nufw bad\u{1b}\n";
    assert_eq!(parse_added(output), ["allow 22/tcp", "deny from 1.2.3.4"]);
    assert!(parse_added("Added user rules:\n(None)").is_empty());
}

#[test]
fn a_listed_rule_is_deleted_by_what_it_says() {
    let args = delete_args("allow 'Nginx Full' comment 'web site'").unwrap();
    assert_eq!(args, ["delete", "allow", "Nginx Full"]);
    let args = delete_args("route allow in on eth0 out on eth1").unwrap();
    assert_eq!(args[..3], ["route", "delete", "allow"]);
    for odd in ["", "reset", "allow --force", "allow 'half", "route"] {
        assert_eq!(delete_args(odd), None, "{odd:?}");
    }
}

#[test]
fn requests_and_replies_cross_the_socket() {
    let add = Request::Add(rule("allow", "80", "tcp", "").unwrap());
    for request in [Request::List, add, Request::Delete("allow 80/tcp".into())] {
        assert_eq!(Request::decode(&request.encode()), Some(request));
    }
    for odd in ["list", "reset\n", "add\tallow\n", "delete\ta\u{1b}\n"] {
        assert_eq!(Request::decode(odd), None, "{odd:?}");
    }
    let rules = Ok(vec!["allow 22".to_owned()]);
    assert_eq!(decode_reply(&encode_reply(&rules)), rules);
    let error = Err("ERROR: no\nsuch rule".to_owned());
    assert_eq!(
        decode_reply(&encode_reply(&error)),
        Err("ERROR: no such rule".to_owned())
    );
    assert!(decode_reply("").is_err());
}
