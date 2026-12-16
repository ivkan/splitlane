//! JSON layout application and collapsing a container to one pane.
//!
//! Part of the workspace_ops decomposition.

use std::collections::VecDeque;
use std::path::PathBuf;

use gpui::{Context, Entity, Focusable, Window};
use splitlane_config::schema::LayoutNode;

use crate::SplitlaneApp;
use crate::layout::{LayoutTree, MAX_PANES};
use crate::pane::Pane;

impl SplitlaneApp {
    /// Apply a layout from a `LayoutNode` (deserialized JSON) to the active workspace.
    ///
    /// Handles pane count mismatch: spawns new panes when the layout has more
    /// leaves than available, drops extras when fewer. Exits zoom first.
    pub(crate) fn apply_layout_from_json(
        &mut self,
        layout: &mut LayoutNode,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        // Validate the layout (clamps ratios, pads children, etc.)
        splitlane_config::loader::validate_layout(layout);

        let needed = layout.leaf_count();
        if needed == 0 {
            return Err("Layout has no panes".into());
        }
        if needed > MAX_PANES {
            return Err(format!("Layout exceeds maximum pane count ({MAX_PANES})"));
        }

        if let Some(ws) = self.active_workspace_mut() {
            ws.exit_zoom(cx);
        }

        let Some(ws) = self.active_workspace_mut() else {
            return Err("No active workspace".into());
        };

        // Collect existing panes and drop the old tree
        let existing: Vec<Entity<Pane>> = ws
            .root
            .take()
            .map(|r| r.collect_leaves())
            .unwrap_or_default();

        // Keep only the panes we need; extras are dropped with the old tree
        let mut pane_deque: VecDeque<Entity<Pane>> = existing.into_iter().take(needed).collect();

        let ws_id = ws.id;
        let fallback_cwd = PathBuf::from(&ws.cwd);
        // No agent surfaces to place: an applied layout describes shells and
        // markdown, and any agent already in the tree keeps the pane it is in
        // (the panes above are reused, not rebuilt).
        let agent_views = std::collections::HashMap::new();
        // Normalized: `workspace.restore_layout` takes whatever its caller
        // sent, and a container holds one row or one column.
        let tree = LayoutTree::from_layout_node_normalized(layout, &mut pane_deque, &mut |node| {
            let surfaces = match node {
                LayoutNode::Pane { surfaces } => surfaces.as_slice(),
                _ => &[],
            };
            SplitlaneApp::spawn_pane_from_surfaces(ws_id, surfaces, &fallback_cwd, &agent_views, cx)
        });
        let Some(tree) = tree else {
            return Err("Layout has no panes".into());
        };

        let Some(ws) = self.active_workspace_mut() else {
            return Err("No active workspace".into());
        };
        ws.root = Some(tree);
        // A diff pane this layout spawned needs its app-side host, exactly as
        // one restored at launch does (`bootstrap.rs`): without it the pane's
        // file column reads "No Git repository" beside the diff it describes.
        if self.active_container_shows_a_diff(cx) {
            self.rebuild_diff_view(cx);
        }
        self.save_session(cx);
        cx.notify();

        Ok(())
    }

    /// Close every pane of `keep`'s container except `keep`.
    ///
    /// **The target is named, not inferred**, and that is the whole reason this
    /// is a row in a pane's own `\u{22ef}` menu rather than a toolbar button or a
    /// chord. A menu opened from a pane header has already said which pane it
    /// means by being where it is; a button would have to mean "the focused
    /// one", which is exactly the implicit target that made the old `\u{2325}\`
    /// surprising. It is rare and it is destructive, so it gets no chord either
    /// - one slip away from the gesture that adds is the wrong place for it.
    ///
    /// A page of reasoning about *which* pane to keep went with the inference,
    /// and so did the two cross-vendor findings that had corrected it. The one
    /// rule that survives is a fact about the caller rather than a choice made
    /// here: an empty pane draws no `\u{22ef}` at all ("no status word, no context
    /// and no `\u{22ef}` menu either"), so the launcher cannot be `keep`.
    ///
    /// Closing really closes - the same path the slot header's `\u{d7}` takes, so
    /// an agent surface is parked rather than lost.
    pub(crate) fn collapse_to_pane(
        &mut self,
        keep: &Entity<Pane>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(workspace_idx) = self.workspaces.iter().position(|ws| ws.contains_pane(keep))
        else {
            return;
        };
        if let Some(ws) = self.workspaces.get_mut(workspace_idx) {
            ws.exit_zoom(cx);
        }
        let Some(ws) = self.workspaces.get(workspace_idx) else {
            return;
        };
        let Some(root) = &ws.root else { return };
        let doomed: Vec<Entity<Pane>> = root
            .collect_leaves()
            .into_iter()
            .filter(|pane| pane != keep)
            .collect();
        if doomed.is_empty() {
            return;
        }
        let Some(ws) = self.workspaces.get_mut(workspace_idx) else {
            return;
        };
        for pane in &doomed {
            let Some(root) = ws.root.take() else { break };
            let (new_root, _removed) = root.remove_pane(pane);
            ws.root = new_root;
        }
        keep.read(cx).focus_handle(cx).focus(window, cx);
        self.save_session(cx);
        cx.notify();
    }
}
