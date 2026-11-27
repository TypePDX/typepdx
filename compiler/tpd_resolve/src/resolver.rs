//! Project resolution driver.
//!
//! Resolution runs two passes over the effective project files. The tree-selection pass
//! records the guards under which focus trees are loaded; the content pass lowers HIR,
//! collects calls/references/flags/focus nodes and finally derives the statistics.
//!
//! A caller that already parsed the project (the session, or a cache) hands the trees in
//! through [`resolve_project_cached`], so both passes share one parse per file.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use thiserror::Error;
use tpd_config::{RuleShape, Schema, TypeDef, TypeSubtype, is_wildcard_key};
use tpd_hir::{Context as HirContext, Lowerer, Scope, ScopeShape};
use tpd_index::ContentDb;
use tpd_project::Project;
use tpd_span::{FileId, Name};
use tpd_syntax::{AstNode, Parse, SourceFile, Statement, parse_pdx};

use crate::walk::{Collector, Pass, Walker, WalkerConfig};

/// Failure reading a project file during resolution.
#[derive(Debug, Error)]
pub enum ResolveError {
    /// A project file could not be read.
    #[error("cannot read project file `{}`: {source}", path.display())]
    Io {
        /// Absolute path.
        path: PathBuf,
        /// Underlying I/O error.
        #[source]
        source: std::io::Error,
    },
}

/// Resolves a loaded project.
///
/// # Errors
///
/// Fails only when a project file cannot be read.
pub fn resolve_project(
    project: &Project,
    schema: &Schema,
    index: &ContentDb,
) -> Result<crate::ResolvedProject, ResolveError> {
    resolve_project_filtered(project, schema, index, None)
}

/// Resolves a project, optionally restricting HIR lowering to selected files.
///
/// The index is always built from the whole project; `include` only narrows which files are
/// lowered and walked. `typepdx build --check` uses this to validate generated files quickly.
///
/// # Errors
///
/// Fails when a selected project file cannot be read.
pub fn resolve_project_filtered(
    project: &Project,
    schema: &Schema,
    index: &ContentDb,
    include: Option<&HashSet<Name>>,
) -> Result<crate::ResolvedProject, ResolveError> {
    resolve_with(project, schema, index, include, None)
}

/// Resolves a project reusing syntax trees parsed by an earlier stage.
///
/// Both resolution passes need the same trees; a session that already parsed the script
/// files hands them over instead of paying for another read and parse per pass.
///
/// # Errors
///
/// Fails when a selected file has no cached tree and cannot be read.
pub fn resolve_project_cached(
    project: &Project,
    schema: &Schema,
    index: &ContentDb,
    parses: &HashMap<FileId, Parse>,
    include: Option<&HashSet<Name>>,
) -> Result<crate::ResolvedProject, ResolveError> {
    resolve_with(project, schema, index, include, Some(parses))
}

fn resolve_with(
    project: &Project,
    schema: &Schema,
    index: &ContentDb,
    include: Option<&HashSet<Name>>,
    parses: Option<&HashMap<FileId, Parse>>,
) -> Result<crate::ResolvedProject, ResolveError> {
    let scripted_effects = symbol_set(index, "scripted_effect");
    let scripted_triggers = symbol_set(index, "scripted_trigger");
    let scope_blocks = scope_blocks(index);
    let lowerer = Lowerer::new(schema, &scripted_effects, &scripted_triggers)
        .with_scope_blocks(&scope_blocks);
    let inputs = ResolveInputs {
        project,
        schema,
        index,
        lowerer: &lowerer,
        starts_by_file: starts_by_file(index),
        parses,
    };
    let mut collector = Collector {
        definition_types: definition_types(index, schema),
        ..Collector::default()
    };
    inputs.run(
        Pass::Trees,
        &mut collector,
        include,
        &crate::guard::TreeConditions::new(),
    )?;
    // The content pass needs the tree-selection conditions; taking them out of the collector
    // lets the walker share an immutable map while the collector keeps accumulating facts.
    let tree_conditions = std::mem::take(&mut collector.tree_conditions);
    inputs.run(Pass::Content, &mut collector, include, &tree_conditions)?;
    let mut resolved = collector.resolved;
    resolved.stats.unknown_calls = resolved.unknown_calls.len();
    resolved.stats.references = resolved.references.len();
    resolved.stats.scope_violations = resolved.scope_violations.len();
    resolved.stats.cardinality_violations = resolved.cardinality_violations.len();
    resolved.stats.value_issues = resolved.value_issues.len();
    resolved.stats.dlc_uses = resolved.dlc_uses.len();
    Ok(resolved)
}

