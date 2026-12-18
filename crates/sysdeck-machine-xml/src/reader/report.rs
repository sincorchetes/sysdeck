//! The list of what the reader did not consume, by path.

use crate::tree::Node;

/// Paths of the elements and attributes left over, in document order. A repeated sibling is
/// numbered (`/domain/devices/disk[2]`). A whole element that was not consumed is one entry;
/// inside a consumed element each left attribute and child is one.
pub fn unmapped(root: &Node) -> Vec<String> {
    let mut paths = Vec::new();
    walk(root, &format!("/{}", root.name), &mut paths);
    paths
}

fn walk(node: &Node, path: &str, paths: &mut Vec<String>) {
    for (key, _) in &node.attrs {
        paths.push(format!("{path}/@{key}"));
    }
    for (index, child) in node.children.iter().enumerate() {
        let same = |c: &&Node| c.name == child.name;
        let before = node.children[..index].iter().filter(same).count();
        let total = node.children.iter().filter(same).count();
        let here = if total > 1 {
            format!("{path}/{}[{}]", child.name, before + 1)
        } else {
            format!("{path}/{}", child.name)
        };
        if child.taken {
            walk(child, &here, paths);
        } else {
            paths.push(here);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tree::parse;

    #[test]
    fn leftovers_are_listed_with_numbered_siblings() {
        let mut root =
            parse(b"<domain a='1'><x/><d><k/><k/><m z='9'/></d><x/></domain>").expect("xml");
        root.take_attr("a");
        let d = root.take_child("d").expect("d");
        d.take_child("m");
        assert_eq!(
            unmapped(&root),
            [
                "/domain/x[1]",
                "/domain/d/k[1]",
                "/domain/d/k[2]",
                "/domain/d/m/@z",
                "/domain/x[2]"
            ]
        );
    }

    #[test]
    fn a_fully_consumed_tree_has_nothing_left() {
        let mut root = parse(b"<domain><n>a</n></domain>").expect("xml");
        root.taken = true;
        root.take_child("n");
        assert!(unmapped(&root).is_empty());
    }
}
