use tpd_span::Name;

use crate::compile::{GeneratedFile, sanitize_module};

/// Renders the mod descriptor.
pub(crate) fn render_descriptor(module: &Name) -> GeneratedFile {
    let module = sanitize_module(module);
    GeneratedFile::new(
        "descriptor",
        "descriptor.mod",
        format!("name = \"TypePDX {module}\"\nsupported_version = \"1.20.*\"\n"),
    )
}
