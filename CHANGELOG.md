# Changelog

Notable changes to Splitlane are recorded here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow
[Semantic Versioning](https://semver.org/).

## [Unreleased]

### Changed

- **Each session a coordinator opens gets a pane of its own again.** They no
  longer share one pane as tabs. A new one goes to an empty pane or beside
  the coordinator, and with no room it waits in the rail. Clicking one there
  replaces the coordinator's session you have not been in for the longest,
  not the coordinator, and one of your own panes only when no such session is
  on screen. A pane saved with tabs comes back showing the one that was shown;
  the others are in the rail, still running.

### Fixed

- **A pane swapped by hand closes when its session ends.** After a session
  was moved onto another one's pane, the pane that one was put in stayed on
  screen once its process had exited.

## [0.8.0] - 2026-12-24

### Added

- **The rail can show the sessions you worked with recently.** The `PROJECTS`
  row now offers `All`, `Recent` and `Active` in place of the `Active only`
  switch. `Recent` keeps everything `Active` does and the sessions you worked
  with in the last 12 hours: a turn ended in it, or you stayed in it for ten
  seconds. `Active` is the former `Active only`, and a rail that had it on
  still does. `toggle_recent_only` can be given a chord.
- **Sessions can message each other.** An agent in a pane may `splitlane
  send` to any agent session in any open project - one you opened, its own
  opener, a session beside it - and you are no longer asked. The text still
  begins with a line naming its sender. A session that is waiting for you, or
  where you have typed something and not sent it, takes no message; an agent
  that gives Splitlane no signal when it asks you something still needs your
  leave; and `key`, `interrupt` and `close` reach no further than before.
  **This is on by default.** An agent misled by something it read can now
  pass that on to your other sessions. If some of them may do more than
  others, turn it off: Settings > Agents > Let sessions message each other,
  or `"session_messages": false`.

### Changed

- **Sessions open sessions at any depth, up to 24 at a time.** It was two
  levels and eight. The 24 are shared by everything under a session you
  opened, and an opener can stop, move and close everything under it. A
  session a script opened still opens none.

## [0.7.0] - 2026-12-21

This release returns Splitlane to the project workspace of 0.4.0. The
Overview, added in 0.5.0 and the only mode since 0.6.0, is gone: in daily
use one queue of every session did not replace a project's panes, and
keeping parts of both worked worse than either.

### Added

- **The pane header says how long a session has been in its state,**
  idle or working, and an idle date survives a restart.

### Changed

- **Projects open on their panes again.** Splits, tabs, zoom, the layout
  actions and their default chords, the project toolbar, project groups and
  the Activity view are back as they were in 0.4.0.
- **A session file written by 0.5 or 0.6 loads as it is.** Projects keep the
  panes they had before the Overview; the Overview's own state is ignored.
  `General`, if 0.6 made it, stays as an ordinary project you can close.

### Removed

- **The Overview,** with everything built on it: the queue of sessions
  across projects, answering a waiting session from its row, sessions side
  by side in columns, the new-session card and `Finished` / `Idle` sorting.

## [0.6.4] - 2026-12-18

### Changed

- **Finished keeps the sessions you worked with for 30 minutes,** read or
  not, counted from the end of the turn or the last time the session was
  open in a column. A read result went straight to Idle before, so the
  session you had just used had to be found among old ones. Read rows are
  quieter than unread ones, and `×` on a row moves the session to Idle now.

### Removed

- **`Add to group` and `Manage Custom Buttons…` in a project's menu.**
  Groups are gone, and custom buttons are shown nowhere since the Overview
  became the only mode.

### Fixed

- **The selected session takes its place once you are back in a
  terminal.** It stayed where it was picked: deep in Idle while you worked
  in it, or back in Finished as soon as the pointer returned to the list.
  It is now held only while the pointer is on the list or the arrows walk
  it.
- **A project's menu opens again from the rail.** Right-click a project in
  the Overview's rail to rename it, copy its path, reveal it, switch its
  branch, close it and the rest; the Overview's rail had no way to it.
  Renaming a project types its new name in the rail.

## [0.6.3] - 2026-12-17

### Changed

- **A row's last lines open over the list, not inside it.** Resting the
  pointer on a row put its last lines under it and pushed every row below
  down, so the list jumped. They now float in a card under the row, and
  leave out the agent's input box and the status lines under it, which
  read the same on every screen.

## [0.6.2] - 2026-12-17

### Added

- **`New project` in the Overview's rail,** under General, with its chord
  (`⌘⇧O`). Only the chord reached a new project from the Overview.

### Changed

- **A name with nothing beside it takes its row** instead of being cut at
  the width of the names column.

### Removed

- **Project groups.** Nothing has shown them since the Overview became the
  only mode, so they could not be folded, renamed or unmarked, yet a marked
  group still hid its sessions' names. The Overview's filter no longer lists
  groups, and notifications name sessions whatever a group once kept
  private. The session file keeps them, for going back to an older version.
- **The `Overview` row at the top of the rail.** With the Overview always
  open it could only do what the filter's `×` or `All projects` does.

### Fixed

- **A session answered in its terminal leaves Needs you.** The selected
  row was held in Needs you, saying "Answered", until another row was
  selected. It is now held only while the pointer is on the queue's rows,
  where its leaving could put another row under a click.
- **A session selected while idle moves to Working when it starts a
  turn.** It was held in Idle where it was selected, at the bottom, looking
  idle while it ran.
- **Resting the pointer on a row with nothing on its screen no longer
  nudges the list.** An empty block, with its padding, opened under it.

## [0.6.1] - 2026-12-17

### Changed

- **Idle lists the session you used last first,** counting a session
  looked at in a column as used, not only one whose turn ended. The same
  goes for how long a session stays in Idle.
- **The rail marks what the queue shows.** The project the Overview is
  filtered to is highlighted in the rail, and kept in sight there while it
  is quiet; `Overview` is highlighted while every project is shown, and a
  click on it shows every project again. It did nothing before, the
  Overview being always open.
- **`×` on the Overview's filter** shows every project again in one click,
  while a project or a group is chosen; the label still opens the menu.
- **A project with only idle sessions opens `Idle · N`** when it is picked,
  rather than showing a folded count and nothing else.
- **A click on a session that needs you puts the keyboard in its terminal,**
  where its question takes the arrows and the digits, as a double click
  does. Other rows are still selected by a click and walked with the
  arrows.
- **A click on the title bar's waiting chip goes to the waiting sessions:**
  the one waiting longest opens in a column with the keyboard in its
  terminal, and the next click goes to the next one, as `⌥⇥` does. It only
  brought the Overview's queue forward, which with the Overview always open
  showed nothing new.

### Fixed

- **Arrows typed into a session in the Overview no longer move the queue.**
  The queue's keys reached it after the terminal had sent them on, so an
  arrow meant for an agent's question also selected another row and
  swapped the session under the answer.
- **A coordinator held where it was selected no longer shows twice.**
  Selected while its sessions were quiet, it stayed in Idle when they went
  to work, and its row was copied there while its group stood in Working.
  Its group now moves with it.
- **A session selected while idle and then put to work stays in the
  queue.** The row was held where it was selected, inside a folded
  `Idle · N`, so the session you were typing into left the queue while it
  ran.

## [0.6.0] - 2026-12-16

### Added

- **A session's menu in the Overview:** `⋯` in its column's header, or a
  right-click on its row in the queue. Rename, duplicate, restart, delete,
  and copy its last answer or send it to the session in the other column.
- **The Overview survives a restart:** it opens with the same sessions in
  its columns and the dividers where you left them.
- **A session's files, inside its column in the Overview.** `Files` in the
  column's header opens the tree of that session's own directory - its
  worktree, if it has one - beside its terminal. A file picked there shows
  in the column, in the terminal's place; `Esc` closes the tree.
  Beside another session, `Files` and `Review diff` show only their icons,
  leaving the session's name its room.
- **A terminal from the Overview's new-session card.** `Terminal` sits after
  the agents; type a command to run in it, or nothing for an idle shell. A
  shell at its prompt stays in the queue, under Idle, while it is open on
  the right.
- **Go to project or session in the Overview's header.** It opens `⌘K`;
  a session picked there opens on the right, and with `⌘⏎` beside.
- **Two sessions side by side in the Overview,** from any projects.
  `⌘`-click a row, or `⌘⏎` on the row the arrows brought you to, opens it
  beside the session you were in. A click on a row replaces the session in
  the current column, the one with the brighter border, and `×` closes a
  column while its session goes on.
- **The Overview's dividers can be dragged:** between the queue and the
  sessions, and between two sessions. Each column keeps room for a prompt.
- **Drag a row of the Overview onto the sessions** to replace one, or onto
  the right part of a lone one to open it beside. A row open in a column
  carries a small frame saying which.
- **Shells running a command are in the Overview,** as quiet rows of Working
  that say what they run (`$ pnpm dev`) and for how long.
- **A coordinator's side in the Overview lists the sessions it opened,** with
  their states; a click selects one.
- **General, the project for sessions without one.** Its folder,
  `~/Splitlane/general`, is made on the first launch, and it is always the
  last row of the rail. `New chat` starts there rather than in the home
  folder.
- **Start a session from the Overview** with the `+` in its header or `⌘N`:
  pick the project and the agent, optionally type the task, press `⏎`. The
  session starts and is selected.
- **Window > Overview** in the macOS menu bar opens the Overview.
- **Resting the pointer on a row of the Overview** shows the last lines of
  its screen under it, or a waiting session's whole question and its
  choices, without selecting it. Rows do not slide under a pointer on its
  way to click or drag another.

### Changed

- **The Overview is the only mode.** Splitlane opens on it and stays on it:
  a project clicked in the rail, or switched to with its shortcut, shows its
  sessions in the queue instead of its panes; `Esc` no longer leaves it, and
  `⌘⇧K` and the chip bring the keyboard back to the queue. Settings open
  over it and return to it.
- **`splitlane up` opens its focused pane in the Overview.** The session
  marked `focus = true` (or the first one) opens in the current column,
  ready to type into, rather than in a pane the Overview does not show.
- **A session in the Overview fills its column.** Claude Code in its default
  mode and shells were drawn at their pane's size and scrolled sideways or
  cut at the top when the column was smaller; with no panes left to go back
  to, they now take the column's width and height.
- **`⏎` in the Overview opens the session where you are,** in its column,
  and puts the keyboard in its terminal, as a double click on a row does. A
  choice that asks what to do instead does the same. `Open in pane` is gone
  from the column's header.
- **A session reached any other way also opens in the Overview** while it
  is open: a click in the sidebar, `⌥⇥`, a notification, the palette or
  `splitlane focus` shows it in the current column instead of leaving for
  its project's panes.
- **`Review diff` in the Overview shows the session's changes in its
  column,** in the terminal's place, instead of leaving for the project's
  panes; `Terminal` in the header brings the terminal back. The diff is of
  the session's own directory, its worktree if it has one.

### Removed

- **The pane keyboard actions:** `split_horizontally`, `split_vertically`,
  `add_pane` (and its old name `toggle_split`), `close_pane`,
  `undo_close_pane`, `new_tab`, `close_tab`, `focus_left`, `focus_right`,
  `focus_up`, `focus_down`, `focus_previous_pane`, `toggle_zoom`,
  `layout_even_horizontal`, `layout_even_vertical`, `layout_grid`,
  `split_equalize`, `swap_pane`, `open_composer`, `toggle_broadcast_member`,
  `open_broadcast_groups`, `toggle_active_only`, `collapse_rail_group`,
  `expand_rail_group`, `rename_rail_group` and `open_multi_diff`. Nothing
  draws panes any more, so they acted on panes you could not see or showed a
  toast that meant nothing, and `⌘W` (`close_tab`) closed the session shown
  in an Overview column. Their default chords are free. A `shortcuts` entry
  that names one of them is skipped with a warning when the config loads.
- **`⤢` on the review, and `diff_full_window`.** It zoomed the review's pane,
  and a review in the Overview is in a column, not a pane.

### Fixed

- **An agent asking to send messages to a session you opened can be
  answered in the Overview.** `Allow` and `Don't allow` are in a strip under
  the asking session's column header; they were drawn only in its pane.
- **An agent started in a session's shell is seen again.** A session's
  terminal reported its output to nobody, so nothing looked at what ran in
  it: `claude` typed into a shell left the session `idle` and out of the
  Overview's queue, and a dev server started there got no port badge. The
  scan now covers every session, on screen or not, and the rest of a
  session terminal's events (the `Copied` toast, `⌘`-click on a path, its
  exit) are handled as a pane terminal's are.
