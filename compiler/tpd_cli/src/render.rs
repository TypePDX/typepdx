//! Rendering helpers for text and JSON reports.

use std::collections::{BTreeMap, HashMap};

use serde_json::{Value, json};
use tpd_check::{CheckReport, Diagnostic};

pub(crate) use crate::context::line;
use tpd_config::Schema;
use tpd_index::ContentDb;
use tpd_project::{Project, WorldSpace};
use tpd_resolve::ResolvedProject;
use tpd_span::{LineIndex, Name};

/// Project section shared by reports.
#[must_use]
pub(crate) fn project_value(project: &Project) -> Value {
    json!({
        "game_version": project.world.game_version.as_ref().map(Name::as_str).unwrap_or(""),
        "enabled_mods": project.world.enabled_mods.iter().map(Name::as_str).collect::<Vec<_>>(),
        "disabled_dlcs": project.world.disabled_dlcs.iter().map(Name::as_str).collect::<Vec<_>>(),
        "warnings": project.warnings.iter().map(Name::as_str).collect::<Vec<_>>(),
        "layers": project.layer_labels().iter().map(|label| label.as_str()).collect::<Vec<_>>(),
    })
}

/// Schema section shared by reports.
#[must_use]
pub(crate) fn schema_value(schema: &Schema) -> Value {
    let digest = schema
        .summary()
        .map(|summary| summary.digest)
        .unwrap_or_default();
    json!({
        "commit": schema.provenance.commit,
        "pinned_at": schema.provenance.pinned_at,
        "digest": digest,
        "types": schema.types.len(),
    })
}

/// Index section shared by reports.
#[must_use]
pub(crate) fn index_value(project: &Project, index: &ContentDb) -> Value {
    let mut counts: Vec<(&str, usize)> = index.type_counts();
    counts.sort_by(|left, right| right.1.cmp(&left.1).then_with(|| left.0.cmp(right.0)));
    json!({
        "stats": {
            "files_parsed": index.stats.files_parsed,
            "files_with_syntax_errors": index.stats.files_with_syntax_errors,
            "definitions": index.stats.definitions,
            "types_with_definitions": index.stats.types_with_definitions,
            "duplicates": index.duplicates.len(),
        },
        "counts": counts
            .iter()
            .map(|(type_name, count)| json!([type_name, count]))
            .collect::<Vec<_>>(),
        "duplicates": index
            .duplicates
            .iter()
            .map(|duplicate| {
                json!({
                    "type": duplicate.type_name,
                    "name": duplicate.name,
                    "first": file_path(project, duplicate.first.site),
                    "duplicate": file_path(project, duplicate.duplicate.site),
                })
            })
            .collect::<Vec<_>>(),
    })
}

/// Project-relative path of a file handle.
#[must_use]
pub(crate) fn file_path(project: &Project, site: tpd_span::FileSpan) -> &str {
    project
        .files()
        .get(site.file)
        .map_or("", |file| file.relative.as_str())
}

/// Layer label of a file handle.
#[must_use]
pub(crate) fn file_layer(project: &Project, site: tpd_span::FileSpan) -> &str {
    project
        .files()
        .get(site.file)
        .and_then(|file| project.layer_label(file.layer))
        .map_or("unknown", Name::as_str)
}

/// Resolution section shared by reports.
#[must_use]
pub(crate) fn resolve_value(resolved: &ResolvedProject) -> Value {
    let unknown: Vec<Value> = resolved
        .unknown_calls
        .iter()
        .map(|call| {
            json!({
                "name": call.name,
                "context": match call.context {
                    tpd_hir::Context::Effect => "effect",
                    tpd_hir::Context::Trigger => "trigger",
                    tpd_hir::Context::Data => "data",
                },
                "count": call.count,
            })
        })
        .collect();
    let scopes: Vec<Value> = resolved
        .scope_violations
        .iter()
        .map(|violation| {
            json!({
                "name": violation.name,
                "scope": violation.scope,
                "accepted": violation.accepted_scopes.iter().map(Name::as_str).collect::<Vec<_>>(),
            })
        })
        .collect();
    let references: Vec<Value> = resolved
        .references
        .iter()
        .map(|reference| {
            json!({
                "kind": reference.kind.label(),
                "target": reference.target,
                "count": reference.count,
            })
        })
        .collect();
    json!({
        "stats": {
            "files_parsed": resolved.stats.files_parsed,
            "files_with_syntax_errors": resolved.stats.files_with_syntax_errors,
            "effect_calls": resolved.stats.effect_calls,
            "trigger_calls": resolved.stats.trigger_calls,
            "scripted_calls": resolved.stats.scripted_calls,
            "unknown_calls": resolved.stats.unknown_calls,
            "references": resolved.stats.references,
            "scope_violations": resolved.stats.scope_violations,
        },
        "unknown": unknown,
        "scope_violations": scopes,
        "references": references,
    })
}

/// Worlds section of the check report.
#[must_use]
pub(crate) fn worlds_value(world: Option<&WorldSpace>) -> Value {
    match world {
        Some(world) => json!({
            "dimensions": world.dimensions.len(),
            "dynamic": world.dynamic_count(),
            "configurations": world.world_count().to_string(),
        }),
        None => Value::Null,
    }
}

