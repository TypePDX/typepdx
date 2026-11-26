//! CFG builder over the flat HIR.
//!
//! The builder keeps the block/edge vectors and walks the arena by handle. It only needs the
//! file text to echo the raw `limit` text of branch blocks; every structural fact comes from
//! HIR nodes and spans.

use tpd_hir::{Context, HirArena, HirFile, HirId, HirNode, HirStatement};

use super::{BasicBlock, BlockKind, CfgStatement, Edge, EdgeKind, Graph};

/// Builds a CFG for an effect block.
///
/// `source` is the file text the HIR was lowered from; it is only used to echo the raw
/// `limit = { ... }` text of branch blocks, exactly like the syntax-level implementation did.
#[must_use]
pub fn build_cfg(hir: &HirFile, block: HirId, source: &str) -> Graph {
    let mut builder = Builder {
        blocks: Vec::new(),
        edges: Vec::new(),
        hir,
        source,
    };
    let entry = builder.new_block(BlockKind::Entry, "entry".to_owned(), 0, 0);
    let exit = builder.new_block(BlockKind::Exit, "exit".to_owned(), 0, 0);
    let last = builder.build_items(hir.arena().items(block), entry);
    builder.edge(last, exit, EdgeKind::Exit);
    Graph {
        entry,
        exit,
        blocks: builder.blocks,
        edges: builder.edges,
    }
}

struct Builder<'a> {
    blocks: Vec<BasicBlock>,
    edges: Vec<Edge>,
    hir: &'a HirFile,
    source: &'a str,
}