- **Actions that worked on panes now work on the Overview's current
  column.**
  - `⌘D` (`open_diff_view`) and **Review** in the Files tree open the diff of
    the session in the current column, in that column. They used to open it
    in a pane nothing draws.
  - `open_file_in_editor` finds a file shown in a column.
  - The session menu (`open_agents_thread_menu`) and `copy_last_answer` act
    on the session in the current column, not on whatever the hidden focused
    pane held.
  - `New shell` opens a terminal in the current column's project, in that
    column.
  - `New chat` opens the Overview's new-session card on General.
  - A preset opens its focused session in a column, as `splitlane up` does.
- **An agent idle beside a background command is in the Overview's Working,**
  saying `idle · 1 shell` and how long since its turn ended, as its rail row
  does. It was an ordinary idle row, and left the Overview after a day while
  the command still ran.

## [0.5.0] - 2026-12-13

### Added

- **The Overview: one queue of every session in every project.** `⌘⇧K`
  (`Ctrl+Shift+K` on Linux and Windows), the `Overview` row at the top of the
  rail, or a click on the title bar's chip opens it beside the rail. Sessions
  are sorted into Needs you (waiting for an answer or failed, oldest first,
  with the question when the agent says it), Finished (ended and not yet
  looked at, newest first), Working and Idle. A session that opened others
  carries them on one row. A session idle for more than a day leaves the
  Overview but stays in its project. See [Overview](docs/user/index.md).
- **Answer a waiting Claude Code session from the Overview.** A selected
  session waiting on a permission prompt shows its choices as buttons with
  their digits; a click or the digit answers it. A choice that widens what
  the agent may do without asking is left to the terminal.
- **The Overview's right side is the selected session's own terminal.** You
  can type into it, scroll it and select from it as in its pane. A program on
  the main screen, such as Claude Code in its default mode or a shell, keeps
  its pane's size, so its scrollback is not reflowed; a full-screen program
  takes the Overview's size and gets its pane's back when you leave.

### Changed

- **The Overview replaces Activity.** The title bar's chip and `⌘⇧K` now open
  the Overview, and `⌘⇧K` works from anywhere, not only from a terminal.
- Dependencies: `serde_json` updated past its new advisories.

## [0.4.0] - 2026-11-22

### Added

