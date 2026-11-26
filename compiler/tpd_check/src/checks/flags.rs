//! Flag set/check consistency checks.

use std::collections::HashSet;

use tpd_resolve::FlagKind;
use tpd_span::Name;

use crate::code::Code;
use crate::diagnostic::Diagnostic;

use super::{Check, CheckContext};

/// Identity used to correlate flag reads and writes.
///
/// PDX script flag names compare case-insensitively, but diagnostics keep the spelling the
/// script used, so the key is a lowercased copy of the name while messages quote the
/// original.
fn flag_key(kind: FlagKind, name: &Name) -> (FlagKind, String) {
    (kind, name.as_str().to_ascii_lowercase())
}

#[derive(Debug, Clone, Copy)]
pub(super) struct UnusedFlags;

impl Check for UnusedFlags {
    fn run(&self, context: &CheckContext<'_>, diagnostics: &mut Vec<Diagnostic>) {
        let checked: HashSet<(FlagKind, String)> = context
            .resolved
            .flag_reads
            .iter()
            .map(|(kind, name)| flag_key(*kind, name))
            .collect();
        let mut reported: HashSet<(FlagKind, String)> = HashSet::new();
        for write in &context.resolved.flag_writes {
            if !context.is_mod(write.site.file) {
                continue;
            }
            let key = flag_key(write.kind, &write.name);
            if checked.contains(&key) || !reported.insert(key) {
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
        let written: HashSet<(FlagKind, String)> = context
            .resolved
            .flag_writes
            .iter()
            .map(|write| flag_key(write.kind, &write.name))
            .collect();
        let mut reported: HashSet<(FlagKind, String)> = HashSet::new();
        for read in &context.resolved.flag_read_sites {
            if !context.is_mod(read.site.file) {
                continue;
            }
            let key = flag_key(read.kind, &read.name);
            if written.contains(&key) || !reported.insert(key) {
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
