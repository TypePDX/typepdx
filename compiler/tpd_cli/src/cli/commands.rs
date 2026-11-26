//! Argument types for every subcommand.

use std::path::PathBuf;

use clap::{Args, Subcommand, ValueEnum};
use tpd_syntax::FormatStyle;

use super::project::ProjectArgs;

/// `parse` arguments.
#[derive(Debug, Args)]
pub struct ParseArgs {
    /// Files to parse.
    #[arg(required = true)]
    pub files: Vec<PathBuf>,
    /// Parse as CWTools config.
    #[arg(long)]
    pub cwt: bool,
    /// Print the CST.
    #[arg(long)]
    pub tree: bool,
    /// Print the token stream.
    #[arg(long)]
    pub tokens: bool,
}

/// `verify` arguments.
#[derive(Debug, Args)]
pub struct VerifyArgs {
    /// Files to verify.
    #[arg(required = true)]
    pub files: Vec<PathBuf>,
    /// Verify as CWTools config.
    #[arg(long)]
    pub cwt: bool,
}

/// `cwt` arguments.
#[derive(Debug, Args)]
pub struct CwtArgs {
    /// CWTools config files.
    #[arg(required = true)]
    pub files: Vec<PathBuf>,
    /// Print the CST.
    #[arg(long)]
    pub tree: bool,
}

/// `schema` arguments.
#[derive(Debug, Args)]
pub struct SchemaArgs {
    /// CWTools `Config/` directory.
    #[arg(long)]
    pub config: PathBuf,
    /// CWTools pin file.
    #[arg(long)]
    pub lock: Option<PathBuf>,
    /// Write the full schema JSON.
    #[arg(long)]
    pub out: Option<PathBuf>,
    /// Write the summary JSON.
    #[arg(long)]
    pub summary: Option<PathBuf>,
    /// Ignore and do not write cache entries.
    #[arg(long)]
    pub no_cache: bool,
}

/// `index` arguments.
#[derive(Debug, Args)]
pub struct IndexArgs {
    /// Project options.
    #[command(flatten)]
    pub project: ProjectArgs,
    /// Write the JSON report.
    #[arg(long)]
    pub out: Option<PathBuf>,
    /// Print this many types (`0` prints all).
    #[arg(long, default_value_t = 20)]
    pub top: usize,
}

/// `resolve` arguments.
#[derive(Debug, Args)]
pub struct ResolveArgs {
    /// Project options.
    #[command(flatten)]
    pub project: ProjectArgs,
    /// Write the JSON report.
    #[arg(long)]
    pub out: Option<PathBuf>,
    /// Print this many entries per table (`0` prints all).
    #[arg(long, default_value_t = 20)]
    pub top: usize,
}

/// `check` arguments.
#[derive(Debug, Args)]
pub struct CheckArgs {
    /// Project options.
    #[command(flatten)]
    pub project: ProjectArgs,
    /// Promote warnings to errors.
    #[arg(long)]
    pub strict: bool,
    /// Enable argument shape checks (TPD1004).
    #[arg(long)]
    pub strict_shapes: bool,
    /// Accept an unknown call name (repeatable).
    #[arg(long)]
    pub allow: Vec<String>,
    /// Promote a diagnostic code or group to an error (repeatable).
    #[arg(long)]
    pub deny: Vec<String>,
    /// Write the JSON report.
    #[arg(long)]
    pub out: Option<PathBuf>,
    /// Print this many diagnostics (`0` prints all).
    #[arg(long, default_value_t = 40)]
    pub limit: usize,
    /// Write a SARIF 2.1.0 report.
    #[arg(long)]
    pub sarif: Option<PathBuf>,
    /// Extra analyses to run (repeatable).
    #[arg(long, value_enum)]
    pub analysis: Vec<AnalysisKind>,
    /// Report only diagnostics that are not present in this baseline report.
    #[arg(long)]
    pub baseline: Option<PathBuf>,
    /// Restrict reporting to a layer scope.
    #[arg(long, value_enum, default_value_t = LayerScope::All)]
    pub scope: LayerScope,
}

/// Optional analyses that `check` can run.
#[derive(Debug, Clone, Copy, Eq, PartialEq, ValueEnum)]
pub enum AnalysisKind {
    /// Variable/event-target dataflow (`TPD4001`/`TPD4002`).
    Dataflow,
    /// DLC-gated symbols used without a `has_dlc` guard (`TPD3009`).
    #[value(name = "dlc-gate")]
    DlcGate,
}

/// Layer scope for reporting.
#[derive(Debug, Clone, Copy, Eq, PartialEq, ValueEnum)]
pub enum LayerScope {
    /// All layers.
    All,
    /// Only mod-provided files.
    Mods,
    /// Only base game and DLC files.
    Vanilla,
}

impl LayerScope {
    /// Stable label used in cache keys and diagnostics.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Mods => "mods",
            Self::Vanilla => "vanilla",
        }
    }
}

