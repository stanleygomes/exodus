//! O texto das etapas da boas-vindas (as chaves `welcome.*`).

macro_rules! ui {
    ($name:literal) => {
        include_bytes!(concat!("../../../assets/ui/", $name, ".svg"))
    };
}

/// Um recurso da lista: ícone, título e descrição.
pub(super) type Feature = (&'static [u8], &'static str, &'static str);

/// Uma etapa: título, subtítulo e os recursos.
pub(super) struct Step {
    pub(super) title: &'static str,
    pub(super) subtitle: &'static str,
    pub(super) features: [Feature; 3],
}

pub(super) fn steps() -> [Step; super::STEPS] {
    [intro(), agents(), panel(), yours()]
}

fn intro() -> Step {
    Step {
        title: t!("welcome.intro.title"),
        subtitle: t!("welcome.intro.subtitle"),
        features: [
            (
                ui!("prompt"),
                t!("welcome.intro.persist"),
                t!("welcome.intro.persist_text"),
            ),
            (
                ui!("split-right"),
                t!("welcome.intro.panes"),
                t!("welcome.intro.panes_text"),
            ),
            (
                ui!("search"),
                t!("welcome.intro.search"),
                t!("welcome.intro.search_text"),
            ),
        ],
    }
}

fn agents() -> Step {
    Step {
        title: t!("welcome.agents.title"),
        subtitle: t!("welcome.agents.subtitle"),
        features: [
            (
                ui!("settings-notifications"),
                t!("welcome.agents.waiting"),
                t!("welcome.agents.waiting_text"),
            ),
            (
                ui!("reopen"),
                t!("welcome.agents.jump"),
                t!("welcome.agents.jump_text"),
            ),
            (
                ui!("settings-power"),
                t!("welcome.agents.awake"),
                t!("welcome.agents.awake_text"),
            ),
        ],
    }
}

fn panel() -> Step {
    Step {
        title: t!("welcome.panel.title"),
        subtitle: t!("welcome.panel.subtitle"),
        features: [
            (
                ui!("git-branch"),
                t!("welcome.panel.git"),
                t!("welcome.panel.git_text"),
            ),
            (
                ui!("settings-files"),
                t!("welcome.panel.files"),
                t!("welcome.panel.files_text"),
            ),
            (
                ui!("note"),
                t!("welcome.panel.notes"),
                t!("welcome.panel.notes_text"),
            ),
        ],
    }
}

fn yours() -> Step {
    Step {
        title: t!("welcome.yours.title"),
        subtitle: t!("welcome.yours.subtitle"),
        features: [
            (
                ui!("settings-appearance"),
                t!("welcome.yours.themes"),
                t!("welcome.yours.themes_text"),
            ),
            (
                ui!("settings-shortcuts"),
                t!("welcome.yours.keys"),
                t!("welcome.yours.keys_text"),
            ),
            (
                ui!("settings-hosts"),
                t!("welcome.yours.hosts"),
                t!("welcome.yours.hosts_text"),
            ),
        ],
    }
}
