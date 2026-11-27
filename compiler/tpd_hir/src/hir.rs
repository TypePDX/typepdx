//! Lowered HIR nodes and the flat arena that owns them.
//!
//! The lowered tree is a vector of nodes plus a parallel parent link per node. Statements,
//! blocks and bare atoms are all nodes; statements and blocks address children by
//! [`HirId`] instead of owning them, so lowering never allocates a node on the heap per
//! child and the HIR never retains the syntax tree it was lowered from. Everything a later
//! pass needs (spans, the typed operator, the quoted-atom flag, the focus context) is
//! captured during lowering.

use tpd_span::{Name, Span};

use crate::context::{CallKind, Context, Scope};
use crate::id::HirId;

/// Operator token of a statement, classified once during lowering.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum Operator {
    /// `=`, assignment (also the PDX comparison spelling).
    Assign,
    /// `==`, explicit equality.
    Equals,
    /// `!=` or `<>`, inequality.
    NotEquals,
    /// `<`.
    Less,
    /// `>`.
    Greater,
    /// `<=`.
    LessOrEqual,
    /// `>=`.
    GreaterOrEqual,
    /// `?=`, conditional assignment.
    QueryAssign,
}

impl Operator {
    /// True for the relational spellings (`<`, `>`, `<=`, `>=`, `!=`, `<>`).
    ///
    /// `=` and `==` are assignments/equalities and stay calls; the resolver only exempts
    /// relational statements from unknown-call reporting.
    #[must_use]
    pub fn is_comparison(self) -> bool {
        matches!(
            self,
            Self::NotEquals | Self::Less | Self::Greater | Self::LessOrEqual | Self::GreaterOrEqual
        )
    }
}

/// One lowered atom value: the cleaned text, whether it was quoted, and its source range.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AtomValue {
    name: Name,
    quoted: bool,
    span: Span,
}

impl AtomValue {
    pub(crate) fn new(name: Name, quoted: bool, span: Span) -> Self {
        Self { name, quoted, span }
    }

    /// Cleaned atom text (comments dropped, one pair of surrounding quotes removed).
    #[must_use]
    pub fn name(&self) -> &Name {
        &self.name
    }

    /// Cleaned atom text as a string slice.
    #[must_use]
    pub fn as_str(&self) -> &str {
        self.name.as_str()
    }

    /// True when the raw value started with a double quote.
    ///
    /// Consumers that treat quoted values as display text (`localisation_inline`, data-level
    /// references) need the flag before cleaning removed the quotes.
    #[must_use]
    pub fn is_quoted(&self) -> bool {
        self.quoted
    }

    /// Byte range of the value node in the source file.
    #[must_use]
    pub fn span(&self) -> Span {
        self.span
    }

    /// True when cleaning produced no text.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.name.is_empty()
    }
}

/// Value of a lowered statement.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum HirValue {
    /// Scalar atom value.
    Atom(AtomValue),
    /// Block value, addressed in the arena.
    Block(HirId),
    /// No value (malformed input).
    None,
}

impl HirValue {
    /// Block handle, when the statement has a block value.
    #[must_use]
    pub fn block_id(&self) -> Option<HirId> {
        match self {
            Self::Block(block) => Some(*block),
            Self::Atom(_) | Self::None => None,
        }
    }

    /// Atom value, when the statement has one.
    #[must_use]
    pub fn atom(&self) -> Option<&AtomValue> {
        match self {
            Self::Atom(atom) => Some(atom),
            Self::Block(_) | Self::None => None,
        }
    }
}

/// One lowered statement.
#[derive(Clone, Debug)]
pub struct HirStatement {
    /// Raw statement key.
    pub key: Name,
    /// Canonical schema key when the key matched case-insensitively.
    pub schema_key: Option<Name>,
    /// Context the statement appears in.
    pub context: Context,
    /// Call classification of the key.
    pub call: CallKind,
    /// Scope the statement is evaluated in.
    pub scope: Scope,
    /// Byte range of the original statement node, including its leading trivia.
    pub span: Span,
    /// Operator token, when the parser produced one.
    pub operator: Option<Operator>,
    /// True when the statement sits inside a `focus`/`shared_focus` definition.
    pub focus_context: bool,
    /// True when the statement sits inside a content definition body.
    pub definition_field: bool,
    /// Lowered value.
    pub value: HirValue,
}

impl HirStatement {
    /// Byte start of the original statement node.
    #[must_use]
    pub const fn start(&self) -> u32 {
        self.span.start()
    }

    /// Block value handle, when the statement has a block.
    #[must_use]
    pub fn block_id(&self) -> Option<HirId> {
        self.value.block_id()
    }
}

