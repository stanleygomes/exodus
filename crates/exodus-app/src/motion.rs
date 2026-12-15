//! Movimento (DESIGN.md "Movimento"): as curvas e molas do app num lugar
//! só, para tudo mexer do mesmo jeito (cara de macOS: entra rápido,
//! assenta devagar, sem enfeite). Todas respeitam `App::reduce_motion`
//! (o GPUI desenha direto o estado final).

use std::time::Duration;

use gpui::{
    Animation, AnimationElement, AnimationExt, ElementId, IntoElement, SpringConfig, Styled, px,
};

/// Mola de layout: firme e sem quicar (divisórias, painéis abrindo e
/// fechando). Assenta em ~250 ms.
pub const LAYOUT: SpringConfig = SpringConfig::new(380.0, 37.0, 1.0);

/// Mola com um quique leve (chevron, chave liga/desliga).
pub const SNAPPY: SpringConfig = SpringConfig::new(520.0, 34.0, 1.0);

/// Entrada de flutuante (menu, busca, diálogo).
pub const POP: Duration = Duration::from_millis(170);

/// Entrada da folha de Configurações.
pub const SHEET: Duration = Duration::from_millis(260);

/// Painel recolhendo antes de fechar (a mola [`LAYOUT`] quase assentou).
pub const COLLAPSE: Duration = Duration::from_millis(220);

/// Troca de página e conteúdo que aparece (grupo da lateral).
pub const REVEAL: Duration = Duration::from_millis(200);

/// Quanto o flutuante desce ao entrar (px).
const POP_RISE: f32 = 6.0;

/// Quanto a folha sobe ao entrar (px).
const SHEET_RISE: f32 = 18.0;

/// Quanto o conteúdo que aparece desce até o lugar (px; negativo =
/// começa acima, como se desdobrasse do cabeçalho).
const REVEAL_RISE: f32 = -4.0;

/// Ease-out cúbico: arranca rápido e assenta devagar (o `ease-out` do
/// macOS). `t` em 0..1.
#[must_use]
pub fn ease_out(t: f32) -> f32 {
    let inv = 1.0 - t.clamp(0.0, 1.0);
    1.0 - inv * inv * inv
}

/// As entradas do app, encadeáveis em qualquer elemento com estilo.
pub trait MotionExt: IntoElement + Styled + Sized + 'static {
    /// Entra com fade e descendo um pouco (menus e flutuantes). Reinicia
    /// quando o `id` muda ou o elemento volta à tela.
    fn pop_in(self, id: impl Into<ElementId>) -> AnimationElement<Self> {
        fade_rise(self, id, POP, -POP_RISE)
    }

    /// Entra com fade e subindo (folha de Configurações, diálogo).
    fn sheet_in(self, id: impl Into<ElementId>) -> AnimationElement<Self> {
        fade_rise(self, id, SHEET, SHEET_RISE)
    }

    /// Aparece com fade, descendo um pouco até o lugar (página nova,
    /// grupo da lateral que abriu).
    fn reveal(self, id: impl Into<ElementId>) -> AnimationElement<Self> {
        fade_rise(self, id, REVEAL, REVEAL_RISE)
    }

    /// Some com fade (painel fechando).
    fn fade_out(self, id: impl Into<ElementId>, duration: Duration) -> AnimationElement<Self> {
        self.with_animation(
            id,
            Animation::new(duration).with_easing(ease_out),
            |el, t| el.opacity(1.0 - t),
        )
    }

    /// Só fade (véu escuro atrás de folha e diálogo).
    fn fade_in(self, id: impl Into<ElementId>, duration: Duration) -> AnimationElement<Self> {
        self.with_animation(
            id,
            Animation::new(duration).with_easing(ease_out),
            |el, t| el.opacity(t),
        )
    }
}

impl<E: IntoElement + Styled + 'static> MotionExt for E {}

/// Fade de entrada com deslocamento vertical: começa `rise` px abaixo
/// (negativo = acima) e chega no lugar. O deslocamento é relativo (não
/// mexe no layout em volta), então não serve para elemento `absolute`.
fn fade_rise<E>(
    el: E,
    id: impl Into<ElementId>,
    duration: Duration,
    rise: f32,
) -> AnimationElement<E>
where
    E: IntoElement + Styled + 'static,
{
    el.with_animation(
        id,
        Animation::new(duration).with_easing(ease_out),
        move |el, t| el.opacity(t).relative().top(px(rise * (1.0 - t))),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ease_out_vai_de_zero_a_um_sem_passar() {
        assert!(ease_out(0.0).abs() < f32::EPSILON);
        assert!((ease_out(1.0) - 1.0).abs() < f32::EPSILON);
        assert!(ease_out(-1.0).abs() < f32::EPSILON);
        assert!((ease_out(2.0) - 1.0).abs() < f32::EPSILON);
        // Rápido no começo: na metade do tempo já passou bem da metade.
        assert!(ease_out(0.5) > 0.8);
    }

    #[test]
    fn molas_assentam_rapido() {
        for spring in [LAYOUT, SNAPPY] {
            let (w0, zeta) = spring.canonical();
            assert!((0.6..=1.0).contains(&zeta), "amortecimento {zeta}");
            // Tempo de assentar ~ 4 / (ζ·ω₀): abaixo de 0,4 s.
            assert!(4.0 / (zeta * w0) < 0.4);
        }
    }

    #[test]
    fn layout_nao_quica() {
        let (_, zeta) = LAYOUT.canonical();
        assert!(zeta > 0.9);
    }
}
