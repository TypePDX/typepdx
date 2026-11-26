//! One owner for a TypePDX analysis run.
//!
//! The pipeline is ordered and each stage produces what the next one reads, so the session
//! encodes that order in the type system:
//!
//! ```text
//! Session ──index──▶ IndexedSession ──resolve──▶ ResolvedSession
//! ```
//!
//! A stage owns what it produces and hands the whole run forward by value; later stages
//! borrow `&ResolvedSession` and never read project files or parse trees except through the
//! [`tpd_project::FileReader`] they were given. Indexing parses every indexed file once, and
//! resolution parses the script files once and reuses those trees for both walker passes and
//! for the call graph/dataflow scan, so a full run costs two parses per script file instead
//! of the four to six independent stages used to pay.
//!
//! The session deliberately does not retain syntax trees after a stage returns: resolution
//! drops its parse map before handing out [`ResolvedSession`], keeping peak memory bounded
//! by one stage.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use thiserror::Error;
use tpd_config::Schema;
use tpd_index::{ContentDb, IndexError, IndexWork};
use tpd_project::{FileKind, FileReader, Project, RealFiles, WorldSpace};
use tpd_resolve::{
    CallGraphReport, DataflowReport, ResolveError, ResolvedProject, analyze_dataflow_cached,
    build_call_graph_cached, resolve_project_cached,
};
use tpd_span::{FileId, Name};
use tpd_syntax::{Parse, parse_pdx};

