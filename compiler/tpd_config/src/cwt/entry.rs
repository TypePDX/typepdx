//! Top-level CWTools entries and the conversion from the CWT syntax tree.

use tpd_span::{Name, Span};
use tpd_syntax::{AstNode, Block, SourceFile, Statement, SyntaxKind, SyntaxNode};

use super::annotations::Annotations;
use super::unquote;
use super::value::{CwtBlock, CwtField, CwtItem, CwtValue};
use crate::schema::SourceLoc;

/// Nesting limit for rule bodies; deeper input is truncated defensively.
const MAX_DEPTH: usize = 64;

/// Kind of a top-level CWT entry, derived from the key prefix.
#[derive(Debug, Clone, Copy, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum CwtEntryKind {
    /// `alias[...]`: effects, triggers, modifiers and single aliases.
    Alias,
    /// `type[...]`.
    Type,
    /// `enum[...]`.
    Enum,
    /// `value_set[...]`.
    ValueSet,
    /// `value[...]` (inside `values = { ... }`).
    Value,
    /// `subtype[...]`.
    Subtype,
    /// `single_alias[...]`.
    SingleAlias,
    /// `complex_enum[...]`.
    ComplexEnum,
    /// A plain block entry such as `scopes = { ... }` or `types = { ... }`.
    Block,
    /// Anything else.
    Other,
}

impl CwtEntryKind {
    /// Classifies an entry key.
    #[must_use]
    pub fn from_key(key: &str) -> Self {
        match split_bracket_key(key).0 {
            "alias" => Self::Alias,
            "type" => Self::Type,
            "enum" => Self::Enum,
            "value_set" => Self::ValueSet,
            "value" => Self::Value,
            "subtype" => Self::Subtype,
            "single_alias" => Self::SingleAlias,
            "complex_enum" => Self::ComplexEnum,
            _ => {
                if key.contains('[') || key.is_empty() {
                    Self::Other
                } else {
                    Self::Block
                }
            }
        }
    }

    /// Stable label used in reports.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Alias => "alias",
            Self::Type => "type",
            Self::Enum => "enum",
            Self::ValueSet => "value_set",
            Self::Value => "value",
            Self::Subtype => "subtype",
            Self::SingleAlias => "single_alias",
            Self::ComplexEnum => "complex_enum",
            Self::Block => "block",
            Self::Other => "other",
        }
    }
}

/// One top-level CWT entry.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct CwtEntry {
    /// Raw key text (`alias[effect:add_ideas]`, `scopes`, ...).
    pub key: Name,
    /// Classified kind.
    pub kind: CwtEntryKind,
    /// Alias namespace (`effect`, `trigger`, `modifier`, ...).
    pub namespace: Option<Name>,
    /// Bracket name (`add_ideas`, `focus`, `dlc`, ...).
    pub name: Option<Name>,
    /// Annotations attached to the entry.
    pub annotations: Annotations,
    /// Entry body.
    pub value: CwtValue,
    /// Root-relative source location inside the config tree.
    pub loc: SourceLoc,
}

/// Splits a bracket key into `(prefix, inner)` (`type[focus]` → `("type", Some("focus"))`).
#[must_use]
pub fn bracket_parts(key: &str) -> (Name, Option<Name>) {
    let (prefix, inner) = split_bracket_key(key);
    (Name::new(prefix), inner.map(Name::new))
}

fn split_bracket_key(key: &str) -> (&str, Option<&str>) {
    match key.find('[') {
        Some(open) => {
            let prefix = key[..open].trim();
            let start = open + 1;
            let end = key
                .rfind(']')
                .filter(|end| *end >= start)
                .unwrap_or(key.len());
            (prefix, Some(key[start..end].trim()))
        }
        None => (key.trim(), None),
    }
}

fn non_empty(name: Name) -> Option<Name> {
    (!name.is_empty()).then_some(name)
}

