//! Reference target existence checks.

use std::collections::{HashMap, HashSet};

use tpd_index::SymbolLoc;
use tpd_resolve::RefKind;
use tpd_span::Name;

use crate::code::Code;
use crate::diagnostic::Diagnostic;
use crate::rules;

use super::{Check, CheckContext};

#[derive(Debug, Clone, Copy)]
pub(super) struct References;

impl Check for References {
    fn run(&self, context: &CheckContext<'_>, diagnostics: &mut Vec<Diagnostic>) {
        let index = context.index;
        // Structural type names come from the schema index; the literals only cover a
        // hand-built schema that does not declare the entry.
        let well_known = context.schema.index().well_known();
        let focus = rules::well_known_type(well_known.focus.as_ref(), "focus");
        let shared_focus = rules::well_known_type(well_known.shared_focus.as_ref(), "shared_focus");
        let idea = rules::well_known_type(well_known.idea.as_ref(), "idea");
        let advisor_idea = rules::well_known_type(well_known.advisor_idea.as_ref(), "advisor_idea");
        let state = rules::well_known_type(well_known.state.as_ref(), "state");
        let dlc = rules::well_known_type(well_known.dlc.as_ref(), "dlc");
        let mut ambiguous: HashMap<&str, HashSet<&str>> = HashMap::new();
        for reference in &context.resolved.references {
            ambiguous
                .entry(reference.target.as_str())
                .or_default()
                .insert(rules::ref_family_label(context.schema, &reference.kind));
        }
        for reference in &context.resolved.references {
            if rules::is_dynamic_target(context.schema, &reference.kind, reference.target.as_str())
            {
                continue;
            }
            if matches!(reference.kind, RefKind::Type(_) | RefKind::Enum(_))
                && ambiguous
                    .get(reference.target.as_str())
                    .is_some_and(|families| families.len() > 1)
            {
                continue;
            }
            match &reference.kind {
                RefKind::Type(type_name) => {
                    if !rules::is_trusted_reference_type(context.schema, type_name.as_str()) {
                        continue;
                    }
                    let Some(definitions) = index.symbols_of(type_name.as_str()) else {
                        continue;
                    };
                    let target = reference.target.as_str();
                    let found = definitions.contains_key(target)
                        || (type_name.as_str() == idea
                            && index
                                .symbols_of(advisor_idea)
                                .is_some_and(|advisor| advisor.contains_key(target)))
                        || ((type_name.as_str() == focus || type_name.as_str() == shared_focus)
                            && (index.symbols_of(focus).is_some_and(|focus_definitions| {
                                focus_definitions.contains_key(target)
                            }) || index
                                .symbols_of(shared_focus)
                                .is_some_and(|shared| shared.contains_key(target))));
                    if found {
                        continue;
                    }
                    let diagnostic = Diagnostic::warning(
                        Code::UndefinedReference,
                        format!(
                            "undefined {type_name} `{}` ({} occurrence(s))",
                            reference.target, reference.count
                        ),
                        reference.site,
                    );
                    diagnostics.push(with_case_suggestion(
                        diagnostic,
                        case_suggestion(definitions, reference.target.as_str()),
                    ));
                }
                RefKind::StateId => {
                    let Some(states) = index.symbols_of(state) else {
                        continue;
                    };
                    if !states.contains_key(reference.target.as_str()) {
                        diagnostics.push(Diagnostic::warning(
                            Code::UndefinedReference,
                            format!("undefined state id `{}`", reference.target),
                            reference.site,
                        ));
                    }
                }
                RefKind::Localisation => {
                    let Some(keys) = index.symbols_of("localisation") else {
                        continue;
                    };
                    if !keys.contains_key(reference.target.as_str()) {
                        let other_languages: Vec<&str> = index
                            .localisation_languages
                            .iter()
                            .filter(|(language, values)| {
                                !language.as_str().eq_ignore_ascii_case("english")
                                    && values.contains(reference.target.as_str())
                            })
                            .map(|(language, _)| language.as_str())
                            .collect();
                        if !other_languages.is_empty() {
                            diagnostics.push(Diagnostic::warning(
                                Code::MissingEnglishLocalisation,
                                format!(
                                    "localisation key `{}` is missing in English (defined in: {})",
                                    reference.target,
                                    other_languages.join(", ")
                                ),
                                reference.site,
                            ));
                            continue;
                        }
                        let diagnostic = Diagnostic::warning(
                            Code::UndefinedLocalisation,
                            format!(
                                "undefined localisation key `{}` ({} occurrence(s))",
                                reference.target, reference.count
                            ),
                            reference.site,
                        )
                        .with_missing_localisation(reference.target.clone(), Vec::new());
                        diagnostics.push(with_case_suggestion(
                            diagnostic,
                            case_suggestion(keys, reference.target.as_str()),
                        ));
                    }
                }
                RefKind::Gfx => {
                    if !reference.target.as_str().starts_with("GFX_") {
                        continue;
                    }
                    let Some(sprites) = index.symbols_of("gfx") else {
                        continue;
                    };
                    let mut found = sprites.contains_key(reference.target.as_str());
                    if !found && let Some(base) = reference.target.as_str().strip_suffix("_small") {
                        // The engine derives a `_small` variant from a base sprite; the
                        // derived name need not exist in any `.gfx` file.
                        found = sprites.contains_key(base);
                    }
                    if !found {
                        let diagnostic = Diagnostic::warning(
                            Code::UndefinedSprite,
                            format!(
                                "undefined GFX sprite `{}` ({} occurrence(s))",
                                reference.target, reference.count
                            ),
                            reference.site,
                        );
                        diagnostics.push(with_case_suggestion(
                            diagnostic,
                            case_suggestion(sprites, reference.target.as_str()),
                        ));
                    }
                }
                RefKind::Enum(enum_name) => {
                    let Some(values) = context.schema.enums.get(enum_name.as_str()) else {
                        if let Some(valid) =
                            complex_enum_contains(context, enum_name, reference.target.as_str())
                            && !valid
                        {
                            diagnostics.push(Diagnostic::warning(
                                Code::UndefinedReference,
                                format!(
                                    "`{}` is not a valid value of complex enum `{enum_name}`",
                                    reference.target
                                ),
                                reference.site,
                            ));
                        }
                        continue;
                    };
                    // Placeholder enum lists (`TODO`) and the DLC enum, which lags new
                    // releases in the pinned config, are open by construction.
                    if enum_name.as_str() == dlc
                        || values
                            .iter()
                            .any(|value| value.as_str().starts_with("TODO"))
                    {
                        continue;
                    }
                    if reference.target.as_str().starts_with("TODO") {
                        continue;
                    }
                    if !values
                        .iter()
                        .any(|value| value.as_str() == reference.target.as_str())
                    {
                        // CWTools enums name content the base game ships (equipment
                        // archetypes, advisor roles, ...). A mod that adds such content
                        // defines the name elsewhere in the project, and the engine resolves
                        // it by name, so a defined symbol is a valid value even though the
                        // pinned config's list cannot know about it.
                        if defined_in_project(context.index, reference.target.as_str()) {
                            continue;
                        }
                        diagnostics.push(Diagnostic::warning(
                            Code::UndefinedReference,
                            format!(
                                "`{}` is not a valid value of enum `{enum_name}`",
                                reference.target
                            ),
                            reference.site,
                        ));
                    }
                }
                RefKind::Variable => {}
            }
        }
    }
}

