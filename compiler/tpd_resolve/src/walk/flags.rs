//! Flag read/write usage collection.

use tpd_hir::{HirArena, HirStatement, HirValue};
use tpd_span::{FileSpan, Name, Span};

use crate::data::flag_function;
use crate::types::{FlagRead, FlagWrite};

use super::Walker;

/// Key of the flag-name field in the block-value form
/// (`set_country_flag = { flag = X value = 1 }`).
const BLOCK_FLAG_FIELD: &str = "flag";

impl Walker<'_> {
    pub(super) fn collect_flag_usage(&mut self, statement: &HirStatement, span: Span) {
        let key = statement
            .schema_key
            .as_deref()
            .unwrap_or(statement.key.as_str())
            .to_ascii_lowercase();
        let Some((kind, write)) = flag_function(&key) else {
            return;
        };
        let Some(name) = flag_name(self.hir.arena(), &statement.value) else {
            return;
        };
        if write {
            self.collector.resolved.flag_writes.push(FlagWrite {
                kind,
                name,
                site: FileSpan::new(self.file, span),
            });
        } else {
            self.collector
                .resolved
                .flag_reads
                .insert((kind, name.clone()));
            self.collector.resolved.flag_read_sites.push(FlagRead {
                kind,
                name,
                site: FileSpan::new(self.file, span),
            });
        }
    }
}

/// Flag name carried by a flag operation, from either script form.
///
/// The engine accepts both `set_country_flag = X` and the block-value form
/// `set_country_flag = { flag = X value = 1 }`; the same holds for `has_*_flag` reads.
/// The original spelling is kept because diagnostics quote it, and the checker correlates
/// read and write names case-insensitively. Dynamic values (`$param$`, `@constant`,
/// `var:...`) do not name a flag and are skipped.
fn flag_name(arena: &HirArena, value: &HirValue) -> Option<Name> {
    let raw = match value {
        HirValue::Atom(atom) => atom.as_str(),
        HirValue::Block(block) => {
            let (_, field) = arena
                .statements(*block)
                .find(|(_, field)| field.key.eq_ignore_ascii_case(BLOCK_FLAG_FIELD))?;
            field.value.atom()?.as_str()
        }
        HirValue::None => return None,
    };
    let name = raw.trim();
    if name.is_empty()
        || name.contains('$')
        || name.contains('@')
        || name.starts_with("var:")
        || name.starts_with("temp_var:")
    {
        return None;
    }
    Some(Name::new(name))
}
