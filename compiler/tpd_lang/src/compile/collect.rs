use tpd_diag::Diagnostic;
use tpd_span::Name;

use crate::ast::{
    CopyDef, CountryHistoryDef, DecisionCategoryDef, DecisionDef, EventDef, Extend, FocusTree,
    GameRule, GfxDecl, Guard, Idea, Item, LocDef, TechnologyDef, VariantKind,
};

use super::CompileOptions;
use super::variants::{RuntimeSelector, slice_matches, tree_names};

/// Decision together with the slice guards selecting it.
#[derive(Debug, Clone, Eq, PartialEq)]
pub(crate) struct CollectedDecision {
    /// Declaration.
    pub def: DecisionDef,
    /// Guards from enclosing `slice` cases.
    pub guards: Vec<Guard>,
}

/// Declarations collected from one source after variant/slice selection.
#[derive(Debug, Clone, Default, Eq, PartialEq)]
pub(crate) struct Collected {
    /// Focus trees.
    pub trees: Vec<FocusTree>,
    /// Ideas.
    pub ideas: Vec<Idea>,
    /// Events.
    pub events: Vec<EventDef>,
    /// Extend patches.
    pub extends: Vec<Extend>,
    /// Game rules.
    pub game_rules: Vec<GameRule>,
    /// Runtime variant selectors.
    pub selectors: Vec<RuntimeSelector>,
    /// Copies.
    pub copies: Vec<CopyDef>,
    /// Localisation blocks.
    pub locs: Vec<LocDef>,
    /// Gfx declarations.
    pub gfx: Vec<GfxDecl>,
    /// Characters.
    pub characters: Vec<crate::ast::CharacterDef>,
    /// Country histories.
    pub country_histories: Vec<CountryHistoryDef>,
    /// Technologies.
    pub technologies: Vec<TechnologyDef>,
    /// Decision categories.
    pub decision_categories: Vec<DecisionCategoryDef>,
    /// Decisions.
    pub decisions: Vec<CollectedDecision>,
}

impl Collected {
    fn push_copy(&mut self, copy: CopyDef) {
        self.copies.push(copy);
    }
}

pub(super) fn collect_item(
    item: &Item,
    collected: &mut Collected,
    options: &CompileOptions,
    path: &Name,
    guards: &[Guard],
    diagnostics: &mut Vec<Diagnostic>,
) {
    match item {
        Item::FocusTree(tree) => collected.trees.push(tree.clone()),
        Item::Idea(idea) => collected.ideas.push(idea.clone()),
        Item::Event(event) => collected.events.push(event.clone()),
        Item::Extend(extend) => collected.extends.push(extend.clone()),
        Item::GameRule(rule) => collected.game_rules.push(rule.clone()),
        Item::Copy(copy) => collected.push_copy(copy.clone()),
        Item::Localisation(loc) => collected.locs.push(loc.clone()),
        Item::Gfx(gfx) => collected.gfx.push(gfx.clone()),
        Item::Character(character) => collected.characters.push(character.clone()),
        Item::CountryHistory(history) => collected.country_histories.push(history.clone()),
        Item::Technology(technology) => collected.technologies.push(technology.clone()),
        Item::DecisionCategory(category) => {
            collected.decision_categories.push(category.clone());
        }
        Item::Decision(decision) => collected.decisions.push(CollectedDecision {
            def: decision.clone(),
            guards: guards.to_vec(),
        }),
        Item::Variant(variant) => match variant.kind {
            VariantKind::Runtime => {
                for case in &variant.cases {
                    let mut case_guards = guards.to_vec();
                    if !case.is_default {
                        case_guards.extend(case.guards.iter().cloned());
                    }
                    let trees = tree_names(&case.items);
                    if !trees.is_empty() {
                        collected.selectors.push(RuntimeSelector {
                            hook: variant.hook.clone(),
                            variant: variant.name.clone(),
                            guards: if case.is_default {
                                Vec::new()
                            } else {
                                case_guards.clone()
                            },
                            trees,
                            is_default: case.is_default,
                        });
                    }
                    let inner_guards = case_guards.clone();
                    for child in &case.items {
                        collect_item(child, collected, options, path, &inner_guards, diagnostics);
                    }
                }
            }
            VariantKind::Slice => {
                let mut matched = false;
                for case in &variant.cases {
                    let mut inner_guards = guards.to_vec();
                    if case.is_default {
                        if matched {
                            continue;
                        }
                    } else {
                        if matched
                            || !slice_matches(
                                &case.guards,
                                options,
                                &variant.name,
                                variant.span,
                                path,
                                diagnostics,
                            )
                        {
                            continue;
                        }
                        matched = true;
                        inner_guards.extend(case.guards.iter().cloned());
                    }
                    for child in &case.items {
                        collect_item(child, collected, options, path, &inner_guards, diagnostics);
                    }
                }
            }
        },
    }
}
