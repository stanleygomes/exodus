//! Process tables: AI agents and running languages or tools.

use super::ForegroundProcess;

/// An AI agent we know how to recognise.
pub(super) struct AgentDef {
    pub icon: &'static str,
    pub title: &'static str,
    /// Executable names, npm package names and `app` values (lowercase).
    pub names: &'static [&'static str],
}

const fn a(icon: &'static str, title: &'static str, names: &'static [&'static str]) -> AgentDef {
    AgentDef { icon, title, names }
}

const AGENTS: &[AgentDef] = &[
    a("agent.claude", "Claude Code", &["claude", "claude-code"]),
    a("agent.codex", "Codex", &["codex", "codex-cli"]),
    a("agent.gemini", "Gemini CLI", &["gemini", "gemini-cli"]),
    a("agent.antigravity", "Antigravity", &["agy", "antigravity"]),
    a("agent.grok", "Grok", &["grok", "grok-cli"]),
    a("agent.aider", "Aider", &["aider", "aider-chat"]),
    a("agent.opencode", "OpenCode", &["opencode", "opencode-ai"]),
    a("agent.cursor", "Cursor Agent", &["cursor-agent"]),
    a("agent.copilot", "Copilot", &["copilot", "copilot-cli"]),
    a("agent.amp", "Amp", &["amp"]),
    a("agent.crush", "Crush", &["crush"]),
    a("agent.goose", "Goose", &["goose"]),
    a("agent.qwen", "Qwen Code", &["qwen", "qwen-code"]),
    a("agent.kimi", "Kimi", &["kimi", "kimi-cli"]),
    a("agent.droid", "Droid", &["droid"]),
    a("agent.kiro", "Kiro", &["kiro", "kiro-cli"]),
    a("agent.cline", "Cline", &["cline"]),
];

/// Names that run a script or a package (the agent may hide in the args).
#[rustfmt::skip]
const INTERPRETERS: &[&str] = &[
    "node", "nodejs", "bun", "bunx", "deno", "npx", "pnpm", "pnpx", "yarn", "npm", "uv", "uvx", "pipx",
];

/// Runtimes and tools: `(process stem, icon id)`.
#[rustfmt::skip]
const RUNTIMES: &[(&str, &str)] = &[
    ("node", "lang.node"), ("nodejs", "lang.node"), ("npm", "lang.node"),
    ("npx", "lang.node"), ("pnpm", "lang.node"), ("yarn", "lang.node"),
    ("bun", "lang.bun"), ("bunx", "lang.bun"), ("deno", "lang.deno"),
    ("python", "lang.python"), ("python3", "lang.python"),
    ("ipython", "lang.python"), ("pip", "lang.python"), ("uv", "lang.python"),
    ("php", "lang.php"), ("composer", "lang.php"), ("artisan", "fw.laravel"),
    ("java", "lang.java"), ("gradle", "lang.java"), ("gradlew", "lang.java"),
    ("mvn", "lang.java"), ("mvnw", "lang.java"), ("kotlin", "lang.kotlin"),
    ("go", "lang.go"), ("cargo", "lang.rust"), ("rustc", "lang.rust"),
    ("rustup", "lang.rust"), ("ruby", "lang.ruby"), ("irb", "lang.ruby"),
    ("bundle", "lang.ruby"), ("rails", "lang.ruby"), ("dotnet", "lang.dotnet"),
    ("elixir", "lang.elixir"), ("iex", "lang.elixir"), ("mix", "lang.elixir"),
    ("dart", "lang.dart"), ("flutter", "fw.flutter"), ("swift", "lang.swift"),
    ("zig", "lang.zig"), ("lua", "lang.lua"), ("luajit", "lang.lua"),
    ("docker", "tool.docker"), ("docker-compose", "tool.docker"),
    ("podman", "tool.docker"), ("vim", "tool.vim"), ("vi", "tool.vim"),
    ("nvim", "tool.neovim"), ("ssh", "tool.ssh"), ("mosh", "tool.ssh"),
    ("git", "tool.git"), ("terraform", "tool.terraform"),
    ("tofu", "tool.terraform"), ("kubectl", "tool.kubernetes"),
    ("helm", "tool.helm"), ("psql", "tool.postgres"), ("mysql", "tool.mysql"),
    ("redis-cli", "tool.redis"), ("sqlite3", "tool.sqlite"),
    ("mongosh", "tool.mongodb"), ("cmake", "tool.cmake"),
];

