//! What the panel shows: every type with its description and what opens it now.

use std::collections::BTreeMap;

use sysdeck_mimeapps::{Catalog, Config, Dirs, description};

/// One line of the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub name: String,
    pub description: String,
    /// The name of the application that opens it, if any.
    pub default: Option<String>,
    /// `false` when the application is only the first candidate, nobody's choice.
    pub explicit: bool,
}

/// The files as they are now: the catalog and the configuration the picker and the writes work
/// from, and the rows already worked out.
#[derive(Debug, Clone)]
pub struct Loaded {
    pub catalog: Catalog,
    pub config: Config,
    pub rows: Vec<Row>,
}

/// Why the files cannot be used, and which one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unusable {
    pub path: String,
    pub why: String,
}

pub fn load(dirs: &Dirs) -> Result<Loaded, Unusable> {
    let config = Config::load(dirs).map_err(|error| Unusable {
        path: dirs.user_file().display().to_string(),
        why: error.to_string(),
    })?;
    let catalog = Catalog::load(dirs);
    let descriptions: BTreeMap<String, String> = catalog
        .types()
        .filter_map(|kind| Some((kind.name.clone(), description(dirs, &kind.name)?)))
        .collect();
    let rows = rows(&catalog, &config, &descriptions);
    Ok(Loaded {
        catalog,
        config,
        rows,
    })
}

/// The rows of a catalog, in the order of the names, so each category is together.
pub fn rows(
    catalog: &Catalog,
    config: &Config,
    descriptions: &BTreeMap<String, String>,
) -> Vec<Row> {
    catalog
        .types()
        .map(|kind| {
            let resolution = config.resolve(catalog, &kind.name);
            let default = resolution
                .default
                .map(|id| catalog.app(&id).map_or(id, |app| app.name.clone()));
            Row {
                name: kind.name.clone(),
                description: descriptions.get(&kind.name).cloned().unwrap_or_default(),
                default,
                explicit: resolution.explicit,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests;
