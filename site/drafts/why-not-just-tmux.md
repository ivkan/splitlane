# Why not just tmux? What you can wire up yourself, and where it stops

Under a tool for running several coding agents, someone on HN put it this way: "What does this solve that isn't already solved by Tmux, Zellij or Herdr?" It's a fair question. tmux already gives you panes, sessions that outlive the terminal, and a scripting surface.

In the [first post](/blog/running-claude-code-sessions-at-once/) I said I tried several tmux-based tools and stopped using them; in some of them the text output broke. That was the short answer. Here is the long one: what tmux tells you about a waiting agent out of the box, what you can add with a few lines of config, and the part I could not get from it.

## What tmux already does well

If your agents run on a remote machine, tmux is the right tool and I would not argue. `tmux detach` and `tmux attach` keep sessions alive across a dropped SSH connection, it runs on any server without a display, and `send-keys` and `capture-pane` let a script type into a pane and read it back. Splitlane is local only: no SSH, no second machine.

This post is about four or five agents on your own machine. Which one is stopped and waiting for you right now?

## Level 1: silence

tmux can flag a window when its output stops. It works per window, not per pane, so it needs one agent per window:

```
# ~/.tmux.conf
set -g monitor-silence 30
```

With this, a window is marked in the status line after 30 seconds without output. Claude Code redraws a spinner while it works, so silence roughly means "not working". It does not say which of three things happened: a permission prompt, a question, or a finished turn. A session you already read and left alone is silent too.

## Level 2: reading the screen

The next step is to look at what the agent drew:

```
tmux capture-pane -p -t %3 | tail -n 15 | grep -q 'Do you want to proceed' && echo waiting
```

`capture-pane -p` prints the visible text of pane `%3`, and the `grep` looks for the permission prompt's wording. Many tmux-based agent managers do some form of this: match rules against the screen. It works until the agent changes its wording or layout in a release, and a permission prompt and an idle input box can look alike from the outside.

## Level 3: let the agent say it

Claude Code can run a command on its own events. `Notification` fires when it needs your permission or has been waiting for input, and `Stop` fires when a turn ends. tmux sets `TMUX_PANE` in every pane, and the hook inherits it, so the hook can label its own pane:

```json
{
  "hooks": {
    "Notification": [
      { "hooks": [{ "type": "command",
        "command": "tmux select-pane -t \"$TMUX_PANE\" -T 'waiting for you'" }] }
    ],
    "Stop": [
      { "hooks": [{ "type": "command",
        "command": "tmux select-pane -t \"$TMUX_PANE\" -T 'done'" }] }
    ]
  }
}
```

That goes in `~/.claude/settings.json`. To see the label, turn on pane borders, and stop the agent from overwriting the title with its own:

```
# ~/.tmux.conf
set -g pane-border-status top
set -g pane-border-format ' #{pane_title} '
set -g allow-set-title off
```

And to list every waiting pane across all tmux sessions:

```
tmux list-panes -a -F '#{session_name}:#{window_index}.#{pane_index} #{pane_title}' | grep 'waiting for you'
```

Of the three levels, this is the one I'd keep. The state comes from the agent, not from the screen. It still has gaps:

- **Setting the label is the easy half.** It also has to go back when you answer. A typed prompt can be caught with `UserPromptSubmit`, but approving a permission prompt is not a typed prompt, so `UserPromptSubmit` never sees it and the label stays until something else resets it.
- **`Notification` is not only permission prompts.** It also fires when the input has sat idle, so a `done` pane can turn into `waiting for you` on its own. A hook entry can filter by notification type with a `matcher`; check Claude Code's hooks docs for the current names.
- **It is per agent.** The JSON above is Claude Code's. Codex, Gemini and the rest each have their own hook mechanism or none, and each needs its own version of the script.

## The three levels side by side

| Approach | What it tells you | Where it breaks |
|---|---|---|
| `monitor-silence` | Working or not working | A permission prompt and a finished turn look the same |
| `capture-pane` + `grep` | Waiting, if the text matches | The agent changes its wording or layout |
| Agent hooks + pane titles | Waiting or done, from the agent | Resetting the label; idle notifications without a `matcher`; one setup per agent |

## What Splitlane does instead

Full disclosure: [Splitlane](https://splitlane.dev) is my project, free, GPL-3.0-or-later. It takes the level 3 idea and moves it out of your config. For Claude Code and Codex it reads the agent's own session records (Claude Code's status file and transcript, Codex's rollout) plus the process tree under the pane. Eight more agents report through hooks: a shim on the pane's `PATH` writes each agent's hook entries when it starts and removes them when the agent exits, so there is nothing for you to maintain.

Each session shows one of five words: `starting`, `running`, `waiting for you`, `idle`, `failed`. A finished run you have not looked at stays marked until its pane is on screen, and `⌥⇥` jumps to the next session waiting for you.

The limits did not go away; they moved onto me. Reading records works for exactly two agents, and each has to be checked again when its record format changes. The last six agents (Copilot, Kiro, Factory, Antigravity, Openclaw, Amp) offer no hook surface Splitlane can use, so it knows only that the process is alive, and their row can say `running` while the agent is waiting for you. Release builds are macOS (Apple Silicon) and Linux; Windows builds from source.

## When to stay on tmux

If your agents live on a server, or you work over SSH, stay on tmux and add the level 3 hooks. If they run on your own machine and the question you keep asking is which one is waiting, that is the question Splitlane was built around.

If you've wired tmux to answer it some other way, I'd like to see the config.
