//! Parsers for the files of `/proc/<pid>` and for `/etc/passwd`. Pure functions.

use std::collections::HashMap;

use super::IoCounters;

/// The fields of `/proc/<pid>/stat` the panel needs.
#[derive(Debug, PartialEq, Eq)]
pub struct Stat {
    pub name: String,
    pub state: char,
    pub parent: u32,
    pub cpu_ticks: u64,
    pub threads: u32,
    pub start_ticks: u64,
    /// The scheduling niceness: -20 (greedy) to 19 (polite).
    pub nice: i32,
}

/// Where `nice` sits among the fields after the name (it is signed, unlike the rest).
const NICE: usize = 16;

/// `pid (comm) state ppid ...`. The name may hold spaces and parentheses, so the
/// fields are counted from the last `)`.
pub fn stat(text: &str) -> Result<Stat, String> {
    let open = text.find('(').ok_or("stat has no name")?;
    let close = text.rfind(')').ok_or("stat has no name")?;
    let name = text
        .get(open.saturating_add(1)..close)
        .ok_or("stat has no name")?;
    let fields: Vec<&str> = text
        .get(close.saturating_add(1)..)
        .unwrap_or("")
        .split_whitespace()
        .collect();
    let field = |at: usize| -> Result<&str, String> {
        fields
            .get(at)
            .copied()
            .ok_or_else(|| "stat has too few fields".to_owned())
    };
    let number = |at: usize| -> Result<u64, String> {
        field(at)?
            .parse()
            .map_err(|e| format!("stat field {at}: {e}"))
    };
    Ok(Stat {
        name: name.to_owned(),
        state: fields
            .first()
            .and_then(|s| s.chars().next())
            .ok_or("stat has too few fields")?,
        parent: number(1)? as u32,
        cpu_ticks: number(11)?.saturating_add(number(12)?),
        threads: number(17)? as u32,
        start_ticks: number(19)?,
        nice: field(NICE)?
            .parse()
            .map_err(|e| format!("stat field {NICE}: {e}"))?,
    })
}

/// The real user id, first number of the `Uid:` line.
pub fn uid(status: &str) -> Option<u32> {
    field(status, "Uid")?
        .split_whitespace()
        .next()?
        .parse()
        .ok()
}

/// Resident memory in bytes; `0` for kernel threads, which have no `VmRSS` line.
pub fn resident_bytes(status: &str) -> u64 {
    field(status, "VmRSS")
        .and_then(|v| v.split_whitespace().next()?.parse::<u64>().ok())
        .map_or(0, |kib| kib.saturating_mul(1024))
}

/// The bytes that really went to or came from the storage, from the text of
/// `/proc/<pid>/io` (`read_bytes` and `write_bytes`, not the `rchar` that counts the
/// cache too). `None` when either is missing or not a number.
pub fn io(text: &str) -> Option<IoCounters> {
    let number = |key: &str| field(text, key)?.trim().parse().ok();
    Some(IoCounters {
        read_bytes: number("read_bytes")?,
        write_bytes: number("write_bytes")?,
    })
}

fn field<'a>(status: &'a str, key: &str) -> Option<&'a str> {
    status
        .lines()
        .find_map(|line| line.strip_prefix(key)?.strip_prefix(':'))
}

/// The arguments joined by spaces; `[name]` when empty, as for kernel threads.
pub fn command(cmdline: &str, name: &str) -> String {
    let joined = cmdline.trim_end_matches('\0').replace('\0', " ");
    if joined.trim().is_empty() {
        format!("[{name}]")
    } else {
        joined
    }
}

/// The cgroup v2 path of a process, from the `0::/path` line of `/proc/<pid>/cgroup`.
pub fn cgroup(text: &str) -> Option<String> {
    text.lines()
        .find_map(|line| line.strip_prefix("0::"))
        .map(str::to_owned)
}

/// The innermost service or scope of the cgroup v2 line (`0::/path`).
pub fn unit(cgroup: &str) -> Option<String> {
    let path = self::cgroup(cgroup)?;
    path.rsplit('/')
        .find(|part| part.ends_with(".service") || part.ends_with(".scope"))
        .map(str::to_owned)
}

