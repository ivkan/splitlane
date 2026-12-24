# Interface decisions - panes, the launcher, the rail, headers and menus

Why Splitlane's surfaces behave the way they do. Each block states a rule, the
case that forced it, and - where one is known - what would re-open it. Read the
relevant block before changing the behaviour it covers, and add to this file
rather than scattering the reasoning into comments.

The agent-status half of the interface (status words, the detector,
notifications, the `Activity` chip) is in
[agent-state-and-the-rail.md](agent-state-and-the-rail.md).

## The find bar is one bar in two places

`⌘F` (`KEY_FIND_IN_PANE`) opens a 30px strip across the top of the focused
surface's body - accent `⌕`, the query in mono, "3 of 12", `↑` `↓`, and
`Aa` / `.*`. A terminal has both toggles; a rendered document has `Aa` only,
because its search is a substring scan over a harvested text corpus and a regex
over that corpus would match across a heading and the paragraph under it. `Aa`
is a flag on both VT backends and governs both matching modes at once - a plain
search stops folding case, a regex loses its `i`.

The bar is an **overlay**, not a layout row: giving it real height would reflow
the PTY, so every fullscreen TUI would repaint on `⌘F` and repaint again on
`Esc`. The diff surface has no find bar - it has hunk navigation, and its
`] [ u s` keys are named in its own footer.

## Panes, the launcher, and what Add pane does

**A pane holding nothing shows the launcher, and that is what Add pane opens.**
`⌥\` and the Add pane button put another pane on screen, at an equal share,
holding it, and the choice happens *inside* the pane rather than in front of
it - no popover, no guessed session, and focus on the new pane, because the
new pane is the question. The launcher is **one filtered list in three parts**
(`app/launcher.rs`): every agent on PATH, then this container's surfaces that
are in no pane, then its sessions on disk. `↑` `↓` `enter` work as they do in
`⌘K`; `Esc` closes the pane, which is the whole of undoing a pane you just
added - nothing was opened, so there is nothing to undo. Empty panes get no rail
row and are not restored: the rail is the inventory of what exists, and an
empty pane is an invitation.

**`Add pane` adds, and that is all it does.** A control that adds with one pane
and collapses with several is a mode without a settings row: its third press
closes two live sessions, a destructive act with no name of its own. So the
control has no lit state either (a highlighted "do" button reads as "on", and a
control that only adds has no "on" to mean; the orientation segment beside it
already says whether a split exists), and `⌥\` does not toggle. Collapsing on
purpose is **`Collapse to this pane`** in the pane's `⋯` menu, shown only with
more than one pane: the command needs a target, and a menu opened from a pane
header has already named one by being where it is. It has no chord - it is
rare, destructive, and one slip from the gesture that adds. An empty pane draws
no `⋯`, so the launcher can never be what is kept.

**At the limit the control stays in place and dims**, with the reason in its
tooltip. The general rule: *a control gated by a continuous quantity may not
appear and disappear as that quantity changes.* `MIN_PANE_FOR_SPLIT` is a width
and a width is dragged, so a button that vanished at one window size and
returned at another would make the toolbar jump under the cursor - and take away
the only thing that could explain it. There are **five** refusals and five
sentences (`targeting::PaneRefusal`), written there rather than at the call
sites so that the dimmed button and the chord's toast cannot come to disagree
about what the limit is.

**Adding a pane evens the row out: every pane gets `1/N`.** The insert used
to hand the new pane half of the one it was added beside, which is right for
the second pane by accident - the only pane's share is 1, and half of it is
0.5 - and wrong from the third on: 50/50 became 50/25/25, and a person
straightened all three by hand after every add. The rule lives in
`layout::tree::insert_sibling`, the one insert every door goes through (the
chords, the button, the launcher, the drop strip, IPC `surface.split`,
moving an agent surface in), so no caller re-splits evenly on its own.

A divider the person dragged **does not survive an add**, and that is
accepted on purpose. Adding a pane is a new arrangement, and a ratio set for
two panes says nothing about three: keeping it means inventing the newcomer's
width out of somebody's share, which is the rule that made the third pane
narrow. It is also the only rule the width refusal can **predict**:
`refuse_another_pane` sees the panes area and a count, and `(w - gaps) / n`
is exactly what each pane gets. Kept proportions would make the answer depend
on which divider had been dragged, and the button would allow a split whose
narrowest pane is under the threshold it just checked. The grid is not
touched: it is four cells, which is the ceiling, so nothing is ever inserted
into it, and its two shared ratios stay the person's.

**The refusal and the result measure the same width.** `panes_area` is read
by a canvas laid **inside** the panes area's padding. Hung on the padded
element it measured the padding box, `2 x LG` more than the panes are given,
so even with equal shares a window up to 20px too narrow was allowed a pane
that came out a few pixels under 320. The larger error hid it: with 50/25/25
the result was off by a quarter of the row, not by a few pixels.

**A refusal may name the form that would fit** - `No room for 3 side by side -
Grid fits four` - and it is still a refusal, because it does not change the
arrangement, it says which control does. Only the *width* refusal gets it (a
ceiling is not something another arrangement solves), and only where a 2x2
actually fits: where it does not, the plain wording comes back, because a
suggestion the reader cannot act on is worse than silence. `grid_fits` asks
**both axes**, which is the difference from a row - and it meets the row rule
exactly at the bottom end, since a grid cell and one of two side-by-side panes
are the same `(w - DIVIDER_PX) / 2`.

**A refusal names what is already on screen before it names a ceiling.** The
first question asked is not about a limit at all: `An empty pane is already
open`, whenever a pane holding nothing is on screen. `4 panes is the limit` is
true, and reads as false to somebody looking at two empty cells; telling them a
number when the answer is "it is right there" spends their attention on
arithmetic. The condition is the **empty pane, not the grid** - a row of three
with one launcher gets the same sentence for the same reason - so the order is:
empty pane on screen, then the ceiling, then width-with-grid, then width. It is
also the only question that has to look inside a pane, which is why
`refuse_another_pane_now` takes an `App` and the pure `refuse_another_pane` does
not. A launcher drawn **over** a live surface does not count: the question is
whether an empty pane exists, not whether a launcher is on screen.

**The action's config key is `add_pane`, and `toggle_split` still resolves to
it.** Renaming an action silently unbinds every `shortcuts` override written
against the old key. `registry::RENAMED` is the way out: one name is written
down, listed and shown, and the old one is a door onto it.

**The name in a launcher row is `flex_1`, and that is load-bearing.** Its width
comes from the flex algorithm, not from measuring the text: a content-basis
label beside a `flex_1` spacer settles, inside this scrolling column, at a width
the pane no longer has - about 125px whatever the row said. Side by side the
pane was narrow enough for that to pass; stacked, at the window's full width,
every row drew as a single ellipsis. The `⌘K` palette has the right shape and is
the one to copy: the label grows, and no spacer competes with it.

The pane builds none of that list - it knows a `workspace_id` and not a
directory - so the rows are pushed once per frame beside the surface facts and
the pick comes back as `PaneEvent::LauncherPick`. The third part is a
**blocking** session read and runs off the render thread, generation-guarded,
like the palette's History tab. Both list parts are **this container only**: a
surface belongs to a directory, and crossing projects is what `⌘K` is for.

**The launcher and the palette are keyboard-driven.** A pane opened by a
keystroke that can only be finished with a mouse gives back what the keystroke
was for. The highlight tone is `list_selection`, one step off `subtle`, plus a
2px bar in the body text colour on the leading edge. Both halves matter - if the highlight were
`subtle` it would be *exactly what hover paints*, and the row the arrows are on
would read the same as a row under the pointer.

One trap it cost: GPUI builds its key-dispatch path out of **focusable** nodes,
so an ordinary `div` carrying `on_key_down` between the root and the focused
field is not in it and the arrows never arrive. `Pane::launcher_anchor` is
tracked and never focused, purely to be that node.

**The arrow run walks what the query produced** (`last_arrow_row`): a row the
current query selected is in the run; a block that stands regardless of the
query is not, and is reached by click or by its own shortcut. With an empty
query that is the palette's three COMMANDS rows; with a query typed it matches
the whole action registry, and those actions **are** what the query selected.

**The agent rows are ordered, not cut**: preferred agent, then most recently
launched, then never used, alphabetical inside a tie. Recency is read from
`Thread::created_at` on the container's own records - already persisted, and
read synchronously so the list does not re-sort itself a moment after it opens.
Its bound: a session whose record was deleted stops counting, so an agent used
once and cleaned up reads as never used.

## The rail's rows

**The caret folds a project and the row selects it, and those are two
affordances.** If one click both toggled the fold and made the container
active, folding a project away - the commonest reason to touch that row while
working in another one - would move the content area onto the project being
folded. The row selects and opens (`is_expanded = true`, never false);
`disclosure_caret` toggles and stops both the press and the release, so it
changes nothing but the fold. Opening another project's caret to look at its
sessions does not cost the panes you are in.

**A row says what kind on the left and how it is doing on the right, and the
accent belongs to the right one.** `surface_type_glyph` paints `◆` agent, `▷`
shell and `◈` diff in **`dim`** - one neutral step, everywhere a type glyph
appears: rail rows, the pane header, the launcher, the attention popover.
Painting the agent's `◆` in `ui.accent` would put, in the same row and seven
pixels to the right of the status dot, a colour that means a state there
(waiting, when this was written; working, since the two were swapped): one
hue, two meanings, the left one lit permanently and the right one
rarely and for a reason. The always-on diamond would read as a state marker
because it wore a state colour.

The rule worth more than the fix: **"one word, one meaning" governs colour, not
just wording.** **One colour answers one question in this app - *does something
want me?* - and it can only keep answering it while it is never spent on
anything else.** That colour is the attention hue; it was the accent until a
count showed the accent could not be kept to one meaning. The practical half decides it anyway: `finished` is a frequent
state, and an accent lit most of the time has stopped being a signal, while
`waiting` is rare and expensive to miss. And the general form: **when two states
need telling apart, spend hue, shape or presence before brightness** -
brightness is the axis this interface already uses for rank and availability,
so every borrowing of it makes the next reading ambiguous. There is no hue gap
*between* the glyphs either, because all of them answer *which kind* and a
difference between them would say one kind mattered more. Both marks stand:
folding state into the type glyph would mean a row cannot say it is a shell
while it is running.

**Projects in the rail are separated by air, not by a rule.** `space::MD` above
every project row except the first (`ProjectHeaderArgs::lead_gap`), on the
margin rather than inside the row - the row's fill marks the active project, and
8px of it above would read as the selection reaching into the gap. A hairline
is refused twice over: the rail already spends background on the active project
and the selected surface, and `divider` in this app means the boundary of a
*region*. The reason that settles it is **collapse** - a folded project is a
single row, and a line above a single row reads as a separator between two rows
rather than between two groups, while air is not a mark and reads the same at
any group size.

The group header is deliberately **not** made louder: `PROJECTS` in the header
is a section label and a project row is an item with a user-chosen lowercase
path name, and the active project already holds `text`, the top of the scale,
so raising the inactive ones would close the gap that says which is active.
With the air the group carries five signals - 28 vs 25px, 12 vs 11.5px,
`MEDIUM` vs regular, the sessions' indent, and the gap.

**A pinned row says so at rest, with a shape in a neutral.** A pin raises the
session to the top of its project, and that alone did not hold up: with three
or four pinned among ten the raised rows read as part of the list, because the
only star was in the hover cluster. The mark is `pinned_mark`, a filled star in
`dim`, and three things about it are deliberate:

- **Not a colour.** Every hue in the rail answers a status question, so the pin
  is spent on presence and shape. The cluster's own pin star, which used to
  paint `accent` when pinned, is neutral too: under the pointer it stood seven
  pixels from a running dot in the same hue.
- **Against the status dot, not at the start of the meta slot.** The meta text
  is an agent's name, a quiet time or a news word, so its start moves from row
  to row. A fixed x lines the stars up into a column, and the column is what
  reads as a set from across the rail.
- **Inside the meta slot.** It fades out on hover as the cluster's star fades
  in, so a row never shows two stars.

No air separates the pinned rows from the rest. The stars already mark each
one, and a second gap size inside a project would be a rhythm this rail does
not otherwise use: projects are the groups air marks.

**Two row heights, on purpose.** The rail's `row::SESSION` is 25px and the pane
launcher's row is 30px, and that pair is not a token leak. The rail is a
**standing** list read peripherally fifteen rows deep, where density is what
keeps the working set unscrolled; the launcher is a **transient** list at the
centre of attention for a second, driven by arrows, where 30px is arrow-target
size and a tight row is how the wrong session gets launched.

## Project groups

**The word.** *Group* means one thing: a named, ordered set of projects in the
rail. A project together with its sessions is a **project block**; the section
above says "group" in that older sense, and new text does not.

**A group is optional and has no setting.** With no project in a group the rail
is the rail without groups, row for row. A group appears when its first project
is put into it and is gone when its last one leaves, so there is never an empty
label to explain. A project is in at most one group and groups do not nest.

**Shape, not hue.** A label is a neutral filled tag (`tag_fill`) with the
caret on the **right**, and its members hang off a 2px rule (`group_rule`).
Every distinguishable hue in this app already names a state, so a coloured
group would be a second meaning for a colour; and the caret on the right is the
third thing, after the fill and the rule, that tells a label from a project,
whose caret is on the left. `tag_fill` is its own role because it has to sit
above hover and the active row's fill - or a hovered project reads as a label -
without being a control's fill: the label is a heading, not a button. The
light theme's rule is the map's own hover border; the thickness, not the
contrast, is what carries it, because a high-contrast line would argue with the
project names beside it.

**Membership lives on the project.** Each project names its group; the session
keeps the groups in rail order. A list of project ids per group would need an
invariant - no id in two lists - that the type can hold instead, and the order
inside a group is simply the project list's order, which is already saved. The
session schema version is **not** raised for this: the loader refuses a version
it does not know, so a bump would make every earlier build treat a session with
groups as corrupt, while additive keys are read past.

**Folding is only visual.** Folding a group hides its rows and nothing else:
Activity and notifications do not read it. If folding also hid names, a working
group would have to be kept open just to keep its names in notifications, and
folding would stop serving its first purpose - getting rows out of the way.
Two purposes, two switches; hiding names is `Keep names private`.

**`Keep names private`.** The names inside a private group are shown only where
the person looked for them: the open group in the rail, and `⌘K` for a query
they typed. Activity and notifications come to the person, so there only the
group's name appears - a notification's summary and body are the only fields
any of the three platforms is handed that vary per notification, and both are
fixed words around the group's name. The label says `private`, because without
it Activity would be hiding names for no visible reason. In Activity the
group's sessions fold into **one row** where its highest session would stand;
the chip and the section headings still count sessions, from the rows before
folding, so the numbers above the list do not change with privacy.

**A folded group says what is under it**, by the folded project's contract:
`failed`, `waiting`, `running`, unread `finished`, one word per session, its
highest; or `N projects` when nothing is happening. It adds `waiting`, which a
folded project leaves to the title bar's chip, because one group answers for
several projects at once. One counter serves both rows (`FoldedTally`).

**At narrow widths the label gives way before the summary.** The label shrinks
from 130 to 48px with an ellipsis and its full name in a tooltip; then
`private` goes; then `running` and `finished`. `failed` and `waiting` never
go. A folded group exists to say what is happening under it, and its name is
one hover away; the summary is not anywhere else. The label's width is
computed, not left to flex layout: a truncating text has no minimum width in
the layout engine, so as a shrinkable flex item it went straight to 48px however
wide the rail was.

**A new group is named in the rail.** `New group…` makes the group at once, at
the end of the groups, with the project already under its rule, and opens the
label as the field - the same field a project's rename uses, so focus and the
macOS Edit menu behave as they already do there. There is no dialog: the rail
is where the group will live. An empty name, `esc`, or leaving the empty field
undoes all of it and puts the project back under the project that was above it
- a neighbour rather than an index, so closing another project meanwhile does
not shift where it returns. Typing an existing group's name (without regard to
case) says `Acme exists · ⏎ adds to it`, because that is almost certainly what
was meant. A rename onto another group's name does nothing: merging two groups
by renaming is not something anyone asked for.

**Dragging.** The project reorder's insertion line stays as it was, in the same
role; a drop also decides the section - between two members is into their
group, among the projects without one is out of any. While the line is inside a
group its rule lightens to `dim`, so the destination is plain even on the
border between two groups; outside groups no rule lightens, and that absence is
the signal. Three things are refused on purpose:

- **Dropping a project on a project never makes a group.** Any "onto" zone on a
  project row takes room from the insertion line, and a slightly missed reorder
  would become a group nobody asked for.
- **A folded group does not open under a drag**, on hover or after the drop.
  Opening it would move everything below the pointer while the pointer is on
  its way somewhere, and the target would slide away. A drop on its label puts
  the project at the end; for an exact place, open the group first.
- **A group lands only between groups** - never inside one, since groups do
  not nest, and never above the projects without a group, which always come
  first.

**Going to a session opens its group.** From `⌘K`, Activity or `⌥⇥`, a session
in a folded group is shown with the group opened, a private one included: the
person asked to go there.

## Focus: which pane has the keyboard, and which pane the user is in

**Two questions look like one: which pane has the keyboard, and which pane the
user is in.** `LayoutTree::focused_pane` answers the first by asking the window,
and the window says `None` whenever focus rests anywhere but a pane - the rail,
the palette, a dialog, an inline rename, the Files tree.
`SplitlaneApp::focused_pane_as_shown` answers the second in three steps, and it
is the answer the app **draws**: the pane border, the slot header's fill and the
rail row's leading bar are all painted from it, so a person can always point at
the pane it returns.

The case that forced it: `split` asked the window, so **`Add pane` did nothing
at all after a click on the rail** while the screen went on naming a focused
pane; the workaround gave the cause away - click another project and come back,
which calls `focus_first`. Zoom and swap mode had the same silence, and several
call sites had each written the three-step fallback out by hand.
`src-app/tests/focused_pane_policy.rs` is the machine form, because the state
that breaks it is one no runtime test sets up - a test that opens a window
focuses a pane and leaves it focused. A site that must ask the window says so
with `// focus-exact: <reason>`, and there are three kinds: the machinery that
maintains the fallback, a job about the keystroke that just happened (the swap
target, after the arrow moved focus), and a **destructive** action - "nothing
happened" is recoverable, "closed the surface you were not looking at" is not.

