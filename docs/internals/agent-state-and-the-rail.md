# What every agent is doing, and how the rail says so

This page covers the status words, the detector that sets them, who owns
`Thread::status`, when a desktop notification fires, the chip in the title
bar, and the Overview it opens. Each block gives a rule, the case that forced it, and
what would re-open it. The interface side of the same reasoning is in
[design-decisions.md](design-decisions.md).

## `starting` is the fifth status word

**`starting` is the fifth status word, and the only one that is not a detector
state.** There are five: `starting` · `running` · `waiting for you` · `idle` ·
`failed`. `starting` is true by construction, not by detection. It is set when
Splitlane issues the launch command and taken down by the **PTY-output counter**,
which is the one signal all sixteen agents give without cooperating. It exists
because otherwise the header shows the wrong word for two seconds: opening a
session showed `idle` while `claude --resume <uuid>` sat on screen waiting for
the CLI to paint.

It is **muted text, not a state colour**, and its dot is a **hollow ring**, not
a fifth fill. `running` is the accent and `waiting` is the attention hue because
both are worth a colour, and `starting` claims nothing. The four settled
states are filled dots, and the one unsettled state is the one left unfilled.

**It comes down ahead of the ranking in `deposit_pty_flow`**, and that is the
one subtle thing about it. `starting` is nobody's claim to keep - not the
detector's, not the hook's. It belongs to the launch, and the PTY-output counter
is the only source guaranteed to run for every agent. Behind the rank check it
would outlive its truth on a surface whose hook spoke once and went quiet. It
also goes whether the counter moved or not: an agent that printed nothing is not
still starting, and `idle` claims less.

