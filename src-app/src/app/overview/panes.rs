//! The sessions open on the Overview's right side, and which one is current.
//! Pure - unit-tested.
//!
//! One or two, side by side, from any projects. A click on a row replaces the
//! current one; `⌘⏎` opens a row beside it. A session is in one place at a
//! time: its terminal has one size, and a session drawn in two columns of
//! different widths would be resized by each in turn.

use crate::app::overview::model::SessionKey;

/// The most sessions open side by side. A third column would be too narrow
/// on an ordinary screen to work in.
pub(crate) const MAX_PANES: usize = 2;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct OverviewPanes {
    keys: Vec<SessionKey>,
    current: usize,
    /// What the current column showed before the last row replaced it.
    /// Walking the queue with the arrows replaces as it goes, so `⌘⏎` on the
    /// row you arrived at puts it beside the one you left.
    replaced: Option<SessionKey>,
}

impl OverviewPanes {
    pub(crate) fn keys(&self) -> &[SessionKey] {
        &self.keys
    }

    /// The session a click on a row would replace.
    pub(crate) fn current(&self) -> Option<SessionKey> {
        self.keys.get(self.current).copied()
    }

    pub(crate) fn current_index(&self) -> usize {
        self.current
    }

    /// Show `key` in the current column. One already open elsewhere becomes
    /// current where it is rather than moving or showing twice.
    pub(crate) fn show(&mut self, key: SessionKey) {
        if let Some(at) = self.position(key) {
            self.current = at;
        } else if self.keys.is_empty() {
            self.keys.push(key);
            self.current = 0;
        } else {
            self.replaced = Some(self.keys[self.current]);
            self.keys[self.current] = key;
        }
    }

    /// Open `key` beside the current column and make it current. With both
    /// columns taken it replaces the other one, so the session you were in
    /// stays where it is.
    pub(crate) fn beside(&mut self, key: SessionKey) {
        // Alone on the right because a row just replaced another: the one it
        // replaced comes back, and this one goes beside it.
        if self.keys == [key]
            && let Some(left) = self.replaced.filter(|left| *left != key)
        {
            self.keys = vec![left, key];
            self.current = 1;
            self.replaced = None;
            return;
        }
        if let Some(at) = self.position(key) {
            self.current = at;
            return;
        }
        if self.keys.len() < MAX_PANES {
            self.keys
                .insert((self.current + 1).min(self.keys.len()), key);
            self.current = (self.current + 1).min(self.keys.len() - 1);
        } else {
            let other = 1 - self.current.min(1);
            self.keys[other] = key;
            self.current = other;
        }
    }

    /// Make the column at `at` current.
    pub(crate) fn focus(&mut self, at: usize) {
        if at < self.keys.len() {
            self.current = at;
        }
    }

    /// Close the column at `at`. The session goes on; only its column goes.
    pub(crate) fn close(&mut self, at: usize) {
        if at >= self.keys.len() {
            return;
        }
        self.keys.remove(at);
        if at < self.current {
            self.current -= 1;
        }
        self.current = self.current.min(self.keys.len().saturating_sub(1));
    }

    /// Drop sessions that are gone, keeping the current one current when it
    /// is still there.
    pub(crate) fn retain(&mut self, alive: impl Fn(SessionKey) -> bool) {
        let current = self.current();
        self.keys.retain(|key| alive(*key));
        self.current = current
            .and_then(|key| self.position(key))
            .unwrap_or(0)
            .min(self.keys.len().saturating_sub(1));
    }

    fn position(&self, key: SessionKey) -> Option<usize> {
        self.keys.iter().position(|open| *open == key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(id: u64) -> SessionKey {
        SessionKey::Surface(id)
    }

    #[test]
    fn a_click_replaces_the_current_column() {
        let mut panes = OverviewPanes::default();
        panes.show(s(1));
        assert_eq!(panes.keys(), [s(1)]);
        panes.show(s(2));
        assert_eq!(panes.keys(), [s(2)]);
        assert_eq!(panes.current(), Some(s(2)));
    }

    #[test]
    fn beside_opens_a_second_column_and_takes_the_keyboard() {
        let mut panes = OverviewPanes::default();
        panes.show(s(1));
        panes.beside(s(2));
        assert_eq!(panes.keys(), [s(1), s(2)]);
        assert_eq!(panes.current(), Some(s(2)));
        // A click now replaces the column you are in, not the other one.
        panes.show(s(3));
        assert_eq!(panes.keys(), [s(1), s(3)]);
    }

    /// The keyboard path: the arrows replace as they go, so the row you
    /// arrived at is already showing; `⌘⏎` brings back the one you left.
    #[test]
    fn beside_on_the_row_shown_brings_back_the_one_it_replaced() {
        let mut panes = OverviewPanes::default();
        panes.show(s(1));
        panes.show(s(2));
        panes.beside(s(2));
        assert_eq!(panes.keys(), [s(1), s(2)]);
        assert_eq!(panes.current(), Some(s(2)));
    }

    #[test]
    fn beside_with_both_taken_replaces_the_other_column() {
        let mut panes = OverviewPanes::default();
        panes.show(s(1));
        panes.beside(s(2));
        panes.focus(0);
        panes.beside(s(3));
        assert_eq!(panes.keys(), [s(1), s(3)]);
        assert_eq!(panes.current(), Some(s(3)));
    }

    #[test]
    fn a_session_is_in_one_place() {
        let mut panes = OverviewPanes::default();
        panes.show(s(1));
        panes.beside(s(2));
        panes.focus(0);
        panes.show(s(2));
        assert_eq!(panes.keys(), [s(1), s(2)], "it is not shown twice");
        assert_eq!(panes.current(), Some(s(2)), "its column becomes current");
        panes.beside(s(1));
        assert_eq!(panes.keys(), [s(1), s(2)]);
        assert_eq!(panes.current(), Some(s(1)));
    }

    #[test]
    fn closing_a_column_leaves_the_other_current() {
        let mut panes = OverviewPanes::default();
        panes.show(s(1));
        panes.beside(s(2));
        panes.close(1);
        assert_eq!(panes.keys(), [s(1)]);
        assert_eq!(panes.current(), Some(s(1)));
        panes.beside(s(2));
        panes.close(0);
        assert_eq!(panes.keys(), [s(2)]);
        assert_eq!(panes.current(), Some(s(2)));
        panes.close(0);
        assert_eq!(panes.current(), None);
    }

    #[test]
    fn a_session_that_ended_leaves_its_column() {
        let mut panes = OverviewPanes::default();
        panes.show(s(1));
        panes.beside(s(2));
        panes.retain(|key| key != s(1));
        assert_eq!(panes.keys(), [s(2)]);
        assert_eq!(panes.current(), Some(s(2)));
    }
}
