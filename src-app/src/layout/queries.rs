//! Read-only traversal: focused-pane lookup, leaf counting, leaf extraction,
//! equalize-ratios mutator (mutates interior `Rc<Cell>` state, not tree shape).

use gpui::{App, Entity, Focusable, Window};

use crate::pane::Pane;

use super::tree::{LayoutTree, SplitDirection};

impl LayoutTree {
    /// Find the focused pane entity in the tree.
    pub fn focused_pane(&self, window: &Window, cx: &App) -> Option<Entity<Pane>> {
        match self {
            LayoutTree::Leaf(pane) => {
                if pane.read(cx).focus_handle(cx).is_focused(window) {
                    Some(pane.clone())
                } else {
                    None
                }
            }
            LayoutTree::Container { children, .. } => {
                for child in children {
                    if let Some(pane) = child.node.focused_pane(window, cx) {
                        return Some(pane);
                    }
                }
                None
            }
        }
    }

    /// Which way the outermost split runs, or `None` for a single pane.
    ///
    /// The toolbar's Orientation control states this and flips it; a tree with
    /// one leaf has no arrangement to state, which is a different answer from
    /// either direction and so gets its own.
    pub fn root_direction(&self) -> Option<SplitDirection> {
        match self {
            LayoutTree::Leaf(_) => None,
            LayoutTree::Container { direction, .. } => Some(*direction),
        }
    }

    /// Count the number of leaf (terminal) panes in the tree.
    pub fn leaf_count(&self) -> usize {
        match self {
            LayoutTree::Leaf(_) => 1,
            LayoutTree::Container { children, .. } => {
                children.iter().map(|c| c.node.leaf_count()).sum()
            }
        }
    }

    /// Collect all leaf pane entities in left-to-right (top-to-bottom) order.
    pub fn collect_leaves(&self) -> Vec<Entity<Pane>> {
        match self {
            LayoutTree::Leaf(pane) => vec![pane.clone()],
            LayoutTree::Container { children, .. } => children
                .iter()
                .flat_map(|c| c.node.collect_leaves())
                .collect(),
        }
    }

    /// Zero-alloc short-circuiting `any` over leaf panes - replaces
    /// `collect_leaves().iter().any(pred)`, which allocates a
    /// `Vec<Entity<Pane>>` (cloning every leaf) before scanning. The `&mut`
    /// predicate is reborrowed across recursion so a capturing closure (e.g.
    /// reading each pane via `cx`) composes naturally.
    pub fn any_leaf(&self, pred: &mut impl FnMut(&Entity<Pane>) -> bool) -> bool {
        match self {
            LayoutTree::Leaf(p) => pred(p),
            LayoutTree::Container { children, .. } => {
                for c in children {
                    if c.node.any_leaf(pred) {
                        return true;
                    }
                }
                false
            }
        }
    }

    /// True iff `pane` is a leaf anywhere in this tree. Zero-alloc membership
    /// test that short-circuits on the first match - replaces
    /// `collect_leaves().contains(&pane)`. Hot on the pane-event path where the
    /// owning workspace is resolved by membership.
    pub fn contains_leaf(&self, pane: &Entity<Pane>) -> bool {
        self.any_leaf(&mut |p| p == pane)
    }

    /// Return the first (leftmost/topmost) leaf entity without focusing it.
    pub fn first_leaf(&self) -> Option<Entity<Pane>> {
        match self {
            LayoutTree::Leaf(pane) => Some(pane.clone()),
            LayoutTree::Container { children, .. } => {
                children.first().and_then(|c| c.node.first_leaf())
            }
        }
    }
}
