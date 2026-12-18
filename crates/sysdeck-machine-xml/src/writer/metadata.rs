//! The `<metadata>` of sysdeck: the template, which the rest of the XML does not say.

use super::out::Out;
use crate::error::XmlError;
use crate::metadata::{METADATA_NAMESPACE, template_name};
use sysdeck_machine_spec::{Never, Profile};

/// Written only when the profile has a template; nothing else ever goes in `<metadata>`.
pub fn write(out: &mut Out, p: &Profile<Never>) -> Result<(), XmlError> {
    let Some(template) = p.template else {
        return Ok(());
    };
    out.open("metadata", &[])?;
    out.empty(
        "sysdeck:machine",
        &[
            ("xmlns:sysdeck", METADATA_NAMESPACE),
            ("template", template_name(template)),
        ],
    )?;
    out.close("metadata")
}
