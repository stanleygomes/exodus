//! A descrição dos métodos (`exodus api`): onde rodam, o comando
//! equivalente e os parâmetros. Em inglês, como o `rex api`.

use serde_json::{Value, json};

/// Onde um método roda.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Runs {
    /// No Exodus aberto, pelo socket (ou `exodus call`).
    App,
    /// No próprio comando, sem janela.
    Local,
}

/// Um parâmetro de um método.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Param {
    /// O nome no fio.
    pub name: &'static str,
    /// O tipo JSON (`"string"`, `"integer"`…).
    pub kind: &'static str,
    /// Obrigatório.
    pub required: bool,
    /// O que é.
    pub doc: &'static str,
}

/// Um método da API.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Method {
    /// O nome (`"diff"`).
    pub name: &'static str,
    /// Onde roda.
    pub runs: Runs,
    /// O comando equivalente.
    pub usage: &'static str,
    /// O que faz e o que devolve.
    pub doc: &'static str,
    /// Os parâmetros (vazio nos locais: eles leem argumentos).
    pub params: &'static [Param],
}

const fn opt(name: &'static str, kind: &'static str, doc: &'static str) -> Param {
    Param {
        name,
        kind,
        required: false,
        doc,
    }
}

const fn req(name: &'static str, kind: &'static str, doc: &'static str) -> Param {
    Param {
        name,
        kind,
        required: true,
        doc,
    }
}