/// Failure while opening, indexing or resolving a session.
#[derive(Debug, Error)]
pub enum SessionError {
    /// A project file could not be read.
    #[error("cannot read project file `{}`: {source}", path.display())]
    Io {
        /// Absolute path that could not be read.
        path: PathBuf,
        /// Underlying I/O error.
        #[source]
        source: std::io::Error,
    },
    /// A file handle does not belong to the loaded project.
    #[error("file handle {0:?} is not part of the project")]
    UnknownFile(FileId),
    /// The content index could not be built.
    #[error(transparent)]
    Index(#[from] IndexError),
    /// Resolution failed.
    #[error(transparent)]
    Resolve(#[from] ResolveError),
    /// The project model could not be built.
    #[error(transparent)]
    Project(#[from] tpd_project::ProjectError),
}

/// Options that change what a run collects.
#[derive(Debug, Clone, Default)]
pub struct SessionOptions {
    /// Restrict resolution to these project-relative files (the index stays complete).
    pub include: Option<HashSet<Name>>,
    /// Also collect variable/event-target dataflow facts.
    pub dataflow: bool,
}

/// Work performed by the resolution stage.
#[derive(Debug, Clone, Copy, Default, Eq, PartialEq)]
pub struct ResolveWork {
    /// Script files parsed for resolution (and reused by the call graph/dataflow).
    pub script_files: usize,
    /// Parses performed by the resolution stage.
    pub parses: usize,
    /// Files lowered and walked in the content pass.
    pub lowers: usize,
    /// Bytes read while loading script trees.
    pub bytes: usize,
}

/// Counters for one run.
#[derive(Debug, Clone, Copy, Default, Eq, PartialEq)]
pub struct SessionStats {
    /// Indexing work.
    pub index: IndexWork,
    /// Resolution work.
    pub resolve: ResolveWork,
    /// Script files scanned by the call graph.
    pub callgraph_files: usize,
    /// Script files scanned by dataflow, when enabled.
    pub dataflow_files: usize,
}

/// A project and its schema, before any stage has run.
#[derive(Debug)]
pub struct Session {
    project: Project,
    schema: Schema,
    options: SessionOptions,
}

impl Session {
    /// Opens a session over a loaded project and generated schema.
    #[must_use]
    pub fn open(project: Project, schema: Schema, options: SessionOptions) -> Self {
        Self {
            project,
            schema,
            options,
        }
    }

    /// Loaded project.
    #[must_use]
    pub const fn project(&self) -> &Project {
        &self.project
    }

    /// Generated schema.
    #[must_use]
    pub const fn schema(&self) -> &Schema {
        &self.schema
    }

    /// Run options.
    #[must_use]
    pub const fn options(&self) -> &SessionOptions {
        &self.options
    }

    /// Builds the content index, parsing each indexed file once.
    ///
    /// # Errors
    ///
    /// Fails when a selected file cannot be read.
    pub fn index(self, reader: &dyn FileReader) -> Result<IndexedSession, SessionError> {
        let (index, work) = {
            let indexer = tpd_index::Indexer::new(&self.schema);
            indexer.index_files_with(self.project.files().files(), reader)?
        };
        Ok(IndexedSession {
            session: self,
            index,
            index_work: work,
        })
    }

    /// Builds an indexed session from a content-addressed cache entry.
    #[must_use]
    pub fn index_with(self, index: ContentDb, work: IndexWork) -> IndexedSession {
        IndexedSession {
            session: self,
            index,
            index_work: work,
        }
    }
}

/// A session with the content index built.
#[derive(Debug)]
pub struct IndexedSession {
    session: Session,
    index: ContentDb,
    index_work: IndexWork,
}

impl IndexedSession {
    /// The base session.
    #[must_use]
    pub const fn session(&self) -> &Session {
        &self.session
    }

    /// Loaded project.
    #[must_use]
    pub const fn project(&self) -> &Project {
        self.session.project()
    }

    /// Generated schema.
    #[must_use]
    pub const fn schema(&self) -> &Schema {
        self.session.schema()
    }

    /// Content index.
    #[must_use]
    pub const fn index(&self) -> &ContentDb {
        &self.index
    }

    /// Indexing work.
    #[must_use]
    pub const fn index_work(&self) -> IndexWork {
        self.index_work
    }

    /// Parses a single project file on demand, for editing commands that only touch a few
    /// files after indexing.
    ///
    /// # Errors
    ///
    /// Fails when the file cannot be read.
    pub fn parse_file(&self, file: FileId, reader: &dyn FileReader) -> Result<Parse, SessionError> {
        let entry = self
            .session
            .project
            .files()
            .get(file)
            .ok_or(SessionError::UnknownFile(file))?;
        let bytes = reader
            .read(&entry.path)
            .map_err(|source| SessionError::Io {
                path: entry.path.clone(),
                source,
            })?;
        Ok(parse_pdx(&bytes))
    }

    /// Resolves the project through the operating system filesystem.
    ///
    /// # Errors
    ///
    /// Fails when a script file cannot be read.
    pub fn resolve(self) -> Result<ResolvedSession, SessionError> {
        self.resolve_with(&RealFiles)
    }

    /// Resolves the project and collects the derived facts the checker and reports consume.
    ///
    /// The resolution stage parses every script file once, reuses those trees for both
    /// walker passes and for the call graph/dataflow scan, then drops them before returning.
    ///
    /// # Errors
    ///
    /// Fails when a script file cannot be read.
    pub fn resolve_with(self, reader: &dyn FileReader) -> Result<ResolvedSession, SessionError> {
        let project = &self.session.project;
        let schema = &self.session.schema;
        let (parses, mut work) = load_script_trees(project, reader)?;
        let resolved = resolve_project_cached(
            project,
            schema,
            &self.index,
            &parses,
            self.session.options.include.as_ref(),
        )?;
        work.lowers = resolved.stats.files_parsed;
        let callgraph = build_call_graph_cached(project, schema, &self.index, &parses, reader)?;
        let dataflow = if self.session.options.dataflow {
            Some(analyze_dataflow_cached(
                project,
                schema,
                &self.index,
                &parses,
                reader,
            )?)
        } else {
            None
        };
        let world = WorldSpace::from_project(project, schema)?;
        Ok(ResolvedSession {
            session: self,
            resolved,
            callgraph,
            dataflow,
            world,
            resolve_work: work,
        })
    }
}

/// A session with resolution and the derived analyses.
#[derive(Debug)]
pub struct ResolvedSession {
    session: IndexedSession,
    resolved: ResolvedProject,
    callgraph: CallGraphReport,
    dataflow: Option<DataflowReport>,
    world: WorldSpace,
    resolve_work: ResolveWork,
}

impl ResolvedSession {
    /// The indexed session.
    #[must_use]
    pub const fn indexed(&self) -> &IndexedSession {
        &self.session
    }

    /// The base session.
    #[must_use]
    pub const fn session(&self) -> &Session {
        self.session.session()
    }

    /// Loaded project.
    #[must_use]
    pub const fn project(&self) -> &Project {
        self.session.project()
    }

    /// Generated schema.
    #[must_use]
    pub const fn schema(&self) -> &Schema {
        self.session.schema()
    }

    /// Content index.
    #[must_use]
    pub const fn index(&self) -> &ContentDb {
        self.session.index()
    }

    /// Resolution facts.
    #[must_use]
    pub const fn resolution(&self) -> &ResolvedProject {
        &self.resolved
    }

    /// Scripted call graph.
    #[must_use]
    pub const fn callgraph(&self) -> &CallGraphReport {
        &self.callgraph
    }

    /// Dataflow facts, when the run requested them.
    #[must_use]
    pub const fn dataflow(&self) -> Option<&DataflowReport> {
        self.dataflow.as_ref()
    }

    /// World configuration space.
    #[must_use]
    pub const fn world(&self) -> &WorldSpace {
        &self.world
    }

    /// Run statistics.
    #[must_use]
    pub fn stats(&self) -> SessionStats {
        SessionStats {
            index: self.session.index_work,
            resolve: self.resolve_work,
            callgraph_files: self.callgraph.files,
            dataflow_files: self.dataflow.as_ref().map_or(0, |report| report.files),
        }
    }
}

/// Loads and parses every script file once, for the resolution stage.
fn load_script_trees(
    project: &Project,
    reader: &dyn FileReader,
) -> Result<(HashMap<FileId, Parse>, ResolveWork), SessionError> {
    let mut parses = HashMap::new();
    let mut work = ResolveWork::default();
    for file in project.files().files() {
        if file.kind != FileKind::PdxScript {
            continue;
        }
        let bytes = reader.read(&file.path).map_err(|source| SessionError::Io {
            path: file.path.clone(),
            source,
        })?;
        work.script_files = work.script_files.saturating_add(1);
        work.parses = work.parses.saturating_add(1);
        work.bytes = work.bytes.saturating_add(bytes.len());
        parses.insert(file.id, parse_pdx(&bytes));
    }
    Ok((parses, work))
}
