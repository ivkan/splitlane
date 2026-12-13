//! The General project: where a session goes that belongs to no project.
//!
//! A question that is not about any repository still needs a folder to run
//! in, and the home directory is the wrong one: an agent started there can
//! read everything the person has. So General is a folder of its own,
//! `~/Splitlane/general`, made on the first launch without asking - the
//! feature works before anyone has set it up - and its project is always in
//! the rail, as the last row, below every group: it is a way in, not a
//! project to sort among the others.
//!
//! Closing it is allowed and lasts until the next launch, which brings it
//! back: a rail that sometimes has the way in and sometimes not would make
//! people look for it.

use std::path::PathBuf;

use gpui::Context;

use crate::SplitlaneApp;

/// The project's name in the rail.
pub(crate) const GENERAL_TITLE: &str = "General";

/// Where General's sessions run. `None` when there is no home directory to
/// put it under, and then there is no General.
pub(crate) fn general_dir() -> Option<PathBuf> {
    dirs::home_dir().map(|home| home.join("Splitlane").join("general"))
}

impl SplitlaneApp {
    /// General's place in the project list, when it is open.
    pub(crate) fn general_idx(&self) -> Option<usize> {
        let dir = general_dir()?;
        self.workspaces.iter().position(|ws| {
            splitlane_config::schema::same_directory(&ws.cwd, &dir.to_string_lossy())
        })
    }

    /// Make General's folder and open its project when it is not open. The
    /// folder is made off the main thread; the project is added without
    /// taking the place of the one on screen.
    pub(crate) fn ensure_general_project(&mut self, cx: &mut Context<Self>) {
        // A test builds the app on a machine whose home is not its own to
        // make folders in.
        if cfg!(test) {
            return;
        }
        let Some(dir) = general_dir() else {
            return;
        };
        if self.general_idx().is_some() {
            return;
        }
        let made = cx.background_executor().spawn({
            let dir = dir.clone();
            async move { std::fs::create_dir_all(&dir) }
        });
        cx.spawn(async move |this, cx| {
            if let Err(err) = made.await {
                log::warn!("General: could not make {}: {err}", dir.display());
                return;
            }
            let _ = this.update(cx, |app, cx| {
                if app.general_idx().is_some() {
                    return;
                }
                let active = app.active_idx;
                let had_projects = !app.workspaces.is_empty();
                if app
                    .create_container(GENERAL_TITLE, dir.clone(), cx)
                    .is_none()
                {
                    log::warn!("General: the project list is full");
                    return;
                }
                if had_projects {
                    app.active_idx = active;
                }
                app.save_session(cx);
                cx.notify();
            });
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn general_is_a_folder_of_its_own_under_home() {
        let Some(dir) = general_dir() else {
            return;
        };
        let home = dirs::home_dir().expect("home");
        assert!(dir.starts_with(&home));
        assert_ne!(dir, home, "never the home directory itself");
        assert!(dir.ends_with(std::path::Path::new("Splitlane").join("general")));
    }
}
