//! Checks on the YAML locale catalogs of the TUI crates.

use std::collections::BTreeSet;

/// The dotted keys of a catalog (`firewall.loading`), found by indentation: every crate's
/// catalog is a plain two-space-indented mapping with one `key: value` per line.
pub fn locale_keys(yaml: &str) -> BTreeSet<String> {
    let mut parents: Vec<(usize, String)> = Vec::new();
    let mut keys = BTreeSet::new();
    for line in yaml.lines() {
        let content = line.trim_start();
        if content.is_empty() || content.starts_with('#') {
            continue;
        }
        let indent = line.len() - content.len();
        while parents.last().is_some_and(|(at, _)| *at >= indent) {
            parents.pop();
        }
        let (name, value) = content.split_once(':').expect("a `key: value` line");
        let path: Vec<&str> = parents
            .iter()
            .map(|(_, p)| p.as_str())
            .chain([name.trim()])
            .collect();
        if value.trim().is_empty() {
            parents.push((indent, name.trim().to_owned()));
        } else {
            keys.insert(path.join("."));
        }
    }
    keys
}

/// Panics unless the two catalogs define exactly the same keys.
pub fn assert_same_keys(en_us: &str, es_es: &str) {
    let (en, es) = (locale_keys(en_us), locale_keys(es_es));
    let only_en: Vec<_> = en.difference(&es).collect();
    let only_es: Vec<_> = es.difference(&en).collect();
    assert!(
        only_en.is_empty() && only_es.is_empty(),
        "catalogs differ: only in en-US {only_en:?}, only in es-ES {only_es:?}"
    );
    assert!(!en.is_empty(), "the catalogs are empty");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nested_keys_are_joined_with_dots() {
        let yaml = "_version: 1\nfirewall:\n  loading: Wait\n  rules:\n    empty: None\nui: x\n";
        let keys: Vec<_> = locale_keys(yaml).into_iter().collect();
        assert_eq!(
            keys,
            ["_version", "firewall.loading", "firewall.rules.empty", "ui"]
        );
    }

    #[test]
    fn identical_key_sets_pass() {
        assert_same_keys("a: 1\nb:\n  c: 2\n", "a: uno\nb:\n  c: dos\n");
    }

    #[test]
    #[should_panic(expected = "only in es-ES")]
    fn a_key_missing_from_en_us_fails() {
        assert_same_keys("a: 1\n", "a: 1\nb: 2\n");
    }

    #[test]
    #[should_panic(expected = "only in en-US")]
    fn a_key_missing_from_es_es_fails() {
        assert_same_keys("a: 1\nb: 2\n", "a: 1\n");
    }

    #[test]
    #[should_panic(expected = "empty")]
    fn empty_catalogs_fail() {
        assert_same_keys("# nothing\n", "\n");
    }
}
