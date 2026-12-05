# One agent hands out the work: coordinating agent sessions in Splitlane

For a while my loop with two agents looked like this: Claude Code writes a change, I copy its answer, paste it into a Codex pane with "review this", wait, copy the review back. Splitlane has a menu item for that (**Send last answer to** another pane), but I was still the one carrying text between panes and noticing when each side had finished.

An agent in a pane can do that carrying itself: open other agent sessions, hand each a task, wait for its turn to end, read the answer and close it. That has worked since 0.2.0 (9 October 2026). 0.4.0 (22 November 2026) changed how it looks on screen and let it go one level deeper.

## The loop, as the agent runs it

Nothing has to be installed first. Each time Splitlane starts, it writes a skill for Claude Code and Codex (`skills/splitlane-fleet/SKILL.md` under `~/.claude`, `~/.codex` and `~/.agents`, only where that directory exists). So in a pane you ask in plain words: "open a reviewer session in Splitlane and give it this diff". Underneath, the agent runs the same CLI you can run yourself:

```bash
n=$(splitlane add --agent claude_code --name reviewer \
      --prompt "Review the current diff and list the top risks." --submit --json | jq .runs_ended)
splitlane wait --match reviewer --until turn-end --after "$n" --timeout 600
splitlane answer reviewer --after "$n"
splitlane close reviewer
```

`add` opens the session and submits the first task. `runs_ended` is a count of finished turns, read before the prompt goes in, so a turn that ends before `wait` starts is still seen. `answer` prints the session's last answer from the agent's own transcript, not from the screen; that works for Claude Code and Codex only, more on the rest below.

The next task goes in with `splitlane send reviewer "<task>" --submit`, and its output carries a new `runs_ended`: that is the next `--after`. Reusing the old one makes `wait` return at once on the turn that is already over. When the plan changes, `splitlane interrupt reviewer` stops the turn and leaves the session open; only Claude Code has a known interrupt key, so for other agents it is refused.

In the rail the opened sessions sit under the one that opened them, joined by a bracket in the margin. The opener's row counts them and folds them away; folded, the row says what they are doing. Each one's pane header says `opened by <name>`.

## What `wait` tells the agent

Output going quiet is a poor sign that an agent has finished: it can print nothing for half a minute while it writes, and a permission prompt prints nothing at all. `--until turn-end` waits on the same state the rail shows, and the exit code says which way the turn ended:

| Exit | Meaning | What the lead agent should do |
|---|---|---|
| `0` | The turn ended | Read the answer |
| `5` | The session is asking a person something | Pass the question on, do not answer it |
| `6` | The run failed | Read what happened |
| `7` | Nothing can say a turn ended for this session | Fall back to `--idle` with a sentinel, or a report file |
| `10` | The turn was stopped before it finished | Nothing to read; the session is idle |
| `4` | Timeout, still running | Wait again or check |

One case looks like `0` and is really a question. A session opened by an agent is told its task came from another agent, and may ask before it commits, pushes or deletes anything. It asks by ending its turn with the question as ordinary text, so `wait` exits `0`, and the lead has to read the answer and pass the question on.

Exit `0` is the end of a turn, not always the end of the work. An agent that started its tests in the background ends its turn and picks up again when they finish. For Claude Code, `--settled` waits through that. A session that left a dev server running never settles; that wait exits `11` (`unsettled`) instead of `4`, and the right move is to read the answer, not to wait again.

If the lead ended its own turn without a `wait` running, Splitlane writes one line into the lead's pane once it is idle with an empty input line:

```
[Splitlane] "reviewer" (surface 4294967336), a session this one opened, has ended its turn. Read its answer with: splitlane answer 4294967336. Sent by the app, not typed by a person.
```

`"tell_opener": false` in `splitlane.json` turns that off.

## What 0.4.0 changed

Before 0.4.0, opened sessions spread over the other panes, and opening one could replace the coordinator's own pane. Now the first one goes to an empty pane or a new pane beside the coordinator, and every one after it joins that pane as a tab, with a status dot per tab in the header. The coordinator and your other panes stay where they are. With no room at all, the session waits in the rail; `add` never replaces a pane. After a restart the pane comes back with the same tabs in the same order.

The other change is depth. A session opened by another can now open sessions of its own, one level further down, and the limit of eight running sessions is shared by the whole tree.

## What an agent is not allowed to do

Splitlane once had a global switch that let any caller type into any pane (Free access), and 0.2.0 removed it. The rule now is ownership:

- **It reaches only what it opened,** and what those sessions opened. No setting is needed for that, because it is no more than starting a second agent in its own shell. Into a session **you** opened, nothing is written until you allow it: the agent's pane shows `plan wants to send messages to api`, with Allow and Don't allow. The answer holds for that pair of sessions until you quit.
- **A question meant for you stays yours.** No agent types into a session that is waiting for a person, and the notification says which session opened the one that is asking.
- **Text from an agent says so.** It arrives after a line starting `[Splitlane] Sent by the agent session "<name>", not typed by a person.`
- **Eight at most, two levels deep.** The sessions an opened session starts open none.
- **Every step is written down.** `orchestration.jsonl` in the cache directory gets one JSON line per open, refusal, prompt handed over, turn started or ended, wait for a person, exit and close. It records a prompt's length, never its text.

## Where it stops

- **Reading answers works for two agents.** `splitlane answer` reads Claude Code's and Codex's own session files and exits `7` for the other fourteen. For those, the lead asks for a report file (`send --report-file`) and waits for a `REPORT_DONE` line.
- **Turn signals depend on the agent.** `wait --until turn-end` refuses with `7` for every agent without a hook, and for any agent before its first hook frame, rather than guess from silence. Six of the supported agents expose no hook surface Splitlane can use.
- **A finish arrives 3 to 6 seconds after the agent stops.** The rail holds a finish for 3 seconds so that a session picking up again after a background task is not reported as done.
- **A session left open keeps spending.** The skill tells the agent to close each session once its turn is over; a lead that forgets leaves it running in the rail.
- **It is local only.** The lead and the sessions it opens run on one machine; there is no SSH and no second computer.

The commands, flags and exit codes are in [Scripting](https://github.com/ivkan/splitlane/blob/main/docs/user/scripting.md#coordinating-agents-from-a-lead-agent), and the tab rules in [Layouts](https://github.com/ivkan/splitlane/blob/main/docs/user/layouts.md). Splitlane is my project, free and GPL-3.0-or-later; release builds are macOS (Apple Silicon) and Linux.

If you run a lead agent some other way, I'd like to hear what it does when a session stops on a question.
