//! `##` options and `###` documentation attached to CWT entries and fields.
//!
//! CWTools stores rule metadata in leading comments: `###` lines are documentation, `##`
//! lines are `key = value` options. The parser keeps leading trivia attached to the node it
//! precedes, so the annotation reader only has to look at the node's leading tokens.
//!
//! Option names understood by the schema generator live in [`keys`] as named constants;
//! everything else is preserved in the generic map for consumers that need it.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use tpd_span::Name;
use tpd_syntax::SyntaxNode;

use super::unquote;

/// Option names interpreted by the schema generator.
pub mod keys {
    /// Scopes in which an alias is valid (`## scope = { country state }`).
    pub const SCOPE: &str = "scope";
    /// Scope produced by an iterator or scoped block (`## push_scope = country`).
    pub const PUSH_SCOPE: &str = "push_scope";
    /// Occurrence cardinality (`## cardinality = 0..1`).
    pub const CARDINALITY: &str = "cardinality";
    /// Violation severity (`## severity = warning`).
    pub const SEVERITY: &str = "severity";
    /// Top-level keys that define a content type (`## type_key_filter = focus`).
    pub const TYPE_KEY_FILTER: &str = "type_key_filter";
    /// Sibling subtypes that must not match (`## only_if_not = { other_subtype }`).
    pub const ONLY_IF_NOT: &str = "only_if_not";
    /// Definitions of this type must be unique (`## unique`).
    pub const UNIQUE: &str = "unique";
    /// Scope replacements for a block's contents (`## replace_scope = { this = country }`).
    pub const REPLACE_SCOPE: &str = "replace_scope";
}

/// Scope bindings replaced inside an annotated block (`## replace_scope`).
///
/// The engine evaluates the block's script with these relations: `this` becomes the block's
/// current scope, `root` the scope `ROOT` resolves to, `from`/`fromfrom` the event-chain
/// scopes. Values are kept raw (including `any`/`invalid` markers); consumers validate them
/// against the schema's known scopes.
#[derive(Debug, Clone, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct ScopeOverrides {
    /// Scope of the block contents (`this`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub this: Option<Name>,
    /// Scope `ROOT` resolves to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub root: Option<Name>,
    /// Scope `FROM` resolves to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<Name>,
    /// Scope `FROMFROM` resolves to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fromfrom: Option<Name>,
}

impl ScopeOverrides {
    /// True when no binding is replaced.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.this.is_none() && self.root.is_none() && self.from.is_none() && self.fromfrom.is_none()
    }
}

/// Documentation and options attached to a CWT entry or field.
#[derive(Debug, Clone, Default, Eq, PartialEq)]
pub struct Annotations {
    /// `###` documentation, one line per comment, joined with newlines.
    pub docs: String,
    /// Raw `## key = value` options, keyed by option name.
    pub options: BTreeMap<Name, Name>,
}

impl Annotations {
    /// Raw option value.
    #[must_use]
    pub fn option(&self, key: &str) -> Option<&str> {
        self.options.get(key).map(|value| value.as_str())
    }

    /// Option value parsed as a list of unquoted atoms (`{ a b }` or `a b`).
    #[must_use]
    pub fn option_list(&self, key: &str) -> Vec<Name> {
        let Some(raw) = self.options.get(key) else {
            return Vec::new();
        };
        let trimmed = raw.trim();
        let inner = trimmed
            .strip_prefix('{')
            .and_then(|rest| rest.strip_suffix('}'))
            .unwrap_or(trimmed);
        inner
            .split_whitespace()
            .map(|atom| Name::new(unquote(atom)))
            .filter(|atom| !atom.is_empty())
            .collect()
    }

    /// Scopes accepted by the annotated rule; defaults to `any` like CWTools.
    #[must_use]
    pub fn scope_list(&self) -> Vec<Name> {
        let scopes = self.option_list(keys::SCOPE);
        if scopes.is_empty() {
            vec![Name::new("any")]
        } else {
            scopes
        }
    }

    /// Scope produced by the annotated rule, when it opens one.
    #[must_use]
    pub fn push_scope(&self) -> Option<Name> {
        self.options
            .get(keys::PUSH_SCOPE)
            .map(|value| Name::new(unquote(value.trim())))
    }

    /// Sibling subtypes that exclude the annotated subtype when they match.
    #[must_use]
    pub fn only_if_not(&self) -> Vec<Name> {
        self.option_list(keys::ONLY_IF_NOT)
    }