/// `worlds` arguments.
#[derive(Debug, Args)]
pub struct WorldsArgs {
    /// Project options.
    #[command(flatten)]
    pub project: ProjectArgs,
    /// Print this many game rules (`0` prints all).
    #[arg(long, default_value_t = 50)]
    pub limit: usize,
}

/// `jump-table` arguments.
#[derive(Debug, Args)]
pub struct JumpTableArgs {
    /// Project options (schema required; game optional).
    #[command(flatten)]
    pub project: ProjectArgs,
    /// Output table path.
    #[arg(long, default_value = "target/jump_table.json")]
    pub out: PathBuf,
    /// Output summary path.
    #[arg(long)]
    pub summary_out: Option<PathBuf>,
    /// Compare the summary digest with a committed file.
    #[arg(long)]
    pub verify: Option<PathBuf>,
}

/// `cfg` arguments.
#[derive(Debug, Args)]
pub struct CfgArgs {
    /// Scripted effect name.
    #[arg(long)]
    pub effect: String,
    /// Project options.
    #[command(flatten)]
    pub project: ProjectArgs,
    /// Output format.
    #[arg(long, value_enum, default_value_t = CfgFormat::Dot)]
    pub format: CfgFormat,
    /// Write the graph to a file instead of stdout.
    #[arg(long)]
    pub out: Option<PathBuf>,
}

/// CFG output format.
#[derive(Debug, Clone, Copy, Eq, PartialEq, ValueEnum)]
pub enum CfgFormat {
    /// Graphviz DOT.
    Dot,
    /// JSON graph.
    Json,
}

/// `dataflow` arguments.
#[derive(Debug, Args)]
pub struct DataflowArgs {
    /// Project options.
    #[command(flatten)]
    pub project: ProjectArgs,
    /// Print this many issues.
    #[arg(long, default_value_t = 40)]
    pub limit: usize,
    /// Write the JSON report.
    #[arg(long)]
    pub out: Option<PathBuf>,
}

/// `reachability` arguments.
#[derive(Debug, Args)]
pub struct ReachabilityArgs {
    /// Project options (schema not required).
    #[command(flatten)]
    pub project: ProjectArgs,
    /// Print this many unreachable focuses.
    #[arg(long, default_value_t = 40)]
    pub limit: usize,
    /// Write the JSON report.
    #[arg(long)]
    pub out: Option<PathBuf>,
}

/// `format` arguments.
#[derive(Debug, Args)]
pub struct FormatArgs {
    /// Files to format.
    #[arg(required = true)]
    pub files: Vec<PathBuf>,
    /// Check only; exit 1 when a file would change.
    #[arg(long)]
    pub check: bool,
    /// Rewrite files in place.
    #[arg(long)]
    pub write: bool,
    /// Indentation style.
    #[arg(long, value_enum, default_value_t = StyleArg::Tabs)]
    pub style: StyleArg,
}

/// Indentation style argument.
#[derive(Debug, Clone, Copy, Eq, PartialEq, ValueEnum)]
pub enum StyleArg {
    /// Tabs.
    Tabs,
    /// Two spaces.
    #[value(name = "2spaces")]
    Spaces2,
    /// Four spaces.
    #[value(name = "4spaces")]
    Spaces4,
}

impl StyleArg {
    /// Maps to the formatter style.
    #[must_use]
    pub const fn style(self) -> FormatStyle {
        match self {
            Self::Tabs => FormatStyle::Tabs,
            Self::Spaces2 => FormatStyle::Spaces2,
            Self::Spaces4 => FormatStyle::Spaces4,
        }
    }
}

/// `patch` arguments.
#[derive(Debug, Args)]
pub struct PatchArgs {
    /// Patch spec JSON.
    #[arg(long)]
    pub spec: PathBuf,
    /// Project options.
    #[command(flatten)]
    pub project: ProjectArgs,
    /// Output directory (default `target/patched`).
    #[arg(long)]
    pub out: Option<PathBuf>,
    /// Report only; write nothing.
    #[arg(long)]
    pub dry_run: bool,
    /// Format resulting files.
    #[arg(long)]
    pub format: bool,
    /// Write the JSON report.
    #[arg(long)]
    pub json_out: Option<PathBuf>,
}

/// `codegen` arguments.
#[derive(Debug, Args)]
pub struct CodegenArgs {
    /// Codegen spec JSON.
    #[arg(long)]
    pub spec: PathBuf,
    /// Project options.
    #[command(flatten)]
    pub project: ProjectArgs,
    /// Output directory (default `target/generated`).
    #[arg(long)]
    pub out: Option<PathBuf>,
    /// Check generated content without writing.
    #[arg(long)]
    pub check: bool,
    /// Restrict to named generators.
    #[arg(long = "only")]
    pub only: Vec<String>,
    /// Write the JSON report.
    #[arg(long)]
    pub json_out: Option<PathBuf>,
}