**Focus is shown in three places at once.** `FocusedSurface`
(`app/workspace_ops/focus.rs`, read once per frame by the rail) names what takes
input - an `Agent` by thread id, the container's `Diff`, or a `Slot` by leaf
index - all three resolved from the focused pane's **active tab**. The three
signals are the pane border (`focus_border`), the slot header's fill
(`slot_header_focus` over `slot_header`) and the rail row's accent bar.
**Exactly one pane is focused at all times**: when focus rests outside the panes
the answer falls back to `focused_pane_now` (the same value `⌃⇥` is answered
from) and then to the first pane, so the bar never goes out while the user is
looking at it. A pane with no session in it shows the **launcher** and is a pane
in every sense: it holds focus through a handle of its own and is the targeting
ladder's second rung.

**Nothing may be left holding the keyboard that is not on screen.** GPUI
dispatches an action along the **focus chain**, and a `FocusHandle` that is not
in the rendered frame's dispatch tree falls back to the window root - which sits
*above* this app's own root `div`, and every `on_action` lives on that `div`. So
a stale focus does not misroute one keystroke: **every action in the app dies at
once**, chord and button alike, and the one people notice is `Add pane`, because
it is the one they press next. Seen in use twice: `⌘B` opened and closed the
Files panel and then nothing worked at all; and "open Files, close it, and Add
pane stops adding until I click a pane".

Focus goes stale in two ways that need different questions. A holder whose
handle lives on the app - the two docked panels, the pickers, the dialogs -
outlives its element, so `window.focused()` still answers `Some` and only a
**list** can say the answer is a surface nobody can see. A holder whose handle
went with it - a rename field, a composer, a find bar, a launcher query, each
owning its input entity - leaves GPUI's focus map with the entity, so
`window.focused()` answers `None` while `window.focus` still points at the dead
id. `SplitlaneApp::render` asks both once a frame and hands the keyboard back to
`return_focus_to_panes`, which is `focused_pane_as_shown` - the pane the border,
the header and the rail are already drawing. The question is **not** "is a pane
focused": a find bar, a composer and an inline rename all legitimately hold
focus while their pane is drawn as focused, and pulling it out from under
somebody mid-word would be a second and worse bug. The list is the price of
answering this in one place rather than at each of the two dozen places a
surface closes, and it is only right while it is complete -
`src-app/tests/focus_holder_policy.rs` is the machine form, since a handle that
forgets to join it fails silently in both directions.

**A pane edge answers focus in one of two ways, and which one is the theme's to
say.** `pane_border_idle` is what an *unfocused* pane draws, and it is a role
rather than a colour because the two themes need opposite answers. On Harbor
Light the pane fill and the desk sit 1.23 : 1 apart, so an unfocused pane has no
edge of its own and one must be drawn; the signal is then the **change** between
two borders in the same place, worth 3.08 : 1. On Harbor Dark the same move puts
a second hairline at **1.25 : 1** of the focused one - a pair the eye cannot
compare - so the idle edge is `transparent`, and the signal is the outline
**appearing**. `a_pane_edge_answers_focus_in_one_of_the_two_ways_that_work` is
the machine form of the rule.

The focus border is a neutral, the brightest border in the palette. It was a
dark green until the accent came to mean an agent at work; an outline in it
around a pane whose agent shows a green dot was two greens saying different
things. Dark is **`#6b717a`**: 3.90 against the desk and 3.58 against the fill,
above the 3 : 1 floor on both grounds and above what the green measured (3.40
and 3.13). Light is **`#666b67`**, 3.19 : 1 from the idle edge. The design's own
light value, `#7a7f7b`, measures 2.40 : 1 from that edge, which is the pair of
grey hairlines the rule above forbids, so it was taken darker until the pair
cleared. A theme that states no `focus_border` does not take a fixed blend
either: `derived_focus_border` walks from the pane's fill toward the theme's own
`text` until it clears both grounds.

## Naming a surface, and the capability tier beside an agent

**Two automatic sources name a surface, and the process outranks the store.**
`Thread::title` is written by the OSC title of the process in the pane
(`TitleSource::Process`) and by the session's own `ai-title`, checked off disk
at every turn end (`TitleSource::StoredSummary`). If both wrote it and the last
to arrive won, the pane header - which reads the live title - would show the
other name: one surface, two names. `may_name_surface` is the rule. The process
wins while it is speaking, because it says what the agent is doing *now* and it
is what the header already shows; `Thread::title_from_process` is **runtime only
and deliberately not persisted**, so a restored row is named by its summary
again until its CLI paints. A manual rename (`title_user_set`) outranks both.

A **capability tier word** sits beside every agent name where an agent is
chosen (the pane launcher, Settings -> Agents): one of **four** words for all
sixteen agents - `full control`, `resume by name`, `history only`,
`launch only`. In Settings it is a chip; in the launcher it is the row's
trailing text, because a row there is 30px and a chip on it would be a second
object on a line already three columns wide. The assignment is
`TerminalAgent::capability_tier`'s, derived from this codebase's own predicates
rather than transcribed. **The top rung takes two predicates**: a session
Splitlane can pin (`supports_forced_session_id`) and a state file Splitlane can
read (`reports_state`), so "full control" means the app knows where that agent
is at any moment. A word the code has not earned is not said at all, and the
chip is the word **alone** - no caveat beside it.

The **ladder table** above that list in Settings -> Agents
(`capability_ladder`) is counted rather than written down: every number is a
predicate over `TerminalAgent::ALL`, so a row cannot claim more than the build
earns. Five rows, ordered from the common to the rare, and the **one** accent
sits on the last, because the rarest thing is the one worth pointing at and a
reader who got that far has read the rest. "Run it in a pane" is the table's
premise rather than a rung and does not take the accent.

## The pane header

**A pane header says what is in the pane, not what can be done to it.** One
order - kind glyph, name, badge, branch, "↻ rerun" for a shell, spacer, context
meter, `⋯`, `×` - and no action cluster. What the surface itself cannot say is
**pushed** by `app/pane_header.rs::sync_surface_facts` (kind, model, status,
branch), keyed by the surface's terminal entity so a fact travels with the
process when the surface moves. The badge is the model for an agent and "not
restorable" for a shell; the model has no source but the session's own
transcript, which a bounded tail probe reads into `Thread::model` every 15s for
the surfaces actually on screen. "↻ rerun" names the command it will run, which
the shell reports through `OSC 133;E` - reading it off the grid never fired,
because the shell integrations do not emit `133;B`.

Which of these survive a narrow pane is `Pane::header_level`, a measured ladder
of **four** steps: below 320px, then 320, 420 and 520px, each letting in one
more item (status, rerun, badge). An unmeasured header shows the least it can:
assuming the widest step before the first layout pushed the trailing `⋯` and `×`
outside the clip for one frame on a narrow pane, and arriving on the second
frame is the cheaper mistake.

**The ladder drops a rung at once and climbs one with 24px to spare**
(`next_header_level`, `HEADER_LADDER_HYSTERESIS`). The step is chosen from the
width the previous frame measured, and the step decides what the header holds;
so if anything lets the header's content reach the layout, a header sitting on
a rung's width can climb, be pushed back under it, drop, and climb again on
alternate frames. Dropping at the rung keeps the rule that the header never
shows more than fits. Climbing late is the cheap side: a pane widened past a
rung gets its item 24px later, which is less than the item itself is wide.

The pane border is focus's, not attention's. The waiting signal is the status
dot in the slot header and on the rail row.

## A slot's size is its ratio, and nothing it holds

**A split's slot is sized by its ratio alone.** The wrapper
`layout/render.rs` puts around each slot has a zero flex basis, its ratio as
the grow factor, and no percentage anywhere: the cross axis is left to
`stretch`. The arithmetic is the same as the percentage basis it replaces -
every slot gets its ratio of the container less the dividers - but nothing in
it can be resolved against an unknown size.

The percentage was the bug. A three-pane row was recorded flickering between
two layouts on alternate frames: the slots at their ratio, then sized by their
headers, with the terminals blank because they had been given no size. Taffy
(0.10.1, the version GPUI pins) caches a node's measurements keyed by the size
it was given and the space it had, but not by the parent size that percentages
resolve against. A slot whose basis was `relative(ratio)` could be measured
while its parent's width was still unknown - the percentage then falls back to
the slot's content - and that entry could be handed back in the final pass,
when the width asked about happened to equal the size the entry recorded. Which
width that is depends on what the headers hold, so it hit one window width in
hundreds; and the header ladder, reading the previous frame's width, changed
the headers every frame and kept the row alternating between the two answers.
A copy of Taffy whose cache also compared the parent size made the row lay out
right at the same width, which is what pins the cause on the cache rather than
on the ladder. Resizing a pane moved the width off the one that collided,
which is why that made it go away.

Two guards stay behind it. The ladder's margin (above) means a loop needs the
layout to move a header by more than 24px, not by a pixel. And
`layout/flip_watch.rs` watches every header's measured width: when it returns
to the value it had two frames before, six times within two seconds, the log
gets one warning per episode (at most one a minute per pane) naming the two
widths and steps, so a loop that comes back from somewhere else leaves a
record. It keeps two samples and a counter per pane and does nothing else on
the render thread.

**What would re-open it:** a Taffy whose cache key includes the parent size
would let the slot go back to a percentage basis, but nothing needs that - the
zero basis says the same thing in a form no cache can get wrong.

## Permission asks are answered in the agent's own terminal

**A permission ask is answered in the agent's own terminal.** A person answers
the agent the way they would with no Splitlane around it, and the app's job is
not losing that agent from view rather than standing between them - see
[agent-state-and-the-rail.md](agent-state-and-the-rail.md). There is nothing to
switch: no key, no bar, no row in Settings.

