//! Copy handle into a [`crate::HirArena`].

use std::fmt;

/// Copy handle of one lowered node in a [`crate::HirArena`](crate::HirArena).
///
/// Nodes refer to children and parents by handle instead of owning them, so the lowered tree
/// is a flat vector with no `Box`ed nodes and no retained syntax nodes. Handles are only valid
/// for the arena that produced them; the arena is owned by the [`crate::HirFile`].
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct HirId(u32);

impl HirId {
    /// Creates a handle from a node index.
    ///
    /// Lowering is the only producer; consumers pass handles back unchanged.
    pub(crate) const fn new(index: u32) -> Self {
        Self(index)
    }

    /// Zero-based index of the node inside its arena.
    #[must_use]
    pub const fn index(self) -> u32 {
        self.0
    }
}

impl fmt::Debug for HirId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "HirId({})", self.0)
    }
}
