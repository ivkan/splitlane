# Layouts

Splitlane no longer shows panes. The Overview is the only screen: every
session, in every project, is a row in its list, and the session you select
opens in a column beside the list.

## Columns

- Click a row to open its session in the column.
- Up to two sessions show side by side. `⌘`-click a row (`Ctrl`-click on Linux
  and Windows), or press `⌘⏎` (`Ctrl+Enter`) on the selected row, to open it in
  a second column beside the first.

The pane keyboard actions (splitting, closing a pane, moving focus between
panes, zoom, the layout forms) were removed with the pane area. See
[Keybindings](keybindings.md) for what is left.

## Layout files and presets

A preset or a `splitlane up` file still describes a set of sessions with a
`layout` and a list of `[[panes]]` (see
[Scripting](scripting.md#opening-panes-from-a-file-splitlane-up)). Opening one
still starts every session it lists, each with its directory, agent and
prompt. They show up as rows in the Overview, and the one marked
`focus = true` opens in a column. The `layout` key is accepted and kept, but
there is nothing on screen for it to arrange.

## What is restored on launch

The open projects and their sessions are saved as you work and come back on
the next launch: agent sessions reattach from their transcripts on disk (a
Claude Code session resumes into the same conversation), and shells start
again in their directory. Terminal scrollback is not saved, and a command
that was running is not restarted.

Debug builds (`cargo run`) keep their state in a separate file from release
builds, so the two do not share open projects.
