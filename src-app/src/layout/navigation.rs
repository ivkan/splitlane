//! Focus helpers: the first leaf of a tree.
//!
//! Directional focus movement (`focus_left` and its siblings) lived here
//! until the Overview became the only mode; nothing draws panes any more, so
//! there is no spatial neighbour to move to.

use gpui::{App, Focusable, Window};

use super::tree::LayoutTree;

impl LayoutTree {
    /// Focus the first (leftmost/topmost) leaf in the tree.
    pub fn focus_first(&self, window: &mut Window, cx: &mut App) {
        match self {
            LayoutTree::Leaf(pane) => {
                pane.read(cx).focus_handle(cx).focus(window, cx);
            }
            LayoutTree::Container { children, .. } => {
                if let Some(first) = children.first() {
                    first.node.focus_first(window, cx);
                }
            }
        }
    }
}
