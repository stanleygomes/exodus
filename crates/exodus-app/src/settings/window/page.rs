//! As categorias das Configurações.

/// Categorias (PLAN §7.1), na ordem da lista.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    /// Hosts.
    Hosts,
    /// Aparência.
    Appearance,
    /// Idioma.
    Language,
    /// Terminal.
    Terminal,
    /// Abas.
    Tabs,
    /// Energia.
    Power,
    /// Notificações.
    Notifications,
    /// Atalhos.
    Shortcuts,
    /// Agentes de IA (a skill do Exodus).
    Agents,
    /// O Moses, o agente da máquina.
    Moses,
    /// Arquivos.
    Files,
    /// Sobre.
    About,
}

impl Page {
    /// Todas, na ordem.
    pub const ALL: [Self; 12] = [
        Self::Hosts,
        Self::Appearance,
        Self::Language,
        Self::Terminal,
        Self::Tabs,
        Self::Power,
        Self::Notifications,
        Self::Shortcuts,
        Self::Agents,
        Self::Moses,
        Self::Files,
        Self::About,
    ];

    /// Nome na lista (no idioma da interface).
    #[must_use]
    pub fn title(self) -> &'static str {
        match self {
            Self::Hosts => t!("settings.page.hosts"),
            Self::Appearance => t!("settings.page.appearance"),
            Self::Language => t!("settings.page.language"),
            Self::Terminal => t!("settings.page.terminal"),
            Self::Tabs => t!("settings.page.tabs"),
            Self::Power => t!("settings.page.power"),
            Self::Notifications => t!("settings.page.notifications"),
            Self::Shortcuts => t!("settings.page.shortcuts"),
            Self::Agents => t!("settings.page.agents"),
            Self::Moses => t!("settings.page.moses"),
            Self::Files => t!("settings.page.files"),
            Self::About => t!("settings.page.about"),
        }
    }

    /// Ícone da categoria (SVG nosso, mesmo traço dos ícones da casca).
    pub(super) const fn icon(self) -> &'static [u8] {
        macro_rules! ui {
            ($name:literal) => {
                include_bytes!(concat!("../../../assets/ui/settings-", $name, ".svg"))
            };
        }
        match self {
            Self::Hosts => ui!("hosts"),
            Self::Appearance => ui!("appearance"),
            Self::Language => ui!("language"),
            Self::Terminal => ui!("terminal"),
            Self::Tabs => ui!("tabs"),
            Self::Power => ui!("power"),
            Self::Notifications => ui!("notifications"),
            Self::Shortcuts => ui!("shortcuts"),
            Self::Agents => ui!("agents"),
            Self::Moses => ui!("moses"),
            Self::Files => ui!("files"),
            Self::About => ui!("about"),
        }
    }
}
