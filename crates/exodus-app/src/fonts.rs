//! Fonte da interface embutida (dono, 2026-12-14): a Inter, a mais
//! próxima da San Francisco do Mac que a licença deixa distribuir (OFL,
//! `assets/fonts/inter/LICENSE.txt`). Sem ela no sistema, o texto caía
//! numa fonte de reserva qualquer. Só os pesos que a casca usa.

use std::borrow::Cow;

use gpui::App;

/// Os pesos usados (normal, médio, seminegrito, negrito).
const INTER: [&[u8]; 4] = [
    include_bytes!("../assets/fonts/inter/Inter-Regular.otf"),
    include_bytes!("../assets/fonts/inter/Inter-Medium.otf"),
    include_bytes!("../assets/fonts/inter/Inter-SemiBold.otf"),
    include_bytes!("../assets/fonts/inter/Inter-Bold.otf"),
];

/// Registra a Inter no sistema de texto do app (antes da 1ª janela).
pub fn load(cx: &App) {
    let fonts = INTER.iter().map(|b| Cow::Borrowed(*b)).collect();
    if let Err(e) = cx.text_system().add_fonts(fonts) {
        tracing::warn!(error = %e, "Inter embutida não carregou; fica a do sistema");
    }
}