**A second withdrawal exists because the first is not enough**
(`withdraw_starting_if_unwatched`, run in the pass's own bookkeeping). Every
other status is somebody's claim, and whoever made it takes it back. This one
has no source of its own, so the pass that finds it unattended has to take it
back. `agent_state_targets` skips a PTY that has not spawned. A restored
container that is **not the active one is never rendered**: its views never
promote, and their launch commands sit in `pending_input`. Without this second
withdrawal nothing could end the word there. The case that forced it was a
restored second project still showing the ring minutes after launch.

**The counter keeps the `running` it raised for as long as output keeps
coming.** Past `starting`, the same counter is the third source for an agent
with no status reader and no hook frame yet, and it takes back only the
`running` it put up itself. Output on the next pass renews that claim rather
than reading as somebody else's. It used to read as somebody else's, and the
claim was then nobody's: Codex paints its screen across two passes at launch,
then waits for the first prompt with no rollout file and no hook frame, and the
header showed `running` with a Stop button until the first turn.

**An agent with a state reader of its own is never the counter's to claim, not
even before that reader has a file.** The rule is `pty_flow_outranked_by`, and
the agents are the ones `TerminalAgent::reports_state` names: Claude Code and
Codex. The case that forced it is Codex 0.158. It plays an animation on its
idle prompt for about fifteen seconds after launch (measured: 15-18 KB of
output every two seconds, then nothing) and repaints again on every focus-in,
which Codex asks the terminal to report. The renewal rule above then held
`running` and a Stop button over an agent nobody had asked anything, for the
whole animation, and brought it back each time the pane was focused. A byte
counter cannot tell that animation from a turn, and nothing else speaks at that
moment: Codex writes no rollout file before its first turn, and its
`SessionStart` hook does not fire at launch either (measured with a trusted
hook on 0.158, 25 seconds idle, no call). So the session id the Codex reader
needs is not bound yet.

Such an agent is idle by definition until its first turn, and the first turn is
exactly what gives it a better source. With the hook installed and trusted, the
`UserPromptSubmit` frame sets `running` the moment the prompt is submitted, the
`SessionStart` frame binds the session id, and the pass after the rollout
appears hands the surface to the detector. Claude Code loses nothing: its status
file exists from launch, so the detector already owned it. `starting` still
comes down for every agent, reader or not, because that part of the counter's
job is about the launch and not about a turn.

The price is Codex with no hook frames: the shim is not on `PATH`, Splitlane is
not reachable from the pane, or the person answered Codex's "Hooks need review"
prompt with "Continue without trusting". Codex has no forced-session-id flag, so
without the hook no session id is ever bound, the reader never gets a file, and
that surface never shows `running`, even during real turns. The other choice
was to keep the counter for Codex and show `running` over an idle prompt, which
is a false answer on the one agent where a better source is usually present.
A missing word is the cheaper error.

**That price stopped being a corner case, and the rollout is now found without
the hook.** Codex began running sessions in a background server (measured on
CLI 0.158 with server 0.162.1, macOS). The interface in the pane is then a
client; the turn, the rollout and the hooks all run in the server, whose
parent is not the pane. A hook there has the environment of whichever pane
first started the server, so its frame names that pane or reaches nobody, and
every Codex session sat at the lowest tier: no `running`, no turn end, no
answer to read.

So a Codex surface with no session looks for the rollout that can only be its
own, from the first record of each file: it names this directory, it is an
interactive session and not a sub-agent or a `codex exec` run, no surface has
it, and it was created after this surface was launched. The id is proposed and
adopted when two passes agree, the same way a renamed Claude Code session is.

Three refusals, each for a case where a guess would read another session's
turns into this row:

- **The rollout was created while another Codex surface in the same directory,
  itself without a session, was alive.** The file could be either's. The
  earlier surface can still claim a rollout created before the later one was
  launched, and once it is bound the later one is alone. Two launched close
  together and prompted in the same seconds both stay unbound. Closing one of
  them changes nothing about a file it may have created: a closed surface keeps
  the span it was alive for, taken from the last pass that saw its terminal
  running. Without that, closing one of two unbound surfaces handed its file to
  the survivor.
- **Two rollouts qualify.** A second Codex started in the same directory from
  another terminal, or a new session started inside the pane before the first
  was bound.
- **Nothing was written into the pane just before the file was.** Under the
  server the file is first written when the first prompt is submitted; without
  it, as the session starts, which follows the launch command or an answer to
  a start-up question. A file that appears while this pane has been left alone
  belongs to a Codex started elsewhere. Only the pane's latest input is known,
  so the test is that it is not well before the file's first write.

What these do not catch, and it binds wrongly: a Codex started from another
terminal in the same directory, or a new session started inside an already
bound pane, within a few seconds of input into a pane that has no session of
its own yet. Telling those apart needs something only the vendor has - which
client a session belongs to - and nothing on disk or in the process table says
it (looked for on 0.158: the client holds no file of the session open, and the
state database records no client).

A session found this way was created after the surface started, so its file is
taken as seen empty at adoption. Without that the first turn, when it is short
enough to end before two passes agree, would be adopted as history and never
counted: `wait --until turn-end` on a freshly opened session would report that
no turn ran.

Not measured: Linux and Windows, and a Codex whose server was started outside
Splitlane.

**A loader over the pane body was considered and refused.** The pane is the
CLI's own terminal, so a curtain would hide the only two seconds that explain a
failure, such as a session id already in use or a CLI not on PATH. There is also
no honest "loaded" predicate to end it on.


## The detector: two sources, in order

The rail owes three answers about each surface: working, stopped, or waiting for
you. They come from signals no vendor has to keep providing. The pass is
`app/agent_state_pass.rs`. Every two seconds it runs over **every** mounted agent
surface in every container, not only the visible ones, and asks two sources in
order.

**"Every" includes a surface that is in no pane.** A session pushed out of its
pane by another keeps its PTY, its agent and its row in the rail; the only
thing it loses is the pane. The target list used to be built from the layout
tree alone, so the pass stopped visiting such a session, and nothing took its
place: `Thread::detector_read_at` is written only by a pass that visits the
surface, so it stayed set, the hook kept standing down for a reader that was
not coming, and the out-of-turn re-read found no target either. Measured on a
live Claude Code session that was thirty seconds into a turn when another
session was opened in its pane: the turn ended, the `Stop` frame arrived, and
the row said `running` for the next seventy-five seconds, with no unread mark,
no notification and no count for a script waiting on it. The run was announced
when the session was shown again, with a duration that included the time it
had been out of sight.

So `agent_state_targets` walks the panes and then the views the surface cache
holds, merged by surface id. A view whose PTY has not spawned is skipped in
both, which is still what keeps a restored session nobody has opened out of
the pass. The alternative was to hand such a surface back to the hook when the
pass stops visiting it. It was refused because the hook cannot say the one
thing a session out of sight most needs said: during a permission ask its last
frame is a tool call, so it says `running` while a person is being waited on.

**The status file is asked first.** Claude Code writes
`~/.claude/sessions/<pid>.json`, and `claude_pid_state::state_for` reads it. The
read is keyed by the surface's forced session uuid, so it cannot answer about
somebody else's session. The file is used because of one measured gap: **an
interactive prompt writes nothing to the transcript while it is on screen**. The
transcript rule below therefore cannot see the most common way an agent waits
for you, and the status file says `waiting` the whole time. Silence here is
never an answer. These cases all fall through to the next source:

- a missing file;
- a file with no `status` (an IDE-entrypoint session; the field is written for
  the terminal entrypoint only);
- a word this build does not know;
- a file naming another session.

**Then the rule**, which needs no cooperation at all. It reads the transcript
the CLI writes for itself, plus whether the agent's process has spawned a
worker. `agent_state.rs::classify` is the rule,
`claude_sessions::probe_state_from_tail` is the reader, and `process_tree.rs` is
the process probe.

**Why both, and in that order.** The status file is a vendor's courtesy and can
disappear in a release. The rule is ours and reads what the CLI writes for its
own sake. So the file answers first where it is right, and the pass keeps the
rule's worker baseline warm underneath (`state == Finished` still takes one). A
CLI release that drops the field must degrade to the old behaviour, not to a
stale one.

**The rule takes three inputs, not two, and the third is easy to forget.**
Beside the transcript and the worker sits `AgentProcess`: whether the agent's
own process is still under the pane. It used to be folded into
`Worker::Unknown`, which only protects the `Spawns` arm (`Bash` demands
`Worker::Absent`). `Instant` (`Read`/`Write`/`Edit`/`NotebookEdit`) accepts
`Unknown`. So a **killed** agent whose transcript froze with a call open was
reported as waiting for a person, and the claim held for as long as
`TRUST_HORIZON` allowed. This was observed on a live session.
`AgentProcess::NotSeen` now silences every arm. A test states the price: a live
agent whose launch chain this build cannot read loses the answer entirely. That
is a missing dot rather than a false one.

**"An open call means a person is waiting" is true of `Write` and false of
`Bash`.** On Claude Code 2.1.246, a `Bash` permission ask writes **nothing** to
disk while it hangs. The `tool_use` record lands 3.5 s *after* the human
answers, with an honest timestamp of when the call was made. So the `Spawns` arm
cannot reach the case it was written for. The only way to see an open `Bash`
with no worker is an agent that died mid-command, which is exactly what the
rail's no-false-claims invariant forbids claiming. This is version-specific:
re-measure it on every CLI bump, with both shapes of the question.

**Re-measured on 2.1.317, and it has moved.** A live session in a pty, with an
`ask` rule on `Bash`: the `tool_use` record is on disk while the question is on
screen, and the `tool_result` lands after the answer. The status file said
`waiting` with `waitingFor: "permission prompt"` for the whole ask, as it did on
2.1.247. So on this version the `Spawns` arm can see a `Bash` ask after all;
nothing was changed for it, because the status file is asked first and answers
correctly.

**A compaction is not a turn.** Claude Code compacts an idle session by itself,
about 54 minutes after its last turn ("Compacted while idle, before the prompt
cache expired"; seen from 2.1.294, 176 times in this machine's transcripts),
and its status file says `busy` for the 40 to 90 seconds that takes. It then
writes a `compact_boundary` record and the summary, which is filed as a `user`
record with a plain string. The reader took the summary for a person's prompt
that nothing answered, so the pass counted every idle compaction as a turn that
a person stopped: of the 49 turns the orchestration journal recorded as
`interrupted` in one week, 40 were compactions, each 54 minutes after the
previous turn's end. Now the summary is no turn record, the probe says when a
compaction stands after the newest turn record (`compacted_after_turn`), and a
run that ends there with the turn-end marker unchanged
(`TurnEndWatch::ended_on_compaction`) is not counted, announced or marked
unread. The row still says `running` for that minute, because the agent is
working and the status file is right about it.

**The CLI's records of its own requests cost the window its vote.** From
2.1.297 a transcript carries `api-request`, `api-request-shape` and
`api-request-blob` records. They hold nothing this reader asks, and they are
routinely over the 64 KB line cap (`api-request-shape`: median 90 KB). An
oversize line makes the window incomplete, which takes the file's vote away:
31 of 297 tail windows written by 2.1.297 to 2.1.317 were incomplete for these
records alone. An oversize line that **begins** with one of the three measured
heads is now skipped whole; any other oversize line still makes the window
incomplete. While fixing it, the rest of an oversize line turned out to be read
as a line of its own and parsed - the thing deciding oversize on the bytes was
meant to stop - and it is now read and dropped. The `agent_summary` call that
2.1.3xx makes for background agents writes nothing to the transcript, so it
cannot hold a turn open.

**A background agent is the longest thing a session does, and call pairing
cannot see it.** `Agent` returns `status: "async_launched"` in about 0.05 s (51
launches measured in a local corpus), and the subagent runs for minutes
afterwards. Pairing alone closed the call before the work had started, and the
rail said `idle` beside a pane whose own footer named a running agent. The
transcript records both ends of the real span, so `probe_state_from_tail` reads
them as one more open call:

- `toolUseResult.agentId` opens it;
- the `<task-notification>` carrying the same id closes it.

The close is recognised for all four end states in the corpus (`completed`,
`killed`, `failed`, `stopped`), so it does not depend on the agent succeeding.
Its kind is `Opaque`, which is what a subagent has always been in that
vocabulary. It can move a surface from `idle` to `running`, and it can never, on
its own, claim a person is waiting. It is **not** bounded by `TRUST_HORIZON`,
and that exemption follows the general rule rather than being a special case.
The horizon exists to stop a stale record from becoming a permanent claim about
a *person*, and only the `Instant` and `Spawns` arms can make such a claim.
Ageing out an `Opaque` call buys nothing and costs the one answer it had.
`classify` keeps any `Opaque` call while `AgentProcess::Found` holds, which is a
better bound than a clock: the horizon really guards against a **frozen file**,
and the process check answers that directly. The notification arrives under
three record shapes, and only one of them has a `message`, so it is read off the
line's own text, the one thing all three share.

**No call open is not the same as no turn open.** Reading them as one thing was
the most common cause of a missing dot. Everything above is about a tool *call*,
and an agent is not always in one. Between the prompt and the first call,
between a result and the next call, and for the whole final answer, it is
**generating**, and generation appends nothing. That silence read as an empty
call set and answered `Finished`, so a session visibly working said `idle`.
Measured on real Claude Code transcripts, the gaps ran to 41 seconds in one
session and 18 in another. `TranscriptProbe::open_turn` closes this, and it is a
**reading, not an inference**. Claude Code stamps every `assistant` record with
the API's own `stop_reason`: `tool_use` while the turn continues, `end_turn`
when it is over. The file states the difference.

`open_turn` is consulted only where the call set is empty, so it cannot mask a
waiting answer. It votes `Thinking` and never `WaitingForInput`: a turn in
flight with no call open is either the model generating **or** a permission ask
the file cannot see, and "working" is the cheaper mistake between those two. It
is bounded by `AgentProcess::Found` first and `TRUST_HORIZON` second. Unlike an
`Opaque` call, a turn has no legitimate reason to outlive the horizon, because
anything genuinely long is a call and never reaches that branch. A stamp in the
**future** of our own clock cannot be dated, and the turn is dropped. An open
call clamps such a stamp to age zero and is safe there, because the waiting
predicate needs an age past `GRACE`. A turn has no lower bound, and age zero
would sit inside the horizon for ever.

**The closing set is the allowlist, not the opening one.** This is the same
shape as `execution_of`'s prior. `end_turn` and `stop_sequence` end a turn,
`tool_use` continues it, and every other word - `max_tokens`, `pause_turn`,
whatever the next API release adds - leaves the standing answer alone. Treating
everything except `tool_use` as the end turned either of the first two into
`idle` on a session that was working.

Four record shapes are excluded, and each would have said the wrong thing:

- **An interrupt** arrives as a `user` record. It is matched by **equality
  against one content block**, never as a substring of the line, because a
  person's own prompt can quote that text. Asking an agent why a pasted
  transcript stopped is an ordinary question, and a substring match silenced the
  turn answering it.
- **A local command** (`<command-name>`, and the `<local-command-caveat>` /
  `<local-command-stdout>` records written beside it) starts no model turn.
  `/clear` is the record that *begins* every new transcript, so without this
  exclusion every cleared session showed a spinner for half an hour.
- **A sidechain** record belongs to a subagent, whose `end_turn` would close a
  turn that is still running.
- **A synthetic-model** record is the CLI speaking, not the agent answering.

Of 373 local transcripts, **18 end mid-turn**, and every one of them is a dead
session. That is the exposure both bounds cover.

**Codex states its turn outright, and reading its source is how we know.** It
has three events - `task_started`, `task_complete`, `turn_aborted` - and all
three are persisted in every history mode. That comes from
`codex-rs/rollout/src/policy.rs::should_persist_event_msg` at tag
`rust-v0.149.1`. A local corpus agrees exactly: 19 started, 17 complete, 1
aborted across 18 rollout files, with the one unaccounted turn belonging to a
session closed mid-turn. This is a **better** signal than Claude Code's, not a
copy of it. Claude has no turn event at all, and its end has to be inferred from
`stop_reason`, a field whose range the file never states - which is exactly what
made the first version of that reader close a turn on `max_tokens`. Codex names
all three states, so nothing is inferred and there is no unknown word to guard
against. The turn is dated from `task_started`, so its age is the whole turn's
rather than the last record's. That is the honest reading when nothing in
between says anything about it.

Re-read at `rust-v0.166.0`: the three events keep their wire names and are
still persisted in every history mode. Two things in that release are off by
default and would change what is on disk if turned on: compression of rollouts
older than seven days to `.jsonl.zst` (`local_thread_store_compression`) and
the paginated history mode. **What has changed is the call.** Since 0.158 a
command is a `custom_tool_call` named `exec`, whose `input` is a script calling
`tools.exec_command({...})`, answered by a `custom_tool_call_output`; the
reader pairs only `function_call`, so it sees no Codex call at all. Measured
live on 0.166.0: an escalated command (`sandbox_permissions:"require_escalated"`
inside the script) stood open on disk for the 18 seconds its approval was on
screen, and Esc closed it with "aborted by user" and a `turn_aborted`. It is
not read yet, on purpose: the `Spawns` arm decides on a worker under the pane,
and Codex now runs its commands through a background server, so a worker's
absence there has not been shown to mean the command has not started.

**Codex is readable and Claude Code is not, and that asymmetry is structural.**
`openai/codex` is the CLI's actual Rust source, under Apache-2.0.
`anthropics/claude-code` holds an issue tracker, docs, a devcontainer, plugins
and examples, but no CLI source, and the shipped `claude` is a compiled binary.
So for Codex, a question about the file format has an authoritative answer, and
for Claude Code it never will. That side stays inference from measurement, and
has to be re-measured on every CLI bump. The rule that follows: **when the
source is available, read it rather than the corpus.** A corpus shows what
happened to occur, and the writer shows what can.

**`/clear` mints a new session id and a new transcript, and the surface follows
it.** Splitlane names a session on the command line, and it cannot assume the
session keeps that name. In five of five local transcripts containing a
`/clear`, it is record index 4 of a file that *begins* there, and the old file
is frozen where it stood. Everything pointed at the old id then breaks at once:

- the detector reads a file that will never grow again and says `idle` for
  ever;
- `claude_pid_state` refuses the status file because the ids no longer match;
- "copy the last answer" returns an answer from before the clear.

`claude_pid_state::session_for` reads the session the process says it is
running, and the pass adopts it onto `Thread::session_id`. Three things must
agree before an adoption is even proposed:

1. the pid was resolved under this pane's own PTY child;
2. the status file says that process is running in *this* surface's directory;
3. the named session has a transcript in that directory's project.

This guard is deliberately narrower than `state_for`'s exact session-id
comparison, not a weakening of it. `state_for` checks against an id Splitlane
chose, and adoption exists precisely because that id has gone stale.

**Then two consecutive passes have to agree.** This is the guard that makes
reading a pid-numbered file safe at all. `<pid>.json` is named by pid alone and
nothing ever removes it, so a hard-killed agent leaves one behind. If that pid
is recycled onto this pane's agent, the stale file names a dead session in the
same directory, and every guard above passes - the transcript check least of
all, since a dead session's transcript is on disk too. What closes the hole is
that the window is **transient**. The live agent writes its own file about two
seconds into its life, so a stale reading cannot survive the next pass, while a
real `/clear` reports the same new id for as long as the session lasts. A clock
comparison was the other candidate. It is refused for the reason
`process_tree::ProcId` already states: the start token is deliberately opaque,
because comparing a process's start against our own timestamp needs a shared
clock frame the three platforms do not give, and agreement needs no frame at
all. The cost is one more tick on a surface that has been quietly wrong since it
was cleared. Adoption also writes `session.json`, because a session id is what a
**restart** resumes, and an unsaved one would put the surface back on the
orphaned session.

**The detector traces itself under `RUST_LOG=splitlane::agent_state=debug`.** It
uses its own target rather than a module path, so one variable turns on this and
nothing else. It exists because this is the one part of the app whose defects
are intermittent and invisible: a missing dot looks exactly like a session that
really is idle, and by the time anyone thinks to look, the moment is gone. Every
two seconds, for every surface, it logs:

- what the status file said;
- what the transcript held (calls with ages, the open turn, `errored`,
  `incomplete`);
- the resolved agent pid;
- the worker;
- which source decided;
- what the PTY-output counter moved by, the status before and after it, and
  whether it claimed `running` or stood down, and for whom.

The one-shot probe next door (`claude_sessions::the_detector_on_a_real_session`,
run with `--ignored`) answers about one surface at one instant. That is the
wrong shape for a fault nobody can reproduce on demand.

Three things are easy to get backwards:

- **A hanging call reads by how its tool executes, not by its name.**
  `Read`/`Write`/`Edit` are in-process and fast, so one hanging past five
  seconds is a question. `Bash` spawns, so its worker decides and its clock says
  nothing. Everything else - `mcp__*`, a subagent, an unknown name from the next
  CLI release - is `Opaque`, and **nothing is claimed about it**. That is why
  the prior is an allowlist.
- **`Worker::Unknown` is not an error.** It means "not asked", and the rule
  reads it as working. Every path that reports waiting is backed by something
  positive.
- **The pid to ask about is not `Thread::agent_pid`.** That is the *shim's* pid,
  and the shim always has one child, so it would answer `Present` for ever.
  `process_tree::agent_under_pty` starts at the pane's PTY child (the user's
  **shell**; the launch command is typed into it) and steps over the shim. It
  recognises the shim by **executable path**: the shim is staged under each
  agent's own binary name, so there is no `splitlane-shim` process and the name
  separates nothing.

**A program's own status report is read and written into the trace, and
decides nothing.** The program status protocol, OSC 7501, lets a program print
what it is doing as an escape sequence: `idle`, `working`, `done`, `blocked`
with a reason, `error`. Claude Code speaks it from 2.1.295. It looks like the
source that makes the other two unnecessary, and it is not one yet, for four
reasons, each measured on Claude Code 2.1.296 on 12 October by recording the
bytes of live sessions:

- **It says nothing to a terminal that does not answer.** The program first
  asks whether anybody reads its reports (`OSC 7501 ; ?`). Left unanswered it
  asked once more and then reported nothing for a whole turn. So the pane has
  to answer before there is anything to read, and it does: the session host for
  a PTY it holds, the window for one it holds itself.
- **The answer has to be the first thing the program reads.** Right after its
  question the program asks what the terminal is, which every terminal answers,
  and takes whichever reply arrives first. An answer sent round through the
  emulator's event queue would come second. It is written on the thread that
  reads the PTY, before the emulator is shown the chunk; in the host it goes
  into the reply buffer ahead of the emulator's own.
- **The short answer is the question.** The protocol allows a bare `?` as the
  reply, which is byte for byte what the program sent. A program that asks and
  exits leaves the reply to whatever reads the terminal next, and a line
  discipline that echoes it raw would hand the pane its own answer as a new
  question, without end. The pane answers with the long form, which lists the
  states and kinds; an echo of that is not a question. Claude Code accepts it.
- **It does not see the question the rail most needs.** A `Bash` permission
  prompt arrives as `blocked` with `kind=permission`, 0.01 s after the
  `PreToolUse` hook and before the status file is read as `waiting`. A question
  the agent asks in plain text at the end of its turn arrives as `done`. Over
  five recorded sessions the report and the status file never disagreed about
  what the session was doing, which also means the report added no wait the
  file had missed.

What it does add is a turn that was cancelled: Esc during an answer, a refused
permission prompt and a rejected plan all report `idle` with no `done` before
it, and neither other source tells a cancelled turn from a finished one.

So the report is kept beside the pane (`terminal/program_status.rs`) and the
pass writes it into the trace next to its own conclusion: one line for every
change since the last pass, then one that says `same` or `differs` and how long
the report has stood. A report younger than a pass that differs is two sources
read at different moments. One that has stood longer is the finding. Nothing
that decides a state is given the report, and the pass takes it out of its
targets before the sources are asked, so that stays true by construction and
not by care.

**Before a report moves the rail it has to pass the guard the other sources
pass.** Anything that can print to the pane can print a report: a script, a
file shown with `cat`, the far side of an ssh session. The status file is
believed because it names the session of the process found under the pane, and
a report names nothing but an `app` it chose itself. A `blocked` taken at its
word would let any output claim a person is being kept waiting.

Three things about the record are the protocol's and are kept:

- **A report replaces its record whole.** A key missing from the newest report
  is missing from the record, so `kind` and `msg` never outlive the state they
  came with.
- **A new shell prompt ends `working` and `blocked`, and leaves `done`, `error`
  and `idle`.** A program killed mid-turn says nothing on its way out; the
  prompt that follows is what says it is gone.
- **Only the root record is kept.** A report addressed to a child record is
  written into the trace and dropped, and a child's `clear` clears nothing.
  What an agent reports for its subagents has not been recorded yet, and a
  child that is blocked while its parent works is exactly the case that needs
  a decision before it needs code.

Codex has the protocol in its source and in no release as of 0.162.1, which
printed no report over three turns. Its change reports `idle`, `working` and
`blocked` without a reason and never `done`, and does not ask first. Codex
0.166.0 does print it: `OSC 7501 ; state=idle:app=codex` at start, unasked, in
a pty that answered nothing. The other states were not recorded.

**Who owns `Thread::status`: the detector, with the hook as an accelerator.** A
hook frame for a surface the detector reads does not write the status. It asks
for an immediate re-read instead (`accelerate_agent_state`, one in flight per
surface). If both wrote it, the dot would blink: during a permission wait the
last hook frame is a `tool_use`, so the hook says `Thinking` while the
transcript says `WaitingForInput`. The split is per surface
(`Thread::detector_read_at`, set and cleared every pass) rather than wholesale,
because the detector does not read every agent. Which agents it reads is
`TerminalAgent::reports_state`, which `claude_sessions::transcript_path` also
consults so the two cannot drift. It names **two**: Claude Code, and Codex
through `codex_state::probe_state_from_tail` over its `rollout-*.jsonl`. The
remaining fourteen are still driven by the hook.

Codex reads state and still sits on the `resume by name` capability tier. That
is the tier working as intended, not a gap: the top rung asks for a session
Splitlane can *pin* as well as a file it can read, and Codex has no
forced-session-id flag.

Two rules in `agent_state_pass::deposit` exist because a claim about a person is
not a fact you write once:

- **A pass that cannot read a file withdraws what it last said.** It goes to
  `Idle`, the state that draws nothing, rather than leaving a `WaitingForInput`
  standing with nothing behind it and no hook frame coming (the agent that would
  have sent one is what went away). It withdraws only what the detector itself
  put there.
- **An older reading never lands on a newer one.** The field records the moment
  the reading was *taken*, because the periodic pass and the hook's re-read run
  concurrently and can finish out of order.

**A notification asks whether you can see the session, not whether you can see
the app.** Gating on `window_active()` encodes "if you are in Splitlane you will
see it", which is true of one pane and false of exactly what this app is for.
Four sessions across three projects are invisible while the window is right in
front of you: a folded project draws no surface rows, a container that is not
the active one draws no panes at all, and an off-screen run finishing showed
nothing but a dot going out. `should_fire_desktop_notification` therefore asks
`SplitlaneApp::surface_is_seen` (by terminal entity id) or `thread_is_seen` (by
surface record id). They are two doors onto one answer: the window is active
**and** the surface's terminal is drawn in one of the Overview's columns, not
covered by Settings and not swapped for a diff or a file there. It used to be
"the active tab of a pane of the active container", and that outlived the
panes: once the Overview became the only mode, every session of the active
project counted as seen in a pane nothing drew, and finished without a
notification or an unseen mark. The frame loop that clears the mark asks the
same question. An
unresolved surface counts as unseen, deliberately. That is the case the app
knows least about, and a completion nobody hears about is worse than a toast for
something that happened to be visible.

**A completion carries a duration floor; a claim on your attention does not.**
`MIN_TURN_FOR_NOTIFICATION` is ten seconds - the number from `undistract-me`,
the tool that established the pattern - and it bounds `turn_finished` only.
"Needs input", "crashed" and "stalled" are claims a short run does not make less
true, and an agent that dies in two seconds is the one most worth hearing about.
It is a **constant, not a setting**. A second knob would contradict the "One
switch" promise in Settings -> Notifications, for a number nobody has an opinion
about until the wrong one has annoyed them. A run of unknown length is announced
(`turn_was_long_enough(None) == true`). The unknown cases are a frame with no
start stamp and a session restored mid-run, and silence there is the worse
error. The run is clocked from entering `Thinking` from outside a run, so the
`WaitingForInput` bounce a permission ask makes does not restart it. That is
`ai_types::next_turn_started` for the hook path and `agent_state_pass::run_ended`
for the detector's.

**The body names the surface, and the name and the message are joined, not
chosen between.** The summary line is the agent (`Claude Code needs input`), so
with two sessions of one agent it is identical by construction, and the body is
the only place the answer to *which one* can live. Choosing the message over the
name dropped the name in exactly the case where the notification was worth
reading - an agent with something specific to say - so two Claude Code sessions
in one project sent two notifications naming neither. At that point a person
checks every pane by hand. The name leads, and that order is also the
**truncation rule**: every notification service cuts the tail, so an over-long
message loses itself rather than the identity. That is why the two parts keep
their own caps instead of sharing one. `agent_exit_notification_body` and
`stalled_notification_body` have the same shape.

This was reported from live use in the same terms: a notification that says
something finished but not *which* thing, so six identical notifications are six
reasons to go and look. The attention popover already answered *which one*; the
desktop notification was the surface answering it worse.

**`SplitlaneApp::surface_name` is the sibling of `surface_is_seen`, and it asks a
wider question on purpose.** The two `ai.*` arms know different amounts about
the same thing. A frame whose PTY belongs to a `Thread` arrives with the
surface's own title. A frame belonging to a `Workspace` - an agent somebody
started by hand in a shell pane, which no launcher made a record for - arrives
with the *project's* title. The surface id is already in hand at those sites,
because it was resolved for the seen-check. `surface_name` resolves it to the
string the rail row carries: the thread's title where there is a record, the
tab's label where there is not. That is the order `attention_queue` uses, so the
popover and the notification cannot call one surface two things.
`surface_name` searches **every** container, while `surface_is_seen` looks only
at the Overview's columns. That difference is the point: being out of sight is
what makes a surface unseen, and naming is the opposite question -
a notification fires precisely for a surface nobody is looking at. `None` keeps
the project as the fallback, because a name the app cannot verify is worse than
the wider one it can.

**On macOS, the `notify-rust` path delivered nothing, and it was a backend fault
rather than a gating one.** `notify-rust` reaches `mac-notification-sys`, which
is built on `NSUserNotificationCenter` - deprecated in 10.14 and silently ignored
since. `show_desktop_notification` returned `Ok(())` while the process never
connected to `com.apple.usernoted` at all; the notification daemon's log never
named the app. Bundling did not help (tested, with a correctly pinned
identifier), and the crates were already at their latest published versions.
The gate, the floor and the body above were all correct and ran on Linux and
Windows the whole time.

One diagnostic trap from that investigation: **absence from `com.apple.ncprefs`
means nothing.** An app the system was demonstrably delivering to was absent
from it too. What does answer is the application list in System Settings ->
Notifications.

**macOS has its own backend, and it does not trust its own send.**
`agents/mac_notifications.rs` goes through `UNUserNotificationCenter` (the
`mac-usernotifications` crate, by the author of `notify-rust`). The `notify-rust`
path is target-gated to the other two platforms, so its dead macOS arm cannot
come back by accident. Two measured properties of that API reach into the
interface:

- It needs an `.app` bundle. An ad-hoc signature is enough; Developer ID is not
  required. So **a `cargo run` build will never show a notification**, which is
  the platform's rule and not a bug to hunt.
- `send` answers `ok` even under a denial, so the same "`Ok` means delivered"
  trap reappears one level up. The backend therefore asks
  `getNotificationSettings` before every send and refuses rather than reporting a
  delivery it cannot vouch for. Settings -> Notifications **states the operating
  system's answer** beside the rungs, with the class rows reading `blocked`
  rather than `covered` wherever macOS will stop them.

**macOS is asked for permission when the first agent session is created**,
launched or restored, in `build_agent_terminal_view`, the one function both
paths go through. The alternatives were weighed. At app launch, the prompt lands
before the person has done the thing notifications are about. At the first
notification, it lands when by construction nobody is looking, which collects a
refusal by absence. `NotDetermined` is the only "ask once" bookkeeping there is:
macOS keeps it, so this app does not.

**The detector notifies for the surfaces it reads**, and the `ai.stop` handler
stands down for exactly those surfaces (`Thread::detector_read_at` is set). This
is the same split, for the same reason, as `Thread::status` itself. When the
detector owned the dot and the hook owned the toast, a surface whose shim had
gone quiet showed a correct status and announced nothing. `running_since` lives
on `SplitlaneApp` rather than on `Thread` because many places write
`Thread::status`, and a stamp maintained at each is a stamp one of them will
forget. `run_ended` is the single place that both fills and empties it, so an
entry cannot outlive the run it measures.

**A wait is announced by whichever source learns of it first, and by that one
alone.** A session opened by another session, with no hook frames arriving,
stood on a permission ask: the row said `waiting`, the title bar's chip counted
it, and no notification went out. The detector had read the wait and had
nothing to send it with, because the only caller of the "needs input"
notification was the `ai.notification` handler. For the sessions nobody is
looking at, which is what sessions opened by a lead are, the notification is
the whole of the message. The pass now sends it itself (`announce_wait`), with
the words the hook path uses: the same subject, the `Opened by` line, and the
sentence about the opener counted only when the notification was really shown.

It is **not** the split used for the end of a run, where the hook stands down
wherever the detector reads. That split rests on the detector seeing every end
of a run. It does not see every wait: the hook forwards an elicitation dialog,
which the status file has not been measured to report, and the readers for
agents other than Claude Code do not tell a wait from work. Standing the hook
down wherever the detector reads would have taken those notifications from
one to none. So the rule is about order, not ownership
(`Thread::wait_announced`):

- A reading that says `waiting` announces if nobody has, and takes the wait
  over either way. A reading that says anything else ends a wait the detector
  was following. A pass that could not read changes nothing, so one missed
  read in the middle of a wait is not a second question.
- A waiting frame announces as it always has, except where the detector
  already announced this wait. Measured on Claude Code 2.1.294: the status
  file said `waiting` six seconds before the frame arrived, on each of three
  asks, so on a surface with both sources the detector is the one that
  announces and the notification is six seconds earlier than it was.
- Each source takes down only its own name. The agent's status and its hook
  frames are not written in step: a reading taken a moment before the agent
  wrote `waiting` must not clear what the frame just announced, and the frame
  that follows an answer must not clear a wait the status still shows for a
  moment. Either would announce one question twice.
- A frame of another kind does not end a wait the detector is following. It
  was tried as the sign of a new question, for two asks a second apart that a
  two-second pass reads as one unbroken wait, and it is not that sign: a
  second tool finishing beside the one that is asking sends such a frame in
  the middle of a single wait, and the waiting frame that follows six seconds
  later would announce the question again. Every frame already asks for a
  reading out of turn, and that reading is what catches the work between two
  asks.

Nothing is held and nothing is floored. The end of a run waits out a span and
needs ten seconds behind it; a wait is raised on the first reading that shows
it, two seconds into a run or twenty minutes. The message is the call the
agent is waiting on, read from the end of its transcript in the same pass
(`claude_question`): `Permission to use Bash: <command>`, or the question and
its options for `AskUserQuestion`. Failing that it is the agent's own words
when a frame brought them, and failing those the status file's `waitingFor`,
which was measured as `permission prompt` for a permission ask and `input
needed` for a question the agent asks; a wait with no words is announced by
name alone. The transcript comes first because of who reads it: the
orchestration journal showed every wait of a session opened by another
session reaching `surface.status` with no message at all, the status file
having spoken first and no frame bringing words, and each lead told
"waiting" by `wait` then spent a `status` and a `read` of the pane learning
what was asked. The record is there to read on 2.1.317 (see above); on a
version that writes it only after the answer, the fallbacks stand. The
message is set by the reading that sees the wait and taken down by the one
that sees it end, so the next wait cannot carry this one's question. A question this app puts to a person on a session's
behalf is announced where it is put and not here: the pass asks what the
source read, not the status it wrote.

What this leaves open, stated rather than hidden. Without hook frames, two
asks inside one two-second window are one notification; the person has just
answered the first and is at the session. A wait that follows another with
nothing read in between but failed reads is taken for the same wait; an agent
that starts again writes `idle` first, which is what ends the old one. And for agents
whose reader does not report a wait, nothing has changed: their hook is still
the only thing that announces one, and without it nothing does.

**Whether a run's end is news is asked once, with three conditions**
(`orchestration::run_is_news`, called from `announce_finished_run`). The run
is still counted for a waiting script whichever way the answer goes: the mark
and the notification are for a person, the count is for whoever is waiting.

- **The pass announces only for a surface it speaks for.** `run_ended` looks
  at `Thread::status` and its own clock, and neither says who wrote the
  status. So the pass announced runs it had not read. Measured on a live
  instance: an agent the hook speaks for was announced by `ai.stop` and again
  by the pass a second later, a second notification for one run; a surface
  only the byte counter speaks for was announced as finished when its output
  stopped, including once on its own launch, with no turn anywhere. The count
  of ended runs already asked `detector_read_at`; the announcement now asks it
  too. A hooked agent is announced by its hook, and a surface nothing reads
  is announced by nobody.
- **A turn a person stopped is not announced.** Esc ends the run, and the pass
  reported it as a finished one: a mark on the row and, past ten seconds, a
  notification, about a turn the person had just ended by hand. The agent's
  own file says which it was. Claude Code writes the interrupt as a `user`
  record, Codex as `turn_aborted`, and the reader hands it over beside the
  turn-end marker (`TurnEnd::interrupted`). It is read from the file rather
  than inferred from a marker that did not move, because the closing record of
  a finished turn can land a moment after the status settles, and inferring
  from its absence would silence a real finish. The interrupt is written the
  instant it happens, three seconds before the held end is confirmed, so it is
  there to read by then. For Claude Code the marker itself stays on the last
  turn that finished; only the flag is about the newest one. A session whose
  very first turn is stopped has no finished turn to carry the flag, so the
  interrupt record is the end it reports: that is the ordinary case for a
  session opened with a task and then redirected, and it used to be announced
  as finished. The flag is dropped as soon as another turn opens, because it
  is about the newest turn and the next one can end with no record at all -
  Esc before the first token writes nothing and puts the prompt back on the
  input line. That turn is recognised by what the file does show: a prompt
  nothing followed, read at a moment the status says the turn is over. It is
  given an end of its own, marked stopped, so it is not announced as an
  answer either. The same reading gives the run its `last_outcome`,
  `interrupted`, which is what a caller that asked for the stop waits for.
- **News of a finished run belongs to whoever sent the last message.** A
  session opened by another session ends a run its opener started, and the
  opener reads the result. Telling the person as well would put eight marks
  and eight notifications on the work of one agent they are already watching.
  If the person typed the last message, or the opener has been closed, it is
  the person's news as usual. The same rule is asked in the `ai.stop` handler
  for the agents the hook speaks for. `waiting for you` and `failed` are not
  completions and are not subject to it: they go to the person in full.

  "The last message" needs a definition of a person's message, and any key in
  the pane is too wide: an arrow pressed by accident would turn the opener's
  run into the person's news. It is Enter on the keyboard in that terminal,
  counted by the terminal (`TerminalView::keyboard_submits`); the session
  remembers the count as it stood when its opener last wrote text
  (`Thread::opener_wrote_at`), and the opener's message is the last one for as
  long as the two are equal. The count is taken before the terminal's modes
  decide what the key does, so it can be one too high, which errs towards
  telling the person.

  **A turn the agent took up by itself is the opener's as well**
  (`orchestration::opener_is_owed`). An agent that ends its turn with a
  command of its own still running starts the next one by itself when the
  command finishes, and that turn carries on the work it was handed. The rule
  above gave it to whoever spoke last. A person asked a lead's session how
  long its benchmarks would take, got the answer and went to bed; the session
  finished them at night and stopped with a decision for the lead, which was
  told nothing for ten hours. It happened twice in one piece of work. So the
  count is also noted at every end the rail counts, announced or not
  (`Thread::submits_at_turn_end`). A turn that ends with the count where the
  last end left it began with no Enter in the pane, and its opener is told
  if it opened the session or wrote into it during this run of the app. The
  person keeps their mark and notification when they spoke last: their
  question is the last thing they asked of that session. A turn a person
  began with Enter stays theirs alone.

  What it does not cover: an Enter pressed in the middle of a turn, to queue
  a message or to answer a permission ask, is counted against that turn, so
  its end stays the person's under the rule above. The next turn the agent
  takes up by itself goes to the opener again. Ends the rail does not count
  leave the count where it was, which errs the same way. So does an Enter
  pressed in the few seconds the pass holds an end before it counts it: it
  is read as having begun the turn that just ended.

  The count is not kept across a restart of the app. A terminal made at
  launch counts from zero, and so does a session with no end seen yet, so a
  turn a person began before the restart and that ends after it is read as
  taken up by itself, and the opener gets one line about it. The other
  choice, reading the first end after a restart as prompted, would leave the
  opener untold of a turn the agent took up by itself - the failure this
  rule exists to stop.

**A run ends on a span, not on a sample** (`agent_state_pass::confirm_run_end`).
A working Claude Code session says `idle` for about a second in the middle of
its work every time a background task ends. This was measured on CLI 2.1.270 by
logging a live session's own `sessions/<pid>.json`. While a background agent
runs, the file stays on `busy`, even after the main turn has ended. When the
background agent finishes, the file reads `idle` until the main agent, woken by
the task's notification, writes `busy` again - 1.23 s, 1.24 s and 1.36 s over
three runs. The session never stopped and its TUI shows it working throughout,
but a two-second pass lands in that window about every other time. It read a
finished run, marked the row `finished` and, past the ten-second floor, sent a
toast about a session that was still going. It was reported from live use as a
session out of focus that starts a background agent or calls a skill, lands in
`finished`, sends a notification, and is still working when you switch to it.

So the first reading that would end a run is held. The surface stays `running`,
and the run ends only if a later reading still says so `RUN_END_CONFIRM` (3 s)
after the first. Any other reading clears the hold. It is a span rather than
"two passes in a row" because a hook frame triggers an out-of-turn re-read, and
two readings a few hundred milliseconds apart can both fall inside one window.
The price has two parts:

- a finish is reported late: four seconds after the first idle reading, up to
  six after the agent stopped;
  The lateness is not part of the run, though. A run is measured up to the
  reading that first said it had ended, the one the hold started on. Measured
  to the moment the hold let go, a seven-second turn was announced as ten and
  crossed the floor a notification waits for;
- a turn followed by another within the span counts as one run, so the first is
  never announced. From the status file, that sequence cannot be told apart from
  the blip. The cases that produce it are a Stop hook continuing the agent and a
  message queued in that session, and neither is a finish somebody is waiting to
  hear about.

Only `Thinking` to `Idle` is held. `waiting for you` goes up at once, because
holding a claim that somebody is waiting past its truth is the one false answer
this detector may not give.

**`shell` is idle with something alive beside it, and it is not announced as
finished at once.** The CLI writes `shell` when the turn is over but a
background command it started is still running. It used to resolve to `idle`
and be forgotten, on the argument that a dev server would otherwise hold a
session on `running` for its whole life. That argument still stands, and the
word still resolves to `idle` (`claude_pid_state::state_from_status`). What it
missed is the other thing the same word means: an agent that started its tests
in the background, said it would wait for them, and carries on when they
finish. For that session the row read `finished`, a notification went out, and
a minute later it was working again, sometimes several times in one piece of
work. It was reported from live use, with the pane's own footer saying
`1 shell still running` beside a row that said the session was done.

Measured on CLI 2.1.294 by logging a session's own `sessions/<pid>.json` every
50 ms across turns that left background commands running:

- **The file says `shell` and nothing more.** With two commands alive and with
  one, it is the same file apart from its two timestamps: no count, no list,
  no task id.
- **The transcript has both ends.** The result of the `Bash` call that started
  the command carries `toolUseResult.backgroundTaskId`, and when the command
  stops the CLI enqueues a `<task-notification>` naming that id: `completed`
  for one that ran out, `failed` for one killed from outside. That is the shape
  a background agent already has, one field over, and the same reader counts
  it (`TranscriptProbe::background_shells`).
- **There is no `idle` in between.** The file goes from `shell` straight to
  `busy`, about 10 ms after the notification is written, when a command ends
  with others alive and when the last one ends. Every command ending wakes the
  agent.
- **Nothing tells a test run from a dev server.** Both are a `Bash` call with
  `run_in_background`, and the records are the same. This one is read off the
  shape of the launch record; a command that never ends was not left running
  to watch.

So there are three rules, and each follows from one of those.

**The status file decides whether, the transcript says how many**
(`rail_state::background_shell_count`). A count from the transcript alone is
not reported: it keeps counting a command whose end it never recorded. And
with the file's word the count is at least one, because the transcript reader
sees a window of the file and a dev server started before it is not in it.
The count lives on the session's record, is rewritten by every pass from that
pass's own reading, and is zero for any reading that cannot say. A command
that ended and an agent process that is gone both take it down on the next
pass, the second because the status file of a process that is not running is
never opened. It is a property of an idle session: under any other word it is
reported as zero.

**In the Overview such a session is in Working, and its dot stays idle.** The
Overview first read only the session's state, so the row went to Idle with
nothing to tell it from an agent at rest, while the rail beside it said
`idle · 1 shell`. A session that is idle for a day leaves the Overview, so a
background command that never ended (a wait loop for a file that never came,
seen running for more than a day) was not shown anywhere in it. Working is
where it belongs because of what it asks of a person: nothing yet, and it is
not done. A section of its own would be a fifth heading that asks the same
thing as Working, and the row would move between them each time the agent
woke. It keeps the rail's order like every row of Working, and says
`idle · 1 shell · 6 min`, the time counted from the end of the turn. In a
coordinator's summary it counts as working. The thin rail's project dot does
not change: the state is still idle.

### What each colour means

Four hues carry state, and each means one thing:

| role | hue | means |
|---|---|---|
| `attention` | amber | waiting for you; a usage limit about to run out; in Settings, something that needs you to act |
| `accent` | green | working; and on, here, active elsewhere in the app |
| `agent_error` | red | failed; an action that cannot be undone |
| `faint` | grey | idle, `starting` |

**Working was amber and waiting was the accent, and they were swapped.** The
rule the old scheme stood on is right and is kept: the colour that means
"something is waiting for me" can only say so while it is spent on nothing
else. A count of the interface showed the accent could never be that colour. It
meant twelve things - a waiting agent, an unread result, the focused pane's
border, the focused rail row, the row selected by keyboard, a switch that is
on, a zoomed pane, a pinned session, a project with a repository, a dev server
found, an agent in a pane, a list loading - and ten of the twelve say "on,
here, going". Pulling those ten out of the accent was the expensive direction.
Amber had six meanings and four were incidental, so amber was the hue that
could be emptied: the linked-worktree label, the `+ worktree` button, the
search marks on the scrollbar and the "Enter queues" note all went neutral.
What is left on it is a waiting agent and a limit about to run out, which is
the same request. Passages below that were written before the swap say "the
accent" where they mean this hue; the argument in them is unchanged.

It is also the scheme a person arrives with: green is going, amber is look
here, red is broken. Red for waiting was considered and refused, because a
failed session has to stand above a waiting one.

**Focus and selection are neutral.** With the accent meaning an agent at work,
an accent border on the focused pane and an accent bar on its rail row put two
greens that say different things on one row. Focus is said by brightness: the
pane's border, the rail row's fill and bar, and the keyboard-selected row in
the launcher and the palette.

**The ring of an unread result stays in the accent.** In the attention hue it
would light on every finished turn and the hue would stop meaning "come here".
An unread result is news, not a request; the ring, the word `finished` and its
row in the Overview already say it. Shape tells it from a working dot: filled is
going, hollow is done. For the same reason the title bar's chip tints its pill
only for a failure. A waiting session is a filled attention dot on the neutral
pill and an unread result a ring in the accent.

**`running` stays grey in a folded project's tally.** The tally answers "is
there something here for me", and a working session needs nobody.

**A session that has gone quiet says so in a word, not a colour.** A working
session whose agent has not been heard from for as long as the "may be stuck"
notification waits shows `no activity 14m` where its agent's name was, in the
rail and in the pane header, in a plain tone. The dot stays the colour of a
working agent: it has not failed, and the app does not know what it is waiting
on, so a colour of its own would turn a guess into a state. The minutes are
written by the sweep that sends the notification, so the two cannot disagree
about when a session went quiet. The word is "activity", the notification's
own, and not "output": what is measured is how long the agent has reported
nothing, and a long build can be printing the whole time. The sweep runs every
thirty seconds, so the word can outlast the silence by that much.

**Stop is a neutral hollow square.** It interrupts a turn and destroys nothing,
so it is not the red of an irreversible action, and red beside a working
agent's green dot read as an error.

**It is not `running`, and it is not a sixth status word.** The row and the
header say `idle · 1 shell` with the idle dot, where the header had `idle` and
the rail row had the agent's name. `idle` is in the idle tone; the count is in
the colour of `running`. It was first drawn all in the idle tone and was
reported as too pale to notice: the row read as a session with nothing going
on. The CLI's own status line colours its `1 shell` for a dev server and a
test run alike, because the count is a fact beside the state, not a state. A
neutral step brighter was tried first and was still too quiet. The count takes
the colour of something running, because a command is running; what keeps it
from reading as a working agent is that the dot and the word `idle` do not
change. A session with a dev server keeps that one coloured word for as long as
the server lives, which cost something while running was amber and costs
nothing now that it is the accent, a hue that asks for nobody. `running` would
bring back the dev server that holds a session busy for ever, which is what another
product shipped when it read this word as work. `waiting` is taken: it means a
person is being waited on. The word the CLI itself uses is `shell`, so the row
uses it. A folded project's tally does not count such a session: it is idle,
and the tally has no word for idle.

**The end of the turn is held, not announced and not dropped**
(`agent_state_pass::ShellWait`). When a run ends beside a command started
during that run, no mark is set and no notification is sent. Then one of three
things happens:

- the agent wakes: nothing was announced, and the run clock goes back to where
  the held turn began. It is one run. Without that, the answer after a
  ten-minute test run would be a four-second run under the notification floor
  and would never be announced at all;
- the session is read idle with no command left for `RUN_END_CONFIRM`: the end
  is announced then. This is the agent that did not wake, which the
  measurement says should not happen and a killed process can still produce;
- the command is still alive after two minutes (`SHELL_HOLD`): the end is
  announced once, and the notification says `1 shell still running`. This is
  the dev server, and it is why the hold has an end. Somebody who asked for a
  server and walked away has to hear that the agent finished.

Two minutes is chosen, not measured, and it is the price of having no sign to
tell the two cases apart: a test run longer than that is announced early, with
the text saying a command is still running, and announced again when the agent
finishes. A command that was already alive the last time the session sat idle
is not waited on at all, so one dev server does not delay every finish after
it.

The count of ended runs is not held. A turn that ended is counted when it
ends, for the reason in the next section.

Three things are not covered. Codex 0.158 can leave a command running past its
turn, and whether its rollout records the two ends has not been measured, so
for Codex and for every other agent nothing here applies and a turn's end is
announced as before. `shell` has not been observed on a CLI newer than
2.1.294, or on Windows or Linux. And an agent that is alive but has stopped
writing its file keeps whatever word it wrote last, which is the exposure
every word in that file has.

What would re-open the hold: a field in the status file or the launch record
that says the agent is waiting on a command. With that, the waiting case reads
as `running`, the dev server as plain `idle`, and the two-minute guess goes.


## A question before the first prompt

**An agent can stop on a question before anything speaks for it, and the row
said `idle`.** Claude Code asks whether the folder is trusted before it writes
its status file. Codex asks the same, and on other days asks which settings its
background server should restart with, before it has a rollout or has sent a
hook frame. All of the sources above are silent at that moment, so the session
read `idle`, source `none`, with a person being waited on. A session opened by
another session stood there until somebody looked at the pane, and the session
that opened it was told its prompt had been taken.

**The fourth source is the pane's own terminal, and it reads two modes, never
the screen.** `agent_state::asks_before_taking_text` wants four things, each of
them positive:

- the agent is one whose cursor was measured to mean this
  (`TerminalAgent::cursor_marks_text_entry`: Claude Code and Codex);
- its own process is under the pane, so this is not a shell;
- it has asked for bracketed paste, so an interface has taken the terminal
  over, and it hides the text cursor, so that interface has no place to type
  (`TextEntry::Closed`);
- the pane has printed nothing for `QUESTION_STANDS`, four seconds, so this is
  not a screen on its way to another one.

Measured on macOS in a pane without the keyboard and in a session with no pane:
Claude Code 2.1.296 hides the cursor on its trust question and shows it on the
input line, for a fresh session and for a resumed 38 MB one; Codex 0.158 hides
it on its trust question and on its background-server question and shows it on
the input line. Neither was seen with the cursor hidden for a whole pass on its
way to the input line, and Codex repaints its input line for about fifteen
seconds after launch with the cursor shown throughout.

**Why this is not reading silence.** A still counter says nothing, and the byte
counter above is forbidden from reading it as a wait. This source does not read
the counter that way either: the claim is the hidden cursor on a live
interface, which is something the agent did, and stillness only rules out a
screen that is still being drawn. It is the same shape as the rule for an open
`Write` call: a positive fact, plus enough time for the innocent explanation to
have passed.

**Why not the text.** Matching what the question says was the other candidate
and it is the one this project left behind: a list of known wordings is a
contract with every vendor's next release. The second Codex question above was
found while measuring the first, and no list would have had it. The modes are
what the program sets for its own drawing, so they are owed to nobody.

**It is ranked last and takes back only what it put up**
(`agent_state_pass::deposit_terminal_question`). It speaks only where neither
the detector nor a hook does, writes only over `idle`, and withdraws to `idle`
when any of the four facts stops holding - the person answered, the screen
moved. Once the status file appears or a frame arrives, the status is that
source's. So for Claude Code it covers the seconds before the input line, and
for Codex the time before its first prompt. A Codex with no hook frames at all
keeps it for the life of the session, which also catches an approval prompt in
the middle of a turn there.

**The wait is announced once, by the pass, with no words.** There is nothing to
quote: the question is on the agent's screen and nowhere else, so the
notification names the session and `message` stays empty.

**It is on the lowest tier and is still returned as a wait.** The source is
`terminal`, tier `T3`: it says a person is needed now and nothing about a turn.
`wait --until turn-end` used to refuse `T3` before it looked at the word, which
would have told a caller "no turn signal" about a session standing on a
question. The wait now returns `waiting` first, on any tier.

**Closing such a session loses no turn.** `surface.close` refuses a session
that is `running` or `waiting` unless the caller says the turn may be stopped,
and stopping needs a key that is known for one agent only. A question before
the first prompt is no turn (`orchestration::closing_loses_a_turn`), so the
session that opened it can close it.

What is not covered: the other fourteen agents, whose cursors nobody has
measured, and Windows and Linux, where neither agent was run for this. An agent
that hides the terminal's cursor and draws its own would read as asking for the
whole of its life, which is why the list is filled from measurement. What would
re-open the rule is either agent showing a still screen with a hidden cursor
that is not a question: a splash that waits for nothing, or an input line whose
cursor it draws itself.


## What a script is told

**`surface.status` carries the rail's own word, beside the hook's.** It used to
answer from the hook's session table alone, and that is the weaker of the two
sources by the argument above: during a permission ask the hook says `thinking`
and the detector says `waiting`. A script that waited on the hook's word made
the mistake the rail was built to stop making. So the response has a `rail`
object - the five status words, who decided (`detector`, `hook`, `pty_flow`,
`none`), and a tier derived from that. The older fields are unchanged and still
say what the hook said, because scripts are written against them.

**The tier is the source, not the agent.** `T1` is the agent's own file, `T2`
is a hook, `T3` is the byte counter or nothing. It is read off
`Thread::detector_read_at` and `Thread::hook_has_spoken` at the moment of the
call, so a surface that loses its better source reports the lower tier the next
time it is asked. A fresh Codex session is `T3` until its first prompt: nothing
speaks for it before then, and saying otherwise would be a claim about a
reader that has no file yet.

**`runs_ended` is counted where the run clock is emptied**, in the state pass
for the surfaces the detector reads and in the `ai.stop` handler for the rest.
That is the same decision that leads to the row's unread mark, and it is one
decision on purpose: a script waiting on the count and a person reading the
rail must not be able to disagree about whether a run ended. The count is
wider than the mark in two ways, and both follow from what each is for. The
mark is news for a reader, so a run that ended on screen leaves none; the run
still ended, and it is counted. An interrupted turn is not news either, and it
is counted for the same reason: a script waiting for that turn would otherwise
wait for its timeout.

**A turn that ended beside a background command is counted, and the script
is told about the command.** The person's notification is held in that case
and the count is not, on purpose. A count that waited for a dev server would
never move, and `wait --until turn-end` would run to its timeout for every
caller that had started one. So the default wait still returns at the end of
the turn, and `rail.background_shells` says how many commands the session
left running. A caller that knows it handed over work with tests in it asks
for `--settled`, which returns only when a run has ended and the session is
idle with that number at zero. The cost is on the caller that asks: with a
command that never ends, `--settled` ends on its timeout. That timeout is
reported as `unsettled` (exit 11), not `timeout` (exit 4). A lead session
waited on a worker with `--settled` in a loop that retried on exit 4; the
worker had ended its turn beside two polling loops waiting for a line its
check never wrote, and the lead waited all night, because a plain timeout
reads as "still at work" and the right answer to that is to wait again. The
`surface.rail`
event is sent when the number changes, because a caller waiting to settle is
watching for exactly that and the status word does not move.

**A surface only the byte counter speaks for has no count.** Its `running` is
taken down by output stopping, and output stopping says nothing about a turn:
an agent thinking, an agent waiting for a person and an agent that has finished
are all silent. Counting that as an ended run would hand a script the negative
signal the rail itself refuses to read.

**A turn too short to be seen running is counted from the agent's own record.**
`run_ended` reports only a run the pass watched begin, which is right for a
mark and a notification, and leaves a turn that starts and ends between two
samples with no trace at all. For a script that is a wait that never returns.
The file still records the end: Claude Code's closing `assistant` record has a
`uuid`, and Codex's `task_complete` and `turn_aborted` carry a `turn_id`. The
probe reports the newest one, and when it moves while the status stays `idle`
for `RUN_END_CONFIRM`, the run is counted. The same span as a watched finish,
for the same reason: a working session reads `idle` for about a second when a
background task ends, and its previous turn may have just written a closing
record. Nothing else follows from this count - no mark and no notification.
Those stay with runs somebody could have been waiting on.

Two details keep the two counters from counting one run twice. A marker
already on disk when the surface is first seen is adopted, not counted: it is a
turn that ended before anybody was watching. And a marker that moves within the
span after a watched run ended belongs to that run, because the status can
settle a moment before the record lands.

**Claude Code's marker costs a second read, taken only when it can matter.**
The status file answers first, and when it does the transcript is not read. So
the marker is fetched separately, only while the status says the turn is over,
and only when the file's length has changed since the last read. An idle
session's transcript does not grow, so an idle surface costs one `stat` per
pass.

**The `surface.rail` event is published from one function, and never from
rendering.** `publish_rail_changes` compares each surface's status word and
count against what it last published, and it runs after the state pass and
after every `ai.*` frame. It compares rather than being told, because the
status is written from many places and a publisher that trusts each of them to
report its change is one that some future writer forgets. It is kept out of the
frame loop for the reason the attention edge is kept out of it above: a
minimised or covered window draws nothing while the pass and the hooks keep
running, so an event tied to a frame would go quiet exactly when a script is
the only one watching.

**A terminal with no agent record still has a rail when a hook has spoken for
it.** An agent typed into a shell pane, or started by `workspace.up`, reports
through hook frames routed to the project rather than to a session record. Its
status is the hook session's, its count is kept per surface (the session entry
is dropped a few seconds after a turn ends), and its tier is `T2`. A shell no
hook has reported from has `rail: null`.

