//! The Overview: one queue of every session across projects.
//!
//! [`model`] decides what the queue holds and in what order, from plain facts
//! about each session, with no window state involved. [`facts`] reads those
//! facts from live state, [`view`] draws the screen and [`rail`] the rail
//! beside it. [`panes`] keeps which sessions are open on the right, [`files`] a
//! session's files inside its column, and [`session_menu`] a session's menu.

pub mod answer;
pub mod drive;
pub mod facts;
pub mod files;
pub mod model;
pub mod new_session;
pub mod panes;
pub mod rail;
pub mod session_menu;
pub mod view;

pub(crate) use view::OverviewState;
