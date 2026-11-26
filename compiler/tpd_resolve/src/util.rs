//! Small helpers shared by the resolution-side fact collectors.

use std::collections::HashMap;

use tpd_project::{EffectiveFile, FileReader};
use tpd_span::FileId;
use tpd_syntax::{Parse, parse_pdx};

use crate::ResolveError;

/// Runs `consume` with the file's tree, reusing a stage-owned parse when available.
pub(crate) fn with_parse<R>(
    file: &EffectiveFile,
    reader: &dyn FileReader,
    parses: Option<&HashMap<FileId, Parse>>,
    consume: impl FnOnce(&Parse) -> R,
) -> Result<R, ResolveError> {
    if let Some(parse) = parses.and_then(|parses| parses.get(&file.id)) {
        return Ok(consume(parse));
    }
    let bytes = reader.read(&file.path).map_err(|source| ResolveError::Io {
        path: file.path.clone(),
        source,
    })?;
    let parse = parse_pdx(&bytes);
    Ok(consume(&parse))
}