**`wait --until turn-end` refuses a surface on the lowest tier instead of
waiting on it**, unless that surface is waiting for a person, which is
returned first on any tier. Nothing that speaks for such a surface can say a
turn ended, so the only thing a wait could return on is output stopping - the
same reading the rail refuses for itself. It gives the surface ten seconds first, because a
session's first hook frame arrives with its first prompt and a wait issued
right after a prompt can be looking at a surface that has not been spoken for
yet. A surface that had a better source earlier in the same wait and lost it
is refused at once. And waiting for a person is returned to the caller with
its own exit code and never waited through by default: it is the middle of a
run, and the one thing a script must not do with it is carry on as if the
agent had answered. A turn that was stopped is returned the same way and for
the same reason, as `interrupted` with exit 10: it ended, the agent is idle,
and there is no answer. It was `finished` and exit 0 at first, with the word
only under `rail.last_outcome`; a caller waiting on a session whose turn a
person stopped by hand then went on to read an answer that was not there, or
the one from the turn before.

**A session's opening prompt has a fate, and the caller is told it.**
`surface.add_agent` answers at once; the prompt is written seconds later, when
the agent is there to read it, and was dropped with a line in the log when it
never was. The caller had exit `0` either way. For Codex "never" was every
time: the prompt waited for the agent's own file or a hook frame, and Codex
produces neither before its first prompt, so the wait was for a sign that
could only follow the thing waiting. Found by opening a Codex session with a
prompt in a folder it already trusted and watching the input line stay empty.

