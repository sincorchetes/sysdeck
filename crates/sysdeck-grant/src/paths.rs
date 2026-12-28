//! The paths of a rule that are there now. A rule with a `*` is the names of one folder that end
//! as the rule says, as tmpfiles reads it: a name that starts with a dot is not one of them.

use std::path::Path;

use crate::{
    Error, MOST_PATHS,
    files::{Meta, Root},
    record::is_path,
    rules::Rule,
};

/// Every path of `rule` that exists, with what it is.
pub fn existing(root: &Root, rule: &Rule) -> Result<Vec<(String, Meta)>, Error> {
    let Some((folder, end)) = rule.pattern() else {
        return Ok(found(root, &rule.path)?.into_iter().collect());
    };
    let names = root
        .names(Path::new(folder), MOST_PATHS)
        .map_err(|error| match error.kind() {
            std::io::ErrorKind::InvalidData => Error::TooMany(folder.into()),
            _ => Error::at(folder)(error),
        })?;
    let mut paths = Vec::new();
    for name in names.unwrap_or_default() {
        let path = format!("{folder}/{name}");
        if name.starts_with('.') || !name.ends_with(end) || !is_path(&path) {
            continue;
        }
        paths.extend(found(root, &path)?);
    }
    Ok(paths)
}

fn found(root: &Root, path: &str) -> Result<Option<(String, Meta)>, Error> {
    let meta = root.meta(Path::new(path)).map_err(Error::at(path))?;
    Ok(meta.map(|meta| (path.to_owned(), meta)))
}