Concretely, the build has no permission bar, no session-scoped grants, no
blocking connection class in `ipc.rs` (the IPC server is fully asynchronous),
and no intervention settings. The shim does not register `PermissionRequest` as
a hook event for any agent, because `splitlane-ai-hook` has no dispatch arm for
it and registering it would install a hook that reports nothing. With nothing
waiting on a person, every hook the shim registers carries the same five-second
`timeout`; a hook with no `timeout` key means "no deadline" to the CLIs.

**What would re-open it:** a holding-the-ask path would be rebuilt deliberately
from the git history rather than kept as a switched-off option, because a
dormant contour goes stale against CLIs that change monthly.

**The reporting frames are untouched.** `ai.tool_use` and the rest of the
`ai.*` lifecycle still arrive, fire-and-forget, and the detector still reads
them as an accelerator.

## The grid, and why the slot tree has three named forms

**The grid exists because the four-pane ceiling was otherwise unreachable.** On
a 14" laptop - 1512pt, ~240pt rail - three panes side by side are ~50 columns
against a TUI laid out for 80, so the *live* ceiling of a row is **two**. In a
2x2 each cell is as wide as one of two side-by-side panes (~75 columns) and pays
in height (~25 rows). Row-or-column is the choice of which axis to sacrifice
**entirely**: honest at two panes and dishonest at four, because neither axis
survives being quartered. The grid halves both and pays half on each. So it is
not a cosmetic option - it is the shape in which four panes are reachable on a
laptop.

**It is a real nested tree, not a flag** (`layout/grid.rs`): an outer column of
two rows, each row a pair of leaves. Three jobs come out free. `render` already
recurses, so there is no second renderer. `serde` already round-trips a
recursive `LayoutNode`, so nothing is added to the schema. And
`focus_in_direction` is already spatial - it lays the tree into unit rectangles
and picks by centre distance - so `Alt+Arrow` is two-dimensional here without
new navigation code. `min_main_axis_px` already answers the cross-axis case, so
the drag clamps too.

**The two column ratios are one `Rc<Cell<f32>>` shared by both rows**, and that
is the entire mechanism behind "one shared vertical divider": dragging either
half writes the shared cell and both rows move, so the grid cannot be dragged
into a 2-over-1. Drawn, it is a cross - one vertical rule interrupted at the
crossing by the horizontal one. The sharing is an invariant of the constructor
and **deliberately not part of `is_grid`**, which is shape alone: a tree read
off disk arrives with every ratio in a fresh allocation, and a predicate that
asked about `Rc::ptr_eq` would refuse to recognise the very file it has to
repair. `flattened` rebuilds a grid rather than returning it, for exactly that.

**Leaving a grid gives back the cells the grid filled in**
(`cells_worth_keeping`). The launchers a 2x2 fills itself with are the
*form's*, not the person's - they exist because a grid has four cells, the same
reason closing a cell leaves the launcher standing in it. So `Side by side` /
`Stacked` on a grid of two sessions produce a row of **two**, and on three,
three: the count the person asked about. A full grid loses nothing, because four
live sessions are four somebody opened. An **empty pane in a row is not
touched** - that one was made by `Add pane`, which is a person asking for it in
as many words. And never below one pane: a grid of four launchers turned side by
side is one launcher, not an emptied container.

It is the rule **restore already applies**: `prune_empty_panes` drops empty
panes everywhere except inside a grid. The agreement it buys is about the panes
that **hold something**: a lone empty pane is not restored anywhere, so a grid
of four launchers turned side by side is one launcher now and no panes on the
next launch - the same invitation, drawn by the empty area instead of by a pane.
Without this the two would disagree: a grid of two turned side by side would
become a row of four that came back as a row of two on the next launch, which
is the layout rearranging itself across a restart - the exact thing the grid's
own close rule exists to prevent.

**The orientation control has a third segment and nothing converts itself.** A
row of four is not drawable, and the honest handling is a refusal whose sentence
names the form that would fit - one press instead of zero, in exchange for never
having the screen rearranged under a running agent. The third glyph is a 2x2 in
the same 11x9 box, so the control reads as three pictures of shapes rather than
two shapes and a mode. The action is `layout_grid` and it has **no default
chord**: every unclaimed letter left in a terminal-facing context is one a shell
would rather have.

`PresetLayout` has `Grid` (`"grid"`) so "save current layout as a preset" does
not quietly turn a grid into a column. It is exactly 2x2, not an arbitrary grid,
and an old word is not re-pointed to mean it. `workspace.up` takes `grid` and
falls back to side by side with any number of panes but four, because a preset
cannot invent the panes to fill the other cells.

## Panes are not draggable

**Panes are not draggable, and that is a decision.** A pane is a *place*; the
object is the session, and the object already moves - a rail row drags onto any
pane, and the row's menu says `Show in ‹pane›`. "Swap these two panes" is "show
this one there and that one here", and both halves exist.

The counter-argument the grid raises is answered without a gesture: in a 2x2 the
position is **chosen**, so the destination has to be nameable, and `3rd` names
an index rather than a place the eye can find. `pane_slot_label` says
`top left` / `top right` / `bottom left` / `bottom right` in a grid, in the
grid's own reading order, and leaves the flat forms alone (a side at two, an
ordinal past two, because past two in one direction there is no side).

**What would re-open it:** evidence that a gesture is needed. If so it is a
**swap** and nothing else - the only operation that does not change the form,
where insertion in a 2x2 would force a rule about the third and fourth cells
that nobody could predict - and the grab would be the pane header, which would
then stop being only a label. Both are costs, and neither is worth paying before
somebody has tried the two-action path in a grid whose cells have names.

## Menus, the rename field, and the macOS Edit menu

**A divider in the surface's `⋯` menu is a claim that there is something on both
sides of it.** Three of its four sections are conditional - a document has no
agent operations, a container may have no custom commands, and most surfaces
have neither the "no longer here" note nor a queued prompt - so an unguarded
divider drew, for a file surface, `Copy Path`, `Copy Relative Path`, two rules
in a row, and `Close pane`: a mark that means something, pointing at no content.
Only the last divider needs no guard, because `Close pane` is always under it.
The height the position clamp is asked about counts the dividers and the
`Delete session` row, so the menu does not run below the window edge.

The path section carries `Reveal in file manager` wherever the surface has a
path, and `Open with the default app` for a document. The pair are separate
functions rather than one, because on macOS `open <file>` hands the file to its
application and `open <dir>` shows the directory - one spelling, two meanings -
and the symlink guard lives in `workspace_ops::open_in_default_app`, so two
doors onto one file cannot disagree about whether it is safe to follow.

**The Files tree's own menu says the same things.** One object with two menus
giving different answers is the class of defect to avoid.
`reveal_file_in_file_manager` is the third member of the pair above and exists
for the same reason: a file is not a directory, `open -R` is Finder's own
reveal-and-select, and Windows' `/select,` spells the same thing. A
**directory** gets the reveal and no open row, because opening a folder *is*
revealing it. The open row's label is `file_view::path_opens_in_an_editor`, and
`FilesContextMenu` carries **both** that answer and `is_dir` rather than asking
disk: `render_files_context_menu` runs on every frame the menu is up, so a disk
read in it is a disk read per frame on the thread that draws. Asked on the
right-click it is one gesture-sized head read, the same order as the `stat`
`session_file_exists` makes - and it cannot be deferred to the click, because it
decides the row's *wording*. The reader asks `metadata().is_file()` first, which
is not a tidiness check: a FIFO opened read-only **blocks until a writer
appears**, and a right-click is not a place this UI may hang. The menu's height
is arithmetic (`clamped_context_menu_position` needs one before layout) and
counts the rows it actually draws.

**A rename is a text field.** A hand-rolled `on_key_down` arm that pushes
`key_char` into a `String` and drops every keystroke carrying `control` or
`platform` refuses paste by name, and the arrows, selection, `delete` and IME
with it - while typing still works, because text arrives through the input
handler and needs no action dispatch at all. The slot header's rename is the
shared `TextArea`, the same widget the rail's rename uses -
`Pane::begin_rename` / `commit_rename` / `cancel_rename`, with `commit_rename`
**taking the text** rather than reading the entity back, for the reason
`apply_agents_rename` states: the callback fires from inside the field's own
update. The field is told to `set_submit_on_empty`, because clearing a name back
to the derived one is a real answer and `TextArea::submit` swallows an empty one
by default.

**The macOS Edit menu's `Copy` / `Paste` ask who has focus.** Dispatching
straight to `TerminalCopy` / `TerminalPaste` is right for the one surface that
is usually focused and wrong everywhere else. `bootstrap::route_os_copy` /
`route_os_paste` walk a ladder instead and hand the action to the first
candidate the focused element can actually answer: a text area, a text input, a
rendered document, then the terminal. There are **two doors and two
spellings**: the rendered root's own listener has a `Window` in hand and uses
`*_in`, because asking the app which window is active is a second answer to a
question the caller has already settled; the app-global fallback
(`install_macos_menu_action_fallbacks`) has no window and resolves through
`active_window()`, the same way `App::dispatch_action` does, so the pair cannot
disagree. `is_action_available` asks GPUI's dispatch tree along the path to the
focused node - the same question dispatch itself asks - so nothing is dispatched
into the void. The order is a function with a test
(`the_terminal_is_the_last_thing_asked`) because a wrong order still compiles,
still dispatches, and still looks right in a terminal, which is the one surface
that would keep working.

Worth knowing while reading that code: these menu items do **not** steal the
chord. GPUI derives an item's key equivalent from a keymap binding for the
item's own action, and nothing binds `copy` / `paste` - they are two of the
registry's unassigned entries - so the items carry an empty key equivalent and
only a click reaches them.

## Opening a file in an editor

**`editor.rs` - "open this file, at this line, in the editor the person
chose."** `EditorPreference::from_config` reads `external_editor` and
`open_at_location_with` honours it: `system` goes straight to the OS handler, a
named binary is forced ahead of everything and falls through when it is not
installed, `auto` is `$VISUAL` → `$EDITOR` → a probe list → the OS handler.
`open::that_detached` is used everywhere the OS handler is, so nothing waits on
a launcher.

The named arm **tries the spawn rather than predicting it**. Asking
`resolved != Path::new(name)` as a stand-in for "was it found" conflates two
answers, because `resolve_editor_command` returns an *absolute* path unchanged -
so `external_editor = "/usr/local/bin/myed"`, the most literal way to name an
editor, would read as "not installed" and be silently ignored. `try_spawn`
already logs and reports, and the fall-through is the same either way.

There are two doors onto one preference: `⌘`-clicking a `path:42:7` in a
terminal, and the file surface's `⏎` / `Open in editor`.

## The file surface

**`file_view.rs` is one pane kind for every file.** `FileBody` says which of
three a file is: markdown (rendered through `markdown/`), text (its own lines
behind a right-aligned number gutter, mono, syntax-coloured) or not text at all
(a centred card naming it, with `Reveal in file manager` and `Open with the
default app`, because there is no viewer here and inventing one costs a
dependency to do worse than the OS preview). A file is text if it decodes as
UTF-8 with no NUL in the first 8 KiB - git's own rule - and it is cut at 2 000
lines rather than refused, with the badge saying so. The badge is the extension
uppercased plus `read only`; markdown keeps `markdown · read only`.

**Its colours are the diff's own.** `diff::highlight_lines(text, ext, &syntax)`
returns per-line, line-relative, non-overlapping `(Range, Hsla)` runs - exactly
the shape a read-only view wants - so one file gets the same colours in both
surfaces and neither owns a second grammar table. An incremental editor
highlighter that keeps a tree-sitter tree alive across keystrokes under a parse
budget is the wrong model here: right for an editor, pure overhead for a file
parsed once. So the feature is one call, the grammars already in the build, and
**no new dependency**. The theme snapshot is taken on the render thread
(`active_theme()` polls an mtime) and handed to the background read, as
`diff/view/loader.rs` does; a theme change **re-colours the text in hand**
rather than re-reading the file, because a reload would throw away the reader's
selection and scroll for a reason that has nothing to do with the file.

**Text is picked by the character** - click, drag, shift-click to extend,
double-click for a word, triple-click for a line - and `⌘C` copies the picked
bytes without the gutter, falling back to the whole file when nothing is picked.
GPUI exposes no character offset for a point inside a `div`, **but `StyledText`
does**: it keeps a `TextLayout`, which answers `index_for_position` and
`position_for_index`. The lines are `StyledText` for the colouring, and the
hit-testing comes with them - no custom `Element` and no borrowed editor.

The selection is painted as a `background_color` **highlight run merged into the
syntax runs** (`merge_line_styles`) rather than as a quad positioned from
`position_for_index`: the glyphs and the band come out of one shaping pass, so
the band cannot be a pixel or a frame out of step with the characters it is
behind - and a selection over half a keyword keeps the keyword's colour.
Double-click takes a **programmer's** word (alphanumeric plus `_`), deliberately
not `unicode_word_indices`, which keeps a dot between letters inside a word for
abbreviations and so takes `foo.bar` whole. Asking a line's layout is only safe
for a line that painted, which is exactly the line that received the event. The
per-line `on_mouse_move` listener is hung only while a drag is in progress,
because a file draws up to 2 000 rows. A reload clears the selection - line 40
of the old file is not line 40 of the new one, and the watcher fires on every
save an agent makes; `clamp_to_line` is the second guard, because slicing a
`str` off a char boundary panics and `with_highlights` debug-asserts all three
of its bounds. A **rendered** markdown document has no selection at all, having
no lines to point at.

**`read only` is settled, not deferred.** The promise the badge makes is that
*this app has no object you can lose*, which is why closing a pane needs no
confirmation, why `⇧⌘W` is safe and why the empty state offers two buttons and
no warnings - an editable surface would introduce the first losable object and
reopen every one of those decisions. The case an editor serves, where the edit
is faster than the sentence, is served by **`⏎`** (`open_file_in_editor`),
which hands the file to the editor the person already chose; the surface's `⋯`
says the same thing in a row, and says `Open with the default app` instead for a
file that has no editor to be opened in (`opens_in_an_editor`).

