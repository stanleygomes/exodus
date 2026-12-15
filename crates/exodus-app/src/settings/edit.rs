//! Cada controle da janela de Configurações vira um [`Edit`], aplicado ao
//! config sem GPUI (o mesmo caminho nos testes de ida e volta do arquivo).

use exodus_core::config::{
    CloseLastTab, Config, CursorStyle, GlassMode, InhibitSuspend, ThemeMode,
};

/// Menor e maior tamanho de fonte aceitos pelo `config.toml`.
pub const FONT_RANGE: (f64, f64) = (6.0, 72.0);
/// Passo do −/+ da intensidade do vidro (0–20).
pub const GLASS_STEP: i16 = 2;

/// Uma mudança feita na janela.
#[derive(Debug, Clone, PartialEq)]
pub enum Edit {
    /// Automático / Claro / Escuro.
    Mode(ThemeMode),
    /// Tema usado no modo claro.
    LightTheme(String),
    /// Tema usado no modo escuro.
    DarkTheme(String),
    /// Tema de um lado (`true` = escuro) e o modo fixado nesse lado: o
    /// clique num tema do lado que não está em uso (dono, 2026-12-14:
    /// "clicar no light theme não altera o tema").
    ShowTheme(String, bool),
    /// Vidro Automático / Ligado / Desligado.
    Glass(GlassMode),
    /// Idioma da interface (`auto` ou a etiqueta de um catálogo).
    Language(String),
    /// Intensidade do vidro, somando o passo (com sinal).
    GlassIntensity(i16),
    /// Família da fonte (`monospace` = automática).
    FontFamily(String),
    /// Tamanho da fonte, somando o passo (com sinal).
    FontSize(f64),
    /// Tamanho da fonte escolhido no slider.
    SetFontSize(f64),
    /// Intensidade do vidro escolhida no slider, 0–20.
    SetGlassIntensity(u8),
    /// Formato do cursor.
    Cursor(CursorStyle),
    /// Cursor piscante.
    Blink(bool),
    /// Fechar a última aba.
    CloseLast(CloseLastTab),
    /// Impedir suspensão.
    Inhibit(InhibitSuspend),
    /// Ignorar a tampa.
    Lid(bool),
    /// Notificações ligadas.
    Notify(bool),
    /// Som nas notificações.
    Sound(bool),
    /// Só notificar com a janela sem foco.
    OnlyUnfocused(bool),
    /// Avisar de versão nova do Exodus.
    Updates(bool),
}

/// Aplica a mudança (valores fora da faixa ficam no limite).
pub fn apply(edit: &Edit, c: &mut Config) {
    match edit {
        Edit::Mode(m) => c.appearance.mode = *m,
        Edit::LightTheme(t) => c.appearance.light_theme.clone_from(t),
        Edit::DarkTheme(t) => c.appearance.dark_theme.clone_from(t),
        Edit::ShowTheme(t, true) => {
            c.appearance.dark_theme.clone_from(t);
            c.appearance.mode = ThemeMode::Dark;
        }
        Edit::ShowTheme(t, false) => {
            c.appearance.light_theme.clone_from(t);
            c.appearance.mode = ThemeMode::Light;
        }
        Edit::Glass(g) => c.appearance.glass = *g,
        Edit::Language(l) => c.appearance.language.clone_from(l),
        Edit::GlassIntensity(d) => {
            let v = (i16::from(c.appearance.glass_intensity) + d).clamp(0, 20);
            c.appearance.glass_intensity = u8::try_from(v).unwrap_or(12);
        }
        Edit::SetGlassIntensity(v) => c.appearance.glass_intensity = (*v).min(20),
        Edit::SetFontSize(v) => {
            c.terminal.font_size = v.clamp(FONT_RANGE.0, FONT_RANGE.1);
        }
        Edit::FontFamily(f) => c.terminal.font_family.clone_from(f),
        Edit::FontSize(d) => {
            c.terminal.font_size = (c.terminal.font_size + d).clamp(FONT_RANGE.0, FONT_RANGE.1);
        }
        Edit::Cursor(s) => c.terminal.cursor_style = *s,
        Edit::Blink(b) => c.terminal.cursor_blink = *b,
        Edit::CloseLast(v) => c.tabs.close_last = *v,
        Edit::Inhibit(v) => c.power.inhibit_suspend = *v,
        Edit::Lid(v) => c.power.inhibit_lid = *v,
        Edit::Notify(v) => c.notifications.enabled = *v,
        Edit::Sound(v) => c.notifications.sound = *v,
        Edit::OnlyUnfocused(v) => c.notifications.only_unfocused = *v,
        Edit::Updates(v) => c.notifications.updates = *v,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn passos_respeitam_os_limites() {
        let mut c = Config::default();
        apply(&Edit::FontSize(100.0), &mut c);
        assert_eq!(c.terminal.font_size, FONT_RANGE.1);
        apply(&Edit::FontSize(-1000.0), &mut c);
        assert_eq!(c.terminal.font_size, FONT_RANGE.0);
        for _ in 0..20 {
            apply(&Edit::GlassIntensity(GLASS_STEP), &mut c);
        }
        assert_eq!(c.appearance.glass_intensity, 20);
        apply(&Edit::GlassIntensity(-100), &mut c);
        assert_eq!(c.appearance.glass_intensity, 0);
    }
}
