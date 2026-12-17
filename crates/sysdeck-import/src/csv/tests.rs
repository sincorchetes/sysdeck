use super::*;

fn plain(text: &str) -> Vec<Vec<String>> {
    rows(text)
        .unwrap()
        .iter()
        .map(|row| row.iter().map(|f| f.as_str().to_owned()).collect())
        .collect()
}

#[test]
fn rows_and_fields_are_split_at_commas_and_line_ends() {
    assert_eq!(plain("a,b\nc,d\n"), [["a", "b"], ["c", "d"]]);
    assert_eq!(plain("a,b\r\nc,d"), [["a", "b"], ["c", "d"]]);
    assert_eq!(plain("a,,c\n"), [["a", "", "c"]]);
    assert_eq!(plain("a,b,\n"), [["a", "b", ""]]);
}

#[test]
fn a_quoted_field_may_hold_commas_quotes_and_line_breaks() {
    assert_eq!(
        plain("\"a,b\",\"say \"\"hi\"\"\",\"two\nlines\"\n"),
        [["a,b", "say \"hi\"", "two\nlines"]]
    );
    assert_eq!(plain("\"\",x\n"), [["", "x"]]);
}

#[test]
fn empty_lines_are_left_out_but_a_row_of_one_empty_quoted_field_is_not() {
    assert_eq!(plain("a\n\n\nb\n"), [["a"], ["b"]]);
    assert_eq!(plain("\"\"\n"), [[""]]);
    assert!(plain("").is_empty());
}

#[test]
fn a_quote_in_the_middle_of_a_field_is_text() {
    assert_eq!(plain("ab\"c,d\n"), [["ab\"c", "d"]]);
}

#[test]
fn a_quoted_field_that_is_not_closed_is_an_error_with_the_row() {
    let error = rows("a,b\n\"c,d\n").unwrap_err();
    assert_eq!(
        error,
        Error::Malformed("a quoted field is not closed (row 2)".into())
    );
}

#[test]
fn the_rows_and_the_fields_are_bounded() {
    let many: String = (0..=MAX_ROWS).map(|n| format!("{n}\n")).collect();
    assert_eq!(rows(&many).unwrap_err(), Error::TooMany(MAX_ROWS + 1));
    let ok: String = (0..MAX_ROWS).map(|n| format!("{n}\n")).collect();
    assert_eq!(rows(&ok).unwrap().len(), MAX_ROWS);
    let wide = vec!["x"; MAX_FIELDS + 1].join(",");
    assert!(matches!(rows(&wide), Err(Error::Malformed(_))));
    let widest = vec!["x"; MAX_FIELDS].join(",");
    assert_eq!(rows(&widest).unwrap()[0].len(), MAX_FIELDS);
}

#[test]
fn the_columns_are_found_by_name_in_any_case() {
    let header = rows("URL, Name ,x\n").unwrap().remove(0);
    assert_eq!(
        columns(&header, ["name", "url", "missing"]),
        [Some(1), Some(0), None]
    );
    let row = rows("u,n\n").unwrap().remove(0);
    assert_eq!(field(&row, Some(1)), "n");
    assert_eq!(field(&row, Some(5)), "");
    assert_eq!(field(&row, None), "");
}

#[test]
fn a_carriage_return_that_does_not_end_a_line_is_text() {
    assert_eq!(plain("a\rb,c\n"), [["a\rb", "c"]]);
}