/// Appends the case-correction hint and records the replacement for fixers.
fn with_case_suggestion(mut diagnostic: Diagnostic, suggestion: Option<Name>) -> Diagnostic {
    if let Some(candidate) = suggestion {
        diagnostic.message.push_str(&format!(
            "; did you mean `{candidate}`? (identifier case differs)"
        ));
        diagnostic = diagnostic.with_suggestion(candidate, true);
    }
    diagnostic
}

fn case_suggestion(
    definitions: &indexmap::IndexMap<Name, Vec<SymbolLoc>>,
    target: &str,
) -> Option<Name> {
    definitions
        .keys()
        .find(|candidate| candidate.as_str().eq_ignore_ascii_case(target))
        .cloned()
}

/// Resolves a complex enum's allowed values through the project index.
///
/// Values extracted from the files each declaration's own `path` and `name` rule select are
/// authoritative: they are what the project actually declares, so a target missing from such
/// a set is a real error. Only when the index has no extracted set for the enum (a hand-built
/// schema, or definitions without a usable rule) does the older path-to-content-type guess
/// run; when that guess finds nothing the enum is treated as open instead of guessing.
fn complex_enum_contains(
    context: &CheckContext<'_>,
    enum_name: &Name,
    target: &str,
) -> Option<bool> {
    let declared = context.schema.complex_enums.get(enum_name.as_str())?;
    if let Some(values) = context.index.complex_enum_values.get(enum_name.as_str())
        && !values.is_empty()
    {
        return Some(complex_enum_accepts(values, target));
    }
    let mut candidates: Vec<Name> = Vec::new();
    for definition in declared {
        let path = normalize_enum_path(definition.path.as_str());
        if let Some(exact) = context.schema.types.iter().find_map(|(name, type_def)| {
            (normalize_enum_path(type_def.path.as_str()) == path).then(|| name.clone())
        }) && !candidates.contains(&exact)
        {
            candidates.push(exact);
        }
    }
    // Complex enums such as `country_tags` are also sourced from a sibling directory
    // (`common/country_tag_aliases`); fall back to the singular stem of the enum name.
    let stem = enum_name
        .as_str()
        .trim_end_matches('s')
        .to_ascii_lowercase();
    if !stem.is_empty() {
        for (name, _) in &context.schema.types {
            let type_name = name.as_str().to_ascii_lowercase();
            if (stem.contains(&type_name) || type_name.contains(&stem))
                && !candidates.iter().any(|candidate| candidate == name)
            {
                candidates.push(name.clone());
            }
        }
    }
    for candidate in candidates {
        if let Some(definitions) = context.index.symbols_of(candidate.as_str()) {
            return Some(definitions.contains_key(target));
        }
    }
    None
}