/// Todos os métodos, na ordem do `exodus api`.
pub const METHODS: &[Method] = &[
    Method {
        name: "status",
        runs: Runs::App,
        usage: "exodus status",
        doc: "Whether Exodus is open. Returns {version, pid}.",
        params: &[],
    },
    Method {
        name: "diff",
        runs: Runs::App,
        usage: "exodus diff <old> <new>",
        doc: "Compare two files: new opens in the side card with the diff against old. \
              Opens Exodus if it is closed.",
        params: &[
            req("old", "string", "absolute path of the old side"),
            req("new", "string", "absolute path of the new side"),
        ],
    },
    Method {
        name: "open",
        runs: Runs::App,
        usage: "exodus open <file>[:line[:col]]",
        doc: "Open a file in the side card editor, at a line and column if given. \
              Opens Exodus if it is closed.",
        params: &[
            req("path", "string", "absolute path"),
            opt("line", "integer", "line, from 1"),
            opt("col", "integer", "column, from 1"),
        ],
    },
    Method {
        name: "show",
        runs: Runs::App,
        usage: "<command> | exodus show [file|-] [--name <name.ext>] [--format]",
        doc: "Show a text in the side card, in a new scratch file the user can edit and \
              save: a result an agent wants the user to see. The name's extension picks \
              the highlighting. Returns {path}. Opens Exodus if it is closed.",
        params: &[
            req("text", "string", "the text (up to about 1 MiB)"),
            opt("name", "string", "scratch file name, like result.json"),
        ],
    },
    Method {
        name: "notify",
        runs: Runs::App,
        usage: "exodus notify <text> [--title <title>]",
        doc: "A desktop notification from Exodus: an agent calling the user.",
        params: &[
            req("body", "string", "the text"),
            opt("title", "string", "the title (default: Exodus)"),
        ],
    },
    Method {
        name: "tabs",
        runs: Runs::App,
        usage: "exodus tabs",
        doc: "What the window shows, across every host: {hosts: [{id, label, status, \
              sessions: [{id, label, tabs: [{id, kind, name, title, cwd, app, agent, \
              active, path}]}]}]}. Session and tab ids are Rex ids: rex -S <host> \
              takes them (send, capture, split).",
        params: &[],
    },
    Method {
        name: "agents",
        runs: Runs::App,
        usage: "exodus agents",
        doc: "Tabs running an agent: [{host, session, session_label, tab, name, agent, \
              since_ms, message}]. agent is working, blocked (waiting for the user), done \
              or error.",
        params: &[],
    },
    Method {
        name: "focus",
        runs: Runs::App,
        usage: "exodus focus [<session> [<tab>]] [--host <host>]",
        doc: "Bring the window to the front and, if given, show a tab. Ids or names; \
              without a tab, the session's current tab. Returns {host, session, tab}.",
        params: &[
            opt("session", "string", "session id or label"),
            opt("tab", "string", "tab id or name"),
            opt(
                "host",
                "string",
                "host id or name (default: any, local first)",
            ),
        ],
    },
    Method {
        name: "events",
        runs: Runs::App,
        usage: "exodus events",
        doc: "Keep the connection open and receive one JSON line per event: \
              {event: \"agent\", host, session, tab, name, state, previous} when an \
              agent changes state, {event: \"focus\", host, session, tab, name} when \
              the shown tab changes. The first line is the reply {result: \
              {subscribed: true}}.",
        params: &[],
    },
    Method {
        name: "themes",
        runs: Runs::App,
        usage: "exodus theme list",
        doc: "The themes the open Exodus loaded and the ones in use: {mode, light, dark, \
              in_use, dir, themes: [{name, dark, builtin}]}. mode is auto, light or dark; \
              in_use is the theme painted now. A file saved in dir shows up here (and in \
              Settings) without a restart.",
        params: &[],
    },
    Method {
        name: "set_theme",
        runs: Runs::App,
        usage: "exodus theme set <name> [--show]",
        doc: "Use a theme for its side: a dark theme becomes the dark theme, a light one \
              the light theme. With show, the mode is pinned to that side (no longer auto) so it paints now. \
              Returns {name, side, in_use}.",
        params: &[
            req("name", "string", "theme name, as theme list shows it"),
            opt("show", "boolean", "switch the mode to the theme's side"),
        ],
    },
    Method {
        name: "format",
        runs: Runs::Local,
        usage: "exodus format [file|-] [--lang <lang>] [--minify]",
        doc: "Format JSON, YAML, CSS, SCSS, Less, HTML or XML to stdout. The language comes \
              from the extension or --lang. Exit 1 with line:column on a syntax error.",
        params: &[],
    },
    Method {
        name: "jwt",
        runs: Runs::Local,
        usage: "exodus jwt [token|-]",
        doc: "Decode a JWT (signature not verified). Returns {header, payload, times, \
              expired}.",
        params: &[],
    },
    Method {
        name: "peek",
        runs: Runs::Local,
        usage: "exodus peek [text|-]",
        doc: "Say what a text is and decode it: JWT, JSON, UUID, Unix timestamp, Base64, \
              URL. Returns a list of {kind, …}.",
        params: &[],
    },
    Method {
        name: "notes",
        runs: Runs::Local,
        usage: "exodus notes [list | search <words> | show <id> | new <title> [-|file] \
                | append <id> <text|->]",
        doc: "The Exodus notes (Markdown files): list and search return [{id, title, \
              modified, preview}], show prints the text, new returns {id}, append adds a \
              line at the end. An open Exodus picks up the change.",
        params: &[],
    },
    Method {
        name: "moses",
        runs: Runs::Local,
        usage: "exodus moses routine [list | show <id> | add --name <n> (--cron <c> | --at \
                <YYYY-MM-DD HH:MM>) --prompt <p> | edit <id> [--name …] [--cron …|--at …] \
                [--prompt …] [--enable|--disable] | rm <id> | run <id> | runs <id> | sync]",
        doc: "The routines of Moses, the agent of the machine: each one runs the configured \
              agent without a screen in ~/.config/exodus/moses with its prompt, on a 5-field \
              cron (local time) or once at a date, from a systemd --user timer that runs \
              with Exodus closed. list returns [{id, name, when, enabled, next, last}], add \
              and edit return the routine, run waits and returns {started, finished, code, \
              log}, runs returns the last ones, newest first.",
        params: &[],
    },
    Method {
        name: "theme",
        runs: Runs::Local,
        usage: "exodus theme [check <file> | install <file> [--name <name>]]",
        doc: "Terminal themes in the Ghostty format (key = value lines). check validates a \
              file: {name, dark, ok, errors, warnings}, exit 1 on errors; warnings are low \
              contrast and unknown exodus-* keys. install checks and, without errors, saves \
              it in the themes folder (name = file name or --name) and waits for an open \
              Exodus to load it. Returns {name, path, dark, warnings, loaded}; loaded is \
              null when Exodus is closed.",
        params: &[],
    },
    Method {
        name: "skill",
        runs: Runs::Local,
        usage: "exodus skill [install [--agent <claude|codex|agy|copilot|all>] [--dir <skills dir>]]",
        doc: "The agent skill that teaches how to drive Exodus. Without arguments, prints \
              it. install writes <skills dir>/exodus/SKILL.md for each agent: claude \
              (~/.claude/skills), codex (~/.agents/skills, the open standard other agents \
              read too), agy (~/.gemini/config/skills), copilot (~/.copilot/skills). \
              Without --agent or --dir: every agent found in HOME, plus ~/.agents/skills. \
              Returns [{agent, path}].",
        params: &[],
    },
    Method {
        name: "version",
        runs: Runs::Local,
        usage: "exodus version",
        doc: "The version that runs and how it was installed: {version, install, exe}. \
              install is installer (the one-line installer, with prefix), deb, appimage \
              or other.",
        params: &[],
    },
    Method {
        name: "update",
        runs: Runs::Local,
        usage: "exodus update [--check | --list | <version>]",
        doc: "Releases on GitHub. --check says whether a newer one exists: {current, \
              latest, newer}. --list returns the latest ones, newest first: [{version, \
              prerelease, packaged, installed}]; packaged is false for a few minutes \
              after a release is cut. Without arguments it installs the latest, with a \
              version that one (older ones too): installed by the one-line installer, it \
              runs it again in the same prefix; by the .deb or as an AppImage, it prints \
              how to get it.",
        params: &[],
    },
];

/// Um método pelo nome.
#[must_use]
pub fn method(name: &str) -> Option<&'static Method> {
    METHODS.iter().find(|m| m.name == name)
}

/// A descrição de um método em JSON (`exodus api --json`).
#[must_use]
pub fn describe(m: &Method) -> Value {
    let params: Vec<Value> = m
        .params
        .iter()
        .map(|p| json!({ "name": p.name, "type": p.kind, "required": p.required, "doc": p.doc }))
        .collect();
    let runs = match m.runs {
        Runs::App => "app",
        Runs::Local => "local",
    };
    json!({ "name": m.name, "runs": runs, "usage": m.usage, "doc": m.doc, "params": params })
}