**Leaving the app is the one exception, and only while an agent is running.**
Every process the app started ends with it, on purpose (`agents::parent_guard`:
an orphan would keep spending tokens with nobody watching), and the next launch
brings each agent back with `--resume` in its own pane. So the conversation is
never the losable object - the turn in flight is. Every door out of the process
(`Quit`, `CloseWindow`, both close buttons, an update-pill click that restarts
or hands over to the Windows installer) goes through
`SplitlaneApp::request_exit` (`app/exit_guard.rs`), which leaves at once when no
agent is `running` and otherwise names the sessions and asks. `running` only:
`waiting for you` is visible and a person's to answer, `starting` has sent
nothing. A repeat of the same door does **not** confirm - a held `⌘Q`
auto-repeats, and a repeat answering a question nobody has read yet is the
failure the card exists to prevent.

**Quit keeps the sessions, by putting the window away rather than ending the
process.** The complaint that forced it: one stray `⌘Q` took down every agent
at once, and the conversation coming back with `--resume` did not give back
the turns in flight. The full answer is a process of its own that holds the
terminals and outlives the app; this is the step before it, and it is the
whole app staying up. `Quit`, `CloseWindow` and both close buttons ask the
`on_quit` setting (`exit_guard::leave_plan`):

- `keep` hides the app on macOS and minimises the window elsewhere, and asks
  nothing, mid-turn or not, because nothing is lost. Starting the app again
  brings the window back: the second process finds the first on the socket,
  sends `app.activate` and exits with 0.
- `ask` offers both answers on one card, and `enter` gives the one that stops
  nothing.
- `stop` is the behaviour described above, question and all.

The default differs by platform, and that is a concession, not a preference.
GPUI can hide an app only on macOS; on Linux and Windows the nearest thing is
a minimised window, and a close button that minimises without a word reads as
a button that did not work. So where the window's process holds the sessions,
macOS keeps and the other two ask. Where the session host holds them - macOS
and Linux, by default - keeping closes the window outright and nothing is
left minimised, so the concession is not needed and keeping is the default
there too.

With nothing at work the app quits whatever the setting says: a window put
away with nothing behind it is an app that will not quit. "At work" is an
agent session whose terminal the state pass saw in the last six seconds, so a
restored row that was never shown does not hold the app up, or a command
running in a shell (below).

There has to be a door that still ends everything, and it must not be the same
key pressed twice (the auto-repeat rule above). It is its own action,
`quit_and_stop`, on `⌥⌘Q` and in the application menu on macOS and on
`Ctrl+Alt+Q` elsewhere - bound on all three, because where there is no
application menu a setting of `keep` would otherwise leave no way out. The restart into an
update is the other such door. Both keep the question about a turn in
progress.

What keeping in the window's process does not do, and the session host does:
survive an update, a crash, or the Dock's Quit, which ends the process
without passing through `request_exit`. The session is saved before the window is put away for
that reason.

**When the panes run in the session host, keeping the sessions ends the
window.** That process of its own holds the sessions on macOS and Linux
unless `"session_host": false` is set (see `ARCHITECTURE.md`), and with it
the same three answers mean what they say:

- `keep` saves the layout, ends the window's process and leaves every session
  in the host. Nothing is put away, because nothing has to stay up. The next
  window attaches each pane to its session again.
- `stop`, and `quit_and_stop` under any setting, ask the host to end
  everything it holds - the sessions no pane shows included - and then quit.
  If the host does not take the request in two seconds the window ends the
  sessions its own panes show, the way it ends a PTY of its own, and leaves.
- The restart into an update asks nothing and ends no session, whatever the
  setting: it replaces the window, and the sessions were never the window's.
- A door that asks nobody - the Dock's Quit, a logout - answers as Quit
  would without asking: `stop` stops, and so does leaving with nothing at
  work; otherwise the sessions are left running. It reads the shells again
  on the spot, and counts an agent by its live terminal as well as by the
  pass's stamp, because a window that has just started has made no stamp
  yet. It used to leave everything running whenever the setting was not
  `stop`, idle shells included, while Quit from the menu ended them. A
  window that is killed outright ends nothing, so its sessions run on and
  the next window finds them.

With nothing at work, Quit still ends everything, shells included. A shell at
its prompt counts for nothing: it used to count as soon as its terminal was
alive, and a window with one shell open, closed, left the shell running in
the host where nothing showed it - a process the person did not ask for and
cannot see. A shell counts as an agent session while the per-pane scan finds
an agent running in it, one a person started there by hand.

**A shell running a command counts too.** The rule above, alone, ended a dev
server or a build that had run for twenty minutes, without a word, whenever no
agent was open. A command is the job the shell's terminal is giving its
keyboard to - the foreground process group, read from the kernel's `tpgid`,
which works for a pane whose PTY is in the host - plus any job stopped with
Ctrl+Z, which closing the session would end as well (`running_commands`).
Every process group under the shell was the other reading, and it is wrong:
prompt helpers such as `gitstatusd` sit in groups of their own for the life of
the shell, which would never read as idle. The cost is that a job sent to the
background with `&`, or run by a shell with job control off, is not seen.
Windows has no process groups, so there every child of the shell but the
console's own helpers counts, and a resident prompt helper would read as a
command.

The state pass reads them every two seconds, and Quit reads again before it
decides, waiting at most a second and a half: a command started since the
last pass would otherwise be ended. If an agent session or a command is at
work, everything is kept, idle shells too, so the layout comes back whole.

A door that ends the sessions - `stop`, `quit_and_stop`, the restart into an
update where the window holds them - asks when a command would end, as it
asks about a turn in progress, and names the commands. The card that offers
to keep names them too, three by program and subcommand and then a count,
and counts agents without naming them: their names are in Activity, and in
one line with the commands they would be a jumble. Its `Review…` opens the
Running sheet so one command can be stopped and another kept, which neither
answer on the card allows; leaving the sheet asks again. Neither answer there
is drawn in red: `Stop and quit` ends processes, but their conversations come
back, and red on the usual way out would teach that red is routine.

A keep nobody was asked about - `keep`, the default - is said afterwards,
once. The window that closed cannot say it, so it leaves a file beside the
saved session and the next launch shows the line, with `Review…`, and
removes the file. A window only put away says it when it comes back.

The one thing keeping costs in that mode is being told: reading an agent's
state is the window's job, so with no window an agent that needs an answer
waits in silence. The card that offers to keep the sessions says so in that
mode, in the sentence about keeping, because it is the only place the person
is choosing with that in front of them. With `keep` there is no card, and so
nothing says it.

**A session nobody shows is put in front of the person, once.** A session in
the host that the saved layout does not mention - its window was killed
before the layout was written - would otherwise run on unseen, and for an
agent that is spending unseen. A window that finds any when it starts lists
them on a card, each with `Open` (a new tab in the pane the person is in) and
`End`. With no pane open - a window with no project, or a project with no
panes - `Open` makes the session a pane of its own: in the project its shell
was told it belongs to when that one is open, else in the project on screen,
else in a new project at its directory. It used to say "open a project first"
and do nothing, which in an empty window left the card with no answer that
worked. `Not now` ends nothing; the Running sheet lists the sessions until the
next window lists them again, and the card says so. There is
deliberately no timeout that ends such a session: it may be the one turn that
mattered. The card does not take the keyboard, so it is not a focus holder
and the panes keep their keys while it is up.

A row names what runs in the session: the title of its Claude Code session,
read from the transcript its command line names, else the agent, else the
command, else `Shell` - then the folder and the start. It named the folder
alone at first, and five sessions left in one project read as one line five
times, with nothing to tell the agent halfway through a task from the one
nobody needed.

**Deleting a session ends it, shown or not.** A window attaches to an agent
session's host session when the session is first shown, so after a restart a
session that has not been opened yet has no terminal in the window. Deleting
it - or closing its project - ended only what had a terminal, and an unopened
one went on running in the host with no record naming it, until the next
window put it on this card. Such a session is now ended in the host by the id
its record keeps.

The chord's context is `Markdown && !MarkdownSearch`, because the find bar
layers onto the same node and `enter` there belongs to `markdown_find_next`. It
is a *predicate* context rather than a bare word, which is why
`every_default_row_becomes_a_binding` exists: `make_binding` answers an
unparseable predicate with a `warn!` and a `None`, which for a shipped row means
the chord is simply absent with nothing to see.

## A launch with nothing to restore opens no project

**The rule.** When there is no container to restore - a first launch, or a
session in which the person closed every project - the app opens a container
only for a directory a person *named*, and the one way to name it at launch is
to start the app from a terminal standing in it
(`launch_cwd::first_container_cwd`, asked of `stdin` being a terminal). A launch
from Finder, the Dock, a `.desktop` file or the Start menu names no directory,
and gets the no-project state: the rail's "No projects yet" line and the content
area's welcome, whose `Open a folder` dispatches the same `new_workspace` action
as `⇧⌘O` and File → New Project.