/// Maps definition byte starts to their `(type, name)` for cardinality checks.
fn definition_types(index: &ContentDb, schema: &Schema) -> HashMap<(FileId, u32), (Name, Name)> {
    let mut map = HashMap::new();
    for (type_name, definitions) in &index.symbols {
        let Some(type_def) = schema.types.get(type_name.as_str()) else {
            continue;
        };
        // `type_per_file` types are defined by the file itself; their site is not a
        // statement, so there is no definition body to validate.
        if type_def.type_per_file {
            continue;
        }
        for (name, locations) in definitions {
            for location in locations {
                map.entry((location.site.file, location.site.span.start()))
                    .or_insert_with(|| (type_name.clone(), name.clone()));
            }
        }
    }
    map
}

struct ResolveInputs<'a, 'l> {
    project: &'a Project,
    schema: &'a Schema,
    index: &'a ContentDb,
    lowerer: &'l Lowerer<'l>,
    starts_by_file: HashMap<FileId, HashSet<u32>>,
    parses: Option<&'a HashMap<FileId, Parse>>,
}

impl ResolveInputs<'_, '_> {
    fn run(
        &self,
        pass: Pass,
        collector: &mut Collector,
        include: Option<&HashSet<Name>>,
        trees: &crate::guard::TreeConditions,
    ) -> Result<(), ResolveError> {
        let empty_starts = HashSet::new();
        for file in self.project.files().files() {
            let relative = &file.relative;
            if !relative.as_str().ends_with(".txt") {
                continue;
            }
            if include.is_some_and(|include| !include.contains(relative.as_str())) {
                continue;
            }
            let data_starts = self.starts_by_file.get(&file.id).unwrap_or(&empty_starts);
            if let Some(parse) = self.parses.and_then(|parses| parses.get(&file.id)) {
                self.walk_file(file, parse, pass, collector, data_starts, trees);
                continue;
            }
            let bytes = std::fs::read(&file.path).map_err(|source| ResolveError::Io {
                path: file.path.clone(),
                source,
            })?;
            let parse = parse_pdx(&bytes);
            self.walk_file(file, &parse, pass, collector, data_starts, trees);
        }
        Ok(())
    }

    fn walk_file(
        &self,
        file: &tpd_project::EffectiveFile,
        parse: &Parse,
        pass: Pass,
        collector: &mut Collector,
        data_starts: &HashSet<u32>,
        trees: &crate::guard::TreeConditions,
    ) {
        if pass == Pass::Content {
            collector.resolved.stats.files_parsed =
                collector.resolved.stats.files_parsed.saturating_add(1);
            if !parse.errors().is_empty() {
                collector.resolved.stats.files_with_syntax_errors = collector
                    .resolved
                    .stats
                    .files_with_syntax_errors
                    .saturating_add(1);
            }
        }
        let Some(source) = SourceFile::cast(parse.syntax()) else {
            return;
        };
        let root_context = root_context_for(file.relative.as_str());
        // Definition bodies carry no call signature; their field scope annotations come
        // from the content type's rule plus the subtypes the definition body matches.
        let definition_shapes =
            definition_scope_shapes(&source, file.id, &collector.definition_types, self.schema);
        let hir = self.lowerer.lower_source_with_scope_shapes(
            &source,
            root_context,
            data_starts,
            &definition_shapes,
        );
        let mut walker = Walker::new(
            WalkerConfig {
                schema: self.schema,
                index: self.index,
                pass,
                trees,
            },
            collector,
            file.id,
            &file.relative,
            &hir,
        );
        walker.walk_items(hir.roots(), None, false, &tpd_project::Clause::default());
    }
}

fn root_context_for(relative: &str) -> HirContext {
    if relative.contains("common/scripted_effects/") {
        HirContext::Effect
    } else if relative.contains("common/scripted_triggers/") {
        HirContext::Trigger
    } else {
        HirContext::Data
    }
}

/// Scope shapes of the definitions in one file, keyed by definition byte start.
///
/// A definition body selects its subtypes by the keys it uses (`subtype[state_targeted]`
/// declares `state_target = ...`) and `## only_if_not` excludes a subtype when a sibling
/// matched. Only the selected subtype rules contribute their field scope annotations, which
/// keeps `target_trigger`-style keys from merging the country- and state-targeted variants.
fn definition_scope_shapes(
    source: &SourceFile,
    file: FileId,
    definitions: &HashMap<(FileId, u32), (Name, Name)>,
    schema: &Schema,
) -> HashMap<u32, ScopeShape> {
    let mut shapes: HashMap<u32, ScopeShape> = HashMap::new();
    for element in source.syntax().descendants() {
        let Some(statement) = Statement::cast(element) else {
            continue;
        };
        let start = u32::from(statement.syntax().text_range().start());
        let Some((type_name, _)) = definitions.get(&(file, start)) else {
            continue;
        };
        let Some(type_def) = schema.types.get(type_name.as_str()) else {
            continue;
        };
        let keys = definition_keys(&statement);
        let shape = matched_scope_shape(type_def, &keys);
        if !shape.is_empty() {
            shapes.insert(start, shape);
        }
    }
    shapes
}