impl Builder<'_> {
    fn new_block(&mut self, kind: BlockKind, label: String, start: usize, end: usize) -> u32 {
        let id = u32::try_from(self.blocks.len()).unwrap_or(u32::MAX);
        self.blocks.push(BasicBlock {
            id,
            kind,
            label,
            statements: Vec::new(),
            condition: None,
            weight: None,
            start,
            end,
        });
        id
    }

    fn set_meta(&mut self, id: u32, condition: Option<String>, weight: Option<String>) {
        if let Some(block) = self
            .blocks
            .get_mut(usize::try_from(id).unwrap_or(usize::MAX))
        {
            block.condition = condition;
            block.weight = weight;
        }
    }

    fn edge(&mut self, from: u32, to: u32, kind: EdgeKind) {
        self.edges.push(Edge { from, to, kind });
    }

    fn build_block_effects(&mut self, statement: &HirStatement, entry: u32) -> u32 {
        let Some(block) = statement.block_id() else {
            return entry;
        };
        let arena = self.hir.arena();
        let items: Vec<HirId> = arena
            .items(block)
            .iter()
            .copied()
            .filter(|&id| {
                arena
                    .statement(id)
                    .is_none_or(|statement| statement.key != "limit")
            })
            .collect();
        self.build_items(&items, entry)
    }

    fn build_items(&mut self, items: &[HirId], entry: u32) -> u32 {
        let mut current = entry;
        let mut index = 0_usize;
        while index < items.len() {
            let node = self.hir.arena().node(items[index]);
            match node {
                Some(HirNode::Statement(statement)) => {
                    let key = statement.key.as_str();
                    if is_if_key(key) {
                        let (merge, next) = self.build_if_chain(items, index, current);
                        current = merge;
                        index = next;
                        continue;
                    }
                    if is_random_key(key) {
                        current = self.build_random(statement, current);
                    } else if key == "while" {
                        current = self.build_loop(statement, current);
                    } else if is_iterator_key(key) {
                        current = self.build_iterator(statement, current);
                    } else {
                        let (start, end) = byte_bounds(statement.span);
                        let cfg_statement = CfgStatement {
                            key: statement.key.clone(),
                            context: context_label(statement.context).to_owned(),
                            scope: statement.scope.name().map(tpd_span::Name::new),
                            start,
                            end,
                        };
                        if let Some(block) =
                            self.blocks.iter_mut().find(|block| block.id == current)
                        {
                            block.statements.push(cfg_statement);
                        }
                        if let Some(block_id) = statement.block_id() {
                            let effect_body =
                                self.hir.arena().block(block_id).is_some_and(|block| {
                                    block.context == Context::Effect
                                        && block.items.iter().any(|&item| {
                                            self.hir.arena().statement(item).is_some_and(
                                                |statement| statement.context == Context::Effect,
                                            )
                                        })
                                });
                            if effect_body {
                                current =
                                    self.build_items(self.hir.arena().items(block_id), current);
                            }
                        }
                    }
                    index = index.saturating_add(1);
                }
                Some(HirNode::Block(block)) => {
                    current = self.build_items(&block.items, current);
                    index = index.saturating_add(1);
                }
                Some(HirNode::Atom(_)) | None => index = index.saturating_add(1),
            }
        }
        current
    }

    fn build_if_chain(&mut self, items: &[HirId], start: usize, current: u32) -> (u32, usize) {
        let Some(first) = statement_at(self.hir.arena(), items, start) else {
            return (current, start.saturating_add(1));
        };
        let (start_byte, end_byte) = byte_bounds(first.span);
        let merge = self.new_block(BlockKind::Merge, "if.end".to_owned(), start_byte, end_byte);
        let mut index = start;
        let mut previous_false: Option<u32> = None;
        let mut consumed_else = false;

        while let Some(statement) = statement_at(self.hir.arena(), items, index) {
            let key = statement.key.as_str();
            if !is_if_key(key) {
                break;
            }
            let (start_byte, end_byte) = byte_bounds(statement.span);

            if key == "else" {
                let body_entry = self.new_block(
                    BlockKind::Call,
                    "else.body".to_owned(),
                    start_byte,
                    end_byte,
                );
                if let Some(previous) = previous_false {
                    self.edge(previous, body_entry, EdgeKind::False);
                    previous_false = None;
                } else {
                    self.edge(current, body_entry, EdgeKind::Next);
                }
                let end = self.build_block_effects(statement, body_entry);
                self.edge(end, merge, EdgeKind::Next);
                consumed_else = true;
                index = index.saturating_add(1);
                break;
            }

            let condition = self.new_block(
                BlockKind::Branch,
                format!("{key} limit"),
                start_byte,
                end_byte,
            );
            let condition_text = condition_text(self.hir, statement, self.source);
            self.set_meta(condition, condition_text, None);
            if let Some(previous) = previous_false {
                self.edge(previous, condition, EdgeKind::False);
            } else {
                self.edge(current, condition, EdgeKind::Next);
            }
            let body_entry =
                self.new_block(BlockKind::Call, format!("{key}.body"), start_byte, end_byte);
            self.edge(condition, body_entry, EdgeKind::True);
            let end = self.build_block_effects(statement, body_entry);
            self.edge(end, merge, EdgeKind::Next);
            previous_false = Some(condition);
            index = index.saturating_add(1);
            if index >= items.len() {
                break;
            }
            let Some(next) = statement_at(self.hir.arena(), items, index) else {
                break;
            };
            if !matches!(next.key.as_str(), "else_if" | "else") {
                break;
            }
        }

        if let Some(previous) = previous_false
            && !consumed_else
        {
            self.edge(previous, merge, EdgeKind::False);
        }
        (merge, index)
    }

    fn build_random(&mut self, statement: &HirStatement, current: u32) -> u32 {
        let (start, end) = byte_bounds(statement.span);
        let dispatch = self.new_block(
            BlockKind::Random,
            format!("{} dispatch", statement.key),
            start,
            end,
        );
        self.edge(current, dispatch, EdgeKind::Next);
        let merge = self.new_block(BlockKind::Merge, "random.end".to_owned(), start, end);
        let Some(block) = statement.block_id() else {
            self.edge(dispatch, merge, EdgeKind::Exit);
            return merge;
        };
        for &item in self.hir.arena().items(block) {
            let Some(HirNode::Statement(case)) = self.hir.arena().node(item) else {
                continue;
            };
            if case.key == "log" || case.key == "seed" {
                continue;
            }
            if case.block_id().is_none() {
                continue;
            }
            let (case_start, case_end) = byte_bounds(case.span);
            let case_entry = self.new_block(
                BlockKind::Call,
                format!("case {}", case.key),
                case_start,
                case_end,
            );
            self.set_meta(case_entry, None, case_weight(case.key.as_str()));
            self.edge(dispatch, case_entry, EdgeKind::Label(case.key.to_string()));
            let case_end = self.build_block_effects(case, case_entry);
            self.edge(case_end, merge, EdgeKind::Next);
        }
        self.edge(dispatch, merge, EdgeKind::Exit);
        merge
    }

    fn build_loop(&mut self, statement: &HirStatement, current: u32) -> u32 {
        let (start, end) = byte_bounds(statement.span);
        let header = self.new_block(BlockKind::Loop, "while".to_owned(), start, end);
        self.edge(current, header, EdgeKind::Next);
        let merge = self.new_block(BlockKind::Merge, "while.end".to_owned(), start, end);
        let body_entry = self.new_block(BlockKind::Call, "while.body".to_owned(), start, end);
        self.edge(header, body_entry, EdgeKind::Body);
        let body_end = self.build_block_effects(statement, body_entry);
        self.edge(body_end, header, EdgeKind::Next);
        self.edge(header, merge, EdgeKind::Exit);
        merge
    }

    fn build_iterator(&mut self, statement: &HirStatement, current: u32) -> u32 {
        let (start, end) = byte_bounds(statement.span);
        let iterator = self.new_block(BlockKind::Iterator, statement.key.to_string(), start, end);
        self.edge(current, iterator, EdgeKind::Next);
        let merge = self.new_block(BlockKind::Merge, "iterator.end".to_owned(), start, end);
        let body_entry = self.new_block(
            BlockKind::Call,
            format!("{}.body", statement.key),
            start,
            end,
        );
        self.edge(iterator, body_entry, EdgeKind::Body);
        let body_end = self.build_block_effects(statement, body_entry);
        self.edge(body_end, merge, EdgeKind::Next);
        self.edge(iterator, merge, EdgeKind::Exit);
        merge
    }
}

