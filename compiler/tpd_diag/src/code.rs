//! Every stable diagnostic code the toolchain can emit.
//!
//! Codes are part of the user-facing contract: documentation, `--deny` arguments and
//! suppression comments refer to them. One enum owns the whole set so a new code forces a
//! decision in the label table instead of appearing as a free-floating string in a crate.

/// Stable diagnostic code.
///
/// The grouping prefix carries meaning: `TPD1xxx` are call/shape problems, `TPD2xxx`
/// reference problems, `TPD3xxx` cross-definition problems, `TPD4xxx` opt-in dataflow
/// findings, and `TPDLxxx` are diagnostics of the `.tpd` language front end.
#[derive(Debug, Clone, Copy, Eq, PartialEq, Hash, Ord, PartialOrd)]
pub enum Code {
    /// Unknown effect name in an effect context (`TPD1001`).
    UnknownEffect,
    /// Unknown trigger name in a trigger context (`TPD1002`).
    UnknownTrigger,
    /// Call used in a scope no overload accepts (`TPD1003`).
    ScopeMismatch,
    /// Effect/trigger argument shape mismatch (`TPD1004`).
    ShapeMismatch,
    /// Field occurrence count outside the schema cardinality (`TPD1005`).
    CardinalityViolation,
    /// Field not declared by the schema rule (`TPD1006`).
    UnknownField,
    /// Atom value has the wrong type, range or value set membership (`TPD1007`).
    ValueType,
    /// Random weight or AI chance is not numeric (`TPD1008`).
    Weight,
    /// Undefined nominal reference (`TPD2001`).
    UndefinedReference,
    /// Duplicate definition for a unique type (`TPD2002`).
    DuplicateDefinition,
    /// Undefined English localisation key (`TPD2003`).
    UndefinedLocalisation,
    /// Undefined GFX sprite (`TPD2004`).
    UndefinedSprite,
    /// Event namespace problem (`TPD2005`).
    UndeclaredEventNamespace,
    /// Key exists only outside English (`TPD2006`).
    MissingEnglishLocalisation,
    /// A non-English language is missing English keys (`TPD2007`).
    LocalisationCoverage,
    /// Reference reachable in a world where the target is not loaded (`TPD3001`).
    GuardNotImplied,
    /// Focus prerequisite cycle (`TPD3002`).
    PrerequisiteCycle,
    /// Unreachable focus (`TPD3003`).
    UnreachableFocus,
    /// Focus prerequisite crosses focus trees (`TPD3004`).
    CrossTreePrerequisite,
    /// Scripted effect/trigger defined but never called (`TPD3006`).
    UnusedScripted,
    /// Flag set but never checked (`TPD3007`).
    FlagSetNeverChecked,
    /// Flag checked but never set (`TPD3008`).
    FlagCheckedNeverSet,
    /// DLC-gated symbol used without a `has_dlc` guard (`TPD3009`).
    DlcWithoutGuard,
    /// Temporary variable read but never written (`TPD4001`).
    TempVariableRead,
    /// Event target read but never saved (`TPD4002`).
    EventTargetRead,
    /// Duplicate localisation key in a `.tpd` source (`TPDL104`).
    DuplicateLocKey,
    /// Event body declares a different id (`TPDL107`).
    EventIdMismatch,
    /// Numeric field is not a number (`TPDL110`).
    ExpectedNumber,
    /// Missing recommended field (`TPDL111`).
    MissingField,
    /// Value shape looks wrong (`TPDL112`).
    ValueShape,
    /// Unknown focus reference (`TPDL113`).
    UnknownFocusReference,
    /// Malformed prerequisite (`TPDL114`).
    BadPrerequisite,
    /// Field that must be a block is an atom (`TPDL115`).
    ExpectedBlock,
    /// Typed body is not valid PDX (`TPDL120`).
    InvalidBody,
    /// Unknown copy name (`TPDL130`).
    UnknownCopy,
    /// Unknown typed reference (`TPDL131`).
    UnknownTypedReference,
}