`orchestration::opening_prompt_step` now lets the prompt go on either of two
signs: something speaks for the agent, as before, or - for the two agents
whose cursor was measured - the agent's process is under the pane and its
interface shows a text cursor. The process is what keeps the prompt out of a
shell, which shows a cursor and takes pastes too. A session that is `waiting`
is given up on at once and the prompt is **not kept for later**: text that
appears in a pane minutes after it was sent, when somebody finally answers
the question, is a surprise to whoever is typing there by then. The caller
sends it again when the person has answered.

What became of it is `rail.opening_prompt` (`pending`, `written`,
`submitted`, `not_written` with a reason), and `splitlane add` waits for it
and exits `5` for a question and `7` when no agent was there. An agent that
is neither of the two measured ones and has no hook reporting still gets
`no_agent`, which is what happened to it before, said aloud.

**For Claude Code a submitted opening prompt goes in with the launch, and
what one session sends another is typed.** Found when a session opened with a
task did nothing and answered "this whole message is pasted text from an
agent session, there is no text of your own beside it". Claude Code marks a
paste for the model as text that may not be the person's, and the line this
app puts in front of a prompt one session writes into another says the same
in other words. Measured on 2.1.296 with one task - an edit, a test, a commit,
a push - a fresh folder and a fresh session each time: pasted with the line,
two of four sessions did nothing at all and one did the work and declined the
push; pasted with the line reworded, two of three did nothing; pasted with no
line, given as a launch argument with the line, and typed with the line, every
session did all of it (two, three and two runs). So neither the line nor the
paste does it alone, rewording the line does not help, and the line stays
because it is true.

