//! Scope interning, alias canonicalisation and `is_subscope_of` closure.

use std::collections::{BTreeSet, HashMap};

use tpd_span::Name;

use crate::schema::Schema;

use super::{ScopeId, ScopeSet};

/// Lowercased scope tokens of one CWTools scope string.
///
/// `{ country state }` expands to two tokens like the resolver's `expand_scope`; a plain
/// alias such as `country` expands to itself.
fn expand_scope_members(scope: &str) -> Vec<String> {
    let trimmed = scope.trim();
    if let Some(inner) = trimmed
        .strip_prefix('{')
        .and_then(|inner| inner.strip_suffix('}'))
    {
        return inner
            .split_whitespace()
            .map(str::to_ascii_lowercase)
            .filter(|member| !member.is_empty())
            .collect();
    }
    vec![trimmed.to_ascii_lowercase()]
}

/// Canonical scope name for each alias: the first declared alias of a scope definition.
///
/// Alias spellings (`project`/`special_project`, `unit_leader`/`unitleader`) must resolve to
/// one id, otherwise a call annotated with one spelling rejects the other.
pub(super) fn scope_aliases(schema: &Schema) -> HashMap<Name, Name> {
    let mut aliases: HashMap<Name, Name> = HashMap::new();
    for definition in schema.scopes.values() {
        let Some(canonical) = definition.aliases.first() else {
            continue;
        };
        let canonical = Name::new(canonical.as_str().trim().to_ascii_lowercase());
        aliases.insert(canonical.clone(), canonical.clone());
        for alias in &definition.aliases {
            aliases.insert(
                Name::new(alias.as_str().trim().to_ascii_lowercase()),
                canonical.clone(),
            );
        }
    }
    aliases
}

/// Canonical name of `scope`; unknown names keep their lowercased spelling.
fn canonical_scope(aliases: &HashMap<Name, Name>, scope: &str) -> String {
    let lower = scope.trim().to_ascii_lowercase();
    aliases
        .get(lower.as_str())
        .map_or(lower.clone(), |canonical| canonical.as_str().to_owned())
}

/// Interns every scope name the schema mentions: canonical table aliases plus effect/trigger
/// scopes.
///
/// Names are sorted before ids are assigned so the numbering does not depend on table order.
pub(super) fn collect_scope_names(
    schema: &Schema,
    aliases: &HashMap<Name, Name>,
) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    for definition in schema.scopes.values() {
        for alias in &definition.aliases {
            insert_scope_name(&mut names, &canonical_scope(aliases, alias.as_str()));
        }
    }
    for overloads in schema.effects.values() {
        for overload in overloads {
            for scope in &overload.scopes {
                for member in expand_scope_members(scope.as_str()) {
                    insert_scope_name(&mut names, &canonical_scope(aliases, &member));
                }
            }
        }
    }
    for overloads in schema.triggers.values() {
        for overload in overloads {
            for scope in &overload.scopes {
                for member in expand_scope_members(scope.as_str()) {
                    insert_scope_name(&mut names, &canonical_scope(aliases, &member));
                }
            }
        }
    }
    names
}

fn insert_scope_name(names: &mut BTreeSet<String>, scope: &str) {
    let trimmed = scope.trim();
    if !trimmed.is_empty() && !trimmed.eq_ignore_ascii_case("any") {
        names.insert(trimmed.to_ascii_lowercase());
    }
}

/// Expands one overload's scope list into a set.
///
/// An empty annotation expands to no members, which the resolver accepts as "any"; the same
/// applies when a member is the literal `any`. An empty expansion therefore becomes
/// [`ScopeSet::any`].
pub(super) fn scope_set(
    scopes: &HashMap<Name, ScopeId>,
    aliases: &HashMap<Name, Name>,
    raw_scopes: &[Name],
) -> ScopeSet {
    let mut set = ScopeSet::empty();
    let mut members = 0_usize;
    let mut unrestricted = false;
    for raw in raw_scopes {
        for member in expand_scope_members(raw.as_str()) {
            if member.is_empty() {
                continue;
            }
            members = members.saturating_add(1);
            if member == "any" {
                unrestricted = true;
            } else if let Some(id) = scopes.get(canonical_scope(aliases, &member).as_str()) {
                set.insert(*id);
            }
        }
    }
    if unrestricted || members == 0 {
        ScopeSet::any()
    } else {
        set
    }
}

/// Transitive `is_subscope_of` closure: scope id to every enclosing scope id.
///
/// The pinned config is a small hierarchy (only `character` has a parent), but cycles would
/// be possible in a hand-built schema, so each walk tracks visited ids.
pub(super) fn scope_super_scopes(
    schema: &Schema,
    scopes: &HashMap<Name, ScopeId>,
    aliases: &HashMap<Name, Name>,
) -> HashMap<ScopeId, Vec<ScopeId>> {
    let mut direct: HashMap<ScopeId, Vec<ScopeId>> = HashMap::new();
    for definition in schema.scopes.values() {
        let Some(alias) = definition.aliases.first() else {
            continue;
        };
        let canonical = canonical_scope(aliases, alias.as_str());
        let Some(id) = scopes.get(canonical.as_str()) else {
            continue;
        };
        for parent in &definition.is_subscope_of {
            let key = canonical_scope(aliases, parent.as_str());
            if let Some(parent_id) = scopes.get(key.as_str()) {
                direct.entry(*id).or_default().push(*parent_id);
            }
        }
    }
    let mut super_scopes: HashMap<ScopeId, Vec<ScopeId>> = HashMap::new();
    for id in direct.keys().copied().collect::<Vec<_>>() {
        let mut visited: Vec<ScopeId> = Vec::new();
        let mut stack: Vec<ScopeId> = direct.get(&id).cloned().unwrap_or_default();
        while let Some(candidate) = stack.pop() {
            if candidate == id || visited.contains(&candidate) {
                continue;
            }
            visited.push(candidate);
            stack.extend(direct.get(&candidate).into_iter().flatten().copied());
        }
        visited.sort_by_key(|scope| scope.index());
        visited.dedup();
        super_scopes.insert(id, visited);
    }
    super_scopes
}