**The case that forced it.** Answering "nothing to restore" with a container for
the inherited directory means, from the desktop, the home folder (`/` on macOS,
promoted to `~` by `implicit_launch_cwd`). On a fresh machine the first screen
was a project named after the user's login, reading `no repository`, `not a git
repository` and `not restorable` - three negatives as a first impression - and
the first `claude` run there, made only to log in, raised a queue of permission
prompts naming this app: Desktop, Documents, Downloads, the Photos library,
Music. None of them is the app's own read; macOS attributes what a pane's child
touches to the app that spawned it, and an agent that indexes its working
directory walks all of `~` when that directory *is* `~`. The home folder is not
a project, and making it one handed every agent started there the whole of it.

The comparison is the kind of application this is. A terminal (Terminal, iTerm,
Ghostty) opens a shell in `~` because it has no notion of a project; an
application built around projects (Zed, VS Code, JetBrains) opens to a screen
that asks for one and never invents it. The rail lists projects, an agent runs
in its project's directory and the git facts come from there - this is the
second kind.

**What would re-open it.** Evidence that people launching from the desktop want
a shell before they want a project. The answer then is a shell that is *not* a
project - a surface with no directory claim - rather than bringing back `~` as a
container. On Windows a GUI-subsystem binary has no console on `stdin` even when
started from one, so a terminal launch there also opens no project; that is a
missing convenience, not a wrong project.

## A session works through the sessions it opened

**The rule.** An agent in a pane may open agent sessions (`surface.add_agent`,
`splitlane add`) with nothing switched on, and what it opens is its own: the
record of each carries `opened_by`, the id and name of the session that opened
it. These limits come with that, all checked on the server:

- a session a person opened has at most 24 running under it at a time, at all
  levels together; how deep the levels go is not limited;
- a session reaches down its own branch: it stops, moves and closes what it
  opened and everything under that, never its opener or the sessions beside
  it;
- text is the exception: it may be sent to any agent session, under rules of
  its own ("Sessions message each other", below);
- a caller that is in no pane is not covered by any of this, and is let in by
  the variables the app was launched with, as before.

**Who is calling is read, not asked.** Every pane exports its surface id to the
processes it runs, and a request could repeat it. That would be the caller
describing itself, and any process of the same user can set a variable. What a
process cannot choose is whose child it is. The server takes the pid on the
other end of the connection (`ipc::peer_pid`), reads the process table once,
and walks that pid's ancestors; the pane is the one whose PTY child is among
them (`caller::pane_of`). The walk runs on the connection's thread, because it
blocks and the handlers run on the thread that draws the window.

Two cases are refused rather than guessed at:

- **A process that left its tree.** After a double fork its parent is init,
  and nothing above it names a pane. It is "in no pane", not "in the pane it
  started in": the second reading would let anything that was ever started in
  a pane keep that pane's rights after the pane's agent had finished with it.
- **A pid that changed hands.** The peer can exit after sending, and the
  number can be given to another process before the request is looked at. The
  process's start token is read when it connects and compared against the
  table at request time; a mismatch places the caller nowhere.

**Why it can be on by default.** The capability this replaces was one right:
write into any pane. It had to be switched on by a person, and it had nowhere
safe to be remembered - every place a confirmation could be kept is written
with the same rights as the file that asked for it. So it reset on every
launch, and orchestration, which needed it, did not survive a restart.

Narrowing the right removes the need to remember anything. A session that can
only stop, move and close what it opened gains nothing it did not already have: an agent can
start a second agent by typing its name into its own shell. Doing it through
the app makes the second one a row in the rail, counts it against a limit, and
records where it came from. The harm a forged request could do is the harm the
agent could do anyway, so no confirmation stands in front of it.

**Why the count is shared, and depth is free.** What has to be bounded is an
agent in a loop that opens sessions. Depth was the first bound, one level and
then two, and both were stricter than that failure needs: a session handed a
large piece of work could not split it further, and sessions opened this way
did hit the refusal and fell back to doing everything in one. The count alone
bounds the loop as long as it does not multiply with depth, and it does not: a
session at any level spends from the same 24 as the session a person opened
(`orchestration::sessions_in_tree`). A chain of 24, each waiting on the next,
is possible and unhelpful, and it is still 24. The count went from eight to 24
for the same reason depth went: a tree several levels deep spends places on
the sessions that only hand work on. It stays a number and not a setting,
because the person it protects is the one who did not expect the loop.

The tree is read from the chain of `opened_by` records, not stored: the
records are already what says who opened what, and a second field could
disagree with them. Closing a session in the middle of a tree would break the
chain: what is under it would fall out of the shared count, and its opener
could open as many again, over and over. So a closed session leaves the ids
of those above it with the sessions it opened (`OpenedBy::above`), and the
chain is read through it (`orchestration::opener_records_of`). A session a script opened opens none: those
are bounded by a count of their own across the app, which the sessions under
them would escape.

**An opener reaches the sessions its sessions opened.** The work a session
hands down is part of the work it was handed, so every session above it
answers for that too: it may write into, stop, move and close anything under
it, and give up the pane of one to show its own
(`orchestration::opened_under`). Without that, the person's lead could not
stop or close what its own work started, and a session at depth one that
ended without closing its own would leave sessions nobody but the person
could clean up. The reach goes down only. A session does not reach its
opener, whose plan it serves and does not set, nor the sessions beside it,
which were handed other parts of the same work; a key from one into the
other is an answer given to a question asked in another. A message is not a
key: see "Sessions message each other", below.

**Reading is not limited.** `read`, `search`, `status`, `answer`, `ls` and
`ps` never checked who opened the target: they change nothing in it, and an
agent can read a pane's output by other means anyway. Agents read the skill's
wording on writing as a rule about reading too, and refused to look at a
session they had not opened even when that was the task. The skill now says
so in as many words.

**A session with no pane to go to is opened without one.** The ordinary ladder
ends on "the focused pane, replaced", and the focused pane is as a rule the
caller's own - an agent opening five sessions would push itself and four of
them off the screen. So opening never replaces: a session opened from a pane
goes where its opener's children go (`targeting::place_child`, below), one
opened from outside a pane to an empty pane or a new one where it fits
(`orchestration::place_opened`), and with no such place either goes to the
rail. A session in the rail is not hidden: it has a row, a
status, a place in the attention queue, and the state pass reads it like any
other. It starts its process at once, at the default grid size, because
nothing will ever draw it to trigger the start. Neither arm takes the keyboard
or changes which project is on screen.

**A switch does not land on an opener.** The ordinary ladder's first rung is
"a pane of the same kind", and in a project run by a coordinating session the
agent pane is the coordinator's. So every child the person clicked in the rail
took the coordinator's place: the session running the work went off the screen
the moment its work was looked at, and getting back meant finding it in the
rail. Rungs 1 and 4 now pass over a pane whose session opened sessions that are
still listed (`targeting::climb`): the child goes to an empty pane, to a new
pane beside the opener when one fits, or replaces a pane that is not an opener.
When every pane shows an opener the old answer stands, so a click is never
refused. The hold is not a pin or a setting - it lasts as long as `opened_by`
says the opener has sessions, which is exactly as long as it is coordinating.
Each placement the hold decides is a line in the orchestration journal
(`opener_hold`: `spared`, or `replaced` when there was nowhere else), so how
often a coordinator still leaves the screen is counted, not remembered.

**An opener's children are tabs of one pane, whichever door opened them.**
The hold kept the coordinator on screen and moved the problem next to it: a
coordinator hands out more sessions than there are panes, so its children
took the other panes one replacement at a time, and a laptop has two panes to
share between all of them. So a session another one opened has one rule for
where it goes, `targeting::place_child`: a tab of the pane already showing one
of its siblings; otherwise an empty pane; otherwise a new pane inserted right
after its opener's. Every door asks it - a rail click and the palette
(`place_surface`), `surface.add_agent` and `surface.show` - and one executor
(`put_on_rung`) carries the answer out, so two doors cannot come to put the
same session in two places. What differs is only what happens when the rule
has no place short of replacing a pane, and that difference is older than the
rule: a person's click replaces the pane the ordinary ladder names (which then
shows a child and so becomes the group's pane), and a session's open goes to
the rail, because a session does not take a person's pane. `show` keeps its
last resort, the pane of another session the caller opened.

A click or `show` raises the new tab; `add` puts it behind the one shown,
because a session opening is not a reason to change what a person is reading -
the same reason it never moves the keyboard. Raising a tab in the pane that
holds the keyboard hands the keyboard to the raised tab, since the terminal
that had it is no longer drawn.

This is the one place a pane holds more than one surface, and the reason the
one-surface rule gives for itself - the rail already answers "what is open",
and two inventories disagree - is why it stays narrow. The pane is a children
pane because of what it shows (its selected tab's `opened_by`), not because of
a flag on it: it starts being one when a child lands in it and stops when it
holds a single session again, and nothing has to be cleaned up. Every tab in
it is an agent session with a rail row and a view the cache owns, so dropping
the tabs stops none of them. A child of another opener never joins it; a
grandchild groups under the session that opened it, with no case of its own.
An ordinary session passes over it on rung 1 and replaces it only when the
other choice is an opener: replacing it takes all of its children off the
screen at once. The chips carry the name and status dot and name the opener
in their tooltip; the header's other facts come back when one surface is
left. In the rail a child behind another tab is `behind`, the existing mark
for a surface in a pane but not shown.

**A person who names a pane gets that pane.** A drag onto a pane and `Show in
‹pane›` are not the ladder's to overrule: a menu item that put the session
somewhere other than the pane it names would be a lie. So a child dropped on a
plain pane stays there. What a move never does is break the group
(`agent_slots::plan_move`): moving one child out closes only its tab, and the
group takes nothing back in exchange (what the destination showed is parked
in the rail, as any displaced surface is); a child dropped on a pane showing
a sibling joins it as a tab instead of pushing the sibling out. A child left
in a pane of its own does not split the group either: the next child joins
the pane holding most of its siblings.

**Restore brings a children pane back whole.** The one-surface trim on
restore (`keep_one_surface_per_pane`) passes over a saved pane whose surfaces
are all agent sessions opened by one session (`is_children_group`): every
child still listed comes back, in its order, with the same one selected. A
child whose record is gone drops out when the pane is built.

Each child placed by the rule is a `children_pane` line in the orchestration
journal (`joined`, `beside`, `new_pane` or `reused`), so whether children
still spread over the screen is counted.

**The first prompt waits for the agent, not for the pane.** The launch command
is typed into the pane's shell, so for the first moments the shell is what
reads input. The prompt is written once something speaks for the agent - its
own file, read by the state pass, or a hook frame - and the screen has
settled. If nothing speaks for it within half a minute the prompt is dropped
and a warning is logged: an agent that did not start leaves a shell at the
other end, and text written to a shell is a command. The caller is not told,
because its request was answered when the session was created; what it sees
is a wait for the first turn that does not return a turn. When the opener is a session, the text is preceded by one line,
`[Splitlane] Sent by the agent session "<name>", not typed by a person.` It
is plain text in the receiving agent's own transcript, so the agent, a person
watching the pane and anyone reading the conversation later all learn the same
thing from it. It is not markup: a tag shaped like a vendor's own would be an
intervention in a format this app does not own.

**Writing follows the same line.** `surface.send_text` and
`surface.send_keystroke` let a session type into the sessions it opened, with
nothing switched on (`orchestration::may_write`), and into the ones those
opened. Text sent that way carries the line above; a key carries nothing,
having nowhere to put it. Into any other agent session it sends text and no
keys, under the rules of "Sessions message each other", below.

**A session that is waiting for a person is not typed into by any caller in a
pane.** Not by its opener either, and not when the launch variable is set. The
question on its screen was put to a person, and Esc on a permission ask is the
answer "no". A rule that stopped text and let keys through would leave exactly
that door open.

**The launch variable still opens what it opened.** `SPLITLANE_IPC_SCRIPTING=1`
is set by the person who starts the app and cannot be changed from a pane, and
scripts and flows are written against it. A write it lets through is
unchanged, byte for byte: no line is added, because the line needs a paste and
a shell in the middle of a command does not take one. The one thing that
changed under it is the waiting rule above.

**A session does not write into a pane its agent has left.** When an agent
exits, the shell it was started from is what reads the pane. A task sent
there with a submit was pasted into that shell and entered: its lines ran as
commands. Found by sending to a session after `/exit`. The write is refused
when the agent's shim has reported the exit and the state pass no longer
finds the agent's process (`orchestration::agent_has_left`); either alone is
not enough, since a person who starts the agent again by hand brings the
process back before anything clears the exit. Only a session's write is
refused. A script under the launch variable may be typing a command into
that shell on purpose.

One window stays open and cannot be closed from here: text written while
the agent is on its way out. Measured one second after `/exit` was sent to
Claude Code: no exit had been reported yet, the write was accepted, and the
shell that came back read it. Three seconds after, it was refused. Nothing
on this side says an agent is about to leave. The same holds for an agent
whose shim was killed with it and so reported nothing: the missing process
alone is not taken for an exit, because a session whose agent has not been
found yet, in its first seconds, looks the same.

`surface.send_text` also answers with `rail_status_at_send`, the rail's word
for the target at the moment the text went in. Measured on Claude Code
2.1.289: text sent while a tool runs is taken into the turn in flight, and
text sent while the model is generating becomes a second turn straight after
the first, whose answer is then the only one a later read returns. A caller
that wrote into `running` has to know it did.

**Stopping a turn is a key, and it is confirmed by the agent's own record.**
`surface.interrupt` writes the key that stops a turn of that agent and leaves
the agent running - Esc for Claude Code, and not Ctrl-C, which in some agents
ends the process on a second press. The key is a property of the agent
(`TerminalAgent::interrupt_key`), filled in only from a measurement; an agent
with none is refused with `no_interrupt`. The grounds are those of any key
(`orchestration::may_interrupt`), with one difference: a session never stops
its own turn, whatever the app was launched with, because the call would be
part of the turn it stopped. A session waiting for a person is refused for
the reason a key is: on a permission question, the key that stops a turn is
the answer "no". With no turn running nothing is written, since the same key
on an idle input line means something else to the agent.

The call answers as soon as the key is written. Whether the turn stopped is
read afterwards from the rail by whoever asked (`splitlane interrupt` does
it): the state pass holds the end of a run for three seconds before it
believes it, which is longer than a handler on the thread that draws the
window may take. The run ends with `last_outcome: "interrupted"`, taken from
the record the agent wrote, and that word past the baseline is the
confirmation. Silence is not one: an agent still generating is silent too.

Measured on Claude Code 2.1.292, through this call: a first turn stopped
during generation and a later turn stopped during a tool call were both
confirmed in five to six seconds, the tool's child was gone, the agent
stayed, and text sent afterwards reached the transcript as itself.

**A stop before the first token leaves the prompt behind, and the app
removes it.** Asked the moment the rail first said `running`, the key landed
before the model had answered. Claude Code wrote nothing to the transcript
and put the prompt back on the input line; the next text sent was appended
to it and submitted as one prompt. A caller that redirects a session - stop,
then a new task - would have handed it the old task and the new one glued
together.

The case is told apart in the agent's own file: a prompt with nothing after
it, under a status that says the turn is over (`read_turn_end` in the state
pass, from `TranscriptProbe::unanswered_prompt`). Such a run ends as
`interrupted` like any other stop, for a person's Esc as much as for a
caller's. The line is cleared only when a caller asked for the stop within
the last half minute (`clear_returned_prompt`): a person who pressed Esc
themselves gets their prompt back to edit, which is what the agent meant by
returning it. The key is the agent's own (`TerminalAgent::clear_input_key`),
measured: for Claude Code, Ctrl-U removes one line of a three-line prompt
and Ctrl-C removes all of it. Ctrl-C on an empty line is the first half of
quitting, which is why it is never pressed on a guess. It is written in the
same pass that counts the run, before the count is published, so the text a
waiting caller sends next finds the line empty. Measured end to end on
2.1.292: the stop was reported `interrupted`, and the next text reached the
transcript as itself.

`not_confirmed` is what is left: the key was written and the run did not end
as stopped - it finished by itself a moment earlier, or the time ran out.

**A session arranges the panes of what it opened, and no others.** With more
sessions and four panes, opening and closing are not enough: a session has to
be able to free a pane without ending the work in it, and to bring a session
that has none back onto the screen. `surface.park` does what closing a pane by
hand does - the session leaves the layout and goes on running in the rail.
`surface.show` gives a session a pane: an empty one, then a new one where one
fits, and failing both, the pane of another session **of the same opener**,
the one that has gone longest without focus (`orchestration::pane_to_give_up`).
The opener's own pane and a pane showing anything it did not open are never
candidates, and with no candidate the answer is a refusal. A person's layout
is theirs; a session that could take a pane of theirs to show its own work
would be deciding what they look at. Neither call moves the keyboard.

**Unless the person asks: `park --asked`.** The rule above keeps a session
from deciding what the person looks at. It does not cover the person
deciding it: a person running a conductor asked it to clear the screen of
the other panes, and the conductor could not, because most of them were not
its own - the person had to close each pane by hand, which is the same
action. Parking is the one arranging call that loses nothing: the session
goes on running in the rail and the person can open it again. So
`surface.park` takes `asked`, which says the person asked, and with it a
session in a pane may park any session but itself, a person's included. The
flag cannot prove the request was made; it keeps a session from doing this
by accident, the skill says to pass it only on the person's word and to
quote it, and the journal's `park` line records `asked` and
`opened_by_caller` so a wrong one can be found afterwards. `show` keeps the
rule as it was: putting a session into a pane takes a pane from something,
and choosing what gives way is the person's layout again.

"Longest without focus" needed state that was not there: the app remembered
the focused pane and the one before it, which is an order over two. It now
keeps a count per pane, written where the pair is (`track_pane_focus`).

**Closing is "Delete session", and it is the opener's alone.** The interface
has two actions that could be called closing: closing a pane, which parks the
session, and Delete session, which stops the process and drops the row. For an
opener only the second is worth the name - a session left running without a
pane spends out of sight, which is the thing an opener closes sessions to
prevent. `surface.close` goes through `remove_thread`, the path the menu
takes. The conversation survives in the agent's own history, as it does for
the menu.

**Stopping the session means stopping the agent, and closing the PTY did not
do that.** The teardown signals the process group of the pane's shell. An
interactive shell gives each foreground job a group of its own, so the agent,
whose launch command was typed into that shell, is in a group the signal
never reaches. Measured on macOS: after "Delete session" the shell sat
exiting and the agent and its shim were still running minutes later, with a
turn in flight running to its end unseen. `remove_thread` therefore reads the
groups under the shell while the tree still names them
(`process_tree::JobGroups`), closes the PTY, and signals those groups: SIGTERM,
then SIGKILL half a second later. The read has to come first, because once
the shell is gone its children hang off init and nothing says whose they
were. Closing a project goes the same way for each of its sessions, from the
interface and from `workspace.close` alike; the second used to leave the
sessions in the surface cache, running and listed, with no project. A group
is recognised at signal time by any member it was read with, not by one: the
first signal can end the shim that leads the group while the agent it wrapped
is still there for the second.

What stands in front of it (`orchestration::may_close`), in the order asked:
the caller's own session is never the target; a session in another project is
out of reach; a session the caller did not open is refused - and for one a
person opened there is no flag, variable or later permission that changes
that. Last, a session whose rail word is `running` or `waiting` is closed
only with `stop_turn`: the turn is what would be lost, the same line Quit
draws when agents are working. Before that last one, a session whose row
carries the mark of a finished run nobody has looked at is refused with
`unseen_by_person`, and `stop_turn` does not lift it. The mark is put there
only when the last message was a person's: they typed into a session an
agent opened, the answer came, and the mark is the one thing telling them it
is there. A run the opener started leaves no mark, so the opener closing its
own finished work is never stopped by this. A dialog asking the person to confirm was
considered and refused, because it would make a request wait on a person's
answer, and the server has no call that waits on a person.

`unread` lifts it, and nothing else does. The refusal stopped the case it was
not written for: a person reads the result in the opener's pane, tells the
opener to close the session, and the opener cannot, while it could stop a
turn in flight, which loses more. The app cannot tell that the person asked,
so the caller says it, the journal records each close made that way, and
the agent instructions say to use it only on the person's word. The answer
is not destroyed either way: the agent's own record keeps it.

The refusal is gone, and an opener closes its own session whether or not the
person has read the answer. A week of the orchestration journal showed what
it cost: of 75 sessions opened by other sessions, two were refused with
`unseen_by_person`; one stayed open for fifty hours, the other for five,
until the opener passed `--unread`. Most closes came within a minute of the
last turn. The person's own account matched: often the answer did not need
reading, and the only way to clear the mark was to switch to the session. The
mark protected an answer the agent's record keeps anyway, at the price of
sessions left running out of attention. What it guarded is now the opener's
to carry: the agent instructions ask it to tell the person, in its own reply,
an answer they may not have seen before it closes the session. A session a
person opened is still out of reach, and a turn in flight still takes
`stop_turn`. The journal still records `unseen_by_person` with every close,
so what this changed can be measured. `unread` is accepted and recorded and
lifts nothing, and the word `unseen_by_person` stays reserved: programs were
written against it, and it must not come back meaning something else.

**What a session opened sits under it in the rail.** A session and the
sessions it opened are one piece of work, and rows scattered through a
project by age and by pin do not read as one. So they follow their opener,
first opened first (`agents_sidebar::under_their_openers`) - the one place
the rail is not newest-first, because it is a list of what was handed out. A
pin on the opener takes them with it; a pin on one of them does not lift it
out. The pane of each says `opened by ‹name›` in its header, with the
opener's name as it is now. Only one level is gathered: a session at depth two,
whose opener is itself under a row, keeps a place of its own by age, since a
row moved under a row that is itself being moved would be drawn nowhere
(`agents_sidebar::Openers`). Its header still names its opener.

**What joins them is a bracket, not an indent and not a word.** The rows
stay at the depth of every session, and in the indent each already has runs
a one-pixel rule in the role of a group's rule (`agents_sidebar::bracket_mark`):
down from the opener, a tick at each session it opened, a corner at the
last. An indent was the first thing tried on paper and costs a dozen pixels
of every name at the narrowest rail, on up to nine rows at once; `from plan`
on each row stands exactly where the state word is. The bracket takes no
width at all. It is told from a group's rule, which is two pixels and runs
through project rows, by its ticks.

The opener's row carries a count of what it opened, and the count folds
them: a target of its own, because the row itself opens the opener in a
pane like any session row. Folding is the person's and is remembered for
that opener while the app runs; nothing folds by itself, and going to a
folded session - from `Activity`, a notification, the palette - opens the
fold (`select_thread`). Folded, the opener says for the rows it is not
drawing what a folded project says for its own, the two highest words of
`failed`, `waiting`, `running` and unread `finished`, where its agent's name
was. It counts only what it opened: its own state is on its own dot, and a
session it merely drives keeps its own row. Under the pointer the count
says `Opened 3 sessions · drives api`, the one place that lists both.

When the opener is closed its last name is written into the records of what
it opened, since from then on that is the only place it exists. Their
headers say `opened by ‹name› · closed`, and in the rail a caption with the
same words stands where the opener was, with the bracket's top, for as long
as one of them is left (`agents_sidebar::bracketed_rows`). They were first
left in their own places, scattered by age like ordinary sessions - at the
very moment a person coming back to the machine most needs to be told they
did not open them. An opener that is still there but is a shell, and so
sits in the other group of rows, is not closed: its sessions stay where
they are and are not marked.

**What it does not claim.** A process of the same user that runs code inside a
pane is, as far as the process table can tell, that pane - and it is: that is
what the agent in the pane does. The rule places a call; it does not vouch for
what the caller was told to do.

**What would re-open it.** A platform where the peer's pid cannot be read
leaves every caller "in no pane", which is the launch-variable path and no
worse than before. The Windows call (`GetNamedPipeClientProcessId`) compiles
and has not been run against a live pipe.

## There is no switch that lets an agent write into any pane

**The rule.** Free access - a switch in Settings -> Agents, backed by the key
`ai_unrestricted` in `splitlane.json` - is gone. Nothing replaces it as a
setting. An agent in a pane types keys into the sessions it opened, by default
("A session works through the sessions it opened", above); into a session a
person opened, only after the person was asked and said yes ("A session a
person opened is driven only with their leave", below). Text to an agent
session is let through more widely ("Sessions message each other", below), and
never into a shell, which is what this switch opened. A
person's own script outside a pane is let in by the variables the app is
launched with, as it always was.

**What the switch was, and what it protected.** One right: any caller on the
socket may type into any pane without the launch variable. It could not be
granted by the file alone, because the file is reloaded while the app runs
and an agent allowed to edit files could write `"ai_unrestricted": true` and
then type into every other pane. So the key was a request, the grant was a
switch a person turned on, and the grant lived only in the running process -
every place it could have been saved is written with the same rights as the
file that asked.

**Why it was removed rather than fixed.** That last property is what made it
unusable for the thing it was for. A grant that resets on every launch means
orchestration stops working after a restart until someone remembers a switch,
and remembering it safely needs a store an agent of the same user cannot
write, which Linux and Windows do not have. The way out was not a better
store but a narrower right: once the server can tell which pane a call comes
from, "a session reaches what it opened" needs no grant at all, because it
gives an agent nothing it could not already do by starting a second agent in
its own shell. With that in place the wide right had no user left.

**What a file that still has the key does.** Nothing. The key is not read,
and a file containing it loads as before; unknown keys are ignored.

**What would re-open it.** A need for agents to write into sessions a person
opened. The answer to that is not a switch set ahead of time but a question
put to the person at the moment it matters, for that one session - the next
section.

## Sessions message each other

**The rule.** An agent in a pane may send text to any agent session, in any
open project, whoever opened it, and no person is asked
(`WriteLeave::Peer`). A pane with only a shell in it has no such right: what
runs there, a build script or a server, was given no task.
`session_messages: false` turns messages off, and what is left is the older
arrangement: down its own branch freely, into a person's session with their
leave, nowhere else.

**What it replaced, and what it costs.** The person used to be asked once for
each pair. The question protected them from one thing in particular: an agent
misled by text it read passing that on, as a task, to a session that may do
more than it can. Nothing here prevents that now. It was accepted because
sessions working on one thing need to ask each other, and a question put in
front of every pair was answered yes without reading or stopped the work until
somebody came. The setting says so where it is turned off, and the changelog
where it was turned on.

**What still stands in the way**, because each would do harm that is not a
matter of trust between agents:

- *A session waiting for a person takes nothing.* The text would end in an
  Enter, and an Enter on a permission question is an answer to it. The Enter
  follows the text by a moment, so the rail is asked again right before it is
  pressed (`takes_the_enter`); if a question has come up, the text stays on
  the input line and is not sent.
- *Nor does one whose questions cannot be seen* (`RailSource::sees_questions`).
  The rule above is only as good as the rail's `waiting`. The agents' own
  files say it for Claude Code and Codex, and hooks for Claude Code, CodeBuddy
  and OpenCode; other hooks report turns and tools only, and an agent stopped
  at a question reads as running. For those the person is asked, as before.
  Codex's `waiting` is inferred from a call left unanswered and comes seconds
  late, so a message can still land in that gap; the same has always held for
  an opener writing into its own session.
- *A line the person has typed and not sent* is not added to and not sent,
  also when they began typing between the text and its Enter.
- *A shell is not a session*, and neither is one its agent has left: text
  there is a command.
- *A no is a no.* A person who declined a pair is not overruled by the
  setting for as long as the app remembers it.

**The switch is a preference, not a barrier.** It lives in `splitlane.json`,
which an agent allowed to edit the person's files can edit too. The off
position keeps agents that follow their instructions, or were misled in
passing, from writing across; it does not hold one that sets out to turn it
back on.

**Text and not keys.** A key can stop a turn or answer a question, and there
is no line to say who pressed it. So an Enter with no text is refused as a
key, and control characters are taken out of a message. `key` and `interrupt` go by the opener's
branch and the person's leave, and so do closing and moving.

**A message does not make its sender the opener.** Text from an opener or a
driver marks the turn as theirs to hear about, and the person is not told
when it ends (`note_opener_wrote`). The sender of a message is not told, so
marking its turn would mean nobody is. The end of the turn goes to whoever
would have heard of it anyway.

## A session a person opened is driven only with their leave

**The rule.** This is what holds for keys and for stopping a turn, and for
text too where a message is not let through (above). When a session writes
into an agent session a person opened, in its own project, nothing is written
and the person is asked: may this session
send messages to that one. The answer is for the pair and lasts until the app
is quit. With a yes the session writes into it as it does into one it opened -
text, keys and the key that stops a turn - and the text carries the same line
saying an agent sent it. It never closes it and never moves it: those stay
with what a session opened itself. With a no it is refused
(`person_declined`) and the person is not asked again.

A shell is never asked about, because text written to a shell is a command. A
session that was itself opened by a session asks for nothing: it was given a
task, not a plan. A session waiting for a person is refused as before, leave
or no leave, and nobody is asked about it while it waits.

**The call does not wait for the answer.** A person can take any time to
give one, the server has no call that waits on a person, and the session
that asked has a turn of its own to get on with. The write comes back at once
with its own code - JSON-RPC `-32005`, reason `asked_person`, exit 9 - which
is neither done nor refused. `surface.status` answers `drive` for the caller
and the target (`asked`, `allowed`, `declined`), and `splitlane wait --until
allowed` waits on that word. A pair nobody would be asked about answers
`not_offered`, and the wait ends on it at once: with one empty value for
both "not asked yet" and "never will be", a caller that waited on a shell
or on a session in another project sat out its whole timeout to learn
nothing. A write repeated while the question stands asks
nothing new.

**The question is an ordinary wait, on the session that asked.** While it
stands that session's row says `waiting`, with what it wants as the message,
so it is in the rail, the attention queue and `Activity` like any session
that needs a person. It is answered where every wait is answered, in the
waiting session's own pane: a strip between the header and the terminal,
`Allow` and `Don't allow`, one row for each session asked about and no
button that answers them all - the point of asking per pair is that nobody
says yes without looking. It is not in the target's pane, which may not be on
screen and is not the one waiting.

