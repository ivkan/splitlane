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

    /// The session open as `from` goes by `to` now, in the same column. When
    /// `to` is open as well, the column showing `from` closes instead.
    pub(crate) fn rekey(&mut self, from: SessionKey, to: SessionKey) {
        if self.replaced == Some(from) {
            self.replaced = Some(to);
        }
        let Some(at) = self.position(from) else {
            return;
        };
        if self.position(to).is_some() {
            self.close(at);
        } else {
            self.keys[at] = to;
        }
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

    /// The columns a session file names, as far as they still make sense:
    /// no more than fit, none twice, and a current one among them.
    pub(crate) fn restored(keys: impl IntoIterator<Item = SessionKey>, current: usize) -> Self {
        let mut panes = Self::default();
        for key in keys {
            if panes.keys.len() < MAX_PANES && panes.position(key).is_none() {
                panes.keys.push(key);
            }
        }
        panes.current = current.min(panes.keys.len().saturating_sub(1));
        panes
    }

    fn position(&self, key: SessionKey) -> Option<usize> {
        self.keys.iter().position(|open| *open == key)
    }
}

/// How the right side is shared, kept while the Overview is closed so it
/// opens as it was left.
#[derive(Debug, Clone, Default)]
pub(crate) struct OverviewSizes {
    /// The queue's width once a divider was dragged; until then it takes what
    /// the columns leave.
    pub(crate) queue_w: Option<f32>,
    /// The left column's share of the room two columns have.
    pub(crate) left_share: Option<f32>,
    /// Widths read from the last frame, for a drag to start from.
    pub(crate) row_w: std::rc::Rc<std::cell::Cell<f32>>,
    pub(crate) queue_seen: std::rc::Rc<std::cell::Cell<f32>>,
    pub(crate) columns_w: std::rc::Rc<std::cell::Cell<f32>>,
}

/// Which divider is being dragged, and from where.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct DividerDrag {
    pub(crate) divider: Divider,
    pub(crate) start_x: f32,
    pub(crate) start_value: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Divider {
    /// Between the queue and the first column.
    Queue,
    /// Between the two columns.
    Columns,
}

/// A size read back from the session file, where a hand edit or a file from
/// a far larger screen could have put anything. A width is used only when it
/// is a width; a share only between the narrowest the drag allows and its
/// mirror.
pub(crate) fn restored_queue_width(width: Option<f32>) -> Option<f32> {
    width.filter(|w| w.is_finite() && *w > 0.0)
}

pub(crate) fn restored_left_share(share: Option<f32>) -> Option<f32> {
    share.filter(|s| s.is_finite()).map(|s| s.clamp(0.1, 0.9))
}

/// The queue's width after a drag of `delta`, leaving every open column its
/// minimum.
pub(crate) fn dragged_queue_width(
    start: f32,
    delta: f32,
    row_w: f32,
    columns: usize,
    queue_min: f32,
    pane_min: f32,
    divider: f32,
) -> f32 {
    let room = row_w - columns as f32 * (pane_min + divider);
    (start + delta).min(room).max(queue_min)
}

/// The left column's share after a drag of `delta` across `area_w`, the room
/// both columns and the divider between them take.
pub(crate) fn dragged_left_share(
    start: f32,
    delta: f32,
    area_w: f32,
    pane_min: f32,
    divider: f32,
) -> f32 {
    let room = area_w - divider;
    if room <= 2.0 * pane_min {
        return 0.5;
    }
    let left = (start * room + delta).clamp(pane_min, room - pane_min);
    left / room
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(id: u64) -> SessionKey {
        SessionKey::Surface(id)
    }

    #[test]
    fn columns_read_back_keep_to_what_fits() {
        let panes = OverviewPanes::restored([s(1), s(1), s(2), s(3)], 5);
        assert_eq!(panes.keys(), [s(1), s(2)]);
        assert_eq!(panes.current(), Some(s(2)));
        let none = OverviewPanes::restored([], 1);
        assert_eq!(none.current(), None);
    }

    #[test]
    fn a_session_given_a_record_keeps_its_column() {
        let pane = SessionKey::Pane(7);
        let mut panes = OverviewPanes::restored([s(1), pane], 1);
        panes.rekey(pane, s(9));
        assert_eq!(panes.keys(), [s(1), s(9)]);
        assert_eq!(panes.current(), Some(s(9)));
        // Already open under the new key: the duplicate column closes.
        let mut panes = OverviewPanes::restored([s(9), pane], 1);
        panes.rekey(pane, s(9));
        assert_eq!(panes.keys(), [s(9)]);
        assert_eq!(panes.current(), Some(s(9)));
    }

    #[test]
    fn sizes_read_back_are_sizes() {
        assert_eq!(restored_queue_width(Some(f32::NAN)), None);
        assert_eq!(restored_queue_width(Some(-4.0)), None);
        assert_eq!(restored_queue_width(Some(420.0)), Some(420.0));
        assert_eq!(restored_left_share(Some(3.0)), Some(0.9));
        assert_eq!(restored_left_share(Some(f32::INFINITY)), None);
        assert_eq!(restored_left_share(Some(0.4)), Some(0.4));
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
    fn the_queue_leaves_every_column_its_minimum() {
        // 1400 wide, two columns of at least 320 with 10 px dividers.
        let w = |start, delta| dragged_queue_width(start, delta, 1400.0, 2, 420.0, 320.0, 10.0);
        assert_eq!(w(440.0, 100.0), 540.0);
        assert_eq!(
            w(440.0, 900.0),
            1400.0 - 660.0,
            "the columns keep their minimum"
        );
        assert_eq!(w(440.0, -300.0), 420.0, "the queue keeps its own");
    }

    #[test]
    fn a_column_keeps_its_minimum() {
        let share = |start, delta| dragged_left_share(start, delta, 1010.0, 320.0, 10.0);
        assert_eq!(share(0.5, 0.0), 0.5);
        assert_eq!(share(0.5, 100.0), 0.6);
        assert_eq!(
            share(0.5, 900.0),
            0.68,
            "the right column keeps 320 of 1000"
        );
        assert_eq!(share(0.5, -900.0), 0.32);
        assert_eq!(
            dragged_left_share(0.7, 50.0, 500.0, 320.0, 10.0),
            0.5,
            "no room: halves"
        );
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
