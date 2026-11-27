//! Scope-chain tracking for scope keywords and scope-introducing calls.
//!
//! PDX script resolves `PREV`/`ROOT`/`FROM` against the scopes entered while the script
//! runs, so the HIR has to carry more than the current scope: `PREV` is the scope the
//! current one was pushed from and `ROOT` is the scope the execution started in. The chain
//! is an immutable linked list: a scope-pushing block creates one node linked to the
//! enclosing chain and a keyword block reuses the node it redirects to, so lowering keeps
//! one small node per pushed scope instead of a stack per statement.
//!
//! CWTools `## replace_scope` annotations rebind the scope keywords for a block. CWTools
//! semantics (`ReplaceScopes`: `this`, `root`, `from`, `fromfrom`): `this` replaces the
//! current scope, `root` replaces the root binding, and `from`/`fromfrom` replace the event
//! sender chain. The bindings are carried on the chain so nested blocks inherit them, just
//! like the scope stack itself.
//!
//! Everything the chain cannot resolve becomes [`Scope::Unknown`]. The scope check skips
//! unknown scopes, so an unresolved keyword suppresses reports instead of guessing a scope
//! that could turn into a false `TPD1003`.

use tpd_span::Name;

use crate::context::Scope;

use super::Lowerer;

/// How a statement's block relates to the enclosing scope chain.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ScopeStep {
    /// The block keeps the current scope (trigger/effect/data fields and `THIS`).
    Keep,
    /// The block pushes a new scope (iterator, literal scope block, definition id).
    Push,
    /// The block enters the scope `levels` links out (`PREV` = 1, `PREVPREV` = 2, ...).
    Previous(usize),
    /// The block enters the scope the file was lowered in (`ROOT`).
    Root,
    /// The block enters a scope whose relation to the chain is not modelled.
    Detach,
}

/// Scope bindings a `## replace_scope` annotation installs for a block.
///
/// `this`/`root`/`from`/`fromfrom` are the CWTools keys; an unknown or open annotation
/// mapping records `Some(Scope::Unknown)` so the keyword resolves to unknown instead of
/// the enclosing value (which would be a guess).
#[derive(Clone, Debug, Default)]
pub(crate) struct ChainOverrides {
    pub(crate) this: Option<Scope>,
    pub(crate) root: Option<Scope>,
    pub(crate) from: Option<Scope>,
    pub(crate) fromfrom: Option<Scope>,
}

impl ChainOverrides {
    fn is_empty(&self) -> bool {
        self.this.is_none() && self.root.is_none() && self.from.is_none() && self.fromfrom.is_none()
    }

    /// `self` with `added` taking precedence.
    fn merged(&self, added: &Self) -> Self {
        if added.is_empty() {
            return self.clone();
        }
        Self {
            this: added.this.clone().or_else(|| self.this.clone()),
            root: added.root.clone().or_else(|| self.root.clone()),
            from: added.from.clone().or_else(|| self.from.clone()),
            fromfrom: added.fromfrom.clone().or_else(|| self.fromfrom.clone()),
        }
    }
}

/// Chain of scopes enclosing the current lowering position, innermost last.
pub(crate) struct ScopeChain<'a> {
    current: Scope,
    parent: Option<&'a ScopeChain<'a>>,
    overrides: ChainOverrides,
}

/// File root of a chain broken by a keyword whose target relation is not modelled.
///
/// `OWNER = { ... }` and friends enter a scope the chain cannot derive; linking them to an
/// unknown root keeps `ROOT`/`PREV` inside them unknown instead of resolving to a guess.
static UNKNOWN_ROOT: ScopeChain<'static> = ScopeChain {
    current: Scope::Unknown,
    parent: None,
    overrides: ChainOverrides {
        this: None,
        root: None,
        from: None,
        fromfrom: None,
    },
};

impl<'a> ScopeChain<'a> {
    /// Chain for a file lowered from `scope`.
    pub(crate) fn root(scope: Scope) -> Self {
        Self {
            current: scope,
            parent: None,
            overrides: ChainOverrides::default(),
        }
    }

    /// Scope of the node being lowered.
    pub(crate) fn current(&self) -> &Scope {
        &self.current
    }