/// Type-shaped values the engine resolves at run time rather than by literal name.
fn expression_value(value: &str) -> bool {
    value.contains('.') || value.contains(':') || value.contains('@') || value.contains('$')
}

/// Membership in a complex enum's extracted value set.
///
/// The engine resolves tag-like values case-insensitively and also accepts run-time scope
/// expressions in tag positions (`ROOT.tag`, saved event targets and variables such as
/// `occupied_country`, an uppercase variable name, ...). A literal three-letter tag that is
/// not in the set is a typo and stays reported; other complex enums are matched exactly.
fn complex_enum_accepts(values: &std::collections::BTreeSet<Name>, target: &str) -> bool {
    if values.contains(target) {
        return true;
    }
    let tag_count = values
        .iter()
        .filter(|value| tag_like_value(value.as_str()))
        .count();
    // Tag sets also carry a few alias/block names; require a clear tag majority. Mods add
    // tags containing digits (`D01`, ...), so a tag is `[A-Z][A-Z0-9]{2}`, not only letters.
    let tag_like = tag_count * 10 >= values.len() * 9;
    if !tag_like {
        return false;
    }
    if target.len() == 3
        && values
            .iter()
            .any(|value| value.as_str().eq_ignore_ascii_case(target))
    {
        return true;
    }
    expression_value(target) || target.len() != 3 || target.contains('_')
}

/// True for a three-character country tag the engine accepts (`PAN`, `D01`, ...).
fn tag_like_value(value: &str) -> bool {
    let bytes = value.as_bytes();
    bytes.len() == 3
        && bytes[0].is_ascii_uppercase()
        && bytes[1..]
            .iter()
            .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit())
}

/// Whether the project defines a symbol with this name under any content type.
fn defined_in_project(index: &tpd_index::ContentDb, target: &str) -> bool {
    index
        .symbols
        .values()
        .any(|definitions| definitions.contains_key(target))
}

fn normalize_enum_path(path: &str) -> String {
    path.trim()
        .strip_prefix("game/")
        .unwrap_or(path.trim())
        .trim_end_matches('/')
        .replace('\\', "/")
}