- **A coordinator's sessions gather as tabs of one pane.** The sessions an
  agent opens no longer spread over the other panes: the first opens in a
  pane beside it, the rest join that pane as tabs, shown as chips in its
  header. The same rule holds however a session reaches the screen - opened
  with `splitlane add`, shown with `splitlane show`, clicked in the rail,
  picked in the palette, or restored after a restart. A session you place in
  a pane yourself, by dragging it or with Show in pane, stays where you put
  it. See [Layouts](docs/user/layouts.md).
- **A session opened by another session can open sessions of its own,** one
  level further down. The limit of eight running sessions is shared by the
  whole tree, and an agent can write into, stop, move and close the sessions
  its sessions opened.
- **`splitlane send --json`** prints the answer as JSON with `runs_ended`.

### Changed

- **A coordinating session stays on screen.** Opening one of its sessions no
  longer replaces the coordinator's pane while another pane can take it.
- **When a session stops to ask a person,** `splitlane wait` says what it
  asks - the permission it wants or the question with its options - instead
  of an empty message.
- **Fewer `[Splitlane]` lines in a coordinator's pane.** A turn a session
  took up by itself is not announced while the coordinator is waiting on it,
  and the rest are written as one line with a count.
- **`splitlane wait` rides out a busy or briefly unreachable app** and keeps
  waiting until its own timeout, instead of failing after ten seconds.
- **`splitlane answer` reports `runs_ended`** (on stderr in text mode).
- The agent skill says plainly that any session in the project can be read.

### Fixed

- **The phone's page finds Share on iOS 26.** Safari there keeps Share in the
  menu behind the button beside the address, not in the toolbar; the steps for
  adding the page to the home screen now say so.
- **Panes in a split no longer flicker between their layout and a broken
  one** at some window widths. The slots of a split are sized by their ratio
  alone, and the pane header changes its density with a margin, so the two
  can no longer feed each other.

### Security

- `url` is updated to 2.5.9 for RUSTSEC-2026-0592.

## [0.3.0] - 2026-11-09

### Changed

- **The phone's page moves to <https://app.splitlane.dev>.** The page keeps
  the key that lets a phone answer agent sessions, so it now has an address
  of its own, where nothing but its own files is ever served. Pairing codes
  show the new address. Codes from older builds, which show
  `splitlane.dev/app`, keep working: that address is to lead to the new
  page, with the pairing link intact. See [Your phone](docs/user/phone.md).

### Security

- **Phones paired before this version are unpaired.** A browser keeps a
  page's data apart for each address, so a phone paired on
  `splitlane.dev/app` has to pair again on the new page anyway, and its old
  key stays behind on the old address, where Splitlane no longer controls
  what runs. On its first start this version stops answering every phone
  paired before it and refuses those keys from then on, so what is left
  behind opens nothing. Settings → Phone says so once and names the phones:
  open app.splitlane.dev on the phone, add it to the home screen and pair it
  again.

## [0.2.23] - 2026-11-06

### Changed

- **`wait --settled` says when a background command is what kept it.** When
  the agent's turn has ended and the timeout comes while a command it started
  is still running, the wait now exits `11` with outcome `unsettled` instead
  of `4` and `timeout`. A script that waits again on a timeout no longer
  waits forever on a command that never ends.

## [0.2.22] - 2026-11-04

### Security

- **The terminal engine on Linux and Windows moves to Ghostty 1.4.0.** The pinned
  libghostty-vt archive moves from a Ghostty development build of May 2026
  to the `v1.4.0` tag, built with Zig 0.17.0. That closes
  GHSA-w9q4-5jvv-mcv4: clearing the screen (`CSI 2 J` or `CSI 22 J`) at a
  marked shell prompt while the cursor carried a style or a hyperlink could
  corrupt the terminal's memory, and plain program output was enough to
  trigger it. A session host started by an older Splitlane keeps running
  the older engine for the sessions it already holds; `splitlane host stop`
  after they finish, or a restart of the computer, starts the new one.

### Fixed

- **Scrollback on Linux and Windows keeps the number of lines it is set to.** The
  setting was passed to libghostty as a byte budget, so 10,000 lines kept
  about 1,200. It is now a line limit, as on the Alacritty backend; Ghostty
  trims history by whole pages, so the count lands slightly under the
  setting.

- **A phone reaches the computer again after the computer sleeps.** The
  phone bridge now waits for the relay to answer its ping and joins the
  room again when 20 seconds pass without an answer. Before, it noticed a
  dead connection only when a write failed, so after a sleep it could keep a
  connection the relay no longer delivered to, and the phone stayed out
  until Splitlane was restarted. The bridge also writes to `app.log` now:
  each connection to the relay, each drop with its reason, and each join
  after one.

- **Answering a waiting agent's menu from the phone works.** A key pressed by
  name - a choice's digit on the phone, its 1, 2, 3, Y and N keys, or
  `splitlane key <target> 1` - typed nothing into a pane open in the window
  and was still reported as sent; it now types its character, and a key that
  types nothing is an error. The phone's Enter key, refused by the window,
  now confirms the highlighted choice, and Send with an empty reply under a
  menu does the same instead of doing nothing; with no menu on screen it
  says to type a reply first.

## [0.2.21] - 2026-11-04

### Added

- **A session can take other sessions off the screen when the person asks.**
  `splitlane park <target> --asked` (`asked` on `surface.park`) parks any
  session but the caller, including ones the person opened, when the person
  has asked for the screen to be cleared. Parking stops nothing: the session
  keeps running in the rail and can be opened again. Without the flag a
  session still parks only the sessions it opened, and closing, sending to
  and interrupting another's session are unchanged. The orchestration
  journal's `park` line now records `asked` and `opened_by_caller`.

### Changed

- **A session that opened another closes it even when you have not read its
  answer.** It used to be refused with `unseen_by_person` unless it passed
  `--unread`, and the sessions held that way stayed open for hours: often
  the answer did not need reading, and switching to the session to clear
  the mark was the only way out. The agent instructions now ask the opener
  to tell you such an answer when it closes the session, and the
  conversation stays in history. `--unread` is still accepted and changes
  nothing.
- **The orchestration journal tells turns apart and says who wrote.** A
  turn that stopped for a question and went on after the answer was
  journaled as starting again, which counted one turn two or three times;
  going on is now `turn_resumed`. Text sent into a session after its first
  prompt is journaled as `prompt` with `via: "send"` and who sent it, so
  the journal shows who began each turn. A turn is called stalled after
  fifteen minutes with no growth in its transcript, not five: at five, most
  of them were long tool calls that went on to finish.

### Fixed

- **An agent that compacts its context while idle no longer looks
  interrupted.** Claude Code compacts an idle session about 54 minutes
  after its last turn, and that was read as a turn that started and was
  cut short: the row's last turn moved, and a session that had opened it
  was told it was interrupted. In a week of orchestration, most
  "interrupted" ends were this. Request records that Claude Code writes
  since 2.1.297, longer than a line the reader takes, no longer leave the
  rail without word of the session either. Measured on Claude Code
  2.1.317 and Codex 0.166.0.
- **A session picked in a new pane's launcher starts in that pane.** In a
  project that gives each session its own branch, the session waits for its
  worktree, and when it was ready it went where a session opened from the
  rail would: onto the agent pane in front, pushing that session to the
  rail, while the new pane stayed empty. It now goes into the pane it was
  picked in, as long as that pane is still waiting; a pane filled or closed
  meanwhile leaves it to the usual placement.

## [0.2.20] - 2026-10-28

### Fixed

- **The diff pane shows a diff as soon as it is computed.** It used to wait
  until every installed agent's sessions had been listed, to match them to
  the branch; for an agent whose sessions are listed by running its CLI,
  such as Gemini CLI, that held the pane on "Computing diff" for several
  seconds. The sessions and their cost now arrive after the diff.

