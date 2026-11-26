//! Generic CWT value tree.
//!
//! Rule bodies are kept structural: an atom, a pipe-separated union, or a block of fields,
//! bare atoms and anonymous blocks. Schema generation interprets this tree; the parser does
//! not need to know which keys are meaningful.

use tpd_span::Name;

use super::annotations::Annotations;

/// A CWT value: atom, union or block.
#[derive(Debug, Clone, Eq, PartialEq)]
pub enum CwtValue {
    /// A single atom (identifier, quoted string, `<type>`, `enum[...]`, ...).
    Atom(Name),
    /// Pipe-separated alternatives.
    Union(Vec<Name>),
    /// A `{ ... }` block.
    Block(CwtBlock),
}

impl CwtValue {
    /// The single atom, when the value is not a union or block.
    #[must_use]
    pub fn as_atom(&self) -> Option<&Name> {
        match self {
            Self::Atom(atom) => Some(atom),
            Self::Union(_) | Self::Block(_) => None,
        }
    }

    /// The block body, when the value is a block.
    #[must_use]
    pub fn as_block(&self) -> Option<&CwtBlock> {
        match self {
            Self::Block(block) => Some(block),
            Self::Atom(_) | Self::Union(_) => None,
        }
    }

    /// All atoms of the value, flattening a union and a list-style block.
    #[must_use]
    pub fn atoms(&self) -> Vec<Name> {
        match self {
            Self::Atom(atom) => vec![atom.clone()],
            Self::Union(atoms) => atoms.clone(),
            Self::Block(block) => block.atoms().cloned().collect(),
        }
    }
}

/// Body of a `{ ... }` value.
#[derive(Debug, Clone, Default, Eq, PartialEq)]
pub struct CwtBlock {
    /// Fields, bare atoms and anonymous blocks, in source order.
    pub items: Vec<CwtItem>,
}

impl CwtBlock {
    /// First field with the given key.
    #[must_use]
    pub fn field(&self, key: &str) -> Option<&CwtField> {
        self.fields().find(|field| field.key == key)
    }

    /// All fields, skipping bare atoms and anonymous blocks.
    pub fn fields(&self) -> impl Iterator<Item = &CwtField> {
        self.items.iter().filter_map(|item| match item {
            CwtItem::Field(field) => Some(field),
            CwtItem::Atom(_) | CwtItem::Block(_) => None,
        })
    }

    /// Bare atoms of a list-style body (`enums = { a b c }`), in source order.
    pub fn atoms(&self) -> impl Iterator<Item = &Name> {
        self.items.iter().filter_map(|item| match item {
            CwtItem::Atom(atom) => Some(atom),
            CwtItem::Field(_) | CwtItem::Block(_) => None,
        })
    }
}

/// One item inside a block body.
#[derive(Debug, Clone, Eq, PartialEq)]
pub enum CwtItem {
    /// `key = value`.
    Field(CwtField),
    /// A bare atom value.
    Atom(Name),
    /// An anonymous sub-block.
    Block(CwtBlock),
}

/// A `key = value` field with its own annotations.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct CwtField {
    /// Raw key text (may be quoted, bracketed or an angle reference).
    pub key: Name,
    /// `##`/`###` comments attached to the field.
    pub annotations: Annotations,
    /// Field value.
    pub value: CwtValue,
}