/// One lowered block.
#[derive(Clone, Debug)]
pub struct HirBlock {
    /// Context of the block.
    pub context: Context,
    /// Scope of the block.
    pub scope: Scope,
    /// Byte range of the original block node, including its leading trivia.
    pub span: Span,
    /// Lowered child nodes.
    pub items: Vec<HirId>,
}

/// Borrowed view of one arena node.
#[derive(Clone, Copy, Debug)]
pub enum HirNode<'a> {
    /// A statement node.
    Statement(&'a HirStatement),
    /// An anonymous block node.
    Block(&'a HirBlock),
    /// A bare atom node.
    Atom(&'a AtomValue),
}

enum HirNodeData {
    Statement(HirStatement),
    Block(HirBlock),
    Atom(AtomValue),
}

/// Flat storage for the nodes of one lowered file.
///
/// Nodes are addressed by [`HirId`]. Every node except a root remembers the node that
/// contains it, which gives later passes the ancestor chain without syntax nodes.
#[derive(Default)]
pub struct HirArena {
    nodes: Vec<HirNodeData>,
    parents: Vec<Option<HirId>>,
}

impl HirArena {
    /// Number of nodes in the arena.
    #[must_use]
    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    /// True when the arena has no nodes.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    /// Borrowed view of a node.
    #[must_use]
    pub fn node(&self, id: HirId) -> Option<HirNode<'_>> {
        match self.nodes.get(Self::index(id))? {
            HirNodeData::Statement(statement) => Some(HirNode::Statement(statement)),
            HirNodeData::Block(block) => Some(HirNode::Block(block)),
            HirNodeData::Atom(atom) => Some(HirNode::Atom(atom)),
        }
    }

    /// Statement node, when `id` addresses one.
    #[must_use]
    pub fn statement(&self, id: HirId) -> Option<&HirStatement> {
        match self.nodes.get(Self::index(id))? {
            HirNodeData::Statement(statement) => Some(statement),
            HirNodeData::Block(_) | HirNodeData::Atom(_) => None,
        }
    }

    /// Anonymous block node, when `id` addresses one.
    #[must_use]
    pub fn block(&self, id: HirId) -> Option<&HirBlock> {
        match self.nodes.get(Self::index(id))? {
            HirNodeData::Block(block) => Some(block),
            HirNodeData::Statement(_) | HirNodeData::Atom(_) => None,
        }
    }

    /// Bare atom node, when `id` addresses one.
    #[must_use]
    pub fn atom(&self, id: HirId) -> Option<&AtomValue> {
        match self.nodes.get(Self::index(id))? {
            HirNodeData::Atom(atom) => Some(atom),
            HirNodeData::Statement(_) | HirNodeData::Block(_) => None,
        }
    }

    /// Parent node of `id`; `None` for a root item.
    #[must_use]
    pub fn parent(&self, id: HirId) -> Option<HirId> {
        self.parents.get(Self::index(id)).copied().flatten()
    }

    /// Child node handles of one node in source order.
    ///
    /// A block's children are its items; a statement's only child is its value block; an
    /// atom has none. Inline atom values are not nodes.
    #[must_use]
    pub fn children(&self, id: HirId) -> HirChildren<'_> {
        match self.node(id) {
            Some(HirNode::Statement(statement)) => HirChildren {
                items: &[],
                single: statement.value.block_id(),
                position: 0,
            },
            Some(HirNode::Block(block)) => HirChildren {
                items: &block.items,
                single: None,
                position: 0,
            },
            Some(HirNode::Atom(_)) | None => HirChildren {
                items: &[],
                single: None,
                position: 0,
            },
        }
    }

    /// Direct child items of a block; empty when `block` is not a block node.
    #[must_use]
    pub fn items(&self, block: HirId) -> &[HirId] {
        self.block(block)
            .map_or(&[], |block| block.items.as_slice())
    }

    /// Direct child statements of a block, with their handles.
    pub fn statements(&self, block: HirId) -> impl Iterator<Item = (HirId, &HirStatement)> + '_ {
        self.statements_of(self.items(block))
    }

    /// Statement nodes among a list of item handles, in order.
    pub fn statements_of<'a>(
        &'a self,
        items: &'a [HirId],
    ) -> impl Iterator<Item = (HirId, &'a HirStatement)> + 'a {
        items
            .iter()
            .filter_map(move |&id| self.statement(id).map(|statement| (id, statement)))
    }

    /// Direct child bare atoms of a block in source order.
    pub fn atoms(&self, block: HirId) -> impl Iterator<Item = &AtomValue> + '_ {
        self.items(block)
            .iter()
            .filter_map(move |&id| self.atom(id))
    }

    /// First direct child statement with the given key.
    #[must_use]
    pub fn field(&self, block: HirId, key: &str) -> Option<&HirStatement> {
        self.statements(block)
            .find(|(_, statement)| statement.key == key)
            .map(|(_, statement)| statement)
    }

    /// Atom value of the first direct child statement with the given key.
    ///
    /// Mirrors the syntax-level lookup: the first statement wins even when its value is a
    /// block, in which case there is no atom.
    #[must_use]
    pub fn field_atom(&self, block: HirId, key: &str) -> Option<&AtomValue> {
        self.field(block, key)?.value.atom()
    }

    /// Visits every node reachable from `roots` in pre-order.
    pub fn walk(&self, roots: &[HirId], mut visit: impl FnMut(HirId, HirNode<'_>)) {
        let mut stack: Vec<HirId> = roots.iter().rev().copied().collect();
        while let Some(id) = stack.pop() {
            let Some(node) = self.node(id) else {
                continue;
            };
            visit(id, node);
            match node {
                HirNode::Statement(statement) => {
                    if let Some(block) = statement.value.block_id() {
                        stack.push(block);
                    }
                }
                HirNode::Block(block) => {
                    stack.extend(block.items.iter().rev().copied());
                }
                HirNode::Atom(_) => {}
            }
        }
    }

    pub(crate) fn push_statement(
        &mut self,
        statement: HirStatement,
        parent: Option<HirId>,
    ) -> HirId {
        self.push(HirNodeData::Statement(statement), parent)
    }

    pub(crate) fn push_block(&mut self, block: HirBlock, parent: Option<HirId>) -> HirId {
        self.push(HirNodeData::Block(block), parent)
    }

    pub(crate) fn push_atom(&mut self, atom: AtomValue, parent: Option<HirId>) -> HirId {
        self.push(HirNodeData::Atom(atom), parent)
    }

    pub(crate) fn set_statement_value(&mut self, id: HirId, value: HirValue) {
        if let Some(HirNodeData::Statement(statement)) = self.nodes.get_mut(Self::index(id)) {
            statement.value = value;
        }
    }

    pub(crate) fn set_block_items(&mut self, id: HirId, items: Vec<HirId>) {
        if let Some(HirNodeData::Block(block)) = self.nodes.get_mut(Self::index(id)) {
            block.items = items;
        }
    }

    fn push(&mut self, node: HirNodeData, parent: Option<HirId>) -> HirId {
        let index = u32::try_from(self.nodes.len()).unwrap_or(u32::MAX);
        let id = HirId::new(index);
        self.nodes.push(node);
        self.parents.push(parent);
        id
    }

    fn index(id: HirId) -> usize {
        usize::try_from(id.index()).unwrap_or(usize::MAX)
    }
}

