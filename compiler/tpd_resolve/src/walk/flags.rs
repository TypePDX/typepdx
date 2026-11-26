//! Flag read/write usage collection.

use tpd_hir::{HirStatement, HirValue};
use tpd_span::{FileSpan, Name, Span};

use crate::data::flag_function;
use crate::types::{FlagRead, FlagWrite};

use super::Walker;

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
        let HirValue::Atom(atom) = &statement.value else {
            return;
        };
        let name = atom.as_str().trim();
        if name.is_empty()
            || name.contains('$')
            || name.contains('@')
            || name.starts_with("var:")
            || name.starts_with("temp_var:")
        {
            return;
        }
        if write {
            self.collector.resolved.flag_writes.push(FlagWrite {
                kind,
                name: Name::new(name),
                site: FileSpan::new(self.file, span),
            });
        } else {
            let name = Name::new(name);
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