The argument is not typed into the pane's shell. The app leaves the text in a
file only the user can read (`runtime_paths::opening_prompt_dir`, exported
as `SPLITLANE_PROMPT_DIR`) and types a key of hex digits; the agent's shim
swaps the key for the text and removes the file. The missing file is the
receipt, and `orchestration::await_prompt_collected` counts it once the
agent's process is seen under the pane as well: the shim removes the file
before it starts the agent, and an agent can fail to start. The file is
written off the main thread while the launch command is already on its way,
so it is moved into place whole and the shim waits half a second for it.
A prompt that is not to be submitted is still written into the input line,
and so is every prompt on Windows, where an agent installed from npm starts
through a `.cmd` wrapper that does not carry a line break in an argument.

Given this way the prompt survives a question the agent asks first: Claude
Code shows "Is this a project you trust?" and on "yes" runs the text as its
first turn. So `opening_prompt` is `submitted` while the row says `waiting`,
and here the caller must **not** send the task again. The rule above - not
kept for later - still holds for a prompt written into the input line.

Typing (`TerminalView::type_text`) sends each line break as a line feed,
which Claude Code's input line reads as a new line and not as Enter, a tab as
spaces, and no other control character. Measured with a message of 75 lines,
with lines starting `/` and `@name` in the text: it arrived as one message,
whole. `@name` attaches the file of that name, as it does for a person
typing. Only what a session writes is typed; a script's `send` is unchanged.
And only in front of the agent (`orchestration::typed_text_is_safe`): what
is left in a pane when its agent has gone is a shell, where a typed line
feed runs the line before it, so without the agent's process under the pane
and its interface up the text is pasted as before. Not on Windows, where
what a line feed written to a console reaches the agent as was not measured.
Codex and the other agents were not measured and are pasted to as before.

**The last answer is read by the CLI, from the agent's own file, never from
scrollback.** `surface.status` says where the conversation is (`rail.agent`,
`rail.session_id`, `rail.cwd`) and `splitlane answer` opens it with the same
reader "Copy the last answer" uses. The server does not read it: a transcript
can be tens of megabytes, the server answers on the thread that draws the
window, and its dispatcher gives a request five seconds. Scrollback is not a
fallback, because a full-screen agent keeps none - an answer guessed from the
current screen is a statement about another session with nothing behind it.
An agent this build has no reader for gets a refusal that says so.

**`answer` reads the answer to the newest prompt, not the last answer in the
file**, and the difference was found on a live session. "Copy the last answer"
wants the last answer the session ever gave. A script that sent a prompt and
waited for the turn wants the answer to that prompt, and the two differ exactly
when the turn produced none: a person pressed Esc while the agent was asking a
question, the count of ended runs moved, and the read handed back the previous
turn's answer as this one's. So the script's read
(`claude_sessions::read_newest_turn_answer`) drops what it has collected at
every prompt a person wrote and at every interrupt, and stops widening its
window once it has seen the newest prompt. A tool result, a local command, a
background task's notification and a subagent's record are `user` records too,
and none of them is a person asking something new.

Codex gets a reader of its own (`codex_state::read_last_answer`). A turn's
answer is `task_complete.last_agent_message`; when that is `null`, the last
assistant message of the **same** turn stands in, and a message from an
earlier turn never does. A turn that ended in an error reports the error, and
an aborted turn reports that it was aborted: in both cases the answer before
it belongs to another turn and offering it would be answering a different
question. While the rail says a turn is running or waiting, no answer is
offered at all, for the same reason.


**The window hands the rail to the session host, and the host only keeps
it.** A session in the host outlives the window, and so does the question
`splitlane ps` asks about it. Deciding the word needs everything above - the
status files, the hooks, the transcripts, the binding of a session to its pane -
and all of that is in the window. Moving it into the host is a project of its
own. What the host can do cheaply is remember. So every time `publish_rail_changes`
runs, a surface whose session is in the host and whose `rail` object changed
sends that object over its own connection (`publish_state`), with the surface id,
its name and the project's title. The host stores it and returns it from
`list`, with the one fact only the host has: whether the connection that sent it
is still open. The window quitting or dying closes it, and the state is then
marked as nobody's. With the window gone, the CLI answers `ps`, `status` and
`answer` from that store and says how old it is. It does not try to bring the
state up to date: a word nobody decided is worse than an old word with its age.

**With the window closed, the program's own report is the one thing that moves
the state forward.** Everything above says why the window decides nothing on
an OSC 7501 report. The window is not there to decide anything, though. The
session host already reads the reports, since it answers the program's
question about them, so it keeps the newest root record and counts a `done`,
`idle` or `error` that follows `working` or `blocked` as a turn that ended. The
CLI takes a report newer than the window's last state over that state, adds the
turns counted since the window published, and marks the result
`source: "program_report"`. `wait --until turn-end` waits on that source,
though it is on the lowest tier, because unlike the byte counter it can say
that a turn ended. The four reasons above still stand: the result is labelled
as the program's claim, and a question asked in plain text at the end of a turn
reads as `done`.

A surface that loses its rail - the agent exited and left a shell - sends
`null`, which withdraws the state. Without it the host would go on saying the
agent was working for as long as the shell lived.

## How long a session has been in its status

**The time is taken by observing the status, not by its writers.**
`Thread::status` has some twenty writers: the detector pass, hook frames, the
launch path, exit handling. None of them dates what it writes, and a date set
in each of them would be a rule kept in twenty places and missed in the next
one. So `Thread::status_mark` holds the status as last seen and when it was
entered. `observe_status_changes` compares it with `status` and restamps on a
change. It runs after every detector pass and once a frame, across every
project, not only the open one. The pass is there because a window nobody looks
at may not draw for a while, and a wait has to be dated from when it began, not
from when somebody looked. A change is dated at most one pass late, which is
finer than anything shown with it.

A whole run can begin and end between two looks: a short turn in a window that
is not drawing. The status alone would then look as if it never moved, and the
session would keep the idle date from before the run. So the mark also keeps
the run count (`RailRecord::runs_ended`), and a run that ended unseen still
starts a new idle period.

Until a change has been observed, `status_since_secs` returns nothing rather
than the old date. The old date belongs to the old status, and a reader should
take "nothing" as "just now".

**Only the idle date survives a restart** (`idle_since` in the session file).
Without it, every idle session would be dated from the moment the window came
back, and a session left a week ago would look as fresh as one that finished a
minute before the quit. A session that was running or waiting at the quit
comes back idle from the restore, not idle since its run began. The waits and
runs it had were in a process that is gone.
A date from the future or from before 1970 is replaced with the time of the
restore. Such a date comes from a hand-edited file or a clock that was wrong,
and "now" is the safe side: a session is never taken off a list early.