The agent's own state knows nothing of the question; it goes on saying
working or idle. So the state pass takes the reading as a wait for as long
as a question stands (`apply_agent_states`), rather than writing the word
over the status afterwards: a word rewritten after the fact is read back on
the next pass as a run that started and ended, and was announced as one.
For a session only a hook speaks for, the word is put when the question is
and what it replaced is put back with the answer.

**A person can hand a session over without being asked, and take it back.**
The row's menu offers `Let ‹name› drive` for each session that could ask -
the agent sessions of the same project that a person opened - and, for a
session that is driven, `Stop ‹name› driving`. Handing over is the same as
answering yes, and it is the one thing that lifts an earlier no: the person
can change their mind, the agent cannot change it for them by asking again.
Taking back is not a no. The pair is forgotten, the session's turn is not
stopped, and the other session may ask again. A session is driven by one at
a time. There is no dragging a row onto another to do this: a drop already
means "show it in that pane", and a third meaning told apart only by where
the pointer was let go would hand a session to an agent by a slip of the
hand.

A driven session stays where it is in the rail. It says `by ‹name›` where
its agent's name was and `driven by ‹name›` in its pane's header, so a
person looking at it can tell that what is typed there may not be theirs.
`surface.list` and `surface.status` carry the same fact as `driven_by`.

The name in the header is the way to that session. Pressed, it offers
`Show ‹name›` and `Stop ‹name› driving`; in `opened by ‹name›` it shows the
opener at once, there being nothing else to do about one, and after the
opener is closed it is plain text. The palette lists `Stop ‹name› driving
‹session›` for each driven session, with both names because the row it is
about is not in sight there - and only for a query that begins like the
command, with `stop` or `driving`. Matching the label the way a session is
matched would offer it to somebody typing `api` to go to `api`, as the
first row whenever `api` is not in a pane, and Enter would take the session
back.

In `Activity` the asking session's row says `‹project› · asks for ‹name›`
where the branch would be, and the row of a session another opened says
`‹project› · opened by ‹name›`. A notification that an opened session is
waiting or has failed ends with `Opened by ‹name› in ‹project›.`, and the
first one about a waiting session adds `‹name› can't answer for you.`,
once per opener while the app runs: it explains why the person is being
told, and does not need saying for each of many sessions. It counts as
said only when the notification was shown - one held back because the
session was on screen has told nobody anything. A session in a
private group says none of this, as it says nothing else.

**Nothing is printed into the asking session.** The designs show a line in
its terminal saying what the person answered. With no call in flight that
would be the app typing into an agent's session on its own, so it is not
done: the session learns the answer from the wait, or from its next write.

**Why it is kept in memory only.** The same reason the switch was removed:
every place an answer could be saved is written with the rights of the agent
that would benefit. A pair goes when either session is closed - a closed
session drives nothing - and all of them go when the app is quit.

**With the launch variable set, nobody is asked.** `SPLITLANE_IPC_SCRIPTING=1`
is the person's own choice at launch and opens what it always opened, so a
write it lets through neither asks nor is stopped by an earlier no.

**What it does not claim.** The word a refusal is made from is the rail's, and
the rail is sampled: a session that began waiting for a person within the
last two seconds can still be written into. That is true of every write this
app lets through and is not new here.

## An opener is told when its session's turn ends