fn byte_bounds(span: tpd_span::Span) -> (usize, usize) {
    (
        usize::try_from(span.start()).unwrap_or(0),
        usize::try_from(span.end()).unwrap_or(0),
    )
}

fn case_weight(key: &str) -> Option<String> {
    key.parse::<f64>().ok().map(|_| key.to_owned())
}

fn condition_text(hir: &HirFile, statement: &HirStatement, source: &str) -> Option<String> {
    let block = statement.block_id()?;
    let limit = hir.arena().field(block, "limit")?;
    let text = source.get(limit.span.to_usize_range())?;
    let compact = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if compact.is_empty() {
        return None;
    }
    let mut compact = compact;
    if compact.len() > 120 {
        compact.truncate(120);
        compact.push('…');
    }
    Some(compact)
}

fn context_label(context: Context) -> &'static str {
    match context {
        Context::Data => "data",
        Context::Trigger => "trigger",
        Context::Effect => "effect",
    }
}

fn statement_at<'a>(
    arena: &'a HirArena,
    items: &[HirId],
    index: usize,
) -> Option<&'a HirStatement> {
    arena.statement(items.get(index).copied()?)
}

fn is_if_key(key: &str) -> bool {
    matches!(key, "if" | "else_if" | "else")
}

fn is_random_key(key: &str) -> bool {
    matches!(key, "random_list" | "random" | "random_select_effect")
}

fn is_iterator_key(key: &str) -> bool {
    !is_random_key(key)
        && key != "while"
        && (key.starts_with("every_")
            || key.starts_with("any_")
            || key.starts_with("random_")
            || key.starts_with("ordered_"))
}