    /// Chain of the block a statement enters, given how its key relates to the chain and
    /// the `## replace_scope` bindings installed by the field.
    ///
    /// Always returns an owned node so the caller's statement owns the chain node for its
    /// block: shared nodes stay immutable and are never mutated by a nested push.
    pub(crate) fn entered<'b>(
        &'b self,
        step: ScopeStep,
        scope: &Scope,
        overrides: &ChainOverrides,
    ) -> ScopeChain<'b> {
        let parent: &'b ScopeChain<'b> = self;
        let merged = self.overrides.merged(overrides);
        match step {
            ScopeStep::Keep => ScopeChain {
                current: self.current.clone(),
                parent: self.parent,
                overrides: merged,
            },
            ScopeStep::Push => ScopeChain {
                current: scope.clone(),
                parent: Some(parent),
                overrides: merged,
            },
            ScopeStep::Previous(levels) => match self.ancestor(levels) {
                Some(node) => ScopeChain {
                    current: node.current.clone(),
                    parent: node.parent,
                    overrides: merged,
                },
                // `PREV` past the file root has no statically known target; keep the block
                // in unknown scope so its contents cannot be reported against a guess.
                None => ScopeChain {
                    current: Scope::Unknown,
                    parent: None,
                    overrides: merged,
                },
            },
            ScopeStep::Root => ScopeChain {
                current: self.root_scope(),
                parent: None,
                overrides: merged,
            },
            ScopeStep::Detach => ScopeChain {
                current: scope.clone(),
                parent: Some(&UNKNOWN_ROOT),
                overrides: merged,
            },
        }
    }

    /// Scope `levels` links out (`PREV` is one link); unknown past the file root.
    fn previous(&self, levels: usize) -> Scope {
        let mut node = self;
        for _ in 0..levels {
            match node.parent {
                Some(parent) => node = parent,
                None => return Scope::Unknown,
            }
        }
        node.current.clone()
    }

    /// Scope of the file root, honouring a `## replace_scope` root binding.
    fn root_scope(&self) -> Scope {
        let mut node = self;
        loop {
            if let Some(root) = &node.overrides.root {
                return root.clone();
            }
            match node.parent {
                Some(parent) => node = parent,
                None => return node.current.clone(),
            }
        }
    }

    /// Chain node `levels` links out, when the chain is that deep.
    fn ancestor(&self, levels: usize) -> Option<&ScopeChain<'a>> {
        let mut node = self;
        for _ in 0..levels {
            node = node.parent?;
        }
        Some(node)
    }
}

