//! Generated schema tables.
//!
//! [`generate`] converts a [`CwtDatabase`](crate::cwt::CwtDatabase) into a [`Schema`]. The
//! result is deterministic for a given database and provenance: table order follows CWTools
//! config order, all names are shared [`Name`](tpd_span::Name) values, and the summary
//! digest is computed over the canonical JSON serialisation.

mod generate;
mod index;
mod tables;

pub use generate::generate;
pub use index::{AtomRule, SchemaIndex, ScopeId, ScopeSet, WellKnown};
pub use tables::{
    Cardinality, ComplexEnumDef, EffectOverload, FieldScope, LinkDef, ModifierDef, Provenance,
    RuleBlock, RuleField, RuleShape, Schema, SchemaStats, SchemaSummary, ScopeDef, Severity,
    SourceLoc, TriggerOverload, TypeDef, TypeSubtype, is_wildcard_key, wildcard_key_matches,
};

impl Schema {
    /// Looks up all accepted forms for an effect name.
    #[must_use]
    pub fn effect(&self, name: &str) -> Option<&[EffectOverload]> {
        self.effects.get(name).map(Vec::as_slice)
    }

    /// Looks up all accepted forms for a trigger name.
    #[must_use]
    pub fn trigger(&self, name: &str) -> Option<&[TriggerOverload]> {
        self.triggers.get(name).map(Vec::as_slice)
    }

    /// Serialises the schema as pretty JSON.
    ///
    /// # Errors
    ///
    /// Returns the serialisation error; schema types are always serialisable, so this is a
    /// formality that keeps the API panic-free.
    pub fn to_json_pretty(&self) -> serde_json::Result<String> {
        serde_json::to_string_pretty(self)
    }

    /// Deserialises a schema from JSON.
    ///
    /// # Errors
    ///
    /// Returns the serde error for malformed JSON.
    pub fn from_json(text: &str) -> serde_json::Result<Self> {
        serde_json::from_str(text)
    }

    /// Stable summary: provenance, counts and a BLAKE3-256 digest of the JSON form.
    ///
    /// # Errors
    ///
    /// Returns the serialisation error; see [`Schema::to_json_pretty`].
    pub fn summary(&self) -> serde_json::Result<SchemaSummary> {
        let bytes = serde_json::to_vec(self)?;
        Ok(SchemaSummary {
            provenance: self.provenance.clone(),
            stats: self.stats,
            digest: blake3::hash(&bytes).to_hex().to_string(),
        })
    }
}

impl Provenance {
    /// Loads the pinned CWTools revision from a `cwtools.lock` file.
    ///
    /// # Errors
    ///
    /// Fails when the lock file cannot be read or parsed.
    pub fn from_lock(path: &std::path::Path) -> Result<Self, crate::ConfigError> {
        let text = std::fs::read_to_string(path).map_err(|source| crate::ConfigError::Io {
            path: path.to_path_buf(),
            source,
        })?;
        let lock: LockFile = toml::from_str(&text).map_err(|source| crate::ConfigError::Toml {
            path: path.to_path_buf(),
            source,
        })?;
        Ok(Self {
            repo: lock.repo,
            commit: lock.commit,
            pinned_at: lock.pinned_at,
        })
    }
}

#[derive(serde::Deserialize)]
struct LockFile {
    repo: String,
    commit: String,
    pinned_at: String,
}