## `Thread::finished_unseen`, the Activity chip, and the popover

The popover this section describes was replaced by the Overview (see
"The Overview" below). The chip, the mark and its two levels are as written
here; what is said about the popover's title, sections and empty state is the
reasoning it was built on, kept because the Overview inherits it.

**`Thread::finished_unseen` is the read/unread axis, and it is not a sixth
status word.** The five status words all answer *what is this session doing*.
Whether **you** have looked since a run ended is a different property: it is
orthogonal to all five, clears itself by being read, and so can be added without
touching the vocabulary or spending the accent. The dot goes to `idle`
immediately and honestly. The row additionally reads as unseen: the **name keeps
full brightness** (`ui.text`, the way an unread row does), and the meta slot
carries the news in plain mono (`surface_row_news`), replacing what the session
*is* until it has been read.

**The slot names how the run ended, not that it ended.** `finished` was never a
claim that a run reached its end; it names an outcome the reader has not seen
yet. When that outcome is a failure, its name is `failed`, drawn in
`agent_error` rather than the news tone, and the chip and the row then agree by
construction rather than by coincidence. Any terminal word the scale grows later
lands in this slot with no further decision. Showing **no word** for a failure
was the other candidate. It was rejected because the red dot would then carry
the whole message alone, and every coloured signal in this interface has a word
beside it.

**The word clears on being read, while the dot does not.** Unread-ness is about
the reader and ends when they look; failure is about the session and survives
being looked at. The mark is set only where a run ended **out of sight** - a run
that finished under the reader's eyes is not news - and by both sources: the
detector for the two agents it reads, and the `ai.stop` handler for the other
fourteen. **The mark is not bounded by the duration floor, and the notification
is.** A word on a row interrupts nobody, so a four-second run that ended out of
sight is still news the rail can hold.

**The mark has two levels, and different things clear them**
(`FinishedMark::acknowledged`). A fresh mark is *not acknowledged*: the reader
has not seen even the list, and that is what puts the chip on its accent rung.
Opening the attention popover **lowers** every mark it lists to the quiet level
(`acknowledge_unseen_marks`): known, not collected. Two things take a mark away:

- the surface actually coming up in a pane (`clear_unseen_marks_on_screen`, run
  once a frame from `sync_surface_facts` over the panes of the active container);
- a click on the mark's own popover row, which clears **that** mark and
  deliberately not its neighbours (`clear_unseen_mark`).

Clearing on the rail row's click would cover one of the ways a surface comes on
screen and miss the palette, `⌥⇥` and a drag onto a pane. There are several
doors and one rule, and the rule belongs where the seeing happens.

**The sticky thing is the quiet mark, not the shout.** An earlier design cleared
every mark when the popover opened. Keeping the quiet mark avoids two failures at
once. The first is a ritual walk through the panes to buy silence, which would
devalue the word "read". The second is desensitisation: a chip that is always
hot is not a chip. Because opening no longer clears anything, the popover's
finished section is a live query over the marks rather than a snapshot taken on
open.

**The news tone is `text_tertiary`, and the reason is a measurement.** Against
the rail, `dim` is 4.01 : 1 and `faint` (what the news replaces) is 3.17 - a
**1.27 : 1** step, which the eye cannot compare. With `dim`, the word's
"one step brighter" had no step in it, and the whole mark rested on the name's
brightness and on the word simply being different. `text_tertiary` puts the step
at 2.19 : 1, the same size as the name's own step (`text` over `text_tertiary`,
2.15): two carriers of one magnitude, neither borrowing the accent. The
objection is real and does not decide it: `text_tertiary` is an ordinary row's
*name* colour, but the word sits in a different column, in mono at `HINT`, and
clears itself, so the column reads loud only for as long as there is news in it.
If one of the two carriers ever has to go, **keep the word**: a different word is
legible at any brightness, which is what the measurement showed.

**The same mistake happened in the popover.** The finished row's name shipped as
`ui.dim`, which is **3.50 : 1** on `overlay` - under the 4.5 : 1 floor for the one
thing in that row you click - and **1.27 : 1** from the `faint` timestamp beside
it. That is the incomparable pair again, so the row read as a single grey wash
rather than a name followed by a time. It was reported from live use as "rather
washed out" and measured afterwards. `text_tertiary` is 6.06, a comparable 2.20
from the timestamp and a full 2.15 below the waiting section's own `text`, so the
rank between the two sections survives and the row is legible.

**Port colours by token name, not by nearest colour.** The design prototypes'
grey ladder and the app's diverge in the middle, and the names do not line up:
prototype `dim #9aa0a8` is app `text_tertiary`, prototype `muted #71767f` is app
`dim`, and prototype `faint #61666e` is app `faint`. Reading a token name off a
prototype and writing the same name here is therefore off by one step, silently,
and this codebase has shipped that off-by-one in both directions. **`muted
#8b9098` is a service step: never port a value into it.** The app's `muted` has
no counterpart in the prototype ladder at all, so a value that lands there during
a translation landed there by accident - which is how the chip once shipped one
step brighter than designed. A prototype value with no named counterpart here is
a question, not a rounding. The step stays for cases this app needs, but no
translation may choose it.

**A folded project draws no session rows**, so its group row carries a tally in
plain text - `1 failed · 1 running · 2 finished` - before the count badge, and
only while collapsed (`folded_project_tally_words`). A window-wide counter can
never provide this: the useful fact is not "three things happened", it is
*which project*. A collapsed group answers for rows it is not drawing, and it
states what is true *now*, disappearing when it stops being true, which is what
separates it from a mark that fades on a timer.

**The row's three words are two kinds.** `finished` is a **news** tally: it
counts sessions the reader has not looked at and disappears when they do.
`running` and `failed` are **state** tallies, so a folded row keeps saying
`1 failed` after it stops saying `1 finished`. That is the row behaving like the
rail rows it stands for: the word clears, the state stays. The order and tones
are deliberate:

- **`failed` leads**, in `agent_error`. The row reads left to right in triage
  order, and somebody scanning a column of folded projects for trouble should
  find it in a fixed position rather than after a variable-width `running`
  tally.
- **`running` is `faint`, one step under `finished`'s `text_tertiary`.** Work in
  progress is a state and a finished run is unread news, and news outranks a
  state.
- **`Starting` is not counted.** It claims nothing by design, and a tally is a
  claim.
- **The tallies may not overlap.** A failed unread session's news word *is*
  `failed`, so `finished` counts only unread sessions that did not fail. One
  session may never occupy two of the three words, or the row would overstate
  the project. `FoldedTally` holds this in general: each session lands on its
  highest word - `failed`, then `running`, then unread `finished` - so an
  unread session that is running again is `running` only. A folded project
  group counts with the same function and adds `waiting` above `running`.

**The popover has a quieter lower section under a rule**: `N finished while you
were away` in `dim` mono, rows in `text_tertiary`, each with `finished 4m ago`
as **text** in `faint`. That text is the honest version of a cooling dot, which
was refused: a mark that fades on a timer is an event again, lost on anyone who
looked away for longer than the fuse, and 40 seconds of cooling cannot be told
apart from four minutes. Unseen-until-read has no fuse.

**The chip was on screen whenever the popover had something to say** - the
rule until it became "whenever an agent session is open", for the reasons in
the next section. When the chip appeared only for `waiting > 0`, news
on the rows had **no entrance from the top**: three runs finishing out of sight
left the title bar empty, and the only trace was a word on rail rows that scroll
and that a folded project does not draw at all. It was reported from live use as
"with several projects it is impossible to keep track". `waiting::chip_state` is
the one decision, **and `waiting::chip_body` is the one drawing**, so the title
bar and the system-frame toolbar cannot disagree about when the chip exists,
what it says, or how loudly. Separate drawings held only while the one shared
thing was *whether* the chip existed; with rungs, two dot shapes and a movement,
three axes duplicated across two files are three ways to drift. Each frame keeps
its own geometry (height and dot size), its own element id and its own tooltip,
which is what genuinely differs.

**The chip is a status and the row beside it is controls, so there are levels,
not two categories.** Drawing the chip level with `Add pane` and `Files` - same
tone, same fill, same border - fixed its brightness and erased the line between a
*state of the system* and a *button*. The failure mode this app actually has is
not a missed question (an idle agent reasserts itself by standing still) but a
**pile of unread results**, which grows invisibly while it is drawn like
navigation.

**Same pill, same dot, same position - one step down.** The dot appears on every
chip state: it says these are the same kind of thing, and hue carries the rank,
so the reader gets a scale rather than categories. The pill shape, against the
buttons' rounded rectangle, is the only difference in silhouette, and it is the
row's one shape rule: status versus command. Every state opens the same
destination, so there is one thing to learn to click. Hover uses the **shared**
`border_hover`, deliberately not a softer one: a softer hover would be one more
carrier spending the brightness axis, and hover answers *is this clickable?*,
which the chip is - it opens the Overview.

**The scale is built on read / unread, not waiting / finished.** A scale of
`error > waiting > finished > running > idle`, with an uncollected result at the
bottom, drew this app's main failure mode - a pile of results nobody has
collected - quieter than everything else. The argument that moved it, and the one
the decision stands or falls on:

> A waiting agent is standing because it needs an answer; a finished one is
> standing because nobody has accepted its result. "Just done" would assume an
> agent's output can be trusted unread; an uncollected finish is unchecked work,
> not a closed task. One thing holds both, and one action releases both.

What the chip says, in `waiting::chip_state`:

```
failed          error text  · error dot (filled)  · error fill  · error border
unacknowledged  text tone   · attention dot, or    · tinted fill · neutral border
                              an accent ring
quiet           dim text    · dim dot             · tinted fill · neutral border
buttons         text tone   · no dot              · surf fill   · button border
```

**Tone carries the rung; the dot's shape carries the kind.** Filled means the
session is standing by itself and wants something (waiting, or fallen over).
Hollow means there is something here to accept. That reuses the shape `starting`
already draws instead of spending brightness, which is the axis this interface
uses for rank and legibility. If a ring ever fails to read on some renderer, the
stated fallback is **size rather than fill**: filled 6px against filled 4px,
worse but legible anywhere. The 1.5px border is a floor, because it is the first
thing rounding eats.

**`running` is not on the scale at all.** That follows from the argument rather
than being an omission: a running session is not standing and needs nobody - it
is the one thing on screen that moves by itself. It stays plain text in the
rail.

**`failed` is its own rung, above waiting**, with a filled dot in `agent_error`,
the role the rail's failed dot uses. Its pill takes that hue through the same two
blends `accent_surface` and `accent_border` use (`UiColors::tinted_surface` /
`tinted_border`), so the top rung cannot drift from the one below it. The accent
deliberately does not sit at the top of the brightness range, so that red has
somewhere to go. The objection - "everything else clears by being read, and an
error that vanishes when glanced at is wrong" - is answered, not waived:
**nothing on the reading axis clears a failure.** It goes when the session moves
on. It does displace waiting in the chip, which is the point, and the popover
lists all three sections in the same order.

**Every value in the chip is a role.** *A hex literal in a spec is a bug report
about a missing role, never a value to ship* - in this codebase most of all,
where a hard-coded colour is one no theme can reach. A version of the chip
measured in contrast ratios off a screenshot shipped seven literals. Six sat
1.01-1.08 : 1 from an existing role, below the step the eye cannot resolve, and
are now those roles: `subtle` fill, `text_tertiary` text, `dim` dot,
`border_hover` hover. The seventh is the one place the dark and light prototypes
named **different** roles - `border_strong` in dark, `border` in light - and
`UiColors` writes one name, so it cannot be both. It is `border_strong`, because
that is the only single role that keeps the chip's edge as visible on its own
fill as a button's is on its own. The chip sits on `subtle` and a button on
`overlay`, so the chip measures 1.180 : 1 against the button's 1.173 in dark, and
1.408 against 1.505 in light, where plain `border` would give 1.246.

**The popover is named `Activity`; the title names the surface and the sections
name the facts.** `Waiting for you` as a title stops being true the moment the
chip can open the popover with nothing waiting, so it is a section heading
instead (`N waiting for you`), where it is always true. The subtitle is a summary
(`1 failed · 2 waiting · 3 finished`, or `nothing waiting`). The name is not
`Attention queue`: that is the internal name, half of what is here makes no claim
on attention, and "queue" promises an order to work through.

**The empty state defines rather than denies:**

```
Nothing in Activity
Failed, waiting and unread runs appear here.
```

Three absences cannot be denied in one clause, and denying them in three
("nothing failed, nobody waiting, everything collected") makes the reader audit a
list at the exact moment there is nothing to audit. An empty surface is the one
place where naming what it *holds* is not redundant. The sentence is true of all
three memberships by construction, because that list **is** the membership rule.
It introduces no new term, it is true whether the reader watched the last row
clear or opened an empty popover, and it is read by somebody who is by definition
not in a hurry. It replaced `No agent is waiting for you`, which did not lie but
answered about one of three memberships in the app's most authoritative voice.
Two things go with it: the header count is dropped (the body already says it, and
one popover may not say it twice in two phrasings), and the `⌥⇥` footer is
**hidden** rather than reworded, because with nothing to cycle the honest version
of that line is no line.

**Triage lives in the sort order**: a run that fell over, then agents holding a
question, then results nobody has collected - `1 run failed`, `N waiting for
you`, `N finished while you were away`, each with a rule above it. Outside, the
chip answers *is anything standing?*; inside, the list answers *where do I
start?* It is one list in three sections, not three lists (`QueueKind` orders
`sort_rows`), so the arrows and `enter` walk every row and a click reaches every
destination. Clicking a finished row goes to that session **and clears that one
mark**, which makes the list a triage tool rather than a notice somebody has to
dismiss.

**The footer follows the sections too** (`waiting::cycle_hint`). With something
waiting it reads `⌥⇥ cycles them · each is answered in its own terminal`, naming
the chord that is actually bound. The chord walks only the waiting rows, so with
nothing waiting it reaches nothing: the footer drops the chord and reads only
`opening one marks it read`. The footer is drawn whenever any section is, and
never over an empty popover, where it would describe an empty set.