/// Shells never count as a running tool.
#[rustfmt::skip]
const SHELLS: &[&str] = &["sh", "bash", "zsh", "fish", "dash", "nu", "elvish", "xonsh", "ksh", "tcsh", "csh"];

/// Path segments that carry no information.
const NOISE: &[&str] = &[
    "bin",
    "lib",
    "dist",
    "cli",
    "index",
    "main",
    "src",
    "node_modules",
    "",
];

/// Lowercase file stem of one path segment (`cli.js` becomes `cli`).
fn stem(segment: &str) -> String {
    let lower = segment.to_lowercase();
    for ext in [".js", ".mjs", ".cjs", ".ts", ".py", ".exe", ".sh"] {
        if let Some(s) = lower.strip_suffix(ext) {
            return s.to_owned();
        }
    }
    lower
}

/// File stem of a path, plus its package folder when under `node_modules`.
fn tail_segments(path: &str) -> Vec<String> {
    let take = if path.contains("node_modules/") { 2 } else { 1 };
    path.rsplit('/')
        .take(take)
        .map(stem)
        .filter(|s| !NOISE.contains(&s.as_str()))
        .collect()
}

/// Base name of the process, as a lowercase stem.
pub(super) fn process_stem(p: &ForegroundProcess) -> String {
    let argv0 = p.argv0.as_deref().and_then(|a| a.split_whitespace().next());
    let raw = argv0.unwrap_or(&p.name);
    stem(raw.rsplit('/').next().unwrap_or(raw))
}

/// The process is a shell (`zsh`, `-bash`...): nothing runs on top of it.
#[must_use]
pub fn is_shell(p: &ForegroundProcess) -> bool {
    SHELLS.contains(&stem(p.name.trim_start_matches('-')).as_str())
}

fn find_agent(token: &str) -> Option<&'static AgentDef> {
    AGENTS.iter().find(|d| d.names.contains(&token))
}

/// Agent by `app` value from `program_status`.
pub(super) fn agent_for_app(app: &str) -> Option<&'static AgentDef> {
    find_agent(&stem(app.trim()))
}

/// Agent by the foreground process, also behind node/bun/python scripts.
pub(super) fn agent_for_process(p: &ForegroundProcess) -> Option<&'static AgentDef> {
    let direct = [stem(&p.name), process_stem(p)];
    if let Some(d) = direct.iter().find_map(|t| find_agent(t)) {
        return Some(d);
    }
    let mut paths: Vec<&str> = p.script.iter().map(String::as_str).collect();
    let interpreter = INTERPRETERS.contains(&direct[0].as_str())
        || INTERPRETERS.contains(&direct[1].as_str())
        || direct[0].starts_with("python");
    if interpreter {
        paths.extend(
            p.argv
                .iter()
                .skip(1)
                .map(String::as_str)
                .filter(|a| !a.starts_with('-'))
                .take(2),
        );
    }
    if let Some(argv0) = p.argv0.as_deref() {
        paths.push(argv0.split_whitespace().next().unwrap_or(argv0));
    }
    paths
        .iter()
        .flat_map(|path| tail_segments(path))
        .find_map(|t| find_agent(&t))
}

/// Icon of the language or tool the process runs, if known.
pub(super) fn runtime_for_process(p: &ForegroundProcess) -> Option<&'static str> {
    if is_shell(p) {
        return None;
    }
    let find = |token: &str| {
        let key = if token.starts_with("python") {
            "python"
        } else {
            token
        };
        RUNTIMES
            .iter()
            .find(|(n, _)| *n == key)
            .map(|(_, icon)| *icon)
    };
    find(&stem(&p.name)).or_else(|| find(&process_stem(p)))
}

/// Every icon id the process tables can return.
#[cfg(test)]
pub(super) fn referenced_icons() -> Vec<&'static str> {
    let agents = AGENTS.iter().map(|d| d.icon);
    agents.chain(RUNTIMES.iter().map(|(_, i)| *i)).collect()
}
