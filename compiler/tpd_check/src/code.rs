//! Stable diagnostic codes and `--deny` groups.
//!
//! The code set itself lives in [`tpd_diag`]; this module owns only the checker policy:
//! which codes a group name expands to and how `--deny` arguments are parsed.

use std::collections::HashSet;

use thiserror::Error;

pub use tpd_diag::Code;

/// Named code groups accepted by `--deny`.
pub const DIAGNOSTIC_GROUPS: &[(&str, &[Code])] = &[
    (
        "calls",
        &[
            Code::UnknownEffect,
            Code::UnknownTrigger,
            Code::ScopeMismatch,
            Code::ShapeMismatch,
            Code::CardinalityViolation,
        ],
    ),
    (
        "refs",
        &[
            Code::UndefinedReference,
            Code::UndefinedLocalisation,
            Code::MissingEnglishLocalisation,
            Code::LocalisationCoverage,
            Code::UndefinedSprite,
            Code::UndeclaredEventNamespace,
        ],
    ),
    ("duplicates", &[Code::DuplicateDefinition]),
    (
        "schema",
        &[Code::UnknownField, Code::ValueType, Code::Weight],
    ),
    ("dataflow", &[Code::TempVariableRead, Code::EventTargetRead]),
    (
        "dead-code",
        &[
            Code::PrerequisiteCycle,
            Code::UnreachableFocus,
            Code::CrossTreePrerequisite,
            Code::UnusedScripted,
            Code::FlagSetNeverChecked,
            Code::FlagCheckedNeverSet,
        ],
    ),
    ("variants", &[Code::GuardNotImplied]),
    ("compat", &[Code::DlcWithoutGuard]),
];

/// Unknown name passed to `--deny`.
#[derive(Debug, Clone, Eq, PartialEq, Error)]
#[error("unknown diagnostic code or group `{name}`")]
pub struct DenyError {
    /// The rejected argument.
    pub name: String,
}

/// Expands `--deny` arguments: individual codes, group names, or `all`.
///
/// # Errors
///
/// Fails when a name is neither a code nor a group.
pub fn expand_deny_codes(
    names: impl IntoIterator<Item = impl AsRef<str>>,
) -> Result<HashSet<Code>, DenyError> {
    let mut codes = HashSet::new();
    for name in names {
        let name = name.as_ref();
        if name.eq_ignore_ascii_case("all") {
            codes.extend(
                Code::ALL
                    .iter()
                    .copied()
                    .filter(|code| code.is_check_code()),
            );
            continue;
        }
        if let Some((_, group)) = DIAGNOSTIC_GROUPS
            .iter()
            .find(|(group, _)| group.eq_ignore_ascii_case(name))
        {
            codes.extend(group.iter().copied());
            continue;
        }
        let Some(code) = Code::from_label(name).filter(|code| code.is_check_code()) else {
            return Err(DenyError {
                name: name.to_owned(),
            });
        };
        codes.insert(code);
    }
    Ok(codes)
}
