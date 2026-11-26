//! Token and node kinds of the shared PDX/CWT lossless syntax tree.

use rowan::Language as RowanLanguage;

/// Kind of every token and node in the lossless CST.
///
/// Token kinds have lower discriminants than node kinds; [`SyntaxKind::is_token`] relies
/// on that ordering. The numeric values are an implementation detail of [`Lang`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u16)]
pub enum SyntaxKind {
    // Tokens
    /// Leading byte-order mark (U+FEFF), kept as trivia.
    Bom,
    /// Spaces, tabs, `\r` and `\n`, preserved verbatim.
    Whitespace,
    /// `#` through end of line, including `#!gfx:` directives.
    Comment,
    /// Identifier or atom: anything that is not a delimiter in the current lex mode.
    Word,
    /// Quoted string including the quotes.
    String,
    /// `{`
    LBrace,
    /// `}`
    RBrace,
    /// `|`, only lexed in CWT mode.
    Pipe,
    /// `=`
    Eq,
    /// `==`
    Eq2,
    /// `!=` or `<>`
    Neq,
    /// `<`
    Lt,
    /// `>`
    Gt,
    /// `<=`
    Le,
    /// `>=`
    Ge,
    /// `?=`
    Qeq,
    /// CWT only: `ident[...]`, for example `alias[effect:add_ideas]`.
    BracketedId,
    /// CWT only: `<type>`, for example `<idea>`.
    AngleRef,
    /// A byte sequence invalid for the current lex mode, preserved for round-tripping.
    ErrorToken,

    // Nodes
    /// Root node of a parsed file.
    SourceFile,
    /// `key operator value`.
    Statement,
    /// A single value: an atom, or an `a | b` union in CWT mode.
    Value,
    /// `{ … }`; the schema decides whether it is a record or a sequence.
    Block,
    /// Recovery wrapper around text the grammar could not consume.
    Error,
}

impl SyntaxKind {
    /// True for trivia tokens, which are in the tree but skipped by grammar navigation.
    #[must_use]
    pub const fn is_trivia(self) -> bool {
        matches!(self, Self::Bom | Self::Whitespace | Self::Comment)
    }

    /// True for operators that may appear between a statement key and its value.
    #[must_use]
    pub const fn is_operator(self) -> bool {
        matches!(
            self,
            Self::Eq
                | Self::Eq2
                | Self::Neq
                | Self::Lt
                | Self::Gt
                | Self::Le
                | Self::Ge
                | Self::Qeq
        )
    }

    /// True for tokens that can appear as a complete or partial value.
    #[must_use]
    pub const fn is_atom(self) -> bool {
        matches!(
            self,
            Self::Word | Self::String | Self::BracketedId | Self::AngleRef
        )
    }

    /// True for tokens that can start a statement key.
    ///
    /// `AngleRef` appears only in CWT mode, where `<spriteType> = { … }` can be a key.
    #[must_use]
    pub const fn is_key_start(self) -> bool {
        self.is_atom()
    }

    /// True for token kinds (as opposed to node kinds).
    #[must_use]
    pub const fn is_token(self) -> bool {
        (self as u16) < (Self::SourceFile as u16)
    }

    /// Maps the raw discriminant used by rowan, falling back to [`SyntaxKind::ErrorToken`].
    #[must_use]
    pub const fn from_raw(raw: u16) -> Self {
        match raw {
            0 => Self::Bom,
            1 => Self::Whitespace,
            2 => Self::Comment,
            3 => Self::Word,
            4 => Self::String,
            5 => Self::LBrace,
            6 => Self::RBrace,
            7 => Self::Pipe,
            8 => Self::Eq,
            9 => Self::Eq2,
            10 => Self::Neq,
            11 => Self::Lt,
            12 => Self::Gt,
            13 => Self::Le,
            14 => Self::Ge,
            15 => Self::Qeq,
            16 => Self::BracketedId,
            17 => Self::AngleRef,
            18 => Self::ErrorToken,
            19 => Self::SourceFile,
            20 => Self::Statement,
            21 => Self::Value,
            22 => Self::Block,
            23 => Self::Error,
            _ => Self::ErrorToken,
        }
    }
}

/// rowan language marker for the PDX/CWT syntax tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Lang {}

impl RowanLanguage for Lang {
    type Kind = SyntaxKind;

    fn kind_from_raw(raw: rowan::SyntaxKind) -> SyntaxKind {
        SyntaxKind::from_raw(raw.0)
    }

    fn kind_to_raw(kind: SyntaxKind) -> rowan::SyntaxKind {
        rowan::SyntaxKind(kind as u16)
    }
}

/// A syntax node in the PDX/CWT language.
pub type SyntaxNode = rowan::SyntaxNode<Lang>;
/// A syntax token in the PDX/CWT language.
pub type SyntaxToken = rowan::SyntaxToken<Lang>;
/// A syntax node or token in the PDX/CWT language.
pub type SyntaxElement = rowan::SyntaxElement<Lang>;
