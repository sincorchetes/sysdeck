//! The template, from the one `<metadata>` element of sysdeck, and only from there.

use crate::metadata::{Found, find};
use crate::tree::Node;
use sysdeck_machine_spec::Template;

/// Takes the template out of a valid element of sysdeck and marks the element as consumed.
/// An invalid one is left where it is (the scan of `lock` locks the machine) and gives none.
pub fn take_template(domain: &mut Node) -> Option<Template> {
    let Found::Valid { template, slot } = find(domain) else {
        return None;
    };
    let metadata = domain.children.get_mut(slot.0)?;
    metadata.taken = true;
    let machine = metadata.children.get_mut(slot.1)?;
    machine.taken = true;
    machine.attrs.clear();
    template
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tree::parse;

    const NS: &str = "https://sysdeck.dev/ns/machine/1";

    fn take(xml: &str) -> (Option<Template>, Node) {
        let mut root = parse(xml.as_bytes()).expect("xml");
        (take_template(&mut root), root)
    }

    #[test]
    fn a_valid_element_gives_its_template_and_is_consumed() {
        let xml = format!(
            "<domain><metadata><sysdeck:machine xmlns:sysdeck='{NS}' template='linux'/></metadata></domain>"
        );
        let (template, root) = take(&xml);
        assert_eq!(template, Some(Template::Linux));
        assert!(root.children[0].taken && root.children[0].children[0].taken);
        assert!(root.children[0].children[0].attrs.is_empty());
    }

    #[test]
    fn an_invalid_or_absent_element_gives_nothing_and_stays_unconsumed() {
        let bad = format!(
            "<domain><metadata><sysdeck:machine xmlns:sysdeck='{NS}' template='linux' x='1'/></metadata></domain>"
        );
        let (template, root) = take(&bad);
        assert_eq!(template, None);
        assert!(!root.children[0].taken && !root.children[0].children[0].taken);
        assert_eq!(take("<domain/>").0, None);
    }
}
