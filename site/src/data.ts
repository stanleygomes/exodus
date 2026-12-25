export const REPO = "https://github.com/stanleygomes/exodus";
export const INSTALL =
  "curl -fsSL https://raw.githubusercontent.com/stanleygomes/exodus/master/bin/get.sh | bash";

export const WINDOWS = [
  { id: "sea", name: "sea" },
  { id: "alive", name: "alive" },
  { id: "agents", name: "agents" },
  { id: "themes", name: "themes" },
  { id: "git", name: "git" },
  { id: "search", name: "search" },
  { id: "cli", name: "cli" },
  { id: "install", name: "install" },
] as const;

export const THEMES = {
  dark: ["Monokai", "Dracula", "Catppuccin Mocha", "Slate", "Noemi", "Exodus Dark"],
  light: ["Exodus Light", "Noemi Light", "Catppuccin Latte"],
} as const;

export const slug = (name: string) => name.toLowerCase().replaceAll(" ", "-");

export type Command = { name: string; cmd: string; does: string; out: string };

/** Saídas copiadas do app de verdade; `#` marca o que acontece na janela. */
export const COMMANDS: Command[] = [
  { name: "exodus open", cmd: "exodus open src/main.rs:42:7", does: "Open a file at the line", out: "# main.rs opens beside your terminals, cursor on line 42, column 7" },
  { name: "exodus diff", cmd: "exodus diff old.json new.json", does: "Compare two files", out: "# the diff opens beside your terminals" },
  { name: "exodus show", cmd: "cargo test 2>&1 | exodus show", does: "Pipe output into the window", out: "# the result lands in a scratch file you can edit and save" },
  { name: "exodus notify", cmd: 'exodus notify "Build finished"', does: "Send a desktop notification", out: "# a notification from Exodus: Build finished" },
  { name: "exodus agents", cmd: "exodus agents", does: "Ask who is working", out: "working      Claude Code · noah's ark\nwaiting      Codex · jericho" },
  { name: "exodus focus", cmd: "exodus focus manna", does: "Jump to a session", out: "# the window comes to the front, showing manna" },
  { name: "exodus events", cmd: "exodus events --json", does: "Follow what happens", out: '{"name":"Codex","event":"focus","host":"local", ...}' },
  { name: "exodus theme", cmd: "exodus theme list", does: "See the themes", out: "  Exodus Dark (dark)\n  Dracula (dark)\n* Monokai (dark)\n  Catppuccin Latte (light)\n  ..." },
  { name: "exodus peek", cmd: "exodus peek 0192b4d5-0a44-7cc3-98c4-dc0c0c07398f", does: "Find out what a text is", out: "UUID v7 · 2024-10-22 12:25 · 2 years ago" },
  { name: "exodus format", cmd: "echo '{\"a\":1,\"b\":[1,2]}' | exodus format --lang json", does: "Format JSON, YAML, CSS, XML", out: '{\n  "a": 1,\n  "b": [\n    1,\n    2\n  ]\n}' },
];

export const EXTRAS: [string, string][] = [
  ["Many machines", "Local and remote Rex servers side by side, over Tailscale or an SSH tunnel."],
  ["Notes", "Markdown notes that open in their own tab and live as plain files on your disk."],
  ["Editor", "Quick edits without leaving the window. It also formats JSON, YAML, CSS, HTML and XML."],
  ["Decoder", "Right-click a JWT, a UUID, a timestamp or Base64 to read what it says."],
  ["Your shortcuts", "Rebind every key, or import your VS Code keybindings."],
  ["Two languages", "English and Brazilian Portuguese."],
];
