export const REPO = "https://github.com/stanleygomes/exodus";
export const INSTALL =
  "curl -fsSL https://raw.githubusercontent.com/stanleygomes/exodus/master/bin/get.sh | bash";

export const WINDOWS = [
  { id: "sea", name: "sea" },
  { id: "alive", name: "alive" },
  { id: "agents", name: "agents" },
  { id: "themes", name: "themes" },
  { id: "git", name: "git" },
  { id: "commands", name: "commands" },
  { id: "install", name: "install" },
] as const;

export const THEMES = [
  "Monokai",
  "Dracula",
  "Catppuccin Mocha",
  "Slate",
  "Noemi",
  "Exodus Dark",
  "Exodus Light",
  "Noemi Light",
  "Catppuccin Latte",
] as const;

export const slug = (name: string) => name.toLowerCase().replaceAll(" ", "-");

export type Command = { cmd: string; does: string; out: string };

/** Saídas copiadas do app de verdade; `#` marca o que acontece na janela. */
export const COMMANDS: Command[] = [
  { cmd: "exodus open src/main.rs:42:7", does: "Open a file at the line", out: "# main.rs opens beside your terminals, cursor on line 42, column 7" },
  { cmd: "exodus diff old.json new.json", does: "Compare two files", out: "# the diff opens beside your terminals" },
  { cmd: "cargo test 2>&1 | exodus show", does: "Pipe output into the window", out: "# the result lands in a scratch file you can edit and save" },
  { cmd: 'exodus notify "Build finished"', does: "Send a desktop notification", out: "# a notification from Exodus: Build finished" },
  { cmd: "exodus agents", does: "Ask who is working", out: "working      Claude Code · noah's ark\nwaiting      Codex · jericho" },
  { cmd: "exodus focus manna", does: "Jump to a session", out: "# the window comes to the front, showing manna" },
  { cmd: "exodus events --json", does: "Follow what happens", out: '{"name":"Codex","event":"focus","host":"local", ...}' },
  { cmd: "exodus theme list", does: "See the themes", out: "  Exodus Dark (dark)\n  Dracula (dark)\n* Monokai (dark)\n  Catppuccin Latte (light)\n  ..." },
  { cmd: "exodus peek 0192b4d5-0a44-7cc3-98c4-dc0c0c07398f", does: "Find out what a text is", out: "UUID v7 · 2024-10-22 12:25 · 2 years ago" },
  { cmd: "echo '{\"a\":1,\"b\":[1,2]}' | exodus format --lang json", does: "Format JSON, YAML, CSS, XML", out: '{\n  "a": 1,\n  "b": [\n    1,\n    2\n  ]\n}' },
];

export const MAN: [string, string][] = [
  ["--hosts", "Local and remote Rex servers side by side, over Tailscale or an SSH tunnel."],
  ["--search", "Ctrl+K finds tabs, sessions and notes across every machine."],
  ["--notes", "Markdown notes, each opening in its own tab. They are plain files in ~/.config/exodus/notes."],
  ["--editor", "Quick edits without leaving the window. Ctrl+Shift+I formats JSON, YAML, CSS, HTML and XML."],
  ["--decode", "Right-click a selection to read a JWT, a UUID, a timestamp, Base64 or a URL."],
  ["--keys", "Every shortcut can be rebound, or imported from your VS Code keybindings."],
  ["--lang", "English and Brazilian Portuguese."],
];