## [0.2.19] - 2026-10-26

### Added

- **An orchestration journal.** Each step of one session opening, driving
  or closing another is a JSON line in `orchestration.jsonl` in the cache
  directory: opens and refusals, what became of the first prompt and how
  long it waited, turns starting and ending, waits for a person, exits with
  their code, worktrees that could not be made, panes the session host did
  not take, and turns that stalled. The text of a prompt is never written,
  only its length.
- **The app's log is kept in a file.** `app.log`, beside the session host's
  `host.log`, has what standard error has, so a warning is not lost when
  Splitlane was started from the Dock or a desktop entry. Orchestration and
  the session host now log at `info` by default. Both files are kept to a
  few megabytes. See [Troubleshooting](docs/user/troubleshooting.md#log-files).
- **`splitlane close --unread`.** A session whose last answer went to a
  person who has not read it is still refused by default; with `--unread`
  the session that opened it may close it, for when the person asked it to.

## [0.2.18] - 2026-10-26

### Fixed

- **Deleting a session that had not been opened since Splitlane started
  ends it.** Its agent used to keep running in the background with nothing
  in the rail naming it, until the next start listed it under **Sessions
  still running**. Closing a project had the same gap.
- **Sessions still running says what each one is.** A row names the agent
  session's title, or the agent, or the command, or says it is a shell,
  then its folder - rather than the same folder path on every row.

## [0.2.17] - 2026-10-25

### Added

- **Start a session from the phone.** **+** over the phone's list picks a
  project, an agent and, if you like, a first message, and starts the
  session as the launcher would - on a branch of its own - but in the rail,
  not on the computer's screen. Its row reads `from <phone>` until it has
  been on screen, and a notice on the computer names the phone with a way to
  remove it. At most four run at once; one phone starts one every 15
  seconds at most, and twelve an hour. **Can reply** covers it.
- **The phone shows shells at work.** A shell running a build or a server is
  listed under its project with how long it has run, and counts as active,
  as does an idle session that left a command running.

### Fixed

- **The phone shows what a waiting agent asks.** A permission prompt
  reached the phone as *Claude needs your permission* and nothing more: the
  command and the choices were only on the agent's screen. A waiting
  session's card now shows the foot of its screen, and a numbered menu there
  becomes one button per choice, which presses its digit. The last answer's
  place no longer shows advice written for scripts.

## [0.2.16] - 2026-10-25

### Added

- **The phone puts what needs you first.** A computer's screen opens with
  the sessions waiting for an answer or failed, then **Active** - only the
  projects where something is working, waiting, failed or newly finished -
  with **All** a tap away. Projects fold as in the rail and the phone
  remembers. A session's card ends with **Next**, to the next one that needs
  you. See [What the phone may do](docs/user/phone.md#what-the-phone-may-do).
- **Plan limits on the phone.** The line over the list shows what the
  rail's limits footer shows; tap it for every window and its reset. New IPC
  method `limits.list`; `rail.list` sessions gain `finished_unseen`.

## [0.2.15] - 2026-10-25

### Added

- **The phone says which versions it is running.** The foot of a computer's
  screen names the Splitlane version on that computer and the page's own,
  so whether either has updated is read off the phone. See
  [Updates](docs/user/phone.md#updates).
- **The phone shows which session opened which.** A session another session
  opened is indented under its opener, which says how many it opened, as the
  rail brackets them.
- **The phone reads an agent's answer as Markdown.** Headings, emphasis,
  code, lists, quotes and tables are drawn as such instead of as asterisks
  and backticks. Links are shown but do not open, as on the desktop.
- **The phone offers to reload when a newer page is out.** An open page
  checks when it comes back from the background and every ten minutes, and
  says *A new version of this page is ready* with **Reload**.

### Fixed

- **Times of day across a daylight-saving change.** The limits footer's reset
  and last-read times, and the status bar's restore time, were an hour off
  for about a day around each change.

## [0.2.14] - 2026-10-25

### Changed

- **The phone lists sessions as the rail does.** The same project groups and
  projects, each session under the name the rail shows (a session you renamed
  keeps its new name), and the sessions whose agent is not running, dimmed.
  Before, the phone showed only running agents, named after their panes, and
  no groups. The page also tells Chrome on iPhone where its Share button is.
  New IPC method `rail.list`.

### Security

- **Constant-time arithmetic under the phone's key exchange.** The P-256
  library the phone pairing uses moved to a version whose big-integer code
  no longer branches on secret values (RUSTSEC-2026-0387). Existing pairings
  keep working.

## [0.2.13] - 2026-10-23

### Added

- **Each agent session in its own branch.** In a git repository, an agent
  session you start now gets its own worktree and branch (`splitlane/` and
  six characters) off the project's current branch, so two sessions never
  edit the same checkout and you no longer decide up front whether a session
  will touch code. Closing the session removes the worktree when it holds
  nothing anybody would miss, and the branch when nothing was committed on
  it; otherwise both stay and Splitlane says so. Sessions opened by another
  session share their opener's worktree. Each worktree gets ten ports, the
  first in `SPLITLANE_PORT`, for a dev server per session. **New sessions get
  their own branch** in a project's menu turns it off, and brings back
  `+ worktree` there. The pane header names the session's own branch. See
  [Starting work](docs/user/index.md#starting-work).
- **Closing a session with work in its branch asks.** The delete card names
  the branch and what it holds, and offers to keep it or delete everything;
  deleting saves a snapshot first, kept for 30 days. The palette's new
  **Branches** tab lists kept branches and snapshots by session name and opens
  a new session on one. A session's row shows `making branch…` while its
  worktree is slow to make, and `no branch`, with **Open without branch**,
  when it cannot be made; hovering the row names its branch, what it holds
  and its port. A snapshot can be deleted early from the Branches tab, on a
  red card.
- **A session's row lists what you wrote in it.** Hovering a Claude Code or
  Codex session's row shows your messages in it, one line each with when you
  sent them: the first and the last four of a long session. See
  [Agents and their status](docs/user/index.md#agents-and-their-status).
- **Search what you wrote in old sessions.** The palette's History tab now
  also matches a query against everything you wrote in each Claude Code and
  Codex session, not only its name and first prompt, and shows the line it
  was found in. Searching also reaches past the 200 most recent sessions the
  list shows. See [Starting work](docs/user/index.md#starting-work).
- **A new worktree gets the project's local files.** Besides the top-level
  `.env*` files, Splitlane now copies `CLAUDE.local.md`, `AGENTS.override.md`
  and whatever a `.worktreeinclude` file in the project's root lists, one
  path or gitignore-style pattern per line, the same file Claude Code reads
  for its own worktrees. A link is copied as a link. When the project closes,
  a copy nobody changed no longer keeps the worktree from being removed. See
  [Starting work](docs/user/index.md#starting-work).

### Changed

- Until you choose a theme, Splitlane follows the OS appearance: Harbor Light
  on a light desktop, Harbor Dark on a dark one. Before, it always started
  dark. A theme you already chose is kept, and Reset to default now returns
  to following the OS.
- A pinned session keeps a star beside its status dot in the rail, so the
  pinned ones stand out from the rest of the project without hovering.

### Fixed

- **Sessions that ran in a worktree are listed with their project.** Claude
  Code and Codex file a session under the folder it started in, so a session
  in one of the project's worktrees was missing from the History tab and the
  launcher, and once the worktree was removed nothing listed it. Both now
  list it, from Splitlane's `<project>.worktrees` and from Claude Code's own
  `.claude/worktrees`. Opening it resumes it in the worktree while that
  exists, and in the project folder after it was removed. An open surface
  whose worktree is removed moves to the project folder the next time it
  starts, and resumes its session there.

- **Opening a Codex or other non-Claude session from history resumes it.**
  The History tab and the launcher opened a session of any agent but Claude
  Code as a new, empty one: the picked id was dropped when the surface was
  made, and the launch did not use it. A Codex surface also started a new
  conversation when it was launched again after a restart. Both now resume
  the session with the agent's own resume command (`codex resume <id>`,
  `opencode --session <id>`, and so on).

### Security

- tokio is updated to 1.54.1, past the `AsyncFd` I/O-safety advisory
  (RUSTSEC-2026-0386). Splitlane does not construct an `AsyncFd` itself.

## [0.2.12] - 2026-10-21

### Added

- **Your phone.** A phone follows the agent sessions on the computer and
  answers them, from a page at <https://splitlane.dev/app> added to its home
  screen: nothing to install from a store. It lists the agent sessions by
  project with their state and the question a waiting agent asks, and opens
  one with its last answer, its screen, a reply field, the keys a prompt asks
  for and interrupt. Pair it in **Settings → Phone → Pair a phone**: tap
  **Scan code** on the phone, point it at the computer, and type the six
  digits the phone then shows. The phone reaches the computer through a relay
  at `relay.splitlane.dev` with neither side opening a port, and everything
  between them is encrypted end to end; the relay forwards it unread. It
  works while the window is closed and sessions run in the session host,
  except interrupting. Each reply goes into a journal on the computer, without
  its text. A phone may only write into agent sessions, and **Can reply**
  turns writing off for one phone. `splitlane remote pair` pairs from a
  terminal. See [Your phone](docs/user/phone.md).

### Fixed

- A session that ends its turn and starts the next one by itself, when a long
  command of its own finishes, tells the session that opened it about each
  end. Before, after a person asked it something in between, every later end
  went to the person and the opener heard nothing. The opener's line now says
  when a turn was taken up by itself, and when a command of its own is still
  running.

### Security

- Certificate checks no longer accept paths through the distrusted emSign
  intermediates (RUSTSEC-2026-0381, RUSTSEC-2026-0382).

## [0.2.11] - 2026-10-18

### Added

- With the window closed, `splitlane ps`, `status` and `answer` answer for the
  agent sessions the session host keeps, from what the window last saw, and say
  how long ago that was. `splitlane read` works too, and its text is current:
  the session host rebuilds it from the session's output. So does `splitlane
  send` when the Splitlane that started the session host was launched with
  `SPLITLANE_IPC_SCRIPTING=1`; the host decides. For an agent that reports its
  own state (Claude Code), `status` follows its reports and `wait --until
  turn-end` waits for its turn to end, marked as the agent's own word. Before,
  every command failed until Splitlane was started again.

### Fixed

- A session the session host kept with no pane opens as a pane of its own
  project when no pane is open, instead of asking for one.

## [0.2.10] - 2026-10-17

### Added

- **Running** (`⌥⌘P`, `Ctrl+Alt+P` on Linux and Windows, also **Window >
  Running…** on macOS and in the palette) lists everything at work: the agent
  sessions, every command running in a shell - a dev server, a build, an
  editor - with how long it has run, and the sessions the session host keeps
  with no pane, marked `no pane`. Rows are grouped by project in the rail's
  order and typing filters them. `Space` marks rows and `⌘⌫`
  (`Ctrl+Backspace`) closes them after one question: a command is stopped and
  its pane keeps the output, an agent session is closed as the rail's Delete
  closes it, and a session with no pane is ended. When commands are running,
  the last line of the Activity list says how many and opens the sheet.
- `splitlane ps --all` adds the commands running in shells, with their pane,
  project and running time, and the number of shells at their prompt.

### Changed

- Quitting counts a command running in a shell as work, like an agent
  session. When Splitlane asks, the card names the commands by program and
  subcommand - `3 agents and 2 commands are running: cargo build, npm run
  dev.` - with **Keep running**, **Stop and quit** and **Review…**, which
  opens the Running sheet and asks again with the new counts when you leave
  it. Quitting from the Dock or logging out decides the same way.
- A keep nobody was asked about is said once on the next launch - `Kept
  running while Splitlane was closed: 3 agent sessions and 2 commands.` -
  with **Review…**.
- `Active only` keeps a shell while a command runs in it. Its row shows a
  neutral dot and how long the command has run in place of `shell`; a shell
  at its prompt, or with only a job stopped by Ctrl+Z, is still hidden.

## [0.2.9] - 2026-10-14

### Added

- Activity lists the sessions that are running, in a last section under the
  ones that need you: each row names the session and its project and says how
  long the current turn has run. The rows keep the rail's order, a click or
  `Enter` goes to the session, and the list scrolls when it is long.
- `Active only` in the rail's `PROJECTS` row (also `⌥A`, `Alt+A` on Linux and
  Windows, while no terminal or text field has the keyboard) hides the sessions nothing is happening in, and the projects left
  with none. Sessions that are running, waiting, failed, finished and unread,
  or idle with a shell still running stay, and so does the project you are
  in. A line under the list says how much is hidden, with `Show all` to turn
  the filter off. The filter is remembered between launches.

### Changed

- The Activity chip is on screen whenever an agent session is open, and sums
  up what they are doing: `1 failed · 2 waiting · 3 running`, each with its
  own dot. Finished sessions are no longer counted in the chip; they keep their
  ring in the rail and their section in the list. When the title bar is short
  the words become numbers, and then the running count goes.

### Fixed

- The TLS library used for update checks and downloads is updated to
  rustls 0.23.46, which fixes four published security advisories
  (RUSTSEC-2026-0346 to RUSTSEC-2026-0349).

## [0.2.8] - 2026-10-14

### Added

- On macOS and Linux, agent sessions outlive the window: every pane's terminal
  session runs in the session host, a process of Splitlane's apart from the
  window. Quitting with the sessions kept closes the window and leaves them
  working; an update and a crash of the window leave them running too. The
  next start shows each session in its pane again, with what it printed
  meanwhile, and a card offers to open or end any session no pane shows. On
  Linux, keeping is now the default when quitting, as on macOS: the window
  closes instead of being minimised. `"session_host": false` in
  `splitlane.json` runs the panes in the window as before. Windows is
  unchanged.

### Changed

- The fleet skill tells a lead agent that `splitlane wait` prints the
  session's state as it returns, and not to check it again with `status` or
  loop until such a check passes.
- The fleet skill no longer takes every failure of its first command for
  Splitlane not running. Only a message that says so means that; after any
  other the lead tries `splitlane ls` and reports what went wrong.

### Fixed

- Quitting with only shells open ends them, as it was meant to. A shell row
  counted as an open agent session whenever its terminal was alive, so
  closing such a window kept it running; now a shell counts only while an
  agent runs in it.
- A lead agent is told that a session it opened has finished when that
  session answered within seconds, while the lead was still in the turn that
  opened it. A lead whose wait sat inside a script that kept running was
  never told in that case.
- `splitlane --help` lists every scripting command with a line on what it
  does. It named five of twenty-one, and the error for a mistyped command
  sent the reader there for the list.
- The context meter in a pane's header no longer shows a ceiling far below
  the real one (`219k / 217k` for a session a quarter full). Claude Code
  also compacts a session that has sat idle for most of an hour, at whatever
  size it is, and that was taken for the context window filling up. Only a
  compaction that interrupts work measures the ceiling now; until one does,
  the meter shows a count.

## [0.2.7] - 2026-10-13

### Added

- Quitting no longer has to stop your agents. With agent sessions open, Quit
  and the window's close button put the window away and leave every session
  working - hidden on macOS, minimised on Linux and Windows - and starting
  Splitlane again brings it back. On macOS this is the default; on Linux and
  Windows the app asks first. **Settings > General > When quitting**
  (`on_quit`: `keep`, `stop` or `ask`) chooses. **Quit and Stop Sessions**
  (`⌥⌘Q` on macOS, `Ctrl+Alt+Q` elsewhere, `quit_and_stop`) ends the app and everything it started.
  The kept sessions live in the app's process: an update, a crash or a logout
  still ends them.
- Starting Splitlane while it is already running brings its window forward
  instead of refusing with an error.
- A session a script opened is reachable with its key after Splitlane
  restarts, while it is still a row with no terminal: the call that presents
  the key selects it. `send` to such a session starts its agent and writes
  once the agent takes text.

### Fixed

- A lead agent whose own waiting went wrong is still told that a session it
  opened has finished. The line Splitlane writes into the lead was cancelled
  whenever something had been waiting on that session or the lead had asked
  for its status, even when the lead never saw the result - a wait wrapped in
  a script that kept running left the lead idle beside a finished session.
  The line is now only held back: dropped once the lead is at work, written
  if it is still idle a minute later.
- On macOS, `splitlane ps` and every other command whose answer is longer
  than 8 KiB failed with `invalid JSON-RPC response ... EOF while parsing`:
  the app sent the first 8192 bytes and closed the connection. It showed up
  once enough agent sessions were open for the list to grow past that size.
- `send` to an agent session that has not been started since Splitlane was
  no longer writes at once, into the shell the agent is being launched from,
  where the text was lost or ran as a command. It is kept until the agent is
  ready, and the answer says `queued`.

## [0.2.6] - 2026-10-11

### Added

- A script or a scheduled job can start an agent on a task with nothing set
  where Splitlane was launched: `splitlane add` from a directory of a project
  that is open. The session opens in that project, its row says `by` and the
  name given with `--as`, and `add` returns a key (`session_key`) that lets
  the program `send` to it, stop its turn and `close` it, as `--key` or in
  `SPLITLANE_SESSION_KEY`. Eight such sessions run at a time. On by default;
  `"script_sessions": false` or Settings > Agents turns it off.

### Changed

- `splitlane add` from outside a pane opens the session in the project its
  current directory is in, not in the project on screen. With
  `SPLITLANE_IPC_ORCHESTRATION=1` a call from no project still gets the one
  on screen.

### Fixed

- Codex sessions report their state again. Codex now runs a session in a
  background server, where its hooks no longer reach Splitlane, so a Codex
  session showed neither `running` nor the end of a turn, `splitlane wait`
  could not wait for it and `splitlane answer` had nothing to read.
  Splitlane now finds the session's file by the directory and the time the
  pane was launched. Two Codex sessions started in the same directory within
  the same few seconds may still stay without a state.
- `splitlane` run by a Codex session is recognised as coming from that
  session's pane, so Codex can open sessions and drive the ones it opened
  like any other agent. Codex runs its commands outside the pane's process
  tree and they were refused as calls from outside. On macOS this still needs
  Settings > Agents > Let Codex drive sessions, which lets Codex's sandbox
  reach Splitlane.
- A finished run is no longer reported as about three seconds longer than
  it took, so a turn just under ten seconds no longer sends a notification
  meant for longer ones.

## [0.2.5] - 2026-10-11

### Added

- A session is told when a session it opened ends its turn. If the opener is
  not already waiting on it with `splitlane wait`, Splitlane writes one line
  into the opener and submits it, once the opener is idle and its input line
  is empty, so the work carries on without you relaying the news. On by
  default; `"tell_opener": false` or Settings > Agents turns it off.
- A Codex session can open and read other sessions on macOS. Codex's sandbox
  blocks Splitlane, and Codex can allow it only together with network access
  for its commands, so this is off until you turn it on: Settings > Agents >
  Let Codex drive sessions shows what it costs and asks first, then adds a
  permissions profile to Codex's config. Turning it off removes the profile.
- `splitlane` run by Codex inside its sandbox says that the sandbox blocked
  it and where to allow it, instead of asking whether Splitlane is running.
- Notifications about an agent waiting for you, a crashed or stalled session
  and a limit running out arrive with the system's notification sound. A
  finished run stays silent. Settings > Notifications > Play a sound chooses
  between never, these, and every notification
  (`agent_panel.notify_sound`). The sound follows the system volume and Do
  Not Disturb.

### Changed

- Status colours are swapped: a working agent is green and an agent waiting
  for you is amber, everywhere a state is shown. Amber now means only "look
  here" - a waiting agent, or a usage limit about to run out - and no longer
  marks a linked worktree, the `+ worktree` button, search marks on the
  scrollbar or the "Enter queues" note.
- Focus is shown without colour: the focused pane's border, the focused row in
  the sidebar and the row selected by keyboard in the launcher and the command
  palette are neutral instead of green.
- The Activity chip is tinted only for a failed run. Waiting shows as an amber
  dot and an unread result as a green ring on the plain chip.
- A working session whose agent has not been heard from for as long as the
  "may be stuck" notification waits says `no activity 14m` in the sidebar and
  the pane header, in place of the agent's name. Its dot does not change.
- The Stop button in a pane header is a plain hollow square instead of red.
- In the launcher's list of open sessions a failed session is marked in red;
  it used to look like an idle one.
- The count of background commands beside an idle session (`idle · 1 shell`)
  is drawn in the colour of a running session, in the sidebar and in the pane
  header. It was in the idle grey and easy to miss. The session still reads
  as idle: the word and the dot keep their tone.

### Fixed

- The context meter in a pane header no longer reads full after a session
  compacts its own context. It showed the last turn before the compaction
  until the agent answered again, which could be minutes or hours later.

## [0.2.4] - 2026-10-11

### Fixed

- A pane could be left with its terminal one column wide while the pane
  itself was full width, so an agent working in it drew one character per
  line. Seen in one session, each time a prompt was submitted and until the
  turn ended; the cause is not established. A size too small for one cell is no
  longer sent to the terminal, on macOS the size the terminal holds is
  compared with the size sent and sent again when they differ, and every
  size sent is recorded in `terminal-resize.log` in the app's data directory.

## [0.2.3] - 2026-10-10

### Added

- A question Claude Code or Codex asks before it takes its first prompt -
  whether to trust the folder, how to sign in, which settings to restart
  with - now shows as `waiting for you` in the rail, counts in Activity and
  sends the "needs input" notification. The row used to say `idle` over an
  agent that would take no prompt. Scripts see `rail.status: "waiting"` with
  the new `rail.source: "terminal"`, and `splitlane wait --until turn-end`
  exits `5` for it.
- `splitlane add` with a prompt now returns once the prompt has been written
  or given up on, and says which: `opening_prompt` in its output and in
  `rail`, exit `5` when the agent was asking a person something first, `7`
  when no agent was there to take it. It used to exit `0` in every case.
- Updates can be checked for at once: **Check now** in About Splitlane,
  **Check for Updates** in the application menu on macOS, and `Check for
  updates now` in the command palette. About says what the last check found
  and how long ago. Until now the app asked at startup and every four hours
  and said nothing about it, so a window left open across a release could
  not be told to look.

### Fixed

- `splitlane send` from one session to another is refused when the other
  session's agent has exited. The text went to the shell left in that pane,
  and with `--submit` the lines of a task were run there as commands.
- A Claude Code session opened by another session with `splitlane add
  --submit` no longer declines its task as "pasted text from an agent
  session". The task is now given to Claude Code as it starts, and text sent
  to it afterwards with `splitlane send` is typed instead of pasted. Claude
  Code marks a paste as text that may not be the person's, and with the line
  Splitlane puts in front of a task from another session, about half of the
  sessions measured did nothing at all. A prompt given this way also
  survives a question the agent asks first, such as whether to trust the
  folder. Not on Windows, where the task is pasted as before.
- A prompt given to `splitlane add --agent codex` is written. Codex reports
  nothing before its first prompt, and the prompt waited for a report that
  could only follow it, so it was dropped after 30 seconds with the command
  long since answered `0`.
- The context meter in a pane header no longer shows a count above its own
  ceiling, such as `334k / 228k`. The ceiling is the size the session last
  compacted at, and a session that has grown well past it without compacting
  has a larger window than that; the meter goes back to a plain count until
  the next compaction measures it.

## [0.2.2] - 2026-10-10

### Changed

- About Splitlane states that the program comes with no warranty and may
  be redistributed under the GNU General Public License, and links to the
  license text.
- The fleet skill now tells a lead agent to start `splitlane wait` in the
  same turn as it hands out a task, in the background where its harness
  reports a background command ending, and not to end its turn without one.
  A lead that opened a session and stopped used to hear nothing when that
  session finished. The skill also leads with sessions the agent opens
  itself, says to judge a session by `rail` and not by `hooked`, and says
  that a finished turn can be a question. Installed copies are replaced at
  the next start.

### Fixed

- `splitlane ps` lists agent sessions - those opened from the launcher or
  with `splitlane add` - and `splitlane status` reports their state. `ps`
  used to answer `(no agents)` and `status` `idle` while such a session was
  in the middle of a turn, because both read hook sessions only. Each `ps`
  row now carries the same `rail` object as `status`.
- `splitlane read` returns the screen as well as the history above it. It
  used to return the history alone, so a pane that had not yet scrolled - a
  fresh shell, an agent stopped at a start-up question - read as empty, and
  `splitlane wait --pattern` could not see a line until it had scrolled off
  the screen. The MCP `read_pane` tool reads the same way.
- A pane keeps the name scripts address it by across a restart. Names given
  by `splitlane up`, `split --name` or `rename` came back as
  `terminal@<project>`, so a script written against `left` and `right` found
  neither. The status bar's "restored" line also counted every pane twice.
- A resumed Claude Code session is no longer shown as working, then marked
  as having finished a run, when the app starts. It happened when the end of
  its transcript held a record too large to read.
- On Linux under X11, "Found no xinput mouse pointers" is logged as a
  warning with its cause, not as an error on every start under a virtual
  display.
- A Codex session whose `CODEX_HOME` points somewhere other than `~/.codex`
  is followed like any other. Its record was looked for in `~/.codex` only,
  so the rail never learned that a turn had ended and `splitlane wait
  --until turn-end` exited `7`. The variable is the one Splitlane itself was
  started with.
- The rail's Settings button closes its menu as well as opening it, and so
  does Escape. A second click used to leave the menu open, and Escape went
  to the agent in the terminal instead.

## [0.2.1] - 2026-10-09

### Fixed

- On macOS the app could not update itself: it downloaded the new version
  and then said "Update failed". The updater checked the download against
  the wrong signing team and so refused every release. Versions up to 0.2.0
  cannot get past this by themselves - install this one from the `.dmg` or
  with `brew upgrade --cask splitlane`; from here on the in-app update works.
- The menu behind the rail's Settings button no longer has a line drawn
  across one of its items.

## [0.2.0] - 2026-10-09

### Added

- An agent in a pane can open agent sessions and work through them, with
  nothing switched on: `splitlane add` opens one in the caller's project,
  `send` and `key` write into it, `park` and `show` take it out of a pane and
  put it back, `close` stops it. Each of these works only on sessions the
  caller opened. One session may have eight it opened running, and a session
  that was opened by another cannot open any. Splitlane works out which pane
  a call comes from by itself, from the calling process.
- Text one session sends into another starts with a line naming the sender:
  `[Splitlane] Sent by the agent session "<name>", not typed by a person.`
- `send` reports `rail_status_at_send`, the target's status when the text
  went in.
- `rail.background_shells`: how many background commands a Claude Code
  session started are still running while it is idle. The pane header and
  the rail row say `idle · 1 shell` for such a session.
- `wait --until turn-end --settled` also waits out those commands and the
  turn that follows them, for a session that said it would carry on after
  its tests. Without the flag the wait returns at the end of the turn, as
  before.
- Exit code `8` (JSON-RPC `-32004`): a rule refused the request and nothing
  was done. The reason is in the message and under `error.data.reason`.
- `splitlane interrupt <target>` stops the turn a session is in and leaves
  the session open for a new task. It presses the agent's own interrupt key,
  and reports `interrupted` only when the agent's own record shows the turn
  was stopped; `not_running` when there was nothing to stop, `not_confirmed`
  otherwise. Claude Code only for now: other agents are refused with
  `no_interrupt` (exit `7`). `rail.last_outcome` has a third word,
  `interrupted`.
- `wait --until turn-end` reports a turn that was stopped before it finished
  as `interrupted`, with exit code `10`, whether a person pressed Esc or
  `interrupt` did. It used to say `finished` and exit `0`, which sent a
  script on to read an answer the stopped turn never gave.
- An agent can work through a session **you** opened, once you say it may.
  When it sends to one, nothing is written and its own pane shows a strip
  under the header - `plan wants to send messages to api`, with `Allow` and
  `Don't allow`. Your answer holds for that pair of sessions until you quit
  Splitlane. The agent's call returns at once with exit code `9` (JSON-RPC
  `-32005`, reason `asked_person`), and `splitlane wait --until allowed`
  waits for your answer. After a no it is refused with `person_declined`.
- A session's row menu has `Let <name> drive` to hand it to another session
  without being asked, and `Stop <name> driving` to take it back. A driven
  session says `by <name>` in the rail and `driven by <name>` in its pane's
  header; `surface.list` and `surface.status` carry `driven_by`, and
  `surface.status` carries `drive` for the caller.
- `drive` says `not_offered` for a session nobody would be asked about on
  the caller's behalf, and `splitlane wait --until allowed` ends on it at
  once with exit code `1` instead of waiting out its timeout.
- The sessions a session opened sit under it in the rail, in the order they
  were opened, and each one's pane says `opened by <name>`. A bracket in the
  rows' margin joins them to their opener. The opener's row shows how many it
  opened; clicking that count folds them away, and the folded row then says
  what they are doing (`1 waiting · 6 running`). When the opener is closed
  and some of its sessions are left, a line `opened by <name> · closed`
  stands in its place.
- A notification that a session another session opened is waiting or has
  failed says `Opened by <name> in <project>.`; in `Activity` its row says
  `<project> · opened by <name>`, and the row of a session asking to drive
  one of yours says `<project> · asks for <name>`.
- The name in `opened by <name>` and `driven by <name>` in a pane's header
  can be pressed: it shows the opener, or offers `Show <name>` and
  `Stop <name> driving`. The command palette finds `Stop <name> driving
  <session>`.
- Every pane exports `SPLITLANE_CLI`, the absolute path of the `splitlane`
  executable it belongs to, so a script or an agent can reach the instance
  it runs in where `splitlane` is not on `PATH`.
- `splitlane skill install | status | uninstall` writes the fleet skill into
  the skills directory of Claude Code, of Codex and the shared `~/.agents`,
  each only where that directory exists. A copy you edited is reported as
  `modified` and left alone unless you pass `--force`.
- Splitlane keeps that skill installed: every start writes it for the agents
  found on the machine, never over a copy you edited, so an agent asked to
  open sessions in Splitlane knows how without a command run first.
  Settings -> Agents -> Fleet skill turns it off and removes it
  (`"fleet_skill": false` in `splitlane.json`).
- The skill in `skills/splitlane-fleet` teaches an agent to open its own
  sessions, wait on them, read their answers, redirect and close them.

### Changed

- A session that is waiting for a person is not typed into by a caller in a
  pane, with `send` or with `key`, also when `SPLITLANE_IPC_SCRIPTING=1` is
  set. A script outside a pane is not affected.
- The injection fence has its row in Settings -> Agents at all times. It was
  shown only while Free access was on, though it acted regardless.
- `splitlane close` refuses a session that finished a turn you started and
  that you have not looked at yet (`unseen_by_person`), with or without
  `--stop-turn`: closing it would take the result away with the row.

### Removed

- **Free access**: the switch in Settings -> Agents, the notice about it at
  launch, and the `ai_unrestricted` key in `splitlane.json`. It let any
  caller type into any pane and had to be turned on again after every
  restart. A file that still has the key loads as before; the key does
  nothing. If you relied on it for a lead agent, have the agent open its
  sessions with `splitlane add`; for your own scripts, launch Splitlane with
  `SPLITLANE_IPC_SCRIPTING=1`.

### Fixed

- A Claude Code session waiting for an answer sent no notification when its
  hook was not reporting, which is how a session opened by another session
  could stand on a permission prompt unnoticed. The notification now goes out
  as soon as Splitlane reads the wait, with or without the hook, once per
  question.
- A Claude Code session that started a command in the background and said
  it would wait for it was shown as `finished` and announced the moment its
  turn ended, then went on working when the command was done. The end of the
  turn is now held while such a command runs: nothing is announced if the
  agent carries on, and a command still running after two minutes is
  announced once, as `1 shell still running`.

- Deleting a session or closing its project stops its agent. On macOS the
  agent process kept running after its row and pane were gone, and a turn in
  flight ran to its end unseen. `workspace.close` over the socket did not end
  the project's sessions at all: they stayed in `surface.list` with no
  project to open them from.
- A prompt given when opening a session is not written into a pane whose
  agent did not start.
- A turn stopped with Esc before the agent had answered anything is no
  longer marked and announced as finished. Neither is the first turn of a
  session when it is stopped.
- When `splitlane interrupt` stops a turn that early, Claude Code puts the
  prompt back on its input line, and the next text sent was appended to it
  and submitted as one prompt. Splitlane now clears the line in that case.

## [0.1.4] - 2026-10-04

### Changed

- A worktree Splitlane created is now removed when its project closes, as
  the "Remove it when the project closes" choice always said. Until now it
  never was. It is removed only when it holds nothing but committed files:
  an ignored file, an untracked file or an edited `.env` keeps it, because
  git would delete those without asking. The branch is never deleted.
- `workspace.close` and `workspace.select` require `index`. Without one,
  `workspace.close` used to close whichever project was active.
- A parameter that names a target (`surface_id`, `to_surface_id`, `index`)
  must be a JSON number. A string such as `"42"` used to be read as "not
  given", and the write went to the first pane of the active project; it is
  now refused with `-32602`.

### Added

- Splitlane asks the release feed for a newer version every four hours
  while it stays open, not only at startup.
- The macOS `.dmg` is itself signed, notarized and stapled. Before, only the
  app inside it was.
- `surface.send_text` and `surface.send_keystroke` answer `-32003` when the
  pane did not take the input - its process has exited, or its input queue
  is full - instead of `sent: true`.

### Fixed

- The git commands Splitlane runs in the background no longer run programs
  named in a repository's own configuration: a file-system monitor, a text
  converter, an external diff or a content filter. Opening a folder is not
  enough to execute what its `.git/config` says.
- On Linux, starting the app with no display server prints an error and
  exits instead of hanging.
- The error for an unreachable instance no longer repeats the program name,
  and `--help` no longer lists a flag meant for the update test harness.

## [0.1.3] - 2026-09-28

### Fixed

- Codex and Claude Code no longer show as running before their first
  message. Codex 0.158 animates its idle prompt and repaints on focus, and
  that output was read as work; for agents whose state Splitlane reads from
  their own records, terminal output no longer counts as running.

### Added

- Every package now ships `THIRD_PARTY_LICENSES.md`, the license texts of
  all Rust crates compiled into Splitlane. The macOS app bundle also carries
  `LICENSE`.

### Documentation

- The README and `THIRD_PARTY_NOTICES.md` credit Zed Industries for GPUI and
  list the code adapted from Zed's crates, with their licenses.

## [0.1.2] - 2026-09-28

### Security

- `"ai_unrestricted": true` in `splitlane.json` no longer opens `send` and
  `key` by itself. The file is reloaded while Splitlane runs and agents can
  edit it, so an agent could grant itself write access to other panes. The
  key is now a request: Free access opens only when you turn it on in
  Settings -> Agents, once per launch. Setting the key to `false` still
  closes access at once. If you had Free access on, Splitlane tells you after
  the upgrade and one click in Settings turns it back on.

## [0.1.1] - 2026-09-28

### Fixed

- A freshly started Codex, or any agent without hooks, no longer shows as
  running with a Stop button until its first message. It now settles to
  idle once its terminal goes quiet.
- The main window has a title, so Linux taskbars and Alt-Tab show
  "Splitlane" instead of "Unnamed Window".

### Documentation

- The Install section and `keys/README.md` explain how to verify downloads,
  including the minisign public key, and cover the tarball, rpm key import
  for zypper, and the minimum glibc version.

## [0.1.0] - 2026-09-27

First release with builds: a signed and notarized macOS app for Apple
Silicon, and signed `.deb`/`.rpm` packages, an AppImage and a tarball for
Linux on x86_64 and aarch64. Windows is built from source for now. See
[Install](README.md#install).

[Unreleased]: https://github.com/ivkan/splitlane/compare/v0.2.10...HEAD
[0.2.10]: https://github.com/ivkan/splitlane/compare/v0.2.9...v0.2.10
[0.2.9]: https://github.com/ivkan/splitlane/compare/v0.2.8...v0.2.9
[0.2.8]: https://github.com/ivkan/splitlane/compare/v0.2.7...v0.2.8
[0.2.7]: https://github.com/ivkan/splitlane/compare/v0.2.6...v0.2.7
[0.2.6]: https://github.com/ivkan/splitlane/compare/v0.2.5...v0.2.6
[0.2.5]: https://github.com/ivkan/splitlane/compare/v0.2.4...v0.2.5
[0.2.4]: https://github.com/ivkan/splitlane/compare/v0.2.3...v0.2.4
[0.2.3]: https://github.com/ivkan/splitlane/compare/v0.2.2...v0.2.3
[0.2.2]: https://github.com/ivkan/splitlane/compare/v0.2.1...v0.2.2
[0.2.1]: https://github.com/ivkan/splitlane/compare/v0.2.0...v0.2.1
[0.2.0]: https://github.com/ivkan/splitlane/compare/v0.1.4...v0.2.0
[0.1.4]: https://github.com/ivkan/splitlane/compare/v0.1.3...v0.1.4
[0.1.3]: https://github.com/ivkan/splitlane/compare/v0.1.2...v0.1.3
[0.1.2]: https://github.com/ivkan/splitlane/compare/v0.1.1...v0.1.2
[0.1.1]: https://github.com/ivkan/splitlane/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/ivkan/splitlane/releases/tag/v0.1.0