/// `build` arguments.
#[derive(Debug, Args)]
pub struct BuildArgs {
    /// `.tpd` file or directory.
    #[arg(long)]
    pub src: PathBuf,
    /// Project options.
    #[command(flatten)]
    pub project: ProjectArgs,
    /// Output directory (default `target/tpd-build`).
    #[arg(long)]
    pub out: Option<PathBuf>,
    /// Game-rule assignment for `slice` (`RULE=OPTION`), repeatable.
    #[arg(long)]
    pub world: Vec<String>,
    /// Enabled DLC name for `has_dlc` guards, repeatable.
    #[arg(long)]
    pub dlc: Vec<String>,
    /// Check generated files instead of writing them.
    #[arg(long)]
    pub check: bool,
}

/// `rename` arguments.
#[derive(Debug, Args)]
pub struct RenameArgs {
    /// Content kind.
    #[arg(value_enum)]
    pub kind: RenameKindArg,
    /// Current name.
    pub old: String,
    /// New name.
    pub new: String,
    /// Project options.
    #[command(flatten)]
    pub project: ProjectArgs,
    /// Write modified copies to the output directory.
    #[arg(long)]
    pub write: bool,
    /// Output directory used with `--write` (default `target/renamed`).
    #[arg(long)]
    pub out: Option<PathBuf>,
    /// Write the JSON plan.
    #[arg(long)]
    pub json_out: Option<PathBuf>,
}

/// Rename kinds accepted on the command line.
#[derive(Debug, Clone, Copy, Eq, PartialEq, ValueEnum)]
pub enum RenameKindArg {
    /// Focus id.
    Focus,
    /// Idea id.
    Idea,
    /// Event id.
    Event,
    /// Character id.
    Character,
    /// Technology id.
    Technology,
    /// Decision id.
    Decision,
    /// Country/global flag name.
    Flag,
    /// Localisation key.
    LocKey,
}

impl RenameKindArg {
    /// Maps to the editing crate kind.
    #[must_use]
    pub const fn kind(self) -> tpd_edit::RenameKind {
        match self {
            Self::Focus => tpd_edit::RenameKind::Focus,
            Self::Idea => tpd_edit::RenameKind::Idea,
            Self::Event => tpd_edit::RenameKind::Event,
            Self::Character => tpd_edit::RenameKind::Character,
            Self::Technology => tpd_edit::RenameKind::Technology,
            Self::Decision => tpd_edit::RenameKind::Decision,
            Self::Flag => tpd_edit::RenameKind::Flag,
            Self::LocKey => tpd_edit::RenameKind::LocKey,
        }
    }
}

/// `fix` arguments.
#[derive(Debug, Args)]
pub struct FixArgs {
    /// Project options.
    #[command(flatten)]
    pub project: ProjectArgs,
    /// Restrict to fix kinds (repeatable; default all).
    #[arg(long, value_enum)]
    pub only: Vec<FixKind>,
    /// Output directory used with `--write` (default `target/fixed`).
    #[arg(long)]
    pub out: Option<PathBuf>,
    /// Write fixes to the output directory instead of only previewing them.
    #[arg(long)]
    pub write: bool,
    /// Write the JSON report.
    #[arg(long)]
    pub json_out: Option<PathBuf>,
    /// Print this many preview lines (`0` prints all).
    #[arg(long, default_value_t = 40)]
    pub limit: usize,
}

/// Kinds of machine-applicable fixes.
#[derive(Debug, Clone, Copy, Eq, PartialEq, ValueEnum, Ord, PartialOrd)]
pub enum FixKind {
    /// Correct identifier case using the checker's suggestion.
    Case,
    /// Generate missing English localisation keys.
    Loc,
    /// Insert `allow-next` suppression comments.
    Suppress,
}

/// `callgraph` arguments.
#[derive(Debug, Args)]
pub struct CallGraphArgs {
    /// Project options.
    #[command(flatten)]
    pub project: ProjectArgs,
    /// Print only dead definitions.
    #[arg(long)]
    pub dead_only: bool,
    /// Print this many entries (`0` prints all).
    #[arg(long, default_value_t = 40)]
    pub limit: usize,
    /// Write the JSON report.
    #[arg(long)]
    pub out: Option<PathBuf>,
}

/// `explain` arguments.
#[derive(Debug, Args)]
pub struct ExplainArgs {
    /// Effect, trigger, type, enum, value set, complex enum or modifier name.
    pub name: String,
    /// Project options (only the schema source is required).
    #[command(flatten)]
    pub project: ProjectArgs,
}

/// `cache` arguments.
#[derive(Debug, Args)]
pub struct CacheArgs {
    /// Action to perform.
    #[command(subcommand)]
    pub action: CacheAction,
    /// Cache directory (default `.typepdx/cache` or `TYPEPDX_CACHE_DIR`).
    #[arg(long)]
    pub dir: Option<PathBuf>,
}

/// Cache subcommands.
#[derive(Debug, Clone, Copy, Eq, PartialEq, Subcommand)]
pub enum CacheAction {
    /// Print cache entries per namespace.
    Status,
    /// Delete all cache entries.
    Clean,
}