/// Iterator over the children of one arena node.
pub struct HirChildren<'a> {
    items: &'a [HirId],
    single: Option<HirId>,
    position: usize,
}

impl Iterator for HirChildren<'_> {
    type Item = HirId;

    fn next(&mut self) -> Option<Self::Item> {
        if let Some(single) = self.single.take() {
            return Some(single);
        }
        let item = self.items.get(self.position).copied();
        self.position = self.position.saturating_add(1);
        item
    }
}

/// One lowered file: its arena, root items and root context.
pub struct HirFile {
    arena: HirArena,
    roots: Vec<HirId>,
    root_context: Context,
}

impl HirFile {
    pub(crate) fn new(arena: HirArena, roots: Vec<HirId>, root_context: Context) -> Self {
        Self {
            arena,
            roots,
            root_context,
        }
    }

    /// Arena that owns every node of this file.
    #[must_use]
    pub fn arena(&self) -> &HirArena {
        &self.arena
    }

    /// Root item handles in source order.
    #[must_use]
    pub fn roots(&self) -> &[HirId] {
        &self.roots
    }

    /// Context used to lower the file.
    #[must_use]
    pub fn root_context(&self) -> Context {
        self.root_context
    }

    /// Top-level statements in source order.
    pub fn statements(&self) -> impl Iterator<Item = (HirId, &HirStatement)> + '_ {
        self.arena.statements_of(&self.roots)
    }

    /// First top-level statement with the given key.
    #[must_use]
    pub fn statement(&self, key: &str) -> Option<&HirStatement> {
        self.statements()
            .find(|(_, statement)| statement.key == key)
            .map(|(_, statement)| statement)
    }

    /// Visits every node in the file in pre-order.
    pub fn walk(&self, visit: impl FnMut(HirId, HirNode<'_>)) {
        self.arena.walk(&self.roots, visit);
    }
}
