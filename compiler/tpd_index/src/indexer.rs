//! Indexer: dispatches effective project files to the extractors.

use tpd_config::{Schema, TypeDef};
use tpd_project::{EffectiveFile, FileReader, Project, RealFiles};
use tpd_syntax::parse_pdx;

use crate::extract::{ExtractContext, Extractor};
use crate::extractors::{
    GfxExtractor, LocalisationExtractor, SchemaExtractor, supports_type as schema_supports_type,
};
use crate::{ComplexEnumExtractor, ContentDb, IndexError, IndexWork};

/// Builds a [`ContentDb`] from a project or an explicit effective file set.
pub struct Indexer<'a> {
    extractors: Vec<Box<dyn Extractor + 'a>>,
}

impl<'a> Indexer<'a> {
    /// Creates an indexer for a schema.
    #[must_use]
    pub fn new(schema: &'a Schema) -> Self {
        let extractors: Vec<Box<dyn Extractor + 'a>> = vec![
            Box::new(SchemaExtractor::new(schema)),
            Box::new(ComplexEnumExtractor::new(schema)),
            Box::new(LocalisationExtractor::new()),
            Box::new(GfxExtractor::new()),
        ];
        Self { extractors }
    }

    /// Indexes the effective files of a loaded project.
    ///
    /// # Errors
    ///
    /// Fails when a selected file cannot be read.
    pub fn index(&self, project: &Project) -> Result<ContentDb, IndexError> {
        self.index_files(project.files().files())
    }

    /// Indexes an explicit effective file set.
    ///
    /// # Errors
    ///
    /// Fails when a selected file cannot be read.
    pub fn index_files(&self, files: &[EffectiveFile]) -> Result<ContentDb, IndexError> {
        Ok(self.index_files_with(files, &RealFiles)?.0)
    }

    /// Indexes a file set, reading through an injected [`FileReader`] and reporting the work.
    ///
    /// Each selected file is read and parsed exactly once; every matching extractor receives
    /// the same tree. This is the entry point used by `tpd_session`, which adds the work to
    /// its run statistics.
    ///
    /// # Errors
    ///
    /// Fails when a selected file cannot be read.
    pub fn index_files_with(
        &self,
        files: &[EffectiveFile],
        reader: &dyn FileReader,
    ) -> Result<(ContentDb, IndexWork), IndexError> {
        let mut database = ContentDb::default();
        let mut work = IndexWork::default();
        for file in files {
            let relative = file.relative.as_str();
            let matched = self
                .extractors
                .iter()
                .any(|extractor| extractor.matches(relative));
            if !matched {
                continue;
            }
            let bytes = reader.read(&file.path).map_err(|source| IndexError::Io {
                path: file.path.clone(),
                source,
            })?;
            work.files = work.files.saturating_add(1);
            work.reads = work.reads.saturating_add(1);
            work.bytes = work.bytes.saturating_add(bytes.len());
            let parse = parse_pdx(&bytes);
            work.parses = work.parses.saturating_add(1);
            // Several extractors can share one file (a schema type and a complex enum may
            // both scan it), so counting happens here, where the parse happens once. Only
            // script files feed the syntax statistics: localisation, gfx and complex-enum
            // scans also parse resource files that are not PDX script.
            let script_source = self
                .extractors
                .iter()
                .any(|extractor| extractor.is_script_source() && extractor.matches(relative));
            if script_source {
                database.stats.files_parsed = database.stats.files_parsed.saturating_add(1);
            }
            if !parse.errors().is_empty() {
                work.syntax_error_files = work.syntax_error_files.saturating_add(1);
                if script_source {
                    database.stats.files_with_syntax_errors =
                        database.stats.files_with_syntax_errors.saturating_add(1);
                }
            }
            for extractor in &self.extractors {
                if !extractor.matches(relative) {
                    continue;
                }
                let mut context = ExtractContext {
                    file: file.id,
                    relative: &file.relative,
                    parse: &parse,
                    database: &mut database,
                };
                extractor.extract(&mut context)?;
            }
        }
        database.finish_stats();
        Ok((database, work))
    }
}

/// Builds the content database for a loaded project.
///
/// # Errors
///
/// Fails when a project file cannot be read.
pub fn build(project: &Project, schema: &Schema) -> Result<ContentDb, IndexError> {
    Indexer::new(schema).index(project)
}

/// Builds the content database from an explicit effective file set.
///
/// # Errors
///
/// Fails when a selected file cannot be read.
pub fn build_from_files(files: &[EffectiveFile], schema: &Schema) -> Result<ContentDb, IndexError> {
    Indexer::new(schema).index_files(files)
}

/// Whether an index type is available for a schema definition rule.
#[must_use]
pub fn supports_type(definition: &TypeDef) -> bool {
    schema_supports_type(definition)
}
