//! Parsed TypePDX declarations.

use tpd_span::{Name, Span};

pub use crate::body::Body;

/// A parsed `.tpd` file.
#[derive(Debug, Clone, Default, Eq, PartialEq)]
pub struct TpdFile {
    /// `module <name>` declaration.
    pub module: Option<Name>,
    /// Top-level declarations.
    pub items: Vec<Item>,
}

/// One typed declaration.
#[derive(Debug, Clone, Eq, PartialEq)]
pub enum Item {
    /// `focus_tree <id> { ... }`.
    FocusTree(FocusTree),
    /// `idea <id> [in <category>] { ... }`.
    Idea(Idea),
    /// `<kind>_event <id> { ... }`.
    Event(EventDef),
    /// `extend <kind> <id> { merge/replace/remove ... }`.
    Extend(Extend),
    /// `variant` or `slice` declaration.
    Variant(Variant),
    /// `game_rule <id> { ... }`.
    GameRule(GameRule),
    /// `copy <name> { ... }` reusable snippet.
    Copy(CopyDef),
    /// `loc <language> { key = "text" }`.
    Localisation(LocDef),
    /// `gfx <name> { ... }`.
    Gfx(GfxDecl),
    /// `character <id> { ... }`.
    Character(CharacterDef),
    /// `country_history <TAG> { ... }`.
    CountryHistory(CountryHistoryDef),
    /// `technology <id> in <folder> { ... }`.
    Technology(TechnologyDef),
    /// `decision_category <id> { ... }`.
    DecisionCategory(DecisionCategoryDef),
    /// `decision <id> in <category> { ... }`.
    Decision(DecisionDef),
}

/// Focus tree declaration.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct FocusTree {
    /// Tree id.
    pub name: Name,
    /// Byte span of the declaration keyword.
    pub span: Span,
    /// Raw PDX fields at tree level.
    pub fields: Vec<RawItem>,
    /// Typed focus children.
    pub focuses: Vec<FocusDef>,
}

/// Raw tree-level item.
#[derive(Debug, Clone, Eq, PartialEq)]
pub enum RawItem {
    /// `# ...` comment.
    Comment(String),
    /// `key operator value` statement captured verbatim.
    Statement(String),
}

/// Typed focus declaration.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct FocusDef {
    /// Focus id.
    pub name: Name,
    /// Byte span of the focus name.
    pub span: Span,
    /// Parsed body.
    pub body: Body,
}

/// Idea declaration.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct Idea {
    /// Idea id.
    pub name: Name,
    /// Idea category (`in <category>`), defaulting to `country` at compile time.
    pub category: Option<Name>,
    /// Byte span of the declaration keyword.
    pub span: Span,
    /// Parsed body.
    pub body: Body,
}

/// Event declaration.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct EventDef {
    /// Declaration key (`country_event`, `news_event`, ...).
    pub kind: Name,
    /// Event id.
    pub id: Name,
    /// Byte span of the declaration keyword.
    pub span: Span,
    /// Parsed body.
    pub body: Body,
}

/// Patch of an existing definition.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct Extend {
    /// Content kind (`focus`, `focus_tree`, `idea`, `*_event`).
    pub kind: Name,
    /// Target definition id.
    pub target: Name,
    /// Byte span of the declaration keyword.
    pub span: Span,
    /// Operations in declaration order.
    pub ops: Vec<ExtendOp>,
}

/// One `extend` operation.
#[derive(Debug, Clone, Eq, PartialEq)]
pub enum ExtendOp {
    /// Add fields that do not exist yet.
    Merge(Body),
    /// Replace fields (or add when missing).
    Replace(Body),
    /// Remove field keys.
    Remove(Vec<Name>),
}

/// Variant or slice declaration.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct Variant {
    /// Variant name.
    pub name: Name,
    /// Runtime dispatch or build-time selection.
    pub kind: VariantKind,
    /// `on_actions` hook for runtime dispatch.
    pub hook: Name,
    /// Byte span of the declaration keyword.
    pub span: Span,
    /// Guarded cases.
    pub cases: Vec<VariantCase>,
}

/// How a variant is compiled.
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum VariantKind {
    /// Emit every case and generate an `on_actions` selector.
    Runtime,
    /// Emit only cases matching `--world`/`--dlc`.
    Slice,
}

/// One `when` or `else` branch.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct VariantCase {
    /// Guard atoms (empty for `else`).
    pub guards: Vec<Guard>,
    /// Declarations in the case.
    pub items: Vec<Item>,
    /// True for the `else` fallback.
    pub is_default: bool,
}

/// One guard atom.
#[derive(Debug, Clone, Eq, PartialEq)]
pub enum Guard {
    /// `when game_rule("rule") = "option"`.
    GameRule {
        /// Rule name.
        rule: Name,
        /// Option name.
        option: Name,
    },
    /// `when has_dlc("name")`.
    Dlc {
        /// DLC name.
        name: Name,
    },
}

/// Game-rule declaration.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct GameRule {
    /// Rule name.
    pub name: Name,
    /// Byte span of the declaration keyword.
    pub span: Span,
    /// Default option name.
    pub default: Option<Name>,
    /// Options.
    pub options: Vec<GameRuleOption>,
}

/// One game-rule option.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct GameRuleOption {
    /// Option name.
    pub name: Name,
    /// Byte span of the option name.
    pub span: Span,
    /// Parsed body; empty when the option has no block.
    pub body: Body,
}

/// Reusable raw-PDX snippet.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct CopyDef {
    /// Snippet name.
    pub name: Name,
    /// Byte span of the declaration keyword.
    pub span: Span,
    /// Parsed body.
    pub body: Body,
}

/// Localisation entries for one language.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct LocDef {
    /// Language id.
    pub language: Name,
    /// Byte span of the declaration keyword.
    pub span: Span,
    /// Key/text pairs.
    pub entries: Vec<(Name, String)>,
}

/// Gfx sprite declaration.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct GfxDecl {
    /// Sprite name.
    pub name: Name,
    /// Byte span of the declaration keyword.
    pub span: Span,
    /// Parsed body.
    pub body: Body,
}

/// Character declaration.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct CharacterDef {
    /// Character id.
    pub id: Name,
    /// Byte span of the declaration keyword.
    pub span: Span,
    /// Parsed body.
    pub body: Body,
}

/// Country history declaration.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct CountryHistoryDef {
    /// Country tag.
    pub tag: Name,
    /// Byte span of the declaration keyword.
    pub span: Span,
    /// Parsed body.
    pub body: Body,
}

/// Technology declaration.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct TechnologyDef {
    /// Technology id.
    pub id: Name,
    /// Technology folder.
    pub folder: Name,
    /// Byte span of the declaration keyword.
    pub span: Span,
    /// Parsed body.
    pub body: Body,
}

/// Decision category declaration.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct DecisionCategoryDef {
    /// Category id.
    pub id: Name,
    /// Byte span of the declaration keyword.
    pub span: Span,
    /// Parsed body.
    pub body: Body,
}

/// Decision declaration.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct DecisionDef {
    /// Decision id.
    pub id: Name,
    /// Category id.
    pub category: Name,
    /// Byte span of the declaration keyword.
    pub span: Span,
    /// Parsed body.
    pub body: Body,
}