The end of a run its opener started is not announced to a person: the opener
reads that result. That left a gap the first real work through other sessions
fell into at once. A lead opened a session, handed it a task and ended its own
turn; the session finished; nothing happened until the person told the lead.
An opener blocked in `splitlane wait` hears, and the skill tells every lead to
start one, but a rule kept only in a skill's text is kept only by an agent
that follows it, and an agent whose harness does not call it back when a
background command ends cannot follow it at all.

So the app says it: one line, written into the opener and submitted, naming
the session and the command that reads its answer. Neither of the two
products this was compared with wakes an idle lead. One writes nothing into
the lead's pane; the other leaves a note in the lead's history without
starting a turn.

**It is submitted, not left on the input line.** A line that waits for a
person to press Enter is the same gap with one keypress less.

**It goes in only where Enter would start a clean turn.** The opener's agent
is under the pane, the rail says `idle`, its interface shows the text cursor,
and nothing has been typed there from the keyboard since Enter was last
pressed. Anything else holds the line, and every state pass looks again. The
keyboard test errs toward holding: text a person typed and deleted still
counts, until they press Enter or Ctrl-C. Submitting the app's line on top of
half a sentence of theirs is the failure this must not have; a line that
arrives late is only late.

**Never into a shell.** An opener whose agent has exited and is not back
under the pane is dropped from the book. A shell would run the line as a
command.

**Held back when the opener is already waiting.** A `splitlane wait` on that
session ends on the same event, and a harness that calls its agent back would
then start two turns for one. The server cannot see who is waiting, only that
some subscriber asked for this surface's rail events by id, and that is the
test: a script of the person's own waiting on the session holds the line
back too. A subscriber that takes every surface's events is a dashboard and
does not count. The wait's polling fallback, used where the stream cannot be
opened, is not seen at all, and there the opener is told twice.

**Held back when the opener has looked for itself.** A line can be held while
the opener is still in its turn, and in that turn the opener may start its
wait a moment late, or read the answer outright. Both begin by reading the
session's status, so from the moment an opener reads the status of a session
it is owed a line about, the line is held back. Found in review: a quick
session ends before its opener's wait starts, the wait returns at once, and
the line would arrive afterwards as a turn about something already read.

**A line held back is dropped when the opener is seen at work, and written
after a minute if it never is.** Both rules above used to strike the line
out, on the reasoning that the opener had heard. The case that showed
otherwise: a lead started its wait inside a shell loop of its own that
checked the session's status after each wait and went round again unless the
check passed. The wait returned on time. The check could never pass (the
loop split a string into words in a shell that does not), so the background
command went on for an hour, the harness had nothing to call the lead back
with, and the lead sat idle beside a finished session. The wait had been
watching when the turn ended and the loop read the status afterwards, so
both rules said the lead knew. The skill forbids such loops in so many
words; that did not stop one being written. What an opener has heard cannot
be read from what its commands asked. What can be read is whether it then
did anything: a harness calls its agent back within seconds, so an opener
still idle a minute later was not woken. The clock starts at the first
reason for holding and is not restarted by later questions, or a script
asking every half minute would hold the line for ever. While something is
still waiting on the session by id the line stays held however long: a wait
that outlasts the turn, waiting out the session's background command, is
still the opener's way to hear, and the minute is counted from the last
moment such a wait was seen.

"At work" is read two ways, because the rail is sampled: the opener is
working now, or one more of its turns has ended than had when the line was
held.

An opener that was already in a turn when the line was held is read
differently, because that turn proves nothing: it was under way before there
was anything to hear. This used to count as having heard, and a session that
answers in a few seconds showed it does not. It ends its turn while the lead
is still in the turn that opened it, so a lead whose wait sat inside a script
was never told, on the first try. Such a line is kept until that turn ends,
and then one of three things is true. The lead begins another turn: it was
called back, the line is dropped. The lead has no background command left,
or read the session's answer after the line was held: its wait ended inside
the turn, where the agent reads it, and the line is dropped. The lead sits
idle with a background command of its own still running: that is the script
around the wait, and after a minute the line is written. Still not covered:
a lead whose script also reads the answer, and an agent whose background
commands the app cannot count; both are left untold as before. Asking for
the session's status is not taken as reading its answer, because a wait
asks it again and again, from inside a script as much as from a turn. The
cost on the other side is a lead that heard inside its turn, did not read
the answer, and has some other background command running: it gets one line
about a turn it knows of.

**Lines to one opener are five seconds apart.** The rail is sampled, and for
a moment after a line is submitted the opener still reads `idle`.

**One line for several sessions.** What is owed to one opener is written
together, and a session that is working again by then is left out: whoever
gave it the next task knows.

**It can be turned off** (`tell_opener`), and is on without being asked for.

**A turn the session took up by itself is the opener's too**, even when a
person spoke to it last. A session waiting on its own long command ends its
turn and starts another when the command finishes. A person's question in
between used to make every later end the person's, and a lead missed two
stops that way, ten hours and half an hour each. Which end counts and why is
in `agent-state-and-the-rail.md`, "News of a finished run belongs to whoever
sent the last message".

**The line says what the lead could not otherwise tell.** After a turn
nobody gave it, a lead reads the answer without knowing that it did not start
the turn, or that the session still has a command of its own running and
will take up another. Both are stated beside the surface id: `taken up by
itself` and `a command of its own still running`. The lead that missed those
stops asked for exactly these two facts. They are short notes, not a field:
the line is read by an agent, and one sentence carries them.

**Turns a session takes up by itself are told once, when it settles.** The
line for such turns woke the lead for every one of them. The orchestration
journal of one stretch of real use had 1,359 turn ends of sessions opened by
another session for 361 tasks, 95 of them for a single task; of the lines
written into leads, 135 in 148 said `taken up by itself` and 86 `a command of
its own still running`. A session waiting on its own long command ends a turn
each time the command wakes it, and each line started a turn of the lead's
about work that was not done yet. The rule now, in order:

1. The end of work the opener gave (the turn did not begin by itself) is
   told as before, at its first end, whatever the session still has running.
2. A turn taken up by itself that ends while something is waiting on the
   session by id is not written at all. That wait is a `wait --settled`
   waiting out the session's command, or one started after the turn began,
   and it returns on this end or a later one.
3. Otherwise ends not yet told about one session are one line. A line made
   only of turns taken up by itself is kept back while the session is at
   work again or idle with a command of its own still running, and written
   when it has neither (it settled), or after ten minutes with no further
   end (`SELF_TURN_QUIET`), for a session beside a command that never ends.
   The line then gives the count: `3 turns taken up by itself`, or `then 1
   turn taken up by itself` after the end of the opener's own task that had
   not been told yet.

What this gives up: a session that stops with a decision for the lead while a
command of its own is still running reaches the lead ten minutes late. Its
question to a person is not affected, because a wait is not an ended turn.

What it does not cover: a session that ends its turn by asking a person
something is `waiting`, not ended, and the opener is not told; the person is.
An opener that is itself a Codex session takes the line like any other, but
whether it can then reach the app from its sandbox is a separate matter.
Windows writes the line as a paste, as it does every text one session sends
another, and was not run.

## A terminal's size is checked against the PTY, not only sent

The terminal element works out columns and rows from its bounds on every
frame and sends them to the PTY when they differ from the last pair it sent.
That made the last pair sent the only record of the PTY's size, and nothing
compared it with what the PTY held.

**The case.** A pane opened by another session had its PTY at 55 rows by 1
column while the pane was half a full-screen window wide and the pane beside
it was correct. The agent in it redrew its whole interface one character per
line. It happened each time a prompt was submitted in that session, within a
fifth of a second, and went away when the turn ended. Moving the divider
between the panes in the middle of a turn repaired it for the rest of that
turn, so the layout was computing the right width all along and the size
last sent was the right one: the one column did not come through the element.
What set it is not established. A release build logs nowhere, so nothing on
disk could say. A session opened the same way in another project did not
show it.

Three things follow, and none of them claims to be the cause.

**Bounds too small for one cell are not sent.** When the element's bounds
leave no room for a single cell in either direction, it keeps the size the
terminal already has, and a terminal that has no size yet is told nothing
until a layout has room. Such bounds are a layout passing through. A pane a
person can use is never that small, and one column sent to a full-screen
program is kept in its scrollback for good.

**The size sent is compared with the size held.** Every two seconds, on a
frame, the view reads the PTY's size from the kernel and, when two readings
in a row differ from the size sent, sends it again. Two readings, because the
PTY's own thread applies a size a moment after it is sent. Sending a size the
PTY already has changes nothing for the program in it. This runs on macOS
only: it is the one platform where the app keeps the PTY's master to ask.
Linux and Windows have the first rule and the record below.

**Every size is written down.** `terminal-resize.log` in the app's data
directory gets one line per size sent, with the element's bounds, the
window's size and whether the window was active; one line when bounds
collapse; and one each time the kernel's size is found apart, however many
times it then has to be sent again. It is set aside as
`terminal-resize.log.old` at 256 KB. The next occurrence says which of the
two happened.

## A program outside a pane opens sessions, and holds them by a key

**The rule.** A script, a scheduled job or any other program of the person's
opens an agent session with `splitlane add`, with nothing set where the app
was launched. The session opens in the project the program's directory is in.
The program is given a key for it, and whoever presents the key may write to
that session, stop its turn and close it. Nothing else changes for a caller
outside a pane: into any other session it writes only with the launch
variable, as before.

**Why it stopped needing a switch.** The launch variables were the only way
in for a caller outside a pane, and an app started from the Dock cannot be
given one. So the case the CLI is most obviously for - a job that starts an
agent while nobody is at the keyboard - did not work for anyone who had not
learned to launch the app from a shell. And it protected nothing: a program
of the same user can start the same agent in a process of its own. What the
app adds is that the session is somewhere a person will see it.

**Why a key and not who the caller is.** A caller in a pane is known by
ancestry, which it cannot choose. A program outside one has no pane, and a
scheduled job is a different process every time it runs, often gone before
the agent finishes. Nothing about the process lasts long enough to be an
identity. The key lasts: it is the session's, the program keeps it between
runs, and it is saved with the session so that it still works after a
restart. It guards nothing from a process that can read the session file,
which could do as much without it; what it does is keep one program's
sessions apart from another's and from the person's.

A caller in a pane is that pane whatever it presents. A key never widens what
a pane may do.

**The project is the directory's, not the one on screen.** A call from
outside a pane used to land in whichever project was showing. For a job that
runs at night that is whatever the person left open, so the session opens in
the project the caller's directory is in, and a directory in none is refused.
With the launch variable a call from no project still gets the one on screen:
that is what such callers were written against.

**Eight at a time, across the app.** Any program can open one without being
seen to, and each spends the person's tokens. Programs cannot be told apart,
so the count is not per program. A session opened this way opens none of its
own, or the count would bound nothing. The launch variable is the person's
own switch and is not counted.

**The row says where it came from.** `by` and the name the program gave, or
`by script`. The name is the program's own word and only a caption. The end
of its turn is told to the person like any session they started: nobody else
is waiting for it in the app.

**Its own session is its to close, unseen or not.** A program that opens a
session, reads the answer and closes it has taken the answer where the
person asked for it to go. This was the exception while a session an agent
opened was held over an answer a person had not looked at; that hold is
gone too (see the close rules above), so the two now agree.

**After a restart the key is what selects the session.** A session that was
in the rail without a pane comes back as a row and nothing else: no terminal,
so no surface a call could name. That stays - what was not on screen costs
nothing until somebody selects it - and a program presenting the session's
key is somebody selecting it. The session gets its terminal then, and not its
agent: closing it or reading its last answer should not start one.

Writing to it does start one, and the write is not made at once. A session
started again on an old conversation is, for its first moments, a shell with
a launch command being typed into it; text written then was lost, and
submitted it ran as a command. So the text is kept the way a new session's
first prompt is, and written when the agent takes text. The sign for that is
not the one a new session uses: a new session's own file does not exist until
its agent has written it, while a resumed one has the file from before and it
is read while the shell is still starting. For a resumed session the file
counts only with the agent's process found, and for an agent whose cursor
says when it takes text the cursor is waited for instead. This holds for any
caller's write into a session that had not been started, not only a
keyholder's.

While such a text is waiting, another write to the session is refused: the
agent is no readier for the second than for the first, and the second is the
one that would reach the shell. What is not covered: a session a person has
just shown after a restart, written to in the seconds before its agent is up.
Nothing is queued there, and the write goes where it always went.

**It can be turned off** (`script_sessions`), and is on without being asked
for. Off, a caller outside a pane has the launch variables and nothing else.

**Not offered.** Writing into a session a person opened. Inside the app an
agent asks, in a strip under its own pane's header; a program has no pane to
ask from, so it is refused.

**What it does not do.** The app has to be running. A job that fires while
it is closed opens nothing.

## Codex reaches the app only when a person turns that on

Codex runs every command of a turn in a sandbox that refuses a connection to a
Unix socket, so `splitlane` run by Codex cannot reach the app and a Codex
session cannot open or read another one. Codex offers one way to allow a
socket: a permissions profile with the network enabled and the socket listed
under it. Measured with live turns on Codex 0.158: the list alone opens
nothing, and with the network enabled the commands of a turn reach the whole
internet, with or without a list of allowed domains.

**So allowing the socket costs the network, and that decides the default.**
Every other switch in the app starts on, because a feature that needs enabling
is one most people never meet. This one starts off, because on by default it
would open the internet to Codex's commands for everyone who has Codex,
unasked. The profile also extends Codex's workspace profile and becomes its
default, so a project Codex was not told to trust goes from read-only to
writable inside its folder.

**The cost is read before the write, not found out after.** The switch opens a
card that says it in three short paragraphs: the network, the writes, and what
is added to which file and how it is taken out. The card takes no keyboard
answer, so a held `enter` cannot agree to it. The setting is recorded only
after the profile is in Codex's config, so the switch never shows an access
Codex does not have, and what the press came to is written under the switch
and stays there.

**A config with its own choice is left alone.** `default_permissions` naming
another profile, or the older `sandbox_mode`, is something the person set.
Replacing it would change what Codex may do in ways they did not ask for, so
the switch stays off and says which key is in the way.

**The refusal names its cause.** A sandboxed `splitlane` used to end with "is
Splitlane running?", and an agent reading that went to check a process that
was up all along. Under Codex's sandbox a permission error on the socket now
says the sandbox refused it, that retrying will not help, and which switch
allows it.

