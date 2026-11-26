//! Flag set/check consistency checks.

use std::collections::HashSet;

use tpd_span::Name;

use crate::code::Code;
use crate::diagnostic::Diagnostic;

use super::{Check, CheckContext};

#[derive(Debug, Clone, Copy)]
pub(super) struct UnusedFlags;

impl Check for UnusedFlags {
    fn run(&self, context: &CheckContext<'_>, diagnostics: &mut Vec<Diagnostic>) {
        let mut reported: HashSet<(tpd_resolve::FlagKind, Name)> = HashSet::new();
        for write in &context.resolved.flag_writes {
            if !context.is_mod(write.site.file) {
                continue;
            }
            let key = (write.kind, write.name.clone());
            if context.resolved.flag_reads.contains(&key) || !reported.insert(key) {
                continue;
            }
            diagnostics.push(Diagnostic::warning(
                Code::FlagSetNeverChecked,
                format!(
                    "{} flag `{}` is set but never checked",
                    write.kind.as_str(),
                    write.name
                ),
                write.site,
            ));
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub(super) struct UndefinedFlags;

impl Check for UndefinedFlags {
    fn run(&self, context: &CheckContext<'_>, diagnostics: &mut Vec<Diagnostic>) {
        let writes: HashSet<(tpd_resolve::FlagKind, Name)> = context
            .resolved
            .flag_writes
            .iter()
            .map(|write| (write.kind, write.name.clone()))
            .collect();
        let mut reported: HashSet<(tpd_resolve::FlagKind, Name)> = HashSet::new();
        for read in &context.resolved.flag_read_sites {
            if !context.is_mod(read.site.file) {
                continue;
            }
            let key = (read.kind, read.name.clone());
            if writes.contains(&key) || !reported.insert(key) {
                continue;
            }
            diagnostics.push(Diagnostic::warning(
                Code::FlagCheckedNeverSet,
                format!(
                    "{} flag `{}` is checked but never set",
                    read.kind.as_str(),
                    read.name
                ),
                read.site,
            ));
        }
    }
}
