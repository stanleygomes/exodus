---
name: exodus
description: Drives Exodus, the Linux desktop client of the Rex terminal server, from the shell. Shows results, files and diffs to the user, reads tabs and agent states, sends desktop notifications, manages notes, and creates, validates and switches terminal themes. Use when the user mentions Exodus or asks to show or open something there, compare files, notify them, look at tabs or agents, take notes, or create, edit or apply an Exodus theme.
---

# Exodus

## Rules

1. **Discover, don't guess.** `exodus api --json` is the schema: every method,
   its params and where it runs. `exodus help` lists the flags.
2. **Always `--json`, always read the exit code**: 0 ok, 1 failed, 2 bad usage.
   Errors go to stderr; API errors carry a `code`.
3. **App or local.** `runs: "app"` needs Exodus open (`exodus status --json`
   → `running`). `open`, `diff` and `show` open it when closed; the rest fail.
   `runs: "local"` (format, jwt, peek, notes, theme check/install, skill)
   needs no window.
4. **Terminals are Rex.** Sessions, typing, reading output and splits are
   `rex api list`. The ids in `exodus tabs --json` work with `rex -S <host>`.
5. **Show, don't dump.** Give long results to the user with
   `… | exodus show --name result.md`. Say "done" or "need you" with
   `exodus notify "<text>"`.
6. **Touch only what was asked.** Don't switch the user's theme or settings
   unless they ask. Don't edit `config.toml` when a command does it.

## Create or edit a theme

A theme is one text file in the Ghostty format, and its file name is the
theme name. One `key = value` per line; `#` starts a comment line, never
an inline one. Exodus reads only `background`, `foreground`, `cursor-color`,
`palette` and `exodus-*`; other Ghostty keys (`selection-*`…) are ignored.

```text
background = #1d1f21
foreground = #c5c8c6
cursor-color = #c5c8c6
palette = 0=#282a2e
palette = 1=#e07a7a
# … every index 0–15 (8–15 are the bright ones)
# Optional window colors (without them, the defaults stay):
# sidebar = window, sidebar, popups; card = side card (default: background);
# selected = selected tab; text / text-dim = main / secondary text;
# accent = focus, buttons, links.
exodus-sidebar = #282a2e
exodus-card = #1d1f21
exodus-selected = #373b41
exodus-text = #e0e2e0
exodus-text-dim = #a8aaa8
exodus-accent = #81a2be
```

1. Write the file in a scratch folder, named after the theme:
   `/tmp/<x>/<Theme Name>`.
2. `exodus theme check <file> --json`. Fix every `errors` entry. Fix
   `low_contrast` too, unless the user wants exact colors. `what` names the
   pair: `foreground` on `background` (7:1), palette 1–6 on `background`
   (4.5:1), and `exodus-text` (7:1) and `exodus-text-dim` (4.5:1) on each of
   `exodus-sidebar`, `exodus-selected` and `exodus-card`. Define all 16
   palette colors.
3. `exodus theme install <file> --json` saves it in the themes folder and
   waits for an open Exodus to load it, with no restart. `loaded: true`
   means it is in Settings › Appearance; `null` means Exodus is closed and
   loads it when it opens. A built-in name is refused: use `--name`.
4. Apply it only if asked: `exodus theme set <name> --json` puts it in its
   side's slot (light or dark). If `in_use` is not the name, the other side
   is showing. Then use `--show`, which pins the mode to that side (no
   longer automatic), and tell the user. They switch back in Settings ›
   Appearance.
5. Tell the user the name, light or dark, the path, any warnings left, and
   where to pick it (Settings › Appearance, or `exodus theme set`).

To edit a theme, change the file in `dir` (from `theme list`) and run
`install` again.
