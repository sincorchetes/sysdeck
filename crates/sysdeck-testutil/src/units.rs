//! How the tests read a unit of systemd: the settings, as systemd takes them.

/// The settings of a unit: its lines that are not comments, sections or blank, as
/// `(key, value)`. A key that is said twice is there twice, in order.
pub fn settings(text: &str) -> Vec<(&str, &str)> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#') && !line.starts_with('['))
        .filter_map(|line| line.split_once('='))
        .collect()
}

/// The values that `key` is given in a unit, in order.
pub fn values_of<'a>(settings: &[(&'a str, &'a str)], key: &str) -> Vec<&'a str> {
    settings
        .iter()
        .filter(|(said, _)| *said == key)
        .map(|(_, value)| *value)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_unit_is_read_as_systemd_reads_it() {
        let unit = "[Service]\n# UMask=0022\n\nUMask=0077\n  Key=a=b\nSystemCallFilter=x\nSystemCallFilter=~y\n";
        let read = settings(unit);
        assert_eq!(
            read,
            [
                ("UMask", "0077"),
                ("Key", "a=b"),
                ("SystemCallFilter", "x"),
                ("SystemCallFilter", "~y")
            ]
        );
        assert_eq!(values_of(&read, "SystemCallFilter"), ["x", "~y"]);
        assert!(values_of(&read, "User").is_empty());
    }
}