    /// Occurrence cardinality; `~` soft minima are ignored and the default is `0..inf`.
    #[must_use]
    pub fn cardinality(&self) -> (u32, Option<u32>) {
        let Some(raw) = self.options.get(keys::CARDINALITY) else {
            return (0, None);
        };
        let raw = raw.trim().trim_start_matches('~');
        let (min, max) = raw.split_once("..").unwrap_or((raw, ""));
        let min = min.trim().parse().unwrap_or(0);
        let max = if max.trim().eq_ignore_ascii_case("inf") {
            None
        } else {
            max.trim().parse().ok()
        };
        (min, max)
    }

    /// Violation severity, when declared.
    #[must_use]
    pub fn severity(&self) -> Option<&str> {
        self.options
            .get(keys::SEVERITY)
            .map(|value| unquote(value.trim()))
            .filter(|value| !value.is_empty())
    }

    /// Top-level keys that define a content type.
    #[must_use]
    pub fn type_key_filter(&self) -> Vec<Name> {
        self.option_list(keys::TYPE_KEY_FILTER)
    }

    /// True when the annotated type requires unique definitions.
    #[must_use]
    pub fn unique(&self) -> bool {
        self.options
            .get(keys::UNIQUE)
            .is_some_and(|value| value.trim() == "yes")
    }

    /// Scope bindings replaced for the annotated block, when declared.
    #[must_use]
    pub fn replace_scope(&self) -> ScopeOverrides {
        self.options
            .get(keys::REPLACE_SCOPE)
            .map_or_else(ScopeOverrides::default, |raw| {
                parse_scope_overrides(raw.as_str())
            })
    }

    /// Reads annotations from the leading trivia of a node.
    pub(crate) fn from_leading_tokens(node: &SyntaxNode) -> Self {
        let mut annotations = Self::default();
        let mut docs = Vec::new();
        for child in node.children_with_tokens() {
            let Some(token) = child.as_token() else {
                break;
            };
            if !token.kind().is_trivia() {
                break;
            }
            if token.kind() != tpd_syntax::SyntaxKind::Comment {
                continue;
            }
            annotations.consume_comment(token.text(), &mut docs);
        }
        annotations.docs = docs.join("\n");
        annotations
    }

    fn consume_comment(&mut self, comment: &str, docs: &mut Vec<String>) {
        let trimmed = comment.trim_start();
        let hashes = trimmed
            .chars()
            .take_while(|character| *character == '#')
            .count();
        let rest = trimmed.get(hashes..).unwrap_or_default().trim_start();
        if hashes >= 3 {
            if !rest.is_empty() {
                docs.push(rest.to_owned());
            }
        } else if hashes == 2
            && let Some((key, value)) = rest.split_once('=')
        {
            let key = key.trim();
            if !key.is_empty() {
                self.options.insert(Name::new(key), Name::new(value.trim()));
            }
        }
    }
}

/// Parses a `## replace_scope = { this = country root = country }` value.
///
/// Keys are case-insensitive (`THIS`/`ROOT`/`FROM`/`FROMFROM`, and the chained spelling
/// `FROM.FROM`). Values stay raw; `any`/`invalid` and unknown names are interpreted by the
/// consumer. Unknown keys are ignored rather than rejected so a future config spelling does
/// not invalidate the pinned schema.
fn parse_scope_overrides(raw: &str) -> ScopeOverrides {
    let trimmed = raw.trim();
    let inner = trimmed
        .strip_prefix('{')
        .and_then(|rest| rest.strip_suffix('}'))
        .unwrap_or(trimmed);
    let mut overrides = ScopeOverrides::default();
    let mut tokens = inner.split_whitespace().peekable();
    while let Some(token) = tokens.next() {
        let (key, value) = match token.split_once('=') {
            Some((key, value)) if !value.is_empty() => (key, Some(value)),
            Some((key, _)) => (key, tokens.next()),
            None => {
                // The config writes `key = value` with spaces; consume the `=` token.
                if tokens.peek().is_some_and(|next| *next == "=") {
                    tokens.next();
                }
                (token, tokens.next())
            }
        };
        let Some(value) = value else {
            continue;
        };
        let key = key.trim().to_ascii_lowercase();
        let value = Name::new(unquote(value.trim()));
        if value.is_empty() {
            continue;
        }
        match key.as_str() {
            "this" => overrides.this = Some(value),
            "root" => overrides.root = Some(value),
            "from" => overrides.from = Some(value),
            "fromfrom" | "from.from" => overrides.fromfrom = Some(value),
            _ => {}
        }
    }
    overrides
}