/// Top-level field keys of a definition body, lowercased.
fn definition_keys(statement: &Statement) -> HashSet<String> {
    statement
        .block()
        .map(|block| {
            block
                .statements()
                .filter_map(|child| child.key_token())
                .map(|token| token.text().to_ascii_lowercase())
                .collect()
        })
        .unwrap_or_default()
}

fn matched_scope_shape(type_def: &TypeDef, keys: &HashSet<String>) -> ScopeShape {
    let mut shape = ScopeShape::from_rule(&type_def.rule);
    let key_matched: Vec<usize> = type_def
        .subtypes
        .iter()
        .enumerate()
        .filter(|(_, subtype)| subtype_matches_keys(type_def, subtype, keys))
        .map(|(index, _)| index)
        .collect();
    let matched_names: HashSet<String> = key_matched
        .iter()
        .map(|index| type_def.subtypes[*index].name.as_str().to_ascii_lowercase())
        .collect();
    for (index, subtype) in type_def.subtypes.iter().enumerate() {
        let excluded = subtype
            .only_if_not
            .iter()
            .any(|name| matched_names.contains(&name.as_str().to_ascii_lowercase()));
        if excluded {
            continue;
        }
        // Field-less subtypes only carry flags/scope pushes; they contribute no annotations
        // but merging them is harmless and keeps the rule simple.
        if key_matched.contains(&index) || subtype_field_keys(&subtype.rule).is_empty() {
            shape.merge(ScopeShape::from_rule(&subtype.rule));
        }
    }
    shape
}

fn subtype_matches_keys(type_def: &TypeDef, subtype: &TypeSubtype, keys: &HashSet<String>) -> bool {
    // Only keys no other subtype declares identify a subtype. Subtype rule fragments repeat
    // shared fields (`visible`, `target_trigger`), and matching on those would select the
    // state-targeted decision fragment for every country-targeted decision.
    let mut counts: HashMap<String, usize> = HashMap::new();
    for other in &type_def.subtypes {
        for key in subtype_field_keys(&other.rule) {
            *counts.entry(key).or_insert(0) += 1;
        }
    }
    let base_keys: HashSet<String> = subtype_field_keys(&type_def.rule).into_iter().collect();
    let distinctive = subtype
        .type_key_filter
        .iter()
        .map(|filter| filter.as_str().to_ascii_lowercase())
        .chain(subtype_field_keys(&subtype.rule).into_iter().filter(|key| {
            counts.get(key).is_some_and(|count| *count == 1) && !base_keys.contains(key)
        }));
    distinctive.into_iter().any(|key| keys.contains(&key))
}

/// Literal top-level field keys declared by a subtype rule.
fn subtype_field_keys(shape: &RuleShape) -> Vec<String> {
    let RuleShape::Block(block) = shape else {
        return Vec::new();
    };
    block
        .fields
        .iter()
        .filter(|field| !is_wildcard_key(field.key.as_str()))
        .map(|field| field.key.as_str().to_ascii_lowercase())
        .collect()
}

fn symbol_set(index: &ContentDb, type_name: &str) -> HashSet<Name> {
    index
        .symbols_of(type_name)
        .map_or_else(HashSet::new, |definitions| {
            definitions.keys().cloned().collect()
        })
}

/// Definition ids that introduce a scope (`character_id = { ... }`).
fn scope_blocks(index: &ContentDb) -> HashMap<Name, Scope> {
    const SCOPE_BLOCK_TYPES: &[(&str, &str)] = &[
        ("character", "character"),
        ("unit_leader", "unit_leader"),
        ("operative", "operative"),
        (
            "military_industrial_organization",
            "military_industrial_organization",
        ),
    ];
    let mut blocks = HashMap::new();
    for (type_name, scope_name) in SCOPE_BLOCK_TYPES {
        if let Some(definitions) = index.symbols_of(type_name) {
            for name in definitions.keys() {
                blocks
                    .entry(name.clone())
                    .or_insert_with(|| Scope::known(*scope_name));
            }
        }
    }
    blocks
}

fn starts_by_file(index: &ContentDb) -> HashMap<FileId, HashSet<u32>> {
    let mut starts: HashMap<FileId, HashSet<u32>> = HashMap::new();
    for definitions in index.symbols.values() {
        for locations in definitions.values() {
            for location in locations {
                starts
                    .entry(location.site.file)
                    .or_default()
                    .insert(location.site.span.start());
            }
        }
    }
    starts
}
