//! Vidro Automático (DESIGN.md § Vidro): a lateral só fica translúcida se
//! alguém desfoca o fundo de verdade; senão, sólida.
//!
//! - [`wayland`]: o compositor anuncia `ext_background_effect_manager_v1`
//!   ou `org_kde_kwin_blur_manager` (o GPUI pede o desfoque sozinho com
//!   `WindowBackgroundAppearance::Blurred`).
//! - [`gnome`]: extensão do GNOME Shell que desfoca janelas (Liquid Glass,
//!   Blur my Shell) ativa, pelo D-Bus `org.gnome.Shell.Extensions`,
//!   acompanhando `ExtensionStateChanged`.
//!
//! [`translucent`] junta o modo do config com o suporte; [`watch`] roda a
//! detecção numa thread e manda cada mudança para a UI.

pub mod gnome;
pub mod wayland;

use exodus_core::config::GlassMode;

/// Quem pode desfocar o fundo da janela.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Support {
    /// Protocolo do compositor anunciado (nome da interface Wayland).
    pub protocol: Option<String>,
    /// UUID da extensão do GNOME ativa que desfoca.
    pub extension: Option<String>,
}

impl Support {
    /// Algum desfoque disponível?
    #[must_use]
    pub const fn available(&self) -> bool {
        self.protocol.is_some() || self.extension.is_some()
    }

    /// Texto para a tela Aparência.
    #[must_use]
    pub fn describe(&self) -> String {
        match (&self.protocol, &self.extension) {
            (_, Some(ext)) => t!(
                "settings.appearance.glass_extension",
                name = short_uuid(ext)
            ),
            (Some(p), None) => t!("settings.appearance.glass_compositor", name = p),
            (None, None) => t!("settings.appearance.glass_none").to_owned(),
        }
    }
}

fn short_uuid(uuid: &str) -> &str {
    uuid.split('@').next().unwrap_or(uuid)
}

/// A lateral fica translúcida? Ligado força, Desligado nunca; Automático
/// só com suporte.
#[must_use]
pub const fn translucent(mode: GlassMode, support: &Support) -> bool {
    match mode {
        GlassMode::On => true,
        GlassMode::Off => false,
        GlassMode::Auto => support.available(),
    }
}

/// Detecta numa thread: o protocolo uma vez, a extensão agora e a cada
/// `ExtensionStateChanged`. Manda o [`Support`] inicial e cada mudança.
/// Sem Wayland nem sessão D-Bus = um `Support` vazio (sólido).
#[must_use]
pub fn watch() -> async_channel::Receiver<Support> {
    let (tx, rx) = async_channel::unbounded();
    let spawned = std::thread::Builder::new()
        .name("exodus-glass".into())
        .spawn(move || {
            let protocol = wayland::blur_protocol();
            let send = |extension: Option<String>| {
                let support = Support {
                    protocol: protocol.clone(),
                    extension,
                };
                tracing::debug!(?support, "vidro");
                tx.send_blocking(support).is_ok()
            };
            match gnome::ZbusExtensions::connect() {
                Ok(bus) => gnome::follow(bus, send),
                Err(e) => {
                    tracing::debug!(error = %e, "sem GNOME Shell no D-Bus");
                    send(None);
                }
            }
        });
    if let Err(e) = spawned {
        tracing::warn!(error = %e, "thread do vidro não subiu");
    }
    rx
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modo_e_suporte_decidem() {
        let none = Support::default();
        let ext = Support {
            extension: Some("liquid-glass@x".into()),
            ..Support::default()
        };
        let proto = Support {
            protocol: Some("org_kde_kwin_blur_manager".into()),
            ..Support::default()
        };
        assert!(!translucent(GlassMode::Auto, &none));
        assert!(translucent(GlassMode::Auto, &ext));
        assert!(translucent(GlassMode::Auto, &proto));
        assert!(translucent(GlassMode::On, &none));
        assert!(!translucent(GlassMode::Off, &ext));
        assert!(ext.describe().contains("liquid-glass"));
        assert!(none.describe().contains("sólido"));
    }
}
