#![allow(clippy::unwrap_used)]

use super::*;
use crate::model::Kind;

fn index(paths: &[&str]) -> Index {
    Index {
        entries: paths
            .iter()
            .map(|path| Entry {
                kind: Kind::File,
                path: (*path).to_owned(),
            })
            .collect(),
        ..Index::default()
    }
}

fn found(paths: &[&str], question: &str) -> Vec<String> {
    let index = index(paths);
    let query = Query::parse(question).unwrap();
    search(&index, &query)
        .iter()
        .map(|hit| hit.entry.path.clone())
        .collect()
}

#[test]
fn what_has_the_word_is_found_and_what_has_not_is_not() {
    let paths = ["a/report.txt", "a/notes.txt", "b/summary"];
    assert_eq!(found(&paths, "report"), ["a/report.txt"]);
    assert!(found(&paths, "missing").is_empty());
    assert_eq!(found(&[], "anything"), Vec::<String>::new());
}

#[test]
fn the_name_that_is_the_word_comes_first_then_the_prefix_then_the_name_then_the_folders() {
    let paths = [
        "report/inside.txt",
        "x/annual-report.txt",
        "x/report.txt",
        "x/report",
        "z/reporting",
    ];
    assert_eq!(
        found(&paths, "report"),
        [
            "x/report",
            "z/reporting",
            "x/report.txt",
            "x/annual-report.txt",
            "report/inside.txt"
        ]
    );
}

#[test]
fn all_the_words_must_be_found_and_the_weakest_decides_the_place() {
    let paths = [
        "Documents/2024/report.txt",
        "report-2024.txt",
        "2024/other/report",
        "report.txt",
        "2023/report.txt",
    ];
    let hits = {
        let index = index(&paths);
        let query = Query::parse("report 2024").unwrap();
        search(&index, &query)
            .iter()
            .map(|hit| (hit.entry.path.clone(), hit.level))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        hits,
        [
            (
                "report-2024.txt".to_owned(),
                Level::NamePrefix.max(Level::NameContains)
            ),
            ("2024/other/report".to_owned(), Level::PathContains),
            ("Documents/2024/report.txt".to_owned(), Level::PathContains),
        ]
    );
}

#[test]
fn the_order_of_the_words_does_not_change_the_answer() {
    let paths = ["a/foo-bar", "bar/foo", "foo/bar", "x/foobar"];
    assert_eq!(found(&paths, "foo bar"), found(&paths, "bar foo"));
    assert_eq!(found(&paths, "FOO   bar"), found(&paths, "bar foo"));
}

#[test]
fn a_word_repeated_asks_no_more_than_once() {
    let paths = ["a/foo", "b/bar"];
    assert_eq!(found(&paths, "foo foo foo"), ["a/foo"]);
}

#[test]
fn a_tie_goes_to_the_shorter_path_and_then_to_the_path_itself() {
    let paths = ["bb/x/note", "a/note", "c/note", "b/note", "aaa/note"];
    assert_eq!(
        found(&paths, "note"),
        ["a/note", "b/note", "c/note", "aaa/note", "bb/x/note"]
    );
    // Bytes, not letters: a capital goes before a lower case.
    assert_eq!(found(&["a/B", "a/b"], "b"), ["a/B", "a/b"]);
}

#[test]
fn the_same_question_over_the_same_index_gives_the_same_list_whatever_the_order_of_the_entries() {
    let paths = ["z/n", "a/n", "m/n", "b/n", "y/n", "c/n", "n/n"];
    let mut reversed = paths;
    reversed.reverse();
    assert_eq!(found(&paths, "n"), found(&reversed, "n"));
}

#[test]
fn the_results_are_cut_where_the_limit_says_and_the_best_are_kept() {
    let paths: Vec<String> = (0..30).map(|n| format!("d{n:02}/file")).collect();
    let borrowed: Vec<&str> = paths.iter().map(String::as_str).collect();
    let index = index(&borrowed);
    let query = Query::parse("file").unwrap();
    for most in [0, 1, 5, 29, 30, 31, 100] {
        let hits = search_with(&index, &query, most);
        let expected = most.min(30);
        assert_eq!(hits.len(), expected, "most {most}");
        let got: Vec<&str> = hits.iter().map(|h| h.entry.path.as_str()).collect();
        assert_eq!(got, &borrowed[..expected], "most {most}");
    }
}

#[test]
fn what_is_cut_is_the_worse_and_not_what_came_last() {
    let mut paths: Vec<String> = (0..20)
        .map(|n| format!("deep/{n:02}/x/target-here"))
        .collect();
    paths.push("a/target-here".into());
    paths.push("target-here".into());
    let borrowed: Vec<&str> = paths.iter().map(String::as_str).collect();
    let index = index(&borrowed);
    let query = Query::parse("target-here").unwrap();
    let hits = search_with(&index, &query, 2);
    let got: Vec<&str> = hits.iter().map(|h| h.entry.path.as_str()).collect();
    assert_eq!(got, ["target-here", "a/target-here"]);
}

#[test]
fn the_limit_of_results_is_the_one_of_the_record_and_is_used() {
    assert_eq!(MAX_RESULTS, 500);
    let paths: Vec<String> = (0..MAX_RESULTS + 40)
        .map(|n| format!("d/{n:04}.txt"))
        .collect();
    let borrowed: Vec<&str> = paths.iter().map(String::as_str).collect();
    let index = index(&borrowed);
    let hits = search(&index, &Query::parse("txt").unwrap());
    assert_eq!(hits.len(), MAX_RESULTS);
    assert_eq!(
        hits.first().map(|h| h.entry.path.as_str()),
        Some("d/0000.txt")
    );
    assert_eq!(
        hits.last().map(|h| h.entry.path.as_str()),
        Some("d/0499.txt")
    );
}

#[test]
fn a_directory_and_a_link_are_found_as_a_file_is() {
    let index = Index {
        entries: vec![
            Entry {
                kind: Kind::Directory,
                path: "projects/alpha".into(),
            },
            Entry {
                kind: Kind::Other,
                path: "alpha-link".into(),
            },
        ],
        ..Index::default()
    };
    let hits = search(&index, &Query::parse("alpha").unwrap());
    assert_eq!(hits.len(), 2);
    assert_eq!(hits[0].entry.kind, Kind::Directory);
    assert_eq!(hits[0].level, Level::NameExact);
    assert_eq!(hits[1].level, Level::NamePrefix);
}

#[test]
fn a_large_index_is_searched_whole_and_cut_to_the_best() {
    let paths: Vec<String> = (0..100_000)
        .map(|n| format!("dir{}/sub{}/file{n}.dat", n % 97, n % 13))
        .collect();
    let borrowed: Vec<&str> = paths.iter().map(String::as_str).collect();
    let index = index(&borrowed);
    let hits = search(&index, &Query::parse("file9999").unwrap());
    // file9999, and file99990 to file99999 (prefix of the name), then none else.
    assert_eq!(hits.len(), 11);
    assert_eq!(hits[0].level, Level::NamePrefix);
    let all = search(&index, &Query::parse("dat").unwrap());
    assert_eq!(all.len(), MAX_RESULTS);
    assert!(
        all.windows(2)
            .all(|pair| better_first(&pair[0], &pair[1]) != Ordering::Greater)
    );
}

#[test]
fn a_word_that_is_in_no_name_but_in_the_folders_is_found_there() {
    let paths = ["Music/Rock/song.mp3", "Videos/clip.mp4"];
    let index = index(&paths);
    let hits = search(&index, &Query::parse("rock").unwrap());
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].level, Level::PathContains);
}
