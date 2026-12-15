# Splitlane user guide

Splitlane is a native desktop app for running several CLI coding agents side by
side - Claude Code, Codex, OpenCode, Gemini and others - and seeing at a glance
which one is working, which has finished and which is waiting for you. Every
agent runs in a real terminal, exactly as it would in your own shell, with your
own accounts. Splitlane is written in Rust on Zed's GPUI and runs on macOS,
Linux and Windows.

Release builds for macOS (Apple Silicon) and Linux are on the
[releases page](https://github.com/ivkan/splitlane/releases/latest); the
[README](../../README.md#install) says which file to take. Windows and Intel
Macs are built from source, as described in [Installation](installation.md).

## The model in one minute

- **Projects.** A project is a folder you opened. The rail on the left lists
  your projects; each one expands to the sessions running in it. Add one with
  `⌘⇧O` (`Ctrl+Shift+O` on Linux and Windows), switch with `⌘1`-`⌘9`
  (`Ctrl+1`-`Ctrl+9`).
- **Panes.** The active project's content area holds up to four panes, arranged
  as a row, a column or a 2x2 grid. See [Layouts](layouts.md).
- **Surfaces.** A pane shows one thing at a time: an agent session, a shell,
  the project's diff, or a file.
- **The launcher.** A pane that holds nothing shows a filtered list: agents
  found on your `PATH`, this project's sessions that are not in a pane, and its
  past sessions on disk. You choose what goes into the pane from inside it.

### Project groups

Projects can be grouped under a named label in the rail. Groups are optional:
without one the rail looks as it always has, and there is nothing to turn on.

- **Make one** from a project's context menu: **Add to group ▸ → New group…**.
  The group appears at once with the project in it, and you type its name in
  the label itself (`⏎` creates, `esc` cancels). Typing the name of an existing
  group adds the project to that group instead.
- **Move projects** with the same submenu, or by dragging: onto a label (the
  project goes to the end of the group), between the members of a group, or
  among the projects without one. Drag a label to move the whole group.
- **Fold a group** by clicking its label. A folded group shows what its
  sessions are doing - `1 failed`, `2 waiting`, `1 running`, `3 finished` - or
  how many projects it holds when nothing is happening. Folding only hides
  rows; notifications and the Overview are unchanged.
- **Keep names private**, in the label's menu, keeps the names of the group's
  projects and sessions out of the Overview and desktop notifications. Both
  then name only the group, for example *A session failed in Personal*. The
  names still show in the rail when the group is open, on the session you
  select in the Overview, and in `⌘K` when you search for them.
- **Ungroup**, in the label's menu, moves the group's projects back to the
  projects without a group, in their order. A group disappears when its last
  project leaves it.

A clicked label takes the keyboard: `←` folds it, `→` opens it and `⏎` renames
it. In `⌘K` a session's group is shown beside its project, and searching for a
group's name lists its sessions. Going to a session in a folded group - from
`⌘K`, the Overview or `⌥⇥` - opens the group.

When Splitlane is started from a terminal, the current directory opens as a
project. Started from the desktop with nothing to restore, it shows a welcome
screen with **Open a folder**.

## Agents and their status

Each session row in the rail carries one of five status words: `starting`,
`running`, `waiting for you`, `idle` or `failed`. How reliable that word is
depends on the agent:

- **Claude Code and Codex** are read from their own session records and the
  process tree under the pane, so a permission prompt, a running tool call and
  a finished turn are told apart.
- **Gemini, Cursor, OpenCode, Pi, Hermes Agent, Grok, CodeBuddy and Qoder**
  report through lifecycle hooks installed for the length of the session (see
  [Hooks](hooks.md)).
- **Copilot, Kiro, Factory, Antigravity, Openclaw and Amp** expose nothing
  Splitlane can read, so it only knows the process is running and when it
  exits.

Hovering a Claude Code or Codex session's row lists what you wrote in it,
each message on one line with when you sent it: all of them for a short
session, the first and the last four for a longer one. It is your own words
read from the session's record, not a summary, so it shows where a session
got to when its title only says where it started.

A run that finished while you were not looking stays marked until its pane is
on screen. `⌥⇥` (`Ctrl+Shift+J`) jumps to the next session waiting for you.

The chip in the title bar is there whenever an agent session is open. It sums
up what your agents are doing - `1 failed · 2 waiting · 3 running`, each part
with its own dot - and only failed and waiting sessions make it stand out. In
a narrow window the words become numbers, and then the running count goes;
failed and waiting always stay. A click opens the Overview.

The **Overview** (`⌘⇧K`, `Ctrl+Shift+K` on Linux and Windows, the
`Overview` row at the top of the rail, or **Window > Overview** on macOS) is one queue of every session in every
project, and where Splitlane opens: it is the only place sessions are shown.
It takes the whole window beside the rail:

- **Needs you** - sessions waiting for an answer and runs that failed, the
  oldest first, with the question when the agent says it.
- **Finished** - runs that ended and that nobody has looked at, the newest
  first.
- **Working** - sessions at work, in the rail's order, shells running a
  command, which say what they run, and agents idle beside a command they
  left running in the background (`idle · 1 shell`), which wake when it
  ends. A session that opened
  others carries them on one row - `5 sessions · 3 working · 1 waiting` - and
  its arrow shows them; one of them waiting for you is also in Needs you,
  marked `opened by` its opener.
- **Idle** - folded behind a count. A session idle for more than a day leaves
  the Overview; it is still in its project.

`↑` and `↓` select a session; the selected one stays where it is until you
select another, even when its state changes. Resting the pointer on a row
shows the last lines of its screen under it, or a waiting session's whole
question and its choices, without selecting it. A selected Claude Code session
waiting on a permission prompt shows its choices as buttons with their
digits; a click or the digit on the keyboard answers it, as the phone does.
A choice that stops the agent asking - `don't ask again`, `always allow`,
`allow all edits`, or any yes that says more than `Yes` - is left to the
terminal, and a choice that asks you what to do instead
puts the keyboard in the session's terminal, where you type it. Other agents'
questions say `waiting for input` and are answered in their terminal. Selecting a finished session
marks it read. The right side is the selected session's own terminal - you can
type into it, scroll it and select from it as in its pane - with what you
last asked it and its branch - for a session that opened others, the
sessions it opened instead of the branch, each a click away - with **Review diff**, and **Stop** while a
Claude Code turn runs. **Review diff** shows the session's changes in its
column, in the terminal's place, and **Terminal** in the header brings the
terminal back. `⏎` or a double click on a row opens it in the column
and puts the keyboard in its terminal. While the Overview is open, a session
reached any other way - a click in the sidebar, `⌥⇥`, a notification, the
palette, `splitlane focus` - opens there too, rather than in its project's
panes. Two
sessions can be open side by side, from any projects: `⌘`-click a row, or
press `⌘⏎` (`Ctrl+Enter` on Linux and Windows) on the row the arrows brought
you to, and it opens beside the one you were in. A click on a row replaces the
session in the column with the brighter border; a click inside a column makes
it that one. The `×` in a column's header closes the column, not the session:
it goes on, and stays in the queue; with none open, the place stays and says
how to fill it. **Files** in a column's header opens that session's
files inside its column: the tree of its own directory, its worktree if it
has one, so two sessions side by side each show their own. A file picked
there shows in the column, in the terminal's place, with the tree still
beside it; **Terminal** brings the session back. `Files` again or `Esc`
closes the tree, and so does closing the column. A row can also be dragged onto the sessions: with
one open, drop it on most of the column to replace it or on its right part to
open it beside; with two, drop it on the one to replace. A small frame on a
row says which column its session is open in. Drag the grip between the queue and the sessions,
or between two sessions, to share the room differently; the Overview opens
the way you left it, after a restart too - open, with the same sessions
side by side, if it was open when you quit. **Go to project or session** at the head of the queue, or `⌘K`, finds
any session by name, project or group; picked while the Overview is open it
opens on the right, beside the one you are in with `⌘⏎` or a `⌘`-click. The menu
above the queue shows one group or one project. The **+** beside it (also
`⌘N` while the Overview is open) starts a session: pick the project - the
one the menu shows, or the selected row's, is already picked - and the
agent - or `Terminal`, for a shell with no agent and the command to run in
it, if any - type what it should do if you like, and press `⏎`. The session starts
without taking a pane and is selected, so you are looking at it at once.
While the Overview is open
the rail lists only the projects with something going on; a click on one
shows its sessions in the queue, as picking it in the filter does, and so
does switching project with its shortcut. `⌘⇧K` brings the keyboard back to
the queue. Settings open over the Overview, and closing them returns to it.

**General** is the project for a session that belongs to no project: a
question, a quick script. Splitlane makes its folder, `~/Splitlane/general`,
the first time it starts, and General is always the last row of the rail,
under every group. It is not your home folder on purpose: an agent started
there could read everything you have. If you close General, it comes back the
next time Splitlane starts.

**Active only**, in the rail's `PROJECTS` row, hides the sessions nothing is happening in. It keeps the sessions
that are running, waiting, failed, finished and unread, or idle with a shell
still running, any shell with a command running in it (its row shows how
long the command has run), the projects that hold them, and the project you
are in. A
session that has just gone idle stays until you move away from it. The line
at the foot of the rail - `14 hidden in 6 projects · Show all` - says what
is hidden and turns the filter off. Splitlane remembers the filter between
launches. `⌥A` (`Alt+A` on Linux and Windows) toggles it too, but only while
neither a terminal nor a text field has the keyboard - in a terminal that key
types `å` or reaches the shell as Meta-A. The command palette has it as
**Show active sessions only**.

**Running** (`⌥⌘P`, `Ctrl+Alt+P` on Linux and Windows, also **Window >
Running…** on macOS and **Running sessions and commands** in the palette)
lists everything at work: the agent sessions, every command running in a
shell - a dev server, a build, an editor - with how long it has run, and the
sessions the session host keeps with no pane, marked `no pane`. Rows are
grouped by project in the rail's order; typing filters them. Idle shells are
counted at the bottom and shown on request. `⏎` or a click goes to a row
(a session with no pane opens in the pane you are in, or as a pane of its
own project when no pane is open). `Space` marks rows and
`⌘⌫` (`Ctrl+Backspace`) closes the marked ones, or the one under the cursor,
after one question: a command is stopped and its pane keeps the output, an
agent session is closed as the rail's Delete closes it, and a session with no
pane is ended.

You answer an agent in its own terminal. Any other CLI runs in an ordinary shell
pane.

`⌘N` (`Ctrl+Shift+N`) starts a new agent session in the active project. Which
agent it starts is set per project from the project's context menu in the rail
(`⌘N runs Claude Code`, ..., `⌘N always asks`), with a fallback in
Settings -> Agents.

### Notifications

Desktop notifications are sent only for sessions you cannot currently see - a
session counts as seen when the window is active and the session is showing in
a pane of the active project. Settings -> Notifications has three levels:
**Only when something breaks**, **When an agent is waiting for me** (the
default) and **And when work has finished**. There is no "off" level, so a
failure is always reported.

### Leaving while agents are open

Quitting need not stop anything. On macOS and Linux every pane's terminal
session runs in the session host, a process of Splitlane's apart from the
window. With agent sessions open, or a command running in a shell - a dev
server, a build, an editor - Quit (`⌘Q`) and the window's close button close
the window and leave every session working; start Splitlane again and
each one is back in its pane, with what it printed meanwhile. A session no
pane was showing any more is offered on a card, to open in the pane you are
in or to end. **Settings > General > When quitting** chooses between keeping,
stopping and asking (`on_quit`); keeping is the default. A keep nobody was
asked about is said once afterwards - `Kept running while Splitlane was
closed: 3 agent sessions and 2 commands.` on the next launch - with
**Review…**, which opens the Running sheet.

When Splitlane asks, the card counts what is at work and names the commands
by program and subcommand - `3 agents and 2 commands are running: cargo
build, npm run dev.` **Keep running** is the forward answer, **Stop and quit**
ends them, and **Review…** opens the Running sheet, where you can stop some
and keep the rest; leaving the sheet asks again with the new counts.

On Windows the sessions run in the window's process: keeping minimises the
window, and the app asks first by default, because a window that can only be
minimised would otherwise look like a close button that did nothing. To run
the panes in the window on macOS and Linux as well, set `"session_host": false`.

**Quit and Stop Sessions** (`⌥⌘Q` on macOS, where it is also in the application menu; `Ctrl+Alt+Q` on
Linux and Windows) ends the
app and every process it started. So does Quit when the setting says stop, and
so does a restart into an update on Windows; on macOS and Linux an update
leaves the sessions running. Where sessions end, the conversation survives -
the next launch resumes each session with its agent's own resume command
(`claude --resume`, `codex resume` and so on) - but a turn that was
executing does not, so each of these asks first whenever an agent is
mid-turn or a command is running in a shell, and names them.

Sessions in the session host also outlive a crash of the window, the Dock's
own Quit and an update. A logout or a restart of the machine can end them; the
conversation survives that too, and the next launch resumes it. On Windows the
kept sessions live in the app's own process and survive none of these.

## Diff and files

- **The diff.** A project's changes against its base branch, including
  uncommitted and untracked files, open as a pane with a changed-file list, a
  filter and a revision picker. Open it with `⌘D` on macOS, from the `+N -N`
  counters on the project's rail row, or from the Files panel. See
  [Review](review.md).
- **The Files panel.** `⌘B` (`Ctrl+Alt+F`) toggles a tree of the project on the
  right. Changed files carry `M` / `A` marks, ignored entries are drawn dimmed
  and hidden (dot) files are not listed. Clicking a file opens it in a pane; a
  row's context menu has **Copy Path**, **Copy Relative Path**, **Reveal in
  file manager** and an open command.
- **The file surface.** Markdown is rendered; other text files are shown
  read-only with line numbers and syntax colouring; anything else gets a
  summary card. `Enter` opens the file in the editor chosen in Settings ->
  General. In a terminal, `⌘`-clicking (`Ctrl`-clicking) a Markdown path opens
  it in a pane, and a code path such as `src/main.rs:42:7` opens in that editor.

## Starting work

- **From the rail.** Each project row has `+ agent` and `+ shell`, and
  `+ worktree` in a git repository whose sessions do not get their own branch.
- **Each session in its own branch.** In a git repository, an agent session
  you start gets its own worktree and branch, `splitlane/` and six
  characters, made from the project's current branch in `<repo>.worktrees/`.
  It usually takes about a third of a second, before the agent starts; past
  half a second the session's row says `making branch…`. If the worktree
  cannot be made, the row says `no branch` and the session waits: its menu
  has **Open without branch** to start it in the project folder instead.
  Sessions that another session opens work in their opener's worktree. The
  project's setup command, if it has one, runs in the new worktree beside the
  agent. Hovering a session's row shows its branch, the branch it was made
  from, what the branch holds (`3 changed files · 2 commits`) and its port;
  the pane's header names the session's branch too.
- **Closing a session with its own branch.** When nothing in the branch is
  new, the session's worktree and branch go with it. When something is, the
  delete card says what (changed files, lines, and commits that are on no
  other branch) and offers **Keep branch**, which leaves the branch and its
  worktree for git and the palette, or **Delete everything**, which first
  saves a snapshot: a commit holding the branch's commits and the worktree's
  uncommitted files, kept for 30 days. An ignored file you changed, such as
  a filled-in `.env`, is in it too; ignored folders such as `node_modules`
  are not. The palette's **Branches** tab (`⌘K`, then `Tab`) lists the kept
  branches and snapshots by session name; `Enter` opens a new session on one
  (a snapshot comes back as uncommitted changes on a new branch), and `⌘⌫`
  deletes a kept branch, snapshot first. On a snapshot `⌘⌫` asks on a red
  card, since nothing of that work is left after it. The tab appears only
  when there is something in it.
- **Ports per session.** Each session worktree gets ten ports of its own, the
  first in `SPLITLANE_PORT` (from 4000 up), so two sessions of one project
  can each run a dev server: start it with that port, or write the port into
  `.env` from the setup command. Turn branches per session off for a project
  whose work goes straight to its main branch with **New sessions get their
  own branch** in the project's menu (right-click its row).
- **Worktrees.** `+ worktree` asks for a branch name, bases the new branch on
  the project's current branch and creates the checkout in
  `<repo>.worktrees/<branch>`. It can run a setup command (remembered for the
  project), start an agent session in the new worktree, and remove the worktree
  when the project closes; a branch you named is never deleted. Files git does not track are not in a new
  worktree, so Splitlane copies them from the project: the top-level `.env*`
  files, `CLAUDE.local.md` and `AGENTS.override.md`, and whatever a
  `.worktreeinclude` file in the project's root lists, one path or
  gitignore-style pattern per line (the file Claude Code reads for its own
  worktrees). Only what git ignores is copied, since an untracked copy would
  keep git from removing the worktree later. A link is copied as a link that
  points at the same place, and nothing already in the worktree is replaced.
- **Presets.** A preset is a saved set of panes, each with its own directory
  and agent, stored as one TOML file per preset in
  `<config dir>/splitlane/presets/`. The Launch pad (`⌘⇧L`, `Ctrl+Shift+L`)
  lists them, edits them and can save the current layout as a new one;
  `⌘⇧1`-`⌘⇧3` start the first three. `splitlane up` reads the same files - see
  [Scripting](scripting.md).
- **Going back to an old session.** The **History** tab of the command
  palette (`⌘K`, then `Tab`) lists the agent sessions of every open project,
  most recently active first. A query matches a session's name, project and
  branch, and also anything you wrote in a Claude Code or Codex session, so a
  session that moved on from its first subject is found by the later ones. A
  row found that way shows the line it was found in. The first search after
  starting Splitlane reads every session's file, which can take a few seconds
  with many sessions; results come in as they are read, and later searches
  are instant. Only what you wrote is searched, not the agent's answers.
  Sessions that ran in one of the project's worktrees are listed with the
  project, including after the worktree was removed. Such a session opens in
  its worktree while it exists, and in the project folder once it does not.

## Dev servers

Splitlane watches for listening TCP ports owned by the processes under each
pane (read from the operating system on Linux, macOS and Windows), and matches
terminal output against the startup banners of common servers - Next.js, Vite,
Nuxt, Remix, Astro, Webpack and Angular on the frontend; Express, Fastify,
uvicorn, Flask, Django, Rocket, Actix, Axum, Gin, Fiber, Puma, Tomcat, Laravel
and Spring on the backend. A frontend server gets a chip in the status bar that
opens it in the browser, and the project's context menu lists every detected
port.

## Your phone

A paired phone lists the agent sessions as the rail does, shows a waiting
agent's question and each session's last answer, and lets you reply, press
the keys a prompt asks for, interrupt a turn or start a new session. It is a
page at <https://app.splitlane.dev> added to the home screen; pair it in
Settings → Phone → **Pair a phone**. See [Your phone](phone.md).

## Scripting and agents reading panes

- **CLI and JSON-RPC.** The `splitlane` binary is also a command-line client for
  a running app over a local socket: `splitlane ls`, `read`, `send`, `wait`,
  `watch`, `up` and `flow`. An agent in a pane may type into the sessions it
  opened itself and the ones those opened, and into one you opened once you
  allow it; a script outside
  a pane may type into the sessions it opened with `splitlane add`. Typing
  into any other pane is off until you enable it. See
  [Scripting](scripting.md) and the [reference](scripting/reference.md).
- **MCP bridge.** `splitlane mcp install` registers a read-only MCP server with
  the agents it finds, so one agent can list, read and search another pane's
  output. See [MCP bridge](../mcp-bridge.md).

## Privacy and network access

Splitlane has no account and no backend. The agents in your panes talk to their
own providers directly. The app itself contacts the network in four cases:

- **Telemetry** is off unless you set `"telemetry": { "enabled": true }` in
  `splitlane.json`; there is no prompt that turns it on. When enabled, events
  carry no terminal contents, prompts or paths. Setting any of the environment
  variables `SPLITLANE_NO_TELEMETRY`, `DO_NOT_TRACK` or `NO_TELEMETRY` (to any
  value) disables it regardless of the config. A build made without a PostHog
  key at compile time has nowhere to send events.
- **Update checks** query the GitHub releases API for this repository. Turn
  them off with `"check_for_updates": false` or in Settings -> General.
- **Claude plan limits** in the rail are read from Anthropic's usage endpoint
  with the login your Claude Code CLI already stored on this machine. Codex
  limits are read from Codex's own session files and need no network.
- **A paired phone** is reached through a relay at `relay.splitlane.dev`. The
  app connects to it only while at least one phone is paired. Every message
  is encrypted end to end between a key on the computer and a key on the
  phone, so the relay sees only that a message passed, how long it was and
  when. Neither side opens a port. See [Your phone](phone.md#how-it-is-connected).

## System requirements

- **macOS** on Apple Silicon (Metal).
- **Linux** on x86_64 or aarch64, with a Vulkan driver, Wayland or X11.
- **Windows** x64 (DirectX). See [Windows notes](../WINDOWS.md).

macOS is where Splitlane gets daily use; Linux and Windows are built and tested
in CI but have had less hands-on use.

## More

- [Installation](installation.md) - building from source on each platform
- [Layouts](layouts.md) - projects, panes, the three forms, the launcher
- [Keybindings](keybindings.md) - every default shortcut and how to change it
- [Review](review.md) - the diff surface
- [Settings](settings.md) and [Themes](themes.md)
- [Configuration schema](configuration/schema.md) - every `splitlane.json` key
- [Hooks](hooks.md) - agent lifecycle hooks
- [Your phone](phone.md) - following and answering agent sessions from a phone
- [Troubleshooting](troubleshooting.md)
- Source and issues: [github.com/ivkan/splitlane](https://github.com/ivkan/splitlane)