/// User names by id, from the `name:x:uid:...` lines of `/etc/passwd`.
pub fn passwd(text: &str) -> HashMap<u32, String> {
    text.lines()
        .filter_map(|line| {
            let mut parts = line.split(':');
            let name = parts.next()?;
            let uid = parts.nth(1)?.parse().ok()?;
            Some((uid, name.to_owned()))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const STAT: &str = "42 (my (odd) app) S 1 42 42 0 -1 4194304 100 0 0 0 7 3 0 0 30 10 5 0 9000 1000 50 18446744073709551615";

    #[test]
    fn stat_reads_the_fields_counting_from_the_last_parenthesis() {
        assert_eq!(
            stat(STAT).unwrap(),
            Stat {
                name: "my (odd) app".into(),
                state: 'S',
                parent: 1,
                cpu_ticks: 10,
                threads: 5,
                start_ticks: 9000,
                nice: 10,
            }
        );
    }

    #[test]
    fn a_broken_stat_fails() {
        assert!(stat("42 no name").is_err());
        assert!(stat("42 ) x (").is_err());
        assert!(stat("42 (a) S 1 2").unwrap_err().contains("too few"));
        assert!(stat("42 (a) S x 2").is_err());
        let nice_broken = STAT.replace("30 10 5", "30 ten 5");
        assert!(stat(&nice_broken).unwrap_err().contains("field 16"));
    }

    #[test]
    fn a_negative_nice_is_read_with_its_sign() {
        let greedy = STAT.replace("30 10 5", "0 -20 5");
        assert_eq!(stat(&greedy).unwrap().nice, -20);
    }

    #[test]
    fn status_gives_the_user_and_the_resident_memory() {
        let status = "Name:\tx\nUid:\t1000\t1000\t1000\t1000\nVmRSS:\t  2048 kB\n";
        assert_eq!(uid(status), Some(1000));
        assert_eq!(resident_bytes(status), 2048 * 1024);
    }

    #[test]
    fn a_kernel_thread_has_no_resident_memory() {
        assert_eq!(resident_bytes("Name:\tkthreadd\nUid:\t0\t0\t0\t0\n"), 0);
        assert_eq!(uid("Name:\tx\n"), None);
    }

    #[test]
    fn the_command_line_is_joined_or_the_name_is_bracketed() {
        assert_eq!(command("sshd\0-D\0-e\0", "sshd"), "sshd -D -e");
        assert_eq!(command("", "kworker/0:1"), "[kworker/0:1]");
        assert_eq!(command("\0\0", "x"), "[x]");
    }

    #[test]
    fn the_cgroup_is_the_path_of_the_unified_hierarchy_line() {
        assert_eq!(
            cgroup("0::/system.slice/sshd.service\n").as_deref(),
            Some("/system.slice/sshd.service")
        );
        assert_eq!(cgroup("0::/\n").as_deref(), Some("/"));
        assert_eq!(
            cgroup("12:cpu:/old\n0::/new\n").as_deref(),
            Some("/new"),
            "only the cgroup v2 line counts"
        );
        assert_eq!(cgroup("12:cpu:/old\n"), None);
        assert_eq!(cgroup(""), None);
    }

    #[test]
    fn the_unit_is_the_innermost_service_or_scope() {
        assert_eq!(
            unit("0::/system.slice/sshd.service\n").as_deref(),
            Some("sshd.service")
        );
        assert_eq!(
            unit("0::/user.slice/user-1000.slice/user@1000.service/app.slice/app-x.scope\n")
                .as_deref(),
            Some("app-x.scope")
        );
        assert_eq!(unit("0::/\n"), None);
        assert_eq!(unit("12:cpu:/x.service\n"), None);
    }

    #[test]
    fn passwd_maps_ids_to_names_and_skips_bad_lines() {
        let users = passwd("root:x:0:0::/root:/bin/sh\n# c\nbad\nann:x:1000:100::/h:/bin/sh\n");
        assert_eq!(users.get(&0).map(String::as_str), Some("root"));
        assert_eq!(users.get(&1000).map(String::as_str), Some("ann"));
        assert_eq!(users.len(), 2);
    }
}

#[cfg(test)]
mod io_tests {
    use super::*;

    const IO: &str = "rchar: 323934931\nwchar: 323929600\nsyscr: 632687\nsyscw: 632675\nread_bytes: 4096\nwrite_bytes: 8192\ncancelled_write_bytes: 999\n";

    #[test]
    fn the_bytes_that_reached_the_storage_are_read_not_the_cached_ones() {
        assert_eq!(
            io(IO),
            Some(IoCounters {
                read_bytes: 4096,
                write_bytes: 8192
            })
        );
    }

    #[test]
    fn a_file_with_a_missing_or_broken_counter_gives_nothing() {
        assert_eq!(io("read_bytes: 1\n"), None);
        assert_eq!(io("read_bytes: lots\nwrite_bytes: 1\n"), None);
        assert_eq!(io(""), None);
    }
}