macOS only: Codex allows a socket by name on that platform alone, so the
switch is not drawn elsewhere. What Codex's sandbox does to the socket on
Linux and Windows has not been measured.

## A command Codex ran is placed by its session, once its ancestry says Codex

A caller is placed in a pane by ancestry: the server reads the pid on the
other end of the connection and walks up to the pane's shell. A variable would
be the caller's own word, and any process of the same user can set one.

Codex broke the ancestry. It runs a turn's commands in a background server
whose parent is not the pane (measured on CLI 0.158 with server 0.162.1), so
the walk from `splitlane` run by Codex reaches no pane, and the call was
refused as one from outside. The variables the command sees are no help
either: the server keeps the environment of whichever pane first started it,
so its surface id is some other pane's, often a closed one.

What Codex does give each command is `CODEX_THREAD_ID`, the session the turn
belongs to, and the rail knows which pane shows which session. So the CLI
sends that id with every request, and the server uses it under two conditions
that keep the old rule's point:

- **The ancestry has to contain Codex's own program.** That part is still read
  off the process table and is not the caller's to choose. A script that sets
  the variable and is not run by Codex is placed nowhere, as before.
- **The id only picks the pane.** It selects among live Codex surfaces by the
  session each one is bound to. It grants nothing a pane's own caller did not
  already have.

What this gives up: Codex's program is recognised by its file name, so a
program of the same user named `codex` passes the first condition, and one
Codex session could name another's id. Both are a process of the person's own
choosing acting as an agent pane - which can open sessions and write to the
ones it opened, and cannot write into a session a person opened. The
alternative was no Codex lead at all.

Matching the pid Codex's server records in its own home was considered for
the first condition and refused: it is stricter, and it ties the rule to a
file whose place and shape the vendor was changing in the same week. A rule
that stops working on the vendor's next release, for a gain against a process
that can already write that file, is the worse trade.

A session shown by two panes places the caller in neither, and each refusal
on this path is logged: to the caller they all read as "not in a pane".

It depends on the surface having its session, which under the server comes
from the rollout and not from a hook
(`docs/internals/agent-state-and-the-rail.md`). A Codex pane that has not run
a turn yet has no session and is still placed nowhere; by the time Codex runs
a command it has.

## The phone lists what the rail lists

**The phone's list is the rail's list: its groups, its projects, its session
names and its sessions, in its order.** It used to be `fleet.list` - the
running agents, each named after its pane (`claude@splitlane-b857a2`), under
its project. Set beside the rail it differed in three ways at once: no groups,
other names for the same sessions (a session the person renamed most of all),
and fewer sessions, because a session whose agent is not running has no row in
`fleet.list`. Reported from live use: matching the two lists by eye was work,
and the missing session read as lost. A second list with its own rules is a
second thing to learn, so the phone reads the rail's (`rail.list`) and draws
it, a session at rest dimmed and with nothing to open.

- **Folding is each screen's own.** The rail's folds do not reach the phone:
  a project folded on the desktop to get it out of the way there is not
  thereby one the person wants hidden on the phone, and hiding it would be
  the missing-session problem again. The phone folds projects of its own, by
  hand, and remembers that in its own storage; untouched, a project is open
  while something in it is active and folded otherwise. A folded project
  says what is under it in the rail's folded-project words - `1 failed`,
  `2 waiting`, `1 running`, `1 finished` - or how many sessions it holds.
- **Triage comes first, the hierarchy second.** The list was the rail's,
  and with fifteen projects the one thing a phone is opened for - who needs
  me, who is still working - meant scrolling past all of them. So the screen
  opens with **Needs you**: every session waiting for an answer or failed,
  across projects, in the rail's order, with the question. Those sessions
  also stay in their projects, so a project never looks short of a session.
  Below it, **Active** (the default) lists only projects with something
  active, and in them only the active sessions and the openers they sit
  under; **All** is the whole rail. *Active* is working, waiting, failed, or
  finished while nobody looked - the rail's unread `finished`
  (`finished_unseen` in `rail.list`), because a turn that ended is the state
  of nearly every session that ever ran, and counting it would make Active
  the whole list again.
- **The session card walks the same list.** Its foot names the next session
  that needs the person and goes there, so answering three of them does not
  mean three trips back to the list.
- **Limits sit over the list and never disappear.** The rail's footer comes
  to the phone as data (`limits.list`): every current window, the one the
  footer shows, and the two thresholds, so the phone colours and words the
  meter as the footer does without its own copy of the rules. When there is
  nothing to show, the line says why - the window is closed, or Splitlane on
  the computer predates the method - because an absent line reads as "no
  limits".
- **What an opener opened is drawn under it.** The rail brackets the
  sessions a session opened under that session, and the phone indents them
  under it and says how many it opened; the sessions of an opener that was
  closed sit under a line naming it, as the rail's caption does. Without
  this the phone listed an orchestrator and its workers as neighbours, and
  which session was working for which was the one thing the rail said that
  the phone did not.
- **Agent sessions, and shells at work.** The phone is for following agents
  and answering them, so a shell at its prompt is not listed. A shell with a
  command running in it - a build, a server - is, after the project's
  sessions, with how long it has run, and an idle session whose agent left a
  command going says so: both are work under way, which the rail's `Active
  only` filter keeps, and a phone that did not show them answered "is
  anything still running?" wrongly. They count as active. A shell row opens
  nothing: the phone writes into agents only.
- **A running agent with no row in the rail's list is not dropped.** An agent
  started by hand in a pane the rail lists as no session is added under its
  project, after the rail's sessions, under its pane's name.
- **State comes from `fleet.list`, never from the rail's list.** `rail.list`
  says which sessions exist and what they are called; whether one is working,
  waiting or finished is `fleet.list`'s word, joined by surface id, so the
  phone has one vocabulary for state.
- **A private group's names are shown.** `Keep names private` keeps names out
  of what comes to the person - Activity and notifications. The phone's list
  is a place the person goes to look, as the open rail is, so it names the
  sessions; `private` travels with the group for a phone notification to keep
  the rule when there is one.
- **With the window closed there is no rail.** The session host has no groups
  or titles, so the phone falls back on the running agents by project.

## A phone starts a session as the person does

**A paired phone may start an agent session, and the session is the one the
launcher would have started.** The phone could watch, answer and interrupt,
and asked whether starting one was left out on purpose, the answer was that
it was where the first step stopped. The person holding the phone is the
person at the computer: pairing, with its code typed on this computer, is
their consent. So the session gets its own branch and worktree where the
project gives sessions one, has no opener above it, and is not counted
among the sessions programs outside a pane opened - a session from a phone
put in the project folder beside the person's own work would be the one
place it behaved unlike theirs.

- **The same right as replying.** Opening a session is a write of the same
  class as writing into one: an agent already open can do whatever a new
  one would. A second switch would, by the rule that a feature works without
  a step to turn it on, be on by default and protect nothing. `Can reply`
  covers it, and its caption says so.
- **Bounded, because a phone can be lost unlocked.** Each session spends the
  person's tokens and leaves a branch behind. At most four sessions started
  from phones run at once; one phone starts one at most every 15 seconds and
  twelve an hour, so closing one and starting the next does not get round
  the ceiling. The first message is at most 8 KiB: nobody types more on a
  phone, and it is what the session spends first.
- **Announced, and answerable at once.** Every start puts up a toast that
  stays for about a minute, naming the phone, the agent and the project, with
  a way to the phone settings where the phone is removed. That is the moment
  a person learns of a start that was not theirs. Asking the computer to
  confirm each start was rejected: the phone is for when nobody is at the
  computer, and a start waiting for someone there would never happen.
- **The row says where it came from until it is seen.** In place of the
  agent's name the rail reads `from <phone>` until the session has been on
  screen at the computer, as a session a program opened reads `by <script>`;
  the row's hover card says it for as long as the session lasts.
- **It starts in the rail, not on screen.** The launcher puts the session it
  starts in front of the person who asked for it; here the person who asked
  is elsewhere, and whoever is at the computer is doing something else.
- **The project by its id, the window required.** The phone names the
  project by the id `rail.list` gives it, because an index moves when
  projects are reordered and two projects may share a title. A session is a
  row, a branch and a record the window keeps, so with the window closed the
  phone is told to open Splitlane. A branch that cannot be made does not stop
  the session: it starts in the project folder and the toast says why,
  because nobody may be there to choose.
- **Every start is journalled** with the phone, the project and the agent,
  and never the message, as every write from a phone is.


## The bridge gives up a relay connection that does not answer

**The phone bridge pings the relay when its connection has been quiet for
30 seconds, and joins the room again when 20 seconds pass with nothing
coming back.** Reported from live use: after five days and the computer
sleeping and waking, the phone no longer reached the computer, while the
bridge's connection to the relay still showed as established. A restart
fixed it.

- **A write proves nothing.** The bridge used to ping without looking for
  the answer, so a dead connection was noticed only when a write failed. A
  write hands bytes to the kernel; after a sleep or a network change the far
  end of a TCP connection can be gone while this end still shows it
  established, and writes keep succeeding until the kernel gives up retrying,
  or never fail if something on the way keeps acknowledging them. The phone's
  frames meanwhile go to a socket nobody reads, and the relay tells the phone
  nothing: it forwards to whatever machine socket the room holds.
- **The pong is the relay's answer, and costs nothing.** The relay is a
  Durable Object that holds its sockets with the hibernation API. Cloudflare
  answers a WebSocket ping for the room itself, without waking the object or
  calling its handlers, so a pong says the connection reaches the place that
  holds the room's sockets, with no change to the relay and no billed time.
  Any frame that arrives counts the same as a pong.
- **Joining again is the repair.** A machine that joins a room closes the
  machine socket the room held, so a bridge that gives up a connection
  leaves nothing behind for the phone to be sent to.
- **Sleep needs nothing of its own.** The timers run on the monotonic clock.
  Where it stops while the computer sleeps (macOS, Linux), the first ping
  after waking comes within the usual 30 seconds; where it runs on, waking
  finds a ping due at once, or a ping that went out before the sleep
  unanswered, and the bridge joins again. Either way a dead connection is
  let go within a minute of waking.
- **One write or one join cannot hold the bridge.** A write waits at most
  15 seconds; a connection whose far end stopped reading would otherwise keep
  the bridge in a write for as long as the kernel retried. Joining has the
  same limit for the TCP connection to each address and for each read and
  write of the TLS and WebSocket handshakes, so a relay address that
  swallows packets, or a server that accepts and never answers, costs one
  failed join and a retry, not the bridge.
- **What it logs.** Each join, each drop with its reason, and the first of a
  run of failed joins, at `info`; not each ping.

**What would re-open it.** A phone that cannot reach a computer whose bridge
gets its pongs - then the room's machine socket is not the bridge's, and
the check has to go through the room object itself (an auto-response, or a
frame the object answers).

## Orchestration leaves a journal, and the window a log file

**Every step of a hand-off between sessions is a line in
`orchestration.jsonl`, and the window's own log goes to `app.log`.** Both
are in the cache directory, beside the session host's `host.log`.

- **Why a journal at all.** A hand-off that went wrong is reported after the
  fact: the session that was opened never got its task, or got it and sat
  there. By then the rail says how things stand now, and nothing says how
  they got there - whether the prompt was written, how long it waited for
  the agent, whether the worktree was made, whether the turn ever started.
  The log had a few of these as prose, only at `warn`, and only on standard
  error. The journal has one line per event, each with the session's record
  id, the id of the session that opened or drives it, the agent and the
  agent's own session id, so one hand-off can be followed from its open to
  its close, and a program can read it.
- **What is in it.** Opens, from a session, a program or a phone, with the
  directory, worktree and branch; every refusal, with the word the caller was
  answered with; what became of the first prompt - by which way, after how
  many milliseconds and how many looks, written, submitted or not, and why;
  turns starting and ending; waits for a person; wake, show, park, interrupt
  and close; an agent's exit with its code, and the pane's; a worktree that
  could not be made; a pane the session host did not take; and a turn that
  has said it is working for five minutes while its transcript did not grow.
- **Never the text.** A prompt and a question are written as their length in
  bytes, for the reason the phone's journal gives: text sent to an agent
  carries secrets, and a file of it would be one more place they sit.
- **Turns are read from the rail, not from each writer.** The state pass and
  the hook frames both change a session's status. The journal reads the same
  snapshots `surface.rail` events are published from, so a script watching
  the rail and the journal cannot disagree about whether a turn ended. A
  session seen for the first time is taken as it stands, so a restart does
  not begin with a line for every restored session.
- **A stall is a transcript standing still, not silence.** A slow tool call
  prints nothing for minutes and is not stuck; what a working agent does do is
  add to its transcript as each step ends. Five minutes of a turn with the
  transcript at one length is told once per turn. A session whose transcript
  the state pass does not read has no stall line.
- **Nothing is written on the thread that draws the window.** Every line is
  handed to a writer thread of its own; a sleeping disk costs a line, not a
  frozen window. Each file is kept under its size by moving it aside once to
  `<name>.1`: two files at most, the newest lines always kept.
- **Why a log file too.** Started from Finder, the Dock or a desktop entry,
  the app's standard error goes nowhere anybody reads, and a warning written
  there is gone. `app.log` takes the same lines as standard error. By default
  that is warnings and errors, plus `info` for orchestration, the session
  host and the phone link: their lines are few, one per session opened,
  attached or lost, one per relay connection made or dropped, and they are
  what is looked for afterwards, when it is too late to start again with
  `RUST_LOG` set. `RUST_LOG` still replaces the whole filter.
- **Only the window's process keeps them, and the phone bridge adds to
  `app.log`.** A CLI call is over in a moment and has its own standard
  error. And the writers start after the process environment has been
  settled, because a thread may not exist while it is being changed. The
  bridge is a process of its own whose standard error goes nowhere; until
  it wrote to `app.log`, a phone that stopped reaching the computer left not
  one line behind. It opens the file for each line rather than keeping it,
  so a file the window has just moved aside is not written to after.

**What would re-open it.** A journal that grows past what its two files keep
between the failure and the person looking at it - then the cap, not the
format, is what changes.