/// Builds a SARIF 2.1.0 document from a check JSON report.
#[must_use]
pub(crate) fn sarif_from_report(report: &Value) -> Value {
    let diagnostics = report
        .get("diagnostics")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut rules: BTreeMap<String, Value> = BTreeMap::new();
    let mut results = Vec::new();
    for diagnostic in diagnostics {
        let code = diagnostic
            .get("code")
            .and_then(Value::as_str)
            .unwrap_or("TPD0000");
        let level = match diagnostic.get("severity").and_then(Value::as_str) {
            Some("error") => "error",
            _ => "warning",
        };
        rules.entry(code.to_owned()).or_insert_with(|| {
            json!({
                "id": code,
                "name": code,
                "shortDescription": { "text": code },
            })
        });
        let file = diagnostic
            .get("file")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let line = diagnostic.get("line").and_then(Value::as_u64).unwrap_or(1);
        let column = diagnostic
            .get("column")
            .and_then(Value::as_u64)
            .unwrap_or(1);
        results.push(json!({
            "ruleId": code,
            "level": level,
            "message": {
                "text": diagnostic.get("message").and_then(Value::as_str).unwrap_or_default(),
            },
            "locations": [{
                "physicalLocation": {
                    "artifactLocation": { "uri": file },
                    "region": {
                        "startLine": line,
                        "startColumn": column,
                        "endLine": line,
                        "endColumn": column,
                    }
                }
            }]
        }));
    }
    json!({
        "$schema": "https://json.schemastore.org/sarif-2.1.0.json",
        "version": "2.1.0",
        "runs": [{
            "tool": {
                "driver": {
                    "name": "TypePDX",
                    "version": env!("CARGO_PKG_VERSION"),
                    "informationUri": "https://github.com/TypePDX/typepdx",
                    "rules": rules.into_values().collect::<Vec<_>>(),
                }
            },
            "results": results,
        }]
    })
}
#[must_use]
pub(crate) fn check_report_value(
    project: &Project,
    schema: &Schema,
    index: &ContentDb,
    resolved: &ResolvedProject,
    report: &CheckReport,
    world: Option<&WorldSpace>,
    line_indices: &mut HashMap<tpd_span::FileId, LineIndex>,
) -> Value {
    let by_code: BTreeMap<String, usize> = report
        .stats
        .by_code
        .iter()
        .map(|(code, count)| (code.as_str().to_owned(), *count))
        .collect();
    let diagnostics: Vec<Value> = report
        .diagnostics
        .iter()
        .map(|diagnostic| {
            let location = diagnostic_location(project, diagnostic, line_indices);
            json!({
                "file": location.path,
                "line": location.line,
                "column": location.column,
                "start": diagnostic.span().start(),
                "end": diagnostic.span().end(),
                "layer": location.layer,
                "code": diagnostic.code.map_or("", tpd_check::Code::as_str),
                "severity": diagnostic.severity.label(),
                "message": diagnostic.message,
            })
        })
        .collect();
    json!({
        "project": project_value(project),
        "schema": schema_value(schema),
        "worlds": worlds_value(world),
        "stats": {
            "index": index_value(project, index)["stats"].clone(),
            "resolve": resolve_value(resolved)["stats"].clone(),
            "check": {
                "errors": report.stats.errors,
                "warnings": report.stats.warnings,
                "by_code": by_code,
            },
        },
        "diagnostics": diagnostics,
    })
}

/// Renders a diagnostic line using a cached per-file line index.
#[must_use]
pub(crate) fn diagnostic_line(
    project: &Project,
    diagnostic: &Diagnostic,
    line_indices: &mut HashMap<tpd_span::FileId, LineIndex>,
) -> String {
    let location = diagnostic_location(project, diagnostic, line_indices);
    diagnostic.render_at(&location.path, location.line, location.column)
}

/// Path, layer and one-based position a diagnostic prints as.
///
/// Project-file diagnostics resolve their handle through the file table; standalone sources
/// print their own label at the first byte position, because the CLI has no line index for
/// them.
struct DiagnosticLocation {
    path: String,
    layer: String,
    line: u32,
    column: u32,
}

fn diagnostic_location(
    project: &Project,
    diagnostic: &Diagnostic,
    line_indices: &mut HashMap<tpd_span::FileId, LineIndex>,
) -> DiagnosticLocation {
    match diagnostic.file_span() {
        Some(site) => {
            let lines = line_index(project, site.file, line_indices);
            let position = lines.line_column(site.span.start());
            DiagnosticLocation {
                path: file_path(project, site).to_owned(),
                layer: file_layer(project, site).to_owned(),
                line: position.line,
                column: position.column,
            }
        }
        None => DiagnosticLocation {
            path: diagnostic
                .name()
                .map_or_else(String::new, |name| name.as_str().to_owned()),
            layer: "standalone".to_owned(),
            line: 1,
            column: 1,
        },
    }
}

fn line_index<'a>(
    project: &Project,
    file: tpd_span::FileId,
    line_indices: &'a mut HashMap<tpd_span::FileId, LineIndex>,
) -> &'a LineIndex {
    line_indices.entry(file).or_insert_with(|| {
        let content = project
            .files()
            .get(file)
            .and_then(|entry| std::fs::read(&entry.path).ok())
            .and_then(|bytes| String::from_utf8(bytes).ok())
            .unwrap_or_default();
        LineIndex::new(&content)
    })
}