impl Lowerer<'_> {
    /// Resolves a scope keyword to the scope its block enters.
    ///
    /// `PREV`/`PREVPREV`/... follow the chain outwards, `ROOT` jumps to the root binding and
    /// `FROM`/`FROMFROM` use the event sender chain when lowering has no static record of
    /// the sender (`FROM` otherwise mirrors `PREV`). A `## replace_scope` binding wins over
    /// the chain. Other scope keywords name scopes by game state (`OWNER`, `CAPITAL`, ...),
    /// so their target stays unknown.
    pub(super) fn keyword_step(&self, chain: &ScopeChain<'_>, keyword: &str) -> (Scope, ScopeStep) {
        let overrides = &chain.overrides;
        match keyword {
            "this" => match &overrides.this {
                Some(scope) => (scope.clone(), ScopeStep::Push),
                None => (chain.current().clone(), ScopeStep::Keep),
            },
            "root" => match &overrides.root {
                Some(scope) => (scope.clone(), ScopeStep::Push),
                None => (chain.root_scope(), ScopeStep::Root),
            },
            "prev" => (chain.previous(1), ScopeStep::Previous(1)),
            "prevprev" => (chain.previous(2), ScopeStep::Previous(2)),
            "prevprevprev" => (chain.previous(3), ScopeStep::Previous(3)),
            "prevprevprevprev" => (chain.previous(4), ScopeStep::Previous(4)),
            "from" => match &overrides.from {
                Some(scope) => (scope.clone(), ScopeStep::Push),
                None => (chain.previous(1), ScopeStep::Previous(1)),
            },
            "from.from" | "fromfrom" => match &overrides.fromfrom {
                Some(scope) => (scope.clone(), ScopeStep::Push),
                None => (chain.previous(2), ScopeStep::Previous(2)),
            },
            "from.from.from" | "fromfromfrom" => (chain.previous(3), ScopeStep::Previous(3)),
            "from.from.from.from" | "fromfromfromfrom" => {
                (chain.previous(4), ScopeStep::Previous(4))
            }
            _ => (Scope::Unknown, ScopeStep::Detach),
        }
    }

    /// Scope bindings of a field's `## replace_scope` annotation.
    ///
    /// An open (`any`) or unknown annotation resolves to [`Scope::Unknown`] so blocks under
    /// it are not checked against a guessed scope.
    pub(super) fn chain_overrides(
        &self,
        field_scope: Option<&tpd_config::FieldScope>,
    ) -> ChainOverrides {
        let Some(field_scope) = field_scope else {
            return ChainOverrides::default();
        };
        let replace = &field_scope.replace;
        let map = |scope: &Option<Name>| {
            scope
                .as_ref()
                .map(|scope| self.scope_from_annotation(scope.as_str()))
        };
        ChainOverrides {
            this: map(&replace.this),
            root: map(&replace.root),
            from: map(&replace.from),
            fromfrom: map(&replace.fromfrom),
        }
    }

    /// Scope pushed by a `prefix:` scope reference (`mio:<id>`, `sp:<id>`, ...).
    ///
    /// The pinned config's `links` declare the scope each prefix opens; only concrete output
    /// scopes are used. Dynamic data prefixes (`var:`, `temp_var:`, `scope:`) hold a
    /// run-time scope, so their blocks become [`Scope::Unknown`] instead of inheriting a
    /// statically wrong enclosing scope.
    pub(super) fn prefix_scope(&self, key: &str) -> Option<Scope> {
        let (prefix, _) = key.split_once(':')?;
        let prefix = prefix.to_ascii_lowercase();
        let wanted = format!("{prefix}:");
        for link in self.schema.links.values() {
            let Some(link_prefix) = &link.prefix else {
                continue;
            };
            if !link_prefix.as_str().eq_ignore_ascii_case(&wanted) {
                continue;
            }
            let Some(output) = link.output_scope.as_ref() else {
                return matches!(prefix.as_str(), "var" | "temp_var" | "scope")
                    .then_some(Scope::Unknown);
            };
            return match self.scope_from_annotation(output.as_str()) {
                Scope::Known(_) => Some(Scope::Known(Name::new(
                    output.as_str().trim().to_ascii_lowercase(),
                ))),
                Scope::Unknown => Some(Scope::Unknown),
            };
        }
        None
    }

    /// Scope named by a `## push_scope`/`## replace_scope` annotation.
    ///
    /// Only names the schema knows become a checked scope: `any`, `invalid`, `no_scope`,
    /// unknown names, and annotations the config does not define stay unknown so the check
    /// does not report against a scope the rest of the tool cannot reason about. Brace lists
    /// (`{ unit_leader character }`) stay as one union token; the checker expands them.
    pub(super) fn scope_from_annotation(&self, name: &str) -> Scope {
        let lower = name.trim().to_ascii_lowercase();
        if lower.is_empty()
            || matches!(
                lower.as_str(),
                "any" | "invalid" | "no_scope" | "unknown" | "none"
            )
        {
            return Scope::Unknown;
        }
        if lower.starts_with('{') && lower.ends_with('}') {
            return Scope::Known(Name::new(lower));
        }
        if self.schema.index().scope_id(&lower).is_some() {
            Scope::Known(Name::new(lower))
        } else {
            Scope::Unknown
        }
    }

    /// Scope pushed by an effect iterator (`## push_scope`), when it declares one.
    pub(super) fn scope_after_effect(&self, name: &str) -> Option<Scope> {
        let overloads = self.schema.effects.get(name)?;
        let pushed = overloads
            .iter()
            .find_map(|overload| overload.scope_out.clone())?;
        Some(self.scope_from_annotation(pushed.as_str()))
    }

    /// Scope pushed by a scope-introducing trigger block (`any_owned_state`, ...).
    ///
    /// CWTools annotates iterator triggers with `## push_scope`; the block body then runs in
    /// that scope. Only one concrete annotation shared by every overload is trusted: `any`,
    /// several different scopes, or an overload without an annotation keep the enclosing
    /// scope (or leave it unknown), so nested scope checks stay conservative.
    pub(super) fn scope_after_trigger(&self, name: &str) -> Option<Scope> {
        let overloads = self.schema.triggers.get(name)?;
        let mut pushed: Option<&Name> = None;
        for overload in overloads {
            let Some(candidate) = &overload.scope_out else {
                return None;
            };
            if !is_concrete_scope(candidate.as_str()) {
                return Some(Scope::Unknown);
            }
            match pushed {
                Some(previous) if previous != candidate => return Some(Scope::Unknown),
                Some(_) => {}
                None => pushed = Some(candidate),
            }
        }
        pushed.map(|pushed| self.scope_from_annotation(pushed.as_str()))
    }
}

/// True for a single concrete scope name, false for `any` and brace lists.
fn is_concrete_scope(scope: &str) -> bool {
    !scope.eq_ignore_ascii_case("any") && scope.split_whitespace().count() == 1
}
