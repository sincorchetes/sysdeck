//! The XML that KeePass and KeePassXC export (`<KeePassFile>`), in clear: the same entries a KDBX
//! file holds, so the item comes out of `keepass_kdbx::item`. A value that says it is encrypted
//! (`Protected="True"`) is refused: it is the XML inside a KDBX, which needs the file.

use roxmltree::{Document, Node, ParsingOptions};
use sysdeck_vault::Entry;

use crate::{Error, LeftOut, build::entries, keepass_kdbx::item::item};

/// Most nodes of the document: a vault holds 4096 entries of a dozen fields each, and there is room.
const MAX_NODES: u32 = 1_000_000;
/// Deepest nesting of groups that is walked.
const MAX_DEPTH: usize = 64;

/// Whether the text (trimmed at its start) is this format.
pub(crate) fn looks_like(text: &str) -> bool {
    text.starts_with('<') && text.contains("<KeePassFile")
}

pub(crate) fn read(text: &str) -> Result<(Vec<Entry>, LeftOut), Error> {
    // A DTD is refused by default (`allow_dtd` is false), and a test says so.
    let options = ParsingOptions {
        nodes_limit: MAX_NODES,
        ..ParsingOptions::default()
    };
    let document = Document::parse_with_options(text, options)
        .map_err(|error| Error::Malformed(format!("the XML is not whole ({error})")))?;
    let file = document.root_element();
    if !file.has_tag_name("KeePassFile") {
        return Err(Error::NotRecognised);
    }
    let mut walk = Walk {
        recycle_bin: recycle_bin_of(file),
        out: Vec::new(),
        left_out: LeftOut::default(),
    };
    for root in children(file, "Root") {
        for group in children(root, "Group") {
            walk.group(group, &mut Vec::new(), 0)?;
        }
    }
    Ok((walk.out, walk.left_out))
}

fn children<'a, 'i>(
    node: Node<'a, 'i>,
    name: &'static str,
) -> impl Iterator<Item = Node<'a, 'i>> + 'a {
    node.children()
        .filter(move |child| child.has_tag_name(name))
}

fn text_of<'a>(node: Node<'a, '_>, name: &'static str) -> Option<&'a str> {
    children(node, name).next().and_then(|child| child.text())
}

/// The identifier of the bin of deleted entries, as the file writes it (base64), unless it says
/// there is none (a UUID of zeros).
fn recycle_bin_of<'a>(file: Node<'a, '_>) -> Option<&'a str> {
    const NONE: &str = "AAAAAAAAAAAAAAAAAAAAAA==";
    children(file, "Meta")
        .find_map(|meta| text_of(meta, "RecycleBinUUID"))
        .map(str::trim)
        .filter(|id| !id.is_empty() && *id != NONE)
}

struct Walk<'a> {
    recycle_bin: Option<&'a str>,
    out: Vec<Entry>,
    left_out: LeftOut,
}

impl Walk<'_> {
    /// The entries of a group and of the groups in it; the root group is the file, not a folder.
    fn group(
        &mut self,
        group: Node<'_, '_>,
        path: &mut Vec<String>,
        depth: usize,
    ) -> Result<(), Error> {
        if depth > MAX_DEPTH {
            return Err(Error::Malformed("the groups are nested too deep".into()));
        }
        let folder = path.join("/");
        for entry in children(group, "Entry") {
            self.entry(entry, folder.clone())?;
        }
        for child in children(group, "Group") {
            if self.recycle_bin.is_some()
                && text_of(child, "UUID").map(str::trim) == self.recycle_bin
            {
                continue;
            }
            path.push(text_of(child, "Name").unwrap_or_default().to_owned());
            let result = self.group(child, path, depth + 1);
            path.pop();
            result?;
        }
        Ok(())
    }

    fn entry(&mut self, entry: Node<'_, '_>, folder: String) -> Result<(), Error> {
        let mut fields = Vec::new();
        for string in children(entry, "String") {
            let value = children(string, "Value").next();
            if value.is_some_and(|v| v.attribute("Protected") == Some("True")) {
                return Err(Error::Malformed(
                    "a value is encrypted: open the KDBX file instead".into(),
                ));
            }
            let key = text_of(string, "Key").unwrap_or_default();
            fields.push((key, value.and_then(|v| v.text()).unwrap_or_default()));
        }
        let found = |name: &str| fields.iter().find(|(key, _)| *key == name).map(|(_, v)| *v);
        entries(&item(folder, found), &mut self.out, &mut self.left_out);
        Ok(())
    }
}

#[cfg(test)]
mod tests;
