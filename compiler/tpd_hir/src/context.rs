//! Context, call classification and scope types.

use tpd_span::Name;

/// Context in which a block or statement appears.
#[derive(Debug, Clone, Copy, Eq, PartialEq, Hash)]
pub enum Context {
    /// Definition data or unknown fields.
    Data,
    /// Trigger expression.
    Trigger,
    /// Effect program.
    Effect,
}

/// Classification of a statement key.
#[derive(Debug, Clone, Copy, Eq, PartialEq, Hash)]
pub enum CallKind {
    /// Built-in effect from the schema.
    Effect,
    /// Built-in trigger from the schema.
    Trigger,
    /// User-defined `scripted_effect`.
    ScriptedEffect,
    /// User-defined `scripted_trigger`.
    ScriptedTrigger,
    /// Not a known function: data field, typo, or unmodelled syntax.
    Unknown,
}

impl CallKind {
    /// True for any kind that behaves like a call at the current scope.
    #[must_use]
    pub fn is_call(self) -> bool {
        matches!(
            self,
            Self::Effect | Self::Trigger | Self::ScriptedEffect | Self::ScriptedTrigger
        )
    }
}

/// Statically known scope of a lowered node.
#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub enum Scope {
    /// Concrete scope alias (`country`, `state`, ...).
    Known(Name),
    /// Scope cannot be determined statically.
    Unknown,
}

impl Scope {
    /// Unknown scope singleton.
    #[must_use]
    pub fn unknown() -> Self {
        Self::Unknown
    }

    /// Known scope from a name-like value.
    #[must_use]
    pub fn known(name: impl Into<Name>) -> Self {
        Self::Known(name.into())
    }

    /// Name of the known scope.
    #[must_use]
    pub fn name(&self) -> Option<&str> {
        match self {
            Self::Known(name) => Some(name.as_str()),
            Self::Unknown => None,
        }
    }

    /// True when the scope is known.
    #[must_use]
    pub fn is_known(&self) -> bool {
        matches!(self, Self::Known(_))
    }
}