**The popover has no `running` section, and that is a decision.** There are
three reasons, and the third is the one to keep. `running` normally holds every
agent, so a list of it helps nobody find anything. `running` is not a claim on
attention, and a third kind of section blurs the distinction the rest of the
design is built on. And **the other sections clear by being read or by the
session moving on**, while `running` clears only when the work ends, which would
turn the popover from "what wants me, and what happened while I was out" into a
dashboard held open. The rail is already the list of everything.

## The Overview

The Overview is one queue of every session in every project, and it took the
Activity popover's place: `⌘⇧K` and the chip open it. Its order and its
groups are a pure function (`app/overview/model.rs`) of plain facts read
from live state (`app/overview/facts.rs`); the rules below are the ones that
are not visible in that code.

**It takes the whole main area.** No pane is drawn while it is open, the way
none is drawn under Settings. That is what lets its right side be the only
place the selected session is drawn. A session asked for from anywhere
while it is open - a rail click, `⌥⇥`, a notification, the palette,
`splitlane focus` - opens in the current column with the keyboard in its
terminal (`overview_takes_session`). A session's diff and its files show
in its column too (below).

**It is the only mode.** The window opens on it, with or without a saved
one, and nothing closes it: `Esc` in the queue does nothing, and `⌘⇧K` and
the chip bring the keyboard back to the queue. A project asked for - a click
in the rail, its shortcut, `workspace.select` - becomes the queue's filter
rather than its panes (`overview_show_project`). A session this window has
no terminal for yet is placed in a pane the ordinary way, which starts one,
and is then shown in its column; the pane is never drawn. Settings are drawn
over the Overview and leave it as it was, and closing them hands the
keyboard to the queue: the settings' own search field stays alive after
they close, so the stale-focus pass would not see it as gone.

**Each session is read through one door.** A session reports through its
surface record's status or through a hook session bound to a pane, and the
facts take each through exactly one: a pane session whose terminal belongs
to an agent session's record lends that record its earlier wait time and
nothing else. Counting both would draw one session twice.

**Finished holds what you worked with, not only what you have not read.**
It used to list unread results alone. A result read - and the session you
are typing into is read the moment its turn ends, being on screen - went
straight to Idle, among sessions untouched for hours, and the sessions of
the last half hour had to be looked for there. So a session whose turn
ended stays in Finished for 30 minutes (`RECENT_SECS`), counted from the
later of the turn's end and its last time in a column: the one you keep
open stays while you use it. Unread rows stay bold and read ones are a
step quieter, in one order, latest first. `×` puts a session away into
Idle at once, clearing its unread mark with it. Once a session has gone
to Idle its turn's end is forgotten, so opening it again from Idle - which
puts it in a column - does not bring it back to Finished under the click.
The turn's end is recorded where a turn is news to the person - not for
a shell, not for a turn an opener started - and is not saved: after a restart Finished starts empty
again, as unread marks do.

**The selected row does not move under the hand.** A row must not slide
from under the pointer, or from under the arrows walking the queue, while
the queue's state changes: a click would land on the next row. So the
selected row stays where it was selected while the pointer is on the
queue's rows or the queue has the keyboard; the counts in the headings
follow the real state at once, so `NEEDS YOU · 3` over four rows is
intended. Once neither holds - you are typing in a terminal - the hold is
dropped for good and the row stands with its state. Kept longer, it put
the session you were working in at the place you had picked it, deep in
Idle under sessions untouched for hours; kept aside and brought back with
the pointer, it moved that session back to Finished long after you had
read it.

**Opening lowers, selecting reads.** Opening the Overview lowers every fresh
mark, as opening the popover did - the list has been seen, so the chip stops
calling. Selecting a finished session clears its mark: the right side shows
its screen, which is reading it. Going down the queue with `↓` therefore
reads what it passes, and that is the cost of a right side that always shows
the selected session.

**Answering from the row.** A selected Claude Code session waiting on a
menu gets one button per choice, the digits the phone would press. The menu
is read from the bottom of the session's screen, not from its transcript,
because the screen is what the digit lands on: a numbered list that is not
the last thing drawn is not offered. At the press the screen is read again,
and the digit is sent only if the session still waits and the menu still
offers it. A choice that changes what the agent may do from then on - `don't
ask again`, `always allow access`, `allow all edits during this session` - is
never a button: it is decided in the terminal, where its whole sentence can
be read. Since such choices are worded in more ways than a list can know,
any yes that says more than `Yes` is kept there too, and a wrapped line is
joined to its choice before the choice is judged: a label cut at `don't`
would pass for an ordinary one. A line that does not start under its
choice's text refuses the whole menu rather than guess at it. A choice after which the
agent waits for what to do instead puts the keyboard in the session's
terminal in its column, where the person types it. Other agents get no buttons;
Codex's question is not in its files, and a guess at its menu could press
the wrong thing.

**The right side is the session's own terminal.** It is the same terminal
view the pane draws, not a copy: since no pane draws while the Overview is
open, it has one place on screen, and typing, scrolling, selecting and a
draft half typed all carry over to the pane and back.

**Two sessions side by side, each in one place** (`overview::panes`). The
right side holds one or two columns, from any projects. A click on a row
replaces the session in the current column; `⌘`-click and `⌘⏎` open a row
beside it. A session already open in a column is never drawn in the other:
its terminal has one size, and two columns of different widths would resize
it in turn every frame. Asking for it makes its column current instead. The
arrows replace as they walk the queue, so the row they arrive at is already
on screen when `⌘⏎` is pressed on it; the column brings back the session
that row replaced and puts this one beside it, which is what "open it beside
the one I was in" means from the keyboard. The current column carries the
focus border, the role that means "your keystrokes land here", and not the
accent the first drawings gave it: the accent means an agent at work, and an
outline in it beside a session's own dot was two greens saying different
things - the same reason the pane's focus border stopped being the accent.

These are columns the Overview draws, not panes of a layout tree. The tree
and its panes would bring their resizing and drag geometry, which know
nothing of projects, but every handler around them finds "the project that
owns this pane", and the pane's header, the diff, the file tree and port
tracking all read the project that is active rather than the session's own.
A pane holding another project's session would get none of them right.

**The dividers keep what you set, not what the window was.** Until the queue's
divider is dragged, one session takes the width a session needs and the queue
the rest, and two share the room with the queue at its minimum. Once dragged,
the queue keeps its width and the columns share what is left, the left one by
the share its own divider was dragged to. Each column keeps 320 px, room for a
prompt, and the queue its own minimum. The sizes live on the app, not on the
open Overview, so it opens the way it was left.

**The Overview is where the last run left it.** The session file keeps
the sessions in its columns and which was current, and
the two sizes. Columns are kept by surface id; a plain pane's terminal has
no id that outlives the process, so such a column is not brought back, and
a session that has ended since is skipped. A width saved on a larger screen
is fitted to this window each frame rather than trusted, so the columns
keep their minimum. The row of a column brought back at launch is not held
in place the way a clicked row is: a session still starting up would have
stayed under Working after it settled to idle.

**Search stays where the Overview is.** The rail that carried `Go to
project or session` is thin while the Overview is open, so the field moved to
the head of the queue, where the filter and `+` already are. It opens the same
`⌘K` palette. A session picked there opens on the right, in the current
column or, with `⌘`, beside it, rather than focusing its pane: that took the
person out of the Overview to a layout they had not asked for.

**A session's files open inside its column.** The docked Files panel roots
on the project on screen, and with two sessions side by side - from two
projects, or two worktrees of one - there is no one project on screen. So in
the Overview the tree opens from a column's header, roots on that session's
own directory, and draws inside the column, beside its terminal, where it
cannot be read as the other session's. It is still the app's one tree: opened
from the other column it moves there, and it closes with its column, when the
column takes another session, and when the Overview closes, rather than
reappearing docked at the window's edge. The tree's keys stop at the
tree, since the queue around it walks on the same arrows.

**A column shows its session's diff or a file in the terminal's place.**
`Review diff` and a file picked in the column's tree used to leave the
Overview for a pane. Now the column draws them instead of the terminal
(`InColumn` in `overview/files.rs`), and `Terminal` in the header brings the
terminal back, as do `⏎` on the row and anything that asks for the session.
The diff is of the session's own directory - its worktree, if it has one -
so two sessions of one project each review their own changes. One column
holds one session, and what it shows instead goes with it: closing the
column or giving it another session drops the diff or the file. While a
column shows something else its terminal is not drawn at all, so the
Overview does not claim it for that frame.

**A dragged row offers only what it can do.** With one column open it offers
"replace" over most of it and "open beside" over its right part; with two it
offers "replace" on each and nothing beside, since a third column would be too
narrow to work in. A row is not offered its own column. GPUI tells whether a
drag is in flight but not what is dragged, so the row's drag records its
session on the open Overview and the frame after the drag ends clears it -
the same answer the rail's surface drag gives.

**A session takes its column's size.** While sessions moved between their
panes and the Overview, a program on the main screen - Claude Code in its
default mode, a shell - was held at its pane's size in the Overview: such a
program redraws for each new width into its scrollback, and one widened for
the Overview and narrowed back for its pane was found with lines doubled
where the screen met its history and its prompt out of view. With the
Overview the only place a session is drawn there is no second size to go
back to, so the hold is gone and the terminal is laid out at its column's
size like any other. Its width now changes only when the column does - a
divider dragged, a second session opened beside or closed - which is the
same cost a pane resized by hand always had. The footer under it is two rows
high before the prompt has been read, so its arrival does not resize the
terminal a second time.

**Buttons read the screen sparingly.** The menu under a waiting row is read
from the screen as text, which walks the session's whole history on the
render thread, so it is read again only when the terminal has printed since,
and at most every 300 ms while it prints. The Overview repaints itself twice
a second while open, so the times on the rows move when nothing else
redraws the window.

**A shell is in the queue only while it runs a command.** It is a quiet row
of Working that says what it runs, `$ pnpm dev` - the oldest command under it, since a
build script's compiler comes and goes - and how long it has run, read from
the same census as the rail's `Active only`. At its prompt a shell needs
nobody and is left out, Idle included: a section that listed every open
shell would bury the agents in it.

**A coordinator's side lists its sessions, not its branch.** The question a
selected coordinator raises is how its work stands, and its sessions mostly
run on branches of their own, so the branch under it says little. Each of
its sessions is a line with its state and its time, and a click selects it.
In a group that keeps names private they are `a session`: selecting the
coordinator names it, not the sessions under it.

**Hovering a row glances at it without selecting it.** Selecting reads a
finished result and moves the right side, so a look that should change
neither is the row's last lines shown while the pointer rests on it: the
last three lines of its screen with something on them, verbatim, in the
terminal's font, so they read as the session's output and not as one more
control. A waiting row shows its whole question and the choices its menu
ends with instead. The selected row of Needs you has its buttons there
instead.

The lines float in a card under the row, over the rows that follow. Drawn
inside the list they pushed every row below down: the list jumped each time
the pointer stopped, and the row that slid under the pointer opened its own
lines next. The card leaves out the input box an agent such as Claude Code
draws at the bottom of its screen - everything from the upper of its two
rules down, the prompt and the model, context and mode lines under it -
because those lines are the same on every session and told the glance
nothing. Only that shape is cut: two rules of plain horizontal strokes, at
most a few lines apart, in the screen's last ten lines. A lone rule, rules
further apart, or a separator that crosses columns may be the session's
own output - a table under a header, a framed block - and hiding the
latest output is worse than showing the box.

The lines open once the pointer has rested on a row for about half a second,
and never under the selected row. Both used to open at once: keyboard
selection drew the lines under a quiet row, and hovering another row moved
them there. Seen in use with two sessions open, a pointer travelling down to
click or drag the row under the selected one closed the selected row's lines
on the way, the rows slid up under it, and the click landed on the lines of
the row it had meant to pass. The selected session is open on the right in
full, so lines under its row said nothing that was not already on screen. The screen is read again only when it has printed since, and at
most every 300 ms, for the same reason as the buttons. A row that may not
name its session shows none.

**A new session is started where the person is.** The `+` in the header,
and `⌘N` while the Overview is open, open one card: project, agent, task.
The project is chosen, never guessed from the task, and what is chosen
first is the project the filter shows, else the selected row's, else the
one the Overview last started a session in, else the one on screen, with
General last in the list. The session starts in the rail rather than in a
pane, since no pane is drawn while the Overview is open, and it is selected
at once, so its terminal is the right side; a project that gives sessions
their own branch makes it first and the row waits as starting. While the
card is open the queue's keys are off: a digit typed into the task must not
answer the selected session.

**A terminal is one of the card's choices, after the agents.** With it the
field asks for a command instead of a task, typed into the shell once it
starts, and empty for a shell at its prompt. A shell at its prompt needs
nobody and is not in the queue, so one just started from the card would have
had no row, and its column, which keeps only sessions the queue knows, would
have closed as it opened. While it is open on the right it is an idle row;
closed there, it goes back to being only in its project.

**General is a folder of its own, always last.** A session that belongs to
no project still needs a folder, and the home directory is the wrong one:
an agent started there can read everything the person has. So
`~/Splitlane/general` is made on the first launch without asking, and its
project is drawn under every group in both rails, with a sign instead of
two letters - it is the way in without a project, not one project among
the others. A quiet General has no dot, since a dot there would claim a
state. Closing it lasts until the next launch.

**The rail thins.** While the Overview is open the rail lists the projects
with something going on - at work, waiting, failed, or with a result nobody
has read - each with one dot for the most pressing; the rest fold behind
`N quiet projects · Show all`. A project in the filter is kept by its id, so
closing a project above it does not move the filter to its neighbour.

## Running sessions in the queue, and the rail's `Active only`

This was written for the Activity popover, which the Overview replaced; its
Working section holds running sessions by the same reasoning.

**The list once left running sessions out, and the reasons were sound for a
few projects.** With four agents, "running" was usually all of them, and a
list that holds everything helps nobody find anything; `running` makes no claim
on anyone, so a section for it would blur "working" against "waiting for you";
and a section that never empties turns a triage list into a dashboard. All
three rested on one assumption: a handful of agents, one or two projects, a
rail that fits on screen.

**With ten projects and twenty sessions the first reason turns over.** Three or
four of twenty are running, and that small set is exactly what has to be
found. A folded project's `n running` says where something is but does not lead
to the session, and says nothing once an expanded project has scrolled out of
the rail. The second reason still holds and is kept **by volume rather than by
absence**: the running section comes last, its heading is `faint` in regular
weight, its rows are in the rail's own tones (name `text_secondary`, project
and time `faint`) and only the dot carries the accent. The third is answered by
behaviour: the list closes after a jump, so nobody keeps it open to watch it.
`n running` on a folded project stays - it answers "where", the section
answers "who, and take me there".

