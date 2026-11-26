//! Top-level command line and subcommand list.

use clap::{Parser, Subcommand};

use super::commands::{
    BuildArgs, CacheArgs, CallGraphArgs, CfgArgs, CheckArgs, CodegenArgs, CwtArgs, DataflowArgs,
    ExplainArgs, FixArgs, FormatArgs, IndexArgs, JumpTableArgs, ParseArgs, PatchArgs,
    ReachabilityArgs, RenameArgs, ResolveArgs, SchemaArgs, VerifyArgs, WorldsArgs,
};

/// TypePDX command-line interface.
#[derive(Debug, Parser)]
#[command(
    name = "typepdx",
    version,
    about = "Typed toolchain for Hearts of Iron IV script"
)]
pub struct Cli {
    /// Subcommand to run.
    #[command(subcommand)]
    pub command: CliCommand,
}

/// Every subcommand.
#[derive(Debug, Subcommand)]
pub enum CliCommand {
    /// Prints the tool version.
    Version,
    /// Parses PDX/CWT files and prints syntax errors.
    Parse(ParseArgs),
    /// Verifies byte-exact round-tripping.
    Verify(VerifyArgs),
    /// Parses CWTools config files and prints entry counts.
    Cwt(CwtArgs),
    /// Generates the CWTools schema tables.
    Schema(SchemaArgs),
    /// Builds the content index and prints definition counts.
    Index(IndexArgs),
    /// Resolves references and prints resolution statistics.
    Resolve(ResolveArgs),
    /// Runs the full checker and prints diagnostics.
    Check(CheckArgs),
    /// Prints the world configuration space.
    Worlds(WorldsArgs),
    /// Builds and verifies the jump table.
    JumpTable(JumpTableArgs),
    /// Builds a control-flow graph for a scripted effect.
    Cfg(CfgArgs),
    /// Analyzes variable and event-target dataflow.
    Dataflow(DataflowArgs),
    /// Reports focus reachability.
    Reachability(ReachabilityArgs),
    /// Formats PDX files canonically.
    Format(FormatArgs),
    /// Applies a declarative patch spec.
    Patch(PatchArgs),
    /// Runs the code generators.
    Codegen(CodegenArgs),
    /// Compiles `.tpd` sources.
    Build(BuildArgs),
    /// Builds the scripted effect/trigger call graph and reports dead code.
    #[command(name = "callgraph")]
    CallGraph(CallGraphArgs),
    /// Plans and applies machine-applicable fixes.
    Fix(FixArgs),
    /// Plans a cross-project rename.
    Rename(RenameArgs),
    /// Explains a schema name (effects, triggers, types, enums, ...).
    Explain(ExplainArgs),
    /// Inspects or clears the local cache.
    Cache(CacheArgs),
}