fn classify_key(key: &str) -> (CwtEntryKind, Option<Name>, Option<Name>) {
    let (prefix, inner) = split_bracket_key(key);
    let kind = CwtEntryKind::from_key(key);
    if prefix == "alias" {
        let (namespace, name) = inner
            .and_then(|inner| inner.split_once(':'))
            .map_or((None, inner), |(namespace, name)| {
                (non_empty(Name::new(namespace.trim())), Some(name.trim()))
            });
        return (
            kind,
            namespace,
            name.and_then(|name| non_empty(Name::new(name))),
        );
    }
    if matches!(
        kind,
        CwtEntryKind::Type
            | CwtEntryKind::Enum
            | CwtEntryKind::ValueSet
            | CwtEntryKind::Value
            | CwtEntryKind::Subtype
            | CwtEntryKind::SingleAlias
            | CwtEntryKind::ComplexEnum
    ) {
        let name = inner
            .map(|inner| Name::new(unquote(inner)))
            .and_then(non_empty);
        return (kind, None, name);
    }
    (kind, None, None)
}

/// Builds entries for one parsed CWT file whose root-relative name is `file`.
pub(crate) fn build_entries(root: &SyntaxNode, file: &Name) -> Vec<CwtEntry> {
    let Some(source) = SourceFile::cast(root.clone()) else {
        return Vec::new();
    };
    source
        .elements()
        .filter_map(Statement::cast)
        .map(|statement| build_entry(&statement, file))
        .collect()
}

fn build_entry(statement: &Statement, file: &Name) -> CwtEntry {
    let key = statement
        .key_token()
        .map_or_else(|| Name::new(""), |token| Name::new(token.text()));
    let (kind, namespace, name) = classify_key(&key);
    CwtEntry {
        key,
        kind,
        namespace,
        name,
        annotations: Annotations::from_leading_tokens(statement.syntax()),
        value: value_of_statement(statement, 0),
        loc: SourceLoc {
            file: file.clone(),
            span: text_span(statement.syntax()),
        },
    }
}

fn text_span(node: &SyntaxNode) -> Span {
    let range = node.text_range();
    Span::new(
        u32::from(range.start()) as usize,
        u32::from(range.end()) as usize,
    )
}

fn value_of_statement(statement: &Statement, depth: usize) -> CwtValue {
    if depth > MAX_DEPTH {
        return CwtValue::Atom(Name::new("<too-deep>"));
    }
    if let Some(block) = statement.block() {
        return CwtValue::Block(build_block(&block, depth.saturating_add(1)));
    }
    if let Some(value) = statement.value() {
        let atoms = atom_names(value.syntax());
        return match atoms.len() {
            0 => CwtValue::Atom(Name::new("")),
            1 => atoms
                .into_iter()
                .next()
                .map_or_else(|| CwtValue::Atom(Name::new("")), CwtValue::Atom),
            _ => CwtValue::Union(atoms),
        };
    }
    CwtValue::Atom(Name::new(""))
}

fn build_block(block: &Block, depth: usize) -> CwtBlock {
    let mut items = Vec::new();
    if depth > MAX_DEPTH {
        return CwtBlock { items };
    }
    for element in block.elements() {
        match element.kind() {
            SyntaxKind::Statement => {
                if let Some(statement) = Statement::cast(element) {
                    items.push(CwtItem::Field(CwtField {
                        key: statement
                            .key_token()
                            .map_or_else(|| Name::new(""), |token| Name::new(token.text())),
                        annotations: Annotations::from_leading_tokens(statement.syntax()),
                        value: value_of_statement(&statement, depth),
                    }));
                }
            }
            SyntaxKind::Block => {
                if let Some(nested) = Block::cast(element) {
                    items.push(CwtItem::Block(build_block(
                        &nested,
                        depth.saturating_add(1),
                    )));
                }
            }
            SyntaxKind::Value => {
                for atom in atom_names(&element) {
                    items.push(CwtItem::Atom(atom));
                }
            }
            _ => {}
        }
    }
    CwtBlock { items }
}

fn atom_names(node: &SyntaxNode) -> Vec<Name> {
    node.descendants_with_tokens()
        .filter_map(|element| element.into_token())
        .filter(|token| token.kind().is_atom())
        .map(|token| Name::new(token.text()))
        .collect()
}