**The running rows are in the rail's order, never sorted by their clock.**
Every turn's clock moves on every repaint, and a section ordered by it would
reshuffle under the pointer; the rail's order also groups the rows by project
for free (`attention_queue::sort_rows`, `running_rows`). The time is the
current turn's, from the clock that already measures a run for its
finish notification (`running_since`) or, for a session bound to a pane, the
hook's own turn stamp (`AgentSession::turn_started`). Where neither exists the
column is empty: a number nothing measured is not drawn. Running sessions are
listed but never announced (`ActivityCounts::is_empty`,
`activity_member_threads`): an agent starting work needs nobody. The section
has no length limit; the list scrolls past `popover::ACTIVITY_LIST_MAX`, and
what needs action stays on top because it sorts first.

**The chip is on screen whenever an agent session is open** - a session where
only a shell runs does not count (`agents_sidebar::is_agent_session`, the same
set the quit guard counts). It says a summary of at most three parts,
`failed · waiting · running`: what needs sorting out first stands on the left.
Each part has its own dot (`agent_error`, `attention`, `accent`); the numbers
of `failed` and `waiting` are in `text`, `running`'s in `text_secondary`.
Only a failure tints the pill; waiting keeps the neutral pill and its own
yellow dot, and with nothing failed or waiting the chip sits at the
neighbouring buttons' step. `finished` is left out of the summary: an unread
result already has the ring on its rail row and its section in the list. With
agents open and none of the three to report, the chip names the surface it
opens - `Overview` - on a neutral dot, so an announcement still has somewhere
to play.

**When the bar is short, words go first and then `running`;
`failed` and `waiting` always stay** - the rule a folded group's summary
already follows, for the same reason: those are the two the chip answers for.
The room is a third of the bar right of the rail (`waiting::chip_room`), and
the text width is an over-estimate, so the chip gives way a step early rather
than pushing the project path out.

The risk the design names and nothing here can rule out: a chip that is always
there may become background nobody looks at, and take the yellow step down with
it. The neutral resting step and the signal kept to waiting and failure are the
defence; only a week of use says whether it holds. If the list is kept open to
watch `running`, the chip is being used as a dashboard and the question should
come back.

**`Active only` answers a different question from the running section.** The
section says where to go; the filter is how to work in the rail all day. With
it on, the rail keeps the sessions that are running (or starting), waiting,
failed, finished and unread, or idle while still holding a shell - a background
command the agent left alive, or an agent somebody started in a shell by hand
(`active_only::keeps`). A plain shell stays while a command runs in it: the
filter answers "what is alive now", and a build that is running is alive;
hiding it says nothing is working while something is. Its row has no colour -
a neutral dot one step above idle, and the command's running time where the
word `shell` was - because it is not an agent asking for anything. A job
stopped with Ctrl+Z does not count, and a shell at its prompt is still hidden. Projects stay when anything in them stays, and groups
when any of their projects do, because the projects are filtered before the
rail is cut into sections. The project in focus always stays, even with
nothing happening in it, and in that project the views, the slot tree's own
terminals and the `+ agent` buttons are drawn as usual: they are what is on
screen.

**A session that has just gone idle leaves only once focus has left it.** The
session holding the keyboard is always kept, so a row does not vanish from
under the pointer of the person reading it, and the rule needs no timer or
memory: the next frame after focus moves elsewhere drops it.

**A line under the list - `14 hidden in 6 projects · Show all` - is what keeps
a short rail from reading as a broken one.** It counts hidden session rows and
the projects something was hidden from, and is not drawn when nothing is
hidden. The filter is a preference of the window, not a setting, so it is kept
in the session file (`rail_active_only`) beside the rail's width rather than in
`splitlane.json`. *Removed:* the `toggle_active_only` action and its chord
went with the pane actions when the Overview became the only mode; what
follows is why the chord was scoped the way it was. Its chord was `⌥A` on every platform, and it was
**not** global: Option+A types `å` on a Mac layout and is Meta-A to anyone
using Option as Meta, so a global binding would take a key the terminal needs.
It fires only while neither a terminal nor a text field is on the focus path
(`keybindings::registry::OUTSIDE_TEXT_ENTRY`, anchored on the window's root
context `SplitlaneWindow`). Most of the time the keyboard is in a terminal, so
the toggle in the rail and the palette entry are the main ways in; the chord
is for the moments focus is on a diff, a file or a group label.

## The queue's edge, and the one thing this app announces

**The rule:** the ephemeral channel announces, the persistent one remembers, and
neither may be the only one. The dot, the chip and the rail row are all the
persistent kind: always true and never an event. So a session that goes quiet
while the reader is looking at another pane changes nothing in their field of
view. The case that raised it came from a day's live use: when a mark silently
becomes `finished`, it is very hard to notice unless you are staring at that
spot. The chip's scale does not answer that, and the reason is worth keeping: it
makes the change legible **in the badge the reader is already looking at**, and
this reader's eyes are elsewhere.

**The edge is a property of the queue, not of the person.**

> One signal at the moment the attention queue goes from "nobody is waiting for
> you" to "somebody is". While anybody is already in it - silence.

`app/announce.rs` enforces two limits, because the queue's own emptiness is the
only input it reads. Coming back to the desk is not an edge; nor is the machine
waking, the window taking focus, a repaint, a theme change, a rail reorder or a
filter - none of those change `ActivityCounts`. A **top-up** is not an edge
either: three in the queue, two dealt with, a fourth arrives, and nothing fires.
Only `0 -> >=1`. Emptying the queue is deliberately silent, and the argument is
stronger than "it needs no action": the queue emptied **because you emptied
it**, and a signal about a change you just caused is the definition of noise.

**Movement rather than sound**, because the complaint covers three audiences and
only the third wants a noise:

| who | what serves them |
|---|---|
| in the app, looking at another pane | peripheral vision catching **movement**; the chip is permanently on screen |
| away from the machine entirely | the sticky mark, which already works |
| at the machine, not looking at the display | **only here** does sound help |

The reported case was the first, so the chip moves and makes no sound. The third
audience is served by the system notification, below, and sound is **never the
only announcement**: a product whose finishes are inaudible with sound off has
to stay visible.

**The movement, exactly:**

```
duration        480 ms total, one iteration, no delay, no repeat
dot, scale      1 -> 1.9      0-140 ms    cubic-bezier(0.16, 1, 0.3, 1)
                1.9 -> 1      140-420 ms  cubic-bezier(0.33, 1, 0.68, 1)
halo, spread    0 -> 10px     0-480 ms    linear
halo, opacity   0.45 -> 0     0-480 ms    linear
halo, colour    the ACCENT, in every rung - never the dot's own tone
origin          centre
```

**Both ends of the duration are argued, and the argument outlives the number.**
Below about 300 ms, a peripheral event is *detected but not localised*: the
reader notices "something" and cannot tell where, which sends them hunting. Above
about 600 ms, it starts to read as a cycle, and the eye waits for a second beat.
480 ms registers, localises and finishes.

**Area is the payload.** Peripheral vision integrates a change of area far better
than it resolves a 6px shape, so the halo does the work, and the dot's growth
exists to make the halo look *caused* rather than decorative. **The digit does
not move** - an animated number reads as instability, and the count is a fact
rather than an event - and **the icon's box does not move**: nothing should
slosh, and displacement is what turns a movement into an interruption.

**The halo takes the attention hue in every rung.** The motivating case is `finished`,
which is correctly drawn muted, and a halo of 45% muted grey on a dark rail at
10px is approximately nothing. A halo in the dot's own tone would give the
weakest announcement in exactly the case this feature exists for. The resolution
is a distinction the design already uses everywhere:

> The dot is a **state** and carries the rank. The halo is an **event** and
> carries none. The announcement is one act performed identically whether a
> question arrived or a result did; the rank is in what stays on screen
> afterwards, and that does not change.

**That hue is legal there only because the halo ends at zero.** It
means "something wants you", and a mark that lives 480 ms and leaves no trace
makes no standing claim. If it settled on any non-zero value, the argument would
collapse, so "the halo ends at zero" is load-bearing rather than tidy, and
`the_pulse_starts_and_ends_at_rest` is the machine form of it. No new colour is
introduced: the hue already exists in both themes. The dot's own fill is
untouched, so `finished` stays muted **as a state**.

**What pulses.** The chip's dot, once, on the edge: eight finishes in one tick
are one edge and one pulse. And the rail dot of **each session that made the
edge**: if two arrive together, both glyphs pulse and the chip still pulses
once, because both arrived and the edge is still one edge. Never on window
focus, window show, wake, a theme change, a rail reorder, a filter change, a pane
focus or a repaint.

**The pulse is app state, not an element lifecycle, and that is the
implementation trap.** The pulse is bound to a **state transition**, never to an
element appearing. Reordering the rail remounts its rows, and an animation keyed
on mounting would replay a whole queue's worth of pulses every time the order
changed. So `refresh_attention_edge` records the edge once a frame from
`sync_surface_facts`, after that frame's own clearing of on-screen marks, so a
run that ended under the reader's eyes never enters the queue and never
announces. The drawing asks whether *this* dot is in *this* announcement, and a
520 ms timer takes the announcement down. Worth knowing before touching it: the
other animations in this build repeat (`.repeat()` - skeleton, splash, spinner),
so "play once, exactly on a state change" is new machinery rather than an
application of existing machinery.

**GPUI's animation is the frame pump, not the clock**, which is the other half
of that trap. `with_animation`'s own delta restarts at zero whenever the element
state is new, and element state is new after a remount. A row scrolled out and
back within the 480 ms would play the pulse a second time from the start, and a
dot laid out late would start a fresh 480 ms out of phase with the chip's.
`AnnouncePhase` carries the **edge's own instant**, so the drawing asks where the
announcement actually is: a remount resumes, a late mount joins, and an
announcement older than its duration draws at rest. The generation still keys
the element id, but only so a second edge replaces the first rather than
continuing it.

**Coming back is not an edge, and the frame loop is what makes that hard.** The
edge is observed only when the window paints. A minimised window, a fully
occluded one or a sleeping machine paints nothing, while the state pass and the
hook handler keep marking finished runs on their own timers. So the first frame
back would compare a latch from *before* the absence against a queue filled
*during* it, and announce - costing somebody who stepped away a noise they cannot
act on any faster. `rebaseline_attention_edge`, called from the
window-activation observer, makes that frame **adopt** what it finds instead of
reading it as a crossing, which is the rule the very first frame already applies.
It says what the app actually knows: the queue is different now, and *when* it
changed is not something an unobserved period can answer. An edge nobody could
have seen is not an edge this app may claim.

**Three motion tokens, and three conditions on adding a fourth.**
`motion::ANNOUNCE` (480 ms), `ANNOUNCE_RISE` and `ANNOUNCE_SETTLE` are named by
the **work**, never by the shape: a curve called `EASE_OUT_EXPO` becomes
universal, and the next animation then picks it by taste instead of by argument.
The two curves are a **pair belonging to one animation**: the next animation
either reuses them, which means it is the same act, or argues for its own pair.
And a token lands **in the same commit that uses it**. A test in `ui_tokens.rs`
asserts the lists are closed, which is not the same as immutable: growing one is
a decision somebody has to write down.

**`prefers-reduced-motion` is specified and deliberately not built.** GPUI
exposes no source for the flag. The entire difference between the two modes
would be *a scale in place, 5 pixels on a six-pixel dot, once, over 420 ms*: no
translation, no parallax, no rotation, no zoom - none of the classes the media
query exists to suppress. So the full pulse ships and **no setting is added**,
because that setting would be the first control in this app whose only job is to
undo a decision the app made. The reduced form is on record in case a source
appears: the same halo with frozen geometry (10px fixed), opacity `0 -> 0.45` by
80 ms and back to zero by 480, and the dot not moving. The reduced variant is the
full one **minus geometry**, not a different idea. On macOS, the cheap route to
the flag is `NSWorkspace`, which exposes it directly and posts on change.

**A per-session announcement flag was refused, and both arguments are
reusable.** It is *asked at the wrong moment*: it would have to be set when a
session starts, exactly when nobody yet knows whether anyone will be waiting on
the result. And it *rots silently*: set on Monday, wrong by Thursday, with
nothing to say so. A global setting has no such rot, because it describes **how
you work** and changes when that does. If the need survives long live use, it
comes back **with its own word, named when it is introduced**, not folded into
an existing affordance, and specifically not into `pinned`.

**The notification ladder is the second, independent half of this design**, in
`settings/tabs/notifications.rs`: three rungs, no zero rung,
`agent_panel.notify_level`, default `Waiting`. That file's header explains why
three positions do not break "One switch" and why the absent bottom rung
replaces a lock.

**A notification about a waiting agent or a breakage arrives with a sound; a
finished run does not.** `agent_panel.notify_sound`, default `Waiting`, with
`Never` and `Every` beside it. Sound was first written down as off by default.
What changed the default: a person at the machine with the display out of sight
is served by nothing else here, the two classes that get the sound are rare and
cost time when missed, and a feature that needs switching on is one most people
never meet. What kept it narrow: with several agents working, a run finishes
every few minutes, and a sound on each is the complaint that makes people turn
sound off altogether.

The sound is the operating system's notification sound, asked for on the
notification itself, and never something the app plays. Three things follow. It
obeys the system's volume, Do Not Disturb and per-app notification settings, so
a person who silenced the machine is not overruled by this app. A notification
that was not sent - the session is on screen, the class is below the chosen
rung - makes no sound, so the setting can only subtract from the ladder. And it
is stated both ways on every notification, because left unsaid the platforms
disagree: Windows and macOS stay silent, and a Linux notification service
decides for itself. Linux has no "default sound" to ask for, so the app names
the freedesktop sound theme's incoming-message sound; a service with no sound
theme stays silent, and the app cannot tell.

**An in-app toast per completion was refused**, and that is a decision, not a
gap. There are already three channels - the status dot, the title bar's chip, and
the system notification - and with four agents running, a toast per finish is a
storm that competes with the dot, which is the honest signal. A completion is
information; `waiting for you` is a claim on attention. The interface already
spends two different colours on that distinction, and
`DesktopNotificationUrgency` spends two levels on it; flattening them would lose
both. What the chip says about a finished session is the scale above - never a
toast.
