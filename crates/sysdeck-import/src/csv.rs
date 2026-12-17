//! A reader of CSV (RFC 4180): quoted fields, doubled quotes, line breaks inside a quoted field,
//! `\r\n` or `\n`. Every field is held in memory that is wiped, as any of them may be a password.

use zeroize::Zeroizing;

use crate::Error;

/// Most rows read: a vault holds 4096 entries, and the header and the empty ones go with them.
pub(crate) const MAX_ROWS: usize = 8192;
/// Most fields of a row.
pub(crate) const MAX_FIELDS: usize = 64;

pub(crate) type Row = Vec<Zeroizing<String>>;

/// The rows of `text`, with the empty lines left out.
pub(crate) fn rows(text: &str) -> Result<Vec<Row>, Error> {
    let mut rows: Vec<Row> = Vec::new();
    let mut row: Row = Vec::new();
    let mut field = Zeroizing::new(String::new());
    let (mut quoted, mut was_quoted) = (false, false);
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match (c, quoted) {
            ('"', true) if chars.peek() == Some(&'"') => {
                chars.next();
                field.push('"');
            }
            ('"', true) => quoted = false,
            ('"', false) if field.is_empty() && !was_quoted => (quoted, was_quoted) = (true, true),
            (',', false) => end_field(&mut row, &mut field, &mut was_quoted, rows.len())?,
            ('\r', false) if chars.peek() == Some(&'\n') => {}
            ('\n', false) => end_row(&mut rows, &mut row, &mut field, &mut was_quoted)?,
            (c, _) => field.push(c),
        }
    }
    if quoted {
        return Err(Error::Malformed(format!(
            "a quoted field is not closed (row {})",
            rows.len() + 1
        )));
    }
    end_row(&mut rows, &mut row, &mut field, &mut was_quoted)?;
    Ok(rows)
}

fn end_field(
    row: &mut Row,
    field: &mut Zeroizing<String>,
    was_quoted: &mut bool,
    at: usize,
) -> Result<(), Error> {
    if row.len() >= MAX_FIELDS {
        return Err(Error::Malformed(format!(
            "too many fields (row {})",
            at + 1
        )));
    }
    row.push(std::mem::take(field));
    *was_quoted = false;
    Ok(())
}

fn end_row(
    rows: &mut Vec<Row>,
    row: &mut Row,
    field: &mut Zeroizing<String>,
    was_quoted: &mut bool,
) -> Result<(), Error> {
    let empty = row.is_empty() && field.is_empty() && !*was_quoted;
    if !empty {
        end_field(row, field, was_quoted, rows.len())?;
        if rows.len() >= MAX_ROWS {
            return Err(Error::TooMany(rows.len() + 1));
        }
        rows.push(std::mem::take(row));
    }
    Ok(())
}

/// The position of each column that is asked for, by its name in the header (any case); the row
/// of the header is the first.
pub(crate) fn columns<const N: usize>(header: &Row, names: [&str; N]) -> [Option<usize>; N] {
    names.map(|name| {
        header
            .iter()
            .position(|h| h.trim().eq_ignore_ascii_case(name))
    })
}

/// A field of a row, or nothing if the row is shorter.
pub(crate) fn field(row: &Row, at: Option<usize>) -> &str {
    at.and_then(|at| row.get(at)).map_or("", |f| f.as_str())
}

#[cfg(test)]
mod tests;
