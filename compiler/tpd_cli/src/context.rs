//! Project, schema, session and index loading shared by commands.

use std::io::Write;
use std::path::{Path, PathBuf};

use tpd_config::{CwtDatabase, Provenance, Schema, generate};
use tpd_index::{ContentDb, IndexWork, build};
use tpd_project::{Project, RealFiles, load_project as load_project_impl};
use tpd_session::{IndexedSession, ResolvedSession, Session, SessionOptions, SessionStats};

use crate::cache::Cache;
use crate::cli::ProjectArgs;
use crate::error::CliError;

/// Loads the project and prints its warnings to `err`.
pub(crate) fn load_project(args: &ProjectArgs, err: &mut dyn Write) -> Result<Project, CliError> {
    let project = load_project_impl(&args.request())?;
    for warning in &project.warnings {
        let _ = writeln!(err, "warning: {warning}");
    }
    Ok(project)
}

/// Loads or generates the schema.
pub(crate) fn load_schema(args: &ProjectArgs, cache: &Cache) -> Result<Schema, CliError> {
    args.require_schema_source()?;
    if let Some(path) = &args.schema {
        let text = read_text(path)?;
        return Schema::from_json(&text).map_err(|source| CliError::Json {
            path: path.clone(),
            source,
        });
    }
    let config = args
        .config
        .as_deref()
        .ok_or_else(|| CliError::usage("`--config <DIR>` is required"))?;
    generated_schema(config, args.lock.as_deref(), cache)
}

/// Opens a session with the requested run options.
pub(crate) fn open_session(
    args: &ProjectArgs,
    cache: &Cache,
    err: &mut dyn Write,
    options: SessionOptions,
) -> Result<Session, CliError> {
    args.require_schema_source()?;
    let project = load_project(args, err)?;
    let schema = load_schema(args, cache)?;
    Ok(Session::open(project, schema, options))
}

/// Builds (or loads from the content-addressed cache) the content index of a session.
pub(crate) fn index_session(session: Session, cache: &Cache) -> Result<IndexedSession, CliError> {
    let key = crate::cache::index_key(session.schema(), session.project());
    if let Some(index) = cache.load::<ContentDb>("index", &key) {
        return Ok(session.index_with(index, IndexWork::default()));
    }
    let indexed = session.index(&RealFiles)?;
    cache.store("index", &key, indexed.index());
    Ok(indexed)
}

/// Resolves an indexed session, reading through the operating system filesystem.
pub(crate) fn resolve_session(indexed: IndexedSession) -> Result<ResolvedSession, CliError> {
    Ok(indexed.resolve_with(&RealFiles)?)
}

/// Prints indexing statistics to `err` when `TYPEPDX_STATS` is set.
pub(crate) fn print_index_stats(work: &IndexWork, err: &mut dyn Write) {
    if std::env::var_os("TYPEPDX_STATS").is_none() {
        return;
    }
    let _ = writeln!(
        err,
        "stats: index parses={} reads={} bytes={}",
        work.parses, work.reads, work.bytes
    );
}

/// Prints run statistics to `err` when `TYPEPDX_STATS` is set.
pub(crate) fn print_stats(stats: &SessionStats, err: &mut dyn Write) {
    if std::env::var_os("TYPEPDX_STATS").is_none() {
        return;
    }
    let _ = writeln!(
        err,
        "stats: index parses={} reads={} bytes={} | resolve parses={} script_files={} lowers={} bytes={} | callgraph files={} | dataflow files={}",
        stats.index.parses,
        stats.index.reads,
        stats.index.bytes,
        stats.resolve.parses,
        stats.resolve.script_files,
        stats.resolve.lowers,
        stats.resolve.bytes,
        stats.callgraph_files,
        stats.dataflow_files
    );
}

/// Generates a schema from a CWTools config directory, using the cache when possible.
pub(crate) fn generated_schema(
    config: &Path,
    lock: Option<&Path>,
    cache: &Cache,
) -> Result<Schema, CliError> {
    let key = crate::cache::schema_key(config, lock);
    if let Some(schema) = cache.load::<Schema>("schema", &key) {
        return Ok(schema);
    }
    let schema = generate_schema(config, lock)?;
    cache.store("schema", &key, &schema);
    Ok(schema)
}

/// Generates a schema without consulting the cache.
pub(crate) fn generate_schema(config: &Path, lock: Option<&Path>) -> Result<Schema, CliError> {
    let database = CwtDatabase::load_dir(config)?;
    let provenance = match lock {
        Some(lock) => Provenance::from_lock(lock)?,
        None => Provenance {
            repo: String::new(),
            commit: String::new(),
            pinned_at: String::new(),
        },
    };
    Ok(generate(&database, provenance))
}

/// Builds (or loads) the content index without a session.
pub(crate) fn build_index(
    project: &Project,
    schema: &Schema,
    cache: &Cache,
) -> Result<ContentDb, CliError> {
    let key = crate::cache::index_key(schema, project);
    if let Some(index) = cache.load::<ContentDb>("index", &key) {
        return Ok(index);
    }
    let index = build(project, schema)?;
    cache.store("index", &key, &index);
    Ok(index)
}

/// Reads a project file's bytes by project-relative path.
pub(crate) fn read_bytes_from_project(
    project: &Project,
    relative: &tpd_span::Name,
) -> Result<Vec<u8>, CliError> {
    let Some(file) = project
        .overlay
        .effective_files()
        .iter()
        .find(|file| file.relative == *relative)
    else {
        return Err(CliError::usage(format!(
            "file `{relative}` is not in the project"
        )));
    };
    read_bytes(&file.path)
}

/// Reads a file as UTF-8 text.
pub(crate) fn read_text(path: &Path) -> Result<String, CliError> {
    std::fs::read_to_string(path).map_err(|source| CliError::Io {
        path: path.to_path_buf(),
        source,
    })
}

/// Reads a file as bytes.
pub(crate) fn read_bytes(path: &Path) -> Result<Vec<u8>, CliError> {
    std::fs::read(path).map_err(|source| CliError::Io {
        path: path.to_path_buf(),
        source,
    })
}

/// Writes text, creating parent directories.
pub(crate) fn write_text(path: &PathBuf, text: &str) -> Result<(), CliError> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent).map_err(|source| CliError::Write {
            path: parent.to_path_buf(),
            source,
        })?;
    }
    std::fs::write(path, text).map_err(|source| CliError::Write {
        path: path.clone(),
        source,
    })
}

/// Writes pretty JSON, creating parent directories.
pub(crate) fn write_json(path: &PathBuf, value: &serde_json::Value) -> Result<(), CliError> {
    let text = serde_json::to_string_pretty(value)?;
    write_text(path, &format!("{text}\n"))
}

/// Prints a line, ignoring broken-pipe style failures.
pub(crate) fn line(out: &mut dyn Write, text: impl AsRef<str>) {
    let _ = writeln!(out, "{}", text.as_ref());
}