impl Code {
    /// Every code, in label order.
    pub const ALL: &'static [Self] = &[
        Self::UnknownEffect,
        Self::UnknownTrigger,
        Self::ScopeMismatch,
        Self::ShapeMismatch,
        Self::CardinalityViolation,
        Self::UnknownField,
        Self::ValueType,
        Self::Weight,
        Self::UndefinedReference,
        Self::DuplicateDefinition,
        Self::UndefinedLocalisation,
        Self::UndefinedSprite,
        Self::UndeclaredEventNamespace,
        Self::MissingEnglishLocalisation,
        Self::LocalisationCoverage,
        Self::GuardNotImplied,
        Self::PrerequisiteCycle,
        Self::UnreachableFocus,
        Self::CrossTreePrerequisite,
        Self::UnusedScripted,
        Self::FlagSetNeverChecked,
        Self::FlagCheckedNeverSet,
        Self::DlcWithoutGuard,
        Self::TempVariableRead,
        Self::EventTargetRead,
        Self::DuplicateLocKey,
        Self::EventIdMismatch,
        Self::ExpectedNumber,
        Self::MissingField,
        Self::ValueShape,
        Self::UnknownFocusReference,
        Self::BadPrerequisite,
        Self::ExpectedBlock,
        Self::InvalidBody,
        Self::UnknownCopy,
        Self::UnknownTypedReference,
    ];

    /// Stable label used in output, reports and suppression comments.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::UnknownEffect => "TPD1001",
            Self::UnknownTrigger => "TPD1002",
            Self::ScopeMismatch => "TPD1003",
            Self::ShapeMismatch => "TPD1004",
            Self::CardinalityViolation => "TPD1005",
            Self::UnknownField => "TPD1006",
            Self::ValueType => "TPD1007",
            Self::Weight => "TPD1008",
            Self::UndefinedReference => "TPD2001",
            Self::DuplicateDefinition => "TPD2002",
            Self::UndefinedLocalisation => "TPD2003",
            Self::UndefinedSprite => "TPD2004",
            Self::UndeclaredEventNamespace => "TPD2005",
            Self::MissingEnglishLocalisation => "TPD2006",
            Self::LocalisationCoverage => "TPD2007",
            Self::GuardNotImplied => "TPD3001",
            Self::PrerequisiteCycle => "TPD3002",
            Self::UnreachableFocus => "TPD3003",
            Self::CrossTreePrerequisite => "TPD3004",
            Self::UnusedScripted => "TPD3006",
            Self::FlagSetNeverChecked => "TPD3007",
            Self::FlagCheckedNeverSet => "TPD3008",
            Self::DlcWithoutGuard => "TPD3009",
            Self::TempVariableRead => "TPD4001",
            Self::EventTargetRead => "TPD4002",
            Self::DuplicateLocKey => "TPDL104",
            Self::EventIdMismatch => "TPDL107",
            Self::ExpectedNumber => "TPDL110",
            Self::MissingField => "TPDL111",
            Self::ValueShape => "TPDL112",
            Self::UnknownFocusReference => "TPDL113",
            Self::BadPrerequisite => "TPDL114",
            Self::ExpectedBlock => "TPDL115",
            Self::InvalidBody => "TPDL120",
            Self::UnknownCopy => "TPDL130",
            Self::UnknownTypedReference => "TPDL131",
        }
    }

    /// True for checker codes (`TPDxxxx`), false for language codes (`TPDLxxx`).
    ///
    /// The checker promotes only its own codes; the language front end reports through the
    /// same type but never participates in `--deny`.
    #[must_use]
    pub const fn is_check_code(self) -> bool {
        matches!(
            self.as_str().as_bytes(),
            [b'T', b'P', b'D', b'1'..=b'4', ..]
        )
    }

    /// Parses a stable label (`TPD1001`, `TPDL104`, ...).
    #[must_use]
    pub fn from_label(label: &str) -> Option<Self> {
        Self::ALL
            .iter()
            .copied()
            .find(|code| code.as_str().eq_ignore_ascii_case(label))
    }
}
